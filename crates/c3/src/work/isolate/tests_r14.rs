//! Unit tests of the leftovers of the worker waves (2026-12-30): the output of a failed worker, records
//! rebuilt or completed from the ledger, and what C3's own check does to the worktree.

use super::tests_r10::{Fx, DEAD_PID, DEAD_START, TASK};
use super::tests_r11::{key, public_record};
use super::*;
use crate::work::record::{write_record, write_record_in, CheckRecord};
use c3_core::test_hooks::set_thread_hook;

const OUT: &str = ".events-resume-0.jsonl";

/// A run in the live checkout whose worker wrote `half` before its coordinator died.
fn interrupted(fx: &Fx, run: &str) -> (TrustedRunRecord, PathBuf) {
    let mut row = fx.row(run);
    row.isolated = false;
    row.base_head.clear();
    row.outcome = "running".into();
    row.active_child_pid = Some(DEAD_PID);
    row.active_child_start = DEAD_START.into();
    fx.register(&row);
    let captures = open_capture_root(&key(fx, &row)).unwrap();
    let file = captures.path().join(OUT);
    std::fs::write(&file, "half").unwrap();
    (row, file)
}

fn reconcile(fx: &Fx, run: &str) -> Result<Reconciled, String> {
    reconcile_run(&fx.repo, &fx.collab, TASK, run, false)
}

fn close(fx: &Fx, row: &TrustedRunRecord, outcome: &str, facts: EndFacts<'_>) {
    update_trusted_run_verification(
        &fx.repo,
        &fx.collab,
        TASK,
        &row.run_id,
        &row.generation,
        outcome,
        false,
        None,
        None,
        Vec::new(),
        BTreeMap::new(),
        facts.check.map(|c| c.passed),
        TamperSeen::default(),
        Vec::new(),
        facts,
    )
    .unwrap();
}

/// (@909 a) The write that closes the run carries the owed copy itself: the originals stay although the
/// ledger did not know of it before.
#[test]
fn the_closing_write_keeps_output_that_was_not_copied() {
    let fx = Fx::new("closeowed");
    let (row, original) = interrupted(&fx, "01-r");
    assert!(keep_captures_of_failed_attempt(&key(&fx, &row), None));
    // as if that write had failed too
    fx.edit("01-r", |r| r.captures_owed = false);
    let owed = EndFacts {
        captures_owed: true,
        ..Default::default()
    };
    close(&fx, &row, "artifact_error", owed);
    let end = fx.load("01-r");
    assert!(original.exists() && end.captures_owed && end.lifecycle == "live_terminal");
}

/// (@909 b) A storage that cannot be read is not an empty one: the debt stays.
#[cfg(unix)]
#[test]
fn output_that_cannot_be_looked_at_stays_owed() {
    crate::pack::redact::install_for_this_test(&[], "");
    use std::os::unix::fs::PermissionsExt;
    let fx = Fx::new("unreadable");
    let (row, original) = interrupted(&fx, "01-r");
    let owed = EndFacts {
        captures_owed: true,
        ..Default::default()
    };
    close(&fx, &row, "artifact_error", owed);
    let dir = original.parent().unwrap().to_path_buf();
    let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    if std::fs::read_dir(&dir).is_ok() {
        return; // root reads everything
    }
    let refused = reconcile(&fx, "01-r");
    mode(0o700);
    assert!(refused.unwrap_err().contains("is kept"));
    assert!(fx.load("01-r").captures_owed && original.exists());
    assert_eq!(reconcile(&fx, "01-r").unwrap(), Reconciled::RuntimeRetired);
}

