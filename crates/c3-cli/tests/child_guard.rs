//! (0.2.16, W1-2 / W1-5) The run guard of the `c3` CLI, end to end through the real binary: a
//! reviewer or worker child C3 started (`C3_CHILD` set, `C3_CHILD_ROLE` not `maintenance`), or any
//! process whose working directory lies in one of C3's throwaway reviewer worktrees, cannot start a
//! consultation, a panel, a worker or a maintenance pass, commit, mark a task or edit a manifest -
//! one refusal line naming the reason, exit 1, nothing written. The read-only forms still run, C3's
//! own maintenance role passes, and a worktree the operator made by hand is no child. The default
//! SessionStart hook prints nothing inside a child and leaves the maintenance report to the
//! coordinator.
//!
//! Every run clears `C3_CHILD`, `C3_CHILD_ROLE` and the host markers first and sets what it needs,
//! so the suite reads the same from a plain shell and from inside a coordinator session. Nothing
//! reaches a provider: the codex launcher points at a file that does not exist and `CODEX_HOME` is
//! an empty scratch folder.

use std::path::{Path, PathBuf};
use std::process::Command;

fn c3_bin() -> PathBuf {
    std::env::var_os("C3_TEST_EXE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_c3")))
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "c3-childguard-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn git(repo: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(
        o.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// A scratch git repository with one commit, its own codex home (empty) beside it.
