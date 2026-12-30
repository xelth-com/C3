//! The SessionStart hook behind `c3 hook`: the availability summary of `providers --short`
//! without any network call, always exit 0.
//!
//! C3 calls [`crate::providers::short_line_and_unspent`] in-process instead of shelling out to the
//! PowerShell plugin's provider script. The default/Claude mode prints the availability and
//! coordinator-pointer lines, plus any enabled maintenance or repository notices. Antigravity, Kimi
//! Code, Codex CLI and Z Code join those lines with their waiting rule inside one host-specific
//! JSON line.

use c3_core::one_line;

use crate::providers::{resolve_codex_launcher, short_line_and_unspent, Options};
use crate::setup::idle_compact::{self, Env};

/// The one sentence of the operator's waiting rule (the SessionStart scripts in `plugin/hooks/`
/// print the whole rule; the `coordinate` skill states it in its first lines) that `c3 consult
/// --detach` and `c3 work --detach` print on stderr when they start - where the waiting begins.
pub const WAITING_NOTICE: &str = "waiting rule (every session, with or without c3): before you end a turn while this runs, call ScheduleWakeup with delaySeconds 1800 and a one-line prompt saying what to check - a wake-up inside the cache lifetime keeps your context cached, a notice after a long idle gap makes you re-read it at full price";

/// The coordinator's rule "do not ask for a yes that was already given" (the `coordinate` skill has it
/// in full), printed right before the waiting rule at every session start: here for the hosts with a
/// `c3 hook --host` of their own, in `plugin/hooks/c3-hook.sh` and `c3-hook.ps1` for Claude Code.
pub const GO_AHEAD_RULE: &str = "c3: GO-AHEAD RULE. Do not ask for a yes that was already given: once the operator has decided a direction, start its first step in the same turn. Ask only before what cannot be undone, leaves the machine or is reserved for the operator, or at a real fork. A yes covers only what was asked, not a later or larger action.";

/// The Antigravity SessionStart waiting rule appended after the computed hook lines when
/// `c3 hook --host antigravity` runs.
pub const ANTIGRAVITY_WAITING_RULE: &str = "c3: WAITING RULE (Antigravity host). Run consultations, panels, and c3 work directly (without --detach) as a background run_command with NotificationTimeoutSeconds, then end your turn; you are woken when it exits. On Windows, Antigravity's run_command Job object kills --detach children when the command returns (if using --detach on Unix or via c3_panel MCP, wait with --wait as a background run_command). Do not poll in a loop and do not schedule cache-warming timers.";

/// The Antigravity detach waiting notice printed by `c3 consult --detach` and `c3 work --detach`
/// when the coordinator host is `antigravity`.
pub const ANTIGRAVITY_WAITING_NOTICE: &str = "waiting rule (Antigravity): on Windows run_command kills --detach children when the command exits - prefer running c3 consult / c3 work without --detach as a background run_command (set NotificationTimeoutSeconds), or chain --wait in the same command; do not poll or set cache-warming timers";

/// The Muse detach waiting notice printed by `c3 consult --detach` and `c3 work --detach`
/// when the coordinator host is `muse`. Muse delivers a finished BACKGROUND SHELL COMMAND to
/// the session automatically, but a `--detach` child is started by a foreground command that
/// has already exited, so nothing delivers it: the coordinator either runs the consultation
/// without `--detach` as a background shell command, or tracks the detached run with `--wait`
/// in a background shell command. Muse has no Claude Code `ScheduleWakeup` timer and no
/// `/compact` command.
pub const MUSE_WAITING_NOTICE: &str = "waiting rule (Muse): prefer running c3 consult / c3 work without --detach as a background shell command - Muse delivers its completion to this session automatically. A --detach run survives the shell command that starts it (verified live on Windows) but is not delivered automatically: track it with c3 consult --task <task> --wait --id <id> (or c3 work --wait) in a background shell command, or check --status; do not poll in a loop and do not schedule cache-warming timers";

/// The Kimi Code SessionStart waiting rule appended after the computed hook lines.
pub const KIMI_WAITING_RULE: &str = "c3: WAITING RULE (Kimi Code host). Start reviews with c3 consult --detach, then end your turn. Use --status for a one-off non-blocking check, or run bounded --wait as a background Bash task and rely on Kimi's automatic completion notification. Kimi has no compact-source SessionStart, so do not rely on compact-specific hook rehydration: resume from the recorded detach id and status command. Do not poll in a loop and do not schedule cache-warming timers.";

/// The Kimi Code detach waiting notice printed by `c3 consult --detach` and `c3 work --detach`.
pub const KIMI_WAITING_NOTICE: &str = "waiting rule (Kimi Code): c3 consult --detach returns immediately; use non-blocking --status for one-off checks or bounded --wait as a background Bash task and rely on Kimi's automatic completion notification; Kimi has no compact-source SessionStart, so after /compact resume from the recorded detach id/status command instead of relying on compact-specific hook rehydration; do not poll or set cache-warming timers";

const CODEX_WAITING_RULE: &str = "c3: WAITING RULE (Codex CLI host). Start a long consultation or worker with --detach and keep its task and run id. Use --wait --id <id> to collect the result. If your shell has a deadline, bound the wait with --wait-timeout-sec. Use --status --id <id> to reconnect.";

const CODEX_WAITING_NOTICE: &str = "waiting rule (Codex CLI): keep the task and run id. Use --wait in a shell session and collect its result. If the shell has a deadline, set --wait-timeout-sec below it. Use --status to reconnect in a later shell call.";

/// The Qwen Code SessionStart waiting rule appended after the computed hook lines when
/// `c3 hook --host qwen-code` runs. Qwen Code wakes the coordinator with a task-notification
/// when a background task exits; `loop_wakeup` (the `/loop` skill) is the fallback heartbeat.
pub const QWEN_WAITING_RULE: &str = "c3: WAITING RULE (Qwen Code host). Run consultations, panels, and c3 work as background tasks (is_background); a background task wakes you with a task-notification when it exits. Before ending a turn while one runs, schedule a fallback loop_wakeup (delaySeconds 1800, a /loop prompt naming what to check). Do not poll in a tight loop.";

/// The Qwen Code detach waiting notice printed by `c3 consult --detach` and `c3 work --detach`
/// when the coordinator host is `qwen-code`. The detached child survives the shell command's
/// exit, but it is not a host background task, so no task-notification reports its exit - the
/// wake is a `loop_wakeup` that reads `--status`. The survival evidence is platform-specific:
/// verified live on Windows (`CREATE_BREAKAWAY_FROM_JOB` succeeds); on Unix the spawn runs in
/// its own process group (`process_group(0)`), the counterpart of `CREATE_NEW_PROCESS_GROUP`.
#[cfg(windows)]
pub const QWEN_WAITING_NOTICE: &str = "waiting rule (Qwen Code): the detached child survives this command's exit (Windows Job breakaway succeeds) but sends no task-notification - arm a loop_wakeup (delaySeconds 1800, a /loop prompt naming what to check) and read --status at each wake; or run c3 consult / c3 work without --detach as a background task (is_background), whose exit wakes you with a task-notification; do not poll in a tight loop";
#[cfg(not(windows))]
pub const QWEN_WAITING_NOTICE: &str = "waiting rule (Qwen Code): the detached child survives this command's exit (it runs in its own process group) but sends no task-notification - arm a loop_wakeup (delaySeconds 1800, a /loop prompt naming what to check) and read --status at each wake; or run c3 consult / c3 work without --detach as a background task (is_background), whose exit wakes you with a task-notification; do not poll in a tight loop";

/// (zcode host) The Z Code SessionStart waiting rule appended after the computed hook lines when
/// `c3 hook --host zcode` runs. Z Code has no `ScheduleWakeup`: its Bash tool runs a command with
/// `run_in_background` and calls the model back when it exits. A `--detach` child is NOT killed
/// with the command that started it (measured on Windows: the tool shell runs in the app's
/// kill-on-close Job object, breakaway refused, the handle outlives every command) - it ends with
/// the Z Code app.
pub const ZCODE_WAITING_RULE: &str = "c3: WAITING RULE (Z Code host). Run consultations, panels, and c3 work without --detach as a background command (the Bash tool's run_in_background) and end your turn: Z Code calls you back when it exits. A --detach child outlives its command and ends with the Z Code app - come back with --status, or run --wait as a background command. Do not poll in a loop and do not set cache-warming timers.";

/// (zcode host) The Z Code detach waiting notice printed by `c3 consult --detach` and
/// `c3 work --detach` when the coordinator host is `zcode` - so it names no subcommand: the
/// command that printed it names its own `--status` line.
pub const ZCODE_WAITING_NOTICE: &str = "waiting rule (Z Code): a --detach child outlives this command (it ends with the Z Code app) - come back with the printed --status command, or run --wait as a background command and end your turn; do not poll or set cache-warming timers";

/// (grok host) The Grok SessionStart waiting rule appended after the computed hook lines.
/// Grok's native wait is a background shell command (`block_until_ms` 0), whose completion
/// is delivered to the session. `/compact` is the operator's command: compaction does not
/// re-run SessionStart, and `PreCompact` / `PostCompact` drop `systemMessage`, so this hook
/// cannot rehydrate.
pub const GROK_WAITING_RULE: &str = "c3: WAITING RULE (Grok host). Run consultations, panels, and c3 work without --detach as a background shell command (block_until_ms 0) and end your turn: Grok calls you back when it exits. A --detach child outlives its command and is not delivered automatically - come back with --status, or run --wait as a background command. /compact is the operator's command and SessionStart does not rehydrate after it: resume from the recorded detach id. Do not poll in a loop and do not set cache-warming timers.";

/// (grok host) The detach waiting notice. On Windows the tool shell sits in its own
/// kill-on-close Job (breakaway refused). Measured live: the Job is not closed when the
/// command returns, so a `--detach` child survives that command and later commands, and
/// ends when the Job handle closes. It is not a background shell command, so Grok does not
/// deliver its completion. On Unix the child runs in its own process group.
#[cfg(windows)]
pub const GROK_WAITING_NOTICE: &str = "waiting rule (Grok): prefer running c3 consult / c3 work without --detach as a background shell command (block_until_ms 0) - Grok delivers its completion to this session. A --detach child survives the launching command (Windows: breakaway is denied, and this command's kill-on-close Job stays open after the command returns) but is not that command, so nothing wakes you when it finishes, and it ends when that Job closes: come back with the printed --status command, or run --wait as a background command. /compact is the operator's command and SessionStart does not rehydrate after it: resume from the recorded detach id. Do not poll in a loop and do not schedule cache-warming timers";
#[cfg(not(windows))]
pub const GROK_WAITING_NOTICE: &str = "waiting rule (Grok): prefer running c3 consult / c3 work without --detach as a background shell command (block_until_ms 0) - Grok delivers its completion to this session. A --detach child survives this command's exit (it runs in its own process group) but is not that command, so nothing wakes you when it finishes: come back with the printed --status command, or run --wait as a background command. /compact is the operator's command and SessionStart does not rehydrate after it: resume from the recorded detach id. Do not poll in a loop and do not schedule cache-warming timers";

