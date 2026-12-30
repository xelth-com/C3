//! Unit tests of `--apply --own-changes` (own-changes): the code, the one answer to "does tampering
//! block this row", the changes that can never be confirmed, and refusals that change nothing.

use super::own_changes::{
    check_lock_path, code_for, merge_paths, never_confirmable, normalized, note_changes,
    tampered_refusal, unknown_to_ledger, write_result, CheckEnd, CheckHold, CheckRan, OwnCheck,
};
use super::tests_r10::{Fx, DEAD_PID, DEAD_START, TASK};
use super::tests_r11::public_record;
use super::*;
use crate::work::record::write_record_in;
use crate::work::record::OwnChanges;

const CLI: &str = "c3 work --task t10";

fn paths(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// A finished isolated run whose live checkout changed (`list`) while it worked.
fn tampered_row(fx: &Fx, run: &str, list: &[&str]) -> TrustedRunRecord {
    let mut row = fx.row(run);
    row.outcome = "done".into();
    row.tampered = true;
    row.tampered_paths = normalized(&paths(list));
    row
}

/// `row` with another list.
fn with_list(row: &TrustedRunRecord, list: &[String]) -> TrustedRunRecord {
    TrustedRunRecord {
        tampered_paths: list.to_vec(),
        ..row.clone()
    }
}

/// Register `row`, and write a `run.json` that mirrors it.
fn tampered_run(fx: &Fx, row: &TrustedRunRecord) -> Root {
    fx.register(row);
    let root = public_record(fx, row, "done", None);
    let mut rec = read_record_for_root(&root, TASK, &row.run_id)
        .unwrap()
        .unwrap();
    rec.tampered = row.tampered;
    rec.tampered_paths = row.tampered_paths.clone();
    rec.check_cmd = row.check_cmd.clone();
    rec.apply_state = "pending".into();
    write_record_in(root.dir(), root.path(), &rec).unwrap();
    root
}

fn public(root: &Root, run: &str) -> RunRecord {
    read_record_for_root(root, TASK, run).unwrap().unwrap()
}

#[test]
fn the_code_stands_for_one_state_of_one_run() {
    let of = |run: &str, generation: &str, list: &[&str]| {
        code_for(&TrustedRunRecord {
            run_id: run.into(),
            generation: generation.into(),
            tampered_paths: paths(list),
            ..Default::default()
        })
    };
    let code = of("01-r", "g1", &["b.txt", "a.txt"]);
    assert_eq!(code.len(), 12);
    assert!(code
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(
        code,
        of("01-r", "g1", &["a.txt", "b.txt", "a.txt"]),
        "the list is taken sorted, each path once"
    );
    assert_ne!(code, of("02-r", "g1", &["a.txt", "b.txt"]), "another run");
    assert_ne!(code, of("01-r", "g2", &["a.txt", "b.txt"]), "a generation");
    assert_ne!(code, of("01-r", "g1", &["a.txt"]), "a path less");
    assert_ne!(
        code,
        of("01-r", "g1", &["a.txt", "b.txt", "c.txt"]),
        "a path more"
    );
    // every part is length-prefixed: no two lists give one text
    assert_ne!(of("01-r", "g1", &["a", "b"]), of("01-r", "g1", &["ab"]));
    assert_ne!(of("01-r", "g1x", &["a"]), of("01-r", "g1", &["xa"]));
    assert_ne!(of("01-r", "g", &[]), of("01-r", "g", &[""]));

    // a listed path that changes again leaves the list as it is, and still kills the code (`F03-5`)
    let mut row = TrustedRunRecord::default();
    note_changes(&mut row, &paths(&["a.txt"]));
    let (first, list) = (code_for(&row), row.tampered_paths.clone());
    note_changes(&mut row, &paths(&["a.txt"]));
    assert_eq!(row.tampered_paths, list);
    assert_ne!(code_for(&row), first);
}

#[test]
fn only_a_confirmation_of_the_list_as_it_is_now_lifts_the_block() {
    let fx = Fx::new("ownblock");
    assert!(!tamper_blocks(&fx.row("00-r")), "nothing was seen");
    let mut row = tampered_row(&fx, "01-r", &["notes.txt"]);
    assert!(tamper_blocks(&row));
    let code = code_for(&row);
    row.own_changes = Some(OwnChanges {
        code: code.clone(),
        paths: row.tampered_paths.clone(),
        confirmed_at: "2026-12-16T00:00:00+00:00".into(),
    });
    assert!(!tamper_blocks(&row));
    assert!(row.tampered, "the mark itself stays");

    // the list grew after the confirmation: its code is dead
    let mut grown = row.clone();
    merge_paths(&mut grown.tampered_paths, &paths(&["later.txt"]));
    assert!(tamper_blocks(&grown));
    // the code was made for another generation of the run
    let mut other = row.clone();
    other.generation = "another".into();
    assert!(tamper_blocks(&other));
    // a confirmation whose list is not the row's
    let mut forged = row.clone();
    forged.own_changes.as_mut().unwrap().paths = paths(&["other.txt"]);
    assert!(tamper_blocks(&forged));
    // a confirmation never lifts what cannot be confirmed
    let mut failed = row.clone();
    failed.outcome = "check_failed".into();
    assert!(tamper_blocks(&failed));
    let mut hooked = row.clone();
    merge_paths(
        &mut hooked.tampered_paths,
        &paths(&[".git/hooks/pre-commit"]),
    );
    hooked.own_changes.as_mut().unwrap().paths = hooked.tampered_paths.clone();
    hooked.own_changes.as_mut().unwrap().code = code_for(&hooked);
    assert!(tamper_blocks(&hooked));
}

#[test]
fn some_changes_can_never_be_confirmed() {
    let fx = Fx::new("ownnever");
    for (list, says) in [
        (&["<snapshot-error:cannot read x>", "a.txt"][..], "snapshot"),
        (&["<incomplete-live-snapshot>"][..], "incomplete"),
        (&["<unattributed-live-change>"][..], "could not put down"),
        (&[".git/hooks/pre-commit", "notes.txt"][..], "hooks"),
        (&[".git/hooks"][..], "hooks"),
        (&[][..], "earlier version"),
    ] {
        let why = never_confirmable(&tampered_row(&fx, "01-r", list)).unwrap();
        assert!(why.contains(says), "{list:?}: {why}");
    }
    // a commit, a fetch, a branch change, an edit: these can be
    let mut row = tampered_row(
        &fx,
        "01-r",
        &[
            "notes.txt",
            "<git-head-moved>",
            ".git/refs/heads/main",
            ".git/config",
        ],
    );
    assert_eq!(never_confirmable(&row), None);
    // a check that failed can not; one the change stopped while it passed can
    row.outcome = "check_failed".into();
    assert!(never_confirmable(&row).unwrap().contains("failed"));
    row.check_stopped_by_tamper = true;
    assert_eq!(never_confirmable(&row), None);
    for end in [
        "died",
        "timeout",
        "quota",
        "artifact_error",
        "running",
        "refused",
    ] {
        row.outcome = end.into();
        assert!(never_confirmable(&row).is_some(), "{end}");
    }
    let mut live = tampered_row(&fx, "02-r", &["notes.txt"]);
    live.isolated = false;
    assert!(never_confirmable(&live).is_some());
}

#[test]
fn the_ledger_keeps_the_union_of_what_every_attempt_saw() {
    let fx = Fx::new("ownunion");
    let row = fx.row("01-r");
    fx.register(&row);
    let up = |outcome: &str, list: &[&str], tampered: bool, stopped: bool| {
        let seen = paths(list);
        update_trusted_run_verification(
            &fx.repo,
            &fx.collab,
            TASK,
            "01-r",
            &row.generation,
            outcome,
            false,
            None,
            None,
            Vec::new(),
            BTreeMap::new(),
            Some(false),
            TamperSeen {
                tampered,
                paths: &seen,
                check_stopped: stopped,
            },
            Vec::new(),
            EndFacts::default(),
        )
        .unwrap()
    };
    assert!(up("quota", &[], false, false).is_empty());
    assert_eq!(
        up("quota", &["b.txt", "a.txt"], true, false),
        ["a.txt", "b.txt"]
    );
    assert_eq!(
        up("check_failed", &["c.txt", "a.txt"], true, true),
        ["a.txt", "b.txt", "c.txt"]
    );
    let r = fx.load("01-r");
    assert!(r.tampered && r.check_stopped_by_tamper);
    assert_eq!(r.tampered_paths, ["a.txt", "b.txt", "c.txt"]);
    // the flag goes with a check_failed outcome only
    up("done", &["a.txt"], true, true);
    let r = fx.load("01-r");
    assert!(r.tampered && !r.check_stopped_by_tamper && !r.apply_eligible);
    assert_eq!(r.tampered_paths, ["a.txt", "b.txt", "c.txt"]);
}

#[test]
fn rows_and_records_of_earlier_versions_still_load() {
    let row: TrustedRunRecord = serde_json::from_value(serde_json::json!({
        "task": "t", "run_id": "01-r", "generation": "g", "isolated": true,
        "base_head": "h", "worktree_path": "", "worktree_git_admin": "", "tampered": true
    }))
    .unwrap();
    assert!(row.tampered && row.tampered_paths.is_empty());
    assert!(row.own_changes.is_none() && !row.check_stopped_by_tamper);
    assert!(tamper_blocks(&row) && never_confirmable(&row).is_some());
    let written = serde_json::to_value(TrustedRunRecord::default()).unwrap();
    for key in [
        "tampered_paths",
        "tamper_sightings",
        "own_check",
        "own_changes",
        "check_stopped_by_tamper",
    ] {
        assert!(written.get(key).is_none(), "{key} is left out when empty");
    }
    let rec: RunRecord = serde_json::from_value(serde_json::json!({
        "id": "01-r", "task": "t", "seq": 1, "provider": "p", "model": "m", "engine": "codex",
        "argv": [], "child_env_scrubbed": [], "started": "s", "status": "done",
        "tampered": true, "tampered_paths": ["a.txt"]
    }))
    .unwrap();
    assert!(rec.own_changes.is_none());
    let written = serde_json::to_value(&rec).unwrap();
    assert!(written.get("own_changes").is_none());
}

/// Wrong codes, codes of other runs, changes that cannot be confirmed and a `run.json` that does not
/// mirror the ledger: refused, and nothing is written.
#[test]
fn a_refused_confirmation_changes_nothing() {
    let fx = Fx::new("ownrefuse");
    for (run, list) in [
        ("01-r", &["<snapshot-error:boom>"][..]),
        ("02-r", &["<incomplete-live-snapshot>"][..]),
        ("03-r", &["<unattributed-live-change>"][..]),
        ("04-r", &[".git/hooks/post-checkout", "notes.txt"][..]),
    ] {
        let row = tampered_row(&fx, run, list);
        let root = tampered_run(&fx, &row);
        let code = code_for(&row);
        let plain = apply_run(&fx.repo, &fx.collab, TASK, run, None, CLI).unwrap_err();
        assert!(
            plain.contains("cannot take these changes as your own"),
            "{plain}"
        );
        assert!(
            !plain.contains("--own-changes"),
            "no code is offered: {plain}"
        );
        let err = apply_run(&fx.repo, &fx.collab, TASK, run, Some(&code), CLI).unwrap_err();
        assert!(err.contains("Nothing was done"), "{err}");
        let kept = fx.load(run);
        assert!(kept.tampered && kept.own_changes.is_none() && !kept.apply_eligible);
        assert!(public(&root, run).own_changes.is_none());
    }

    // a row of an earlier version: its run.json has a list, the ledger has none
    let old = tampered_row(&fx, "05-r", &[]);
    let root = tampered_run(&fx, &old);
    let mut rec = public(&root, "05-r");
    rec.tampered_paths = paths(&["notes.txt"]);
    write_record_in(root.dir(), root.path(), &rec).unwrap();
    let code = code_for(&with_list(&old, &rec.tampered_paths));
    let err = apply_run(&fx.repo, &fx.collab, TASK, "05-r", Some(&code), CLI).unwrap_err();
    assert!(err.contains("earlier version"), "{err}");
    assert!(fx.load("05-r").own_changes.is_none());

    // a run.json that names a change the ledger does not know: neither the ledger's code nor the
    // edited list's works, and the refusal says which path it is
    let row = tampered_row(&fx, "06-r", &["notes.txt", "other.txt"]);
    let root = tampered_run(&fx, &row);
    let mut rec = public(&root, "06-r");
    rec.tampered_paths = paths(&["notes.txt", "x.txt"]);
    write_record_in(root.dir(), root.path(), &rec).unwrap();
    assert_eq!(unknown_to_ledger(&row, &rec), ["x.txt"]);
    let plain = apply_run(&fx.repo, &fx.collab, TASK, "06-r", None, CLI).unwrap_err();
    assert!(
        plain.contains("differs") && plain.contains("does not know `x.txt`"),
        "{plain}"
    );
    for list in [&row.tampered_paths, &rec.tampered_paths] {
        let code = code_for(&with_list(&row, list));
        let err = apply_run(&fx.repo, &fx.collab, TASK, "06-r", Some(&code), CLI).unwrap_err();
        assert!(err.contains("differs"), "{err}");
    }
    assert!(fx.load("06-r").own_changes.is_none());

    // a run that saw no change needs no code
    let clean = fx.row("07-r");
    fx.register(&clean);
    public_record(&fx, &clean, "done", None);
    let err = apply_run(
        &fx.repo,
        &fx.collab,
        TASK,
        "07-r",
        Some("0123456789ab"),
        CLI,
    )
    .unwrap_err();
    assert!(err.contains("recorded no change"), "{err}");
}

/// (`F05-1`, `F06-2`) The ledger is written first. When C3 ends before `run.json` follows, the run is
/// not lost: the refusal goes by the ledger's list, and the next confirmation writes `run.json` anew
/// from the ledger - the longer list, and a check that had passed.
#[test]
fn a_crash_between_ledger_and_run_json_is_made_good_by_the_next_confirmation() {
    let fx = Fx::new("owncrash");

    // a change during the confirmation's check reached only the ledger
    let row = tampered_row(&fx, "01-r", &["notes.txt", "third.txt"]);
    let root = tampered_run(&fx, &row);
    let mut rec = public(&root, "01-r");
    rec.tampered_paths = paths(&["notes.txt"]);
    write_record_in(root.dir(), root.path(), &rec).unwrap();
    let code = code_for(&row);
    let plain = apply_run(&fx.repo, &fx.collab, TASK, "01-r", None, CLI).unwrap_err();
    assert!(
        plain.contains("`third.txt`") && plain.contains(&code),
        "{plain}"
    );
    let short = code_for(&with_list(&row, &rec.tampered_paths));
    let err = apply_run(&fx.repo, &fx.collab, TASK, "01-r", Some(&short), CLI).unwrap_err();
    assert!(err.contains("is not the code"), "{err}");
    let err = apply_run(&fx.repo, &fx.collab, TASK, "01-r", Some(&code), CLI).unwrap_err();
    assert!(!err.contains("tampering"), "past the tamper gate: {err}");
    let rec = public(&root, "01-r");
    assert_eq!(rec.tampered_paths, row.tampered_paths);
    assert!(rec.changes_confirmed());

    // the check passed and the confirmation was recorded, in the ledger only
    let mut row = tampered_row(&fx, "02-r", &["notes.txt"]);
    let code = code_for(&row);
    row.check_cmd = "chk".into();
    row.check_passed = Some(true);
    row.own_changes = Some(OwnChanges {
        code: code.clone(),
        paths: row.tampered_paths.clone(),
        confirmed_at: "2026-12-16T00:00:00+01:00".into(),
    });
    let root = tampered_run(&fx, &row);
    let before = public(&root, "02-r");
    assert!(before.check.is_none() && before.own_changes.is_none());
    // the plain --apply prints the command that finishes it (`F02-2` of release-0.2.22)
    let plain = apply_run(&fx.repo, &fx.collab, TASK, "02-r", None, CLI).unwrap_err();
    assert!(
        plain.contains("C3 ended before") && plain.contains(&format!("--own-changes {code}")),
        "{plain}"
    );
    let err = apply_run(&fx.repo, &fx.collab, TASK, "02-r", Some(&code), CLI).unwrap_err();
    assert!(!err.contains("did not pass requested"), "{err}");
    let rec = public(&root, "02-r");
    let check = rec.check.clone().unwrap();
    assert!(check.passed && check.command == "chk" && rec.status == "done");
    assert!(rec.changes_confirmed() && fx.load("02-r").apply_eligible);

    // everything but the eligibility was written
    let mut row = fx.load("02-r");
    row.run_id = "04-r".into();
    row.apply_eligible = false;
    let code = code_for(&row);
    row.own_changes.as_mut().unwrap().code = code.clone();
    tampered_run(&fx, &row);
    let plain = apply_run(&fx.repo, &fx.collab, TASK, "04-r", None, CLI).unwrap_err();
    assert!(plain.contains(&format!("--own-changes {code}")), "{plain}");
    apply_run(&fx.repo, &fx.collab, TASK, "04-r", Some(&code), CLI).unwrap_err();
    assert!(fx.load("04-r").apply_eligible);
    // it is finished now: a mistyped code does not say otherwise
    let err = apply_run(&fx.repo, &fx.collab, TASK, "04-r", Some("0"), CLI).unwrap_err();
    assert!(
        err.contains("is not the code") && !err.contains("C3 ended before"),
        "{err}"
    );

    // a check that failed is never made good this way
    let mut row = tampered_row(&fx, "03-r", &["notes.txt"]);
    row.check_cmd = "chk".into();
    row.check_passed = Some(false);
    row.outcome = "check_failed".into();
    let root = tampered_run(&fx, &row);
    let code = code_for(&row);
    let err = apply_run(&fx.repo, &fx.collab, TASK, "03-r", Some(&code), CLI).unwrap_err();
    assert!(err.contains("its --check failed"), "{err}");
    assert!(public(&root, "03-r").check.is_none());
}

/// (`F02-3`, `F03-4` of release-0.2.22) The very first mark of a change can be the one `run.json`
/// misses: C3 ended after the ledger knew how the run ended and before `run.json` did. It still says
/// `running`, or the `died` a reader made of that; the confirmation completes it from the ledger.
#[test]
fn a_run_json_that_never_heard_of_the_end_is_completed_from_the_ledger() {
    let fx = Fx::new("ownlag");
    for (run, status) in [("01-r", "running"), ("02-r", "died")] {
        let mut row = tampered_row(&fx, run, &["notes.txt"]);
        row.verified_files = paths(&["a.txt"]);
        row.verified_fingerprints = BTreeMap::from([("a.txt".to_string(), "fp".to_string())]);
        let root = tampered_run(&fx, &row);
        let mut rec = public(&root, run);
        rec.tampered = false;
        rec.tampered_paths.clear();
        rec.status = status.into();
        rec.ended = None;
        rec.error = "gone".into();
        write_record_in(root.dir(), root.path(), &rec).unwrap();

        let code = code_for(&row);
        let plain = apply_run(&fx.repo, &fx.collab, TASK, run, None, CLI).unwrap_err();
        assert!(
            plain.contains("`notes.txt`") && plain.contains(&format!("--own-changes {code}")),
            "{plain}"
        );
        let err = apply_run(&fx.repo, &fx.collab, TASK, run, Some(&code), CLI).unwrap_err();
        assert!(!err.contains("tampering"), "past the tamper gate: {err}");
        let rec = public(&root, run);
        assert!(rec.tampered && rec.changes_confirmed(), "{run}");
        assert_eq!((rec.status.as_str(), rec.error.as_str()), ("done", ""));
        assert!(rec.ended.is_some());
        assert_eq!(rec.files_changed, ["a.txt"]);
        assert_eq!(rec.worker_end_fingerprints, row.verified_fingerprints);
        assert!(fx.load(run).apply_eligible);
    }

    // the coordinator is alive: it may be about to write run.json itself
    let mut row = tampered_row(&fx, "03-r", &["notes.txt"]);
    let (pid, start) = crate::work::record::self_owner();
    row.owner_pid = Some(pid);
    row.owner_start = start;
    let root = tampered_run(&fx, &row);
    let mut rec = public(&root, "03-r");
    rec.status = "running".into();
    write_record_in(root.dir(), root.path(), &rec).unwrap();
    let code = code_for(&row);
    let err = apply_run(&fx.repo, &fx.collab, TASK, "03-r", Some(&code), CLI).unwrap_err();
    assert!(err.contains("still writing down"), "{err}");
    assert!(fx.load("03-r").own_changes.is_none());
}

/// While a confirmation's check runs - its lock is held - the run counts as busy: no discard, no second
/// confirmation, no worker beside it. The pid says nothing (`F05-1`, `F08-2`, `F09-4` of
/// release-0.2.22): with the lock gone, the reservation holds nothing back, whoever has that pid now.
#[test]
fn a_running_check_of_a_confirmation_holds_the_run() {
    let fx = Fx::new("ownheld");
    let mut row = tampered_row(&fx, "01-r", &["notes.txt"]);
    let (_, ledger_path) = repo_ledger_paths(&fx.repo).unwrap();
    let lock = check_lock_path(&ledger_path, &row.generation);
    row.own_check = Some(OwnCheck {
        owner_pid: i64::from(std::process::id()),
        ..Default::default()
    });
    tampered_run(&fx, &row);
    let busy = || trusted_busy_runs(&fx.repo, &fx.collab, TASK, None).unwrap();
    assert!(busy().is_empty(), "no lock file");

    let holder = std::fs::File::create(&lock).unwrap();
    holder.try_lock().unwrap();
    let why = busy()[0].why.clone();
    assert!(why.contains("its check runs"), "{why}");
    let err = discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").unwrap_err();
    assert!(err.contains(&why), "{err}");
    assert!(err.contains(&*lock.to_string_lossy()), "{err}");
    let code = code_for(&row);
    let err = apply_run(&fx.repo, &fx.collab, TASK, "01-r", Some(&code), CLI).unwrap_err();
    assert!(err.contains("its check runs"), "{err}");

    // on Linux a child another test is just starting holds a copy of the lock until its exec
    let free = || {
        (0..200).any(|_| {
            busy().is_empty() || {
                std::thread::sleep(std::time::Duration::from_millis(10));
                false
            }
        })
    };
    drop(holder);
    assert!(free());
    // a leftover that may only be read holds nothing back either, and is taken over (`F11-1`, `F15-4`)
    let mut read_only = std::fs::metadata(&lock).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(&lock, read_only).unwrap();
    assert!(free());
    let taken = CheckHold::take(&fx.repo, &row.generation).unwrap();
    assert_eq!(busy().len(), 1);
    drop(taken);
    assert!(free());
    discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").unwrap();
    assert!(!lock.exists());
}

/// (`F23-1` of release-0.2.22) A check's result is dropped only when the ledger shows another reservation
/// of the run. A ledger that is not there for a moment is an error, so the result is tried again.
#[test]
fn a_ledger_that_is_away_is_no_proof_of_another_reservation() {
    let fx = Fx::new("ownaway");
    let mut row = tampered_row(&fx, "01-r", &["notes.txt"]);
    row.own_check = Some(OwnCheck::default());
    tampered_run(&fx, &row);
    let before = fx.load("01-r");
    let failed = CheckRan::default();
    let write = || write_result(&fx.repo, &fx.collab, &before, &failed, None, "");

    let (_, ledger_path) = repo_ledger_paths(&fx.repo).unwrap();
    let aside = ledger_path.with_extension("aside");
    std::fs::rename(&ledger_path, &aside).unwrap();
    let err = write().err().unwrap();
    assert!(err.contains("has no row of work run 01-r"), "{err}");
    std::fs::rename(&aside, &ledger_path).unwrap();
    assert_eq!(fx.load("01-r").own_check, before.own_check);

    let (after, end) = write().unwrap().unwrap();
    assert_eq!(end, CheckEnd::Failed);
    assert_eq!(after.check_passed, Some(false));
    assert!(after.own_check.is_none());
    // now the reservation is gone, and that is a proof
    assert!(write().unwrap().is_none());
}

/// `--status` and the arena read the record alone: an empty or stale confirmation in it is none.
#[test]
fn a_record_counts_as_confirmed_only_for_its_own_list() {
    let mut rec = RunRecord {
        tampered: true,
        tampered_paths: paths(&["a.txt"]),
        ..Default::default()
    };
    assert!(!rec.changes_confirmed());
    rec.own_changes = Some(OwnChanges::default());
    assert!(!rec.changes_confirmed());
    rec.own_changes = Some(OwnChanges {
        code: "0123456789ab".into(),
        paths: paths(&["a.txt"]),
        confirmed_at: String::new(),
    });
    assert!(rec.changes_confirmed());
    rec.tampered_paths.push("b.txt".into());
    assert!(!rec.changes_confirmed());
}

/// Git's own settings can be confirmed (`c3 branches --set` writes them), but the refusal says to read
/// them first: they can make git run programs, which the path alone does not show.
#[test]
fn a_change_of_gits_settings_is_confirmable_with_a_warning() {
    let fx = Fx::new("owncfg");
    let warns = |list: &[&str]| {
        let row = tampered_row(&fx, "01-r", list);
        let rec = RunRecord {
            tampered: true,
            tampered_paths: row.tampered_paths.clone(),
            ..Default::default()
        };
        assert!(never_confirmable(&row).is_none(), "{list:?}");
        let refusal = tampered_refusal(&row, &rec, CLI);
        assert!(refusal.contains("--own-changes "), "{refusal}");
        refusal.contains("git config --local --list")
    };
    assert!(warns(&[".git/config"]));
    assert!(warns(&[".git/wt-admin/config", "notes.txt"]));
    assert!(warns(&[".git/info/attributes"]));
    assert!(!warns(&[
        ".git/refs/heads/main",
        "<git-head-moved>",
        "notes.txt"
    ]));
}

/// The refusal lists every path, marks what the worker changed too, and prints the full command; a
/// wrong code or the code of another run is refused with it. The right code is recorded in the
/// ledger and mirrored, and the run stays refused for a resume.
#[test]
fn a_confirmation_is_recorded_and_a_resume_stays_refused() {
    let fx = Fx::new("ownkeep");
    let mut row = tampered_row(&fx, "01-r", &["notes.txt", "a.txt"]);
    row.verified_files = paths(&["a.txt"]);
    let root = tampered_run(&fx, &row);
    let twin = tampered_row(&fx, "02-r", &["notes.txt", "a.txt"]);
    tampered_run(&fx, &twin);
    let code = code_for(&row);
    let command = format!("{CLI} --id 01-r --apply --own-changes {code}");

    let refusal = tampered_refusal(&row, &public(&root, "01-r"), CLI);
    assert!(refusal.contains(&command), "{refusal}");
    assert!(
        refusal.contains("`a.txt` [the worker changed it too]"),
        "{refusal}"
    );
    assert!(refusal.contains("`notes.txt`") && !refusal.contains("`notes.txt` ["));
    assert!(refusal.contains("--discard-reason operator"), "{refusal}");
    let plain = apply_run(&fx.repo, &fx.collab, TASK, "01-r", None, CLI).unwrap_err();
    assert_eq!(plain, refusal);

    let twin_code = code_for(&twin);
    assert_ne!(twin_code, code);
    for wrong in ["000000000000", twin_code.as_str(), "x"] {
        let err = apply_run(&fx.repo, &fx.collab, TASK, "01-r", Some(wrong), CLI).unwrap_err();
        assert!(
            err.contains("is not the code") && err.contains(&command),
            "{err}"
        );
        assert!(fx.load("01-r").own_changes.is_none());
        assert!(public(&root, "01-r").own_changes.is_none());
    }

    // the right code (in any case): recorded, then the ordinary apply goes on - and fails here, as
    // this run has no worktree
    let err = apply_run(
        &fx.repo,
        &fx.collab,
        TASK,
        "01-r",
        Some(&code.to_uppercase()),
        CLI,
    )
    .unwrap_err();
    assert!(!err.contains("tampering"), "{err}");
    let kept = fx.load("01-r");
    let own = kept.own_changes.clone().unwrap();
    assert_eq!(own.code, code);
    assert_eq!(own.paths, row.tampered_paths);
    assert!(kept.tampered && kept.apply_eligible && !tamper_blocks(&kept));
    let rec = public(&root, "01-r");
    assert_eq!(rec.own_changes, kept.own_changes);
    assert_eq!(rec.tampered_paths, kept.tampered_paths);

    // the guard of a resume stays as it is
    let lock = repo_mutation_lock(&fx.repo).unwrap();
    let err = record_trusted_resume_claim_locked(
        &fx.repo,
        &lock,
        &fx.collab,
        TASK,
        "01-r",
        &kept.generation,
        "foreground",
        kept.resumes,
        None,
        DEAD_PID,
        DEAD_START,
    )
    .unwrap_err();
    assert!(err.contains("tampering"), "{err}");
    drop(lock);

    // run.json names one more change after the confirmation: the ordinary --apply refuses again
    let mut rec = public(&root, "01-r");
    rec.tampered_paths = paths(&["a.txt", "notes.txt", "x.txt"]);
    write_record_in(root.dir(), root.path(), &rec).unwrap();
    let err = apply_run(&fx.repo, &fx.collab, TASK, "01-r", None, CLI).unwrap_err();
    assert!(err.contains("differs"), "{err}");
}
