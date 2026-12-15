//! Unit tests of the Round-13 remediation (`F33-1`, `F33-2`).

use super::events::append_attempt;
use super::tests_r10::{Fx, DEAD_PID, DEAD_START, TASK};
use super::tests_r11::{key, public_record};
use super::*;
use c3_core::test_hooks::set_thread_hook;

/// C3 dies between the spawn of a self-fix worker and the ledger write that names it. The row still
/// has the pid of the turn before, whose process is gone: that says nothing about the new one.
#[test]
fn f33_1_the_worker_of_the_turn_before_proves_nothing_about_the_next() {
    let fx = Fx::new("selffixpid");
    let mut row = fx.row("01-r");
    row.outcome = "running".into();
    row.attempt = 1;
    row.active_child_pid = Some(DEAD_PID);
    row.active_child_start = DEAD_START.into();
    fx.register(&row);
    let (me, start) = (i64::from(std::process::id()), String::new());
    let gen = row.generation.clone();
    {
        let lock = repo_mutation_lock(&fx.repo).unwrap();
        let (repo, collab, n) = (&fx.repo, &fx.collab, row.resumes);
        record_trusted_resume_claim_locked(
            repo, &lock, collab, TASK, "01-r", &gen, "self_fix", n, None, me, &start,
        )
        .unwrap();
        mark_trusted_resume_launching_locked(repo, &lock, collab, TASK, "01-r", &gen, me, &start)
            .unwrap();
    }
    // the coordinator is gone; its new worker, which nothing connects to the run any more, is not
    fx.edit("01-r", |r| {
        r.owner_pid = Some(DEAD_PID);
        r.owner_start = DEAD_START.into();
        let pc = r.pending_claim.as_mut().unwrap();
        pc.owner_pid = DEAD_PID;
        pc.owner_start = DEAD_START.into();
    });
    let left = fx.load("01-r");
    assert_eq!(left.outcome, "launching");
    assert_eq!(left.active_child_pid, Some(DEAD_PID), "of the turn before");

    let reconcile = |vouched| reconcile_run(&fx.repo, &fx.collab, TASK, "01-r", vouched);
    if cfg!(windows) {
        // the parent pid a process keeps is a trace of its own there
        assert_eq!(reconcile(false).unwrap(), Reconciled::Closed);
    } else {
        let err = reconcile(false).unwrap_err();
        assert!(err.contains("--confirm-no-worker"), "{err}");
        assert_eq!(fx.load("01-r").outcome, "launching");
        assert!(discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").is_err());
        assert_eq!(reconcile(true).unwrap(), Reconciled::ClosedOnConfirmation);
    }

    // the pid of the worker of this very launch does say it, on every system
    let mut row = fx.row("02-r");
    row.outcome = "running".into();
    row.active_child_pid = Some(DEAD_PID);
    row.active_child_start = DEAD_START.into();
    fx.register(&row);
    let closed = reconcile_run(&fx.repo, &fx.collab, TASK, "02-r", false).unwrap();
    assert_eq!(closed, Reconciled::Closed);
}

/// Without an atomic exchange and without a no-replace rename, what somebody saves as `events.jsonl`
/// in the last moment is not destroyed either: the attempt is added to the file, nothing is replaced.
#[test]
fn f33_2_without_an_exchange_nothing_is_replaced() {
    let fx = Fx::new("noexch");
    let _x = set_thread_hook(contain::NO_EXCHANGE_HOOK, "1");
    let _n = set_thread_hook(contain::NO_NOREPLACE_HOOK, "1");
    let edit = "{\"edited\":1}";
    let at = |run: &str| {
        let row = fx.row(run);
        fx.register(&row);
        let rec = public_record(&fx, &row, "running", None);
        (row, rec)
    };
    let hook = |how: &str, point: &str, rec: &Root| {
        let file = rec.path().join("events.jsonl");
        set_thread_hook(
            contain::RACE_HOOK,
            &format!("{point}|{how}:{}|{edit}", file.display()),
        )
    };
    let now = |rec: &Root| std::fs::read_to_string(rec.path().join("events.jsonl")).unwrap();

    // both kinds of publication work
    let (row, rec) = at("01-r");
    let k = key(&fx, &row);
    let one = append_attempt(&k, &rec, None, b"{\"a\":1}\n").unwrap();
    assert_eq!(now(&rec), one);
    let two = append_attempt(&k, &rec, Some(1), b"{\"b\":2}\n").unwrap();
    assert_eq!(now(&rec), two);
    assert!(two.starts_with(&one) && two.ends_with("{\"b\":2}\n"));
    let left: Vec<_> = std::fs::read_dir(rec.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("events"))
        .collect();
    assert_eq!(left, ["events.jsonl"], "no temporary stays");

    // the first stream: the name was taken after it had been found free
    let (row, rec) = at("02-r");
    {
        let _g = hook("write", "work-events-publish", &rec);
        append_attempt(&key(&fx, &row), &rec, None, b"{\"a\":1}\n").unwrap_err();
    }
    assert_eq!(now(&rec), edit);

    // ... or the file C3 has just made was written to before C3 wrote (`F35-1`), by less or by more
    // than the attempt holds
    for (run, attempt) in [
        ("06-r", &b"{}\n"[..]),
        ("07-r", &b"{\"much\":\"longer than the edit\"}\n"[..]),
    ] {
        let (row, rec) = at(run);
        let k = key(&fx, &row);
        let err = {
            let _g = hook("write", "work-events-in-place", &rec);
            append_attempt(&k, &rec, None, attempt).unwrap_err()
        };
        assert!(err.contains("was changed while"), "{run}: {err}");
        assert!(now(&rec).starts_with(edit), "{run}: {}", now(&rec));
        assert!(append_attempt(&k, &rec, None, attempt).is_err());
    }

    // a later one, after the last comparison: another file under the name, or other content in it
    for (run, how) in [("03-r", "replace"), ("04-r", "write")] {
        if cfg!(windows) && how == "replace" {
            continue; // the open file keeps its name there
        }
        let (row, rec) = at(run);
        let k = key(&fx, &row);
        append_attempt(&k, &rec, None, b"{\"a\":1}\n").unwrap();
        let err = {
            let _g = hook(how, "work-events-in-place", &rec);
            append_attempt(&k, &rec, Some(1), b"{\"b\":2}\n").unwrap_err()
        };
        assert!(err.contains("was changed while"), "{how}: {err}");
        assert!(now(&rec).starts_with(edit), "{how}: {}", now(&rec));
        assert_eq!(now(&rec) == edit, how == "replace");
        // it is no history of the run any more
        assert!(append_attempt(&k, &rec, Some(1), b"{}\n").is_err());
    }

    // a write that stops half way cuts nothing
    let dir = public_record(&fx, &fx.row("05-r"), "running", None);
    let name = std::ffi::OsStr::new("events.jsonl");
    std::fs::write(dir.path().join(name), "old\n").unwrap();
    let _f = set_thread_hook(contain::WRITE_FAIL_HOOK, "1");
    contain::extend_in_place(dir.dir(), name, Some(b"old\n"), b"12345678", "x").unwrap_err();
    assert_eq!(now(&dir), "old\n1234");
    let new = std::ffi::OsStr::new("new.jsonl");
    contain::extend_in_place(dir.dir(), new, None, b"12345678", "x").unwrap_err();
    assert_eq!(std::fs::read(dir.path().join(new)).unwrap(), b"1234");
}
