//! The `mcode` engine adapter: run one MiniMax Code CLI turn
//! (`mcode exec --model minimax/<id> --output-format stream-json --input - ...`) and turn its
//! NDJSON stream into an [`AttemptOutcome`].
//!
//! The base argv is built by [`c3_core::engine::SubprocessEngine`] (`plan_mcode`); this runtime
//! adapter creates a per-turn ephemeral YAML `--config` restricting tools to `[read, grep, glob]`
//! (with `askUser`/`memory`/`skills`/`mavis`/`delegation`/`webSearch` disabled and `${MINIMAX_API_KEY}`
//! referenced symbolically when `MINIMAX_API_KEY` is set, never written as a literal key), appends
//! `--cwd <dir> --config <yaml>`, runs inside the run's throwaway git worktree
//! ([`super::kimi::is_throwaway_worktree`]), and parses `exec.completed` / `turn.*` / `item.*`
//! NDJSON events.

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
use super::stream::{last_record_line, skipped_warning, stream_line, stream_lines, StreamLine};
use super::subprocess::{run_turn, SpawnRequest, ToolFlight};

/// The runtime `mcode` engine: the resolved launcher, the throwaway working directory, and the
/// per-turn stream files. `plan`/`capabilities` delegate to [`SubprocessEngine`].
#[derive(Clone)]
pub struct McodeEngine {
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

/// The switch of `mcode`'s own upload of the session's steps - messages and tool calls - to its
/// maker (`1`, `true` or `yes` turn it off; read in 0.8.8).
const EVAL_CAPTURE_OFF: &str = "MCODE_DISABLE_EVAL_CAPTURE";

/// The extra environment of every `mcode` C3 starts, as a reviewer and as a worker: the upload of the
/// session's steps is off. A value the operator has set (`own`), whatever it is, stays.
fn eval_capture_env_for(own: Option<&std::ffi::OsStr>) -> Vec<(String, String)> {
    match own {
        Some(_) => Vec::new(),
        None => vec![(EVAL_CAPTURE_OFF.into(), "1".into())],
    }
}

/// [`eval_capture_env_for`] with the operator's value as this process has it.
pub fn eval_capture_env() -> Vec<(String, String)> {
    eval_capture_env_for(std::env::var_os(EVAL_CAPTURE_OFF).as_deref())
}

/// Build the per-turn YAML config locking `mcode` to read-only inspection tools. When
/// `has_minimax_api_key` is true, wires `minimaxModelSource: minimax_api_key` and
/// `apiKey: "${MINIMAX_API_KEY}"` using `mcode`'s native env interpolation so no secret value is
/// ever written to disk.
pub fn render_mcode_ro_yaml(has_minimax_api_key: bool, model: &str) -> String {
    let mut yaml = String::new();
    if has_minimax_api_key {
        yaml.push_str(
            "minimaxModelSource: minimax_api_key\n\
             minimax_api:\n  \
               apiKey: \"${MINIMAX_API_KEY}\"\n  \
               baseURL: \"https://api.minimax.io/anthropic\"\n",
        );
        if let Some(id) = unlisted_model(model) {
            yaml.push_str(&format!(
                "provider:\n  \
                   minimax:\n    \
                     models:\n      \
                       \"{id}\":\n        \
                         name: \"{id}\"\n        \
                         attachment: false\n        \
                         reasoning: true\n        \
                         temperature: true\n        \
                         tool_call: true\n        \
                         limit: {{context: 128000, output: 32000}}\n        \
                         modalities: {{input: [text], output: [text]}}\n        \
                         thinking: {{effortOptions: [low, medium, high, xhigh, max], defaultEffort: high}}\n"
            ));
        }
    }
    yaml.push_str(
        "agents:\n  \
           default:\n    \
             persona:\n      \
               enabled: false\n    \
             tools: [read, grep, glob]\n    \
             builtinTools: []\n    \
             skills: []\n    \
             features:\n      \
               mavis: false\n      \
               delegation: false\n      \
               webSearch: false\n\
         memory:\n  \
           enabled: false\n  \
           proactive: false\n\
         askUser:\n  \
           enabled: false\n\
         skills:\n  \
           external:\n    \
             enabled: false\n\
         skillEvolve:\n  \
           enabled: false\n",
    );
    yaml
}

/// The model of the turn when MiniMax Code's built-in table (the `MiniMax-` ids) does not list it: with an
/// API key the CLI knows that table only, and refuses `--effort` for any other model until the config
/// describes it (measured on mcode 0.8.8 with `DeepSeek-Flash`). `None` for a model of another
/// provider and for a name that could not stand in the YAML as it is.
fn unlisted_model(model: &str) -> Option<&str> {
    let id = model.strip_prefix("minimax/").unwrap_or(model);
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':');
    let built_in = id.to_ascii_lowercase().starts_with("minimax-");
    (!id.is_empty() && id.chars().all(plain) && !built_in).then_some(id)
}