/// (@909 c, d) Nothing is copied into another run's record; a copy that succeeds clears the debt in the
/// same call.
#[test]
fn reconcile_copies_into_its_own_record_and_settles_the_debt_at_once() {
    crate::pack::redact::install_for_this_test(&[], "");
    let fx = Fx::new("foreignrec");
    let (row, original) = interrupted(&fx, "01-r");
    fx.edit("01-r", |r| r.captures_owed = true);
    let mut other = row.clone();
    other.generation = "another-generation".into();
    let rec = public_record(&fx, &other, "running", Some(DEAD_PID));
    // the run is closed in the ledger, its output stays owed until its own record is back
    let err = reconcile(&fx, "01-r").unwrap_err();
    assert!(err.starts_with("work run 01-r is closed, but"), "{err}");
    assert!(original.exists() && !rec.path().join(OUT).exists());
    let closed = fx.load("01-r");
    assert!(closed.captures_owed && closed.outcome == "died");
    reconcile(&fx, "01-r").unwrap_err();
    assert!(original.exists());
    let rec = public_record(&fx, &row, "running", Some(DEAD_PID));
    assert_eq!(reconcile(&fx, "01-r").unwrap(), Reconciled::RuntimeRetired);
    assert_eq!(std::fs::read(rec.path().join(OUT)).unwrap(), b"half");
    let end = fx.load("01-r");
    assert!(!end.captures_owed && end.cleanup_complete && !end.ended.is_empty());
    assert!(!fx.gen_dir(&row).exists());
}

/// (@909 e) The copy counts only when its name still leads to the file C3 wrote.
#[test]
fn a_copy_whose_name_was_taken_is_no_copy() {
    crate::pack::redact::install_for_this_test(&[], "");
    let fx = Fx::new("copytaken");
    let (row, original) = interrupted(&fx, "01-r");
    let rec = public_record(&fx, &row, "running", Some(DEAD_PID));
    let copy = rec.path().join(OUT);
    let err = {
        let _g = set_thread_hook(
            contain::RACE_HOOK,
            &format!("work-copy-written|replace:{}|other", copy.display()),
        );
        reconcile(&fx, "01-r").unwrap_err()
    };
    assert!(err.contains("is not the copy C3 wrote"), "{err}");
    assert!(original.exists());
    assert_eq!(std::fs::read(&copy).unwrap(), b"other", "it is not C3's");
}

/// (@909 f) A discard that cannot take the worktree has copied nothing.
#[test]
fn a_discard_checks_the_worktree_before_it_copies() {
    let fx = Fx::new("discardorder");
    let mut row = fx.row("01-r");
    row.outcome = "died".into();
    row.worktree_path = std::fs::canonicalize(&fx.repo)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    fx.register(&row);
    let rec = public_record(&fx, &row, "died", Some(DEAD_PID));
    let mut public = read_record_for_root(&rec, TASK, "01-r").unwrap().unwrap();
    public.worktree_path = row.worktree_path.clone();
    write_record_in(rec.dir(), rec.path(), &public).unwrap();
    let captures = open_capture_root(&key(&fx, &row)).unwrap();
    std::fs::write(captures.path().join(OUT), "half").unwrap();
    discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").unwrap_err();
    assert!(!rec.path().join(OUT).exists());
    assert_eq!(fx.load("01-r").lifecycle, "active");
}

/// (@918) A record rebuilt from the ledger has the check's own result and the end of the run, and the
/// arena part the kind of the task.
#[test]
fn a_rebuilt_record_judges_like_the_lost_one() {
    let fx = Fx::new("rebuilt");
    let mut row = fx.row("01-r");
    row.outcome = "running".into();
    row.tampered = true;
    row.task_kind = "bugfix".into();
    fx.register(&row);
    let check = CheckRecord {
        exit_code: Some(0),
        stop_reason: "tampered".into(),
        ..Default::default()
    };
    let facts = EndFacts {
        check: Some(&check),
        ..Default::default()
    };
    close(&fx, &row, "check_failed", facts);
    fx.edit("01-r", |r| r.ended = "2026-10-01T00:00:00+00:00".into());
    let rec = discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").unwrap();
    assert_eq!(rec.check, Some(check));
    assert_eq!(rec.ended.as_deref(), Some("2026-10-01T00:00:00+00:00"));
    assert_eq!(rec.arena.unwrap().task_kind, "bugfix");

    // a reconciled death whose run.json is there: the kind comes from it
    let mut dead = RunRecord {
        task_kind: "docs".into(),
        ..Default::default()
    };
    mark_arena_discarded(&mut dead, "operator");
    assert_eq!(dead.arena.unwrap().task_kind, "docs");
}

