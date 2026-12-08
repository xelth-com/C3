//! `c3 snapshot` — take a repository snapshot, optionally as a git delta (milestone 7).
//! The pipeline lives in [`crate::pack::snapshot`]; this owns the clap surface and the
//! one-line summary. C3 writes files only and never commits (D13).

use std::path::PathBuf;

use clap::Args;

use crate::pack::snapshot::{self, SnapshotOpts};
use crate::providers;

/// Arguments of `c3 snapshot`.
#[derive(Args, Debug, Default)]
pub struct SnapshotArgs {
    /// Output path. Default: `.c3/snapshots/<repo>_<ts>_<rev7>[_upN]_<sizeKB>kb.md`.
    #[arg(long)]
    pub out: Option<String>,
    /// The hand-off snapshot for a web reviewer that has no bridge: written into
    /// `.c3/snapshots/` (overriding `--out`) and copied into `.c3/lastsnapshot/`, carrying the
    /// `.c3/*.md` manifests and no hidden or never-commit path.
    #[arg(long, alias = "eck")]
    pub state: bool,
    /// Snapshot only what changed since C3's anchor (the last full snapshot's commit).
    #[arg(long)]
    pub delta: bool,
    /// Depth 0-9: 0 tree only, 1-4 truncate, 5-6 skeleton, 7-9 full (default 9).
    #[arg(long, default_value_t = 9)]
    pub depth: u8,
    /// Token budget; periphery is trimmed to fit, focus files are kept whole (0 = none).
    #[arg(long, default_value_t = 0)]
    pub budget: usize,
    /// Keep matching files whole regardless of depth/budget (repeatable glob).
    #[arg(long)]
    pub focus: Vec<String>,
    /// Omit the directory tree.
    #[arg(long)]
    pub no_tree: bool,
    /// Delta base: a commit-ish (hash/tag/branch) or the path to a previous snapshot file
    /// whose header records its anchor. Diffs that commit against HEAD plus the dirty tree.
    #[arg(long)]
    pub base: Option<String>,
    /// Profile selection `a,b,-c,<glob>` read from `.c3/profiles.json`: named profiles union
    /// their includes, a leading `-` subtracts a profile, a glob token is an ad-hoc include.
    #[arg(long)]
    pub profile: Option<String>,
    /// Where consultations are stored; a relative path resolves against the repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,
}

/// Build the snapshot and print a one-line summary. Returns the process exit code.
pub fn run(args: SnapshotArgs) -> i32 {
    // (0.2.16, F02-1) every form writes a file (into `.c3/`, which a child may find already there,
    // or at `--out`): refused inside a reviewer or worker child or a throwaway reviewer worktree
    if let Some(code) = super::refuse_in_child("c3 snapshot") {
        return code;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = providers::resolve_repo_root(&cwd);
    let collab_root = providers::resolve_collab_root(&repo_root, &args.collab_dir);

    // The run writes into C3's folder unless it only writes `--out` and changes no state (a
    // `--base` query): the anchor (full), the sequence (delta), the default output, the hand-off.
    // (Otherwise nothing of the folder is read or written.)
    let state_dir = if args.state || args.out.is_none() || args.base.is_none() {
        match crate::state_dir::ensure(&repo_root, Some(&collab_root)) {
            Ok(e) => {
                crate::state_dir::print_notes("c3 snapshot", &e.notes(), true);
                e.dir
            }
            Err(e) => {
                eprintln!("c3 snapshot: {e}");
                return 1;
            }
        }
    } else {
        crate::state_dir::path(&repo_root)
    };
    let collab_root = crate::state_dir::moved_with_folder(&repo_root, &collab_root);

    let opts = SnapshotOpts {
        state_dir,
        repo_root,
        collab_root,
        out: args.out.map(PathBuf::from),
        delta: args.delta,
        depth: args.depth,
        budget: args.budget,
        focus: args.focus,
        tree: !args.no_tree,
        max_file_size: 2 * 1024 * 1024,
        fail: false,
        state: args.state,
        keep: 0,
        embed_report: None,
        base: args.base,
        profile: args
            .profile
            .as_deref()
            .map(crate::pack::profile::parse_tokens)
            .unwrap_or_default(),
    };

    match snapshot::run(&opts) {
        Ok(r) => {
            let kb = (r.size_bytes / 1024).max(1);
            let toks = if r.tokens < 1000 {
                r.tokens.to_string()
            } else {
                format!("{:.1}k", r.tokens as f64 / 1000.0)
            };
            println!(
                "Snapshot: {} ({kb} KB | ~{toks} tokens | {} file(s) | {} redaction(s))",
                r.path.display(),
                r.files,
                r.redactions
            );
            0
        }
        Err(e) => {
            eprintln!("c3 snapshot: {e}");
            1
        }
    }
}
