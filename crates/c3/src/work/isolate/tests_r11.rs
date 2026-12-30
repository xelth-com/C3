//! Unit tests of the Round-11 remediation (`F27-2` .. `F27-13`); `F27-1` extends the Round-10 test of
//! the worktree handle, `F27-5` is tested beside the publication primitive in `contain`.

use super::events::{append_attempt, read_history, RunKey};
use super::tests_r10::{marked_process, stop, Fx, DEAD_PID, DEAD_START, TASK};
use super::*;
use crate::work::record::write_record_in;
use c3_core::test_hooks::set_thread_hook;

pub(super) fn key<'a>(fx: &'a Fx, row: &'a TrustedRunRecord) -> RunKey<'a> {
    RunKey {
        repo_root: &fx.repo,
        collab_root: &fx.collab,
        task: TASK,
        run_id: &row.run_id,
        generation: &row.generation,
    }
}

/// The public record directory of `row`, with a `run.json` that says `status` and names `pid`.
pub(super) fn public_record(
    fx: &Fx,
    row: &TrustedRunRecord,
    status: &str,
    pid: Option<i64>,
) -> Root {
    let dir = fx.collab.join(TASK).join("work").join(&row.run_id);
    std::fs::create_dir_all(&dir).unwrap();
    let root = Root::open(&dir).unwrap();
    let rec = RunRecord {
        id: row.run_id.clone(),
        task: TASK.into(),
        status: status.into(),
        isolated: row.isolated,
        generation: row.generation.clone(),
        base_head: row.base_head.clone(),
        started: "2026-01-01T00:00:00Z".into(),
        pid,
        pid_start: DEAD_START.into(),
        ..Default::default()
    };
    write_record_in(root.dir(), root.path(), &rec).unwrap();
    root
}

fn public_status(root: &Root) -> String {
    let b = std::fs::read(root.path().join("run.json")).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    v["status"].as_str().unwrap().to_string()
}

/// A run an earlier version left as `running`: no child, no claim, no coordinator in the ledger, and
/// a command line that says nothing about the run.
fn legacy_row(fx: &Fx, run_id: &str) -> TrustedRunRecord {
    let mut row = fx.row(run_id);
    row.outcome = "running".into();
    row.initial_launch_v2 = false;
    row.owner_pid = None;
    row.owner_start.clear();
    row.engine = "agy".into();
    row.launch_argv = vec!["--model".into(), "m".into(), "--stream".into()];
    row
}

#[test]
fn f27_2_a_search_that_could_not_have_found_the_worker_closes_nothing() {
    let fx = Fx::new("unproven");
    let row = legacy_row(&fx, "01-r");
    fx.register(&row);
    let reconcile = |run: &str, vouched| reconcile_run(&fx.repo, &fx.collab, TASK, run, vouched);

    let refused = |run: &str| {
        let err = reconcile(run, false).unwrap_err();
        assert!(
            err.contains("does not show that there is none") && err.contains("--confirm-no-worker"),
            "{err}"
        );
        assert_eq!(fx.load(run).outcome, "running");
    };
    refused("01-r");
    // a coordinator only the PUBLIC record names proves nothing: anybody may have written it
    drop(public_record(&fx, &row, "running", Some(DEAD_PID)));
    refused("01-r");
    assert_eq!(
        reconcile("01-r", true).unwrap(),
        Reconciled::ClosedOnConfirmation
    );
    assert_eq!(fx.load("01-r").outcome, "died");

    // What the ledger has is enough where a worker cannot lose it: on Windows (`F30-2`).
    let mut named = legacy_row(&fx, "02-r");
    let marker = fx.gen_dir(&named);
    named.launch_argv.push(marker.display().to_string());
    fx.register(&named);
    let mut owned = legacy_row(&fx, "03-r");
    owned.owner_pid = Some(DEAD_PID);
    owned.owner_start = DEAD_START.into();
    fx.register(&owned);
    for run in ["02-r", "03-r"] {
        if cfg!(windows) {
            assert_eq!(reconcile(run, false).unwrap(), Reconciled::Closed);
        } else {
            refused(run);
        }
    }

    // a worker the ledger names, and which is gone, is enough everywhere
    let mut known = legacy_row(&fx, "04-r");
    known.active_child_pid = Some(DEAD_PID);
    known.active_child_start = DEAD_START.into();
    fx.register(&known);
    assert_eq!(reconcile("04-r", false).unwrap(), Reconciled::Closed);
}

