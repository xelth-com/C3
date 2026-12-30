//! Unit tests of the Round-10 remediation (`F25-5` .. `F25-19`): the worktree handle, uncertain
//! launches, the private runtime storage, the journals and `patch.diff`.

use super::*;
use c3_core::test_hooks::{set_thread_hook, ThreadHook};

pub(super) const TASK: &str = "t10";
pub(super) const DEAD_PID: i64 = 99_999_999;
pub(super) const DEAD_START: &str = "2020-01-01T00:00:00Z";

/// A repository with one commit (`a.txt`, `empty.txt`) and a trusted ledger of its own.
pub(super) struct Fx {
    tmp: PathBuf,
    pub(super) repo: PathBuf,
    pub(super) collab: PathBuf,
    _home: ThreadHook,
}

impl Fx {
    pub(super) fn new(tag: &str) -> Fx {
        let tmp = std::env::temp_dir().join(format!(
            "c3-iso-r10-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let repo = tmp.join("repo");
        let collab = repo.join(".collab");
        let home = tmp.join("codexhome");
        std::fs::create_dir_all(collab.join(TASK).join("work")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let fx = Fx {
            _home: set_thread_hook("CODEX_CONSULT_TEST_CODEX_HOME", &home.to_string_lossy()),
            tmp,
            repo,
            collab,
        };
        fx.git(&["init", "-q"]);
        fx.git(&["config", "user.email", "t@e.com"]);
        fx.git(&["config", "user.name", "T"]);
        fx.git(&["config", "core.autocrlf", "false"]);
        std::fs::write(fx.repo.join("a.txt"), "one\n").unwrap();
        std::fs::write(fx.repo.join("empty.txt"), "").unwrap();
        fx.git(&["add", "a.txt", "empty.txt"]);
        fx.git(&["commit", "-q", "-m", "init"]);
        fx
    }

    fn git(&self, args: &[&str]) {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// An idle isolated run without a worktree.
    pub(super) fn row(&self, run_id: &str) -> TrustedRunRecord {
        TrustedRunRecord {
            collab_id: collab_identity(&self.repo, &self.collab),
            task: TASK.into(),
            run_id: run_id.into(),
            generation: format!("genr10{}", uuid::Uuid::new_v4().simple()),
            isolated: true,
            base_head: "head".into(),
            outcome: "quota".into(),
            lifecycle: "active".into(),
            initial_launch_v2: true,
            owner_pid: Some(DEAD_PID),
            owner_start: DEAD_START.into(),
            events_digests: vec![events::ABSENT.into()],
            ..Default::default()
        }
    }

    pub(super) fn register(&self, row: &TrustedRunRecord) {
        register_trusted_run(&self.repo, row.clone()).unwrap();
    }

    pub(super) fn load(&self, run_id: &str) -> TrustedRunRecord {
        load_trusted_run(&self.repo, &self.collab, TASK, run_id).unwrap()
    }

    pub(super) fn edit(&self, run_id: &str, f: impl FnOnce(&mut TrustedRunRecord)) {
        let (_, p) = repo_ledger_paths(&self.repo).unwrap();
        let mut ledger = read_trusted_ledger(&p).unwrap();
        f(ledger.runs.iter_mut().find(|r| r.run_id == run_id).unwrap());
        write_trusted_ledger(&p, &ledger).unwrap();
    }

    /// `<work-ledger>/run-rt/<repo key>-<generation>`.
    pub(super) fn gen_dir(&self, row: &TrustedRunRecord) -> PathBuf {
        let (_, p) = repo_ledger_paths(&self.repo).unwrap();
        let (parent, name) = runtime::runtime_location(&p, &row.generation).unwrap();
        parent.join(name)
    }

    pub(super) fn open_rt(&self, row: &TrustedRunRecord, sub: &str) -> Result<Root, String> {
        open_private_run_runtime_root(
            &self.repo,
            &self.collab,
            TASK,
            &row.run_id,
            &row.generation,
            sub,
        )
    }

    fn retire(&self, row: &TrustedRunRecord) -> Result<(), String> {
        runtime::retire_trusted_run_runtime(
            &self.repo,
            &self.collab,
            TASK,
            &row.run_id,
            &row.generation,
        )
    }
}

impl Drop for Fx {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

#[test]
fn f25_5_the_launch_keeps_the_handle_of_the_worktree_it_made() {
    let fx = Fx::new("wt");
    let iso = create_worker_worktree(
        &fx.repo,
        &fx.collab,
        TASK,
        "01-r",
        "genr10worktree",
        &[],
        "",
        0,
        0,
        "2026-01-01T00:00:00Z",
        false,
    )
    .unwrap();
    let made = iso.root.id();
    // After the registration another directory tries to take the worktree's name.
    let name = iso.path.file_name().unwrap().to_string_lossy().into_owned();
    let aside = fx.tmp.join(format!("{name}-aside"));
    let moved = std::fs::rename(&iso.path, &aside);
    if cfg!(windows) {
        // Windows: the handle does not share deletion, so the name cannot be given away at all.
        assert!(moved.is_err());
        assert_eq!(Root::open(&iso.path).unwrap().id(), made);
        let at = iso.path.clone();
        let admin_at = iso.admin.path().to_path_buf();
        assert!(admin_at.join(WORKER_KEEP_FILE).is_file());
        let made = VerifiedWorktree {
            root: iso.root,
            admin: iso.admin,
        };
        remove_verified_worktree(&fx.repo, made).unwrap();
        assert!(!at.exists());
        assert!(!admin_at.exists(), "git has forgotten the worktree");
        return;
    }
    moved.unwrap();
    std::fs::create_dir(&iso.path).unwrap();
    std::fs::write(iso.path.join("sentinel.txt"), "not C3's").unwrap();
    // (`F27-1`) It names a git admin directory of its own, which has a keep marker that is not ours.
    let other_admin = fx.tmp.join("other-admin");
    std::fs::create_dir(&other_admin).unwrap();
    std::fs::write(other_admin.join(WORKER_KEEP_FILE), "somebody's\n").unwrap();
    std::fs::write(
        iso.path.join(".git"),
        format!("gitdir: {}\n", other_admin.display()),
    )
    .unwrap();

    // The run still has the directory it made, not the one its path leads to now.
    assert_eq!(iso.root.id(), made);
    assert_ne!(Root::open(&iso.path).unwrap().id(), made);
    assert_eq!(
        read_bytes_under_root(&iso.root, "a.txt").unwrap(),
        b"one\n",
        "reads go to the directory that was made"
    );
    assert!(read_bytes_under_root(&iso.root, "sentinel.txt").is_err());

    // Giving the launch up never touches the directory that took the name.
    let at = iso.path.clone();
    let own_marker = iso.admin.path().join(WORKER_KEEP_FILE);
    assert!(own_marker.is_file());
    let _ = remove_verified_worktree(
        &fx.repo,
        VerifiedWorktree {
            root: iso.root,
            admin: iso.admin,
        },
    );
    assert_eq!(
        std::fs::read_to_string(at.join("sentinel.txt")).unwrap(),
        "not C3's"
    );
    assert_eq!(
        std::fs::read_to_string(other_admin.join(WORKER_KEEP_FILE)).unwrap(),
        "somebody's\n",
        "the marker the new `.git` file leads to stays"
    );
    assert!(!own_marker.exists(), "the marker of the run is taken back");
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn f25_6_a_running_row_of_an_earlier_version_is_an_uncertain_launch() {
    let fx = Fx::new("legacy");
    let mut row = fx.row("01-r");
    row.outcome = "running".into();
    row.initial_launch_v2 = false;
    // as an earlier version wrote it: without the field
    let mut v = serde_json::to_value(&row).unwrap();
    v.as_object_mut().unwrap().remove("initial_launch_v2");
    let legacy: TrustedRunRecord = serde_json::from_value(v).unwrap();
    assert!(!legacy.initial_launch_v2);
    assert!(launch_is_uncertain(&legacy));

    fx.register(&legacy);
    let err = discard_run(&fx.repo, &fx.collab, TASK, "01-r", "operator").unwrap_err();
    assert!(err.contains("uncertain 'running' state"), "{err}");
    assert!(err.contains("--reconcile"), "{err}");
    let kept = fx.load("01-r");
    assert_eq!(
        (kept.lifecycle.as_str(), kept.outcome.as_str()),
        ("active", "running")
    );

    // What makes a `running` row certain: the protocol that records the child, or the child itself.
    let mut v2 = legacy.clone();
    v2.initial_launch_v2 = true;
    assert!(!launch_is_uncertain(&v2));
    let mut with_child = legacy.clone();
    with_child.active_child_pid = Some(DEAD_PID);
    with_child.active_child_start = DEAD_START.into();
    assert!(!launch_is_uncertain(&with_child));
    let mut over = legacy;
    over.lifecycle = "discarded".into();
    assert!(!launch_is_uncertain(&over));
}

#[test]
fn f25_7_runtime_storage_is_used_and_removed_only_while_it_is_the_recorded_one() {
    let fx = Fx::new("rt");
    let row = fx.row("01-r");
    fx.register(&row);
    let home = fx.open_rt(&row, "mimo-home").unwrap();
    let made = home.id();
    std::fs::write(home.path().join("session.txt"), "state").unwrap();
    drop(home);
    let recorded = fx.load("01-r");
    assert!(recorded.runtime_cleanup_pending);
    assert!(recorded.runtime_dirs.gen_dir.is_some());
    assert!(recorded.runtime_dirs.subs.contains_key("mimo-home"));

    // the same directory is used again, with what is in it
    let again = fx.open_rt(&row, "mimo-home").unwrap();
    assert_eq!(again.id(), made);
    assert!(again.path().join("session.txt").exists());
    drop(again);

    // A non-empty REAL directory takes the generation's name: neither used nor emptied.
    let gen = fx.gen_dir(&row);
    let aside = fx.tmp.join("gen-aside");
    std::fs::rename(&gen, &aside).unwrap();
    std::fs::create_dir_all(gen.join("mimo-home")).unwrap();
    std::fs::write(gen.join("mimo-home").join("sentinel.txt"), "not C3's").unwrap();
    let sentinel = || std::fs::read_to_string(gen.join("mimo-home").join("sentinel.txt")).unwrap();
    let err = fx.open_rt(&row, "mimo-home").unwrap_err();
    assert!(
        err.contains("not the private runtime directory made for this run"),
        "{err}"
    );
    let err = fx.retire(&row).unwrap_err();
    assert!(err.contains("could not be removed"), "{err}");
    assert_eq!(sentinel(), "not C3's");
    let owed = fx.load("01-r");
    assert!(owed.runtime_cleanup_pending && owed.runtime_dirs.gen_dir.is_some());
    assert!(!owed.runtime_cleanup_error.is_empty());

    // The same for a named directory inside the right generation directory.
    std::fs::remove_dir_all(&gen).unwrap();
    std::fs::rename(&aside, &gen).unwrap();
    let sub_aside = fx.tmp.join("sub-aside");
    std::fs::rename(gen.join("mimo-home"), &sub_aside).unwrap();
    std::fs::create_dir(gen.join("mimo-home")).unwrap();
    std::fs::write(gen.join("mimo-home").join("sentinel.txt"), "not C3's").unwrap();
    assert!(fx.open_rt(&row, "mimo-home").is_err());
    assert!(fx.retire(&row).is_err());
    assert_eq!(sentinel(), "not C3's");

    // With the recorded ones back in place the removal is complete and confirmed.
    std::fs::remove_dir_all(gen.join("mimo-home")).unwrap();
    std::fs::rename(&sub_aside, gen.join("mimo-home")).unwrap();
    fx.retire(&row).unwrap();
    assert!(!gen.exists());
    let done = fx.load("01-r");
    assert!(!done.runtime_cleanup_pending && done.runtime_dirs.gen_dir.is_none());
    assert!(done.runtime_cleanup_error.is_empty());
}

#[test]
fn f25_7_a_directory_that_was_there_before_is_never_adopted() {
    let fx = Fx::new("rtpre");
    let row = fx.row("01-r");
    fx.register(&row);
    let gen = fx.gen_dir(&row);
    std::fs::create_dir_all(&gen).unwrap();
    std::fs::write(gen.join("sentinel.txt"), "not C3's").unwrap();
    let err = fx.open_rt(&row, "mimo-home").unwrap_err();
    assert!(err.contains("not recorded as made by this run"), "{err}");
    assert_eq!(
        std::fs::read_to_string(gen.join("sentinel.txt")).unwrap(),
        "not C3's"
    );
    // nothing has an identity on record, so nothing of it is removed either
    assert!(fx.retire(&row).is_err());
    assert!(gen.join("sentinel.txt").exists());
    // (`F27-7`) An EMPTY one is no different: nothing tells whether an interrupted allocation of C3
    // or somebody else made it. It stays, and so does what is owed.
    std::fs::remove_file(gen.join("sentinel.txt")).unwrap();
    let id = Root::open(&gen).unwrap().id();
    assert!(fx.open_rt(&row, "mimo-home").is_err());
    assert!(fx.retire(&row).is_err());
    assert_eq!(Root::open(&gen).unwrap().id(), id);
    assert!(fx.load("01-r").runtime_cleanup_pending);
    // Once somebody has looked and moved it away, the run goes on and the debt can be paid.
    std::fs::remove_dir(&gen).unwrap();
    drop(fx.open_rt(&row, "mimo-home").unwrap());
    // the same one level down, beside a directory of this run
    std::fs::create_dir(gen.join("prompts")).unwrap();
    assert!(fx.open_rt(&row, "prompts").is_err());
    let err = fx.retire(&row).unwrap_err();
    assert!(err.contains("not recorded as made by C3"), "{err}");
    assert!(gen.join("prompts").is_dir());
    assert!(!gen.join("mimo-home").exists(), "its own is removed");
    assert!(fx.load("01-r").runtime_cleanup_pending);
    std::fs::remove_dir(gen.join("prompts")).unwrap();
    fx.retire(&row).unwrap();
    assert!(!gen.exists());
    assert!(!fx.load("01-r").runtime_cleanup_pending);
}

#[test]
fn f25_14_an_owed_runtime_cleanup_is_kept_and_tried_again() {
    let fx = Fx::new("owed");
    let row = fx.row("01-r");
    fx.register(&row);
    drop(fx.open_rt(&row, "mimo-home").unwrap());
    let gen = fx.gen_dir(&row);
    fx.edit("01-r", |r| r.lifecycle = "applied".into());

    // something nobody at C3 made appears while the storage is being removed
    let foreign = gen.join("foreign.txt");
    {
        let _g = set_thread_hook(
            crate::contain::RACE_HOOK,
            &format!(
                "work-runtime-before-remove|write:{}|keep me",
                foreign.display()
            ),
        );
        let err =
            mark_trusted_run_cleanup_complete(&fx.repo, &fx.collab, TASK, "01-r", &row.generation)
                .unwrap_err();
        assert!(err.contains("could not be removed"), "{err}");
    }
    assert_eq!(std::fs::read_to_string(&foreign).unwrap(), "keep me");
    let owed = fx.load("01-r");
    assert!(owed.runtime_cleanup_pending && !owed.cleanup_complete);
    assert!(!is_terminal_evictable_run(&owed));

    // the next run of the repository tries again: still owed, then - the obstacle gone - done
    fx.register(&fx.row("02-r"));
    assert!(fx.load("01-r").runtime_cleanup_pending);
    assert!(foreign.exists());
    std::fs::remove_file(&foreign).unwrap();
    fx.register(&fx.row("03-r"));
    assert!(!fx.load("01-r").runtime_cleanup_pending);
    assert!(!gen.exists());
}

#[test]
fn f25_14_an_aborted_launch_retires_its_runtime_storage() {
    let fx = Fx::new("abort");
    let row = fx.row("01-r");
    fx.register(&row);
    drop(fx.open_rt(&row, "prompts").unwrap());
    let gen = fx.gen_dir(&row);
    assert!(gen.is_dir());
    abort_unlaunched_trusted_run(&fx.repo, &fx.collab, TASK, "01-r", &row.generation, true)
        .unwrap();
    assert!(!gen.exists());
    assert!(!fx.load("01-r").runtime_cleanup_pending);
}

#[test]
fn f25_13_a_prompt_file_is_private_and_checked_before_the_launch() {
    let fx = Fx::new("prompt");
    let row = fx.row("01-r");
    fx.register(&row);
    let stage = |label: &str, text: &str| {
        stage_private_prompt(
            &fx.repo,
            &fx.collab,
            TASK,
            "01-r",
            &row.generation,
            label,
            text,
        )
        .unwrap()
    };
    let first = stage("initial", "do this");
    let second = stage("resume", "go on");
    assert_ne!(first.path(), second.path());
    for p in [&first, &second] {
        assert!(p.path().starts_with(fx.gen_dir(&row)), "{:?}", p.path());
        assert!(!p.path().starts_with(&fx.repo));
        p.verify().unwrap();
    }
    assert_eq!(std::fs::read_to_string(first.path()).unwrap(), "do this");

    // other bytes in the same file, and the same bytes in another file: neither is launched
    std::fs::write(first.path(), "do THAT").unwrap();
    let err = first.verify().unwrap_err();
    assert!(err.contains("refusing the launch"), "{err}");
    let other = second.path().with_file_name("other.md");
    std::fs::write(&other, "go on").unwrap();
    std::fs::rename(&other, second.path()).unwrap();
    assert!(second.verify().is_err());
    drop((first, second));
    fx.retire(&row).unwrap();
}

#[test]
fn f25_10_the_ledger_counts_live_workers_and_uncertain_launches() {
    let fx = Fx::new("busy");
    let me = i64::from(std::process::id());
    let idle = fx.row("01-idle");
    let mut launching = fx.row("02-launching");
    launching.outcome = "launching".into();
    let mut orphan = fx.row("03-orphan"); // its coordinator is gone, its worker is not
    orphan.outcome = "running".into();
    orphan.active_child_pid = Some(me);
    orphan.scope = vec!["src/a/**".into()];
    let mut gone = fx.row("04-gone");
    gone.outcome = "running".into();
    gone.active_child_pid = Some(DEAD_PID);
    gone.active_child_start = DEAD_START.into();
    for r in [&idle, &launching, &orphan, &gone] {
        fx.register(r);
    }
    let busy = |exclude: Option<&str>| -> Vec<String> {
        trusted_busy_runs(&fx.repo, &fx.collab, TASK, exclude)
            .unwrap()
            .into_iter()
            .map(|b| b.run_id)
            .collect()
    };
    assert_eq!(busy(None), ["02-launching", "03-orphan"]);
    assert_eq!(busy(Some("03-orphan")), ["02-launching"]);
    assert!(
        trusted_busy_runs(&fx.repo, &fx.collab, "another-task", None)
            .unwrap()
            .is_empty()
    );

    let work_root = open_contained_work_root(&fx.repo, &fx.collab, TASK).unwrap();
    let mutate = |run: &str, changed: &[&str]| {
        let changed: Vec<String> = changed.iter().map(|s| s.to_string()).collect();
        ensure_no_conflicting_live_runs_for_mutation(
            &fx.repo, &fx.collab, TASK, &work_root, run, &changed, "apply",
        )
    };
    // an uncertain launch without a declared scope blocks every path
    let err = mutate("01-idle", &["src/b/x.rs"]).unwrap_err();
    assert!(
        err.contains("02-launching") && err.contains("--reconcile"),
        "{err}"
    );
    fx.edit("02-launching", |r| r.outcome = "died".into());
    // a live worker blocks the paths it may write, and its own run
    mutate("01-idle", &["src/b/x.rs"]).unwrap();
    let err = mutate("01-idle", &["src/a/x.rs"]).unwrap_err();
    assert!(
        err.contains("03-orphan") && err.contains(&format!("pid {me}")),
        "{err}"
    );
    assert!(mutate("03-orphan", &["src/b/x.rs"]).is_err());
}

#[test]
fn f25_9_the_first_child_is_recorded_or_the_failure_is_said() {
    let fx = Fx::new("child");
    let row = fx.row("01-r"); // `quota`: no launch of this process is open
    fx.register(&row);
    let set = |run: &str, generation: &str| {
        set_trusted_initial_active_child(
            &fx.repo, &fx.collab, TASK, run, generation, 4242, DEAD_START,
        )
    };
    let err = set("01-r", &row.generation).unwrap_err();
    assert!(
        err.contains("pid 4242") && err.contains("not 'launching'"),
        "{err}"
    );
    let err = set("01-r", "another-generation").unwrap_err();
    assert!(err.contains("ledger entry is gone"), "{err}");
    fx.edit("01-r", |r| r.outcome = "launching".into());
    set("01-r", &row.generation).unwrap();
    let now = fx.load("01-r");
    assert_eq!(now.outcome, "running");
    assert_eq!(now.active_child_pid, Some(4242));
}

/// A process that lives for a while and has `marker` in its command line.
pub(super) fn marked_process(marker: &str) -> std::process::Child {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd");
        c.raw_arg(format!("/c \"ping -n 60 127.0.0.1 >nul & rem {marker}\""));
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg(format!("sleep 60; : {marker}"));
        c
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

pub(super) fn stop(mut child: std::process::Child) {
    if let Some(started) = crate::liveness::proc::process_started(child.id()) {
        crate::engines::subprocess::kill_tree_of(child.id(), started);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn f25_9_an_interrupted_launch_is_closed_only_when_no_worker_is_found() {
    let fx = Fx::new("rec");
    let mut row = fx.row("01-r");
    row.outcome = "launching".into();
    row.attempt = 1;
    fx.register(&row);
    // (`F30-2`) outside Windows nothing a search goes by is certain, so there it has to be vouched for
    let reconcile = |run: &str| reconcile_run(&fx.repo, &fx.collab, TASK, run, !cfg!(windows));
    let discard = |run: &str| discard_run(&fx.repo, &fx.collab, TASK, run, "operator");

    let err = discard("01-r").unwrap_err();
    assert!(err.contains("--id 01-r --reconcile"), "{err}");

    // the coordinator of the launch is alive: it is not interrupted
    fx.edit("01-r", |r| {
        r.owner_pid = Some(i64::from(std::process::id()));
        r.owner_start.clear();
    });
    let err = reconcile("01-r").unwrap_err();
    assert!(err.contains("not interrupted"), "{err}");
    fx.edit("01-r", |r| {
        r.owner_pid = Some(DEAD_PID);
        r.owner_start = DEAD_START.into();
    });

    // a process that works with the run's private storage may be its worker
    let gen_name = fx
        .gen_dir(&row)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let worker = marked_process(&gen_name);
    let while_alive = reconcile("01-r");
    stop(worker);
    let err = while_alive.unwrap_err();
    assert!(err.contains("may still have a worker"), "{err}");
    assert_eq!(fx.load("01-r").outcome, "launching");

    if cfg!(windows) {
        assert_eq!(reconcile("01-r").unwrap(), Reconciled::Closed);
    } else {
        assert!(reconcile_run(&fx.repo, &fx.collab, TASK, "01-r", false).is_err());
        assert_eq!(fx.load("01-r").outcome, "launching");
        assert_eq!(reconcile("01-r").unwrap(), Reconciled::ClosedOnConfirmation);
    }
    let closed = fx.load("01-r");
    assert_eq!(closed.outcome, "died");
    assert_eq!(closed.attempt, 1, "the attempt stays charged");
    assert!(!closed.apply_eligible);
    assert!(reconcile("01-r").unwrap_err().contains("not interrupted"));

    // ... and now `--discard` removes it, without a run.json (`F25-12`)
    let rec = discard("01-r").unwrap();
    assert_eq!(rec.apply_state, "discarded");
    assert_eq!(rec.id, "01-r");
    let end = fx.load("01-r");
    assert!(end.lifecycle == "discarded" && end.cleanup_complete);
    let on_disk: serde_json::Value = serde_json::from_slice(
        &std::fs::read(
            fx.collab
                .join(TASK)
                .join("work")
                .join("01-r")
                .join("run.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(on_disk["apply_state"], "discarded");
    assert_eq!(on_disk["generation"], row.generation.as_str());
}

#[test]
fn f25_9_a_claim_before_its_spawn_is_resumed_not_reconciled() {
    let fx = Fx::new("claim");
    let mut row = fx.row("01-r");
    row.outcome = "claiming".into();
    row.pending_claim = Some(
        serde_json::from_value(serde_json::json!({
            "prev_outcome": "quota",
            "prev_attempt": 0,
            "prev_resumes": 0,
            "owner_pid": DEAD_PID,
            "owner_start": DEAD_START,
            "claim_protocol_v2": true
        }))
        .unwrap(),
    );
    fx.register(&row);
    let err = reconcile_run(&fx.repo, &fx.collab, TASK, "01-r", false).unwrap_err();
    assert!(err.contains("--id 01-r --resume"), "{err}");
    assert_eq!(fx.load("01-r").outcome, "claiming");
}

/// A transaction plan of one modified file, in `phase`, with (`post`) the state after the apply.
fn plan(phase: &str, post: bool) -> TrustedTxPlan {
    TrustedTxPlan {
        collab_id: "repo:.collab".into(),
        task: TASK.into(),
        run_id: "01-r".into(),
        generation: "genr10plan".into(),
        tmp_nonce: "r10nonce".into(),
        base_head: "head".into(),
        phase: phase.into(),
        entries: vec![TrustedTxEntry {
            path: "f.txt".into(),
            kind: "modified".into(),
            pre_live_hash: "h1".into(),
            pre_live_fp: "sha256:aa:mode:0644".into(),
            intended_post_hash: "h2".into(),
            intended_post_fp: "sha256:bb:mode:0644".into(),
            post_live_hash: if post { "h2".into() } else { String::new() },
            post_live_fp: if post {
                "sha256:bb:mode:0644".into()
            } else {
                String::new()
            },
            backup_rel: Some("pre/0.bin".into()),
            backup_sha256: "cc".into(),
            pre_mode: None,
            post_mode: None,
            delete_stage_name: None,
        }],
    }
}

fn bytes_of(j: &ApplyJournal) -> Vec<u8> {
    serde_json::to_vec_pretty(j).unwrap()
}

#[test]
fn f25_17_a_journal_temp_is_taken_for_ours_only_where_this_phase_makes_one() {
    // No journal is published in `preparing`: not even an empty file is ours.
    let preparing = plan("preparing", false);
    let applying = bytes_of(&journal_of_plan(&preparing, "applying", false));
    for b in [&b""[..], &applying[..20], &applying[..]] {
        assert!(!is_valid_or_prefix_journal_for_plan(&preparing, b));
    }
    let prepared = plan("prepared", false);
    for b in [&b""[..], &applying[..20], &applying[..]] {
        assert!(is_valid_or_prefix_journal_for_plan(&prepared, b));
    }

    // `reverting` publishes `reverting`, and may find an interrupted `applied`; nothing else.
    let reverting = plan("reverting", true);
    for state in ["reverting", "applied"] {
        let b = bytes_of(&journal_of_plan(&reverting, state, true));
        assert!(
            is_valid_or_prefix_journal_for_plan(&reverting, &b),
            "{state}"
        );
        assert!(is_valid_or_prefix_journal_for_plan(
            &reverting,
            &b[..b.len() / 2]
        ));
    }
    for (state, post) in [
        ("rolled_back", true),
        ("rolled_back", false),
        ("reverted", true),
        ("applying", true),
    ] {
        let b = bytes_of(&journal_of_plan(&reverting, state, post));
        assert!(
            !is_valid_or_prefix_journal_for_plan(&reverting, &b),
            "{state} {post}"
        );
        // cut off right behind the state it names
        let cut = String::from_utf8(b).unwrap();
        let end = cut.find(state).unwrap() + state.len();
        assert!(!is_valid_or_prefix_journal_for_plan(
            &reverting,
            &cut.as_bytes()[..end]
        ));
    }
    // A roll-back publishes no state after the apply, whatever the plan has.
    let rolled = plan("rolled_back", true);
    assert!(is_valid_or_prefix_journal_for_plan(
        &rolled,
        &bytes_of(&journal_of_plan(&rolled, "rolled_back", false))
    ));
    assert!(!is_valid_or_prefix_journal_for_plan(
        &rolled,
        &bytes_of(&journal_of_plan(&rolled, "rolled_back", true))
    ));
}

#[test]
fn f25_17_an_unknown_journal_temp_stays_and_stops_the_publication() {
    let tmp = std::env::temp_dir().join(format!("c3-iso-r10-jt-{}", uuid::Uuid::new_v4().simple()));
    let bkp = tmp.join(BACKUP_DIR_NAME);
    super::tests::mkdir_private(&bkp);
    let rec_root = Root::open(&tmp).unwrap();
    let reverting = plan("reverting", true);
    let name = format!(
        "{JOURNAL_FILE_NAME}{}",
        tx_tmp_suffix_for_plan(Some(&reverting), &reverting.generation)
    );
    let foreign = bytes_of(&journal_of_plan(&reverting, "rolled_back", true));
    std::fs::write(bkp.join(&name), &foreign).unwrap();
    let err = write_journal_under_root(&rec_root, &reverting).unwrap_err();
    assert!(err.contains("preserving competing bytes"), "{err}");
    assert_eq!(std::fs::read(bkp.join(&name)).unwrap(), foreign);
    assert!(!bkp.join(JOURNAL_FILE_NAME).exists());

    // an EMPTY one in `preparing` as well
    let preparing = plan("preparing", false);
    std::fs::write(bkp.join(&name), b"").unwrap();
    let err = reconcile_stale_journal_tmp(&rec_root, &preparing).unwrap_err();
    assert!(err.contains("preserving competing bytes"), "{err}");
    assert!(bkp.join(&name).exists());
    // and a phase without a journal publishes none
    std::fs::remove_file(bkp.join(&name)).unwrap();
    assert!(write_journal_under_root(&rec_root, &preparing).is_err());

    // the interrupted publication of this very phase is replaced by the whole one
    let whole = bytes_of(&journal_of_plan(&reverting, "reverting", true));
    std::fs::write(bkp.join(&name), &whole[..whole.len() / 2]).unwrap();
    write_journal_under_root(&rec_root, &reverting).unwrap();
    assert_eq!(std::fs::read(bkp.join(JOURNAL_FILE_NAME)).unwrap(), whole);
    assert!(!bkp.join(&name).exists());
    drop(rec_root);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn f25_18_every_published_journal_state_is_checked_for_its_postimages() {
    let check = |j: &ApplyJournal, p: &TrustedTxPlan| {
        validate_journal_against_plan(j, Some(p), TASK, "01-r", "genr10plan", "head")
    };
    let cases = [
        // (ledger phase, journal state, postimages in the journal, valid)
        ("prepared", "applying", false, true),
        ("applying", "applying", true, false),
        ("applied", "applied", true, true),
        ("applied", "applied", false, false),
        ("applied", "applying", false, true),
        ("applied", "applying", true, false),
        ("reverting", "reverting", true, true),
        ("reverting", "reverting", false, true),
        ("reverted", "reverted", true, true),
        ("rolled_back", "rolled_back", false, true),
        ("rolled_back", "rolled_back", true, false),
    ];
    for (phase, state, post, valid) in cases {
        let p = plan(phase, true);
        let j = journal_of_plan(&p, state, post);
        assert_eq!(
            check(&j, &p).is_ok(),
            valid,
            "{phase}/{state}/{post}: {:?}",
            check(&j, &p)
        );
    }
    // A published `reverting`/`reverted` journal with another state after the apply: refused,
    // and so is one with half of it.
    for state in ["reverting", "reverted"] {
        let p = plan(state, true);
        let mut other = journal_of_plan(&p, state, true);
        other.entries[0].post_live_hash = "h-other".into();
        assert!(check(&other, &p).unwrap_err().contains("does not have"));
        let mut other = journal_of_plan(&p, state, true);
        other.entries[0].post_live_fp = "sha256:ee:mode:0644".into();
        assert!(check(&other, &p).is_err());
        let mut half = journal_of_plan(&p, state, true);
        half.entries[0].post_live_fp.clear();
        assert!(check(&half, &p).is_err());
        // the plan has none (a revert of an interrupted apply): the journal cannot invent one
        let bare = plan(state, false);
        assert!(check(&journal_of_plan(&p, state, true), &bare).is_err());
        assert!(check(&journal_of_plan(&bare, state, false), &bare).is_ok());
    }
}

#[test]
fn f25_19_patch_sections_have_the_headers_git_needs() {
    let side = |blob: &str, mode: &str| PatchSide {
        blob: blob.into(),
        mode: mode.into(),
    };
    let e = side("e69de29", "100644");
    assert_eq!(
        patch_section("new.txt", None, Some(&e), ""),
        "diff --git a/new.txt b/new.txt\nnew file mode 100644\n"
    );
    assert_eq!(
        patch_section("old.txt", Some(&e), None, ""),
        "diff --git a/old.txt b/old.txt\ndeleted file mode 100644\n"
    );
    assert_eq!(
        patch_section("run.sh", Some(&e), Some(&side("e69de29", "100755")), ""),
        "diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n"
    );
    // never silent about a file that is in `files_changed`
    let same = patch_section("same.txt", Some(&e), Some(&e), "");
    assert!(
        same.starts_with("# same.txt: changed only in what git does not record"),
        "{same}"
    );
    let with_hunk = patch_section(
        "a.txt",
        None,
        Some(&e),
        "diff --git a/1 b/2\nindex 1..2 100644\n--- a/1\n+++ b/2\n@@ -0,0 +1 @@\n+x\n",
    );
    assert_eq!(
        with_hunk,
        "diff --git a/a.txt b/a.txt\nnew file mode 100644\n--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1 @@\n+x\n"
    );
    assert_eq!(patch_name("a/", "q\"t\n.txt"), "\"a/q\\\"t\\012.txt\"");
    assert_eq!(
        git_mode_of_fingerprint("sha256:ab:mode:0755").as_deref(),
        Some("100755")
    );
    assert_eq!(
        git_mode_of_fingerprint("sha256:ab:mode:0644").as_deref(),
        Some("100644")
    );
    assert_eq!(git_mode_of_fingerprint("<absent>"), None);
}

/// `patch.diff` of a worker that added an empty file, deleted an empty one, edited one and (Unix)
/// changed only the execute bit of one, applied by git itself to the commit the run started from.
#[test]
fn f25_19_git_applies_the_patch_to_exactly_the_changed_files() {
    let fx = Fx::new("patch");
    std::fs::write(fx.repo.join("run.sh"), "#!/bin/sh\n").unwrap();
    fx.git(&["add", "run.sh"]);
    fx.git(&["commit", "-q", "-m", "a script"]);
    let base = resolve_commit(&fx.repo, "HEAD").unwrap();
    // the repository itself stands for the worker's worktree
    std::fs::write(fx.repo.join("a.txt"), "two\n").unwrap();
    std::fs::write(fx.repo.join("new-empty.txt"), "").unwrap();
    std::fs::remove_file(fx.repo.join("empty.txt")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            fx.repo.join("run.sh"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let root = Root::open(&fx.repo).unwrap();
    let none = BTreeMap::new();
    let (changed, _, fps) = compute_isolated_changed(
        &root, &fx.repo, &base, &none, &none, &none, &fx.collab, &fx.repo,
    )
    .unwrap();
    let mut expected = vec!["a.txt", "empty.txt", "new-empty.txt"];
    if cfg!(unix) {
        expected.push("run.sh");
    }
    assert_eq!(changed, expected);
    let patch = run_patch_in_root(&root, &base, &none, &none, &changed, &fps).unwrap();
    for f in &expected {
        assert!(
            patch.contains(&format!("diff --git a/{f} b/{f}\n")),
            "{f}: {patch}"
        );
    }

    let clone = fx.tmp.join("clone");
    fx.git(&[
        "worktree",
        "add",
        "-q",
        "--detach",
        &clone.to_string_lossy(),
        &base,
    ]);
    let patch_file = fx.tmp.join("patch.diff");
    std::fs::write(&patch_file, &patch).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}\n{patch}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    git(&["apply", "--index", &patch_file.to_string_lossy()]);
    let got: Vec<String> = git(&["diff", "--cached", "--name-only", "--no-renames", &base])
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(got, expected, "the patch agrees with files_changed");
    assert!(clone.join("new-empty.txt").exists() && !clone.join("empty.txt").exists());
    if cfg!(unix) {
        assert!(git(&["ls-files", "-s", "run.sh"]).starts_with("100755"));
    }
}
