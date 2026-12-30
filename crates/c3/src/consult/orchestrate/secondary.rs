//! The **secondary turns** of a `c3 consult` run: the engine turns that run *after* the main
//! turn, driven by [`super::finish`]. Each is a self-contained `resume <thread>` turn plus the
//! parameter struct the orchestrator fills:
//!
//!   * the **timeout continuation** ([`run_timeout_continuation`]) - one turn after the main turn
//!     was killed on its timeout;
//!   * the **format repair** ([`run_format_repair`]) - one turn converting a prose reply into the
//!     structured object;
//!   * the **engine denial retry** ([`run_engine_denial_retry`]) - the agy auto-denial replay;
//!   * the **partial-reply salvage** ([`build_partial_reply`]) - the handoff of a killed turn's
//!     salvaged content.
//!
//! The shared turn runners ([`run_codex_secondary`], [`run_engine_secondary`]) and the repair
//! prompt/effort helpers live here too. The pure text work over the event stream / reply object
//! (salvage, prose gate, repair drift) stays in the sibling [`crate::consult::secondary`] module.

use super::*;
use c3_core::run_fs;

/// (C3 0.2.16, W2a-9) A turn's temporary prompt file (`<temp>/codex-consult-prompt-<id>.txt`, the
/// `--prompt-file` of muse and vibe), removed when the guard drops - on every exit path of the
/// turn, a refusal, an error return or a panic included (like the zcode provider config). It holds
/// the whole prompt (the brief, the pack): it must not outlive the turn in the system temp folder.
pub(super) struct TempPromptFile(Option<PathBuf>);

impl TempPromptFile {
    /// A guard over `path` (`None` = no prompt file), which the caller writes.
    pub(super) fn guard(path: Option<PathBuf>) -> Self {
        Self(path)
    }

    /// When `wanted`, write `text` (UTF-8, no BOM) to a fresh `<temp>/codex-consult-prompt-<id>.txt`
    /// and guard it; `None` otherwise.
    pub(super) fn write_fresh(wanted: bool, id: &str, text: &str) -> Self {
        if !wanted {
            return Self(None);
        }
        let pf = std::env::temp_dir().join(format!("codex-consult-prompt-{id}.txt"));
        let _ = c3_core::store::write_text_atomic(&pf, text.as_bytes());
        Self(Some(pf))
    }

    /// The guarded path (`None` = no prompt file).
    pub(super) fn path(&self) -> Option<PathBuf> {
        self.0.clone()
    }
}

impl Drop for TempPromptFile {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = run_fs::remove_file(p);
        }
    }
}

/// The reply schema inlined into a prompt (the plugin's
/// `[IO.File]::ReadAllText(...).Trim() -replace "\r\n","\n" -replace "\n",$nl` with `$nl` = CRLF).
fn schema_text_crlf() -> String {
    c3_core::schema::REPLY_SCHEMA_V1
        .trim()
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
}

/// The convert-only format-repair prompt (the plugin's repair turn text). Shared by the codex/engine
/// format repair and the http seat's format-repair replay so both send the exact same instruction.
/// (F11-10) It carries the reviewer-is-not-a-coordinator instruction of every review prompt
/// ([`prompt::REVIEWER_NOT_COORDINATOR`]): a follow-up turn reads the same instruction files.
pub(crate) fn format_repair_prompt(consult_id: &str) -> String {
    format!(
        "Your last message was prose, not the required JSON. Reply with exactly one bare JSON object satisfying the JSON Schema below - no fence, nothing before or after it. Convert, do not re-answer: copy your previous content unchanged (the same Q1..Qn answers verbatim inside reply_markdown, the same findings, the same Requested checks, the same prior-finding statuses and the same verdict); add or omit nothing. {}\r\n\r\nJSON Schema of the reply:\r\n{}\r\n\r\nConsultation id: {}",
        prompt::REVIEWER_NOT_COORDINATOR,
        schema_text_crlf(),
        consult_id
    )
}

/// (C3) The read-insist re-ask prompt for a REVIEW-purpose primary turn (acceptance, core-contract,
/// diff-review, checkpoint) that answered with zero tool calls; re-asked on the same thread.
/// `attempt` is the 1-based attempt number (carried for the caller's accounting; the insist text
/// itself is the same each time). Shared by every engine that counts tool calls (grok, kimi).
/// (F11-10) It carries [`prompt::REVIEWER_NOT_COORDINATOR`].
pub(crate) fn read_insist_prompt(consult_id: &str, _attempt: usize) -> String {
    format!(
        "Your reply is rejected: you read no file (0 tool calls). This is a code review; a verdict without reading the code is worthless. Before answering again, run `git diff <range> --stat` (the range is in the brief) and read the changed hunks of each path with your file-reading tool, one path at a time; where the brief names documents, read them too. Then answer again, in full, in the required format. A second reply without tool calls will be discarded. {}\r\n\r\nConsultation id: {consult_id}",
        prompt::REVIEWER_NOT_COORDINATOR
    )
}

/// (C3) The read-insist re-ask prompt for a NON-review grok purpose (framing, decision, stuck,
/// chore, ...) whose primary turn answered with zero tool calls: it cannot have read the brief. The
/// re-ask tells it to open the brief, then the files it names. (F11-10) It carries
/// [`prompt::REVIEWER_NOT_COORDINATOR`].
pub(crate) fn read_insist_other_prompt(consult_id: &str) -> String {
    format!(
        "Your reply is rejected: you read no file (0 tool calls), so you cannot have read the brief. Open the brief with your file-reading tool, then open the files and documents it names and check its claims against the code (read_file, list_dir, grep). Then answer again, in full, in the required format. A second reply without tool calls will be discarded. {}\r\n\r\nConsultation id: {consult_id}",
        prompt::REVIEWER_NOT_COORDINATOR
    )
}

/// The inputs of [`denial_retry_prompt`].
pub(crate) struct DenialPrompt<'a> {
    pub raw: bool,
    pub purpose: &'a str,
    pub has_open: bool,
    pub prompt_only: bool,
    /// `the tool <name>` / `a tool`.
    pub tool_text: &'a str,
    /// `(headless print mode ...)`.
    pub perm_text: &'a str,
    pub consult_id: &'a str,
}

/// The agy denial-retry prompt (F11): the auto-denied tool is named and must not be called again,
/// the answer comes from what was read - with the reply format on a structured run. (R5, R1
/// leftover) It carries the reviewer-is-not-a-coordinator instruction of every review prompt
/// ([`prompt::REVIEWER_NOT_COORDINATOR`]) like the other secondary prompts: a follow-up turn reads
/// the same instruction files.
pub(crate) fn denial_retry_prompt(p: &DenialPrompt) -> String {
    let (tool_text, perm_text) = (p.tool_text, p.perm_text);
    let mut parts: Vec<String> = Vec::new();
    if !p.raw {
        parts.push(prompt::FINAL_OUTPUT_CONTRACT.to_string());
        parts.push(format!(
            "Your previous turn produced no output: {tool_text} was auto-denied {perm_text}. Do NOT call it again; answer from what you have read, as the JSON object."
        ));
        parts.push(prompt::schema_lines(p.purpose, p.has_open, true));
        if p.prompt_only {
            parts.push(format!(
                "JSON Schema of the reply:\r\n{}",
                schema_text_crlf()
            ));
        }
    } else {
        parts.push(format!(
            "Your previous turn produced no output: {tool_text} was auto-denied {perm_text}. Do NOT call it again; answer from what you have read."
        ));
    }
    parts.push(prompt::REVIEWER_NOT_COORDINATOR.to_string());
    parts.push(format!("Consultation id: {}", p.consult_id));
    parts.join("\r\n\r\n")
}

/// (F11-10) The timeout / stall continuation prompt: the main turn's contract (structured runs),
/// why the previous turn stopped, the schema again for a prompt-only transport, the
/// reviewer-is-not-a-coordinator instruction ([`prompt::REVIEWER_NOT_COORDINATOR`]) and the
/// consultation id.
pub(crate) fn continuation_prompt(ctx: &Context, stalled_secs: Option<i64>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !ctx.r.raw {
        parts.push(prompt::FINAL_OUTPUT_CONTRACT.to_string());
    }
    // (wave 26c, D3) a stall kill names the silence outside a tool call; a timeout names the limit.
    let stopped_reason = match stalled_secs {
        Some(n) => format!("stopped after no output for {n} s outside a tool call"),
        None => format!("stopped by a time limit after {} s", ctx.r.timeout_sec),
    };
    parts.push(format!(
        "Your previous turn was {stopped_reason}. Do not start over and do not read more files than you must: finish now and output your final answer in the required format.",
    ));
    if !ctx.r.raw && ctx.transport.transport == "prompt-only" {
        parts.push(prompt::schema_lines(
            &ctx.o.purpose,
            ctx.open_findings_count > 0,
            true,
        ));
        parts.push(format!(
            "JSON Schema of the reply:\r\n{}",
            schema_text_crlf()
        ));
    }
    parts.push(prompt::REVIEWER_NOT_COORDINATOR.to_string());
    parts.push(format!("Consultation id: {}", ctx.consult_id));
    parts.join("\r\n\r\n")
}

/// (C3) The one short insisting line prepended to the ORIGINAL primary prompt when a grok read-insist
/// re-ask runs in a FRESH conversation (no resume). Grok ignores a same-thread "you did not read"
/// follow-up (live evidence 2026-11-15: 4 of 4 same-thread re-asks again made 0 tool calls), so the
/// re-ask starts a new conversation that carries the whole original prompt (brief by reference and the
/// reading-duty paragraph) with this line in front.
pub(crate) fn read_insist_fresh_line() -> &'static str {
    "A previous attempt at this consultation, in another conversation, answered without reading any file (0 tool calls) - so its review was worthless and was discarded. This is a NEW conversation with no memory of it. Before you answer you MUST read: open the brief with your file-reading tool, then the files and documents it names, and check its claims against the code (read_file, list_dir, grep). A reply with no tool calls will be discarded again. The original request follows."
}

