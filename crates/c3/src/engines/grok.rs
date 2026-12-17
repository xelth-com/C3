//! The `grok` engine adapter: run one Grok Build CLI turn (`grok --prompt-file ...
//! --output-format streaming-json`) and turn its streaming-json event stream into an
//! [`AttemptOutcome`].
//!
//! The argv is the plugin's (built by [`c3_core::engine::SubprocessEngine`]); the prompt is the
//! `--prompt-file` named in the argv and stdin stays empty (like muse). The streaming-json records
//! ([`super::subprocess`] captured them to `.events.jsonl`) are parsed by [`read_grok_events`]
//! (the reply is the concatenated `text` events, the thread id is READ from the `end` event -
//! grok ignores a caller-supplied session id for a new conversation) and judged by
//! [`grok_turn_outcome`].
//!
//! Grok bills the SuperGrok subscription through the grok.com oauth sign-in; an xAI API key the
//! child would inherit (`XAI_API_KEY` / `GROK_CODE_XAI_API_KEY`) bills per token. The adapter's
//! BILLING GUARD removes those variables from the child's environment ([`grok_child_env`]) unless
//! the operator opts in with `C3_GROK_ALLOW_API_KEY=1`. Grok has no denial retry (its write/shell
//! tools are disallowed); read-only is enforced by the orchestrator's [`super::tree_check`].

use std::path::{Path, PathBuf};

use c3_core::engine::{
    AttemptOutcome, Capabilities, ConversationId, ConversationTrust, Engine, EngineError,
    EngineKind, LaunchPlan, Mode, RawReply, Reply, Request, StructuredReply, SubprocessEngine,
    TurnKind, TurnRequest, GROK_ALLOW_API_KEY_VAR, GROK_API_KEY_VARS,
};
use c3_core::health::{convert_from_provider_error_text, provider_failure_class};
use c3_core::ledger::Usage;
use serde_json::Value;

use super::codex::TurnFiles;
use super::stream::{last_record_line, skipped_warning, stream_line, StreamLine};
use super::subprocess::{run_turn, SpawnRequest, ToolFlight};

/// The runtime `grok` engine: the resolved launcher, the working directory (repo root) and the
/// per-turn stream files. `plan`/`capabilities` delegate to the core [`SubprocessEngine`].
#[derive(Clone)]
pub struct GrokEngine {
    pub launcher: String,
    pub cwd: PathBuf,
    /// The primary turn's streams.
    pub primary: TurnFiles,
    /// The secondary turn's streams (format repair / timeout continuation).
    pub secondary: TurnFiles,
    /// The stall cut in seconds for the PRIMARY turn (`0` = off).
    pub stall_sec: i64,
    /// The consultation purpose (`acceptance`, `framing`, ...). The zero-tool-call review guard
    /// ([`grok_review_tool_guard`]) reads it on the PRIMARY turn; empty / irrelevant for a
    /// secondary (format-repair / continuation) turn.
    pub purpose: String,
    /// (C3) A `raw` consultation (no reply contract): the soft read nudge ([`grok_read_nudge`]) is
    /// suppressed for it. Irrelevant for a secondary turn.
    pub raw: bool,
    /// The operator's kick file for the PRIMARY turn (`None` = no kick watch).
    pub kick_path: Option<PathBuf>,
    /// Called once per turn, right after the child spawns and before it is waited on.
    pub on_running: Option<std::sync::Arc<crate::engines::subprocess::OnRunning>>,
    /// Told around every tree kill of a turn (`SpawnRequest::on_kill`).
    pub on_kill: Option<super::subprocess::KillHook>,
}

/// Whether the operator opted a grok child's xAI API key in (`C3_GROK_ALLOW_API_KEY=1`): then the
/// key route is allowed and the API key is left in the child's environment.
pub fn grok_allow_api_key() -> bool {
    std::env::var(GROK_ALLOW_API_KEY_VAR)
        .map(|v| v.trim() == "1")
        .unwrap_or(false)
}

/// (BILLING GUARD) The child environment for a grok turn: this process's environment, with the
/// xAI API-key variables ([`GROK_API_KEY_VARS`]) removed unless the operator opted in. The host
/// markers are scrubbed separately by [`run_turn`]. A non-UTF-8 variable (vanishingly rare on
/// Windows, and none grok needs) is dropped.
pub fn grok_child_env() -> Vec<(String, String)> {
    let strip = !grok_allow_api_key();
    std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .filter(|(k, _)| !(strip && GROK_API_KEY_VARS.iter().any(|g| k.eq_ignore_ascii_case(g))))
        .collect()
}