/// (vibe host) The Vibe SessionStart waiting rule appended after the computed hook lines when
/// `c3 hook --host vibe` runs. Vibe's native wait is a background shell command (`background =
/// true` in the managed shell tools, `process_start` elsewhere): a background process's end
/// starts a turn in the idle session, so run without `--detach` and end the turn. A `--detach`
/// child is not such a process. Vibe's `/compact` (and auto-compaction) never re-fires
/// `session_start` (its sources are `startup` / `resume` / `clear` / `fork`), so the hook cannot
/// rehydrate after it. The rule is platform-split like the notice: on Windows the child's
/// kill-on-close Job (app-level) ends it; on Unix it runs in its own process group and survives.
#[cfg(windows)]
pub const VIBE_WAITING_RULE: &str = "c3: WAITING RULE (Vibe host). Run c3 consult / c3 work without --detach as a background shell command (background = true) and end your turn - Vibe wakes you when it ends. A --detach child outlives its command and ends with the Vibe app's Job: come back with --status or run --wait as a background command. /compact does not re-run session_start. Do not poll or set cache-warming timers.";
#[cfg(not(windows))]
pub const VIBE_WAITING_RULE: &str = "c3: WAITING RULE (Vibe host). Run c3 consult / c3 work without --detach as a background shell command (background = true) and end your turn - Vibe wakes you when it ends. A --detach child survives this command's exit in its own process group: come back with --status or run --wait as a background command. /compact does not re-run session_start. Do not poll or set cache-warming timers.";
/// (vibe host) The Vibe detach waiting notice printed by `c3 consult --detach` and
/// `c3 work --detach` when the coordinator host is `vibe`. Measured live on Windows from a Vibe
/// 3.2.1 shell command: the shell sits in a kill-on-close Job object that forbids breakaway
/// (`CREATE_BREAKAWAY_FROM_JOB` refused, `job breakaway = denied`), and that Job is NOT closed
/// when the command returns - a detached child was still alive in later shell commands - so it
/// ends when the Job closes (with the Vibe app session). It is not a session background process,
/// so no completion turn wakes the coordinator. On Unix the spawn runs in its own process group.
#[cfg(windows)]
pub const VIBE_WAITING_NOTICE: &str = "waiting rule (Vibe): prefer running c3 consult / c3 work without --detach as a background shell command (background = true) - Vibe starts a new turn when it ends. A --detach child survives the launching command (Windows: breakaway is denied, and this command's kill-on-close Job stays open after the command returns) but is not that background process, so nothing wakes you when it finishes, and it ends when that Job closes: come back with the printed --status command, or run --wait as a background command. /compact does not re-run session_start: resume from the recorded detach id. Do not poll in a loop and do not schedule cache-warming timers";
#[cfg(not(windows))]
pub const VIBE_WAITING_NOTICE: &str = "waiting rule (Vibe): prefer running c3 consult / c3 work without --detach as a background shell command (background = true) - Vibe starts a new turn when it ends. A --detach child survives this command's exit (it runs in its own process group) but is not that background process, so nothing wakes you when it finishes: come back with the printed --status command, or run --wait as a background command. /compact does not re-run session_start: resume from the recorded detach id. Do not poll in a loop and do not schedule cache-warming timers";

/// (mcode host) The MiniMax Code SessionStart waiting rule appended after the computed hook lines
/// when `c3 hook --host mcode` runs. MiniMax Code's native wait is a background shell task
/// (`run_in_background`): when such a task ends, the runtime resumes this session, so run without
/// `--detach` and end the turn. A `--detach` child outlives the command that started it
/// (measured on Windows: `CREATE_BREAKAWAY_FROM_JOB` succeeds and the shell tool's process tree is
/// not killed when the command returns) but is not such a task, so nothing delivers it. Compaction
/// raises PreCompact/PostCompact; a SessionStart re-fire after it is not documented, so the hook
/// cannot be relied on to rehydrate.
pub const MCODE_WAITING_RULE: &str = "c3: WAITING RULE (MiniMax Code host). Run c3 consult / c3 work without --detach as a background shell task and end your turn - MiniMax Code resumes this session when it ends. A --detach child outlives its command and wakes nobody: come back with --status, or run --wait as a background task. Do not poll in a loop and do not set cache-warming timers.";

/// (mcode host) The MiniMax Code detach waiting notice printed by `c3 consult --detach` and
/// `c3 work --detach` when the coordinator host is `mcode`. Measured live on Windows from a
/// `mcode 0.8.5` shell-tool command: breakaway succeeds (`job breakaway = yes`) and a detached
/// child was still running in later shell commands, its result readable with `--status`; it is not
/// a background task, so no completion resumes the session. On Unix the spawn runs in its own
/// process group.
#[cfg(windows)]
pub const MCODE_WAITING_NOTICE: &str = "waiting rule (MiniMax Code): prefer running c3 consult / c3 work without --detach as a background shell task - MiniMax Code resumes this session when the task ends. A --detach child survives this command's exit (measured on Windows: breakaway succeeds and the shell tool's process tree is not killed when the command returns) but is not a background task, so nothing wakes you when it finishes: come back with the printed --status command, or run --wait as a background task. Compaction is not known to re-fire this hook: resume from the recorded detach id. Do not poll in a loop and do not schedule cache-warming timers";
#[cfg(not(windows))]
pub const MCODE_WAITING_NOTICE: &str = "waiting rule (MiniMax Code): prefer running c3 consult / c3 work without --detach as a background shell task - MiniMax Code resumes this session when the task ends. A --detach child survives this command's exit (it runs in its own process group) but is not a background task, so nothing wakes you when it finishes: come back with the printed --status command, or run --wait as a background task. Compaction is not known to re-fire this hook: resume from the recorded detach id. Do not poll in a loop and do not schedule cache-warming timers";

/// The visible note printed where a detached run begins when the caller's Windows Job object
/// forbade `CREATE_BREAKAWAY_FROM_JOB`: the child stays in that Job and ends when it closes.
/// `None` when breakaway succeeded (or there is no Job), so nothing is printed. (0.2.16, W1-6) It
/// names the measurement and both ways the Job may close: a Job that belongs to the launching
/// command ends the run when that command returns, an app-level Job when the host closes it.
pub fn breakaway_denied_note(denied: bool) -> Option<&'static str> {
    denied.then_some("note: job breakaway = denied (measured when this run started): this shell's Job object forbids breakaway - the detached run stays in that Job and ends when the Job closes: when this command returns if the Job belongs to the command, otherwise when the host closes it (for example when the session ends); for long runs prefer a non-detached background command or chain --wait in the same command")
}

/// (0.2.16, W1-6) The Windows detach notices that state the spawn's Job breakaway: `(host, the
/// claim in its notice, the text when breakaway succeeded, the text when it was denied)`. The
/// notice printed where a detached run begins carries the MEASURED outcome
/// ([`measured_waiting_notice`]), never a claim the spawn contradicted.
#[cfg(windows)]
const BREAKAWAY_CLAIMS: &[(&str, &str, &str, &str)] = &[
    (
        "qwen-code",
        "survives this command's exit (Windows Job breakaway succeeds) but sends",
        "survives this command's exit (job breakaway = yes, measured when it started) but sends",
        "stays in this shell's Job (job breakaway = denied, measured when it started), ends when that Job closes, and sends",
    ),
    (
        "mcode",
        "survives this command's exit (measured on Windows: breakaway succeeds and the shell tool's process tree is not killed when the command returns) but is",
        "survives this command's exit (job breakaway = yes, measured when it started; the shell tool's process tree is not killed when the command returns) but is",
        "stays in this shell's Job (job breakaway = denied, measured when it started) and ends when that Job closes; it is",
    ),
    (
        "grok",
        "(Windows: breakaway is denied, and this command's kill-on-close Job stays open after the command returns) but is not that command, so nothing wakes you when it finishes, and it ends when that Job closes:",
        "(job breakaway = yes, measured when it started: it runs outside this command's kill-on-close Job) but is not that command, so nothing wakes you when it finishes:",
        "(job breakaway = denied, measured when it started, and this command's kill-on-close Job stays open after the command returns) but is not that command, so nothing wakes you when it finishes, and it ends when that Job closes:",
    ),
    (
        "vibe",
        "(Windows: breakaway is denied, and this command's kill-on-close Job stays open after the command returns) but is not that background process, so nothing wakes you when it finishes, and it ends when that Job closes:",
        "(job breakaway = yes, measured when it started: it runs outside this command's kill-on-close Job) but is not that background process, so nothing wakes you when it finishes:",
        "(job breakaway = denied, measured when it started, and this command's kill-on-close Job stays open after the command returns) but is not that background process, so nothing wakes you when it finishes, and it ends when that Job closes:",
    ),
];

/// (0.2.16, W1-6) The waiting notice printed where a detached run begins (`c3 consult --detach`,
/// `c3 work --detach`), with the Job breakaway the spawn measured (`breakaway_denied`) in place of
/// the host notice's own claim ([`BREAKAWAY_CLAIMS`]; Windows). A notice that states nothing about
/// breakaway, and every notice off Windows (no Job, nothing measured), is [`waiting_notice`].
pub fn measured_waiting_notice(host: &str, breakaway_denied: bool) -> String {
    let notice = waiting_notice(host);
    #[cfg(windows)]
    if let Some((_, claim, yes, denied)) = BREAKAWAY_CLAIMS.iter().find(|c| c.0 == host) {
        let measured = if breakaway_denied { denied } else { yes };
        return notice.replacen(claim, measured, 1);
    }
    #[cfg(not(windows))]
    let _ = breakaway_denied;
    notice.to_string()
}

/// Host-specific waiting notice printed where a detached run begins (`c3 consult --detach`,
/// `c3 work --detach`).
pub fn waiting_notice(host: &str) -> &'static str {
    match host {
        "antigravity" => ANTIGRAVITY_WAITING_NOTICE,
        "muse" => MUSE_WAITING_NOTICE,
        "kimi-code" => KIMI_WAITING_NOTICE,
        "codex" => CODEX_WAITING_NOTICE,
        "qwen-code" => QWEN_WAITING_NOTICE,
        "zcode" => ZCODE_WAITING_NOTICE,
        "grok" => GROK_WAITING_NOTICE,
        "vibe" => VIBE_WAITING_NOTICE,
        "mcode" => MCODE_WAITING_NOTICE,
        _ => WAITING_NOTICE,
    }
}

/// Host mode for `c3 hook --host`.
#[derive(clap::ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HookHost {
    #[default]
    Auto,
    #[value(name = "claude-code")]
    ClaudeCode,
    Antigravity,
    #[value(name = "kimi-code")]
    KimiCode,
    Codex,
    #[value(name = "qwen-code")]
    QwenCode,
    /// (zcode host) Z Code: the same SessionStart lines as ONE `hookSpecificOutput` JSON line.
    Zcode,
    /// (grok host) Grok CLI: the same SessionStart lines as ONE top-level `systemMessage`.
    #[value(name = "grok")]
    Grok,
    /// (vibe host) Mistral Vibe: the same SessionStart lines as ONE
    /// `hook_specific_output.additional_context` JSON line.
    #[value(name = "vibe")]
    Vibe,
    /// (mcode host) MiniMax Code: the same SessionStart lines as PLAIN TEXT - a `SessionStart`
    /// hook's stdout with exit code 0 is added as context for the Agent.
    #[value(name = "mcode")]
    Mcode,
}

/// Maximum stdin payload read by a JSON SessionStart hook (1 MiB).
pub const MAX_HOOK_STDIN_BYTES: usize = 1024 * 1024;
/// Maximum time a JSON hook waits for a non-TTY stdin pipe to close before falling back to `{}`.
const HOOK_STDIN_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1000);

