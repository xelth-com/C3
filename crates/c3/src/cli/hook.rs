//! `c3 hook` — the one-line SessionStart summary (milestone 3). Mirrors
//! `codex-consult-hook.ps1`: always exits 0, never touches the network; the logic
//! lives in [`crate::hook`].

use clap::Args;

/// Arguments of `c3 hook` (see `docs/port/cli-surface.md` §4). The plugin hook has one
/// parameter, `-CollabDir`.
#[derive(Args, Debug, Default)]
pub struct HookArgs {
    /// Where consultations are stored. Relative paths resolve against the git repo root.
    #[arg(long, default_value = ".collab")]
    pub collab_dir: String,
    /// (wave 27c, D13) The command the pointer line names for a host without skills (default:
    /// this binary's `consult --explain coordinate`). The harness shim passes the plugin's form
    /// (`powershell -NoProfile -ExecutionPolicy Bypass -File "<scripts>\codex-consult.ps1"
    /// -Explain coordinate`).
    #[arg(long, default_value = "", hide = true)]
    pub explain_command: String,
    /// (R30 wave-boundary compaction) The SessionStart source (`startup`/`resume`/`compact`), as
    /// the plugin hook reads it from its stdin event. Only `compact` changes the output (one extra
    /// re-hydration line); any other value, or none, prints the startup/resume output unchanged.
    #[arg(long, default_value = "", hide = true)]
    pub source: String,
    /// Hook protocol. Auto, Claude Code, Qwen Code and MiniMax Code print plain lines
    /// (`qwen-code` and `mcode` read stdin JSON, enter `cwd` and append their waiting rule).
    /// Antigravity emits `injectSteps`. Kimi Code, Codex CLI and Z Code emit SessionStart
    /// `additionalContext`. Grok CLI emits one top-level `systemMessage`. Mistral Vibe emits one
    /// `hook_specific_output.additional_context` line. Muse has no SessionStart hook, so no value.
    /// Inside a child C3 started (`C3_CHILD`) every value prints nothing (or `{}`).
    #[arg(long, value_enum, default_value_t = crate::hook::HookHost::Auto)]
    pub host: crate::hook::HookHost,
}

/// This process's environment: Claude Code's user settings are found - and written - by it, so it is
/// named only here and in `c3 doctor`. A value that is not Unicode still counts as set.
fn real_env(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

/// Print the SessionStart line and return the process exit code (always 0, as the
/// plugin hook is: a session must never fail because a reviewer check did).
pub fn run(args: HookArgs) -> i32 {
    crate::hook::run_for_host(
        &args.collab_dir,
        &args.explain_command,
        &args.source,
        args.host,
        &real_env,
    )
}
