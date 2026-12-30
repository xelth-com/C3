//! Engine adapters (`codex`, `agy`, `muse`, `http`): one attempt per call, the CLIs
//! wrapped exactly as the plugin drives them (argv from `c3_core::engine`, prompt
//! delivery per engine, events capture, timeout kill and continuation, denial
//! retry, format repair, partial salvage), the `http` engine sending one
//! OpenAI-compatible request.
//!
//! Milestone 2c implements the codex adapter ([`codex`]) end to end on top of the shared
//! subprocess launcher ([`subprocess`]); agy/muse reuse the same launcher and land next,
//! http at milestone 7.

pub mod agy;
pub mod awake;
pub mod claude;
pub mod claude_auth;
pub mod codex;
pub mod grok;
pub mod kimi;
pub mod mcode;
pub mod mimo;
pub mod muse;
pub mod qwen;
pub(crate) mod stream;
pub mod subprocess;
pub mod tree_check;
pub(crate) mod turn_mark;
pub mod vibe;
pub mod worktree;
pub mod zcode;

pub use agy::AgyEngine;
pub use claude::ClaudeEngine;
pub use codex::CodexEngine;
pub use grok::GrokEngine;
pub use kimi::KimiEngine;
pub use mcode::McodeEngine;
pub use mimo::MimoEngine;
pub use muse::MuseEngine;
pub use qwen::QwenEngine;
pub use vibe::VibeEngine;
pub use zcode::ZcodeEngine;

/// (wave 27 / 27b) Remove the host markers from a child process's environment before it is
/// launched (`Hide-HostMarkers` / `Remove-HostMarkersFromStartInfo`): every variable of THIS
/// process whose name is a host marker (`c3_core::host::is_host_marker`) is removed from the
/// child's inherited environment, so a reviewer CLI or a launcher probe never inherits the
/// coordinator's session identity or its messaging socket and token. Exact names only — the
/// operator's own `CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_PLUGIN_ROOT` and provider keys survive.
///
/// The NAMES removed are recorded in the ledger (`child_env_scrubbed`); no value is ever logged.
///
/// (wave 28b, D10) The test-mode variables go too (`Hide-HostMarkers -TestVars`,
/// `Remove-HostMarkersFromStartInfo`): `CODEX_CONSULT_TEST_MODE` and every `CODEX_CONSULT_TEST_*`
/// are the BRIDGE's switches - an engine child (codex/agy/muse) and a launcher probe (`--version`,
/// `login status`, `models`) never inherit them. They are not listed in `child_env_scrubbed`. The
/// bridge's own processes (a panel member re-exec, the detached background) keep them.
///
/// The child is also MARKED: [`C3_CHILD_ENV`] is set to `1`, so a `c3` command that runs inside the
/// child - the SessionStart hook of a reviewer or worker on the `claude` engine - can tell it was
/// started by C3 and keep its hands off the repository (see `setup::repo_models::hook_line`).
/// (0.2.16) The mark names the child's role too ([`C3_CHILD_ROLE_ENV`]): this function marks a
/// `reviewer` (every probe and review turn); [`scrub_host_markers_as`] marks another role.
pub fn scrub_host_markers(cmd: &mut std::process::Command) {
    scrub_host_markers_as(cmd, ChildRole::Reviewer)
}

/// [`scrub_host_markers`] with the child's role: `C3_CHILD=1` and `C3_CHILD_ROLE=<role>` are set,
/// replacing whatever the parent had (a role is never inherited from the process that starts the
/// child).
pub fn scrub_host_markers_as(cmd: &mut std::process::Command, role: ChildRole) {
    for (k, _) in std::env::vars_os() {
        if let Some(name) = k.to_str() {
            if c3_core::host::is_host_marker(name) || c3_core::test_hooks::is_test_var(name) {
                cmd.env_remove(name);
            }
        }
    }
    cmd.env(C3_CHILD_ENV, "1");
    cmd.env(C3_CHILD_ROLE_ENV, role.as_str());
}

/// (0.2.16) The variable that names the role of a child C3 started, beside [`C3_CHILD_ENV`]:
/// `reviewer` (a consultation's reviewer CLI and every launcher probe), `worker` (a `c3 work`
/// child) or `maintenance` (C3's own maintenance pass and its smoke `c3 consult`). A `C3_CHILD`
/// without it, or with any other value, counts as `reviewer`.
pub const C3_CHILD_ROLE_ENV: &str = "C3_CHILD_ROLE";

