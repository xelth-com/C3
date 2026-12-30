//! The `vibe` engine adapter: run one Mistral Vibe CLI turn
//! (`vibe --prompt-file <path> --output streaming --output-dir <dir> ...`) and turn its NDJSON
//! stream + `export.json` into an [`AttemptOutcome`].
//!
//! The base argv is built by [`c3_core::engine::SubprocessEngine`] (`plan_vibe`); this runtime
//! adapter creates a temporary `--output-dir` per turn so Vibe writes `export.json` (with
//! cumulative token usage, `session_id`, `outcome`, `stop_reason`, and `error`), runs the child
//! inside the run's throwaway git worktree ([`super::kimi::is_throwaway_worktree`]), parses the
//! stream and export, and cleans up the temp export directory on every exit path.
//!
//! (0.2.16) Read-only is an ALLOW list, measured on Vibe 3.2.1: the argv names the only tool
//! (`--enabled-tools read_file`, `--approval-policy ask`, no `--trust`), and the child gets its
//! environment from [`vibe_child_env`] (the shared system allow list plus `MISTRAL_API_KEY` and
//! `VIBE_HOME` - no other vendor's credential, no other inherited `VIBE_*` setting) with
//! [`vibe_forced_env`] on top (MCP, connectors, sub-agents and background processes off, reads
//! outside the worktree denied). `tree_check` still fails any modification to the worktree or
//! `.collab`.
//!
//! The stream parser takes only COMMITTED assistant messages of the main session as the answer
//! (one entry per id, the last version winning), counts as tool calls only the calls that read the
//! repository, and splits the answer at the first sighting of the last COMPLETED READ, so a late
//! status update of a known call never clears it, and neither does a refused call or Vibe's own
//! bookkeeping after the final message.

use std::path::{Path, PathBuf};

use c3_core::engine::{
    AttemptOutcome, Capabilities, ConversationId, ConversationTrust, Engine, EngineError,
    EngineKind, LaunchPlan, Mode, RawReply, Reply, Request, StructuredReply, SubprocessEngine,
    TurnKind, TurnRequest,
};
use c3_core::health::{convert_from_provider_error_text, provider_failure_class};
use c3_core::ledger::Usage;
use serde_json::Value;

use super::codex::TurnFiles;
use super::kimi::is_throwaway_worktree;
use super::stream::{last_record_line, skipped_warning, stream_line, stream_lines, StreamLine};
use super::subprocess::{run_turn, SpawnRequest, ToolFlight};

/// The runtime `vibe` engine: the resolved launcher, the throwaway working directory, and the
/// per-turn stream files. `plan`/`capabilities` delegate to [`SubprocessEngine`].
#[derive(Clone)]
pub struct VibeEngine {
    pub launcher: String,
    /// The run's throwaway worktree (a linked worktree with a `.git` file); never the live checkout.
    pub cwd: PathBuf,
    /// The primary turn's streams.
    pub primary: TurnFiles,
    /// The secondary turn's streams (format repair / timeout continuation / read-insist).
    pub secondary: TurnFiles,
    /// The stall cut in seconds for the PRIMARY turn (`0` = off).
    pub stall_sec: i64,
    /// The consultation purpose (`acceptance`, `framing`, ...).
    pub purpose: String,
    /// The operator's kick file for the PRIMARY turn (`None` = no kick watch).
    pub kick_path: Option<PathBuf>,
    /// Called once per turn, right after the child spawns and before it is waited on.
    pub on_running: Option<std::sync::Arc<crate::engines::subprocess::OnRunning>>,
    /// Told around every tree kill of a turn (`SpawnRequest::on_kill`).
    pub on_kill: Option<super::subprocess::KillHook>,
}

/// The variables a vibe child inherits besides the shared system allow list
/// ([`c3_core::claude::child_env_name_allowed`]): its own credential, and (0.2.16, F02-3) the one
/// Vibe setting that says where its sign-in lives, `VIBE_HOME`. No other `VIBE_*` variable is
/// passed: each is a config layer above the user's and the project's (a config tree with plugins,
/// MCP servers or hooks, a tool list), so an inherited one could widen the reviewer; the settings
/// [`vibe_forced_env`] fixes are set on top, as before.
pub const VIBE_CHILD_ENV_NAMES: [&str; 2] = ["MISTRAL_API_KEY", "VIBE_HOME"];

/// (0.2.16) Whether a variable of this process reaches a vibe child: the claude engine's allow
/// list of system variables (`PATH`, `SystemRoot`, `USERPROFILE`, `APPDATA`, the proxy and CA
/// settings, ...), [`VIBE_CHILD_ENV_NAMES`], and (test mode only) the test pass prefix.
/// Everything else - other vendors' API keys, tokens, `GIT_ASKPASS`, (F02-3) every other `VIBE_*`
/// variable - stays out.
pub fn vibe_child_env_name_allowed(name: &str, pass_prefix: &str) -> bool {
    c3_core::claude::child_env_name_allowed(name, "subscription", pass_prefix)
        || VIBE_CHILD_ENV_NAMES
            .iter()
            .any(|n| n.eq_ignore_ascii_case(name))
}

/// The WHOLE environment of a vibe child over the parent's variables `vars` (an allow list, like
/// the claude engine's: the inherited environment is replaced, never scrubbed), marked as a C3
/// child. No value is ever logged.
pub fn vibe_child_env_from(vars: &[(String, String)], pass_prefix: &str) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = vars
        .iter()
        .filter(|(k, _)| {
            !k.is_empty()
                && !k.contains('=')
                && !k.eq_ignore_ascii_case(super::C3_CHILD_ENV)
                && vibe_child_env_name_allowed(k, pass_prefix)
        })
        .cloned()
        .collect();
    env.push((super::C3_CHILD_ENV.to_string(), "1".to_string()));
    env
}

/// [`vibe_child_env_from`] over this process's environment (the variables with a Unicode name and
/// value) and the test pass prefix `CODEX_CONSULT_TEST_CHILD_ENV_PASS` (test mode only).
pub fn vibe_child_env() -> Vec<(String, String)> {
    let vars: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let pass = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_CHILD_ENV_PASS")
        .map(|v| c3_core::claude::valid_pass_prefix(&v))
        .unwrap_or_default();
    vibe_child_env_from(&vars, &pass)
}

/// (0.2.16) The Vibe settings every reviewer child gets, applied AFTER the host-marker scrub
/// (`SpawnRequest::extra_env`), so an inherited `VIBE_*` value of the same name never wins. Vibe
/// reads `VIBE_<SETTING>` as a config layer above the user's and the project's. Measured on Vibe
/// 3.2.1: `VIBE_ENABLE_MCP=false` stops every MCP server - a user-scope plugin's (`c3 mcp`) and a
/// project's - and `VIBE_ENABLE_CONNECTORS=false` the built-in web-search connector, both of
/// which `run_typescript` offers otherwise; sub-agents and background processes go too, a read
/// outside the worktree is refused, the per-call resolver is never bypassed, and the enabled
/// tools are [`SubprocessEngine::VIBE_ENABLED_TOOLS`] here as in the argv (whichever layer Vibe
/// ranks higher).
pub fn vibe_forced_env() -> Vec<(String, String)> {
    let tools = serde_json::to_string(&SubprocessEngine::VIBE_ENABLED_TOOLS)
        .unwrap_or_else(|_| "[]".into());
    [
        ("VIBE_ENABLE_MCP", "false"),
        ("VIBE_ENABLE_CONNECTORS", "false"),
        ("VIBE_ENABLE_SUBAGENTS", "false"),
        ("VIBE_ENABLE_BACKGROUND_PROCESSES", "false"),
        ("VIBE_OUTSIDE_WORKDIR", "deny"),
        ("VIBE_BYPASS_TOOL_PERMISSIONS", "false"),
        ("VIBE_ENABLED_TOOLS", tools.as_str()),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// (W2a-6) A tool call's terminal states: it ran (`completed`), failed or was denied (`failed`),
/// or never ran (`cancelled`, `skipped`).
fn effect_closed(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "cancelled" | "skipped")
}

fn effect_status(obj: &Value) -> &str {
    obj.get("state")
        .and_then(|s| s.get("status"))
        .and_then(|s| s.as_str())
        .unwrap_or("")
}

/// The effect's tool name (`detail.toolName`, else its `title`; `""` when it names none).
fn effect_name(obj: &Value) -> &str {
    obj.get("detail")
        .and_then(|d| d.get("toolName"))
        .and_then(|n| n.as_str())
        .or_else(|| obj.get("title").and_then(|n| n.as_str()))
        .unwrap_or("")
}

/// The effect's kind (`detail.kind`: `file_read`, `shell`, `tool`, `todo`, ...; `""` when absent).
fn effect_kind(obj: &Value) -> &str {
    obj.get("detail")
        .and_then(|d| d.get("kind"))
        .and_then(|k| k.as_str())
        .unwrap_or("")
}

/// What a field of an error record says: a string that is not blank, or a structured value that is
/// not empty, as its JSON. `None`: nothing (absent is the caller's, `null`, `""`, `{}`, `[]`).
fn error_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => (!s.trim().is_empty()).then(|| s.trim().to_string()),
        Value::Object(o) if o.is_empty() => None,
        Value::Array(a) if a.is_empty() => None,
        other => Some(other.to_string()),
    }
}