/// Run one secondary turn (`resume <thread>`) through the selected engine and return its outcome
/// and measured wall. For a muse turn the prompt is written to a fresh temp `--prompt-file`.
/// Inputs to [`run_codex_secondary`]: the run context and turn kind, the sandbox/effort/schema for
/// the turn, the thread to resume, the prompt, the per-turn log paths, the timeout and the running/
/// kill hooks. Borrows are shared; the owned fields are moved in.
struct RunSecondary<'a> {
    ctx: &'a Context,
    kind: TurnKind,
    sandbox: &'a str,
    effort: Option<String>,
    schema_arg: Option<PathBuf>,
    thread: &'a str,
    prompt_text: &'a str,
    last_path: &'a Path,
    events_path: &'a Path,
    stderr_path: &'a Path,
    timeout_sec: f64,
    // the name of the event stream the turn keeps (`None`: it keeps none)
    stream: Option<&'a str>,
}

/// (0.4.0) The one place that wires a further turn into the run and settles its stop. Both turn
/// runners go through [`TurnWires::of`] and [`TurnWires::settle`] themselves, so no further turn
/// runs without them: its child is in the recovery record (`--kick` and the liveness check find
/// it), its kill writes the record that names the tree BEFORE the kill, it watches the kick file,
/// and what its kill left keeps the record.
struct TurnWires {
    name: &'static str,
    kick: Option<PathBuf>,
    on_running: Option<std::sync::Arc<crate::engines::subprocess::OnRunning>>,
    on_kill: Option<crate::engines::subprocess::KillHook>,
    record: std::sync::Arc<std::sync::Mutex<PendingRecord>>,
}

impl Secondary {
    /// (0.4.0) Temporary output files of a turn about to start: its record names them, and the end of the
    /// run removes them, or - a process of the run may still write - whoever releases the run.
    fn own_temp_files(&mut self, files: &[&PathBuf]) {
        self.temp_files.extend(files.iter().copied().cloned());
        if let Some(site) = self.kill_site.as_mut() {
            super::super::release::name_temp_files(&mut site.on, &self.temp_files);
        }
    }
}

impl TurnWires {
    fn of(ctx: &Context, sec: &mut Secondary, kind: TurnKind, stream: Option<&str>) -> TurnWires {
        let (name, note) = match kind {
            TurnKind::Primary => ("main turn", ""),
            TurnKind::TimeoutContinuation => (
                "timeout continuation",
                "the timeout continuation turn is running",
            ),
            TurnKind::DenialRetry => ("denial retry", "the denial retry turn is running"),
            TurnKind::FormatRepair => ("format repair", "format repair turn"),
            TurnKind::ReadInsist => ("read-insist", "a read-insist re-ask is running"),
        };
        // (F11-11) the turn transition names its stream where a death record of this run looks
        if let Some(suffix) = stream {
            note_turn_stream(ctx, name, suffix);
        }
        let mut wires = TurnWires {
            name,
            kick: Some(ctx.kick_path.clone()),
            on_running: None,
            on_kill: None,
            record: Default::default(),
        };
        if let Some(site) = sec.kill_site.as_mut() {
            if let Some(suffix) = stream {
                site.on.events = ctx.hf(suffix);
            }
            wires.record = std::sync::Arc::new(std::sync::Mutex::new(site.on.clone()));
            wires.on_running = Some(turn_on_running(
                &site.store,
                &site.pending,
                &wires.record,
                note,
            ));
            wires.on_kill = Some(site.hook(name));
        }
        wires
    }

    /// After the turn: a turn that was stopped (timeout, `--kick`, a guard) has its kill told and
    /// recorded ([`secondary_kill`]). Returns the turn's problem text, `None`: it was not stopped.
    fn settle(
        self,
        ctx: &Context,
        sec: &mut Secondary,
        outcome: &AttemptOutcome,
        timeout_sec: f64,
    ) -> Option<String> {
        // (wave 3c, F23-3) a kill of this turn writes its record on the one the turn has on disk
        if let (Some(site), Ok(r)) = (sec.kill_site.as_mut(), self.record.lock()) {
            site.on = r.clone();
        }
        let (survivors, kill, kind) = match outcome {
            AttemptOutcome::TimedOut {
                survivors, kill, ..
            } => (survivors, kill, None),
            AttemptOutcome::Stopped {
                survivors,
                kill,
                kind,
                ..
            } => (survivors, kill, Some(kind)),
            _ => return None,
        };
        let stop = match kind {
            Some(c3_core::engine::StopKind::Kick) => {
                let _ = run_fs::remove_file(&ctx.kick_path);
                "stopped by the operator (-Kick)".to_string()
            }
            Some(c3_core::engine::StopKind::Guard { reason }) => {
                let stop = format!("stopped by C3's init guard: {reason}");
                // (C3, qwen, F03-1) a turn that had ended by itself was not killed
                if kill.is_none() && survivors.is_empty() {
                    return Some(stop);
                }
                stop
            }
            _ => format!("timeout after {timeout_sec} s"),
        };
        Some(secondary_kill(
            &stop,
            kill.clone(),
            survivors,
            self.name,
            sec,
        ))
    }
}

