//! The `kimi` engine adapter: run one Moonshot Kimi CLI turn
//! (`kimi -p <prompt> --output-format stream-json -m <model>`) and turn its stream-json records
//! into an [`AttemptOutcome`].
//!
//! The argv is the plugin's (built by [`c3_core::engine::SubprocessEngine::plan_kimi`]); the prompt
//! rides in argv (`-p <prompt>`) and stdin stays empty (delivery [`PromptDelivery::PromptFile`],
//! like muse/grok, so the runner writes nothing to stdin). The stream-json records
//! ([`super::subprocess`] captured them to `.events.jsonl`) are parsed by [`read_kimi_events`] and
//! judged by [`kimi_turn_outcome`].
//!
//! The stream-json shape (kimi 0.27.0) is ROLE-based, not type-based:
//! - `{"role":"assistant","content":"<text>"}` - a final-answer chunk (concatenated into the reply);
//! - `{"role":"assistant","tool_calls":[{"function":{"name":"Read",...}},...]}` - tool call(s) the
//!   model issued (the evidence it read the code); a line may carry BOTH `content` (narration) and
//!   `tool_calls` - then the content is narration and is NOT part of the reply;
//! - `{"role":"tool","tool_call_id":"...","content":"..."}` - a tool result (ignored);
//! - `{"role":"meta","type":"session.resume_hint","session_id":"session_<uuid>",...}` - the LAST
//!   line of a clean run; the session id is READ from it (never minted) and resumed with `-S <id>`.
//!
//! kimi reports no token usage and has no stream-level error record: a start failure (bad model id,
//! not signed in, quota) comes on STDERR (`error: failed to run prompt: ...`) with a non-zero exit;
//! a benign libuv `Assertion failed: ...` shutdown line on stderr is ignored. kimi bills the Kimi
//! Code plan through a managed oauth sign-in; there is no per-token API-key billing route to guard
//! (unlike grok/muse), so the child inherits this process's environment (minus the host markers,
//! scrubbed by [`run_turn`]). kimi has no read-only sandbox flag in `-p` mode, so read-only is
//! requested in the prompt and enforced by the orchestrator's [`super::tree_check`] (any change of
//! the reviewer's throwaway worktree fails the run).
//!
//! WRITE ISOLATION: kimi `-p` WILL execute writes, so the reviewer never runs in the real checkout.
//! The orchestrator makes one throwaway worktree per run ([`super::worktree::ThrowawayWorktree`],
//! `consult::reviewed`), stages the brief and the task's handoffs into it, and hands its path as
//! [`KimiEngine::cwd`] to every turn of the run; [`KimiEngine::run_detailed`] refuses a `cwd` that is
//! not a linked worktree, so a wiring mistake can never start kimi in the live checkout.

use std::path::{Path, PathBuf};

use c3_core::engine::{
    AttemptOutcome, Capabilities, ConversationId, ConversationTrust, Engine, EngineError,
    EngineKind, LaunchPlan, Mode, RawReply, Reply, Request, StructuredReply, SubprocessEngine,
    TurnKind, TurnRequest, KIMI_MAX_ARGV_PROMPT,
};
use c3_core::health::{convert_from_provider_error_text, provider_failure_class};
use serde_json::Value;

use super::codex::TurnFiles;
use super::stream::{last_record_line, skipped_warning, stream_line, stream_lines, StreamLine};
use super::subprocess::{run_turn, SpawnRequest, ToolFlight};

/// The runtime `kimi` engine: the resolved launcher, the working directory (the run's throwaway
/// worktree) and the per-turn stream files. `plan`/`capabilities` delegate to the core
/// [`SubprocessEngine`].
#[derive(Clone)]
pub struct KimiEngine {
    pub launcher: String,
    /// The run's throwaway worktree (a linked worktree: a `.git` FILE in its root); never the live
    /// checkout.
    pub cwd: PathBuf,
    /// The primary turn's streams.
    pub primary: TurnFiles,
    /// The secondary turn's streams (timeout continuation).
    pub secondary: TurnFiles,
    /// The stall cut in seconds for the PRIMARY turn (`0` = off).
    pub stall_sec: i64,
    /// The consultation purpose (`acceptance`, `framing`, ...). The zero-tool-call review guard
    /// ([`kimi_review_tool_guard`]) reads it on the PRIMARY turn; empty / irrelevant for a secondary
    /// (timeout-continuation) turn.
    pub purpose: String,
    /// The operator's kick file for the PRIMARY turn (`None` = no kick watch).
    pub kick_path: Option<PathBuf>,
    /// Called once per turn, right after the child spawns and before it is waited on.
    pub on_running: Option<std::sync::Arc<crate::engines::subprocess::OnRunning>>,
    /// Told around every tree kill of a turn (`SpawnRequest::on_kill`).
    pub on_kill: Option<super::subprocess::KillHook>,
    /// (0.2.5 D7) The sentence a turn that fails with the CLI's "created under a different
    /// directory" refusal adds to its failure text ([`add_resume_note`]): the run resumes a thread
    /// whose worktree path is not known or could not be reused. `""`: none.
    pub resume_note: String,
}

/// The variable the kimi CLI takes a turn's effort from (`thinking.forcedEffort`; read at request
/// time in print mode, measured on 2.11.0). It has no flag for it.
pub(crate) const KIMI_EFFORT_ENV: &str = "KIMI_MODEL_THINKING_EFFORT";

/// This process's environment without a [`KIMI_EFFORT_ENV`] of the coordinator: only the level C3
/// chose for the turn reaches the child.
fn kimi_child_env() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .filter(|(k, _)| !k.eq_ignore_ascii_case(KIMI_EFFORT_ENV))
        .collect()
}