/// (0.2.16) The role of a child C3 started ([`C3_CHILD_ROLE_ENV`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildRole {
    /// A reviewer CLI of a consultation or panel, and every launcher probe.
    Reviewer,
    /// The coding CLI of a `c3 work` run.
    Worker,
    /// C3's own maintenance: the detached `c3 maintain --run` pass and the smoke's `c3 consult`.
    Maintenance,
}

impl ChildRole {
    /// The value written into [`C3_CHILD_ROLE_ENV`].
    pub fn as_str(self) -> &'static str {
        match self {
            ChildRole::Reviewer => "reviewer",
            ChildRole::Worker => "worker",
            ChildRole::Maintenance => "maintenance",
        }
    }

    /// The role a [`C3_CHILD_ROLE_ENV`] value names (spaces around and the case ignored). Fail-safe:
    /// a missing, empty or unknown value is [`ChildRole::Reviewer`], the most restricted role.
    pub fn from_value(v: Option<&std::ffi::OsStr>) -> ChildRole {
        let s = v.map(|v| v.to_string_lossy().trim().to_ascii_lowercase());
        match s.as_deref() {
            Some("worker") => ChildRole::Worker,
            Some("maintenance") => ChildRole::Maintenance,
            _ => ChildRole::Reviewer,
        }
    }
}

/// (0.2.16) The role of this process when it runs inside a child C3 started ([`in_c3_child`]);
/// `None` outside one.
pub fn child_role() -> Option<ChildRole> {
    child_role_from(
        std::env::var_os(C3_CHILD_ENV).as_deref(),
        std::env::var_os(C3_CHILD_ROLE_ENV).as_deref(),
    )
}

/// [`child_role`] over explicit values of [`C3_CHILD_ENV`] and [`C3_CHILD_ROLE_ENV`].
pub fn child_role_from(
    c3_child: Option<&std::ffi::OsStr>,
    role: Option<&std::ffi::OsStr>,
) -> Option<ChildRole> {
    c3_child
        .is_some_and(c3_child_value_marks)
        .then(|| ChildRole::from_value(role))
}

/// (0.2.16) The throwaway reviewer worktree `dir` lies in - `dir` itself or one of its ancestors
/// that [`kimi::is_throwaway_worktree`] recognises (C3's own name - the prefix and 32 hex digits,
/// ASCII case ignored - AND a linked worktree's `.git` file) - or `None`. A worktree the operator made by hand has another name and never
/// counts. Both the path as given and its resolved form are walked (a Windows short `8.3` name of
/// the worktree directory does not hide it).
pub fn throwaway_worktree_of(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let walk = |p: &std::path::Path| {
        p.ancestors()
            .find(|a| kimi::is_throwaway_worktree(a))
            .map(std::path::Path::to_path_buf)
    };
    walk(dir).or_else(|| std::fs::canonicalize(dir).ok().and_then(|c| walk(&c)))
}

/// (0.2.16) Why a command that starts C3 runs, commits or edits manifests (`c3 consult`, `c3 work`,
/// `c3 finish`, `c3 fail`, `c3 manifest`, `c3 maintain --run`) must refuse in this process, or
/// `None` when it may run. Refused: a child C3 started ([`C3_CHILD_ENV`] set) whose role is not
/// `maintenance`, and any process whose working directory lies in a throwaway reviewer worktree
/// ([`throwaway_worktree_of`]) - whatever its environment (a host CLI may start its tools with an
/// environment of its own that drops `C3_CHILD`).
///
/// (0.2.16, F02-3) The mark is an environment variable, so a child with a shell can unset it or claim
/// the role `maintenance`, and the worktree check ends once it changes into another folder. This is a
/// guard against accidental recursion and for read-only reviewers that follow their instructions,
/// not a sandbox: process lineage is what can close it, planned with the tree-kill work.
pub fn run_refusal() -> Option<String> {
    run_refusal_from(
        std::env::var_os(C3_CHILD_ENV).as_deref(),
        std::env::var_os(C3_CHILD_ROLE_ENV).as_deref(),
        std::env::current_dir().ok().as_deref(),
    )
}

