//! `c3 maintain` — C3 keeps the engine CLIs and the seated model ids fresh by itself. The logic
//! lives in [`crate::maintain`]; this is the clap surface and the dispatch.

use clap::Args;

use crate::maintain::{self, PassOpts};

/// Arguments of `c3 maintain`.
#[derive(Args, Debug, Default)]
pub struct MaintainArgs {
    /// Run one maintenance pass now, in the foreground (otherwise report from the stored state).
    #[arg(long)]
    pub run: bool,
    /// Run ONLY the two-turn smoke on each selected engine's chosen target (no check/update/state).
    #[arg(long)]
    pub smoke: bool,
    /// Touch only this engine (repeatable); without it, every engine.
    #[arg(long = "engine")]
    pub engines: Vec<String>,
    /// Probe versions and model lists and say what a real pass would do; install/edit nothing. With
    /// `--smoke`, print the chosen target per engine without a model turn.
    #[arg(long)]
    pub dry_run: bool,
    /// Ignore the interval and the cool-down.
    #[arg(long)]
    pub force: bool,
    /// Run ONLY the model step now (engine and endpoint lists, the public catalogs and pages):
    /// announce, and swap per `C3_MAINTAIN_MODELS`. No CLI is checked or updated and the schedule
    /// does not move. With `--dry-run`: collect and say what would be announced and swapped, with
    /// no smoke and no roster edit.
    #[arg(long, conflicts_with = "smoke")]
    pub models: bool,
}

impl MaintainArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): the report of the stored
    /// state (no `--run`, `--smoke` or `--models`) is a local read; a pass, a smoke and a model
    /// step are refused as `c3 maintain` - with `--dry-run` too, which probes the engines and asks
    /// the vendors' model lists over the network. The binary and [`run`] both ask it.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.run || self.smoke || self.models {
            super::ChildGate::Refused("c3 maintain")
        } else {
            super::ChildGate::LocalRead
        }
    }
}

/// Run `c3 maintain`. `--run` runs a pass; otherwise it reports the stored state. Exit 0, except 1
/// when a pass cannot start (no codex home, or another pass is already running).
pub fn run(args: MaintainArgs) -> i32 {
    // (0.2.16, W1-2) a pass, a smoke or a model step updates engine CLIs, edits the roster and runs
    // `c3 consult` as a maintenance child: inside a reviewer or worker child (or a throwaway reviewer
    // worktree) only the report is left. C3's own detached pass is a maintenance child and runs.
    // (F04) The same predicate the binary checks before the dispatch.
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    if args.smoke {
        maintain::run_smoke_only(args.engines, args.dry_run)
    } else if args.run || args.models {
        maintain::run_pass(PassOpts {
            engines: args.engines,
            dry_run: args.dry_run,
            force: args.force,
            models_only: args.models,
        })
    } else {
        maintain::run_report()
    }
}