/// The pair that sets a turn's effort on the child; empty when none is sent.
pub(crate) fn kimi_effort_env(effort: Option<&str>) -> Vec<(String, String)> {
    effort
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(|e| (KIMI_EFFORT_ENV.to_string(), e.to_string()))
        .into_iter()
        .collect()
}

/// (0.2.5 D7) The words of the kimi CLI's refusal to resume a session from another directory than
/// the one it was created in (`failed to run prompt: Session "<id>" was created under a different
/// directory.`): kimi binds a session to its working directory.
pub const KIMI_OTHER_DIRECTORY: &str = "was created under a different directory";

/// (0.2.5 D7) A failed turn whose failure is the CLI's [`KIMI_OTHER_DIRECTORY`] refusal gets `note`
/// appended to its outcome and its failure text (the provider failure's message); any other turn,
/// or an empty note, is left as it is.
pub fn add_resume_note(t: &mut KimiTurn, note: &str) {
    if t.ok || note.is_empty() || !t.outcome.contains(KIMI_OTHER_DIRECTORY) {
        return;
    }
    t.outcome = format!("{} {note}", t.outcome);
    if let Some(first) = t.texts.first_mut() {
        *first = format!("{first} {note}");
    }
}

/// Whether `dir` is a reviewer's throwaway worktree: named exactly as C3 names one
/// ([`crate::setup::branches::is_throwaway_name`]: [`super::worktree::THROWAWAY_WORKTREE_PREFIX`]
/// and 32 hex digits), compared without regard to ASCII case (a Windows path keeps the name in any
/// case), and a linked git worktree (its root holds a `.git` FILE - not a directory, not a link) -
/// never the checkout the operator works in, nor an operator's worktree that merely starts with the
/// prefix (0.2.16, F02-4).
pub(crate) fn is_throwaway_worktree(dir: &Path) -> bool {
    dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        crate::setup::branches::c3_worktree_role(&n.to_ascii_lowercase()).is_some()
    }) && std::fs::symlink_metadata(dir.join(".git")).is_ok_and(|m| m.is_file())
}

/// One kimi stream-json line's effect on the tool calls in flight (`Update-ToolFlight`): an
/// `assistant` line carrying `tool_calls` OPENS the first call (key `kimi:<id>`, label
/// `kimi <name> <id>`); a `tool` line CLOSES the call with that `tool_call_id`. A single assistant
/// line may open several calls - only the first is tracked (best-effort; a kimi tool call is a fast
/// read and the stall timer also resets on any stream growth). Suspends the stall timer while a
/// kimi tool call runs.
pub fn kimi_tool_flight(line: &str) -> ToolFlight {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return ToolFlight::None,
    };
    let role = v.get("role").and_then(|r| r.as_str()).unwrap_or("");
    match role {
        "assistant" => {
            let first = v
                .get("tool_calls")
                .and_then(|t| t.as_array())
                .and_then(|a| a.first());
            if let Some(tc) = first {
                let id = tc.get("id").and_then(|i| i.as_str()).unwrap_or("");
                let name = tc
                    .get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("tool");
                if id.is_empty() {
                    ToolFlight::Open {
                        key: format!("kimi-tool:{name}#"),
                        label: format!("kimi {name}"),
                    }
                } else {
                    ToolFlight::Open {
                        key: format!("kimi:{id}"),
                        label: format!("kimi {name} {id}"),
                    }
                }
            } else {
                ToolFlight::None
            }
        }
        "tool" => {
            let id = v.get("tool_call_id").and_then(|i| i.as_str()).unwrap_or("");
            ToolFlight::Close {
                key: if id.is_empty() {
                    String::new()
                } else {
                    format!("kimi:{id}")
                },
                fallback_prefix: "kimi-tool:".into(),
            }
        }
        _ => ToolFlight::None,
    }
}

/// The value of the `-p` argument in a built kimi argv (the pointer prompt), for the length guard.
fn argv_prompt_value(args: &[String]) -> Option<&str> {
    args.iter()
        .position(|a| a == "-p")
        .and_then(|i| args.get(i + 1))
        .map(|s| s.as_str())
}

