//! Unit tests of the leftovers of the worker waves (2026-12-30): the output of a failed worker, records
//! rebuilt or completed from the ledger, and what C3's own check does to the worktree.

use super::tests_r10::{Fx, DEAD_PID, DEAD_START, TASK};
use super::tests_r11::{key, public_record};
use super::*;
use crate::work::record::CheckRecord;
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
/// same call that closes the run.
#[test]
fn reconcile_copies_into_its_own_record_and_settles_the_debt_at_once() {
    crate::pack::redact::install_for_this_test(&[], "");
    let fx = Fx::new("foreignrec");
    let (row, original) = interrupted(&fx, "01-r");
    fx.edit("01-r", |r| r.captures_owed = true);
    let mut other = row.clone();
    other.generation = "another-generation".into();
    let rec = public_record(&fx, &other, "running", Some(DEAD_PID));
    let err = reconcile(&fx, "01-r").unwrap_err();
    assert!(err.contains("is another run's"), "{err}");
    assert!(original.exists() && !rec.path().join(OUT).exists());
    let rec = public_record(&fx, &row, "running", Some(DEAD_PID));
    assert_eq!(reconcile(&fx, "01-r").unwrap(), Reconciled::Closed);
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

/// (@927) What git does not report is found: a flag that hides a file, and - with
/// `core.fileMode=false` - an executable bit.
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
    let before = unseen_state(&root).unwrap();
    assert!(before.is_empty(), "{before:?}");
    let now = |reported: &[String]| unseen_changes(&root, Some(&before), reported).unwrap();
    git(&["update-index", "--assume-unchanged", "a.txt"]);
    git(&["update-index", "--skip-worktree", "empty.txt"]);
    assert_eq!(
        now(&[]),
        ["`a.txt`: assume-unchanged", "`empty.txt`: skip-worktree"]
    );
    assert_eq!(now(&["a.txt".into()]).len(), 1, "one git reports is seen");
    assert!(unseen_changes(&root, None, &[]).unwrap().is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        git(&["update-index", "--no-assume-unchanged", "a.txt"]);
        let x = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(fx.repo.join("a.txt"), x).unwrap();
        assert!(now(&[])[0].starts_with("`a.txt`: executable on disk"));
    }
}
