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

    /// Ask the hub to delete the arena votes sent with the key here and the GitHub link, then remove
    /// the key and its messages. The hub's nightly backups keep what was deleted for up to 14 days.
    /// Works with telemetry off, too.
    #[arg(long, conflicts_with_all = ["json", "cases", "task"])]
    pub forget: bool,

    /// Let the arena votes sent with the key here count for a GitHub account: prints a code to type
    /// on the hub's page, signed in there with GitHub, and waits up to ten minutes for it. The hub
    /// then keeps a keyed hash of the account's id with the key. Needs telemetry on. For the person at
    /// the keyboard: an AI assistant does not run it and does not ask for the code.
    #[arg(long, conflicts_with_all = ["json", "cases", "task", "sent", "forget", "forget_github"])]
    pub confirm_github: bool,

    /// Ask the hub to remove the GitHub link of the key here; the votes stay there and count without
    /// GitHub. Needs telemetry on (`--forget`, which deletes the votes too, does not). For the person
    /// at the keyboard, like `--confirm-github`.
    #[arg(long, conflicts_with_all = ["json", "cases", "task", "sent", "forget"])]
    pub forget_github: bool,
}

impl ArenaArgs {
    /// (0.2.16, F04) This form inside a child ([`super::ChildGate`]): the table and `--sent` are
    /// local reads (a child makes and sends no vote); `--forget` and the GitHub commands ask the hub
    /// for a change and are refused.
    pub fn child_gate(&self) -> super::ChildGate {
        if self.forget || self.confirm_github || self.forget_github {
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
        let mut said = crate::telemetry::lines::Said::aloud();
        let done = votes::forget(&votes::home(), &votes::Tools::real(), &mut said);
        said.end();
        return i32::from(!done);
    }
    if args.confirm_github || args.forget_github {
        let command = if args.confirm_github {
            votes::confirm_github
        } else {
            votes::forget_github
        };
        let mut said = crate::telemetry::lines::Said::aloud();
        let done = command(
            &votes::home(),
            &votes::Tools::real(),
            &votes::facts(None),
            &crate::telemetry::hub().base,
            &mut said,
        );
        said.end();
        return i32::from(!done);
    }
    crate::arena::run(&args.collab_dir, &args.task, args.json, args.cases)
}
