//! (0.2.16, W1-2 / W1-5) The run guard of the `c3` CLI, end to end through the real binary: a
//! reviewer or worker child C3 started (`C3_CHILD` set, `C3_CHILD_ROLE` not `maintenance`), or any
//! process whose working directory lies in one of C3's throwaway reviewer worktrees, cannot start a
//! consultation, a panel, a worker or a maintenance pass, commit, mark a task or edit a manifest -
//! one refusal line naming the reason, exit 1, nothing written. The read-only forms still run, C3's
//! own maintenance role passes, and a worktree the operator made by hand is no child. The default
//! SessionStart hook prints nothing inside a child and leaves the maintenance report to the
//! coordinator. (0.2.16, F04) The guard denies by default: the tables below hold every writing form
//! of the binary's classification and the reading forms a child still runs; a host hook decides
//! after entering the event's workspace.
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

/// A scratch git repository with one commit, its own codex home (empty) and user home beside it.
struct Fixture {
    base: PathBuf,
    repo: PathBuf,
    home: PathBuf,
    /// `HOME` / `USERPROFILE` of every run (the first-run notice's marker and any user-level file
    /// stay in the scratch folder).
    user: String,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let base = scratch(tag);
        let repo = base.join("repo");
        let home = base.join("codex-home");
        let user = base.join("user-home");
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        let user = user.to_string_lossy().into_owned();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@example.com"]);
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "commit.gpgsign", "false"]);
        std::fs::write(repo.join(".gitignore"), ".c3/\n.collab/\n").unwrap();
        std::fs::write(repo.join("sub").join("a.txt"), "a\n").unwrap();
        std::fs::write(repo.join("b.md"), "# brief\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "init"]);
        Fixture {
            base,
            repo,
            home,
            user,
        }
    }

    /// Claude Code's config dir of every run.
    fn claude_dir(&self) -> PathBuf {
        self.base.join("claude-config")
    }

    /// Make that folder with a settings file that lacks the idle-compaction key, and return the file.
    fn claude_settings(&self) -> PathBuf {
        std::fs::create_dir_all(self.claude_dir()).unwrap();
        let p = self.claude_dir().join("settings.json");
        std::fs::write(&p, "{}").unwrap();
        p
    }

    /// `c3 <args>` in `cwd` with the child mark, the host markers and the test-mode switches
    /// cleared, then `envs` set. Returns (exit code, stdout, stderr).
    fn c3(&self, cwd: &Path, args: &[&str], envs: &[(&str, &str)]) -> (i32, String, String) {
        self.c3_stdin(cwd, args, envs, None)
    }

    /// [`Fixture::c3`] with `input` on stdin (`None`: stdin closed at once).
    fn c3_stdin(
        &self,
        cwd: &Path,
        args: &[&str],
        envs: &[(&str, &str)],
        input: Option<&[u8]>,
    ) -> (i32, String, String) {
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
            .env("C3_MAINTAIN", "off")
            .env("HOME", &self.user)
            .env("USERPROFILE", &self.user)
            // (idle-compact) absent, so nothing is written, unless a test makes the folder
            .env("CLAUDE_CONFIG_DIR", self.claude_dir())
            .env_remove("C3_IDLE_COMPACT_MIN_TOKENS");
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let out = match input {
            None => cmd.output().expect("spawn c3"),
            Some(bytes) => {
                use std::io::Write;
                let mut child = cmd
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .expect("spawn c3");
                let mut stdin = child.stdin.take().unwrap();
                stdin.write_all(bytes).unwrap();
                drop(stdin);
                child.wait_with_output().expect("wait for c3")
            }
        };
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

/// (0.2.16, F04) Every writing form of the run guard's table (`child_gate` in `src/main.rs`): inside
/// a reviewer or worker child, or a throwaway reviewer worktree, each is refused before it starts.
const WRITING_FORMS: &[&[&str]] = &[
    &["consult", "--task", "t", "--prompt", "x"],
    &["consult", "--task", "t", "--panel", "--brief", "b.md"],
    &["consult", "--task", "t", "--detach", "--prompt", "x"],
    &["consult", "--task", "t", "--status", "--wait"],
    &["consult", "--task", "t", "--wait"],
    &["consult", "--task", "t", "--status", "--prune"],
    &["consult", "--task", "t", "--kick", "--member", "01"],
    &["panel"],
    &[
        "findings", "--task", "t", "--id", "F01-1", "--status", "rejected", "--note", "x",
    ],
    &["findings", "--task", "t", "--rate", "1", "--useful", "yes"],
    &["complain", "x"],
    &["forget-me"],
    &["arena", "--forget"],
    &["arena", "--confirm-github"],
    &["arena", "--forget-github"],
    &["dashboard", "--add", "."],
    &["telemetry", "--backfill-ratings"],
    &["telemetry", "--backfill-ratings", "--dry-run"],
    &["telemetry", "--flush"],
    &["telemetry", "--forget"],
    &["pack", "--brief", "b.md", "--out", "p.md"],
    &["explain", "--claim", "c"],
    &["snapshot"],
    &["index", "build"],
    &["index", "rebuild"],
    &["index", "embed"],
    &["router", "simulate", "--runs", "1", "--rounds", "1"],
    &["router", "priors", "status"],
    &["router", "priors", "fetch"],
    &["router", "priors", "clear"],
    &["work", "--task", "t", "--brief", "b.md", "--provider", "p"],
    &["work", "--task", "t", "--wait"],
    &["work", "--task", "t", "--resume"],
    &["work", "--task", "t", "--kick"],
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
    &["init"],
    &[
        "branches", "--set", "feature", "--state", "work", "--note", "t",
    ],
    &["branches", "--clear", "feature"],
    &[
        "branches",
        "--record-unknown",
        "--state",
        "parked",
        "--note",
        "t",
    ],
    &["branches", "--default", "main"],
    &["branches", "--close", "feature"],
    &["scout", "../elsewhere"],
    &["fetch", "*.txt"],
    &["update"],
    &["update", "--apply"],
    &["maintain", "--run"],
    &["maintain", "--run", "--dry-run"],
    &["maintain", "--smoke"],
    &["maintain", "--models"],
    &[
        "budget",
        "set",
        "p",
        "--used",
        "10%",
        "--resets",
        "2026-12-31",
    ],
];

/// The writing forms the unmarked run of [`every_writing_form_refuses_and_runs_without_the_mark`]
/// leaves out: a maintenance pass, smoke or model step would update this machine's engine CLIs and
/// ask the vendors' model lists, a panel would seat this machine's reviewers, and a detached
/// consultation would outlive the test.
fn runs_unmarked_here(args: &[&str]) -> bool {
    !(args[0] == "maintain" || args.contains(&"--panel") || args.contains(&"--detach"))
}

/// (0.2.16, F04) The reading forms a child still runs: the CLI forms of the tools the MCP server
/// offers a child, the short list of local status reads, and `doctor` (it keeps its own hands off).
const READING_FORMS: &[&[&str]] = &[
    &["providers", "--no-network"],
    &["consult", "--task", "t", "--status"],
    &["consult", "--explain", "coordinate"],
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
    ],
    &["findings", "--task", "t", "--list"],
    &["findings", "--task", "t", "--stats"],
    &["scoreboard"],
    &["telemetry", "status"],
    &["index", "stats"],
    &["index", "query", "anything"],
    &["index", "peers"],
    &["router", "explain", "--purpose", "diff-review"],
    &["router", "replay", "--task", "t"],
    &["work", "--task", "t", "--status"],
    &["maintain"],
    &["budget", "show"],
    &["branches"],
    &["arena"],
    &["dashboard", "--once", "--json"],
    &["doctor"],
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

/// The switches every run of the writing forms carries, so that a guard that let one through would
/// still reach nothing: the release check reads an offline list (test mode), events go to a closed
/// local port.
const SEALED: &[(&str, &str)] = &[
    ("CODEX_CONSULT_TEST_MODE", "1"),
    ("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T"),
];

/// `envs` after [`SEALED`].
fn sealed<'a>(envs: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut all = SEALED.to_vec();
    all.extend_from_slice(envs);
    all
}

