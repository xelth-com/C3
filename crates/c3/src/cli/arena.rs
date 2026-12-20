//! `c3 arena` - the local rating of the reviewers by the problems the judge proved; the logic
//! lives in [`crate::arena`], its votes for the hub in [`crate::telemetry::votes`].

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

    /// The arena votes whose files are in the telemetry home, word for word: queued and
    /// acknowledged. Reads nothing of the project and sends nothing.
    #[arg(long, conflicts_with_all = ["json", "cases", "task", "forget"])]
    pub sent: bool,

    /// Ask the hub to delete the arena votes sent with the key here, then remove the key and its
    /// messages. The hub's nightly backups keep what was deleted for up to 14 days. Works with
    /// telemetry off, too.
    #[arg(long, conflicts_with_all = ["json", "cases", "task"])]
    pub forget: bool,
}

impl ArenaArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): the table and `--sent` are
    /// local reads (a child makes and sends no vote); `--forget` deletes at the hub and is refused.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.forget {
            super::ChildGate::Refused("c3 arena")
        } else {
            super::ChildGate::LocalRead
        }
    }
}

/// Print the arena and return the process exit code.
pub fn run(args: ArenaArgs) -> i32 {
    use crate::telemetry::votes;
    if let Some(code) = args.child_gate().refuse() {
        return code;
    }
    if args.sent {
        for l in votes::sent(&votes::home(), &crate::telemetry::hub().base) {
            println!("{l}");
        }
        return 0;
    }
    if args.forget {
        let out = votes::forget(&votes::home(), &votes::Tools::real());
        for l in &out.lines {
            println!("{l}");
        }
        if out.deleted {
            println!("{}", votes::BACKUPS);
        }
        return i32::from(!out.done);
    }
    crate::arena::run(&args.collab_dir, &args.task, args.json, args.cases)
}
