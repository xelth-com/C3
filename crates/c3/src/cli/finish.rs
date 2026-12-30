//! `c3 finish` — the coordinator-only commit-and-hand-off call (port spec, Part A).
//! Supervisor-only: workers never call it. The logic lives in [`crate::finish`].

use std::path::PathBuf;

use clap::Args;

use crate::finish::secret_gate::shown_path;
use crate::finish::{self, FinishOpts, Staging};
use crate::providers;

/// Arguments of `c3 finish`.
#[derive(Args, Debug)]
pub struct FinishArgs {
    /// The commit message (verbatim; the coordinator adds its own trailers).
    #[arg(long, allow_hyphen_values = true)]
    pub message: String,
    /// The agent report written to `.c3/last-report.md` and the journal.
    #[arg(long, allow_hyphen_values = true)]
    pub status: Option<String>,
    /// Read the agent report from a file instead of `--status`.
    #[arg(long)]
    pub status_file: Option<String>,
    /// How many snapshots to keep in `.c3/snapshots/` (with `--snapshot`).
    #[arg(long, default_value_t = 10)]
    pub keep: usize,
    /// Also write the hand-off snapshot into `.c3/snapshots/` (and `.c3/lastsnapshot/`) - for a
    /// web reviewer that has no bridge. Off by default.
    #[arg(long)]
    pub snapshot: bool,
    /// Accepted for older callers; does nothing (no snapshot is the default).
    #[arg(long, hide = true)]
    pub no_snapshot: bool,
    /// Commit this untracked file or folder too (repeatable; repo-relative path). Without it only the
    /// changes of tracked files and what is already staged are committed; every other untracked file
    /// is left out and named.
    #[arg(long = "add", value_name = "PATH")]
    pub add: Vec<String>,
    /// Commit every untracked file that no ignore rule covers (what `git add -A` stages).
    #[arg(long, conflicts_with = "staged_only")]
    pub include_untracked: bool,
    /// Commit exactly what is in the index; nothing is staged by C3.
    #[arg(long, conflicts_with = "add")]
    pub staged_only: bool,
    /// Commit even when nothing is staged.
    #[arg(long)]
    pub allow_empty: bool,
    /// Let a reviewed file past the secret gate (repeatable; repo-relative path).
    #[arg(long = "allow-secret")]
    pub allow_secret: Vec<String>,
    /// Finish without the repository's pre-finish checks (`"finish_checks"` in `.c3/config.json`);
    /// the output and the journal entry say they were skipped.
    #[arg(long)]
    pub skip_checks: bool,
    /// Where consultations are stored; a relative path resolves against the repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,
    /// Emit a JSON object instead of the text summary.
    #[arg(long)]
    pub json: bool,
}

/// Resolve the agent report from `--status` or `--status-file`.
pub fn resolve_status(
    status: &Option<String>,
    status_file: &Option<String>,
) -> Result<String, String> {
    match (status, status_file) {
        (Some(_), Some(_)) => Err("pass either --status or --status-file, not both".to_string()),
        (Some(s), None) => Ok(s.clone()),
        (None, Some(f)) => {
            std::fs::read_to_string(f).map_err(|e| format!("read status file '{f}': {e}"))
        }
        (None, None) => Err("one of --status or --status-file is required".to_string()),
    }
}