impl KimiEngine {
    fn inner(&self) -> SubprocessEngine {
        SubprocessEngine::new(EngineKind::Kimi)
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
    pub fn run_detailed(&self, turn: &TurnRequest) -> Result<KimiRun, EngineError> {
        let args = self.run_argv(turn)?;
        // (B) The argv-length guard: the pointer is short, so this only fires on a pathological
        // composed value - a clear capability refusal before anything launches, never a silent cut.
        if let Some(p) = argv_prompt_value(&args) {
            if p.len() > KIMI_MAX_ARGV_PROMPT {
                return Ok(KimiRun {
                    outcome: AttemptOutcome::ProviderFailure {
                        failure: c3_core::ledger::ProviderFailure {
                            class: "capability".into(),
                            code: String::new(),
                            message: format!(
                                "the kimi argv prompt is {} chars (> {KIMI_MAX_ARGV_PROMPT}); refusing to launch",
                                p.len()
                            ),
                            ..Default::default()
                        },
                        exit_code: None,
                    },
                    turn: KimiTurn::default(),
                });
            }
        }
        // (A) WRITE ISOLATION: the kimi child runs only in the run's throwaway worktree, which the
        // orchestrator made (and staged the brief and the task's handoffs into) before the first
        // turn; a `cwd` that is not one refuses the run (class capability) rather than silently
        // running in the live checkout.
        if !is_throwaway_worktree(&self.cwd) {
            return Ok(KimiRun {
                outcome: AttemptOutcome::ProviderFailure {
                    failure: c3_core::ledger::ProviderFailure {
                        class: "capability".into(),
                        code: String::new(),
                        message: format!(
                            "kimi runs only in a throwaway worktree, and {} is not one; refusing to launch",
                            self.cwd.display()
                        ),
                        ..Default::default()
                    },
                    exit_code: None,
                },
                turn: KimiTurn::default(),
            });
        }
        let files = self.files_for(turn.kind);
        let timeout = std::time::Duration::from_secs_f64(turn.request.timeout_sec.max(0.0));
        let is_primary = matches!(turn.kind, TurnKind::Primary);
        let td = |l: &str| kimi_tool_flight(l);
        let child_env = kimi_child_env();
        let effort_env = kimi_effort_env(turn.request.effort.as_deref());
        let spawn = SpawnRequest {
            launcher: &self.launcher,
            argv: &args,
            // (A) the kimi child runs in the throwaway worktree, not the real checkout.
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
            // No per-token API-key billing route to guard: the child gets this process's environment
            // minus a foreign effort and the host markers (scrubbed by `run_turn`).
            env: Some(&child_env),
            // The prompt TEXT travels in argv (`-p`): quote it by the C runtime rules on a batch
            // launcher, like the claude/grok engines (harmless on an `.exe` launcher).
            crt_quote: true,
            extra_env: &effort_env,
            budget: None,
        };
        let result = run_turn(&spawn);

        if !result.started {
            return Ok(KimiRun {
                outcome: AttemptOutcome::LaunchFailed {
                    child_exists: false,
                    message: result
                        .error
                        .unwrap_or_else(|| "the kimi process did not start".into()),
                },
                turn: KimiTurn::default(),
            });
        }

        let events_text = read_text(&files.events);
        use super::subprocess::TurnStop;
        let killed = !matches!(result.stop, TurnStop::Exited);
        let allow_partial = killed || result.exit_code != Some(0);
        let events = read_kimi_events(&events_text, allow_partial);

        if killed {
            let conversation = if is_kimi_session(&events.session) {
                ConversationTrust::Candidate(ConversationId(events.session.clone()))
            } else {
                ConversationTrust::None
            };
            let partial = kimi_salvage(&events_text);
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
            return Ok(KimiRun {
                outcome,
                turn: KimiTurn::default(),
            });
        }

        let exit_code = result.exit_code.unwrap_or(-1);
        let expect_thread = Self::expect_thread(turn);
        let mut t = kimi_turn_outcome(&events, exit_code, &result.stderr, &expect_thread);
        t.wall_seconds = result.wall_seconds;
        // (D7) a resume of a thread whose directory is not known: the failure says what to do
        add_resume_note(&mut t, &self.resume_note);
        // The zero-tool-call review guard (primary turn, a reviewing purpose): see grok.
        if is_primary && t.ok {
            if let Some((why, class)) = kimi_review_tool_guard(&self.purpose, events.tool_calls) {
                fail(&mut t, &why, &class, &[]);
                // (C3) the orchestrator reads this to drive the read-insist re-ask before failing.
                t.review_guard_fired = true;
            }
        }
        let outcome = to_outcome(&t, files, result.wall_seconds, exit_code);
        Ok(KimiRun { outcome, turn: t })
    }
}

/// One turn's outcome plus its parsed detail. (The `Isolation:` handoff line of the throwaway
/// worktree the turn ran in is the orchestrator's: it made the worktree.)
#[derive(Debug, Clone)]
pub struct KimiRun {
    pub outcome: AttemptOutcome,
    pub turn: KimiTurn,
}

fn to_outcome(
    t: &KimiTurn,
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
            // kimi reports no token usage.
            usage: None,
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

impl Engine for KimiEngine {
    fn capabilities(&self) -> Capabilities {
        self.inner().capabilities()
    }

    fn plan(&self, request: &Request) -> Result<LaunchPlan, EngineError> {
        self.inner().plan(request)
    }

    fn precheck(&self, _turn: &TurnRequest) -> Result<(), EngineError> {
        // kimi has no launch refusal: the billing route is a managed oauth sign-in (no per-token
        // API key to strip). The sign-in is reported by `providers`.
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

const KIMI_SESSION_RE: &str =
    r"^session_[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$";

/// Whether a string is a kimi session id (`session_<uuid>`).
pub fn is_kimi_session(s: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(KIMI_SESSION_RE).unwrap())
        .is_match(s)
}

fn one_line(s: &str) -> String {
    c3_core::one_line(s)
}

/// The normalized record of one `kimi ... --output-format stream-json` stream.
#[derive(Debug, Clone, Default)]
pub struct KimiEvents {
    pub records: usize,
    /// The number of tool calls (across all `assistant` lines carrying `tool_calls`) - the evidence
    /// the model read the code.
    pub tool_calls: usize,
    /// Why the stream is malformed (`''` when well-formed).
    pub malformed: String,
    /// Lines of the stream that are not the engine's records (a log line the vendor CLI printed into
    /// it), skipped; the first one's number (1-based), 0 for none.
    pub skipped: usize,
    pub first_skipped: usize,
    /// The reply text: the concatenated `content` of `assistant` lines WITHOUT `tool_calls`
    /// (content that accompanies tool calls is narration and is dropped).
    pub text: String,
    /// (F11-2) The final answer: the `content` of `assistant` lines without `tool_calls` that come
    /// AFTER the last tool call or tool result. Reset whenever a tool call or a tool result arrives,
    /// so text emitted BEFORE a tool call (an interim verdict/placeholder) never stands in as the
    /// reply. With no tool call `final_text == text`.
    pub final_text: String,
    /// The session id of the `session.resume_hint` meta line (`''` when none).
    pub session: String,
    /// A `session.resume_hint` meta line was seen (the end-of-run marker of a clean turn).
    pub has_end: bool,
    /// The message of an in-stream error record (rare; kimi errors come on stderr).
    pub error: String,
}

/// Parse one kimi stream-json stream. `allow_partial_last` lets the last non-empty line be
/// truncated (a killed / non-zero-exit turn).
pub fn read_kimi_events(events_text: &str, allow_partial_last: bool) -> KimiEvents {
    let mut r = KimiEvents::default();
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
        let role = obj.get("role").and_then(|v| v.as_str()).unwrap_or("");
        match role {
            "assistant" => {
                if let Some(tcs) = obj.get("tool_calls").and_then(|v| v.as_array()) {
                    // A tool-call line: count the calls; its `content` (if any) is narration. A new
                    // read begins, so any answer text so far was interim, not the final reply.
                    r.tool_calls += tcs.len();
                    r.final_text.clear();
                } else if let Some(c) = obj.get("content").and_then(|v| v.as_str()) {
                    r.text.push_str(c);
                    r.final_text.push_str(c);
                }
            }
            // A tool result closes a call; text after it is a fresh answer tail.
            "tool" => {
                r.final_text.clear();
            }
            "meta" => {
                let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if ty == "session.resume_hint" {
                    r.has_end = true;
                    r.session = obj
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
            "error" => {
                if r.error.is_empty() {
                    r.error = obj
                        .get("content")
                        .or_else(|| obj.get("message"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
            // Any other role is ignored.
            _ => {
                // A defensive catch for a top-level `{"error":"..."}` without a role.
                if role.is_empty() && r.error.is_empty() {
                    if let Some(e) = obj.get("error").and_then(|v| v.as_str()) {
                        r.error = e.to_string();
                    }
                }
            }
        }
    }
    r
}

/// The error line kimi prints on STDERR for a start failure (`error: failed to run prompt: ...`),
/// one-lined; the benign libuv `Assertion failed: ...` shutdown line is skipped. Falls back to the
/// last meaningful stderr line, else `''`.
pub fn kimi_stderr_error(stderr_text: &str) -> String {
    let lines: Vec<&str> = stderr_text
        .split(['\r', '\n'])
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with("Assertion failed"))
        .collect();
    if let Some(l) = lines.iter().find(|l| l.starts_with("error:")) {
        return one_line(l.trim_start_matches("error:").trim());
    }
    lines.last().map(|l| one_line(l)).unwrap_or_default()
}

// --------------------------------------------------------------------------- outcome rules

/// The failure rules of one kimi turn.
#[derive(Debug, Clone, Default)]
pub struct KimiTurn {
    pub ok: bool,
    pub outcome: String,
    pub class: String,
    pub texts: Vec<String>,
    pub thread: String,
    pub thread_candidate: String,
    pub reply: String,
    pub structured: bool,
    /// The number of tool calls over the stream (the review guard's input).
    pub tool_calls: usize,
    /// (C3) The zero-tool-call review guard fired on this PRIMARY turn: the reply was otherwise
    /// usable but read no file, so the orchestrator may re-ask (read-insist) before failing.
    pub review_guard_fired: bool,
    pub warnings: Vec<String>,
    /// (A1) The turn's own wall time in seconds (set by [`KimiEngine::run_detailed`]; `0.0` from
    /// [`kimi_turn_outcome`] alone). A guard failure's `ProviderFailure` outcome carries no wall, so
    /// the orchestrator reads this one.
    pub wall_seconds: f64,
}

/// The consultation purposes whose kimi reply must be backed by reading the code: a zero-tool-call
/// answer to one of these cannot have checked anything, so it is not a usable review. (Same set as
/// grok's.)
pub const KIMI_TOOL_REQUIRED_PURPOSES: [&str; 4] =
    ["acceptance", "core-contract", "diff-review", "checkpoint"];

/// The zero-tool-call review guard decision (pure): a turn of one of
/// [`KIMI_TOOL_REQUIRED_PURPOSES`] that made zero tool calls cannot have read the code -> a forced
/// `capability` failure (keeps the reply/thread for the record). `None` otherwise.
pub fn kimi_review_tool_guard(purpose: &str, tool_calls: usize) -> Option<(String, String)> {
    if tool_calls == 0 && KIMI_TOOL_REQUIRED_PURPOSES.contains(&purpose) {
        Some((
            format!(
                "kimi answered without reading any file (0 tool calls) - a {purpose} review must read the code; ask again"
            ),
            "capability".into(),
        ))
    } else {
        None
    }
}

/// Judge one kimi turn. `expect_thread` is the session a resume must land on.
pub fn kimi_turn_outcome(
    events: &KimiEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> KimiTurn {
    let mut o = kimi_turn_verdict(events, exit_code, stderr_text, expect_thread);
    // a vendor CLI's own log lines in the stream: skipped, counted, named (never their text)
    if let Some(w) = skipped_warning("kimi", events.skipped, events.first_skipped) {
        o.warnings.push(w);
    }
    o
}

fn kimi_turn_verdict(
    events: &KimiEvents,
    exit_code: i32,
    stderr_text: &str,
    expect_thread: &str,
) -> KimiTurn {
    let mut o = KimiTurn {
        tool_calls: events.tool_calls,
        ..Default::default()
    };
    let session = &events.session;
    let is_session = is_kimi_session(session);

    // A non-zero exit is a start/run failure: kimi prints the reason on stderr (bad model id, not
    // signed in, quota). An in-stream error record (rare) is preferred when present.
    if exit_code != 0 {
        let msg = if !events.error.is_empty() {
            one_line(&events.error)
        } else {
            let e = kimi_stderr_error(stderr_text);
            if e.is_empty() {
                format!("kimi exit {exit_code}")
            } else {
                e
            }
        };
        fail(
            &mut o,
            &format!("kimi failed - {msg}"),
            "",
            std::slice::from_ref(&msg),
        );
        if is_session {
            o.thread_candidate = session.clone();
        }
        return o;
    }
    if !events.error.is_empty() {
        fail(
            &mut o,
            &format!("kimi error - {}", one_line(&events.error)),
            "",
            std::slice::from_ref(&events.error),
        );
        return o;
    }
    if !events.malformed.is_empty() {
        fail(
            &mut o,
            &format!("malformed event stream: {}", events.malformed),
            "transport",
            &[],
        );
        if is_session {
            o.thread_candidate = session.clone();
        }
        return o;
    }
    if !events.has_end {
        fail(
            &mut o,
            "no session.resume_hint in the kimi stream (the turn did not finish cleanly)",
            "",
            &[],
        );
        return o;
    }
    if session.is_empty() {
        fail(
            &mut o,
            "the kimi event stream names no session (the resume hint has no session_id)",
            "unknown",
            &[],
        );
        return o;
    }
    if !is_session {
        fail(
            &mut o,
            &format!("the session id '{session}' is not a kimi session id"),
            "unknown",
            &[],
        );
        return o;
    }
    if !expect_thread.is_empty() && session != expect_thread {
        fail(
            &mut o,
            &format!("parent session {expect_thread} not found, kimi used {session}"),
            "unknown",
            &[],
        );
        o.thread_candidate = session.clone();
        return o;
    }
    o.thread = session.clone();
    // (F11-2) A turn that made tool calls but produced NO text after the last one has no final
    // answer: the pre-tool text was an interim schema-shaped progress note / verdict, never the
    // reply. Fail it the way a stream that ended without an answer is failed - do not let the
    // placeholder stand in as the answer. A zero-tool turn keeps `final_text == text` and is owned
    // by the zero-tool review guard. Mirrors the grok adapter.
    // The failure's evidence is the reason alone, NOT the reviewer's interim text: `texts` feed the
    // failure message and its class, and a placeholder that mentions "quota", "timeout" or "auth"
    // would otherwise be recorded as that provider failure (and mark the provider unavailable). The
    // interim text stays in the events file.
    if events.tool_calls > 0 && events.final_text.trim().is_empty() {
        fail(
            &mut o,
            "the kimi turn made tool calls but produced no answer after the last one",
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
    o
}

fn fail(o: &mut KimiTurn, why: &str, class: &str, texts: &[String]) {
    o.ok = false;
    o.outcome = format!("failed: {why}");
    o.class = class.to_string();
    let mut all: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
    all.push(why.to_string());
    o.texts = all;
}

// --------------------------------------------------------------------------- salvage

/// Salvage the reply text of a killed turn: the final answer, i.e. the `content` of `assistant`
/// lines without `tool_calls` that come AFTER the last tool call or tool result (an interim
/// schema-shaped progress note written before the reading is never salvaged). With no tool call it
/// is all the text. `None` when that tail is empty - so a turn that read and then died with only
/// pre-tool text salvages nothing, and its placeholder never becomes the reply. Mirrors
/// [`crate::engines::grok::grok_salvage`].
pub fn kimi_salvage(events_text: &str) -> Option<String> {
    let mut all = String::new();
    let mut tail = String::new();
    let mut saw_tool = false;
    for line in events_text.split(['\r', '\n']) {
        let obj: Value = match stream_line(line) {
            StreamLine::Record(v) => v,
            _ => continue,
        };
        match obj.get("role").and_then(|v| v.as_str()) {
            Some("assistant") => {
                if obj.get("tool_calls").is_some() {
                    // a new read begins: any text so far was an interim note, not the final answer.
                    saw_tool = true;
                    tail.clear();
                } else if let Some(c) = obj.get("content").and_then(|v| v.as_str()) {
                    all.push_str(c);
                    tail.push_str(c);
                }
            }
            // a tool result closes a call: the next answer text is a fresh tail.
            Some("tool") => {
                saw_tool = true;
                tail.clear();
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

    const OK: &str = include_str!("fixtures/kimi_ok.events.jsonl");
    const TOOLS: &str = include_str!("fixtures/kimi_tools.events.jsonl");
    const RESUMED: &str = include_str!("fixtures/kimi_resumed.events.jsonl");

    #[test]
    fn ok_stream_is_a_usable_reply_with_a_session() {
        let e = read_kimi_events(OK, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert!(e.has_end);
        assert!(is_kimi_session(&e.session), "session: {}", e.session);
        assert_eq!(e.text, "OK");
        assert_eq!(e.tool_calls, 0);
        let t = kimi_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.reply, "OK");
        assert_eq!(t.thread, e.session);
    }

    #[test]
    fn tool_calls_are_counted_and_narration_is_dropped_from_the_reply() {
        let e = read_kimi_events(TOOLS, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        // Two tool calls in one assistant line, plus a later single one = 3.
        assert_eq!(e.tool_calls, 3, "tool calls across all assistant lines");
        // The reply is the FINAL assistant content only (no "I'll grep..." narration).
        assert!(e.text.starts_with("Found it."), "reply: {:?}", e.text);
        assert!(
            !e.text.contains("I'll grep"),
            "narration leaked: {:?}",
            e.text
        );
        let t = kimi_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.tool_calls, 3);
    }

    #[test]
    fn resume_keeps_the_same_session_id() {
        let e = read_kimi_events(RESUMED, false);
        let sid = e.session.clone();
        assert!(is_kimi_session(&sid));
        // A resume that lands on the expected session is usable.
        let t = kimi_turn_outcome(&e, 0, "", &sid);
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.thread, sid);
        // A resume that lands on a DIFFERENT session fails (lineage/thread mismatch).
        let miss = kimi_turn_outcome(&e, 0, "", "session_00000000-0000-0000-0000-000000000000");
        assert!(!miss.ok);
        assert!(miss.outcome.contains("not found"));
        assert_eq!(miss.thread_candidate, sid);
    }

    #[test]
    fn nonzero_exit_reads_the_error_off_stderr() {
        // A bad-model-id run: empty stdout, the reason on stderr (plus a benign libuv line).
        let stderr = "error: failed to run prompt: config.invalid: Model \"kimi-code/x\" is not configured in config.toml.\nAssertion failed: !(handle->flags & UV_HANDLE_CLOSING), file src\\win\\async.c, line 76";
        let e = read_kimi_events("", true);
        let t = kimi_turn_outcome(&e, 127, stderr, "");
        assert!(!t.ok);
        assert!(
            t.outcome.contains("is not configured"),
            "outcome: {}",
            t.outcome
        );
        assert!(
            !t.outcome.contains("Assertion failed"),
            "libuv noise leaked"
        );
        assert!(t.thread.is_empty());
    }

    #[test]
    fn no_resume_hint_is_a_failure() {
        // A clean exit but no session.resume_hint (the turn did not finish).
        let stream = r#"{"role":"assistant","content":"partial"}"#;
        let e = read_kimi_events(stream, false);
        assert!(!e.has_end);
        let t = kimi_turn_outcome(&e, 0, "", "");
        assert!(!t.ok);
        assert!(t.outcome.contains("no session.resume_hint"));
    }

    #[test]
    fn review_tool_guard_fires_only_on_a_reviewing_purpose_with_zero_tool_calls() {
        let (why, class) = kimi_review_tool_guard("acceptance", 0).expect("acceptance/0 fires");
        assert!(why.contains("0 tool calls"), "message: {why}");
        assert_eq!(class, "capability");
        assert!(kimi_review_tool_guard("acceptance", 3).is_none());
        assert!(kimi_review_tool_guard("framing", 0).is_none());
        for p in KIMI_TOOL_REQUIRED_PURPOSES {
            assert!(kimi_review_tool_guard(p, 0).is_some(), "{p}/0 must fire");
            assert!(
                kimi_review_tool_guard(p, 1).is_none(),
                "{p}/1 must not fire"
            );
        }
        assert!(kimi_review_tool_guard("", 0).is_none());
    }

    #[test]
    fn tool_flight_opens_on_assistant_tool_calls_and_closes_on_tool_result() {
        let open = r#"{"role":"assistant","content":"reading","tool_calls":[{"type":"function","id":"tool_a","function":{"name":"Read","arguments":"{}"}}]}"#;
        let result = r#"{"role":"tool","tool_call_id":"tool_a","content":"1\thi"}"#;
        let answer = r#"{"role":"assistant","content":"done"}"#;
        assert_eq!(kimi_tool_flight(open).delta(), 1);
        assert_eq!(kimi_tool_flight(result).delta(), -1);
        assert_eq!(kimi_tool_flight(answer).delta(), 0);
        assert_eq!(kimi_tool_flight("garbage").delta(), 0);
    }

    #[test]
    fn salvage_keeps_only_final_answer_content() {
        let s = concat!(
            r#"{"role":"assistant","content":"narration","tool_calls":[{"id":"t","function":{"name":"Read"}}]}"#,
            "\n",
            r#"{"role":"tool","tool_call_id":"t","content":"x"}"#,
            "\n",
            r#"{"role":"assistant","content":"the answer"}"#,
        );
        assert_eq!(kimi_salvage(s).as_deref(), Some("the answer"));
        assert!(kimi_salvage("").is_none());
    }

    #[test]
    fn a_pre_tool_verdict_with_no_post_tool_answer_is_rejected() {
        // (F11-2) A schema-valid verdict emitted BEFORE the tool call, then a tool call + result,
        // then a clean resume hint and exit zero with no further assistant content: the turn ran
        // tools but produced no answer after the last one, so it must be rejected (not usable) and
        // salvage must be empty - the pre-tool verdict must never stand in as the reply.
        let stream = concat!(
            r#"{"role":"assistant","content":"{\"verdict\":\"HOLD\",\"reply_markdown\":\"the quota and rate limit code\"}"}"#,
            "\n",
            r#"{"role":"assistant","content":"reading","tool_calls":[{"type":"function","id":"t1","function":{"name":"Read","arguments":"{}"}}]}"#,
            "\n",
            r#"{"role":"tool","tool_call_id":"t1","content":"1\thello"}"#,
            "\n",
            r#"{"role":"meta","type":"session.resume_hint","session_id":"session_c6f82457-e408-4931-b986-a8e2edd596b1","command":"kimi -r"}"#,
        );
        let e = read_kimi_events(stream, false);
        assert!(e.tool_calls > 0, "a tool call was made");
        assert!(
            e.final_text.trim().is_empty(),
            "no answer after the last tool call: {:?}",
            e.final_text
        );
        let t = kimi_turn_outcome(&e, 0, "", "");
        assert!(!t.ok, "the turn is rejected: {}", t.outcome);
        assert!(
            t.outcome.contains("made tool calls but produced no answer"),
            "outcome: {}",
            t.outcome
        );
        // The rejected turn maps to a failure, never a Verified conversation.
        let files = TurnFiles::default();
        // Its evidence is the reason, never the reviewer's interim text: a pre-tool verdict that
        // mentions "quota" must not turn this into a quota failure of the provider.
        assert!(
            !t.texts.iter().any(|x| x.contains("HOLD")),
            "the pre-tool text is not failure evidence: {:?}",
            t.texts
        );
        match to_outcome(&t, &files, 1.0, 0) {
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
            _ => panic!("a rejected turn is a provider failure, not a verified reply"),
        }
        // The pre-tool verdict is not salvaged as the reply.
        assert!(
            kimi_salvage(stream).is_none(),
            "salvage drops the pre-tool verdict: {:?}",
            kimi_salvage(stream)
        );
    }

    #[test]
    fn a_post_tool_answer_is_the_reply_not_the_pre_tool_text() {
        // (F11-2) Pre-tool placeholder, a tool call + result, then the real post-tool answer: the
        // reply (and the salvage) is exactly the post-tool answer.
        let stream = concat!(
            r#"{"role":"assistant","content":"pre-tool placeholder"}"#,
            "\n",
            r#"{"role":"assistant","content":"reading","tool_calls":[{"type":"function","id":"t1","function":{"name":"Read","arguments":"{}"}}]}"#,
            "\n",
            r#"{"role":"tool","tool_call_id":"t1","content":"1\thello"}"#,
            "\n",
            r#"{"role":"assistant","content":"the post-tool answer"}"#,
            "\n",
            r#"{"role":"meta","type":"session.resume_hint","session_id":"session_c6f82457-e408-4931-b986-a8e2edd596b1","command":"kimi -r"}"#,
        );
        let e = read_kimi_events(stream, false);
        assert_eq!(e.final_text, "the post-tool answer");
        let t = kimi_turn_outcome(&e, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(
            t.reply, "the post-tool answer",
            "the reply is only the post-tool answer"
        );
        assert_eq!(
            kimi_salvage(stream).as_deref(),
            Some("the post-tool answer")
        );
    }

    // (B1, WRITE ISOLATION) kimi refuses to start anywhere but a reviewer's throwaway worktree: the
    // live checkout (a `.git` directory) and a directory merely named like one are refused, a linked
    // worktree named with the prefix is accepted.
    #[test]
    fn kimi_runs_only_in_a_throwaway_worktree() {
        let base =
            std::env::temp_dir().join(format!("c3-kimi-cwd-{}", uuid::Uuid::new_v4().simple()));
        let main = base.join("repo");
        std::fs::create_dir_all(main.join(".git")).unwrap();
        assert!(
            !is_throwaway_worktree(&main),
            "the live checkout is refused"
        );
        let named = base.join(format!(
            "{}{}",
            super::super::worktree::THROWAWAY_WORKTREE_PREFIX,
            "0".repeat(32)
        ));
        std::fs::create_dir_all(named.join(".git")).unwrap();
        assert!(
            !is_throwaway_worktree(&named),
            "a `.git` directory is a main checkout"
        );
        let linked = base.join(format!(
            "{}{}",
            super::super::worktree::THROWAWAY_WORKTREE_PREFIX,
            "1".repeat(32)
        ));
        std::fs::create_dir_all(&linked).unwrap();
        std::fs::write(linked.join(".git"), "gitdir: x\n").unwrap();
        assert!(is_throwaway_worktree(&linked));
        let worker_linked = base.join(format!(
            "{}{}",
            super::super::worktree::WORKER_WORKTREE_PREFIX,
            "2".repeat(32)
        ));
        std::fs::create_dir_all(&worker_linked).unwrap();
        std::fs::write(worker_linked.join(".git"), "gitdir: x\n").unwrap();
        assert!(
            is_throwaway_worktree(&worker_linked),
            "isolated worker worktree must also trigger child/reviewer cwd refusal"
        );
        let other = base.join("my-worktree");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join(".git"), "gitdir: x\n").unwrap();
        assert!(
            !is_throwaway_worktree(&other),
            "an operator's own linked worktree is not a throwaway"
        );
        // (0.2.16, F02-4) the full name shape, ASCII case ignored: a worktree that merely starts
        // with the prefix is not one, the same name in upper case is
        for (name, expected) in [
            (
                format!("{}notes", super::super::worktree::THROWAWAY_WORKTREE_PREFIX),
                false,
            ),
            (
                format!(
                    "{}{}",
                    super::super::worktree::THROWAWAY_WORKTREE_PREFIX,
                    "a".repeat(31)
                ),
                false,
            ),
            (
                format!(
                    "{}{}",
                    super::super::worktree::THROWAWAY_WORKTREE_PREFIX,
                    "a".repeat(33)
                ),
                false,
            ),
            (format!("C3-KIMI-WT-{}", "ABCDEF0123456789".repeat(2)), true),
        ] {
            let d = base.join(&name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(".git"), "gitdir: x\n").unwrap();
            assert_eq!(is_throwaway_worktree(&d), expected, "{name}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    // The level of the turn is in the child's environment on a new turn and on a resumed secondary
    // one, and a turn without a level gets none, not the coordinator's own.
    #[cfg(unix)]
    #[test]
    fn the_child_environment_holds_the_effort_of_the_turn() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("c3-kimi-eff-{}", uuid::Uuid::new_v4()));
        let cwd = base.join(format!(
            "{}{}",
            super::super::worktree::THROWAWAY_WORKTREE_PREFIX,
            "3".repeat(32)
        ));
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::write(cwd.join(".git"), "gitdir: x\n").unwrap();
        let fake = base.join("kimi");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho \"[${KIMI_MODEL_THINKING_EFFORT-unset}]\" >> seen.txt\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let files = TurnFiles {
            events: base.join("events.jsonl"),
            stderr: base.join("err.txt"),
        };
        let eng = KimiEngine {
            launcher: fake.to_string_lossy().into_owned(),
            cwd: cwd.clone(),
            primary: files.clone(),
            secondary: files,
            stall_sec: 0,
            purpose: "framing".into(),
            kick_path: None,
            on_running: None,
            on_kill: None,
            resume_note: String::new(),
        };
        let run = |effort: Option<&str>, mode: Mode, kind: TurnKind| {
            let request = Request {
                prompt: String::new(),
                brief_path: None,
                model: "kimi-code/k3.1-pro".into(),
                provider: "kimi".into(),
                engine: EngineKind::Kimi,
                effort: effort.map(String::from),
                timeout_sec: 20.0,
                mode,
                sandbox: String::new(),
                schema_path: None,
                extra_config: Vec::new(),
                agent_config: Vec::new(),
                output_last_message: None,
                prompt_file: Some(base.join("prompt.md")),
                max_model_steps: None,
                new_thread: None,
                add_dirs: Vec::new(),
            };
            eng.run_detailed(&TurnRequest {
                request,
                consultation: c3_core::engine::ConsultationId("c".into()),
                attempt: c3_core::engine::AttemptId("a".into()),
                kind,
                continuation: None,
            })
            .unwrap();
        };
        let resume = || Mode::Resume {
            thread: "session_c6f82457-e408-4931-b986-a8e2edd596b1".into(),
            lineage: c3_core::engine::Lineage("kimi :: kimi-code/k3.1-pro [kimi]".into()),
        };
        std::env::set_var(KIMI_EFFORT_ENV, "foreign");
        run(Some("max"), Mode::New, TurnKind::Primary);
        run(Some("low"), resume(), TurnKind::FormatRepair);
        run(None, Mode::New, TurnKind::Primary);
        std::env::remove_var(KIMI_EFFORT_ENV);
        let seen = std::fs::read_to_string(cwd.join("seen.txt")).unwrap();
        assert_eq!(seen, "[max]\n[low]\n[unset]\n");
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.5 D7) The CLI's refusal of a session made in another directory (kimi 2.5.3's stderr)
    // carries the resume note in the outcome and the failure text; any other failure, a usable turn
    // or an empty note is left as it is.
    #[test]
    fn a_different_directory_refusal_carries_the_resume_note() {
        let sid = "session_ead72d04-e414-46dc-94b5-844c548aa5e8";
        let stderr = format!(
            "Session \"{sid}\" was created under a different directory.\r\n  cd \"C:\\t\\c3-kimi-wt-x\" && kimi -r {sid}\r\n\r\nerror: failed to run prompt: Session \"{sid}\" was created under a different directory.\r\nSee log: C:\\k\\kimi-code.log\r\n"
        );
        let none = read_kimi_events("", true);
        let note = "Start a new thread (--mode new).";
        let mut t = kimi_turn_outcome(&none, 1, &stderr, sid);
        assert!(!t.ok);
        assert!(t.outcome.contains(KIMI_OTHER_DIRECTORY), "{}", t.outcome);
        add_resume_note(&mut t, note);
        assert!(
            t.outcome.starts_with(&format!(
                "failed: kimi failed - failed to run prompt: Session \"{sid}\" was created under a different directory."
            )) && t.outcome.ends_with(note),
            "{}",
            t.outcome
        );
        assert!(t.texts[0].ends_with(note), "{:?}", t.texts);
        let mut other = kimi_turn_outcome(&none, 1, "error: failed to run prompt: quota", "");
        let before = other.outcome.clone();
        add_resume_note(&mut other, note);
        assert_eq!(other.outcome, before);
        let mut silent = kimi_turn_outcome(&none, 1, &stderr, sid);
        let before = silent.outcome.clone();
        add_resume_note(&mut silent, "");
        assert_eq!(silent.outcome, before);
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
        let clean = read_kimi_events(&ok_text, false);
        let (dirty, n, first) = with_log_lines(&ok_text);
        let e = read_kimi_events(&dirty, false);
        assert!(e.malformed.is_empty(), "malformed: {}", e.malformed);
        assert_eq!(clean.skipped, 0);
        assert_eq!(e.skipped, n);
        assert_eq!(e.first_skipped, first);
        assert_eq!(e.session, clean.session);
        let t = kimi_turn_outcome(&e, 0, "", "");
        let tc = kimi_turn_outcome(&clean, 0, "", "");
        assert!(t.ok, "outcome: {}", t.outcome);
        assert_eq!(t.reply, tc.reply);
        assert_eq!(t.thread, tc.thread);
        let want = format!(
            "{n} line(s) of the kimi event stream are not the engine's records (first: line {first}) and were skipped"
        );
        assert!(t.warnings.contains(&want), "warnings: {:?}", t.warnings);
        assert_eq!(t.warnings.len(), tc.warnings.len() + 1);
        assert!(!t.warnings.iter().any(|w| w.contains("eval-capture")));
        // a failed turn carries the warning too
        let tf = kimi_turn_outcome(&e, 1, "", "");
        assert!(!tf.ok, "outcome: {}", tf.outcome);
        assert!(tf.warnings.contains(&want), "warnings: {:?}", tf.warnings);
        // a damaged record of the engine itself still fails the stream, as before
        let (bad, line) = with_damaged_record(&ok_text);
        let b = read_kimi_events(&bad, false);
        assert_eq!(b.malformed, format!("line {line} is not a JSON object"));
        assert_eq!(b.skipped, 0);
        // a cut last record followed by log lines is still the partial last record
        let cut = with_cut_last_record_then_logs(&ok_text);
        assert!(read_kimi_events(&cut, true).malformed.is_empty());
        assert!(!read_kimi_events(&cut, false).malformed.is_empty());
    }
}
