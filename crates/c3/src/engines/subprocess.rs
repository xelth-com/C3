//! Launching a subprocess engine turn (`Start-EngineProcess` / `Invoke-EngineTurn`,
//! `codex-consult.ps1:695-818`).
//!
//! One turn is: write the prompt where the engine expects it (per [`PromptDelivery`]),
//! spawn the launcher from the repo root with stdout redirected to the run's
//! `.events.jsonl`, stderr to a sidecar file, feed stdin, then wait up to `timeout`. On a
//! timeout the process tree is killed (by lineage and start time, [`crate::bounded`]) and the
//! wall time is measured and rounded to one decimal exactly like the plugin
//! (`[math]::Round($watch.Elapsed.TotalSeconds, 1)`).
//!
//! This module is engine-agnostic: it delivers the prompt and captures the streams; parsing
//! the events into an [`crate::engines`] outcome is the engine adapter's job ([`super::codex`]).

use super::turn_mark;
use c3_core::run_fs;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use c3_core::engine::PromptDelivery;

/// What hears that a turn's child runs ([`SpawnRequest::on_running`]), where it is shared.
pub type OnRunning = dyn Fn(u32, String, chrono::DateTime<chrono::Utc>) + Send + Sync;

/// One subprocess turn to run.
pub struct SpawnRequest<'a> {
    /// The resolved launcher path (may be a `.cmd`/`.bat` on Windows).
    pub launcher: &'a str,
    /// Everything after the launcher (already built by `c3_core::engine`).
    pub argv: &'a [String],
    /// The working directory (the git repo root).
    pub cwd: &'a Path,
    /// How the prompt reaches the engine; decides whether stdin carries it.
    pub prompt_delivery: PromptDelivery,
    /// The bytes to write to child stdin: the prompt for codex, the NDJSON line for agy,
    /// empty for muse (its prompt is the `--prompt-file` named in `argv`).
    pub stdin_text: &'a str,
    /// stdout is redirected here (the `.events.jsonl`).
    pub events_path: &'a Path,
    /// stderr is redirected here.
    pub stderr_path: &'a Path,
    /// The wall-clock budget for the turn.
    pub timeout: Duration,
    /// (wave 26b, D12) The stall cut in seconds (`0` = off): the turn is stopped like a timeout
    /// when its event stream produces no growth for this long while the process lives. Per wave
    /// 26c D3 the silent timer resets on any growth of the stream in bytes and is SUSPENDED while
    /// a tool call is in flight (see `tool_flight`).
    pub stall_sec: i64,
    /// (wave 26b, D10) The operator's kick file: when it appears the turn is stopped and recorded
    /// as `stopped by the operator (-Kick)`. `None` disables the check.
    pub kick_path: Option<&'a Path>,
    /// (wave 26c, D3 / 28b, D12) Classifies one event-stream line for the stall's tool-call
    /// suspension (`Update-ToolFlight`): a tool call OPENS (with its key and label), CLOSES, or the
    /// line is neutral. While a call is open the stall timer is suspended (bounded), and a stall cut
    /// names the open call(s). `None` = no suspension (the timer still resets on byte growth).
    pub tool_flight: Option<&'a dyn Fn(&str) -> ToolFlight>,
    /// Called once, right after the child is spawned and before it is waited on, with the
    /// child pid, its start time (.NET `o` string, or empty when unavailable) and a moment just
    /// before the spawn (what a stop by that pid goes by when the child has exited already). The
    /// orchestrator uses it to flip the recovery record `launching` -> `running` while the
    /// child is live (`codex-consult.ps1:3330-3339`).
    pub on_running: Option<&'a dyn Fn(u32, String, chrono::DateTime<chrono::Utc>)>,
    /// (wave 3e, F30-2) Called around a tree kill of this turn (the timeout, the stall cut, the
    /// kick): [`KillEvent::Before`] once the tree is enumerated and BEFORE anything is stopped -
    /// the orchestrator writes the recovery record that names it there, so a bridge that dies
    /// during the kill (or before the kill's result is recorded) leaves that record -, then
    /// [`KillEvent::After`] once the kill returned. `None`: nothing is told. (Wave 7, F30-2) The
    /// caller answers [`KillEvent::Before`] with what its write came to ([`KillRecord`]): the
    /// killer knows whether the evidence is on disk before it stops anything.
    pub on_kill: Option<&'a dyn Fn(KillEvent<'_>) -> KillRecord>,
    /// (0.6.0, wave 29, D2) The child's WHOLE environment (an allow list: claude) - the inherited
    /// environment is cleared and only these variables are set; `None` inherits this process's
    /// environment minus the host markers and the test-mode variables.
    pub env: Option<&'a [(String, String)]>,
    /// (wave 29) Quote the argv by the C runtime rules (`ConvertTo-CrtArg`): the claude schema
    /// TEXT travels in argv - on a batch launcher every argument goes through
    /// [`c3_core::claude::crt_arg`] verbatim.
    pub crt_quote: bool,
    /// Additional environment variables applied AFTER `scrub_host_markers` (used by `zcode` to pass
    /// ephemeral `ZCODE_*_PROVIDER_CONFIG_FILE` paths while keeping inherited `ZCODE_*` host markers
    /// scrubbed). Never overrides `C3_CHILD` or `C3_CHILD_ROLE`; (0.2.16, F03-5) a pair whose NAME
    /// is a host marker is dropped unless an engine declared that name as its own configuration
    /// ([`ENGINE_OWN_MARKER_VARS`]) - see [`extra_env_allowed`].
    pub extra_env: &'a [(String, String)],
    /// (wave 8 = plugin wave 30, T15) The quota budget watch of a codex MAIN turn; `None`: off.
    pub budget: Option<&'a BudgetWatch>,
}

/// (wave 8 = plugin wave 30, T15) The quota budget of a codex turn (`Wait-EngineProcess
/// -BudgetPercent`): every `poll_ms` (15 s; the test hook `CODEX_CONSULT_TEST_BUDGET_POLL_MS`), once
/// the event stream names its thread, the 5-hour window of the thread's rollout under `codex_home` -
/// an observation of THIS turn (not older than its start) at `percent` or more, its reset ahead,
/// stops the turn like the stall cut ([`TurnStop::Budget`]).
#[derive(Debug, Clone)]
pub struct BudgetWatch {
    pub percent: i64,
    pub codex_home: String,
    pub poll_ms: u64,
    /// (C3 0.2.4) Defence in depth: while a codex turn runs with sub-agents OFF, the same poll that
    /// reads the rollout for the budget also notices a sub-agent (a `spawn_agent` call in the run's
    /// rollout, or a child rollout naming this thread as parent) and stops the turn at once
    /// ([`TurnStop::Subagent`], the partial kept). On for the main AND the secondary turns of a run
    /// whose sub-agents are off; `percent` 0 then makes it a guard-only watch (no budget stop).
    pub guard_subagents: bool,
}

impl BudgetWatch {
    /// The watch of a run's budget / sub-agent guard (`None` when both are off): the poll interval
    /// from the test hook (test mode only) or 15 s. `guard_subagents` on with `percent` 0 is a
    /// guard-only watch, used on the secondary turns.
    pub fn of(percent: i64, codex_home: &str, guard_subagents: bool) -> Option<BudgetWatch> {
        if percent <= 0 && !guard_subagents {
            return None;
        }
        let poll_ms = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_BUDGET_POLL_MS")
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(c3_core::quota::BUDGET_POLL_MS);
        Some(BudgetWatch {
            percent,
            codex_home: codex_home.to_string(),
            poll_ms,
            guard_subagents,
        })
    }
}

/// (wave 3e, F30-2) What a turn's tree kill tells its caller ([`SpawnRequest::on_kill`]).
#[derive(Debug)]
pub enum KillEvent<'a> {
    /// The tree is about to be killed: the root and its descendants from the kill's one read of the
    /// process table, or why they could not be enumerated. Nothing is stopped yet.
    Before {
        root: u32,
        tree: &'a Result<Vec<(u32, Listed)>, String>,
    },
    /// The kill returned (its check is known); the caller has not recorded its result yet.
    After,
}

/// What the enumeration before a kill knows of one process below the root ([`KillEvent::Before`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// Of the tree, with the start time (ISO) that identifies it: whoever has the pid with another one
    /// is somebody else.
    Runs(String),
    /// It has exited meanwhile, or its pid is another process's already.
    Gone,
    /// Its start time cannot be read.
    StartUnread,
    /// Its start time is known; whether it belongs to the tree is not.
    ParentUnknown,
}

/// (Wave 7, F30-2) What the caller's write at [`KillEvent::Before`] came to - told back to the
/// killer before it stops anything.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum KillRecord {
    /// Nothing was due ([`KillEvent::After`]; a caller that writes nothing).
    #[default]
    NotDue,
    /// The record that names the tree is on disk: in the recovery record or - that write failed -
    /// outside it (`fallback`: in its fallback file or - wave 7b - the codex home's copy, both
    /// read by the recovery too).
    Durable { fallback: bool },
    /// (Wave 7b, F38-1) Neither the recovery record, nor its fallback, nor the codex home's copy
    /// could be written (why: the three errors). NO KILL WITHOUT A RECORD: the tree is left alive
    /// as the evidence - the launch record on disk names its root, so the next run of the task is
    /// refused while it lives - and the turn ends as failed (its stop unchanged), the kill
    /// [`c3_core::engine::KillCheck::not_killed`].
    Lost(String),
}

/// (wave 3e, F30-2) A turn's kill hook as the engines carry it (see [`SpawnRequest::on_kill`]).
pub type KillHook = std::sync::Arc<dyn Fn(KillEvent<'_>) -> KillRecord + Send + Sync>;

/// Why [`run_turn`] stopped watching the child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnStop {
    /// The child exited on its own.
    Exited,
    /// The wall-clock timeout fired and the tree was killed.
    Timeout,
    /// The stall cut fired (no event for `stall_sec` while the process lived) and the tree was killed.
    Stall,
    /// The operator's kick file appeared and the tree was killed.
    Kick,
    /// (wave 8 = plugin wave 30) The quota budget was reached and the tree was killed.
    Budget,
    /// (C3 0.2.4) The sub-agent guard fired: the run spawned a sub-agent although sub-agents are
    /// off, and the tree was killed.
    Subagent,
    /// (C3, qwen) The engine's stream guard ([`run_turn_guarded`]) refused a line of the event
    /// stream and the tree was killed (or the child had exited already: nothing to kill); the reason
    /// is [`TurnResult::guard`]. A refusal found after another stop (a timeout, a stall, a kick)
    /// replaces that stop: the kill's survivors and check stay as that kill left them.
    Guard,
}

/// The result of one subprocess turn.
#[derive(Debug, Clone)]
pub struct TurnResult {
    /// Whether a process was actually started.
    pub started: bool,
    /// The child's exit code, or `None` when it was killed/timed out or never started.
    pub exit_code: Option<i32>,
    /// Why the watch ended (exited / timeout / stall / kick).
    pub stop: TurnStop,
    /// (wave 26c, D1) The process had already finished when a kick was found (checked once more
    /// after it exited): the kick is taken LATE (`kick_late`), the outcome unchanged.
    pub kick_late: bool,
    /// (wave 26b, D12) The ISO time of the last event-stream growth seen, `None` when none.
    pub last_event: Option<String>,
    /// (wave 26b, D12) Seconds without an event at the stall kill (`0` unless a stall fired).
    pub silent_seconds: i64,
    /// (wave 27c, D6) Seconds a tool call had been open at the stall kill (`0` when none was open);
    /// the stall outcome names it: `no output for N s (a tool call open for M s: <calls>)`.
    pub tool_open_seconds: i64,
    /// (wave 28b, D12) The tool call(s) open at the stall kill (`codex command_execution item_9`,
    /// `muse tool.shell t1`; several joined by `, `), `""` when none.
    pub open_tools: String,
    /// (wave 27c, D5) How many over-long unfinished lines (> 1 MiB with no line end) the bounded
    /// stream reader discarded during the turn; `0` normally. A non-zero count warns once per run.
    pub oversized_lines: u64,
    /// Pids that survived the kill (best-effort; empty when the tree died cleanly).
    pub survivors: Vec<u32>,
    /// (wave 27c D16, 28c D8, 28e E1/E23) What the tree kill could confirm (`None`: no kill).
    pub kill: Option<c3_core::engine::KillCheck>,
    /// Wall time, rounded to one decimal.
    pub wall_seconds: f64,
    /// The captured stderr text (UTF-8, lossily decoded).
    pub stderr: String,
    /// A launch error, when the process could not be started.
    pub error: Option<String>,
    /// (wave 8) The window that stopped the turn at its quota budget ([`TurnStop::Budget`]).
    pub budget: Option<c3_core::quota::PrimaryWindow>,
    /// (C3 0.2.4) The sub-agent the guard saw when it stopped the turn ([`TurnStop::Subagent`]).
    pub subagent: Option<c3_core::quota::SubagentSignal>,
    /// (C3, qwen) Why the engine's stream guard stopped the turn ([`TurnStop::Guard`]).
    pub guard: Option<String>,
}

impl TurnResult {
    pub(super) fn not_started(error: String) -> TurnResult {
        TurnResult {
            started: false,
            exit_code: None,
            stop: TurnStop::Exited,
            kick_late: false,
            last_event: None,
            silent_seconds: 0,
            tool_open_seconds: 0,
            open_tools: String::new(),
            oversized_lines: 0,
            survivors: Vec::new(),
            kill: None,
            wall_seconds: 0.0,
            stderr: String::new(),
            error: Some(error),
            budget: None,
            subagent: None,
            guard: None,
        }
    }
}

/// (wave 27c, D5) The bounded stream reader's carry cap: the text after the last line end is kept
/// only up to 1 MiB; a longer unfinished line is discarded up to its end and counted.
pub(crate) const STREAM_CARRY_CAP: usize = 1024 * 1024;

/// (wave 27c, D6 / 28b, D12 / F36-11, F32-7) An open tool call cannot suspend the stall timer for
/// ever, and no completion event is needed to end the suspension: while a tool call is open the
/// stream must still GROW - once it has not grown for 2 x the stall seconds (no floor; the test hook
/// `CODEX_CONSULT_TEST_TOOL_CAP_SEC` = that bound) the suspension ends and the stall cut follows,
/// naming the open call.
fn tool_suspension_cap_secs(stall_sec: i64) -> i64 {
    if let Some(v) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_TOOL_CAP_SEC") {
        if let Ok(n) = v.trim().parse::<i64>() {
            if n > 0 {
                return n;
            }
        }
    }
    stall_sec.saturating_mul(2)
}

/// (wave 26c, D3 / 28b, D12) One event line's effect on the tool calls in flight
/// (`Update-ToolFlight`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolFlight {
    /// Not a tool call's start or end.
    None,
    /// A tool call starts: its key (a key ending in `#` is made unique by the tracker - a call
    /// without an id) and the label a stall cut names it by.
    Open { key: String, label: String },
    /// A tool call ends: the open call with `key`, else (none open by that key) the first open call
    /// whose key starts with `fallback_prefix` (`""` = none).
    Close {
        key: String,
        fallback_prefix: String,
    },
}