/// Run `c3 finish`. Returns the process exit code.
pub fn run(args: FinishArgs) -> i32 {
    // (0.2.16, W1-2) a reviewer or worker child (or a throwaway reviewer worktree) never commits
    if let Some(code) = super::refuse_in_child("c3 finish") {
        return code;
    }
    let status = match resolve_status(&args.status, &args.status_file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("c3 finish: {}", shown_path(&e.to_string()));
            return 1;
        }
    };

    let staging = match Staging::from_flags(args.include_untracked, args.add, args.staged_only) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("c3 finish: {}", shown_path(&e.to_string()));
            return 1;
        }
    };

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = providers::resolve_repo_root(&cwd);
    let collab_root = providers::resolve_collab_root(&repo_root, &args.collab_dir);

    let opts = FinishOpts {
        repo_root: repo_root.clone(),
        collab_root,
        message: args.message,
        status,
        keep: args.keep,
        snapshot: args.snapshot,
        allow_empty: args.allow_empty,
        allow_secret: args.allow_secret,
        skip_checks: args.skip_checks,
        staging,
    };

    match finish::run_finish(&opts) {
        Ok(r) => {
            crate::dashboard::projects::record(&repo_root, &opts.collab_root);
            // (0.4.0) a path is a text like any other: what is printed passes the redactor
            let notes: Vec<String> = r.folder_notes.iter().map(|n| shown_path(n)).collect();
            crate::state_dir::print_notes("c3 finish", &notes, args.json);
            // After the commit: name the branches and worktrees that have no recorded state, and an
            // unknown default branch (a note, never a refusal; read-only - no optional git locks -,
            // no `git cherry`).
            let branch_report = crate::setup::branches::quick_scan(&repo_root, false);
            let branch_note = branch_report
                .as_ref()
                .and_then(crate::setup::branches::finish_note_for);
            // (0.2.5) a red latest completed CI run of the default branch, read through `gh` (never
            // a refusal; every git and gh process of the check under one 10 s deadline; silent
            // without `gh` / a login / a GitHub remote, off with `C3_CI_CHECK=off`). `--json`
            // carries its branch, run id and line - no title.
            let ci = crate::ci_check::finish_failure(&repo_root);
            if args.json {
                let branches_json = branch_report
                    .as_ref()
                    .filter(|b| !b.is_clean())
                    .map(|b| {
                        serde_json::json!({
                            "note": branch_note,
                            "default_branch_error": b.default_unknown_text(),
                            "unknown_branches": b.unknown_branches().iter().map(|x| x.name.clone()).collect::<Vec<_>>(),
                            "unrecorded_worktrees": b.unrecorded_worktrees().iter().map(|w| crate::cli::branches::worktree_json(w)).collect::<Vec<_>>(),
                        })
                    });
                let mut obj = serde_json::json!({
                    "commit": r.commit,
                    "further_commits": r.further,
                    "staged": r.staged.len(),
                    "staged_files": r.staged,
                    "generated": r.generated,
                    "unstaged": r.unstaged,
                    "left_out_untracked": r.left_out.untracked,
                    "left_out_unstaged": r.left_out.unstaged,
                    "left_out_hidden": r.left_out.hidden,
                    "hook_changed": r.hook_changed,
                    "snapshot": r.snapshot_path.as_ref().map(|p| p.display().to_string()),
                    "snapshot_note": r.snapshot_note,
                    "pruned": r.pruned,
                    "branches": branches_json,
                    "ci": ci.as_ref().map(crate::ci_check::CiFailure::json),
                    "checks": {
                        "passed": r.checks.passed,
                        "skipped": r.checks.skip_requested,
                        "not_run": r.checks.skipped,
                        "config_error": r.checks.config_error,
                    },
                });
                if !r.passages.is_empty() {
                    obj["passages"] = r
                        .passages
                        .iter()
                        .map(|(path, note)| serde_json::json!({"path": path, "note": note}))
                        .collect();
                }
                crate::pack::clean::clean_json(&mut obj);
                println!("{obj}");
            } else {
                if let Some(l) = r.checks.line() {
                    println!("{}", shown_path(&l));
                }
                let short = r.commit.chars().take(7).collect::<String>();
                println!("Committed {short}");
                if !r.further.is_empty() {
                    let ids: Vec<&str> = r.further.iter().map(|c| &c[..c.len().min(7)]).collect();
                    println!(
                        "A commit hook of the repository made {} further commit(s) on top of it: {}. The list below names what all of them hold.",
                        ids.len(),
                        ids.join(", ")
                    );
                }
                println!("Staged {} file(s):", r.staged.len());
                for s in &r.staged {
                    // an entry is `<letter> <path>`
                    let passage = r.passages.iter().find(|(p, _)| s.get(2..) == Some(p));
                    let note = passage.map_or(String::new(), |(_, note)| format!(" ({note})"));
                    println!("  {}{note}", shown_path(s));
                }
                for p in &r.generated {
                    println!("{p} is among them: c3 finish made it (it keeps C3's own files out of git), nobody named it.");
                }
                if !r.hook_changed.is_empty() {
                    println!(
                        "Of the commit, a commit hook of the repository changed or added {} file(s) after C3's checks (looked at too):",
                        r.hook_changed.len()
                    );
                    for s in &r.hook_changed {
                        println!("  {}", shown_path(s));
                    }
                }
                if !r.unstaged.is_empty() {
                    println!("Unstaged {} never-commit file(s).", r.unstaged.len());
                }
                for line in r.left_out.lines() {
                    println!("{line}");
                }
                match (&r.snapshot_path, &r.snapshot_note) {
                    (Some(p), _) => {
                        let pruned = if r.pruned > 0 {
                            format!(" (pruned {})", r.pruned)
                        } else {
                            String::new()
                        };
                        println!("Snapshot: {}{pruned}", shown_path(&p.display().to_string()));
                    }
                    (None, Some(note)) => println!("{}", shown_path(note)),
                    (None, None) => {}
                }
                if let Some(note) = &branch_note {
                    println!("{}", shown_path(note));
                }
                if let Some(line) = ci.as_ref().map(crate::ci_check::CiFailure::line) {
                    println!("{line}");
                }
            }
            0
        }
        Err(e) => {
            // The refusal text names the files/kinds but never the values.
            eprintln!("c3 finish: {}", shown_path(&e.to_string()));
            1
        }
    }
}