/// The exact message the plugin prints when `codex` is not on PATH.
const CODEX_MISSING: &str =
    "codex-consult: codex CLI not found on PATH - follow the setup-providers skill before consulting a reviewer";

/// Compute the SessionStart lines, print them, and return 0. `collab_dir` is the value of
/// `--collab-dir` (endpoint health is read from every task ledger under it; no network,
/// no lock, nothing written there); `explain_command` the pointer line's command (`""`: this binary's
/// own `consult --explain coordinate`). `source` is the SessionStart source (`startup`/`resume`/
/// `compact`); only `compact` adds the (R30) re-hydration line, so startup/resume stay unchanged.
/// `env` is the environment [`idle_compact`] finds Claude Code's user settings by - and writes them:
/// only the `c3 hook` command passes the real one.
pub fn run(collab_dir: &str, explain_command: &str, source: &str, env: Env<'_>) -> i32 {
    run_for_host(collab_dir, explain_command, source, HookHost::Auto, env)
}

/// [`run`] with an explicit `--host` selection (`auto`/`claude-code` keep the plain-line stdout;
/// `antigravity`, `kimi-code`, and `codex` read bounded stdin JSON, switch to the payload workspace,
/// append their waiting rule, and print one host-specific JSON line; `qwen-code` reads bounded
/// stdin JSON, switches cwd to `cwd`, honours the SessionStart `source`, appends the Qwen waiting
/// rule, and prints plain lines - Qwen Code injects SessionStart stdout as context; `zcode` reads
/// bounded stdin JSON the same way and answers with ONE `hookSpecificOutput` JSON line, because Z
/// Code takes a hook's context from JSON only and drops plain text - the event's `source` wins
/// over `--source` when it is one Z Code names). `grok` reads bounded stdin the same way, takes
/// the workspace from `cwd` or `workspaceRoot`, honours only the sources `new` and `load` (neither
/// adds the R30 line; `--source` is the fallback when the event names neither), and answers with
/// ONE `{"systemMessage":...}` line — the only field a Grok SessionStart hook's reply is read for.
/// `vibe` reads bounded stdin the same way, enters the event's `cwd`, honours only the sources
/// `startup` / `resume` / `clear` / `fork` (none adds the R30 line; `--source` is the fallback
/// when the event names none of them), and answers with ONE
/// `{"hook_specific_output":{"additional_context":...}}` line — the only context field a Vibe
/// `session_start` hook's reply is read for. `mcode` reads bounded stdin JSON the same way, enters
/// the event's `cwd`, honours its `source` (only `compact` adds the R30 line; `--source` is the
/// fallback when the event names none), and prints PLAIN lines - a MiniMax Code `SessionStart` hook
/// adds plain stdout with exit code 0 as context.
pub fn run_for_host(
    collab_dir: &str,
    explain_command: &str,
    source: &str,
    host: HookHost,
    env: Env<'_>,
) -> i32 {
    match host {
        HookHost::Auto | HookHost::ClaudeCode => {
            // (0.2.16, W1-5) a reviewer or worker on the claude engine runs this hook too: inside a
            // C3 child it prints nothing and touches nothing, like every other host's path - no
            // coordinator pointer, no maintenance report taken from the coordinator, no detached
            // maintenance pass started while panel members run. (0.2.16, F02-2) Every host path
            // also treats a working directory inside a throwaway reviewer worktree as a child, the
            // mark dropped or not ([`crate::engines::child_or_reviewer_worktree`]).
            if crate::engines::child_or_reviewer_worktree().is_some() {
                return 0;
            }
            for l in collect_lines(
                collab_dir,
                explain_command,
                source,
                DEFAULT_COORDINATE_SKILL,
                env,
            ) {
                println!("{l}");
            }
            0
        }
        HookHost::Antigravity => run_json_hook(antigravity_json_line, |event| {
            json_hook_message(
                collab_dir,
                explain_command,
                extract_hook_cwd(event)?.as_deref(),
                "startup",
                ANTIGRAVITY_WAITING_RULE,
                DEFAULT_COORDINATE_SKILL,
                env,
            )
        }),
        HookHost::KimiCode => run_json_hook(context_json_line, |event| {
            json_hook_message(
                collab_dir,
                explain_command,
                hook_field(event, "cwd")?,
                "startup",
                KIMI_WAITING_RULE,
                "c3:coordinate",
                env,
            )
        }),
        HookHost::Codex => run_json_hook(context_json_line, |event| {
            json_hook_message(
                collab_dir,
                explain_command,
                hook_field(event, "cwd")?,
                hook_field(event, "source")?.unwrap_or("startup"),
                CODEX_WAITING_RULE,
                "c3:coordinate",
                env,
            )
        }),
        HookHost::QwenCode => run_qwen(collab_dir, explain_command, source, env),
        HookHost::Zcode => run_json_hook(context_json_line, |event| {
            message_around_pointer(
                collab_dir,
                hook_field(event, "cwd")?,
                &zcode_pointer_line(explain_command),
                &zcode_hook_source(event).unwrap_or_else(|| source.to_string()),
                ZCODE_WAITING_RULE,
                env,
            )
        }),
        HookHost::Grok => run_grok(collab_dir, explain_command, source, env),
        HookHost::Vibe => run_vibe(collab_dir, explain_command, source, env),
        HookHost::Mcode => run_mcode(collab_dir, explain_command, source, env),
    }
}

/// The coordinate skill's name as the Claude Code plugin registers it; the pointer line's
/// default, kept byte-identical for `auto`/`claude-code`/`antigravity`.
const DEFAULT_COORDINATE_SKILL: &str = "codex-consult:coordinate";
/// The coordinate skill's name as the Qwen Code extension registers it (extension `c3`).
const QWEN_COORDINATE_SKILL: &str = "c3:coordinate";
/// (zcode host) The coordinate skill's name as the Z Code plugin registers it (plugin `c3`).
const ZCODE_COORDINATE_SKILL: &str = "c3:coordinate";

fn collect_lines(
    collab_dir: &str,
    explain_command: &str,
    source: &str,
    skill: &str,
    env: Env<'_>,
) -> Vec<String> {
    collect_lines_with_pointer(
        collab_dir,
        &pointer_line_with_skill(explain_command, skill),
        source,
        env,
    )
}

/// The lines a host hook prints around `pointer` - the line naming the coordinator's rules as
/// that host spells them - with `source` the SessionStart source (only `compact` adds the R30
/// re-hydration line) and `env` the environment of the idle-compaction write.
fn collect_lines_with_pointer(
    collab_dir: &str,
    pointer: &str,
    source: &str,
    env: Env<'_>,
) -> Vec<String> {
    // (0.2.5, S1) the hook never moves C3's project folder, whatever collab path it looks at
    crate::state_dir::forbid_moves();
    // (0.2.5) every line goes out through `Printed`: at most MAX_LINE_CHARS characters, cut at a
    // character boundary - the SessionStart scripts forward the lines as they are; (F46-8) a line
    // printed before (its whole text) is not printed again
    let mut out = Printed::default();
    let mut lines = Vec::new();
    lines.extend(out.lines(&line(collab_dir)));
    // what is switched off in the roster: the first line counts active entries only, so a session
    // that starts anew would not know that anything else was there
    if let Some(l) = crate::roster_tree::hook_line() {
        lines.extend(out.lines(&l));
    }
    // the roster this session runs on: after a compaction the model no longer knows it set one
    if let Some(l) = crate::roster_session::hook_line() {
        lines.extend(out.lines(&l));
    }
    lines.extend(out.lines(pointer));
    // (R30 wave-boundary compaction) after a compaction the coordinator has lost the in-context
    // memory of who it is coordinating; restore it from the record it would itself write
    // (CODEX_CONSULT_COORDINATOR, resolved against the roster) so it can pick its detached runs
    // (the first line already names them) back up. Printed ONLY for the `compact` source.
    if source.eq_ignore_ascii_case("compact") {
        if let Some(l) = compaction_line() {
            lines.extend(out.lines(&l));
        }
    }
    // (wave 11) one extra line when C3 has a newer release on record: the cache is refreshed if it
    // is stale (within the 3 s budget) and the check is on; any error, a disabled check or an
    // up-to-date install prints nothing, so startup/resume/compact output is otherwise unchanged.
    if let Some(l) = crate::update::hook_line(chrono::Utc::now()) {
        lines.extend(out.lines(&l));
    }
    // (c3 maintain) one extra line when a finished maintenance pass has not been reported yet; the
    // hook also starts a detached pass when one is due and the feature is on. Silent on any error,
    // nothing printed when there is nothing to say, so startup/resume/compact output is otherwise
    // unchanged and never blocked.
    if let Some(l) = crate::maintain::hook_line(chrono::Utc::now()) {
        lines.extend(out.lines(&l));
    }
    // (repo model settings) C3 repairs this repository's stale agent model pins and lets AGENTS.md
    // follow the roster's successor, printing one line only when it changed something or could not
    // make a repair. Default ON (`C3_REPO_MODELS=off` / `"repo_models": false`); nothing inside a C3
    // child. No process at all is started (the root is found by walking up to `.git`), nothing is
    // written outside the repo root, a file is replaced by rename, never written through.
    if let Some(l) = crate::setup::repo_models::hook_line() {
        lines.extend(out.lines(&l));
    }
    // (idle compaction) C3 adds Claude Code's idle-compaction threshold to the USER settings file
    // when the key is absent there, for every host, and says so in one line (a second one names an
    // edit it had to keep beside the file). A refusal or an error is silent here (`c3 doctor` says
    // why), except while the settings file is missing and a file of C3's write beside it may hold the
    // settings: one line names that file. Never in a child or a reviewer's
    // worktree - asked again here, after the event's workspace was entered. `env` is handed down, so
    // that nothing but the `c3 hook` command reaches the person's real settings.
    if crate::engines::child_or_reviewer_worktree().is_none() {
        for l in idle_compact::hook_lines(env) {
            lines.extend(out.lines(&l));
        }
    }
    // (branches) one line when a branch or worktree has no recorded state, the default branch is
    // unknown, or the start folder is not on the default branch. Default ON (`C3_BRANCH_CHECK=off`
    // / `"branch_check": false`). Read-only (git's optional locks off) and cheap (ancestry only, no
    // `git cherry`, no `git status`), every error swallowed, nothing inside a C3 child or outside a
    // git repository - and (0.2.5, F02-6) all of its git calls share ONE deadline: past it the line
    // is dropped, its git children are killed (R2, F13-5) and the hook goes on.
    if let Some(l) = branch_line_within(branch_line_deadline()) {
        lines.extend(out.lines(&l));
    }
    // (0.2.5, red CI) one line when the latest completed CI run of the default branch failed, read
    // through `gh`: at most one call per repository and day (the attempt is cached in C3's state
    // directory), silent without `gh` / a GitHub remote / a login, with `C3_CI_CHECK=off` /
    // `"ci_check": false`, and inside a C3 child. (R4, F16-3) Every git and `gh` process of the check
    // runs under ONE deadline (`ci_check::HOOK_DEADLINE`, 3 s) and is killed when it fires.
    if let Some(l) = crate::ci_check::hook_line() {
        lines.extend(out.lines(&l));
    }
    lines
}

fn antigravity_json_line(message: &str) -> String {
    serde_json::json!({
        "injectSteps": [
            {
                "systemMessage": {
                    "systemMessage": message
                }
            }
        ]
    })
    .to_string()
}

