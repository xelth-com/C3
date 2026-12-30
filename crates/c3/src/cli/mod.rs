//! Subcommand argument structs and entry points. Each submodule owns one `c3`
//! subcommand: its clap `Args` struct and a `run(args) -> i32` returning the process
//! exit code. The binary in `c3-cli` only parses and dispatches.

pub mod arena;
pub mod branches;
pub mod budget;
pub mod consult;
pub mod dashboard;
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
pub mod roster;
pub mod router;
pub mod scoreboard;
pub mod scout;
pub mod snapshot;
pub mod telemetry;
pub mod update;
pub mod work;

/// (0.2.16, W1-2) The run guard: inside a reviewer or worker child C3 started, or with the working
/// directory in a throwaway reviewer worktree ([`crate::engines::run_refusal`]; C3's own
/// maintenance role passes), it prints the one refusal line naming the reason on stderr and returns
/// the exit code (1, the code of every refusal of these commands); `None` lets the command run.
/// (0.2.16, F04) The binary calls it before the dispatch for every form [`ChildGate`] calls
/// writing; the commands keep their own call too (the same line), so a form is refused whichever
/// layer sees it first. The reading forms are exempted by their callers before they call it.
pub fn refuse_in_child(tool: &str) -> Option<i32> {
    let reason = crate::engines::run_refusal()?;
    eprintln!("{}", crate::engines::run_refusal_line(tool, &reason));
    Some(1)
}

/// The line after an internal error of C3 (a panic): how to tell its makers. `None` where nobody could
/// or should - inside a child, or while the telemetry is off.
pub fn fault_hint() -> Option<String> {
    (crate::engines::run_refusal().is_none() && crate::telemetry::switch(None).on).then(|| {
        "c3: this is a fault of C3 itself. To tell its makers (ask the user first): c3 suggest --kind fault \"<what you did and what happened>\""
            .to_string()
    })
}

/// Whether a panic's text is `println!` finding its reader gone (`c3 arena | head`): no fault of C3.
/// The numbers are `EPIPE`, and on Windows `ERROR_BROKEN_PIPE` and `ERROR_NO_DATA`.
pub fn reader_is_gone(panic_text: &str) -> bool {
    panic_text.starts_with("failed printing to std")
        && [32, 109, 232]
            .iter()
            .any(|n| panic_text.contains(&format!("(os error {n})")))
}

/// (0.2.16, F04) What the run guard does with one parsed `c3` command inside a reviewer or worker
/// child, or inside a throwaway reviewer worktree. The rule is deny by default: a child runs only
/// the reading forms the MCP server also offers a child ([`crate::mcp::CHILD_READ_ONLY_TOOLS`]) and
/// a short list of local status reads; every other form is refused before it starts. (F06-1) In a
/// child both kinds read what is cached and ask nobody - `c3 providers` as with `--no-network`, a
/// `--dry-run` preflight with the network off: no vendor quota read, no quota cache or failure
/// record written, no sign-in probe started ([`crate::budget::in_reading_child`]). The binary
/// classifies every command (`child_gate` in `c3-cli`, a match
/// with no catch-all arm, so a new command does not build until it is classified); a command with
/// both reading and writing forms owns its predicate (`child_gate` next to its `Args`), which the
/// binary and the command's own check both call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChildGate {
    /// A reading form the MCP server also offers a child: that tool's name.
    Mcp(&'static str),
    /// A local status read the child MCP set does not offer: in a child it sends nothing and writes
    /// no state a later run reads (a `--dry-run` reads the cached quota windows only).
    LocalRead,
    /// The command keeps its own hands off inside a child: the hook prints nothing, `doctor`
    /// repairs nothing, the MCP server offers only the reduced tool set.
    SelfHandled,
    /// Writes, sends or starts something: refused, the refusal line naming this tool.
    Refused(&'static str),
}

/// (0.4.0) Before a command that writes or sends anything: the redactor learns this machine's keys (by
/// value) and this repository's own patterns. `Some(exit code)`: the patterns cannot be used, which has
/// been said, and nothing may start.
pub fn know_secrets(tool: &str, more: &[&str]) -> Option<i32> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let repo_root = crate::providers::resolve_repo_root(&cwd);
    match crate::pack::clean::install(&repo_root, more) {
        Ok(()) => None,
        Err(why) => {
            eprintln!("{tool}: {why}.");
            Some(1)
        }
    }
}

/// [`know_secrets`] for a form that only lists, waits or stops: a line of `.c3/secret-patterns` that cannot be
/// used does not keep it back. What it would still have to clean it then leaves, and says so.
pub fn know_secrets_if_usable() {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let _ = crate::pack::clean::install(&crate::providers::resolve_repo_root(&cwd), &[]);
}

impl ChildGate {
    /// Refuse a writing form inside a child ([`refuse_in_child`]): `Some(exit code)` after the
    /// refusal line; `None` lets the form run (a reading form always, a writing one outside a
    /// child).
    pub fn refuse(self) -> Option<i32> {
        match self {
            ChildGate::Refused(tool) => refuse_in_child(tool),
            ChildGate::Mcp(_) | ChildGate::LocalRead | ChildGate::SelfHandled => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::reader_is_gone;

    #[test]
    fn only_a_closed_pipe_of_println_is_a_reader_gone() {
        for yes in [
            "failed printing to stdout: Broken pipe (os error 32)",
            "failed printing to stdout: Die Pipe wird gerade geschlossen. (os error 232)",
            "failed printing to stderr: Broken pipe (os error 32)",
        ] {
            assert!(reader_is_gone(yes), "{yes}");
        }
        for no in [
            "failed printing to stdout: No space left on device (os error 28)",
            "called `Result::unwrap()` on an `Err` value: Broken pipe (os error 32)",
            "index out of bounds",
        ] {
            assert!(!reader_is_gone(no), "{no}");
        }
    }
}