/// One grok streaming-json line's effect on the tool calls in flight (`Update-ToolFlight`): a
/// `tool_call` opens a call (key `grok:<toolCallId>`, label `grok <toolName> <id>`); a
/// `tool_call_update` whose `status` is `completed`/`failed` closes it (a `null` status is a
/// progress update, neutral). Suspends the stall timer while a grok tool call runs.
pub fn grok_tool_flight(line: &str) -> ToolFlight {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return ToolFlight::None,
    };
    let t = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let id = v
        .get("toolCallId")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    match t {
        "tool_call" => {
            let name = v.get("toolName").and_then(|n| n.as_str()).unwrap_or("tool");
            if id.is_empty() {
                ToolFlight::Open {
                    key: format!("grok-tool:{name}#"),
                    label: format!("grok {name}"),
                }
            } else {
                ToolFlight::Open {
                    key: format!("grok:{id}"),
                    label: format!("grok {name} {id}"),
                }
            }
        }
        "tool_call_update" => {
            let status = v.get("status").and_then(|s| s.as_str()).unwrap_or("");
            if status == "completed" || status == "failed" {
                ToolFlight::Close {
                    key: if id.is_empty() {
                        String::new()
                    } else {
                        format!("grok:{id}")
                    },
                    fallback_prefix: String::new(),
                }
            } else {
                ToolFlight::None
            }
        }
        _ => ToolFlight::None,
    }
}