/// (@926) The ledger says `done`, `run.json` and the eligibility are missing: `--reconcile` writes them,
/// not while the coordinator lives, and not twice.
#[test]
fn a_finished_run_whose_last_writes_are_missing_is_completed() {
    let fx = Fx::new("complete");
    let mut row = fx.row("01-r");
    row.outcome = "done".into();
    row.verified_files = vec!["a.txt".into()];
    row.ended = "2026-12-01T00:00:00+00:00".into();
    fx.register(&row);
    let rec = public_record(&fx, &row, "running", Some(DEAD_PID));
    let (me, start) = super::super::record::self_owner();
    fx.edit("01-r", |r| (r.owner_pid, r.owner_start) = (Some(me), start));
    let err = reconcile(&fx, "01-r").unwrap_err();
    assert!(err.contains("is still running"), "{err}");
    fx.edit("01-r", |r| {
        (r.owner_pid, r.owner_start) = (Some(DEAD_PID), DEAD_START.into())
    });
    assert_eq!(reconcile(&fx, "01-r").unwrap(), Reconciled::Completed);
    let public = read_record_for_root(&rec, TASK, "01-r").unwrap().unwrap();
    assert_eq!(public.status, "done");
    assert_eq!(public.files_changed, ["a.txt"]);
    assert_eq!(public.ended.as_deref(), Some("2026-12-01T00:00:00+00:00"));
    assert!(fx.load("01-r").apply_eligible);
    assert!(reconcile(&fx, "01-r")
        .unwrap_err()
        .contains("nothing to reconcile"));

    // one whose check did not pass is not made eligible
    let mut red = fx.row("02-r");
    red.outcome = "done".into();
    red.check_cmd = "true".into();
    red.check_passed = Some(false);
    fx.register(&red);
    public_record(&fx, &red, "running", Some(DEAD_PID));
    reconcile(&fx, "02-r").unwrap_err();
    assert!(!fx.load("02-r").apply_eligible);
}

/// (@928) A file only the check made is not the worker's while it is as the check left it.
#[test]
fn what_the_check_left_is_not_a_change_of_the_workers() {
    let fx = Fx::new("checkleft");
    let base = resolve_commit(&fx.repo, "HEAD").unwrap();
    let root = Root::open(&fx.repo).unwrap();
    let none = BTreeMap::new();
    let changed = |left: &BTreeMap<String, String>| {
        compute_isolated_changed(
            &root, &fx.repo, &base, &none, &none, left, &fx.collab, &fx.repo,
        )
        .unwrap()
    };
    std::fs::write(fx.repo.join("cache.bin"), "1").unwrap();
    let (files, _, left) = changed(&none);
    assert_eq!(files, ["cache.bin"]);
    std::fs::write(fx.repo.join("a.txt"), "two\n").unwrap();
    assert_eq!(changed(&left).0, ["a.txt"]);
    std::fs::write(fx.repo.join("cache.bin"), "2").unwrap();
    assert_eq!(changed(&left).0, ["a.txt", "cache.bin"]);
}