/// (grok host) SessionStart is observe-only and reads only a top-level `systemMessage`.
fn grok_json_line(message: &str) -> String {
    serde_json::json!({ "systemMessage": message }).to_string()
}

fn context_json_line(message: &str) -> String {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": message
        }
    })
    .to_string()
}

fn read_stdin_capped<R: std::io::Read>(reader: R, max_bytes: usize) -> Result<String, String> {
    use std::io::Read;
    let mut buf = Vec::new();
    reader
        .take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("reading stdin: {e}"))?;
    if buf.len() > max_bytes {
        return Err("stdin exceeds 1 MiB".to_string());
    }
    String::from_utf8(buf).map_err(|e| format!("stdin is not valid UTF-8: {e}"))
}

fn read_stdin_bounded(max_bytes: usize, timeout: std::time::Duration) -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let res = read_stdin_capped(stdin.lock(), max_bytes);
        let _ = tx.send(res);
    });
    match rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Ok(String::new()),
    }
}

fn read_hook_object() -> Result<serde_json::Map<String, serde_json::Value>, String> {
    use std::io::IsTerminal;
    let raw = if std::io::stdin().is_terminal() {
        String::new()
    } else {
        read_stdin_bounded(MAX_HOOK_STDIN_BYTES, HOOK_STDIN_TIMEOUT)?
    };
    let trimmed = raw.trim();
    let json_src = if trimmed.is_empty() { "{}" } else { trimmed };
    let val: serde_json::Value =
        serde_json::from_str(json_src).map_err(|e| format!("invalid hook JSON: {e}"))?;
    match val {
        serde_json::Value::Object(obj) => Ok(obj),
        _ => Err("hook input must be a JSON object".to_string()),
    }
}

type HookEvent = serde_json::Map<String, serde_json::Value>;

fn hook_field<'a>(event: &'a HookEvent, key: &str) -> Result<Option<&'a str>, String> {
    match event.get(key) {
        Some(serde_json::Value::String(text)) => Ok(Some(text.trim()).filter(|s| !s.is_empty())),
        None | Some(serde_json::Value::Null) => Ok(None),
        _ => Err(format!("hook input '{key}' must be a string")),
    }
}