#[test]
fn f27_2_a_confirmation_replaces_no_other_refusal() {
    let fx = Fx::new("vouched");
    let row = legacy_row(&fx, "01-r");
    fx.register(&row);
    let vouched = || reconcile_run(&fx.repo, &fx.collab, TASK, "01-r", true);

    // a process that does carry a trace of the run
    let gen = fx.gen_dir(&row);
    let worker = marked_process(&gen.file_name().unwrap().to_string_lossy());
    let while_alive = vouched();
    stop(worker);
    let err = while_alive.unwrap_err();
    assert!(err.contains("may still have a worker"), "{err}");

    // the recorded worker, and a live coordinator
    let me = i64::from(std::process::id());
    fx.edit("01-r", |r| r.active_child_pid = Some(me));
    let err = vouched().unwrap_err();
    assert!(err.contains("is still running"), "{err}");
    fx.edit("01-r", |r| {
        r.active_child_pid = None;
        r.owner_pid = Some(me);
    });
    let err = vouched().unwrap_err();
    assert!(err.contains("its coordinator"), "{err}");
    assert_eq!(fx.load("01-r").outcome, "running");
}

#[test]
fn f27_3_the_public_record_cannot_hide_a_live_coordinator_from_discard() {
    let fx = Fx::new("liveowner");
    let discard = |run: &str| discard_run(&fx.repo, &fx.collab, TASK, run, "operator");
    let owner = marked_process("c3-r11-owner");
    let pid = i64::from(owner.id());
    let mut refusals = Vec::new();
    // in a turn, between a claim and its spawn, and asleep until a usage limit resets
    for (run, outcome) in [("01-r", "running"), ("02-r", "claiming"), ("03-r", "quota")] {
        let mut row = fx.row(run);
        row.outcome = outcome.into();
        row.owner_pid = Some(pid);
        row.owner_start.clear();
        fx.register(&row);
        // `run.json` says that the run ended and that its coordinator is gone
        let rec = public_record(&fx, &row, "died", Some(DEAD_PID));
        let before = std::fs::read(rec.path().join("run.json")).unwrap();
        refusals.push((run, discard(run)));
        assert_eq!(
            std::fs::read(rec.path().join("run.json")).unwrap(),
            before,
            "nothing is written about {run}"
        );
        assert_eq!(fx.load(run).lifecycle, "active");
        // ... and the same without any public record
        let dir = rec.path().to_path_buf();
        drop(rec);
        std::fs::remove_dir_all(&dir).unwrap();
        refusals.push((run, discard(run)));
        assert!(!dir.exists(), "no record is made for a refused discard");
    }
    stop(owner);
    for (run, r) in refusals {
        let err = r.unwrap_err();
        assert!(err.contains(&format!("pid {pid}")), "{run}: {err}");
    }
    // with the coordinator gone the parked run can be discarded
    assert_eq!(discard("03-r").unwrap().apply_state, "discarded");
}