/// (@927, Astra 8 and 9) Where git does not look, a path is compared by what is on disk: existence,
/// content, mode - also when it was hidden before the worker, and a link or a file that cannot be read
/// is never equal.
#[test]
fn what_git_does_not_report_is_named() {
    let fx = Fx::new("unseen");
    let git = |args: &[&str]| {
        let mut c = std::process::Command::new("git");
        let done = c.arg("-C").arg(&fx.repo).args(args).status().unwrap();
        assert!(done.success(), "{args:?}");
    };
    let root = Root::open(&fx.repo).unwrap();
    git(&["config", "core.fileMode", "false"]);
    let state = || UnseenState::read(&root, None).unwrap();
    let before = state();
    let since = |b: &UnseenState, reported: &[String]| b.changes(&root, reported).unwrap().0;
    assert!(since(&before, &[]).is_empty());
    git(&["update-index", "--assume-unchanged", "a.txt"]);
    git(&["update-index", "--skip-worktree", "empty.txt"]);
    assert_eq!(
        since(&before, &[]),
        ["`a.txt`: assume-unchanged", "`empty.txt`: skip-worktree"]
    );
    assert_eq!(
        since(&before, &["a.txt".into()]).len(),
        2,
        "reported or not, it is hidden now"
    );

    // hidden before the worker already
    let hidden = state();
    let a = fx.repo.join("a.txt");
    let text = std::fs::read(&a).unwrap();
    assert!(since(&hidden, &[]).is_empty());
    std::fs::write(&a, "hidden").unwrap();
    let changed = ["`a.txt`: assume-unchanged, changed on disk"];
    assert_eq!(since(&hidden, &[]), changed);
    std::fs::remove_file(&a).unwrap();
    assert_eq!(
        since(&hidden, &[]),
        ["`a.txt`: assume-unchanged, removed on disk"]
    );
    std::fs::create_dir(&a).unwrap();
    std::fs::write(a.join("x"), "").unwrap();
    assert!(since(&hidden, &[])[0].contains("a directory with something in it"));
    assert_eq!(since(&state(), &[]).len(), 1, "unknown is not equal");
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::write(&a, &text).unwrap();
    // what the check does itself is not the worker's; what was different before it stays so
    let (words, found) = hidden.changes(&root, &[]).unwrap();
    assert!(words.is_empty(), "{words:?}");
    std::fs::write(&a, "by the check").unwrap();
    let (next, hid) = hidden.after_check(&root, &found).unwrap();
    assert!(since(&next, &[]).is_empty() && hid.is_empty());
    let (_, found) = hidden.changes(&root, &[]).unwrap();
    let (next, _) = hidden.after_check(&root, &found).unwrap();
    assert_eq!(since(&next, &[]), changed);
    // hidden by the check: named after that run, and for good, also when the mark is gone again
    let (_, found) = before.changes(&root, &[]).unwrap();
    git(&["update-index", "--no-assume-unchanged", "a.txt"]);
    git(&["update-index", "--no-skip-worktree", "empty.txt"]);
    let (_, clean) = before.changes(&root, &["a.txt".into()]).unwrap();
    git(&["update-index", "--assume-unchanged", "a.txt"]);
    let (next, hid) = before.after_check(&root, &clean).unwrap();
    assert_eq!(hid, ["`a.txt`: assume-unchanged"]);
    git(&["update-index", "--no-assume-unchanged", "a.txt"]);
    let for_good = ["`a.txt`: was hidden from git for a while"];
    assert_eq!(since(&next, &["a.txt".into()]), for_good);
    assert_eq!(next.newly_hidden(&root).unwrap(), for_good);
    assert_eq!(before.after_check(&root, &found).unwrap().1.len(), 2);
    git(&["update-index", "--assume-unchanged", "a.txt"]);
    git(&["update-index", "--skip-worktree", "empty.txt"]);
    // the flag alone was taken away: git reports the content now, or there is nothing to report
    std::fs::write(&a, &text).unwrap();
    git(&["update-index", "--no-assume-unchanged", "a.txt"]);
    assert!(since(&hidden, &[]).is_empty());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |m| std::fs::set_permissions(&a, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o755);
        assert_eq!(since(&before, &["empty.txt".into()]).len(), 2);
        let executable = state();
        mode(0o655);
        assert_eq!(since(&executable, &[]), ["`a.txt`: mode 0655 on disk"]);
        // a file too big to compare, hidden before and after
        let big = std::fs::File::create(fx.repo.join("empty.txt")).unwrap();
        big.set_len((64 << 20) + 1).unwrap();
        assert!(since(&state(), &[])[0].contains("too big to compare"));
    }
}

