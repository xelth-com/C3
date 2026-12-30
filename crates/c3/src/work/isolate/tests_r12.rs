//! Unit tests of the Round-12 remediation (`F29-1`, `F30-1`, `F30-4`, `F30-6` .. `F30-8`).

use super::events::{append_attempt, read_history};
use super::tests_r10::{Fx, DEAD_PID, DEAD_START, TASK};
use super::tests_r11::{key, public_record};
use super::*;
use c3_core::test_hooks::set_thread_hook;

fn names(dir: &Path) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    n.sort();
    n
}

/// The marker in a delete stage can be computed from the run's public record. A directory that takes
/// the stage's name with that very marker in it gets nothing: the file stays where it is.
#[test]
fn f30_1_an_exchanged_delete_stage_gets_no_file() {
    // open to others, and (what only its identity tells) as private as C3's own
    for private in [false, true] {
        let fx = Fx::new("stage");
        let root = Root::open(&fx.repo).unwrap();
        let stage = ".c3-del-r12.fwd.d";
        let other = fx.repo.join("other");
        if private {
            super::tests::mkdir_private(&other);
        } else {
            std::fs::create_dir(&other).unwrap();
        }
        let owner = (TASK, "01-r", "g1");
        let marker = stage_owner_content(owner.0, owner.1, owner.2, "a.txt");
        std::fs::write(other.join(STAGE_OWNER_FILE), &marker).unwrap();
        std::fs::write(other.join("unrelated.txt"), "keep").unwrap();
        let (bytes, mode) = read_bytes_and_mode_under_root(&root, "a.txt")
            .unwrap()
            .unwrap();
        let err = {
            let _g = set_thread_hook(
                contain::RACE_HOOK,
                &format!(
                    "work-stage-after-publish|swap_dir:{}|{}",
                    fx.repo.join(stage).display(),
                    other.display()
                ),
            );
            delete_live_staged(&root, "a.txt", stage, owner, &bytes, mode)
                .unwrap_err()
                .into_msg()
        };
        assert!(err.contains("is not the directory C3 made"), "{err}");
        assert_eq!(std::fs::read(fx.repo.join("a.txt")).unwrap(), bytes);
        assert_eq!(
            names(&fx.repo.join(stage)),
            [STAGE_OWNER_FILE, "unrelated.txt"]
        );
        assert_eq!(
            names(&fx.repo.join(format!("{stage}.c3-race-orig"))),
            [STAGE_OWNER_FILE]
        );
    }
}

#[test]
fn f30_4_a_row_without_a_digest_knows_of_no_history() {
    let fx = Fx::new("nodigest");
    let row = fx.row("01-r");
    fx.register(&row);
    let rec = public_record(&fx, &row, "quota", None);
    let k = key(&fx, &row);
    assert_eq!(read_history(&k, &rec).unwrap(), None, "registered as new");
    fx.edit("01-r", |r| r.events_digests.clear());
    for err in [
        read_history(&k, &rec).unwrap_err(),
        append_attempt(&k, &rec, Some(1), b"{}\n").unwrap_err(),
    ] {
        assert!(err.contains("has no record of the event stream"), "{err}");
    }
    assert!(!rec.path().join("events.jsonl").exists());
}

#[test]
fn f30_6_a_row_that_owes_the_public_record_is_not_evicted() {
    let fx = Fx::new("evict");
    let mut row = fx.row("01-r");
    row.isolated = false;
    row.lifecycle = "live_terminal".into();
    row.cleanup_complete = true;
    assert!(is_terminal_evictable_run(&row));
    row.public_sync_pending = true;
    assert!(!is_terminal_evictable_run(&row));
    // a discarded run has its closing record, whatever was owed before
    row.lifecycle = "discarded".into();
    assert!(is_terminal_evictable_run(&row));
}