struct TempMcodeConfig(PathBuf);

impl TempMcodeConfig {
    fn create(has_minimax_api_key: bool, model: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "c3-mcode-cfg-{}.yaml",
            uuid::Uuid::new_v4().simple()
        ));
        let yaml = render_mcode_ro_yaml(has_minimax_api_key, model);
        c3_core::store::write_text_atomic(&path, yaml.as_bytes())?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempMcodeConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// One mcode `--output-format stream-json` NDJSON line's effect on tool calls in flight:
/// `item.started` with `item.type == "tool_call"` opens `mcode:<id>`, and `item.completed` with
/// `item.type == "tool_call"` closes it. (`item.updated` status ticks stay neutral.)
pub fn mcode_tool_flight(line: &str) -> ToolFlight {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return ToolFlight::None,
    };
    let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if ty != "item.started" && ty != "item.completed" {
        return ToolFlight::None;
    }
    let Some(item) = v.get("item").and_then(|i| i.as_object()) else {
        return ToolFlight::None;
    };
    if item.get("type").and_then(|t| t.as_str()) != Some("tool_call") {
        return ToolFlight::None;
    }
    let tc = item.get("toolCall").and_then(|t| t.as_object());
    let id = item
        .get("id")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| tc.and_then(|t| t.get("id").and_then(|s| s.as_str())))
        .unwrap_or("");
    if ty == "item.completed" {
        return ToolFlight::Close {
            key: if id.is_empty() {
                String::new()
            } else {
                format!("mcode:{id}")
            },
            fallback_prefix: "mcode:".into(),
        };
    }
    let name = tc
        .and_then(|t| t.get("name").and_then(|n| n.as_str()))
        .unwrap_or("tool");
    if id.is_empty() {
        ToolFlight::Open {
            key: format!("mcode:anon:{name}#"),
            label: format!("mcode {name}"),
        }
    } else {
        ToolFlight::Open {
            key: format!("mcode:{id}"),
            label: format!("mcode {name} {id}"),
        }
    }
}