#[cfg(unix)]
#[test]
fn f27_4_a_backup_directory_others_may_enter_is_never_taken_over() {
    use std::os::unix::fs::PermissionsExt;
    let chmod = |p: &Path, m: u32| {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
    };
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let tmp =
        std::env::temp_dir().join(format!("c3-iso-r11-bkp-{}", uuid::Uuid::new_v4().simple()));
    let bkp = tmp.join(BACKUP_DIR_NAME);
    let pre = bkp.join(PRE_BACKUP_SUBDIR);
    std::fs::create_dir_all(&pre).unwrap();
    let rec_root = Root::open(&tmp).unwrap();
    for (bkp_mode, pre_mode, named) in [
        (0o755, 0o700, BACKUP_DIR_NAME),
        (0o770, 0o700, BACKUP_DIR_NAME),
        (0o700, 0o755, ".apply-backup/pre"),
        (0o700, 0o777, ".apply-backup/pre"),
    ] {
        chmod(&bkp, bkp_mode);
        chmod(&pre, pre_mode);
        let err = backup::ensure_clean_backup_storage_for_apply(&rec_root).unwrap_err();
        assert!(
            err.contains(named) && err.contains("instead of 700"),
            "{err}"
        );
        let err = backup::write_backup_file(&rec_root, "pre/0.bin", "t", b"x").unwrap_err();
        assert!(err.contains("instead of 700"), "{err}");
        assert_eq!((mode(&bkp), mode(&pre)), (bkp_mode, pre_mode), "untouched");
        assert!(std::fs::read_dir(&pre).unwrap().next().is_none());
        // nor is a backup read from it
        std::fs::write(pre.join("0.bin"), "planted").unwrap();
        let opened = backup::open_backup_dir(&rec_root)
            .and_then(|b| backup::open_pre_dir(&b.unwrap()).map(|_| ()));
        assert!(opened.is_err());
        std::fs::remove_file(pre.join("0.bin")).unwrap();
    }
    chmod(&bkp, 0o700);
    chmod(&pre, 0o700);
    backup::ensure_clean_backup_storage_for_apply(&rec_root).unwrap();
    assert_eq!(
        backup::write_backup_file(&rec_root, "pre/0.bin", "t", b"x").unwrap(),
        b"x"
    );
    // what C3 makes itself is private whatever the umask says
    std::fs::remove_dir_all(&bkp).unwrap();
    backup::ensure_clean_backup_storage_for_apply(&rec_root).unwrap();
    assert_eq!((mode(&bkp), mode(&pre)), (0o700, 0o700));
    drop(rec_root);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn f27_8_an_exchanged_runtime_directory_is_found_before_the_launch() {
    let fx = Fx::new("rtspawn");
    let row = fx.row("01-r");
    fx.register(&row);
    let home = fx.open_rt(&row, "mimo-home").unwrap();
    let captures = open_capture_root(&key(&fx, &row)).unwrap();
    verify_private_run_runtime_roots(&key(&fx, &row), &[&home, &captures]).unwrap();

    let at = home.path().to_path_buf();
    let aside = at.with_file_name("mimo-home-aside");
    let moved = std::fs::rename(&at, &aside);
    if cfg!(windows) {
        // the open handle does not let the name go at all
        assert!(moved.is_err());
        verify_private_run_runtime_roots(&key(&fx, &row), &[&home]).unwrap();
        return;
    }
    moved.unwrap();
    let err = verify_private_run_runtime_roots(&key(&fx, &row), &[&captures, &home]).unwrap_err();
    assert!(err.contains("cannot be used"), "{err}");
    std::fs::create_dir(&at).unwrap();
    let err = verify_private_run_runtime_roots(&key(&fx, &row), &[&captures, &home]).unwrap_err();
    assert!(err.contains("not the private runtime directory"), "{err}");
    // Even a ledger that was brought in line with the new directory does not make it the one the
    // launch was prepared with.
    let new_id = TrustedDirId::of(Root::open(&at).unwrap().dir()).unwrap();
    fx.edit("01-r", |r| {
        r.runtime_dirs.subs.insert("mimo-home".into(), new_id);
    });
    let err = verify_private_run_runtime_roots(&key(&fx, &row), &[&home]).unwrap_err();
    assert!(
        err.contains("exchanged after the launch was prepared"),
        "{err}"
    );
    verify_private_run_runtime_roots(&key(&fx, &row), &[&captures]).unwrap();
}

#[test]
fn f27_11_a_history_the_ledger_does_not_know_is_never_continued() {
    let fx = Fx::new("events");
    let row = fx.row("01-r");
    fx.register(&row);
    let rec = public_record(&fx, &row, "running", None);
    let k = key(&fx, &row);
    let file = rec.path().join("events.jsonl");
    let now = || std::fs::read_to_string(&file).unwrap();

    // a stream before the first attempt is nobody's
    std::fs::write(&file, "{\"planted\":1}\n").unwrap();
    let err = append_attempt(&k, &rec, None, b"{\"a\":1}\n").unwrap_err();
    assert!(err.contains("the ledger knows of none"), "{err}");
    assert_eq!(now(), "{\"planted\":1}\n");
    std::fs::remove_file(&file).unwrap();

    assert_eq!(
        append_attempt(&k, &rec, None, b"{\"a\":1}\n").unwrap(),
        "{\"a\":1}\n"
    );
    assert_eq!(fx.load("01-r").events_digests.len(), 1);
    let two = append_attempt(&k, &rec, Some(1), b"{\"b\":2}\n\n").unwrap();
    assert!(two.starts_with("{\"a\":1}\n{\"type\":\"c3\",\"subtype\":\"resume\",\"n\":1,"));
    assert!(two.ends_with("}\n{\"b\":2}\n"), "{two}");
    assert_eq!(now(), two);
    assert_eq!(
        read_history(&k, &rec).unwrap().as_deref(),
        Some(two.as_bytes())
    );

    // edited in place, replaced, and removed
    std::fs::write(&file, two.replace("\"a\":1", "\"a\":9")).unwrap();
    let err = append_attempt(&k, &rec, Some(2), b"{}\n").unwrap_err();
    assert!(err.contains("not the stream C3 wrote"), "{err}");
    assert!(now().contains("\"a\":9"), "left as it is");
    std::fs::remove_file(&file).unwrap();
    let err = read_history(&k, &rec).unwrap_err();
    assert!(err.contains("is gone"), "{err}");

    // While the stream is being replaced the ledger has the digest of both versions: an interruption
    // on either side of the publication leaves a stream that is still known.
    std::fs::write(&file, &two).unwrap();
    let three = append_attempt(&k, &rec, Some(2), b"{\"c\":3}\n").unwrap();
    let sha = |s: &str| c3_core::sha256_hex(s.as_bytes());
    assert_eq!(fx.load("01-r").events_digests, [sha(&three)]);
    for left_behind in [&two, &three] {
        fx.edit("01-r", |r| r.events_digests = vec![sha(&two), sha(&three)]);
        std::fs::write(&file, left_behind).unwrap();
        assert_eq!(
            read_history(&k, &rec).unwrap().as_deref(),
            Some(left_behind.as_bytes())
        );
        append_attempt(&k, &rec, Some(3), b"{}\n").unwrap();
        assert_eq!(fx.load("01-r").events_digests.len(), 1);
    }
}

#[test]
fn f27_11_a_linked_history_is_refused() {
    let fx = Fx::new("evlink");
    let row = fx.row("01-r");
    fx.register(&row);
    let rec = public_record(&fx, &row, "running", None);
    let k = key(&fx, &row);
    append_attempt(&k, &rec, None, b"{\"a\":1}\n").unwrap();
    std::fs::hard_link(
        rec.path().join("events.jsonl"),
        rec.path().join("second-name"),
    )
    .unwrap();
    let err = read_history(&k, &rec).unwrap_err();
    assert!(err.contains("hard-linked"), "{err}");
}

/// The output of a worker whose coordinator died lies in the private storage; before that storage
/// goes, the record gets a copy to read (`F27-10`).
#[test]
fn f27_10_the_output_of_an_interrupted_worker_is_kept_for_reading() {
    crate::pack::redact::install_for_this_test(&[], "");
    for discard_at_once in [false, true] {
        let fx = Fx::new("captures");
        let mut row = fx.row("01-r");
        row.outcome = "launching".into();
        fx.register(&row);
        let rec = public_record(&fx, &row, "running", Some(DEAD_PID));
        let captures = open_capture_root(&key(&fx, &row)).unwrap();
        let name = ".events-resume-0.jsonl";
        std::fs::write(captures.path().join(name), "{\"half\":").unwrap();
        // a name that is taken in the record stays what it is
        std::fs::write(captures.path().join(".stderr-resume-0"), "warn").unwrap();
        std::fs::write(rec.path().join(".stderr-resume-0"), "somebody's").unwrap();
        drop(captures);
        if discard_at_once {
            fx.edit("01-r", |r| r.outcome = "died".into());
        } else {
            reconcile_run(&fx.repo, &fx.collab, TASK, "01-r", true).unwrap();
        }
        let at = rec.path().to_path_buf();
        drop(rec);
        discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").unwrap();
        assert!(!fx.gen_dir(&row).exists());
        let read = |n: &str| std::fs::read_to_string(at.join(n)).unwrap();
        assert_eq!(read(name), "{\"half\":");
        assert_eq!(read(".stderr-resume-0"), "somebody's");
        assert!(std::fs::read_dir(&at)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .any(|n| n != ".stderr-resume-0"
                && n.contains(".stderr-resume-0")
                && read(&n) == "warn"));
        assert!(!at.join("events.jsonl").exists(), "it is no history");
    }
}

#[test]
fn f27_12_the_postimages_of_a_journal_are_all_there_or_all_cleared() {
    let entry = |n: usize| TrustedTxEntry {
        path: format!("f{n}.txt"),
        kind: "modified".into(),
        pre_live_hash: "h1".into(),
        pre_live_fp: "sha256:aa:mode:0644".into(),
        intended_post_hash: "h2".into(),
        intended_post_fp: "sha256:bb:mode:0644".into(),
        post_live_hash: "h2".into(),
        post_live_fp: "sha256:bb:mode:0644".into(),
        backup_rel: Some(format!("pre/{n}.bin")),
        backup_sha256: "cc".into(),
        pre_mode: None,
        post_mode: None,
        delete_stage_name: None,
    };
    let plan = |phase: &str| TrustedTxPlan {
        collab_id: "repo:.collab".into(),
        task: TASK.into(),
        run_id: "01-r".into(),
        generation: "genr11plan".into(),
        tmp_nonce: "r11nonce".into(),
        base_head: "head".into(),
        phase: phase.into(),
        entries: vec![entry(0), entry(1), entry(2)],
    };
    let check = |j: &ApplyJournal, p: &TrustedTxPlan| {
        validate_journal_against_plan(j, Some(p), TASK, "01-r", "genr11plan", "head")
    };
    for state in ["applied", "reverting", "reverted"] {
        let p = plan(state);
        check(&journal_of_plan(&p, state, true), &p).unwrap();
        // `reverting`/`reverted` journals of a revert of an interrupted apply have none at all
        assert_eq!(
            check(&journal_of_plan(&p, state, false), &p).is_ok(),
            state != "applied",
            "{state}"
        );
        // every mixture of the two is neither
        for mask in 1..7usize {
            let mut j = journal_of_plan(&p, state, true);
            for (n, e) in j.entries.iter_mut().enumerate() {
                if mask & (1 << n) != 0 {
                    e.post_live_hash.clear();
                    e.post_live_fp.clear();
                }
            }
            assert!(check(&j, &p).is_err(), "{state} {mask:03b}");
        }
    }
    for state in ["applying", "rolled_back"] {
        let p = plan(state);
        check(&journal_of_plan(&p, state, false), &p).unwrap();
        let mut j = journal_of_plan(&p, state, false);
        j.entries[1].post_live_hash = "h2".into();
        j.entries[1].post_live_fp = "sha256:bb:mode:0644".into();
        assert!(check(&j, &p).is_err(), "{state}");
    }
}

#[test]
fn f27_13_a_public_record_that_could_not_be_written_is_caught_up_on() {
    let fx = Fx::new("sync");
    let mut row = fx.row("01-r");
    row.outcome = "launching".into();
    fx.register(&row);
    let rec = public_record(&fx, &row, "running", Some(DEAD_PID));
    let run_json = rec.path().join("run.json");
    let good = std::fs::read(&run_json).unwrap();
    let reconcile = || reconcile_run(&fx.repo, &fx.collab, TASK, "01-r", true);
    {
        // between the two writes the public record becomes unreadable
        let _g = set_thread_hook(
            contain::RACE_HOOK,
            &format!("work-reconcile-closed|write:{}|{{", run_json.display()),
        );
        let err = reconcile().unwrap_err();
        assert!(err.contains("is closed, but its run.json"), "{err}");
    }
    let closed = fx.load("01-r");
    assert!(closed.outcome == "died" && closed.public_sync_pending);
    let err = reconcile().unwrap_err();
    assert!(err.contains("still is not"), "{err}");
    assert!(fx.load("01-r").public_sync_pending, "still owed");

    std::fs::write(&run_json, &good).unwrap();
    assert_eq!(public_status(&rec), "running");
    assert_eq!(reconcile().unwrap(), Reconciled::PublicRecordSynced);
    assert_eq!(public_status(&rec), "died");
    assert!(!fx.load("01-r").public_sync_pending);
    // it is done once: a finished run has nothing to reconcile
    let err = reconcile().unwrap_err();
    assert!(err.contains("nothing to reconcile"), "{err}");

    // A record that was discarded in between keeps its closing state.
    fx.edit("01-r", |r| r.public_sync_pending = true);
    discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").unwrap();
    let end = std::fs::read(&run_json).unwrap();
    let _ = reconcile();
    assert_eq!(std::fs::read(&run_json).unwrap(), end);
}