impl ToolFlight {
    /// The old count delta: `+1` open, `-1` close, `0` neutral.
    pub fn delta(&self) -> i64 {
        match self {
            ToolFlight::None => 0,
            ToolFlight::Open { .. } => 1,
            ToolFlight::Close { .. } => -1,
        }
    }
}

/// The tool calls in flight (a set by key, with their labels).
#[derive(Debug, Clone, Default)]
pub struct ToolCalls {
    open: Vec<(String, String)>,
    seq: u64,
}

impl ToolCalls {
    /// Apply one line's [`ToolFlight`].
    pub fn apply(&mut self, f: ToolFlight) {
        match f {
            ToolFlight::None => {}
            ToolFlight::Open { key, label } => {
                let key = if key.ends_with('#') {
                    self.seq += 1;
                    format!("{key}{}", self.seq)
                } else {
                    key
                };
                if !self.open.iter().any(|(k, _)| *k == key) {
                    self.open.push((key, label));
                }
            }
            ToolFlight::Close {
                key,
                fallback_prefix,
            } => {
                if !key.is_empty() {
                    if let Some(i) = self.open.iter().position(|(k, _)| *k == key) {
                        self.open.remove(i);
                        return;
                    }
                }
                if !fallback_prefix.is_empty() {
                    if let Some(i) = self
                        .open
                        .iter()
                        .position(|(k, _)| k.starts_with(&fallback_prefix))
                    {
                        self.open.remove(i);
                    }
                }
            }
        }
    }

    /// How many tool calls are open.
    pub fn count(&self) -> usize {
        self.open.len()
    }