/// What somebody saves as `events.jsonl` while C3 adds an attempt to it is not destroyed.
#[test]
fn f30_7_an_edit_during_the_publication_of_the_stream_is_kept() {
    let fx = Fx::new("evrace");
    let edit = "{\"edited\":1}";
    let at = |run: &str| {
        let row = fx.row(run);
        fx.register(&row);
        let rec = public_record(&fx, &row, "running", None);
        (row, rec)
    };
    let hook = |point: &str, rec: &Root| {
        let file = rec.path().join("events.jsonl");
        set_thread_hook(
            contain::RACE_HOOK,
            &format!("{point}|write:{}|{edit}", file.display()),
        )
    };
    let now = |rec: &Root| std::fs::read_to_string(rec.path().join("events.jsonl")).unwrap();

    // the first stream: whatever has the name by then stays
    for (run, point) in [
        ("01-r", "work-events-before-publish"),
        ("02-r", "work-events-publish"),
    ] {
        let (row, rec) = at(run);
        let _g = hook(point, &rec);
        append_attempt(&key(&fx, &row), &rec, None, b"{\"a\":1}\n").unwrap_err();
        assert_eq!(now(&rec), edit, "{point}");
    }

    // a later one: seen before the new version is in place ...
    let (row, rec) = at("03-r");
    let k = key(&fx, &row);
    append_attempt(&k, &rec, None, b"{\"a\":1}\n").unwrap();
    let before = names(rec.path());
    {
        let _g = hook("work-events-before-publish", &rec);
        let err = append_attempt(&k, &rec, Some(1), b"{\"b\":2}\n").unwrap_err();
        assert!(err.contains("was changed while"), "{err}");
    }
    assert_eq!(now(&rec), edit);
    assert_eq!(names(rec.path()), before, "no temporary stays");
    // ... so it is no history any more, not even for the next attempt
    assert!(append_attempt(&k, &rec, Some(1), b"{}\n").is_err());

    // ... or displaced in the last moment, and kept beside it
    let (row, rec) = at("04-r");
    let k = key(&fx, &row);
    append_attempt(&k, &rec, None, b"{\"a\":1}\n").unwrap();
    let two = {
        let _g = hook("work-events-publish", &rec);
        append_attempt(&k, &rec, Some(1), b"{\"b\":2}\n").unwrap()
    };
    assert_eq!(now(&rec), two);
    assert!(two.contains("\"a\":1") && !two.contains("edited"), "{two}");
    let kept = names(rec.path())
        .into_iter()
        .find(|n| n.starts_with("events.jsonl.displaced-"))
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(rec.path().join(kept)).unwrap(),
        edit
    );

    // without an atomic exchange the stream still grows
    let _g = set_thread_hook(contain::NO_EXCHANGE_HOOK, "1");
    let three = append_attempt(&k, &rec, Some(2), b"{\"c\":3}\n").unwrap();
    assert_eq!(now(&rec), three);
    assert!(three.starts_with(&two) && three.ends_with("{\"c\":3}\n"));
}

/// A run in the live checkout whose worker wrote `half` before its coordinator died.
fn live_run_with_output(fx: &Fx, run: &str) -> (TrustedRunRecord, PathBuf) {
    let mut row = fx.row(run);
    row.isolated = false;
    row.base_head.clear();
    row.outcome = "running".into();
    row.active_child_pid = Some(DEAD_PID);
    row.active_child_start = DEAD_START.into();
    fx.register(&row);
    let captures = open_capture_root(&key(fx, &row)).unwrap();
    let file = captures.path().join(".events-resume-0.jsonl");
    std::fs::write(&file, "half").unwrap();
    (row, file)
}