/// Whether a git config key is set in `repo`.
fn git_config(repo: &Path, key: &str) -> String {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["config", "--get", key])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// The entries of `dir` (none when it does not exist).
fn entries(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

// (0.2.16, F04) A reviewer child, a worker child, a child without a role and one with an unknown
// role: EVERY writing form of the guard's table refuses at once - also into a `.c3/` that is already
// there - and nothing is written: no project state, no commit, no branch record, nothing under the
// codex home (no budget snapshot, no update cache, no telemetry, no priors).
#[test]
fn run_commands_refuse_inside_a_reviewer_or_worker_child() {
    let f = Fixture::new("refuse");
    git(&f.repo, &["branch", "feature"]);
    std::fs::create_dir_all(f.repo.join(".c3")).unwrap();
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
        for args in WRITING_FORMS {
            let got = f.c3(&f.repo, args, &sealed(&envs));
            assert_refused(args, &got, &format!("C3_CHILD is set, role {named}"));
        }
    }
    assert_eq!(
        entries(&f.repo.join(".c3")),
        Vec::<String>::new(),
        "a refused command wrote into .c3/"
    );
    assert!(
        !f.repo.join(".collab").exists(),
        "a refused command wrote .collab/"
    );
    assert!(!f.repo.join("p.md").exists(), "a refused pack wrote");
    assert_eq!(
        git(&f.repo, &["rev-parse", "HEAD"]),
        head,
        "a commit was made"
    );
    assert_eq!(git_config(&f.repo, "branch.feature.description"), "");
    assert_eq!(git_config(&f.repo, "c3.defaultBranch"), "");
    assert_eq!(
        entries(&f.home),
        Vec::<String>::new(),
        "a refused command wrote under the codex home"
    );
}