/// (W2a-4) Whether an effect is a call that READ the repository: a file read (`read_file`, which
/// also lists a directory), a file search or a shell command - and only one that COMPLETED. Vibe's
/// own bookkeeping (tool-function discovery, a todo list, a sub-agent, a scratchpad) and a denied,
/// failed, cancelled or skipped call read nothing. The tool name decides only where the effect
/// names no kind (an older Vibe).
fn effect_reads(kind: &str, name: &str, status: &str) -> bool {
    if status != "completed" {
        return false;
    }
    if !kind.is_empty() {
        return matches!(kind, "file_read" | "file_search" | "shell");
    }
    let base = name.strip_prefix("file_system.").unwrap_or(name);
    matches!(
        base,
        "read_file" | "grep" | "glob" | "bash" | "powershell" | "git_bash"
    )
}

/// One vibe `--output streaming` NDJSON line's effect on the tool calls in flight: an `effect`
/// line in a non-terminal state opens a tool call (`vibe:<id>`), and a terminal one (`completed`,
/// `failed`, `cancelled`, `skipped`) closes it.
pub fn vibe_tool_flight(line: &str) -> ToolFlight {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return ToolFlight::None,
    };
    if v.get("type").and_then(|t| t.as_str()) != Some("effect") {
        return ToolFlight::None;
    }
    let id = v.get("toolCallId").and_then(|t| t.as_str()).unwrap_or("");
    let status = effect_status(&v);
    if effect_closed(status) {
        ToolFlight::Close {
            key: if id.is_empty() {
                String::new()
            } else {
                format!("vibe:{id}")
            },
            fallback_prefix: "vibe:".into(),
        }
    } else {
        let name = match effect_name(&v) {
            "" => "tool",
            n => n,
        };
        if id.is_empty() {
            ToolFlight::Open {
                key: format!("vibe:anon:{name}#"),
                label: format!("vibe {name}"),
            }
        } else {
            ToolFlight::Open {
                key: format!("vibe:{id}"),
                label: format!("vibe {name} {id}"),
            }
        }
    }
}

struct TempOutputDir(PathBuf);

impl TempOutputDir {
    fn create() -> std::io::Result<Self> {
        let dir =
            std::env::temp_dir().join(format!("c3-vibe-out-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempOutputDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl VibeEngine {
    fn inner(&self) -> SubprocessEngine {
        SubprocessEngine::new(EngineKind::Vibe)
    }

    fn files_for(&self, kind: TurnKind) -> &TurnFiles {
        match kind {
            TurnKind::Primary => &self.primary,
            _ => &self.secondary,
        }
    }

    fn run_argv(&self, turn: &TurnRequest) -> Result<Vec<String>, EngineError> {
        match self.inner().plan(&turn.request)? {
            LaunchPlan::Subprocess(a) => Ok(a.args),
            LaunchPlan::Http(_) => Err(EngineError::MissingField("subprocess argv")),
        }
    }

    fn expect_thread(turn: &TurnRequest) -> String {
        match &turn.request.mode {
            Mode::Resume { thread, .. } => thread.clone(),
            _ => String::new(),
        }
    }

    /// Run one turn and return the outcome plus the parsed detail.
    pub fn run_detailed(&self, turn: &TurnRequest) -> Result<VibeRun, EngineError> {
        let mut args = self.run_argv(turn)?;
        if !is_throwaway_worktree(&self.cwd) {
            return Ok(VibeRun {
                outcome: AttemptOutcome::ProviderFailure {
                    failure: c3_core::ledger::ProviderFailure {
                        class: "capability".into(),
                        code: String::new(),
                        message: format!(
                            "vibe runs only in a throwaway worktree, and {} is not one; refusing to launch",
                            self.cwd.display()
                        ),
                        ..Default::default()
                    },
                    exit_code: None,
                },
                turn: VibeTurn::default(),
            });
        }
        let out_dir = TempOutputDir::create().map_err(|e| {
            EngineError::Precheck(format!(
                "could not create temporary vibe output directory: {e}"
            ))
        })?;
        args.push("--output-dir".into());
        args.push(out_dir.path().to_string_lossy().into_owned());

        let files = self.files_for(turn.kind);
        let timeout = std::time::Duration::from_secs_f64(turn.request.timeout_sec.max(0.0));
        let is_primary = matches!(turn.kind, TurnKind::Primary);
        let td = |l: &str| vibe_tool_flight(l);
        // (0.2.16, W2a-1/W1-1) an allow-listed environment, never the coordinator's: no
        // other vendor's credential, and the forced Vibe settings applied after the marker scrub.
        let child_env = vibe_child_env();
        let forced_env = vibe_forced_env();
        let spawn = SpawnRequest {
            launcher: &self.launcher,
            argv: &args,
            cwd: &self.cwd,
            prompt_delivery: self.inner().capabilities().prompt_delivery,
            stdin_text: "",
            events_path: &files.events,
            stderr_path: &files.stderr,
            timeout,
            stall_sec: if is_primary { self.stall_sec } else { 0 },
            kick_path: self.kick_path.as_deref(),
            tool_flight: Some(&td),
            on_running: self
                .on_running
                .as_ref()
                .map(|a| a.as_ref() as &dyn Fn(u32, String, chrono::DateTime<chrono::Utc>)),
            on_kill: self.on_kill.as_ref().map(|a| {
                a.as_ref()
                    as &dyn Fn(super::subprocess::KillEvent<'_>) -> super::subprocess::KillRecord
            }),
            env: Some(child_env.as_slice()),
            crt_quote: true,
            extra_env: &forced_env,
            budget: None,
        };
        let result = run_turn(&spawn);

        if !result.started {
            return Ok(VibeRun {
                outcome: AttemptOutcome::LaunchFailed {
                    child_exists: false,
                    message: result
                        .error
                        .unwrap_or_else(|| "the vibe process did not start".into()),
                },
                turn: VibeTurn::default(),
            });
        }

        let events_text = read_text(&files.events);
        let export = read_vibe_export(&out_dir.path().join("export.json"));
        use super::subprocess::TurnStop;
        let killed = !matches!(result.stop, TurnStop::Exited);
        let allow_partial = killed || result.exit_code != Some(0);
        let events = read_vibe_events(&events_text, allow_partial);

        if killed {
            let sid = pick_session(&events.session, export.as_ref());
            let conversation = if is_uuid(&sid) {
                ConversationTrust::Candidate(ConversationId(sid))
            } else {
                ConversationTrust::None
            };
            let partial = vibe_salvage(&events_text);
            let survivors = result.survivors.clone();
            let kill = result.kill.clone();
            let wall_seconds = result.wall_seconds;
            let outcome = match result.stop {
                TurnStop::Stall => AttemptOutcome::Stopped {
                    kind: c3_core::engine::StopKind::Stall {
                        silent_seconds: result.silent_seconds,
                        tool_open_seconds: result.tool_open_seconds,
                        open_tools: result.open_tools.clone(),
                        last_event: result.last_event.clone(),
                    },
                    partial,
                    survivors,
                    conversation,
                    kill: kill.clone(),
                    wall_seconds,
                },
                TurnStop::Kick => AttemptOutcome::Stopped {
                    kind: c3_core::engine::StopKind::Kick,
                    partial,
                    survivors,
                    conversation,
                    kill: kill.clone(),
                    wall_seconds,
                },
                _ => AttemptOutcome::TimedOut {
                    partial,
                    survivors,
                    conversation,
                    kill: kill.clone(),
                    wall_seconds,
                },
            };
            return Ok(VibeRun {
                outcome,
                turn: VibeTurn::default(),
            });
        }

        let exit_code = result.exit_code.unwrap_or(-1);
        let expect_thread = Self::expect_thread(turn);
        let mut t = vibe_turn_outcome(
            &events,
            export.as_ref(),
            exit_code,
            &result.stderr,
            &expect_thread,
        );
        t.wall_seconds = result.wall_seconds;
        if is_primary && t.ok {
            if let Some((why, class)) = vibe_review_tool_guard(&self.purpose, events.tool_calls) {
                fail(&mut t, &why, &class, &[]);
                t.review_guard_fired = true;
            }
        }
        let usage = export.and_then(|e| e.usage);
        let outcome = to_outcome(&t, usage, files, result.wall_seconds, exit_code);
        Ok(VibeRun { outcome, turn: t })
    }
}

/// One turn's outcome plus its parsed detail.
#[derive(Debug, Clone)]
pub struct VibeRun {
    pub outcome: AttemptOutcome,
    pub turn: VibeTurn,
}

fn to_outcome(
    t: &VibeTurn,
    usage: Option<Usage>,
    files: &TurnFiles,
    wall_seconds: f64,
    exit_code: i32,
) -> AttemptOutcome {
    if t.ok {
        let conversation = if t.thread.is_empty() {
            ConversationTrust::None
        } else {
            ConversationTrust::Verified(ConversationId(t.thread.clone()))
        };
        return AttemptOutcome::Completed(Reply {
            raw_text: t.reply.clone(),
            structured: parse_structured(&t.reply),
            events_path: files.events.clone(),
            usage,
            wall_seconds,
            conversation,
        });
    }
    let primary = t
        .texts
        .first()
        .cloned()
        .unwrap_or_else(|| t.outcome.clone());
    let (code, message) = convert_from_provider_error_text(&primary);
    let class = if !t.class.is_empty() {
        t.class.clone()
    } else {
        provider_failure_class(&message)
    };
    AttemptOutcome::ProviderFailure {
        failure: c3_core::ledger::ProviderFailure {
            class,
            code,
            message,
            ..Default::default()
        },
        exit_code: Some(exit_code),
    }
}

impl Engine for VibeEngine {
    fn capabilities(&self) -> Capabilities {
        self.inner().capabilities()
    }

    fn plan(&self, request: &Request) -> Result<LaunchPlan, EngineError> {
        self.inner().plan(request)
    }

    fn precheck(&self, _turn: &TurnRequest) -> Result<(), EngineError> {
        Ok(())
    }

    fn run(&self, turn: &TurnRequest) -> Result<AttemptOutcome, EngineError> {
        self.run_detailed(turn).map(|r| r.outcome)
    }

    fn continue_turn(&self, turn: &TurnRequest) -> Result<AttemptOutcome, EngineError> {
        self.run_detailed(turn).map(|r| r.outcome)
    }
}

// --------------------------------------------------------------------------- event & export parsing

const UUID_RE: &str =
    r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$";

pub fn is_uuid(s: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(UUID_RE).unwrap())
        .is_match(s)
}

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

fn assistant_content_text(obj: &Value) -> String {
    match obj.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => {
            let mut out = String::new();
            for item in items {
                let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "text" || kind.is_empty() {
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                        out.push_str(t);
                    }
                }
            }
            out
        }
        _ => String::new(),
    }
}

/// The normalized record of one `vibe --output streaming` NDJSON stream.
#[derive(Debug, Clone, Default)]
pub struct VibeEvents {
    pub records: usize,
    /// (W2a-4) The tool calls that READ the repository: distinct calls of the main session that
    /// completed as a file read, file search or shell command (see `effect_reads`). Denied,
    /// failed, cancelled and skipped calls and Vibe's own bookkeeping are not counted.
    pub tool_calls: usize,
    /// Every distinct tool call of the main session, whatever its kind or state.
    pub effects: usize,
    /// Why the stream is malformed (`''` when well-formed).
    pub malformed: String,
    /// Lines of the stream that are not the engine's records (a log line the vendor CLI printed into
    /// it), skipped; the first one's number (1-based), 0 for none.
    pub skipped: usize,
    pub first_skipped: usize,
    /// The committed assistant text of the main session across the whole stream.
    pub text: String,
    /// The committed assistant text after the first sighting of the last COMPLETED READ (all of
    /// it when there was none); in a cut stream, after a call still in flight too (F02-4).
    pub final_text: String,
    /// The main session's `sessionId` (the first one in the stream; `''` when none).
    pub session: String,
    /// Any in-stream error text.
    pub error: String,
    /// `error` is C3's own general text: an error record was seen that says nothing, so whatever the
    /// export or stderr names is the better cause.
    pub error_silent: bool,
    /// Why the stream alone does not show a WORKER's turn finished, `''` when it does: the last thing
    /// the main session did has to be a committed message, with no call in flight.
    pub unfinished: String,
}

impl VibeEvents {
    /// What an error record said, `''` when none did.
    fn said(&self) -> &str {
        if self.error_silent {
            ""
        } else {
            &self.error
        }
    }