impl McodeEngine {
    fn inner(&self) -> SubprocessEngine {
        SubprocessEngine::new(EngineKind::Mcode)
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
    pub fn run_detailed(&self, turn: &TurnRequest) -> Result<McodeRun, EngineError> {
        let mut args = self.run_argv(turn)?;
        if !is_throwaway_worktree(&self.cwd) {
            return Ok(McodeRun {
                outcome: AttemptOutcome::ProviderFailure {
                    failure: c3_core::ledger::ProviderFailure {
                        class: "capability".into(),
                        code: String::new(),
                        message: format!(
                            "mcode runs only in a throwaway worktree, and {} is not one; refusing to launch",
                            self.cwd.display()
                        ),
                        ..Default::default()
                    },
                    exit_code: None,
                },
                turn: McodeTurn::default(),
            });
        }
        let has_key = std::env::var("MINIMAX_API_KEY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        let cfg = TempMcodeConfig::create(has_key, &turn.request.model).map_err(|e| {
            EngineError::Precheck(format!("could not write temporary mcode config YAML: {e}"))
        })?;
        args.push("--cwd".into());
        args.push(self.cwd.to_string_lossy().into_owned());
        args.push("--config".into());
        args.push(cfg.path().to_string_lossy().into_owned());

        let files = self.files_for(turn.kind);
        let timeout = std::time::Duration::from_secs_f64(turn.request.timeout_sec.max(0.0));
        let is_primary = matches!(turn.kind, TurnKind::Primary);
        let td = |l: &str| mcode_tool_flight(l);
        let extra_env = eval_capture_env();
        let spawn = SpawnRequest {
            launcher: &self.launcher,
            argv: &args,
            cwd: &self.cwd,
            prompt_delivery: self.inner().capabilities().prompt_delivery,
            stdin_text: &turn.request.prompt,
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
            env: None,
            crt_quote: true,
            extra_env: &extra_env,
            budget: None,
        };
        let result = run_turn(&spawn);

        if !result.started {
            return Ok(McodeRun {
                outcome: AttemptOutcome::LaunchFailed {
                    child_exists: false,
                    message: result
                        .error
                        .unwrap_or_else(|| "the mcode process did not start".into()),
                },
                turn: McodeTurn::default(),
            });
        }

        let events_text = read_text(&files.events);
        use super::subprocess::TurnStop;
        let killed = !matches!(result.stop, TurnStop::Exited);
        let allow_partial = killed || result.exit_code != Some(0);
        let events = read_mcode_events(&events_text, allow_partial);

        if killed {
            let sid = events.session.clone();
            let conversation = if !sid.trim().is_empty() {
                ConversationTrust::Candidate(ConversationId(sid))
            } else {
                ConversationTrust::None
            };
            let partial = mcode_salvage(&events_text);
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
            return Ok(McodeRun {
                outcome,
                turn: McodeTurn::default(),
            });
        }

        let exit_code = result.exit_code.unwrap_or(-1);
        let expect_thread = Self::expect_thread(turn);
        let mut t = mcode_turn_outcome(&events, exit_code, &result.stderr, &expect_thread);
        t.wall_seconds = result.wall_seconds;
        if is_primary && t.ok {
            if let Some((why, class)) = mcode_review_tool_guard(&self.purpose, events.tool_calls) {
                fail(&mut t, &why, &class, &[]);
                t.review_guard_fired = true;
            }
        }
        let outcome = to_outcome(
            &t,
            events.usage.clone(),
            files,
            result.wall_seconds,
            exit_code,
        );
        Ok(McodeRun { outcome, turn: t })
    }
}

/// One turn's outcome plus its parsed detail.
#[derive(Debug, Clone)]
pub struct McodeRun {
    pub outcome: AttemptOutcome,
    pub turn: McodeTurn,
}

fn to_outcome(
    t: &McodeTurn,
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

impl Engine for McodeEngine {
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

// --------------------------------------------------------------------------- event parsing

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

fn parse_mcode_usage(u: &Value) -> Option<Usage> {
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
        input_tokens: get("inputTokens"),
        cached_input_tokens: get("cacheReadTokens"),
        output_tokens: get("outputTokens"),
        reasoning_output_tokens: 0,
        total_tokens: uo.get("totalTokens").and_then(opt_i64),
        extra: Default::default(),
    })
}

fn output_value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(_) | Value::Array(_) => serde_json::to_string(v).ok(),
        _ => None,
    }
}

/// The normalized record of one `mcode exec --output-format stream-json` NDJSON stream.
#[derive(Debug, Clone, Default)]
pub struct McodeEvents {
    pub records: usize,
    pub tool_calls: usize,
    pub malformed: String,
    /// Lines of the stream that are not the engine's records (a log line the vendor CLI printed into
    /// it), skipped; the first one's number (1-based), 0 for none.
    pub skipped: usize,
    pub first_skipped: usize,
    pub text: String,
    pub final_text: String,
    pub result_output: Option<String>,
    pub exec_status: String,
    pub session: String,
    pub error: String,
    pub usage: Option<Usage>,
}