// (0.2.16, F04) The same table inside a throwaway reviewer worktree with the mark UNSET refuses
// naming the worktree and writes nothing; without the mark in an ordinary checkout no form is
// refused (the forms that would reach this machine's engines or outlive the test are left out of
// that run, see `runs_unmarked_here`) - and the controls show that they do write there.
#[test]
fn every_writing_form_refuses_and_runs_without_the_mark() {
    let f = Fixture::new("writers");
    git(&f.repo, &["branch", "feature"]);
    let throwaway = add_worktree(&f, "c3-kimi-wt-0123456789abcdef0123456789abcdef");
    let head = git(&f.repo, &["rev-parse", "HEAD"]);
    for args in WRITING_FORMS {
        let got = f.c3(&throwaway, args, &sealed(&[]));
        assert_refused(
            args,
            &got,
            "the working directory is inside the throwaway reviewer worktree",
        );
    }
    assert!(!throwaway.join(".c3").exists());
    assert!(!throwaway.join(".collab").exists());
    assert_eq!(git(&f.repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git_config(&f.repo, "branch.feature.description"), "");
    assert_eq!(entries(&f.home), Vec::<String>::new());

    for args in WRITING_FORMS.iter().filter(|a| runs_unmarked_here(a)) {
        let (_c, out, err) = f.c3(&f.repo, args, &sealed(&[]));
        assert!(
            !err.contains("refused inside a C3 child")
                && !out.contains("refused inside a C3 child"),
            "{args:?}: {out}\n{err}"
        );
    }
    assert!(
        !entries(&f.repo.join(".c3").join("snapshots")).is_empty(),
        "the snapshot outside a child wrote nothing"
    );
    assert!(
        f.home.join("c3-budget").join("p.json").is_file(),
        "budget set outside a child wrote no snapshot"
    );
}

// (0.2.16, F04) The reading forms still run inside a child - the CLI forms of the child MCP tools,
// the local status reads and `doctor` - and write no project state.
#[test]
fn read_only_forms_run_inside_a_child() {
    let f = Fixture::new("readonly");
    for role in ["reviewer", "worker"] {
        let child = [("C3_CHILD", "1"), ("C3_CHILD_ROLE", role)];
        let (code, out, err) = f.c3(&f.repo, &["consult", "--explain", "coordinate"], &child);
        assert_eq!(code, 0, "{out}\n{err}");
        assert!(!out.trim().is_empty());
        for args in READING_FORMS {
            let (_code, out, err) = f.c3(&f.repo, args, &sealed(&child));
            assert!(
                !err.contains("refused inside a C3 child")
                    && !out.contains("refused inside a C3 child"),
                "{args:?} was refused: {out}\n{err}"
            );
        }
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

// (0.2.16, F02-2) Inside a throwaway reviewer worktree the commands that repair, record or report on
// the repository keep their hands off even with the mark UNSET (Vibe starts its tools with an
// environment of its own): `branches --set` refuses naming the worktree, `doctor --fix` repairs
// nothing, the SessionStart hook prints nothing, refreshes nothing and leaves the maintenance report.
// The same commands in a worktree the operator made by hand work as usual.
#[test]
fn hands_off_in_a_throwaway_worktree_with_the_mark_unset() {
    let f = Fixture::new("handsoff");
    let settings = f.claude_settings();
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
        // (idle-compact) neither the hook nor `doctor --fix` wrote the person's Claude Code settings
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{}");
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
// record its attempt). A consultation outside a child does refresh - the control. (0.2.23) Both in
// the plugin-compat run, the only one whose draw weighs ratings; C3's own run fetches none at all.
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
    let one = ["consult", "--task", "t", "--prompt", "x"];
    let (_code, out, err) = f.c3(&f.repo, &one, &telemetry_on);
    assert!(
        !priors.exists(),
        "a run whose draw weighs no ratings fetched them: {out}\n{err}"
    );
    let mut compat = telemetry_on.to_vec();
    compat.push(("C3_PLUGIN_COMPAT", "1"));
    let mut child = compat.clone();
    child.push(("C3_CHILD", "1"));
    let (_code, out, err) = f.c3(&f.repo, &["consult", "--task", "t", "--status"], &child);
    assert!(!err.contains(GUARD), "{out}\n{err}");
    assert!(
        !priors.exists(),
        "a status query in a child refreshed the priors: {out}\n{err}"
    );
    // the control: a consultation outside a child starts the refresh (its launcher is missing, so
    // the run itself ends at once)
    let (_code, out, err) = f.c3(&f.repo, &one, &compat);
    assert!(
        priors.join("priors.meta.json").is_file(),
        "the control run refreshed nothing - the check above proves nothing: {out}\n{err}"
    );
}

/// A task `t` under `<dir>/.collab/` with one consultation and one rating of it that carries no
/// `telemetry_sent` - what `c3 telemetry --backfill-ratings` spools and then marks as sent.
fn unsent_rating(dir: &Path) -> PathBuf {
    let task = dir.join(".collab").join("t");
    std::fs::create_dir_all(&task).unwrap();
    std::fs::write(
        task.join("sessions.json"),
        r#"{"task_id":"t","codex":{"consults":[{"n":1,"when":"2026-12-01T10:00:00Z","purpose":"diff-review","consult_id":"c-1","lineage":"openai"}]}}"#,
    )
    .unwrap();
    let findings = task.join("findings.json");
    std::fs::write(
        &findings,
        r#"{"task_id":"t","findings":[],"ratings":[{"n":1,"consult_id":"c-1","useful":"yes","when":"2026-12-01T11:00:00Z"}]}"#,
    )
    .unwrap();
    findings
}

// (0.2.16, F04-1, Grok's RC1) `c3 telemetry --backfill-ratings` with telemetry on and an unsent
// rating writes no `telemetry_sent` and spools nothing inside a reviewer or worker child or a
// throwaway reviewer worktree (mark unset); outside a child the same run marks the rating - the
// control.
#[test]
fn a_backfill_in_a_child_writes_no_telemetry_sent() {
    let f = Fixture::new("backfill");
    let throwaway = add_worktree(&f, "c3-kimi-wt-abcdefabcdefabcdefabcdefabcdef01");
    let in_repo = unsent_rating(&f.repo);
    let in_worktree = unsent_rating(&throwaway);
    let before = std::fs::read(&in_repo).unwrap();
    let telemetry = f.home.join("c3").join("telemetry");
    let on = [
        ("CODEX_CONSULT_TELEMETRY", "on"),
        ("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T"),
    ];
    let args = ["telemetry", "--backfill-ratings"];
    for role in ["worker", "reviewer"] {
        let mut envs = on.to_vec();
        envs.extend([("C3_CHILD", "1"), ("C3_CHILD_ROLE", role)]);
        let got = f.c3(&f.repo, &args, &envs);
        assert_refused(&args, &got, &format!("C3_CHILD is set, role {role}"));
        assert_eq!(std::fs::read(&in_repo).unwrap(), before, "{role}");
    }
    let got = f.c3(&throwaway, &args, &on);
    assert_refused(
        &args,
        &got,
        "the working directory is inside the throwaway reviewer worktree",
    );
    assert_eq!(std::fs::read(&in_worktree).unwrap(), before);
    assert!(
        !telemetry.exists(),
        "a refused backfill spooled: {:?}",
        entries(&telemetry)
    );
    // the control: outside a child the rating is spooled and marked
    let (code, out, err) = f.c3(&f.repo, &args, &on);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        std::fs::read_to_string(&in_repo)
            .unwrap()
            .contains("\"telemetry_sent\""),
        "the control backfill marked nothing - the checks above prove nothing: {out}\n{err}"
    );
}

// (0.2.16, F04-2) `c3 budget set` inside a reviewer or worker child writes no snapshot under the
// codex home; `budget show` still runs there; outside a child the snapshot is written.
#[test]
fn budget_set_in_a_child_writes_no_snapshot() {
    let f = Fixture::new("budget");
    let snapshots = f.home.join("c3-budget");
    let args = [
        "budget",
        "set",
        "p",
        "--used",
        "10%",
        "--resets",
        "2026-12-31",
    ];
    for role in ["worker", "reviewer"] {
        let got = f.c3(
            &f.repo,
            &args,
            &[("C3_CHILD", "1"), ("C3_CHILD_ROLE", role)],
        );
        assert_refused(&args, &got, &format!("C3_CHILD is set, role {role}"));
        assert!(!snapshots.exists(), "{role}: {:?}", entries(&snapshots));
    }
    let (code, out, err) = f.c3(&f.repo, &["budget", "show"], &[("C3_CHILD", "1")]);
    assert_eq!(code, 0, "{out}\n{err}");
    let (code, out, err) = f.c3(&f.repo, &args, &[]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(snapshots.join("p.json").is_file(), "{out}");
}

// (0.2.16, F04-3, Grok's RC2) A host hook started in the MAIN checkout with the mark unset, whose
// event names a throwaway reviewer worktree (or a folder below it) as its `cwd`, decides after
// entering that workspace: the JSON hosts answer `{}`, the plain-text hosts print nothing, and the
// update check writes no cache. The same event naming the operator's own worktree gets the
// coordinator lines and refreshes the cache - the control.
#[test]
fn a_hook_whose_event_names_a_throwaway_worktree_stays_silent() {
    let f = Fixture::new("hookcwd");
    let settings = f.claude_settings();
    let throwaway = add_worktree(&f, "c3-kimi-wt-00112233445566778899aabbccddeeff");
    let by_hand = add_worktree(&f, "y");
    let cache = f.home.join("c3").join("update-check.json");
    // the release check on, against an offline list (test mode): a check writes the cache
    let check_on = [("C3_UPDATE_CHECK", "on"), ("CODEX_CONSULT_TEST_MODE", "1")];
    let event = |dir: &Path| {
        serde_json::json!({
            "hook_event_name": "SessionStart",
            "session_id": "s",
            "source": "startup",
            "cwd": dir.to_string_lossy(),
        })
        .to_string()
    };
    let hosts = [
        ("codex", "{}"),
        ("kimi-code", "{}"),
        ("antigravity", "{}"),
        ("zcode", "{}"),
        ("grok", "{}"),
        ("vibe", "{}"),
        ("qwen-code", ""),
        ("mcode", ""),
    ];
    for dir in [throwaway.clone(), throwaway.join("sub")] {
        let payload = event(&dir);
        for (host, silent) in hosts {
            let (code, out, err) = f.c3_stdin(
                &f.repo,
                &["hook", "--host", host],
                &check_on,
                Some(payload.as_bytes()),
            );
            assert_eq!(code, 0, "{host}: {err}");
            assert_eq!(out.trim(), silent, "{host} printed for {}", dir.display());
            assert!(!cache.exists(), "{host} wrote the update cache");
            assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{}", "{host}");
        }
    }
    let (code, out, err) = f.c3_stdin(
        &f.repo,
        &["hook", "--host", "codex"],
        &check_on,
        Some(event(&by_hand).as_bytes()),
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("c3:coordinate"), "{out}");
    assert!(
        cache.is_file(),
        "the control hook wrote no update cache - the checks above prove nothing: {out}"
    );
    assert_ne!(std::fs::read_to_string(&settings).unwrap(), "{}", "{out}");
}

/// (0.2.16, F06-1) A loopback stand-in for the z.ai quota host (`CODEX_CONSULT_TEST_BUDGET_BASE`,
/// test mode only): it answers every request with one 5-hour window at 10 % resetting in two
/// hours, and counts the requests.
struct QuotaStub {
    base: String,
    hits: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl QuotaStub {
    fn start() -> QuotaStub {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let mut head = Vec::new();
                let mut chunk = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => head.extend_from_slice(&chunk[..n]),
                    }
                }
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let reset_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() + 2 * 3_600_000)
                    .unwrap_or(0);
                let body = format!(
                    r#"{{"code":200,"msg":"Operation successful","data":{{"limits":[{{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":10,"nextResetTime":{reset_ms}}}]}},"success":true}}"#
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        QuotaStub { base, hits }
    }

    fn hits(&self) -> usize {
        self.hits.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// A stand-in launcher `name` in `dir` that prints `line` whatever it is asked (`--version`,
/// `login status`) and does nothing else.
fn fake_launcher(dir: &Path, name: &str, line: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let p = dir.join(format!("{name}.cmd"));
        std::fs::write(&p, format!("@echo off\r\necho {line}\r\n")).unwrap();
        p
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho '{line}'\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

/// [`fake_launcher`] that also appends the arguments of every start to `log` - a tracer: an empty
/// log proves the launcher was never started.
fn tracer_launcher(dir: &Path, name: &str, line: &str, log: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let p = dir.join(format!("{name}.cmd"));
        std::fs::write(
            &p,
            format!(
                "@echo off\r\necho [%*]>>\"{}\"\r\necho {line}\r\n",
                log.display()
            ),
        )
        .unwrap();
        p
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\necho \"[$*]\" >> '{}'\necho '{line}'\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

/// One z.ai endpoint reviewer on plan `zai`, protected by a reserve (so a `--dry-run` reads its
/// windows for the reserve hold even with `--skip-preflight`).
const ROSTER_ZAI: &str = r#"{"roster_version":1,"reviewers":[{"provider":"ZAI-claude","engine":"claude","model":"glm-5.3","auth":"endpoint","endpoint":{"base_url":"https://api.z.ai/api/anthropic","env_key":"ZAI_API_KEY"},"plan":"zai","ext":{"reserve_percent":15}}]}"#;

// (0.2.16, F06-1, Grok's RC1 sealed) The reading forms a child runs read what is cached and ask
// nobody: with vendor reads switched on for the test and a loopback stub as the z.ai quota host,
// `c3 providers` and a `c3 consult --dry-run` inside a reviewer or worker child make no request and
// leave no `.cache-*` file (no failure record either). The same two forms without the mark reach
// the stub and write the cache - the control - and C3's maintenance role still fetches.
#[test]
fn a_child_reads_the_cached_quota_and_asks_nobody() {
    let f = Fixture::new("quota");
    let stub = QuotaStub::start();
    let roster = f.base.join("roster.json");
    std::fs::write(&roster, ROSTER_ZAI).unwrap();
    let roster = roster.to_string_lossy().into_owned();
    // stand-in codex and claude launchers, so no run starts the machine's own CLIs (the unmarked
    // runs ask them for `login status` / `--version`)
    let codex = fake_launcher(&f.base, "fake-codex", "Logged in using ChatGPT");
    let codex = codex.to_string_lossy().into_owned();
    let claude = fake_launcher(&f.base, "fake-claude", "2.1.0 (Claude Code)");
    let claude = claude.to_string_lossy().into_owned();
    let cache_dir = f.home.join("c3-budget");
    let common: Vec<(&str, &str)> = vec![
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_TEST_BUDGET_NETWORK", "on"),
        ("CODEX_CONSULT_TEST_BUDGET_BASE", stub.base.as_str()),
        ("CODEX_CONSULT_ROSTER", roster.as_str()),
        ("CODEX_CONSULT_EXE", codex.as_str()),
        ("CODEX_CONSULT_CLAUDE_EXE", claude.as_str()),
        ("ZAI_API_KEY", "test-not-a-key"),
        ("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T"),
    ];
    let forms: [&[&str]; 2] = [
        &["providers"],
        &[
            "consult",
            "--task",
            "t",
            "--dry-run",
            "--skip-preflight",
            "--prompt",
            "x",
            "--provider",
            "ZAI-claude",
            "--model",
            "glm-5.3",
        ],
    ];
    let with = |extra: &[(&'static str, &'static str)]| {
        let mut all = common.clone();
        all.extend_from_slice(extra);
        all
    };
    for form in forms {
        for role in ["reviewer", "worker"] {
            let (code, out, err) = f.c3(
                &f.repo,
                form,
                &with(&[("C3_CHILD", "1"), ("C3_CHILD_ROLE", role)]),
            );
            assert!(!err.contains(GUARD), "{role} {form:?} refused: {err}");
            assert_eq!(code, 0, "{role} {form:?}: {out}\n{err}");
            assert_eq!(stub.hits(), 0, "{role} {form:?}: {out}\n{err}");
            assert!(
                entries(&cache_dir).is_empty(),
                "{role} {form:?}: {:?}",
                entries(&cache_dir)
            );
        }
    }
    let cache = cache_dir.join(".cache-zai-zai.json");
    for (who, extra) in [
        ("unmarked", vec![]),
        (
            "maintenance",
            vec![("C3_CHILD", "1"), ("C3_CHILD_ROLE", "maintenance")],
        ),
    ] {
        for form in forms {
            let _ = std::fs::remove_dir_all(&cache_dir);
            let before = stub.hits();
            let (_code, out, err) = f.c3(&f.repo, form, &with(&extra));
            assert!(stub.hits() > before, "{who} {form:?}: {out}\n{err}");
            assert!(cache.is_file(), "{who} {form:?}: {:?}", entries(&cache_dir));
        }
    }
}

// (0.2.17, F08-1, Grok's note on the third delta review) A reading child's `c3 consult --dry-run`
// starts no `--version` probe: neither `codex --version` nor a CLI engine's harness probe (here the
// claude engine's), with or without `--skip-preflight` - tracer launchers through
// `CODEX_CONSULT_EXE` / `CODEX_CONSULT_CLAUDE_EXE` log every start, and the log stays empty. The
// same dry run without the mark starts `--version` (the control).
#[test]
fn a_child_dry_run_starts_no_version_probe() {
    let f = Fixture::new("vprobe");
    let roster = f.base.join("roster.json");
    std::fs::write(&roster, ROSTER_ZAI).unwrap();
    let roster = roster.to_string_lossy().into_owned();
    let log = f.base.join("launch.log");
    let codex = tracer_launcher(&f.base, "trace-codex", "codex-cli 0.200.0", &log);
    let codex = codex.to_string_lossy().into_owned();
    let claude = tracer_launcher(&f.base, "trace-claude", "2.1.0 (Claude Code)", &log);
    let claude = claude.to_string_lossy().into_owned();
    let common: Vec<(&str, &str)> = vec![
        ("CODEX_CONSULT_TEST_MODE", "1"),
        ("CODEX_CONSULT_ROSTER", roster.as_str()),
        ("CODEX_CONSULT_EXE", codex.as_str()),
        ("CODEX_CONSULT_CLAUDE_EXE", claude.as_str()),
        ("ZAI_API_KEY", "test-not-a-key"),
        ("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T"),
    ];
    let skip: &[&str] = &[
        "consult",
        "--task",
        "t",
        "--dry-run",
        "--skip-preflight",
        "--prompt",
        "x",
        "--provider",
        "ZAI-claude",
        "--model",
        "glm-5.3",
    ];
    let full: &[&str] = &[
        "consult",
        "--task",
        "t",
        "--dry-run",
        "--prompt",
        "x",
        "--provider",
        "ZAI-claude",
        "--model",
        "glm-5.3",
    ];
    let logged = || std::fs::read_to_string(&log).unwrap_or_default();
    for form in [skip, full] {
        for role in ["reviewer", "worker"] {
            let _ = std::fs::remove_file(&log);
            let mut envs = common.clone();
            envs.extend([("C3_CHILD", "1"), ("C3_CHILD_ROLE", role)]);
            let (code, out, err) = f.c3(&f.repo, form, &envs);
            assert!(!err.contains(GUARD), "{role} {form:?} refused: {err}");
            assert_eq!(code, 0, "{role} {form:?}: {out}\n{err}");
            assert!(
                logged().trim().is_empty(),
                "{role} {form:?} started a launcher: {}\n{out}\n{err}",
                logged()
            );
        }
    }
    let _ = std::fs::remove_file(&log);
    let (code, out, err) = f.c3(&f.repo, skip, &common);
    assert_eq!(code, 0, "unmarked: {out}\n{err}");
    assert!(
        logged().contains("--version"),
        "the unmarked dry run started no --version probe - the checks above prove nothing: {}",
        logged()
    );
}