    /// The answer of the turn: the committed text after the last completed read, all of the text
    /// when the turn made no call. Blank: the turn produced none (F35-1 of release-0.2.24). A worker's
    /// verdict has a rule of its own ([`vibe_worker_verdict`]).
    pub fn answer(&self) -> &str {
        if self.effects > 0 {
            &self.final_text
        } else {
            &self.text
        }
    }
}

/// One entry of the main session, at the place it was FIRST seen.
#[derive(Debug, Clone)]
enum VibeItem {
    /// An assistant message: its latest text, and whether its latest version is settled and kept.
    Message { text: String, keep: bool },
    /// A tool call: its latest state, kind and name.
    Effect {
        status: String,
        kind: String,
        name: String,
    },
}

/// (W2a-3) Whether an assistant message entry is kept for the answer: a settled entry Vibe
/// COMMITTED. An entry that Vibe `discarded` (a retried or abandoned generation) or that is still
/// generating (`generationStatus` other than `completed`) is not. An entry that carries neither
/// field (an older Vibe, which does not settle entries) counts as settled.
fn message_kept(obj: &Value) -> bool {
    let committed = match obj.get("outcome") {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s == "committed",
        Some(o) => o.get("type").and_then(|t| t.as_str()) == Some("committed"),
    };
    let settled = match obj.get("generationStatus") {
        None | Some(Value::Null) => true,
        Some(s) => s.as_str() == Some("completed"),
    };
    committed && settled
}

/// The one pass over a vibe stream that every reader shares ([`read_vibe_events`], the salvage
/// readers): the record plus the main session's entries in first-seen order. An entry seen again
/// (the same message `id`; the same effect `id` or `toolCallId`) is updated IN PLACE - the last
/// version wins and it keeps its place, so a late status update of a tool call neither counts
/// again nor moves the split of the answer (W2a-5). A message or effect of another session (a
/// sub-agent's) is not the reviewer's own.
fn parse_vibe_stream(events_text: &str, allow_partial_last: bool) -> (VibeEvents, Vec<VibeItem>) {
    use std::collections::{HashMap, VecDeque};
    let mut r = VibeEvents::default();
    let mut items: Vec<VibeItem> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    // effects with neither `id` nor `toolCallId` that are still open (a terminal one closes the
    // oldest)
    let mut open_anon: VecDeque<usize> = VecDeque::new();
    // an `error` record that said nothing was seen (F41-1)
    let mut silent_error = false;
    // the record each entry of `items` last did something in: first seen, a message written, a call
    // that came to its end (a later update of a closed call is none)
    let mut acted: Vec<usize> = Vec::new();
    let lines = stream_lines(events_text);
    let last_idx = last_record_line(&lines);
    let mut last_damage: Option<usize> = None;

    for (i, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let obj: Value = match stream_line(t) {
            StreamLine::Record(v) => v,
            StreamLine::Foreign => {
                r.skipped += 1;
                if r.first_skipped == 0 {
                    r.first_skipped = i + 1;
                }
                continue;
            }
            StreamLine::Damaged => {
                let is_last = Some(i) == last_idx;
                last_damage = Some(i);
                if (!is_last || !allow_partial_last) && r.malformed.is_empty() {
                    r.malformed = format!("line {} is not a JSON object", i + 1);
                }
                continue;
            }
        };
        r.records += 1;
        let sid = obj.get("sessionId").and_then(|v| v.as_str()).unwrap_or("");
        if r.session.is_empty() && !sid.is_empty() {
            r.session = sid.to_string();
        }
        let foreign = !sid.is_empty() && sid != r.session;
        let id = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "effect" if !foreign => {
                let status = effect_status(&obj).to_string();
                let kind = effect_kind(&obj).to_string();
                let name = effect_name(&obj).to_string();
                let call = obj.get("toolCallId").and_then(|v| v.as_str()).unwrap_or("");
                let keys: Vec<String> = [("effect:", id), ("call:", call)]
                    .iter()
                    .filter(|(_, k)| !k.is_empty())
                    .map(|(p, k)| format!("{p}{k}"))
                    .collect();
                let known = keys
                    .iter()
                    .find_map(|k| by_key.get(k).copied())
                    .or_else(|| {
                        if keys.is_empty() && effect_closed(&status) {
                            open_anon.pop_front()
                        } else {
                            None
                        }
                    });
                let at = match known {
                    Some(at) => {
                        if let VibeItem::Effect {
                            status: s,
                            kind: k,
                            name: n,
                        } = &mut items[at]
                        {
                            if !effect_closed(s) && effect_closed(&status) {
                                acted[at] = i;
                            }
                            *s = status;
                            if !kind.is_empty() {
                                *k = kind;
                            }
                            if !name.is_empty() {
                                *n = name;
                            }
                        }
                        at
                    }
                    None => {
                        let open = !effect_closed(&status);
                        items.push(VibeItem::Effect { status, kind, name });
                        acted.push(i);
                        let at = items.len() - 1;
                        if keys.is_empty() && open {
                            open_anon.push_back(at);
                        }
                        at
                    }
                };
                for k in keys {
                    by_key.entry(k).or_insert(at);
                }
            }
            "message" if !foreign => {
                if obj.get("role").and_then(|v| v.as_str()) != Some("assistant") {
                    continue;
                }
                let text = assistant_content_text(&obj);
                let keep = message_kept(&obj);
                let key = format!("message:{id}");
                match by_key.get(&key).copied().filter(|_| !id.is_empty()) {
                    Some(at) => {
                        items[at] = VibeItem::Message { text, keep };
                        acted[at] = i;
                    }
                    None => {
                        items.push(VibeItem::Message { text, keep });
                        acted.push(i);
                        if !id.is_empty() {
                            by_key.insert(key, items.len() - 1);
                        }
                    }
                }
            }
            "effect" | "message" => {}
            "error" => {
                // (F38-1 of release-0.2.24) an error record is an error whatever its fields hold: the
                // first of them that says something. (F41-1) One that says nothing does not hide the
                // cause a later record names: the general text is set after the pass
                if r.error.is_empty() {
                    match ["message", "error", "content"]
                        .iter()
                        .filter_map(|k| obj.get(*k))
                        .find_map(error_text)
                    {
                        Some(says) => r.error = says,
                        None => silent_error = true,
                    }
                }
            }
            _ => {
                // a text that is not blank or a structured value that is not empty; a flag or a number
                // is no error
                let error = obj.get("error").filter(|e| e.is_string() || e.is_object());
                if let Some(says) = error.and_then(error_text).filter(|_| r.error.is_empty()) {
                    r.error = says;
                }
            }
        }
    }
    if r.error.is_empty() && silent_error {
        r.error = "the vibe stream holds an error record".to_string();
        r.error_silent = true;
    }
    r.unfinished = unfinished(&items, &acted, last_damage);
    // (0.2.16, F02-4) The answer is the committed text after the last COMPLETED READ: a denied,
    // failed, cancelled or skipped call, or Vibe's own bookkeeping (a todo, a tool discovery), after
    // the final message read nothing, so it does not void the answer. A call keeps the place it was
    // first seen at (W2a-5). In a cut stream (a killed turn, its salvage) a call still in flight
    // splits it too: the text before it was written before its result came.
    let split_at = items.iter().rposition(|it| match it {
        VibeItem::Effect { status, kind, name } => {
            effect_reads(kind, name, status) || (allow_partial_last && !effect_closed(status))
        }
        VibeItem::Message { .. } => false,
    });
    for (at, it) in items.iter().enumerate() {
        match it {
            VibeItem::Effect { status, kind, name } => {
                r.effects += 1;
                if effect_reads(kind, name, status) {
                    r.tool_calls += 1;
                }
            }
            VibeItem::Message { text, keep: true } => {
                r.text.push_str(text);
                if split_at.is_none_or(|l| at > l) {
                    r.final_text.push_str(text);
                }
            }
            VibeItem::Message { .. } => {}
        }
    }
    (r, items)
}