#[test]
fn f30_8_output_that_cannot_be_copied_is_not_removed() {
    crate::pack::redact::install_for_this_test(&[], "");
    let fx = Fx::new("owed");
    let reconcile = |run: &str| reconcile_run(&fx.repo, &fx.collab, TASK, run, false);
    let copied = |rec: &Path| std::fs::read_to_string(rec.join(".events-resume-0.jsonl")).unwrap();

    // `--reconcile` closes nothing while the copy fails, and leaves no half of one
    let (row, original) = live_run_with_output(&fx, "01-r");
    let rec = public_record(&fx, &row, "running", Some(DEAD_PID));
    let before = names(rec.path());
    {
        let _g = set_thread_hook(contain::WRITE_FAIL_HOOK, "1");
        let err = reconcile("01-r").unwrap_err();
        assert!(
            err.contains("is left as it is") && err.contains("could not be copied"),
            "{err}"
        );
    }
    assert_eq!(fx.load("01-r").outcome, "running");
    assert!(original.exists());
    assert_eq!(names(rec.path()), before);
    assert_eq!(reconcile("01-r").unwrap(), Reconciled::Closed);
    assert_eq!(copied(rec.path()), "half");
    assert!(!fx.gen_dir(&row).exists());

    // its record directory is gone: it is made again for the copy
    let (row, _) = live_run_with_output(&fx, "02-r");
    assert_eq!(reconcile("02-r").unwrap(), Reconciled::Closed);
    assert_eq!(
        copied(&fx.collab.join(TASK).join("work").join("02-r")),
        "half"
    );
    assert!(!fx.gen_dir(&row).exists());

    // an attempt that ends in an error it cannot copy for: the storage outlives the run
    let (row, original) = live_run_with_output(&fx, "03-r");
    let captures_owed = keep_captures_of_failed_attempt(&key(&fx, &row), None);
    let closed = update_trusted_run_verification(
        &fx.repo,
        &fx.collab,
        TASK,
        "03-r",
        &row.generation,
        "artifact_error",
        false,
        None,
        None,
        Vec::new(),
        BTreeMap::new(),
        Some(false),
        TamperSeen::default(),
        Vec::new(),
        EndFacts {
            captures_owed,
            ..Default::default()
        },
    );
    closed.unwrap();
    let ended = fx.load("03-r");
    assert!(ended.lifecycle == "live_terminal" && ended.captures_owed);
    assert!(ended.runtime_cleanup_pending && !is_terminal_evictable_run(&ended));
    assert!(ended.runtime_cleanup_error.contains("--reconcile"));
    // the next run of the repository tries the owed removals again, and leaves this one
    fx.register(&fx.row("04-r"));
    assert!(original.exists());
    {
        let _g = set_thread_hook(contain::WRITE_FAIL_HOOK, "1");
        assert!(reconcile("03-r").unwrap_err().contains("is kept"));
    }
    assert!(original.exists());
    assert_eq!(reconcile("03-r").unwrap(), Reconciled::RuntimeRetired);
    assert_eq!(
        copied(&fx.collab.join(TASK).join("work").join("03-r")),
        "half"
    );
    let end = fx.load("03-r");
    assert!(!fx.gen_dir(&row).exists() && end.cleanup_complete && !end.captures_owed);
}

/// A discard that is refused has written nothing into the record (`F29-1`), and one that cannot copy
/// the output of the worker removes nothing (`F30-8`).
#[test]
fn f29_1_a_refused_discard_copies_nothing() {
    crate::pack::redact::install_for_this_test(&[], "");
    let fx = Fx::new("refused");
    let mut row = fx.row("01-r");
    row.outcome = "died".into();
    fx.register(&row);
    let rec = public_record(&fx, &row, "died", Some(DEAD_PID));
    let captures = open_capture_root(&key(&fx, &row)).unwrap();
    let original = captures.path().join(".events-resume-0.jsonl");
    std::fs::write(&original, "half").unwrap();
    drop(captures);
    let before = names(rec.path());
    let discard = || discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator");

    let good = std::fs::read(rec.path().join("run.json")).unwrap();
    let text = String::from_utf8(good.clone()).unwrap();
    let foreign = text.replace(&row.generation, "another-generation");
    std::fs::write(rec.path().join("run.json"), foreign).unwrap();
    discard().unwrap_err();
    assert_eq!(names(rec.path()), before);
    std::fs::write(rec.path().join("run.json"), &good).unwrap();

    {
        let _g = set_thread_hook(contain::WRITE_FAIL_HOOK, "1");
        let err = discard().unwrap_err();
        assert!(
            err.contains("is not discarded") && err.contains("could not be copied"),
            "{err}"
        );
    }
    assert_eq!(names(rec.path()), before);
    assert!(original.exists());
    assert_eq!(fx.load("01-r").lifecycle, "active");

    let at = rec.path().to_path_buf();
    drop(rec);
    discard().unwrap();
    assert!(!fx.gen_dir(&row).exists());
    assert_eq!(
        std::fs::read_to_string(at.join(".events-resume-0.jsonl")).unwrap(),
        "half"
    );
}
