//! Subcommand argument structs and entry points. Each submodule owns one `c3`
//! subcommand: its clap `Args` struct and a `run(args) -> i32` returning the process
//! exit code. The binary in `c3-cli` only parses and dispatches.

pub mod branches;
pub mod budget;
pub mod consult;
pub mod doctor;
pub mod explain;
pub mod fail;
pub mod fetch;
pub mod findings;
pub mod finish;
pub mod hook;
pub mod index;
pub mod init;
pub mod maintain;
pub mod manifest;
pub mod mcp;
pub mod pack;
pub mod router;
pub mod scoreboard;
pub mod scout;
pub mod snapshot;
pub mod telemetry;
pub mod update;
pub mod work;

/// (0.2.16, W1-2) The run guard at the top of `c3 consult`, `c3 work`, `c3 finish`, `c3 fail`,
/// `c3 manifest` and `c3 maintain --run`: inside a reviewer or worker child C3 started, or with the
/// working directory in a throwaway reviewer worktree ([`crate::engines::run_refusal`]), it prints
/// the one refusal line naming the reason on stderr and returns the exit code (1, the code of
/// every refusal of these commands); `None` lets the command run. The read-only forms are exempted
/// by their callers before they call it.
pub(crate) fn refuse_in_child(tool: &str) -> Option<i32> {
    let reason = crate::engines::run_refusal()?;
    eprintln!("{}", crate::engines::run_refusal_line(tool, &reason));
    Some(1)
}
