//! `c3 arena` - the local rating of the reviewers by the problems the judge proved; the logic
//! lives in [`crate::arena`].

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
}

/// Print the arena and return the process exit code.
pub fn run(args: ArenaArgs) -> i32 {
    crate::arena::run(&args.collab_dir, &args.task, args.json, args.cases)
}