impl GrokEngine {
    fn inner(&self) -> SubprocessEngine {
        SubprocessEngine::new(EngineKind::Grok)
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
    pub fn run_detailed(&self, turn: &TurnRequest) -> Result<GrokRun, EngineError> {
        let args = self.run_argv(turn)?;
        let files = self.files_for(turn.kind);
        let timeout = std::time::Duration::from_secs_f64(turn.request.timeout_sec.max(0.0));
        let is_primary = matches!(turn.kind, TurnKind::Primary);
        let td = |l: &str| grok_tool_flight(l);
        // (BILLING GUARD) the child env with the xAI API keys stripped unless opted in.
        let child_env = grok_child_env();
        let spawn = SpawnRequest {
            launcher: &self.launcher,
            argv: &args,
            cwd: &self.cwd,
            prompt_delivery: self.inner().capabilities().prompt_delivery, // PromptFile: empty stdin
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
            env: Some(&child_env),
            // The schema TEXT travels in argv (`--json-schema`): quote it by the C runtime rules on
            // a batch launcher, as the claude engine does.
            crt_quote: true,
            extra_env: &[],
            budget: None,
        };
        let result = run_turn(&spawn);

        if !result.started {
            return Ok(GrokRun {
                outcome: AttemptOutcome::LaunchFailed {
                    child_exists: false,
                    message: result
                        .error
                        .unwrap_or_else(|| "the grok process did not start".into()),
                },
                turn: GrokTurn::default(),
            });
        }

        let events_text = read_text(&files.events);
        use super::subprocess::TurnStop;
        let killed = !matches!(result.stop, TurnStop::Exited);
        let allow_partial = killed || result.exit_code != Some(0);
        let events = read_grok_events(&events_text, allow_partial);

        if killed {
            let conversation = if is_uuid(&events.session) {
                ConversationTrust::Candidate(ConversationId(events.session.clone()))
            } else {
                ConversationTrust::None
            };
            let partial = grok_salvage(&events_text);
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
            return Ok(GrokRun {
                outcome,
                turn: GrokTurn::default(),
            });
        }

        let exit_code = result.exit_code.unwrap_or(-1);
        let expect_thread = Self::expect_thread(turn);
        let mut t = grok_turn_outcome(&events, exit_code, &result.stderr, &expect_thread);
        t.wall_seconds = result.wall_seconds;
        // The zero-tool-call guard: a PRIMARY turn that produced a usable reply without reading any
        // file cannot have checked anything - on a review purpose it cannot have read the code, and
        // on any other non-raw purpose it cannot have read the brief (live-tested: a no-read grok
        // reply invents code and citations, it is not a weaker answer). Downgrade it to a
        // `capability` failure, keeping the reply (and thread) for the record; the orchestrator then
        // drives the read-insist re-ask. Secondary turns (a convert-only format repair, a timeout
        // continuation) are exempt - the reading happened on the primary turn. Raw consultations are
        // exempt on the non-review purposes (no reply contract, no brief duty).
        if is_primary && t.ok {
            if let Some((why, class)) =
                grok_review_tool_guard(self.raw, &self.purpose, events.tool_calls)
            {
                fail(&mut t, &why, &class, &[]);
                // (C3) the orchestrator reads this to drive the read-insist re-ask before failing.
                t.review_guard_fired = true;
            }
        }
        let outcome = to_outcome(&t, &events, files, result.wall_seconds, exit_code);
        Ok(GrokRun { outcome, turn: t })
    }
}

/// One turn's outcome plus its parsed detail.
#[derive(Debug, Clone)]
pub struct GrokRun {
    pub outcome: AttemptOutcome,
    pub turn: GrokTurn,
}

fn to_outcome(
    t: &GrokTurn,
    events: &GrokEvents,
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
            usage: events.usage.clone(),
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

impl Engine for GrokEngine {
    fn capabilities(&self) -> Capabilities {
        self.inner().capabilities()
    }

    fn plan(&self, request: &Request) -> Result<LaunchPlan, EngineError> {
        self.inner().plan(request)
    }

    fn precheck(&self, _turn: &TurnRequest) -> Result<(), EngineError> {
        // Grok has no launch refusal: the billing guard is the child-env key strip
        // ([`grok_child_env`]), not a block. The sign-in is reported by `providers`.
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

const UUID_RE: &str =
    r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$";

fn is_uuid(s: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(UUID_RE).unwrap())
        .is_match(s)
}

fn re(pat: &str) -> regex::Regex {
    regex::Regex::new(pat).unwrap()
}

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

/// The normalized record of one `grok ... --output-format streaming-json` stream.
#[derive(Debug, Clone, Default)]
pub struct GrokEvents {
    pub records: usize,
    /// The number of `tool_call` events (a read_file / list_dir / grep the model issued) over the
    /// stream - the evidence that it read the code. A `tool_call_update` is not counted.
    pub tool_calls: usize,
    /// Why the stream is malformed (`''` when well-formed).
    pub malformed: String,
    /// Lines of the stream that are not the engine's records (a log line the vendor CLI printed into
    /// it), skipped; the first one's number (1-based), 0 for none.
    pub skipped: usize,
    pub first_skipped: usize,
    /// The reply text: the concatenated `text` events, in order (the whole stream, for salvage).
    pub text: String,
    /// (C3) The FINAL answer text: the `text` events that follow the LAST `tool_call` (all of them
    /// when the turn made no tool call). Grok under `--json-schema` may emit a schema-shaped PROGRESS
    /// note before it reads, then the real answer after reading; the reply is this tail so an interim
    /// placeholder is never taken as the answer when a later final one exists.
    pub final_text: String,
    /// The session id of the `end` event (`''` when none).
    pub session: String,
    /// The `stopReason` of the `end` event (`end_turn`, `max_turn_requests`, ...).
    pub stop_reason: String,
    /// An `end` event was seen.
    pub has_end: bool,
    /// The message of an `error` event (a fatal/startup error; no `end` follows).
    pub error: String,
    /// The token usage: the `end` event's cumulative usage, else the last `usage` event.
    pub usage: Option<Usage>,
}

/// Map a grok `usage` object to the ledger [`Usage`]. `total` carries the `end` event's
/// `total_tokens` (a per-call `usage` event has none).
fn grok_usage(u: &Value) -> Option<Usage> {
    let o = u.as_object()?;
    let get = |name: &str| -> i64 { o.get(name).and_then(|v| v.as_i64()).unwrap_or(0) };
    Some(Usage {
        input_tokens: get("input_tokens"),
        cached_input_tokens: get("cache_read_input_tokens"),
        output_tokens: get("output_tokens"),
        reasoning_output_tokens: get("reasoning_tokens"),
        total_tokens: o.get("total_tokens").and_then(|v| v.as_i64()),
        extra: Default::default(),
    })
}

/// Parse one grok streaming-json stream. `allow_partial_last` lets the last non-empty line be
/// truncated (a killed / non-zero-exit turn).
pub fn read_grok_events(events_text: &str, allow_partial_last: bool) -> GrokEvents {
    let mut r = GrokEvents::default();
    let lines: Vec<&str> = events_text.split(['\r', '\n']).collect();
    let last_idx = last_record_line(&lines);
    let mut end_count = 0usize;
    let mut last_usage: Option<Usage> = None;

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
        let kind = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "tool_call" => {
                r.tool_calls += 1;
                // a new read begins: any text so far was an interim note, not the final answer.
                r.final_text.clear();
            }
            "available_commands" | "thought" | "tool_call_update" | "max_turns_reached" => {}
            "text" => {
                if let Some(d) = obj.get("data").and_then(|v| v.as_str()) {
                    r.text.push_str(d);
                    r.final_text.push_str(d);
                }
            }
            "error" => {
                if r.error.is_empty() {
                    r.error = obj
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
            "usage" => {
                if let Some(u) = obj.get("usage") {
                    last_usage = grok_usage(u);
                }
            }
            "end" => {
                end_count += 1;
                r.has_end = true;
                r.session = obj
                    .get("sessionId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                r.stop_reason = obj
                    .get("stopReason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Some(u) = obj.get("usage") {
                    r.usage = grok_usage(u);
                }
            }
            _ => {}
        }
    }

    if end_count > 1 && r.malformed.is_empty() {
        r.malformed = format!("{end_count} end events (exactly one expected)");
    }
    if r.usage.is_none() {
        r.usage = last_usage;
    }
    r
}

// --------------------------------------------------------------------------- outcome rules

/// The failure rules of one grok turn. `denied_empty` is always false (grok has no denial retry).
#[derive(Debug, Clone, Default)]
pub struct GrokTurn {
    pub ok: bool,
    pub outcome: String,
    pub class: String,
    pub texts: Vec<String>,
    pub thread: String,
    pub thread_candidate: String,
    pub reply: String,
    pub structured: bool,
    /// The number of `tool_call` events over the stream (the review guard's input).
    pub tool_calls: usize,
    /// (C3) The zero-tool-call guard fired on this PRIMARY turn: the reply was otherwise usable but
    /// read no file, so the orchestrator re-asks (read-insist) before the failure stands.
    pub review_guard_fired: bool,
    pub warnings: Vec<String>,
    /// (A1) The turn's own wall time in seconds (set by [`GrokEngine::run_detailed`]; `0.0` from
    /// [`grok_turn_outcome`] alone). A guard failure's `ProviderFailure` outcome carries no wall, so
    /// the orchestrator reads this one.
    pub wall_seconds: f64,
}

/// The consultation purposes whose grok reply must be backed by reading the code: a zero-tool-call
/// answer to one of these cannot have checked anything, so it is not a usable review. (Every other
/// non-raw purpose is also guarded - see [`grok_review_tool_guard`] - but these four keep the
/// review-specific wording and apply even to a `raw` consultation.)
pub const GROK_TOOL_REQUIRED_PURPOSES: [&str; 4] =
    ["acceptance", "core-contract", "diff-review", "checkpoint"];

/// The zero-tool-call guard decision (pure). A PRIMARY grok turn that made zero tool calls over the
/// whole run is forced to a `capability` failure (`why`, `class`) - a reviewer-quality / capability
/// failure (the same class as grok's `max_turn_requests`) that does NOT mark the provider
/// unavailable (only `quota`/`auth` set a health outage window) - when either:
///   * the purpose is one of [`GROK_TOOL_REQUIRED_PURPOSES`] (a review: it cannot have read the
///     code), raw or not; or
///   * the consultation is NOT `raw` (any other purpose: it cannot have read the brief - a no-read
///     grok reply fabricates code and citations).
///
/// A `raw` consultation of a non-review purpose is exempt. `None` when the guard does not fire (at
/// least one tool call, or a raw non-review turn).
pub fn grok_review_tool_guard(
    raw: bool,
    purpose: &str,
    tool_calls: usize,
) -> Option<(String, String)> {
    if tool_calls != 0 {
        return None;
    }
    if GROK_TOOL_REQUIRED_PURPOSES.contains(&purpose) {
        return Some((
            format!(
                "grok answered in one model call without reading any file (0 tool calls) - a {purpose} review must read the code; ask again"
            ),
            "capability".into(),
        ));
    }
    if !raw {
        return Some((
            "grok answered in one model call without reading any file (0 tool calls) - it cannot have read the brief; ask again".to_string(),
            "capability".into(),
        ));
    }
    None
}

/// Judge one grok turn. `expect_thread` is the session a resume must land on.
pub fn grok_turn_outcome(
    events: &GrokEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> GrokTurn {
    let mut o = grok_turn_verdict(events, exit_code, stderr_text, expect_thread);
    // a vendor CLI's own log lines in the stream: skipped, counted, named (never their text)
    if let Some(w) = skipped_warning("grok", events.skipped, events.first_skipped) {
        o.warnings.push(w);
    }
    o
}

fn grok_turn_verdict(
    events: &GrokEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> GrokTurn {
    let mut o = GrokTurn {
        tool_calls: events.tool_calls,
        ..Default::default()
    };
    let lines: Vec<String> = stderr_text
        .split(['\r', '\n'])
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let warn_re = re(r"(?i)^(grok:\s*)?warning:");
    let warn_lines: Vec<String> = lines
        .iter()
        .filter(|l| warn_re.is_match(l))
        .cloned()
        .collect();
    let stderr_tail = lines.last().cloned().unwrap_or_default();

    let session = &events.session;
    let is_uuid_session = is_uuid(session);

    // An `error` event (bad model id, not signed in, ...) is a fatal start failure: no `end`, no
    // session.
    if !events.error.is_empty() {
        fail(
            &mut o,
            &format!("grok error - {}", one_line(&events.error)),
            "",
            std::slice::from_ref(&events.error),
        );
        return o;
    }

    if exit_code != 0 {
        // The commonest non-zero exit is the model running out of turns (`max_turn_requests`),
        // which still carries the session and the partial reply.
        if events.stop_reason == "max_turn_requests" {
            fail(
                &mut o,
                "grok reached its --max-turns before finishing (max_turn_requests)",
                "capability",
                &[],
            );
            o.reply = events.text.clone();
            if is_uuid_session && (expect_thread.is_empty() || session == expect_thread) {
                o.thread = session.clone();
            } else if is_uuid_session {
                o.thread_candidate = session.clone();
            }
            return o;
        }
        let tail = if stderr_tail.is_empty() {
            String::new()
        } else {
            format!(" - {}", one_line(&stderr_tail))
        };
        fail(
            &mut o,
            &format!("grok exit {exit_code}{tail}"),
            "",
            std::slice::from_ref(&stderr_tail),
        );
        if is_uuid_session {
            o.thread_candidate = session.clone();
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
        if is_uuid_session {
            o.thread_candidate = session.clone();
        }
        return o;
    }
    if !events.has_end {
        let tail = if stderr_tail.is_empty() {
            String::new()
        } else {
            format!(" - {}", one_line(&stderr_tail))
        };
        fail(
            &mut o,
            &format!("no end event in the grok stream{tail}"),
            "",
            std::slice::from_ref(&stderr_tail),
        );
        return o;
    }
    if session.is_empty() {
        fail(
            &mut o,
            "the grok event stream names no session (the end event has no sessionId)",
            "unknown",
            &[],
        );
        return o;
    }
    if !expect_thread.is_empty() && session != expect_thread {
        fail(
            &mut o,
            &format!("parent session {expect_thread} not found, grok started {session}"),
            "unknown",
            &[],
        );
        if is_uuid_session {
            o.thread_candidate = session.clone();
        }
        return o;
    }
    if events.stop_reason != "end_turn" {
        let sr = if events.stop_reason.is_empty() {
            "(none)".to_string()
        } else {
            events.stop_reason.clone()
        };
        fail(&mut o, &format!("grok stopped: {sr}"), "", &[]);
        if is_uuid_session {
            o.thread = session.clone();
        }
        return o;
    }
    if !is_uuid_session {
        fail(
            &mut o,
            &format!("the session id '{session}' is not a uuid"),
            "unknown",
            &[],
        );
        return o;
    }
    o.thread = session.clone();
    // (F03-1) A turn that made tool calls but produced NO text after the last one has no final
    // answer: the pre-tool text was an interim schema-shaped progress note, never the reply. Fail it
    // the way a stream that ended without an answer is failed - do not let the placeholder stand in
    // as the answer. A zero-tool turn keeps `final_text == text` and is owned by the zero-tool
    // review guard (run_detailed).
    // The failure's evidence is the reason alone, NOT the reviewer's interim text: `texts` feed the
    // failure message and its class, and a placeholder that mentions "quota", "timeout" or "auth"
    // would otherwise be recorded as that provider failure (and mark the provider unavailable). The
    // interim text stays in the events file.
    if events.tool_calls > 0 && events.final_text.trim().is_empty() {
        fail(
            &mut o,
            "the grok turn made tool calls but produced no answer after the last one",
            "",
            &[],
        );
        return o;
    }
    // The reply is the FINAL answer (the text after the last tool call); an interim schema-shaped
    // progress note written before the reading is dropped. With no tool call `final_text == text`.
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
    o.warnings = warn_lines.iter().map(|w| one_line(w)).collect();
    o
}

fn fail(o: &mut GrokTurn, why: &str, class: &str, texts: &[String]) {
    o.ok = false;
    o.outcome = format!("failed: {why}");
    o.class = class.to_string();
    let mut all: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
    all.push(why.to_string());
    o.texts = all;
}

// --------------------------------------------------------------------------- salvage

/// Salvage the reply text of a killed turn: the final answer, i.e. the `text` events AFTER the last
/// `tool_call` (an interim schema-shaped progress note written before the reading is never salvaged).
/// With no tool call it is all the text. `None` when that tail is empty - so a turn that read and
/// then died with only pre-tool text salvages nothing, and its placeholder never becomes the reply.
pub fn grok_salvage(events_text: &str) -> Option<String> {
    let mut all = String::new();
    let mut tail = String::new();
    let mut saw_tool_call = false;
    for line in events_text.split(['\r', '\n']) {
        let obj: Value = match stream_line(line) {
            StreamLine::Record(v) => v,
            _ => continue,
        };
        match obj.get("type").and_then(|v| v.as_str()) {
            Some("tool_call") => {
                saw_tool_call = true;
                // a new read begins: any text so far was an interim note, not the final answer.
                tail.clear();
            }
            Some("text") => {
                if let Some(d) = obj.get("data").and_then(|v| v.as_str()) {
                    all.push_str(d);
                    tail.push_str(d);
                }
            }
            _ => {}
        }
    }
    let chosen = if saw_tool_call { tail } else { all };
    if chosen.trim().is_empty() {
        None
    } else {
        Some(chosen)
    }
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

    const OK: &str = include_str!("fixtures/grok_ok.events.jsonl");
    const SCHEMA: &str = include_str!("fixtures/grok_schema.events.jsonl");
    const TOOLS_MAXTURNS: &str = include_str!("fixtures/grok_tools_maxturns.events.jsonl");
    const ERROR: &str = include_str!("fixtures/grok_error.events.jsonl");

    #[test]
    fn ok_stream_is_a_usable_reply_with_usage_and_session() {
        let e = read_grok_events(OK, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert!(e.has_end);
        assert_eq!(e.stop_reason, "end_turn");
        assert!(is_uuid(&e.session));
        assert_eq!(e.text, "OK");
        let u = e.usage.clone().expect("usage from the end event");
        assert_eq!(u.input_tokens, 17701);
        assert_eq!(u.output_tokens, 127);
        assert_eq!(u.cached_input_tokens, 1664);
        assert_eq!(u.reasoning_output_tokens, 126);
        assert_eq!(u.total_tokens, Some(19492));
        let t = grok_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.reply, "OK");
        assert_eq!(t.thread, e.session);
    }

    #[test]
    fn schema_stream_concatenates_the_text_chunks_into_one_object() {
        let e = read_grok_events(SCHEMA, false);
        assert!(e.malformed.is_empty());
        assert_eq!(e.text, r#"{"answer":"forty-two","n":42}"#);
        let t = grok_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert!(t.structured, "the reply is a JSON object");
    }

    #[test]
    fn max_turns_is_a_capability_failure_that_keeps_the_session_and_the_partial() {
        let e = read_grok_events(TOOLS_MAXTURNS, false);
        assert!(e.has_end);
        assert_eq!(e.stop_reason, "max_turn_requests");
        assert!(is_uuid(&e.session));
        // The tool-call chatter is concatenated into the (non-empty) partial reply.
        assert!(!e.text.trim().is_empty());
        let t = grok_turn_outcome(&e, 1, "", "");
        assert!(!t.ok);
        assert_eq!(t.class, "capability");
        assert!(t.outcome.contains("max_turn_requests"));
        assert_eq!(t.thread, e.session);
        assert!(!t.reply.trim().is_empty(), "the partial reply is kept");
    }

    #[test]
    fn error_event_is_a_failure_with_the_message_and_no_thread() {
        let e = read_grok_events(ERROR, true);
        assert!(!e.error.is_empty());
        assert!(e.error.contains("unknown model id"));
        assert!(!e.has_end);
        let t = grok_turn_outcome(&e, 1, "", "");
        assert!(!t.ok);
        assert!(t.outcome.contains("grok error"));
        assert!(t.thread.is_empty());
        assert!(t.thread_candidate.is_empty());
    }

    #[test]
    fn tool_calls_counts_tool_call_events_only() {
        // A fixture line set: two tool_call events (a read_file and a grep), their updates (not
        // counted), a thought and text, and the end.
        let stream = concat!(
            r#"{"type":"thought","data":"planning"}"#,
            "\n",
            r#"{"type":"tool_call","toolCallId":"c1","toolName":"read_file","status":"pending"}"#,
            "\n",
            r#"{"type":"tool_call_update","toolCallId":"c1","status":null}"#,
            "\n",
            r#"{"type":"tool_call_update","toolCallId":"c1","status":"completed"}"#,
            "\n",
            r#"{"type":"tool_call","toolCallId":"c2","toolName":"grep","status":"pending"}"#,
            "\n",
            r#"{"type":"tool_call_update","toolCallId":"c2","status":"completed"}"#,
            "\n",
            r#"{"type":"text","data":"done"}"#,
            "\n",
            r#"{"type":"end","stopReason":"end_turn","sessionId":"11111111-2222-3333-4444-555555555555","usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}}"#,
        );
        let e = read_grok_events(stream, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(e.tool_calls, 2, "two tool_call events, updates not counted");
        let t = grok_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.tool_calls, 2, "the count rides the turn");

        // A zero-tool-call stream (the incident shape): a thought and text, no tool_call.
        let zero = read_grok_events(OK, false);
        assert_eq!(zero.tool_calls, 0);
    }

    #[test]
    fn reply_is_the_final_answer_after_the_last_tool_call_not_an_interim_placeholder() {
        // Grok under --json-schema may write a schema-shaped PROGRESS note first, then read, then
        // the real answer. The reply must be the answer after the last tool call, not the
        // placeholder; the whole-stream text still keeps both (for salvage).
        let stream = concat!(
            r#"{"type":"text","data":"{\"verdict\":\"HOLD\",\"reply_markdown\":\"reading now\"}"}"#,
            "\n",
            r#"{"type":"tool_call","toolCallId":"c1","toolName":"read_file","status":"pending"}"#,
            "\n",
            r#"{"type":"tool_call_update","toolCallId":"c1","status":"completed"}"#,
            "\n",
            r#"{"type":"text","data":"{\"verdict\":\"ADVISE\",\"reply_markdown\":\"the real review\"}"}"#,
            "\n",
            r#"{"type":"end","stopReason":"end_turn","sessionId":"11111111-2222-3333-4444-555555555555","usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}}"#,
        );
        let e = read_grok_events(stream, false);
        assert_eq!(e.tool_calls, 1);
        assert!(
            e.final_text.contains("ADVISE") && !e.final_text.contains("HOLD"),
            "final_text = {}",
            e.final_text
        );
        assert!(
            e.text.contains("HOLD") && e.text.contains("ADVISE"),
            "{}",
            e.text
        );
        let t = grok_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert!(
            t.reply.contains("ADVISE") && !t.reply.contains("HOLD"),
            "reply = {}",
            t.reply
        );
    }

    #[test]
    fn tool_calls_then_no_post_tool_text_is_not_a_usable_reply() {
        // (F03-1) A turn that wrote a placeholder, made a tool call, then ended with NO text after
        // the last tool call has no final answer. It must FAIL (not take the placeholder as the
        // answer), with the reason as its only evidence. tool_calls > 0 so the zero-tool guard
        // does not own this case - grok_turn_outcome must.
        let stream = concat!(
            r#"{"type":"text","data":"{\"verdict\":\"HOLD\",\"reply_markdown\":\"reading the quota and rate limit code now\"}"}"#,
            "\n",
            r#"{"type":"tool_call","toolCallId":"c1","toolName":"read_file","status":"pending"}"#,
            "\n",
            r#"{"type":"tool_call_update","toolCallId":"c1","status":"completed"}"#,
            "\n",
            r#"{"type":"end","stopReason":"end_turn","sessionId":"11111111-2222-3333-4444-555555555555","usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}}"#,
        );
        let e = read_grok_events(stream, false);
        assert_eq!(e.tool_calls, 1);
        assert!(
            e.final_text.trim().is_empty(),
            "no text after the last tool call"
        );
        let t = grok_turn_outcome(&e, 0, "", "");
        assert!(
            !t.ok,
            "a turn with no answer after its last tool call is not usable"
        );
        assert!(
            t.reply.trim().is_empty(),
            "the placeholder is not the reply"
        );
        // The failure's evidence is the reason, never the reviewer's interim text: a placeholder
        // that mentions "quota" must not turn this into a quota failure of the provider.
        assert!(
            !t.texts.iter().any(|x| x.contains("HOLD")),
            "the pre-tool text is not failure evidence: {:?}",
            t.texts
        );
        match to_outcome(&t, &e, &TurnFiles::default(), 1.0, 0) {
            AttemptOutcome::ProviderFailure { failure, .. } => {
                assert_eq!(failure.class, "unknown", "message: {}", failure.message);
                assert!(
                    failure
                        .message
                        .contains("produced no answer after the last one"),
                    "message: {}",
                    failure.message
                );
            }
            _ => panic!("a rejected turn is a provider failure"),
        }
        // The thread is still recorded (the stream named a valid session).
        assert_eq!(t.thread, e.session);
    }

    #[test]
    fn review_tool_guard_fires_for_reviews_raw_or_not_and_non_review_only_when_non_raw() {
        // acceptance / 0 tool calls -> the guard fires with the review wording (raw or not).
        let (why, class) = grok_review_tool_guard(false, "acceptance", 0).expect("acceptance/0");
        assert!(
            why.contains("0 tool calls") && why.contains("a acceptance review must read the code"),
            "message: {why}"
        );
        assert_eq!(class, "capability");
        assert!(
            grok_review_tool_guard(true, "acceptance", 0).is_some(),
            "a review purpose fires even raw"
        );
        // acceptance / 3 tool calls -> usable (it read the code).
        assert!(grok_review_tool_guard(false, "acceptance", 3).is_none());
        // the four review purposes fire at 0 tools (raw or not) and never at >= 1.
        for p in GROK_TOOL_REQUIRED_PURPOSES {
            assert!(grok_review_tool_guard(false, p, 0).is_some(), "{p}/0 fires");
            assert!(
                grok_review_tool_guard(true, p, 0).is_some(),
                "{p}/0 raw fires"
            );
            assert!(
                grok_review_tool_guard(false, p, 1).is_none(),
                "{p}/1 usable"
            );
        }
        // A non-review purpose fires only when NON-raw, with the brief wording.
        for p in ["framing", "decision", "stuck", "chore", ""] {
            let (why, class) = grok_review_tool_guard(false, p, 0).expect("non-raw non-review/0");
            assert!(
                why.contains("0 tool calls") && why.contains("it cannot have read the brief"),
                "non-review wording for {p}: {why}"
            );
            assert_eq!(class, "capability");
            // raw is exempt on a non-review purpose.
            assert!(
                grok_review_tool_guard(true, p, 0).is_none(),
                "raw {p}/0 exempt"
            );
            // at least one tool call -> usable.
            assert!(
                grok_review_tool_guard(false, p, 1).is_none(),
                "{p}/1 usable"
            );
            assert!(
                grok_review_tool_guard(false, p, 7).is_none(),
                "{p}/7 usable"
            );
        }
    }

    #[test]
    fn tool_flight_opens_on_tool_call_and_closes_on_completion() {
        let open = r#"{"type":"tool_call","toolCallId":"call-1","toolName":"read_file","status":"pending"}"#;
        let progress = r#"{"type":"tool_call_update","toolCallId":"call-1","status":null}"#;
        let done = r#"{"type":"tool_call_update","toolCallId":"call-1","status":"completed"}"#;
        assert_eq!(grok_tool_flight(open).delta(), 1);
        assert_eq!(grok_tool_flight(progress).delta(), 0);
        assert_eq!(grok_tool_flight(done).delta(), -1);
        assert_eq!(grok_tool_flight(r#"{"type":"text","data":"x"}"#).delta(), 0);
        assert_eq!(grok_tool_flight("garbage").delta(), 0);
    }

    #[test]
    fn salvage_is_the_text_after_the_last_tool_call() {
        // With no tool call, salvage is all the text.
        let s = concat!(
            r#"{"type":"text","data":"half "}"#,
            "\n",
            r#"{"type":"thought","data":"ignored"}"#,
            "\n",
            r#"{"type":"text","data":"reply"}"#,
        );
        assert_eq!(grok_salvage(s).as_deref(), Some("half reply"));
        assert!(grok_salvage("").is_none());

        // (F02-5) A placeholder, a tool call, then a partial final answer: salvage is only the tail
        // after the last tool call - the pre-read placeholder is never salvaged.
        let read_then_tail = concat!(
            r#"{"type":"text","data":"placeholder note"}"#,
            "\n",
            r#"{"type":"tool_call","toolCallId":"c1","toolName":"read_file","status":"pending"}"#,
            "\n",
            r#"{"type":"text","data":"the real review"}"#,
        );
        assert_eq!(
            grok_salvage(read_then_tail).as_deref(),
            Some("the real review")
        );

        // A placeholder, a tool call, then NOTHING: the tail is empty, so salvage is None (the
        // placeholder is not resurrected as the reply).
        let read_then_nothing = concat!(
            r#"{"type":"text","data":"placeholder note"}"#,
            "\n",
            r#"{"type":"tool_call","toolCallId":"c1","toolName":"read_file","status":"pending"}"#,
        );
        assert!(grok_salvage(read_then_nothing).is_none());
    }

    #[test]
    fn child_env_strips_the_api_keys_unless_opted_in() {
        // Env mutation is global, so one sequential test covers both arms.
        let key = GROK_API_KEY_VARS[0];
        let prev_key = std::env::var(key).ok();
        let prev_allow = std::env::var(GROK_ALLOW_API_KEY_VAR).ok();

        std::env::set_var(key, "xai-xxx");
        std::env::remove_var(GROK_ALLOW_API_KEY_VAR);
        let env = grok_child_env();
        assert!(
            !env.iter().any(|(k, _)| k.eq_ignore_ascii_case(key)),
            "the API key must be stripped by default"
        );

        std::env::set_var(GROK_ALLOW_API_KEY_VAR, "1");
        let env = grok_child_env();
        assert!(
            env.iter()
                .any(|(k, v)| k.eq_ignore_ascii_case(key) && v == "xai-xxx"),
            "with the opt-in the API key is kept"
        );

        match prev_key {
            Some(v) => std::env::set_var(key, v),
            None => std::env::remove_var(key),
        }
        match prev_allow {
            Some(v) => std::env::set_var(GROK_ALLOW_API_KEY_VAR, v),
            None => std::env::remove_var(GROK_ALLOW_API_KEY_VAR),
        }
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
        let clean = read_grok_events(&ok_text, false);
        let (dirty, n, first) = with_log_lines(&ok_text);
        let e = read_grok_events(&dirty, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(clean.skipped, 0);
        assert_eq!(e.skipped, n);
        assert_eq!(e.first_skipped, first);
        assert_eq!(e.session, clean.session);
        assert_eq!(format!("{:?}", e.usage), format!("{:?}", clean.usage));
        let t = grok_turn_outcome(&e, 0, "", "");
        let tc = grok_turn_outcome(&clean, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.reply, tc.reply);
        assert_eq!(t.thread, tc.thread);
        let want = format!(
            "{n} line(s) of the grok event stream are not the engine's records (first: line {first}) and were skipped"
        );
        assert!(t.warnings.contains(&want), "warnings: {:?}", t.warnings);
        assert_eq!(t.warnings.len(), tc.warnings.len() + 1);
        assert!(!t.warnings.iter().any(|w| w.contains("eval-capture")));
        // a failed turn carries the warning too
        let tf = grok_turn_outcome(&e, 1, "", "");
        assert!(!tf.ok, "outcome: {}", tf.outcome);
        assert!(tf.warnings.contains(&want), "warnings: {:?}", tf.warnings);
        // a damaged record of the engine itself still fails the stream, as before
        let (bad, line) = with_damaged_record(&ok_text);
        let b = read_grok_events(&bad, false);
        assert_eq!(b.malformed, format!("line {line} is not a JSON object"));
        assert_eq!(b.skipped, 0);
        // a cut last record followed by log lines is still the partial last record
        let cut = with_cut_last_record_then_logs(&ok_text);
        assert!(read_grok_events(&cut, true).malformed.is_empty());
        assert!(!read_grok_events(&cut, false).malformed.is_empty());
    }
}