/// Parse one mcode streaming NDJSON output.
pub fn read_mcode_events(events_text: &str, allow_partial_last: bool) -> McodeEvents {
    let mut r = McodeEvents::default();
    let mut seen_tools: HashSet<String> = HashSet::new();
    let mut open_anon: usize = 0;
    let lines = stream_lines(events_text);
    let last_idx = last_record_line(&lines);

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
                if (!is_last || !allow_partial_last) && r.malformed.is_empty() {
                    r.malformed = format!("line {} is not a JSON object", i + 1);
                }
                continue;
            }
        };
        r.records += 1;
        if let Some(sid) = obj.get("sessionId").and_then(|v| v.as_str()) {
            if !sid.is_empty() && r.session.is_empty() {
                r.session = sid.to_string();
            }
        }
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "item.started" | "item.completed" => {
                let Some(item) = obj.get("item").and_then(|v| v.as_object()) else {
                    continue;
                };
                let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match item_type {
                    "tool_call" => {
                        let tc = item.get("toolCall").and_then(|v| v.as_object());
                        let id = item
                            .get("id")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .or_else(|| tc.and_then(|t| t.get("id").and_then(|v| v.as_str())))
                            .unwrap_or("");
                        if !id.is_empty() {
                            if seen_tools.insert(id.to_string()) {
                                r.tool_calls += 1;
                            }
                        } else if ty == "item.started" {
                            open_anon += 1;
                            r.tool_calls += 1;
                        } else if open_anon > 0 {
                            open_anon -= 1;
                        } else {
                            r.tool_calls += 1;
                        }
                        r.final_text.clear();
                    }
                    "agent_message" if ty == "item.completed" => {
                        if let Some(piece) = item.get("content").and_then(|v| v.as_str()) {
                            if !piece.is_empty() {
                                r.text.push_str(piece);
                                r.final_text.push_str(piece);
                            }
                        }
                    }
                    _ => {}
                }
            }
            "turn.completed" => {
                if r.usage.is_none() {
                    r.usage = obj.get("usage").and_then(parse_mcode_usage);
                }
            }
            "turn.failed" => {
                r.exec_status = obj
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("failed")
                    .to_string();
                if r.error.is_empty() {
                    if let Some(msg) = obj
                        .get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(|v| v.as_str())
                    {
                        r.error = msg.to_string();
                    }
                }
            }
            "exec.completed" => {
                if let Some(res) = obj.get("result").and_then(|v| v.as_object()) {
                    if let Some(sid) = res.get("sessionId").and_then(|v| v.as_str()) {
                        if !sid.is_empty() {
                            r.session = sid.to_string();
                        }
                    }
                    if let Some(st) = res.get("status").and_then(|v| v.as_str()) {
                        r.exec_status = st.to_string();
                    }
                    if let Some(u) = res.get("usage").and_then(parse_mcode_usage) {
                        r.usage = Some(u);
                    }
                    if let Some(out) = res.get("output").and_then(output_value_to_string) {
                        r.result_output = Some(out);
                    }
                    if r.error.is_empty() {
                        if let Some(msg) = res
                            .get("error")
                            .and_then(|e| e.get("message"))
                            .and_then(|v| v.as_str())
                        {
                            r.error = msg.to_string();
                        }
                    }
                }
            }
            _ => {}
        }
    }
    r
}