/// Returns the outcome, the wall seconds, the engine's own outcome text, the claude run, whether
/// the stream is withheld and - a turn that was stopped - its problem text.
#[allow(clippy::type_complexity)]
fn run_codex_secondary(
    args: RunSecondary,
    sec: &mut Secondary,
) -> (
    AttemptOutcome,
    f64,
    String,
    Option<ClaudeRunDetail>,
    bool,
    Option<String>,
) {
    let RunSecondary {
        ctx,
        kind,
        sandbox,
        effort,
        schema_arg,
        thread,
        prompt_text,
        last_path,
        events_path,
        stderr_path,
        timeout_sec,
        stream,
    } = args;
    let engine = engine_kind_of(&ctx.engine);
    // muse takes its prompt through a fresh `--prompt-file` per turn (distinct from the main one);
    // (0.2.16, W2a-9) the guard removes it when the turn returns.
    let prompt_guard = TempPromptFile::write_fresh(
        ctx.prompt_file.is_some(),
        &uuid::Uuid::new_v4().simple().to_string(),
        prompt_text,
    );
    let prompt_file = prompt_guard.path();
    let mut request = Request {
        prompt: prompt_text.to_string(),
        brief_path: None,
        model: if ctx.identity.model_source == "unknown" {
            String::new()
        } else {
            ctx.identity.model.clone()
        },
        provider: if ctx.identity.provider_source.is_empty() {
            String::new()
        } else {
            ctx.identity.provider.clone()
        },
        engine,
        effort,
        timeout_sec,
        mode: Mode::New,
        sandbox: sandbox.to_string(),
        schema_path: schema_arg,
        extra_config: with_context_config(&ctx.r.extra_config, &ctx.context_config),
        agent_config: bridge_config_for(engine, &ctx.r.extra_config),
        output_last_message: if engine == EngineKind::Codex {
            Some(last_path.to_path_buf())
        } else {
            None
        },
        prompt_file,
        max_model_steps: if ctx.o.max_model_steps > 0 {
            Some(ctx.o.max_model_steps as u32)
        } else {
            None
        },
        new_thread: None,
        add_dirs: Vec::new(),
    };
    // The resume must carry the request's own lineage (the core refuses a cross-lineage resume).
    let lineage = request.lineage();
    request.mode = Mode::Resume {
        thread: thread.to_string(),
        lineage,
    };
    let request = request.claude_turn(ctx);
    let files = TurnFiles {
        events: events_path.to_path_buf(),
        stderr: stderr_path.to_path_buf(),
    };
    let turn = TurnRequest {
        request,
        consultation: ConsultationId(ctx.consult_id.clone()),
        attempt: c3_core::engine::AttemptId(ctx.consult_id.clone()),
        kind,
        continuation: Some(c3_core::engine::Continuation::Native(
            c3_core::engine::ConversationId(thread.to_string()),
        )),
    };
    let plan_err = |e: c3_core::engine::EngineError| AttemptOutcome::LaunchFailed {
        child_exists: false,
        message: format!("the secondary turn could not be planned ({e:?})"),
    };
    let start = std::time::Instant::now();
    let mut withheld = false;
    let mut wires = TurnWires::of(ctx, sec, kind, stream);
    // (wave 26c, D1) every further turn watches the kick file: a kicked format repair leaves the
    // first reply standing; (wave 27c, D2 / F30-5) a kicked timeout continuation is cancelled and
    // the run keeps the main turn's timeout outcome and its salvage.
    let (secondary_kick, on_running, on_kill) = (
        wires.kick.take(),
        wires.on_running.take(),
        wires.on_kill.take(),
    );
    // `engine_outcome` is the engine turn's own framed outcome text (`AgyTurn`/`MuseTurn`
    // `.outcome`), used to frame an engine repair/continuation failure exactly; empty for codex.
    let mut claude_run: Option<ClaudeRunDetail> = None;
    let (outcome, engine_outcome) = match ctx.engine.as_str() {
        "claude" => {
            let eng = claude_engine(
                ctx,
                TurnFiles::default(),
                files,
                0,
                secondary_kick.clone(),
                on_running,
                on_kill,
            );
            match eng.run_detailed(&turn) {
                Ok(r) => {
                    claude_run = Some(ClaudeRunDetail {
                        events: r.events.clone(),
                        turn: r.turn.clone(),
                        killed: r.killed,
                    });
                    (r.outcome, r.turn.outcome)
                }
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "agy" => {
            let eng = crate::engines::agy::AgyEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                no_network: false,
                models_timeout_sec: 45,
                stall_sec: 0,
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "muse" => {
            let eng = crate::engines::muse::MuseEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "grok" => {
            let eng = crate::engines::grok::GrokEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                // A secondary turn is exempt from the zero-tool-call review guard (it only fires on
                // the PRIMARY turn); the purpose is carried for completeness.
                purpose: ctx.o.purpose.clone(),
                raw: ctx.r.raw,
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "kimi" => {
            let eng = crate::engines::kimi::KimiEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                // A secondary turn is exempt from the zero-tool-call review guard (primary-only);
                // the purpose is carried for completeness.
                purpose: ctx.o.purpose.clone(),
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "vibe" => {
            let eng = crate::engines::vibe::VibeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "mcode" => {
            let eng = crate::engines::mcode::McodeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "zcode" => {
            let eng = crate::engines::zcode::ZcodeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "mimo" => {
            let eng = crate::engines::mimo::MimoEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                project: ctx.repo_root.clone(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
                endpoint: ctx.engine_endpoint.clone(),
                api_billing_accepted: ctx.engine_api_billing_accepted,
                endpoint_from_roster: ctx.engine_endpoint_from_roster,
                login_provider: ctx.engine_login_provider.clone(),
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, r.turn.outcome),
                Err(e) => (plan_err(e), String::new()),
            }
        }
        "qwen" => {
            let eng = crate::engines::qwen::QwenEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                project: ctx.repo_root.clone(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
                endpoint: ctx.engine_endpoint.clone(),
                api_billing_accepted: ctx.engine_api_billing_accepted,
                endpoint_from_roster: ctx.engine_endpoint_from_roster,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => {
                    withheld = r.turn.withheld;
                    (r.outcome, r.turn.outcome)
                }
                Err(e) => (plan_err(e), String::new()),
            }
        }
        _ => {
            use c3_core::engine::Engine;
            let eng = CodexEngine {
                launcher: ctx.launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                kick_path: secondary_kick.clone(),
                on_running,
                on_kill,
                // (C3 0.2.4) the sub-agent guard watches the continuation / repair turns too
                // (percent 0 = guard only, no budget stop on a secondary turn).
                budget: crate::engines::subprocess::BudgetWatch::of(
                    0,
                    &providers::get_codex_home(),
                    ctx.subagents_allowed == Some(false),
                ),
            };
            (eng.run(&turn).unwrap_or_else(plan_err), String::new())
        }
    };
    let wall = round1(start.elapsed().as_secs_f64());
    let stopped = wires.settle(ctx, sec, &outcome, timeout_sec);
    (outcome, wall, engine_outcome, claude_run, withheld, stopped)
}

/// The timeout continuation (`codex-consult.ps1:3626`): after a killed main turn, ONE
/// `resume <thread>` turn — the main turn's options — asks the reviewer to finish now. Gated by
/// the thread, survivors, files-changed and the killed turn's own failure evidence.
/// Inputs to [`run_timeout_continuation`]: the run context, the resume candidate/drift/survivors,
/// the kill-confirmation state and the main turn's stderr/error/wall, plus the `&mut` run state the
/// continuation updates and the stall/running hooks. Borrows and `&mut` slots are moved in.
pub(super) struct TimeoutContinuation<'a> {
    pub(super) ctx: &'a Context,
    // (0.6.0, wave 29) the claude killed turn's session (its minted id the init confirmed) when the
    // run has no verified thread; `""` for every other engine.
    pub(super) candidate: &'a str,
    pub(super) drift: &'a Drift,
    pub(super) survivors: &'a [u32],
    // (wave 27c, D16) `Some((pid, why))` when the main turn's tree kill could not be confirmed:
    // no continuation is attempted (the orphan may still hold the thread).
    pub(super) kill_unconfirmed: Option<&'a (u32, String)>,
    pub(super) main_stderr: &'a str,
    pub(super) main_event_error: &'a str,
    pub(super) main_wall: f64,
    pub(super) sec: &'a mut Secondary,
    pub(super) bridge_outcome: &'a mut String,
    pub(super) raw_text: &'a mut String,
    pub(super) thread: &'a mut String,
    pub(super) thread_source: &'a mut String,
    pub(super) usable: &'a mut bool,
    pub(super) provider_failure: &'a mut Option<c3_core::ledger::ProviderFailure>,
    // (wave 26b, D12) `Some(n)` when the main turn was STOPPED by the stall cut (n s without an
    // event) rather than the wall-clock timeout — the console line says so.
    pub(super) stalled_secs: Option<i64>,
}

pub(super) fn run_timeout_continuation(args: TimeoutContinuation) {
    let TimeoutContinuation {
        ctx,
        candidate,
        drift,
        survivors,
        kill_unconfirmed,
        main_stderr,
        main_event_error,
        main_wall,
        sec,
        bridge_outcome,
        raw_text,
        thread,
        thread_source,
        usable,
        provider_failure,
        stalled_secs,
    } = args;
    let continue_thread = if thread.is_empty() && !candidate.is_empty() {
        candidate.to_string()
    } else {
        thread.clone()
    };
    sec.continue_thread = continue_thread.clone();
    let continue_events_rel = ctx.hf("continue.events.jsonl");
    let continue_events_path = ctx.hpath("continue.events.jsonl");

    // Gate (the plugin's `$continueSkip`).
    let mut skip = String::new();
    if let Some((pid, why)) = kill_unconfirmed {
        // (D16) the kill of the main turn was not confirmed: the orphan may still hold the thread,
        // so no continuation runs on it.
        skip = format!(
            "the kill of the main turn was not confirmed ({why}) - pid {pid} may still hold the thread"
        );
    } else if ctx.r.continue_sec <= 0 {
        skip = "-ContinueSec 0".to_string();
    } else if !sec.claude_proof_skip.is_empty() {
        // (0.6.0, wave 29b, E12) a continuation would resume a session that ran outside the proof
        skip = sec.claude_proof_skip.clone();
    } else if continue_thread.is_empty() {
        skip = "the thread of the killed turn is not known".to_string();
    } else if !survivors.is_empty() {
        skip = format!("{} process(es) survived the kill", survivors.len());
    } else {
        let mut moved: Vec<&str> = Vec::new();
        // (B1) a reviewer in a throwaway worktree reads a frozen tree: a live-tree change during
        // the run does not change what the continuation would read.
        if drift.tree_changed && ctx.review_tree.is_none() {
            moved.push("the working tree");
        }
        if drift.brief_changed {
            moved.push("the brief");
        }
        if !drift.artifacts_changed_paths.is_empty() {
            moved.push("an artifact");
        }
        if !moved.is_empty() {
            skip = format!("files changed during the run ({})", moved.join(", "));
        }
    }
    // (wave 8 = plugin wave 30, T15) a continuation spends more of the window: none once the
    // thread's 5-hour window is already at the quota budget
    if skip.is_empty() && ctx.is_codex() && ctx.budget.percent > 0 {
        let rp = c3_core::quota::codex_rollout_path(&continue_thread, &providers::get_codex_home());
        let w = c3_core::quota::read_primary_window(rp.as_deref());
        if let Some(used) = w.used {
            let ahead = w
                .resets_at
                .map(|r| r.with_timezone(&chrono::Utc) > chrono::Utc::now())
                .unwrap_or(true);
            if used >= ctx.budget.percent as f64 && ahead {
                skip = format!(
                    "the {} is {} % used - at the quota budget {} %",
                    w.name,
                    c3_core::quota::format_percent(used),
                    ctx.budget.percent
                );
            }
        }
    }
    if skip.is_empty()
        && (sec.killed_adapter_class == "quota" || sec.killed_adapter_class == "auth")
    {
        // (wave 29, D6) the adapter's class of the killed turn (claude: a rejecting rate-limit
        // event before the kill) - `Get-KilledTurnFailure -AdapterClass`
        let text = sec
            .killed_adapter_texts
            .iter()
            .find(|t| !t.trim().is_empty())
            .map(|t| c3_core::one_line(t))
            .unwrap_or_else(|| {
                format!("the {} class of the turn's rules", sec.killed_adapter_class)
            });
        skip = format!(
            "the killed turn reported a {} failure ({text})",
            sec.killed_adapter_class
        );
    }
    if skip.is_empty() {
        if let Some((class, text)) =
            crate::consult::secondary::get_killed_turn_failure(main_event_error, main_stderr)
        {
            skip = format!("the killed turn reported a {class} failure ({text})");
        }
    }
    if !skip.is_empty() {
        sec.timeout_continue = Some(c3_core::ledger::TimeoutContinue {
            thread: continue_thread,
            wall_seconds: 0.0,
            outcome: format!("not attempted: {skip}"),
            events: None,
            usage: None,
            ..Default::default()
        });
        return;
    }

    // The continuation prompt (the main turn's contract; prompt-only re-sends the schema).
    let continue_prompt = continuation_prompt(ctx, stalled_secs);

    let tmp = std::env::temp_dir();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let continue_last = tmp.join(format!("codex-consult-continue-last-{id}.md"));
    let continue_stderr = tmp.join(format!("codex-consult-continue-stderr-{id}.txt"));
    sec.own_temp_files(&[&continue_last, &continue_stderr]);
    // The schema flag rides a native (agy/muse) or output-schema (codex) transport; prompt-only
    // re-sends the schema in the prompt instead.
    let schema_arg = if !ctx.r.raw
        && (ctx.transport.transport == "output-schema" || ctx.transport.transport == "native")
    {
        ctx.schema_path.clone()
    } else {
        None
    };

    let stopped_at = if let Some(n) = stalled_secs {
        format!(
            "stopped at {} s ({n} s without an event)",
            fmt_wall(main_wall)
        )
    } else {
        format!(
            "killed at {} s of {} s",
            fmt_wall(main_wall),
            ctx.r.timeout_sec
        )
    };
    println!(
        "{TOOL}: the main turn was {stopped_at}; one continuation turn on thread {} (up to {} s)",
        continue_thread, ctx.r.continue_sec
    );
    sec.continue_ran = true;
    // The continuation event stream is a further turn (added before the run, like the plugin).
    sec.continue_events_rel = Some(continue_events_rel.clone());

    let continue_turn = RunSecondary {
        ctx,
        kind: TurnKind::TimeoutContinuation,
        sandbox: &sandbox_label(&ctx.o),
        effort: ctx.effort.sent.clone(),
        schema_arg,
        thread: &continue_thread,
        prompt_text: &continue_prompt,
        last_path: &continue_last,
        events_path: &continue_events_path,
        stderr_path: &continue_stderr,
        timeout_sec: ctx.r.continue_sec as f64,
        stream: Some("continue.events.jsonl"),
    };
    let (outcome, wall, engine_outcome, claude_run, withheld, stopped) =
        run_codex_secondary(continue_turn, sec);
    let stopped = stopped.unwrap_or_default();
    let is_engine = !ctx.is_codex();
    sec.continue_wall = wall;
    sec.continue_withheld = withheld;
    sec.claude_turns.extend(claude_run);
    let events_field = if run_fs::is_file(&continue_events_path) {
        Some(continue_events_rel.clone())
    } else {
        None
    };

    let mut continue_problem = String::new();
    let mut cont_usage: Option<Usage> = None;
    match outcome {
        AttemptOutcome::Completed(reply) => {
            cont_usage = reply.usage.clone();
            let cont_raw = reply.raw_text.trim().to_string();
            let cont_thread = match &reply.conversation {
                c3_core::engine::ConversationTrust::Verified(c)
                | c3_core::engine::ConversationTrust::Candidate(c) => c.0.clone(),
                _ => String::new(),
            };
            if !cont_thread.is_empty() && cont_thread != continue_thread {
                continue_problem = format!(
                    "the continuation came back on thread {cont_thread}, not {continue_thread}"
                );
            } else if cont_raw.is_empty() {
                continue_problem = "empty reply".to_string();
            } else {
                let (ok, reason) =
                    crate::consult::secondary::test_continuation_reply(&cont_raw, ctx.r.raw);
                if !ok {
                    continue_problem = format!("not a usable reply - {reason}");
                    sec.continue_rejected = true;
                    sec.continue_rejected_text = cont_raw.clone();
                    sec.continue_rejected_why = reason;
                }
            }
            if continue_problem.is_empty() {
                sec.continued = true;
                *bridge_outcome = "usable reply".to_string();
                *usable = true;
                *raw_text = reply.raw_text.clone();
                sec.reply_file = Some(continue_last.clone());
                *thread = continue_thread.clone();
                *thread_source = "events".to_string();
            }
        }
        AttemptOutcome::Stopped {
            kind: c3_core::engine::StopKind::Kick,
            ..
        } => {
            // (D2) the operator kicked the continuation: the continuation records the operator
            // stop, but the RUN keeps the main turn's timeout outcome and its salvage. No operator
            // provider_failure (the failure of record is the timeout, not the operator).
            continue_problem = "stopped by the operator (-Kick)".to_string();
            sec.continue_kicked = true;
        }
        AttemptOutcome::Stopped {
            kind: c3_core::engine::StopKind::Guard { reason },
            ..
        } => {
            // (C3, qwen, F03-1) the engine's stream guard stopped the continuation: its kill (if
            // one ran) is told and recorded as a timeout's; nothing of this turn is kept (no
            // `continue_killed`, so no salvage of it), and the run's failure is `capability`.
            continue_problem = stopped;
            *provider_failure = Some(finalize_pf(c3_core::ledger::ProviderFailure {
                class: "capability".into(),
                message: format!("stopped by C3's init guard: {reason}"),
                ..Default::default()
            }));
        }
        AttemptOutcome::TimedOut { .. } | AttemptOutcome::Stopped { .. } => {
            // (wave 27c D16; 28e E1/E18/E23) the kill told as confirmed or not; survivors,
            // unverified descendants or an unknown tree keep the record
            continue_problem = stopped;
            sec.continue_killed = true;
        }
        AttemptOutcome::ProviderFailure {
            failure: pf,
            exit_code,
        } => {
            // An engine frames the failure with its own turn outcome; codex frames a non-clean
            // continuation exit as `codex exit N - <err>` (bare `codex exit N` with no error text).
            if is_engine {
                continue_problem = engine_outcome.trim_start_matches("failed: ").to_string();
                *provider_failure = Some(finalize_pf(pf));
            } else {
                let n = exit_code.unwrap_or(-1);
                continue_problem = if pf.message.trim().is_empty() {
                    format!("codex exit {n}")
                } else {
                    format!("codex exit {n} - {}", pf.message)
                };
                *provider_failure = Some(finalize_pf(pf));
            }
        }
        AttemptOutcome::LaunchFailed { message, .. } => {
            continue_problem = format!("could not start codex - {message}");
        }
        AttemptOutcome::Cancelled => {
            continue_problem = "cancelled".to_string();
        }
    }

    sec.continue_usage = cont_usage.clone();
    sec.timeout_continue = Some(c3_core::ledger::TimeoutContinue {
        thread: continue_thread,
        wall_seconds: wall,
        outcome: if sec.continued {
            "usable reply".to_string()
        } else {
            format!("failed: {continue_problem}")
        },
        events: events_field,
        usage: cont_usage,
        ..Default::default()
    });
}

/// The format repair (`codex-consult.ps1:3845`): a substantive prose reply on a verified thread
/// earns ONE convert-only `resume <thread>` turn at the lowest effort, no `--output-schema`.
/// Inputs to [`run_format_repair`]: the run context and its store/records, the verified thread and
/// whether the reply is usable, plus the `&mut` reply state the repair turn updates. Borrows and
/// `&mut` slots are moved in.
pub(super) struct FormatRepair<'a> {
    pub(super) ctx: &'a Context,
    pub(super) store: &'a FilesStore,
    pub(super) pending: &'a PendingRef,
    pub(super) base_record: &'a PendingRecord,
    pub(super) thread: &'a str,
    pub(super) thread_source: &'a str,
    pub(super) usable: bool,
    pub(super) sec: &'a mut Secondary,
    pub(super) structured: &'a mut Option<StructuredReply>,
    pub(super) raw_text: &'a mut String,
    pub(super) validation_error: &'a mut String,
}

pub(super) fn run_format_repair(args: FormatRepair) {
    let FormatRepair {
        ctx,
        store,
        pending,
        base_record,
        thread,
        thread_source,
        usable,
        sec,
        structured,
        raw_text,
        validation_error,
    } = args;
    let eligible = ctx.r.repair_enabled
        && structured.is_none()
        && usable
        && !ctx.r.raw
        && !thread.is_empty()
        && thread_source == "events";
    if !eligible {
        return;
    }
    let gate = crate::consult::secondary::prose_gate(raw_text);
    if !gate.substantive {
        // No repair turn: the validation_error names why (`(format repair not attempted: ...)`).
        *validation_error = format!(
            "{} (format repair not attempted: {})",
            validation_error, gate.reason
        );
        return;
    }

    let original_prose = raw_text.clone();
    let mut repair_reason = validation_error.clone();
    if repair_reason.chars().count() > 200 {
        repair_reason = repair_reason.chars().take(200).collect();
    }
    sec.repair_reason = repair_reason;

    // The original prose, byte for byte, kept next to the handoff BEFORE the repair process.
    let original_full = ctx.hpath("original.md");
    let _ = c3_core::store::write_text_atomic(&original_full, original_prose.as_bytes());
    sec.original_rel = ctx.hf("original.md");
    sec.original_prose = original_prose;

    // The recovery record names the saved prose BEFORE the repair process exists (state
    // launching), then the callback flips it to running with the repair pid.
    let original_repo_rel = c3_core::paths::repo_relative(&ctx.repo_root, &original_full)
        .unwrap_or_else(|| original_full.to_string_lossy().to_string());
    let mut launching = base_record.clone();
    launching.state = PendingState::Launching;
    launching.original = Some(original_repo_rel.clone());
    launching.first_reply = Some("usable prose (format repair in progress)".to_string());
    launching.note = "format repair turn being started; its pid is not recorded yet".to_string();
    let _ = store.write_pending(pending, &launching);

    // a kill of the repair writes its record on this one: it names the saved prose
    if let Some(site) = sec.kill_site.as_mut() {
        site.on = launching;
    }

    let repair_timeout = ctx.r.timeout_sec.min(300);
    sec.repair_timeout = repair_timeout;
    let tmp = std::env::temp_dir();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let repair_last = tmp.join(format!("codex-consult-repair-last-{id}.md"));
    // codex keeps the repair event stream in a temp file (removed → the ledger `events` is null);
    // an engine keeps it next to the handoff (`NN-<prefix>-<reply>.repair.events.jsonl`).
    let is_engine = !ctx.is_codex();
    let repair_events = if is_engine {
        ctx.hpath("repair.events.jsonl")
    } else {
        tmp.join(format!("codex-consult-repair-events-{id}.jsonl"))
    };
    let repair_events_rel = ctx.hf("repair.events.jsonl");
    let repair_stderr = tmp.join(format!("codex-consult-repair-stderr-{id}.txt"));
    sec.own_temp_files(&[&repair_last, &repair_stderr]);
    if !is_engine {
        sec.own_temp_files(&[&repair_events]);
    }
    // An engine on a native transport passes the schema flag on the repair turn too (codex is
    // always prompt-only on a repair turn — no schema flag).
    let repair_schema = if is_engine && ctx.transport.transport == "native" {
        ctx.schema_path.clone()
    } else {
        None
    };

    let repair_prompt = format_repair_prompt(&ctx.consult_id);

    let repair_turn = RunSecondary {
        ctx,
        kind: TurnKind::FormatRepair,
        sandbox: "read-only",
        effort: repair_effort(ctx),
        schema_arg: repair_schema,
        thread,
        prompt_text: &repair_prompt,
        last_path: &repair_last,
        events_path: &repair_events,
        stderr_path: &repair_stderr,
        timeout_sec: repair_timeout as f64,
        // an engine keeps its repair stream
        stream: is_engine.then_some("repair.events.jsonl"),
    };
    let (outcome, wall, engine_outcome, claude_run, _, stopped) =
        run_codex_secondary(repair_turn, sec);
    let stopped = stopped.unwrap_or_default();

    sec.claude_turns.extend(claude_run);
    let mut repair_problem = String::new();
    let mut repair_usage: Option<Usage> = None;
    let mut repair_thread = String::new();
    let mut repaired: Option<StructuredReply> = None;
    match outcome {
        AttemptOutcome::Completed(reply) => {
            repair_usage = reply.usage.clone();
            repair_thread = match &reply.conversation {
                c3_core::engine::ConversationTrust::Verified(c)
                | c3_core::engine::ConversationTrust::Candidate(c) => c.0.clone(),
                _ => String::new(),
            };
            let rr = reply.raw_text.trim();
            if rr.is_empty() {
                repair_problem = "empty reply".to_string();
            } else {
                match crate::engines::codex::parse_structured(rr) {
                    Some(s) => {
                        // .reply.json holds the repaired object, byte for byte.
                        *raw_text = reply.raw_text.clone();
                        sec.reply_file = Some(repair_last.clone());
                        repaired = Some(s);
                    }
                    None => {
                        repair_problem = format!(
                            "still not valid: {}",
                            ingest::first_validation_error_engine(rr, &ctx.engine)
                        );
                    }
                }
            }
        }
        AttemptOutcome::Stopped {
            kind: c3_core::engine::StopKind::Kick,
            ..
        } => {
            // (wave 26c, D1) the operator stopped the format repair only: the first reply STANDS
            // (not converted). No operator class; a warning is emitted in the caller.
            sec.repair_kicked = true;
            repair_problem = "the operator stopped the format repair (-Kick)".to_string();
        }
        AttemptOutcome::Stopped {
            kind: c3_core::engine::StopKind::Guard { .. },
            ..
        } => {
            // (C3, qwen, F03-1) the stream guard stopped the format repair: its kill (if one ran)
            // is told and recorded as a timeout's; nothing of the repair is kept (no
            // `repair_killed`), and the first reply stands as after any failed repair.
            repair_problem = stopped;
        }
        AttemptOutcome::TimedOut { .. } | AttemptOutcome::Stopped { .. } => {
            // (wave 27c D16; 28e E1/E18/E23) as the continuation's kill
            repair_problem = stopped;
            sec.repair_killed = true;
        }
        AttemptOutcome::ProviderFailure { failure, exit_code } => {
            if is_engine {
                // An engine repair failure keeps the turn's own framed outcome (e.g. a resume that
                // landed on a new conversation: `parent conversation X not found, agy started Y`).
                let framed = engine_outcome.trim_start_matches("failed: ").to_string();
                repair_problem = if !framed.is_empty() {
                    framed
                } else if failure.message.trim().is_empty() {
                    format!("{} exit {}", ctx.engine, exit_code.unwrap_or(-1))
                } else {
                    failure.message.clone()
                };
            } else {
                // The plugin frames a non-clean codex repair exit as a bare `codex exit N`.
                repair_problem = format!("codex exit {}", exit_code.unwrap_or(-1));
            }
        }
        AttemptOutcome::LaunchFailed { message, .. } => {
            repair_problem = format!("could not start {} - {message}", ctx.engine);
        }
        AttemptOutcome::Cancelled => {
            repair_problem = "cancelled".to_string();
        }
    }

    // Drift notes: a different repair thread, then the prose-vs-object comparison.
    let mut drift_notes: Vec<String> = Vec::new();
    if !repair_thread.is_empty() && repair_thread != thread {
        drift_notes.push("repair returned a different thread id".to_string());
    }
    if let Some(s) = &repaired {
        for d in crate::consult::secondary::get_format_repair_drift(&sec.original_prose, s) {
            drift_notes.push(d);
        }
        *validation_error = String::new();
        sec.repaired_ok = true;
        *structured = repaired;
    } else {
        *validation_error = format!(
            "{} (format repair failed: {})",
            validation_error,
            c3_core::one_line(&repair_problem)
        );
    }
    sec.drift_notes = drift_notes.clone();

    sec.format_retry = Some(c3_core::ledger::FormatRetry {
        attempted: true,
        reason: sec.repair_reason.clone(),
        succeeded: sec.repaired_ok,
        thread: repair_thread,
        wall_seconds: wall,
        usage: repair_usage,
        drift: drift_notes
            .iter()
            .map(|d| serde_json::Value::String(d.clone()))
            .collect(),
        original: sec.original_rel.clone(),
        // codex's repair event stream is a temp file (removed → null); an engine keeps it at the
        // handoff path.
        events: if is_engine && run_fs::is_file(&repair_events) {
            Some(repair_events_rel.clone())
        } else {
            None
        },
        schema_transport: if is_engine {
            ctx.transport.transport.clone()
        } else {
            "prompt-only".to_string()
        },
        ..Default::default()
    });
    if is_engine {
        sec.repair_events_rel = Some(repair_events_rel);
    }
    sec.repair_wall = wall;
    sec.repair_console = format!(
        "format repair: {} in {} s; drift: {} note(s)",
        if sec.repaired_ok {
            "succeeded"
        } else {
            "failed"
        },
        fmt_wall(wall),
        drift_notes.len()
    );

    // (wave 28c, D11) A codex repair turn's temp event stream is counted for compactions before the
    // end of the run removes it with the other temporary files.
    if !is_engine {
        sec.repair_compactions = compaction_count(&[repair_events.as_path()]);
    }
}

/// The lowest effort of the endpoint's vocabulary for a repair turn (`Get-RepairEffort`).
fn repair_effort(ctx: &Context) -> Option<String> {
    if ctx.effort.mapping == "native" {
        return ctx.effort.sent.clone();
    }
    let host = &ctx.identity.host;
    if host == "engine:kimi" {
        // only a level the model lists, and none where the run's own turn got none
        ctx.effort.sent.as_ref()?;
        let levels = crate::consult::effort::kimi_levels(&ctx.identity.model);
        return crate::consult::effort::kimi_level(&levels, "low");
    }
    if !host.is_empty() {
        if let Some(cap) = caps(host) {
            if let Some((_, low)) = vocabulary_map(cap.vocabulary, "low") {
                return Some(low.to_string());
            }
        }
    }
    ctx.effort.sent.clone()
}

/// Run one engine secondary turn (currently the agy denial retry) and return the outcome, the
/// engine detail, the wall seconds and the kept events-file rel path.
/// `new_conversation` runs the turn as a fresh thread (`Mode::New`, no resume / no continuation) -
/// the grok read-insist re-ask uses it so a stubborn zero-tool thread is abandoned, not resumed;
/// every other caller (the denial retry, the kimi read-insist) resumes `thread`. (0.4.0) The last value
/// is the problem text of a turn that was stopped ([`TurnWires::settle`]).
#[allow(clippy::too_many_arguments)]
fn run_engine_secondary(
    ctx: &Context,
    kind: TurnKind,
    thread: &str,
    prompt_text: &str,
    events_suffix: &str,
    timeout_sec: f64,
    new_conversation: bool,
    sec: &mut Secondary,
) -> (AttemptOutcome, EngineDetail, f64, String, Option<String>) {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let stderr_path =
        std::env::temp_dir().join(format!("codex-consult-{}-stderr-{id}.txt", ctx.file_prefix));
    sec.own_temp_files(&[&stderr_path]);
    let mut wires = TurnWires::of(ctx, sec, kind, Some(events_suffix));
    let (kick, on_running, on_kill) = (
        wires.kick.take(),
        wires.on_running.take(),
        wires.on_kill.take(),
    );
    let events_path = ctx.hpath(events_suffix);
    // (0.2.16, W2a-9) the turn's prompt file goes when the guard drops (every exit path)
    let prompt_guard = TempPromptFile::write_fresh(ctx.prompt_file.is_some(), &id, prompt_text);
    let mut request = make_live_request_engine(ctx, Mode::New);
    request.prompt = prompt_text.to_string();
    request.prompt_file = prompt_guard.path();
    request.timeout_sec = timeout_sec;
    if !new_conversation {
        let lineage = request.lineage();
        request.mode = Mode::Resume {
            thread: thread.to_string(),
            lineage,
        };
    }
    let files = TurnFiles {
        events: events_path.clone(),
        stderr: stderr_path.clone(),
    };
    let turn = TurnRequest {
        request,
        consultation: ConsultationId(ctx.consult_id.clone()),
        attempt: c3_core::engine::AttemptId(ctx.consult_id.clone()),
        kind,
        continuation: if new_conversation {
            None
        } else {
            Some(c3_core::engine::Continuation::Native(
                c3_core::engine::ConversationId(thread.to_string()),
            ))
        },
    };
    let start = std::time::Instant::now();
    let (outcome, detail) = match ctx.engine.as_str() {
        "claude" => {
            let eng = claude_engine(
                ctx,
                TurnFiles::default(),
                files,
                0,
                kick,
                on_running,
                on_kill,
            );
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome.clone(), claude_detail(&r)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "agy" => {
            let eng = crate::engines::agy::AgyEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                no_network: false,
                models_timeout_sec: 45,
                stall_sec: 0,
                kick_path: kick,
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, agy_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "grok" => {
            let eng = crate::engines::grok::GrokEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                // A secondary turn is exempt from the review guard (primary-only); purpose carried
                // for completeness.
                purpose: ctx.o.purpose.clone(),
                raw: ctx.r.raw,
                kick_path: kick,
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, grok_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "kimi" => {
            let eng = crate::engines::kimi::KimiEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                // A secondary turn is exempt from the review guard (primary-only); purpose carried
                // for completeness.
                purpose: ctx.o.purpose.clone(),
                kick_path: kick,
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, kimi_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "vibe" => {
            let eng = crate::engines::vibe::VibeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: kick,
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, engine::vibe_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "mcode" => {
            let eng = crate::engines::mcode::McodeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: kick,
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, engine::mcode_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "zcode" => {
            let eng = crate::engines::zcode::ZcodeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: kick,
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, engine::zcode_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "mimo" => {
            let eng = crate::engines::mimo::MimoEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                project: ctx.repo_root.clone(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: kick,
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
                endpoint: ctx.engine_endpoint.clone(),
                api_billing_accepted: ctx.engine_api_billing_accepted,
                endpoint_from_roster: ctx.engine_endpoint_from_roster,
                login_provider: ctx.engine_login_provider.clone(),
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, engine::mimo_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        "qwen" => {
            let eng = crate::engines::qwen::QwenEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                project: ctx.repo_root.clone(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                purpose: ctx.o.purpose.clone(),
                kick_path: kick,
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
                endpoint: ctx.engine_endpoint.clone(),
                api_billing_accepted: ctx.engine_api_billing_accepted,
                endpoint_from_roster: ctx.engine_endpoint_from_roster,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, engine::qwen_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
        _ => {
            let eng = crate::engines::muse::MuseEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary: TurnFiles::default(),
                secondary: files,
                stall_sec: 0,
                kick_path: kick,
                on_running,
                on_kill,
            };
            match eng.run_detailed(&turn) {
                Ok(r) => (r.outcome, muse_detail(&r.turn)),
                Err(e) => (
                    AttemptOutcome::LaunchFailed {
                        child_exists: false,
                        message: format!("{e:?}"),
                    },
                    EngineDetail::default(),
                ),
            }
        }
    };
    let wall = round1(start.elapsed().as_secs_f64());
    let events_rel = if run_fs::is_file(&events_path) {
        ctx.hf(events_suffix)
    } else {
        String::new()
    };
    let stopped = wires.settle(ctx, sec, &outcome, timeout_sec);
    (outcome, detail, wall, events_rel, stopped)
}

/// The agy denial retry (F11): a tool was auto-denied and the turn produced nothing → one more
/// `--conversation <thread>` turn telling the model not to call it. Gated by the engine's
/// denial-retry capability, `--denial-retry 1`, a verified thread and no tree problem.
/// Inputs to [`run_engine_denial_retry`]: the run context, the engine detail and tree-kill problem,
/// plus the `&mut` run state the retry updates. Borrows and `&mut` slots are moved in.
pub(super) struct DenialRetry<'a> {
    pub(super) ctx: &'a Context,
    pub(super) detail: &'a EngineDetail,
    pub(super) tree_problem: &'a str,
    pub(super) sec: &'a mut Secondary,
    pub(super) bridge_outcome: &'a mut String,
    pub(super) raw_text: &'a mut String,
    pub(super) thread: &'a mut String,
    pub(super) thread_source: &'a mut String,
    pub(super) usable: &'a mut bool,
    pub(super) forced_class: &'a mut String,
    // (0.4.0) whether the operator kicked the retry
    pub(super) kicked: &'a mut bool,
}

pub(super) fn run_engine_denial_retry(args: DenialRetry) {
    let DenialRetry {
        ctx,
        detail,
        tree_problem,
        sec,
        bridge_outcome,
        raw_text,
        thread,
        thread_source,
        usable,
        forced_class,
        kicked,
    } = args;
    let denial_ok = c3_core::lineage::engine_spec(&ctx.engine)
        .map(|s| s.denial_retry)
        .unwrap_or(false);
    if !(denial_ok
        && ctx.o.denial_retry == 1
        && detail.denied_empty
        && !thread.is_empty()
        && tree_problem.is_empty())
    {
        return;
    }
    let mut reason = detail.denial_line.clone();
    if reason.chars().count() > 200 {
        reason = reason.chars().take(200).collect();
    }
    let denied_tool = if !detail.tool_name.is_empty() {
        detail.tool_name.clone()
    } else {
        detail.denied_action.clone()
    };
    let tool_text = if denied_tool.is_empty() {
        "a tool".to_string()
    } else {
        format!("the tool {denied_tool}")
    };
    let perm_text = if detail.permission.is_empty() {
        "(headless print mode cannot grant its permission)".to_string()
    } else {
        format!(
            "(headless print mode has no \"{}\" permission)",
            detail.permission
        )
    };
    let retry_prompt = denial_retry_prompt(&DenialPrompt {
        raw: ctx.r.raw,
        purpose: &ctx.o.purpose,
        has_open: ctx.open_findings_count > 0,
        prompt_only: ctx.transport.transport == "prompt-only",
        tool_text: &tool_text,
        perm_text: &perm_text,
        consult_id: &ctx.consult_id,
    });

    let thread_id = thread.clone();
    let timeout = ctx
        .r
        .timeout_sec
        .min(crate::consult::detached::DENIAL_RETRY_SEC);
    let (outcome, det, wall, events_rel, stopped) = run_engine_secondary(
        ctx,
        TurnKind::DenialRetry,
        &thread_id,
        &retry_prompt,
        "denial-retry.events.jsonl",
        timeout as f64,
        false,
        sec,
    );
    sec.engine_turns += 1;
    sec.claude_turns.extend(det.claude.clone());

    let mut succeeded = false;
    // Default to the failure thread (the turn's observed thread); a usable retry overrides it.
    let mut retry_thread = det.thread.clone();
    let mut retry_usage: Option<Usage> = None;
    match outcome {
        AttemptOutcome::Completed(reply) => {
            succeeded = true;
            *bridge_outcome = "usable reply".to_string();
            *usable = true;
            *forced_class = String::new();
            *raw_text = reply.raw_text.clone();
            retry_usage = reply.usage.clone();
            retry_thread = match &reply.conversation {
                c3_core::engine::ConversationTrust::Verified(c)
                | c3_core::engine::ConversationTrust::Candidate(c) => c.0.clone(),
                _ => String::new(),
            };
            if !retry_thread.is_empty() {
                *thread = retry_thread.clone();
            }
            *thread_source = "events".to_string();
            sec.engine_warnings.push(format!(
                "denial notice (the first turn produced nothing; the denial-retry turn answered): {}",
                c3_core::one_line(&detail.denial_line)
            ));
            for w in &det.warnings {
                sec.engine_warnings.push(w.clone());
            }
        }
        other => {
            *kicked |= matches!(
                &other,
                AttemptOutcome::Stopped {
                    kind: c3_core::engine::StopKind::Kick,
                    ..
                }
            );
            let stripped = stopped
                .as_deref()
                .unwrap_or_else(|| det.turn_outcome.trim_start_matches("failed: "));
            *bridge_outcome = format!(
                "{} (denial retry failed: {})",
                bridge_outcome,
                c3_core::one_line(stripped)
            );
        }
    }

    sec.denial_retry = Some(c3_core::ledger::DenialRetry {
        attempted: true,
        reason,
        succeeded,
        thread: retry_thread,
        wall_seconds: wall,
        usage: retry_usage,
        events: if events_rel.is_empty() {
            None
        } else {
            Some(events_rel)
        },
        ..Default::default()
    });
    sec.denial_console = format!(
        "denial retry: {} in {} s",
        if succeeded { "succeeded" } else { "failed" },
        fmt_wall(wall)
    );
}

/// (C3) The read-insist re-ask (grok/kimi): a primary turn that the zero-tool-call guard failed is
/// resumed up to `CODEX_CONSULT_READ_INSIST` times (default 2; `0` disables = the guard fails at
/// once, today's behaviour) with a firm re-ask to read. Each insist turn's OWN tool calls decide:
/// `> 0` makes its reply the primary reply (the usual prose gate / format repair then apply to IT -
/// `usable` is set and `raw_text` replaced); still `0` moves to the next attempt, and after the
/// last the guard failure stands with " after N re-asks". The re-ask text is chosen by purpose: the
/// four review purposes get [`read_insist_prompt`] (read the code), every other grok purpose gets
/// [`read_insist_other_prompt`] (open the brief). Inputs are the run context and the `&mut` run
/// state the re-ask updates.
pub(super) struct ReadInsist<'a> {
    pub(super) ctx: &'a Context,
    pub(super) sec: &'a mut Secondary,
    pub(super) bridge_outcome: &'a mut String,
    pub(super) raw_text: &'a mut String,
    pub(super) usage: &'a mut Option<Usage>,
    pub(super) thread: &'a mut String,
    pub(super) thread_source: &'a mut String,
    pub(super) usable: &'a mut bool,
    pub(super) engine_pf: &'a mut Option<c3_core::ledger::ProviderFailure>,
    pub(super) forced_class: &'a mut String,
    // (Item 4) the run's wall: the re-ask turns' time is added so a grok guard-failure run (whose
    // ProviderFailure primary carried no wall) reports the total, not 0.
    pub(super) wall_seconds: &'a mut f64,
    // (0.4.0) whether the operator kicked a re-ask
    pub(super) kicked: &'a mut bool,
}

pub(super) fn run_read_insist(args: ReadInsist) {
    let ReadInsist {
        ctx,
        sec,
        bridge_outcome,
        raw_text,
        usage,
        thread,
        thread_source,
        usable,
        engine_pf,
        forced_class,
        wall_seconds,
        kicked,
    } = args;
    // Max attempts from the environment (default 2; 0 disables = the guard fails at once as today).
    let max = std::env::var("CODEX_CONSULT_READ_INSIST")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(2);
    if max == 0 || thread.is_empty() {
        return;
    }
    // (C3, grok) A grok re-ask starts a FRESH conversation (no resume): live evidence 2026-11-15
    // showed 4 of 4 same-thread re-asks again made 0 tool calls, so a stubborn thread is abandoned,
    // not resumed. Every other engine (kimi) keeps the same-thread re-ask.
    let fresh = ctx.engine == "grok";
    // The re-ask text depends on the purpose: a review purpose is told to read the code, every other
    // (grok) purpose is told to open the brief it cannot have read. A fresh (grok) re-ask instead
    // carries the WHOLE original prompt with one insisting line in front (the short same-thread
    // follow-up only makes sense inside the old thread).
    let review_purpose =
        crate::engines::grok::GROK_TOOL_REQUIRED_PURPOSES.contains(&ctx.o.purpose.as_str());
    // The guard's own failure text; " after N re-asks" is appended if every re-ask also read nothing.
    let guard_outcome = bridge_outcome.clone();
    let timeout = ctx.r.timeout_sec.min(600);
    let mut insist_thread = thread.clone();
    let mut final_tool_calls: usize = 0;
    let mut attempt = 0usize;
    let mut rescued = false;
    let mut insist_wall = 0.0_f64;
    // (Item 4) a re-ask that RAN the review (made tool calls) and then died for a reason other than
    // "0 tool calls" (a crash with no final answer, a non-zero exit, a timeout) ends the run: its
    // failure - classified like a primary turn - is the outcome, with its tool-call count; its stream
    // and salvage become the run's pointers, so attempt 1's zero-tool placeholder does not stand.
    let mut dead: Option<ReaskDeath> = None;
    // (F03-9) A re-ask that could not START (LaunchFailed) never ran the review, so it is NOT the
    // dead reviewing attempt: it stops the re-asking, keeps the zero-tool guard outcome, reply and
    // pointers unchanged, and only notes why the re-ask could not start.
    let mut launch_fail: Option<String> = None;
    while attempt < max {
        attempt += 1;
        let prompt = if fresh {
            format!("{}\r\n\r\n{}", read_insist_fresh_line(), ctx.prompt_text)
        } else if review_purpose {
            read_insist_prompt(&ctx.consult_id, attempt)
        } else {
            read_insist_other_prompt(&ctx.consult_id)
        };
        let suffix = format!("read-insist-{attempt}.events.jsonl");
        let (outcome, det, wall, events_rel, _) = run_engine_secondary(
            ctx,
            TurnKind::ReadInsist,
            &insist_thread,
            &prompt,
            &suffix,
            timeout as f64,
            fresh,
            sec,
        );
        insist_wall += wall;
        sec.engine_turns += 1;
        sec.claude_turns.extend(det.claude.clone());
        if !events_rel.is_empty() {
            sec.read_insist_events.push(events_rel);
        }
        final_tool_calls = det.tool_calls;
        match outcome {
            AttemptOutcome::Completed(reply) => {
                let rt = match &reply.conversation {
                    c3_core::engine::ConversationTrust::Verified(c)
                    | c3_core::engine::ConversationTrust::Candidate(c) => c.0.clone(),
                    _ => String::new(),
                };
                if !rt.is_empty() {
                    insist_thread = rt.clone();
                }
                if det.tool_calls > 0 {
                    // Rescued: this re-ask read the code - treat its reply as the primary reply.
                    *usable = true;
                    *raw_text = reply.raw_text.clone();
                    *usage = reply.usage.clone();
                    if !rt.is_empty() {
                        *thread = rt;
                        *thread_source = "events".to_string();
                    }
                    *bridge_outcome = "usable reply".to_string();
                    *engine_pf = None;
                    *forced_class = String::new();
                    rescued = true;
                    break;
                }
                // Still zero tool calls: move to the next attempt.
            }
            AttemptOutcome::LaunchFailed { message, .. } => {
                // (F03-9) The re-ask could not start, so it did not review anything and is not the
                // dead attempt. Stop re-asking, keep the guard outcome/reply/pointers, note why.
                launch_fail = Some(c3_core::one_line(message.trim()));
                break;
            }
            other => {
                // (Item 4) THIS re-ask ended the run (it did not come back with a usable reply): a
                // crash with no final answer, a non-zero exit or a timeout. Record it as the attempt
                // that ended the run, classified the way a primary turn is, with its tool-call count.
                let reason = det.turn_outcome.trim_start_matches("failed: ").trim();
                let reason = if reason.is_empty() {
                    format!("the {} re-ask ended without a final answer", ctx.engine)
                } else {
                    c3_core::one_line(reason)
                };
                if matches!(
                    &other,
                    AttemptOutcome::Stopped {
                        kind: c3_core::engine::StopKind::Kick,
                        ..
                    }
                ) {
                    *kicked = true;
                }
                let (pf, class) = match &other {
                    AttemptOutcome::ProviderFailure { failure, .. } => {
                        (Some(finalize_pf(failure.clone())), failure.class.clone())
                    }
                    // (C3, qwen, F03-1) a re-ask the stream guard stopped is a capability failure
                    AttemptOutcome::Stopped {
                        kind: c3_core::engine::StopKind::Guard { reason },
                        ..
                    } => (
                        Some(finalize_pf(c3_core::ledger::ProviderFailure {
                            class: "capability".into(),
                            message: format!("stopped by C3's init guard: {reason}"),
                            ..Default::default()
                        })),
                        "capability".to_string(),
                    ),
                    AttemptOutcome::TimedOut { .. } | AttemptOutcome::Stopped { .. } => {
                        (None, "transport".to_string())
                    }
                    _ => (None, String::new()),
                };
                // keep this attempt's partial (its interim review text) so the run's reply is the
                // dead review, not attempt 1's placeholder; the full stream (thoughts and all) stays
                // on disk and is named by the handoff's further-turns list and the summary pointer.
                let salvage = if det.withheld {
                    String::new()
                } else if ctx.engine == "grok" {
                    let text = run_fs::read_to_string(ctx.hpath(&suffix)).unwrap_or_default();
                    crate::engines::grok::grok_salvage(&text).unwrap_or_default()
                } else if ctx.engine == "vibe" {
                    let text = run_fs::read_to_string(ctx.hpath(&suffix)).unwrap_or_default();
                    crate::engines::vibe::vibe_salvage(&text).unwrap_or_default()
                } else if ctx.engine == "mcode" {
                    let text = run_fs::read_to_string(ctx.hpath(&suffix)).unwrap_or_default();
                    crate::engines::mcode::mcode_salvage(&text).unwrap_or_default()
                } else if ctx.engine == "zcode" {
                    let text = run_fs::read_to_string(ctx.hpath(&suffix)).unwrap_or_default();
                    crate::engines::zcode::zcode_salvage(&text).unwrap_or_default()
                } else if ctx.engine == "mimo" {
                    let text = run_fs::read_to_string(ctx.hpath(&suffix)).unwrap_or_default();
                    crate::engines::mimo::mimo_salvage(&text).unwrap_or_default()
                } else if ctx.engine == "qwen" {
                    // the engine's own partial first: a stream withheld from the record has none
                    let partial = match &other {
                        AttemptOutcome::TimedOut { partial, .. }
                        | AttemptOutcome::Stopped { partial, .. } => partial.clone(),
                        _ => None,
                    };
                    partial.unwrap_or_else(|| {
                        let text = run_fs::read_to_string(ctx.hpath(&suffix)).unwrap_or_default();
                        crate::engines::qwen::qwen_salvage(&text, &ctx.engine_model)
                            .unwrap_or_default()
                    })
                } else {
                    String::new()
                };
                dead = Some(ReaskDeath {
                    reason,
                    pf,
                    class,
                    tool_calls: det.tool_calls,
                    salvage,
                    events_abs: ctx.hpath(&suffix).to_string_lossy().to_string(),
                });
                break;
            }
        }
    }
    *wall_seconds += insist_wall;
    if let Some(d) = dead {
        *bridge_outcome = format!(
            "failed: {} (read-insist attempt {attempt} after a zero-tool primary; {} tool calls)",
            d.reason, d.tool_calls
        );
        if *kicked {
            *bridge_outcome = "failed: stopped by the operator (-Kick)".to_string();
        }
        if let Some(pf) = d.pf {
            *engine_pf = Some(pf);
        }
        if !d.class.is_empty() && !*kicked {
            *forced_class = d.class;
        }
        // (F02-5/F04-5) The salvage is this dead attempt's text AFTER its last tool call only; when
        // that tail is empty the reply is CLEARED (it renders as "no reply captured" downstream), so
        // the primary turn's zero-tool placeholder is never the reply of a run that died later.
        *raw_text = d.salvage;
        // the summary's "events file:" line and the salvage follow this last attempt's stream.
        sec.read_insist_dead_events = Some(d.events_abs);
        // a crashed fresh grok thread is not resumed.
        if fresh {
            thread.clear();
            *thread_source = "unknown".to_string();
        }
    } else if let Some(why) = launch_fail {
        // (F03-9) The last re-ask could not start: keep the zero-tool guard outcome and append the
        // launch reason; the reply, thread and events pointers are left exactly as the guard set them.
        *bridge_outcome =
            format!("{guard_outcome} after {attempt} re-asks (last re-ask could not start: {why})");
        if fresh {
            thread.clear();
            *thread_source = "unknown".to_string();
        }
    } else if !rescued {
        *bridge_outcome = format!("{guard_outcome} after {attempt} re-asks");
        if fresh {
            // Every fresh re-ask ran in its own throwaway Grok conversation, and so did the abandoned
            // primary turn: none may be resumed later, so the consultation records no thread.
            thread.clear();
            *thread_source = "unknown".to_string();
        }
    }
    sec.read_insist = Some(c3_core::ledger::ReadInsist {
        attempts: attempt as i64,
        final_tool_calls: final_tool_calls as i64,
        new_conversation: fresh,
        ..Default::default()
    });
}

/// (Item 4) A read-insist re-ask that RAN the review then died for a reason other than zero tool
/// calls - the attempt that ended the run.
struct ReaskDeath {
    /// The attempt's own failure reason (one-lined), classified like a primary turn's.
    reason: String,
    pf: Option<c3_core::ledger::ProviderFailure>,
    class: String,
    tool_calls: usize,
    /// The attempt's salvaged interim text (grok), kept so attempt 1's placeholder does not stand.
    salvage: String,
    /// The attempt's events file (absolute), for the summary's "events file:" pointer.
    events_abs: String,
}

/// Inputs to [`build_partial_reply`]: the run context, the main turn's events text and the `&mut`
/// secondary state, the timeout/stall/kick/usable flags, the main wall and outcome/thread, and any
/// budget-stop text. Borrows and the `&mut` slot are moved in.
pub(super) struct PartialReply<'a> {
    pub(super) ctx: &'a Context,
    pub(super) main_events_text: &'a str,
    pub(super) sec: &'a mut Secondary,
    pub(super) main_timed_out: bool,
    pub(super) main_wall: f64,
    // (wave 26b) extra context: a stall kill, an operator kick, whether the run is usable, the
    // failure outcome text (for D15's "the run ended: <why>") and the run's own thread.
    pub(super) stall: bool,
    pub(super) run_kicked: bool,
    pub(super) usable: bool,
    pub(super) bridge_outcome: &'a str,
    pub(super) main_thread: &'a str,
    // (wave 8 = plugin wave 30, T15) the main turn was stopped at the quota budget: its stop text
    pub(super) budget_stop: Option<&'a str>,
    // (C3 0.2.4) the turn was stopped by the sub-agent guard: its stop text
    pub(super) subagent_stop: Option<&'a str>,
}

pub(super) fn build_partial_reply(args: PartialReply) {
    let PartialReply {
        ctx,
        main_events_text,
        sec,
        main_timed_out,
        main_wall,
        stall,
        run_kicked,
        usable,
        bridge_outcome,
        main_thread,
        budget_stop,
        subagent_stop,
    } = args;
    let killed_partial = (main_timed_out && !sec.continued)
        || sec.continue_killed
        || sec.repair_killed
        || run_kicked
        || budget_stop.is_some()
        || subagent_stop.is_some();
    // (wave 26b, D15) ANY failed run keeps what its reviewer produced: when the run is not usable
    // and its main event stream holds at least one agent message, reasoning text or tool call, the
    // salvage is written even though no turn was killed (codex only; engines keep their own path).
    let mut partial_on_failure = false;
    if !killed_partial && !usable && ctx.is_codex() {
        let s = crate::consult::secondary::read_codex_salvage(main_events_text);
        if !s.items.is_empty() || !s.tools.is_empty() {
            partial_on_failure = true;
        }
    }
    if !killed_partial && !partial_on_failure {
        return;
    }
    sec.partial_needed = true;
    sec.partial_rel = ctx.hf("partial.md");
    // The one-lined failure reason for the "it ended at ... / the run ended: ..." wording (D15).
    let ended_why = {
        let raw = bridge_outcome
            .strip_prefix("failed: ")
            .unwrap_or(bridge_outcome);
        let one = c3_core::one_line(raw);
        if one.chars().count() > 200 {
            let cut: String = one.chars().take(200).collect();
            format!("{cut}...")
        } else {
            one
        }
    };

    let mut turns: Vec<crate::consult::secondary::PartialTurn> = Vec::new();
    let mut killed_at: Vec<String> = Vec::new();
    turns.push(crate::consult::secondary::PartialTurn {
        label: "Turn 1 - the main turn".to_string(),
        note: if let Some(ss) = subagent_stop {
            format!("stopped at {} s: {ss}", fmt_wall(main_wall))
        } else if let Some(bs) = budget_stop {
            format!("stopped at {} s: {bs}", fmt_wall(main_wall))
        } else if run_kicked {
            format!(
                "stopped by the operator (-Kick) at {} s",
                fmt_wall(main_wall)
            )
        } else if stall {
            format!(
                "stopped at {} s: {} s without an event",
                fmt_wall(main_wall),
                ctx.stall_sec
            )
        } else if main_timed_out {
            format!(
                "killed at {} s of {} s",
                fmt_wall(main_wall),
                ctx.r.timeout_sec
            )
        } else if partial_on_failure {
            format!("it ended at {} s: {}", fmt_wall(main_wall), ended_why)
        } else {
            "it ended by itself".to_string()
        },
        salvage: turn_salvage(&ctx.engine, &ctx.engine_model, main_events_text),
    });
    if subagent_stop.is_some() {
        killed_at.push(format!(
            "{} s (a sub-agent was spawned) (the main turn)",
            fmt_wall(main_wall)
        ));
    } else if budget_stop.is_some() {
        killed_at.push(format!(
            "{} s at the quota budget (the main turn)",
            fmt_wall(main_wall)
        ));
    } else if run_kicked {
        killed_at.push(format!("{} s (the main turn)", fmt_wall(main_wall)));
    } else if main_timed_out && !stall {
        killed_at.push(format!(
            "{} s of {} s (the main turn)",
            fmt_wall(main_wall),
            ctx.r.timeout_sec
        ));
    }
    if sec.continue_ran {
        let cont_events = ctx.hpath("continue.events.jsonl");
        let cont_text = if sec.continue_withheld {
            String::new()
        } else {
            run_fs::read_to_string(&cont_events).unwrap_or_default()
        };
        let note = if sec.continue_killed {
            format!(
                "killed at {} s of {} s",
                fmt_wall(sec.continue_wall),
                ctx.r.continue_sec
            )
        } else if sec.continued {
            format!("it answered in {} s", fmt_wall(sec.continue_wall))
        } else {
            let why = sec
                .timeout_continue
                .as_ref()
                .map(|t| t.outcome.trim_start_matches("failed: ").to_string())
                .unwrap_or_default();
            format!("failed: {why}")
        };
        turns.push(crate::consult::secondary::PartialTurn {
            label: format!("Turn {} - the timeout continuation", turns.len() + 1),
            note,
            salvage: turn_salvage(&ctx.engine, &ctx.engine_model, &cont_text),
        });
        if sec.continue_killed {
            killed_at.push(format!(
                "{} s of {} s (the timeout continuation)",
                fmt_wall(sec.continue_wall),
                ctx.r.continue_sec
            ));
        }
    }

    let mut body = crate::consult::secondary::format_partial_body(&turns);
    // A continuation reply the checks REJECTED is not thrown away.
    if sec.continue_rejected && !sec.continue_rejected_text.trim().is_empty() {
        body = format!(
            "{}\n\n## continuation reply (rejected: {})\n\n{}\n",
            body.trim_end(),
            sec.continue_rejected_why,
            sec.continue_rejected_text.trim().replace("\r\n", "\n")
        );
        if let Some(tc) = &mut sec.timeout_continue {
            tc.outcome = format!(
                "{}; its text is kept in {} under \"continuation reply (rejected)\"",
                tc.outcome, sec.partial_rel
            );
        }
    }
    sec.partial_body = body;

    // The resume thread: the killed turn's continuation thread, else (D15, a mid-run failure that
    // never ran a continuation) the run's own thread.
    // (wave 8) a kicked or budget-stopped codex turn names its own thread too (the plugin's
    // `$threadId` first).
    let resume_thread = if !sec.continue_thread.is_empty() {
        sec.continue_thread.clone()
    } else if (partial_on_failure || run_kicked || budget_stop.is_some()) && !main_thread.is_empty()
    {
        main_thread.to_string()
    } else {
        String::new()
    };
    let killed_text = if killed_at.len() == 1 {
        // strip the trailing " (...)"
        let s = &killed_at[0];
        s.rsplit_once(" (")
            .map(|(a, _)| a.to_string())
            .unwrap_or_else(|| s.clone())
    } else {
        killed_at.join(", ")
    };
    // (wave 26b, D15) a turn was killed -> "killed at ..."; no turn was killed (a mid-run
    // failure or a stall with no continuation) -> "the run ended: <why>".
    let ended_text = if killed_at.is_empty() {
        format!("the run ended: {ended_why}")
    } else {
        format!("killed at {killed_text}")
    };
    if !resume_thread.is_empty() {
        // (wave 8 = plugin wave 30, T15) a codex thread whose rollout is over
        // CODEX_CONSULT_FORK_MAX_KB would be refused by the replay guard: the hint continues in a
        // NEW thread with the brief and the partial
        let resume_guard = ctx.is_codex().then(|| {
            c3_core::quota::fork_replay_guard(
                &resume_thread,
                &providers::get_codex_home(),
                std::env::var("CODEX_CONSULT_FORK_MAX_KB").ok().as_deref(),
            )
        });
        // (0.4.0) a thread stopped at the budget may be resumed whatever its size
        let resume_guard =
            resume_guard.filter(|_| budget_stop.is_none() || c3_core::spelling::plugin());
        let resume_new = resume_guard.as_ref().map(|g| g.over_limit).unwrap_or(false);
        let args = summary::build_resume_command(&summary::ResumeInputs {
            task: ctx.o.task.clone(),
            collab_dir: ctx.o.collab_dir.clone(),
            thread: resume_thread.clone(),
            no_roster: true,
            provider: ctx.identity.provider.clone(),
            model: ctx.identity.model.clone(),
            purpose: ctx.o.purpose.clone(),
            raw: ctx.r.raw,
            reply_name: ctx.o.reply_name.clone(),
            reply_name_given: !ctx.o.reply_name.is_empty(),
            timeout_source: ctx.r.timeout_source.clone(),
            timeout_sec: ctx.r.timeout_sec,
            continue_sec: ctx.r.continue_sec,
            effort: ctx.o.effort.clone(),
            native_effort: ctx.o.native_effort.clone(),
            max_words: ctx.o.max_words,
            transport_override: ctx.r.transport_override.clone(),
            codex_config: ctx.o.codex_config.clone(),
            artifacts: ctx.o.artifacts.clone(),
            range: ctx.o.range.clone(),
            sandbox: sandbox_label(&ctx.o),
            format_retry: ctx.o.format_retry,
            off_peak_only: ctx.o.off_peak_only,
            skip_preflight: ctx.o.skip_preflight,
            codex_exe: ctx.o.codex_exe.clone(),
            budget: ctx.o.budget.filter(|_| ctx.o.budget_source.is_empty()),
            new_thread_partial: resume_new.then(|| sec.partial_rel.clone()),
            brief: ctx.brief_ref.clone(),
        });
        sec.partial_footer = match resume_guard.filter(|g| g.over_limit) {
            Some(g) => format!(
                "{ended_text}; thread {resume_thread} replays {} KB on every tool call (over CODEX_CONSULT_FORK_MAX_KB {}) - continue in a new thread with `{args}`",
                g.kb, g.max_kb
            ),
            None => format!("{ended_text}; thread {resume_thread} - continue with `{args}`"),
        };
        sec.resume_command = args;
    } else {
        let which = if killed_at.is_empty() {
            "failed"
        } else {
            "killed"
        };
        sec.partial_footer = format!(
            "{ended_text}; the thread of the {which} turn is not known - no resume is possible (start again with -Mode new)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::TempPromptFile;

    // (0.2.16, W2a-9) a turn's temp prompt file holds the whole prompt; it is removed when the
    // turn ends - a normal return, an early return and a panic alike.
    #[test]
    fn the_temp_prompt_file_is_removed_on_every_exit_path() {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let path = {
            let g = TempPromptFile::write_fresh(true, &id, "the brief");
            let p = g.path().expect("a prompt file");
            assert!(p
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("codex-consult-prompt-"));
            assert_eq!(std::fs::read_to_string(&p).unwrap(), "the brief");
            p
        };
        assert!(!path.exists(), "{} survived the turn", path.display());

        // an early return (`?`) drops the guard too
        fn turn(id: &str) -> Result<std::path::PathBuf, String> {
            let g = TempPromptFile::write_fresh(true, id, "x");
            let p = g.path().unwrap();
            if p.exists() {
                return Err(p.to_string_lossy().into_owned());
            }
            Ok(p)
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let early = turn(&id).unwrap_err();
        assert!(!std::path::Path::new(&early).exists());

        // a panic unwinds through the guard
        let id = uuid::Uuid::new_v4().simple().to_string();
        let p = std::env::temp_dir().join(format!("codex-consult-prompt-{id}.txt"));
        let p2 = p.clone();
        let r = std::panic::catch_unwind(move || {
            std::fs::write(&p2, "x").unwrap();
            let _g = TempPromptFile::guard(Some(p2));
            panic!("the turn failed");
        });
        assert!(r.is_err());
        assert!(!p.exists());

        // no prompt file wanted: nothing written, nothing guarded
        assert!(TempPromptFile::write_fresh(false, "unused", "x")
            .path()
            .is_none());
    }
}