/// Astra 8: too many hidden paths are not compared, and that is no proof.
#[test]
fn too_many_hidden_paths_prove_nothing() {
    use std::io::Write;
    let fx = Fx::new("unseenmany");
    let feed = |args: &[&str], text: String| {
        let mut c = std::process::Command::new("git");
        c.arg("-C").arg(&fx.repo).args(args);
        let mut child = c.stdin(std::process::Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(text.as_bytes()).unwrap();
        drop(stdin);
        assert!(child.wait().unwrap().success(), "{args:?}");
    };
    let blob = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";
    let names: Vec<String> = (0..10_001).map(|n| format!("many/{n}")).collect();
    let entries: String = names
        .iter()
        .map(|n| format!("100644 {blob}\t{n}\n"))
        .collect();
    feed(&["update-index", "--index-info"], entries);
    feed(
        &["update-index", "--skip-worktree", "--stdin"],
        names.join("\n") + "\n",
    );
    let root = Root::open(&fx.repo).unwrap();
    let state = UnseenState::read(&root, None).unwrap();
    let words = state.changes(&root, &[]).unwrap().0;
    assert!(words[0].contains("too many to compare"), "{words:?}");
}

/// The public record of another run under the id of `row`.
fn foreign_record(fx: &Fx, row: &TrustedRunRecord) -> (Root, Vec<u8>) {
    let mut other = row.clone();
    other.generation = "another-generation".into();
    let rec = public_record(fx, &other, "running", Some(DEAD_PID));
    let bytes = std::fs::read(rec.path().join("run.json")).unwrap();
    (rec, bytes)
}

/// Astra 10: a `run.json` of another run is left as it is by every command that closes or changes the
/// ledger's run, and the ledger's row is closed all the same.
#[test]
fn the_record_of_another_run_is_never_written() {
    crate::pack::redact::install_for_this_test(&[], "");
    let fx = Fx::new("foreignleft");
    let there = |rec: &Root| std::fs::read(rec.path().join("run.json")).unwrap();
    for (run, isolated) in [("01-r", true), ("02-r", false)] {
        let mut row = fx.row(run);
        row.outcome = "running".into();
        row.isolated = isolated;
        row.active_child_pid = Some(DEAD_PID);
        row.active_child_start = DEAD_START.into();
        fx.register(&row);
        let (rec, bytes) = foreign_record(&fx, &row);
        assert_eq!(reconcile(&fx, run).unwrap(), Reconciled::Closed);
        let end = fx.load(run);
        assert_eq!(
            (end.outcome.as_str(), end.public_sync_pending),
            ("died", false)
        );
        assert_eq!(there(&rec), bytes, "{run}: reconcile");
        // the sync that is still owed from an earlier close
        fx.edit(run, |r| r.public_sync_pending = true);
        assert_eq!(reconcile(&fx, run).unwrap(), Reconciled::ForeignRecordLeft);
        assert!(!fx.load(run).public_sync_pending);
        assert_eq!(there(&rec), bytes, "{run}: the owed sync");
    }
    let rec = |run: &str| Root::open(&fx.collab.join(TASK).join("work").join(run)).unwrap();
    // discard: whatever the foreign record says of itself
    for isolated in [true, false] {
        let run = if isolated { "03-r" } else { "04-r" };
        let mut row = fx.row(run);
        row.outcome = "died".into();
        fx.register(&row);
        row.isolated = isolated;
        let (_, bytes) = foreign_record(&fx, &row);
        discard_run(&fx.repo, &fx.collab, TASK, run, "operator").unwrap();
        assert_eq!(fx.load(run).lifecycle, "discarded");
        assert_eq!(there(&rec(run)), bytes, "{run}: discard");
    }
    // the writers of a displayed record and of a mark ask the ledger too
    let ledger = LedgerGenerations::read(&fx.repo, &fx.collab);
    let work = fx.collab.join(TASK).join("work");
    let shown = crate::work::record::read_for_display(&work, rec("01-r").path(), &ledger)
        .unwrap()
        .unwrap();
    assert_eq!(shown.status, "died");
    assert!(
        shown.error.contains("belongs to another run"),
        "{}",
        shown.error
    );
    let bytes = there(&rec("01-r"));
    mark_run(&fx.repo, &fx.collab, TASK, "01-r", "useful", "good").unwrap_err();
    assert_eq!(there(&rec("01-r")), bytes);

    // and the one `c3 finish` notes the survival of a run's files with
    let survived = |row: &TrustedRunRecord| {
        let rec = public_record(&fx, row, "done", None);
        let mut public = read_record_for_root(&rec, TASK, &row.run_id)
            .unwrap()
            .unwrap();
        public.files_changed = vec!["a.txt".into()];
        public.apply_state = "applied".into();
        public.arena = Some(Default::default());
        write_record(rec.path(), &public).unwrap();
        crate::work::record::record_finish_survival(&fx.repo, &fx.collab, &["a.txt".into()], &[]);
        let public = read_record_for_root(&rec, TASK, &row.run_id)
            .unwrap()
            .unwrap();
        public.arena.unwrap().survived_to_finish
    };
    let mut row = fx.row("05-r");
    fx.register(&row);
    assert_eq!(survived(&row), Some(true));
    row.generation = "another-generation".into();
    assert_eq!(survived(&row), None);
}

/// Astra 10: the one rule at the write itself: a placeholder and the own record are written, another
/// run's is not - also when it takes the place at the last moment.
#[test]
fn a_record_is_written_only_by_its_own_generation() {
    use crate::work::record::write_own_record;
    let fx = Fx::new("ownrecord");
    let row = fx.row("01-r");
    let rec = public_record(&fx, &row, "running", None);
    let mut own = read_record_for_root(&rec, TASK, "01-r").unwrap().unwrap();
    let write = |own: &RunRecord, g: &str| write_own_record_in(rec.dir(), rec.path(), own, g);
    write(&own, &row.generation).unwrap();
    write(&own, "another-generation").unwrap_err();
    own.generation.clear();
    let err = write(&own, "").unwrap_err();
    assert!(err.contains("belongs to another run"), "{err}");
    write_own_record(rec.path(), &own, "").unwrap_err();
    write_record(rec.path(), &own).unwrap();
    own.generation = row.generation.clone();
    write(&own, &row.generation).unwrap();
    let mut other = own.clone();
    other.generation = "another-generation".into();
    let file = rec.path().join("run.json");
    let text = String::from_utf8(other.to_bytes().unwrap()).unwrap();
    std::fs::write(&file, &text).unwrap();
    write(&own, &row.generation).unwrap_err();
    write_own_record(rec.path(), &own, &row.generation).unwrap_err();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

/// Astra's second pass, 4: another run's record that arrives after the last look is not lost: where ours
/// was, it is kept beside; where none was, it stays and the write is refused. One that is no JSON is
/// kept beside too. Without an atomic exchange the record is written all the same.
#[test]
fn a_record_that_arrives_during_the_write_is_kept() {
    let fx = Fx::new("arrives");
    let row = fx.row("01-r");
    let rec = public_record(&fx, &row, "running", None);
    let own = read_record_for_root(&rec, TASK, "01-r").unwrap().unwrap();
    let mut other = own.clone();
    other.generation = "another-generation".into();
    let file = rec.path().join("run.json");
    let foreign = serde_json::to_string(&other).unwrap(); // one line, for the hook
    let write = || write_own_record_in(rec.dir(), rec.path(), &own, &row.generation);
    let there = || std::fs::read_to_string(&file).unwrap();
    let ours = there();
    let beside = || -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(rec.path())
            .unwrap()
            .map(|x| x.unwrap().path())
            .filter(|p| *p != file)
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect();
        all.sort();
        all
    };
    let arriving = || {
        let hook = format!("work-record-verified|write:{}|{foreign}", file.display());
        set_thread_hook(contain::RACE_HOOK, &hook)
    };
    write().unwrap();
    assert!(beside().is_empty(), "its own version is no leftover");
    {
        let _g = arriving();
        write().unwrap();
    }
    assert_eq!((there(), beside()), (ours.clone(), vec![foreign.clone()]));
    std::fs::remove_file(&file).unwrap();
    {
        let _g = arriving();
        let err = write().unwrap_err();
        assert!(err.contains("belongs to another run"), "{err}");
    }
    assert_eq!(
        (there(), beside()),
        (foreign.clone(), vec![foreign.clone()])
    );
    std::fs::write(&file, "half a rec").unwrap();
    write().unwrap();
    assert_eq!(there(), ours);
    assert!(beside().contains(&"half a rec".to_string()));
    {
        let _g = set_thread_hook(contain::NO_EXCHANGE_HOOK, "1");
        write().unwrap();
    }
    assert_eq!((there(), beside().len()), (ours, 2));
}

/// Astra's second pass, 3: a `run.json` that is there and cannot be read is not absent; both writers leave
/// it, and it stays as it was.
#[cfg(unix)]
#[test]
fn a_record_that_cannot_be_read_is_not_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Fx::new("recunread");
    let row = fx.row("01-r");
    let rec = public_record(&fx, &row, "running", None);
    let own = read_record_for_root(&rec, TASK, "01-r").unwrap().unwrap();
    let file = rec.path().join("run.json");
    let text = std::fs::read(&file).unwrap();
    let mode = |m| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    if std::fs::read(&file).is_ok() {
        return; // root reads everything
    }
    let g = &row.generation;
    let tried = [
        write_own_record_in(rec.dir(), rec.path(), &own, g),
        crate::work::record::write_own_record(rec.path(), &own, g),
    ];
    let still = std::fs::read(&file).is_err();
    mode(0o600);
    for t in tried {
        let err = t.unwrap_err();
        assert!(err.contains("could not be read"), "{err}");
    }
    assert!(still);
    assert_eq!(std::fs::read(&file).unwrap(), text);
}