/// Why a stream does not end as a worker's finished turn does (`acted`: the record each of `items`
/// last did something in), `''` when it does. A call that did nothing - failed, denied, cancelled,
/// skipped - or only kept the todo list after the last message does not count against it. A damaged line
/// after that message does: nobody knows what it held.
fn unfinished(items: &[VibeItem], acted: &[usize], last_damage: Option<usize>) -> String {
    let in_flight = items
        .iter()
        .any(|it| matches!(it, VibeItem::Effect { status, .. } if !effect_closed(status)));
    let last_of = |want: &dyn Fn(&VibeItem) -> bool| {
        let hits = items.iter().zip(acted).filter(|(it, _)| want(it));
        hits.map(|(_, at)| *at).max()
    };
    let committed = last_of(
        &|it| matches!(it, VibeItem::Message { text, keep: true } if !text.trim().is_empty()),
    );
    let other = last_of(&|it| match it {
        VibeItem::Message { keep, .. } => !keep,
        VibeItem::Effect { status, kind, name } => {
            status == "completed" && kind != "todo" && name != "todo"
        }
    });
    if in_flight {
        "a tool call was still in flight at its end"
    } else if committed.is_none() {
        "it holds no committed message"
    } else if other > committed {
        "its last committed message is not the last thing the session did"
    } else if last_damage > committed {
        "a damaged line follows its last committed message"
    } else {
        ""
    }
    .to_string()
}

/// What a worker's `export.json` was found to be: the export, or why it could not be read.
pub type WorkerExport = Result<VibeExport, String>;

/// Whether a Vibe WORKER's turn finished, and why not. An error in the stream or the export: no. With
/// an export its `outcome` decides - only `finished` is done, whatever text the stream ends with (a turn
/// stopped at `--max-turns` has one too); it is the engine's own end record, so a damaged line elsewhere
/// does not undo it. Without one the stream has to end as [`VibeEvents::unfinished`]
/// asks; that end excuses a damaged line before it as well. `Ok(false)`: nothing at all shows an end.
pub fn vibe_worker_verdict(
    events: &VibeEvents,
    export: Option<&WorkerExport>,
) -> Result<bool, String> {
    if !events.said().is_empty() {
        return Err(format!("vibe error - {}", one_line(events.said())));
    }
    let exported = match export {
        Some(Err(why)) => return Err(why.clone()),
        Some(Ok(e)) => Some(e),
        None => None,
    };
    if let Some(e) = exported.filter(|e| !e.error.is_empty()) {
        return Err(format!("vibe error - {}", one_line(&e.error)));
    }
    if events.error_silent {
        return Err(events.error.clone());
    }
    if let Some(e) = exported {
        if e.outcome == "finished" {
            return Ok(true);
        }
        let named = |v: &str| {
            if v.is_empty() {
                "none".to_string()
            } else {
                format!("'{}'", one_line(v))
            }
        };
        return Err(format!(
            "vibe did not finish the turn (export.json: outcome {}, stop reason {})",
            named(&e.outcome),
            named(&e.stop_reason)
        ));
    }
    if events.records == 0 && events.malformed.is_empty() {
        return Ok(false);
    }
    if events.unfinished.is_empty() {
        Ok(true)
    } else if !events.malformed.is_empty() {
        Err(format!(
            "the vibe event stream is damaged: {}; {}",
            events.malformed, events.unfinished
        ))
    } else {
        Err(format!(
            "vibe wrote no export.json, and its event stream does not end as a finished turn: {}",
            events.unfinished
        ))
    }
}

/// Parse one vibe streaming NDJSON output.
pub fn read_vibe_events(events_text: &str, allow_partial_last: bool) -> VibeEvents {
    parse_vibe_stream(events_text, allow_partial_last).0
}

/// Parsed subset of Vibe's per-turn `export.json` (`--output-dir`).
#[derive(Debug, Clone, Default)]
pub struct VibeExport {
    pub outcome: String,
    pub stop_reason: String,
    pub error: String,
    pub session_id: String,
    pub usage: Option<Usage>,
}

/// Read `<output_dir>/export.json` if written by Vibe.
pub fn read_vibe_export(path: &Path) -> Option<VibeExport> {
    let raw = c3_core::run_fs::read_bounded_text(path).ok()?;
    parse_vibe_export(&raw)
}

/// Parse Vibe's `export.json` text.
pub fn parse_vibe_export(raw: &str) -> Option<VibeExport> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let obj = v.as_object()?;
    let usage = obj.get("usage").and_then(|u| {
        let uo = u.as_object()?;
        let opt_i64 = |v: &Value| -> Option<i64> {
            v.as_i64()
                .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
                .or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0 && *f <= i64::MAX as f64)
                        .map(|f| f.round() as i64)
                })
        };
        let get = |k: &str| uo.get(k).and_then(opt_i64).unwrap_or(0);
        Some(Usage {
            input_tokens: get("input_tokens"),
            cached_input_tokens: get("cached_input_tokens"),
            output_tokens: get("output_tokens"),
            reasoning_output_tokens: 0,
            total_tokens: uo.get("total_tokens").and_then(opt_i64),
            extra: Default::default(),
        })
    });
    let err = match obj.get("error") {
        Some(Value::String(s)) => s.clone(),
        // its message, else all of it (an empty object says nothing)
        Some(v @ Value::Object(m)) => m
            .get("message")
            .and_then(error_text)
            .or_else(|| error_text(v))
            .unwrap_or_default(),
        _ => String::new(),
    };
    Some(VibeExport {
        outcome: obj
            .get("outcome")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        stop_reason: obj
            .get("stop_reason")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        error: err,
        session_id: obj
            .get("session_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        usage,
    })
}

fn pick_session(stream_sid: &str, export: Option<&VibeExport>) -> String {
    if !stream_sid.is_empty() {
        stream_sid.to_string()
    } else {
        export.map(|e| e.session_id.clone()).unwrap_or_default()
    }
}

/// Extract a meaningful error line from Vibe's stderr, skipping benign keyring notices.
pub fn vibe_stderr_error(stderr_text: &str) -> String {
    let lines: Vec<&str> = stderr_text
        .split(['\r', '\n'])
        .map(|l| l.trim())
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("Reading API keys from the system keyring")
                && !l.starts_with("Assertion failed")
        })
        .collect();
    if let Some(l) = lines
        .iter()
        .find(|l| l.to_ascii_lowercase().starts_with("error:"))
    {
        return one_line(l.get(6..).unwrap_or(l).trim());
    }
    lines.last().map(|l| one_line(l)).unwrap_or_default()
}

// --------------------------------------------------------------------------- outcome rules

/// The parsed verdict of one vibe turn.
#[derive(Debug, Clone, Default)]
pub struct VibeTurn {
    pub ok: bool,
    pub outcome: String,
    pub class: String,
    pub texts: Vec<String>,
    pub thread: String,
    pub thread_candidate: String,
    pub reply: String,
    pub structured: bool,
    pub tool_calls: usize,
    pub review_guard_fired: bool,
    pub warnings: Vec<String>,
    pub wall_seconds: f64,
}

/// Consultation purposes where the reviewer must call at least one inspection tool.
pub const VIBE_TOOL_REQUIRED_PURPOSES: [&str; 4] =
    ["acceptance", "core-contract", "diff-review", "checkpoint"];

/// Zero-tool-call review guard for `vibe`.
pub fn vibe_review_tool_guard(purpose: &str, tool_calls: usize) -> Option<(String, String)> {
    if tool_calls == 0 && VIBE_TOOL_REQUIRED_PURPOSES.contains(&purpose) {
        Some((
            format!(
                "vibe answered without reading any file (0 tool calls) - a {purpose} review must read the code; ask again"
            ),
            "capability".into(),
        ))
    } else {
        None
    }
}

