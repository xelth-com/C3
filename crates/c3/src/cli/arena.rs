//! `c3 arena` - the local rating of the reviewers by the problems the judge proved; the logic
//! lives in [`crate::arena`]. Its votes for the hub (stage 2) live in [`crate::telemetry::votes`].

use clap::Args;

/// Arguments of `c3 arena`.
#[derive(Args, Debug, Default)]
pub struct ArenaArgs {
    /// Where consultations are stored. Relative paths resolve against the git repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,

    /// One task only (its directory under `<collab-dir>`); empty = every task.
    #[arg(long, default_value = "")]
    pub task: String,

    /// One JSON object (the table, the counts, the waiting findings and every case) instead of
    /// the printed table.
    #[arg(long)]
    pub json: bool,

    /// One line per case: task, the reply numbers, who named what, the duels.
    #[arg(long)]
    pub cases: bool,

    // (0.2.24) the three commands of the votes: hidden from the help while the votes are not switched
    // on - each says so in one line
    /// Every arena vote of this installation word for word, with its state (sent, due, waiting,
    /// refused), from the telemetry home. Reads nothing of the project and sends nothing.
    #[arg(long, hide = !crate::telemetry::votes::switched_on(), conflicts_with_all = ["json", "cases", "confirm_github", "forget_github"])]
    pub sent: bool,

    /// Confirm this installation's votes with a GitHub account: shows an address and a code, then
    /// waits up to 10 minutes for the hub to see it confirmed (Ctrl-C stops waiting, harmless).
    #[arg(long, hide = !crate::telemetry::votes::switched_on(), conflicts_with_all = ["json", "cases", "forget_github"])]
    pub confirm_github: bool,

    /// Take the GitHub confirmation of this installation's votes back at the hub.
    #[arg(long, hide = !crate::telemetry::votes::switched_on(), conflicts_with_all = ["json", "cases"])]
    pub forget_github: bool,
}

impl ArenaArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): the table and `--sent` are
    /// local reads (a child plans and sends no vote); `--confirm-github` and `--forget-github` ask
    /// the hub and are refused.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.confirm_github || self.forget_github {
            super::ChildGate::Refused("c3 arena")
        } else {
            super::ChildGate::LocalRead
        }
    }
}

/// Print the arena and return the process exit code.
pub fn run(args: ArenaArgs) -> i32 {
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    if args.sent {
        return crate::telemetry::votes::print_sent();
    }
    if args.confirm_github {
        return crate::telemetry::votes::confirm_github();
    }
    if args.forget_github {
        return crate::telemetry::votes::forget_github();
    }
    crate::arena::run(&args.collab_dir, &args.task, args.json, args.cases)
}