/// The workspace directory a JSON-reading hook mode enters before resolving the repo root:
/// `cwd` (Antigravity, Kimi, Codex, and Qwen Code send it), else Antigravity's `workspacePaths[0]`.
fn extract_hook_cwd(
    obj: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<String>, String> {
    if let Some(dir) = hook_field(obj, "cwd")? {
        return Ok(Some(dir.to_owned()));
    }
    if let Some(v) = obj.get("workspacePaths") {
        if let Some(arr) = v.as_array() {
            for (idx, item) in arr.iter().enumerate() {
                if let Some(s) = item.as_str() {
                    let s = s.trim();
                    if !s.is_empty() {
                        return Ok(Some(s.to_string()));
                    }
                } else if !item.is_null() {
                    return Err(format!(
                        "hook input 'workspacePaths[{idx}]' must be a string"
                    ));
                }
            }
        } else if !v.is_null() {
            return Err("hook input 'workspacePaths' must be an array".to_string());
        }
    }
    Ok(None)
}

/// The message a JSON-reading host hook prints: the startup lines around `pointer` (the
/// coordinator's rules as that host spells them), computed in the workspace the event names, then
/// the host's waiting rule. `source` is the SessionStart source - only `compact` adds the R30
/// re-hydration line.
fn message_around_pointer(
    collab_dir: &str,
    cwd: Option<&str>,
    pointer: &str,
    source: &str,
    waiting_rule: &str,
    env: Env<'_>,
) -> Result<String, HookStop> {
    enter_event_workspace(cwd)?;
    let mut lines = collect_lines_with_pointer(collab_dir, pointer, source, env);
    lines.push(GO_AHEAD_RULE.to_string());
    lines.push(waiting_rule.to_string());
    Ok(lines.join("\n"))
}

/// (0.2.16, F04-3) Why a host hook that reads an event prints no message: the event's workspace
/// is one a child keeps its hands off ([`crate::engines::child_or_reviewer_worktree`]) - the hook
/// answers as it does inside a child - or the check failed (the reason goes into the one
/// `c3: hook check failed` line).
enum HookStop {
    HandsOff,
    Failed(String),
}

impl From<String> for HookStop {
    fn from(reason: String) -> Self {
        HookStop::Failed(reason)
    }
}

/// (0.2.16, F04-3) Enter the event's workspace, when it names one, and only then decide hands-off:
/// a hook started in the main checkout whose event names a throwaway reviewer worktree (or a
/// folder below one) stays as silent as one started inside it. Nothing is printed or written
/// before this - the hooks check the process's own directory first as well.
fn enter_event_workspace(dir: Option<&str>) -> Result<(), HookStop> {
    if let Some(dir) = dir {
        std::env::set_current_dir(dir)
            .map_err(|e| format!("cannot enter workspace '{dir}': {e}"))?;
    }
    if crate::engines::child_or_reviewer_worktree().is_some() {
        return Err(HookStop::HandsOff);
    }
    Ok(())
}

fn json_hook_message(
    collab_dir: &str,
    explain_command: &str,
    cwd: Option<&str>,
    source: &str,
    waiting_rule: &str,
    skill_name: &str,
    env: Env<'_>,
) -> Result<String, HookStop> {
    message_around_pointer(
        collab_dir,
        cwd,
        &pointer_line_with_skill(explain_command, skill_name),
        source,
        waiting_rule,
        env,
    )
}

fn hook_stdin_object() -> Result<HookEvent, HookStop> {
    let obj = read_hook_object()?;
    let dir = extract_hook_cwd(&obj)?;
    enter_event_workspace(dir.as_deref())?;
    Ok(obj)
}

fn run_json_hook(
    format: fn(&str) -> String,
    collect: impl FnOnce(&HookEvent) -> Result<String, HookStop>,
) -> i32 {
    if crate::engines::child_or_reviewer_worktree().is_some() {
        println!("{{}}");
        return 0;
    }
    let message = match read_hook_object()
        .map_err(HookStop::from)
        .and_then(|event| collect(&event))
    {
        Ok(message) => message,
        Err(HookStop::HandsOff) => {
            println!("{{}}");
            return 0;
        }
        Err(HookStop::Failed(reason)) => {
            format!("c3: hook check failed - {}", one_line(&reason))
        }
    };
    println!("{}", format(&message));
    0
}

/// The SessionStart `source` of a hook input (`startup`/`resume`/`compact` - Qwen Code fires
/// `compact` after `/compress`); `None` when absent, empty or non-string (the lenient parse of
/// the Claude Code wrapper), so the caller can fall back to its own `--source`.
fn extract_hook_source(obj: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    obj.get("source")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// (zcode host) The SessionStart sources Z Code names.
const HOOK_SOURCES: [&str; 4] = ["startup", "resume", "clear", "compact"];

/// (zcode host) The SessionStart `source` of a Z Code event ([`HOOK_SOURCES`]), lower-cased as the
/// hook spells it; `None` when the event names none of them - absent, empty, not a string, or a
/// later build's new name - so the hook falls back to its own `--source`, exactly as when it names
/// no source at all.
fn zcode_hook_source(event: &HookEvent) -> Option<String> {
    let s = extract_hook_source(event)?.to_ascii_lowercase();
    HOOK_SOURCES.contains(&s.as_str()).then_some(s)
}

/// (grok host) The SessionStart sources Grok names. Claude's `startup|resume|clear|compact`
/// never match a Grok matcher, and neither of these adds the R30 re-hydration line.
const GROK_HOOK_SOURCES: [&str; 2] = ["new", "load"];

/// (grok host) `new` or `load`, lower-cased; `None` when the event names neither, so the hook
/// falls back to `--source`.
fn grok_hook_source(event: &HookEvent) -> Option<String> {
    let s = extract_hook_source(event)?.to_ascii_lowercase();
    GROK_HOOK_SOURCES.contains(&s.as_str()).then_some(s)
}

/// (grok host) Workspace for the Grok hook: the shared `cwd` / `workspacePaths[0]` resolution,
/// else Grok's `workspaceRoot`. The shared helper is unchanged for the other hosts.
fn grok_hook_cwd(event: &HookEvent) -> Result<Option<String>, String> {
    if let Some(dir) = extract_hook_cwd(event)? {
        return Ok(Some(dir));
    }
    Ok(hook_field(event, "workspaceRoot")?.map(str::to_string))
}

/// `c3 hook --host grok`. Inside a C3 child it prints `{}` and returns. Otherwise it reads
/// bounded stdin, enters the workspace (a throwaway reviewer worktree there: `{}` as well, 0.2.16
/// F04-3), appends the Grok waiting rule (on failure too) and prints one `systemMessage` line.
/// Always exits 0.
fn run_grok(collab_dir: &str, explain_command: &str, cli_source: &str, env: Env<'_>) -> i32 {
    if crate::engines::child_or_reviewer_worktree().is_some() {
        println!("{{}}");
        return 0;
    }
    let message = (|| -> Result<String, HookStop> {
        let event = read_hook_object()?;
        let cwd = grok_hook_cwd(&event)?;
        let source = grok_hook_source(&event).unwrap_or_else(|| cli_source.to_string());
        message_around_pointer(
            collab_dir,
            cwd.as_deref(),
            &pointer_line_with_skill(explain_command, "c3:coordinate"),
            &source,
            GROK_WAITING_RULE,
            env,
        )
    })();
    let message = match message {
        Ok(text) => text,
        Err(HookStop::HandsOff) => {
            println!("{{}}");
            return 0;
        }
        Err(HookStop::Failed(reason)) => format!(
            "c3: hook check failed - {}\n{GO_AHEAD_RULE}\n{GROK_WAITING_RULE}",
            one_line(&reason)
        ),
    };
    println!("{}", grok_json_line(&message));
    0
}

/// (vibe host) The coordinate skill's name as the Vibe plugin registers it (plugin `c3`,
/// namespace `c3`).
const VIBE_COORDINATE_SKILL: &str = "c3:coordinate";

/// (vibe host) SessionStart is observe-only and reads `hook_specific_output.additional_context`
/// (plus a top-level `system_message`); the line carries only the first.
fn vibe_json_line(message: &str) -> String {
    serde_json::json!({
        "hook_specific_output": { "additional_context": message }
    })
    .to_string()
}

/// (vibe host) The SessionStart sources Vibe names. None is `compact`: compaction (`/compact` or
/// automatic) never re-fires `session_start`, so neither adds the R30 re-hydration line.
const VIBE_HOOK_SOURCES: [&str; 4] = ["startup", "resume", "clear", "fork"];

/// (vibe host) The event's `source`, lower-cased, when it is one Vibe names; `None` otherwise, so
/// the hook falls back to its own `--source`.
fn vibe_hook_source(event: &HookEvent) -> Option<String> {
    let s = extract_hook_source(event)?.to_ascii_lowercase();
    VIBE_HOOK_SOURCES.contains(&s.as_str()).then_some(s)
}

/// `c3 hook --host vibe`. Inside a C3 child it prints `{}` and returns. Otherwise it reads
/// bounded stdin, enters the event's `cwd` (a throwaway reviewer worktree there: `{}` as well,
/// 0.2.16 F04-3), computes the startup lines with the `c3:coordinate`
/// skill (the R30 line only for a `compact` `--source` fallback - Vibe itself never sends one),
/// appends the Vibe waiting rule (on failure too) and prints one `additional_context` JSON line.
/// Always exits 0.
fn run_vibe(collab_dir: &str, explain_command: &str, cli_source: &str, env: Env<'_>) -> i32 {
    if crate::engines::child_or_reviewer_worktree().is_some() {
        println!("{{}}");
        return 0;
    }
    let message = (|| -> Result<String, HookStop> {
        let event = read_hook_object()?;
        let source = vibe_hook_source(&event).unwrap_or_else(|| cli_source.to_string());
        message_around_pointer(
            collab_dir,
            extract_hook_cwd(&event)?.as_deref(),
            &pointer_line_with_skill(explain_command, VIBE_COORDINATE_SKILL),
            &source,
            VIBE_WAITING_RULE,
            env,
        )
    })();
    let message = match message {
        Ok(text) => text,
        Err(HookStop::HandsOff) => {
            println!("{{}}");
            return 0;
        }
        Err(HookStop::Failed(reason)) => format!(
            "c3: hook check failed - {}\n{GO_AHEAD_RULE}\n{VIBE_WAITING_RULE}",
            one_line(&reason)
        ),
    };
    println!("{}", vibe_json_line(&message));
    0
}

/// `c3 hook --host qwen-code`: Qwen Code's SessionStart hook stdout is injected as context
/// (a plain-text context event, as Claude Code's), so this prints the plain hook lines plus the
/// Qwen waiting rule. Reads the hook input JSON (bounded, non-blocking), enters its `cwd`, and
/// honours its `source` (the R30 re-hydration line after `/compress`), falling back to the CLI
/// `--source` when the input carries none. Inside a C3 child - or when the event's `cwd` is a
/// throwaway reviewer worktree (0.2.16, F04-3) - it prints nothing; every failure prints one
/// `c3: hook check failed` line and the waiting rule, and it always exits 0.
fn run_qwen(collab_dir: &str, explain_command: &str, cli_source: &str, env: Env<'_>) -> i32 {
    if crate::engines::child_or_reviewer_worktree().is_some() {
        return 0;
    }
    let res = (|| -> Result<Vec<String>, HookStop> {
        let obj = hook_stdin_object()?;
        let source = extract_hook_source(&obj).unwrap_or_else(|| cli_source.to_string());
        let mut lines = collect_lines(
            collab_dir,
            explain_command,
            &source,
            QWEN_COORDINATE_SKILL,
            env,
        );
        lines.push(GO_AHEAD_RULE.to_string());
        lines.push(QWEN_WAITING_RULE.to_string());
        Ok(lines)
    })();
    match res {
        Ok(lines) => {
            for l in lines {
                println!("{l}");
            }
        }
        Err(HookStop::HandsOff) => {}
        Err(HookStop::Failed(reason)) => {
            println!("c3: hook check failed - {}", one_line(&reason));
            println!("{GO_AHEAD_RULE}");
            println!("{QWEN_WAITING_RULE}");
        }
    }
    0
}

/// (mcode host) The coordinate skill's name as the MiniMax Code plugin registers it (plugin `c3`).
const MCODE_COORDINATE_SKILL: &str = "c3:coordinate";

/// `c3 hook --host mcode`: a MiniMax Code `SessionStart` hook adds plain text written to stdout
/// with exit code 0 as context for the Agent, so this prints the plain hook lines plus the
/// MiniMax Code waiting rule. Reads the hook input JSON (bounded, non-blocking: `hook_event_name`,
/// `session_id`, `cwd`, `source`), enters its `cwd`, and honours its `source` (only `compact` adds
/// the R30 re-hydration line), falling back to the CLI `--source` when the input carries none.
/// Inside a C3 child - or when the event's `cwd` is a throwaway reviewer worktree (0.2.16, F04-3) -
/// it prints nothing; every failure prints one `c3: hook check failed` line and the waiting rule,
/// and it always exits 0.
fn run_mcode(collab_dir: &str, explain_command: &str, cli_source: &str, env: Env<'_>) -> i32 {
    if crate::engines::child_or_reviewer_worktree().is_some() {
        return 0;
    }
    let res = (|| -> Result<Vec<String>, HookStop> {
        let obj = hook_stdin_object()?;
        let source = extract_hook_source(&obj).unwrap_or_else(|| cli_source.to_string());
        let mut lines = collect_lines(
            collab_dir,
            explain_command,
            &source,
            MCODE_COORDINATE_SKILL,
            env,
        );
        lines.push(GO_AHEAD_RULE.to_string());
        lines.push(MCODE_WAITING_RULE.to_string());
        Ok(lines)
    })();
    match res {
        Ok(lines) => {
            for l in lines {
                println!("{l}");
            }
        }
        Err(HookStop::HandsOff) => {}
        Err(HookStop::Failed(reason)) => {
            println!("c3: hook check failed - {}", one_line(&reason));
            println!("{GO_AHEAD_RULE}");
            println!("{MCODE_WAITING_RULE}");
        }
    }
    0
}

/// (0.2.5) The longest line `c3 hook` prints, in characters (Unicode scalar values). The cap is
/// the hook's own - the SessionStart scripts (`plugin/hooks/c3-hook.ps1` and `c3-hook.sh`) forward
/// the lines as they are, so both print the same text whatever the line holds.
pub const MAX_LINE_CHARS: usize = 400;

/// One line of the hook as a whole: carriage returns removed (`c3-hook.sh` drops every one, the
/// `.ps1` would keep an inner one) and trailing white space trimmed.
fn whole_line(text: &str) -> String {
    let clean: String = text.chars().filter(|c| *c != '\r').collect();
    clean.trim_end().to_string()
}

/// The printed form of one line of the hook ([`whole_line`]): a line longer than
/// [`MAX_LINE_CHARS`] characters is cut at a character boundary and ends in `... #` and the first 8
/// hex digits of the SHA-256 of the whole line - never longer than [`MAX_LINE_CHARS`]. (F46-8) Two
/// lines that differ only past the cut stay two different lines, so the scripts' de-duplication
/// (on the printed text) keeps both; the same line always prints the same.
pub fn capped_line(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let clean = whole_line(text);
    if clean.chars().count() <= MAX_LINE_CHARS {
        return clean;
    }
    let digest = Sha256::digest(clean.as_bytes());
    let tag: String = digest[..4].iter().map(|b| format!("{b:02x}")).collect();
    let suffix = format!("... #{tag}");
    let mut cut: String = clean
        .chars()
        .take(MAX_LINE_CHARS - suffix.chars().count())
        .collect();
    cut.push_str(&suffix);
    cut
}

/// The lines `c3 hook` printed in this run, each as a whole ([`whole_line`]).
#[derive(Default)]
pub(crate) struct Printed {
    seen: std::collections::HashSet<String>,
}

impl Printed {
    /// Collect one hook message's lines (F46-8): each line (an inner line break starts a line of
    /// its own) whose WHOLE text was not seen before — compared before the cap, so lines that
    /// differ past the cut are both kept — formatted through [`capped_line`].
    pub(crate) fn lines(&mut self, text: &str) -> Vec<String> {
        text.split('\n')
            .map(whole_line)
            .filter(|w| self.seen.insert(w.clone()))
            .map(|w| capped_line(&w))
            .collect()
    }
}

/// (0.2.5, F02-6) The one deadline of the branch line's git calls.
pub const BRANCH_LINE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(2);

/// The branch line's deadline: [`BRANCH_LINE_DEADLINE`], or - in test mode only (`c3_core::
/// test_hooks`) - `CODEX_CONSULT_TEST_BRANCH_DEADLINE_MS` milliseconds: the tests that are not about
/// the deadline give it a long one, so a loaded machine does not drop the line they look for.
fn branch_line_deadline() -> std::time::Duration {
    c3_core::test_hooks::hook("CODEX_CONSULT_TEST_BRANCH_DEADLINE_MS")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(std::time::Duration::from_millis)
        .unwrap_or(BRANCH_LINE_DEADLINE)
}

/// The branch line, or `None` when it is not ready within `deadline` (a slow or stalled git, a slow
/// file system): the scan runs on a thread of its own ([`crate::bounded::within`]), and one that
/// misses the deadline is left behind - its result is never printed, and the process ends without
/// waiting for it. (0.2.5 R2, F13-5) Its git children are stopped first: killed, and no further one
/// started, before the hook goes on, so none outlives `c3 hook`.
fn branch_line_within(deadline: std::time::Duration) -> Option<String> {
    crate::bounded::within(deadline, crate::setup::branches::hook_line)
}

/// (R30) The re-hydration line for the `compact` SessionStart source: the coordinator identity the
/// bridge records, resolved from the environment against the roster exactly as a real run resolves
/// it (no network, nothing written). `None` when no coordinator identity is on record
/// (CODEX_CONSULT_COORDINATOR unset or host-only) or the value does not parse - nothing to restore.
fn compaction_line() -> Option<String> {
    let roster = crate::providers::read_reviewer_roster().ok();
    let entries = roster.as_ref().filter(|r| r.exists).map(|r| &r.entries[..]);
    let coord = crate::consult::orchestrate::resolve_coordinator(entries).ok()?;
    if coord.source != "explicit" {
        return None;
    }
    coord.provider.as_ref()?;
    let id = c3_core::host::format_coordinator_id(&coord);
    Some(format!(
        "codex-consult: after compaction - coordinator {id} recorded (CODEX_CONSULT_COORDINATOR); re-read the c3:coordinate skill, then `c3 consult --status` the detached runs above before the next wave"
    ))
}

/// (wave 27, R13 D5 / 27c D13 / 28 R17) The pointer to the coordinator's rules: the skill, else a
/// command that prints it, then the telemetry switch (`CODEX_CONSULT_TELEMETRY`, the environment
/// only).
pub fn pointer_line(explain_command: &str) -> String {
    pointer_line_with_skill(explain_command, DEFAULT_COORDINATE_SKILL)
}

/// [`pointer_line`] naming the coordinate skill as the host registers it: the Claude Code
/// plugin's `codex-consult:coordinate` (the default), or `c3:coordinate`. The line's own
/// prefix stays `codex-consult:` - the bridge's line namespace.
fn pointer_line_with_skill(explain_command: &str, skill: &str) -> String {
    pointer_line_with(explain_command, skill, default_explain_command)
}

/// (zcode host) The same pointer for the Z Code hook: the `coordinate` skill as Z Code names it
/// inside the `c3` plugin, and the default command as Z Code's shells read it.
fn zcode_pointer_line(explain_command: &str) -> String {
    pointer_line_with(
        explain_command,
        ZCODE_COORDINATE_SKILL,
        zcode_default_explain_command,
    )
}

/// `codex-consult: coordinator rules - skill <skill> (or <command>); telemetry: <switch>` with
/// the command the hook config passed, else this binary's own in the spelling of the host
/// (`default_command`).
fn pointer_line_with(
    explain_command: &str,
    skill: &str,
    default_command: fn(&str, bool) -> String,
) -> String {
    let cmd = if explain_command.trim().is_empty() {
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "c3".to_string());
        default_command(&exe, cfg!(windows))
    } else {
        explain_command.trim().to_string()
    };
    let switch = crate::telemetry::switch(None);
    format!(
        "codex-consult: coordinator rules - skill {skill} (or {cmd}); telemetry: {}{}",
        switch.text(),
        if switch.on { SUGGEST_HINT } else { "" }
    )
}

/// The way in for what a session has to say about C3 itself, in the one line every session sees and
/// sees again after each compaction. Left out while the telemetry is off.
pub const SUGGEST_HINT: &str =
    "; a fault of C3, an idea, a complaint: c3 suggest \"<text>\" (ask the user first)";

/// (zcode host) The default pointer command of the Z Code hook - this binary's `consult --explain
/// coordinate` as both shells Z Code runs a command in read it: a POSIX shell (Git Bash on Windows)
/// and cmd.exe take the double-quoted path, where the PowerShell call operator of
/// [`default_explain_command`] is a syntax error. Elsewhere the POSIX form. A path holding `$`, a
/// backtick, `"` or `%` is printed as it is - no spelling is right for both shells - and a UNC
/// path (`\\server\share\c3.exe`) was never tried in either.
pub fn zcode_default_explain_command(exe: &str, windows: bool) -> String {
    if windows {
        format!("\"{exe}\" consult --explain coordinate")
    } else {
        default_explain_command(exe, false)
    }
}

/// (wave 2e, F11-4) The default pointer command - this binary's `consult --explain coordinate` -
/// runnable as written in the host's shell, as the plugin's `powershell -NoProfile -ExecutionPolicy
/// Bypass -File "<script>" -Explain coordinate` is: on Windows a PowerShell invocation (the call
/// operator `&` before the double-quoted path - a quoted path followed by arguments is a parse
/// error there - with `` ` ``, `$` and the double quotes PowerShell knows escaped by a backtick); on
/// Unix a POSIX shell's single-quoted path (`'` written `'\''`).
pub fn default_explain_command(exe: &str, windows: bool) -> String {
    if windows {
        let mut quoted = String::with_capacity(exe.len());
        for c in exe.chars() {
            if matches!(c, '`' | '$' | '"' | '\u{201C}' | '\u{201D}' | '\u{201E}') {
                quoted.push('`');
            }
            quoted.push(c);
        }
        format!("& \"{quoted}\" consult --explain coordinate")
    } else {
        format!(
            "'{}' consult --explain coordinate",
            exe.replace('\'', "'\\''")
        )
    }
}

/// The line, without printing it (so the behaviour is unit-testable).
pub fn line(collab_dir: &str) -> String {
    let (availability, unspent) = availability_line(collab_dir);
    with_unspent(
        format!("{availability}{}", detached_phrase(collab_dir)),
        &unspent,
    )
}

/// `line` with the unspent plans ([`crate::providers::unspent_line`]) at its end, as many - the
/// most left first - as fit into [`MAX_LINE_CHARS`]: they never push out what the line says already.
fn with_unspent(line: String, unspent: &[String]) -> String {
    let base = whole_line(&line);
    (1..=unspent.len())
        .rev()
        .filter_map(|n| crate::providers::unspent_line(&unspent[..n]))
        .map(|u| format!("{base}; {u}"))
        .find(|l| l.chars().count() <= MAX_LINE_CHARS)
        .unwrap_or(line)
}

/// The availability half of the hook line (the provider check), and the unspent plans.
fn availability_line(collab_dir: &str) -> (String, Vec<String>) {
    // `Get-Command codex`: the plugin refuses to run the provider check at all when the
    // launcher is not on PATH. `resolve_codex_launcher("")` returns an empty string in
    // exactly that case (an explicit override would be an error, but the hook passes
    // none).
    match resolve_codex_launcher("") {
        Ok(l) if l.is_empty() => return (CODEX_MISSING.to_string(), Vec::new()),
        Ok(_) => {}
        Err(e) => return (reviewer_check_failed(&e), Vec::new()),
    }
    let opts = Options {
        collab_dir: collab_dir.to_string(),
        no_network: true,
        short: true,
        ..Default::default()
    };
    match short_line_and_unspent(&opts) {
        Ok((text, unspent)) => {
            // The plugin's own guard on the extracted `line`: it must be the availability
            // line and it must be a single line.
            if text.starts_with("codex-consult: ") && !text.contains(['\r', '\n']) {
                (text, unspent)
            } else {
                (reviewer_check_failed(&text), Vec::new())
            }
        }
        Err(e) => (reviewer_check_failed(&e), Vec::new()),
    }
}

/// The SessionStart phrase over every detached run of the collab root (`Get-DetachedPhrase`).
fn detached_phrase(collab_dir: &str) -> String {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let repo_root = crate::providers::resolve_repo_root(&cwd);
    let collab_root = crate::providers::resolve_collab_root(&repo_root, collab_dir);
    crate::consult::detach::detached_phrase(&collab_root, chrono::Utc::now(), 24)
}

/// The plugin's catch-branch wording: collapse whitespace, truncate to 120 characters
/// (117 + an ellipsis), prefix `codex-consult: reviewer check failed - `.
fn reviewer_check_failed(reason: &str) -> String {
    let mut msg = one_line(reason);
    if msg.chars().count() > 120 {
        let truncated: String = msg.chars().take(117).collect();
        msg = format!("{truncated}...");
    }
    format!("codex-consult: reviewer check failed - {msg}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_line_names_the_command_and_the_switch() {
        let l = pointer_line("powershell -NoProfile -ExecutionPolicy Bypass -File \"C:\\s\\codex-consult.ps1\" -Explain coordinate");
        assert!(l.starts_with("codex-consult: coordinator rules - skill codex-consult:coordinate (or powershell -NoProfile -ExecutionPolicy Bypass -File \"C:\\s\\codex-consult.ps1\" -Explain coordinate); telemetry: "), "{l}");
        let on = format!("; telemetry: on{SUGGEST_HINT}");
        assert!(l.ends_with(&on) || l.ends_with("; telemetry: off"), "{l}");
        let d = pointer_line("");
        assert!(
            d.contains("consult --explain coordinate); telemetry: "),
            "{d}"
        );
        if cfg!(windows) {
            assert!(d.contains("(or & \""), "{d}");
        }
    }

    #[test]
    fn the_unspent_plans_join_the_line_only_while_there_is_room() {
        let all = "codex-consult: all 3 reviewers available".to_string();
        assert_eq!(with_unspent(all.clone(), &[]), all);
        let plans = vec![
            "a :: wk 0 % used, resets Mon 19:00".to_string(),
            "b :: wk 9 % used, resets Mon 20:00".to_string(),
        ];
        assert_eq!(
            with_unspent(all.clone(), &plans),
            format!("{all}; unspent: {}; {}", plans[0], plans[1])
        );
        // room for one only: the first, which has the most left
        let one = format!("{all}; unspent: {}", plans[0]).chars().count();
        let pad = "x".repeat(MAX_LINE_CHARS - one);
        let full = with_unspent(format!("{all}{pad}"), &plans);
        assert_eq!(full.chars().count(), MAX_LINE_CHARS);
        assert!(
            full.ends_with(&format!("; unspent: {}", plans[0])),
            "{full}"
        );
        // room for none: the line as it was
        let long = format!("{all}{pad}x");
        assert_eq!(with_unspent(long.clone(), &plans), long);
    }

    // (wave 2e, F11-4) the default command: PowerShell's call operator and an escaped
    // double-quoted path on Windows, a single-quoted path on Unix.
    #[test]
    fn the_default_explain_command_is_runnable_in_the_host_shell() {
        assert_eq!(
            default_explain_command(r"C:\Program Files\c3\c3.exe", true),
            r#"& "C:\Program Files\c3\c3.exe" consult --explain coordinate"#
        );
        assert_eq!(
            default_explain_command(r"C:\a $b`c\c3.exe", true),
            r#"& "C:\a `$b``c\c3.exe" consult --explain coordinate"#
        );
        assert_eq!(
            default_explain_command("/opt/my c3/c3", false),
            "'/opt/my c3/c3' consult --explain coordinate"
        );
        assert_eq!(
            default_explain_command("/opt/it's/c3", false),
            r"'/opt/it'\''s/c3' consult --explain coordinate"
        );
    }

    fn quick_line() -> Option<String> {
        Some("c3: quick".to_string())
    }

    fn stalled_line() -> Option<String> {
        std::thread::sleep(std::time::Duration::from_secs(30));
        Some("c3: too late".to_string())
    }

    // (0.2.5, F02-6) The branch line's work shares one deadline: a ready line is printed, a stalled
    // one is dropped when the deadline passes (the hook does not wait for it).
    #[test]
    fn a_hook_line_past_its_deadline_is_dropped() {
        let d = std::time::Duration::from_millis(300);
        assert_eq!(
            crate::bounded::within(std::time::Duration::from_secs(10), quick_line).as_deref(),
            Some("c3: quick")
        );
        let start = std::time::Instant::now();
        assert_eq!(crate::bounded::within(d, stalled_line), None);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
        assert_eq!(BRANCH_LINE_DEADLINE, std::time::Duration::from_secs(2));
        assert_eq!(
            crate::ci_check::HOOK_DEADLINE,
            std::time::Duration::from_secs(3)
        );
    }

    /// A line whose work is a stalled git-like child, started through the branch scan's runner.
    fn stalled_child_line() -> Option<String> {
        let cmd = if cfg!(windows) {
            let mut c = std::process::Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        } else {
            let mut c = std::process::Command::new("sleep");
            c.arg("30");
            c
        };
        let _ = crate::setup::branches::run_registered(cmd);
        Some("c3: too late".to_string())
    }

    // (0.2.5 R2, F13-5) When the branch line's deadline fires, the scan's child is killed before
    // the hook goes on: nothing it started is still running, and the line is dropped.
    #[test]
    fn the_branch_deadline_stops_the_scans_children() {
        let children = std::sync::Arc::new(crate::setup::branches::ScanChildren::default());
        let start = std::time::Instant::now();
        let line = crate::bounded::within_stopping(
            std::time::Duration::from_millis(1500),
            stalled_child_line,
            std::sync::Arc::clone(&children),
        );
        assert_eq!(line, None);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            start.elapsed()
        );
        let started = children.started_pids();
        assert_eq!(started.len(), 1, "the child never started: {started:?}");
        for pid in started {
            assert!(
                crate::liveness::proc::process_start_iso(pid).is_none(),
                "the scan's child {pid} outlived the deadline"
            );
        }
        assert!(children.running_pids().is_empty());
    }

    #[test]
    fn codex_missing_message() {
        assert!(CODEX_MISSING.starts_with("codex-consult: codex CLI not found on PATH"));
    }

    // (0.2.5) `c3 hook` caps its own lines - at most 400 characters (not bytes, not UTF-16 units),
    // cut at a character boundary with `...` appended - so the scripts can forward them as they are.
    #[test]
    fn hook_lines_are_capped_at_400_characters_on_a_character_boundary() {
        let short = "c3: fine";
        assert_eq!(capped_line(short), short);
        let ascii = format!("c3: {}", "x".repeat(600));
        let cut = capped_line(&ascii);
        assert_eq!(cut.chars().count(), MAX_LINE_CHARS);
        let (head, tag) = cut.split_once("... #").unwrap();
        assert_eq!(head, format!("c3: {}", "x".repeat(383)));
        assert!(
            tag.len() == 8 && tag.bytes().all(|b| b.is_ascii_hexdigit()),
            "{tag}"
        );
        // non-ASCII: two-byte letters and four-byte emoji (two UTF-16 units each) count once
        let wide = format!("c3: {}{}", "ü".repeat(300), "\u{1F600}".repeat(200));
        let cut = capped_line(&wide);
        assert_eq!(cut.chars().count(), MAX_LINE_CHARS);
        assert!(
            cut.starts_with(&format!(
                "c3: {}{}... #",
                "ü".repeat(300),
                "\u{1F600}".repeat(83)
            )),
            "{cut}"
        );
        // exactly 400 characters: unchanged, even when that is 1600 bytes
        let full = "\u{1F600}".repeat(MAX_LINE_CHARS);
        assert_eq!(capped_line(&full), full);
        // carriage returns go, trailing white space is trimmed
        assert_eq!(capped_line("c3: a\rb  \r"), "c3: ab");
    }

    // (F46-8) De-duplication compares whole lines BEFORE the cap: two lines that share their first
    // 397 characters and differ after are both printed - and print as two different lines, so the
    // scripts (which de-duplicate the printed text) forward both; a repeated whole line is printed
    // once.
    #[test]
    fn lines_that_differ_past_the_cut_are_both_printed() {
        let common = format!("c3: {}", "x".repeat(393));
        let a = format!("{common}-first tail");
        let b = format!("{common}-second tail");
        let mut out = Printed::default();
        let printed = out.lines(&format!("{a}\n{b}\n{a}"));
        assert_eq!(printed.len(), 2, "{printed:?}");
        assert_ne!(printed[0], printed[1]);
        assert!(printed
            .iter()
            .all(|l| l.chars().count() == MAX_LINE_CHARS && l.starts_with(&common[..380])));
        // a later message repeating a whole line prints nothing; a short new one prints
        assert!(out.lines(&b).is_empty());
        assert_eq!(out.lines("c3: fine \r"), vec!["c3: fine".to_string()]);
        assert!(out.lines("c3: fine").is_empty());
        // the same whole line always prints the same
        assert_eq!(capped_line(&a), capped_line(&a));
    }

    // (0.2.5) The branch line's deadline has a test-mode override; without the mode it is ignored.
    #[test]
    fn the_branch_deadline_is_two_seconds_unless_a_test_overrides_it() {
        if !c3_core::test_hooks::mode_on()
            && std::env::var("CODEX_CONSULT_TEST_BRANCH_DEADLINE_MS").is_err()
        {
            assert_eq!(branch_line_deadline(), BRANCH_LINE_DEADLINE);
        }
        assert_eq!(BRANCH_LINE_DEADLINE, std::time::Duration::from_secs(2));
    }

    #[test]
    fn reviewer_check_failed_collapses_and_truncates() {
        let msg = reviewer_check_failed("a  b\n c");
        assert_eq!(msg, "codex-consult: reviewer check failed - a b c");
        let long = "x".repeat(200);
        let out = reviewer_check_failed(&long);
        let body = out
            .strip_prefix("codex-consult: reviewer check failed - ")
            .unwrap();
        assert_eq!(body.chars().count(), 120);
        assert!(body.ends_with("..."));
    }

    #[test]
    fn waiting_notice_varies_by_host() {
        assert_eq!(waiting_notice("codex"), CODEX_WAITING_NOTICE);
        for h in ["claude-code", "unknown"] {
            assert_eq!(waiting_notice(h), WAITING_NOTICE, "{h}");
        }
        assert_eq!(waiting_notice("antigravity"), ANTIGRAVITY_WAITING_NOTICE);
        assert!(waiting_notice("antigravity").contains("NotificationTimeoutSeconds"));
        assert!(!waiting_notice("antigravity").contains("ScheduleWakeup"));
        assert_eq!(waiting_notice("muse"), MUSE_WAITING_NOTICE);
        assert!(waiting_notice("muse").contains("without --detach as a background shell command"));
        assert!(waiting_notice("muse").contains("is not delivered automatically"));
        assert!(!waiting_notice("muse").contains("ScheduleWakeup"));
        assert!(!waiting_notice("muse").contains("/compact"));
        // The breakaway-denied note is printed only on denial, with its key phrase pinned.
        assert_eq!(breakaway_denied_note(false), None);
        let note = breakaway_denied_note(true).unwrap();
        assert!(note.contains("Job object forbids breakaway"), "{note}");
        assert!(note.contains("ends when the Job closes"), "{note}");
        assert_eq!(waiting_notice("kimi-code"), KIMI_WAITING_NOTICE);
        for text in [KIMI_WAITING_RULE, KIMI_WAITING_NOTICE] {
            assert!(!text.contains("ScheduleWakeup"), "{text}");
            assert!(!text.contains("NotificationTimeoutSeconds"), "{text}");
        }
        assert_eq!(waiting_notice("qwen-code"), QWEN_WAITING_NOTICE);
        assert!(waiting_notice("qwen-code").contains("task-notification"));
        assert!(waiting_notice("qwen-code").contains("loop_wakeup"));
        assert!(!waiting_notice("qwen-code").contains("ScheduleWakeup"));
        // The survival evidence is platform-specific (F04-1): the Windows Job breakaway was
        // verified live; the Unix spawn runs in its own process group.
        if cfg!(windows) {
            assert!(waiting_notice("qwen-code").contains("Windows Job breakaway succeeds"));
        } else {
            assert!(waiting_notice("qwen-code").contains("its own process group"));
            assert!(!waiting_notice("qwen-code").contains("Windows"));
        }
        // The Qwen hook prints plain lines: the waiting rule must fit the hook's own line cap.
        assert!(QWEN_WAITING_RULE.chars().count() <= MAX_LINE_CHARS);
        assert!(QWEN_WAITING_RULE.starts_with("c3: "));
        // (zcode host) its own notice: no cache-warming timer, no Antigravity command
        assert_eq!(waiting_notice("zcode"), ZCODE_WAITING_NOTICE);
        assert!(waiting_notice("zcode").contains("--wait as a background command"));
        assert!(!waiting_notice("zcode").contains("ScheduleWakeup"));
        assert!(!waiting_notice("zcode").contains("run_command"));
        // (grok host) prefer a background shell command. /compact is named only as the
        // operator's command that does not rehydrate; the detach path omits the R30 hint.
        assert_eq!(waiting_notice("grok"), GROK_WAITING_NOTICE);
        assert!(waiting_notice("grok").contains("block_until_ms 0"));
        assert!(waiting_notice("grok").contains("without --detach"));
        assert!(waiting_notice("grok").contains("SessionStart does not rehydrate"));
        assert!(!waiting_notice("grok").contains("ScheduleWakeup"));
        assert!(!waiting_notice("grok").contains("compact now"));
        if cfg!(windows) {
            assert!(waiting_notice("grok").contains("breakaway is denied"));
            assert!(waiting_notice("grok").contains("kill-on-close"));
        } else {
            assert!(waiting_notice("grok").contains("its own process group"));
            assert!(!waiting_notice("grok").contains("Windows"));
        }
        assert!(GROK_WAITING_RULE.starts_with("c3: "));
        assert!(!GROK_WAITING_RULE.contains("ScheduleWakeup"));
        // (vibe host) prefer a background shell command; the detach path names the measured
        // Job behaviour and omits the R30 hint (session_start never re-fires after /compact).
        assert_eq!(waiting_notice("vibe"), VIBE_WAITING_NOTICE);
        assert!(waiting_notice("vibe").contains("background = true"));
        assert!(waiting_notice("vibe").contains("without --detach"));
        assert!(waiting_notice("vibe").contains("session_start"));
        assert!(!waiting_notice("vibe").contains("ScheduleWakeup"));
        assert!(!waiting_notice("vibe").contains("compact now"));
        if cfg!(windows) {
            assert!(waiting_notice("vibe").contains("breakaway is denied"));
            assert!(waiting_notice("vibe").contains("kill-on-close"));
        } else {
            assert!(waiting_notice("vibe").contains("its own process group"));
            assert!(!waiting_notice("vibe").contains("Windows"));
        }
        assert!(VIBE_WAITING_RULE.starts_with("c3: WAITING RULE (Vibe host)."));
        assert!(VIBE_WAITING_RULE.contains("background = true"));
        assert!(!VIBE_WAITING_RULE.contains("ScheduleWakeup"));
        assert!(VIBE_WAITING_RULE.chars().count() <= MAX_LINE_CHARS);
        // (F03-1) the rule is platform-split like the notice: only the Windows build claims the
        // child ends with the app's Job; the Unix build names its own process group.
        if cfg!(windows) {
            assert!(VIBE_WAITING_RULE.contains("ends with the Vibe app"));
        } else {
            assert!(VIBE_WAITING_RULE.contains("its own process group"));
            assert!(!VIBE_WAITING_RULE.contains("Vibe app"));
        }
        // (mcode host) prefer a background shell task; the detach path names the measured
        // survival and omits the R30 hint (compaction is not documented to re-fire SessionStart).
        assert_eq!(waiting_notice("mcode"), MCODE_WAITING_NOTICE);
        assert!(waiting_notice("mcode").contains("background shell task"));
        assert!(waiting_notice("mcode").contains("without --detach"));
        assert!(waiting_notice("mcode").contains("--status"));
        assert!(!waiting_notice("mcode").contains("ScheduleWakeup"));
        assert!(!waiting_notice("mcode").contains("compact now"));
        if cfg!(windows) {
            assert!(waiting_notice("mcode").contains("breakaway succeeds"));
            assert!(!waiting_notice("mcode").contains("its own process group"));
        } else {
            assert!(waiting_notice("mcode").contains("its own process group"));
            assert!(!waiting_notice("mcode").contains("Windows"));
        }
        assert!(MCODE_WAITING_RULE.starts_with("c3: WAITING RULE (MiniMax Code host)."));
        assert!(MCODE_WAITING_RULE.contains("background shell task"));
        assert!(MCODE_WAITING_RULE.contains("--status"));
        assert!(!MCODE_WAITING_RULE.contains("ScheduleWakeup"));
        assert!(MCODE_WAITING_RULE.chars().count() <= MAX_LINE_CHARS);
    }

    // (0.2.16, W1-6) The notice printed where a detached run begins states the breakaway the spawn
    // MEASURED: a Qwen or MiniMax notice never says "breakaway succeeds" when it was denied, a Grok
    // or Vibe notice never says "breakaway is denied" when it succeeded; the denied note names both
    // ways the Job may close. Off Windows nothing is measured and the notice is the host's own.
    #[test]
    fn the_detach_notice_states_the_measured_breakaway() {
        let note = breakaway_denied_note(true).unwrap();
        assert!(note.contains("job breakaway = denied"), "{note}");
        assert!(
            note.contains("when this command returns if the Job belongs to the command"),
            "{note}"
        );
        for host in [
            "qwen-code",
            "mcode",
            "grok",
            "vibe",
            "claude-code",
            "codex",
            "muse",
            "kimi-code",
            "zcode",
            "antigravity",
        ] {
            let yes = measured_waiting_notice(host, false);
            let denied = measured_waiting_notice(host, true);
            if cfg!(windows) && matches!(host, "qwen-code" | "mcode" | "grok" | "vibe") {
                assert!(yes.contains("job breakaway = yes"), "{host}: {yes}");
                assert!(
                    denied.contains("job breakaway = denied"),
                    "{host}: {denied}"
                );
                for text in [&yes, &denied] {
                    assert!(!text.contains("breakaway succeeds"), "{host}: {text}");
                    assert!(!text.contains("breakaway is denied"), "{host}: {text}");
                }
                assert!(
                    denied.contains("ends when that Job closes"),
                    "{host}: {denied}"
                );
                assert!(!yes.contains("ends when that Job closes"), "{host}: {yes}");
                // the host's guidance around the claim is kept
                assert!(yes.starts_with("waiting rule ("), "{host}: {yes}");
                assert!(
                    denied.to_ascii_lowercase().contains("do not poll"),
                    "{host}: {denied}"
                );
            } else {
                assert_eq!(yes, waiting_notice(host), "{host}");
                assert_eq!(denied, waiting_notice(host), "{host}");
            }
        }
        // every claim the table replaces is in its notice exactly once (a reworded notice fails here)
        #[cfg(windows)]
        for (host, claim, _, _) in BREAKAWAY_CLAIMS {
            assert_eq!(waiting_notice(host).matches(claim).count(), 1, "{host}");
        }
    }

    // (vibe host) The hook input Vibe sends (`cwd`, `source`, `session_id`, ...) read with the
    // shared helpers; the sources Vibe names whitelisted; the output ONE JSON object carrying
    // only `hook_specific_output.additional_context`.
    #[test]
    fn vibe_hook_input_and_output_shape() {
        let parse = |s: &str| {
            serde_json::from_str::<serde_json::Value>(s)
                .unwrap()
                .as_object()
                .unwrap()
                .clone()
        };
        let live = r#"{"hook_event_name":"session_start","session_id":"s-1","parent_session_id":null,
            "transcript_path":"C:\\t\\session.jsonl","cwd":"C:\\w","source":"startup",
            "agent_name":"default","model":"mistral-medium-3.5"}"#;
        let obj = parse(live);
        assert_eq!(extract_hook_cwd(&obj).unwrap().as_deref(), Some("C:\\w"));
        assert_eq!(vibe_hook_source(&obj).as_deref(), Some("startup"));
        for (given, want) in [
            ("resume", Some("resume")),
            ("clear", Some("clear")),
            ("fork", Some("fork")),
            ("Startup", Some("startup")),
            (" compact ", None), // not a Vibe source: no R30 line from the event
            ("compact", None),
            ("", None),
        ] {
            let o = parse(&format!(r#"{{"source":"{given}"}}"#));
            assert_eq!(vibe_hook_source(&o).as_deref(), want, "{given:?}");
        }
        assert_eq!(vibe_hook_source(&parse(r#"{"source":7}"#)), None);
        assert_eq!(vibe_hook_source(&parse("{}")), None);

        // the output: ONE JSON object with exactly the key Vibe's session_start reads
        let line = vibe_json_line("line1\nline2");
        assert!(!line.contains('\n'), "one line: {line}");
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "hook_specific_output": { "additional_context": "line1\nline2" }
            })
        );
        // the pointer names the skill as the Vibe plugin registers it
        let p = pointer_line_with_skill("c3 consult --explain coordinate", VIBE_COORDINATE_SKILL);
        assert!(
            p.contains("skill c3:coordinate (or c3 consult --explain coordinate); telemetry: "),
            "{p}"
        );
        assert!(p.starts_with("codex-consult: coordinator rules - "), "{p}");
    }

    #[test]
    fn qwen_hook_source_parsing() {
        let v: serde_json::Value = serde_json::json!({
            "cwd": "/tmp/proj",
            "hook_event_name": "SessionStart",
            "source": "compact"
        });
        let obj = v.as_object().unwrap();
        assert_eq!(extract_hook_source(obj).as_deref(), Some("compact"));
        assert_eq!(extract_hook_cwd(obj).unwrap().as_deref(), Some("/tmp/proj"));
        for src in ["startup", "resume"] {
            let v: serde_json::Value = serde_json::json!({ "source": src });
            assert_eq!(
                extract_hook_source(v.as_object().unwrap()).as_deref(),
                Some(src)
            );
        }
        // Absent, empty, blank or non-string source: None, so the caller falls back to its own
        // --source (the CLI default is "startup").
        for bad in [
            serde_json::json!({}),
            serde_json::json!({ "source": "" }),
            serde_json::json!({ "source": "  " }),
            serde_json::json!({ "source": 3 }),
            serde_json::json!({ "source": null }),
        ] {
            assert_eq!(extract_hook_source(bad.as_object().unwrap()), None);
        }
    }

    #[test]
    fn codex_context_preserves_newlines_and_quotes() {
        let message = "c3: first\nc3: \"second\"";
        let value: serde_json::Value = serde_json::from_str(&context_json_line(message)).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": message}
            })
        );
    }

    #[test]
    fn the_pointer_line_names_the_hosts_coordinate_skill() {
        let cmd = "c3 consult --explain coordinate";
        assert!(pointer_line(cmd).contains("skill codex-consult:coordinate (or"));
        assert!(pointer_line_with_skill(cmd, DEFAULT_COORDINATE_SKILL)
            .contains("skill codex-consult:coordinate (or"));
        let qwen = pointer_line_with_skill(cmd, QWEN_COORDINATE_SKILL);
        assert!(qwen.contains("skill c3:coordinate (or"), "{qwen}");
        // The line's own prefix stays the bridge's namespace on every host.
        assert!(qwen.starts_with("codex-consult: coordinator rules - "));
    }

    // (zcode host) The Z Code hook's texts say what was measured: a detached child outlives its
    // command (the app-level Job object is not closed per command), the native wait is the
    // background command, and neither text names another host's means.
    #[test]
    fn zcode_waiting_texts_name_the_measured_behaviour() {
        for t in [ZCODE_WAITING_RULE, ZCODE_WAITING_NOTICE] {
            assert!(t.contains("outlives"), "{t}");
            assert!(t.contains("background command"), "{t}");
            assert!(
                t.contains("Do not poll in a loop") || t.contains("do not poll"),
                "{t}"
            );
            assert!(!t.contains("ScheduleWakeup"), "{t}");
            assert!(!t.contains("NotificationTimeoutSeconds"), "{t}");
            assert!(!t.contains('\n') && !t.contains('\r'), "one line: {t}");
        }
        assert!(ZCODE_WAITING_RULE.starts_with("c3: WAITING RULE (Z Code host)."));
        assert!(ZCODE_WAITING_RULE.contains("without --detach"));
        assert!(ZCODE_WAITING_NOTICE.starts_with("waiting rule (Z Code):"));
        assert!(ZCODE_WAITING_RULE.chars().count() <= 500);
    }

    // (zcode host) The hook input Z Code sends (read from its own session code): `cwd`, `source`
    // and the session id, read with the helpers the JSON hook modes share; and the output - ONE
    // JSON object of exactly the keys Z Code's strict schema admits.
    #[test]
    fn zcode_hook_input_and_output_shape() {
        let parse = |s: &str| {
            serde_json::from_str::<serde_json::Value>(s)
                .unwrap()
                .as_object()
                .unwrap()
                .clone()
        };
        let live = r#"{"agentName":"main","cwd":"C:\\w","hookEventName":"SessionStart","mode":"build",
            "model":"zai-individual-coding-plan/GLM","sessionId":"s-1","source":"startup",
            "timestamp":"2026-12-07T00:00:00.000Z","agent_type":"main","hook_event_name":"SessionStart",
            "permission_mode":"build","session_id":"s-1","transcript_path":"C:\\t\\transcript.jsonl",
            "transcriptPath":"C:\\t\\transcript.jsonl"}"#;
        let obj = parse(live);
        assert_eq!(extract_hook_cwd(&obj).unwrap().as_deref(), Some("C:\\w"));
        assert_eq!(zcode_hook_source(&obj).as_deref(), Some("startup"));
        // the source in Z Code's spellings, lower-cased; anything else is no source, so `--source`
        // counts there as when the event names none
        for (given, want) in [
            ("resume", Some("resume")),
            ("clear", Some("clear")),
            ("compact", Some("compact")),
            ("Compact", Some("compact")),
            (" compact ", Some("compact")),
            ("clear|startup", None),
            ("", None),
        ] {
            let o = parse(&format!(r#"{{"source":"{given}"}}"#));
            assert_eq!(zcode_hook_source(&o).as_deref(), want, "{given:?}");
        }
        assert_eq!(zcode_hook_source(&parse(r#"{"source":7}"#)), None);
        assert_eq!(zcode_hook_source(&parse("{}")), None);

        // the output: ONE JSON object of exactly the keys Z Code's strict schema admits
        let line = context_json_line("line1\nline2");
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert!(!line.contains('\n'), "one line: {line}");
        assert_eq!(
            v,
            serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "SessionStart",
                    "additionalContext": "line1\nline2"
                }
            })
        );
    }

    // (zcode host) The pointer of the Z Code hook names the skill as Z Code does, with a command
    // both of its shells run; the other hosts' pointer is unchanged.
    #[test]
    fn zcode_pointer_names_the_plugin_skill_and_a_portable_command() {
        assert_eq!(
            zcode_default_explain_command(r"C:\Program Files\c3\c3.exe", true),
            r#""C:\Program Files\c3\c3.exe" consult --explain coordinate"#
        );
        assert_eq!(
            zcode_default_explain_command("/opt/my c3/c3", false),
            "'/opt/my c3/c3' consult --explain coordinate"
        );
        let quote = if cfg!(windows) { "\"" } else { "'" };
        let z = zcode_pointer_line("");
        assert!(
            z.starts_with(&format!(
                "codex-consult: coordinator rules - skill c3:coordinate (or {quote}"
            )),
            "{z}"
        );
        assert!(
            z.ends_with(&format!(
                "{quote} consult --explain coordinate); telemetry: on{SUGGEST_HINT}"
            )) || z.ends_with(&format!(
                "{quote} consult --explain coordinate); telemetry: off"
            )),
            "{z}"
        );
        let given = zcode_pointer_line("c3 consult --explain coordinate");
        assert!(
            given.starts_with(
                "codex-consult: coordinator rules - skill c3:coordinate (or c3 consult --explain coordinate); telemetry: "
            ),
            "{given}"
        );
        // the pointer of the other hosts is unchanged
        let p = pointer_line("");
        assert!(p.contains("skill codex-consult:coordinate (or "), "{p}");
        if cfg!(windows) {
            assert!(p.contains("(or & \""), "{p}");
        }
    }

    #[test]
    fn antigravity_stdin_and_cwd_parsing() {
        let v: serde_json::Value = serde_json::json!({
            "cwd": "/tmp/proj",
            "workspacePaths": ["/tmp/other"],
            "hookEventName": "SessionStart"
        });
        assert_eq!(
            extract_hook_cwd(v.as_object().unwrap()).unwrap().as_deref(),
            Some("/tmp/proj")
        );

        let v2: serde_json::Value = serde_json::json!({
            "workspacePaths": ["/tmp/ws0", "/tmp/ws1"]
        });
        assert_eq!(
            extract_hook_cwd(v2.as_object().unwrap())
                .unwrap()
                .as_deref(),
            Some("/tmp/ws0")
        );

        let v3: serde_json::Value = serde_json::json!({});
        assert_eq!(extract_hook_cwd(v3.as_object().unwrap()).unwrap(), None);

        assert_eq!(
            read_stdin_capped(&b""[..], MAX_HOOK_STDIN_BYTES).unwrap(),
            ""
        );
        let too_big = vec![b'a'; MAX_HOOK_STDIN_BYTES + 1];
        assert!(read_stdin_capped(&too_big[..], MAX_HOOK_STDIN_BYTES)
            .unwrap_err()
            .contains("1 MiB"));

        let json_line = antigravity_json_line("line1\nline2");
        let parsed: serde_json::Value = serde_json::from_str(&json_line).unwrap();
        assert_eq!(
            parsed["injectSteps"][0]["systemMessage"]["systemMessage"],
            "line1\nline2"
        );
    }
}