/// Judge one vibe turn from its stream events, optional `export.json`, exit code, and stderr.
pub fn vibe_turn_outcome(
    events: &VibeEvents,
    export: Option<&VibeExport>,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> VibeTurn {
    let mut o = vibe_turn_verdict(events, export, exit_code, stderr_text, expect_thread);
    // a vendor CLI's own log lines in the stream: skipped, counted, named (never their text)
    if let Some(w) = skipped_warning("vibe", events.skipped, events.first_skipped) {
        o.warnings.push(w);
    }
    o
}

/// The cause a failed turn names, on one line: what an error record of the stream said, else the
/// export's error, else stderr's; an error record that said nothing only when none of them speaks.
fn named_error(events: &VibeEvents, export: Option<&VibeExport>, stderr_text: &str) -> String {
    [
        one_line(events.said()),
        one_line(export.map_or("", |e| e.error.as_str())),
        vibe_stderr_error(stderr_text),
        one_line(&events.error),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default()
}

fn vibe_turn_verdict(
    events: &VibeEvents,
    export: Option<&VibeExport>,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> VibeTurn {
    let mut o = VibeTurn {
        tool_calls: events.tool_calls,
        ..Default::default()
    };
    let session = pick_session(&events.session, export);
    let is_session = is_uuid(&session);

    let max_turns_hit =
        export.is_some_and(|e| e.stop_reason == "max_turns" || e.outcome == "turn_limit");
    if max_turns_hit {
        fail(
            &mut o,
            "vibe reached --max-turns before finishing",
            "capability",
            &[],
        );
        o.reply = if !events.final_text.is_empty() {
            events.final_text.clone()
        } else {
            events.text.clone()
        };
        if is_session {
            if expect_thread.is_empty() || session == expect_thread {
                o.thread = session;
            } else {
                o.thread_candidate = session;
            }
        }
        return o;
    }

    if exit_code != 0 {
        let named = named_error(events, export, stderr_text);
        let msg = if named.is_empty() {
            format!("vibe exit {exit_code}")
        } else {
            named
        };
        fail(
            &mut o,
            &format!("vibe failed - {msg}"),
            "",
            std::slice::from_ref(&msg),
        );
        if is_session {
            o.thread_candidate = session;
        }
        return o;
    }

    if !events.error.is_empty() {
        let msg = if events.error_silent {
            named_error(events, export, stderr_text)
        } else {
            events.error.clone()
        };
        fail(
            &mut o,
            &format!("vibe error - {}", one_line(&msg)),
            "",
            std::slice::from_ref(&msg),
        );
        if is_session {
            o.thread_candidate = session;
        }
        return o;
    }
    if let Some(ex) = export {
        if !ex.error.is_empty() {
            fail(
                &mut o,
                &format!("vibe error - {}", one_line(&ex.error)),
                "",
                std::slice::from_ref(&ex.error),
            );
            if is_session {
                o.thread_candidate = session;
            }
            return o;
        }
    }
    if !events.malformed.is_empty() {
        fail(
            &mut o,
            &format!("malformed event stream: {}", events.malformed),
            "transport",
            &[],
        );
        if is_session {
            o.thread_candidate = session;
        }
        return o;
    }
    if session.is_empty() {
        fail(
            &mut o,
            "the vibe output names no session id",
            "unknown",
            &[],
        );
        return o;
    }
    if !is_session {
        fail(
            &mut o,
            &format!("the session id '{session}' is not a valid vibe UUID"),
            "unknown",
            &[],
        );
        return o;
    }
    if !expect_thread.is_empty() && session != expect_thread {
        fail(
            &mut o,
            &format!("parent session {expect_thread} not found, vibe used {session}"),
            "unknown",
            &[],
        );
        o.thread_candidate = session;
        return o;
    }
    o.thread = session;

    if events.effects > 0 && events.final_text.trim().is_empty() {
        fail(
            &mut o,
            "the vibe turn made tool calls but produced no answer after the last one",
            "",
            &[],
        );
        return o;
    }
    o.reply = events.answer().to_string();
    if o.reply.trim().is_empty() {
        fail(&mut o, "empty reply", "", &[]);
        return o;
    }
    if o.reply.trim().starts_with('{') {
        o.structured = serde_json::from_str::<Value>(o.reply.trim())
            .map(|v| v.is_object())
            .unwrap_or(false);
    }
    o.ok = true;
    o.outcome = "usable reply".into();
    o
}

fn fail(o: &mut VibeTurn, why: &str, class: &str, texts: &[String]) {
    o.ok = false;
    o.outcome = format!("failed: {why}");
    o.class = class.to_string();
    let mut all: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
    all.push(why.to_string());
    o.texts = all;
}

// --------------------------------------------------------------------------- salvage

/// Salvage the final assistant answer of a killed turn: the committed text of the main session
/// after the last completed read or the call still in flight (all of it when there was none),
/// read by the same pass as a finished turn ([`read_vibe_events`]).
pub fn vibe_salvage(events_text: &str) -> Option<String> {
    let e = read_vibe_events(events_text, true);
    // (F37-2 of release-0.2.24) the one rule of the answer
    let chosen = e.answer().to_string();
    if chosen.trim().is_empty() {
        None
    } else {
        Some(chosen)
    }
}

/// Build the structured [`crate::consult::secondary::Salvage`] record (the committed assistant
/// messages of the main session, and every distinct tool call by name in first-seen order) for
/// `turn_salvage` on timed-out / killed Vibe consultations.
pub fn vibe_turn_salvage(events_text: &str) -> crate::consult::secondary::Salvage {
    use crate::consult::secondary::{Salvage, SalvageItem};
    let mut out = Salvage::default();
    for it in parse_vibe_stream(events_text, true).1 {
        match it {
            VibeItem::Message { text, keep: true } if !text.trim().is_empty() => {
                out.items.push(SalvageItem {
                    kind: "message".into(),
                    text,
                });
            }
            VibeItem::Effect { name, .. } => out.tools.push(if name.is_empty() {
                "tool".to_string()
            } else {
                name
            }),
            VibeItem::Message { .. } => {}
        }
    }
    out
}

// --------------------------------------------------------------------------- helpers

fn parse_structured(raw_text: &str) -> Option<StructuredReply> {
    let trimmed = raw_text.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let raw: RawReply = serde_json::from_str(trimmed).ok()?;
    StructuredReply::try_from(raw).ok()
}

fn read_text(path: &Path) -> String {
    c3_core::run_fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = include_str!("fixtures/vibe_ok.events.jsonl");
    const TOOLS: &str = include_str!("fixtures/vibe_tools.events.jsonl");
    const EXPORT: &str = include_str!("fixtures/vibe_export.json");
    /// A read-only turn in Vibe 3.2.1's measured stream shape (fields trimmed): tool discovery, a
    /// discarded assistant draft, a denied write, a denied shell command, one completed read, a
    /// denied read of `.env`, and the committed answer.
    const READONLY: &str = include_str!("fixtures/vibe_readonly.events.jsonl");
    const SID: &str = "a3f84518-286a-6622-fa12-fbb16cafc223";

    fn msg(id: &str, sid: &str, text: &str, extra: &str) -> String {
        format!(
            r#"{{"id":"{id}","sessionId":"{sid}","type":"message","role":"assistant","content":[{{"type":"text","text":"{text}"}}]{extra}}}"#
        )
    }

    fn effect(id: &str, call: &str, kind: &str, tool: &str, status: &str) -> String {
        format!(
            r#"{{"id":"{id}","sessionId":"{SID}","type":"effect","title":"{tool}","detail":{{"toolName":"{tool}","kind":"{kind}"}},"state":{{"status":"{status}"}},"toolCallId":"{call}"}}"#
        )
    }

    // (W2a-3) only COMMITTED assistant entries make the answer: a discarded draft and an entry
    // still generating are not part of it, and a re-emitted entry replaces its earlier version.
    #[test]
    fn only_committed_messages_make_the_answer() {
        let committed = r#","generationStatus":"completed","outcome":{"type":"committed"}"#;
        let discarded =
            r#","generationStatus":"completed","outcome":{"type":"discarded","cause":"retry"}"#;
        let generating = r#","generationStatus":"in_progress""#;
        let stream = [
            msg("m0", SID, "draft one. ", discarded),
            msg("m1", SID, "half", generating),
            msg("m1", SID, "whole answer", committed),
            msg("m2", SID, " - abandoned", generating),
        ]
        .join("\n");
        let e = read_vibe_events(&stream, false);
        assert_eq!(e.text, "whole answer");
        assert_eq!(e.final_text, "whole answer");
        let t = vibe_turn_outcome(&e, None, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "whole answer");

        // a committed entry later re-emitted as discarded is dropped
        let stream = [
            msg("m1", SID, "kept", committed),
            msg("m2", SID, "retracted", committed),
            msg("m2", SID, "retracted", discarded),
        ]
        .join("\n");
        assert_eq!(read_vibe_events(&stream, false).text, "kept");

        let e = read_vibe_events(READONLY, false);
        assert_eq!(e.text, "The answer is 42.");
        assert_eq!(e.final_text, "The answer is 42.");
    }

    // (W2a-3) a message or tool call of another session (a sub-agent's) is not the reviewer's own.
    #[test]
    fn another_sessions_entries_are_not_the_reviewers() {
        let other = "11111111-2222-3333-4444-555555555555";
        let stream = [
            msg("m0", SID, "mine", ""),
            msg("s0", other, " and the sub-agent's", ""),
            effect("e9", "c9", "file_read", "read_file", "completed").replace(SID, other),
        ]
        .join("\n");
        let e = read_vibe_events(&stream, false);
        assert_eq!(e.session, SID);
        assert_eq!(e.text, "mine");
        assert_eq!(e.effects, 0);
        assert_eq!(e.tool_calls, 0);
    }

    // (W2a-4) only calls that READ the repository count: a denied write, a denied shell command, a
    // denied read and Vibe's tool discovery do not - so the zero-tool review guard still fires
    // for a reviewer whose every inspection was refused.
    #[test]
    fn only_completed_reads_count_as_tool_calls() {
        let e = read_vibe_events(READONLY, false);
        assert!(e.malformed.is_empty(), "{}", e.malformed);
        assert_eq!(e.effects, 5);
        assert_eq!(e.tool_calls, 1);
        let t = vibe_turn_outcome(&e, None, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.tool_calls, 1);
        assert!(vibe_review_tool_guard("acceptance", t.tool_calls).is_none());

        let refused = [
            effect(
                "e0",
                "tool-discovery-call_1",
                "tool",
                "search_tool_functions",
                "completed",
            ),
            effect("e1", "c1", "shell", "file_system.bash", "failed"),
            effect("e2", "c2", "file_read", "file_system.read_file", "failed"),
            effect("e3", "c3", "file_write", "file_system.write_file", "failed"),
            effect("e4", "c4", "todo", "todo", "completed"),
            effect(
                "e5",
                "c5",
                "file_read",
                "file_system.read_file",
                "cancelled",
            ),
            msg("m0", SID, "looks fine", ""),
        ]
        .join("\n");
        let e = read_vibe_events(&refused, false);
        assert_eq!(e.effects, 6);
        assert_eq!(e.tool_calls, 0);
        let t = vibe_turn_outcome(&e, None, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "looks fine");
        assert!(vibe_review_tool_guard("acceptance", t.tool_calls).is_some());
    }

    // (W2a-5) a late status update of a tool call already seen keeps its place: it neither counts
    // again nor clears the answer that followed its first sighting.
    #[test]
    fn a_late_effect_update_does_not_clear_the_answer() {
        let stream = [
            effect("e1", "c1", "file_read", "read_file", "running"),
            msg("m1", SID, "final", ""),
            effect("e1", "c1", "file_read", "read_file", "completed"),
        ]
        .join("\n");
        let e = read_vibe_events(&stream, false);
        assert_eq!(e.effects, 1);
        assert_eq!(e.tool_calls, 1);
        assert_eq!(e.final_text, "final");
        let t = vibe_turn_outcome(&e, None, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "final");
        assert_eq!(vibe_salvage(&stream).as_deref(), Some("final"));

        // the same update keyed by the entry id alone (no toolCallId) is the same call
        let late = format!(
            "{READONLY}\n{}",
            r#"{"id":"effect-3","sessionId":"2a2990c6-9314-eec1-f3af-847f2a546c90","type":"effect","state":{"status":"completed"}}"#
        );
        let e = read_vibe_events(&late, false);
        assert_eq!(e.effects, 5);
        assert_eq!(e.tool_calls, 1);
        assert_eq!(e.final_text, "The answer is 42.");
    }

    // (0.2.16, F02-4; Muse's RC2) only a COMPLETED READ splits the answer: the final message
    // followed by Vibe's bookkeeping (a todo), a denied shell call and a cancelled read is kept,
    // and the draft before the read is not. A call still in flight splits a cut stream only.
    #[test]
    fn a_trailing_call_that_reads_nothing_does_not_void_the_answer() {
        const TRAILING: &str = include_str!("fixtures/vibe_trailing_effect.events.jsonl");
        let e = read_vibe_events(TRAILING, false);
        assert!(e.malformed.is_empty(), "{}", e.malformed);
        assert_eq!(e.effects, 4);
        assert_eq!(e.tool_calls, 1);
        assert_eq!(
            e.text,
            r#"I will read the file first. {"verdict":"ADVISE"}"#
        );
        assert_eq!(e.final_text, r#"{"verdict":"ADVISE"}"#);
        let t = vibe_turn_outcome(&e, None, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, r#"{"verdict":"ADVISE"}"#);
        assert!(t.structured);
        assert_eq!(
            vibe_salvage(TRAILING).as_deref(),
            Some(r#"{"verdict":"ADVISE"}"#)
        );

        // no completed read at all: every committed message is the answer
        let refused = [
            msg("m0", SID, "looks fine", ""),
            effect("e1", "c1", "shell", "file_system.bash", "failed"),
            effect("e2", "c2", "todo", "todo", "completed"),
        ]
        .join("\n");
        let t = vibe_turn_outcome(&read_vibe_events(&refused, false), None, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "looks fine");

        // a read with nothing after it still has no answer
        let unanswered = [
            msg("m0", SID, "I will read it. ", ""),
            effect("e1", "c1", "file_read", "read_file", "completed"),
            effect("e2", "c2", "todo", "todo", "completed"),
        ]
        .join("\n");
        let t = vibe_turn_outcome(&read_vibe_events(&unanswered, false), None, 0, "", "");
        assert!(!t.ok);
        assert!(t.outcome.contains("produced no answer"), "{}", t.outcome);

        // a killed turn cut while its read was in flight salvages no draft
        let cut = [
            msg("m0", SID, "I will read it. ", ""),
            effect("e1", "c1", "file_read", "read_file", "running"),
        ]
        .join("\n");
        assert_eq!(vibe_salvage(&cut), None);
        assert_eq!(read_vibe_events(&cut, false).final_text, "I will read it. ");
    }

    // (W2a-6) `cancelled` and `skipped` are terminal: they close the tool call in flight, so a
    // stall cut does not wait on a call that never runs.
    #[test]
    fn cancelled_and_skipped_close_a_tool_flight() {
        for end in ["completed", "failed", "cancelled", "skipped"] {
            let mut tc = super::super::subprocess::ToolCalls::default();
            tc.apply(vibe_tool_flight(&effect(
                "e1",
                "call_1",
                "file_read",
                "read_file",
                "running",
            )));
            assert_eq!(tc.count(), 1);
            tc.apply(vibe_tool_flight(&effect(
                "e1",
                "call_1",
                "file_read",
                "read_file",
                end,
            )));
            assert_eq!(tc.count(), 0, "{end} must close the call");
        }
        for open in ["pending", "running", "blocked"] {
            assert_eq!(
                vibe_tool_flight(&effect("e1", "c1", "shell", "bash", open)).delta(),
                1,
                "{open}"
            );
        }
    }

    // (W2a-4/W2a-5) the salvage of a killed turn reads the same pass: no discarded draft, the
    // distinct tool calls by name.
    #[test]
    fn salvage_uses_committed_messages_and_distinct_calls() {
        let s = vibe_turn_salvage(READONLY);
        let texts: Vec<&str> = s.items.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, vec!["The answer is 42."]);
        assert_eq!(
            s.tools,
            vec![
                "search_tool_functions",
                "file_system.write_file",
                "file_system.bash",
                "file_system.read_file",
                "file_system.read_file"
            ]
        );
        assert_eq!(vibe_salvage(READONLY).as_deref(), Some("The answer is 42."));
    }

    fn vars(names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .map(|n| (n.to_string(), "v".to_string()))
            .collect()
    }

    fn names(env: &[(String, String)]) -> Vec<&str> {
        env.iter().map(|(k, _)| k.as_str()).collect()
    }

    // (0.2.16) the vibe child's environment is an allow list: the system variables, its own
    // credential and VIBE_HOME - never another vendor's key, a token, git's askpass or (F02-3,
    // Muse's RC1) any other inherited VIBE_* setting.
    #[test]
    fn the_child_env_keeps_only_system_mistral_and_vibe_home() {
        let parent = vars(&[
            "PATH",
            "SystemRoot",
            "USERPROFILE",
            "APPDATA",
            "HTTPS_PROXY",
            "MISTRAL_API_KEY",
            "vibe_home",
            "VIBE_SOMETHING",
            "VIBE_TOKEN_STORE",
            "VIBE_ENABLE_MCP",
            "VIBE_ACTIVE_MODEL",
            "ZAI_API_KEY",
            "ALIBABA_API_KEY",
            "MINIMAX_API_KEY",
            "KIMI_API_KEY",
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "XAI_API_KEY",
            "CLAUDE_CODE_MESSAGING_TOKEN",
            "GIT_ASKPASS",
            "GH_TOKEN",
            "C3_CHILD",
            "FAKE_VIBE_REPLY",
        ]);
        let env = vibe_child_env_from(&parent, "");
        let got = names(&env);
        for keep in [
            "PATH",
            "SystemRoot",
            "USERPROFILE",
            "APPDATA",
            "MISTRAL_API_KEY",
            "vibe_home",
        ] {
            assert!(got.contains(&keep), "{keep} missing from {got:?}");
        }
        for drop in [
            "VIBE_SOMETHING",
            "VIBE_TOKEN_STORE",
            "VIBE_ENABLE_MCP",
            "VIBE_ACTIVE_MODEL",
            "ZAI_API_KEY",
            "ALIBABA_API_KEY",
            "MINIMAX_API_KEY",
            "KIMI_API_KEY",
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "XAI_API_KEY",
            "CLAUDE_CODE_MESSAGING_TOKEN",
            "GIT_ASKPASS",
            "GH_TOKEN",
            "FAKE_VIBE_REPLY",
        ] {
            assert!(!got.contains(&drop), "{drop} leaked into {got:?}");
        }
        // marked exactly once, with `1` (an inherited value never survives)
        let marks: Vec<&(String, String)> = env.iter().filter(|(k, _)| k == "C3_CHILD").collect();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].1, "1");
        // the test pass prefix (test mode only) lets the fake's knobs through
        let env = vibe_child_env_from(&parent, "FAKE_VIBE_");
        assert!(names(&env).contains(&"FAKE_VIBE_REPLY"));
        assert!(!names(&env).contains(&"ZAI_API_KEY"));
        assert!(!names(&env).contains(&"VIBE_SOMETHING"));
    }

    // (0.2.16, W2a-8) vibe has no schema flag, so its spec takes the schema in the prompt only - a
    // `native` transport would reach the reviewer with no schema at all; and its prompt lines no
    // longer promise a shell.
    #[test]
    fn the_vibe_spec_is_prompt_only_and_promises_no_shell() {
        let spec = c3_core::lineage::engine_spec("vibe").unwrap();
        assert!(spec.schema_flag.is_empty());
        assert_eq!(spec.transports, &["prompt-only"]);
        assert!(!spec.tools_line.contains("git diff"), "{}", spec.tools_line);
        assert!(spec.tools_line.contains("NO shell"), "{}", spec.tools_line);
        for text in [spec.read_only_note, spec.sandbox_record] {
            assert!(!text.contains("bash"), "{text}");
            assert!(text.contains("--enabled-tools read_file"), "{text}");
        }
    }

    // (0.2.16, W1-1/W2a-1) the forced settings: MCP, connectors, sub-agents and background
    // processes off, reads outside the worktree denied, no bypass, the same tool allow list.
    #[test]
    fn the_forced_env_switches_off_mcp_and_everything_but_read_file() {
        let env = vibe_forced_env();
        let get = |k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.as_str())
                .unwrap_or("<unset>")
        };
        assert_eq!(get("VIBE_ENABLE_MCP"), "false");
        assert_eq!(get("VIBE_ENABLE_CONNECTORS"), "false");
        assert_eq!(get("VIBE_ENABLE_SUBAGENTS"), "false");
        assert_eq!(get("VIBE_ENABLE_BACKGROUND_PROCESSES"), "false");
        assert_eq!(get("VIBE_OUTSIDE_WORKDIR"), "deny");
        assert_eq!(get("VIBE_BYPASS_TOOL_PERMISSIONS"), "false");
        assert_eq!(get("VIBE_ENABLED_TOOLS"), r#"["read_file"]"#);
        assert!(env.iter().all(|(k, _)| k.starts_with("VIBE_")));
    }

    #[test]
    fn ok_stream_and_export_produce_usable_reply_and_usage() {
        let e = read_vibe_events(OK, false);
        let ex = parse_vibe_export(EXPORT).unwrap();
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(e.session, "a3f84518-286a-6622-fa12-fbb16cafc223");
        assert_eq!(e.text, "OK");
        let t = vibe_turn_outcome(&e, Some(&ex), 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.thread, ex.session_id);
        let u = ex.usage.unwrap();
        assert_eq!(u.input_tokens, 16988);
        assert_eq!(u.output_tokens, 66);
        assert_eq!(u.cached_input_tokens, 11264);
    }

    #[test]
    fn effects_are_deduplicated_and_drop_pre_tool_text() {
        let stream = concat!(
            r#"{"id":"a0","sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","type":"message","role":"assistant","content":[{"type":"text","text":"interim"}]}"#,
            "\n",
            r#"{"id":"e1","sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","type":"effect","toolCallId":"c1","detail":{"toolName":"read_file"},"state":{"status":"running"}}"#,
            "\n",
            r#"{"id":"e1","sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","type":"effect","toolCallId":"c1","detail":{"toolName":"read_file"},"state":{"status":"completed"}}"#,
            "\n",
            r#"{"id":"a1","sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","type":"message","role":"assistant","content":[{"type":"text","text":"final"}]}"#,
        );
        let e = read_vibe_events(stream, false);
        assert_eq!(e.tool_calls, 1);
        assert_eq!(e.final_text, "final");
        let t = vibe_turn_outcome(&e, None, 0, "", "");
        assert!(t.ok);
        assert_eq!(t.reply, "final");

        let e2 = read_vibe_events(TOOLS, false);
        assert_eq!(e2.tool_calls, 2);
        assert_eq!(e2.final_text, "Found version 0.2.12.");
    }

    #[test]
    fn benign_keyring_stderr_is_skipped() {
        let stderr = "Reading API keys from the system keyring (set them as environment variables to skip this)\nerror: invalid model id\n";
        assert_eq!(vibe_stderr_error(stderr), "invalid model id");
        let only_keyring = "Reading API keys from the system keyring (set them as environment variables to skip this)\n";
        assert_eq!(vibe_stderr_error(only_keyring), "");
    }

    #[test]
    fn tool_flight_opens_and_closes_on_effect_state() {
        let open = r#"{"type":"effect","toolCallId":"call_1","detail":{"toolName":"file_system.read_file"},"state":{"status":"running"}}"#;
        let close = r#"{"type":"effect","toolCallId":"call_1","detail":{"toolName":"file_system.read_file"},"state":{"status":"completed"}}"#;
        let msg =
            r#"{"type":"message","role":"assistant","content":[{"type":"text","text":"hi"}]}"#;
        assert_eq!(vibe_tool_flight(open).delta(), 1);
        assert_eq!(vibe_tool_flight(close).delta(), -1);
        assert_eq!(vibe_tool_flight(msg).delta(), 0);
    }

    #[test]
    fn resume_mismatch_fails_and_preserves_candidate() {
        let e = read_vibe_events(OK, false);
        let miss = vibe_turn_outcome(&e, None, 0, "", "00000000-0000-0000-0000-000000000000");
        assert!(!miss.ok);
        assert!(miss.outcome.contains("not found"));
        assert_eq!(
            miss.thread_candidate,
            "a3f84518-286a-6622-fa12-fbb16cafc223"
        );
    }

    #[test]
    fn tool_flight_close_without_id_matches_id_keyed_open() {
        let mut tc = super::super::subprocess::ToolCalls::default();
        let open = r#"{"type":"effect","toolCallId":"call_1","detail":{"toolName":"file_system.read_file"},"state":{"status":"running"}}"#;
        let close_no_id = r#"{"type":"effect","detail":{"toolName":"file_system.read_file"},"state":{"status":"completed"}}"#;
        tc.apply(vibe_tool_flight(open));
        assert_eq!(tc.count(), 1);
        tc.apply(vibe_tool_flight(close_no_id));
        assert_eq!(tc.count(), 0);
    }

    #[test]
    fn parse_vibe_export_accepts_float_usage_counts() {
        let raw = r#"{"outcome":"finished","session_id":"a3f84518-286a-6622-fa12-fbb16cafc223","usage":{"input_tokens":123.0,"output_tokens":45.0,"cached_input_tokens":10.0,"total_tokens":168.0}}"#;
        let ex = parse_vibe_export(raw).unwrap();
        let u = ex.usage.unwrap();
        assert_eq!(u.input_tokens, 123);
        assert_eq!(u.output_tokens, 45);
        assert_eq!(u.cached_input_tokens, 10);
        assert_eq!(u.total_tokens, Some(168));
    }

    #[test]
    fn vibe_turn_salvage_extracts_messages_and_unique_tools() {
        let s = vibe_turn_salvage(TOOLS);
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.items[0].kind, "message");
        assert_eq!(s.items[0].text, "Found version 0.2.12.");
        assert_eq!(s.tools, vec!["file_system.read_file", "bash"]);
    }

    #[test]
    fn max_turns_handled_on_exit_zero_and_preserves_thread() {
        let e = read_vibe_events(TOOLS, false);
        let ex = VibeExport {
            outcome: "turn_limit".into(),
            stop_reason: "max_turns".into(),
            session_id: "a3f84518-286a-6622-fa12-fbb16cafc223".into(),
            ..Default::default()
        };
        let t = vibe_turn_outcome(&e, Some(&ex), 0, "", "");
        assert!(!t.ok);
        assert_eq!(t.class, "capability");
        assert!(t.outcome.contains("--max-turns"));
        assert_eq!(t.reply, "Found version 0.2.12.");
        assert_eq!(t.thread, "a3f84518-286a-6622-fa12-fbb16cafc223");
    }

    // (F38-1) An error record is an error whatever its fields hold: a null or blank first field does
    // not hide the next, a structured one is taken as it is, and one that says nothing still counts.
    #[test]
    fn f38_1_an_error_record_is_an_error_whatever_it_holds() {
        for (record, says) in [
            (
                r#"{"type":"error","message":null,"error":"failed"}"#,
                "failed",
            ),
            (
                r#"{"type":"error","message":"  ","error":"failed"}"#,
                "failed",
            ),
            (r#"{"type":"error","message":"","content":"gone"}"#, "gone"),
            (r#"{"type":"error","error":{"code":500}}"#, "500"),
            (r#"{"type":"error","message":null}"#, "error record"),
            (
                r#"{"type":"error","message":{},"error":[]}"#,
                "error record",
            ),
            (r#"{"type":"error"}"#, "error record"),
            (r#"{"type":"error","message":"quota limit"}"#, "quota limit"),
        ] {
            let e = read_vibe_events(record, false);
            assert!(e.error.contains(says), "{record}: {:?}", e.error);
        }
        // (F41-1) a record that says nothing does not hide the cause a later one names; the first
        // that says something stays
        let three = concat!(
            "{\"type\":\"error\",\"message\":null}\n",
            "{\"type\":\"error\",\"message\":\"later\"}\n",
            "{\"type\":\"error\",\"message\":\"last\"}"
        );
        assert_eq!(read_vibe_events(three, false).error, "later");
    }

    /// (@1007) An error record that says nothing leaves the cause to the export, then to stderr - at
    /// exit 0 and above -, and stays an error when neither names one.
    #[test]
    fn a_silent_error_record_does_not_hide_the_named_cause() {
        let e = read_vibe_events("{\"type\":\"error\",\"message\":null}", false);
        assert!(e.error_silent && !e.error.is_empty());
        let ex = parse_vibe_export(r#"{"error":{"message":"monthly quota exhausted"}}"#).unwrap();
        for code in [0, 1] {
            let t = vibe_turn_outcome(&e, Some(&ex), code, "Error: other", "");
            assert!(t.outcome.contains("monthly quota exhausted"), "{t:?}");
            let t = vibe_turn_outcome(&e, None, code, "Error: rate limit reached", "");
            assert!(t.outcome.contains("rate limit reached"), "{t:?}");
            let t = vibe_turn_outcome(&e, None, code, "", "");
            assert!(!t.ok && t.outcome.contains("error record"), "{t:?}");
        }
        // one that speaks stays before both
        let e = read_vibe_events("{\"type\":\"error\",\"message\":\"said\"}", false);
        let t = vibe_turn_outcome(&e, Some(&ex), 1, "Error: other", "");
        assert!(!e.error_silent && t.outcome.contains("said"), "{t:?}");
        // an export's structured error without a message is told as it is
        let ex = parse_vibe_export(r#"{"error":{"code":529}}"#).unwrap();
        assert!(ex.error.contains("529"));
        assert!(parse_vibe_export(r#"{"error":{}}"#)
            .unwrap()
            .error
            .is_empty());
    }

    /// (@1001) The `error` member of another record: a text that is not blank, or a structured value
    /// that holds something.
    #[test]
    fn an_error_member_counts_when_it_says_something() {
        let read = |v: &str| {
            read_vibe_events(&format!("{{\"type\":\"status\",\"error\":{v}}}"), false).error
        };
        assert_eq!(read("\" gone \""), "gone");
        assert!(read(r#"{"code":500}"#).contains("500"));
        for nothing in ["null", "\"  \"", "{}", "false", "0", "[]"] {
            assert_eq!(read(nothing), "", "{nothing}");
        }
    }

    /// (@990, @1003) A worker's turn is finished by its export, and without one only by a stream whose
    /// last deed is a committed message.
    #[test]
    fn a_workers_verdict_rests_on_the_export_or_on_the_last_deed() {
        let verdict = |stream: &str, export: Option<&str>| {
            let export = export.map(|e| parse_vibe_export(e).ok_or("unreadable".to_string()));
            vibe_worker_verdict(&read_vibe_events(stream, false), export.as_ref())
        };
        let done = |id, status| effect(id, id, "file_edit", "file_system.edit", status);
        let say = |id, text| msg(id, SID, text, "");
        let spoken = [done("e1", "completed"), say("m1", "All done.")].join("\n");
        assert_eq!(verdict(&spoken, None), Ok(true));
        assert_eq!(verdict(&spoken, Some(EXPORT)), Ok(true));
        let limit = r#"{"outcome":"turn_limit","stop_reason":"max_turns"}"#;
        let why = verdict(&spoken, Some(limit)).unwrap_err();
        assert!(
            why.contains("'turn_limit'") && why.contains("'max_turns'"),
            "{why}"
        );
        assert!(verdict(&spoken, Some("{}")).is_err());
        assert!(verdict(&spoken, Some("not json")).is_err());
        let failed = r#"{"outcome":"finished","error":"boom"}"#;
        assert!(verdict(&spoken, Some(failed)).unwrap_err().contains("boom"));
        // the export is the end record: no last message, a damaged line - finished all the same
        let silent = format!("{}\n{{\"type\":\n", done("e1", "completed"));
        assert_eq!(verdict(&silent, Some(EXPORT)), Ok(true));
        assert!(verdict(&silent, None).unwrap_err().contains("line 2"));
        // without one a damaged line before the last message is excused, one after it is not
        let before = format!("{{\"type\":\n{spoken}");
        assert_eq!(verdict(&before, None), Ok(true));
        let why = verdict(&format!("{spoken}\n{{\"type\":\n"), None).unwrap_err();
        assert!(why.contains("line 3") && why.contains("follows"), "{why}");
        // without one: a call in flight, a call done after the message, a message not settled
        let announced = [say("m1", "I will edit it."), done("e1", "running")];
        let why = verdict(&announced.join("\n"), None).unwrap_err();
        assert!(why.contains("in flight"), "{why}");
        let ended = [announced.join("\n"), done("e1", "completed")].join("\n");
        assert!(verdict(&ended, None).unwrap_err().contains("last thing"));
        let drafting = msg("m2", SID, "and", r#","generationStatus":"running""#);
        let drafting = [spoken.clone(), drafting].join("\n");
        assert!(verdict(&drafting, None).unwrap_err().contains("last thing"));
        // a late update of a closed call and the todo list are no deed
        let late = [
            spoken,
            done("e1", "completed"),
            effect("e2", "e2", "todo", "todo", "completed"),
        ];
        assert_eq!(verdict(&late.join("\n"), None), Ok(true));
        assert_eq!(verdict("", None), Ok(false));
    }

    #[test]
    fn exit_zero_error_preserves_thread_candidate() {
        let stream = r#"{"type":"error","sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","message":"quota limit"}"#;
        let e = read_vibe_events(stream, false);
        let t = vibe_turn_outcome(&e, None, 0, "", "");
        assert!(!t.ok);
        assert!(t.outcome.contains("quota limit"));
        assert_eq!(t.thread_candidate, "a3f84518-286a-6622-fa12-fbb16cafc223");
    }

    #[test]
    fn idless_paired_effects_count_once() {
        let stream = concat!(
            r#"{"type":"effect","sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","detail":{"toolName":"read_file"},"state":{"status":"running"}}"#,
            "\n",
            r#"{"type":"effect","sessionId":"a3f84518-286a-6622-fa12-fbb16cafc223","detail":{"toolName":"read_file"},"state":{"status":"completed"}}"#,
            "\n",
            r#"{"type":"message","role":"assistant","content":[{"type":"text","text":"done"}]}"#,
        );
        let e = read_vibe_events(stream, false);
        assert_eq!(e.tool_calls, 1);
        assert_eq!(e.final_text, "done");
    }

    /// A vendor CLI's own log lines in the event stream (mcode 0.8.8 printed them after a complete
    /// answer when its network was down) are skipped, counted and named in a warning; they never
    /// throw the reply away. A damaged record of the engine itself still fails the stream.
    #[test]
    fn log_lines_in_the_stream_are_skipped_not_fatal() {
        use super::super::stream::tests::{
            with_cut_last_record_then_logs, with_damaged_record, with_log_lines,
        };
        let ok_text: String = OK.to_string();
        let ex = parse_vibe_export(EXPORT).unwrap();
        let clean = read_vibe_events(&ok_text, false);
        let (dirty, n, first) = with_log_lines(&ok_text);
        let e = read_vibe_events(&dirty, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(clean.skipped, 0);
        assert_eq!(e.skipped, n);
        assert_eq!(e.first_skipped, first);
        assert_eq!(e.session, clean.session);
        let t = vibe_turn_outcome(&e, Some(&ex), 0, "", "");
        let tc = vibe_turn_outcome(&clean, Some(&ex), 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.reply, tc.reply);
        assert_eq!(t.thread, tc.thread);
        let want = format!(
            "{n} line(s) of the vibe event stream are not the engine's records (first: line {first}) and were skipped"
        );
        assert!(t.warnings.contains(&want), "warnings: {:?}", t.warnings);
        assert_eq!(t.warnings.len(), tc.warnings.len() + 1);
        assert!(!t.warnings.iter().any(|w| w.contains("eval-capture")));
        // a failed turn carries the warning too
        let tf = vibe_turn_outcome(&e, Some(&ex), 1, "", "");
        assert!(!tf.ok, "outcome: {}", tf.outcome);
        assert!(tf.warnings.contains(&want), "warnings: {:?}", tf.warnings);
        // a damaged record of the engine itself still fails the stream, as before
        let (bad, line) = with_damaged_record(&ok_text);
        let b = read_vibe_events(&bad, false);
        assert_eq!(b.malformed, format!("line {line} is not a JSON object"));
        assert_eq!(b.skipped, 0);
        // a cut last record followed by log lines is still the partial last record
        let cut = with_cut_last_record_then_logs(&ok_text);
        assert!(read_vibe_events(&cut, true).malformed.is_empty());
        assert!(!read_vibe_events(&cut, false).malformed.is_empty());
    }
}