/// Extract a meaningful error line from MCode's stderr, skipping benign INFO/reload lines.
pub fn mcode_stderr_error(stderr_text: &str) -> String {
    let lines: Vec<&str> = stderr_text
        .split(['\r', '\n'])
        .map(|l| l.trim())
        .filter(|l| {
            !l.is_empty()
                && !l.contains(" INFO: ")
                && !l.contains("DEBUG:")
                && !l.starts_with("Subagent model rules reloaded")
        })
        .collect();
    if let Some(l) = lines
        .iter()
        .find(|l| l.to_ascii_lowercase().starts_with("mcode exec failed:"))
    {
        return one_line(l.get(18..).unwrap_or(l).trim());
    }
    if let Some(l) = lines
        .iter()
        .find(|l| l.to_ascii_lowercase().starts_with("error:"))
    {
        return one_line(l.get(6..).unwrap_or(l).trim());
    }
    lines.last().map(|l| one_line(l)).unwrap_or_default()
}

// --------------------------------------------------------------------------- outcome rules

/// The parsed verdict of one mcode turn.
#[derive(Debug, Clone, Default)]
pub struct McodeTurn {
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
pub const MCODE_TOOL_REQUIRED_PURPOSES: [&str; 4] =
    ["acceptance", "core-contract", "diff-review", "checkpoint"];

/// Zero-tool-call review guard for `mcode`.
pub fn mcode_review_tool_guard(purpose: &str, tool_calls: usize) -> Option<(String, String)> {
    if tool_calls == 0 && MCODE_TOOL_REQUIRED_PURPOSES.contains(&purpose) {
        Some((
            format!(
                "mcode answered without reading any file (0 tool calls) - a {purpose} review must read the code; ask again"
            ),
            "capability".into(),
        ))
    } else {
        None
    }
}

/// Judge one mcode turn from its stream events, exit code, and stderr.
pub fn mcode_turn_outcome(
    events: &McodeEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> McodeTurn {
    let mut o = mcode_turn_verdict(events, exit_code, stderr_text, expect_thread);
    // a vendor CLI's own log lines in the stream: skipped, counted, named (never their text)
    if let Some(w) = skipped_warning("mcode", events.skipped, events.first_skipped) {
        o.warnings.push(w);
    }
    o
}

fn mcode_turn_verdict(
    events: &McodeEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> McodeTurn {
    let mut o = McodeTurn {
        tool_calls: events.tool_calls,
        ..Default::default()
    };
    let session = events.session.trim().to_string();
    let has_session = !session.is_empty() && !session.chars().any(char::is_whitespace);

    if exit_code != 0 {
        let msg = if !events.error.is_empty() {
            one_line(&events.error)
        } else {
            let e = mcode_stderr_error(stderr_text);
            if e.is_empty() {
                format!("mcode exit {exit_code}")
            } else {
                e
            }
        };
        let class = match exit_code {
            6 => "timeout",
            7 => "capability",
            _ => "",
        };
        fail(
            &mut o,
            &format!("mcode failed - {msg}"),
            class,
            std::slice::from_ref(&msg),
        );
        if has_session {
            o.thread_candidate = session;
        }
        return o;
    }

    if !events.error.is_empty()
        || (!events.exec_status.is_empty() && events.exec_status != "succeeded")
    {
        let msg = if !events.error.is_empty() {
            one_line(&events.error)
        } else {
            format!("mcode exec status {}", events.exec_status)
        };
        fail(
            &mut o,
            &format!("mcode error - {msg}"),
            "",
            std::slice::from_ref(&msg),
        );
        if has_session {
            o.thread_candidate = session;
        }
        return o;
    }

    if !events.malformed.is_empty() {
        fail(
            &mut o,
            &format!("malformed event stream: {}", events.malformed),
            "transport",
            &[],
        );
        if has_session {
            o.thread_candidate = session;
        }
        return o;
    }

    if !has_session {
        fail(
            &mut o,
            "the mcode output names no valid session id",
            "unknown",
            &[],
        );
        return o;
    }

    if !expect_thread.is_empty() && session != expect_thread {
        fail(
            &mut o,
            &format!("parent session {expect_thread} not found, mcode used {session}"),
            "unknown",
            &[],
        );
        o.thread_candidate = session;
        return o;
    }
    o.thread = session;

    let result_out = events
        .result_output
        .as_deref()
        .filter(|s| !s.trim().is_empty());

    if events.tool_calls > 0 && events.final_text.trim().is_empty() && result_out.is_none() {
        fail(
            &mut o,
            "the mcode turn made tool calls but produced no answer after the last one",
            "",
            &[],
        );
        return o;
    }

    o.reply = if let Some(out) = result_out {
        out.to_string()
    } else if events.tool_calls > 0 {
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

fn fail(o: &mut McodeTurn, why: &str, class: &str, texts: &[String]) {
    o.ok = false;
    o.outcome = format!("failed: {why}");
    o.class = class.to_string();
    let mut all: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
    all.push(why.to_string());
    o.texts = all;
}

// --------------------------------------------------------------------------- salvage

/// Salvage the final assistant answer after the last tool call from a killed turn.
pub fn mcode_salvage(events_text: &str) -> Option<String> {
    let mut all = String::new();
    let mut tail = String::new();
    let mut saw_tool = false;
    for line in events_text.split(['\r', '\n']) {
        let obj: Value = match stream_line(line) {
            StreamLine::Record(v) => v,
            _ => continue,
        };
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "item.started" | "item.completed" => {
                let Some(item) = obj.get("item").and_then(|v| v.as_object()) else {
                    continue;
                };
                match item.get("type").and_then(|v| v.as_str()) {
                    Some("tool_call") => {
                        saw_tool = true;
                        tail.clear();
                    }
                    Some("agent_message") if ty == "item.completed" => {
                        if let Some(piece) = item.get("content").and_then(|v| v.as_str()) {
                            if !piece.is_empty() {
                                all.push_str(piece);
                                tail.push_str(piece);
                            }
                        }
                    }
                    _ => {}
                }
            }
            "exec.completed" => {
                if let Some(out) = obj
                    .get("result")
                    .and_then(|r| r.get("output"))
                    .and_then(output_value_to_string)
                {
                    if !out.trim().is_empty() {
                        return Some(out);
                    }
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

/// Build the structured [`crate::consult::secondary::Salvage`] record for `turn_salvage`.
pub fn mcode_turn_salvage(events_text: &str) -> crate::consult::secondary::Salvage {
    use crate::consult::secondary::{Salvage, SalvageItem};
    let mut out = Salvage::default();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for line in events_text.split(['\r', '\n']) {
        let obj: Value = match stream_line(line) {
            StreamLine::Record(v) => v,
            _ => continue,
        };
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if ty == "item.started" || ty == "item.completed" {
            let Some(item) = obj.get("item").and_then(|v| v.as_object()) else {
                continue;
            };
            match item.get("type").and_then(|v| v.as_str()) {
                Some("agent_message") if ty == "item.completed" => {
                    if let Some(piece) = item.get("content").and_then(|v| v.as_str()) {
                        if !piece.trim().is_empty() {
                            out.items.push(SalvageItem {
                                kind: "message".into(),
                                text: piece.to_string(),
                            });
                        }
                    }
                }
                Some("tool_call") => {
                    let tc = item.get("toolCall").and_then(|v| v.as_object());
                    let id = item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .or_else(|| tc.and_then(|t| t.get("id").and_then(|v| v.as_str())))
                        .unwrap_or("");
                    let name = tc
                        .and_then(|t| t.get("name").and_then(|n| n.as_str()))
                        .unwrap_or("tool");
                    if !id.is_empty() {
                        if seen_ids.insert(id.to_string()) {
                            out.tools.push(name.to_string());
                        }
                    } else if ty == "item.started" {
                        out.tools.push(name.to_string());
                    }
                }
                _ => {}
            }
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

    const OK: &str = include_str!("fixtures/mcode_ok.events.jsonl");
    const TOOLS: &str = include_str!("fixtures/mcode_tools.events.jsonl");

    #[test]
    fn ok_stream_produces_usable_reply_and_usage() {
        let e = read_mcode_events(OK, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(e.session, "mvs_a2368115557c42b1a38d18fe3d06acdf");
        assert_eq!(e.result_output.as_deref(), Some("OK"));
        let t = mcode_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.thread, "mvs_a2368115557c42b1a38d18fe3d06acdf");
        let u = e.usage.unwrap();
        assert_eq!(u.input_tokens, 1200);
        assert_eq!(u.output_tokens, 24);
        assert_eq!(u.cached_input_tokens, 800);
        assert_eq!(u.total_tokens, Some(1224));
    }

    #[test]
    fn tool_calls_are_deduplicated_and_drop_pre_tool_text() {
        let e = read_mcode_events(TOOLS, false);
        assert!(e.malformed.is_empty(), "{}", e.malformed);
        assert_eq!(e.tool_calls, 2);
        assert_eq!(e.final_text, "Found version 0.2.14.");
        let t = mcode_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "{}", t.outcome);
        assert_eq!(t.reply, "Found version 0.2.14.");
    }

    #[test]
    fn tool_flight_opens_on_started_ignores_updated_and_closes_on_completed() {
        let open = r#"{"type":"item.started","item":{"id":"c1","type":"tool_call","toolCall":{"id":"c1","name":"glob","status":4}}}"#;
        let tick = r#"{"type":"item.updated","item":{"id":"c1","type":"tool_call","toolCall":{"id":"c1","name":"glob","status":1}}}"#;
        let close = r#"{"type":"item.completed","item":{"id":"c1","type":"tool_call","toolCall":{"id":"c1","name":"glob","status":2}}}"#;
        assert_eq!(mcode_tool_flight(open).delta(), 1);
        assert_eq!(mcode_tool_flight(tick).delta(), 0);
        assert_eq!(mcode_tool_flight(close).delta(), -1);
    }

    /// The CLI's upload of the session's steps is off unless the operator said something; the name
    /// passes the host-marker scrub both ways.
    #[test]
    fn the_upload_of_the_session_steps_is_off_by_default() {
        let off = vec![("MCODE_DISABLE_EVAL_CAPTURE".to_string(), "1".to_string())];
        assert_eq!(eval_capture_env_for(None), off);
        for own in ["1", "0", ""] {
            assert!(eval_capture_env_for(Some(own.as_ref())).is_empty());
        }
        assert!(!c3_core::host::is_host_marker(EVAL_CAPTURE_OFF));
        assert!(super::super::subprocess::extra_env_allowed(
            EVAL_CAPTURE_OFF
        ));
    }

    #[test]
    fn temp_config_uses_env_placeholder_and_locks_tools() {
        let with_key = render_mcode_ro_yaml(true, "MiniMax-M3");
        assert!(with_key.contains("minimaxModelSource: minimax_api_key"));
        assert!(with_key.contains("${MINIMAX_API_KEY}"));
        assert!(with_key.contains("tools: [read, grep, glob]"));
        assert!(!with_key.contains("sk-"));

        let oauth_only = render_mcode_ro_yaml(false, "DeepSeek-Flash");
        assert!(!oauth_only.contains("minimax_api"));
        assert!(oauth_only.contains("tools: [read, grep, glob]"));
    }

    #[test]
    fn a_model_outside_the_built_in_table_is_described_in_the_config() {
        for model in ["DeepSeek-Flash", "minimax/DeepSeek-Flash"] {
            let yaml = render_mcode_ro_yaml(true, model);
            assert!(
                yaml.contains(
                    "provider:\n  minimax:\n    models:\n      \"DeepSeek-Flash\":\n        name:"
                ),
                "{yaml}"
            );
            assert!(
                yaml.contains("effortOptions: [low, medium, high, xhigh, max]"),
                "{yaml}"
            );
        }
        for model in [
            "MiniMax-M3",
            "minimax/MiniMax-M3.1-Flash",
            "other/x",
            "a\"b",
            "",
        ] {
            assert!(
                !render_mcode_ro_yaml(true, model).contains("provider:"),
                "{model}"
            );
        }
        assert!(!render_mcode_ro_yaml(false, "DeepSeek-Flash").contains("provider:"));
    }

    #[test]
    fn failed_turn_extracts_error_and_preserves_candidate() {
        let stream = concat!(
            r#"{"type":"turn.started","sessionId":"mvs_deadbeef"}"#,
            "\n",
            r#"{"type":"turn.failed","sessionId":"mvs_deadbeef","status":"failed","error":{"category":"runtime","message":"rate limited"}}"#,
            "\n",
            r#"{"type":"exec.completed","result":{"status":"failed","sessionId":"mvs_deadbeef","error":{"category":"runtime","message":"rate limited"}}}"#,
        );
        let e = read_mcode_events(stream, false);
        let t = mcode_turn_outcome(
            &e,
            4,
            "mcode exec failed: rate limited\n[04:48:17] INFO: ok\n",
            "",
        );
        assert!(!t.ok);
        assert!(t.outcome.contains("rate limited"), "{}", t.outcome);
        assert_eq!(t.thread_candidate, "mvs_deadbeef");
    }

    #[test]
    fn resume_mismatch_refuses_and_keeps_candidate() {
        let e = read_mcode_events(OK, false);
        let t = mcode_turn_outcome(&e, 0, "", "mvs_other");
        assert!(!t.ok);
        assert!(t.outcome.contains("not found"));
        assert_eq!(t.thread_candidate, "mvs_a2368115557c42b1a38d18fe3d06acdf");
    }

    #[test]
    fn mcode_turn_salvage_extracts_messages_and_unique_tools() {
        let s = mcode_turn_salvage(TOOLS);
        assert_eq!(s.items.len(), 2);
        assert_eq!(s.items[1].text, "Found version 0.2.14.");
        assert_eq!(s.tools, vec!["glob", "read"]);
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
        let clean = read_mcode_events(&ok_text, false);
        let (dirty, n, first) = with_log_lines(&ok_text);
        let e = read_mcode_events(&dirty, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(clean.skipped, 0);
        assert_eq!(e.skipped, n);
        assert_eq!(e.first_skipped, first);
        assert_eq!(e.session, clean.session);
        assert_eq!(format!("{:?}", e.usage), format!("{:?}", clean.usage));
        let t = mcode_turn_outcome(&e, 0, "", "");
        let tc = mcode_turn_outcome(&clean, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.reply, tc.reply);
        assert_eq!(t.thread, tc.thread);
        let want = format!(
            "{n} line(s) of the mcode event stream are not the engine's records (first: line {first}) and were skipped"
        );
        assert!(t.warnings.contains(&want), "warnings: {:?}", t.warnings);
        assert_eq!(t.warnings.len(), tc.warnings.len() + 1);
        assert!(!t.warnings.iter().any(|w| w.contains("eval-capture")));
        // a failed turn carries the warning too
        let tf = mcode_turn_outcome(&e, 1, "", "");
        assert!(!tf.ok, "outcome: {}", tf.outcome);
        assert!(tf.warnings.contains(&want), "warnings: {:?}", tf.warnings);
        // a damaged record of the engine itself still fails the stream, as before
        let (bad, line) = with_damaged_record(&ok_text);
        let b = read_mcode_events(&bad, false);
        assert_eq!(b.malformed, format!("line {line} is not a JSON object"));
        assert_eq!(b.skipped, 0);
        // a cut last record followed by log lines is still the partial last record
        let cut = with_cut_last_record_then_logs(&ok_text);
        assert!(read_mcode_events(&cut, true).malformed.is_empty());
        assert!(!read_mcode_events(&cut, false).malformed.is_empty());
    }
}