struct Fixture {
    base: PathBuf,
    repo: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let base = scratch(tag);
        let repo = base.join("repo");
        let home = base.join("codex-home");
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@example.com"]);
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "commit.gpgsign", "false"]);
        std::fs::write(repo.join(".gitignore"), ".c3/\n.collab/\n").unwrap();
        std::fs::write(repo.join("sub").join("a.txt"), "a\n").unwrap();
        std::fs::write(repo.join("b.md"), "# brief\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "init"]);
        Fixture { base, repo, home }
    }

    /// `c3 <args>` in `cwd` with the child mark, the host markers and the test-mode switches
    /// cleared, then `envs` set. Returns (exit code, stdout, stderr).
    fn c3(&self, cwd: &Path, args: &[&str], envs: &[(&str, &str)]) -> (i32, String, String) {
        let mut cmd = Command::new(c3_bin());
        cmd.current_dir(cwd).args(args);
        for (k, _) in std::env::vars_os() {
            if let Some(name) = k.to_str() {
                if c3_core::host::is_host_marker(name)
                    || name.eq_ignore_ascii_case("C3_CHILD")
                    || name.eq_ignore_ascii_case("C3_CHILD_ROLE")
                    || name.to_ascii_uppercase().starts_with("CODEX_CONSULT_TEST")
                {
                    cmd.env_remove(name);
                }
            }
        }
        cmd.env("CODEX_HOME", &self.home)
            .env("CODEX_CONSULT_EXE", self.base.join("no-such-codex.exe"))
            .env("C3_CONFIG", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            .env("C3_CI_CHECK", "off")
            .env("C3_BRANCH_CHECK", "off")
            .env("C3_UPDATE_CHECK", "off")
            .env("C3_MAINTAIN", "off");
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let out = cmd.output().expect("spawn c3");
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// The words every refusal of the run guard carries.
const GUARD: &str = "does not start C3 runs, commit or edit manifests";

/// The commands (and forms) the guard refuses inside a reviewer or worker child.
const REFUSED: &[&[&str]] = &[
    &["consult", "--task", "t", "--prompt", "x"],
    &["consult", "--task", "t", "--panel", "--brief", "b.md"],
    &["consult", "--task", "t", "--detach", "--prompt", "x"],
    &["consult", "--task", "t", "--status", "--wait"],
    &["consult", "--task", "t", "--status", "--prune"],
    &["consult", "--task", "t", "--kick", "--member", "01"],
    &["work", "--task", "t", "--brief", "b.md", "--provider", "p"],
    &["work", "--task", "t", "--wait"],
    &["work", "--task", "t", "--resume"],
    &["finish", "--message", "m", "--status", "s", "--allow-empty"],
    &["fail", "--status", "s"],
    &[
        "manifest",
        "--file",
        "ROADMAP.md",
        "--action",
        "replace_file",
        "--content",
        "x",
    ],
    &["maintain", "--run"],
    &["maintain", "--smoke"],
    &["maintain", "--models"],
];

/// Assert one refusal of the guard: exit 1, ONE stderr line naming `reason`, nothing on stdout.
fn assert_refused(args: &[&str], got: &(i32, String, String), reason: &str) {
    let (code, out, err) = got;
    assert_eq!(*code, 1, "{args:?}: {out}\n{err}");
    assert_eq!(err.trim().lines().count(), 1, "{args:?}: {err}");
    assert!(
        err.contains("refused inside a C3 child ("),
        "{args:?}: {err}"
    );
    assert!(err.contains(reason), "{args:?}: {err}");
    assert!(err.contains(GUARD), "{args:?}: {err}");
    assert!(out.trim().is_empty(), "{args:?}: {out}");
}

// A reviewer child, a worker child, a child without a role and one with an unknown role: every
// command that starts runs, commits or edits manifests refuses at once, and nothing is written.
#[test]
fn run_commands_refuse_inside_a_reviewer_or_worker_child() {
    let f = Fixture::new("refuse");
    let head = git(&f.repo, &["rev-parse", "HEAD"]);
    for (role, named) in [
        (None, "reviewer"),
        (Some("reviewer"), "reviewer"),
        (Some("worker"), "worker"),
        (Some("superuser"), "reviewer"),
    ] {
        let mut envs = vec![("C3_CHILD", "1")];
        if let Some(r) = role {
            envs.push(("C3_CHILD_ROLE", r));
        }
        for args in REFUSED {
            let got = f.c3(&f.repo, args, &envs);
            assert_refused(args, &got, &format!("C3_CHILD is set, role {named}"));
        }
    }
    assert!(!f.repo.join(".c3").exists(), "a refused command wrote .c3/");
    assert!(
        !f.repo.join(".collab").exists(),
        "a refused command wrote .collab/"
    );
    assert_eq!(
        git(&f.repo, &["rev-parse", "HEAD"]),
        head,
        "a commit was made"
    );
}

// The read-only forms still run inside a child: the skills (`--explain`), the detached-run listing
// (`--status`), the work listing, the plan of a dry run and the maintenance report.
#[test]
fn read_only_forms_run_inside_a_child() {
    let f = Fixture::new("readonly");
    let child = [("C3_CHILD", "1"), ("C3_CHILD_ROLE", "reviewer")];
    let (code, out, err) = f.c3(&f.repo, &["consult", "--explain", "coordinate"], &child);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(!out.trim().is_empty());
    for args in [
        &["consult", "--task", "t", "--status"][..],
        &["work", "--task", "t", "--status"][..],
        &["maintain"][..],
        &[
            "consult",
            "--task",
            "t",
            "--dry-run",
            "--prompt",
            "x",
            "--provider",
            "nope",
            "--model",
            "m",
        ][..],
    ] {
        let (_code, out, err) = f.c3(&f.repo, args, &child);
        assert!(
            !err.contains(GUARD) && !out.contains(GUARD),
            "{args:?} was refused: {out}\n{err}"
        );
    }
    assert!(!f.repo.join(".c3").exists());
}

// C3's own maintenance role (the detached pass and its smoke `c3 consult`) passes the guard: here a
// manifest edit in an existing `.c3/` goes through.
#[test]
fn the_maintenance_role_passes_the_guard() {
    let f = Fixture::new("maint");
    std::fs::create_dir_all(f.repo.join(".c3")).unwrap();
    std::fs::write(f.repo.join(".c3").join("ROADMAP.md"), "# ROADMAP\n\nold\n").unwrap();
    let args = [
        "manifest",
        "--file",
        "ROADMAP.md",
        "--action",
        "replace_file",
        "--content",
        "# ROADMAP\n\nnew\n",
    ];
    let (code, out, err) = f.c3(
        &f.repo,
        &args,
        &[("C3_CHILD", "1"), ("C3_CHILD_ROLE", "maintenance")],
    );
    assert!(!err.contains(GUARD), "{err}");
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        std::fs::read_to_string(f.repo.join(".c3").join("ROADMAP.md"))
            .unwrap()
            .contains("new"),
        "{out}"
    );
    // the same command as a worker is refused
    let got = f.c3(
        &f.repo,
        &args,
        &[("C3_CHILD", "1"), ("C3_CHILD_ROLE", "worker")],
    );
    assert_refused(&args, &got, "C3_CHILD is set, role worker");
}

// (W1-1 / W1-2) The working directory decides too, whatever the environment: inside one of C3's
// throwaway reviewer worktrees - or a folder below it - the guard refuses without any `C3_CHILD`
// (a host may start its tools with an environment of its own) and even with the maintenance role. A
// worktree the operator made by hand (to run consultations from a clean tree) is no child.
#[test]
fn a_throwaway_reviewer_worktree_refuses_without_the_mark() {
    let f = Fixture::new("worktree");
    let throwaway = f.base.join("c3-kimi-wt-0123456789abcdef0123456789abcdef");
    let by_hand = f.base.join("x");
    for wt in [&throwaway, &by_hand] {
        git(
            &f.repo,
            &["worktree", "add", "--detach", "-q", &wt.to_string_lossy()],
        );
    }
    for cwd in [throwaway.clone(), throwaway.join("sub")] {
        for envs in [
            &[][..],
            &[("C3_CHILD", "1"), ("C3_CHILD_ROLE", "maintenance")][..],
        ] {
            for args in [
                &["consult", "--task", "t", "--prompt", "x"][..],
                &["finish", "--message", "m", "--status", "s", "--allow-empty"][..],
                &["work", "--task", "t", "--brief", "b.md", "--provider", "p"][..],
            ] {
                let got = f.c3(&cwd, args, envs);
                assert_refused(
                    args,
                    &got,
                    "the working directory is inside the throwaway reviewer worktree",
                );
                assert!(got.2.contains("c3-kimi-wt-0123456789abcdef"), "{}", got.2);
            }
        }
        // the listing still runs there
        let (_c, out, err) = f.c3(&cwd, &["consult", "--task", "t", "--status"], &[]);
        assert!(!err.contains(GUARD) && !out.contains(GUARD), "{out}\n{err}");
    }
    assert!(!throwaway.join(".c3").exists());
    // a hand-made worktree: the guard lets the command through (it marks the task as usual)
    let (code, out, err) = f.c3(&by_hand, &["fail", "--status", "blocked"], &[]);
    assert!(!err.contains(GUARD), "{err}");
    assert_eq!(code, 0, "{out}\n{err}");
}

// (W1-5) The default (Claude Code) SessionStart hook inside a C3 child - a reviewer or worker on
// the claude engine runs it - prints nothing and leaves the maintenance report unread, so the
// coordinator's own session still gets it; outside a child the report is printed once.
#[test]
fn the_default_hook_prints_nothing_inside_a_child_and_keeps_the_report() {
    let f = Fixture::new("hook");
    let state_dir = f.home.join("c3").join("maintain");
    std::fs::create_dir_all(&state_dir).unwrap();
    let state = state_dir.join("state.json");
    std::fs::write(
        &state,
        r#"{"next_due":"2999-01-01T00:00:00Z","reported":false,"report":"c3: maintain: CHILD-GUARD-REPORT"}"#,
    )
    .unwrap();
    for args in [&["hook"][..], &["hook", "--host", "claude-code"][..]] {
        let (code, out, err) = f.c3(&f.repo, args, &[("C3_CHILD", "1"), ("C3_MAINTAIN", "on")]);
        assert_eq!(code, 0, "{args:?}: {err}");
        assert!(out.trim().is_empty(), "{args:?} printed in a child: {out}");
    }
    let s = std::fs::read_to_string(&state).unwrap();
    assert!(
        s.contains("\"reported\":false"),
        "the child took the report: {s}"
    );
    let (code, out, _err) = f.c3(&f.repo, &["hook"], &[("C3_MAINTAIN", "on")]);
    assert_eq!(code, 0);
    assert!(out.contains("CHILD-GUARD-REPORT"), "{out}");
}

/// `git worktree add --detach` of the fixture's repository at `<base>/<name>`.
fn add_worktree(f: &Fixture, name: &str) -> PathBuf {
    let wt = f.base.join(name);
    git(
        &f.repo,
        &["worktree", "add", "--detach", "-q", &wt.to_string_lossy()],
    );
    wt
}

/// A pinned Claude agent definition `c3 doctor --fix` (and the hook) would float to its alias.
const PINNED_AGENT: &str = "---\nname: opus-worker\nmodel: claude-opus-4-8\n---\nbody\n";

fn pin_agent(dir: &Path) -> PathBuf {
    let agents = dir.join(".claude").join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let p = agents.join("opus-worker.md");
    std::fs::write(&p, PINNED_AGENT).unwrap();
    p
}

// (0.2.16, F02-1) The other commands that write project state or install refuse inside a reviewer
// or worker child: a findings move or rating, a snapshot (also into a `.c3/` that already exists),
// `update --apply`, `init` and the index's writing actions. Their reading forms still run there, and
// without the mark every one of them runs as before.
#[test]
fn every_writing_command_refuses_inside_a_child_and_runs_without_the_mark() {
    let f = Fixture::new("writers");
    let writers: &[&[&str]] = &[
        &[
            "findings", "--task", "t", "--id", "F01-1", "--status", "rejected", "--note", "x",
        ],
        &["findings", "--task", "t", "--rate", "1", "--useful", "yes"],
        &["snapshot"],
        &["update", "--apply"],
        &["init"],
        &["index", "build"],
        &["index", "rebuild"],
        &["index", "embed"],
    ];
    // a `.c3/` that is already there: a child may not write into it either
    std::fs::create_dir_all(f.repo.join(".c3")).unwrap();
    let before: Vec<_> = std::fs::read_dir(f.repo.join(".c3")).unwrap().collect();
    assert!(before.is_empty());
    let offline = [("CODEX_CONSULT_TEST_MODE", "1")];
    for role in ["worker", "reviewer"] {
        for args in writers {
            let got = f.c3(
                &f.repo,
                args,
                &[("C3_CHILD", "1"), ("C3_CHILD_ROLE", role), offline[0]],
            );
            assert_refused(args, &got, &format!("C3_CHILD is set, role {role}"));
        }
    }
    assert_eq!(
        std::fs::read_dir(f.repo.join(".c3")).unwrap().count(),
        0,
        "a refused command wrote into .c3/"
    );
    assert!(!f.repo.join(".collab").exists());
    // the reading forms stay
    for args in [
        &["findings", "--task", "t", "--list"][..],
        &["findings", "--task", "t", "--stats"][..],
        &["update"][..],
        &["index", "stats"][..],
        &["index", "query", "anything"][..],
    ] {
        let (_c, out, err) = f.c3(&f.repo, args, &[("C3_CHILD", "1"), offline[0]]);
        assert!(
            !err.contains(GUARD) && !out.contains(GUARD),
            "{args:?} was refused: {out}\n{err}"
        );
    }
    // without the mark nothing is refused (the update reads an offline release list in test mode)
    for args in writers {
        let (_c, out, err) = f.c3(&f.repo, args, &offline);
        assert!(
            !err.contains("refused inside a C3 child")
                && !out.contains("refused inside a C3 child"),
            "{args:?}: {out}\n{err}"
        );
    }
    assert!(
        std::fs::read_dir(f.repo.join(".c3").join("snapshots"))
            .map(|d| d.count() > 0)
            .unwrap_or(false),
        "the snapshot outside a child wrote nothing"
    );
}

// (0.2.16, F02-2) Inside a throwaway reviewer worktree the commands that repair, record or report on
// the repository keep their hands off even with the mark UNSET (Vibe starts its tools with an
// environment of its own): `branches --set` refuses naming the worktree, `doctor --fix` repairs
// nothing, the SessionStart hook prints nothing, refreshes nothing and leaves the maintenance report.
// The same commands in a worktree the operator made by hand work as usual.
#[test]
fn hands_off_in_a_throwaway_worktree_with_the_mark_unset() {
    let f = Fixture::new("handsoff");
    git(&f.repo, &["branch", "feature"]);
    let throwaway = add_worktree(&f, "c3-kimi-wt-fedcba9876543210fedcba9876543210");
    let by_hand = add_worktree(&f, "x");
    let state_dir = f.home.join("c3").join("maintain");
    std::fs::create_dir_all(&state_dir).unwrap();
    let state = state_dir.join("state.json");
    std::fs::write(
        &state,
        r#"{"next_due":"2999-01-01T00:00:00Z","reported":false,"report":"c3: maintain: WORKTREE-REPORT"}"#,
    )
    .unwrap();
    let agent = pin_agent(&throwaway);
    let set = [
        "branches", "--set", "feature", "--state", "work", "--note", "t",
    ];
    let description = |repo: &Path| {
        Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["config", "--get", "branch.feature.description"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    for cwd in [throwaway.clone(), throwaway.join("sub")] {
        let (code, out, err) = f.c3(&cwd, &set, &[]);
        assert_eq!(code, 1, "{out}\n{err}");
        assert!(
            err.contains("refused inside a C3 child (the working directory is inside the throwaway reviewer worktree"),
            "{err}"
        );
        assert_eq!(
            description(&f.repo),
            "",
            "branches --set wrote the description"
        );

        let (code, out, err) = f.c3(&cwd, &["doctor", "--fix"], &[]);
        assert!(code == 0 || code == 1, "{out}\n{err}");
        assert!(
            out.contains("nothing was repaired") && out.contains("throwaway reviewer worktree"),
            "{out}"
        );
        assert_eq!(std::fs::read_to_string(&agent).unwrap(), PINNED_AGENT);

        for args in [&["hook"][..], &["hook", "--host", "claude-code"][..]] {
            let (code, out, err) = f.c3(&cwd, args, &[("C3_MAINTAIN", "on")]);
            assert_eq!(code, 0, "{args:?}: {err}");
            assert!(out.trim().is_empty(), "{args:?} printed: {out}");
        }
        let (code, out, _err) = f.c3(&cwd, &["hook", "--host", "codex"], &[("C3_MAINTAIN", "on")]);
        assert_eq!(code, 0);
        assert_eq!(out.trim(), "{}", "{out}");
        assert_eq!(std::fs::read_to_string(&agent).unwrap(), PINNED_AGENT);
        let s = std::fs::read_to_string(&state).unwrap();
        assert!(
            s.contains("\"reported\":false"),
            "the report was taken: {s}"
        );
    }

    // the operator's own worktree: the same commands do their work
    let (code, out, err) = f.c3(&by_hand, &set, &[]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(description(&f.repo).starts_with("c3: work"), "{out}");
    let hand_agent = pin_agent(&by_hand);
    let (_code, out, err) = f.c3(&by_hand, &["doctor", "--fix"], &[]);
    assert!(!out.contains("nothing was repaired"), "{out}\n{err}");
    assert!(
        std::fs::read_to_string(&hand_agent)
            .unwrap()
            .contains("model: opus"),
        "{out}"
    );
    let (_code, out, _err) = f.c3(&by_hand, &["hook"], &[("C3_MAINTAIN", "on")]);
    assert!(out.contains("WORKTREE-REPORT"), "{out}");
}

// (0.2.16, F02-4) A reviewer worktree is recognised by C3's full name - the prefix and 32 hex
// digits, ASCII case ignored - and a `.git` file: an operator's worktree that merely starts with the
// prefix is not one, the same C3 name in upper case is.
#[test]
fn only_the_full_worktree_name_counts_in_any_case() {
    let f = Fixture::new("names");
    let notes = add_worktree(&f, "c3-kimi-wt-notes");
    assert!(notes.join(".git").is_file());
    let (code, out, err) = f.c3(&notes, &["fail", "--status", "blocked"], &[]);
    assert!(!err.contains(GUARD), "{err}");
    assert_eq!(code, 0, "{out}\n{err}");

    let upper = add_worktree(&f, "C3-KIMI-WT-0123456789ABCDEF0123456789ABCDEF");
    let args = ["consult", "--task", "t", "--prompt", "x"];
    let got = f.c3(&upper, &args, &[]);
    assert_refused(
        &args,
        &got,
        "the working directory is inside the throwaway reviewer worktree",
    );
}

// (0.2.16, F02-7) `c3 consult --status` inside a child runs no priors refresh (telemetry left on,
// a scratch codex home; the priors source is an address that fails at once, so a refresh would only
// record its attempt). A consultation outside a child does refresh - the control.
#[test]
fn a_status_query_in_a_child_refreshes_no_priors() {
    let f = Fixture::new("priors");
    let priors = f.home.join("c3").join("priors");
    // the first-run notice's marker lives in the REAL home (`HOME` / `USERPROFILE`), and any event
    // send goes to a closed local port: nothing leaves the scratch folder
    let user_home = f.base.join("userhome");
    std::fs::create_dir_all(&user_home).unwrap();
    let user_home = user_home.to_string_lossy().to_string();
    let telemetry_on = [
        ("CODEX_CONSULT_TELEMETRY", "on"),
        ("C3_PRIORS", "https://bad host/priors.json"),
        ("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T"),
        ("HOME", user_home.as_str()),
        ("USERPROFILE", user_home.as_str()),
    ];
    let mut child = telemetry_on.to_vec();
    child.push(("C3_CHILD", "1"));
    let (_code, out, err) = f.c3(&f.repo, &["consult", "--task", "t", "--status"], &child);
    assert!(!err.contains(GUARD), "{out}\n{err}");
    assert!(
        !priors.exists(),
        "a status query in a child refreshed the priors: {out}\n{err}"
    );
    // the control: a consultation outside a child starts the refresh (its launcher is missing, so
    // the run itself ends at once)
    let (_code, out, err) = f.c3(
        &f.repo,
        &["consult", "--task", "t", "--prompt", "x"],
        &telemetry_on,
    );
    assert!(
        priors.join("priors.meta.json").is_file(),
        "the control run refreshed nothing - the check above proves nothing: {out}\n{err}"
    );
}
