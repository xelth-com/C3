//! The user-visible help text says what the program is today: the about line names the product
//! (reviewers, panels and workers), no help line carries a port marker ("milestone", "(wave")
//! or the old plugin name, and `c3 panel` points at `c3 consult --panel` instead of calling
//! itself not implemented.

use std::path::PathBuf;
use std::process::Command;

fn run_c3(args: &[&str], dir: Option<&PathBuf>) -> (i32, String, String) {
    // a test run inside a C3 child (a worker running the suite) must not inherit the mark:
    // the run guard would refuse `c3 panel` before the dispatch
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
    cmd.args(args)
        .env_remove("C3_CHILD")
        .env_remove("C3_CHILD_ROLE");
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let out = cmd.output().expect("spawn c3");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A plain temp folder: outside any throwaway reviewer worktree, so the run guard lets `c3 panel`
/// through even when the suite itself runs inside one (as it does for a `c3 work` worker).
fn plain_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "c3-help-text-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn help_says_what_the_program_is_today() {
    let (code, out, err) = run_c3(&["--help"], None);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        out.contains(
            "C3 (Claude Codex Consult) — AI models from other labs for your coding assistant: reviewers, panels and workers"
        ),
        "{out}"
    );
    assert!(!out.contains("milestone"), "{out}");
    assert!(!out.contains("(wave"), "{out}");
    assert!(!out.contains("claude-codex-consult"), "{out}");
}

#[test]
fn panel_points_at_consult_panel() {
    let dir = plain_dir();
    let (code, out, err) = run_c3(&["panel"], Some(&dir));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(err.contains("c3 consult --panel"), "{err}");
    assert!(!err.contains("not implemented"), "{err}");
}