    /// The open calls' labels, by key (ordinal), joined by `, ` (the plugin's `OpenTools`).
    pub fn labels(&self) -> String {
        let mut v: Vec<&(String, String)> = self.open.iter().collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v.iter()
            .map(|(_, l)| l.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn round1(secs: f64) -> f64 {
    (secs * 10.0).round() / 10.0
}

/// `<kick file>.ack` — the acknowledgement the run writes for the `-Kick` command.
pub fn kick_ack_path(kick_path: &Path) -> std::path::PathBuf {
    let mut s = kick_path.as_os_str().to_os_string();
    s.push(".ack");
    std::path::PathBuf::from(s)
}

/// (Wave 7c, F40-2) The result of a kick taken on a live turn whose kill did not happen - its
/// record could be written nowhere ([`c3_core::engine::KillCheck::not_killed`]): the tree is left
/// alive as the evidence.
pub const KICK_NOT_KILLED: &str = "not killed";

/// One acknowledgement of a kick request (wave 27c, D1): the result (`stopped` | `late` | - wave
/// 7c, F40-2 - [`KICK_NOT_KILLED`]) and the request id it acknowledges; a `not killed` one names
/// the root pid left alive (`root`) and why (`reason`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KickAck {
    pub result: String,
    pub id: String,
    /// (Wave 7c, F40-2) `not killed`: the root pid of the tree left alive (`0`: none named).
    pub root: u32,
    /// (Wave 7c, F40-2) `not killed`: why (the kill's `why`, one line; `""`: none given).
    pub reason: String,
}

/// Parse the `id=<request id>` line of a kick file (wave 27c, D1). `None` when the file is absent
/// or carries no id.
pub fn read_kick_id(kick_path: &Path) -> Option<String> {
    let text = run_fs::read_to_string(kick_path).ok()?;
    for line in text.lines() {
        if let Some(v) = line.trim().strip_prefix("id=") {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Write the kick file atomically (temp file, then rename) so a caller never reads a half-written
/// request (wave 27c, D1). The file carries the request `id` and a human line.
pub fn write_kick_atomic(kick_path: &Path, id: &str) -> std::io::Result<()> {
    let body = format!(
        "id={id}\n{} -Kick from pid {}\n",
        iso_now(),
        std::process::id()
    );
    let mut tmp = kick_path.as_os_str().to_os_string();
    tmp.push(format!(".tmp-{}", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    run_fs::write(&tmp, body.as_bytes())?;
    // (D1) Publish WITHOUT overwriting: `hard_link` fails with `AlreadyExists` when the kick file
    // already exists, matching .NET's `File.Move` (which never overwrites). A second concurrent
    // -Kick caller therefore does NOT clobber the first's request — it re-reads and JOINS that id
    // (the caller's retry loop). `std::fs::rename` would silently replace on Windows, breaking that.
    let res = run_fs::hard_link(&tmp, kick_path);
    let _ = run_fs::remove_file(&tmp);
    res
}

/// Write `<kick>.ack` holding the result and the request id it acknowledges (wave 27c, D1);
/// (wave 7c, F40-2) `left`: the root pid left alive and why (`root=` / `reason=` lines, a
/// `not killed` acknowledgement).
pub fn write_kick_ack(kick_path: &Path, result: &str, id: &str, left: Option<(u32, &str)>) {
    let detail = left
        .map(|(root, why)| format!("root={root}\nreason={}\n", c3_core::one_line(why)))
        .unwrap_or_default();
    let _ = run_fs::write(
        kick_ack_path(kick_path),
        format!(
            "result={result}\n{detail}id={id}\n{} pid {}\n",
            iso_now(),
            std::process::id()
        ),
    );
}

/// Read `<kick>.ack` (wave 27c, D1). `None` when it is absent or unreadable.
pub fn read_kick_ack(ack_path: &Path) -> Option<KickAck> {
    let text = run_fs::read_to_string(ack_path).ok()?;
    let mut ack = KickAck::default();
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("result=") {
            ack.result = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("id=") {
            ack.id = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("root=") {
            ack.root = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = l.strip_prefix("reason=") {
            ack.reason = v.trim().to_string();
        }
    }
    Some(ack)
}

/// Sweep a stale acknowledgement (wave 27c, D1): remove `<kick>.ack` when it is older than
/// `max_age_secs` and its id is NOT `my_id` (a caller never sweeps its own live acknowledgement).
/// Best-effort; never fails.
pub fn sweep_stale_ack(kick_path: &Path, my_id: Option<&str>, max_age_secs: u64) {
    let ack_path = kick_ack_path(kick_path);
    let meta = match run_fs::metadata(&ack_path) {
        Ok(m) => m,
        Err(_) => return,
    };
    let age = meta
        .modified()
        .ok()
        .and_then(|m| m.elapsed().ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if age < max_age_secs {
        return;
    }
    if let Some(mine) = my_id {
        if read_kick_ack(&ack_path).map(|a| a.id).as_deref() == Some(mine) {
            return; // never sweep the caller's own acknowledgement
        }
    }
    let _ = run_fs::remove_file(&ack_path);
}

/// `Confirm-Kick` (wave 26c D1 / 27c D1): the member acknowledges the kick with `<kick>.ack`
/// holding the `result` (`stopped` | `late`) and the request id read from the kick file, then
/// removes the kick file. Never fails the run.
pub(super) fn confirm_kick(kick_path: &Path, result: &str) {
    confirm_kick_with(kick_path, result, None);
}

/// [`confirm_kick`] with the tree left alive (`left`: its root pid and why) for a `not killed`
/// acknowledgement.
fn confirm_kick_with(kick_path: &Path, result: &str, left: Option<(u32, &str)>) {
    let id = read_kick_id(kick_path).unwrap_or_default();
    write_kick_ack(kick_path, result, &id, left);
    let _ = run_fs::remove_file(kick_path);
}

/// (Wave 7c, F40-2) The acknowledgement of a kick taken on a live turn, by what its kill did:
/// `stopped` - or, the kill did not happen ([`c3_core::engine::KillCheck::not_killed`]: its record
/// could be written nowhere and the tree is left alive as the evidence), [`KICK_NOT_KILLED`]
/// naming the root pid left alive and why. The `-Kick` command then reports the tree left alive
/// and fails.
fn acknowledge_taken_kick(kick_path: &Path, check: Option<&c3_core::engine::KillCheck>) {
    match check.filter(|c| c.not_killed) {
        Some(c) => confirm_kick_with(kick_path, KICK_NOT_KILLED, Some((c.root_pid, &c.why))),
        None => confirm_kick(kick_path, "stopped"),
    }
}

/// Whether a launcher is a Windows batch file (`.cmd` / `.bat`, any case).
pub fn is_batch_launcher(launcher: &str) -> bool {
    Path::new(launcher)
        .extension()
        .map(|e| {
            let e = e.to_string_lossy().to_ascii_lowercase();
            e == "cmd" || e == "bat"
        })
        .unwrap_or(false)
}

/// `ConvertTo-ProcArg`'s bare-token rule: `-` alone, or letters, digits and `_ . - : \ / =` only.
/// The plugin hands such an argument to the launcher as it is (no quotes).
pub fn is_bare_proc_arg(arg: &str) -> bool {
    arg == "-"
        || (!arg.is_empty()
            && arg.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ':' | '\\' | '/' | '=')
            }))
}

/// How one argument reaches a batch launcher's command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchArg {
    /// Appended verbatim (`CommandExt::raw_arg`): a bare token by the plugin's rule.
    Raw(String),
    /// Left to Rust std's batch-file escaping (quoted, `"` doubled, `%` neutralised, a line break
    /// refused).
    Std(String),
}

/// (wave 2b, the launcher quoting) The arguments of a batch launcher (`codex.cmd`, an npm shim, the
/// harness fakes) as the plugin's `Start-Process -ArgumentList` hands them over
/// (`ConvertTo-ProcArg`): a bare token (`-c`, `model_context_window=256000`, `-p=`, a plain path)
/// goes as it is - Rust std's own batch escaping would quote every argument holding `=`
/// (`"model_context_window=256000"`, `"-p="`), which a launcher matching its `%*` text then does
/// not see. Everything else (spaces, quotes, `%`, other symbols) keeps std's escaping: quoted with
/// every `"` doubled - the plugin's form - plus std's guards against `%VAR%` expansion and line
/// breaks, which the plugin lacks.
pub fn batch_args(argv: &[String]) -> Vec<BatchArg> {
    argv.iter()
        .map(|a| {
            if is_bare_proc_arg(a) {
                BatchArg::Raw(a.clone())
            } else {
                BatchArg::Std(a.clone())
            }
        })
        .collect()
}

/// Put `argv` on the launcher's command. The launcher path is always the program and the caller's
/// `argv` are always the args - including for a Windows `.cmd`/`.bat` launcher. We deliberately do
/// **not** wrap a batch launcher in an explicit `cmd /c`: doing so makes `cmd.exe` the program (an
/// `.exe`), so Rust escapes the embedded quotes in each arg the MSVC way (`model_provider=\"ZAI\"`),
/// which is not what a batch file's `%*` expander produces. Handing the `.cmd`/`.bat` path straight
/// to `Command` lets Rust std run it through `cmd.exe` (the child pid is still `cmd.exe`'s, so
/// `kill_tree`/`on_running` are unchanged); the arguments follow [`batch_args`]. An `.exe`
/// launcher's escaping is untouched.
pub fn apply_launcher_args(cmd: &mut Command, launcher: &str, argv: &[String]) {
    apply_launcher_args_quoted(cmd, launcher, argv, false)
}

/// [`apply_launcher_args`] with the C runtime quoting of a claude turn (`crt`): a batch launcher
/// gets every argument as `ConvertTo-CrtArg` writes it (the plugin's `Start-Process` argument
/// string), an `.exe` Rust std's own MSVC quoting - which is the C runtime's.
pub fn apply_launcher_args_quoted(cmd: &mut Command, launcher: &str, argv: &[String], crt: bool) {
    // the C runtime quoting is a Windows matter; elsewhere argv goes as it is
    #[cfg(not(windows))]
    let _ = crt;
    #[cfg(windows)]
    {
        if crt && is_batch_launcher(launcher) {
            use std::os::windows::process::CommandExt;
            for a in argv {
                cmd.raw_arg(c3_core::claude::crt_arg(a));
            }
            return;
        }
        if is_batch_launcher(launcher) {
            use std::os::windows::process::CommandExt;
            for a in batch_args(argv) {
                match a {
                    BatchArg::Raw(v) => {
                        cmd.raw_arg(v);
                    }
                    BatchArg::Std(v) => {
                        cmd.arg(v);
                    }
                }
            }
            return;
        }
    }
    let _ = launcher;
    cmd.args(argv);
}

/// (0.2.16, F03-5) The host-marker NAMES an engine declares as its OWN configuration: the only
/// marker names a [`SpawnRequest::extra_env`] pair may set after the scrub. Today the `zcode`
/// engine's two provider configuration files (`engines::zcode` - `ZCODE_` is a marker prefix, so
/// the scrub removes the coordinator's values and the engine passes its own back).
pub const ENGINE_OWN_MARKER_VARS: &[&str] = &[
    "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE",
    "ZCODE_BUILTIN_PROVIDER_CONFIG_FILE",
    // (C3) the qwen engine's own settings (`engines::qwen::qwen_forced_env`): `QWEN_CODE_` is a
    // marker prefix, so the scrub removes the coordinator's values and the engine sets C3's own
    "QWEN_CODE_SYSTEM_SETTINGS_PATH",
    "QWEN_CODE_SYSTEM_DEFAULTS_PATH",
    "QWEN_CODE_TRUSTED_FOLDERS_PATH",
    "QWEN_CODE_SAFE_MODE",
    "QWEN_CODE_SKIP_UPDATE_CHECK_ONCE",
    "QWEN_CODE_MODELS_DEV_REFRESH",
    "QWEN_CODE_DISABLE_CRON",
    "QWEN_CODE_LANG",
    "QWEN_CODE_MAX_OUTPUT_TOKENS",
];

/// (0.2.16, F03-5) Whether a [`SpawnRequest::extra_env`] pair named `name` is applied: never the
/// child mark ([`super::C3_CHILD_ENV`], [`super::C3_CHILD_ROLE_ENV`]); a host marker
/// ([`c3_core::host::is_host_marker`]) only when it is listed in [`ENGINE_OWN_MARKER_VARS`]; any
/// other name, yes. Names compare case-insensitively (Windows variable names).
pub fn extra_env_allowed(name: &str) -> bool {
    if name.eq_ignore_ascii_case(super::C3_CHILD_ENV)
        || name.eq_ignore_ascii_case(super::C3_CHILD_ROLE_ENV)
    {
        return false;
    }
    !c3_core::host::is_host_marker(name)
        || ENGINE_OWN_MARKER_VARS
            .iter()
            .any(|n| n.eq_ignore_ascii_case(name))
}

/// Pre-opened contained handles for [`run_turn_as_with_handles`]: stdout/stderr files opened
/// without following links inside the contained run directory, an optional pinned working
/// directory [`crate::contain::Root`] descriptor (`F17-3`, `F17-4`), and an optional final
/// pre-spawn callback run immediately before `cmd.spawn()` (`F19-8`, `F19-15`).
pub(crate) struct ContainedSpawnHandles<'a> {
    pub(crate) stdout: File,
    pub(crate) stderr: File,
    pub(crate) cwd_root: Option<&'a crate::contain::Root>,
    pub(crate) before_spawn: Option<&'a dyn Fn() -> Result<(), String>>,
}

/// Run one subprocess turn (spawn, feed stdin, capture streams, wait with a timeout kill). The
/// child is marked a `reviewer` ([`run_turn_as`] names another role).
pub fn run_turn(req: &SpawnRequest) -> TurnResult {
    run_turn_as(req, super::ChildRole::Reviewer)
}

/// (0.2.16) [`run_turn`] for a child of the given role (`C3_CHILD_ROLE`): `c3 work` starts its
/// worker as [`super::ChildRole::Worker`].
pub fn run_turn_as(req: &SpawnRequest, role: super::ChildRole) -> TurnResult {
    run_turn_inner(req, role, None, None)
}

/// (C3, qwen) A stream guard: told every COMPLETE line of the child's event stream, in order, while
/// the child runs (and the lines left once it ended); `Some(reason)` stops the turn at once
/// ([`TurnStop::Guard`]). The second argument is `cut`: the text is the first 1 MiB of an
/// over-long line (> 1 MiB without a line end), whose rest is skipped to its end - the guard sees
/// that line only in part.
pub type StreamGuard<'g> = &'g mut dyn FnMut(&str, bool) -> Option<String>;

/// (C3, qwen) [`run_turn`] with a stream guard: the event stream is read on every poll of the wait
/// loop (50 ms), BEFORE the timeout, kick and stall checks of that poll, and each new line goes
/// through `guard`; the first line it refuses kills the tree ([`TurnStop::Guard`], the reason in
/// [`TurnResult::guard`]). After ANY end of the turn - its own exit, or a kill for a timeout, a
/// stall or a kick - the lines left (the unfinished last one included) are judged too: a refusal
/// then makes the stop [`TurnStop::Guard`], and the survivors and kill check of the kill that ran
/// (none after an exit) stay as they were. A reviewer child.
pub fn run_turn_guarded(req: &SpawnRequest, guard: StreamGuard<'_>) -> TurnResult {
    run_turn_inner(req, super::ChildRole::Reviewer, Some(guard), None)
}

/// (C3, qwen) The new lines of the event stream since `offset` for the stream guard: COMPLETE lines
/// (trimmed, empty ones dropped) with `cut` false; the text after the last line end is carried in
/// `carry` (capped like [`read_stream_growth`]'s carry: a longer unfinished line is returned as its
/// first [`STREAM_CARRY_CAP`] bytes once, with `cut` true, then skipped to its end).
fn read_guard_lines(
    path: &Path,
    offset: &mut u64,
    carry: &mut Vec<u8>,
    discarding: &mut bool,
) -> Vec<(String, bool)> {
    use std::io::{Seek, SeekFrom};
    let mut out = Vec::new();
    let Ok(mut f) = c3_core::run_fs::open(path) else {
        return out;
    };
    let Ok(len) = f.metadata().map(|m| m.len()) else {
        return out;
    };
    if len <= *offset || f.seek(SeekFrom::Start(*offset)).is_err() {
        return out;
    }
    let mut buf = Vec::new();
    let Ok(n) = f.read_to_end(&mut buf) else {
        return out;
    };
    *offset += n as u64;
    for line in whole_lines(&buf, b"\n", carry, discarding) {
        let line = line.trim();
        if !line.is_empty() {
            out.push((line.to_string(), false));
        }
    }
    if carry.len() > STREAM_CARRY_CAP {
        let head = String::from_utf8_lossy(&carry[..STREAM_CARRY_CAP]).into_owned();
        out.push((head, true));
        carry.clear();
        *discarding = true;
    }
    out
}

/// The lines `buf` completes; one of `ends` ends a line. With `\n` and `\r` they are framed as the final
/// reader frames them ([`stream_lines`]); the guard ends a line at `\n` alone, so a stream with other
/// line ends is one it cannot read, and refuses. What is unfinished stays in `carry` as bytes: a poll may cut a line
/// anywhere, inside a BOM or a letter too, and only a whole line is decoded. `discarding`: the rest of
/// an over-long line is skipped up to its end.
///
/// [`stream_lines`]: crate::engines::stream::stream_lines
fn whole_lines(buf: &[u8], ends: &[u8], carry: &mut Vec<u8>, discarding: &mut bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut parts = buf.split(|b| ends.contains(b));
    let mut part = parts.next().unwrap_or_default();
    for next in parts {
        if !std::mem::take(discarding) {
            carry.extend_from_slice(part);
            lines.push(String::from_utf8_lossy(carry).into_owned());
            carry.clear();
        }
        part = next;
    }
    if !*discarding {
        carry.extend_from_slice(part);
    }
    lines
}

/// (C3, qwen) One pass of the stream guard over the lines written since its last read; `ended`:
/// the turn is over (the child exited or was killed), so the unfinished last line - if any - is
/// judged too (told whole, `cut` false: a line a kill cut short is still the child's own text).
/// The first refusal, if any.
fn guard_pass(
    guard: &mut dyn FnMut(&str, bool) -> Option<String>,
    path: &Path,
    offset: &mut u64,
    carry: &mut Vec<u8>,
    discarding: &mut bool,
    ended: bool,
) -> Option<String> {
    let mut lines = read_guard_lines(path, offset, carry, discarding);
    if ended {
        let tail = String::from_utf8_lossy(carry);
        let tail = tail.trim();
        if !tail.is_empty() && !*discarding {
            lines.push((tail.to_string(), false));
        }
        carry.clear();
    }
    lines.iter().find_map(|(l, cut)| guard(l, *cut))
}

/// Run a subprocess turn using pre-opened contained stdout/stderr files and an optional pinned
/// working-directory descriptor (`F17-3`, `F17-4`).
pub(crate) fn run_turn_as_with_handles(
    req: &SpawnRequest,
    role: super::ChildRole,
    handles: Option<ContainedSpawnHandles<'_>>,
) -> TurnResult {
    run_turn_inner(req, role, None, handles)
}

/// The one turn loop behind [`run_turn_as`], [`run_turn_guarded`] and [`run_turn_as_with_handles`].
/// The stream guard reads `req.events_path` by name; no caller passes it together with `handles`
/// (a worker's contained files).
fn run_turn_inner(
    req: &SpawnRequest,
    role: super::ChildRole,
    mut guard: Option<StreamGuard<'_>>,
    handles: Option<ContainedSpawnHandles<'_>>,
) -> TurnResult {
    let (stdout_file, stderr_file, cwd_root, before_spawn) = match handles {
        Some(h) => (h.stdout, h.stderr, h.cwd_root, h.before_spawn),
        None => {
            let stdout_file = match run_fs::create(req.events_path) {
                Ok(f) => f,
                Err(e) => {
                    return TurnResult::not_started(format!("could not open the events file: {e}"))
                }
            };
            let stderr_file = match run_fs::create(req.stderr_path) {
                Ok(f) => f,
                Err(e) => {
                    return TurnResult::not_started(format!("could not open the stderr file: {e}"))
                }
            };
            (stdout_file, stderr_file, None, None)
        }
    };

    let program = req.launcher.to_string();
    let mut cmd = Command::new(&program);
    apply_launcher_args_quoted(&mut cmd, req.launcher, req.argv, req.crt_quote);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));

    if let Some(root) = cwd_root {
        crate::contain::race_point("work-pre-spawn");
        #[cfg(unix)]
        {
            use std::os::unix::io::{AsRawFd, BorrowedFd};
            use std::os::unix::process::CommandExt;
            let cwd_fd = root.dir().as_raw_fd();
            // Do NOT set `cmd.current_dir(req.cwd)` on Unix when a contained `Root` is supplied:
            // `fchdir(cwd_fd)` binds the child directly to the validated directory descriptor
            // without resolving `req.cwd` pathname again (`F17-4`).
            // SAFETY: `root` outlives `cmd.spawn()`, and `fchdir` is async-signal-safe.
            unsafe {
                cmd.pre_exec(move || {
                    let fd = BorrowedFd::borrow_raw(cwd_fd);
                    rustix::process::fchdir(fd)
                        .map_err(|e| std::io::Error::from_raw_os_error(e.raw_os_error()))
                });
            }
        }
        #[cfg(not(unix))]
        {
            match crate::contain::Root::open(req.cwd) {
                Ok(current) if current.id() == root.id() => {}
                Ok(_) => {
                    return TurnResult::not_started(format!(
                        "retained worktree `{}` changed identity immediately before launch; refusing spawn",
                        req.cwd.display()
                    ));
                }
                Err(e) => {
                    return TurnResult::not_started(format!(
                        "retained worktree `{}` became unsafe ({}) before launch; refusing spawn",
                        req.cwd.display(),
                        e.words()
                    ));
                }
            }
            cmd.current_dir(req.cwd);
        }
    } else {
        cmd.current_dir(req.cwd);
    }
    // (wave 29, D2) an allow-listed environment replaces the inherited one
    if let Some(env) = req.env {
        cmd.env_clear();
        for (k, v) in env {
            cmd.env(k, v);
        }
    }
    // (wave 27 / 27b) the reviewer CLI never inherits the coordinator's host markers.
    super::scrub_host_markers_as(&mut cmd, role);
    // (0.2.16, F03-5) an extra pair never re-adds a marker the scrub removed (only an engine's own
    // declared configuration names pass) and never touches the child mark.
    for (k, v) in req.extra_env {
        if extra_env_allowed(k) {
            cmd.env(k, v);
        }
    }

    // what the child starts carries the turn's mark too, however far it is from the child by then
    let mark = turn_mark::new_mark();
    cmd.env(turn_mark::TURN_ENV, &mark);

    // (C3 0.2.5, F13-1) The sub-agent guard's launch boundary, taken just BEFORE the spawn (whole
    // milliseconds - a rollout stamps its lines to the millisecond): a line the child writes from its
    // first moment on - even while a slow `on_running` still holds the watch back - is of this turn,
    // and a line of the thread's history from before the launch is not. Kept apart from the budget
    // watch's `turn_start`, which is backdated two seconds for the quota observation.
    let launch = {
        use chrono::SubsecRound;
        chrono::Utc::now().trunc_subsecs(3)
    };
    if let Some(cb) = before_spawn {
        if let Err(why) = cb() {
            return TurnResult::not_started(why);
        }
    }
    let mut child: Child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return TurnResult::not_started(format!("could not start {program}: {e}")),
    };
    crate::contain::race_point("work-after-spawn-before-commit");

    // Register the running child (recovery record `launching` -> `running`) before it is
    // waited on. The pid is the launcher's; on Windows the real codex is a descendant of the
    // `cmd /c` wrapper, so a mid-run crash leaves the record naming this pid and the next run
    // scans the tree — matching the plugin recording `$proc.Id`.
    let started_iso = crate::liveness::proc::process_start_iso(child.id()).unwrap_or_default();
    // what a stop goes by when the process table gives no start for the child then
    let started = parse_start(&started_iso);
    if let Some(cb) = req.on_running {
        cb(child.id(), started_iso, launch);
    }

    // Feed stdin. muse gets an empty stdin; codex/agy get their text. Closing the handle
    // (drop) sends EOF so the child's ReadToEnd returns.
    if let Some(mut stdin) = child.stdin.take() {
        // A muse turn writes nothing (its prompt is a file) — still close stdin.
        if !matches!(req.prompt_delivery, PromptDelivery::PromptFile) {
            let _ = stdin.write_all(req.stdin_text.as_bytes());
        }
        // drop closes stdin
    }

    let mut start = Instant::now();
    let mut awake = super::awake::Awake::new();
    let mut stop = TurnStop::Exited;
    let mut kick_late = false;
    let mut survivors = Vec::new();
    let mut kill_check: Option<c3_core::engine::KillCheck> = None;
    // Stall tracking (wave 26b D12 + 26c D3): byte offset consumed so far, the last time the
    // stream grew, the count of tool calls currently in flight, and the last event time seen.
    let stall_on = req.stall_sec > 0;
    let mut offset: u64 = 0;
    let mut line_buf = Vec::new();
    let mut last_activity = Instant::now();
    let mut open_tools = ToolCalls::default();
    let mut open_tool_labels = String::new();
    let mut last_event: Option<String> = None;
    let mut silent_seconds: i64 = 0;
    let mut tool_open_seconds: i64 = 0;
    // (wave 27c, D5) over-long unfinished lines discarded, and whether we are skipping the tail of
    // one until its line end. (wave 27c, D6) when the current tool-call suspension began.
    let mut oversized_lines: u64 = 0;
    let mut discarding = false;
    let mut tool_open_since: Option<Instant> = None;
    // (wave 8 = plugin wave 30) the quota budget watch: the thread (from the stream's head), its
    // rollout, the next poll and the turn's start (an observation older than it never stops it)
    let mut budget_hit: Option<c3_core::quota::PrimaryWindow> = None;
    // (C3 0.2.4) the sub-agent the guard saw ([`TurnStop::Subagent`]).
    let mut subagent_hit: Option<c3_core::quota::SubagentSignal> = None;
    // (C3, qwen) the stream guard's own read position, carry and refusal
    let mut guard_offset: u64 = 0;
    let mut guard_carry = Vec::new();
    let mut guard_discarding = false;
    let mut guard_hit: Option<String> = None;
    let mut budget_thread = String::new();
    let mut budget_rollout: Option<std::path::PathBuf> = None;
    let mut next_budget_ms: u64 = req.budget.map(|b| b.poll_ms).unwrap_or(0);
    let turn_start = (chrono::Utc::now() - chrono::Duration::seconds(2)).fixed_offset();
    let kill_now = |child: &mut Child| -> (Vec<u32>, Option<c3_core::engine::KillCheck>) {
        // (wave 27c D16, 28c D8, 28e E1/E23) the tree kill, CONFIRMED (`Stop-ProcessTreeChecked`):
        // the survivors it saw, the descendants it could not verify, why it is not confirmed.
        // CODEX_CONSULT_TEST_KILL_DENIED=1 (test mode) simulates a restricted host - the children
        // cannot be enumerated: only the root is stopped, its children are left running as orphans
        // and the kill is not confirmed.
        // (wave 3e, F30-2) the caller writes the record that names the tree BEFORE the kill
        let (mut s, mut check) = kill_tree_checked(child, launch, started, req.on_kill);
        if !check.not_killed {
            name_marked(&mut check, &mark, &s);
        }
        // TEST HOOK: CODEX_CONSULT_TEST_SURVIVORS=<pid>[,<pid>] — these pids, when alive, are
        // reported as survivors of this kill (no test can make a real process outlive a kill).
        // Only ever adds (a stricter outcome), matching `$env:CODEX_CONSULT_TEST_SURVIVORS`.
        for hook in test_survivor_pids() {
            if crate::liveness::proc::pid_alive(hook, "") && !s.contains(&hook) {
                s.push(hook);
            }
        }
        if let Some(cb) = req.on_kill {
            let _ = cb(KillEvent::After);
        }
        (s, Some(check))
    };
    // (wave 26c, D1) a kick that arrived before the wait loop, on a live turn, is taken at once.
    if let Some(kp) = req.kick_path {
        if run_fs::exists(kp) {
            match child.try_wait() {
                Ok(Some(_)) => {} // already exited — handled after the loop as a late kick
                _ => {
                    (survivors, kill_check) = kill_now(&mut child);
                    stop = TurnStop::Kick;
                    acknowledge_taken_kick(kp, kill_check.as_ref());
                }
            }
        }
    }
    let exit_code = if stop == TurnStop::Kick {
        // A kick was taken before the loop; do not wait.
        None
    } else {
        loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code(),
                Ok(None) => {
                    // (0.3.1) a sleep of the machine is neither a stall nor a part of the timeout
                    if let Some(gap) = awake.look() {
                        start += gap;
                        // the silence before the sleep stays counted
                        last_activity = super::awake::shifted(last_activity, gap);
                        tool_open_since = tool_open_since.map(|t| t + gap);
                    }
                    // (C3, qwen) the engine's stream guard: every new line, before anything else -
                    // before the timeout and the kick of this poll too (a refusal wins over them)
                    if let Some(g) = guard.as_mut() {
                        if let Some(why) = guard_pass(
                            &mut **g,
                            req.events_path,
                            &mut guard_offset,
                            &mut guard_carry,
                            &mut guard_discarding,
                            false,
                        ) {
                            guard_hit = Some(why);
                            (survivors, kill_check) = kill_now(&mut child);
                            stop = TurnStop::Guard;
                            break None;
                        }
                    }
                    if start.elapsed() >= req.timeout {
                        (survivors, kill_check) = kill_now(&mut child);
                        stop = TurnStop::Timeout;
                        break None;
                    }
                    // (wave 26b, D10 / 26c D1) the operator's kick, checked on every poll; on a live
                    // turn it is taken at once and acknowledged.
                    if let Some(kp) = req.kick_path {
                        if run_fs::exists(kp) {
                            (survivors, kill_check) = kill_now(&mut child);
                            stop = TurnStop::Kick;
                            acknowledge_taken_kick(kp, kill_check.as_ref());
                            break None;
                        }
                    }
                    // (wave 8 = plugin wave 30, T15) the quota budget; (C3 0.2.4) the sub-agent guard.
                    if let Some(b) = req.budget {
                        let el = start.elapsed().as_millis() as u64;
                        if (b.percent > 0 || b.guard_subagents) && el >= next_budget_ms {
                            next_budget_ms = el + b.poll_ms;
                            if budget_thread.is_empty() {
                                budget_thread =
                                    c3_core::quota::thread_id_from_stream_head(req.events_path);
                            }
                            if !budget_thread.is_empty() && budget_rollout.is_none() {
                                budget_rollout = c3_core::quota::codex_rollout_path(
                                    &budget_thread,
                                    &b.codex_home,
                                );
                            }
                            if b.percent > 0 {
                                if let Some(rp) = &budget_rollout {
                                    let w = c3_core::quota::read_primary_window(Some(rp));
                                    if c3_core::quota::budget_reached(
                                        &w,
                                        b.percent,
                                        turn_start,
                                        chrono::Utc::now(),
                                    ) {
                                        budget_hit = Some(w);
                                        (survivors, kill_check) = kill_now(&mut child);
                                        stop = TurnStop::Budget;
                                        break None;
                                    }
                                }
                            }
                            // (C3 0.2.4) defence in depth: the same poll notices a sub-agent on a run
                            // whose sub-agents are off, and stops the turn like the budget does.
                            // (F13-1) bounded by the launch, not by the budget's backdated start.
                            if b.guard_subagents && !budget_thread.is_empty() {
                                if let Some(sig) = c3_core::quota::subagent_in_run(
                                    &budget_thread,
                                    launch,
                                    &b.codex_home,
                                ) {
                                    subagent_hit = Some(sig);
                                    (survivors, kill_check) = kill_now(&mut child);
                                    stop = TurnStop::Subagent;
                                    break None;
                                }
                            }
                        }
                    }
                    // (wave 26b, D12 / 26c D3 / 27c D5+D6) the stall cut.
                    if stall_on {
                        let grew = read_stream_growth(
                            req.events_path,
                            &mut offset,
                            &mut line_buf,
                            req.tool_flight,
                            &mut open_tools,
                            &mut oversized_lines,
                            &mut discarding,
                        );
                        if grew {
                            last_activity = Instant::now();
                            last_event = Some(iso_now());
                        }
                        // (wave 27c, D6) track when the current tool-call suspension began.
                        if open_tools.count() > 0 {
                            tool_open_since.get_or_insert_with(Instant::now);
                        } else {
                            tool_open_since = None;
                        }
                        let silent = last_activity.elapsed().as_secs() as i64;
                        // The timer is suspended while a tool call is in flight — but only up to
                        // 2 x stall with no growth of the stream at all (wave 28b D12).
                        let fire = if open_tools.count() == 0 {
                            silent >= req.stall_sec
                        } else {
                            silent >= tool_suspension_cap_secs(req.stall_sec)
                        };
                        if fire {
                            silent_seconds = silent;
                            if open_tools.count() > 0 {
                                tool_open_seconds = tool_open_since
                                    .map(|t| t.elapsed().as_secs() as i64)
                                    .unwrap_or(0);
                                open_tool_labels = open_tools.labels();
                                eprintln!(
                                    "codex-consult: no output for {silent_seconds} s (a tool call open for {tool_open_seconds} s: {open_tool_labels})"
                                );
                            }
                            (survivors, kill_check) = kill_now(&mut child);
                            stop = TurnStop::Stall;
                            break None;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    return TurnResult {
                        started: true,
                        exit_code: None,
                        stop: TurnStop::Exited,
                        last_event,
                        silent_seconds: 0,
                        tool_open_seconds: 0,
                        open_tools: String::new(),
                        oversized_lines,
                        survivors: Vec::new(),
                        kill: None,
                        wall_seconds: round1(start.elapsed().as_secs_f64()),
                        stderr: read_text(req.stderr_path),
                        kick_late: false,
                        error: Some(format!("waiting on the child failed: {e}")),
                        budget: None,
                        subagent: None,
                        guard: None,
                    };
                }
            }
        }
    };
    // (F11-9) The guard inspects the rollout ONCE MORE after the child exited on its own, before
    // the turn is accepted as normal: a turn that made a spawn call (or left a child rollout) and
    // exited between two polls - the poll is 15 s apart - is still seen. The child is gone, so
    // nothing is killed; the turn is a sub-agent stop like one caught while it ran.
    if stop == TurnStop::Exited {
        if let Some(b) = req.budget.filter(|b| b.guard_subagents) {
            if budget_thread.is_empty() {
                budget_thread = c3_core::quota::thread_id_from_stream_head(req.events_path);
            }
            if !budget_thread.is_empty() {
                if let Some(sig) =
                    c3_core::quota::subagent_in_run(&budget_thread, launch, &b.codex_home)
                {
                    subagent_hit = Some(sig);
                    stop = TurnStop::Subagent;
                }
            }
        }
    }
    // (C3, qwen) after ANY end of the turn - its own exit, or a kill for a timeout, a stall or a
    // kick - the lines the child wrote since the last poll go through the stream guard too (with
    // the unfinished last line). A refusal makes the stop `Guard`; nothing more is killed (the
    // child is gone), and the survivors and kill check of a kill that ran stay as they were.
    if stop != TurnStop::Guard {
        if let Some(g) = guard.as_mut() {
            if let Some(why) = guard_pass(
                &mut **g,
                req.events_path,
                &mut guard_offset,
                &mut guard_carry,
                &mut guard_discarding,
                true,
            ) {
                guard_hit = Some(why);
                stop = TurnStop::Guard;
            }
        }
    }
    // (wave 26c, D1) check once more after the process ended on its own: a kick found now had no
    // live turn to stop — it is taken LATE (the outcome is unchanged), acknowledged as `late`.
    if stop == TurnStop::Exited {
        if let Some(kp) = req.kick_path {
            if run_fs::exists(kp) {
                kick_late = true;
                confirm_kick(kp, "late");
            }
        }
    }
    let wall_seconds = round1(start.elapsed().as_secs_f64());

    // (wave 27c, D5) one warning per run when an over-long unfinished line was discarded.
    if oversized_lines > 0 {
        eprintln!(
            "codex-consult: {oversized_lines} over-long unfinished line(s) (> 1 MiB) were discarded from the event stream"
        );
    }

    TurnResult {
        started: true,
        exit_code,
        stop,
        kick_late,
        last_event,
        silent_seconds,
        tool_open_seconds,
        open_tools: open_tool_labels,
        oversized_lines,
        survivors,
        kill: kill_check,
        wall_seconds,
        stderr: read_text(req.stderr_path),
        error: None,
        budget: budget_hit,
        subagent: subagent_hit,
        guard: guard_hit,
    }
}

/// Read any new bytes of the events stream since `offset`, advancing it and the carried
/// partial-line buffer. Applies `tool_flight` to each COMPLETE new line to keep `open_tools`
/// (the tool calls in flight) current. Returns whether the stream grew at all (any new
/// bytes) — the caller resets the silent timer on that (wave 26c D3: reset on byte growth).
fn read_stream_growth(
    path: &Path,
    offset: &mut u64,
    line_buf: &mut Vec<u8>,
    tool_flight: Option<&dyn Fn(&str) -> ToolFlight>,
    open_tools: &mut ToolCalls,
    oversized: &mut u64,
    discarding: &mut bool,
) -> bool {
    use std::io::{Seek, SeekFrom};
    let mut f = match run_fs::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let len = match f.metadata() {
        Ok(m) => m.len(),
        Err(_) => return false,
    };
    if len <= *offset {
        return false;
    }
    if f.seek(SeekFrom::Start(*offset)).is_err() {
        return false;
    }
    let mut buf = Vec::new();
    let n = match f.read_to_end(&mut buf) {
        Ok(n) => n,
        Err(_) => return false,
    };
    if n == 0 {
        return false;
    }
    *offset += n as u64;
    if let Some(flight) = tool_flight {
        for line in whole_lines(&buf, b"\n\r", line_buf, discarding) {
            // (F33-5) stripped as the final reader strips it
            let line = crate::engines::stream::live_line(&line);
            if !line.is_empty() {
                open_tools.apply(flight(line));
            }
        }
        // (wave 27c, D5) the carry is the text after the last line end, capped at 1 MiB: a longer
        // unfinished line is discarded up to its end and counted.
        if line_buf.len() > STREAM_CARRY_CAP {
            line_buf.clear();
            *oversized += 1;
            *discarding = true;
        }
    }
    true
}

fn iso_now() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

/// What a checked kill finds below its root before it stops anything ([`descendant_tree`]).
#[derive(Debug, Default, PartialEq)]
struct Found {
    /// As the kill's record names them ([`KillEvent::Before`]).
    listed: Vec<(u32, Listed)>,
    /// The ones that had ended since the process table was read, with the start time it gives: the stop
    /// must not take whoever has their pid now for them.
    gone: Vec<crate::bounded::Started>,
    /// The others, each with the start time the table gives - also where it could not be read again
    /// (F32-3 of release-0.2.23): what the looks after the kill go by ([`crate::bounded::look`]).
    tree: Vec<crate::bounded::InTree>,
    /// The ones that only may be of the tree.
    unknown: Vec<crate::bounded::Unchecked>,
}

/// (wave 28c, D8) `Get-DescendantTree`: the descendants of `root` in the process table `table`
/// ([`crate::liveness::proc::descendants_since`]: by lineage and start time), each listed as
/// [`Listed`] says. A process with a parent in that tree that only may be its child, and what is
/// below it, are listed as in doubt: they are never killed ([`crate::bounded::doubtful_children`],
/// [`crate::bounded::unreadable_below`]).
fn descendant_tree(
    table: &[crate::liveness::proc::ScanProc],
    root: &crate::bounded::StartedChild,
) -> Found {
    use crate::liveness::proc::{descendants_since, process_start_iso, PidIdentity};
    let known = descendants_since(table, root);
    let mut found = Found::default();
    for &(pid, created) in &known {
        // one read decides: what cannot be read is not gone (F22-2 of release-0.2.23)
        let now = process_start_iso(pid);
        let st = match crate::bounded::identity_at(now.as_deref(), created) {
            PidIdentity::Alive => Listed::Runs(now.unwrap_or_default()),
            PidIdentity::Unknown => Listed::StartUnread,
            PidIdentity::Gone => {
                found.gone.push((pid, created));
                Listed::Gone
            }
        };
        if st != Listed::Gone {
            found.tree.push(crate::bounded::InTree {
                pid,
                created,
                ended: false,
            });
        }
        found.listed.push((pid, st));
    }
    let ties = crate::bounded::TIES_IN_DOUBT;
    let doubtful = crate::bounded::doubtful_children(table, &[*root], &known, ties);
    let parents = known.iter().map(|&(d, _)| d).chain([root.pid]).collect();
    let never = crate::liveness::proc::own_line(table, std::process::id());
    found.unknown = crate::bounded::unreadable_below(table, &parents, &doubtful, &never);
    let unknown = found.unknown.iter().map(|&(p, start)| match start {
        Some(_) => (p, Listed::ParentUnknown),
        None => (p, Listed::StartUnread),
    });
    found.listed.extend(unknown);
    found
}

/// One look after a checked kill, `now` being [`crate::liveness::proc::process_start_iso`], at all that
/// was enumerated before it and all the sweep met ([`crate::bounded::look`]).
fn left_of(
    found: &Found,
    stopped: &crate::bounded::Stopped,
    now: impl Fn(u32) -> Option<String>,
) -> crate::bounded::Left {
    crate::bounded::look(
        &[found.tree.as_slice(), &stopped.tree].concat(),
        &[found.unknown.as_slice(), &stopped.unknown].concat(),
        now,
    )
}

/// The process table before a checked kill. TEST HOOK (test mode only):
/// `CODEX_CONSULT_TEST_KILL_DENIED=1` - the read is denied.
fn table_before_kill() -> Result<Vec<crate::liveness::proc::ScanProc>, String> {
    if c3_core::test_hooks::hook("CODEX_CONSULT_TEST_KILL_DENIED")
        .map(|v| v.trim() == "1")
        .unwrap_or(false)
    {
        return Err(
            "process inspection denied (test hook CODEX_CONSULT_TEST_KILL_DENIED)".to_string(),
        );
    }
    crate::bounded::live_table()
}

/// "No child processes" (Linux and macOS).
const ECHILD: i32 = 10;

/// Whether the root has exited, waiting up to `ms` for it (the handle is immune to pid reuse).
pub(crate) fn root_exited_within(child: &mut Child, ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(ms);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => {}
            // Unix: somebody else has asked for its exit already. Any other failure says nothing
            Err(e) if cfg!(unix) && e.raw_os_error() == Some(ECHILD) => return true,
            Err(_) => {}
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// (wave 27c D16; 28b D14; 28c D8; 28e E1/E23) `Stop-ProcessTreeChecked`: kill the process AND its
/// descendants (the launcher is usually a shim: cmd.exe or node in front of the real codex), and
/// say what the kill could confirm. `spawned_at` is a moment just before the child was started, `started` its start time as read right
/// after. The
/// root is stopped by its handle, then everything below it - by lineage AND start time, each pid only
/// while it still is the process that was enumerated - round after round, until a look at the process
/// table finds nothing more ([`crate::bounded::stop_descendants`]). `taskkill /T` is never used: it
/// walks parent pids alone, and once a pid was given out again it stops processes C3 did not start.
/// The killed pids are polled (100 ms steps, up to 3 s): only those still alive then are survivors (a
/// process merely still exiting is none). A descendant whose start time cannot be read is neither
/// killed by its pid nor counted as gone - it is listed as unverified and the kill is "not confirmed:
/// start time of pid <n> unreadable"; so is one whose parent had ended by itself when it was started
/// (Windows: another process may have had that pid then). When the children cannot be enumerated (a restricted host) only
/// the root is stopped and the kill is not confirmed; nor is it when new processes of the tree kept
/// turning up.
/// (wave 3e, F30-2) `on_kill` hears [`KillEvent::Before`] once the tree is enumerated, before
/// anything is stopped; (wave 7) its answer comes back here. (Wave 7b, F38-1) NO KILL WITHOUT A
/// RECORD: a record written nowhere - neither to the recovery record, nor to its fallback, nor to
/// the codex home's copy ([`KillRecord::Lost`]) - leaves the tree ALIVE as the evidence: nothing is
/// stopped, the survivors are the root and its live descendants, the kill is not confirmed and
/// [`c3_core::engine::KillCheck::not_killed`] (`the kill record could not be written anywhere
/// (<why>): the reviewer tree (pid <root>) is left alive as the evidence; the task is refused until
/// it is gone or recorded`). TEST HOOK (test mode only): `CODEX_CONSULT_TEST_KILL_SPARE=<file>` -
/// the pids that file names (read at the kill; separated by whitespace or commas) stand for a
/// helper the kill cannot stop: they are not stopped. Returns `(survivors, check)`.
fn kill_tree_checked(
    child: &mut Child,
    spawned_at: chrono::DateTime<chrono::Utc>,
    started: Option<chrono::DateTime<chrono::Utc>>,
    on_kill: Option<&dyn Fn(KillEvent<'_>) -> KillRecord>,
) -> (Vec<u32>, c3_core::engine::KillCheck) {
    let root = child.id();
    let table = table_before_kill();
    // what is known of the root's start is settled once, here (F32-1 of release-0.2.23)
    let held = crate::bounded::HeldRoot::find(&table, root, spawned_at, started);
    let found = match &table {
        Ok(t) => Ok(descendant_tree(t, &held.child)),
        Err(why) => Err(why.clone()),
    };
    let tree = found.as_ref().map(|f| f.listed.clone());
    let tree = tree.map_err(|why| why.clone());
    let record = on_kill
        .map(|cb| cb(KillEvent::Before { root, tree: &tree }))
        .unwrap_or_default();
    let (found, denied) = match found {
        Ok(f) => (f, String::new()),
        Err(why) => (Found::default(), why),
    };
    if let KillRecord::Lost(why) = record {
        return left_alive(child, &found, &why);
    }
    let spared = kill_spared_pids();
    // The root before its descendants: a root that outlives its children reacts to their death (a
    // shell or node shim carries on and may start new processes).
    let _ = child.kill();
    // (wave 28b, D14) never a pid that meanwhile belongs to another process; (wave 28c, D8) never
    // one whose identity cannot be confirmed
    let stopped = if denied.is_empty() {
        let rounds = crate::bounded::KILL_ROUNDS;
        crate::bounded::stop_descendants(&held, table, &found.gone, rounds, |p| spared.contains(&p))
    } else {
        crate::bounded::Stopped::default()
    };
    let _ = root_exited_within(child, 10_000);
    // The root by its handle; a descendant counts as alive only while a process with its pid exists
    // WITH the start time the process table gave; one whose start time cannot be read is unknown.
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut left;
    let mut root_gone;
    loop {
        root_gone = root_exited_within(child, 0);
        left = left_of(&found, &stopped, crate::liveness::proc::process_start_iso);
        let none = left == crate::bounded::Left::default();
        if (root_gone && none) || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let crate::bounded::Left {
        mut alive,
        unread,
        unsure,
    } = left;
    if !root_gone {
        alive.insert(0, root);
    }
    let mut check = c3_core::engine::KillCheck::confirmed(root);
    let list = |p: &[u32]| p.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    let mut why: Vec<String> = Vec::new();
    if !unread.is_empty() {
        why.push(format!("start time of pid {} unreadable", list(&unread)));
    }
    if !unsure.is_empty() {
        why.push(format!(
            "whether pid {} belongs to the stopped tree cannot be told",
            list(&unsure)
        ));
    }
    why.extend(stopped.incomplete(root));
    if !why.is_empty() {
        check.confirmed = false;
        check.why = why.join("; ");
        check.unverified = [unread, unsure].concat();
    }
    if !denied.is_empty() {
        // the children are not known, and nothing is killed on a guess
        check.confirmed = false;
        let rest = if root_gone {
            " - the root exited, its children may not have"
        } else {
            " and the root process did not exit"
        };
        check.why = format!("the children could not be enumerated ({denied}){rest}");
    }
    if !alive.is_empty() {
        check.confirmed = false;
    }
    (alive, check)
}

/// A start time as [`crate::liveness::proc::process_start_iso`] gives it.
pub(crate) fn parse_start(iso: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let at = chrono::DateTime::parse_from_rfc3339(iso).ok()?;
    Some(at.with_timezone(&chrono::Utc))
}

/// A kill after which something still carries the turn's `mark` is not confirmed: each is named as one
/// that may still run, beside the `survivors` and the doubtful ones the kill named itself.
fn name_marked(check: &mut c3_core::engine::KillCheck, mark: &str, survivors: &[u32]) {
    let left = turn_mark::left_by(mark, &[survivors, &check.unverified].concat());
    if left.is_empty() {
        return;
    }
    check.confirmed = false;
    let why = turn_mark::told(&left);
    check.why = if check.why.is_empty() {
        why
    } else {
        format!("{}; {why}", check.why)
    };
    check.unverified.extend(left.iter().map(|(p, _)| *p));
}

/// (Wave 7b, F38-1) The kill that does not happen - its record could be written nowhere (`why`):
/// the tree is left alive as the evidence. Its survivors are the root and the descendants of the
/// enumeration still alive with the start time of the process table; one whose start time cannot be
/// read, or that only may be of the tree, is unverified. Not confirmed, `not_killed`.
fn left_alive(
    child: &mut Child,
    found: &Found,
    why: &str,
) -> (Vec<u32>, c3_core::engine::KillCheck) {
    let root = child.id();
    let mut alive: Vec<u32> = Vec::new();
    if !root_exited_within(child, 0) {
        alive.push(root);
    }
    let nothing = crate::bounded::Stopped::default();
    let left = left_of(found, &nothing, crate::liveness::proc::process_start_iso);
    alive.extend(left.alive);
    let unknown = [left.unread, left.unsure].concat();
    let check = c3_core::engine::KillCheck {
        root_pid: root,
        confirmed: false,
        why: format!(
            "the kill record could not be written anywhere ({why}): the reviewer tree (pid {root}) is left alive as the evidence; the task is refused until it is gone or recorded"
        ),
        unverified: unknown,
        not_killed: true,
    };
    (alive, check)
}

/// (Wave 7b, F38-1) TEST HOOK (test mode only): `CODEX_CONSULT_TEST_KILL_SPARE=<file>` - the pids
/// the file names, read at the kill (empty: none, or the file cannot be read).
fn kill_spared_pids() -> Vec<u32> {
    let Some(file) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_KILL_SPARE") else {
        return Vec::new();
    };
    let file = file.trim();
    if file.is_empty() {
        return Vec::new();
    }
    run_fs::read_to_string(file)
        .unwrap_or_default()
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter_map(|t| t.trim().parse::<u32>().ok())
        .collect()
}

/// Kill the process tree rooted at `pid` (a tree WE started, by pid — never by name), whose pid the
/// caller holds and which was spawned just after `spawned_at`: [`crate::bounded::stop_held_tree`].
/// Used where only the child's pid is known (the registration-failure path: the `Child` handle is
/// owned by the running turn) or no confirmation is asked for.
/// `started`: its start time, where the caller read it at the launch.
/// `Some(why)` when it cannot be said that nothing of the tree is left (F09-4).
pub(crate) fn kill_tree_by_pid(
    pid: u32,
    spawned_at: chrono::DateTime<chrono::Utc>,
    started: Option<chrono::DateTime<chrono::Utc>>,
) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let mark = turn_mark::of(pid);
    let stopped = crate::bounded::stop_known_tree(pid, spawned_at, started);
    let left = &stopped.left;
    let named = [&left.alive[..], &left.unread, &left.unsure].concat();
    let marked = mark.map(|m| turn_mark::left_by(&m, &named));
    let marked = marked.filter(|l| !l.is_empty());
    let why: Vec<String> = [stopped.incomplete(pid), marked.map(|l| turn_mark::told(&l))]
        .into_iter()
        .flatten()
        .collect();
    (!why.is_empty()).then(|| why.join("; "))
}

/// Kill the tree of a process the caller does not hold, only while `pid` still is the process that
/// started at `started`: [`crate::bounded::stop_seen_tree`] (the tests clean up with it).
pub fn kill_tree_of(pid: u32, started: chrono::DateTime<chrono::Utc>) {
    if pid != 0 {
        crate::bounded::stop_seen_tree(pid, started);
    }
}

/// The pids named by `CODEX_CONSULT_TEST_SURVIVORS` (comma-separated), for the survivor hook.
fn test_survivor_pids() -> Vec<u32> {
    c3_core::test_hooks::hook("CODEX_CONSULT_TEST_SURVIVORS")
        .map(|v| {
            v.split(',')
                .filter_map(|s| s.trim().parse::<u32>().ok())
                .filter(|p| *p > 0)
                .collect()
        })
        .unwrap_or_default()
}

fn read_text(path: &Path) -> String {
    let mut s = Vec::new();
    if let Ok(mut f) = run_fs::open(path) {
        let _ = f.read_to_end(&mut s);
    }
    String::from_utf8_lossy(&s).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// (0.2.5, F03-1 / F02-5) A fake launcher that writes the `C3_CHILD` it sees into `out` (a cmd
    /// stub on Windows, a sh stub elsewhere).
    fn env_dump_launcher(dir: &Path, out: &Path) -> String {
        #[cfg(windows)]
        {
            let p = dir.join("dump-env.cmd");
            std::fs::write(
                &p,
                format!(
                    "@echo off\r\n>\"{}\" echo C3_CHILD=[%C3_CHILD%]\r\nexit /b 0\r\n",
                    out.display()
                ),
            )
            .unwrap();
            p.to_string_lossy().to_string()
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join("dump-env.sh");
            std::fs::write(
                &p,
                format!(
                    "#!/bin/sh\ncat >/dev/null\necho \"C3_CHILD=[$C3_CHILD]\" > '{}'\nexit 0\n",
                    out.display()
                ),
            )
            .unwrap();
            let mut perm = std::fs::metadata(&p).unwrap().permissions();
            perm.set_mode(0o755);
            std::fs::set_permissions(&p, perm).unwrap();
            p.to_string_lossy().to_string()
        }
    }

    // (0.2.5, F03-1 / F02-5) Every turn `run_turn` starts is marked `C3_CHILD=1`: a codex-style turn
    // that inherits this process's environment (`env: None`) and a claude-style turn with an
    // allow-listed environment that replaces it (`env: Some`, built by the claude engine's own
    // `child_environment`).
    #[test]
    fn every_turn_child_is_marked_c3_child() {
        let dir = std::env::temp_dir().join(format!(
            "c3-turn-mark-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("seen.txt");
        let launcher = env_dump_launcher(&dir, &out);
        let vars: Vec<(String, String)> = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .filter(|(k, _)| !k.eq_ignore_ascii_case(crate::engines::C3_CHILD_ENV))
            .collect();
        let allow =
            c3_core::claude::child_environment(&vars, "subscription", None, "", cfg!(windows), "");
        for (label, env) in [
            ("codex (inherited)", None),
            ("claude (allow list)", Some(&allow.env[..])),
        ] {
            let _ = std::fs::remove_file(&out);
            let argv: Vec<String> = Vec::new();
            let req = SpawnRequest {
                launcher: &launcher,
                argv: &argv,
                cwd: &dir,
                prompt_delivery: PromptDelivery::Stdin,
                stdin_text: "prompt",
                events_path: &dir.join("events.jsonl"),
                stderr_path: &dir.join("stderr.txt"),
                timeout: Duration::from_secs(60),
                stall_sec: 0,
                kick_path: None,
                tool_flight: None,
                on_running: None,
                on_kill: None,
                env,
                crt_quote: false,
                extra_env: &[],
                budget: None,
            };
            let r = run_turn(&req);
            assert!(r.started, "{label}: {}", r.stderr);
            let seen = std::fs::read_to_string(&out).unwrap_or_default();
            assert_eq!(seen.trim(), "C3_CHILD=[1]", "{label}: {}", r.stderr);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (0.2.16) A fake launcher that writes `NAME=[value]` for each of `names` into `out`, one per
    /// line (on Windows an unset variable prints as `NAME=[%NAME%]`).
    fn names_dump_launcher(dir: &Path, out: &Path, names: &[&str]) -> String {
        #[cfg(windows)]
        {
            let p = dir.join("dump-names.cmd");
            let mut body = String::from("@echo off\r\n");
            for (i, n) in names.iter().enumerate() {
                let redirect = if i == 0 { ">" } else { ">>" };
                body.push_str(&format!(
                    "{redirect}\"{}\" echo {n}=[%{n}%]\r\n",
                    out.display()
                ));
            }
            body.push_str("exit /b 0\r\n");
            std::fs::write(&p, body).unwrap();
            p.to_string_lossy().to_string()
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join("dump-names.sh");
            let mut body = String::from("#!/bin/sh\ncat >/dev/null\n");
            for (i, n) in names.iter().enumerate() {
                let redirect = if i == 0 { ">" } else { ">>" };
                body.push_str(&format!(
                    "echo \"{n}=[${n}]\" {redirect} '{}'\n",
                    out.display()
                ));
            }
            body.push_str("exit 0\n");
            std::fs::write(&p, body).unwrap();
            let mut perm = std::fs::metadata(&p).unwrap().permissions();
            perm.set_mode(0o755);
            std::fs::set_permissions(&p, perm).unwrap();
            p.to_string_lossy().to_string()
        }
    }

    fn turn_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "c3-turn-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn dump_turn(
        dir: &Path,
        launcher: &str,
        extra_env: &[(String, String)],
        role: Option<crate::engines::ChildRole>,
    ) -> TurnResult {
        let argv: Vec<String> = Vec::new();
        let req = SpawnRequest {
            launcher,
            argv: &argv,
            cwd: dir,
            prompt_delivery: PromptDelivery::Stdin,
            stdin_text: "prompt",
            events_path: &dir.join("events.jsonl"),
            stderr_path: &dir.join("stderr.txt"),
            timeout: Duration::from_secs(60),
            stall_sec: 0,
            kick_path: None,
            tool_flight: None,
            on_running: None,
            on_kill: None,
            env: None,
            crt_quote: false,
            extra_env,
            budget: None,
        };
        match role {
            None => run_turn(&req),
            Some(r) => run_turn_as(&req, r),
        }
    }

    // (0.2.16, W1-2) A turn's child carries its role: `run_turn` marks a reviewer, `run_turn_as`
    // the role it is given (a `c3 work` worker).
    #[test]
    fn a_turn_child_is_marked_with_its_role() {
        let dir = turn_dir("role");
        let out = dir.join("seen.txt");
        let launcher = names_dump_launcher(&dir, &out, &["C3_CHILD", "C3_CHILD_ROLE"]);
        for (role, want) in [
            (None, "reviewer"),
            (Some(crate::engines::ChildRole::Worker), "worker"),
            (Some(crate::engines::ChildRole::Reviewer), "reviewer"),
        ] {
            let _ = std::fs::remove_file(&out);
            let r = dump_turn(&dir, &launcher, &[], role);
            assert!(r.started, "{want}: {}", r.stderr);
            let seen = std::fs::read_to_string(&out).unwrap_or_default();
            assert!(seen.contains("C3_CHILD=[1]"), "{want}: {seen}");
            assert!(
                seen.contains(&format!("C3_CHILD_ROLE=[{want}]")),
                "{want}: {seen}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (0.2.16, F03-5) The extra pairs: a host-marker name is dropped unless an engine declared it
    // as its own configuration (zcode's two provider files pass), the child mark is never changed
    // (neither C3_CHILD nor its role), any other name passes.
    #[test]
    fn extra_env_never_re_adds_a_host_marker_or_changes_the_mark() {
        for n in ["C3_CHILD", "c3_child", "C3_CHILD_ROLE", "c3_child_role"] {
            assert!(!extra_env_allowed(n), "{n}");
        }
        for n in ["ZCODE_SESSION_ID", "ZCODE_PROJECT_DIR", "CLAUDECODE"] {
            assert!(
                c3_core::host::is_host_marker(n),
                "{n} is expected to be a marker"
            );
            assert!(!extra_env_allowed(n), "{n}");
        }
        for n in [
            "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE",
            "ZCODE_BUILTIN_PROVIDER_CONFIG_FILE",
            "C3_TURN_PLAIN",
        ] {
            assert!(extra_env_allowed(n), "{n}");
        }

        let dir = turn_dir("extra");
        let out = dir.join("seen.txt");
        let names = [
            "C3_CHILD",
            "C3_CHILD_ROLE",
            "ZCODE_SESSION_ID",
            "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE",
            "ZCODE_BUILTIN_PROVIDER_CONFIG_FILE",
            "C3_TURN_PLAIN",
        ];
        let launcher = names_dump_launcher(&dir, &out, &names);
        let extra: Vec<(String, String)> = [
            ("C3_CHILD", "0"),
            ("C3_CHILD_ROLE", "maintenance"),
            ("ZCODE_SESSION_ID", "coordinator-session"),
            ("ZCODE_PERSONAL_PROVIDER_CONFIG_FILE", "personal.json"),
            ("ZCODE_BUILTIN_PROVIDER_CONFIG_FILE", "builtin.json"),
            ("C3_TURN_PLAIN", "plain"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let r = dump_turn(&dir, &launcher, &extra, None);
        assert!(r.started, "{}", r.stderr);
        let seen = std::fs::read_to_string(&out).unwrap_or_default();
        for want in [
            "C3_CHILD=[1]",
            "C3_CHILD_ROLE=[reviewer]",
            "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE=[personal.json]",
            "ZCODE_BUILTIN_PROVIDER_CONFIG_FILE=[builtin.json]",
            "C3_TURN_PLAIN=[plain]",
        ] {
            assert!(seen.lines().any(|l| l.trim() == want), "{want}: {seen}");
        }
        assert!(!seen.contains("coordinator-session"), "{seen}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 26b, D12 / 26c D3) the stall detection's pure helper: any byte growth is seen, and a
    // tool-call classifier keeps the in-flight count so the timer can suspend while one runs.
    #[test]
    fn stream_growth_and_tool_call_suspension() {
        let dir = std::env::temp_dir().join(format!("c3-sg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("events.jsonl");
        let mut f = File::create(&path).unwrap();
        let flight = |line: &str| crate::engines::codex::codex_tool_flight(line);
        let td: Option<&dyn Fn(&str) -> ToolFlight> = Some(&flight);

        let mut offset = 0u64;
        let mut line_buf = Vec::new();
        let mut open = ToolCalls::default();
        let mut oversized = 0u64;
        let mut discarding = false;
        let grow = |offset: &mut u64,
                    line_buf: &mut Vec<u8>,
                    open: &mut ToolCalls,
                    oversized: &mut u64,
                    discarding: &mut bool| {
            read_stream_growth(&path, offset, line_buf, td, open, oversized, discarding)
        };

        // No growth yet.
        assert!(!grow(
            &mut offset,
            &mut line_buf,
            &mut open,
            &mut oversized,
            &mut discarding
        ));

        // A plain agent-message line: growth, no open tool call.
        writeln!(
            f,
            r#"{{"type":"item.completed","item":{{"type":"agent_message","text":"a"}}}}"#
        )
        .unwrap();
        f.flush().unwrap();
        assert!(grow(
            &mut offset,
            &mut line_buf,
            &mut open,
            &mut oversized,
            &mut discarding
        ));
        assert_eq!(open.count(), 0);

        // A tool call starts: the count rises (the timer would suspend).
        writeln!(
            f,
            r#"{{"type":"item.started","item":{{"type":"command_execution"}}}}"#
        )
        .unwrap();
        f.flush().unwrap();
        assert!(grow(
            &mut offset,
            &mut line_buf,
            &mut open,
            &mut oversized,
            &mut discarding
        ));
        assert_eq!(open.count(), 1);

        // It completes: back to zero (the timer resumes).
        writeln!(
            f,
            r#"{{"type":"item.completed","item":{{"type":"command_execution"}}}}"#
        )
        .unwrap();
        f.flush().unwrap();
        assert!(grow(
            &mut offset,
            &mut line_buf,
            &mut open,
            &mut oversized,
            &mut discarding
        ));
        assert_eq!(open.count(), 0);

        // No further growth.
        assert!(!grow(
            &mut offset,
            &mut line_buf,
            &mut open,
            &mut oversized,
            &mut discarding
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 27c, D5) an unfinished line longer than the 1 MiB carry cap is discarded up to its
    // end and counted; the carry never grows without bound.
    #[test]
    fn oversized_unfinished_line_is_capped_and_counted() {
        let dir = std::env::temp_dir().join(format!("c3-sg-cap-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("events.jsonl");
        let mut f = File::create(&path).unwrap();
        let flight = |line: &str| crate::engines::codex::codex_tool_flight(line);
        let td: Option<&dyn Fn(&str) -> ToolFlight> = Some(&flight);

        let mut offset = 0u64;
        let mut line_buf = Vec::new();
        let mut open = ToolCalls::default();
        let mut oversized = 0u64;
        let mut discarding = false;

        // A run of > 1 MiB with NO line end: the carry is discarded up to its end and counted.
        let blob = "x".repeat(STREAM_CARRY_CAP + 4096);
        f.write_all(blob.as_bytes()).unwrap();
        f.flush().unwrap();
        assert!(read_stream_growth(
            &path,
            &mut offset,
            &mut line_buf,
            td,
            &mut open,
            &mut oversized,
            &mut discarding
        ));
        assert_eq!(oversized, 1, "the over-long line was counted");
        assert!(discarding, "still discarding until the line end");
        assert!(line_buf.is_empty(), "the carry did not grow without bound");

        // The line end arrives with a fresh valid line after it: discarding stops and the count
        // does not rise again.
        writeln!(f, "tail-of-huge-line").unwrap();
        writeln!(
            f,
            r#"{{"type":"item.started","item":{{"type":"command_execution"}}}}"#
        )
        .unwrap();
        f.flush().unwrap();
        assert!(read_stream_growth(
            &path,
            &mut offset,
            &mut line_buf,
            td,
            &mut open,
            &mut oversized,
            &mut discarding
        ));
        assert_eq!(oversized, 1, "no double-count of the same over-long line");
        assert!(!discarding);
        assert_eq!(
            open.count(),
            1,
            "the tool-call line after the discard is still parsed"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (F33-5) The live reader strips what the final reader strips: an mcode tool call whose records
    // carry a colour code or a BOM in front opens and closes as a clean one does.
    #[test]
    fn f33_5_a_prefixed_tool_call_opens_and_closes_live() {
        let dir = std::env::temp_dir().join(format!("c3-sg-prefix-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("events.jsonl");
        let mut f = File::create(&path).unwrap();
        let flight = |line: &str| crate::engines::mcode::mcode_tool_flight(line);
        let td: Option<&dyn Fn(&str) -> ToolFlight> = Some(&flight);
        let mut offset = 0u64;
        let mut line_buf = Vec::new();
        let mut open = ToolCalls::default();
        let mut oversized = 0u64;
        let mut discarding = false;
        let started = r#"{"type":"item.started","item":{"id":"c1","type":"tool_call","toolCall":{"id":"c1","name":"glob","status":4}}}"#;
        let completed = r#"{"type":"item.completed","item":{"id":"c1","type":"tool_call","toolCall":{"id":"c1","name":"glob","status":2}}}"#;
        let mut counts = Vec::new();
        for prefix in ["\x1b[39m", "\u{feff}"] {
            for record in [started, completed] {
                writeln!(f, "{prefix}{record}").unwrap();
                f.flush().unwrap();
                read_stream_growth(
                    &path,
                    &mut offset,
                    &mut line_buf,
                    td,
                    &mut open,
                    &mut oversized,
                    &mut discarding,
                );
                counts.push(open.count());
            }
        }
        assert_eq!(counts, [1, 0, 1, 0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (@997) A poll may end anywhere: inside a BOM, inside a letter, between the two bytes of a line
    /// end. The line is judged whole, and a lone carriage return ends one as it does for the final
    /// reader; what follows an over-long line is read again.
    #[test]
    fn a_line_cut_by_a_poll_is_read_whole() {
        let text = "\u{feff}{\"a\":\"\u{e9}\"}\r\n{\"b\":1}\r{\"c\":\"\u{1f600}\"}\ntail";
        let bytes = text.as_bytes();
        for at in 0..=bytes.len() {
            let (mut carry, mut skip) = (Vec::new(), false);
            let mut lines = whole_lines(&bytes[..at], b"\n\r", &mut carry, &mut skip);
            lines.extend(whole_lines(&bytes[at..], b"\n\r", &mut carry, &mut skip));
            lines.retain(|l| !l.is_empty());
            let want: Vec<&str> = crate::engines::stream::stream_lines(text)
                .into_iter()
                .filter(|l| !l.is_empty() && *l != "tail")
                .collect();
            assert_eq!(lines, want, "cut at {at}");
            assert_eq!(carry, b"tail");
        }
        let (mut carry, mut skip) = (Vec::new(), true);
        assert!(whole_lines(b"still too long", b"\n\r", &mut carry, &mut skip).is_empty());
        assert!(skip && carry.is_empty());
        let lines = whole_lines(b"end\rnext\n", b"\n\r", &mut carry, &mut skip);
        assert_eq!(lines, ["next"]);
        assert!(!skip);
        // the guard's framing: a lone CR ends nothing
        let lines = whole_lines(b"a\rb\nc\r", b"\n", &mut carry, &mut skip);
        assert_eq!((lines, carry), (vec!["a\rb".to_string()], b"c\r".to_vec()));
    }

    // (wave 2b) the launcher quoting: a plain argument (the plugin's bare-token set, `=` included)
    // reaches a batch launcher as it is; anything else keeps std's batch escaping.
    #[test]
    fn batch_args_keep_plain_arguments_plain() {
        let argv: Vec<String> = [
            "exec",
            "-c",
            "model_context_window=256000",
            "-p=",
            "-",
            r"C:\dir\file.md",
            "a b",
            r#"model_provider="ZAI""#,
            "%PATH%",
            "x+y",
            "",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let got = batch_args(&argv);
        let raw = |v: &str| BatchArg::Raw(v.to_string());
        let std_ = |v: &str| BatchArg::Std(v.to_string());
        assert_eq!(
            got,
            vec![
                raw("exec"),
                raw("-c"),
                raw("model_context_window=256000"),
                raw("-p="),
                raw("-"),
                raw(r"C:\dir\file.md"),
                std_("a b"),
                std_(r#"model_provider="ZAI""#),
                std_("%PATH%"),
                std_("x+y"),
                std_(""),
            ]
        );
        assert!(is_batch_launcher(r"C:\x\codex.CMD"));
        assert!(is_batch_launcher("run.bat"));
        assert!(!is_batch_launcher(r"C:\x\codex.exe"));
    }

    // (wave 2b) what a batch launcher's `%*` really sees (Windows): a plain `k=v` unquoted, a
    // value with spaces and quotes quoted with every `"` doubled.
    #[cfg(windows)]
    #[test]
    fn a_batch_launcher_sees_the_plugin_argv() {
        let dir = std::env::temp_dir().join(format!("c3-batch-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let bat = dir.join("echo-args.cmd");
        let out = dir.join("args.txt");
        std::fs::write(
            &bat,
            format!("@echo off\r\n>\"{}\" echo %*\r\n", out.display()),
        )
        .unwrap();
        let argv: Vec<String> = [
            "-c",
            "model_context_window=256000",
            "-p=",
            "a b",
            r#"k="v w""#,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let launcher = bat.to_string_lossy().to_string();
        let mut cmd = Command::new(&launcher);
        apply_launcher_args(&mut cmd, &launcher, &argv);
        let st = cmd.status().unwrap();
        assert!(st.success());
        let seen = std::fs::read_to_string(&out).unwrap();
        assert_eq!(
            seen.trim_end(),
            r#"-c model_context_window=256000 -p= "a b" "k=""v w""""#
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 2e, RC3) The argv-dumping helper of the test below: this test binary itself, re-run by
    // a batch launcher with `--exact <this test> -- %*` and `C3_TEST_ARGV_DUMP=<file>`. Rust std
    // parses its command line by the MSVC CRT rules (as node.exe behind `codex.cmd` does); the
    // helper writes the arguments after the first `--` as a JSON array. Without the variable it
    // does nothing.
    #[test]
    fn argv_dump_helper() {
        let Ok(out) = std::env::var("C3_TEST_ARGV_DUMP") else {
            return;
        };
        let args: Vec<String> = std::env::args().collect();
        let rest: Vec<String> = match args.iter().position(|a| a == "--") {
            Some(p) => args[p + 1..].to_vec(),
            None => Vec::new(),
        };
        std::fs::write(out, serde_json::to_string(&rest).unwrap()).unwrap();
    }

    // (wave 2e, RC3) What a NATIVE program behind a batch launcher really receives through
    // `apply_launcher_args` + the launcher's `%*`: every supported argument exactly (the plugin's
    // bare tokens raw, a literal `%TEMP%` never expanded, a backslash before a quote, a spaced path
    // ending in a backslash, embedded quotes, an empty argument); a line break is refused at the
    // spawn (nothing starts). The matrix is in docs/port/wave2b-compat.md section 2.
    #[cfg(windows)]
    #[test]
    fn a_native_program_behind_a_batch_launcher_gets_the_exact_argv() {
        let dir = std::env::temp_dir().join(format!("c3-argv-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let helper = std::env::current_exe().unwrap();
        let bat = dir.join("forward.cmd");
        std::fs::write(
            &bat,
            format!(
                "@echo off\r\n\"{}\" --exact engines::subprocess::tests::argv_dump_helper --quiet -- %*\r\nexit /b %ERRORLEVEL%\r\n",
                helper.display()
            ),
        )
        .unwrap();
        let launcher = bat.to_string_lossy().to_string();
        let mut n = 0;
        let mut run = |argv: &[&str]| -> Result<Vec<String>, String> {
            n += 1;
            let out = dir.join(format!("argv-{n}.json"));
            let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
            let mut cmd = Command::new(&launcher);
            apply_launcher_args(&mut cmd, &launcher, &argv);
            cmd.env("C3_TEST_ARGV_DUMP", &out)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let st = cmd.status().map_err(|e| e.to_string())?;
            assert!(st.success(), "{argv:?}: {st:?}");
            let text = std::fs::read_to_string(&out).map_err(|e| e.to_string())?;
            Ok(serde_json::from_str(&text).unwrap())
        };
        let supported: &[&[&str]] = &[
            // the plugin's bare tokens (raw), a path without spaces ending in a backslash (raw)
            &[
                "-c",
                "model_context_window=256000",
                "-p=",
                "-",
                r"C:\dir\",
                "next",
            ],
            // a literal %TEMP% (alone and inside a quoted value), never expanded
            &["%TEMP%", r#"foo="%TEMP%""#, "100%", "%%"],
            // a backslash before a quote, inside and at the end
            &[r#"a\"b"#, r#"x\\"y"#, r#"end\""#],
            // a spaced path ending in one and in two backslashes, then another argument
            &[r"C:\Program Files\x\", r"C:\Program Files\y\\", "z"],
            // embedded quotes (the plugin's doubled form), spaces, an empty argument, symbols
            &[r#"k="v w""#, "a b", "", "x+y", "a&b|c<d>e^f"],
        ];
        for argv in supported {
            let got = run(argv).unwrap();
            assert_eq!(got, argv.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        }
        // a line break (CR LF, LF, CR) cannot reach a batch file intact: refused at the spawn
        for nl in ["a\r\nb", "a\nb", "a\rb"] {
            let e = run(&["ok", nl]).unwrap_err();
            assert!(
                e.contains("batch file arguments are invalid"),
                "{nl:?}: {e}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A codex home, a thread id, its rollout path and a child that prints the codex stream's
    /// `thread.started` line for that thread, then lives `live_secs` and exits 0 (a PowerShell
    /// script on Windows, `sh` elsewhere) - the launcher and its argv for [`run_turn`].
    struct GuardFixture {
        dir: std::path::PathBuf,
        home: String,
        thread: String,
        rollout: std::path::PathBuf,
        launcher: String,
        argv: Vec<String>,
    }

    fn guard_fixture(tag: &str, live_secs: u32) -> GuardFixture {
        let now = chrono::Utc::now();
        let dir = std::env::temp_dir().join(format!(
            "c3-f13-{tag}-{}-{}",
            std::process::id(),
            now.timestamp_nanos_opt().unwrap_or(0)
        ));
        let local = now.with_timezone(&chrono::Local);
        let day = dir
            .join("home")
            .join("sessions")
            .join(local.format("%Y").to_string())
            .join(local.format("%m").to_string())
            .join(local.format("%d").to_string());
        std::fs::create_dir_all(&day).unwrap();
        let ms = format!("{:012x}", now.timestamp_millis());
        let thread = format!(
            "{}-{}-7{:03x}-8{:03x}-{:012x}",
            &ms[0..8],
            &ms[8..12],
            std::process::id() & 0xfff,
            tag.len() & 0xfff,
            (now.timestamp_subsec_nanos() as u64) & 0xffff_ffff_ffff
        );
        let rollout = day.join(format!(
            "rollout-{}-{thread}.jsonl",
            local.format("%Y-%m-%dT%H-%M-%S")
        ));
        let line = format!(r#"{{"type":"thread.started","thread_id":"{thread}"}}"#);
        let (launcher, argv) = if cfg!(windows) {
            let script = dir.join("child.ps1");
            std::fs::write(
                &script,
                format!(
                    "[Console]::Out.Write('{line}' + \"`n\")\r\n[Console]::Out.Flush()\r\nStart-Sleep -Seconds {live_secs}\r\nexit 0\r\n"
                ),
            )
            .unwrap();
            (
                "powershell".to_string(),
                vec![
                    "-NoProfile".to_string(),
                    "-NonInteractive".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-File".to_string(),
                    script.to_string_lossy().to_string(),
                ],
            )
        } else {
            let script = dir.join("child.sh");
            std::fs::write(
                &script,
                format!("printf '%s\\n' '{line}'\nsleep {live_secs}\nexit 0\n"),
            )
            .unwrap();
            ("sh".to_string(), vec![script.to_string_lossy().to_string()])
        };
        GuardFixture {
            home: dir.join("home").to_string_lossy().to_string(),
            dir,
            thread,
            rollout,
            launcher,
            argv,
        }
    }

    fn guard_line_stamp(t: chrono::DateTime<chrono::Utc>) -> String {
        t.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
    }

    fn guard_meta_line(at: chrono::DateTime<chrono::Utc>, thread: &str) -> String {
        format!(
            r#"{{"timestamp":"{}","type":"session_meta","payload":{{"id":"{thread}","source":"exec","multi_agent_version":"disabled"}}}}"#,
            guard_line_stamp(at)
        )
    }

    fn guard_spawn_line(at: chrono::DateTime<chrono::Utc>) -> String {
        format!(
            r#"{{"timestamp":"{}","type":"response_item","payload":{{"type":"function_call","name":"spawn_agent","namespace":"collaboration","arguments":"{{}}"}}}}"#,
            guard_line_stamp(at)
        )
    }

    /// Run one guarded turn of the fixture's child (guard-only watch, 100 ms polls).
    fn guarded_turn(
        f: &GuardFixture,
        timeout_secs: u64,
        on_running: Option<&dyn Fn(u32, String, chrono::DateTime<chrono::Utc>)>,
    ) -> TurnResult {
        guarded_turn_polled(f, timeout_secs, on_running, 100)
    }

    /// [`guarded_turn`] with the watch's poll interval.
    fn guarded_turn_polled(
        f: &GuardFixture,
        timeout_secs: u64,
        on_running: Option<&dyn Fn(u32, String, chrono::DateTime<chrono::Utc>)>,
        poll_ms: u64,
    ) -> TurnResult {
        let watch = BudgetWatch {
            percent: 0,
            codex_home: f.home.clone(),
            poll_ms,
            guard_subagents: true,
        };
        run_turn(&SpawnRequest {
            launcher: &f.launcher,
            argv: &f.argv,
            cwd: &f.dir,
            prompt_delivery: PromptDelivery::Stdin,
            stdin_text: "",
            events_path: &f.dir.join("events.jsonl"),
            stderr_path: &f.dir.join("stderr.txt"),
            timeout: Duration::from_secs(timeout_secs),
            stall_sec: 0,
            kick_path: None,
            tool_flight: None,
            on_running,
            on_kill: None,
            env: None,
            crt_quote: false,
            extra_env: &[],
            budget: Some(&watch),
        })
    }

    /// (C3 0.2.5, F13-1, handoff 13 RC1) The guard's bound is the launch, not the budget watch's
    /// start backdated two seconds: a `spawn_agent` call of the thread's history stamped ONE second
    /// before the launch does not stop the resumed turn (it runs to its own exit).
    #[test]
    fn f13_1_a_historical_call_one_second_before_launch_is_ignored() {
        let f = guard_fixture("hist", 3);
        let t0 = chrono::Utc::now();
        std::fs::write(
            &f.rollout,
            format!(
                "{}\n{}\n",
                guard_meta_line(t0 - chrono::Duration::minutes(10), &f.thread),
                guard_spawn_line(t0 - chrono::Duration::seconds(1))
            ),
        )
        .unwrap();
        let r = guarded_turn(&f, 30, None);
        let events = read_text(&f.dir.join("events.jsonl"));
        let _ = std::fs::remove_dir_all(&f.dir);
        assert!(r.started, "{:?}", r.error);
        assert!(
            events.contains(&f.thread),
            "the child named its thread: {events}"
        );
        assert_eq!(r.subagent, None, "a historical call is not of this turn");
        assert_eq!(r.stop, TurnStop::Exited, "{r:?}");
        assert_eq!(r.exit_code, Some(0), "{r:?}");
    }

    /// (C3 0.2.5, F13-1, handoff 13 RC1) A current `spawn_agent` call emitted while a slow
    /// `on_running` (three seconds) still holds the watch back is caught - by the call itself, with
    /// no child rollout - and stops the turn.
    #[test]
    fn f13_1_a_current_call_before_a_slow_on_running_is_caught() {
        let f = guard_fixture("slow", 30);
        std::fs::write(
            &f.rollout,
            format!(
                "{}\n",
                guard_meta_line(chrono::Utc::now() - chrono::Duration::seconds(5), &f.thread)
            ),
        )
        .unwrap();
        let rollout = f.rollout.clone();
        let slow = move |_pid: u32, _start: String, _| {
            // the turn's own call, made right after the spawn, before the watch starts
            let mut text = std::fs::read_to_string(&rollout).unwrap();
            text.push_str(&guard_spawn_line(chrono::Utc::now()));
            text.push('\n');
            std::fs::write(&rollout, text).unwrap();
            std::thread::sleep(Duration::from_secs(3));
        };
        let r = guarded_turn(&f, 20, Some(&slow));
        let _ = std::fs::remove_dir_all(&f.dir);
        assert!(r.started, "{:?}", r.error);
        assert_eq!(r.stop, TurnStop::Subagent, "{r:?}");
        assert_eq!(
            r.subagent,
            Some(c3_core::quota::SubagentSignal::SpawnCall),
            "caught by the call in the run's own rollout, not by a child rollout"
        );
    }

    /// (F11-9) A turn that makes a current `spawn_agent` call and EXITS before the guard's first poll
    /// (here the poll is a minute away) is still caught: the guard inspects the rollout once more
    /// after the child exited, before the turn is accepted as normal.
    #[test]
    fn f11_9_a_spawn_by_a_turn_that_exits_before_the_first_poll_is_caught() {
        let f = guard_fixture("fast", 0);
        std::fs::write(
            &f.rollout,
            format!(
                "{}\n",
                guard_meta_line(chrono::Utc::now() - chrono::Duration::seconds(5), &f.thread)
            ),
        )
        .unwrap();
        let rollout = f.rollout.clone();
        let spawn_now = move |_pid: u32, _start: String, _| {
            let mut text = std::fs::read_to_string(&rollout).unwrap();
            text.push_str(&guard_spawn_line(chrono::Utc::now()));
            text.push('\n');
            std::fs::write(&rollout, text).unwrap();
        };
        let r = guarded_turn_polled(&f, 30, Some(&spawn_now), 60_000);
        let _ = std::fs::remove_dir_all(&f.dir);
        assert!(r.started, "{:?}", r.error);
        assert_eq!(r.stop, TurnStop::Subagent, "{r:?}");
        assert_eq!(r.subagent, Some(c3_core::quota::SubagentSignal::SpawnCall));
        assert_eq!(r.exit_code, Some(0), "the child had exited on its own");
    }

    // (wave 28b, D12) an open tool call suspends the stall timer for at most 2 x stall without
    // growth - no 1800 s floor.
    #[test]
    fn tool_suspension_cap_is_bounded() {
        assert_eq!(tool_suspension_cap_secs(2), 4);
        assert_eq!(tool_suspension_cap_secs(10), 20);
        assert_eq!(tool_suspension_cap_secs(1000), 2000);
    }

    // (wave 28b, D12) the tracker keeps the open calls by key: a completion closes its own call (by
    // id, else the first open one of its type), a stall names what is still open.
    #[test]
    fn tool_calls_name_the_open_call() {
        let mut t = ToolCalls::default();
        let start = |id: &str| {
            crate::engines::codex::codex_tool_flight(&format!(
                r#"{{"type":"item.started","item":{{"id":"{id}","type":"command_execution"}}}}"#
            ))
        };
        let done = |id: &str| {
            crate::engines::codex::codex_tool_flight(&format!(
                r#"{{"type":"item.completed","item":{{"id":"{id}","type":"command_execution"}}}}"#
            ))
        };
        t.apply(start("item_9"));
        t.apply(start("item_3"));
        assert_eq!(t.count(), 2);
        assert_eq!(
            t.labels(),
            "codex command_execution item_3, codex command_execution item_9"
        );
        t.apply(done("item_3"));
        assert_eq!(t.labels(), "codex command_execution item_9");
        // a completion of a call that is not open changes nothing
        t.apply(done("item_77"));
        assert_eq!(t.count(), 1);
        // calls without an id: closed by their type
        let anon_start = crate::engines::codex::codex_tool_flight(
            r#"{"type":"item.started","item":{"type":"web_search"}}"#,
        );
        let anon_done = crate::engines::codex::codex_tool_flight(
            r#"{"type":"item.completed","item":{"type":"web_search"}}"#,
        );
        t.apply(anon_start.clone());
        t.apply(anon_start);
        assert_eq!(t.count(), 3);
        t.apply(anon_done);
        assert_eq!(t.count(), 2);
        // a muse tool task: proposed opens it, its completion (any kind field) closes it
        let mut m = ToolCalls::default();
        m.apply(crate::engines::muse::muse_tool_flight(
            r#"{"payload_type":"task.lifecycle.proposed","payload":{"event":{"task_kind":"tool.shell","task_id":"t1"}}}"#,
        ));
        m.apply(crate::engines::muse::muse_tool_flight(
            r#"{"payload_type":"task.lifecycle.started","payload":{"event":{"task_id":"t1"}}}"#,
        ));
        assert_eq!(m.labels(), "muse tool.shell t1");
        m.apply(crate::engines::muse::muse_tool_flight(
            r#"{"payload_type":"task.lifecycle.completed","payload":{"event":{"task_id":"t1"}}}"#,
        ));
        assert_eq!(m.count(), 0);
    }

    // (wave 27c, D1) a kick request carries an id written atomically; the member acknowledges with
    // `<kick>.ack` holding that id and the result; the id round-trips through the helpers.
    /// What a checked kill takes for the tree: a process older than its parent (the pid was given
    /// out again) is not listed at all; one whose start time nobody knows is listed without one, so
    /// it is never killed and the kill is not confirmed.
    #[test]
    fn the_tree_of_a_checked_kill_leaves_out_older_processes_and_marks_unknown_ones() {
        let at = |s: i64| chrono::DateTime::from_timestamp(1_700_000_000 + s, 0);
        let row = |pid, ppid, created| crate::liveness::proc::ScanProc {
            pid,
            ppid,
            name: "x".to_string(),
            created,
            command_line: String::new(),
        };
        // pids no system gives out (Windows: multiples of four; Linux: at most 4194304)
        let (root, child, old, below_old, unknown) =
            (9_000_001, 9_000_003, 9_000_005, 9_000_007, 9_000_009);
        let table = [
            row(root, 1, at(100)),
            row(child, root, at(101)),
            row(old, root, at(10)),
            row(below_old, old, at(200)),
            row(unknown, child, None),
        ];
        let held = |start| crate::bounded::StartedChild {
            pid: root,
            start,
            spawned_at: at(100).unwrap(),
            reaped_at: None,
        };
        let found = Found {
            listed: vec![(child, Listed::Gone), (unknown, Listed::StartUnread)],
            gone: vec![(child, at(101).unwrap())],
            tree: vec![],
            unknown: vec![(unknown, None)],
        };
        assert_eq!(descendant_tree(&table, &held(at(100))), found);
        // (F32-1 of release-0.2.23) nobody knows when the root started: on Windows everything below it is
        // in doubt, and the kill's record names it
        if cfg!(windows) {
            let found = descendant_tree(&table, &held(None));
            assert_eq!(found.unknown, [(child, at(101)), (unknown, None)]);
            assert_eq!(
                found.listed,
                [
                    (child, Listed::ParentUnknown),
                    (unknown, Listed::StartUnread)
                ]
            );
            assert!(found.gone.is_empty() && found.tree.is_empty());
        }
    }

    /// What a look after a checked kill reports: every process by its own start time. (F22-3 of
    /// release-0.2.23) 108 of the enumeration has ended, a doubtful process has its pid: it is reported,
    /// whatever the old entry says. (F22-2) One that cannot be read is never taken for gone.
    #[test]
    fn a_look_after_a_kill_asks_for_each_process_by_its_own_start_time() {
        let iso = |s: i64| {
            let at = chrono::DateTime::from_timestamp(s, 0).unwrap();
            at.format("%Y-%m-%dT%H:%M:%S.0000000Z").to_string()
        };
        let at = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap();
        let met = |pid, s| crate::bounded::InTree {
            pid,
            created: at(s),
            ended: false,
        };
        let found = Found {
            tree: vec![met(108, 1010), met(112, 1012)],
            unknown: vec![(116, None)],
            ..Found::default()
        };
        let stopped = crate::bounded::Stopped {
            tree: vec![met(112, 1012), met(120, 1020), met(124, 1024)],
            unknown: vec![(104, Some(at(2000))), (108, Some(at(2000))), (128, None)],
            finished: true,
            ..crate::bounded::Stopped::default()
        };
        let look = |now: &[(u32, String)]| {
            let asked = std::cell::RefCell::new(Vec::new());
            let left = left_of(&found, &stopped, |p| {
                asked.borrow_mut().push(p);
                now.iter().find(|n| n.0 == p).map(|n| n.1.clone())
            });
            // (F32-2) 108 and 112 are on both lists: one query each
            let mut asked = asked.into_inner();
            asked.sort_unstable();
            assert_eq!(asked, [104, 108, 112, 116, 120, 124, 128]);
            left
        };
        // (F32-3) 112 could not be read at first, its pid is another process's by now
        assert_eq!(look(&[(112, iso(2012))]), crate::bounded::Left::default());
        assert_eq!(look(&[]), crate::bounded::Left::default());
        let got = look(&[(104, iso(2000)), (108, iso(2000)), (112, iso(1012))]);
        assert_eq!(
            got,
            crate::bounded::Left {
                alive: vec![112],
                unread: vec![],
                unsure: vec![104, 108]
            }
        );
        let got = look(&[
            (108, String::new()),
            (116, iso(1)),
            (120, String::new()),
            (124, iso(3000)),
            (128, iso(2)),
        ]);
        assert_eq!(
            got,
            crate::bounded::Left {
                alive: vec![],
                unread: vec![108, 116, 120, 128],
                unsure: vec![]
            }
        );
    }

    /// (Wave 7, F30-2; wave 7b, F38-1) The caller's answer to `KillEvent::Before` reaches the
    /// killer: a record written nowhere (`KillRecord::Lost`) leaves the tree ALIVE - nothing is
    /// stopped, the root is a survivor, the kill is not confirmed and not done, with the why; a
    /// durable record leaves a clean kill confirmed.
    #[test]
    fn a_kill_whose_record_is_lost_does_not_kill_and_is_not_confirmed() {
        fn sleeper() -> Child {
            let mut cmd = if cfg!(windows) {
                let mut c = Command::new("ping");
                c.args(["-n", "60", "127.0.0.1"]);
                c
            } else {
                let mut c = Command::new("sleep");
                c.arg("60");
                c
            };
            cmd.stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("a sleeper")
        }
        let told = std::cell::Cell::new(0u32);
        let lost = |ev: KillEvent<'_>| match ev {
            KillEvent::Before { root, .. } => {
                told.set(root);
                KillRecord::Lost("disk full (test)".to_string())
            }
            KillEvent::After => KillRecord::NotDue,
        };
        let spawned_at = chrono::Utc::now();
        let mut child = sleeper();
        let root = child.id();
        let (survivors, check) = kill_tree_checked(&mut child, spawned_at, None, Some(&lost));
        assert_eq!(told.get(), root, "the hook heard the kill before it");
        let still = child.try_wait().ok().flatten().is_none();
        let _ = child.kill();
        let _ = child.wait();
        assert!(still, "no kill without a record: the tree is left alive");
        assert_eq!(survivors, vec![root], "the root is the evidence");
        assert!(!check.confirmed && check.not_killed, "{check:?}");
        assert_eq!(
            check.why,
            format!(
                "the kill record could not be written anywhere (disk full (test)): the reviewer tree (pid {root}) is left alive as the evidence; the task is refused until it is gone or recorded"
            )
        );
        let durable = |_: KillEvent<'_>| KillRecord::Durable { fallback: true };
        let spawned_at = chrono::Utc::now();
        let mut child = sleeper();
        let (_, check) = kill_tree_checked(&mut child, spawned_at, None, Some(&durable));
        assert!(check.confirmed, "{check:?}");
    }

    #[test]
    fn kick_request_and_ack_carry_the_request_id() {
        let dir = std::env::temp_dir().join(format!("c3-kick-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let kick = dir.join(".consult.kick-03");

        write_kick_atomic(&kick, "req-123").unwrap();
        assert_eq!(read_kick_id(&kick).as_deref(), Some("req-123"));

        // The member acknowledges (`stopped`) with the id read from the kick file, then removes it.
        confirm_kick(&kick, "stopped");
        assert!(
            !kick.exists(),
            "the kick file is removed on acknowledgement"
        );
        let ack = read_kick_ack(&kick_ack_path(&kick)).unwrap();
        assert_eq!(ack.result, "stopped");
        assert_eq!(ack.id, "req-123");

        // A `late` acknowledgement of a fresh request carries its own id.
        write_kick_atomic(&kick, "req-456").unwrap();
        confirm_kick(&kick, "late");
        let ack = read_kick_ack(&kick_ack_path(&kick)).unwrap();
        assert_eq!(ack.result, "late");
        assert_eq!(ack.id, "req-456");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (Wave 7c, F40-2) A kick whose kill did not happen (its record written nowhere: the check
    /// `not_killed`) is acknowledged `not killed` with the root left alive and why - never
    /// `stopped`; a kill that ran (confirmed or not) is acknowledged `stopped`.
    #[test]
    fn a_kick_whose_kill_did_not_happen_is_acknowledged_not_killed() {
        let dir = std::env::temp_dir().join(format!("c3-kick-nk-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let kick = dir.join(".consult.kick-02");
        let why = "the kill record could not be written anywhere (a; b): the reviewer tree (pid 4242) is left alive as the evidence; the task is refused until it is gone or recorded";
        let not_killed = c3_core::engine::KillCheck {
            root_pid: 4242,
            confirmed: false,
            why: why.to_string(),
            unverified: Vec::new(),
            not_killed: true,
        };
        write_kick_atomic(&kick, "req-nk").unwrap();
        acknowledge_taken_kick(&kick, Some(&not_killed));
        assert!(!kick.exists(), "the kick file is removed");
        let ack = read_kick_ack(&kick_ack_path(&kick)).unwrap();
        assert_eq!(
            ack,
            KickAck {
                result: KICK_NOT_KILLED.to_string(),
                id: "req-nk".to_string(),
                root: 4242,
                reason: why.to_string(),
            }
        );
        for check in [
            Some(c3_core::engine::KillCheck::confirmed(4243)),
            Some(c3_core::engine::KillCheck {
                root_pid: 4244,
                confirmed: false,
                why: "the table was not read".to_string(),
                unverified: vec![4245],
                not_killed: false,
            }),
            None,
        ] {
            write_kick_atomic(&kick, "req-st").unwrap();
            acknowledge_taken_kick(&kick, check.as_ref());
            let ack = read_kick_ack(&kick_ack_path(&kick)).unwrap();
            assert_eq!((ack.result.as_str(), ack.root), ("stopped", 0), "{check:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------ (C3, qwen) the stream guard

    fn stream_guard_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "c3-sguard-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A child that writes `text` (its own line ends only) to stdout, then lives `live_secs`.
    fn stream_guard_child(dir: &Path, text: &str, live_secs: u32) -> (String, Vec<String>) {
        if cfg!(windows) {
            let script = dir.join("child.ps1");
            let quoted = text.replace('\'', "''");
            std::fs::write(
                &script,
                format!(
                    "[Console]::Out.Write('{quoted}'.Replace('|', \"`n\"))\r\n[Console]::Out.Flush()\r\nStart-Sleep -Seconds {live_secs}\r\nexit 0\r\n"
                ),
            )
            .unwrap();
            (
                "powershell".to_string(),
                vec![
                    "-NoProfile".to_string(),
                    "-NonInteractive".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-File".to_string(),
                    script.to_string_lossy().to_string(),
                ],
            )
        } else {
            let script = dir.join("child.sh");
            let quoted = text.replace('\'', "'\\''").replace('|', "\n");
            std::fs::write(
                &script,
                format!("printf '%s' '{quoted}'\nsleep {live_secs}\nexit 0\n"),
            )
            .unwrap();
            ("sh".to_string(), vec![script.to_string_lossy().to_string()])
        }
    }

    /// Run the child under a stream guard that refuses every line holding `BAD` and records what it
    /// was told (`(line, cut)`).
    fn stream_guarded(
        dir: &Path,
        launcher: &str,
        argv: &[String],
        timeout_secs: u64,
    ) -> (TurnResult, Vec<(String, bool)>) {
        let mut told: Vec<(String, bool)> = Vec::new();
        let mut g = |l: &str, cut: bool| {
            told.push((l.to_string(), cut));
            l.contains("BAD").then(|| format!("refused: {l}"))
        };
        let r = run_turn_guarded(
            &SpawnRequest {
                launcher,
                argv,
                cwd: dir,
                prompt_delivery: PromptDelivery::Stdin,
                stdin_text: "",
                events_path: &dir.join("events.jsonl"),
                stderr_path: &dir.join("stderr.txt"),
                timeout: Duration::from_secs(timeout_secs),
                stall_sec: 0,
                kick_path: None,
                tool_flight: None,
                on_running: None,
                on_kill: None,
                env: None,
                crt_quote: false,
                extra_env: &[],
                budget: None,
            },
            &mut g,
        );
        (r, told)
    }

    /// (@661, @931) A helper whose parent had ended before the stop has no lineage left to the turn, only
    /// its mark: it is named, not stopped, and the kill is not confirmed.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stop_names_the_orphan_that_still_carries_the_turns_mark() {
        let dir = stream_guard_dir("orphan");
        let stub = dir.join("orphan.sh");
        let script = "(setsid sleep 60 >/dev/null 2>&1 </dev/null &)\nexec sleep 60";
        std::fs::write(&stub, script).unwrap();
        let argv = [stub.display().to_string()];
        let (r, _) = stream_guarded(&dir, "sh", &argv, 2);
        assert_eq!(r.stop, TurnStop::Timeout, "{r:?}");
        let check = r.kill.clone().expect("a kill check");
        let [orphan] = check.unverified[..] else {
            panic!("one orphan: {r:?}");
        };
        crate::liveness::proc::terminate_pid(orphan);
        assert!(!check.confirmed && r.survivors.is_empty(), "{r:?}");
        let why = format!("pid {orphan} (sleep) still carries this turn's mark");
        assert!(check.why.starts_with(&why), "{}", check.why);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (C3, qwen, F03-2) An over-long line reaches the guard as its first 1 MiB with `cut` true,
    /// once; the lines after it are whole again.
    #[test]
    fn the_stream_guard_is_told_an_over_long_line_as_a_cut_head() {
        let dir = stream_guard_dir("cut");
        let path = dir.join("events.jsonl");
        let blob = "y".repeat(STREAM_CARRY_CAP + 10);
        std::fs::write(&path, format!("first\n{blob}")).unwrap();
        let (mut off, mut carry, mut disc) = (0u64, Vec::new(), false);
        let a = read_guard_lines(&path, &mut off, &mut carry, &mut disc);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], ("first".to_string(), false));
        assert!(a[1].1, "the head is marked cut");
        assert_eq!(a[1].0.len(), STREAM_CARRY_CAP);
        assert!(disc);
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        f.write_all(b"yyyy\nnext\n").unwrap();
        drop(f);
        let b = read_guard_lines(&path, &mut off, &mut carry, &mut disc);
        assert_eq!(b, vec![("next".to_string(), false)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (C3, qwen, F03-2) A line the child wrote but never ended is still judged once the turn
    /// ends - here by a timeout kill: the refusal wins over the timeout, and the kill's check stays
    /// on the result (the kill ran).
    #[test]
    fn a_guard_refusal_after_a_timeout_kill_wins_and_keeps_the_kill() {
        let dir = stream_guard_dir("timeout");
        let (launcher, argv) = stream_guard_child(&dir, "good|BAD unfinished", 60);
        let (r, told) = stream_guarded(&dir, &launcher, &argv, 6);
        assert_eq!(r.stop, TurnStop::Guard, "{r:?}");
        assert_eq!(r.guard.as_deref(), Some("refused: BAD unfinished"));
        assert!(r.kill.is_some(), "the timeout's kill check is kept");
        assert!(told.contains(&("good".to_string(), false)), "{told:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (C3, qwen, F03-2) A refused line a child wrote just before its own exit is a guard stop
    /// whether a poll caught it live (a kill) or only the pass after the exit did (no kill: then no
    /// kill check is claimed).
    #[test]
    fn a_refused_line_written_just_before_the_exit_is_a_guard_stop() {
        let dir = stream_guard_dir("exit");
        let (launcher, argv) = stream_guard_child(&dir, "good|BAD|", 0);
        let (r, _) = stream_guarded(&dir, &launcher, &argv, 60);
        assert_eq!(r.stop, TurnStop::Guard, "{r:?}");
        assert_eq!(r.guard.as_deref(), Some("refused: BAD"));
        if r.kill.is_none() {
            assert!(r.exit_code.is_some() && r.survivors.is_empty(), "{r:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (C3, qwen) A timeout whose stream the guard accepts stays a timeout.
    #[test]
    fn a_timeout_the_guard_accepts_stays_a_timeout() {
        let dir = stream_guard_dir("plain");
        let (launcher, argv) = stream_guard_child(&dir, "good|still good", 60);
        let (r, told) = stream_guarded(&dir, &launcher, &argv, 6);
        assert_eq!(r.stop, TurnStop::Timeout, "{r:?}");
        assert!(r.guard.is_none() && r.kill.is_some());
        assert!(
            told.contains(&("still good".to_string(), false)),
            "the unfinished last line is judged at the end: {told:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