/// [`run_refusal`] over explicit values (the two variables and the working directory).
pub fn run_refusal_from(
    c3_child: Option<&std::ffi::OsStr>,
    role: Option<&std::ffi::OsStr>,
    cwd: Option<&std::path::Path>,
) -> Option<String> {
    if let Some(role) = child_role_from(c3_child, role) {
        if role != ChildRole::Maintenance {
            return Some(format!("C3_CHILD is set, role {}", role.as_str()));
        }
    }
    cwd.and_then(throwaway_worktree_of).map(|wt| {
        format!(
            "the working directory is inside the throwaway reviewer worktree {}",
            wt.display()
        )
    })
}

/// (0.2.16, F02-2) Why this process must keep its hands off the repository - never write, repair or
/// spawn on its own initiative - or `None`: a child C3 started ([`in_c3_child`], EVERY role, the
/// maintenance pass included), or a working directory inside a throwaway reviewer worktree
/// ([`throwaway_worktree_of`]; a host may start its tools with an environment of its own that drops
/// `C3_CHILD`). Unlike [`run_refusal`], role `maintenance` is no exemption here.
pub fn child_or_reviewer_worktree() -> Option<String> {
    child_or_reviewer_worktree_from(in_c3_child(), std::env::current_dir().ok().as_deref())
}

/// [`child_or_reviewer_worktree`] over explicit values (whether the mark is set, the working
/// directory).
pub fn child_or_reviewer_worktree_from(
    marked: bool,
    cwd: Option<&std::path::Path>,
) -> Option<String> {
    if marked {
        return Some("C3_CHILD is set".to_string());
    }
    cwd.and_then(throwaway_worktree_of).map(|wt| {
        format!(
            "the working directory is inside the throwaway reviewer worktree {}",
            wt.display()
        )
    })
}

/// (0.2.16) The one refusal line of [`run_refusal`], prefixed with the command's own name.
pub fn run_refusal_line(tool: &str, reason: &str) -> String {
    format!("{tool}: refused inside a C3 child ({reason}): a reviewer or worker C3 started does not start C3 runs, commit or edit manifests; nothing was done")
}

/// The variable C3 sets (to `1`) in the environment of every reviewer CLI, worker CLI and launcher
/// probe it starts - the claude engine's allow-listed environment
/// ([`c3_core::claude::child_environment`]) and its `auth status` / `--version` probes included -
/// and of its own detached maintenance pass. A `c3` process that sees it is running INSIDE such a
/// child: a reviewer is read-only and a worker's change is measured against its scope, so nothing
/// there may edit the repository on C3's own initiative.
pub use c3_core::host::C3_CHILD_ENV;

/// Whether this process runs inside a child that C3 started ([`C3_CHILD_ENV`] set to a value that
/// does not switch it off - see [`c3_child_value_marks`]).
pub fn in_c3_child() -> bool {
    std::env::var_os(C3_CHILD_ENV).is_some_and(|v| c3_child_value_marks(&v))
}

/// Whether a [`C3_CHILD_ENV`] value marks a C3 child. Fail-safe: any non-empty value does (the mark
/// only makes C3 read-only), except an explicit off - `0`, `false`, `off` or `no`, any case, spaces
/// around ignored.
pub fn c3_child_value_marks(v: &std::ffi::OsStr) -> bool {
    let s = v.to_string_lossy();
    let s = s.trim();
    !s.is_empty()
        && !["0", "false", "off", "no"]
            .iter()
            .any(|off| s.eq_ignore_ascii_case(off))
}

/// (wave 27c, D3) The transactional host-marker hide is fail-closed: a removal that cannot happen
/// aborts the whole start (a child never launches with only part of the markers hidden). C3 removes
/// the markers from the CHILD command, which cannot fail, so the only failure mode is the test hook
/// `CODEX_CONSULT_TEST_HIDE_FAIL=<name>` (test mode only): when it names a host marker present in
/// this process's environment, the start is refused. Returns the message body
/// `host markers could not be hidden (<name>: <why>)`, or `None` when nothing forces a failure.
pub fn host_marker_hide_failure() -> Option<String> {
    let fail_on = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_HIDE_FAIL")?;
    let fail_on = fail_on.trim();
    if fail_on.is_empty() {
        return None;
    }
    for (k, _) in std::env::vars_os() {
        if let Some(name) = k.to_str() {
            if name.eq_ignore_ascii_case(fail_on) && c3_core::host::is_host_marker(name) {
                return Some(format!(
                    "host markers could not be hidden ({name}: the removal was refused (test hook CODEX_CONSULT_TEST_HIDE_FAIL))"
                ));
            }
        }
    }
    None
}

