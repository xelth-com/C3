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
//! Headless Vibe disables `write_file`, `edit`, and `ask_user_question` via `--disabled-tools`,
//! keeping `read_file` and inspection shell commands working inside the throwaway worktree while
//! `tree_check` fails any modification to the worktree or `.collab`.

use std::collections::HashSet;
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
    pub on_running: Option<std::sync::Arc<dyn Fn(u32, String) + Send + Sync>>,
    /// Told around every tree kill of a turn (`SpawnRequest::on_kill`).
    pub on_kill: Option<super::subprocess::KillHook>,
}

/// One vibe `--output streaming` NDJSON line's effect on the tool calls in flight: an `effect`
/// line without `completed`/`failed` state opens a tool call (`vibe:<id>`), and `completed` or
/// `failed` closes it.
pub fn vibe_tool_flight(line: &str) -> ToolFlight {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return ToolFlight::None,
    };
    if v.get("type").and_then(|t| t.as_str()) != Some("effect") {
        return ToolFlight::None;
    }
    let id = v.get("toolCallId").and_then(|t| t.as_str()).unwrap_or("");
    let status = v
        .get("state")
        .and_then(|s| s.get("status"))
        .and_then(|s| s.as_str())
        .unwrap_or("");
    if matches!(status, "completed" | "failed") {
        ToolFlight::Close {
            key: if id.is_empty() {
                String::new()
            } else {
                format!("vibe:{id}")
            },
            fallback_prefix: "vibe:".into(),
        }
    } else {
        let name = v
            .get("detail")
            .and_then(|d| d.get("toolName"))
            .and_then(|n| n.as_str())
            .or_else(|| v.get("title").and_then(|n| n.as_str()))
            .unwrap_or("tool");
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
                .map(|a| a.as_ref() as &dyn Fn(u32, String)),
            on_kill: self.on_kill.as_ref().map(|a| {
                a.as_ref()
                    as &dyn Fn(super::subprocess::KillEvent<'_>) -> super::subprocess::KillRecord
            }),
            env: None,
            crt_quote: true,
            extra_env: &[],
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
    /// Number of distinct tool calls (`type == "effect"`).
    pub tool_calls: usize,
    /// Why the stream is malformed (`''` when well-formed).
    pub malformed: String,
    /// Concatenated assistant reply text across the whole stream.
    pub text: String,
    /// Reply text after the last tool-call (`effect`) event.
    pub final_text: String,
    /// The `sessionId` seen in the stream (`''` when none).
    pub session: String,
    /// Any in-stream error text.
    pub error: String,
}

/// Parse one vibe streaming NDJSON output.
pub fn read_vibe_events(events_text: &str, allow_partial_last: bool) -> VibeEvents {
    let mut r = VibeEvents::default();
    let mut seen_tools: HashSet<String> = HashSet::new();
    let mut open_anon: usize = 0;
    let lines: Vec<&str> = events_text.split(['\r', '\n']).collect();
    let last_idx = lines.iter().rposition(|l| !l.trim().is_empty());

    for (i, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let obj: Value = match serde_json::from_str::<Value>(t) {
            Ok(v) if v.is_object() => v,
            _ => {
                let is_last = Some(i) == last_idx;
                if (!is_last || !allow_partial_last) && r.malformed.is_empty() {
                    r.malformed = format!("line {} is not a JSON object", i + 1);
                }
                continue;
            }
        };
        r.records += 1;
        if r.session.is_empty() {
            if let Some(sid) = obj.get("sessionId").and_then(|v| v.as_str()) {
                if !sid.is_empty() {
                    r.session = sid.to_string();
                }
            }
        }
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "effect" => {
                let id = obj.get("toolCallId").and_then(|v| v.as_str()).unwrap_or("");
                if !id.is_empty() {
                    if seen_tools.insert(id.to_string()) {
                        r.tool_calls += 1;
                    }
                } else {
                    let status = obj
                        .get("state")
                        .and_then(|s| s.get("status"))
                        .and_then(|s| s.as_str())
                        .unwrap_or("");
                    if matches!(status, "completed" | "failed") {
                        if open_anon > 0 {
                            open_anon -= 1;
                        } else {
                            r.tool_calls += 1;
                        }
                    } else {
                        open_anon += 1;
                        r.tool_calls += 1;
                    }
                }
                r.final_text.clear();
            }
            "message" => {
                let role = obj.get("role").and_then(|v| v.as_str()).unwrap_or("");
                if role == "assistant" {
                    let piece = assistant_content_text(&obj);
                    if !piece.is_empty() {
                        r.text.push_str(&piece);
                        r.final_text.push_str(&piece);
                    }
                }
            }
            "error" => {
                if r.error.is_empty() {
                    r.error = obj
                        .get("message")
                        .or_else(|| obj.get("error"))
                        .or_else(|| obj.get("content"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
            _ => {
                if r.error.is_empty() {
                    if let Some(e) = obj.get("error").and_then(|v| v.as_str()) {
                        r.error = e.to_string();
                    }
                }
            }
        }
    }
    r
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
    let raw = std::fs::read_to_string(path).ok()?;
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
        Some(Value::Object(m)) => m
            .get("message")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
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
        let msg = if !events.error.is_empty() {
            one_line(&events.error)
        } else if export.is_some_and(|e| !e.error.is_empty()) {
            one_line(&export.unwrap().error)
        } else {
            let e = vibe_stderr_error(stderr_text);
            if e.is_empty() {
                format!("vibe exit {exit_code}")
            } else {
                e
            }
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
        fail(
            &mut o,
            &format!("vibe error - {}", one_line(&events.error)),
            "",
            std::slice::from_ref(&events.error),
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

    if events.tool_calls > 0 && events.final_text.trim().is_empty() {
        fail(
            &mut o,
            "the vibe turn made tool calls but produced no answer after the last one",
            "",
            &[],
        );
        return o;
    }
    o.reply = if events.tool_calls > 0 {
        events.final_text.clone()
    } else {
        events.text.clone()
    };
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

/// Salvage the final assistant answer after the last `effect` event from a killed turn.
pub fn vibe_salvage(events_text: &str) -> Option<String> {
    let mut all = String::new();
    let mut tail = String::new();
    let mut saw_tool = false;
    for line in events_text.split(['\r', '\n']) {
        let t = line.trim();
        if !t.starts_with('{') {
            continue;
        }
        let obj: Value = match serde_json::from_str(t) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match obj.get("type").and_then(|v| v.as_str()) {
            Some("effect") => {
                saw_tool = true;
                tail.clear();
            }
            Some("message") if obj.get("role").and_then(|v| v.as_str()) == Some("assistant") => {
                let piece = assistant_content_text(&obj);
                if !piece.is_empty() {
                    all.push_str(&piece);
                    tail.push_str(&piece);
                }
            }
            _ => {}
        }
    }
    let chosen = if saw_tool { tail } else { all };
    if chosen.trim().is_empty() {
        None
    } else {
        Some(chosen)
    }
}

/// Build the structured [`crate::consult::secondary::Salvage`] record (assistant messages and
/// unique tool calls) for `turn_salvage` on timed-out / killed Vibe consultations.
pub fn vibe_turn_salvage(events_text: &str) -> crate::consult::secondary::Salvage {
    use crate::consult::secondary::{Salvage, SalvageItem};
    let mut out = Salvage::default();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut open_anon: usize = 0;

    for line in events_text.split(['\r', '\n']) {
        let t = line.trim();
        if !t.starts_with('{') {
            continue;
        }
        let obj: Value = match serde_json::from_str(t) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match obj.get("type").and_then(|v| v.as_str()) {
            Some("message") if obj.get("role").and_then(|v| v.as_str()) == Some("assistant") => {
                let piece = assistant_content_text(&obj);
                if !piece.trim().is_empty() {
                    out.items.push(SalvageItem {
                        kind: "message".into(),
                        text: piece,
                    });
                }
            }
            Some("effect") => {
                let id = obj.get("toolCallId").and_then(|v| v.as_str()).unwrap_or("");
                let name = obj
                    .get("detail")
                    .and_then(|d| d.get("toolName"))
                    .and_then(|n| n.as_str())
                    .or_else(|| obj.get("title").and_then(|n| n.as_str()))
                    .unwrap_or("tool");
                if !id.is_empty() {
                    if seen_ids.insert(id.to_string()) {
                        out.tools.push(name.to_string());
                    }
                } else {
                    let status = obj
                        .get("state")
                        .and_then(|s| s.get("status"))
                        .and_then(|s| s.as_str())
                        .unwrap_or("");
                    if matches!(status, "completed" | "failed") {
                        if open_anon > 0 {
                            open_anon -= 1;
                        } else {
                            out.tools.push(name.to_string());
                        }
                    } else {
                        open_anon += 1;
                        out.tools.push(name.to_string());
                    }
                }
            }
            _ => {}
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
    std::fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = include_str!("fixtures/vibe_ok.events.jsonl");
    const TOOLS: &str = include_str!("fixtures/vibe_tools.events.jsonl");
    const EXPORT: &str = include_str!("fixtures/vibe_export.json");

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
}