#[cfg(test)]
mod c3_child_value_tests {
    use super::c3_child_value_marks;
    use std::ffi::OsStr;

    #[test]
    fn an_explicit_off_value_is_not_a_c3_child() {
        for v in ["1", "yes", "true", "anything"] {
            assert!(c3_child_value_marks(OsStr::new(v)), "{v} marks a child");
        }
        for v in ["", "  ", "0", "false", "OFF", " no "] {
            assert!(!c3_child_value_marks(OsStr::new(v)), "{v:?} does not");
        }
    }
}

#[cfg(test)]
mod child_guard_tests {
    use super::{
        child_or_reviewer_worktree_from, child_role_from, run_refusal_from, scrub_host_markers,
        scrub_host_markers_as, throwaway_worktree_of, ChildRole, C3_CHILD_ENV, C3_CHILD_ROLE_ENV,
    };
    use std::ffi::OsStr;
    use std::path::{Path, PathBuf};

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "c3-child-guard-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A directory that looks like one of C3's throwaway reviewer worktrees (the name prefix and a
    /// `.git` FILE), or - `git_file` false - the same name with a `.git` directory.
    fn fake_worktree(base: &Path, name: &str, git_file: bool) -> PathBuf {
        let wt = base.join(name);
        std::fs::create_dir_all(wt.join("sub").join("deeper")).unwrap();
        if git_file {
            std::fs::write(wt.join(".git"), "gitdir: elsewhere\n").unwrap();
        } else {
            std::fs::create_dir_all(wt.join(".git")).unwrap();
        }
        wt
    }

    // (0.2.16, W1-2) The role a child carries: no C3_CHILD (or an explicit off) is no child at all;
    // a C3_CHILD without a role, with an empty or unknown one, is a reviewer (fail-safe).
    #[test]
    fn the_child_role_is_read_fail_safe() {
        let s = |v: &'static str| Some(OsStr::new(v));
        assert_eq!(child_role_from(None, s("maintenance")), None);
        assert_eq!(child_role_from(s("0"), s("worker")), None);
        assert_eq!(child_role_from(s("1"), None), Some(ChildRole::Reviewer));
        assert_eq!(child_role_from(s("1"), s("")), Some(ChildRole::Reviewer));
        assert_eq!(
            child_role_from(s("1"), s("admin")),
            Some(ChildRole::Reviewer)
        );
        assert_eq!(
            child_role_from(s("1"), s("worker")),
            Some(ChildRole::Worker)
        );
        assert_eq!(
            child_role_from(s("1"), s(" Maintenance ")),
            Some(ChildRole::Maintenance)
        );
        for r in [
            ChildRole::Reviewer,
            ChildRole::Worker,
            ChildRole::Maintenance,
        ] {
            assert_eq!(ChildRole::from_value(Some(OsStr::new(r.as_str()))), r);
        }
    }

    // (0.2.16, W1-2) Who the run guard refuses: a reviewer or worker child (and one with an unknown
    // role), never the maintenance role or a process outside a child - unless the working directory
    // lies in a throwaway reviewer worktree, which refuses whatever the environment says.
    #[test]
    fn the_run_guard_refuses_children_but_not_maintenance() {
        let s = |v: &'static str| Some(OsStr::new(v));
        let plain = scratch("plain");
        assert_eq!(run_refusal_from(None, None, Some(&plain)), None);
        assert_eq!(run_refusal_from(s("0"), s("worker"), Some(&plain)), None);
        assert_eq!(
            run_refusal_from(s("1"), s("maintenance"), Some(&plain)),
            None
        );
        for (role, named) in [
            (None, "reviewer"),
            (s("reviewer"), "reviewer"),
            (s("worker"), "worker"),
            (s("other"), "reviewer"),
        ] {
            let why = run_refusal_from(s("1"), role, Some(&plain)).expect("refused");
            assert_eq!(why, format!("C3_CHILD is set, role {named}"));
        }
        let base = scratch("wt");
        let wt = fake_worktree(&base, "c3-kimi-wt-0123456789abcdef0123456789abcdef", true);
        for cwd in [wt.clone(), wt.join("sub"), wt.join("sub").join("deeper")] {
            for (c, r) in [(None, None), (s("1"), s("maintenance"))] {
                let why = run_refusal_from(c, r, Some(&cwd)).expect("refused in the worktree");
                assert!(why.contains("throwaway reviewer worktree"), "{why}");
                assert!(why.contains("c3-kimi-wt-"), "{why}");
            }
        }
        let _ = std::fs::remove_dir_all(&plain);
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.16, W1-1) Only C3's own throwaway worktrees count: the prefix AND a `.git` file. A
    // worktree the operator made by hand (any other name), a directory with the prefix but a `.git`
    // DIRECTORY (a clone, not a linked worktree), and a parent of a throwaway worktree do not.
    #[test]
    fn only_a_throwaway_worktree_or_a_folder_inside_it_counts() {
        let base = scratch("which");
        let wt = fake_worktree(&base, "c3-kimi-wt-ffffffffffffffffffffffffffffffff", true);
        assert_eq!(throwaway_worktree_of(&wt.join("sub")), Some(wt.clone()));
        let hand = fake_worktree(&base, "x", true);
        assert_eq!(throwaway_worktree_of(&hand), None);
        assert_eq!(throwaway_worktree_of(&hand.join("sub")), None);
        let clone = fake_worktree(&base, "c3-kimi-wt-clone", false);
        assert_eq!(throwaway_worktree_of(&clone.join("sub")), None);
        assert_eq!(throwaway_worktree_of(&base), None);
        // (0.2.16, F02-4) the full name shape: the prefix alone is not enough; ASCII case is ignored
        let notes = fake_worktree(&base, "c3-kimi-wt-notes", true);
        assert_eq!(throwaway_worktree_of(&notes.join("sub")), None);
        let upper = fake_worktree(&base, "C3-KIMI-WT-0123456789ABCDEF0123456789ABCDEF", true);
        assert_eq!(
            throwaway_worktree_of(&upper.join("sub")),
            Some(upper.clone())
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.16, F02-2) Hands off for EVERY child - the maintenance role included, unlike the run
    // guard - and for any process in a throwaway reviewer worktree with the mark unset.
    #[test]
    fn hands_off_covers_every_child_and_the_worktree_without_the_mark() {
        let plain = scratch("hands-plain");
        assert_eq!(child_or_reviewer_worktree_from(false, Some(&plain)), None);
        assert_eq!(child_or_reviewer_worktree_from(false, None), None);
        assert_eq!(
            child_or_reviewer_worktree_from(true, Some(&plain)).as_deref(),
            Some("C3_CHILD is set")
        );
        let base = scratch("hands-wt");
        let wt = fake_worktree(&base, "c3-kimi-wt-abcdefabcdefabcdefabcdefabcdefab", true);
        let why = child_or_reviewer_worktree_from(false, Some(&wt.join("sub").join("deeper")))
            .expect("hands off in the worktree");
        assert!(why.contains("throwaway reviewer worktree"), "{why}");
        let _ = std::fs::remove_dir_all(&plain);
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.16, W1-2) The marking of a child command: `C3_CHILD=1` plus its role; the plain function
    // marks a reviewer.
    #[test]
    fn a_marked_command_carries_its_role() {
        let role_of = |cmd: &std::process::Command| {
            let mut child = None;
            let mut role = None;
            for (k, v) in cmd.get_envs() {
                if k == OsStr::new(C3_CHILD_ENV) {
                    child = v.map(|v| v.to_os_string());
                }
                if k == OsStr::new(C3_CHILD_ROLE_ENV) {
                    role = v.map(|v| v.to_string_lossy().into_owned());
                }
            }
            (child, role)
        };
        let mut cmd = std::process::Command::new("x");
        scrub_host_markers(&mut cmd);
        assert_eq!(
            role_of(&cmd),
            (Some("1".into()), Some("reviewer".to_string()))
        );
        for r in [ChildRole::Worker, ChildRole::Maintenance] {
            let mut cmd = std::process::Command::new("x");
            cmd.env(C3_CHILD_ROLE_ENV, "maintenance");
            scrub_host_markers_as(&mut cmd, r);
            assert_eq!(
                role_of(&cmd),
                (Some("1".into()), Some(r.as_str().to_string()))
            );
        }
    }
}
