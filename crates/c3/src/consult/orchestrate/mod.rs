//! The consultation orchestrator for the codex engine (milestone 2c).
//!
//! It ties the self-contained pieces (`args`, `prompt`, `ingest`, `render`, `revision`,
//! `summary`) to the identity/launcher layer reused from [`crate::providers`] and the
//! [`crate::engines::codex`] adapter. It resolves the reviewer identity, the effort plan and
//! the schema transport, assembles the prompt, and then either prints the `--dry-run` block
//! (writing nothing) or runs one codex turn, ingests the reply, renders the handoff and
//! commits the ledger entry and findings through [`c3_core::store`].
//!
//! ## Scope (M2c, codex only)
//!
//! Implemented: the full argument surface and refusals, identity/effort/transport resolution,
//! the dry-run block, the open-findings prompt snapshot, a live codex run (structured, prose
//! and failure ingestion), the handoff render and the store commit, and the summary block.
//!
//! Deferred (documented in `docs/port/m2-status.md`): the format-repair turn, the timeout
//! continuation and `.partial.md` salvage, the pending/lock recovery of an interrupted run,
//! the peak-window evaluation, the endpoint-health 24h block, the prior-finding lifecycle
//! ingestion (retained blockers / verdict-vs-blocker), and the agy/muse engines (M2d).

use c3_core::run_fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use c3_core::effort::{caps, Models};
use c3_core::engine::{
    AttemptOutcome, ConsultationId, Engine, EngineKind, Mode, Request, StructuredReply, TurnKind,
    TurnRequest,
};
use c3_core::handoff::{Author, HandoffHeader, OptionalRecords, TokenReport};
use c3_core::ledger::{FindingCounts, LedgerEntry, RangeRecord, Reviewer, Usage};
use c3_core::lineage::ReviewerIdentity;
use c3_core::store::{
    CommitRequest, EvidenceStore, FilesStore, FindingsDelta, LockRecord, PendingRecord, PendingRef,
    PendingState, RecoveryDisposition,
};
use c3_core::task_slug::TaskSlug;
use c3_core::verdict::{verdict_pre_credential, verdict_with_credential};

use crate::engines::codex::{CodexEngine, TurnFiles};
use crate::providers;
use crate::telemetry;
use crate::telemetry::votes::Run as Votes;

use super::args::{self, Options, Resolved};
use super::effort::{sent_level, vocabulary_map};
use super::ingest;
use super::prompt::{self, OpenFinding};
use super::release::{self, By, Release};
use super::revision::{self, RevisionInfo};
use super::section;
use super::summary;

mod engine;
mod kill;
mod ledger;
mod member;
mod render;
mod secondary;
mod tree;

use engine::{
    agy_detail, claude_detail, claude_engine, claude_engine_run_extra, engine_kind_of, engine_turn,
    entry_engine, fix_claude_lineage, grok_detail, kimi_detail, make_live_request_engine,
    mcode_detail, mimo_detail, muse_detail, muse_msp_version, qwen_detail,
    resolve_engine_exe_binding, vibe_detail, zcode_detail, ClaudeRunDetail, ClaudeTurnFields,
    EngineDetail,
};
use kill::{
    format_kill_text, kept_kill, kept_record, kept_what, kill_check_warning, kill_record_warning,
    main_kill_check, main_kill_outcome, mark_record_failure, merged_kept, secondary_kill, KeptKill,
    KillSite,
};
pub(crate) use ledger::build_reviewer;
pub(crate) use ledger::reply_kept_kind;
use ledger::{build_entry, build_finding, BuildEntry};
pub(crate) use member::build_member_panel;
use member::{member_accept, member_skips, run_member, turn_on_running, CONTINUATION_KICK_WARNING};
use render::{render_handoff, RenderHandoff};
pub(crate) use secondary::format_repair_prompt;
use secondary::{
    build_partial_reply, run_engine_denial_retry, run_format_repair, run_read_insist,
    run_timeout_continuation, DenialRetry, FormatRepair, PartialReply, ReadInsist,
    TimeoutContinuation,
};
use tree::engine_tree_check;

const TOOL: &str = "codex-consult";

/// `-Range` size-warning thresholds (`$rangeWarnLines` / `$rangeWarnTimeout`).
const RANGE_WARN_LINES: i64 = 1500;
const RANGE_WARN_TIMEOUT: i64 = 2400;

/// Print a refusal (`Stop-WithError`) and return the usage exit code (1). A refusal after a
/// detached background's lock is remembered as that run's final status (D3).
fn refuse(msg: &str) -> i32 {
    let line = format!("{TOOL}: {}", super::flags::flags(msg));
    eprintln!("{line}");
    super::detach::note_line(&line);
    1
}

/// (wave 27) Resolve the ledger `coordinator` record from the environment (`Get-CoordinatorHost` +
/// `CODEX_CONSULT_COORDINATOR`) - `Resolve-CoordinatorIdentity` with the reviewer roster and the
/// Codex config's defaults (F09-6: the one resolver a rating's actor shares). An unparseable value
/// refuses (`Err`, exit 1) before anything is planned. `roster` is `None` when there is no
/// reviewer roster file (for `#<n>`). Without a value, under Antigravity or Claude Code (and not
/// `C3_HOST_MODEL=off`), the host's own session file names the model (`source: host-model`).
pub(crate) fn resolve_coordinator(
    roster: Option<&[c3_core::roster::RosterEntry]>,
) -> Result<c3_core::ledger::Coordinator, (String, i32)> {
    let value = std::env::var("CODEX_CONSULT_COORDINATOR").unwrap_or_default();
    let defaults = c3_core::host::codex_config_defaults(&providers::read_codex_config(
        &providers::get_codex_config_path(),
    ));
    let host = c3_core::host::coordinator_host();
    let read_host_model = value.trim().is_empty()
        && !c3_core::spelling::plugin()
        && c3_core::host::host_model_reading_on(&|k| std::env::var(k).ok());
    // (coordinator model) under Claude Code the model of the latest main-thread turn of the
    // session's own journal: the claude-engine roster entry that is this model (exactly one) gives
    // the provider label, else `anthropic`; the model stays the id as found
    if read_host_model && host == "claude-code" {
        if let Some(found) = c3_core::host::claude_code_session_model() {
            let entry = roster.and_then(|entries| {
                let mut hits = entries.iter().filter(|e| {
                    !e.inactive
                        && e.engine.eq_ignore_ascii_case("claude")
                        && c3_core::host::same_model(&e.model, &found)
                });
                let first = hits.next()?;
                hits.next().is_none().then_some(first)
            });
            let provider = entry.map_or("anthropic", |e| e.provider.as_str());
            if let Ok(m) = c3_core::host::resolve_coordinator_match(
                &format!("{provider} :: {found} [claude]"),
                roster,
                &defaults,
            ) {
                let mut c = c3_core::host::build_coordinator(host, Some(&m));
                c.source = c3_core::host::HOST_MODEL_SOURCE.to_string();
                // the entry is this model, though the roster may spell it as an alias
                if entry.is_some() {
                    c.in_roster = Some(true);
                }
                return Ok(c);
            }
        }
    }
    if read_host_model && host == "antigravity" {
        if let Some(transcript_model) = c3_core::host::antigravity_agent_model() {
            let (provider, model) = match roster.and_then(|entries| {
                let mut hits = entries.iter().filter(|e| {
                    !e.inactive
                        && e.engine.eq_ignore_ascii_case("agy")
                        && e.model.eq_ignore_ascii_case(&transcript_model)
                });
                let first = hits.next()?;
                hits.next().is_none().then_some(first)
            }) {
                Some(entry) => (entry.provider.clone(), entry.model.clone()),
                None => {
                    let lab = crate::panel::plan::model_lab(&transcript_model);
                    let prov = if lab.is_empty() {
                        "antigravity".to_string()
                    } else {
                        lab
                    };
                    (prov, transcript_model)
                }
            };
            if let Ok(m) = c3_core::host::resolve_coordinator_match(
                &format!("{provider} :: {model} [agy]"),
                roster,
                &defaults,
            ) {
                let mut c = c3_core::host::build_coordinator(host, Some(&m));
                c.source = c3_core::host::HOST_MODEL_SOURCE.to_string();
                return Ok(c);
            }
        }
    }
    c3_core::host::resolve_coordinator_identity(&value, roster, &defaults, host)
        .map_err(|refusal| (refusal, 1))
}

/// (wave 28b, D15) The `-c` items a codex reviewer with a roster `context_tokens` n gets on every
/// turn - `model_context_window=<n>` and `model_auto_compact_token_limit=<floor(0.8 n)>`, each only
/// when no operator item (`-CodexConfig` / the entry's `codex_config`) already sets that key
/// (`^<key>\s*=`, any case, as the plugin's `-match`) - and the ledger `context_window` record
/// `{tokens, auto_compact_limit, items}`; `(vec![], None)` without a window or for another engine.
pub(crate) fn context_window_config(
    context_tokens: i64,
    is_codex: bool,
    extra_config: &[String],
) -> (Vec<String>, Option<serde_json::Value>) {
    if context_tokens <= 0 || !is_codex {
        return (Vec::new(), None);
    }
    let compact_at = (0.8 * context_tokens as f64).floor() as i64;
    let mut items: Vec<String> = Vec::new();
    for (key, value) in [
        ("model_context_window", context_tokens),
        ("model_auto_compact_token_limit", compact_at),
    ] {
        // F09-1: split at the first `=` and compare the trimmed key - never slice the item at a
        // byte offset taken from another string (a Unicode value made that a char-boundary panic).
        let set_by_operator = extra_config.iter().any(|ec| {
            ec.trim()
                .split_once('=')
                .is_some_and(|(k, _)| k.trim_end().eq_ignore_ascii_case(key))
        });
        if !set_by_operator {
            items.push(format!("{key}={value}"));
        }
    }
    let record = serde_json::json!({
        "tokens": context_tokens,
        "auto_compact_limit": compact_at,
        "items": items.clone(),
    });
    (items, Some(record))
}

/// The codex `-c` items of a turn: the operator's (`-CodexConfig` / the roster's `codex_config`)
/// followed by the context-window items (`$extraConfig` then `$contextConfig`, as the plugin's argv).
/// (wave 8 = plugin wave 30, T15; C3 0.2.4) Sub-agents off for reviews: every codex turn gets the
/// off switches ([`c3_core::quota::SUBAGENT_OFF`] - `features.multi_agent=false` for older CLIs AND
/// `agents.enabled=false` for codex-cli 0.169.0's multi-agent v2) unless the user's `-CodexConfig`
/// (or the roster entry's `codex_config`) turns sub-agents ON - then none of the off switches is
/// passed. A user item that turns them OFF by one key only (`features.multi_agent=false`, which
/// does nothing on 0.169.0) still gets the switch it did not name: "off" must mean off on every
/// CLI. A key the user named is never repeated, so the user's own item is the one codex reads.
pub(crate) fn agent_config_for(engine: EngineKind, extra_config: &[String]) -> Vec<String> {
    if engine != EngineKind::Codex || c3_core::quota::user_multi_agent(extra_config) == Some(true) {
        return Vec::new();
    }
    c3_core::quota::SUBAGENT_OFF
        .iter()
        .filter(|s| !user_names_key(extra_config, s))
        .map(|s| s.to_string())
        .collect()
}

/// Whether one of the user's `-c` items sets the key of the bridge's `item` (`key=value`): the key
/// exactly, then `=` (a longer key with the same prefix is another key).
fn user_names_key(extra_config: &[String], item: &str) -> bool {
    let key = item.split('=').next().unwrap_or("");
    extra_config.iter().any(|c| {
        c.trim()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    })
}

/// (C3 0.2.5) The reviewer isolation of a codex REVIEW turn
/// ([`c3_core::engine::REVIEW_ISOLATION`]: no plugins, no skill list), independent of the sub-agent
/// opt-in; a key the user's `-CodexConfig` (or the roster entry's `codex_config`) names is not
/// passed, so the user's own item is the one codex reads. Every other engine gets nothing. A `c3
/// work` worker turn builds its own argv and never gets these.
pub(crate) fn review_isolation_for(engine: EngineKind, extra_config: &[String]) -> Vec<String> {
    if engine != EngineKind::Codex {
        return Vec::new();
    }
    c3_core::engine::REVIEW_ISOLATION
        .iter()
        .filter(|s| !user_names_key(extra_config, s))
        .map(|s| s.to_string())
        .collect()
}

/// The bridge's own codex `-c` items of a review turn ([`c3_core::engine::Request::agent_config`]):
/// the sub-agent off switches ([`agent_config_for`]), then the reviewer isolation
/// ([`review_isolation_for`]).
pub(crate) fn bridge_config_for(engine: EngineKind, extra_config: &[String]) -> Vec<String> {
    let mut v = agent_config_for(engine, extra_config);
    v.extend(review_isolation_for(engine, extra_config));
    v
}

/// (wave 8; C3 0.2.4) The ledger's `subagents_allowed` of a codex run: the user's effective
/// `features.multi_agent` / `agents.enabled`, else `false` (the bridge passed the off switches).
pub(crate) fn subagents_allowed(extra_config: &[String]) -> bool {
    c3_core::quota::user_multi_agent(extra_config).unwrap_or(false)
}

fn with_context_config(extra_config: &[String], context_config: &[String]) -> Vec<String> {
    let mut v = extra_config.to_vec();
    v.extend(context_config.iter().cloned());
    v
}

/// (wave 28c, D11) The compactions an engine REPORTED in the event streams of a run's turns
/// (`Get-CompactionCount`): a line whose `type` is `context_compacted`, `compacted` or
/// `thread.compacted`, a `system` line with subtype `compact_boundary`, a `msg` of one of those
/// types, or an `item.completed` whose item (`type`, else `item_type`) is `context_compaction`,
/// `contextCompaction` or `compaction`. Missing files and lines that are no JSON object count
/// nothing.
pub(crate) fn compaction_count(paths: &[&Path]) -> u64 {
    const EVENT_TYPES: [&str; 3] = ["context_compacted", "compacted", "thread.compacted"];
    const ITEM_TYPES: [&str; 3] = ["context_compaction", "contextCompaction", "compaction"];
    let mut n = 0u64;
    for p in paths {
        let Ok(text) = run_fs::read_to_string(p) else {
            continue;
        };
        for line in text.lines() {
            if !line.to_ascii_lowercase().contains("ompact") {
                continue;
            }
            let Some(o) = crate::engines::stream::record(line) else {
                continue;
            };
            let ty = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if EVENT_TYPES.contains(&ty) {
                n += 1;
                continue;
            }
            if ty == "system"
                && o.get("subtype").and_then(|v| v.as_str()) == Some("compact_boundary")
            {
                n += 1;
                continue;
            }
            if let Some(msg_ty) = o
                .get("msg")
                .and_then(|m| m.get("type"))
                .and_then(|v| v.as_str())
            {
                if EVENT_TYPES.contains(&msg_ty) {
                    n += 1;
                    continue;
                }
            }
            if ty == "item.completed" {
                let item = o.get("item");
                let it = item
                    .and_then(|i| i.get("type"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        item.and_then(|i| i.get("item_type"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("");
                if ITEM_TYPES.contains(&it) {
                    n += 1;
                }
            }
        }
    }
    n
}

/// The two secondary-turn mechanisms' results (timeout continuation + format repair), gathered
/// so [`render_handoff`], [`build_entry`] and the summary render at their exact points.
#[derive(Default)]
struct Secondary {
    // --- (wave 8 = plugin wave 30, T15) the quota windows and tokens of a codex run ---
    /// The run's rollout reading (`Get-CodexRunQuota`), `None` for an engine.
    run_quota: Option<c3_core::quota::RunQuota>,
    /// The summary's `quota      : ...` line (`""` for an engine).
    quota_line: String,
    /// The ledger `budget` record of a codex run.
    budget_record: Option<serde_json::Value>,
    // --- timeout continuation ---
    timeout_continue: Option<c3_core::ledger::TimeoutContinue>,
    continued: bool,
    continue_thread: String,
    continue_wall: f64,
    continue_usage: Option<Usage>,
    /// The continuation turn's event stream (`handoffs/...continue.events.jsonl`), a further turn.
    continue_events_rel: Option<String>,
    continue_rejected: bool,
    continue_rejected_text: String,
    continue_rejected_why: String,
    /// A continuation turn was actually launched (not the "not attempted" skip).
    continue_ran: bool,
    /// The continuation turn was itself killed on its timeout.
    continue_killed: bool,
    /// (qwen) The engine withheld the continuation: its stream is not read again.
    continue_withheld: bool,
    /// (wave 27c, D2) the operator stopped the TIMEOUT CONTINUATION (-Kick): the timeout outcome
    /// and its salvage stay (never rewritten to an operator stop), and a warning is emitted.
    continue_kicked: bool,
    /// The format-repair turn was killed on its timeout.
    repair_killed: bool,
    /// (wave 26c, D1) the operator stopped the FORMAT REPAIR (-Kick): the first reply stands, not
    /// converted; no operator class. A warning is emitted, the run stays a usable reply.
    repair_kicked: bool,
    /// The `-ContinueSec` used, for the partial-footer `killed at ...` line.
    repair_timeout: i64,
    // --- (C3) read insist ---
    /// The read-insist record `{attempts, final_tool_calls}` when a reviewing-purpose primary turn
    /// answered with zero tool calls and was re-asked; `None` when no insist ran.
    read_insist: Option<c3_core::ledger::ReadInsist>,
    /// The read-insist turns' event streams (one per attempt), for the handoff's further-turns list.
    read_insist_events: Vec<String>,
    /// (C3, Item 4) When a read-insist re-ask RAN the review (made tool calls) and then died for a
    /// reason other than "0 tool calls" (a crash with no final answer, a non-zero exit, a timeout),
    /// this is that last attempt's events file (ABSOLUTE path): the summary's "events file:" line
    /// follows it, so the run's outcome and pointers describe the attempt that ended it, not attempt
    /// 1's zero-tool placeholder. `None` otherwise.
    read_insist_dead_events: Option<String>,
    // --- format repair ---
    format_retry: Option<c3_core::ledger::FormatRetry>,
    repaired_ok: bool,
    original_prose: String,
    original_rel: String,
    repair_wall: f64,
    repair_reason: String,
    drift_notes: Vec<String>,
    /// The `format repair: ...` console line (empty when no repair ran).
    repair_console: String,
    // --- salvaged partial reply ---
    partial_needed: bool,
    partial_rel: String,
    partial_footer: String,
    /// The salvaged partial body (`Format-PartialBody`), for the `.partial.md` file.
    partial_body: String,
    /// The `resume     :` summary command (the plugin's `$resumeCommand`).
    resume_command: String,
    // --- engine (agy/muse) ---
    /// The agy denial-retry record (`entry.denial_retry`); `None` when no retry ran.
    denial_retry: Option<c3_core::ledger::DenialRetry>,
    /// The `denial retry: succeeded|failed in N s` summary line (empty when none).
    denial_console: String,
    /// The engine turns started (1 + a denial retry + a continuation + a format repair).
    engine_turns: i64,
    /// The MSP schema version of a muse stream (`None` for agy/codex).
    msp_version: Option<i64>,
    /// The read-only tree-check problem (agy failure); empty when clean/warned.
    tree_problem: String,
    /// The tree-check outcome (`clean`/`warned`/`failed`) for the `tree_check{}` ledger record.
    tree_check_outcome: String,
    /// The changed files the tree check named (for `tree_check{}`).
    tree_check_files: Vec<String>,
    /// (0.2.5 R8) The writing tools an agy run's log names (`tree_check.writing_tools`).
    tree_check_writing: Vec<String>,
    /// The engine turn warnings (denial notices, engine stderr warnings) — the ledger `warnings`
    /// of an engine run and the `warning    : ...` summary lines.
    engine_warnings: Vec<String>,
    /// (C3, B1) the `Isolation:` handoff line (the throwaway worktree the reviewer ran in and the
    /// revision it checks out); `None` for a run in the live tree.
    isolation: Option<String>,
    /// The repair turn's kept event-stream (engine repair keeps a real file, unlike codex).
    repair_events_rel: Option<String>,
    /// (wave 28c, D11) the compactions a codex repair turn's TEMP event stream reported, counted
    /// before that file is removed.
    repair_compactions: u64,
    /// (wave 28c, D11) the ledger `compactions` (a number, `"unknown"`, or `None` = null).
    compactions: Option<serde_json::Value>,
    // --- the secondary turns' kills (wave 27c D16; 28e E1, E18, E23) ---
    /// Every secondary turn's kill check with its survivors (the ledger's `kill_confirmed`).
    kill_checks: Vec<(c3_core::engine::KillCheck, Vec<u32>)>,
    /// `Add-KillCheck`'s warnings of the secondary turns (`kill not confirmed (<turn>): ...`).
    kill_warnings: Vec<String>,
    /// What a secondary turn's kill left that keeps the recovery record (the last one wins).
    kept_kill: Option<KeptKill>,
    /// (wave 3c, F23-3) Where a secondary turn's kill writes the record it keeps, AT the kill
    /// (`None`: nothing is written - the unit tests).
    kill_site: Option<KillSite>,
    /// (0.4.0) The temporary output files of the further turns, removed at the end of the run.
    temp_files: Vec<PathBuf>,
    /// (0.4.0) The last-message file of the further turn the reply came from (`None`: the main turn's).
    reply_file: Option<PathBuf>,
    /// (wave 3c, F23-3) What the main turn's kill kept (its unknown tree's why stays in a secondary
    /// kill's record).
    main_kept: Option<KeptKill>,
    /// (wave 3e, F30-2) A secondary turn's kill whose record is on disk neither from before nor
    /// from after the kill: its warning. The run commits nothing unless the end of the run writes it.
    kill_record_lost: Option<String>,
    // --- (0.6.0, wave 29) the claude engine ---
    /// Every claude turn that ran, in the plugin's order (main, denial retry, continuation,
    /// repair): its events and its outcome - the ledger's `engine_run` evidence.
    claude_turns: Vec<ClaudeRunDetail>,
    /// (E12) `the killed turn failed its proof (class <c>: <problem>)` - no continuation.
    claude_proof_skip: String,
    /// (D6) the killed turn's own class (quota, auth) and failure texts - no continuation.
    killed_adapter_class: String,
    killed_adapter_texts: Vec<String>,
    /// (E15) the quota mark of a usable reply whose turn saw a rejecting rate-limit event.
    claude_quota_mark: Option<c3_core::ledger::ProviderFailure>,
}

/// The after-run drift (`Compare-TreeContent`, the brief/artifact re-hash).
#[derive(Clone, Default)]
struct Drift {
    tree_sha256_after: String,
    tree_changed: bool,
    /// The working-tree paths that changed (for the engine tree-check message).
    tree_changed_paths: Vec<String>,
    /// `"<old> -> <new>"` when HEAD moved with identical content, else `""`.
    revision_moved: String,
    brief_sha_after: String,
    brief_changed: bool,
    /// The `artifacts[]` ledger records after the run (`{path, sha256, sha256_after}`).
    artifacts: Vec<serde_json::Value>,
    /// The `path`s whose sha256 changed during the review (drives the WARNING + the flag).
    artifacts_changed_paths: Vec<String>,
    /// (0.2.5 R8, F51-4) The bound inputs (the brief, artifacts) that could not be re-read after
    /// the run: a warning naming them, never a change.
    bound_unreadable: Vec<String>,
}

/// The brief/artifact half of [`Drift`] ([`brief_artifact_drift`]).
#[derive(Debug, Default)]
struct BoundDrift {
    brief_sha_after: String,
    brief_changed: bool,
    artifacts: Vec<serde_json::Value>,
    artifacts_changed_paths: Vec<String>,
    /// (0.2.5 R8, F51-4) What could not be re-read (`the brief `b.md``, `the artifact `a.rs``).
    unreadable: Vec<String>,
}

impl BoundDrift {
    /// Put this half into `drift`.
    fn apply(self, drift: &mut Drift) {
        drift.brief_sha_after = self.brief_sha_after;
        drift.brief_changed = self.brief_changed;
        drift.artifacts = self.artifacts;
        drift.artifacts_changed_paths = self.artifacts_changed_paths;
        drift.bound_unreadable = self.unreadable;
    }
}

/// How many times the post-run re-hash retries a failed read, and how long it waits between tries.
const REREAD_RETRIES: u32 = 3;
const REREAD_PAUSE: std::time::Duration = std::time::Duration::from_millis(200);

/// What the post-run re-read of a bound input found.
enum Reread {
    Bytes(Vec<u8>),
    /// The file is not there (after every retry): a bound input that was deleted during the run
    /// is a CHANGED input, not an unreadable one.
    Missing,
    /// It is there and cannot be read (a lock, a scanner holding it).
    Unreadable,
}

/// (0.2.5 R8, F51-4) Read a bound input for the post-run re-hash: a failed read (a lock, a scanner
/// holding the file, a file replaced while it is read) is retried [`REREAD_RETRIES`] times,
/// [`REREAD_PAUSE`] apart. The answer of the last try decides between "not there" and "cannot be
/// read".
fn reread(p: &Path) -> Reread {
    let mut missing = false;
    for attempt in 0..=REREAD_RETRIES {
        if attempt > 0 {
            std::thread::sleep(REREAD_PAUSE);
        }
        match std::fs::read(p) {
            Ok(b) => return Reread::Bytes(b),
            Err(e) => missing = e.kind() == std::io::ErrorKind::NotFound,
        }
    }
    if missing {
        Reread::Missing
    } else {
        Reread::Unreadable
    }
}

/// (Muse, review-2026-10-30) Re-hash the brief and every bound artifact against the baselines
/// `ctx` recorded before the run, and return the brief/artifact half of [`Drift`]. Called for the
/// primary snapshot AND the authoritative post-last-turn re-take, so a write during a secondary
/// turn is caught the same way the first computation catches a primary-turn write.
fn brief_artifact_drift(ctx: &Context) -> BoundDrift {
    bound_drift(
        ctx.brief_path.as_deref(),
        &ctx.brief_ref,
        &ctx.brief_sha,
        ctx.brief_from_revision.is_some(),
        &ctx.artifacts,
    )
}

/// [`brief_artifact_drift`] over its inputs: the brief's path, reference and pre-run sha256 (and
/// whether it was taken from a committed revision - (0.2.5 D1) such a brief cannot change during
/// the run), and the bound artifacts. (0.2.5 R8, F51-4) A re-read whose hash differs from the
/// pre-run hash is a change, and so is an input that was there before the run and is gone after it
/// (or was missing and is there now: `sha256_after: "missing"` / a hash). An input that is there
/// and cannot be re-read ([`reread`]) is named in `unreadable` instead - a warning, never a change
/// (the ledger then records `sha256_after: "unreadable"` for an artifact and an empty brief
/// `sha256_after`).
fn bound_drift(
    brief_path: Option<&Path>,
    brief_ref: &str,
    brief_sha: &str,
    brief_fixed: bool,
    artifacts: &[ArtifactHash],
) -> BoundDrift {
    let mut d = BoundDrift::default();
    if brief_fixed {
        d.brief_sha_after = brief_sha.to_string();
    } else if let Some(p) = brief_path {
        match reread(p) {
            Reread::Bytes(b) => {
                d.brief_sha_after = c3_core::sha256_hex(&b);
                d.brief_changed = !brief_sha.is_empty() && brief_sha != d.brief_sha_after;
            }
            Reread::Missing if !brief_sha.is_empty() => {
                d.brief_sha_after = "missing".to_string();
                d.brief_changed = true;
            }
            Reread::Unreadable if !brief_sha.is_empty() => {
                d.unreadable.push(if brief_ref.is_empty() {
                    "the brief".to_string()
                } else {
                    format!("the brief `{brief_ref}`")
                })
            }
            Reread::Missing | Reread::Unreadable => {}
        }
    }
    for a in artifacts {
        let after = match reread(&a.full) {
            Reread::Bytes(b) => c3_core::sha256_hex(&b),
            Reread::Missing => "missing".to_string(),
            Reread::Unreadable => {
                d.unreadable.push(format!("the artifact `{}`", a.path));
                "unreadable".to_string()
            }
        };
        if after != "unreadable" && after != a.sha256 {
            d.artifacts_changed_paths.push(a.path.clone());
        }
        d.artifacts.push(serde_json::json!({
            "path": a.path,
            "sha256": a.sha256,
            "sha256_after": after,
        }));
    }
    d
}

/// (0.2.5 R8, F51-4) The warning of the bound inputs that could not be re-read after the run.
fn unreadable_warning(unreadable: &[String]) -> Option<String> {
    (!unreadable.is_empty()).then(|| {
        format!(
            "{} could not be re-read after the review (tried {} times), so it is not compared - the reply is not withheld for it",
            unreadable.join(", "),
            REREAD_RETRIES + 1
        )
    })
}

/// One resolved artifact bound to the review (`Resolve-ArtifactPaths` + `Get-ArtifactHashes`):
/// the path as given, the absolute path the after-run rehash reads, and the pre-run sha256.
#[derive(Debug, Clone)]
pub(crate) struct ArtifactHash {
    pub(crate) path: String,
    pub(crate) full: PathBuf,
    pub(crate) sha256: String,
}

/// The effort plan for a run (`Resolve-EffortPlan`).
pub(crate) struct EffortPlan {
    pub(crate) requested: String,
    /// `None` when nothing is sent (model-tier engines).
    pub(crate) sent: Option<String>,
    pub(crate) mapping: String,
    pub(crate) caps: String,
    pub(crate) basis: String,
    pub(crate) error: String,
}

/// Whether a model is covered by a host's declared model list: listed, or a NEWER member of a
/// listed family - the same prefix and suffix as a listed id ([`crate::maintain::version`]'s split:
/// `qwen3.8-max` -> `qwen` / `-max`) and a version not lower than it (`qwen4-max` on the alibaba
/// host, `glm-6` on z.ai, `glm-5.4-flash` beside `glm-5.3-flash`). The effort vocabulary is the
/// host's, not the model's, so a vendor's next release of a listed family maps the same way; an
/// id of another shape is still refused.
fn model_declared(list: &[&str], model: &str) -> bool {
    use crate::maintain::version::{parse_model_id, valid_model_id};
    if list.contains(&model) {
        return true;
    }
    if !valid_model_id(model) {
        return false;
    }
    let Some(m) = parse_model_id(model) else {
        return false;
    };
    !m.prefix.is_empty()
        && list.iter().any(|l| {
            parse_model_id(l).is_some_and(|p| {
                p.prefix == m.prefix && p.suffix == m.suffix && m.version() >= p.version()
            })
        })
}

/// [`effort_plan`] of the kimi engine: the `levels` its own config declares for the model decide, and
/// a level the model does not take is never sent (it would end the turn with an API error).
fn kimi_effort_plan(model: &str, levels: &[String], requested: &str, native: &str) -> EffortPlan {
    let caps_v = c3_core::effort::CAPS_VERSION;
    let sent = if native.is_empty() {
        crate::consult::effort::kimi_level(levels, requested)
    } else {
        levels.iter().find(|l| *l == native).cloned()
    };
    let (mapping, basis) = match &sent {
        Some(_) if !native.is_empty() => (
            "native",
            "-NativeEffort, a level the model lists".to_string(),
        ),
        Some(_) => (
            "kimi-v1",
            format!(
                "{caps_v}: engine:kimi, {model} takes {} by kimi's config.toml",
                levels.join(", ")
            ),
        ),
        None => (
            "model-tier",
            format!(
                "{caps_v}: {model}, kimi's config.toml names {}{}",
                if levels.is_empty() {
                    "no effort level for it, the model's own default applies".to_string()
                } else {
                    format!("only {}", levels.join(", "))
                },
                if native.is_empty() {
                    String::new()
                } else {
                    format!(" (-NativeEffort {native} is not sent)")
                }
            ),
        ),
    };
    EffortPlan {
        requested: if native.is_empty() { requested } else { native }.to_string(),
        sent,
        mapping: mapping.into(),
        caps: caps_v.to_string(),
        basis,
        error: String::new(),
    }
}

fn effort_plan(id: &ReviewerIdentity, requested: &str, native: &str) -> EffortPlan {
    let caps_v = c3_core::effort::CAPS_VERSION.to_string();
    // a model that takes no effort is sent none; an explicit value goes through, except where the id
    // itself is the level (agy refuses the two together)
    if let Some(why) = c3_core::effort::no_effort_reason(&id.host, &id.model)
        .filter(|_| native.is_empty() || id.host == "engine:agy")
    {
        let ignored = if native.is_empty() {
            String::new()
        } else {
            format!(" (-NativeEffort {native} is not sent)")
        };
        return EffortPlan {
            requested: if native.is_empty() { requested } else { native }.to_string(),
            sent: None,
            mapping: "model-tier".into(),
            caps: caps_v,
            basis: format!(
                "{}: {}, {why}{ignored}",
                c3_core::effort::CAPS_VERSION,
                id.model
            ),
            error: String::new(),
        };
    }
    if id.host == "engine:kimi" {
        return kimi_effort_plan(
            &id.model,
            &crate::consult::effort::kimi_levels(&id.model),
            requested,
            native,
        );
    }
    if !native.is_empty() {
        return EffortPlan {
            requested: native.to_string(),
            sent: Some(native.to_string()),
            mapping: "native".into(),
            caps: caps_v,
            basis: "-NativeEffort, sent verbatim".into(),
            error: String::new(),
        };
    }
    let host = &id.host;
    let cap = if host.is_empty() { None } else { caps(host) };
    let cap = match cap {
        Some(c) => c,
        None => {
            let host_label = if host.is_empty() {
                "unknown-host"
            } else {
                host
            };
            return EffortPlan {
                requested: requested.to_string(),
                sent: None,
                mapping: String::new(),
                caps: caps_v,
                basis: String::new(),
                error: format!(
                    "no effort vocabulary declared for {host_label} ({} declares {}); pass -NativeEffort <value> to send a value verbatim",
                    c3_core::effort::CAPS_VERSION,
                    c3_core::effort::DECLARED_HOSTS.join(", ")
                ),
            };
        }
    };
    if cap.vocabulary == "model-tier" {
        return EffortPlan {
            requested: requested.to_string(),
            sent: None,
            mapping: "model-tier".into(),
            caps: caps_v,
            basis: format!(
                "{}: engine {}, the tier is part of the model id",
                c3_core::effort::CAPS_VERSION,
                host.trim_start_matches("engine:")
            ),
            error: String::new(),
        };
    }
    // Model-list check.
    if let Models::List(list) = cap.models {
        if id.model_source == "unknown" || !model_declared(list, &id.model) {
            return EffortPlan {
                requested: requested.to_string(),
                sent: None,
                mapping: String::new(),
                caps: caps_v,
                basis: String::new(),
                error: format!(
                    "no effort vocabulary declared for model '{}' on {host} ({} declares: {}); pass -NativeEffort <value> to send a value verbatim",
                    id.model, c3_core::effort::CAPS_VERSION, list.join(", ")
                ),
            };
        }
    }
    match sent_level(host, cap.vocabulary, &id.model, requested) {
        Some(level) => {
            let mut basis = match cap.models {
                Models::Any => format!("{}: {host}, any model", c3_core::effort::CAPS_VERSION),
                Models::List(_) => format!("{}: {host}, {}", c3_core::effort::CAPS_VERSION, id.model),
            };
            if let Some(list) = level.list {
                basis.push_str(&format!("; the top level of {} from {list}", id.model));
            }
            EffortPlan {
                requested: requested.to_string(),
                sent: Some(level.sent),
                mapping: level.mapping.to_string(),
                caps: caps_v,
                basis,
                error: String::new(),
            }
        }
        None => EffortPlan {
            requested: requested.to_string(),
            sent: None,
            mapping: String::new(),
            caps: caps_v,
            basis: String::new(),
            error: format!(
                "{} names the effort vocabulary '{}' for {host}, but no such vocabulary is declared",
                c3_core::effort::CAPS_VERSION, cap.vocabulary
            ),
        },
    }
}

/// (wave 1b, 0.6.0 E5) What the direct run's plan check needs: the roster, the run's roster entry,
/// the codex launcher and the OpenAI base URL the plan's identities resolve with.
pub(crate) struct PlanCheck<'a> {
    pub(crate) roster: &'a c3_core::roster::Roster,
    pub(crate) entry: &'a c3_core::roster::RosterEntry,
    pub(crate) codex_launcher: &'a str,
    pub(crate) openai_base_url: &'a str,
}

/// The preflight verdict for the codex engine (M2c: credentials only). Returns the
/// `preflight` string for the ledger and, for a real run, an optional `(refusal, exit_code)`.
/// A non-openai provider's credential check is deferred: it is left unevaluated (`""`) and
/// never refuses, so such a run still proceeds (the recorded endpoint-health 24h block and
/// the non-openai credential/env-key check land later).
fn resolve_preflight(
    id: &ReviewerIdentity,
    launcher: &str,
    config: &c3_core::config::CodexConfig,
    collab_root: &Path,
    // (wave 26b, D-auth) the selected reviewer's roster entry declares `auth: "none"`: a provider
    // whose table has no env_key/bearer is then "ok: declared anonymous in the roster".
    anonymous: bool,
    // (wave 1b, 0.6.0 E5) the roster and the run's roster entry: a usage limit on another route of
    // the entry's plan refuses the run too (`Get-PlanQuotaVerdict`, the direct-run form).
    plan: Option<PlanCheck<'_>>,
) -> (String, Option<(String, i32)>, String, Option<String>) {
    // The plugin refuses a preflight through `Stop-WithError` (exit 1, nothing written,
    // `codex-consult.ps1:304`); c3 matches that, not cli-surface.md's aspirational exit 2/3.
    if let Some(v) = verdict_pre_credential(id) {
        return (v.preflight, Some((v.refusal, 1)), v.label, None);
    }
    // Endpoint health from every task ledger of THIS repository, read at the consult clock and
    // matched by the resolved identity's provider fingerprint: a recorded auth failure (within
    // 24 h), usage limit (with a reset), burst 429 (10 min) or reset-less quota (60 min) blocks
    // a later run before the lock (F09-2/4).
    let utc_now = c3_core::peak::consult_clock(0)
        .map(|(u, _, _)| u)
        .unwrap_or_else(|_| chrono::Utc::now());
    let consults = if id.resolved {
        providers::read_all_task_consults_health(collab_root)
    } else {
        Vec::new()
    };
    let health = if id.resolved {
        Some(c3_core::health::endpoint_health(
            &consults,
            &id.fingerprint,
            utc_now,
        ))
    } else {
        None
    };
    // The credential check: openai runs `codex login status`; a third-party provider checks its
    // `env_key` (`env X not set`) / bearer token. `-SkipPreflight` bypasses this whole function.
    // The `codex login status` timeout is 15 s (`codex-consult-common.ps1:3035`); the refusal
    // names it, so the default must be 15, not a safer-looking rounder value.
    let timeout = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_LOGIN_TIMEOUT")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(15);
    // A CLI engine checks its own sign-in (`agy models` / muse `auth.json`), with the recorded
    // endpoint-health short-circuit; codex runs `codex login status` / the provider env-key.
    let cred = if id.engine == "http" {
        // The http engine has no CLI to sign into and no launcher to find; its key/billing guard
        // runs at launch in `consult::http` (decision 3, "before every turn"), reading the key
        // from the environment and never probing the network. The preflight is a no-op so the
        // seat is not refused for a missing launcher; the endpoint-health short-circuit above
        // still blocks a run after a recorded auth/quota failure on this http endpoint.
        c3_core::credential::CredentialResult::ok("checked at launch (http engine)")
    } else if id.engine.is_empty() || id.engine == "codex" {
        providers::identity_credential(config, id, launcher, anonymous, timeout)
    } else {
        providers::engine_consult_credential(
            id,
            launcher,
            health.as_ref(),
            plan.as_ref().map(|p| p.entry.api_billing_accepted),
        )
    };
    // (wave 27c, D4) a launcher probe that was SKIPPED (its start-info could not be scrubbed) earns
    // a run warning naming why — the same `a launcher probe was skipped: <why>` the plugin records.
    let probe_warning = cred
        .reason
        .strip_prefix("not checked - `codex login status` was skipped: ")
        .map(|why| format!("a launcher probe was skipped: {why}"));
    let mut v = verdict_with_credential(id, health.as_ref(), cred, false);
    // (wave 29b, E5) a usage limit on another route of the roster entry's plan refuses the run too;
    // (0.2.16, F03-1) so does a live quota window of its budget group at 98 % or more
    if let Some(pc) = plan {
        if pc.roster.exists
            && (!pc.entry.plan.is_empty()
                || !pc.entry.plan_caps.is_empty()
                || !matches!(
                    crate::budget::budget_key(pc.entry).as_str(),
                    "" | "openai-account"
                ))
        {
            let ctx = providers::Ctx::for_consult(
                config.clone(),
                consults,
                pc.roster.clone(),
                pc.codex_launcher.to_string(),
                pc.openai_base_url.to_string(),
                utc_now,
            );
            v = ctx.plan_verdict(v, pc.entry, id, false);
        }
    }
    if v.state == "available" {
        (v.preflight, None, v.label, probe_warning)
    } else {
        (v.preflight, Some((v.refusal, 1)), v.label, probe_warning)
    }
}

/// (wave 8 = plugin wave 30) The summary's quota line of a codex run: `quota      : 5h 42% until
/// 16:27; wk 15% until Oct 16; this run 6000 input tokens (3000 cached) in 3 calls, max 3000 per
/// call of 258400; sub-agents 0` - `no window in the rollout` when it names none, ` (the rollout of
/// the thread was not found)` when there is none.
fn quota_summary_line(rq: &c3_core::quota::RunQuota, now: chrono::DateTime<chrono::Utc>) -> String {
    let q_text = c3_core::quota::format_windows(&rq.quota, now);
    let mut line = format!(
        "quota      : {}",
        if q_text.is_empty() {
            "no window in the rollout".to_string()
        } else {
            q_text
        }
    );
    let n = |v: &serde_json::Value| -> String {
        match v {
            serde_json::Value::Null => String::new(),
            other => other.to_string(),
        }
    };
    match rq.tokens.as_ref().filter(|t| !t["input"].is_null()) {
        Some(tk) => {
            line.push_str(&format!(
                "; this run {} input tokens ({} cached) in {} calls",
                n(&tk["input"]),
                n(&tk["cached"]),
                n(&tk["calls"])
            ));
            if !tk["max_input"].is_null() {
                line.push_str(&format!(", max {} per call", n(&tk["max_input"])));
                if !tk["context_window"].is_null() {
                    line.push_str(&format!(" of {}", n(&tk["context_window"])));
                }
            }
            let sub = &tk["subagents"];
            let count = sub["count"].as_i64().unwrap_or(0);
            line.push_str(&format!("; sub-agents {count}"));
            if count > 0 {
                line.push_str(&format!(" ({} input tokens)", n(&sub["input"])));
            }
        }
        None if rq.path.is_none() => line.push_str(" (the rollout of the thread was not found)"),
        None => {}
    }
    line
}

/// The `-SkipPreflight` quota warning (`Format-QuotaWarning`): empty unless a quota record is
/// active on the endpoint. A known reset names the reset time; a reset-less limit names the
/// out-window end and marks a burst 429.
fn format_quota_warning(id: &ReviewerIdentity, health: &c3_core::health::EndpointHealth) -> String {
    let q = match &health.quota {
        Some(q) => q,
        None => return String::new(),
    };
    if health.quota_known {
        format!(
            "provider {} hit a usage limit {} min ago that lasts until {}: {}",
            id.provider, q.age_minutes, q.retry_after_iso, q.message
        )
    } else {
        let limit = if q.kind == "burst" {
            "burst limit (429)"
        } else {
            "usage limit"
        };
        format!(
            "provider {} hit a {limit} {} min ago (reset unknown; out until {}): {}",
            id.provider,
            q.age_minutes,
            c3_core::health::format_offset_iso(q.until),
            q.message
        )
    }
}

/// The resolved schema transport and its source.
pub(crate) struct Transport {
    /// `output-schema` | `prompt-only` | `native` | `""` (raw).
    pub(crate) transport: String,
    pub(crate) source: String,
    pub(crate) basis: String,
}

fn resolve_transport(id: &ReviewerIdentity, r: &Resolved) -> Transport {
    if r.raw {
        return Transport {
            transport: String::new(),
            source: String::new(),
            basis: String::new(),
        };
    }
    // The caps-v1 choice for this endpoint (what a run WITHOUT -SchemaTransport would use).
    let host = &id.host;
    let caps_transport = match if host.is_empty() { None } else { caps(host) } {
        Some(c) => Transport {
            transport: c.schema_transport.to_string(),
            source: c3_core::effort::CAPS_VERSION.to_string(),
            basis: format!("{}: {host}", c3_core::effort::CAPS_VERSION),
        },
        None => Transport {
            transport: "prompt-only".into(),
            source: c3_core::effort::CAPS_VERSION.to_string(),
            basis: format!(
                "default for an endpoint {} does not declare: {}",
                c3_core::effort::CAPS_VERSION,
                if host.is_empty() {
                    "unknown-host"
                } else {
                    host
                }
            ),
        },
    };
    if !r.transport_override.is_empty() {
        // The basis names the override AND what caps-v1 would have used (`$schemaTransportBasis`).
        return Transport {
            transport: r.transport_override.clone(),
            source: "-SchemaTransport".into(),
            basis: format!(
                "-SchemaTransport; {} would use {}",
                caps_transport.basis, caps_transport.transport
            ),
        };
    }
    caps_transport
}

/// Resolved run context, shared by the dry-run and live branches.
pub(crate) struct Context {
    pub(crate) o: Options,
    pub(crate) r: Resolved,
    pub(crate) repo_root: PathBuf,
    pub(crate) collab_root: PathBuf,
    pub(crate) task: TaskSlug,
    pub(crate) reply_name: String,
    pub(crate) nn: u32,
    pub(crate) consult_n: i64,
    pub(crate) consult_id: String,
    /// (0.6.1, U5) the ledger `consult_ref` (a fresh random lower-case guid, never derived).
    pub(crate) consult_ref: String,
    /// (wave 28b, D15) the reviewer's roster `context_tokens` (0 = none), the `-c` items it adds to
    /// every codex turn and the ledger `context_window` record (`None` = null).
    pub(crate) context_tokens: i64,
    pub(crate) context_config: Vec<String>,
    pub(crate) context_window: Option<serde_json::Value>,
    pub(crate) identity: ReviewerIdentity,
    /// (wave 27) The coordinator that started this run (`Resolve-CoordinatorIdentity`): the ledger
    /// `coordinator` record and the dry-run `coordinator :` line.
    pub(crate) coordinator: c3_core::ledger::Coordinator,
    /// (wave 27) The host-marker variable NAMES removed from every reviewer child's environment
    /// (`Get-HostMarkerNames`, captured once from this process's env). The ledger
    /// `child_env_scrubbed` value and the dry-run `child env   :` line.
    pub(crate) child_env_scrubbed: Vec<String>,
    pub(crate) effort: EffortPlan,
    pub(crate) transport: Transport,
    pub(crate) launcher: String,
    pub(crate) codex_version: String,
    /// The selected engine (`codex`/`agy`/`muse`) and where it came from (dry-run `engine :`).
    pub(crate) engine: String,
    /// The engine's handoff-file name prefix (`codex`/`agy`/`muse`), used for every primary and
    /// secondary turn file name (`NN-<prefix>-<reply>.*`).
    pub(crate) file_prefix: String,
    pub(crate) engine_from: String,
    /// The resolved launcher of the selected engine (codex uses [`launcher`]).
    pub(crate) engine_launcher: String,
    /// `reviewer.harness` for the run (`codex-cli <v>` / `agy-cli ...` / `muse-cli <v>`).
    pub(crate) harness: String,
    /// The ledger `sandbox` record (an engine's enforcement note; codex = the requested value).
    pub(crate) sandbox_record: String,
    /// The muse `--prompt-file` path (a temp file); `None` for stdin engines.
    pub(crate) prompt_file: Option<PathBuf>,
    /// (0.6.0, wave 29) The roster `auth` of an engine that takes one (claude: `subscription` |
    /// `api-key` | `endpoint`; `""` for every other engine) and - auth endpoint - its endpoint.
    pub(crate) engine_auth: String,
    pub(crate) engine_endpoint: Option<c3_core::claude::ClaudeEndpoint>,
    /// (C3) mimo: the endpoint came from the roster entry (a direct run's `--base-url` takes the
    /// Xiaomi MiMo Token Plan only), and the entry accepted per-token billing
    /// (`ext.c3.api_billing: "accepted"`). Both `false` for every other engine.
    pub(crate) engine_endpoint_from_roster: bool,
    pub(crate) engine_api_billing_accepted: bool,
    /// (C3) mimo auth login: the CLI provider of the turns - the roster entry's
    /// `ext.c3.login_provider`, else the one Token Plan provider `mimo models` lists (discovered once
    /// per process); `""` = not known before the turn (a dry run, a busy home, a failed listing: the
    /// engine discovers it under its home lock). `""` for every other route and engine.
    pub(crate) engine_login_provider: String,
    /// (wave 29, D4) The model the engine's turns send: the identity's on a new thread, the id the
    /// parent thread resolved on resume/fork (claude), and - after the main turn - the id its init
    /// event resolved (every secondary turn).
    pub(crate) engine_model: String,
    /// (wave 29, item 2) The id minted for a new thread of an engine that mints it (claude
    /// `--session-id`); `""` otherwise.
    pub(crate) new_thread: String,
    /// (wave 29, item 1) The directories outside the repository the reviewer must read (claude
    /// `--add-dir`).
    pub(crate) add_dirs: Vec<String>,
    /// (wave 29, D9) `""` or why the prompt is too large for the engine's stdin (a real run is
    /// refused; the dry run says so).
    pub(crate) prompt_bound: String,
    pub(crate) prompt_text: String,
    pub(crate) argv_display: String,
    pub(crate) argv: Vec<String>,
    pub(crate) brief_ref: String,
    pub(crate) brief_path: Option<PathBuf>,
    /// The brief's sha256 hex taken before the run (`$briefSha`); empty when no brief.
    pub(crate) brief_sha: String,
    /// The `-Artifact` files bound to the review, resolved + pre-run-hashed (`[]` when none).
    pub(crate) artifacts: Vec<ArtifactHash>,
    pub(crate) schema_path: Option<PathBuf>,
    pub(crate) open_findings_count: usize,
    /// The effective mode after the parent-thread walk (`new`|`fork`|`resume`), recorded in the
    /// ledger and used to plan the codex `resume`/`fork` argv.
    pub(crate) effective_mode: String,
    /// The resolved parent thread (`Select-ParentThread`'s `$r.Parent`); empty for a new thread.
    pub(crate) parent_thread: String,
    /// The parent-thread note (`$r.Note`); empty when none.
    pub(crate) parent_note: String,
    /// The `Roster: ...` console/handoff line (empty when no roster file).
    pub(crate) roster_line: String,
    /// `Roster session: ...` when this session's roster was in force (`""` without one).
    pub(crate) session_line: String,
    /// The `roster{}` ledger record (`None` for a run with no roster file).
    pub(crate) roster_record: Option<c3_core::ledger::RosterRef>,
    /// The `extra_config_source` (`""`, `-CodexConfig` or `roster`).
    pub(crate) extra_config_source: String,
    /// The preflight string recorded in the ledger / handoff (`""` when not evaluated).
    pub(crate) preflight: String,
    /// The dry-run `preflight :` label (verdict `.Label`).
    pub(crate) preflight_label: String,
    /// The `-SkipPreflight` quota warning (`Format-QuotaWarning`), printed `WARNING: ...` before
    /// a live launch and recorded in the ledger; empty otherwise.
    pub(crate) preflight_warning: String,
    /// A preflight refusal `(message, exit_code)` for a real run; `None` = available/skipped.
    pub(crate) preflight_refusal: Option<(String, i32)>,
    pub(crate) revision: RevisionInfo,
    /// The measured `-Range` record for the ledger; `None` when no range was given.
    pub(crate) range_record: Option<RangeRecord>,
    /// The reviewer note text (`the range changes N files, N lines`); empty when no range.
    pub(crate) range_text: String,
    /// Run warnings (`$runWarnings`): the range size warning, roster ambiguity, drift, etc.
    pub(crate) run_warnings: Vec<String>,
    /// Those of `run_warnings` that were printed before the run.
    pub(crate) said_warnings: Vec<String>,
    /// The provider whose peak schedule is evaluated (`""` when the identity is unresolved).
    pub(crate) peak_provider: String,
    /// The peak-window state and its record fields (evaluated at launch for a live run).
    pub(crate) peak: Option<bool>,
    pub(crate) peak_schedule: String,
    pub(crate) peak_source: String,
    pub(crate) peak_evaluated_at: String,
    /// The `WARNING: ... peak window ...` line (empty when off-peak/unknown).
    pub(crate) peak_warning: String,
    /// The dry-run `peak` label (`PEAK (...)` / `off-peak (...)` / `unknown (...)`).
    pub(crate) peak_label: String,
    /// Whether telemetry is enabled for this run (`--telemetry`/env switch).
    pub(crate) telemetry_enabled: bool,
    /// What this run may do with the arena votes (set by [`dispatch`]).
    pub(crate) votes: Option<Votes>,
    /// (arena votes, C1) The key this consultation remembered when it started.
    pub(crate) votes_key: Option<c3_votes_client::KeyRef>,
    /// The dry-run `pending :` recovery lines (a dry run reports, never refuses).
    pub(crate) recovery_dry_lines: Vec<String>,
    /// The recovered/cleared lines of consumed records (set under the lock in `run_live`),
    /// echoed to the console and carried into the handoff header as `Recovery record: ...`.
    pub(crate) recovery_lines: Vec<String>,
    /// The panel member spec this run honours (`--panel-spec`); `None` for a single run.
    pub(crate) panel_member: Option<crate::panel::member::MemberSpec>,
    /// (wave 1b, 0.6.0 E16) the run's roster entry's plan (`""` without one): its machine-wide
    /// running row carries it, so a panel elsewhere counts this run against the plan's limit.
    pub(crate) plan: String,
    /// The role name (a member's, or a single run's `-Role`; empty when none), for the ledger
    /// `role` field.
    pub(crate) role: String,
    /// (wave 26, R16) the resolved role file (name, source, path) for the dry run's `role :` line.
    pub(crate) role_info: Option<crate::panel::roles::RoleInfo>,
    /// (wave 26, D7) a single run's `-Require` positions, all available (the dry run's
    /// `required    :` line); empty without `-Require`.
    pub(crate) single_required: Vec<i64>,
    /// The panel-wide roles note (ledger `panel.roles_note`), if any.
    pub(crate) roles_note: String,
    /// (wave 26b, D16) a fork/resume the reviewer's context window forced down to a new thread
    /// (`{from, to, reason}`); `None` when the mode was not downgraded.
    pub(crate) mode_fallback: Option<c3_core::ledger::ModeFallback>,
    /// (wave 26b, D12) the effective stall cut in seconds for this run (`0` = off), after the
    /// roster entry's `stall_sec` override.
    pub(crate) stall_sec: i64,
    /// (wave 26b, D10) this run's kick file `<task>/.consult.kick-<NN>`; the primary turn watches
    /// it and, when it appears, stops as `stopped by the operator (-Kick)`.
    pub(crate) kick_path: PathBuf,
    /// (wave 8 = plugin wave 30, T15) The quota budget (percent of the 5-hour window, 0 = off) and
    /// its source; the stall watch of a codex main turn stops it there.
    pub(crate) budget: c3_core::quota::Budget,
    /// (wave 8) A codex run's `subagents_allowed` (`None` for an engine): `false` when the bridge
    /// passes `-c features.multi_agent=false`.
    pub(crate) subagents_allowed: Option<bool>,
    /// (wave 8) The replay guard of a codex fork / resume (`None` otherwise).
    pub(crate) fork_guard: Option<c3_core::quota::ForkGuard>,
    /// (B1) The throwaway worktree this run's reviewer reads (`--rev`, the kimi engine, a claude
    /// diff-review / acceptance), decided before anything starts; `None` = the live tree.
    pub(crate) isolation: Option<super::reviewed::IsolationPlan>,
    /// (B1) That worktree, once `run_live` made and staged it: every turn of the run runs there; it
    /// is removed when the context drops (after the last turn and the commit).
    pub(crate) review_tree: Option<super::reviewed::ReviewTree>,
    /// (F11-11) This run's own recovery record (set by `run_live` once it is known): every turn
    /// transition names its stream there ([`note_turn_stream`]).
    pub(crate) pending_ref: Option<PendingRef>,
    /// (B1) The `--diff` patch: planned here, written (and its sha256 taken) by `run_live`.
    pub(crate) diff: Option<super::reviewed::DiffPlan>,
    /// The `--artifact` files as repo-relative paths, for a run in a throwaway worktree.
    pub(crate) artifact_rels: Vec<String>,
    /// (0.4.0) the reviewer the bare default took, for the background of a detached run
    pub(crate) drawn: Option<super::args::DrawnReviewer>,
    /// (R5, F18-1 / F19-6) `Some(n)` when the run reviews another revision than the live HEAD
    /// (`--rev`): the task's `n` open findings are not offered for re-checking, the reply's prior
    /// findings are ignored for the store and the prior-blocker semantics do not apply.
    pub(crate) priors_withheld: Option<usize>,
    /// (F11-6, 0.2.5 D1) The immutable records of the open findings the run was SHOWN, taken once
    /// at its start: a panel member's from its spec, a single run's from the store as it stood then.
    /// The finish judges the reply's prior report and the prior-blocker semantics against them.
    /// `None` only for a member whose spec carries ids without records (an older wire).
    pub(crate) shown_priors: Option<Vec<crate::panel::member::ListedFinding>>,
    /// (0.2.5 D1, F29-3) Under `--rev`: the live HEAD resolved ONCE at the start of the run (`""`
    /// when it could not be resolved) - what decided [`Context::priors_withheld`] and what the
    /// records name as `live_head`. `None` without `--rev`.
    pub(crate) rev_live_head: Option<String>,
    /// (0.2.5 D1, F10-3 / F11-4) The revision the brief was taken from (`HEAD` or a full sha) when
    /// the live tree does not hold it and the run reads a throwaway worktree: the staging
    /// materialises it from there; the handoff says so and the brief is not re-hashed live.
    pub(crate) brief_from_revision: Option<String>,
    /// (R5) The prompt's owned inputs: `run_live` re-assembles [`Context::prompt_text`] from them
    /// once the worktree and the patch exist ([`finalize_prompt`]).
    pub(crate) prompt_plan: prompt::PromptPlan,
    // paths
    pub(crate) handoffs_dir: PathBuf,
    pub(crate) reply_path: PathBuf,
    pub(crate) reply_json_path: PathBuf,
    pub(crate) events_path: PathBuf,
    pub(crate) last_msg_path: PathBuf,
    pub(crate) stderr_path: PathBuf,
}

impl Context {
    /// `handoffs/NN-<prefix>-<reply>.<ext>` — the engine-prefixed handoff file (repo-relative).
    fn hf(&self, ext: &str) -> String {
        format!(
            "handoffs/{:02}-{}-{}.{}",
            self.nn, self.file_prefix, self.reply_name, ext
        )
    }

    /// The absolute path of a handoff file with the given extension.
    fn hpath(&self, ext: &str) -> PathBuf {
        self.handoffs_dir.join(format!(
            "{:02}-{}-{}.{}",
            self.nn, self.file_prefix, self.reply_name, ext
        ))
    }

    fn is_codex(&self) -> bool {
        self.engine == "codex"
    }

    /// (B1) The working directory of every engine turn: the run's throwaway worktree when it has
    /// one, else the repository root.
    pub(crate) fn engine_cwd(&self) -> PathBuf {
        self.review_tree
            .as_ref()
            .map(|t| t.path().to_path_buf())
            .unwrap_or_else(|| self.repo_root.clone())
    }

    /// (0.2.5 D7) The sentence a kimi "created under a different directory" failure adds: this run
    /// resumes a thread whose worktree path is not known or could not be reused
    /// ([`super::reviewed::IsolationPlan::resume_note`]); `""` otherwise.
    pub(crate) fn resume_note(&self) -> String {
        self.isolation
            .as_ref()
            .map(|p| p.resume_note.clone())
            .unwrap_or_default()
    }

    /// (R5, F18-1) The fingerprint the run's records name as REVIEWED - the handoff's `Reviewed:`
    /// line, the ledger's `base_commit` / `reviewed_revision` / `tree_sha256`, every new finding's
    /// `source`: under `--rev` the throwaway worktree's (its sha, taken right after the staging),
    /// else the live tree's ([`Context::revision`]).
    pub(crate) fn reviewed_info(&self) -> &RevisionInfo {
        match (&self.isolation, &self.review_tree) {
            (Some(p), Some(t)) if p.is_rev() => t.reviewed_info(),
            _ => &self.revision,
        }
    }

    /// (R5, F18-1) The live HEAD at launch, when the records name another fingerprint
    /// ([`Context::reviewed_info`]): recorded beside it as `live_head`. (0.2.5 D1, F29-3) The ONE
    /// resolution taken at the start of the run ([`Context::rev_live_head`]) - the same value that
    /// decided whether the prior findings are withheld; `None` when it could not be resolved
    /// ([`Context::live_head_unresolved`]).
    pub(crate) fn live_head(&self) -> Option<&str> {
        match (&self.isolation, &self.review_tree) {
            (Some(p), Some(_)) if p.is_rev() => {
                self.rev_live_head.as_deref().filter(|h| !h.is_empty())
            }
            _ => None,
        }
    }

    /// (0.2.5 D1, F29-3) Whether this `--rev` run's live HEAD could not be resolved at its start
    /// (its prior findings were withheld for that reason): the records say so.
    pub(crate) fn live_head_unresolved(&self) -> bool {
        matches!((&self.isolation, &self.review_tree), (Some(p), Some(_)) if p.is_rev())
            && self.rev_live_head.as_deref() == Some("")
    }
}

/// (R5, F18-1, 0.2.5 D1 F29-3) Whether a `--rev` review of `rev_sha` withholds the task's open
/// findings, decided from the ONE resolution of the live HEAD taken at the start of the run: when it
/// names another commit, and - the safe side - when it could not be resolved (`""` / `None`).
fn rev_withholds_priors(rev_sha: &str, live_head: Option<&str>) -> bool {
    live_head.is_none_or(|h| h.is_empty() || h != rev_sha)
}

/// (R5, F18-7) The task directory's repo-relative path when its `handoffs/` is a real directory
/// (not a link) inside the repository - what the planned `--rev` prompt may say was copied in;
/// `finalize_prompt` corrects it from what the staging actually did.
fn planned_handoffs_rel(repo_root: &Path, collab_root: &Path, task: &str) -> Option<String> {
    let task_rel = c3_core::paths::repo_relative(repo_root, &collab_root.join(task))
        .filter(|t| crate::engines::worktree::stageable_rel(t))?;
    let m = std::fs::symlink_metadata(collab_root.join(task).join("handoffs")).ok()?;
    (m.is_dir() && !crate::engines::worktree::is_link(&m)).then_some(task_rel)
}

/// Run one consultation; return the exit code. Wraps [`run_inner`] with the priors refresh and
/// the one-time telemetry notice (a real run with telemetry on only — a dry run does nothing), and
/// joins the refresh (capped at 3 s) at every exit path. (wave 6) The events are NOT sent here: the
/// run starts the detached sender right after its commit (`telemetry::sender`), as the plugin does.
pub fn run(o: Options) -> i32 {
    let cfg = telemetry::Config {
        telemetry: o.telemetry,
    };
    // (0.2.16, F02-7) a query that runs no consultation (`--status` / `--wait`, a `--kick`) refreshes
    // nothing, and neither does any run inside a C3 child or a throwaway reviewer worktree: the
    // priors cache under the codex home is the coordinator's
    let query_only = o.status || o.wait || o.kick || o.cancel || !o.member.is_empty();
    let real = telemetry::is_enabled(&cfg)
        && !o.dry_run
        && !query_only
        && crate::engines::child_or_reviewer_worktree().is_none();
    // (0.2.23) the collected ratings are fetched only where the draw weighs marks
    let bg = if real && crate::router::weighs_marks() {
        Some(crate::router::refresh_priors_in_background())
    } else {
        None
    };
    // The arena votes read what this run may do BEFORE the notice is shown: the run that shows it
    // makes none yet.
    let votes = Votes::read(o.telemetry);
    // a panel member and a detached background print to a pipe or a log: the notice is their starter's,
    // which showed it to the user (or has telemetry off)
    if real && o.panel_spec.is_empty() && o.detach_id.is_empty() {
        telemetry::show_first_run_notice(&mut std::io::stdout());
    }
    let code = run_inner(o, votes);
    if let Some(bg) = bg {
        bg.join_with_cap(Duration::from_secs(3));
    }
    code
}

fn run_inner(o: Options, votes: Votes) -> i32 {
    // (Test harness) Share the fate of the PowerShell shim that launched this run: if the harness
    // kills the shim, this process exits too, rather than orphaning a run that keeps the task lock
    // and finishes a commit the test means to interrupt. No effect in production (the var is unset);
    // a panel member never has it (the panel run clears it when spawning members).
    crate::liveness::proc::watch_bridge();
    // Hand the validated bridge pid to c3-core once, so its lock records name it without c3-core
    // ever reading the environment itself (an invalid or non-ancestor hook resolves to our own pid).
    c3_core::store::set_bridge_pid(crate::liveness::proc::bridge_identity().0);
    // `-CodexConfig` `~` expansion uses the real user home ($HOME / $USERPROFILE), exactly like
    // the plugin (`codex-consult-common.ps1:2576`), NOT CODEX_HOME.
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty()));
    // A panel member re-exec (`--panel-spec`): reconstruct the run from its spec and honour it.
    // `-Detach -PanelSpec` is a misuse the `-Detach` foreground refuses, so it takes precedence.
    if !o.panel_spec.is_empty() && !o.detach {
        return run_member(o, home.as_deref());
    }
    if o.cancel {
        return super::cancel::run(&o);
    }
    // ---- (wave 26b, D10) -Kick / -Member: stop one running member (before the run surface).
    if o.kick || !o.member.is_empty() {
        return super::kick::run(&o);
    }
    // ---- the detached surface (R12): -Status/-Wait (read only), -DetachId (the background), the
    // -Id/-Prune misuse refusal, and -Detach (the foreground). Ordered as `codex-consult.ps1`.
    if o.status || o.wait {
        return super::detach::query(&o);
    }
    if o.id_given || o.prune || o.wait_timeout_sec_given {
        return refuse("-Id and -Prune go with -Status (-Id and -WaitTimeoutSec with -Wait).");
    }
    if !o.detach_id.is_empty() {
        // the options of the run come from its status file, its telemetry switch among them
        return super::detach::background(o, |o, by_starter| {
            let votes = Votes::read(o.telemetry).and(by_starter);
            run_normal(o, votes)
        });
    }
    if o.detach {
        return detach_foreground(o, home.as_deref(), votes.allowed());
    }
    run_normal(o, votes)
}

/// (wave 9, D1) A panel starts NEW threads for every member unless `--mode fork` is given (a panel
/// with a new brief used to fork the previous threads, 0.8-1.2 MB each, and the fork guard then
/// refused members). Under the plugin-compat switch (the `tests/shim` forwarders) the mode stays
/// automatic - the plugin forks the newest thread of each lineage - because its harness pins that.
fn apply_panel_default_mode(o: &mut Options) {
    if o.mode.is_empty() && !c3_core::spelling::plugin() {
        o.mode = "new".into();
    }
}

/// The normal run flow (a single run or a panel), reused by the detached background.
fn run_normal(mut o: Options, votes: Votes) -> i32 {
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty()));
    let r = match args::validate(&o, home.as_deref()) {
        Ok(r) => r,
        Err(msg) => return refuse(&msg),
    };
    r.apply_companions(&mut o);
    let (dry_run, task, collab_dir) = (o.dry_run, o.task.clone(), o.collab_dir.clone());
    let code = if o.panel || o.panel_all {
        apply_panel_default_mode(&mut o);
        crate::panel::run::run(o, r, home.as_deref(), votes.allowed())
    } else {
        dispatch(build_context(o, r, None), &votes)
    };
    // The end of the run - of a panel once, after all its members: its task becomes votes and what is
    // due goes out, after the run's own output and with no lock of the task held. The exit code stays.
    if !dry_run && votes.allowed() {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let repo_root = providers::resolve_repo_root(&cwd);
        let collab_root = providers::resolve_collab_root(&repo_root, &collab_dir);
        if let Some(line) = votes.end(&collab_root, &[task]) {
            println!("{line}");
        }
    }
    code
}

/// The foreground of `-Detach` (D2, D8): make every check a real run makes before its lock, then
/// spawn the background — or refuse with nothing left behind. `votes`: this run was allowed to make
/// arena votes when it started, which the background takes over.
fn detach_foreground(mut o: Options, home: Option<&str>, votes: bool) -> i32 {
    if !o.panel_spec.is_empty() {
        return refuse("-Detach does not go with -PanelSpec (internal to -Panel).");
    }
    if o.dry_run {
        return refuse(
            "-Detach does not go with -DryRun: a dry run starts nothing to detach - run -DryRun alone first.",
        );
    }
    let r = match args::validate(&o, home) {
        Ok(r) => r,
        Err(msg) => return refuse(&msg),
    };
    r.apply_companions(&mut o);
    if o.panel || o.panel_all {
        apply_panel_default_mode(&mut o);
        return crate::panel::run::detach_foreground(o, r, home, votes);
    }
    // A single detached run: build the context (the identity/preflight/launcher/brief refusals a
    // real run makes), then the pre-lock refusals (launcher missing, preflight, active record).
    let ctx = match build_context(o.clone(), r, None) {
        Ok(c) => c,
        Err((msg, code)) => {
            return if code == 1 {
                refuse(&msg)
            } else {
                eprintln!("{TOOL}: {}", super::flags::flags(&msg));
                code
            }
        }
    };
    if ctx.is_codex() && ctx.launcher.is_empty() {
        return refuse(
            "codex CLI not found on PATH (set -CodexExe <path> or the CODEX_CONSULT_EXE environment variable).",
        );
    }
    if !ctx.is_codex() && ctx.engine_launcher.is_empty() {
        let exe_env = c3_core::lineage::engine_spec(&ctx.engine)
            .map(|s| s.exe_env)
            .unwrap_or("");
        return refuse(&format!(
            "{} CLI not found on PATH (set -EngineExe <path> or the {exe_env} environment variable).",
            ctx.engine
        ));
    }
    if let Some((msg, code)) = ctx.preflight_refusal.clone() {
        eprintln!("{TOOL}: {}", super::flags::flags(&msg));
        return code;
    }
    // An active recovery record refuses before the lock (nothing consumed/written).
    let store = FilesStore::new(ctx.collab_root.clone());
    let assessed = super::recovery::assess(&store, &ctx.task);
    if let Some(err) = assessed.error {
        return refuse(&err);
    }
    if let Some(msg) = assessed.active_message_for_detached_single() {
        return refuse(&msg);
    }
    // The budget (D4), the one planned member, the plan line, then spawn.
    let denial_on = c3_core::lineage::engine_spec(&ctx.engine)
        .map(|s| s.denial_retry)
        .unwrap_or(false)
        && ctx.o.denial_retry == 1;
    let budget = super::detach::single_run_budget(
        ctx.r.timeout_sec,
        ctx.r.continue_sec,
        ctx.r.repair_enabled,
        denial_on,
    );
    let lineage = c3_core::lineage::format_reviewer_lineage(
        &ctx.identity.provider,
        &ctx.identity.model,
        &ctx.engine,
    );
    let members = vec![super::detach::PlannedMember {
        position: 1,
        lineage: lineage.clone(),
        state: "pending".into(),
        outcome: String::new(),
    }];
    let plan = format!(
        "a single run of {lineage} (purpose {}, timeout {} s{})",
        ctx.r.purpose_label,
        ctx.r.timeout_sec,
        if ctx.session_line.is_empty() {
            String::new()
        } else {
            format!(", {}", ctx.session_line)
        }
    );
    let brief_full = ctx
        .brief_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    // The run's warnings, the preflight's and the peak window's (`$detachWarnings`); the
    // test-mode line among them is printed after the detach lines (wave 28b, D10).
    let mut warnings: Vec<String> = ctx.run_warnings.clone();
    for w in [&ctx.preflight_warning, &ctx.peak_warning] {
        if !w.is_empty() {
            warnings.push(w.clone());
        }
    }
    o.drawn = ctx.drawn.clone();
    super::detach::start_detached_run(
        &o,
        "run",
        &members,
        budget,
        &plan,
        &brief_full,
        &warnings,
        votes,
    )
}

/// (0.4.0) The roster entry a launcher drew; refused when the roster no longer has it at its place.
fn drawn_entry(
    roster: &c3_core::roster::Roster,
    d: &super::args::DrawnReviewer,
) -> Result<c3_core::roster::RosterEntry, String> {
    roster
        .entries
        .iter()
        .find(|e| {
            e.position as i64 == d.position
                && e.provider == d.provider
                && e.model == d.model
                && entry_engine(e) == d.engine
        })
        .cloned()
        .ok_or_else(|| {
            format!(
                "the roster changed after the start: its entry #{} is no longer the reviewer the start announced ({}); nothing was started - start the run again.",
                d.position,
                c3_core::lineage::format_reviewer_lineage(&d.provider, &d.model, &d.engine)
            )
        })
}

/// The shared build-context → run dispatch (single run and panel member).
fn dispatch(built: Result<Context, (String, i32)>, votes: &Votes) -> i32 {
    match built {
        Ok(mut ctx) => {
            ctx.votes = Some(votes.clone());
            // (0.4.0) said before the reviewer starts; a panel says it once for its members
            let refused = !ctx.o.dry_run && ctx.preflight_refusal.is_some();
            if ctx.engine != "http" && ctx.panel_member.is_none() && !refused {
                let rev = ctx.isolation.as_ref().map(|i| i.checkout().to_string());
                for w in super::scrub::before_start(&ctx.repo_root, rev.is_none(), rev.as_deref()) {
                    if !ctx.o.dry_run {
                        println!("WARNING: {}", super::flags::flags(&w));
                        ctx.said_warnings.push(w.clone());
                    }
                    ctx.run_warnings.push(w);
                }
            }
            // The http engine sends one OpenAI-compatible request built from a reviewer pack; it
            // has no CLI launcher, so it takes its own dry-run render and live run path and is
            // exempt from the launcher-not-found refusal below (`consult::http`, M7b-b).
            if ctx.engine == "http" {
                return if ctx.o.dry_run {
                    super::http::render_dry_run(&ctx);
                    0
                } else if let Some((msg, code)) = ctx.preflight_refusal.clone() {
                    eprintln!("{TOOL}: {}", super::flags::flags(&msg));
                    code
                } else {
                    run_live(ctx)
                };
            }
            if ctx.o.dry_run {
                super::dryrun::render(&ctx);
                0
            } else if !ctx.is_codex() && ctx.engine_launcher.is_empty() {
                // A non-dry engine run with no resolved launcher is refused up front, exactly
                // like the codex `-CodexExe` case (`codex-consult.ps1:3044`).
                let exe_env = c3_core::lineage::engine_spec(&ctx.engine)
                    .map(|s| s.exe_env)
                    .unwrap_or("");
                refuse(&format!(
                    "{} CLI not found on PATH (set -EngineExe <path> or the {exe_env} environment variable).",
                    ctx.engine
                ))
            } else if let Some((msg, code)) = ctx.preflight_refusal.clone() {
                // A preflight refusal happens before the lock: nothing is started or written.
                eprintln!("{TOOL}: {}", super::flags::flags(&msg));
                code
            } else {
                run_live(ctx)
            }
        }
        Err((msg, code)) => {
            if code == 1 {
                refuse(&msg)
            } else {
                eprintln!("{TOOL}: {}", super::flags::flags(&msg));
                code
            }
        }
    }
}

/// (C3) Whether a direct run of `engine` may name its endpoint with `--base-url` / `--key-env`
/// beside the http engine: the vendor CLIs with an `endpoint` mode of their own.
fn takes_direct_endpoint(engine: &str) -> bool {
    matches!(engine, "mimo" | "qwen")
}

/// (C3) A direct mimo or qwen run's endpoint: `--base-url` with `--key-env` (both), read by the
/// roster's own parser; `None` without either (the CLI's own sign-in). The refusal never echoes the
/// URL. (0.2.19, F08-1) Also judged before the roster walk on an explicit `--engine`.
fn direct_cli_endpoint(
    engine: &str,
    base_url: &str,
    key_env: &str,
) -> Result<Option<c3_core::claude::ClaudeEndpoint>, (String, i32)> {
    let (bu, ke) = (base_url.trim(), key_env.trim());
    if bu.is_empty() && ke.is_empty() {
        return Ok(None);
    }
    if bu.is_empty() || ke.is_empty() {
        return Err((
            format!("a direct {engine} run names its endpoint with both --base-url <https URL> and --key-env <VARIABLE NAME> (without them it uses the {engine} CLI's own sign-in)."),
            1,
        ));
    }
    c3_core::claude::endpoint_from_value(&serde_json::json!({"base_url": bu, "env_key": ke}), "")
        .map(Some)
        .map_err(|why| (format!("--base-url / --key-env: {why}."), 1))
}

/// (M7b-b) `--key-env` / `--base-url` / `--pack-budget` configure the http engine only (a direct
/// mimo or qwen run names its endpoint with the first two). (0.2.19, F08-1) Also judged before the roster
/// walk on an explicit `--engine`.
fn http_only_flags(engine: &str, o: &Options) -> Result<(), (String, i32)> {
    if ((!o.key_env.trim().is_empty() || !o.base_url.trim().is_empty())
        && !takes_direct_endpoint(engine)
        || o.pack_budget != -1)
        && engine != "http"
    {
        return Err((format!(
            "--key-env / --base-url / --pack-budget configure the http engine only (this run's engine is {engine})."
        ), 1));
    }
    Ok(())
}

fn build_context(
    mut o: Options,
    mut r: Resolved,
    member: Option<&crate::panel::member::MemberSpec>,
) -> Result<Context, (String, i32)> {
    let o_telemetry = o.telemetry; // captured before `o` moves into the Context
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = providers::resolve_repo_root(&cwd);
    crate::state_dir::set_reviewed_project(&repo_root);
    // (0.2.5, S2 F36-4) only a real consultation's start may move C3's project folder for a
    // `.c3/...` collab path - never a dry run, a panel member or a detached background
    let collab_root = if !o.dry_run && member.is_none() && o.detach_id.is_empty() {
        providers::resolve_collab_root_moving(&repo_root, &o.collab_dir)
    } else {
        providers::resolve_collab_root(&repo_root, &o.collab_dir)
    };
    let task = TaskSlug::new(o.task.clone()).map_err(|e| (e.to_string(), 1))?;

    // (wave 26b, D16) the new prompt's estimated token size ((ask + brief file) / 4 chars a
    // token), computed early so the roster walk can skip a reviewer whose context window the brief
    // alone would overflow. The brief path is resolved fully later; here only its byte length.
    let prompt_estimate = {
        let bp = if o.brief.is_empty() {
            None
        } else if Path::new(&o.brief).is_absolute() {
            Some(PathBuf::from(&o.brief))
        } else {
            Some(cwd.join(&o.brief))
        };
        estimate_prompt_tokens(&o.prompt, bp.as_deref())
    };

    // Launcher + config + identity.
    let launcher = providers::resolve_codex_launcher(&o.codex_exe).map_err(|m| (m, 1))?;
    let config_path = providers::get_codex_config_path();
    let config = providers::read_codex_config(&config_path);
    let openai_base_url = std::env::var("OPENAI_BASE_URL").unwrap_or_default();

    // The reviewer roster (`Read-ReviewerRoster`). A missing `CODEX_CONSULT_ROSTER` file or an
    // unusable roster refuses before anything is planned (a dry run too — FILE).
    // This session's roster (`c3 roster session`) lies over it; a panel member takes what its panel
    // chose, whatever has been set since.
    let (roster, session_notes) = match member {
        Some(_) => providers::read_reviewer_roster().map(|r| (r, Vec::new())),
        None => crate::roster_session::routing_roster(!o.dry_run),
    }
    .map_err(|m| (m, 1))?;
    let session = match member {
        Some(m) => m.session.clone(),
        None => roster.session.clone().map(|s| (s.text, s.record)),
    };
    let session_role = c3_core::roster::SessionRole::of_purpose(&o.purpose);

    // (wave 27) The coordinator that started this run and the host markers scrubbed from every
    // reviewer child, both from THIS process's environment. An unparseable CODEX_CONSULT_COORDINATOR
    // and a bad brief prefix refuse here, before anything is planned or written (a dry run too). A
    // panel member / detached run inherits the coordinator's environment unchanged, so it recomputes
    // the identical record and scrub list.
    let coordinator = resolve_coordinator(if roster.exists {
        Some(&roster.entries[..])
    } else {
        None
    })?;
    let child_env_scrubbed = c3_core::host::host_marker_names();
    // (wave 26, D7) -Require: a panel, or a single run of a chosen reviewer (-Provider).
    let require_given = o.require.iter().any(|v| !v.trim().is_empty());
    if require_given && !(o.panel || o.panel_all) && member.is_none() && o.provider.is_empty() {
        return Err((
            "-Require goes with -Panel, or with -Provider (a single run of a chosen reviewer); a roster walk takes whichever reviewer is available.".to_string(),
            1,
        ));
    }

    let utc_now = c3_core::peak::consult_clock(0)
        .map(|(u, _, _)| u)
        .unwrap_or_else(|_| chrono::Utc::now());

    // The engine (0.4.0): `-Engine`, else the engine of the roster entry used, else codex.
    // `engine_from` labels the dry-run `engine     :` line. `-EngineExe` names the launcher of
    // the SELECTED non-codex engine (`Resolve-EngineExeBinding`, D3): bound once the roster is
    // read; the binding refusals fire here, and the resolved launcher seeds the walk.
    let mut engine_name = o.engine.clone();
    let mut engine_from = if o.engine.is_empty() {
        String::new()
    } else {
        "-Engine".to_string()
    };
    let engine_exe = o.engine_exe.trim().to_string();
    let mut engine_exe_engine = String::new();
    let mut engine_exe_launcher = String::new();
    if !engine_exe.is_empty() {
        engine_exe_engine = resolve_engine_exe_binding(&o.engine, &roster, &o.provider, &o.model)
            .map_err(|m| (m, 1))?;
        match providers::resolve_engine_launcher(&engine_exe_engine, &engine_exe) {
            Ok(Some(l)) => engine_exe_launcher = l,
            _ => {
                return Err((
                    format!(
                        "-EngineExe '{engine_exe}' is not a file and not an application on PATH."
                    ),
                    1,
                ))
            }
        }
    }

    // This task's ledger (read before the lock; `Select-ParentThread` re-checks under it), used
    // by the `-Thread` roster rule to source the reviewer from the thread's own entry.
    let store = FilesStore::new(collab_root.clone());
    let ledger_entries = store
        .read_sessions(&task)
        .ok()
        .flatten()
        .map(|s| s.codex.consults)
        .unwrap_or_default();

    // Which reviewer (`Read-ReviewerRoster`, `Select-RosterReviewer`): no roster → -Provider /
    // -Model, else the Codex config; -Provider → its entry supplies model/codex_config; -Thread →
    // the thread's reviewer, its entry supplies codex_config; otherwise the roster walk.
    let mut identity_provider = o.provider.clone();
    let mut identity_model = o.model.clone();
    let mut provider_source_override = String::new();
    let mut model_source_override = String::new();
    let mut roster_rule = String::new();
    let mut roster_entry: Option<c3_core::roster::RosterEntry> = None;
    let mut roster_skipped: Vec<(String, String, String, String)> = Vec::new();
    let mut drawn: Option<super::args::DrawnReviewer> = None;
    let mut roster_applied: Vec<String> = Vec::new();
    // (wave 26b, D12) the effective stall cut: the --stall-sec baseline, overridden by the
    // matched roster entry's stall_sec below (unless --stall-sec was given).
    let mut stall_sec = r.stall_sec;
    let mut run_warnings: Vec<String> = session_notes;
    // the warnings printed here: the run's end does not repeat them, and the start of a detached run
    // prints them itself
    let mut said_warnings: Vec<String> = Vec::new();
    // (wave 27c, D14) a CODEX_CONSULT_TEST_* / CODEX_CONSULT_NOW hook set without
    // CODEX_CONSULT_TEST_MODE=1 is IGNORED; the run names it once. build_context runs per member,
    // so each panel member's preview carries its own copy (like the plugin's per-process warning).
    let ignored_hooks_warning = c3_core::test_hooks::ignored_hooks_warning();
    if !ignored_hooks_warning.is_empty() {
        run_warnings.push(ignored_hooks_warning);
    }
    // (wave 28b, D10 / F36-5) test mode never goes unnoticed: a run that finds
    // CODEX_CONSULT_TEST_MODE=1 says so on the console (a real run with its output, a dry run with
    // its warnings) and once in warnings[]; no engine child gets the test-mode variables
    // (`engines::scrub_host_markers`).
    if let Some(w) = c3_core::test_hooks::test_mode_warning() {
        run_warnings.push(w.to_string());
    }
    // (wave 27c, D11/D12) a coordinator that parses but names no seat is SAID, not refused: a
    // roster position with no seat here warns and the run goes on; a coordinator no reviewer can
    // match warns and the ledger records `coordinator.in_roster: false`.
    if let Some(pos) = &coordinator.unresolved {
        run_warnings.push(format!(
            "CODEX_CONSULT_COORDINATOR '{pos}' names no roster position here"
        ));
    }
    // (wave 27c, D11) a coordinator no roster entry matches is SAID on the console of a real run
    // (printed in `run_live`, matching the plugin's `Write-Host`), and recorded in the ledger's
    // `coordinator.in_roster: false` — it is NOT a warning and does not appear in warnings[].
    let mut extra_config_source = if r.extra_config.is_empty() {
        String::new()
    } else {
        "-CodexConfig".to_string()
    };

    // A panel member takes its identity from the roster entry its spec names (never a walk).
    if let Some(m) = member {
        identity_provider = m.provider.clone();
        if identity_model.is_empty() {
            identity_model = m.model.clone();
        }
        engine_name = if m.engine.is_empty() {
            "codex".to_string()
        } else {
            m.engine.clone()
        };
        engine_from = "roster".into();
        provider_source_override = "roster".into();
        roster_skipped = member_skips(&m.skipped);
    }

    if roster.exists {
        if let Some(m) = member {
            // The roster entry the panel run selected for this member (`roster_rule = 'panel'`);
            // a roster that changed under the panel refuses (`codex-consult.ps1:2940`).
            roster_rule = "panel".into();
            let member_engine = engine_name.clone();
            roster_entry = roster
                .entries
                .iter()
                .find(|e| e.position as i64 == m.roster_position)
                .cloned();
            let matches = roster_entry
                .as_ref()
                .map(|e| {
                    e.provider == m.provider
                        && e.model == m.model
                        && entry_engine(e) == member_engine
                })
                .unwrap_or(false);
            if !matches {
                let suffix = if member_engine != "codex" {
                    format!(" [{member_engine}]")
                } else {
                    String::new()
                };
                return Err((
                    format!(
                        "the reviewer roster '{}' changed while the panel ran (entry {} is no longer {} {}{suffix}); this panel member was not started.",
                        roster.path, m.roster_position, m.provider, m.model
                    ),
                    1,
                ));
            }
            if let Some(e) = &roster_entry {
                if o.model.is_empty() && !e.model.is_empty() {
                    identity_model = e.model.clone();
                    model_source_override = "roster".into();
                    roster_applied.push("model".into());
                }
            }
        } else if !o.provider.is_empty() {
            roster_rule = "provider".into();
            // the background of a detached run takes the entry its start resolved
            roster_entry = match &o.drawn {
                Some(d) => Some(drawn_entry(&roster, d).map_err(|m| (m, 1))?),
                None => providers::find_roster_entry(&roster, &o.provider, &o.model).cloned(),
            };
            // a bare label means the entry of it this session's roster keeps, when there is one
            if o.model.is_empty()
                && o.drawn.is_none()
                && roster_entry
                    .as_ref()
                    .is_some_and(|e| roster.session_out(e, session_role).is_some())
            {
                let kept = roster.active_entries().find(|e| {
                    e.provider == o.provider && roster.session_out(e, session_role).is_none()
                });
                roster_entry = kept.cloned().or(roster_entry);
            }
            // (ext.c3.inactive) a direct request for an inactive reviewer fails clearly instead of
            // running it or reporting "matches no roster entry".
            if roster_entry.as_ref().is_some_and(|e| e.inactive) {
                return Err((
                    format!(
                        "reviewer '{}' is inactive (ext.c3.inactive in the roster)",
                        o.provider
                    ),
                    1,
                ));
            }
            if let Some(e) = &roster_entry {
                let ee = entry_engine(e);
                if !o.engine.is_empty() && ee != o.engine {
                    return Err((format!(
                        "-Engine {}: the roster entry {} for -Provider {} is engine {ee} (a provider label names one engine); drop -Engine, or use another label",
                        o.engine, e.position, o.provider
                    ), 1));
                }
                if o.engine.is_empty() {
                    engine_name = ee;
                    engine_from = "roster".into();
                    if e.engine_declared {
                        roster_applied.push("engine".into());
                    }
                }
                if !o.model.is_empty() {
                    // model given: nothing applied from the roster's model
                } else if !e.model.is_empty() {
                    identity_model = e.model.clone();
                    model_source_override = "roster".into();
                    roster_applied.push("model".into());
                }
                let same = roster
                    .entries
                    .iter()
                    .filter(|x| x.provider == o.provider)
                    .count();
                if o.model.is_empty() && same > 1 {
                    let shown = if !e.model.is_empty() {
                        c3_core::lineage::format_reviewer_lineage(&e.provider, &e.model, &e.engine)
                    } else {
                        format!("{} (config model)", e.provider)
                    };
                    let which = if roster.session.is_some() {
                        "the first this session's roster keeps, else the first"
                    } else {
                        "the first"
                    };
                    run_warnings.push(format!(
                        "roster: label {} names {same} entries; {which} ({shown}) is used - pass -Model for another",
                        o.provider
                    ));
                }
            }
        } else if !o.thread.trim().is_empty() {
            roster_rule = "thread".into();
            if let Some(rev) = ledger_entries
                .iter()
                .rev()
                .find(|e| e.thread.trim() == o.thread.trim())
                .map(|e| &e.reviewer)
            {
                let rev_engine = if rev.engine.is_empty() {
                    "codex".to_string()
                } else {
                    rev.engine.clone()
                };
                if !o.engine.is_empty() && rev_engine != o.engine {
                    return Err((format!(
                        "-Engine {}: thread {} belongs to engine {rev_engine} ({}); a thread never changes engine - drop -Engine, or use -Mode new",
                        o.engine, o.thread, entry_reviewer_lineage(rev)
                    ), 1));
                }
                engine_name = rev_engine;
                engine_from = "-Thread".into();
                identity_provider = rev.provider.clone();
                provider_source_override = "-Thread".into();
                if o.model.is_empty() {
                    identity_model = rev.model.clone();
                    model_source_override = "-Thread".into();
                }
            }
            roster_entry =
                providers::find_roster_entry(&roster, &identity_provider, &identity_model).cloned();
        } else {
            // (0.2.19, F08-1) an explicit --engine's endpoint flags are judged before the walk,
            // whose preflight may start an engine CLI (`--version`, `mimo models`): a refused flag
            // refuses before anything starts. Judged again below, once the engine is known (it may
            // come from the roster entry the walk picks).
            if !o.engine.is_empty() {
                if takes_direct_endpoint(&o.engine) {
                    direct_cli_endpoint(&o.engine, &o.base_url, &o.key_env)?;
                }
                http_only_flags(&o.engine, &o)?;
            }
            roster_rule = "walk".into();
            // (0.4.0) one draw per run: the background of a detached run takes the reviewer its
            // launcher drew (the availability check below still applies to it)
            let given = match o.drawn.clone() {
                Some(d) => Some(drawn_entry(&roster, &d).map_err(|m| (m, 1))?),
                None => None,
            };
            let mut lines: Vec<String> = Vec::new();
            // (0.2.16) neither the routed bare default nor the standing partner seats a reviewer of
            // the coordinator's lab on its own (a --model walk names its reviewer: the rule is off).
            let mut walk_ctx = providers::Ctx::for_consult(
                config.clone(),
                providers::read_all_task_consults_health(&collab_root),
                roster.clone(),
                launcher.clone(),
                openai_base_url.clone(),
                utc_now,
            )
            .with_coordinator_lab(crate::panel::plan::coordinator_in(
                &coordinator,
                if roster.exists {
                    &roster.entries[..]
                } else {
                    &[]
                },
            ));
            if !engine_exe_engine.is_empty() {
                walk_ctx.seed_engine_launcher(&engine_exe_engine, &engine_exe_launcher);
            }
            if given.is_none() {
                run_warnings.extend(walk_ctx.let_named_model_in(&o.model, &o.engine, &o.purpose));
                if let Some(why) = walk_ctx.roster.session_nobody(session_role, &|_| true) {
                    return Err((why, 1));
                }
            }
            // (0.2.4, D) On a non-standing purpose the bare default is ONE reviewer picked by the
            // SAME seeded routed draw a panel uses (weight = the effective budget multiplier; the
            // plugin-compat run also weighs the marks), so repeated bare consultations spread and a
            // drained/held first entry yields to another. On a standing purpose (acceptance / core-contract) it stays the
            // first available roster entry - the standing partner. No candidate -> the plain walk.
            //
            // (F06-3) A bare run must not hop reviewers within a task: when the effective mode is
            // resume/fork (never the C3 default `new`, nor a standing purpose), the reviewer is the
            // task's latest verified consult IF that entry is still eligible here (the panel gates,
            // available, not held) - its thread continues. Otherwise the draw picks and a fresh
            // thread starts (so a resume/fork of a held reviewer does not refuse for a missing
            // parent of the drawn lineage).
            let want_continue = matches!(o.mode.trim(), "resume" | "fork");
            // (0.2.19) On a standing purpose a roster that marks acceptors (`ext.c3.acceptor`) draws
            // the bare default among them (`route_acceptor_default`); resume/fork keeps the task's
            // previous reviewer as the routed path does. A roster without the mark walks as before.
            let standing = c3_core::purpose::is_standing(&o.purpose);
            let acceptors = standing && roster.active_entries().any(|e| e.acceptor);
            let prev_position: Option<i64> = if want_continue && (!standing || acceptors) {
                ledger_entries
                    .iter()
                    .rev()
                    .find(|c| {
                        !c.thread.trim().is_empty()
                            && !c.reviewer.provider_fingerprint.trim().is_empty()
                    })
                    .and_then(|c| {
                        providers::find_roster_entry(
                            &roster,
                            &c.reviewer.provider,
                            &c.reviewer.model,
                        )
                        .map(|e| e.position as i64)
                    })
            } else {
                None
            };
            let mut no_acceptor: Option<usize> = None;
            let routed = if given.is_some() {
                None
            } else if acceptors {
                let ranking = crate::router::arena::load(utc_now);
                match crate::panel::run::route_acceptor_default(
                    &walk_ctx,
                    &o,
                    utc_now,
                    &cwd,
                    prompt_estimate,
                    prev_position,
                    &ranking,
                ) {
                    crate::panel::run::AcceptorRoute::Picked {
                        entry,
                        skipped,
                        line,
                        continued,
                    } => Some((entry, skipped, line, continued)),
                    crate::panel::run::AcceptorRoute::NoneAvailable { out } => {
                        no_acceptor = Some(out);
                        None
                    }
                    crate::panel::run::AcceptorRoute::NoAcceptors => None,
                }
            } else if standing {
                None
            } else {
                crate::panel::run::route_single_default(
                    &walk_ctx,
                    &o,
                    utc_now,
                    &collab_root,
                    &cwd,
                    prompt_estimate,
                    prev_position,
                )
            };
            let e = if let Some(e) = given {
                let d = o.drawn.clone().unwrap_or_default();
                lines = d.lines;
                roster_skipped = d.skipped;
                o.mode = d.mode;
                e
            } else if let Some((e, skipped, line, continued)) = routed {
                lines.push(line);
                roster_skipped = skipped;
                // (F06-3) a resume/fork that could not continue the previous reviewer draws a new
                // one and starts a fresh thread (the drawn lineage has no parent in this task).
                if want_continue && !continued {
                    o.mode = "new".into();
                }
                e
            } else {
                let walk = walk_ctx.walk_full_ctx(
                    &o.model,
                    &o.engine,
                    o.skip_preflight,
                    prompt_estimate,
                    &o.purpose,
                    o.spend_reserve,
                );
                if !walk.error.is_empty() {
                    return Err((walk.error, 1));
                }
                if !walk.note.is_empty() {
                    lines.push(walk.note.clone());
                }
                // (0.2.19) no acceptor was available: the walk's pick stands in, said once
                if let (Some(out), Some(e), Some(id)) =
                    (no_acceptor, walk.entry.as_ref(), walk.identity.as_ref())
                {
                    lines.push(crate::panel::run::no_acceptor_line(
                        out,
                        &c3_core::lineage::format_reviewer_lineage(
                            &id.provider,
                            &id.model,
                            &entry_engine(e),
                        ),
                        e.acceptor,
                    ));
                }
                roster_skipped = walk.skipped;
                walk.entry.expect("an available walk has an entry")
            };
            for line in &lines {
                println!("{line}");
            }
            drawn = Some(super::args::DrawnReviewer {
                position: e.position as i64,
                provider: e.provider.clone(),
                model: e.model.clone(),
                engine: entry_engine(&e),
                skipped: roster_skipped.clone(),
                lines,
                mode: o.mode.clone(),
            });
            identity_provider = e.provider.clone();
            provider_source_override = "roster".into();
            engine_name = entry_engine(&e);
            if o.engine.is_empty() {
                engine_from = "roster".into();
                if e.engine_declared {
                    roster_applied.push("engine".into());
                }
            }
            if o.model.is_empty() && !e.model.is_empty() {
                identity_model = e.model.clone();
                model_source_override = "roster".into();
                roster_applied.push("model".into());
            }
            roster_entry = Some(e);
        }
        // an explicit choice travels to the background as a drawn one does
        if let (None, Some(e)) = (&drawn, &roster_entry) {
            drawn = Some(super::args::DrawnReviewer {
                position: e.position as i64,
                provider: e.provider.clone(),
                model: e.model.clone(),
                engine: entry_engine(e),
                skipped: Vec::new(),
                lines: Vec::new(),
                mode: o.mode.clone(),
            });
        }
        // (ext.c3.inactive) What is off runs in no way: not as a thread's own reviewer, not as a panel
        // member switched off while the panel ran, and not as a provider of the Codex config that
        // reaches the endpoint of a plan that is off.
        let off = match &roster_entry {
            Some(e) if e.inactive => Some(format!(
                "reviewer '{}' is inactive (ext.c3.inactive in the roster)",
                e.provider
            )),
            Some(_) => None,
            None => providers::off_in_roster(&roster, &config, &identity_provider, &engine_name),
        };
        if let Some(why) = off {
            return Err((why, 1));
        }
        // The command names a reviewer this session's roster leaves out: it runs, and says so.
        let limited = roster
            .session
            .as_ref()
            .is_some_and(|s| s.limits[session_role as usize]);
        if limited && matches!(roster_rule.as_str(), "provider" | "thread") {
            let inside = roster_entry.as_ref().is_some_and(|e| {
                roster.session_out(e, session_role).is_none()
                    && (e.model.is_empty()
                        || identity_model.is_empty()
                        || e.model == identity_model)
            });
            if !inside {
                let who = if identity_model.is_empty() {
                    identity_provider.clone()
                } else {
                    format!("{identity_provider} :: {identity_model}")
                };
                run_warnings.push(crate::roster_session::named_outside(&roster, &who));
            }
        }
        // codex_config from the entry when -CodexConfig is empty.
        if let Some(e) = &roster_entry {
            if r.extra_config.is_empty() && !e.codex_config.is_empty() {
                r.extra_config = e.codex_config.clone();
                extra_config_source = "roster".into();
                roster_applied.push("codex_config".into());
            }
        }
        // (wave 26b, D11/D12) the matched entry's own timeout_sec / stall_sec. An explicit
        // --timeout-sec / --stall-sec wins (a panel member inherits the panel run's resolution);
        // timeout_sec replaces the purpose default and continue_sec follows it.
        if let Some(e) = &roster_entry {
            if r.timeout_source == "purpose" && e.timeout_sec >= 60 {
                r.timeout_sec = e.timeout_sec;
                r.timeout_source = "roster".into();
                if !o.continue_sec_given {
                    r.continue_sec = r.timeout_sec.min(900);
                }
                roster_applied.push("timeout_sec".into());
            }
            if !r.stall_given && e.stall_sec >= 0 {
                stall_sec = e.stall_sec;
                roster_applied.push("stall_sec".into());
            }
        }
    }

    // (wave 26, D7) -Require on a single run (with -Provider): every required reviewer must be
    // available by the roster walk's verdict (stricter than a plain -Provider run: a usage limit
    // without a reset time is out) - else the run is refused before anything starts, exit 5 (a dry
    // run too).
    let mut single_required: Vec<i64> = Vec::new();
    if require_given && !(o.panel || o.panel_all) && member.is_none() {
        if !roster.exists {
            return Err((
                format!(
                    "-Require names reviewers of the roster, and there is no reviewer roster{}.",
                    if roster.disabled {
                        " (CODEX_CONSULT_ROSTER=none)"
                    } else {
                        ""
                    }
                ),
                1,
            ));
        }
        let required = crate::panel::plan::resolve_required_reviewers(
            &roster, &o.require, &o.purpose, true, false,
        );
        if !required.error.is_empty() {
            return Err((format!("{}.", required.error), 1));
        }
        if !required.positions.is_empty() {
            // (wave 2e, F11-3) the FULL roster: a plan's quota is judged over every route of the
            // plan (a usage limit on an entry that is not required still puts its plan out); only
            // the required entries are judged. (F11-2) The launcher -EngineExe resolved seeds the
            // context, as for the roster walk.
            let req_ctx = providers::Ctx::for_consult(
                config.clone(),
                providers::read_all_task_consults_health(&collab_root),
                roster.clone(),
                launcher.clone(),
                openai_base_url.clone(),
                utc_now,
            );
            if !engine_exe_engine.is_empty() {
                req_ctx.seed_engine_launcher(&engine_exe_engine, &engine_exe_launcher);
            }
            let sel = req_ctx.panel_members_of(
                Some(&required.positions),
                &providers::PanelQuery {
                    model: "",
                    engine: "",
                    purpose: &o.purpose,
                    all: true,
                    skip_preflight: false,
                    estimate_tokens: 0,
                    spend_reserve: o.spend_reserve,
                },
            );
            let out: Vec<String> = sel
                .members
                .iter()
                // an on-request entry named by -Require runs (it is not an outage); a held protected
                // entry (`reserve`) is an outage, naming the hold and --spend-reserve.
                .filter(|m| m.state != "run" && m.skip_kind != "request")
                .map(|m| providers::format_required_outage(m, utc_now))
                .collect();
            if !out.is_empty() {
                let plural = out.len() != 1;
                return Err((
                    format!(
                        "required reviewer{} not available (-Require, judged like the roster walk): {}; nothing was started - wait for {}, or run without -Require (exit 5).",
                        if plural { "s" } else { "" },
                        out.join("; "),
                        if plural { "them" } else { "it" }
                    ),
                    5,
                ));
            }
            single_required = required.positions.clone();
        }
    }

    // Finalize the engine (`codex-consult.ps1:2798`): default codex, its spec, its launcher and
    // harness. The engine launcher is the codex launcher for codex; otherwise the resolved
    // engine launcher (the `-EngineExe` seed when it bound this engine, else PATH/install).
    if engine_name.is_empty() {
        engine_name = "codex".into();
    }
    if engine_from.is_empty() {
        engine_from = "default".into();
    }
    let is_codex = engine_name == "codex";
    let spec = c3_core::lineage::engine_spec(&engine_name)
        .ok_or_else(|| (format!("unknown engine '{engine_name}'"), 1))?;
    // (M11) `--peer`/`--peers` bring federation peers into the reviewer PACK. Only the http engine
    // builds a pack; codex/agy/muse read the repository through their own tools, so the flags are
    // refused before launch — the peers of the index reach a reviewer only through a pack.
    if let Some(v) = &o.peers {
        let t = v.trim();
        if !t.is_empty() && !t.eq_ignore_ascii_case("all") {
            return Err(("-Peers accepts only 'all'".to_string(), 1));
        }
    }
    let peers_requested = !o.peer.is_empty()
        || o.peers
            .as_deref()
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
    if peers_requested && engine_name != "http" {
        return Err((
            format!(
                "-Peer/-Peers apply only to the http engine, which builds the reviewer pack; the {engine_name} engine reads the repository through its own tools, so the peers of the index reach a reviewer only through a pack."
            ),
            1,
        ));
    }
    let engine_launcher = if is_codex {
        launcher.clone()
    } else if !engine_exe_engine.is_empty() && engine_exe_engine == engine_name {
        engine_exe_launcher.clone()
    } else {
        providers::resolve_engine_launcher(&engine_name, "")
            .unwrap_or(None)
            .unwrap_or_default()
    };
    let sandbox_record = if is_codex {
        sandbox_label(&o)
    } else {
        spec.sandbox_record.to_string()
    };

    // (0.6.0, wave 29) an engine that takes a roster `auth` (claude: subscription | api-key |
    // endpoint) - the roster entry's, else the first; (wave 29b, E1) auth endpoint takes the
    // entry's endpoint
    let (engine_auth, engine_endpoint) = if spec.auth_modes.is_empty() {
        (String::new(), None)
    } else {
        let a = roster_entry
            .as_ref()
            .filter(|e| entry_engine(e) == engine_name)
            .map(|e| e.auth.clone())
            .filter(|a| spec.auth_modes.contains(&a.as_str()))
            .unwrap_or_else(|| spec.auth_modes[0].to_string());
        let ep = if a == "endpoint" {
            roster_entry.as_ref().and_then(|e| e.endpoint.clone())
        } else {
            None
        };
        (a, ep)
    };
    // (C3) mimo and qwen: auth login (the default: the CLI's own sign-in, no endpoint, no key variable)
    // or auth endpoint - explicit only: the roster entry's `"auth": "endpoint"` with its `endpoint`
    // (and the entry's billing acceptance), or - a direct run - `--base-url` with `--key-env` (both;
    // never mixed with an entry's own endpoint). The billing acceptance of a login entry is kept.
    let (engine_auth, engine_endpoint, engine_endpoint_from_roster, engine_api_billing_accepted) =
        if takes_direct_endpoint(&engine_name) {
            let entry = roster_entry
                .as_ref()
                .filter(|e| entry_engine(e) == engine_name);
            let accepted = entry.map(|e| e.api_billing_accepted).unwrap_or(false);
            if o.base_url.trim().is_empty() && o.key_env.trim().is_empty() {
                (engine_auth, engine_endpoint, entry.is_some(), accepted)
            } else if engine_endpoint.is_some() {
                return Err((
                    format!("--base-url / --key-env name the endpoint of a direct {engine_name} run; this roster entry names its own \"endpoint\" (change it there)."),
                    1,
                ));
            } else {
                let ep = direct_cli_endpoint(&engine_name, &o.base_url, &o.key_env)?;
                ("endpoint".to_string(), ep, false, false)
            }
        } else {
            (engine_auth, engine_endpoint, false, false)
        };
    // (0.3.0) The effective endpoint, flags and the qwen sign-in included, against what is off -
    // before anything is probed or started.
    if roster.exists && !is_codex {
        let host = match &engine_endpoint {
            Some(ep) => ep.host_name.clone(),
            None if engine_name == "qwen" => providers::qwen_login_host(&identity_model),
            None => String::new(),
        };
        let label = if identity_provider.is_empty() {
            &engine_name
        } else {
            &identity_provider
        };
        if let Some(why) = providers::off_endpoint(&roster, &config, label, &host) {
            return Err((why, 1));
        }
    }
    // (0.2.17, F08-1) a reading child starts no `--version` probe - neither the engine's harness
    // nor `codex --version` below: its harness is version-unknown
    let reading_child = crate::budget::in_reading_child();
    // (wave 4g, F32-1) after the auth: a claude entry's `--version` probe runs in its probe
    // environment, the one its endpoint preflight shares
    let harness = if reading_child {
        format!(
            "{} (version unknown)",
            if is_codex { "codex-cli" } else { &engine_name }
        )
    } else if is_codex {
        format!(
            "codex-cli {}",
            get_codex_version(&launcher).replace("codex-cli ", "")
        )
    } else {
        providers::engine_harness(
            &engine_name,
            &engine_launcher,
            &engine_auth,
            engine_endpoint.as_ref(),
        )
    };
    let mut identity = c3_core::lineage::resolve_reviewer_identity_auth(
        &c3_core::lineage::ReviewerIdentityQuery {
            config: &config,
            provider: &identity_provider,
            model: &identity_model,
            openai_base_url: &openai_base_url,
            engine: &engine_name,
            launcher: &engine_launcher,
            auth: &engine_auth,
            endpoint: engine_endpoint.as_ref(),
        },
    );
    if !provider_source_override.is_empty() {
        identity.provider_source = provider_source_override.clone();
    }
    if !model_source_override.is_empty() {
        identity.model_source = model_source_override.clone();
    }

    // (wave 27) The reviewer being consulted IS the coordinator's own model
    // (`Test-CoordinatorReviewer`/`Format-CoordinatorWarning`): a second opinion, not an
    // independent one. A warning, never a refusal.
    if let Some(w) = c3_core::host::coordinator_reviewer_warning_auth(
        &coordinator,
        &identity.provider,
        &identity.model,
        &engine_name,
        &c3_core::lineage::format_reviewer_lineage(
            &identity.provider,
            &identity.model,
            &engine_name,
        ),
        &engine_auth,
    ) {
        run_warnings.push(w);
    }

    // An EXPLICIT `-Provider` whose table is unusable is refused up front with the scanner's
    // reason (`Resolve-ReviewerIdentity`'s `Stop-WithError`), for a dry run too - the reviewer
    // the caller named cannot be used (`identity.error` is only set for an explicit -Provider).
    if !identity.error.is_empty() {
        return Err((identity.error.clone(), 1));
    }
    // A resolved identity is required for fork/resume (F02-1).
    if !identity.resolved && (o.mode == "fork" || o.mode == "resume") {
        return Err((
            format!(
                "provider identity could not be resolved ({}); pass -Provider and -Model explicitly, or use -Mode new",
                if identity.note.is_empty() {
                    identity.error.clone()
                } else {
                    identity.note.clone()
                }
            ),
            1,
        ));
    }
    // `-Provider` without a model that neither `-Model` nor the roster supplied.
    if !o.provider.is_empty() && identity_model.is_empty() {
        return Err((
            format!("-Provider needs -Model: the bridge cannot know which model a provider serves by default (e.g. -Provider {} -Model <model>).", o.provider),
            1,
        ));
    }

    // What a non-codex engine does not support is refused with one message each, after the
    // identity is resolved (`codex-consult.ps1:2804-2830`). The effective mode carries the agy/
    // muse default (`new`, or `resume` with a thread) so the parent walk never forks an engine.
    let mut mode = o.mode.clone();
    if !is_codex {
        if o.mode == "fork" && !spec.fork {
            return Err((
                format!("the {engine_name} engine has no fork; use -Mode resume or new."),
                1,
            ));
        }
        if !o.sandbox.is_empty() && o.sandbox != "read-only" {
            return Err((format!(
                "-Sandbox {} is refused for the {engine_name} engine: consultations are read-only there ({}).",
                o.sandbox, spec.read_only_note
            ), 1));
        }
        if o.codex_config.iter().any(|c| !c.trim().is_empty()) {
            return Err((format!(
                "-CodexConfig does not apply to the {engine_name} engine (it configures codex exec).",
            ), 1));
        }
        if !r.transport_override.is_empty()
            && !spec.transports.contains(&r.transport_override.as_str())
        {
            return Err((format!(
                "-SchemaTransport {} is refused for the {engine_name} engine: it takes {} (native = the schema is passed as {}).",
                r.transport_override, spec.transports.join(" or "), spec.schema_flag
            ), 1));
        }
        if o.mode.is_empty() {
            mode = if !o.thread.trim().is_empty() {
                "resume".to_string()
            } else {
                spec.default_mode.to_string()
            };
        }
    } else if !r.transport_override.is_empty()
        && !spec.transports.contains(&r.transport_override.as_str())
    {
        return Err((format!(
            "-SchemaTransport {} is for the agy, muse and claude engines; codex takes output-schema or prompt-only.",
            r.transport_override
        ), 1));
    }
    // -MaxModelSteps: only an engine with a model-step cap (muse, D9); a panel member of another
    // engine drops it (the panel passes it to every member; the members whose engine has a cap
    // use it - the plugin's `if ($panelMember) { $MaxModelSteps = 0 }`).
    if o.max_model_steps > 0 && spec.steps_flag.is_empty() {
        if member.is_some() {
            o.max_model_steps = 0;
        } else {
            return Err((format!(
                "-MaxModelSteps is for an engine with a model-step cap (muse --max-model-steps, claude --max-turns); the {engine_name} engine has none.",
            ), 1));
        }
    }

    // (M7b-b) --key-env / --base-url configure the http engine only; on an http run --base-url
    // must be https:// and the reviewer needs a provider label (from -Provider or the roster).
    // (C3) a direct mimo or qwen run names its endpoint with --key-env / --base-url too (taken above).
    http_only_flags(&engine_name, &o)?;
    if engine_name == "http" {
        // (S3) `--key-env` / `--base-url` are validated with the same S1/S2 rules the roster
        // parser uses: the base URL is parsed strictly and the key may go only to the host it
        // belongs to. A roster-matched seat's config is already validated at load, so these
        // checks bind the direct-run flags (and their defaults). Refused in the pre-launch style.
        if !o.key_env.trim().is_empty() {
            // (S6) The same check the roster parser uses, with the same message that never echoes
            // the value (it may itself be a pasted key).
            c3_core::roster_ext::check_key_env_name(o.key_env.trim())
                .map_err(|why| (format!("--key-env: {why}"), 1))?;
        }
        let base_url = if o.base_url.trim().is_empty() {
            c3_core::roster_ext::DEFAULT_BASE_URL.to_string()
        } else {
            o.base_url.trim().to_string()
        };
        let key_env = if o.key_env.trim().is_empty() {
            c3_core::roster_ext::DEFAULT_KEY_ENV.to_string()
        } else {
            o.key_env.trim().to_string()
        };
        let host = c3_core::roster_ext::parse_base_url(&base_url)
            .map_err(|why| (format!("--base-url: {why}."), 1))?;
        // The proxy auth mode (`C3_HTTP_AUTH_PROXY` lists this host) sends no key at all, so there
        // is nothing to bind; every other host keeps the S1 binding unchanged.
        if !crate::http_engine::host_uses_proxy_auth(&host, &crate::http_engine::proxy_auth_hosts())
        {
            c3_core::roster_ext::check_key_host(&key_env, &host)
                .map_err(|why| (format!("{why}."), 1))?;
        }
        if o.pack_budget != -1
            && (o.pack_budget < 0 || o.pack_budget > c3_core::roster_ext::MAX_PACK_TOKENS)
        {
            return Err((
                format!(
                    "--pack-budget must be an integer from 0 to {} (0 = no periphery; got {}).",
                    c3_core::roster_ext::MAX_PACK_TOKENS,
                    o.pack_budget
                ),
                1,
            ));
        }
        if identity.provider.trim().is_empty() {
            return Err((
                "the http engine needs -Provider <label> (e.g. -Provider openrouter -Model openai/gpt-5), or an ext.c3.reviewers roster entry.".to_string(),
                1,
            ));
        }
    }
    // -EngineExe bound to one engine (D3): a run of another non-codex engine is refused.
    if !engine_exe_engine.is_empty() && !is_codex && engine_exe_engine != engine_name {
        return Err((format!(
            "-EngineExe names the {engine_exe_engine} launcher, but this run's engine is {engine_name} (from {engine_from}); pass -Engine {engine_name} with -EngineExe.",
        ), 1));
    }
    // The engine launch invariant (muse billing guard, D4): never bypassed by -SkipPreflight,
    // refused for a dry run too (nothing started).
    if engine_name == "muse" {
        let block = providers::get_muse_launch_block();
        if !block.is_empty() {
            return Err((
                format!("the {engine_name} engine is refused: {block}; nothing was started."),
                1,
            ));
        }
    }
    // (0.6.0, wave 29, item 8) a claude model outside the engine's table is refused (auth endpoint:
    // the provider's own id, never an Anthropic one - E11); an alias warns that it floats
    if engine_name == "claude" && identity.model_source != "unknown" {
        let mp = c3_core::claude::model_problem(&identity.model, &engine_auth);
        if !mp.is_empty() {
            return Err((
                format!(
                    "the claude model '{}' {mp}; nothing was started.",
                    identity.model
                ),
                1,
            ));
        }
        if engine_auth != "endpoint" && c3_core::claude::is_alias(&identity.model) {
            run_warnings.push(format!(
                "claude model {} is an alias: the alias floats; each thread is pinned to the id it resolves to (engine_run.model_resolved)",
                identity.model
            ));
        }
    }

    // (C3) mimo auth login: the provider - the roster entry's `ext.c3.login_provider`, else the one
    // signed-in Token Plan provider `mimo models` lists (once per process; never on a dry run, which
    // starts nothing, and never in a reading child, which starts no mimo process and makes no
    // sign-in link). Several refuse before anything is started, naming the roster key; none, a
    // busy home or a failed listing leave it to the engine (which refuses a missing sign-in as an
    // `auth` failure with the sign-in step).
    let engine_login_provider = if engine_name == "mimo" && engine_endpoint.is_none() {
        let named = roster_entry
            .as_ref()
            .filter(|e| entry_engine(e) == engine_name)
            .map(|e| e.login_provider.clone())
            .unwrap_or_default();
        if !named.is_empty()
            || o.dry_run
            || engine_launcher.is_empty()
            || crate::budget::in_reading_child()
        {
            named
        } else {
            match crate::engines::mimo::mimo_resolve_login_provider(
                "",
                &engine_launcher,
                std::time::Duration::from_secs(30),
            ) {
                Ok(p) => p,
                Err((class, why)) if class == "capability" => {
                    return Err((
                        format!("{}; nothing was started.", why.trim_end_matches('.')),
                        1,
                    ))
                }
                Err(_) => String::new(),
            }
        }
    } else {
        String::new()
    };

    // (C3) mimo: the billing guard (auth endpoint: the Token Plan host; auth login: a Token Plan
    // provider of the sign-in - else a roster entry that accepted per-token billing; a provider not
    // known yet is checked by the engine once discovered) and the model id shape, refused before
    // anything is started (a dry run too)
    if engine_name == "mimo" {
        let why = match engine_endpoint.as_ref() {
            Some(ep) => c3_core::mimo::billing_problem(
                &ep.host_name,
                engine_api_billing_accepted,
                engine_endpoint_from_roster,
            ),
            None if engine_login_provider.is_empty() => String::new(),
            None => c3_core::mimo::login_billing_problem(
                &engine_login_provider,
                engine_api_billing_accepted,
                engine_endpoint_from_roster,
            ),
        };
        if !why.is_empty() {
            return Err((
                format!("{}; nothing was started.", why.trim_end_matches('.')),
                1,
            ));
        }
        let mp = c3_core::mimo::model_problem(&identity.model);
        if identity.model_source != "unknown" && !mp.is_empty() {
            return Err((format!("the mimo model {mp}; nothing was started."), 1));
        }
    }
    // (C3) qwen: the model id shape and the billing guard (auth endpoint: a plan host of the
    // installed presets - else a roster entry that accepted per-token billing; auth login: the
    // user's settings read through the visitor - never on a dry run or in a reading child, and a
    // file that cannot be read is left to the engine, which refuses it as an `auth` failure with
    // the user's step), refused before anything is started
    if engine_name == "qwen" {
        let mp = c3_core::qwen::model_problem(&identity.model);
        if identity.model_source != "unknown" && !mp.is_empty() {
            return Err((format!("the qwen model {mp}; nothing was started."), 1));
        }
        // the login mode's version gate, on the version the harness probe above read
        let version = harness.trim_start_matches("qwen ");
        let version_why = if engine_endpoint.is_none() && !version.starts_with('(') {
            c3_core::qwen::login_version_problem(version)
        } else {
            String::new()
        };
        let why = match engine_endpoint.as_ref() {
            _ if !version_why.is_empty() => version_why,
            Some(ep) => c3_core::qwen::billing_problem(
                &ep.host_name,
                engine_api_billing_accepted,
                engine_endpoint_from_roster,
            ),
            None if o.dry_run || crate::budget::in_reading_child() => String::new(),
            None => crate::engines::qwen::qwen_user_settings_path()
                .and_then(|p| crate::engines::qwen::read_user_sign_in(&p))
                .ok()
                .map(|s| {
                    c3_core::qwen::login_problem(
                        &s,
                        &identity.model,
                        engine_api_billing_accepted,
                        engine_endpoint_from_roster,
                    )
                })
                .unwrap_or_default(),
        };
        if !why.is_empty() {
            return Err((
                format!("{}; nothing was started.", why.trim_end_matches('.')),
                1,
            ));
        }
    }

    // Preflight (M2c: credentials only, no recorded endpoint-health/24h block). openai runs
    // `codex login status`; a non-openai provider's credential check is deferred (its
    // preflight is left unevaluated and never refuses). `-SkipPreflight` bypasses the check.
    let (preflight, mut preflight_refusal, preflight_warning, mut preflight_label) =
        if o.skip_preflight {
            // The check is skipped, but an active quota record still earns a warning (the plugin's
            // `Format-QuotaWarning`), printed before launch and recorded in the ledger.
            let warning = if identity.resolved {
                let consults = providers::read_all_task_consults_health(&collab_root);
                let health =
                    c3_core::health::endpoint_health(&consults, &identity.fingerprint, utc_now);
                format_quota_warning(&identity, &health)
            } else {
                String::new()
            };
            (
                "skipped".to_string(),
                None,
                warning,
                "skipped (-SkipPreflight)".to_string(),
            )
        } else {
            let anon = roster_entry
                .as_ref()
                .map(|e| e.auth == "none")
                .unwrap_or(false);
            let plan_check = roster_entry.as_ref().map(|e| PlanCheck {
                roster: &roster,
                entry: e,
                codex_launcher: &launcher,
                openai_base_url: &openai_base_url,
            });
            let (p, refusal, label, probe_warning) = resolve_preflight(
                &identity,
                &engine_launcher,
                &config,
                &collab_root,
                anon,
                plan_check,
            );
            // (D4) a skipped launcher probe warns (deduped), in both the dry-run preview and the
            // real run's ledger warnings[].
            if let Some(w) = probe_warning {
                if !run_warnings.contains(&w) {
                    run_warnings.push(w);
                }
            }
            (p, refusal, String::new(), label)
        };

    // (0.2.4, reviewer-protection, F06-2/F07-2) ANY resolved PROTECTED reviewer held by its reserve,
    // on a non-standing purpose, is refused before launch (same exit 1 / "nothing was started" shape
    // as the other preflight refusals) - however it was pinned: an explicit --provider/--model, a
    // --thread, or a --mode resume/fork of its thread, AND even with --skip-preflight (the hold is a
    // budget protection, not a credential check). Only --spend-reserve and the standing purposes
    // (acceptance / core-contract) lift it. The walk / routed bare default never lands here (it
    // already skips held entries), so this never fires on an auto-selected reviewer. The windows are
    // read live (a real run is always live), matching the panel draw and router explain (F07-3).
    if preflight_refusal.is_none()
        && member.is_none()
        && !o.spend_reserve
        && !c3_core::purpose::is_standing(&o.purpose)
    {
        // A panel member was already seated by the parent (which applied the hold / --spend-reserve);
        // it is never re-litigated here.
        if let Some(e) = &roster_entry {
            if e.reserve_percent > 0 {
                // (0.2.16, F06-1) a child's dry run reads the cached windows only
                let network = !crate::budget::in_reading_child();
                if let Some(note) = crate::budget::entry_reserve_hold(&roster, e, utc_now, network)
                {
                    let refusal = format!(
                        "{} is held: {note}; it is kept for acceptance and core-contract; nothing was started. Run with --spend-reserve to spend its reserve, or choose another reviewer (e.g. --provider meta / --provider grok).",
                        c3_core::lineage::format_reviewer_lineage(
                            &e.provider,
                            &e.model,
                            &entry_engine(e)
                        )
                    );
                    preflight_refusal = Some((refusal, 1));
                    preflight_label = "held (protected reserve)".into();
                }
            }
        }
    }

    // (0.6.0, wave 29) the claude provider_config fields known only after the preflight - auth_method
    // and api_provider as `claude auth status` reported them (null when it did not run)
    if engine_name == "claude" && engine_auth != "endpoint" {
        if let Some(info) =
            crate::engines::claude_auth::sign_in_info(&engine_launcher, &engine_auth)
        {
            if let Some(pc) = identity.provider_config.as_object_mut() {
                let v = |s: &str| {
                    if s.is_empty() {
                        serde_json::Value::Null
                    } else {
                        serde_json::Value::String(s.to_string())
                    }
                };
                pc.insert("auth_method".into(), v(&info.auth_method));
                pc.insert("api_provider".into(), v(&info.api_provider));
            }
        }
    }
    // (wave 29, item 2) claude: its transcripts must not land in the repository under review
    if engine_name == "claude" {
        let lp =
            crate::engines::claude_auth::launch_problem(&repo_root, &engine_launcher, &engine_auth);
        if !lp.is_empty() {
            if !o.dry_run {
                return Err((
                    format!("the claude engine is refused: {lp}; nothing was started."),
                    1,
                ));
            }
            run_warnings.push(format!("a real run is refused: {lp}"));
        }
    }

    // When a `-Thread` run's endpoint is unavailable, name the reviewer a new thread would get
    // (`codex-consult.ps1:2910`).
    if roster_rule == "thread" {
        if let Some((refusal, code)) = preflight_refusal.take() {
            let alt = providers::Ctx::for_consult(
                config.clone(),
                providers::read_all_task_consults_health(&collab_root),
                roster.clone(),
                launcher.clone(),
                openai_base_url.clone(),
                utc_now,
            )
            .walk_full("", "", false);
            let hint = if let Some(aid) = &alt.identity {
                format!(
                    "; to continue with another reviewer, start a new thread: -Mode new; the roster would select {}",
                    c3_core::lineage::format_reviewer_lineage(&aid.provider, &aid.model, &aid.engine)
                )
            } else {
                "; the roster has no available reviewer for a new thread either".to_string()
            };
            preflight_refusal = Some((format!("{refusal}{hint}"), code));
            preflight_label.push_str(&hint);
        }
    }

    let effort = effort_plan(
        &identity,
        effort_requested(&o, &r).as_str(),
        &o.native_effort,
    );
    // An effort-vocabulary refusal is a real error only for a RESOLVED identity (an undeclared
    // host, F02-4). When the identity itself is unresolved (a bad config, an unusable provider
    // table), the identity/preflight refusal — or, on a dry run, the rendered plan — must
    // surface instead of the effort error (which would just report the unknown host). The
    // plugin plans effort only after the identity is confirmed usable.
    if !effort.error.is_empty() && identity.resolved {
        return Err((effort.error, 1));
    }
    // neither the command nor the roster named a stall cut: the default follows the effort sent
    if !r.stall_given && !roster_applied.iter().any(|k| k == "stall_sec") {
        stall_sec = stall_for_effort(stall_sec, effort.sent.as_deref());
    }
    if !o.native_effort.is_empty() && effort.sent.is_none() {
        run_warnings.push(format!("no effort is sent: {}", effort.basis));
    }
    let transport = resolve_transport(&identity, &r);

    // Peak window (evaluated once now — the early check). A malformed schedule refuses (naming
    // the variable and the bad token); `-OffPeakOnly` refuses with no schedule or inside the
    // window. The status that the LEDGER records is re-evaluated right before launch
    // (`run_live`), which may cross a window boundary. `peakProvider` is the resolved provider,
    // or `""` when the identity is unresolved.
    let peak_provider = if identity.provider_source.is_empty() {
        String::new()
    } else {
        identity.provider.clone()
    };
    let peak = c3_core::peak::peak_status_now(&peak_provider, 0);
    if !peak.error.is_empty() {
        return Err((peak.error, 1));
    }
    if o.off_peak_only {
        if peak_provider.is_empty() {
            return Err((format!(
                "no schedule for provider unknown (the reviewer identity is unresolved: {}); -OffPeakOnly needs a known provider and its CODEX_CONSULT_PEAK_<PROVIDER>.",
                identity.note
            ), 1));
        }
        if peak.peak.is_none() {
            return Err((
                format!(
                    "no schedule for provider {peak_provider}; -OffPeakOnly needs {}.",
                    peak.variable
                ),
                1,
            ));
        }
        if peak.peak == Some(true) {
            return Err((format!(
                "-OffPeakOnly: {peak_provider} is inside its peak window ({}; now {}); nothing was started.",
                peak.schedule, peak.local
            ), 1));
        }
    }
    let (peak_warning, peak_label) = peak_display(&peak_provider, &peak);

    // Parent-thread walk (`Select-ParentThread`): validate `-Thread` against this task's ledger
    // by lineage + provenance, or resolve the automatic parent (the newest verified thread of
    // this lineage) for `-Mode fork|resume`. A refusal here happens before the lock (nothing
    // started). `-Thread needs -Mode fork or resume` is already refused in `args::validate`.
    let parent = match select_parent_thread(&ledger_entries, &identity, &mode, &o.thread) {
        Ok(p) => p,
        Err(refusal) => return Err((refusal, 1)),
    };
    let mut effective_mode = parent.mode.clone();
    let mut parent_thread = parent.parent_thread.clone();
    let parent_note = parent.note.clone();
    // (wave 26b, D16) the reviewer's context window (its roster entry's context_tokens; 0 = none).
    let context_tokens = roster_entry.as_ref().map(|e| e.context_tokens).unwrap_or(0);
    // (wave 28b, D15) the window reaches the ENGINE: a codex reviewer with a roster context_tokens n
    // gets `-c model_context_window=<n>` and `-c model_auto_compact_token_limit=<floor 0.8 n>` on
    // every turn - unless `-CodexConfig` or the entry's `codex_config` already sets that key (the
    // operator's value wins). The ledger records `context_window` {tokens, auto_compact_limit, items}
    // (null without one); agy and muse take no such option.
    let (context_config, context_window) =
        context_window_config(context_tokens, is_codex, &r.extra_config);

    let nn_n = store.next_numbers(&task).map_err(|e| (e.to_string(), 1))?;
    let (mut nn, mut consult_n) = (nn_n.nn, nn_n.n);
    // A panel member takes its numbers from its spec, not the disk (the panel run reserved them
    // up front); `next_numbers` still ran above to refuse an unusable store.
    if let Some(m) = member {
        nn = m.nn as u32;
        consult_n = m.n;
    }

    let reply_name = if o.reply_name.is_empty() {
        "reply".to_string()
    } else {
        o.reply_name.clone()
    };
    let handoffs_dir = collab_root.join(task.as_str()).join("handoffs");
    // The handoff file prefix is the engine's (`capabilities(kind).file_prefix` / the spec).
    let file_prefix = spec.prefix;
    let stem = format!("{:02}-{}-{}", nn, file_prefix, reply_name);
    let reply_path = handoffs_dir.join(format!("{stem}.md"));
    let reply_json_path = handoffs_dir.join(format!("{stem}.reply.json"));
    let events_path = handoffs_dir.join(format!("{stem}.events.jsonl"));
    // The `-o` last-message file and the stderr sidecar are system-temp files named exactly
    // like the plugin (`<temp>/codex-consult-last-<guidN>.md` / `-stderr-<guidN>.txt`), not
    // handoff files: they are transient and removed after the run.
    let tmp_id = uuid::Uuid::new_v4().simple().to_string();
    let tmp_root = std::env::temp_dir();
    let last_msg_path = tmp_root.join(format!("codex-consult-last-{tmp_id}.md"));
    let stderr_path = tmp_root.join(format!("codex-consult-stderr-{tmp_id}.txt"));
    // muse takes its prompt through `--prompt-file` (D1): a temp file named exactly like the
    // plugin (`<temp>/codex-consult-prompt-<guidN>.txt`); other engines read stdin.
    let prompt_file: Option<PathBuf> = if spec.prompt_by_file {
        Some(tmp_root.join(format!("codex-consult-prompt-{tmp_id}.txt")))
    } else {
        None
    };

    // Brief ref (repo-relative) + existence check. (0.2.5 D1, F10-3 / F11-4) A brief the live tree
    // does not hold is decided once the run's throwaway worktree is planned (below): accepted when
    // the staging will materialise it from a revision, refused otherwise.
    let mut brief_ref = String::new();
    let mut brief_path = None;
    let mut brief_missing_live = false;
    if !o.brief.is_empty() {
        let bp = if Path::new(&o.brief).is_absolute() {
            PathBuf::from(&o.brief)
        } else {
            cwd.join(&o.brief)
        };
        brief_missing_live = !bp.is_file();
        brief_ref =
            c3_core::paths::repo_relative(&repo_root, &bp).unwrap_or_else(|| o.brief.clone());
        // (F11-4) an in-repo reference with `..` (`sub/../brief.md`) is normalised to the same
        // file's plain repo-relative path, so a worktree-isolated reviewer gets it staged.
        brief_ref = crate::engines::worktree::normalized_brief_ref(&repo_root, &bp, &brief_ref);
        brief_path = Some(bp);
    }

    // (B1) The throwaway worktree this run's reviewer reads: `--rev` (a revision git does not know
    // refuses here, nothing started) or the engine's own isolation. (R5, F19-1) Under `--rev` the http engine builds its
    // pack from that worktree - never from the live tree.
    let mut isolation = super::reviewed::plan_isolation(
        &repo_root,
        &engine_name,
        &o.purpose,
        &o.rev,
        spec.worktree_isolated,
    )
    .map_err(|m| (m, 1))?;

    // (0.2.5 D1, F10-3 / F11-4) a brief committed at the reviewed revision need not exist in the
    // live tree when the run reads a throwaway worktree: the staging materialises it from that
    // revision (the worktree's own first, else HEAD - `brief_bytes`' order), and the handoff says
    // so. Without a throwaway worktree, or committed nowhere, it is the refusal it always was.
    // (0.2.5 R8, F51-2) The plan-time hash and source below are provisional: once the worktree is
    // staged, the record names the bytes the staging actually wrote (`prepare_review_inputs`).
    let brief_committed: Option<(String, Vec<u8>)> = if brief_missing_live {
        match isolation.as_ref().and_then(|iso| {
            crate::engines::worktree::committed_brief(&repo_root, &brief_ref, iso.checkout())
        }) {
            Some(c) => Some(c),
            None => {
                return Err((
                    format!(
                        "brief '{}' not found (this script never writes briefs; write it first).",
                        o.brief
                    ),
                    1,
                ))
            }
        }
    } else {
        None
    };
    let brief_from_revision: Option<String> = brief_committed.as_ref().map(|(rev, _)| rev.clone());
    let brief_sha = match &brief_committed {
        Some((_, bytes)) => c3_core::sha256_hex(bytes),
        None => brief_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| c3_core::sha256_hex(&b))
            .unwrap_or_default(),
    };

    // (A1) a reviewer in a throwaway worktree (of HEAD, or of `--rev`) reads the brief at its
    // repo-relative path IN that worktree: when the brief is neither committed at that revision nor
    // stageable into the worktree, the seat is refused before anything starts - a preflight-class
    // refusal, so a panel re-seats it - instead of a paid seat answering "the brief is missing".
    // Applies with -SkipPreflight too: this is not an availability guess, the reviewer cannot read
    // its brief.
    if let Some(iso) = &isolation {
        if preflight_refusal.is_none() {
            if let Some(msg) = crate::engines::worktree::isolated_brief_refusal(
                &repo_root,
                &engine_name,
                &brief_ref,
                brief_path.as_deref(),
                iso.checkout(),
                &iso.label(),
            ) {
                preflight_label = format!("a real run is refused - {msg}");
                preflight_refusal = Some((msg, 1));
            }
        }
    }

    // (wave 26b, D16 b) a single run's explicit reviewer (-Provider / -Thread) whose context
    // window the new prompt alone would fill beyond 80% is refused before anything starts (a
    // roster walk skips it instead; a panel member is skipped at selection).
    if member.is_none() && roster_rule != "walk" && context_tokens > 0 {
        if let Some(e) = &roster_entry {
            if (prompt_estimate as f64) > 0.8 * context_tokens as f64 {
                return Err((
                    format!(
                        "brief too large for this reviewer's context (est. {prompt_estimate} of {context_tokens} tokens) - roster entry #{}; nothing was started (a shorter brief, or another reviewer).",
                        e.position
                    ),
                    1,
                ));
            }
        }
    }
    // (wave 26b, D16) the fork/resume -> new fallback when the continued thread's last context
    // plus this prompt would exceed 80% of the reviewer's context window.
    let mut mode_fallback: Option<c3_core::ledger::ModeFallback> = None;
    let mut prev_reply_line = String::new();
    if context_tokens > 0
        && (effective_mode == "fork" || effective_mode == "resume")
        && !parent_thread.is_empty()
    {
        let parent_entry = ledger_entries.iter().rfind(|e| e.thread == parent_thread);
        let prior_tokens = parent_entry
            .and_then(|e| e.usage.as_ref())
            .map(|u| u.input_tokens)
            .unwrap_or(0);
        if (prior_tokens + prompt_estimate) as f64 > 0.8 * context_tokens as f64 {
            let reason = format!(
                "the {effective_mode} thread {parent_thread} last carried {prior_tokens} tokens; with this prompt (est. {prompt_estimate}) that exceeds 80% of the reviewer's context window ({context_tokens} tokens)"
            );
            println!("codex-consult: mode {effective_mode} -> new: {reason}");
            let prev_reply = parent_entry
                .map(|e| e.reply.clone())
                .filter(|s| !s.is_empty())
                .map(|reply| {
                    format!(
                        "{}/{}/{}",
                        o.collab_dir.trim_end_matches(['/', '\\']),
                        task.as_str(),
                        reply
                    )
                    .replace('\\', "/")
                })
                .unwrap_or_default();
            if !prev_reply.is_empty() {
                prev_reply_line = format!(
                    "Your previous reply in this task is `{prev_reply}`: this consultation starts a new thread because the previous one is too large for your context window - re-read that reply if you need your earlier review."
                );
            }
            mode_fallback = Some(c3_core::ledger::ModeFallback {
                from: effective_mode.clone(),
                to: "new".into(),
                reason,
                extra: Default::default(),
            });
            effective_mode = "new".into();
            parent_thread = String::new();
        }
    }
    // (wave 26b, D16) the context-window line the reviewer is told, right after the ask.
    let context_line = if context_tokens > 0 {
        format!("Your context window is {context_tokens} tokens: read only what the brief points to; prefer targeted reads.")
    } else {
        String::new()
    };
    // (B1) `--rev` continuing a thread recorded on another revision: said before the run (the
    // reviewer's earlier context describes other code).
    if let Some(iso) = isolation.as_ref().filter(|i| i.is_rev()) {
        let parent_entry = ledger_entries.iter().rfind(|e| e.thread == parent_thread);
        if let Some(w) = super::reviewed::resume_revision_warning(
            &effective_mode,
            &parent_thread,
            parent_entry,
            &iso.sha,
            &iso.rev,
        ) {
            if !o.dry_run && !o.detach {
                println!("WARNING: {}", super::flags::flags(&w));
                said_warnings.push(w.clone());
            }
            run_warnings.push(w);
        }
    }
    // (0.4.0) Claude Code looks for a session under the directory it was made in: a thread that ran in
    // the live checkout (before 0.4.0 all but a diff-review and an acceptance did) is not found from a
    // throwaway worktree, so the run starts a new one and says why.
    if isolation.is_some()
        && engine_name == "claude"
        && (effective_mode == "fork" || effective_mode == "resume")
        && !parent_thread.is_empty()
    {
        let at = ledger_entries
            .iter()
            .rfind(|e| e.thread == parent_thread)
            .and_then(|e| e.extra.get("worktree"))
            .and_then(|w| w.get("path"))
            .and_then(|p| p.as_str())
            .unwrap_or_default();
        if at.is_empty() {
            let reason = format!(
                "the thread {parent_thread} ran in the live checkout, where this reviewer no longer runs: Claude Code does not find it from a throwaway worktree"
            );
            println!("codex-consult: mode {effective_mode} -> new: {reason}");
            mode_fallback = Some(c3_core::ledger::ModeFallback {
                from: effective_mode.clone(),
                to: "new".into(),
                reason,
                extra: Default::default(),
            });
            effective_mode = "new".into();
            parent_thread = String::new();
        }
    }
    // (0.2.5 D7) A run that RESUMES a thread of a worktree-isolated engine (kimi, agy; a panel
    // member too) makes its throwaway worktree at the path of the parent run's worktree: such an
    // engine binds its session to the directory it was made in (kimi refuses a session "created
    // under a different directory"). A path of another shape is not used (a fresh path and a run
    // warning); a parent without a recorded path gets a fresh path as before. Whether the path is
    // free is decided when the worktree is made (a taken path refuses the seat before launch).
    // `--mode new` (and the resume -> new fallback above) is unchanged; of these engines only claude forks.
    if let Some(iso) = isolation.as_mut() {
        // (0.4.0) a claude fork reads its parent's session the same way
        let continues =
            effective_mode == "resume" || (engine_name == "claude" && effective_mode == "fork");
        if spec.worktree_isolated && continues && !parent_thread.is_empty() {
            let parent_entry = ledger_entries.iter().rfind(|e| e.thread == parent_thread);
            if let Some(w) =
                super::reviewed::plan_resume_worktree(iso, &parent_thread, parent_entry)
            {
                if !o.dry_run && !o.detach {
                    println!("WARNING: {}", super::flags::flags(&w));
                    said_warnings.push(w.clone());
                }
                run_warnings.push(w);
            }
        }
    }
    // (B1) `--diff <range>`: every revision it names must be a commit git knows (refused here,
    // nothing started); the patch is planned next to the brief and named in the prompt, and written
    // by `run_live` before the first turn.
    // (0.4.0) A brief (or ask) names a range, no `--diff` is given and the reviewer has no shell: the
    // patch of that range is attached, said in one line. A range git does not know, or one that holds
    // no change, is only warned of below.
    let mut not_attached = false;
    if !c3_core::spelling::plugin() {
        let scan = brief_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        let texts = [scan.as_str(), o.prompt.as_str()];
        if let Some(range) = super::reviewed::range_to_attach(&engine_name, &o.diff, &texts) {
            if let Ok(spec) = super::reviewed::check_diff_spec(&repo_root, &range) {
                if super::revision::range_stat(&repo_root, &range).files > 0 {
                    // nobody asked for this patch: one that would be empty is only said
                    match super::reviewed::check_patch_not_empty(
                        &repo_root,
                        &collab_root,
                        &spec,
                        &range,
                        false,
                    ) {
                        Ok(_) => {
                            println!(
                                "diff        : {range} is attached as a patch file: the brief names it and the {engine_name} reviewer has no shell to run git"
                            );
                            o.diff = range;
                        }
                        Err(why) => {
                            let why = why.trim_start_matches(&format!("-Diff '{range}': "));
                            let w = format!(
                                "the range {range} the brief names is not attached as a patch: {}",
                                why.trim_end_matches("; nothing was started.")
                            );
                            if !o.dry_run && !o.detach {
                                println!("WARNING: {}", super::flags::flags(&w));
                                said_warnings.push(w.clone());
                            }
                            run_warnings.push(w);
                            not_attached = true;
                        }
                    }
                }
            }
        }
    }
    let diff_plan = if o.diff.is_empty() {
        None
    } else {
        let spec = super::reviewed::check_diff_spec(&repo_root, &o.diff).map_err(|m| (m, 1))?;
        let undecided = super::reviewed::check_patch_not_empty(
            &repo_root,
            &collab_root,
            &spec,
            &o.diff,
            o.diff_untracked,
        )
        .map_err(|m| (m, 1))?;
        if let Some(w) = undecided {
            if !o.dry_run && !o.detach {
                println!("WARNING: {}", super::flags::flags(&w));
                said_warnings.push(w.clone());
            }
            run_warnings.push(w);
        }
        // (R5, F19-3) a panel member names a patch without a conventional brief after the panel's
        // first number, so members that render the same bytes share one file
        let stem_nn = member
            .map(|m| {
                m.sibling_nns
                    .iter()
                    .copied()
                    .chain(std::iter::once(m.nn))
                    .filter(|n| *n > 0)
                    .min()
                    .unwrap_or(m.nn) as u32
            })
            .unwrap_or(nn);
        let mut d = super::reviewed::plan_diff(
            &repo_root,
            &handoffs_dir,
            brief_path.as_deref(),
            stem_nn,
            &r.brief_prefix,
            &o.diff,
        );
        // (0.2.5 R8) a one-revision patch holds the tracked changes only unless `--diff-untracked`
        d.include_untracked = o.diff_untracked;
        Some(d)
    };
    let diff_line = diff_plan
        .as_ref()
        .map(super::reviewed::diff_prompt_line)
        .unwrap_or_default();
    // (B1) a brief (or ask) that names a git range, given to an engine without a shell and without
    // `--diff`: the reviewer cannot run `git diff` - a warning before the run.
    {
        let brief_scan = brief_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        if let Some(w) = super::reviewed::range_without_shell_warning(
            &engine_name,
            &o.diff,
            &[&brief_scan, &o.prompt],
        )
        .filter(|_| !not_attached)
        {
            if !o.dry_run && !o.detach {
                println!("WARNING: {}", super::flags::flags(&w));
                said_warnings.push(w.clone());
            }
            run_warnings.push(w);
        }
    }

    // -Artifact: resolve each path (absolute, or relative to the cwd / repo root), refuse a
    // missing one (`Resolve-ArtifactPaths`; a review cannot be bound to a file that is not
    // there), and hash it now (`Get-ArtifactHashes`). The after-run rehash reads `full` (never
    // a lookup by name, so case-distinct paths stay two files).
    let artifacts = match resolve_artifacts(&o.artifacts, &cwd, &repo_root) {
        Ok(a) => a,
        Err(msg) => return Err((msg, 1)),
    };
    // A reviewer in a throwaway worktree sees the artifacts the revision holds; the others are
    // copied in when it is made, and one outside the repository cannot be.
    let mut artifact_rels: Vec<String> = Vec::new();
    if isolation.is_some() {
        for a in &artifacts {
            match super::reviewed::artifact_rel(&a.path, &cwd, &repo_root) {
                Some(rel) => artifact_rels.push(rel),
                None => {
                    let w = format!(
                        "artifact '{}' lies outside the repository: the reviewer works in a throwaway worktree and may not be able to read it",
                        a.path
                    );
                    if !o.dry_run && !o.detach {
                        println!("WARNING: {}", super::flags::flags(&w));
                        said_warnings.push(w.clone());
                    }
                    run_warnings.push(w);
                }
            }
        }
    }

    // The reply schema path (shipped with the tool; in prompt-only its text is inlined).
    let schema_path = if r.raw { None } else { schema_file(&repo_root) };
    let schema_text = if transport.transport == "prompt-only" {
        // The embedded schema, trimmed and normalised to CRLF exactly as the plugin inlines
        // its on-disk file (`.Trim() -replace "`r`n","`n" -replace "`n", $nl`).
        c3_core::schema::REPLY_SCHEMA_V1
            .trim()
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
    } else {
        String::new()
    };

    // Open findings snapshot. A panel member lists only what was open when the panel started —
    // the same set for every member (`listed_ids`), never a sibling's mid-wave answer.
    // (F11-6) ... and shows each listed finding as it was at panel start (the spec's immutable
    // records), not as the store says when the member builds its prompt.
    // (0.2.5 D1) A SINGLE run is judged against the findings it was shown exactly as a member: the
    // open findings are read ONCE, here, into the same immutable records (`shown_priors`), and the
    // prompt, the prior-blocker semantics and the validation of the prior report all use them -
    // never a re-read of the store at the finish.
    // (0.2.5 R8, F53-3) A single run whose store read FAILS (a lock, a scanner) - retried once - is
    // not frozen on an empty snapshot: it lists no prior findings, says so, and its reply's prior
    // report is judged against the store as read at the finish (`shown_priors` stays `None`).
    let mut priors_unreadable = false;
    let shown_priors: Option<Vec<crate::panel::member::ListedFinding>> = match member {
        Some(m) => member_records(Some(m)).map(|r| r.to_vec()),
        None => match single_run_priors(|| store.read_findings(&task)) {
            Some(records) => Some(records),
            None => {
                priors_unreadable = true;
                let w = "the task's findings store could not be read at the start of the run (tried twice): no prior findings were listed, and the reply's prior report is checked against the store as read at the finish".to_string();
                if !o.dry_run && !o.detach {
                    println!("WARNING: {}", super::flags::flags(&w));
                    said_warnings.push(w.clone());
                }
                run_warnings.push(w);
                None
            }
        },
    };
    let mut open_findings: Vec<OpenFinding> = match (&shown_priors, member) {
        (Some(records), _) => records.iter().map(open_finding_of).collect(),
        (None, None) if priors_unreadable => Vec::new(),
        (None, m) => {
            let (mut live, _) = read_open_findings(&store, &task);
            if let Some(m) = m {
                live.retain(|f| m.listed_ids.contains(&f.id));
            }
            live
        }
    };
    let mut open_findings_count = open_findings.len();
    // (R5, F18-1 / F19-6) a review of ANOTHER revision than the live HEAD is not asked to re-check
    // the task's open findings: they were recorded against other code (seen live 2026-11-22:
    // reviewers of an old revision marked 34 already-fixed findings still-open). The prompt says how
    // many are not listed, the reply's prior findings are ignored for the store, and the
    // prior-blocker semantics do not apply to the run.
    // (0.2.5 D1, F29-3) ONE resolution of the live HEAD, taken here at the start of the run, decides
    // whether the reviewed revision is the live HEAD AND is what the records name as `live_head` -
    // never two resolutions taken at different moments. A HEAD that cannot be resolved under
    // `--rev` withholds the findings (the safe side) and the run says so (`Some("")`).
    let rev_live_head: Option<String> = isolation
        .as_ref()
        .filter(|i| i.is_rev())
        .map(|_| crate::engines::worktree::resolve_commit(&repo_root, "HEAD").unwrap_or_default());
    let priors_withheld = isolation
        .as_ref()
        .filter(|i| i.is_rev() && rev_withholds_priors(&i.sha, rev_live_head.as_deref()))
        .map(|_| open_findings_count);
    if rev_live_head.as_deref() == Some("") {
        let w = format!(
            "the live HEAD could not be resolved at the start of the run, so it cannot be compared with the reviewed revision: the task's {open_findings_count} open finding(s) are withheld from this review"
        );
        if !o.dry_run && !o.detach {
            println!("WARNING: {}", super::flags::flags(&w));
            said_warnings.push(w.clone());
        }
        run_warnings.push(w);
    }
    if priors_withheld.is_some() {
        open_findings.clear();
        open_findings_count = 0;
    }

    let mut consult_id = uuid::Uuid::new_v4().to_string();
    // (0.6.1, U5) consult_ref: a SECOND random 128-bit id of this consultation, derived from nothing
    // (not from the consult_id, which the reviewer sees in the prompt, nor from anything local) - the
    // telemetry events carry it. Minted by the process that commits the entry (a panel member its own).
    let consult_ref = uuid::Uuid::new_v4().to_string().to_ascii_lowercase();
    // A member reuses the consult id its spec reserved (the prompt's last line, so the parent's
    // rollout scan and the reserved pending record all agree), when it is a well-formed uuid.
    if let Some(m) = member {
        if is_uuid36(&m.consult_id) {
            consult_id = m.consult_id.clone();
        }
    }

    // Range (`git diff --shortstat <spec> --`, measured once, before the lock). An unknown
    // range refuses here (nothing started). The counts go to the prompt, the ledger `range{}`
    // record and — over 1500 lines under a sub-2400 s timeout — a size warning.
    let mut range_record: Option<RangeRecord> = None;
    let mut range_text = String::new();
    let mut prompt_range: Option<prompt::Range> = None;
    if !o.range.is_empty() {
        let rs = revision::range_stat(&repo_root, &o.range);
        if !rs.error.is_empty() {
            return Err((format!("{}; nothing was started.", rs.error), 1));
        }
        range_text = revision::range_text(rs.files, rs.lines);
        if rs.lines > RANGE_WARN_LINES && r.timeout_sec < RANGE_WARN_TIMEOUT {
            run_warnings.push(format!(
                "a range of {} lines with a {} s timeout: pass -TimeoutSec or a reading plan in the brief",
                rs.lines, r.timeout_sec
            ));
        }
        prompt_range = Some(prompt::Range {
            spec: o.range.clone(),
            text: range_text.clone(),
            insertions: rs.insertions,
            deletions: rs.deletions,
        });
        range_record = Some(RangeRecord {
            spec: o.range.clone(),
            files: rs.files,
            insertions: rs.insertions,
            deletions: rs.deletions,
            lines: rs.lines,
            ..Default::default()
        });
    }

    // A panel member surfaces the panel-level warnings (`codex-consult.ps1:2928`) among its own
    // run warnings, printed before launch and recorded in the ledger.
    if let Some(m) = member {
        for w in &m.panel_warnings {
            if !w.is_empty() {
                run_warnings.push(w.clone());
            }
        }
    }

    // A panel member's role paragraph (`Resolve-RoleFile` + `role_prompt_line`), after the ask
    // and before the brief. A bad/unknown role refuses (naming the member); no role → empty.
    let mut role_line = String::new();
    let mut roles_note = String::new();
    let mut role_info: Option<crate::panel::roles::RoleInfo> = None;
    // (wave 26, R16) the role block - <CollabDir>/roles/<name>.md, else the plugin's
    // templates/role-<name>.md - is resolved now: an unknown role refuses the run, nothing started.
    // Without a known plugin root (no CLAUDE_PLUGIN_ROOT, no scripts dir, no plugin directory
    // beside the binary) only a safety problem refuses: the built-in roles cannot be told apart
    // from unknown ones there, and the role is left out.
    let role_name = match member {
        Some(m) => {
            roles_note = m.roles_note.clone();
            m.role.clone()
        }
        None => o.role.clone(),
    };
    if !role_name.is_empty() {
        let plugin_root = crate::panel::roles::plugin_root();
        let ri = crate::panel::roles::resolve_role_file(&role_name, &collab_root, &plugin_root);
        if !ri.error.is_empty()
            && (!plugin_root.is_empty() || crate::panel::roles::is_role_refusal(&ri.error))
        {
            let tail = if member.is_some() {
                "; this panel member was not started"
            } else {
                ""
            };
            return Err((format!("-Role: {}{tail}.", ri.error), 1));
        }
        if ri.error.is_empty() {
            role_line = crate::panel::roles::role_prompt_line(&ri);
            role_info = Some(ri);
        }
    }

    // (0.2.4) an engine whose spec says `inline_brief` (grok) gets the brief's text too. A failed
    // read must refuse before anything starts (Muse, review-2026-10-30): silently inlining nothing
    // would send the reviewer a brief-less prompt that looks complete.
    // Only on a `raw` consultation now: with the brief inlined grok answers from the brief alone in
    // one model call with 0 tool calls and INVENTS code and citations (live test, grok-4.7); by
    // reference it opens the brief and the files it names. Every non-raw purpose is referenced by
    // path and backed by the zero-tool guard (`grok_review_tool_guard`); raw keeps today's inline.
    let code_review =
        crate::engines::grok::GROK_TOOL_REQUIRED_PURPOSES.contains(&o.purpose.as_str());
    let brief_text = match (&brief_path, &brief_committed) {
        // (0.2.5 D1) a brief taken from a revision is inlined from its committed bytes
        (Some(_), Some((_, bytes))) if spec.inline_brief && r.raw && !code_review => {
            String::from_utf8_lossy(bytes).into_owned()
        }
        (Some(bp), _) if spec.inline_brief && r.raw && !code_review => {
            match std::fs::read_to_string(bp) {
                Ok(t) => t,
                Err(e) => {
                    return Err((format!("the brief could not be read for inlining: {e}"), 1))
                }
            }
        }
        _ => String::new(),
    };
    // (A1) a reviewer in a throwaway worktree of HEAD (kimi, a claude diff-review / acceptance) is
    // told which paths of the live tree were uncommitted at launch and so are not (or not as they
    // are) in its worktree; (B1) a reviewer under `--rev` is told which revision it reads and what
    // was copied in.
    // (R5) planned here (the dry run shows it); `run_live` re-assembles the prompt once the worktree
    // is staged (`finalize_prompt`): the handoffs are named only when they were staged, and the
    // links the checkout lost are counted.
    let isolation_line = match &isolation {
        Some(iso) if iso.is_rev() => crate::engines::worktree::rev_prompt_line(
            &iso.sha,
            &iso.rev,
            &brief_ref,
            planned_handoffs_rel(&repo_root, &collab_root, task.as_str()).as_deref(),
        ),
        Some(_) => crate::engines::worktree::isolation_prompt(
            &repo_root,
            &brief_ref,
            c3_core::paths::repo_relative(&repo_root, &collab_root)
                .filter(|r| !r.is_empty())
                .as_deref(),
        ),
        None => String::new(),
    };
    let prompt_plan = prompt::PromptPlan {
        raw: r.raw,
        purpose: o.purpose.clone(),
        prompt: o.prompt.clone(),
        brief_ref: brief_ref.clone(),
        brief_text: brief_text.clone(),
        range: prompt_range.clone(),
        diff_line: diff_line.clone(),
        open_findings,
        withheld_findings: priors_withheld.unwrap_or(0),
        schema_transport: transport.transport.clone(),
        schema_text: schema_text.clone(),
        max_words: r.max_words,
        consult_id: consult_id.clone(),
        tools_line: spec.tools_line.to_string(),
        isolation_line,
        role_line: role_line.clone(),
        context_line: context_line.clone(),
        prev_reply_line: prev_reply_line.clone(),
        reread_line: prompt::reread_line(context_tokens, &brief_ref, &o.prompt),
        // (C3) grok/kimi/vibe/mcode/zcode/mimo/qwen count tool calls: on a reviewing purpose the tool-reading
        // is mandatory (a zero-tool-call reply is rejected and re-asked). Never for codex (byte-parity).
        tool_reading_required: code_review
            && matches!(
                engine_name.as_str(),
                "grok" | "kimi" | "vibe" | "mcode" | "zcode" | "mimo" | "qwen"
            ),
        // (C3) grok on a non-raw, NON-review purpose carries the reading-duty paragraph: it answers
        // without opening a file otherwise (the zero-tool guard then rejects the reply and the
        // orchestrator re-asks). The four review purposes carry the stronger reading discipline
        // instead, so they are excluded here.
        reading_duty: !r.raw && engine_name == "grok" && !code_review,
        // (C3) grok (review or not): the answer is written exactly once, last - no schema-shaped
        // progress note that the CLI would end the turn on and the bridge would take as the reply.
        grok_answer_once: !r.raw && engine_name == "grok",
    };
    let prompt_text = prompt_plan.assemble();

    // (0.6.0, wave 29, D4) the model the engine's turns send: the roster's on a new thread; on
    // resume and fork (claude) the id the parent thread resolved - its ledger entry's
    // engine_run.model_resolved - never the floating alias again
    let mut engine_model = if identity.model_source == "unknown" {
        String::new()
    } else {
        identity.model.clone()
    };
    if engine_name == "claude" && !parent_thread.is_empty() {
        let pinned = ledger_entries
            .iter()
            .rfind(|e| e.thread == parent_thread)
            .and_then(|e| e.engine_run.as_ref())
            .and_then(|er| er.extra.get("model_resolved"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !pinned.is_empty() {
            engine_model = pinned;
        }
    }
    // (wave 29, item 2) a new thread of an engine that mints its id (claude --session-id): known
    // before the first byte - a turn killed before its result still has a thread
    let new_thread = if spec.mints_thread && parent_thread.is_empty() {
        uuid::Uuid::new_v4().to_string()
    } else {
        String::new()
    };
    // (wave 29, item 1) the directories outside the repository the reviewer must read (claude
    // --restricted confines its file tools to the working directories): a rooted collab
    // directory, the brief's, the artifacts'
    let mut add_dirs: Vec<String> = Vec::new();
    if spec.add_dirs {
        let mut outside: Vec<PathBuf> = vec![collab_root.clone()];
        if let Some(bp) = &brief_path {
            if let Some(d) = bp.parent() {
                outside.push(d.to_path_buf());
            }
        }
        for a in &artifacts {
            if let Some(d) = a.full.parent() {
                outside.push(d.to_path_buf());
            }
        }
        for od in outside {
            let raw = providers::dunce_simplify(od).to_string_lossy().to_string();
            let full = raw.trim_end_matches(['\\', '/']).to_string();
            if full.is_empty() {
                continue;
            }
            if c3_core::paths::repo_relative(&repo_root, Path::new(&full)).is_none()
                && !add_dirs.contains(&full)
            {
                add_dirs.push(full);
            }
        }
    }

    // (wave 8 = plugin wave 30, T15) the replay guard: a codex fork or resume replays the parent
    // thread's context on EVERY tool call of the run (cached input counts against a subscription's
    // window too) - a parent rollout over CODEX_CONSULT_FORK_MAX_KB (default 512) refuses the run
    // before anything starts; from 128 KB to the limit it is warned about (console, warnings[], the
    // handoff header). A dry run says a real run is refused.
    let mut fork_guard: Option<c3_core::quota::ForkGuard> = None;
    if is_codex
        && !parent_thread.is_empty()
        && (effective_mode == "fork" || effective_mode == "resume")
    {
        let g = c3_core::quota::fork_replay_guard(
            &parent_thread,
            &providers::get_codex_home(),
            std::env::var("CODEX_CONSULT_FORK_MAX_KB").ok().as_deref(),
        );
        if !g.problem.is_empty() && !run_warnings.contains(&g.problem) {
            run_warnings.push(g.problem.clone());
        }
        // (0.4.0) a thread that C3 itself stopped goes on whatever its size: a new one would pay for
        // the whole reading again
        let stopped_by_c3 = g.over_limit
            && effective_mode == "resume"
            && !c3_core::spelling::plugin()
            && stopped_by_bridge(&ledger_entries, &parent_thread);
        if stopped_by_c3 {
            let w = format!(
                "C3 itself stopped the last run of thread {parent_thread}: it is resumed although it replays {} KB on every tool call (CODEX_CONSULT_FORK_MAX_KB {})",
                g.kb, g.max_kb
            );
            if !o.dry_run && !o.detach {
                println!("WARNING: {w}");
                said_warnings.push(w.clone());
            }
            run_warnings.push(w);
        } else if !g.refusal.is_empty() {
            if !o.dry_run {
                // nothing was reserved or written yet: no ledger entry
                return Err((format!("{}; nothing was started.", g.refusal), 1));
            }
            run_warnings.push(format!("a real run is refused: {}", g.refusal));
        } else if !g.warning.is_empty() {
            run_warnings.push(g.warning.clone());
            if !o.dry_run && !o.detach {
                println!("WARNING: {}", super::flags::flags(&g.warning));
                said_warnings.push(g.warning.clone());
            }
        }
        fork_guard = Some(g);
    }
    // (wave 8) the ledger's subagents_allowed of a codex run
    let subagents_allowed = is_codex.then(|| subagents_allowed(&r.extra_config));
    let run_budget = r.budget.clone();

    // The argv (byte-identical to the core plan): build the Request and plan it for the
    // selected engine.
    let engine_kind = engine_kind_of(&engine_name);
    let mut request = make_request(MakeRequest {
        o: &o,
        r: &r,
        id: &identity,
        effort: &effort,
        transport: &transport,
        prompt_text: &prompt_text,
        schema_path: &schema_path,
        last_msg_path: &last_msg_path,
        mode: resolved_mode(&effective_mode, &parent_thread, &identity),
        engine: engine_kind,
        prompt_file: prompt_file.as_deref(),
        context_config: &context_config,
    });
    if engine_name == "claude" {
        request.model = engine_model.clone();
        request.new_thread = (!new_thread.is_empty()).then(|| new_thread.clone());
        request.add_dirs = add_dirs.clone();
        fix_claude_lineage(&mut request);
    }
    let mut argv = match c3_core::engine::SubprocessEngine::new(engine_kind).plan(&request) {
        Ok(c3_core::engine::LaunchPlan::Subprocess(a)) => a,
        // The http engine has no subprocess argv: it sends one OpenAI-compatible request built
        // from a reviewer pack (M7b). Its command line and dry-run block are rendered by
        // `consult::http` from the request plan (the `Authorization` header redacted), so the
        // Context carries an empty argv here.
        Ok(c3_core::engine::LaunchPlan::Http(_)) => c3_core::engine::Argv {
            command: String::new(),
            args: Vec::new(),
        },
        Err(_) => return Err((format!("could not plan the {engine_name} argv"), 1)),
    };
    // (C3) a mimo login turn names the signed-in CLI's provider, not C3's endpoint provider
    if engine_name == "mimo" {
        crate::engines::mimo::mimo_route_args(
            &mut argv.args,
            engine_endpoint
                .is_none()
                .then_some(engine_login_provider.as_str()),
        );
    }
    // (wave 29) claude's argv is recorded as the plugin's `Format-Argv` (the one-line schema text
    // holds blanks)
    let argv_display = if engine_name == "claude" {
        format!(
            "{} {}",
            argv.command,
            c3_core::claude::format_argv(&argv.args)
        )
    } else {
        argv.to_command_string()
    };
    // (wave 29, D9) an engine with a bound on its stdin prompt (claude: 1 MiB): a larger prompt is
    // refused before anything starts (a dry run says so)
    let mut prompt_bound = String::new();
    if !is_codex && spec.max_prompt_bytes > 0 {
        let bytes = prompt_text.len() as u64;
        if bytes > spec.max_prompt_bytes {
            prompt_bound = format!(
                "brief too large for this engine: the prompt is {bytes} bytes, the {engine_name} engine takes at most {} bytes on stdin",
                spec.max_prompt_bytes
            );
        }
    }
    if !prompt_bound.is_empty() && !o.dry_run {
        return Err((format!("{prompt_bound}; nothing was started."), 1));
    }

    let codex_version = if reading_child {
        "codex (version unknown)".to_string()
    } else {
        get_codex_version(&launcher)
    };
    let revision = revision::revision_info(&repo_root, Some(&collab_root));

    // Recovery records: a dry run only reports them (`pending :` lines); a real run reads and
    // acts on them under the lock (`run_live`). An unusable record refuses even a dry run.
    let mut recovery_dry_lines: Vec<String> = Vec::new();
    if o.dry_run {
        let rec = super::recovery::assess(&store, &task);
        if let Some(err) = rec.error {
            return Err((err, 1));
        }
        recovery_dry_lines = rec.items.iter().map(super::recovery::dry_line).collect();
    }

    // The roster decision line (console/dry-run/handoff) and the `roster{}` ledger record
    // (`None` without a roster file). `codex-consult.ps1:2920-2949`.
    let mut roster_line = String::new();
    let mut roster_record: Option<c3_core::ledger::RosterRef> = None;
    if roster.exists {
        let count = roster.entries.len();
        let position = roster_entry.as_ref().map(|e| e.position as i64);
        let applied_text = if roster_applied.is_empty() {
            "nothing applied".to_string()
        } else {
            format!("{} applied", roster_applied.join(", "))
        };
        let lineage_shown = c3_core::lineage::format_reviewer_lineage(
            &identity.provider,
            &identity.model,
            &engine_name,
        );
        roster_line = match roster_rule.as_str() {
            // A panel member's roster decision is the panel run's; its own console line is not the
            // `codex-consult:` line the parent collects, so it is left unprinted here.
            "panel" => String::new(),
            "walk" => {
                let mut l = format!(
                    "Roster: {} - position {} of {count}",
                    roster.path,
                    position.map(|p| p.to_string()).unwrap_or_default()
                );
                if o.skip_preflight {
                    l.push_str(" (-SkipPreflight: taken unchecked)");
                }
                if !roster_skipped.is_empty() {
                    l.push_str(&format!(
                        "; skipped {}",
                        c3_core::availability::format_roster_skips(&roster_skipped)
                    ));
                }
                l
            }
            "provider" => {
                if let Some(pos) = position {
                    format!(
                        "Roster: {} - entry {pos} of {count} for -Provider {} ({applied_text})",
                        roster.path, o.provider
                    )
                } else {
                    format!(
                        "Roster: {} - no entry for -Provider {} (nothing applied)",
                        roster.path, o.provider
                    )
                }
            }
            _ => {
                if let Some(pos) = position {
                    format!(
                        "Roster: {} - entry {pos} of {count} for -Thread {}, {lineage_shown} ({applied_text})",
                        roster.path, o.thread
                    )
                } else {
                    format!(
                        "Roster: {} - no entry for -Thread {}, {lineage_shown} (nothing applied)",
                        roster.path, o.thread
                    )
                }
            }
        };
        roster_record = Some(c3_core::ledger::RosterRef {
            path: roster.path.clone(),
            position,
            skipped: roster_skipped
                .iter()
                .map(|(provider, model, engine, reason)| {
                    serde_json::json!({
                        "provider": provider,
                        "model": model,
                        "engine": if engine.is_empty() { "codex" } else { engine },
                        "reason": reason,
                    })
                })
                .collect(),
            applied: roster_applied
                .iter()
                .map(|a| serde_json::Value::String(a.clone()))
                .collect(),
            extra: session
                .iter()
                .map(|(_, record)| ("session".to_string(), record.clone()))
                .collect(),
        });
    }
    let session_line = session
        .map(|(text, _)| format!("Roster session: {text}"))
        .unwrap_or_default();

    let kick_path = collab_root
        .join(task.as_str())
        .join(format!(".consult.kick-{nn:02}"));
    Ok(Context {
        o,
        r,
        repo_root,
        collab_root,
        task,
        reply_name,
        nn,
        consult_n,
        consult_id,
        consult_ref,
        context_tokens,
        context_config,
        context_window,
        identity,
        coordinator,
        child_env_scrubbed,
        effort,
        transport,
        launcher,
        codex_version,
        engine: engine_name,
        file_prefix: file_prefix.to_string(),
        engine_from,
        engine_launcher,
        harness,
        sandbox_record,
        prompt_file,
        engine_auth,
        engine_endpoint,
        engine_endpoint_from_roster,
        engine_api_billing_accepted,
        engine_login_provider,
        engine_model,
        new_thread,
        add_dirs,
        prompt_bound,
        prompt_text,
        argv_display,
        argv: argv.args,
        brief_ref,
        brief_path,
        brief_sha,
        artifacts,
        schema_path,
        open_findings_count,
        effective_mode,
        parent_thread,
        parent_note,
        roster_line,
        session_line,
        roster_record,
        extra_config_source,
        preflight,
        preflight_label,
        preflight_warning,
        preflight_refusal,
        revision,
        range_record,
        range_text,
        run_warnings,
        said_warnings,
        peak_provider,
        peak: peak.peak,
        peak_schedule: peak.schedule.clone(),
        peak_source: peak.source.clone(),
        peak_evaluated_at: peak.evaluated_at.clone(),
        peak_warning,
        peak_label,
        telemetry_enabled: telemetry::is_enabled(&telemetry::Config {
            telemetry: o_telemetry,
        }),
        votes: None,
        votes_key: None,
        recovery_dry_lines,
        recovery_lines: Vec::new(),
        panel_member: member.cloned(),
        plan: roster_entry
            .as_ref()
            .map(|e| e.plan.clone())
            .unwrap_or_default(),
        role: role_info
            .as_ref()
            .map(|ri| ri.name.clone())
            .unwrap_or_else(|| role_name.clone()),
        role_info,
        single_required,
        roles_note,
        mode_fallback,
        stall_sec,
        kick_path,
        budget: run_budget,
        subagents_allowed,
        fork_guard,
        isolation,
        review_tree: None,
        pending_ref: None,
        diff: diff_plan,
        artifact_rels,
        drawn,
        priors_withheld,
        shown_priors,
        rev_live_head,
        brief_from_revision,
        prompt_plan,
        handoffs_dir,
        reply_path,
        reply_json_path,
        events_path,
        last_msg_path,
        stderr_path,
    })
}

/// `($peakWarning, $peakLabel)` for a peak status (`codex-consult.ps1:2625-2627`).
fn peak_display(provider: &str, st: &c3_core::peak::PeakStatus) -> (String, String) {
    let warning = if st.peak == Some(true) {
        format!(
            "{provider} peak window ({}) - this consultation runs at peak tariff.",
            st.schedule
        )
    } else {
        String::new()
    };
    let label = match st.peak {
        None => {
            if st.variable.is_empty() {
                "unknown (provider unknown)".to_string()
            } else {
                format!("unknown ({} not set)", st.variable)
            }
        }
        Some(true) => format!("PEAK ({}; now {})", st.schedule, st.local),
        Some(false) => format!(
            "off-peak ({}; now {}; {})",
            st.schedule, st.local, st.detail
        ),
    };
    (warning, label)
}

fn stall_for_effort(default_sec: i64, sent: Option<&str>) -> i64 {
    let deep = sent.is_some_and(|e| {
        let e = e.trim();
        e.eq_ignore_ascii_case("max") || e.eq_ignore_ascii_case("xhigh")
    });
    if deep {
        STALL_SEC_DEEP
    } else {
        default_sec
    }
}

/// The default stall cut of a turn that runs at `max` or `xhigh`: such a reviewer thinks longer without
/// an event than the 900 s default was measured for.
const STALL_SEC_DEEP: i64 = 1800;

fn effort_requested(o: &Options, _r: &Resolved) -> String {
    if !o.effort.is_empty() {
        o.effort.clone()
    } else {
        prompt::presets::effort(&o.purpose).to_string()
    }
}

/// Inputs to [`make_request`]: the options/resolved/identity context, the effort and transport
/// plans, the prompt and its optional file, the schema/last-message paths, the turn mode/engine and
/// the context config. Borrowed so the caller passes without cloning.
struct MakeRequest<'a> {
    o: &'a Options,
    r: &'a Resolved,
    id: &'a ReviewerIdentity,
    effort: &'a EffortPlan,
    transport: &'a Transport,
    prompt_text: &'a str,
    schema_path: &'a Option<PathBuf>,
    last_msg_path: &'a Path,
    mode: Mode,
    engine: EngineKind,
    prompt_file: Option<&'a Path>,
    context_config: &'a [String],
}

fn make_request(q: MakeRequest) -> Request {
    let MakeRequest {
        o,
        r,
        id,
        effort,
        transport,
        prompt_text,
        schema_path,
        last_msg_path,
        mode,
        engine,
        prompt_file,
        context_config,
    } = q;
    let sandbox = if o.sandbox.is_empty() {
        "read-only".to_string()
    } else {
        o.sandbox.clone()
    };
    // The schema flag is passed when the transport carries the schema natively: codex
    // `--output-schema`, agy `--json-schema` and muse `--output-schema` all key off a
    // non-`prompt-only`, non-raw transport (`output-schema` for codex, `native` for the engines).
    let schema_arg = if transport.transport == "output-schema" || transport.transport == "native" {
        schema_path.clone()
    } else {
        None
    };
    Request {
        prompt: prompt_text.to_string(),
        brief_path: None,
        model: if id.model_source == "unknown" {
            String::new()
        } else {
            id.model.clone()
        },
        provider: if id.provider_source.is_empty() {
            String::new()
        } else {
            id.provider.clone()
        },
        engine,
        effort: effort.sent.clone(),
        timeout_sec: r.timeout_sec as f64,
        mode,
        sandbox,
        schema_path: schema_arg,
        // (wave 28b, D15) the operator's items, then the context-window items (codex only)
        extra_config: with_context_config(&r.extra_config, context_config),
        agent_config: bridge_config_for(engine, &r.extra_config),
        output_last_message: if engine == EngineKind::Codex {
            Some(last_msg_path.to_path_buf())
        } else {
            None
        },
        prompt_file: prompt_file.map(|p| p.to_path_buf()),
        max_model_steps: if o.max_model_steps > 0 {
            Some(o.max_model_steps as u32)
        } else {
            None
        },
        new_thread: None,
        add_dirs: Vec::new(),
    }
}

/// The codex `Mode` from the resolved parent walk: a `fork`/`resume` on the resolved parent
/// thread (carrying the run's own lineage so the core refuses a cross-lineage resume), else a
/// fresh thread.
fn resolved_mode(effective_mode: &str, parent_thread: &str, id: &ReviewerIdentity) -> Mode {
    if parent_thread.is_empty() {
        return Mode::New;
    }
    // The Mode's lineage must equal `Request::lineage()` (the core's `check_lineage`), which is
    // the reviewer lineage `provider :: model [engine]` — not the plain `id.lineage` (identical
    // for codex, but the engine suffix matters for agy/muse).
    let lineage = c3_core::engine::Lineage(c3_core::lineage::format_reviewer_lineage(
        &id.provider,
        &id.model,
        &id.engine,
    ));
    if effective_mode == "resume" {
        Mode::Resume {
            thread: parent_thread.to_string(),
            lineage,
        }
    } else {
        Mode::Fork {
            thread: parent_thread.to_string(),
            lineage,
        }
    }
}

/// The resolved parent-thread walk result (`Select-ParentThread`'s `$r`).
#[derive(Debug)]
struct ParentResolved {
    parent_thread: String,
    /// The mode after the walk (`new` when no parent; `fork` defaulted from auto with a parent).
    mode: String,
    /// The parent note text (`$r.Note`); empty when none.
    note: String,
}

/// `Test-SameReviewer`: provider and model equal (ordinal, case-sensitive), each on its own,
/// and the same engine (an absent one is codex).
fn same_reviewer(rev: &Reviewer, id: &ReviewerIdentity) -> bool {
    let id_engine = if id.engine.is_empty() {
        "codex"
    } else {
        id.engine.as_str()
    };
    let entry_engine = if rev.engine.is_empty() {
        "codex"
    } else {
        rev.engine.as_str()
    };
    rev.provider == id.provider && rev.model == id.model && entry_engine == id_engine
}

/// An entry's reviewer lineage (`Get-EntryReviewer`'s `Display` = `Format-ReviewerLineage`).
fn entry_reviewer_lineage(rev: &Reviewer) -> String {
    let engine = if rev.engine.is_empty() {
        "codex"
    } else {
        rev.engine.as_str()
    };
    c3_core::lineage::format_reviewer_lineage(&rev.provider, &rev.model, engine)
}

/// Whether an entry predates the reviewer record (0.1/0.2): no reviewer fields at all. C3 cannot
/// see a truly absent `reviewer` key (it deserializes to a blank record), so an all-empty
/// reviewer is treated as legacy.
fn reviewer_absent(rev: &Reviewer) -> bool {
    rev.provider.is_empty()
        && rev.model.is_empty()
        && rev.engine.is_empty()
        && rev.provider_fingerprint.is_empty()
}

/// `Select-ParentThread`: resolve the parent thread (a `resume`/`fork` target) and the effective
/// mode from `-Mode`/`-Thread` and this task's ledger, or an `Err` refusal (byte-identical to the
/// plugin). `-Thread` is validated by lineage and provenance; the automatic parent is the newest
/// verified thread of the same lineage.
fn select_parent_thread(
    entries: &[LedgerEntry],
    id: &ReviewerIdentity,
    mode: &str,
    thread: &str,
) -> Result<ParentResolved, String> {
    let lineage = &id.lineage;
    let unresolved_msg = format!(
        "provider identity could not be resolved ({}); pass -Provider and -Model explicitly, or use -Mode new",
        id.note
    );
    let drift_msg = |t: &str, n: &str, fp: &str| {
        format!(
            "endpoint or protocol of provider {} changed since thread {t} (consult n={n} recorded provider fingerprint {}, now {}); start a new thread with -Mode new",
            id.provider,
            short_hash(fp),
            short_hash(&id.fingerprint)
        )
    };
    let thread = thread.trim();
    let mut res = ParentResolved {
        parent_thread: String::new(),
        mode: mode.to_string(),
        note: String::new(),
    };

    if !thread.is_empty() {
        if !id.resolved {
            return Err(unresolved_msg);
        }
        // Find-ThreadEntry: the newest entry recording this thread as a verified thread.
        let match_entry = match entries.iter().rev().find(|e| e.thread.trim() == thread) {
            Some(e) => e,
            None => {
                // A codex candidate (a foreign rollout) is never a parent; name it if present.
                let cand = entries
                    .iter()
                    .rev()
                    .find(|e| e.thread_candidate.trim() == thread);
                return Err(match cand {
                    Some(c) => format!(
                        "thread {thread} has unknown provenance: it is only an unverified rollout candidate of consult n={} (that rollout did not contain the run's consultation id); use -Mode new",
                        c.n
                    ),
                    None => format!(
                        "thread {thread} has unknown provenance: it is not in this task's ledger; use -Mode new"
                    ),
                });
            }
        };
        let n = match_entry.n;
        if reviewer_absent(&match_entry.reviewer) {
            return Err(format!(
                "thread {thread} has unknown provenance (recorded before 0.3.0); use -Mode new"
            ));
        }
        if match_entry.reviewer.provider_fingerprint.is_empty() {
            return Err(format!(
                "thread {thread} has unknown provenance: consult n={n} ran with an unresolved reviewer identity ({}); use -Mode new",
                entry_reviewer_lineage(&match_entry.reviewer)
            ));
        }
        if !same_reviewer(&match_entry.reviewer, id) {
            let theirs = entry_reviewer_lineage(&match_entry.reviewer);
            return Err(format!(
                "thread {thread} belongs to lineage {theirs} (consult n={n}); this run is {lineage}. A thread never changes provider or model: use -Mode new, or run as {theirs}"
            ));
        }
        let fp = &match_entry.reviewer.provider_fingerprint;
        if *fp != id.fingerprint {
            return Err(drift_msg(thread, &n.to_string(), fp));
        }
        if res.mode.is_empty() {
            res.mode = "fork".into();
        }
        res.parent_thread = thread.to_string();
        res.note = format!("-Thread, lineage {lineage} (consult n={n})");
        return Ok(res);
    }

    // No -Thread.
    if !id.resolved {
        if mode == "fork" || mode == "resume" {
            return Err(unresolved_msg);
        }
        res.mode = "new".into();
        res.note = format!(
            "reviewer identity unresolved, automatic fork/resume is off ({})",
            id.note
        );
        return Ok(res);
    }

    // The automatic parent: the newest verified thread of the same lineage.
    let mut parent: Option<&LedgerEntry> = None;
    let (mut legacy, mut unresolved, mut candidates) = (0i64, 0i64, 0i64);
    let mut others: Vec<String> = Vec::new();
    for c in entries.iter().rev() {
        let t = c.thread.trim();
        if t.is_empty() {
            if !c.thread_candidate.trim().is_empty() {
                candidates += 1;
            }
            continue;
        }
        if reviewer_absent(&c.reviewer) {
            legacy += 1;
            continue;
        }
        if c.reviewer.provider_fingerprint.is_empty() {
            unresolved += 1;
            continue;
        }
        if !same_reviewer(&c.reviewer, id) {
            let d = entry_reviewer_lineage(&c.reviewer);
            if !others.contains(&d) {
                others.push(d);
            }
            continue;
        }
        if parent.is_none() {
            parent = Some(c);
        }
    }
    if let Some(p) = parent {
        if mode == "new" {
            return Ok(res); // -Mode new starts a fresh thread even when a parent is available.
        }
        let pt = p.thread.trim().to_string();
        let n = p.n;
        let fp = &p.reviewer.provider_fingerprint;
        if *fp != id.fingerprint {
            return Err(drift_msg(&pt, &n.to_string(), fp));
        }
        if res.mode.is_empty() {
            res.mode = "fork".into();
        }
        res.parent_thread = pt;
        res.note = format!("newest thread of lineage {lineage} (consult n={n})");
        return Ok(res);
    }

    // No parent of this lineage.
    let mut why: Vec<String> = Vec::new();
    if legacy > 0 {
        why.push(format!(
            "{legacy} thread(s) recorded before 0.3.0 have unknown provenance and are never automatic parents"
        ));
    }
    if !others.is_empty() {
        why.push(format!("other lineage(s): {}", others.join(", ")));
    }
    if unresolved > 0 {
        why.push(format!(
            "{unresolved} thread(s) of runs with an unresolved reviewer identity are never parents"
        ));
    }
    if candidates > 0 {
        why.push(format!(
            "{candidates} unverified rollout candidate(s) are never parents"
        ));
    }
    let mut note = format!("no thread of lineage {lineage} in this task's ledger");
    if !why.is_empty() {
        note.push_str(&format!("; {}", why.join("; ")));
    }
    if mode == "fork" || mode == "resume" {
        return Err(format!(
            "-Mode {mode} needs a parent thread: {note}. Pass -Thread <uuid> of lineage {lineage}, or use -Mode new"
        ));
    }
    res.mode = "new".into();
    if !entries.is_empty() {
        res.note = note;
    }
    Ok(res)
}

/// (0.4.0) Why a member of a `--mode fork` panel starts a new thread instead: its engine has no fork,
/// or the task holds no thread it could fork. `None`: it forks.
pub(crate) fn no_fork_reason(
    entries: &[LedgerEntry],
    id: &ReviewerIdentity,
    engine: &str,
) -> Option<String> {
    if !c3_core::lineage::engine_spec(engine).is_some_and(|s| s.fork) {
        return Some(format!("the {engine} engine has no fork"));
    }
    if !id.resolved || select_parent_thread(entries, id, "fork", "").is_ok() {
        return None;
    }
    let own = entries
        .iter()
        .any(|e| !e.thread.trim().is_empty() && same_reviewer(&e.reviewer, id));
    Some(if own {
        "its endpoint changed since its last thread".into()
    } else {
        "no earlier thread of it in this task".into()
    })
}

fn schema_file(_repo_root: &Path) -> Option<PathBuf> {
    // (wave 2b) `C3_SCHEMA_FILE` names an on-disk copy of the reply schema to pass instead - the
    // plugin's own `<scripts>\..\schemas\consult-reply.schema.json` when the harness shim fronts
    // the plugin's script (`--json-schema`/`--output-schema` then name the file the plugin would).
    // Honoured only when the file holds exactly the embedded schema (CRLF read as LF), so what the
    // engine is given and what C3 validates against never differ.
    if let Ok(v) = std::env::var("C3_SCHEMA_FILE") {
        let p = PathBuf::from(v.trim());
        if !v.trim().is_empty() {
            if let Ok(bytes) = std::fs::read(&p) {
                let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
                if text == c3_core::schema::REPLY_SCHEMA_V1 {
                    return Some(p);
                }
            }
        }
    }
    let home = providers::get_codex_home();
    if home.is_empty() {
        return None;
    }
    let home = PathBuf::from(&home);
    match c3_core::schema::materialize(&home) {
        Ok(p) => Some(p),
        Err(_) => Some(c3_core::schema::materialized_path(&home)),
    }
}

fn get_codex_version(launcher: &str) -> String {
    if launcher.is_empty() {
        return "codex (version unknown)".to_string();
    }
    let (prog, args): (String, Vec<String>) = if cfg!(windows)
        && Path::new(launcher)
            .extension()
            .map(|e| {
                let e = e.to_string_lossy().to_lowercase();
                e == "cmd" || e == "bat"
            })
            .unwrap_or(false)
    {
        (
            "cmd".into(),
            vec!["/c".into(), launcher.into(), "--version".into()],
        )
    } else {
        (launcher.into(), vec!["--version".into()])
    };
    let mut cmd = std::process::Command::new(prog);
    cmd.args(args);
    // (wave 27 / 27b) the `codex --version` probe gets no host marker either.
    crate::engines::scrub_host_markers(&mut cmd);
    cmd.output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "codex (version unknown)".to_string())
}

/// Resolve + hash the `-Artifact` paths (`Resolve-ArtifactPaths` + `Get-ArtifactHashes`). Each
/// path is used as given if absolute (must exist), else looked up under `cwd` then `repo_root`.
/// A missing artifact refuses (the review is bound to it). Returns the pre-run hashes.
fn resolve_artifacts(
    paths: &[String],
    cwd: &Path,
    repo_root: &Path,
) -> Result<Vec<ArtifactHash>, String> {
    let mut out = Vec::new();
    let bases = [cwd.to_path_buf(), repo_root.to_path_buf()];
    for raw in paths {
        if raw.is_empty() {
            continue;
        }
        let resolved: Option<PathBuf> = if Path::new(raw).is_absolute() {
            let p = PathBuf::from(raw);
            if p.is_file() {
                Some(p)
            } else {
                None
            }
        } else {
            bases.iter().map(|b| b.join(raw)).find(|c| c.is_file())
        };
        // The ledger records the RAW argument in `path` (`Resolve-ArtifactPaths` sets
        // `path = $raw`), so a relative artifact reads back as e.g. `A.bin`/`build.bin` in the
        // ledger and the "changed during the review" warning; the canonicalized form is kept
        // only in `full` for reading/hashing.
        let full = match resolved {
            Some(p) => p.canonicalize().unwrap_or(p),
            None => {
                let looked = if Path::new(raw).is_absolute() {
                    raw.clone()
                } else {
                    let mut seen: Vec<String> = Vec::new();
                    for b in &bases {
                        let s = b.to_string_lossy().to_string();
                        if !seen.contains(&s) {
                            seen.push(s);
                        }
                    }
                    seen.join(", ")
                };
                return Err(format!(
                    "artifact '{raw}' not found (looked in: {looked}); a review cannot be bound to a missing artifact."
                ));
            }
        };
        let sha256 = std::fs::read(&full)
            .map(|b| c3_core::sha256_hex(&b))
            .unwrap_or_else(|_| "missing".into());
        out.push(ArtifactHash {
            path: raw.clone(),
            full,
            sha256,
        });
    }
    Ok(out)
}

/// (F11-6) The open findings (`proposed` / `implemented`) of a findings file as a reviewer is shown
/// them: the records a panel run freezes into every member's spec at panel start, and the source
/// of a single run's open-findings list.
pub(crate) fn listed_findings(
    findings: &c3_core::findings::FindingsFile,
) -> Vec<crate::panel::member::ListedFinding> {
    let mut out = Vec::new();
    for f in &findings.findings {
        let status = f.status().as_str().to_string();
        if status != "proposed" && status != "implemented" {
            continue;
        }
        let locs: Vec<c3_core::engine::ReplyLocation> = f
            .locations
            .iter()
            .map(|l| c3_core::engine::ReplyLocation {
                path: l.path.clone(),
                line: l.line,
            })
            .collect();
        let first_location = f
            .locations
            .first()
            .map(|l| match l.line {
                Some(n) => format!("`{}:{}`", l.path, n),
                None => format!("`{}`", l.path),
            })
            .unwrap_or_default();
        out.push(crate::panel::member::ListedFinding {
            id: f.id.clone(),
            status,
            severity: f.severity.clone(),
            locations: section::format_locations(&locs, true),
            first_location,
            claim: f.claim.clone(),
            trigger: f.trigger.clone(),
            verification: f.verification.clone(),
        });
    }
    out
}

/// A listed finding as the prompt renders it.
fn open_finding_of(f: &crate::panel::member::ListedFinding) -> OpenFinding {
    OpenFinding {
        id: f.id.clone(),
        status: f.status.clone(),
        locations: f.locations.clone(),
        claim: f.claim.clone(),
        trigger: f.trigger.clone(),
        verification: f.verification.clone(),
    }
}

/// (F11-6) The immutable records a panel member was shown, when its spec carries them (a spec
/// without records - none open at panel start, or an older wire - has `listed_ids` only: `None`
/// unless that list is empty too, so the live store narrowed by the ids stays the fallback).
fn member_records(
    member: Option<&crate::panel::member::MemberSpec>,
) -> Option<&[crate::panel::member::ListedFinding]> {
    member
        .filter(|m| !m.listed.is_empty() || m.listed_ids.is_empty())
        .map(|m| m.listed.as_slice())
}

/// (0.2.5 R8, F53-3) A single run's snapshot of the open findings it is shown, from `read` (the
/// task's store): an absent store is an empty snapshot; a FAILED read is retried once, and `None`
/// when it fails again - the run then lists no prior findings and judges the reply's prior report
/// against the store as read at the finish, never against an empty snapshot.
fn single_run_priors<E>(
    read: impl Fn() -> Result<Option<c3_core::findings::FindingsFile>, E>,
) -> Option<Vec<crate::panel::member::ListedFinding>> {
    let found = read().or_else(|_| read()).ok()?;
    Some(found.map(|f| listed_findings(&f)).unwrap_or_default())
}

fn read_open_findings(store: &FilesStore, task: &TaskSlug) -> (Vec<OpenFinding>, usize) {
    let findings = match store.read_findings(task) {
        Ok(Some(f)) => f,
        _ => return (Vec::new(), 0),
    };
    let out: Vec<OpenFinding> = listed_findings(&findings)
        .iter()
        .map(open_finding_of)
        .collect();
    let n = out.len();
    (out, n)
}

// ------------------------------------------------------------------------------- live run

fn run_live(mut ctx: Context) -> i32 {
    // (arena votes, C1) the consultation starts: its key, remembered for the mark at its end
    if let Some(votes) = &ctx.votes {
        let (remembered, line) = votes.start();
        ctx.votes_key = remembered;
        if let Some(line) = line {
            println!("{line}");
        }
    }
    // (0.2.5, S2 F36-6) Under the legacy folder `.eck/` a single run creates its records (the
    // handoffs directory, the task lock, the recovery record) under the folder's move lock, so it
    // cannot begin between a mover's live-run check and its rename; a panel member runs under the
    // records its panel run made.
    // (0.2.5, acceptance F57-6) The task directory and its `handoffs/` are made ready there too
    // (inside C3's project folder through handles, a link at either refusing the run before
    // anything is written); a member checks its panel's directories again, without the move lock.
    // (0.3.0) Both keep the directories' handles until this run returns: its files are written
    // through them (`c3_core::run_fs`).
    let mut start = None;
    let _member_dirs;
    if ctx.panel_member.is_some() {
        _member_dirs = match crate::state_dir::run_dirs(
            &ctx.repo_root,
            &ctx.collab_root,
            ctx.task.as_str(),
            &["handoffs"],
        ) {
            Ok(held) => held,
            Err(e) => return refuse(&format!("{e}; nothing was started")),
        };
        crate::contain::race_point("member-started");
    } else {
        match crate::state_dir::begin_run(
            &ctx.repo_root,
            &ctx.collab_root,
            ctx.task.as_str(),
            &["handoffs"],
        ) {
            Ok(s) => start = Some(s),
            Err(e) => return refuse(&e),
        }
    }
    // The roster decision line prints before the lock on a real run (`codex-consult.ps1:2968`).
    if !ctx.roster_line.is_empty() {
        println!("{}", ctx.roster_line);
    }
    if !ctx.session_line.is_empty() && ctx.panel_member.is_none() {
        println!("{}", ctx.session_line);
    }
    // (wave 27c, D11) a coordinator that parses but matches no roster entry is SAID on the console
    // of a real run (`codex-consult.ps1:2274`), not refused; the ledger already carries
    // `coordinator.in_roster: false`.
    // (wave 5) the RESOLVED identity (`Format-CoordinatorId`), and not for a `#n` that names no
    // seat here (that one has its own warning)
    if ctx.coordinator.in_roster == Some(false)
        && ctx
            .coordinator
            .unresolved
            .as_deref()
            .is_none_or(|u| u.is_empty())
    {
        println!(
            "coordinator: {} (not in the roster - no reviewer can match it)",
            c3_core::host::format_coordinator_id(&ctx.coordinator)
        );
    }
    // The `-SkipPreflight` quota warning prints before the lock (never on a dry run, which
    // never reaches `run_live`).
    if !ctx.preflight_warning.is_empty() {
        println!("WARNING: {}", super::flags::flags(&ctx.preflight_warning));
    }
    let store = FilesStore::new(ctx.collab_root.clone());
    let mut reply_rel = ctx.hf("md");
    let is_member = ctx.panel_member.is_some();
    // (wave 9, D3) a DETACHED single run holds the task lock only while it does its bookkeeping
    // (the recovery assessment, its numbers and its reservation), not for the whole reviewer turn:
    // it runs like a panel member (a member-style recovery record) and commits under the write
    // lock, so several detached runs of one task run side by side.
    let concurrent = !is_member && super::detach::is_active();
    let mut pending = match &ctx.panel_member {
        Some(m) => PendingRef::member(ctx.task.clone(), m.nn as u32),
        None => PendingRef::single(ctx.task.clone()),
    };

    // Task ownership lock: a single run takes it (fail-fast; a concurrent detached run retries for
    // up to a minute - the others hold it for moments); a panel member runs under the panel run's
    // lock and never takes one of its own (`codex-consult.ps1:3387`).
    let mut task_lock = if is_member {
        None
    } else {
        let lock_record = LockRecord::now(&ctx.task, None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            match store.take_task_lock(&ctx.task, &lock_record) {
                Ok(l) => break Some(l),
                Err(_) if concurrent && std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(_) => {
                    let lock_path = store.task_dir(&ctx.task).join(".consult.lock");
                    return refuse(&format_task_lock_refusal(&lock_path, ctx.task.as_str()));
                }
            }
        }
    };
    if concurrent {
        // the numbers are taken under the lock, past every ledger entry and reservation; a store
        // that cannot give them refuses the run (the lock is still held - nothing was reserved)
        match store.next_numbers(&ctx.task) {
            Ok(nn_n) => {
                ctx.nn = nn_n.nn;
                ctx.consult_n = nn_n.n;
            }
            Err(e) => {
                return refuse(&format!(
                    "could not allocate this run's numbers under the task lock ({e}); nothing was started."
                ))
            }
        }
        reply_rel = ctx.hf("md");
        pending = PendingRef::member(ctx.task.clone(), ctx.nn);
    }

    let runs = c3_core::lineage::format_reviewer_lineage(
        &ctx.identity.provider,
        &ctx.identity.model,
        &ctx.engine,
    );
    let mut rec = if let Some(m) = ctx.panel_member.clone() {
        // A panel member never consumes the task's other records; it accepts the reserved record
        // the panel run wrote for it (matching its spec), rewrites it as its own, checks the
        // parent is alive, then records this run's reply/consult id/launcher/engine.
        match member_accept(&store, &ctx, &pending, &m, &runs, &reply_rel) {
            Ok(r) => r,
            Err(msg) => return refuse(&msg),
        }
    } else {
        // Recovery records: read and judge every `.consult.pending*.json` of the task under the
        // lock, BEFORE anything is written (`codex-consult.ps1` ~2766). A corrupt record refuses;
        // a live process of an interrupted run refuses (its message names the pid); a dead record
        // is consumed — numbering already skipped past it (`next_numbers`), a recovered/cleared
        // line is printed and carried into the handoff, and a consumed panel-member record is
        // removed (the single-run record is overwritten by this run's reservation below).
        {
            let assessed = super::recovery::assess(&store, &ctx.task);
            if let Some(err) = assessed.error {
                return refuse(&err);
            }
            let blocking = if concurrent {
                assessed.active_message_for_detached_single()
            } else {
                assessed.active_message()
            };
            if let Some(msg) = blocking {
                return refuse(&msg);
            }
            let own = pending.file_name();
            for item in &assessed.items {
                if concurrent && item.active && item.concurrent {
                    continue; // another detached run's live reservation: not ours to judge
                }
                let line = super::recovery::run_line(item);
                println!("{TOOL}: {line}");
                ctx.recovery_lines.push(line);
                // (0.4.0) what the dead run owned goes with its record
                let task_dir = store.task_dir(&ctx.task);
                let done = release::release(&ctx.repo_root, &task_dir, &item.path, By::Recovery);
                let (lines, keep) = match done {
                    Release::Released(lines) => (lines, false),
                    Release::Nothing => (Vec::new(), false),
                    Release::Kept(why) => (why, true),
                };
                for line in lines {
                    println!("{TOOL}: {line}");
                    ctx.recovery_lines.push(line);
                }
                let is_own = item
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().eq_ignore_ascii_case(&own))
                    .unwrap_or(false);
                if is_own && keep {
                    // this run writes its own record under that name: the kept one goes under its number
                    let kept = item
                        .path
                        .with_file_name(format!(".consult.pending-{}.json", item.nn));
                    let free = !item.nn.is_empty()
                        && run_fs::metadata(&kept)
                            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
                    let moved = if free {
                        run_fs::rename(&item.path, &kept).map_err(|e| e.to_string())
                    } else {
                        Err("its number is taken".to_string())
                    };
                    if let Err(why) = moved {
                        return refuse(&format!(
                            "the recovery record {} has to stay and cannot be moved aside ({why}); nothing was started.",
                            item.path.display()
                        ));
                    }
                }
            }
        }

        // (0.4.0) the background runs the reviewer its start announced, or nothing
        if let Some(announced) = super::detach::own_lineage(1).filter(|a| *a != runs) {
            return refuse(&format!(
                "the start announced {announced}, but {runs} would run now (the reviewer's configuration changed in between); nothing was started - start the run again."
            ));
        }

        // Reserve the recovery record (`New-PendingRecord -State reserved`): this bridge's pid and
        // start time (the writer-pid liveness rule), the host and this run's numbers/reply.
        let rec = new_pending_record(PendingState::Reserved, &ctx, &reply_rel);
        if concurrent {
            // (wave 9b, F66-2) the lock is released only after the reservation is durable and read
            // back; a failure refuses here, with the lock still held and nothing reserved
            let flag = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_RESERVE_FAIL_ONCE")
                .map(PathBuf::from);
            if let Err(e) = persist_reservation(&store, &pending, &rec, flag) {
                return refuse(&format!("{e}; nothing was started."));
            }
        } else {
            let _ = store.write_pending(&pending, &rec);
        }
        // A detached single run: its one member is running now (its numbers are assigned).
        if super::detach::is_active() {
            let n = ctx.consult_n;
            let handoff = format!("{:02}", ctx.nn);
            super::detach::update_member(1, |m| {
                m.state = "running".into();
                m.n = Some(n);
                m.handoff = handoff;
            });
        }
        rec
    };
    if concurrent {
        // bookkeeping done: the reviewer turn runs without the task lock
        task_lock = None;
    }
    let _task_lock = task_lock;
    // the run's records exist (a live task lock and recovery record): the move lock goes
    if let Some(s) = &mut start {
        s.recorded();
    }
    // (F11-11) every turn transition names its stream in this run's own record
    ctx.pending_ref = Some(pending.clone());

    // The plugin fingerprints the tree AFTER the lock and recovery record exist, so the
    // `.consult.*` files under the collab dir are counted among the excluded entries
    // (`fingerprint_note`). Re-fingerprint here to match (`$revBefore` in the plugin flow).
    ctx.revision = revision::revision_info(&ctx.repo_root, Some(&ctx.collab_root));
    // (R5, F18-3) The collab-directory snapshot is taken AFTER the run's own `--diff` patch is
    // written (below, right after `prepare_review_inputs`): the bridge's own write is not a tree
    // change.

    // Peak status AT LAUNCH (the one the ledger records; the early check was call 0, this is
    // call 1). Preparation between the two may cross a window boundary: under `-OffPeakOnly` a
    // window entered since the early check stops the run here — the reservation is withdrawn
    // (nothing written under its numbers), no ledger entry.
    let launch_peak = c3_core::peak::peak_status_now(&ctx.peak_provider, 1);
    if !launch_peak.error.is_empty() {
        let left = withdraw(&mut ctx, &store, &pending, &rec);
        return refuse(&format!("{}{left}", launch_peak.error));
    }
    if ctx.o.off_peak_only && launch_peak.peak != Some(false) {
        let left = withdraw(&mut ctx, &store, &pending, &rec);
        return refuse(&format!(
            "-OffPeakOnly: {} entered its peak window before launch ({}; now {}); nothing was started.{left}",
            ctx.peak_provider, launch_peak.schedule, launch_peak.local
        ));
    }
    let (launch_warning, _) = peak_display(&ctx.peak_provider, &launch_peak);
    ctx.peak = launch_peak.peak;
    ctx.peak_schedule = launch_peak.schedule.clone();
    ctx.peak_source = launch_peak.source.clone();
    ctx.peak_evaluated_at = launch_peak.evaluated_at.clone();
    ctx.peak_warning = launch_warning;
    if !ctx.peak_warning.is_empty() {
        println!("WARNING: {}", ctx.peak_warning);
    }

    // (wave 27c, D3) the host-marker hide is transactional and fail-closed: if it cannot hide every
    // marker (only the `CODEX_CONSULT_TEST_HIDE_FAIL` hook forces this in C3), the engine start is
    // refused before launch — nothing is started, no record is written, no ledger entry.
    if let Some(why) = crate::engines::host_marker_hide_failure() {
        let left = withdraw(&mut ctx, &store, &pending, &rec);
        return refuse(&format!(
            "the {} run is refused before launch: bridge failure: {why}; nothing was started.{left}",
            ctx.engine
        ));
    }

    // (B1) The `--diff` patch and the run's throwaway worktree (the brief and the task's handoffs
    // staged into it), made ONCE before the first turn: every turn of the run - primary, read-insist,
    // continuation, repair - runs in that worktree, which is removed when the context drops after
    // the commit. A patch or worktree that cannot be made is the run's capability failure (no
    // reviewer is started). (F11-3, F11-4) A STAGING failure is a typed pre-start refusal instead,
    // made while the record is still `reserved`: the run refuses with preflight-class wording, a
    // single run withdraws its reservation, and a panel member leaves its reserved record untouched,
    // so the panel re-seats an optional seat from its reserve exactly as for a preflight refusal.
    // (0.4.0) The record names the worktree BEFORE it is made, so whoever ends or recovers this run
    // can remove it, and the phase `--status` shows.
    if ctx.diff.is_some() || ctx.isolation.is_some() {
        let named = ctx.isolation.is_some();
        let phase = match ctx.isolation.as_mut() {
            Some(plan) => {
                rec.extra
                    .insert(release::OWN_PATH.into(), plan.at.is_none().into());
                let at = plan
                    .at
                    .get_or_insert_with(crate::engines::worktree::fresh_path);
                let at = at.to_string_lossy().into_owned();
                rec.extra.insert("worktree".into(), at.into());
                "worktree"
            }
            None => "patch",
        };
        if !c3_core::spelling::plugin() {
            rec.extra.insert("phase".into(), phase.into());
            super::detach::note_phase("", phase);
        }
        if let Err(e) = store.write_pending(&pending, &rec) {
            if named {
                let left = if is_member {
                    String::new() // the panel releases it at its end
                } else {
                    withdraw(&mut ctx, &store, &pending, &rec)
                };
                return refuse(&format!(
                    "the reviewer's throwaway worktree could not be named in the recovery record ({e}); nothing was started.{left}"
                ));
            }
        }
    }
    let prepared = prepare_review_inputs(&mut ctx);
    if prepared.is_err() && !release::is_ours(&rec) {
        // the path of a resumed thread's worktree is taken: what lies there is not this run's
        rec.extra.shift_remove("worktree");
        let _ = store.write_pending(&pending, &rec);
    }
    let setup_failure = match prepared {
        Ok(()) => {
            // (R5) the prompt as the reviewer gets it: the patch's content-named path and its
            // redaction count, what was staged, the links the checkout lost
            finalize_prompt(&mut ctx);
            None
        }
        Err(super::reviewed::SetupError::Capability(msg)) => Some(msg),
        Err(super::reviewed::SetupError::Refused(msg)) => {
            let left = if is_member {
                String::new() // the panel releases it at its end
            } else {
                withdraw(&mut ctx, &store, &pending, &rec)
            };
            return refuse(&format!("{msg}{left}"));
        }
    };
    // The collab-directory snapshot (`$collabBefore`), taken after the reserved record, the tree
    // fingerprint and (R5, F18-3) the run's own `--diff` patch, before launch — the read-only tree
    // check compares it after the last turn (agy/muse only; `.consult.*` control files are
    // excluded). `codex-consult.ps1:3661`.
    let collab_before = if ctx.is_codex() {
        std::collections::HashMap::new()
    } else {
        crate::engines::tree_check::collab_snapshot(&ctx.collab_root)
    };

    // (3) launching — from here on a crash may leave a codex process whose pid is not yet
    // recorded; the next run then scans the tree (`codex-consult.ps1:3299`).
    rec.state = PendingState::Launching;
    rec.extra.shift_remove("phase");
    release::name_temp_files(
        &mut rec,
        &[ctx.last_msg_path.clone(), ctx.stderr_path.clone()],
    );
    rec.note = format!(
        "{} is being started; its pid is not recorded yet",
        ctx.engine
    );
    let _ = store.write_pending(&pending, &rec);

    // muse takes its prompt through `--prompt-file`: write it (UTF-8, no BOM) before launch.
    // (0.2.16, W2a-9) the guard removes it when this run returns - after the last secondary turn,
    // and on every refusal, error return or panic in between.
    let _prompt_guard = secondary::TempPromptFile::guard(ctx.prompt_file.clone());
    if let Some(pf) = &ctx.prompt_file {
        if let Err(e) = c3_core::store::write_text_atomic(pf, ctx.prompt_text.as_bytes()) {
            let left = withdraw(&mut ctx, &store, &pending, &rec);
            return refuse(&format!("could not write the prompt file: {e}{left}"));
        }
    }

    // (0.6.0, wave 29b, E4) a child environment that must not start (claude auth endpoint without
    // its endpoint or its token: the CLI would fall back to the local login) - nothing starts.
    if ctx.engine == "claude" {
        let ce =
            crate::engines::claude_auth::child_env(&ctx.engine_auth, ctx.engine_endpoint.as_ref());
        if !ce.problem.is_empty() {
            let left = withdraw(&mut ctx, &store, &pending, &rec);
            return refuse(&format!(
                "the claude run is refused before launch: the claude engine's child environment is not usable: {}; nothing was started.{left}",
                ce.problem
            ));
        }
    }
    // The cmd.exe `%`-argument hazard (F02-14): a `.cmd`/`.bat` engine launcher with a `%` in any
    // argument would have cmd.exe expand `%VAR%`. Refuse before launch (nothing started).
    if !ctx.is_codex() {
        let hazard = cmd_argv_hazard(&ctx.engine_launcher, &ctx.argv);
        if !hazard.is_empty() {
            let left = withdraw(&mut ctx, &store, &pending, &rec);
            return refuse(&format!(
                "the {} run is refused before launch: {hazard}; nothing was started.{left}",
                ctx.engine
            ));
        }
    }

    // A panel member re-checks its parent right before launching its reviewer (D1,
    // `codex-consult.ps1:3973`): if the panel run died during the member's preflight, the member
    // stops here, withdraws its record, and starts nothing.
    // TEST HOOK (test mode only): CODEX_CONSULT_TEST_MEMBER_LAUNCH_MARK=<file> is written (this pid)
    // when a member reaches this point, and CODEX_CONSULT_TEST_MEMBER_LAUNCH_PAUSE_MS=<ms> pauses it
    // here - the harness kills the panel run inside that pause (harness-panel SPEC, D1).
    if let Some(m) = &ctx.panel_member {
        if let Some(mark) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_MEMBER_LAUNCH_MARK") {
            if !mark.trim().is_empty() {
                let _ = run_fs::write(mark.trim(), std::process::id().to_string());
            }
        }
        if let Some(ms) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_MEMBER_LAUNCH_PAUSE_MS") {
            if let Ok(ms) = ms.trim().parse::<u64>() {
                if ms > 0 {
                    std::thread::sleep(Duration::from_millis(ms));
                }
            }
        }
        if !crate::liveness::proc::pid_alive(m.parent_pid as u32, &m.parent_start_time) {
            let parent = m.parent_pid;
            let left = withdraw(&mut ctx, &store, &pending, &rec);
            return refuse(&format!(
                "the review panel run that launched this member (pid {parent}) is gone; this member stopped before starting {} - nothing was started.{left}",
                ctx.engine
            ));
        }
    }

    // (4) running — the callback flips the record to `running` right after the child spawns,
    // recording its pid and start time so the next run detects an interrupted-run process.
    let events_rel_for_record = c3_core::paths::repo_relative(&ctx.repo_root, &ctx.events_path)
        .unwrap_or_else(|| ctx.events_path.to_string_lossy().to_string());
    let rec_arc = std::sync::Arc::new(std::sync::Mutex::new(rec));
    // (rows (e)) The registration write can fail (a real I/O error, or the
    // `CODEX_CONSULT_TEST_REGISTER_FAIL` hook). When it does, the run FAILS CLOSED: the just-spawned
    // child tree is stopped by pid, the record is left at `launching`, and the outcome says the
    // engine could not be registered. The error travels back to `finish` through this cell.
    let register_error: std::sync::Arc<std::sync::Mutex<Option<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let on_running: std::sync::Arc<crate::engines::subprocess::OnRunning> = {
        let cb_store = store.clone();
        let cb_pending = pending.clone();
        let cb_rec = std::sync::Arc::clone(&rec_arc);
        let cb_events = events_rel_for_record.clone();
        let cb_error = std::sync::Arc::clone(&register_error);
        std::sync::Arc::new(move |child_pid: u32, child_start: String, launch| {
            // A forced failure (test hook) or a real write failure of the `running` record.
            let forced = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_REGISTER_FAIL")
                .map(|v| !v.trim().is_empty() && v.trim() != "0")
                .unwrap_or(false);
            if let Ok(mut r) = cb_rec.lock() {
                r.state = PendingState::Running;
                r.child_pid = Some(child_pid);
                r.child_start_time = child_start;
                r.events = cb_events.clone();
                r.note = String::new();
                let started = crate::engines::subprocess::parse_start(&r.child_start_time);
                let write = if forced {
                    Err("injected: registration write failed".to_string())
                } else {
                    cb_store
                        .write_pending(&cb_pending, &r)
                        .map_err(|e| e.to_string())
                };
                if let Err(err) = write {
                    // Fail closed: stop the child tree by pid, leave the record at `launching`.
                    // The turn that started it still holds it.
                    let left =
                        crate::engines::subprocess::kill_tree_by_pid(child_pid, launch, started);
                    r.state = PendingState::Launching;
                    r.child_pid = None;
                    r.child_start_time = String::new();
                    r.note =
                        "the engine process could not be registered; it was stopped".to_string();
                    let _ = cb_store.write_pending(&cb_pending, &r);
                    if let Ok(mut slot) = cb_error.lock() {
                        *slot = Some(match left {
                            Some(why) => {
                                format!("{err}; not everything below it may be stopped: {why}")
                            }
                            None => err,
                        });
                    }
                }
            }
        })
    };

    // The consultation's start time (`$startedAt`, `codex-consult.ps1:3992`), captured just before
    // the turn launches — the ledger's `when`. A panel member captures its OWN start here, so
    // concurrent members share a close `when` while the slower one commits (`finished_at`) later.
    let when_iso = iso_now();

    // (wave 26b, D13) register this run on its endpoint in the machine-wide health file while its
    // engine turn runs, so panels of other repositories count it against the endpoint's parallel
    // limit. Removed after the run finishes (below); a failed update only warns.
    let health_path = if ctx.identity.resolved {
        c3_core::health::machine_health_path(&providers::get_codex_home())
    } else {
        None
    };
    let (bridge_pid, _bridge_start) = crate::liveness::proc::bridge_identity();
    if let Some(hp) = &health_path {
        let (bpid, bstart) = crate::liveness::proc::bridge_identity();
        let row = c3_core::health::MachineRunning {
            endpoint: ctx.identity.fingerprint.clone(),
            label: ctx.identity.provider.clone(),
            pid: bpid,
            start_time: bstart,
            repo: ctx.repo_root.to_string_lossy().to_string(),
            task: ctx.o.task.clone(),
            nn: format!("{:02}", ctx.nn),
            panel: ctx
                .panel_member
                .as_ref()
                .map(|m| m.id.clone())
                .unwrap_or_default(),
            since: iso_now(),
            // (wave 29b, E16) with the roster entry's plan: a panel elsewhere counts it against
            // the plan
            plan: ctx.plan.clone(),
        };
        let _ = c3_core::health::register_machine_running(hp, row, &|pid, st| {
            crate::liveness::proc::pid_alive(pid, st)
        });
    }

    // (wave 26c, D1) remove a stale kick file and its acknowledgement of THIS run's number before
    // the primary turn, so a leftover from a prior run of the same handoff never fires.
    let _ = run_fs::remove_file(&ctx.kick_path);
    let _ = run_fs::remove_file(crate::engines::subprocess::kick_ack_path(&ctx.kick_path));

    // Run the primary turn through the selected engine adapter. (wave 3e, F30-2) Its kill writes
    // the record that names the tree BEFORE the kill (the site's hook).
    let kill_site = KillSite::new(
        store.clone(),
        pending.clone(),
        rec_arc.lock().map(|r| r.clone()).unwrap_or_default(),
        &ctx.identity.model,
    );
    let main_kill_hook = kill_site.hook("main turn");
    let primary = match &setup_failure {
        Some(msg) => Ok(setup_failure_outcome(msg)),
        None => {
            note_turn_stream(&ctx, "main", "events.jsonl");
            run_primary_turn(&ctx, Some(on_running), Some(main_kill_hook))
        }
    };
    let (outcome, detail) = match primary {
        Ok(r) => r,
        Err(e) => {
            let rec = rec_arc.lock().map(|r| r.clone()).unwrap_or_default();
            let left = withdraw(&mut ctx, &store, &pending, &rec);
            if let Some(hp) = &health_path {
                let _ = c3_core::health::unregister_machine_running(hp, bridge_pid, &|pid, st| {
                    crate::liveness::proc::pid_alive(pid, st)
                });
            }
            return refuse(&format!("{e}{left}"));
        }
    };

    let base_record = rec_arc.lock().map(|r| r.clone()).unwrap_or_default();
    let register_failure = register_error.lock().ok().and_then(|g| g.clone());
    let code = finish(Finish {
        ctx,
        store,
        pending,
        outcome,
        base_record,
        detail,
        collab_before,
        when_iso,
        register_failure,
        kill_site,
    });
    if let Some(hp) = &health_path {
        let _ = c3_core::health::unregister_machine_running(hp, bridge_pid, &|pid, st| {
            crate::liveness::proc::pid_alive(pid, st)
        });
    }
    code
}

/// (F11-11) A turn of the run starts: its event stream (`suffix`: the handoff file suffix, e.g.
/// `continue.events.jsonl`) is named, on disk, wherever a death record of THIS run looks for it -
/// the run's own recovery record (its `events`, only when the record is this run's: same consult
/// id; a panel member's record is keyed by its seat) and, for a detached single run, its status
/// record ([`super::detach::note_engine_stream`]). Best-effort: a failed write changes nothing
/// else.
pub(super) fn note_turn_stream(ctx: &Context, turn: &str, suffix: &str) {
    let rel = ctx.hf(suffix);
    let abs = ctx.hpath(suffix).to_string_lossy().to_string();
    if let Some(p) = &ctx.pending_ref {
        let store = FilesStore::new(ctx.collab_root.clone());
        let path = store_pending_path(&store, p);
        if let Some(mut rec) = run_fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<PendingRecord>(&b).ok())
        {
            if rec.consult_id == ctx.consult_id && rec.events != rel {
                rec.events = rel;
                let _ = store.write_pending(p, &rec);
            }
        }
    }
    let note = || super::detached::StreamNote {
        consult_id: ctx.consult_id.clone(),
        handoff: format!("{:02}", ctx.nn),
        turn: turn.to_string(),
        events_file: abs.clone(),
        partial_hint: format!(
            "the raw event stream of the {turn} turn is at {abs} (it may hold a usable reply)"
        ),
    };
    if ctx.panel_member.is_some() {
        // (0.2.5 R8, F10-7) a panel member notes its stream too, keyed by its handoff number: a
        // member that dies in a later turn is then described by its own stream
        super::detach::note_member_stream(&ctx.collab_root.join(ctx.task.as_str()), &note());
    } else if super::detach::is_active() {
        super::detach::note_engine_stream(note());
    }
}

/// (B1) Write the `--diff` patch (its sha256 then known) and make + stage the run's throwaway
/// worktree. `Err(Capability)` when the patch or the worktree cannot be made (the run records a
/// capability failure and starts no reviewer); `Err(Refused)` when staging cannot be done safely
/// (F11-3, F11-4: the run is refused before launch with preflight-class wording).
fn prepare_review_inputs(ctx: &mut Context) -> Result<(), super::reviewed::SetupError> {
    if let Some(d) = ctx.diff.as_mut() {
        super::reviewed::write_patch(d, &ctx.repo_root, &ctx.collab_root)
            .map_err(super::reviewed::SetupError::Capability)?;
        // (0.2.5 D1, F18-4 / F19-2 / F20-6) the operator sees which untracked files the patch
        // carries - (0.2.5 R8) by default, which ones it left out - before the reviewer starts;
        // (F51-5 / F53-7) kept as a run warning too, so the handoff header and the ledger say it
        // where stderr is a log file (a detached run, an MCP call)
        if let Some(n) = super::reviewed::untracked_notice(d) {
            eprintln!("{TOOL}: {}", super::flags::flags(&n));
            ctx.run_warnings.push(n);
        }
    }
    if let Some(plan) = &ctx.isolation {
        let inputs = super::reviewed::StageInputs {
            repo_root: &ctx.repo_root,
            collab_root: &ctx.collab_root,
            task: ctx.task.as_str(),
            brief_ref: &ctx.brief_ref,
            brief_path: ctx.brief_path.as_deref(),
            engine: &ctx.engine,
            artifacts: &ctx.artifact_rels,
        };
        let tree = super::reviewed::setup_review_tree(plan, &inputs)?;
        // (0.2.5 R8, F51-2) the handoff and the ledger name the brief bytes the reviewer reads:
        // the ones the staging wrote, and the commit it took them from (none: the live file)
        if let Some((sha, from)) = tree.staged_brief() {
            ctx.brief_sha = sha.clone();
            ctx.brief_from_revision = from.clone();
        }
        // (0.4.0) from here on the tree goes only through [`release`], and a reviewer that outlives
        // this process keeps it
        let mut tree = tree;
        tree.retain();
        let named = crate::setup::branches::record_throwaway_task(
            tree.path(),
            &ctx.collab_root.join(ctx.task.as_str()),
        );
        ctx.review_tree = Some(tree);
        named.map_err(|why| {
            super::reviewed::SetupError::Capability(format!(
                "the task of the reviewer's throwaway worktree could not be recorded: {why}"
            ))
        })?;
    }
    Ok(())
}

/// (0.4.0) End a run before its reviewer: the worktree it may have made and its reservation go.
/// Returns what the refusal adds when something had to stay (`""`: nothing did).
fn withdraw(
    ctx: &mut Context,
    store: &FilesStore,
    pending: &PendingRef,
    rec: &PendingRecord,
) -> String {
    if rec.child_pid.is_none() && rec.state != PendingState::Reserved {
        // nothing was started: no search for a process of it
        let mut rec = rec.clone();
        rec.state = PendingState::Reserved;
        let _ = store.write_pending(pending, &rec);
    }
    // the record names the worktree: it goes with it
    drop(ctx.review_tree.take());
    let path = store_pending_path(store, pending);
    match release::release(
        &ctx.repo_root,
        &store.task_dir(&ctx.task),
        &path,
        By::Recovery,
    ) {
        Release::Kept(why) => format!(
            " Its recovery record {} stays: {}.",
            path.display(),
            why.join("; ")
        ),
        _ => String::new(),
    }
}

/// (R5) Re-assemble the prompt once the run's `--diff` patch and throwaway worktree exist: the
/// patch line names the content-named file and its redaction count (F19-2, F19-3); the `--rev`
/// paragraph names the task's handoffs only when a `handoffs/` directory was actually staged
/// (F18-7); the links the checkout lost because they led outside the worktree are counted and named
/// as data (F18-6). Collab entries skipped because they are links (F18-5) become a run warning.
fn finalize_prompt(ctx: &mut Context) {
    if let Some(d) = ctx.diff.as_ref().filter(|d| d.written()) {
        ctx.prompt_plan.diff_line = super::reviewed::diff_prompt_line(d);
    }
    if let (Some(plan), Some(t)) = (&ctx.isolation, &ctx.review_tree) {
        let mut line = if plan.is_rev() {
            let staged = if t.handoffs_staged() {
                c3_core::paths::repo_relative(
                    &ctx.repo_root,
                    &ctx.collab_root.join(ctx.task.as_str()),
                )
                .filter(|r| crate::engines::worktree::stageable_rel(r))
            } else {
                None
            };
            crate::engines::worktree::rev_prompt_line(
                t.sha(),
                &plan.rev,
                &ctx.brief_ref,
                staged.as_deref(),
            )
        } else {
            ctx.prompt_plan.isolation_line.clone()
        };
        let mut links = crate::engines::worktree::outside_links_sentence(t.outside_links());
        let copied = super::reviewed::staged_artifacts_sentence(t.staged_artifacts());
        if !copied.is_empty() {
            if !links.is_empty() {
                links.push(' ');
            }
            links.push_str(&copied);
        }
        if !links.is_empty() {
            if line.is_empty() {
                line = format!(
                    "Isolation: your working directory is a throwaway git worktree of the committed HEAD {}, not the live checkout.",
                    t.sha().chars().take(12).collect::<String>()
                );
            }
            line.push(' ');
            line.push_str(&links);
        }
        ctx.prompt_plan.isolation_line = line;
        if t.links_skipped() > 0 {
            let w = format!(
                "{} entr(y/ies) of the task's collab files are links (a symlink or a junction) and were not staged into the reviewer's throwaway worktree: nothing is read through a link",
                t.links_skipped()
            );
            println!("WARNING: {}", super::flags::flags(&w));
            ctx.run_warnings.push(w);
        }
    }
    ctx.prompt_text = ctx.prompt_plan.assemble();
}

/// (0.4.0) Whether the last run of codex thread `thread` was stopped by C3's own quota budget.
fn stopped_by_bridge(entries: &[c3_core::ledger::LedgerEntry], thread: &str) -> bool {
    entries
        .iter()
        .rev()
        .find(|e| e.thread == thread)
        .and_then(|e| e.budget.as_ref())
        .and_then(|b| b.get("stopped"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// (B1) The primary "turn" of a run whose patch or worktree could not be made: a capability
/// failure with no child (nothing was started).
fn setup_failure_outcome(msg: &str) -> (AttemptOutcome, EngineDetail) {
    (
        AttemptOutcome::ProviderFailure {
            failure: c3_core::ledger::ProviderFailure {
                class: "capability".into(),
                message: msg.to_string(),
                ..Default::default()
            },
            exit_code: None,
        },
        EngineDetail {
            turn_outcome: format!("failed: {msg}"),
            forced_class: "capability".into(),
            ..EngineDetail::default()
        },
    )
}

/// Run the primary turn through the selected engine (codex/agy/muse) and normalize the outcome
/// plus the engine detail.
fn run_primary_turn(
    ctx: &Context,
    on_running: Option<std::sync::Arc<crate::engines::subprocess::OnRunning>>,
    // (wave 3e, F30-2) the main turn's kill writes its record BEFORE the kill
    on_kill: Option<crate::engines::subprocess::KillHook>,
) -> Result<(AttemptOutcome, EngineDetail), String> {
    let primary = TurnFiles {
        events: ctx.events_path.clone(),
        stderr: ctx.stderr_path.clone(),
    };
    match ctx.engine.as_str() {
        "agy" => {
            let eng = crate::engines::agy::AgyEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                no_network: false,
                models_timeout_sec: 45,
                stall_sec: ctx.stall_sec,
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the agy run could not be planned: {e:?}"))?;
            let mut d = agy_detail(&run.turn);
            // The denied tool / action come from the events (the retry prompt names them).
            let ev = crate::engines::agy::read_agy_events(
                &run_fs::read_to_string(&ctx.events_path).unwrap_or_default(),
                true,
            );
            d.tool_name = ev.tool_name;
            d.denied_action = ev.denied_action;
            d.agy_tool_names = ev.tool_names;
            d.agy_writing_tools = ev.writing_tool_names;
            Ok((run.outcome, d))
        }
        "muse" => {
            let eng = crate::engines::muse::MuseEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the muse run could not be planned: {e:?}"))?;
            let msp = muse_msp_version(&ctx.events_path);
            let mut d = muse_detail(&run.turn);
            d.msp_schema_version = msp;
            Ok((run.outcome, d))
        }
        "grok" => {
            let eng = crate::engines::grok::GrokEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                purpose: ctx.o.purpose.clone(),
                raw: ctx.r.raw,
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the grok run could not be planned: {e:?}"))?;
            // `grok_detail` carries `review_guard`/`tool_calls` (the read-insist inputs).
            Ok((run.outcome, grok_detail(&run.turn)))
        }
        "kimi" => {
            let eng = crate::engines::kimi::KimiEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                purpose: ctx.o.purpose.clone(),
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the kimi run could not be planned: {e:?}"))?;
            Ok((run.outcome, kimi_detail(&run.turn)))
        }
        "vibe" => {
            let eng = crate::engines::vibe::VibeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                purpose: ctx.o.purpose.clone(),
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the vibe run could not be planned: {e:?}"))?;
            Ok((run.outcome, vibe_detail(&run.turn)))
        }
        "mcode" => {
            let eng = crate::engines::mcode::McodeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                purpose: ctx.o.purpose.clone(),
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the mcode run could not be planned: {e:?}"))?;
            Ok((run.outcome, mcode_detail(&run.turn)))
        }
        "zcode" => {
            let eng = crate::engines::zcode::ZcodeEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                purpose: ctx.o.purpose.clone(),
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the zcode run could not be planned: {e:?}"))?;
            Ok((run.outcome, zcode_detail(&run.turn)))
        }
        "mimo" => {
            let eng = crate::engines::mimo::MimoEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                project: ctx.repo_root.clone(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                purpose: ctx.o.purpose.clone(),
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
                endpoint: ctx.engine_endpoint.clone(),
                api_billing_accepted: ctx.engine_api_billing_accepted,
                endpoint_from_roster: ctx.engine_endpoint_from_roster,
                login_provider: ctx.engine_login_provider.clone(),
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the mimo run could not be planned: {e:?}"))?;
            Ok((run.outcome, mimo_detail(&run.turn)))
        }
        "qwen" => {
            let eng = crate::engines::qwen::QwenEngine {
                launcher: ctx.engine_launcher.clone(),
                cwd: ctx.engine_cwd(),
                project: ctx.repo_root.clone(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                purpose: ctx.o.purpose.clone(),
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
                resume_note: ctx.resume_note(),
                endpoint: ctx.engine_endpoint.clone(),
                api_billing_accepted: ctx.engine_api_billing_accepted,
                endpoint_from_roster: ctx.engine_endpoint_from_roster,
            };
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the qwen run could not be planned: {e:?}"))?;
            Ok((run.outcome, qwen_detail(&run.turn)))
        }
        "claude" => {
            let eng = claude_engine(
                ctx,
                primary,
                TurnFiles::default(),
                ctx.stall_sec,
                Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
            );
            let mode = resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity);
            let turn = engine_turn(ctx, make_live_request_engine(ctx, mode), TurnKind::Primary);
            let run = eng
                .run_detailed(&turn)
                .map_err(|e| format!("the claude run could not be planned: {e:?}"))?;
            Ok((run.outcome.clone(), claude_detail(&run)))
        }
        "http" => {
            // The http engine has no subprocess: it builds a reviewer pack, runs the billing/key
            // guard, retains the pack, and sends one OpenAI-compatible request. The whole run path
            // lives in `consult::http`; here it just yields the outcome and the ledger's
            // provider_config (applied to the identity in `finish`).
            let seat = crate::consult::http::run_seat(ctx)?;
            let d = EngineDetail {
                turn_outcome: seat.bridge_outcome,
                reply: seat.reply_text,
                http_provider_config: Some(seat.provider_config),
                warnings: seat.warnings,
                http_secondary: seat.secondary,
                ..EngineDetail::default()
            };
            Ok((seat.outcome, d))
        }
        _ => {
            let eng = CodexEngine {
                launcher: ctx.launcher.clone(),
                cwd: ctx.engine_cwd(),
                primary,
                secondary: TurnFiles::default(),
                stall_sec: ctx.stall_sec,
                kick_path: Some(ctx.kick_path.clone()),
                on_running,
                on_kill,
                // (wave 8 = plugin wave 30, T15) the stall watch also reads the run's rollout;
                // (C3 0.2.4) the sub-agent guard is on when the bridge turned sub-agents off
                budget: crate::engines::subprocess::BudgetWatch::of(
                    ctx.budget.percent,
                    &providers::get_codex_home(),
                    ctx.subagents_allowed == Some(false),
                ),
            };
            let request = make_live_request(ctx);
            let turn = TurnRequest {
                request,
                consultation: ConsultationId(ctx.consult_id.clone()),
                attempt: c3_core::engine::AttemptId(ctx.consult_id.clone()),
                kind: TurnKind::Primary,
                continuation: None,
            };
            use c3_core::engine::Engine;
            let outcome = eng
                .run(&turn)
                .map_err(|e| format!("the codex run could not be planned: {e}"))?;
            Ok((outcome, EngineDetail::default()))
        }
    }
}

/// `Get-CmdArgvHazard` (F02-14): a `.cmd`/`.bat` launcher with a `%` in any argument. Returns the
/// hazard note (empty when safe).
pub(crate) fn cmd_argv_hazard(launcher: &str, argv: &[String]) -> String {
    let ext = Path::new(launcher)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if launcher.is_empty() || (ext != "cmd" && ext != "bat") {
        return String::new();
    }
    let bad: Vec<&String> = argv.iter().filter(|a| a.contains('%')).collect();
    if bad.is_empty() {
        return String::new();
    }
    let first2 = bad
        .iter()
        .take(2)
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "the launcher {launcher} is a cmd.exe script and {} argument(s) contain '%' ({first2}): cmd.exe would expand %VAR% in them; set TEMP and TMP to a directory without '%', or point -EngineExe at the CLI's .exe",
        bad.len()
    )
}

/// A fresh recovery record for this run (`New-PendingRecord`): this bridge's pid/start/host
/// (the writer-pid liveness rule) plus the run's numbers, reply and launcher.
fn new_pending_record(state: PendingState, ctx: &Context, reply_rel: &str) -> PendingRecord {
    // The bridge that wrote the record (the writer-pid liveness rule): c3's own pid in production,
    // the shim's pid under the harnesses.
    let (pid, start_time) = crate::liveness::proc::bridge_identity();
    PendingRecord {
        state,
        n: ctx.consult_n,
        nn: format!("{:02}", ctx.nn),
        reply: reply_rel.to_string(),
        consult_id: ctx.consult_id.clone(),
        started: iso_now(),
        pid,
        start_time,
        host: pending_host(),
        launcher: if ctx.is_codex() {
            ctx.launcher.clone()
        } else {
            ctx.engine_launcher.clone()
        },
        engine: ctx.engine.clone(),
        ..Default::default()
    }
}

fn pending_host() -> String {
    c3_core::host::machine_name()
}

/// `Enter-TaskLock`'s refusal (`codex-consult-common.ps1:7160`): the task lock is held. Re-read
/// the informational lock record briefly and name a pid only while it is alive; a panel holder is
/// named (`review panel <short>`). Byte-identical to the plugin's message.
pub(crate) fn format_task_lock_refusal(lock_path: &Path, task: &str) -> String {
    let mut who = "a live process".to_string();
    for attempt in 0..8 {
        if let Ok(bytes) = run_fs::read(lock_path) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                let pid = v.get("pid").and_then(|x| x.as_i64()).unwrap_or(0);
                let start = v.get("start_time").and_then(|x| x.as_str()).unwrap_or("");
                if pid > 0 && crate::liveness::proc::pid_alive(pid as u32, start) {
                    let host = v.get("host").and_then(|x| x.as_str()).unwrap_or("?");
                    let started = v.get("started").and_then(|x| x.as_str()).unwrap_or("?");
                    who = format!("pid {pid} on {host} since {started}");
                    if let Some(panel) = v
                        .get("panel")
                        .and_then(|x| x.as_str())
                        .filter(|s| !s.is_empty())
                    {
                        who += &format!(" (review panel {})", &panel[..panel.len().min(8)]);
                    }
                    break;
                }
            }
        }
        if attempt < 7 {
            std::thread::sleep(Duration::from_millis(125));
        }
    }
    format!(
        "another consultation or status update for task '{task}' is running: {} is held open by {who}. Wait for it to finish; the lock is released when that process exits.",
        lock_path.display()
    )
}

/// The write-lock refusal message (`Enter-WriteLock`, D3): `the write lock '<path>' of task
/// '<task>' was not acquired within <N> s: it is held open by pid <pid> on <host> since <started>`
/// (naming the live holder), else `... by a live process`. The timeout is the current
/// `write_lock_timeout_secs()`.
pub(crate) fn format_write_lock_refusal(wl_path: &Path, task: &str) -> String {
    let secs = c3_core::store::write_lock_timeout_secs();
    let mut who = "a live process".to_string();
    if let Ok(bytes) = run_fs::read(wl_path) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            let pid = v.get("pid").and_then(|x| x.as_i64()).unwrap_or(0);
            let start = v.get("start_time").and_then(|x| x.as_str()).unwrap_or("");
            if pid > 0 && crate::liveness::proc::pid_alive(pid as u32, start) {
                let host = v.get("host").and_then(|x| x.as_str()).unwrap_or("?");
                let started = v.get("started").and_then(|x| x.as_str()).unwrap_or("?");
                who = format!("pid {pid} on {host} since {started}");
            }
        }
    }
    format!(
        "the write lock '{}' of task '{task}' was not acquired within {secs} s: it is held open by {who}",
        wl_path.display()
    )
}

/// Survivor entries `{pid, start_time, name}` for the pids a timeout kill left alive
/// (`New-SurvivorEntries`); a pid already gone is left out so a reused pid is never mistaken
/// for the survivor later.
fn survivor_entries(pids: &[u32]) -> Vec<serde_json::Value> {
    // `New-SurvivorEntries`: { pid, start_time, name } per pid (`Get-ProcessInfo`); a pid that is
    // already gone is left out
    pids.iter()
        .filter_map(|&pid| {
            crate::liveness::proc::process_info(pid).map(|info| {
                serde_json::json!({ "pid": pid, "start_time": info.start, "name": info.name })
            })
        })
        .collect()
}

fn make_live_request(ctx: &Context) -> Request {
    let o = &ctx.o;
    let sandbox = if o.sandbox.is_empty() {
        "read-only".to_string()
    } else {
        o.sandbox.clone()
    };
    let schema_arg = if ctx.transport.transport == "output-schema" {
        ctx.schema_path.clone()
    } else {
        None
    };
    Request {
        prompt: ctx.prompt_text.clone(),
        brief_path: ctx.brief_path.clone(),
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
        engine: EngineKind::Codex,
        effort: ctx.effort.sent.clone(),
        timeout_sec: ctx.r.timeout_sec as f64,
        mode: resolved_mode(&ctx.effective_mode, &ctx.parent_thread, &ctx.identity),
        sandbox,
        schema_path: schema_arg,
        extra_config: with_context_config(&ctx.r.extra_config, &ctx.context_config),
        agent_config: bridge_config_for(EngineKind::Codex, &ctx.r.extra_config),
        output_last_message: Some(ctx.last_msg_path.clone()),
        prompt_file: None,
        max_model_steps: None,
        new_thread: None,
        add_dirs: Vec::new(),
    }
}

/// (wave 9b, F66-2) Write a run's reservation (the recovery record that carries its numbers)
/// durably - the store's atomic write syncs the file before the rename - and READ IT BACK; on any
/// failure the file is removed and the error returned, so the caller still holds the task lock and
/// refuses cleanly. Test hook `CODEX_CONSULT_TEST_RESERVE_FAIL_ONCE=<flag file>`: when the file
/// exists it is deleted and this call fails once.
pub(crate) fn persist_reservation(
    store: &FilesStore,
    pending: &PendingRef,
    rec: &PendingRecord,
    fail_once_flag: Option<PathBuf>,
) -> Result<(), String> {
    let path = store_pending_path(store, pending);
    if let Some(flag) = fail_once_flag {
        if flag.is_file() && run_fs::remove_file(&flag).is_ok() {
            return Err("could not write this run's reservation (test hook)".to_string());
        }
    }
    if run_fs::exists(&path) {
        return Err(format!(
            "the reservation file {} already exists (another run holds these numbers)",
            path.display()
        ));
    }
    store.write_pending(pending, rec).map_err(|e| {
        format!(
            "could not write this run's reservation {} ({e})",
            path.display()
        )
    })?;
    let back = crate::liveness::pending::read_pending_file(&path);
    let ok = back.error.is_none()
        && back.record.as_ref().is_some_and(|r| {
            r.get("n").and_then(|v| v.as_i64()) == Some(rec.n)
                && r.get("nn").and_then(|v| v.as_str()) == Some(rec.nn.as_str())
        });
    if !ok {
        let _ = run_fs::remove_file(&path);
        return Err(format!(
            "this run's reservation {} could not be read back as written",
            path.display()
        ));
    }
    Ok(())
}

fn store_pending_path(store: &FilesStore, pending: &PendingRef) -> PathBuf {
    store.task_dir(&pending.task).join(pending.file_name())
}

/// (Muse, review-2026-10-30) Every agy tool step of the whole run: the primary turn's (already in
/// `detail`) plus each secondary turn's event stream that exists (the denial retry, the timeout
/// continuation, the engine format repair) - the names, and (A1) the steps that may have written as
/// decided from each step's own tool-log entry. Empty / non-agy runs return the primary's unchanged.
fn aggregate_agy_tool_log(ctx: &Context, detail: &EngineDetail) -> tree::AgyToolLog {
    let mut log = tree::AgyToolLog {
        names: detail.agy_tool_names.clone(),
        writing: detail.agy_writing_tools.clone(),
    };
    if ctx.engine == "agy" {
        for rel in [
            "denial-retry.events.jsonl",
            "continue.events.jsonl",
            "repair.events.jsonl",
        ] {
            let p = ctx.hpath(rel);
            if run_fs::is_file(&p) {
                let text = run_fs::read_to_string(&p).unwrap_or_default();
                let ev = crate::engines::agy::read_agy_events(&text, true);
                log.names.extend(ev.tool_names);
                log.writing.extend(ev.writing_tool_names);
            }
        }
    }
    log
}

/// (A1) The prior findings a reply is judged against (its prior-blocker dispositions, the ACCEPT
/// checks and the handoff's `(prior, ...)` blocker lines): every finding of the store as it stands
/// (fresh status), narrowed for a panel member to the ids of the pre-panel snapshot it was shown
/// (`listed`), so a sibling's finding filed during the panel is never "prior" to it. `None` for a
/// single run keeps the whole store.
fn run_open_priors(
    existing: Option<&c3_core::findings::FindingsFile>,
    listed: Option<&[String]>,
) -> Vec<super::semantics::OpenPrior> {
    existing
        .map(|f| {
            f.findings
                .iter()
                .filter(|fd| listed.is_none_or(|ids| ids.contains(&fd.id)))
                .map(|fd| super::semantics::OpenPrior {
                    id: fd.id.clone(),
                    severity: fd.severity.clone(),
                    status: fd.status().as_str().to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// (F11-6) What a reply's prior findings are judged against.
struct PriorView {
    /// The prior findings of the semantics (status and severity as the reviewer was shown them).
    open_priors: Vec<super::semantics::OpenPrior>,
    /// The ids a prior report may name (`None`: every id of the store - only without records).
    reportable: Option<Vec<String>>,
    /// The records the run was shown (empty only for a member spec without records).
    records: Vec<crate::panel::member::ListedFinding>,
}

/// (F11-6, F10-4, 0.2.5 D1) The prior view of a run, ONE path for a panel member and a single run:
/// a run that carries the immutable records of the findings it was shown (`shown` - a member's spec,
/// a single run's snapshot taken at its start: [`Context::shown_priors`]) is judged against THOSE -
/// the status and severity it was shown, whatever a sibling or another process wrote to the store
/// since - and may report only on those ids; a member spec without records narrows the live store
/// by `listed_ids` ([`run_open_priors`]).
fn member_prior_view(
    shown: Option<&[crate::panel::member::ListedFinding]>,
    member: Option<&crate::panel::member::MemberSpec>,
    existing: Option<&c3_core::findings::FindingsFile>,
) -> PriorView {
    if let Some(records) = shown {
        return PriorView {
            open_priors: records
                .iter()
                .map(|r| super::semantics::OpenPrior {
                    id: r.id.clone(),
                    severity: r.severity.clone(),
                    status: r.status.clone(),
                })
                .collect(),
            reportable: Some(records.iter().map(|r| r.id.clone()).collect()),
            records: records.to_vec(),
        };
    }
    let listed = member.map(|m| m.listed_ids.as_slice());
    PriorView {
        open_priors: run_open_priors(existing, listed),
        reportable: listed.map(|ids| ids.to_vec()),
        records: Vec::new(),
    }
}

/// (Muse, review-2026-10-30) What a claude run's init event proves for the tree decision, read from
/// the main turn's event stream: whether there was no init at all, and which listed tools fall
/// outside the read-only allow-list. Default (ignored) for a non-claude run.
fn claude_tree_init(ctx: &Context, main_events_text: &str) -> tree::ClaudeInit {
    if ctx.engine != "claude" {
        return tree::ClaudeInit::default();
    }
    let ev = crate::engines::claude::read_claude_events(main_events_text, true);
    let extra_tools: Vec<String> = ev
        .init_tools
        .iter()
        .filter(|t| !c3_core::claude::CLAUDE_TOOLS.contains(&t.as_str()))
        .cloned()
        .collect();
    tree::ClaudeInit {
        no_init: ev.init_count == 0,
        extra_tools,
    }
}

/// Ingest the outcome, render, commit and print the summary.
/// Inputs to [`finish`]: the run context and its stores/records, the attempt outcome and engine
/// detail, the pre-run collab snapshot, the commit timestamp and any registration failure / kill
/// site. Owned and moved in (no clone).
struct Finish {
    ctx: Context,
    store: FilesStore,
    pending: PendingRef,
    outcome: AttemptOutcome,
    base_record: PendingRecord,
    detail: EngineDetail,
    collab_before: std::collections::HashMap<String, String>,
    when_iso: String,
    // (rows (e)) `Some(err)` when the engine process could not be registered: the child was already
    // stopped in the `on_running` callback, so this run fails closed — the outcome names the
    // failure, no findings/verdict, and the recovery record is left at `launching`.
    register_failure: Option<String>,
    // (wave 3e, F30-2) where the run's kills write their records (the main turn's hook wrote its
    // record before the kill)
    kill_site: KillSite,
}

fn finish(args: Finish) -> i32 {
    let Finish {
        mut ctx,
        store,
        pending,
        outcome,
        mut base_record,
        detail,
        collab_before,
        when_iso,
        register_failure,
        kill_site,
    } = args;
    // (0.4.0) every record of this run names the worktree it made
    if let Some(t) = &ctx.review_tree {
        let at = t.path().to_string_lossy().into_owned();
        base_record.extra.insert("worktree".into(), at.into());
    }
    let is_engine = !ctx.is_codex();
    let register_failure_text = register_failure.map(|err| {
        format!(
            "failed: could not register the {} process ({err}); {} was stopped",
            ctx.engine, ctx.engine
        )
    });
    // (M7b-b) The http seat's provider_config (`{engine, base_url, model, pack, pack_sha256}`) is
    // built by the adapter from the retained pack; apply it to the identity so `build_reviewer`
    // places it on the ledger's `reviewer.provider_config`.
    if let Some(pc) = detail.http_provider_config.clone() {
        ctx.identity.provider_config = pc;
    }
    let mut bridge_outcome;
    let mut structured: Option<StructuredReply> = None;
    let mut raw_text = String::new();
    let mut usage: Option<Usage> = None;
    let mut wall_seconds = 0.0_f64;
    let mut thread = String::new();
    let mut thread_source = "unknown".to_string();
    let mut validation_error = String::new();
    let mut provider_failure = None;
    let mut usable = false;
    let mut main_timed_out = false;
    // (wave 26b, D12) a stall kill's ledger record `{seconds, last_event}`; `None` unless a stall
    // fired. (wave 26b, D10) whether the operator stopped this run with -Kick.
    let mut stall_record: Option<c3_core::ledger::Stall> = None;
    let mut run_kicked = false;
    // (wave 8 = plugin wave 30, T15) the main turn was stopped at the quota budget: no
    // continuation, the partial is kept; its stop text and the window that stopped it.
    let mut budget_stop_text = String::new();
    let mut budget_window: Option<c3_core::quota::PrimaryWindow> = None;
    // (C3 0.2.4) the sub-agent guard stopped the turn: the reviewer spawned a sub-agent although
    // sub-agents are off (the `-c` switch no longer bit); its stop text, kept exactly like a budget
    // stop, classed `operator` (a tooling failure, not the reviewer's quota or capability).
    let mut subagent_stop_text = String::new();
    // (C3, qwen, F03-1) the engine's stream guard stopped the main turn: its stop text
    // (`stopped by C3's init guard: <reason>`); no continuation, no partial, class `capability`.
    let mut guard_stop_text = String::new();
    let mut thread_candidate = String::new();
    // The engine adapter's classified failure (correct class/code/message from the turn's
    // evidence); finalized at commit time with retry_after/kind/when and the forced class.
    let mut engine_pf: Option<c3_core::ledger::ProviderFailure> = None;
    // A failed MAIN codex turn: its `failed: codex exit N - <detail>` outcome is built AFTER the
    // event/stderr evidence is read (`codex-consult.ps1:3840`), so remember the exit code here.
    let mut main_provider_failure = false;
    let mut main_pf_exit: Option<i32> = None;
    // Pids that survived a timeout kill: their recovery record is kept (`survivors`) so the
    // next run for this task is refused until they exit.
    let mut timeout_survivors: Vec<u32> = Vec::new();
    // (wave 27c, D16) `Some((pid, why))` when a process-tree kill could not be confirmed to have
    // stopped the root the bridge started: the outcome says so, the ledger records
    // `kill_confirmed: false`, a warning is written and no continuation turn runs on that thread.
    let mut kill_unconfirmed: Option<(u32, String)> = None;
    // (wave 27c, D16) the ledger's `kill_confirmed`: `None` when no tree kill happened this run
    // (recorded as JSON `null`), `Some(true)` when a kill was confirmed to have stopped the root,
    // `Some(false)` when it could not be confirmed.
    let mut kill_confirmed_state: Option<bool> = None;
    // (wave 28e, E1 / E18 / E23) the main turn's kill check (`None`: no kill).
    let mut main_kill: Option<c3_core::engine::KillCheck> = None;

    match outcome {
        AttemptOutcome::Completed(reply) => {
            raw_text = reply.raw_text.clone();
            usage = reply.usage.clone();
            wall_seconds = reply.wall_seconds;
            if let c3_core::engine::ConversationTrust::Verified(c) = &reply.conversation {
                thread = c.0.clone();
                thread_source = "events".into();
            }
            bridge_outcome = "usable reply".to_string();
            usable = true;
        }
        AttemptOutcome::TimedOut {
            survivors,
            wall_seconds: w,
            conversation,
            kill,
            ..
        } => {
            wall_seconds = w;
            main_timed_out = true;
            // A killed codex turn still emitted `thread.started`, so its events file carries the
            // thread; take it as the resume target (source `events`). A killed ENGINE turn never
            // verifies a thread (no clean result), so its conversation id is only a candidate.
            match &conversation {
                c3_core::engine::ConversationTrust::Verified(c) if !c.0.is_empty() => {
                    thread = c.0.clone();
                    thread_source = "events".into();
                }
                c3_core::engine::ConversationTrust::Candidate(c) if !c.0.is_empty() => {
                    if is_engine {
                        thread_candidate = c.0.clone();
                    } else {
                        thread = c.0.clone();
                        thread_source = "events".into();
                    }
                }
                _ => {}
            }
            timeout_survivors = survivors;
            // (wave 27c, D16; 28e, E1/E18) the tree kill CONFIRMED: "(process tree killed)" only
            // then; survivors and descendants it could not verify are named, and the record is kept.
            let check = main_kill_check(kill, &base_record, &timeout_survivors);
            bridge_outcome = main_kill_outcome(
                &format!("timeout after {} s", ctx.r.timeout_sec),
                &check,
                &timeout_survivors,
            );
            kill_unconfirmed = (!check.confirmed && timeout_survivors.is_empty())
                .then(|| (check.root_pid, check.why.clone()));
            kill_confirmed_state = Some(check.confirmed);
            main_kill = Some(check);
        }
        AttemptOutcome::Stopped {
            kind,
            survivors,
            wall_seconds: w,
            conversation,
            kill,
            ..
        } => {
            wall_seconds = w;
            // Thread extraction, exactly as the timeout path (a killed turn still emitted the
            // thread; a killed engine turn leaves only a candidate).
            match &conversation {
                c3_core::engine::ConversationTrust::Verified(c) if !c.0.is_empty() => {
                    thread = c.0.clone();
                    thread_source = "events".into();
                }
                c3_core::engine::ConversationTrust::Candidate(c) if !c.0.is_empty() => {
                    if is_engine {
                        thread_candidate = c.0.clone();
                    } else {
                        thread = c.0.clone();
                        thread_source = "events".into();
                    }
                }
                _ => {}
            }
            // (wave 27c, D6) the stall stop text, with the tool-open clause when a tool call was
            // open at the kill; reused by the unconfirmed-kill tail below.
            let mut stall_stop_text = String::new();
            match kind {
                c3_core::engine::StopKind::Stall {
                    last_event,
                    silent_seconds,
                    tool_open_seconds,
                    open_tools,
                } => {
                    // (wave 26b, D12) a stall is stopped like a timeout: one continuation turn
                    // follows (gated by --continue-sec) and the salvage is written.
                    main_timed_out = true;
                    stall_record = Some(c3_core::ledger::Stall {
                        seconds: ctx.stall_sec,
                        last_event,
                        extra: Default::default(),
                    });
                    let mut stop_text =
                        format!("stalled after {} s without an event", ctx.stall_sec);
                    // (wave 28b, D12) the cut names the open call(s).
                    if tool_open_seconds > 0 || !open_tools.is_empty() {
                        let named = if open_tools.is_empty() {
                            String::new()
                        } else {
                            format!(": {open_tools}")
                        };
                        stop_text += &format!(
                            " - no output for {silent_seconds} s (a tool call open for {tool_open_seconds} s{named})"
                        );
                    }
                    stall_stop_text = stop_text.clone();
                    bridge_outcome = format!("failed: {stop_text} (process tree killed)");
                }
                c3_core::engine::StopKind::Kick => {
                    // (wave 26b, D10) the operator stopped it: no continuation; the salvage follows
                    // and the provider failure is class `operator`.
                    run_kicked = true;
                    bridge_outcome = "failed: stopped by the operator (-Kick)".to_string();
                    // Consume this run's kick file (the -Kick command waits for it to disappear).
                    let _ = run_fs::remove_file(&ctx.kick_path);
                }
                c3_core::engine::StopKind::Budget { window } => {
                    // (wave 8 = plugin wave 30, T15) stopped at the quota budget: like the kick - no
                    // continuation (it would spend more of the window); the salvage follows
                    budget_stop_text =
                        c3_core::quota::budget_stop_text(&window, chrono::Utc::now());
                    // (0.4.0) nobody takes it for the vendor's limit
                    if !c3_core::spelling::plugin() {
                        budget_stop_text.push_str(&format!(
                            " - C3's own budget of {} % stopped it ({}), not the vendor's limit; --budget 0 lets a run go on",
                            ctx.budget.percent,
                            super::flags::flags(&ctx.budget.source)
                        ));
                    }
                    bridge_outcome = format!("failed: {budget_stop_text}");
                    println!(
                        "codex-consult: {budget_stop_text} (-Budget {}, {})",
                        ctx.budget.percent, ctx.budget.source
                    );
                    budget_window = Some(window);
                }
                c3_core::engine::StopKind::Subagent { signal } => {
                    // (C3 0.2.4) defence in depth: the reviewer spawned a sub-agent although
                    // sub-agents are off - stop the turn at once, keep the partial (like the budget
                    // stop); no continuation. The reason names the codex version and the evidence
                    // and says the partial is kept; the provider failure is class `operator` below
                    // (a tooling/operator failure: not the reviewer's quota health, not its
                    // capability). Applies to the main, continuation and repair turns alike.
                    subagent_stop_text = format!(
                        "the reviewer spawned a sub-agent although sub-agents are off ({}; {}); the partial is kept",
                        ctx.codex_version.trim(),
                        signal.evidence()
                    );
                    bridge_outcome = format!("failed: {subagent_stop_text}");
                    println!("codex-consult: {subagent_stop_text}");
                }
                c3_core::engine::StopKind::Guard { reason } => {
                    // (C3, qwen, F03-1) the engine's stream guard refused a line of the stream (a
                    // tool, MCP server, model or permission mode C3 does not allow, or an init it
                    // could not read): no continuation, no partial; the kill is told and recorded
                    // as a timeout's; the failure is class `capability`.
                    guard_stop_text = format!("stopped by C3's init guard: {reason}");
                    bridge_outcome = format!("failed: {guard_stop_text}");
                    engine_pf = Some(c3_core::ledger::ProviderFailure {
                        class: "capability".into(),
                        message: guard_stop_text.clone(),
                        ..Default::default()
                    });
                }
            }
            timeout_survivors = survivors;
            // (C3, qwen) a guard stop found only after the child's own exit killed nothing: no
            // kill is told or recorded
            let no_kill =
                !guard_stop_text.is_empty() && kill.is_none() && timeout_survivors.is_empty();
            // (wave 27c, D16; 28e, E1/E18) a stall or kick kill is a process-tree kill too: told
            // as the timeout's (a kick names the kill only when it was not confirmed, or left
            // survivors or descendants it could not verify).
            let check = main_kill_check(kill, &base_record, &timeout_survivors);
            let unconfirmed_main = !no_kill && !check.confirmed && timeout_survivors.is_empty();
            let stop_label = if budget_window.is_some() {
                budget_stop_text.clone()
            } else if !subagent_stop_text.is_empty() {
                subagent_stop_text.clone()
            } else if !guard_stop_text.is_empty() {
                guard_stop_text.clone()
            } else {
                "stopped by the operator (-Kick)".to_string()
            };
            if no_kill {
                // nothing more to tell
            } else if main_timed_out {
                bridge_outcome = main_kill_outcome(&stall_stop_text, &check, &timeout_survivors);
            } else if !timeout_survivors.is_empty() || !check.unverified.is_empty() {
                bridge_outcome = main_kill_outcome(&stop_label, &check, &timeout_survivors);
            } else if unconfirmed_main {
                bridge_outcome = format!(
                    "failed: {stop_label} {}",
                    format_kill_text(&check, &timeout_survivors)
                );
            }
            kill_unconfirmed = unconfirmed_main.then(|| (check.root_pid, check.why.clone()));
            if !no_kill {
                kill_confirmed_state = Some(check.confirmed);
                main_kill = Some(check);
            }
        }
        AttemptOutcome::ProviderFailure {
            failure: pf,
            exit_code,
        } => {
            if is_engine {
                // The engine adapter already framed the outcome (`AgyTurn`/`MuseTurn` `.outcome`):
                // `failed: agy exit N - ...`, `failed: muse terminal ...`, etc. The classified
                // provider_failure is (re)built after the tree check so its forced class (D12)
                // can outrank the turn's own class.
                bridge_outcome = detail.turn_outcome.clone();
                thread = detail.thread.clone();
                if !thread.is_empty() {
                    thread_source = "events".into();
                }
                // A failing engine turn may still have produced a reply (e.g. a resume that
                // landed on a new conversation): keep it so `.reply.json` is written and named,
                // though nothing is ingested from a failed run.
                raw_text = detail.reply.clone();
                // The adapter classified the failure from the turn's evidence (its first failure
                // text): the correct class/code/message (verbatim reason for a quota terminal).
                engine_pf = Some(pf);
                // (A1) a zero-tool guard failure (grok/kimi) is a turn that RAN: its own seconds
                // start the run's wall (a `ProviderFailure` carries none); the read-insist re-asks
                // add theirs below, so the member wall is the total of every turn.
                if detail.review_guard {
                    wall_seconds = detail.primary_wall;
                }
            } else {
                main_provider_failure = true;
                main_pf_exit = exit_code;
                // Provisional; rebuilt below once the event/stderr evidence has been read so the
                // detail matches the plugin's `codex exit N - <event error | last stderr line>`.
                bridge_outcome = format!("failed: {} - {}", pf.class, pf.message);
            }
        }
        AttemptOutcome::LaunchFailed { message, .. } => {
            bridge_outcome = format!("failed: could not start {} - {message}", ctx.engine);
        }
        AttemptOutcome::Cancelled => {
            bridge_outcome = "failed: cancelled".to_string();
        }
    }

    // (wave 3c, F23-3; wave 3e, F30-2) The main turn's kill wrote its record BEFORE the kill (the
    // site's hook); NOW - before anything else of the run proceeds (the plugin's kill site) - the
    // record says what the kill kept (survivors, unverified pids or an unknown tree) or is put back.
    // A write that failed, before the kill or now, makes the kill not confirmed: the outcome warns
    // (the plugin's WARNING), no continuation follows, and the run commits nothing unless the end of
    // the run writes the evidence.
    let mut kill_site = kill_site;
    kill_site.on = base_record.clone();
    let mut main_kept: Option<KeptKill> = None;
    let mut kill_record_lost: Option<String> = None;
    if register_failure_text.is_none() {
        if let Some(check) = main_kill.as_mut() {
            let mut kept = kept_kill(check, &timeout_survivors);
            let pre = kill_site.armed();
            if let Some(e) = &pre.error {
                mark_record_failure(check, &timeout_survivors, &mut kept, e);
            }
            let post = kill_site.record(kept.as_mut());
            if let Err(e) = &post {
                mark_record_failure(check, &timeout_survivors, &mut kept, e);
            }
            let child = base_record.child_pid.unwrap_or(check.root_pid);
            if let Some((warning, lost)) = kill_record_warning(
                &pre,
                &post,
                kept_what(check, &timeout_survivors),
                &store_pending_path(&store, &pending),
                child,
            ) {
                kill_confirmed_state = Some(false);
                if kill_unconfirmed.is_none() && timeout_survivors.is_empty() {
                    kill_unconfirmed = Some((check.root_pid, check.why.clone()));
                }
                bridge_outcome += &format!("; WARNING: {warning}");
                if lost {
                    kill_record_lost = Some(warning);
                }
            }
            main_kept = kept;
        }
    }

    // Rollout-file thread verification (`Find-ThreadInRollouts`): when the event stream named
    // no thread, look at codex's rollout files written since the run started. A rollout whose
    // name carries a uuid AND whose content holds this run's consultation id verifies the
    // thread; a newer unrelated rollout is only an unverified `thread_candidate` (never a
    // thread or a parent).
    if is_engine {
        // An engine turn's thread comes only from its own event stream; a failure that observed
        // a conversation id keeps it as an unverified candidate (never a thread/parent). A timed
        // -out engine turn already set `thread_candidate` above.
        if thread.is_empty() && thread_candidate.is_empty() {
            thread_candidate = detail.thread_candidate.clone();
        }
    } else if thread.is_empty() && usable {
        let started_at = chrono::DateTime::parse_from_rfc3339(&base_record.started)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now());
        let (t, cand) = crate::engines::codex::find_thread_in_rollouts(
            &providers::get_codex_home(),
            started_at,
            &ctx.consult_id,
        );
        if !t.is_empty() {
            thread = t;
            thread_source = "rollout (verified by consultation id)".into();
        } else {
            thread_candidate = cand;
        }
    }

    // Live drift (`Compare-TreeContent` + brief re-hash). The turn ran in `run_live` before
    // this; re-fingerprint the tree and re-hash the brief now. A file's CONTENT changing is a
    // tree change (warning); HEAD moving with identical content is only a `revision_moved`
    // note. The brief changing during the review is a warning too.
    let rev_after = revision::revision_info(&ctx.repo_root, Some(&ctx.collab_root));
    let tree_cmp = revision::compare_tree_content(&ctx.revision, &rev_after);
    // Artifact drift: rehash each bound artifact from its absolute path and compare
    // (`codex-consult.ps1:4429`). A changed artifact is a WARNING and sets the ledger flag.
    let mut drift = Drift {
        tree_sha256_after: rev_after.tree_sha256.clone(),
        tree_changed: tree_cmp.changed,
        tree_changed_paths: tree_cmp.paths.clone(),
        revision_moved: tree_cmp.revision_moved.clone(),
        ..Default::default()
    };
    brief_artifact_drift(&ctx).apply(&mut drift);

    // (rows (e)) A registration failure overrides everything: the child is already stopped, so the
    // outcome is the "could not register" text, no secondary turn runs, no findings are ingested.
    if let Some(txt) = &register_failure_text {
        bridge_outcome = txt.clone();
        usable = false;
        structured = None;
        main_timed_out = false;
        timeout_survivors.clear();
        kill_unconfirmed = None;
        kill_confirmed_state = None;
        main_kill = None;
        stall_record = None;
    }

    // ------------------------------------------------------------- secondary turns
    // The two codex mechanisms (`codex-consult.ps1` waves 24/24b/24c): the timeout continuation
    // (one `resume <thread>` turn after the main turn was killed) and the format repair (one
    // `resume <thread>` turn that converts a prose reply into the object). Both run under the
    // same task lock and recovery record, at most once.
    let mut sec = Secondary {
        kill_site: Some(kill_site.clone()),
        main_kept: main_kept.clone(),
        ..Secondary::default()
    };
    // (C3, B1) the `Isolation:` line of the throwaway worktree the reviewer ran in (any engine:
    // its own isolation or `--rev`) - recorded whatever the outcome, so a
    // failed/timed-out run still shows where it ran and which revision it read.
    if let (Some(plan), Some(t)) = (&ctx.isolation, &ctx.review_tree) {
        sec.isolation = Some(t.isolation_line(plan));
    } else {
        // (0.4.0) the record says which tree was read for every engine
        sec.isolation = Some(if ctx.engine == "http" {
            "Tree: the reviewer read no tree, only the files C3 packed from the live checkout."
                .to_string()
        } else {
            format!(
                "Tree: the reviewer ran in the live checkout `{}`{}.",
                ctx.repo_root.display(),
                match (ctx.revision.base_commit.as_str(), ctx.revision.dirty) {
                    ("", _) => " (no commit)".to_string(),
                    (sha, true) => format!(" at {sha} with uncommitted changes"),
                    (sha, false) => format!(" at {sha}"),
                }
            )
        });
    }
    // (0.6.0, wave 29) the claude main turn: its resolved model is what every later turn sends
    // (D4); a KILLED turn is judged by its init and model like any turn (E12) - a proof problem is
    // the outcome's reason (the stop said after it) and no continuation resumes the session; a
    // rejecting rate-limit event before the kill makes the class quota (D6, no continuation).
    if ctx.engine == "claude" {
        if let Some(cm) = detail.claude.clone() {
            if !cm.turn.model_resolved.is_empty() {
                ctx.engine_model = cm.turn.model_resolved.clone();
            }
            if cm.killed && register_failure_text.is_none() {
                let pf_of = |t: &crate::engines::claude::ClaudeTurn| {
                    let (code, message) = crate::engines::claude::failure_evidence(&t.texts);
                    c3_core::ledger::ProviderFailure {
                        class: t.class.clone(),
                        code,
                        message,
                        ..Default::default()
                    }
                };
                if !cm.turn.proof_problem.is_empty() {
                    let stopped = c3_core::one_line(
                        bridge_outcome
                            .strip_prefix("failed: ")
                            .unwrap_or(&bridge_outcome),
                    );
                    bridge_outcome = format!(
                        "failed: {} (the turn was also stopped: {stopped})",
                        cm.turn.proof_problem
                    );
                    let mut t = cm.turn.clone();
                    t.texts
                        .push(bridge_outcome.trim_start_matches("failed: ").to_string());
                    engine_pf = Some(pf_of(&t));
                    sec.claude_proof_skip = format!(
                        "the killed turn failed its proof (class {}: {})",
                        cm.turn.class,
                        c3_core::one_line(&cm.turn.proof_problem)
                    );
                } else if !cm.turn.class.is_empty() {
                    engine_pf = Some(pf_of(&cm.turn));
                    sec.killed_adapter_class = cm.turn.class.clone();
                    sec.killed_adapter_texts = cm.turn.texts.clone();
                }
            }
            sec.claude_turns.push(cm);
        }
    }
    // (qwen) of a turn the engine withheld nothing is read again; why it was is a warning of the run
    let main_events_text = if detail.withheld {
        sec.engine_warnings.extend(detail.warnings.clone());
        String::new()
    } else {
        run_fs::read_to_string(&ctx.events_path).unwrap_or_default()
    };
    // (wave 26b, D15) a codex run that failed mid-run still emitted `thread.started`; take that
    // thread so the salvage footer can name it for a resume.
    if !is_engine && thread.is_empty() {
        let t = crate::engines::codex::parse_thread_id(&main_events_text);
        if !t.is_empty() {
            thread = t;
            thread_source = "events".into();
        }
    }
    let main_stderr = run_fs::read_to_string(&ctx.stderr_path).unwrap_or_default();
    let main_event_error = crate::engines::codex::parse_error(&main_events_text);
    // The forced provider_failure class for an engine run: the D12 tree check forces `permission`,
    // outranking a turn's own class; else the turn's class.
    let mut engine_forced_class = detail.forced_class.clone();
    sec.msp_version = detail.msp_schema_version;

    // Engine (agy/muse/grok/http/claude) secondary setup + the agy denial retry, after the main
    // turn. The AUTHORITATIVE read-only tree check moved to AFTER the last turn (Muse,
    // review-2026-10-30): a write by a secondary turn must be caught too, so the compare and the
    // agy tool-name collection run once everything has run (see below).
    if is_engine {
        sec.engine_turns = 1;
        // (STEP 2) The http seat runs its own secondary turn (a format-repair replay or a timeout
        // retry) in-process; copy its result into the secondary record so the ledger and handoff
        // show `engine_turns: 2` and the `format_repair` fields via the existing recording path.
        if let Some(hs) = &detail.http_secondary {
            sec.engine_turns = hs.engine_turns;
            sec.repaired_ok = hs.repaired_ok;
            sec.repair_reason = hs.repair_reason.clone();
            sec.original_rel = hs.original_rel.clone();
            sec.original_prose = hs.original_prose.clone();
            sec.drift_notes = hs.drift_notes.clone();
            sec.format_retry = hs.format_retry.clone();
        }
        // The engine warnings of a usable primary turn (denial notices, engine stderr warnings).
        if usable {
            sec.engine_warnings.extend(detail.warnings.clone());
        }
        // The tree problem is not yet known (the check runs after the last turn), so the denial
        // retry is no longer gated on it; if the tree did change, the post-turn check fails the run
        // and discards the retry's reply anyway.
        run_engine_denial_retry(DenialRetry {
            ctx: &ctx,
            detail: &detail,
            tree_problem: "",
            sec: &mut sec,
            bridge_outcome: &mut bridge_outcome,
            raw_text: &mut raw_text,
            thread: &mut thread,
            thread_source: &mut thread_source,
            usable: &mut usable,
            forced_class: &mut engine_forced_class,
            kicked: &mut run_kicked,
        });
        // (C3) Read insist: a reviewing-purpose primary turn that answered with zero tool calls is
        // re-asked on the same thread (grok/kimi) before the guard fails. The engine already
        // downgraded the reply to a `capability` failure (usable is false, thread/reply kept); a
        // re-ask that reads the code makes its reply the primary reply.
        if detail.review_guard && !usable {
            run_read_insist(ReadInsist {
                ctx: &ctx,
                sec: &mut sec,
                bridge_outcome: &mut bridge_outcome,
                raw_text: &mut raw_text,
                usage: &mut usage,
                thread: &mut thread,
                thread_source: &mut thread_source,
                usable: &mut usable,
                engine_pf: &mut engine_pf,
                forced_class: &mut engine_forced_class,
                wall_seconds: &mut wall_seconds,
                kicked: &mut run_kicked,
            });
        }
    }

    // A failed main turn's outcome (`codex-consult.ps1:3840-3847`): `failed: codex exit N`, with
    // ` - <detail>` where detail is the event error, else the last non-empty stderr line. (rows (e),
    // wave 28b D19) never over a registration failure: its "could not register" outcome stands (the
    // child it stopped exits non-zero).
    if main_provider_failure && register_failure_text.is_none() {
        if let Some(n) = main_pf_exit.filter(|n| *n != 0) {
            let detail = if !main_event_error.is_empty() {
                main_event_error.clone()
            } else {
                main_stderr
                    .split(['\r', '\n'])
                    .map(|l| l.trim())
                    .rfind(|l| !l.is_empty())
                    .unwrap_or("")
                    .to_string()
            };
            let tail = if detail.is_empty() {
                String::new()
            } else {
                format!(" - {detail}")
            };
            bridge_outcome = format!("failed: codex exit {n}{tail}");
        }
    }

    if main_timed_out {
        // (wave 29) a claude killed turn's session is a candidate: the continuation resumes it; so is
        // a qwen turn's whose init event passed the guard
        let continue_candidate = if matches!(ctx.engine.as_str(), "claude" | "qwen") {
            thread_candidate.clone()
        } else {
            String::new()
        };
        run_timeout_continuation(TimeoutContinuation {
            ctx: &ctx,
            candidate: &continue_candidate,
            drift: &drift,
            survivors: &timeout_survivors,
            kill_unconfirmed: kill_unconfirmed.as_ref(),
            main_stderr: &main_stderr,
            main_event_error: &main_event_error,
            main_wall: wall_seconds,
            sec: &mut sec,
            bridge_outcome: &mut bridge_outcome,
            raw_text: &mut raw_text,
            thread: &mut thread,
            thread_source: &mut thread_source,
            usable: &mut usable,
            provider_failure: &mut provider_failure,
            stalled_secs: stall_record.as_ref().map(|s| s.seconds),
        });
    }
    // (wave 27c, D2) a kick that cancelled the timeout continuation: warn, but keep the timeout
    // outcome and its salvage (bridge_outcome is left as the main turn's timeout text).
    if sec.continue_kicked {
        ctx.run_warnings.push(CONTINUATION_KICK_WARNING.to_string());
    }

    // Structured / prose classification (`ConvertFrom-StructuredReply`), on a usable, non-raw
    // reply — the main reply, or a continuation that answered.
    if !ctx.r.raw && usable {
        match crate::engines::codex::parse_structured(&raw_text) {
            Some(s) => structured = Some(s),
            None => {
                validation_error = ingest::first_validation_error_engine(&raw_text, &ctx.engine)
            }
        }
    }

    // The handoff's `Structured reply: INVALID (...)` line names the FIRST reply's parse error
    // (`$parse.ValidationError`), never the `(format repair …)` suffix the ledger's
    // `validation_error` carries — capture it before the repair turn augments the ledger value.
    let base_validation_error = validation_error.clone();

    // Format repair: a substantive prose reply on a verified thread earns ONE convert-only turn.
    if structured.is_none() {
        run_format_repair(FormatRepair {
            ctx: &ctx,
            store: &store,
            pending: &pending,
            base_record: &base_record,
            thread: &thread,
            thread_source: &thread_source,
            usable,
            sec: &mut sec,
            structured: &mut structured,
            raw_text: &mut raw_text,
            validation_error: &mut validation_error,
        });
    }

    // (wave 26c, D1) the operator stopped only the FORMAT REPAIR: the first reply stands (not
    // converted), no operator class — a warning, and the run stays a usable reply.
    if sec.repair_kicked {
        ctx.run_warnings.push(
            "kick: the operator stopped the format repair (-Kick); the first reply stands, not converted".to_string(),
        );
    }
    // (0.6.0, wave 29, item 9) the coordinator rule again, with the model the run resolved
    claude_coordinator_recheck(&ctx, &mut sec);

    // (Muse, review-2026-10-30) The AUTHORITATIVE read-only tree check, run AFTER the LAST engine
    // turn (primary + denial retry + timeout continuation + format repair). The compare is retaken
    // now and agy's tool names are aggregated from EVERY turn's event stream, so a write by a
    // secondary turn is caught. `usable`/`structured` may be cleared here, before the reply.json
    // preservation below reads them.
    if is_engine {
        let rev_after_last = revision::revision_info(&ctx.repo_root, Some(&ctx.collab_root));
        let tree_cmp_last = revision::compare_tree_content(&ctx.revision, &rev_after_last);
        drift.tree_sha256_after = rev_after_last.tree_sha256.clone();
        drift.tree_changed = tree_cmp_last.changed;
        drift.tree_changed_paths = tree_cmp_last.paths.clone();
        drift.revision_moved = tree_cmp_last.revision_moved.clone();
        // (GLM, review-2026-10-30, finding #1) Re-hash the brief and every bound artifact the same
        // way as the primary snapshot, so a write to either during a denial retry / timeout
        // continuation / format repair is caught here too (the first computation ran before the
        // secondary turns). `engine_tree_check` below reads `brief_changed`/`artifacts_changed_paths`.
        brief_artifact_drift(&ctx).apply(&mut drift);
        let collab_after = crate::engines::tree_check::collab_snapshot(&ctx.collab_root);
        let agy_all = aggregate_agy_tool_log(&ctx, &detail);
        let claude_init = claude_tree_init(&ctx, &main_events_text);
        // (0.2.5 R8) the writing tools agy's log names (by the tool's name): recorded in the
        // ledger's `tree_check.writing_tools`; the worktree's own comparison decides the run
        if ctx.engine == "agy" {
            for w in &agy_all.writing {
                if !sec.tree_check_writing.contains(w) {
                    sec.tree_check_writing.push(w.clone());
                }
            }
        }
        // (B1) a reviewer that ran in a throwaway worktree: the check watches THAT worktree for the
        // reviewer's own writes; a change of the live tree during the run is only a warning.
        let worktree_changes = ctx.review_tree.as_ref().map(|t| t.changes());
        let check = engine_tree_check(
            &ctx,
            &drift,
            &collab_before,
            &collab_after,
            &agy_all,
            &claude_init,
            worktree_changes.as_deref(),
        );
        sec.tree_check_outcome = check.outcome.clone();
        sec.tree_check_files = check.files.clone();
        // A write-disabled engine (muse/grok/http, or a read-only-init claude) WARNS: the reply
        // stays usable, the change is recorded as a warning (D9). agy and a write-capable claude
        // FAIL: forced class `permission`, the reply discarded (D12).
        for w in &check.warnings {
            sec.engine_warnings.push(w.clone());
        }
        let tree_problem = check.problem;
        if !tree_problem.is_empty() {
            engine_forced_class = "permission".to_string();
            if bridge_outcome == "usable reply" {
                bridge_outcome = format!("failed: {tree_problem}");
                usable = false;
                structured = None;
            } else {
                bridge_outcome = format!("{bridge_outcome}; also: {tree_problem}");
            }
        }
        sec.tree_problem = tree_problem;
    }
    // (0.2.5 D1, F11-2) codex reads the LIVE brief and artifacts too (it runs no tree check of its
    // own): a bound input that changed by the end of its last turn withholds the reply exactly as
    // for an engine - the outcome is the failed read-only check naming the input, class
    // `permission`, the reply kept (its salvage, `.partial.md`). A codex run in a throwaway worktree
    // (`--rev`) read the staged copies and is unaffected.
    let mut codex_bound_problem: Option<String> = None;
    if !is_engine && register_failure_text.is_none() {
        brief_artifact_drift(&ctx).apply(&mut drift);
        let bound = tree::bound_inputs_changed(&ctx.brief_ref, &drift);
        if tree::bound_inputs_withhold(&ctx.engine, ctx.review_tree.is_some()) && !bound.is_empty()
        {
            let check = tree::with_bound_input_change(
                tree::EngineTreeCheck {
                    outcome: "clean".into(),
                    problem: String::new(),
                    warnings: Vec::new(),
                    files: Vec::new(),
                },
                &bound,
            );
            if bridge_outcome == "usable reply" {
                bridge_outcome = format!("failed: {}", check.problem);
                usable = false;
                structured = None;
            } else {
                bridge_outcome = format!("{bridge_outcome}; also: {}", check.problem);
            }
            codex_bound_problem = Some(check.problem);
        }
    }
    // (0.4.0) said in the reply file: the waits left a sleep of the machine out
    let slept = crate::engines::awake::left_out_seconds();
    if slept > 0 {
        ctx.run_warnings.push(format!(
            "C3 did not run for {slept} s during this run (the machine slept?): that time counted neither towards the stall nor towards the timeout"
        ));
    }
    // (0.2.5 R8, F51-4) a bound input that could not be re-read is a warning, never a change
    if let Some(w) = unreadable_warning(&drift.bound_unreadable) {
        println!("WARNING: {}", super::flags::flags(&w));
        if !ctx.run_warnings.contains(&w) {
            ctx.run_warnings.push(w);
        }
    }
    if let Some(problem) = codex_bound_problem.filter(|_| provider_failure.is_none()) {
        provider_failure = Some(c3_core::ledger::ProviderFailure {
            class: "permission".into(),
            kind: Some(c3_core::health::failure_kind("permission", &problem)),
            message: problem,
            ..Default::default()
        });
    }

    // (0.4.0) No turn runs any more: the secrets the reviewer read go out of the files it left and out
    // of everything the records below are made of.
    let stem = format!("{:02}-{}-{}", ctx.nn, ctx.file_prefix, ctx.reply_name);
    // What the run owns goes here too, unless a process of it may still run (0.4.0).
    let alive = register_failure_text
        .is_some()
        .then(|| "its process could not be registered".to_string())
        .or_else(|| {
            let k = merged_kept(main_kept.clone(), sec.kept_kill.clone())?;
            let mut pids: Vec<String> = k.survivors.iter().map(u32::to_string).collect();
            pids.extend(k.unverified.iter().map(|u| u["pid"].to_string()));
            Some(if pids.is_empty() {
                "its kill was not confirmed".to_string()
            } else {
                format!("pid {}", pids.join(", "))
            })
        });
    release::name_temp_files(&mut base_record, &sec.temp_files);
    let done = release::at_the_end(
        &ctx.repo_root,
        &ctx.handoffs_dir,
        &stem,
        ctx.review_tree.as_mut(),
        &base_record,
        alive.as_deref(),
    );
    let mut left_over = matches!(done, Release::Kept(_)) && alive.is_none();
    if let Release::Released(lines) | Release::Kept(lines) = done {
        ctx.run_warnings.extend(lines);
    }
    let main_events_text = crate::pack::clean::clean(&main_events_text).text;
    ctx.run_warnings
        .extend(super::scrub::reply(&mut raw_text, &ctx.hf("reply.json")));
    if let Some(s) = structured.as_mut() {
        super::scrub::value(s);
        ctx.run_warnings
            .extend(super::scrub::stored(&mut s.findings, "findings.json"));
    }
    let (mut main_stderr, mut main_event_error) = (main_stderr, main_event_error);
    for t in [
        &mut main_stderr,
        &mut main_event_error,
        &mut bridge_outcome,
        &mut validation_error,
    ] {
        super::scrub::text(t);
    }
    sec.engine_warnings.iter_mut().for_each(super::scrub::text);

    // (F04-11) Preserve the raw reply as `.reply.json` at the handoff path BEFORE the write lock
    // (README "Write order": `.reply.json` first), so a crash during the commit still leaves the
    // raw reply recoverable. `raw_text` is now final (after any continuation and format repair).
    // A copy that FAILS (e.g. the target path is blocked by a directory) is a total bridge
    // failure: the original is kept, the outcome says so, and no findings/verdict are ingested.
    let mut reply_json_rel = if !ctx.r.raw && !raw_text.is_empty() {
        ctx.hf("reply.json")
    } else {
        String::new()
    };
    let mut kept_reply: Option<PathBuf> = None;
    if !reply_json_rel.is_empty() {
        if let Err(e) = c3_core::store::write_text_atomic(&ctx.reply_json_path, raw_text.as_bytes())
        {
            // the last message of the turn that gave the reply
            let original = sec
                .reply_file
                .as_ref()
                .unwrap_or(&ctx.last_msg_path)
                .clone();
            let note = format!(
                "could not preserve the raw reply ({}); original kept at {}",
                e,
                original.display()
            );
            if bridge_outcome == "usable reply" {
                bridge_outcome = format!("failed: {note}");
            }
            reply_json_rel = String::new();
            structured = None;
            usable = false;
            validation_error = String::new();
            release::keep_temp_file(&mut base_record, &original);
            if let Err(why) = crate::pack::clean::clean_file_outside(&original) {
                ctx.run_warnings.push(format!(
                    "{} could NOT be cleaned of secrets ({why})",
                    original.display()
                ));
            }
            kept_reply = Some(original);
        }
    }

    // The temporary output files of the turns go now, before it is decided what becomes of the record.
    // (0.4.0) A process of the run that may still write to them: the kept record names them.
    if c3_core::spelling::plugin() {
        let own = [&ctx.last_msg_path, &ctx.stderr_path];
        for f in sec.temp_files.iter().chain(own) {
            if kept_reply.as_ref() != Some(f) {
                let _ = run_fs::remove_file(f);
            }
        }
    } else if alive.is_none() {
        let removed = release::end_temp_files(&base_record);
        left_over |= removed.is_err();
        ctx.run_warnings.extend(removed.unwrap_or_else(|why| why));
    }

    // Count the secondary engine turns that ran (the base primary + a denial retry counted in
    // `run_engine_denial_retry`; here the continuation and the format repair).
    if is_engine {
        if sec.continue_ran {
            sec.engine_turns += 1;
        }
        if sec.format_retry.is_some() {
            sec.engine_turns += 1;
        }
    }

    // (wave 26b, D10) a turn the operator stopped (-Kick): the failure is by the operator's hand,
    // class `operator` (never an endpoint's fault; it is excluded from the machine health file).
    if run_kicked && provider_failure.is_none() {
        provider_failure = Some(c3_core::ledger::ProviderFailure {
            class: "operator".into(),
            message: "stopped by the operator (-Kick)".into(),
            ..Default::default()
        });
    }
    // (wave 8 = plugin wave 30, T15) the operator's quota budget stopped the run: no endpoint's
    // fault (class operator: the endpoint is not marked out at the budget - a window at 98 % is);
    // the text says budget, the telemetry event says quota.
    if budget_window.is_some()
        && provider_failure.is_none()
        && bridge_outcome.starts_with("failed: stopped at the quota budget")
    {
        provider_failure = Some(c3_core::ledger::ProviderFailure {
            class: "operator".into(),
            message: budget_stop_text.clone(),
            hint: Some(format!(
                "{budget_stop_text} - continue after the reset, or raise -Budget"
            )),
            ..Default::default()
        });
    }
    // (C3 0.2.4) the sub-agent guard stopped the run: no endpoint's fault and no reviewer failing -
    // a tooling/operator failure (class `operator`, as the kick and the budget stop: excluded from
    // the machine health file, not counted against the reviewer's quota health or capability). The
    // hint says the switch may need updating for this codex version.
    if !subagent_stop_text.is_empty() && provider_failure.is_none() {
        provider_failure = Some(c3_core::ledger::ProviderFailure {
            class: "operator".into(),
            message: subagent_stop_text.clone(),
            hint: Some(format!(
                "{subagent_stop_text} - the sub-agent off switch may need updating for this codex version"
            )),
            ..Default::default()
        });
    }
    // A failed run records a classified provider_failure derived from its evidence
    // (`codex-consult.ps1:4093`), unless a continuation already supplied one. An engine failure
    // keeps the adapter's classified failure (verbatim reason/class from the turn), with the
    // tree check's forced `permission` (D12) outranking it, and a parsed reset time.
    if !usable && provider_failure.is_none() {
        provider_failure = Some(if is_engine {
            let base = engine_pf.take().unwrap_or_else(|| {
                let reason = bridge_outcome
                    .strip_prefix("failed: ")
                    .unwrap_or(&bridge_outcome);
                let (code, message) = c3_core::health::convert_from_provider_error_text(reason);
                let class = c3_core::health::provider_failure_class(&format!("{code} {message}"));
                c3_core::ledger::ProviderFailure {
                    class,
                    code,
                    message,
                    ..Default::default()
                }
            });
            finalize_engine_pf(base, &engine_forced_class)
        } else {
            codex_failure_pf(&bridge_outcome, &main_event_error, &main_stderr)
        });
    }

    if let Some(pf) = provider_failure.as_mut() {
        super::scrub::value(pf);
    }

    // (`codex-consult.ps1:4106`) a usable reply produced by the continuation says so everywhere.
    if sec.continued && usable {
        bridge_outcome = "usable reply (after a timeout continuation)".to_string();
    }

    // (wave 8 = plugin wave 30, T15) the quota windows and the tokens of this run, read from its
    // rollout (and the sub-agent rollouts of its thread): ledger quota / tokens / budget, the
    // machine-wide record, the summary and the handoff header
    if ctx.is_codex() {
        let quota_thread = if !thread.is_empty() {
            thread.clone()
        } else {
            sec.continue_thread.clone()
        };
        let started_at = chrono::DateTime::parse_from_rfc3339(&base_record.started)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now());
        let baseline = if ctx.effective_mode == "fork" || ctx.effective_mode == "resume" {
            ctx.parent_thread.clone()
        } else {
            String::new()
        };
        let rq = c3_core::quota::codex_run_quota(
            &quota_thread,
            started_at,
            &baseline,
            &providers::get_codex_home(),
        );
        sec.quota_line = quota_summary_line(&rq, chrono::Utc::now());
        sec.run_quota = Some(rq);
        sec.budget_record = Some(serde_json::json!({
            "percent": ctx.budget.percent,
            "source": ctx.budget.source,
            "stopped": budget_window.is_some(),
            "used_percent": budget_window.as_ref().and_then(|w| w.used),
            "resets_at": budget_window
                .as_ref()
                .and_then(|w| w.resets_at)
                .map(c3_core::health::format_offset_iso),
        }));
    }

    // Salvaged partial reply: a turn the bridge killed on its timeout with no usable
    // continuation leaves `handoffs/NN-codex-<slug>.partial.md` (`codex-consult.ps1:4108`).
    build_partial_reply(PartialReply {
        ctx: &ctx,
        main_events_text: &main_events_text,
        sec: &mut sec,
        main_timed_out,
        main_wall: wall_seconds,
        stall: stall_record.is_some(),
        run_kicked,
        usable,
        bridge_outcome: &bridge_outcome,
        main_thread: &thread,
        budget_stop: budget_window.as_ref().map(|_| budget_stop_text.as_str()),
        subagent_stop: (!subagent_stop_text.is_empty()).then_some(subagent_stop_text.as_str()),
    });

    // Build the finding delta + ids for a structured reply.
    let mut finding_ids: Vec<String> = Vec::new();
    let mut delta = FindingsDelta::default();
    let mut counts = FindingCounts::default();
    if let Some(s) = &structured {
        counts = section::severity_counts(s);
        let handoff_rel = ctx.hf("md");
        for (k, rf) in s.findings.iter().enumerate() {
            let id = c3_core::findings::finding_id(ctx.nn, k + 1);
            finding_ids.push(id.clone());
            delta
                .new
                .push(build_finding(&ctx, &id, rf, &handoff_rel, &thread));
        }
    }

    // Prior-finding lifecycle (`Add-ReplyFindings` + `Test-ReplySemantics`): ingest the reply's
    // `prior_findings` reports onto the stored findings' `reviewer_checks[]`, fold each new
    // finding's `supersedes` into the old finding's `superseded_by[]`, run the verdict-vs-purpose
    // (F04-6) and ACCEPT-vs-blocker/still-open-prior-blocker (F04-4) semantics.
    let mut semantics = super::semantics::Semantics::default();
    let mut prior_ledger: Vec<c3_core::ledger::PriorFindingRef> = Vec::new();
    let mut unknown_prior_ids: Vec<String> = Vec::new();
    let mut unknown_supersedes: Vec<String> = Vec::new();
    // (F04-4) OPEN prior blockers carried into the handoff's ### Blockers, with the stored finding's
    // location and claim and this reply's disposition.
    let mut prior_blocker_lines: Vec<section::PriorBlockerLine> = Vec::new();
    if let Some(s) = &structured {
        // The findings store as it stands (read fresh; the commit re-reads under the lock).
        let existing = store.read_findings(&ctx.task).ok().flatten();
        let known_in_store: std::collections::HashSet<String> = existing
            .as_ref()
            .map(|f| f.findings.iter().map(|fd| fd.id.clone()).collect())
            .unwrap_or_default();
        // (A1) a panel member is judged against the findings it was SHOWN - the pre-panel snapshot
        // (`listed_ids`) - never against a sibling's finding committed while it ran (xelixir panel
        // 47cf7308: a sibling's F04-1 appeared as "(prior, not-checked)" in members that were
        // already running when it was filed). (F11-6, F10-4) With the spec's immutable records,
        // the status, severity and text it was shown decide, and only a listed id is accepted as
        // a prior report; its checks still merge into the current store at the commit, under the
        // task lock.
        let mut view = member_prior_view(
            ctx.shown_priors.as_deref(),
            ctx.panel_member.as_ref(),
            existing.as_ref(),
        );
        // (R5, F18-1 / F19-6) a review of another revision than the live HEAD was shown no prior
        // findings: its "prior findings" section is ignored for the store, and no prior blocker
        // applies to it.
        let withheld = ctx.priors_withheld.is_some();
        if withheld {
            view.open_priors.clear();
            view.records.clear();
        }
        let open_priors = view.open_priors;
        let known: std::collections::HashSet<String> = match &view.reportable {
            Some(ids) => ids
                .iter()
                .filter(|id| known_in_store.contains(*id))
                .cloned()
                .collect(),
            None => known_in_store.clone(),
        };
        let now = iso_now();
        let reviewed = ctx.reviewed_info();
        for p in s.prior_findings.iter().filter(|_| !withheld) {
            let status = match p.status {
                c3_core::engine::PriorStatus::Fixed => "fixed",
                c3_core::engine::PriorStatus::StillOpen => "still-open",
                c3_core::engine::PriorStatus::NotChecked => "not-checked",
                c3_core::engine::PriorStatus::UnknownId => "unknown-id",
            };
            prior_ledger.push(c3_core::ledger::PriorFindingRef {
                id: p.id.clone(),
                status: status.to_string(),
                ..Default::default()
            });
            if known.contains(&p.id) {
                delta.reviewer_checks.push((
                    p.id.clone(),
                    c3_core::findings::ReviewerCheck {
                        consult: ctx.consult_n,
                        when: now.clone(),
                        status: status.to_string(),
                        note: p.note.clone(),
                        base_commit: reviewed.base_commit.clone(),
                        tree_sha256: reviewed.tree_sha256.clone(),
                        ..Default::default()
                    },
                ));
            } else {
                unknown_prior_ids.push(p.id.clone());
            }
        }
        // supersedes: each NEW finding names old ids; the old finding gains this new id.
        for (k, rf) in s.findings.iter().enumerate() {
            let new_id = c3_core::findings::finding_id(ctx.nn, k + 1);
            for old in &rf.supersedes {
                if known_in_store.contains(old) {
                    delta.superseded_by.push((old.clone(), new_id.clone()));
                } else if !unknown_supersedes.contains(old) {
                    unknown_supersedes.push(old.clone());
                }
            }
        }
        semantics = super::semantics::test_reply_semantics(s, &ctx.o.purpose, &open_priors);
        for pb in super::semantics::prior_blocker_dispositions(s, &open_priors) {
            // a member's line shows the finding as it was shown; a single run's the store's
            let shown = view
                .records
                .iter()
                .find(|r| r.id == pb.id)
                .map(|r| (r.first_location.clone(), r.claim.clone()))
                .or_else(|| {
                    existing
                        .as_ref()
                        .and_then(|ff| ff.findings.iter().find(|f| f.id == pb.id))
                        .map(|fd| {
                            let location = fd
                                .locations
                                .first()
                                .map(|l| match l.line {
                                    Some(n) => format!("`{}:{}`", l.path, n),
                                    None => format!("`{}`", l.path),
                                })
                                .unwrap_or_default();
                            (location, fd.claim.clone())
                        })
                });
            if let Some((location, claim)) = shown {
                prior_blocker_lines.push(section::PriorBlockerLine {
                    id: pb.id,
                    disposition: pb.disposition,
                    location,
                    claim,
                });
            }
        }
    }
    let verdict_warning_line = semantics.warning.as_ref().map(|w| format!("WARNING: {w}"));
    // ACCEPT that leaves prior blockers unchecked keeps its verdict but earns an operator
    // WARNING - shown on the console and in the handoff (a run warning, before it is rendered).
    if let Some(w) = &semantics.warning {
        ctx.run_warnings.push(w.clone());
    }

    // (wave 28c, D11) a reviewer that compacted its context is seen: the compactions its engine
    // REPORTED in the event streams of every turn - n > 0 is recorded (ledger `compactions`) and
    // warned about; none reported by a reviewer with a context window (context_tokens) is
    // `unknown` (the installed codex's `exec --json` reports no compaction event: none seen is not
    // none happened); otherwise null.
    let compaction_warning = {
        let cont = ctx.hpath("continue.events.jsonl");
        let retry = ctx.hpath("denial-retry.events.jsonl");
        let repair = ctx.hpath("repair.events.jsonl");
        let mut paths: Vec<&Path> =
            vec![ctx.events_path.as_path(), retry.as_path(), cont.as_path()];
        if !ctx.is_codex() {
            paths.push(repair.as_path());
        }
        let n = compaction_count(&paths) + sec.repair_compactions;
        if n > 0 {
            sec.compactions = Some(serde_json::Value::from(n));
            let w = format!(
                "the reviewer compacted its context {n} time(s) - the reply may rest on a summary of the brief"
            );
            sec.engine_warnings.push(w.clone());
            Some(w)
        } else {
            if ctx.context_tokens > 0 {
                sec.compactions = Some(serde_json::Value::String("unknown".into()));
            }
            None
        }
    };

    // (0.6.0, wave 29b, E15) a usable reply whose turn saw a REJECTING rate-limit event: the route's
    // health gets the mark a failed quota turn would get - the same classifier on the same quota
    // text (a usage window with its reset, a burst 10 minutes) -, kept in engine_run.quota_mark and
    // in the machine-wide record; every reader takes it as a quota failure right after the reply.
    if ctx.engine == "claude" && usable {
        if let Some(mark_text) = sec
            .claude_turns
            .iter()
            .map(|c| c.turn.quota_mark.clone())
            .find(|m| !m.is_empty())
        {
            let (code, message) = c3_core::health::convert_from_provider_error_text(&mark_text);
            let kind = c3_core::health::failure_kind("quota", &format!("{code} {message}"));
            let retry_after =
                c3_core::health::retry_after_in(&message, parse_reference(), &chrono::Local)
                    .map(c3_core::health::format_offset_iso);
            sec.claude_quota_mark = Some(finalize_pf(c3_core::ledger::ProviderFailure {
                class: "quota".into(),
                kind: Some(kind),
                code,
                message: message.chars().take(200).collect(),
                retry_after,
                ..Default::default()
            }));
        }
    }

    // Render the handoff markdown (and the salvaged partial file, when a turn was killed).
    let (mut handoff_md, mut partial_md) = render_handoff(RenderHandoff {
        ctx: &ctx,
        bridge_outcome: &bridge_outcome,
        wall: wall_seconds,
        usage: &usage,
        thread: &thread,
        thread_source: &thread_source,
        thread_candidate: &thread_candidate,
        structured: structured.as_ref(),
        finding_ids: &finding_ids,
        validation_error: &base_validation_error,
        provider_failure: provider_failure.as_ref(),
        raw_text: &raw_text,
        drift: &drift,
        sec: &sec,
        main_event_error: &main_event_error,
        main_stderr: &main_stderr,
        prior_blockers: &prior_blocker_lines,
        verdict_warning: verdict_warning_line.as_deref(),
    });
    // (0.4.0) whatever text of a turn came here another way
    super::scrub::text(&mut handoff_md);
    if let Some(p) = partial_md.as_mut() {
        super::scrub::text(p);
    }
    let handoff_rel = ctx.hf("md");
    let events_rel = ctx.hf("events.jsonl");
    // `.reply.json` was already written (or its failure handled as a total bridge failure) above,
    // before the format-repair/findings work, so `reply_json_rel` is final here.

    // Build the ledger entry.
    let mut entry = build_entry(BuildEntry {
        ctx: &ctx,
        bridge_outcome: &bridge_outcome,
        wall: wall_seconds,
        usage: &usage,
        thread: &thread,
        thread_source: &thread_source,
        structured: structured.as_ref(),
        finding_ids: &finding_ids,
        counts: &counts,
        validation_error: &validation_error,
        provider_failure: provider_failure.clone(),
        handoff_rel: &handoff_rel,
        reply_json_rel: &reply_json_rel,
        events_rel: &events_rel,
        drift: &drift,
        sec: &sec,
        stall: stall_record.clone(),
    });
    // The ledger `when` is the run's START (`$startedAt`), not the commit time (`build_entry`
    // stamps `iso_now()` as a placeholder). This makes the panel's overlap check (last start <
    // first finish) hold for concurrent members.
    entry.when = when_iso;
    entry.thread_candidate = thread_candidate.clone();
    // (wave 8 = plugin wave 30, T15) a codex run's quota windows, tokens, sub-agent switch and
    // budget - appended at the END of the entry, after commit_wait_ms (the order of the keys before
    // stays as it was; an entry without them stays valid)
    if ctx.is_codex() {
        entry.quota = Some(
            sec.run_quota
                .as_ref()
                .map(|q| q.quota.clone())
                .unwrap_or_else(c3_core::quota::null_quota),
        );
        entry.tokens = Some(sec.run_quota.as_ref().and_then(|q| q.tokens.clone()));
        entry.subagents_allowed = Some(ctx.subagents_allowed);
        entry.budget = sec.budget_record.clone();
    }
    // (wave 27c, D16) `kill_confirmed`: present as `null` when no tree kill happened this run,
    // `true` when the kill was confirmed, `false` when it could not be. An unconfirmed kill also
    // pushes the warning naming the pid that may still run (the continuation was already
    // suppressed and the outcome already says so).
    // (wave 27c, D16) every kill of the run counts - the secondary turns' too: confirmed only when
    // every one was confirmed and left no survivor.
    if !sec.kill_checks.is_empty() {
        let secondary_ok = sec
            .kill_checks
            .iter()
            .all(|(c, s)| c.confirmed && s.is_empty());
        kill_confirmed_state = Some(kill_confirmed_state.unwrap_or(true) && secondary_ok);
    }
    entry.kill_confirmed = Some(kill_confirmed_state);
    // (wave 28c, D11) the compaction warning in warnings[] (an engine's already came with its turn
    // warnings; a codex entry records the run warnings).
    if let Some(w) = &compaction_warning {
        let v = serde_json::Value::String(w.clone());
        if !entry.warnings.contains(&v) {
            entry.warnings.push(v);
        }
    }
    // `Add-KillCheck`'s warnings: the main turn's, then the secondary turns'.
    let main_warning = main_kill
        .as_ref()
        .and_then(|c| kill_check_warning(c, &timeout_survivors, "main turn"));
    for w in main_warning
        .into_iter()
        .chain(sec.kill_warnings.iter().cloned())
    {
        entry.warnings.push(serde_json::Value::String(w));
    }
    // Prior-finding lifecycle records (F04-4): this reply's `prior_findings` reports, the
    // unchecked prior blockers, and — when the semantics contradict the verdict — the blanked
    // verdict and the `validation_error` naming the contradiction (the findings stay ingested).
    let prior_ledger_for_summary: Vec<(String, String)> = prior_ledger
        .iter()
        .map(|p| (p.id.clone(), p.status.clone()))
        .collect();
    entry.prior_findings = prior_ledger;
    entry.unchecked_prior_blockers = semantics
        .unchecked
        .iter()
        .map(|s| serde_json::Value::String(s.clone()))
        .collect();
    if structured.is_some() && semantics.verdict_invalid() {
        entry.verdict = String::new();
        entry.validation_error = semantics.validation_error();
    }

    // after the handoff was made: said on the console and in the entry
    if let Some(w) = super::scrub::stored(&mut entry, "sessions.json") {
        entry.warnings.push(serde_json::Value::String(w.clone()));
        ctx.run_warnings.push(w);
    }
    // Keep a copy for telemetry (the entry is moved into the commit below).
    let entry_for_telemetry = if ctx.telemetry_enabled {
        Some(entry.clone())
    } else {
        None
    };
    // (arena votes, C1e) the mark that lets this installation know its own reply again; never in the
    // telemetry event, whose copy of the entry is taken above
    if let Some(votes) = &ctx.votes {
        let (mark, line) = votes.mark_for_entry(ctx.votes_key.as_ref(), &entry.consult_id);
        if let Some(mark) = mark {
            entry
                .extra
                .insert("arena".into(), serde_json::Value::String(mark));
        }
        if let Some(line) = line {
            println!("{line}");
        }
    }

    // Commit under the write lock: the handoff `.md` (and the salvaged `.partial.md`). The raw
    // `.reply.json` was already written above, before the lock (crash-safety), so it is not in
    // the commit `files` list.
    let mut files = vec![(handoff_rel.clone(), handoff_md.clone().into_bytes())];
    if let Some(pm) = &partial_md {
        files.push((sec.partial_rel.clone(), pm.clone().into_bytes()));
    }
    // Timeout survivors: keep the recovery record in the `survivors` state (a live process of
    // this run is still out there) so the commit does not delete it and the next run is
    // refused until they exit. Written before the write lock, as the plugin does after the
    // kill (`codex-consult.ps1:3375`).
    // (wave 28e, E1 / E18 / E23) what the kills left that keeps the record: the main turn's, then a
    // secondary turn's (whose lists replace the main turn's; an unknown tree's why stays).
    // (wave 3c, F23-3) Each kill wrote it already, at the kill; it is written again here, with the
    // survivors' entries read at the kill, on the run's base record.
    let kept = merged_kept(main_kept.clone(), sec.kept_kill.clone());
    let mut kept_rec: Option<PendingRecord> = None;
    let disposition = if register_failure_text.is_some() {
        // (rows (e)) leave the record at `launching` (child cleared) so the next run recovers it;
        // the ledger entry below records the failed outcome.
        let mut launching = base_record.clone();
        launching.state = PendingState::Launching;
        launching.child_pid = None;
        launching.child_start_time = String::new();
        launching.note = "the engine process could not be registered; it was stopped".to_string();
        let _ = store.write_pending(&pending, &launching);
        RecoveryDisposition::Retain
    } else if let Some(k) = kept {
        // (wave 28e, E1 / E18 / E23) survivors OR descendants the kill could not verify OR an
        // unknown tree (`kill_unconfirmed`): the record is kept in state `survivors`.
        let survivor_rec = kept_record(&base_record, &k);
        let written = store.write_pending(&pending, &survivor_rec);
        // (wave 7b, F38-1) the record is written clean: the codex home's copy of a kill's record
        // is not needed any more
        if written.is_ok() {
            kill_site.drop_copy();
        }
        // (wave 3e, F30-2) no commit without the kill's evidence on disk: a kill whose record was
        // written neither before nor after it, and this write failing too, ends the run refused -
        // nothing is committed (the record on disk may name only the killed child). (Wave 7b,
        // F38-1) A kill that found no record anywhere did not happen: its tree runs, the launch
        // record names its root.
        if let (Err(e), Some(lost)) = (
            &written,
            kill_record_lost.as_ref().or(sec.kill_record_lost.as_ref()),
        ) {
            let left = main_kill
                .iter()
                .chain(sec.kill_checks.iter().map(|(c, _)| c))
                .find(|c| c.not_killed)
                .map(|c| c.root_pid);
            let tail = match left {
                Some(root) => format!(
                    "the reviewer tree (pid {root}) was left running as the evidence - the next consultation of this task is refused while it runs"
                ),
                None => "make sure no process of it still runs before the next consultation of this task".to_string(),
            };
            return refuse(&format!(
                "the kill's evidence is not on disk: {lost}; the end of the run could not write it either ({}). This run is not committed: no ledger entry was written and the stores were not touched - {tail} (bridge outcome: {bridge_outcome}).",
                c3_core::one_line(&e.to_string())
            ));
        }
        kept_rec = Some(survivor_rec);
        RecoveryDisposition::Retain
    } else if left_over {
        RecoveryDisposition::Retain
    } else {
        RecoveryDisposition::Remove
    };
    // `recovery record kept: <path> (state '<state>')` in the summary (`$pendingNote`).
    let pending_note = if disposition == RecoveryDisposition::Retain {
        let state = if register_failure_text.is_some() {
            "launching"
        } else if left_over {
            "reserved"
        } else {
            "survivors"
        };
        format!(
            "recovery record kept: {} (state '{state}')",
            store_pending_path(&store, &pending).display()
        )
    } else {
        String::new()
    };
    // (D2-D4) The run is over and its reply files are on disk. Mark the recovery record
    // `committing`, naming this run's kept `.reply.json` (collab-relative), BEFORE the write lock:
    // a commit that never completes — the lock never had (D3), or the bridge stopped inside it
    // (D4) — leaves a record that says where the reply is and stays `committing` for the next run
    // to consume. The timeout-survivors path keeps its own `survivors` record instead.
    let reply_json_record = if reply_json_rel.is_empty() {
        String::new()
    } else {
        c3_core::paths::repo_relative(&ctx.repo_root, &ctx.reply_json_path)
            .unwrap_or_else(|| ctx.reply_json_path.to_string_lossy().to_string())
    };
    // (wave 3c, F23-3) a kept record stays the kept one (a blocked commit below rewrites it with
    // its note, never with the base record that lacks the kill's evidence)
    let mut committing_record = kept_rec.unwrap_or_else(|| base_record.clone());
    if disposition == RecoveryDisposition::Remove || left_over {
        committing_record.state = PendingState::Committing;
        committing_record.note = "the run is over; committing under the write lock".to_string();
        if !reply_json_record.is_empty() {
            committing_record.reply_json = Some(reply_json_record.clone());
        }
        let _ = store.write_pending(&pending, &committing_record);
    }
    // (wave 26b, D13; 26c, D2; 27c, D7; 28b, D13 / F36-6, F37-1) the run's outcome on its endpoint
    // into the machine-wide health file (a usable reply clears the endpoint - class ok -, a provider
    // failure marks it, class operator excepted) - now, BEFORE the write lock, with the full budget
    // (3 x 5 s). The record is built ONCE: the same record goes into the journal at the commit and
    // into the retry after it (applying is idempotent). ANY failure is retried after the commit, its
    // cause named; the ledger keeps the truth either way. Disabled with CODEX_CONSULT_HEALTH=none.
    let health_repo = ctx.repo_root.to_string_lossy().to_string();
    let health_path = if ctx.identity.resolved {
        c3_core::health::machine_health_path(&providers::get_codex_home())
    } else {
        None
    };
    let health_record = health_path.as_ref().and_then(|_| {
        let failure = provider_failure
            .as_ref()
            .map(|pf| c3_core::health::MachineFailure {
                class: pf.class.clone(),
                kind: pf.kind.clone().unwrap_or_default(),
                when: pf.when.clone(),
                retry_after: pf.retry_after.clone(),
                message: pf.message.clone(),
            });
        let mark = sec
            .claude_quota_mark
            .as_ref()
            .map(|m| c3_core::health::MachineFailure {
                class: m.class.clone(),
                kind: m.kind.clone().unwrap_or_default(),
                when: m.when.clone(),
                retry_after: m.retry_after.clone(),
                message: m.message.clone(),
            });
        // (wave 8 = plugin wave 30) the run's quota windows travel on the record; a run without an
        // outcome record (a timeout, a stall, a budget stop) writes a record of class '' with them
        c3_core::health::new_machine_health_record_quota(
            &ctx.identity.fingerprint,
            &bridge_outcome,
            failure.as_ref(),
            &health_repo,
            mark.as_ref(),
            sec.run_quota.as_ref().map(|q| &q.quota),
        )
        .map(|mut r| {
            // (wave 9b, F66-3) the record names its consultation
            r.consult_id = ctx.consult_id.clone();
            // (C3 model-health) the record names its model, so a per-MODEL "not supported on this
            // login" failure is attributed to the right entry when another repository folds it in
            r.model = ctx.identity.model.clone();
            r
        })
    });
    let health_alive = |pid: u32, st: &str| crate::liveness::proc::pid_alive(pid, st);
    let mut health_retry_cause: Option<String> = None;
    if let (Some(hp), Some(rec)) = (&health_path, &health_record) {
        let res = c3_core::health::add_machine_health_endpoint(hp, rec, &health_alive);
        if res.failed() {
            health_retry_cause = Some(res.cause().unwrap_or_default());
        }
    }
    // (wave 28c, D10 / F42-6, F44-1) a journal line that could not be applied was moved aside, never
    // dropped silently: said in warnings[] and the summary (this run's updates so far - its
    // registration, its outcome).
    let mut health_summary_warnings: Vec<String> = Vec::new();
    for note in c3_core::health::take_machine_health_journal_notes() {
        let v = serde_json::Value::String(note.clone());
        if !entry.warnings.contains(&v) {
            entry.warnings.push(v);
            health_summary_warnings.push(note);
        }
    }
    // TEST HOOK: CODEX_CONSULT_TEST_COMMIT_PAUSE_MS=<ms> | <model>=<ms>[|...] — a pause held INSIDE
    // the commit, between findings.json and sessions.json (the ORPHAN window a kill can hit; the
    // write-lock contention window), applied by the store (`codex-consult.ps1:5176`).
    let commit_pause_ms = test_hook_ms(
        &c3_core::test_hooks::hook("CODEX_CONSULT_TEST_COMMIT_PAUSE_MS").unwrap_or_default(),
        &ctx.identity.model,
    )
    .unwrap_or(0);
    let write_lock = match store.take_write_lock(&ctx.task) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
            // D3 commit blocked: the write lock was not acquired within the wait. Keep the reply,
            // leave the record `committing` naming it, touch no store, exit 1. The next run
            // consumes the record like any interrupted reservation.
            let wl_path = store.task_dir(&ctx.task).join(c3_core::store::WRITE_LOCK);
            let msg = format_write_lock_refusal(&wl_path, ctx.task.as_str());
            committing_record.note =
                format!("commit blocked: {msg}; findings.json and sessions.json were not touched");
            let _ = store.write_pending(&pending, &committing_record);
            let kept = if reply_json_record.is_empty() {
                "nothing to keep".to_string()
            } else {
                reply_json_record.clone()
            };
            let pending_path = store_pending_path(&store, &pending);
            return refuse(&format!(
                "commit blocked: {msg}. This run's reply is kept ({kept}); no ledger entry was written and the stores were not touched - {} stays in state committing and the next run consumes it (bridge outcome: {bridge_outcome}).",
                pending_path.display()
            ));
        }
        Err(e) => return refuse(&format!("could not take the write lock: {e}")),
    };
    // (wave 26c, D2 / 28b, D13) the machine-wide health update that failed before the commit: its
    // record goes into the JOURNAL beside the health file now, inside the write lock (a local append -
    // no wait for the health lock, so the hold on this task's lock does not grow); this entry's
    // warning says a retry follows the commit; the retry after the lock is released - or the next
    // run of any repository, should this one die first - applies the journal and empties it.
    let mut health_journal_failed = false;
    if let (Some(cause), Some(hp), Some(rec)) = (&health_retry_cause, &health_path, &health_record)
    {
        let mid = match c3_core::health::add_machine_health_journal(hp, rec) {
            Ok(()) => "the record is kept in the journal; ".to_string(),
            Err(why) => {
                health_journal_failed = true;
                format!("the journal could not be written ({why}); ")
            }
        };
        let w = format!(
            "machine-wide health not updated at the commit ({cause}); {mid}a retry follows the commit"
        );
        entry.warnings.push(serde_json::Value::String(w.clone()));
        health_summary_warnings.push(w);
    }

    // The write-lock wait (`commit_wait_ms`): 0 when the first attempt won it, else the measured
    // wait; a contended commit says so in a summary line (F11-3).
    let commit_wait_ms = write_lock.wait_ms() as i64;
    entry.commit_wait_ms = commit_wait_ms;
    let commit = CommitRequest {
        entry,
        findings: delta,
        pending: &pending,
        disposition,
        files: &files,
        bootstrap_cwd: ctx.repo_root.to_string_lossy().to_string(),
        bootstrap_tool: ctx.codex_version.clone(),
        commit_pause_ms,
    };
    let receipt = match store.commit(&write_lock, commit) {
        Ok(r) => r,
        Err(e) => return refuse(&format!("the commit failed: {e}")),
    };
    if left_over {
        // (0.4.0) in the ledger, but something of the run is left: the record names it, and no process
        let mut ended = base_record.clone();
        ended.state = PendingState::Reserved;
        ended.child_pid = None;
        ended.child_start_time = String::new();
        ended.note = "the run is over; what it left is named in its warnings".to_string();
        ended.extra.insert("phase".into(), release::ENDED.into());
        let _ = store.write_pending(&pending, &ended);
    }
    drop(write_lock);

    // (wave 27c, D8 / 28b, D13) the FULL machine-health retry (3 x 5 s), outside the write lock: it
    // applies the journal (this run's record and any other) and empties it; its OUTCOME, either way,
    // is in the summary (the console, and a detached run's status record). Never fails the run.
    let mut health_lines: Vec<String> = Vec::new();
    // the ledger has the run, its reservation could not go: said, and the reply's exit stays
    health_lines.extend(receipt.cleanup_warning.map(|w| format!("warning    : {w}")));
    if let (Some(cause), Some(hp), Some(rec)) = (&health_retry_cause, &health_path, &health_record)
    {
        let res = c3_core::health::add_machine_health_endpoint(hp, rec, &health_alive);
        if res == c3_core::health::HealthUpdate::Written {
            health_lines.push(
                "health     : machine-wide health updated by the retry after the commit (the journal applied)"
                    .to_string(),
            );
        } else {
            let why = res.cause().unwrap_or_else(|| cause.clone());
            let waits = if health_journal_failed {
                String::new()
            } else {
                format!(
                    " - the record waits in {} for the next run",
                    c3_core::health::machine_health_journal_path(hp).display()
                )
            };
            health_lines.push(format!(
                "warning    : machine-wide health not updated by the retry after the commit ({why}){waits}"
            ));
        }
    }
    // (wave 28c, D10) the journal's unreadable lines found by the updates after the commit: the
    // summary
    for note in c3_core::health::take_machine_health_journal_notes() {
        health_lines.push(format!("warning    : {note}"));
    }

    // Telemetry: record this consultation to the spool (errors ignored) - after the commit, so an
    // event is never spooled for an uncommitted entry. The run's switch is re-checked inside
    // `record_consultation`; a dry run never reaches this point.
    // (wave 2b) an event that is not spooled is never lost silently: said on the console and
    // counted (`c3 telemetry --status`); the entry is already committed. The wording is the
    // plugin's for an event it gives up on (`- dropped`, harness-telemetry FORGET D3): C3 does not
    // retry it after the commit.
    if let Some(entry) = &entry_for_telemetry {
        match telemetry::record_consultation(
            entry,
            None,
            &telemetry::Config {
                telemetry: ctx.o.telemetry,
            },
        ) {
            Err(e) => {
                telemetry::note_not_spooled(&e.to_string());
                println!("warning    : telemetry event not spooled ({e}) - dropped");
            }
            // (wave 6, the plugin's wave 28 R17) the event is in the spool: the detached sender
            // starts now (not waited for) - a panel member leaves it to its panel run, a run that
            // keeps its recovery record starts none (the next run's sender delivers). Never fails
            // the run.
            Ok(_) => {
                if ctx.panel_member.is_none() && disposition == RecoveryDisposition::Remove {
                    telemetry::start_sender_quietly();
                }
            }
        }
    }

    // Summary.
    let reply_body = structured
        .as_ref()
        .map(|s| {
            if s.reply_markdown.trim().is_empty() {
                "_(empty reply_markdown)_".to_string()
            } else {
                s.reply_markdown.clone()
            }
        })
        .unwrap_or_else(|| raw_text.trim().to_string());
    // The `structured : INVALID (...)` summary line (a prose reply kept as the reply of record);
    // it uses the FULL ledger validation_error (with the repair suffix), unlike the handoff.
    let structured_invalid =
        if !ctx.r.raw && usable && structured.is_none() && !raw_text.trim().is_empty() {
            format!(
                "structured : INVALID ({validation_error}) - raw text kept; no findings recorded"
            )
        } else {
            String::new()
        };
    let section = structured
        .as_ref()
        .map(|s| {
            section::format_structured_section(
                s,
                &finding_ids,
                &prior_blocker_lines,
                verdict_warning_line.as_deref(),
            )
        })
        .unwrap_or_default();

    let verdict_line = structured.as_ref().map(|s| {
        // A verdict the semantics invalidated (F04-4/6) shows `(invalid: <reason>)`, not the
        // reviewer's token (`codex-consult.ps1:4989`).
        if semantics.verdict_invalid() {
            return format!("verdict    : (invalid: {})", semantics.validation_error());
        }
        let v = match s.verdict {
            c3_core::engine::Verdict::Accept => "ACCEPT",
            c3_core::engine::Verdict::Hold => "HOLD",
            c3_core::engine::Verdict::Reject => "REJECT",
            c3_core::engine::Verdict::Advise => "ADVISE",
        };
        format!(
            "verdict    : {} - {}",
            v,
            c3_core::one_line(&s.verdict_reason)
        )
    });
    // The `prior      :`/`unknown ids:`/`supersedes :` lines (`codex-consult.ps1:4995-5004`).
    let prior_line = if prior_ledger_for_summary.is_empty() {
        String::new()
    } else {
        format!(
            "prior      : {}",
            prior_ledger_for_summary
                .iter()
                .map(|(id, st)| format!("{id} {st}"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let unknown_ids_line = if unknown_prior_ids.is_empty() {
        String::new()
    } else {
        format!(
            "unknown ids: {} (not in findings.json; ignored)",
            unknown_prior_ids.join(", ")
        )
    };
    let supersedes_line = if unknown_supersedes.is_empty() {
        String::new()
    } else {
        format!(
            "supersedes : {} not in findings.json (kept on the new finding only)",
            unknown_supersedes.join(", ")
        )
    };
    let findings_line = structured.as_ref().map(|_| {
        if finding_ids.is_empty() {
            "findings   : none".to_string()
        } else {
            format!(
                "findings   : {} -> {} in findings.json",
                section::format_severity_counts(&counts),
                section::format_id_range(&finding_ids)
            )
        }
    });

    // The `continued  :` console line (`codex-consult.ps1:4559`).
    let continue_line = sec.timeout_continue.as_ref().map(|tc| {
        if sec.continued {
            format!(
                "continued  : the main turn was killed at {} s of {} s; one continuation turn on thread {} answered in {} s",
                fmt_wall(wall_seconds),
                ctx.r.timeout_sec,
                sec.continue_thread,
                fmt_wall(sec.continue_wall),
            )
        } else {
            let mut l = format!("continued  : {}", tc.outcome);
            if sec.continue_wall > 0.0 || tc.events.is_some() {
                l.push_str(&format!(" (in {} s)", fmt_wall(sec.continue_wall)));
            }
            if !sec.continue_thread.is_empty() {
                l.push_str(&format!(" - thread {}", sec.continue_thread));
            }
            l
        }
    });
    let partial_abs = if sec.partial_needed {
        ctx.hpath("partial.md").to_string_lossy().to_string()
    } else {
        String::new()
    };
    // (0.2.5 R8, F10-7) a panel member that got here ended normally: its stream note goes
    if ctx.panel_member.is_some() {
        super::detach::drop_member_stream(
            &ctx.collab_root.join(ctx.task.as_str()),
            &format!("{:02}", ctx.nn),
        );
    }
    // (A1) A detached single run names the stream of the turn that ended it (the dead read-insist
    // re-ask's, else the primary's - the summary's `events file:`) and where its reply lies, so a
    // failed run's death record carries `events_file`/`last_event`/`events_mtime`/`partial_hint`
    // although the commit removed its `.consult.pending*` record (a re-ask writes none).
    if super::detach::is_active() && ctx.panel_member.is_none() {
        // (F11-11) the turn that ENDED the run: a dead read-insist re-ask, else the last secondary
        // turn that wrote a stream (the format repair, then the timeout continuation), else the
        // primary - never the primary when a later turn has its own stream.
        let kept = |rel: &Option<String>| {
            rel.as_ref()
                .map(|r| ctx.collab_root.join(ctx.task.as_str()).join(r))
                .filter(|p| run_fs::is_file(p))
                .map(|p| p.to_string_lossy().to_string())
        };
        let (turn, events_abs) = match sec.read_insist_dead_events.clone() {
            Some(e) => ("read-insist", e),
            None => match kept(&sec.repair_events_rel) {
                Some(e) => ("format repair", e),
                None => match kept(&sec.continue_events_rel) {
                    Some(e) => ("timeout continuation", e),
                    None => ("main", ctx.events_path.to_string_lossy().to_string()),
                },
            },
        };
        let mut hint: Vec<String> = Vec::new();
        if !partial_abs.is_empty() {
            hint.push(format!(
                "the salvaged partial reply of that run is at {partial_abs}"
            ));
        }
        if !reply_json_rel.is_empty() {
            hint.push(format!(
                "its raw reply is kept at {}",
                ctx.reply_json_path.display()
            ));
        }
        hint.push(format!(
            "the raw event stream of the turn that ended it is at {events_abs} (it may hold a usable reply)"
        ));
        super::detach::note_engine_stream(super::detached::StreamNote {
            consult_id: ctx.consult_id.clone(),
            handoff: format!("{:02}", ctx.nn),
            turn: turn.to_string(),
            events_file: events_abs,
            partial_hint: hint.join("; "),
        });
    }
    // The summary/handoff show the reviewer lineage with the engine tag (`... [agy]`); the ledger
    // `lineage` field stays bare.
    let lineage_shown = c3_core::lineage::format_reviewer_lineage(
        &ctx.identity.provider,
        &ctx.identity.model,
        &ctx.engine,
    );
    let s = summary::SummaryInputs {
        bridge_outcome: bridge_outcome.clone(),
        usable,
        wall_seconds: fmt_wall(wall_seconds),
        lineage_shown,
        mode: ctx.effective_mode.clone(),
        mode_fallback: ctx
            .mode_fallback
            .as_ref()
            .map(|mf| (mf.from.clone(), mf.reason.clone())),
        thread: thread.clone(),
        thread_source: thread_source.clone(),
        thread_candidate: thread_candidate.clone(),
        consult_id: ctx.consult_id.clone(),
        quota_line: sec.quota_line.clone(),
        continue_line: continue_line.unwrap_or_default(),
        repair_console: sec.repair_console.clone(),
        repair_drift: sec.drift_notes.clone(),
        partial_path: partial_abs,
        partial_footer: sec.partial_footer.clone(),
        resume_command: sec.resume_command.clone(),
        commit_wait_line: if commit_wait_ms > 0 {
            format!("write lock : waited {commit_wait_ms} ms for another commit of this task")
        } else {
            String::new()
        },
        verdict_line: verdict_line.unwrap_or_default(),
        findings_line: findings_line.unwrap_or_default(),
        prior_line,
        unknown_ids_line,
        supersedes_line,
        structured_invalid,
        reply_path: ctx.reply_path.to_string_lossy().to_string(),
        reply_json_path: if reply_json_rel.is_empty() {
            String::new()
        } else {
            ctx.reply_json_path.to_string_lossy().to_string()
        },
        // (Item 4) when a read-insist re-ask ran the review and then died, the "events file:" line
        // points to that last attempt's stream (the review that ended the run), not the primary's.
        events_path: sec
            .read_insist_dead_events
            .clone()
            .unwrap_or_else(|| ctx.events_path.to_string_lossy().to_string()),
        reply_body,
        section,
        engine_warnings: {
            // (wave 26c D2 / 28b D13 / 28c D10) the machine-health warnings of warnings[] (the
            // update at the commit, the journal's unreadable lines) print as `warning    :` summary
            // lines too, after any engine-turn warnings.
            let mut w = sec.engine_warnings.clone();
            for hw in &health_summary_warnings {
                if !w.contains(hw) {
                    w.push(hw.clone());
                }
            }
            w
        },
        health_lines,
        pending_note,
        denial_retry_line: sec.denial_console.clone(),
        ..Default::default()
    };
    // Run warnings print before the summary block (`foreach ($rw in $runWarnings)`).
    for w in ctx
        .run_warnings
        .iter()
        .filter(|w| !ctx.said_warnings.contains(w) || c3_core::spelling::plugin())
    {
        println!("WARNING: {}", super::flags::flags(w));
    }
    let mut rendered = summary::render_summary(&s);
    rendered.iter_mut().for_each(super::scrub::text);
    for line in &rendered {
        println!("{line}");
    }
    // A detached single run keeps its summary block and its one member's final state in the
    // status file (a panel member's own run never has the sink active — the panel scheduler
    // reports its members instead).
    if super::detach::is_active() && ctx.panel_member.is_none() {
        super::detach::note_single_run_summary(&rendered);
        let handoff = format!("{:02}", ctx.nn);
        let n = ctx.consult_n;
        let (state, outcome) = if usable {
            ("usable".to_string(), "usable reply".to_string())
        } else {
            // `bridge_outcome` already carries the `failed: ...` phrasing.
            ("failed".to_string(), bridge_outcome.clone())
        };
        let wall = round1(wall_seconds);
        let reply_rel_final = ctx.hf("md");
        super::detach::update_member(1, |m| {
            m.state = state;
            m.outcome = outcome;
            m.n = Some(n);
            m.handoff = handoff;
            m.wall_seconds = Some(wall);
            m.reply = reply_rel_final;
        });
    }

    if usable {
        0
    } else {
        classify_exit(&bridge_outcome, provider_failure.as_ref())
    }
}

fn round1(s: f64) -> f64 {
    (s * 10.0).round() / 10.0
}

/// Give a recorded provider failure the plugin's full shape (`New-ProviderFailure` always
/// writes `kind` and `hint`, and stamps `when`).
fn finalize_pf(mut pf: c3_core::ledger::ProviderFailure) -> c3_core::ledger::ProviderFailure {
    if pf.kind.is_none() {
        pf.kind = Some(String::new());
    }
    if pf.hint.is_none() {
        pf.hint = Some(String::new());
    }
    if pf.when.is_empty() {
        pf.when = iso_now();
    }
    pf
}

/// Build a codex run's `provider_failure` from its evidence (`codex-consult.ps1:4093`): an SSE
/// `data:{...}` line on stderr, the event-stream error, the stderr tail, then the bridge's own
/// reason — the first non-empty through the one classifier.
fn codex_failure_pf(
    bridge_outcome: &str,
    event_error: &str,
    stderr_text: &str,
) -> c3_core::ledger::ProviderFailure {
    let sse_last = stderr_text
        .split(['\r', '\n'])
        .map(|l| l.trim())
        .rfind(|l| l.starts_with("data:") && l.contains('{'))
        .unwrap_or("");
    let stderr_tail = stderr_text
        .split(['\r', '\n'])
        .map(|l| l.trim())
        .rfind(|l| !l.is_empty())
        .unwrap_or("");
    let reason = bridge_outcome
        .strip_prefix("failed: ")
        .unwrap_or(bridge_outcome);
    let source = [sse_last, event_error, stderr_tail, reason]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or("");
    let (code, message) = c3_core::health::convert_from_provider_error_text(source);
    let class = c3_core::health::provider_failure_class(&format!("{code} {message}"));
    let kind = c3_core::health::failure_kind(&class, &format!("{code} {message}"));
    // Parse a reset hint out of the failure message (`try again at <date>`, `try again at 9:43
    // PM.`, `retry in 32s`), so a later run on the endpoint honours it — the plugin records
    // `retry_after` on a codex failure too (`New-ProviderFailure`: this machine's zone, at the
    // moment of parsing).
    let retry_after = c3_core::health::retry_after_in(&message, parse_reference(), &chrono::Local)
        .map(c3_core::health::format_offset_iso);
    finalize_pf(c3_core::ledger::ProviderFailure {
        class,
        kind: Some(kind),
        code,
        message,
        retry_after,
        ..Default::default()
    })
}

// ------------------------------------------------------------------- engine (agy/muse) turns

/// (0.6.1) The moment a provider failure's reset time is parsed at - the reference of a duration
/// and of a reset time without a date ("try again at 9:43 PM.": today, or tomorrow once past):
/// the system clock; TEST HOOK: `CODEX_CONSULT_NOW`, the consult clock (`Get-ConsultClock -Peek`
/// in `New-ProviderFailure`). The failure's `when` stays the system's.
fn parse_reference() -> chrono::DateTime<chrono::FixedOffset> {
    crate::providers::get_consult_clock_peek()
        .unwrap_or_else(|_| chrono::Local::now().fixed_offset())
}

/// An engine run's `provider_failure`: the forced class (D12 tree check / a turn's own class)
/// outranks the classified evidence.
fn finalize_engine_pf(
    mut pf: c3_core::ledger::ProviderFailure,
    forced_class: &str,
) -> c3_core::ledger::ProviderFailure {
    // The tree check's forced class (D12, `permission`) outranks the adapter's class.
    if forced_class == "permission" {
        pf.class = "permission".to_string();
    }
    pf.kind = Some(c3_core::health::failure_kind(
        &pf.class,
        &format!("{} {}", pf.code, pf.message),
    ));
    // Parse a reset hint out of the message (`Please retry in 32s`, `Try again in 2 hours`).
    if pf.retry_after.is_none() {
        pf.retry_after =
            c3_core::health::retry_after_in(&pf.message, parse_reference(), &chrono::Local)
                .map(c3_core::health::format_offset_iso);
    }
    finalize_pf(pf)
}

/// (wave 26b, D16) The new prompt's estimated token size: the ask's character count plus the
/// brief file's byte length, at 4 characters a token (ceiling), matching the plugin's
/// `$promptEstimate`.
fn estimate_prompt_tokens(prompt: &str, brief_path: Option<&Path>) -> i64 {
    let mut chars = prompt.chars().count() as i64;
    if let Some(p) = brief_path {
        if let Ok(m) = std::fs::metadata(p) {
            chars += m.len() as i64;
        }
    }
    ((chars as f64) / 4.0).ceil() as i64
}

/// (0.6.0, wave 29, item 9) The coordinator compared again with the model a claude run resolved:
/// an alias the warning was given on may have resolved elsewhere (or the other way round) - a warning
/// in the run's engine warnings (`codex-consult.ps1`, after the engine_run record).
fn claude_coordinator_recheck(ctx: &Context, sec: &mut Secondary) {
    if ctx.engine == "claude"
        && !ctx.engine_model.is_empty()
        && ctx.engine_model != ctx.identity.model
    {
        let kind = |m: &str| {
            c3_core::host::coordinator_match_kind_auth(
                &ctx.coordinator,
                &ctx.identity.provider,
                m,
                &ctx.engine,
                &ctx.engine_auth,
            )
        };
        let (before, after) = (kind(&ctx.identity.model), kind(&ctx.engine_model));
        let shown = c3_core::lineage::format_reviewer_lineage(
            &ctx.identity.provider,
            &ctx.identity.model,
            &ctx.engine,
        );
        if !after.is_empty() && after != before {
            if let Some(w) = c3_core::host::coordinator_reviewer_warning_auth(
                &ctx.coordinator,
                &ctx.identity.provider,
                &ctx.engine_model,
                &ctx.engine,
                &format!("{shown} (resolved {})", ctx.engine_model),
                &ctx.engine_auth,
            ) {
                sec.engine_warnings.push(w);
            }
        } else if after.is_empty() && !before.is_empty() {
            sec.engine_warnings.push(format!(
            "coordinator: {shown} resolved to {} - not the coordinator's own model ({}) after all; the warning above was given before the run",
            ctx.engine_model,
            ctx.coordinator.model.clone().unwrap_or_default()
        ));
        }
    }
}

/// `Read-TurnSalvage`: the engine's salvage reader (claude: its stream-json assistant events;
/// vibe: its NDJSON assistant messages and unique effects; every other engine the codex reader).
/// `model` is the turn's model (qwen: a stream its init guard refuses is salvaged as nothing).
fn turn_salvage(engine: &str, model: &str, events_text: &str) -> super::secondary::Salvage {
    if engine == "claude" {
        crate::engines::claude::claude_salvage(events_text)
    } else if engine == "vibe" {
        crate::engines::vibe::vibe_turn_salvage(events_text)
    } else if engine == "mcode" {
        crate::engines::mcode::mcode_turn_salvage(events_text)
    } else if engine == "zcode" {
        crate::engines::zcode::zcode_turn_salvage(events_text)
    } else if engine == "mimo" {
        crate::engines::mimo::mimo_turn_salvage(events_text)
    } else if engine == "qwen" {
        crate::engines::qwen::qwen_turn_salvage(events_text, model)
    } else {
        super::secondary::read_codex_salvage(events_text)
    }
}

fn classify_exit(outcome: &str, pf: Option<&c3_core::ledger::ProviderFailure>) -> i32 {
    // The plugin exits 1 for every non-usable outcome (`codex-consult.ps1` summary block);
    // the class-`transport` signal codes 130/143 (a codex process killed by SIGINT/SIGTERM)
    // are an M2c+ refinement, not the timeout-kill path (which is a plain failed run = 1).
    let _ = (outcome, pf);
    1
}

/// A well-formed 36-char uuid string (`^[0-9a-fA-F-]{36}$`), the member's `consult_id` gate.
fn is_uuid36(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn iso_now() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

/// `Get-TestHookMs`: parse a test-hook value that is either a plain `<ms>` or a
/// `<model>=<ms>[|<model>=<ms>...]` map; return the ms for `model` (or the plain value), else
/// `None`.
fn test_hook_ms(value: &str, model: &str) -> Option<u64> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    if !v.contains('=') {
        return v.parse::<u64>().ok();
    }
    for part in v.split('|') {
        if let Some((m, ms)) = part.split_once('=') {
            if m.trim() == model {
                return ms.trim().parse::<u64>().ok();
            }
        }
    }
    None
}

pub(crate) fn fmt_wall(w: f64) -> String {
    if (w.fract()).abs() < f64::EPSILON {
        format!("{}", w as i64)
    } else {
        format!("{w}")
    }
}

fn model_label(id: &ReviewerIdentity) -> String {
    if id.model_source == "unknown" {
        "unknown".to_string()
    } else {
        id.model.clone()
    }
}

fn sandbox_label(o: &Options) -> String {
    if o.sandbox.is_empty() {
        "read-only".to_string()
    } else {
        o.sandbox.clone()
    }
}

/// The first 12 hex chars of a hash (`Format-ShortHash`).
fn short_hash(h: &str) -> String {
    h.chars().take(12).collect()
}

/// `Reviewer: <lineage> (provider from <src>, model from <src>; endpoint <host>; provider
/// fingerprint <short>[; <note>]; harness <harness>).` (`$reviewerLine`).
/// The reviewer identity's `endpoint <base_url>, wire_api: <x>` display (`$identity.Display`):
/// the full canonical base_url with the query redacted (`(default)` when the endpoint is
/// Codex's own default), and the wire_api label (`(default)` when the table declares none).
pub(crate) fn identity_display(id: &ReviewerIdentity) -> String {
    // (0.6.0, wave 29) a CLI engine (`Resolve-EngineIdentity`'s Display): `engine <name>
    // (<launcher>)`, `<command> CLI not found` without one - (wave 6) agy and muse as claude, not
    // the codex endpoint text - and (wave 29b, E5) a claude endpoint route's base URL and token
    // variable NAME. The http engine (C3's own) names its provider table's endpoint below.
    if matches!(
        id.engine.as_str(),
        "agy" | "muse" | "claude" | "grok" | "kimi" | "vibe" | "mcode" | "zcode" | "mimo" | "qwen"
    ) {
        let launcher = id
            .provider_config
            .get("launcher")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("{} CLI not found", id.engine));
        let mut d = format!("engine {} ({launcher})", id.engine);
        if id.auth == "endpoint" {
            if let Some(ep) = &id.endpoint {
                d.push_str(&format!(
                    ", endpoint {} (token from env {})",
                    ep.base_url, ep.env_key
                ));
            }
        }
        return d;
    }
    // The built-in openai endpoint honouring OPENAI_BASE_URL (no user table): the plugin's
    // Display is `endpoint builtin:openai via OPENAI_BASE_URL <audit>` (no wire_api clause).
    if !id.base_url.trim().is_empty() && id.provider_config.get("builtin").is_some() {
        return format!(
            "endpoint builtin:openai via OPENAI_BASE_URL {}",
            c3_core::config::audit_base_url(&id.base_url)
        );
    }
    let audit = if id.base_url.trim().is_empty() {
        "(default)".to_string()
    } else {
        crate::providers::strip_query(&id.base_url)
    };
    let wire_label = match id.wire_api.trim() {
        "" | "(built in)" => "(default)",
        other => other,
    };
    format!("endpoint {audit}, wire_api: {wire_label}")
}

pub(crate) fn reviewer_line(id: &ReviewerIdentity, engine: &str, harness: &str) -> String {
    // The reviewer line shows the engine-tagged lineage (`... [agy]`); a codex run keeps the
    // identity's own lineage byte-for-byte (an unresolved codex identity has a special form).
    let lineage = if engine.is_empty() || engine == "codex" {
        id.lineage.clone()
    } else {
        c3_core::lineage::format_reviewer_lineage(&id.provider, &id.model, engine)
    };
    let mut line = format!(
        "Reviewer: {} (provider from {}, model from {}; {}",
        lineage,
        if id.provider_source.is_empty() {
            "codex default"
        } else {
            &id.provider_source
        },
        if id.model_source.is_empty() {
            "config"
        } else {
            &id.model_source
        },
        identity_display(id)
    );
    if id.resolved {
        line.push_str(&format!(
            "; provider fingerprint {}",
            short_hash(&id.fingerprint)
        ));
        if !id.note.is_empty() {
            line.push_str(&format!("; {}", id.note));
        }
        line.push_str(&format!("; harness {harness}).",));
    } else {
        line.push_str(&format!(
            "; identity UNRESOLVED - never a parent thread: {}; harness {harness}).",
            id.note
        ));
    }
    line
}

#[cfg(test)]
mod telemetry_tests {
    use super::*;
    use c3_core::ledger::LedgerEntry;
    use std::sync::Mutex;

    // Serialises the env-mutating part of this file's tests against itself and the panel-member
    // tests below (env is process-global).
    pub(super) static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn spool_pending(home: &Path) -> usize {
        let p = home.join("c3").join("telemetry").join("spool.ndjson");
        std::fs::read_to_string(p)
            .map(|t| t.lines().filter(|l| !l.trim().is_empty()).count())
            .unwrap_or(0)
    }

    #[test]
    fn telemetry_gates_govern_enqueue() {
        let _g = ENV_LOCK.lock().unwrap();

        // The consult flow enqueues only inside `finish()`, gated by `ctx.telemetry_enabled`
        // (= `is_enabled`), and `finish()` runs only for a real (non-dry) run. `run()` gates
        // the background flush by `is_enabled(cfg) && !dry_run`.
        let on = telemetry::Config {
            telemetry: Some(true),
        };
        // A dry run never flushes and never reaches the enqueue site.
        let dry_run = true;
        assert!(!(telemetry::is_enabled(&on) && !dry_run));
        // `--telemetry off` disables the enqueue gate regardless of the environment.
        assert!(!telemetry::is_enabled(&telemetry::Config {
            telemetry: Some(false),
        }));

        // env `CODEX_CONSULT_TELEMETRY=off`: `is_enabled` false AND `record_consultation`
        // enqueues nothing (observed on an isolated spool).
        let home = std::env::temp_dir().join(format!("c3-tele-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::env::set_var("CODEX_HOME", &home);
        std::env::set_var("CODEX_CONSULT_TELEMETRY", "off");
        let off_cfg = telemetry::Config::default();
        assert!(!telemetry::is_enabled(&off_cfg));
        let entry = LedgerEntry {
            n: 7,
            ..Default::default()
        };
        let _ = telemetry::record_consultation(&entry, None, &off_cfg);
        assert_eq!(spool_pending(&home), 0, "env off must enqueue nothing");
        // (0.6.1 parity, Get-TelemetrySwitch) any value that is not on counts as off.
        std::env::set_var("CODEX_CONSULT_TELEMETRY", "maybe");
        assert!(!telemetry::is_enabled(&off_cfg));
        // A run's own `--telemetry on` wins over the environment (the plugin's -Telemetry on).
        std::env::set_var("CODEX_CONSULT_TELEMETRY", "off");
        let on_cfg = telemetry::Config {
            telemetry: Some(true),
        };
        assert!(telemetry::is_enabled(&on_cfg));
        assert_eq!(telemetry::switch(Some(true)).source, "-Telemetry");

        // Control: with the switch on, the same record DOES enqueue one event (proves the
        // guard suppresses, rather than the path being a no-op).
        std::env::remove_var("CODEX_CONSULT_TELEMETRY");
        assert!(telemetry::is_enabled(&telemetry::Config::default()));
        let _ = telemetry::record_consultation(&entry, None, &telemetry::Config::default());
        assert_eq!(spool_pending(&home), 1, "switch on enqueues one event");

        std::env::remove_var("CODEX_HOME");
        let _ = std::fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod engine_tests {
    use super::tree::{cut_files, engine_tree_note, engine_tree_outcome, AgyToolLog, TreeChanges};

    // (F11-6, F10-4) a panel member is judged against the records it was shown: a listed blocker
    // resolved in the store mid-panel stays the open blocker it was shown, a sibling's new finding
    // is not reportable; without records the live store narrowed by the ids decides; a single run
    // sees the whole store.
    #[test]
    fn a_member_is_judged_against_the_findings_it_was_shown() {
        use crate::panel::member::{ListedFinding, MemberSpec};
        let store: c3_core::findings::FindingsFile = serde_json::from_str(
            r#"{"task_id":"t","findings":[
                {"id":"F01-1","status":"fixed","severity":"blocker","claim":"resolved since"},
                {"id":"F02-1","status":"proposed","severity":"major","claim":"a sibling's new one"}]}"#,
        )
        .unwrap();
        let shown = ListedFinding {
            id: "F01-1".into(),
            status: "proposed".into(),
            severity: "blocker".into(),
            first_location: "`a.rs:3`".into(),
            claim: "as shown".into(),
            ..Default::default()
        };
        let spec = MemberSpec {
            listed_ids: vec!["F01-1".into()],
            listed: vec![shown],
            ..Default::default()
        };
        let v = member_prior_view(member_records(Some(&spec)), Some(&spec), Some(&store));
        assert_eq!(v.open_priors.len(), 1);
        assert_eq!(
            (
                v.open_priors[0].id.as_str(),
                v.open_priors[0].status.as_str(),
                v.open_priors[0].severity.as_str()
            ),
            ("F01-1", "proposed", "blocker")
        );
        assert_eq!(v.reportable, Some(vec!["F01-1".to_string()]));
        assert_eq!(v.records[0].claim, "as shown");
        // a spec with ids only: the live store narrowed by them
        let ids_only = MemberSpec {
            listed_ids: vec!["F01-1".into()],
            ..Default::default()
        };
        assert!(member_records(Some(&ids_only)).is_none());
        let v = member_prior_view(None, Some(&ids_only), Some(&store));
        assert_eq!(v.open_priors.len(), 1);
        assert_eq!(v.open_priors[0].status, "fixed");
        assert_eq!(v.reportable, Some(vec!["F01-1".to_string()]));
        // the records a panel freezes: the open findings with their text
        let frozen = listed_findings(&store);
        assert_eq!(frozen.len(), 1);
        assert_eq!(
            (frozen[0].id.as_str(), frozen[0].severity.as_str()),
            ("F02-1", "major")
        );
    }

    // (0.2.5 D1, F29-3) one HEAD value decides a --rev run: the same resolution decides the
    // withholding and is recorded; an unresolvable HEAD withholds (the safe side).
    #[test]
    fn one_head_value_decides_what_a_rev_run_is_compared_with() {
        let sha = "1111111111111111111111111111111111111111";
        assert!(!super::rev_withholds_priors(sha, Some(sha)));
        assert!(super::rev_withholds_priors(
            sha,
            Some("2222222222222222222222222222222222222222")
        ));
        assert!(super::rev_withholds_priors(sha, Some("")));
        assert!(super::rev_withholds_priors(sha, None));
    }

    // (0.2.5 D1) A single run is judged against the findings it was shown, exactly as a member: its
    // snapshot taken at the start decides the semantics, the reportable ids and the prior-blocker
    // lines, whatever the store says at the finish (a blocker resolved meanwhile stays the open
    // blocker it was shown; a finding filed meanwhile is not reportable).
    #[test]
    fn a_single_run_is_judged_against_the_findings_it_was_shown() {
        let at_start: c3_core::findings::FindingsFile = serde_json::from_str(
            r#"{"task_id":"t","findings":[
                {"id":"F01-1","status":"proposed","severity":"blocker","claim":"as shown",
                 "locations":[{"path":"a.rs","line":3}]}]}"#,
        )
        .unwrap();
        let at_finish: c3_core::findings::FindingsFile = serde_json::from_str(
            r#"{"task_id":"t","findings":[
                {"id":"F01-1","status":"fixed","severity":"blocker","claim":"resolved since"},
                {"id":"F02-1","status":"proposed","severity":"major","claim":"filed meanwhile"}]}"#,
        )
        .unwrap();
        let snapshot = listed_findings(&at_start);
        let v = member_prior_view(Some(&snapshot), None, Some(&at_finish));
        assert_eq!(v.open_priors.len(), 1);
        assert_eq!(
            (
                v.open_priors[0].id.as_str(),
                v.open_priors[0].status.as_str(),
                v.open_priors[0].severity.as_str()
            ),
            ("F01-1", "proposed", "blocker")
        );
        assert_eq!(v.reportable, Some(vec!["F01-1".to_string()]));
        assert_eq!(v.records[0].claim, "as shown");
        assert_eq!(v.records[0].first_location, "`a.rs:3`");
        // an empty store at the start: nothing is reportable at the finish
        let none = member_prior_view(Some(&[]), None, Some(&at_finish));
        assert!(none.open_priors.is_empty());
        assert_eq!(none.reportable, Some(Vec::new()));
    }

    // (F11-2) a changed BOUND input fails the check naming the input (a warned or clean check
    // becomes failed; a failed one carries both problems); no bound change leaves it as it was.
    #[test]
    fn a_changed_bound_input_withholds_the_reply() {
        use super::tree::{with_bound_input_change, EngineTreeCheck};
        let warned = || EngineTreeCheck {
            outcome: "warned".into(),
            problem: String::new(),
            warnings: vec!["the working tree changed during the run (1 file: x)".into()],
            files: vec!["x".into()],
        };
        let same = with_bound_input_change(warned(), &[]);
        assert_eq!(
            (same.outcome.as_str(), same.problem.as_str()),
            ("warned", "")
        );
        let c = with_bound_input_change(
            warned(),
            &[
                "the brief `b.md`".to_string(),
                "the artifact `a.rs`".to_string(),
            ],
        );
        assert_eq!(c.outcome, "failed");
        assert!(
            c.problem.starts_with(
                "a bound input changed during the run: the brief `b.md`, the artifact `a.rs` - "
            ),
            "{}",
            c.problem
        );
        assert!(c.files.contains(&"the brief `b.md`".to_string()));
        let failed = EngineTreeCheck {
            outcome: "failed".into(),
            problem: "agy called a writing tool".into(),
            warnings: Vec::new(),
            files: Vec::new(),
        };
        let both = with_bound_input_change(failed, &["the brief".to_string()]);
        assert!(
            both.problem
                .starts_with("agy called a writing tool; a bound input changed"),
            "{}",
            both.problem
        );
    }

    // (0.2.5 D1) The rule holds for every engine whose reviewer reads the LIVE tree - not agy only;
    // a run in a throwaway worktree (its inputs are staged copies) and the http reviewer (it reads
    // no file, only the pack) are unaffected. The changed inputs are named brief first.
    // (0.2.5 R8, F53-3) A single run's start-of-run snapshot of the findings store: a transient
    // read failure is retried once; an absent store is an empty snapshot; a store that stays
    // unreadable gives NO snapshot, so the finish judges the reply's prior report against the store
    // as it reads it then (no reportable-id restriction), never against an empty snapshot.
    #[test]
    fn a_single_run_whose_findings_store_cannot_be_read_is_not_judged_against_an_empty_snapshot() {
        use c3_core::findings::FindingsFile;
        let calls = std::cell::Cell::new(0);
        let flaky = single_run_priors(|| {
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                Err(())
            } else {
                Ok(Some(FindingsFile::default()))
            }
        });
        assert_eq!(flaky.map(|v| v.len()), Some(0));
        assert_eq!(calls.get(), 2);
        assert_eq!(
            single_run_priors(|| Ok::<_, ()>(None)).map(|v| v.len()),
            Some(0)
        );
        calls.set(0);
        let broken = single_run_priors(|| {
            calls.set(calls.get() + 1);
            Err::<Option<FindingsFile>, ()>(())
        });
        assert!(broken.is_none());
        assert_eq!(calls.get(), 2, "one retry");
        // no snapshot: the finish's view of a single run is the store as read then
        let view = member_prior_view(broken.as_deref(), None, None);
        assert!(view.reportable.is_none() && view.records.is_empty());
        let shown = member_prior_view(Some(&[]), None, None);
        assert_eq!(
            shown.reportable,
            Some(Vec::new()),
            "an empty snapshot restricts"
        );
    }

    // (0.2.5 R8, F51-4) The post-run re-hash: a bound input that cannot be re-read (here: replaced
    // by a directory, after the retries) is named as unreadable - a warning, never a change; only a
    // successful re-read with another hash is a change; a brief taken from a revision is fixed.
    #[test]
    fn a_bound_input_that_cannot_be_re_read_is_a_warning_not_a_change() {
        let dir = std::env::temp_dir().join(format!("c3-reread-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let brief = dir.join("b.md");
        let art = dir.join("a.txt");
        std::fs::write(&brief, "brief\n").unwrap();
        std::fs::write(&art, "one\n").unwrap();
        let brief_sha = c3_core::sha256_hex(b"brief\n");
        let artifacts = vec![ArtifactHash {
            path: "a.txt".into(),
            full: art.clone(),
            sha256: c3_core::sha256_hex(b"one\n"),
        }];
        let same = bound_drift(Some(&brief), "b.md", &brief_sha, false, &artifacts);
        assert!(!same.brief_changed && same.artifacts_changed_paths.is_empty());
        assert!(same.unreadable.is_empty());
        // a successful re-read with other bytes is a change
        std::fs::write(&art, "two\n").unwrap();
        let changed = bound_drift(Some(&brief), "b.md", &brief_sha, false, &artifacts);
        assert_eq!(changed.artifacts_changed_paths, vec!["a.txt".to_string()]);
        // inputs that cannot be read any more: unreadable, not changed
        std::fs::remove_file(&art).unwrap();
        std::fs::create_dir_all(&art).unwrap();
        std::fs::remove_file(&brief).unwrap();
        std::fs::create_dir_all(&brief).unwrap();
        let gone = bound_drift(Some(&brief), "b.md", &brief_sha, false, &artifacts);
        assert!(!gone.brief_changed, "{gone:?}");
        assert!(gone.artifacts_changed_paths.is_empty(), "{gone:?}");
        assert_eq!(
            gone.unreadable,
            vec![
                "the brief `b.md`".to_string(),
                "the artifact `a.txt`".to_string()
            ]
        );
        assert_eq!(gone.artifacts[0]["sha256_after"], "unreadable");
        let w = unreadable_warning(&gone.unreadable).unwrap();
        assert!(
            w.starts_with(
                "the brief `b.md`, the artifact `a.txt` could not be re-read after the review"
            ),
            "{w}"
        );
        // inputs that are gone after the run are CHANGED inputs, not unreadable ones
        std::fs::remove_dir_all(&art).unwrap();
        std::fs::remove_dir_all(&brief).unwrap();
        let deleted = bound_drift(Some(&brief), "b.md", &brief_sha, false, &artifacts);
        assert!(deleted.brief_changed, "{deleted:?}");
        assert_eq!(deleted.artifacts_changed_paths, vec!["a.txt".to_string()]);
        assert!(deleted.unreadable.is_empty(), "{deleted:?}");
        assert_eq!(deleted.artifacts[0]["sha256_after"], "missing");
        // an artifact that was missing before the run and still is: neither changed nor unreadable
        let was_missing = vec![ArtifactHash {
            path: "a.txt".into(),
            full: art.clone(),
            sha256: "missing".into(),
        }];
        let still = bound_drift(None, "", "", false, &was_missing);
        assert!(still.artifacts_changed_paths.is_empty() && still.unreadable.is_empty());
        // ... and one that appeared during the run is changed
        std::fs::write(&art, "new\n").unwrap();
        let appeared = bound_drift(None, "", "", false, &was_missing);
        assert_eq!(appeared.artifacts_changed_paths, vec!["a.txt".to_string()]);
        std::fs::write(&brief, "brief\n").unwrap();
        // a brief taken from a committed revision is not re-read at all
        let fixed = bound_drift(Some(&brief), "b.md", &brief_sha, true, &[]);
        assert_eq!(fixed.brief_sha_after, brief_sha);
        assert!(fixed.unreadable.is_empty() && !fixed.brief_changed);
        assert!(unreadable_warning(&[]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_changed_bound_input_withholds_the_reply_of_every_live_tree_engine() {
        use super::tree::{bound_inputs_changed, bound_inputs_withhold};
        for engine in [
            "agy", "muse", "grok", "claude", "kimi", "vibe", "mcode", "zcode", "mimo", "qwen",
            "codex",
        ] {
            assert!(bound_inputs_withhold(engine, false), "{engine}");
            assert!(!bound_inputs_withhold(engine, true), "{engine} isolated");
        }
        assert!(!bound_inputs_withhold("http", false));
        let drift = Drift {
            brief_changed: true,
            artifacts_changed_paths: vec!["a.rs".into()],
            ..Default::default()
        };
        assert_eq!(
            bound_inputs_changed("b.md", &drift),
            vec![
                "the brief `b.md`".to_string(),
                "the artifact `a.rs`".to_string()
            ]
        );
        assert_eq!(bound_inputs_changed("", &drift)[0], "the brief".to_string());
        assert!(bound_inputs_changed("b.md", &Drift::default()).is_empty());
    }
    use super::*;

    #[test]
    fn cmd_argv_hazard_only_for_cmd_launcher_with_percent() {
        // A .exe launcher never triggers the hazard.
        assert_eq!(
            cmd_argv_hazard(
                "C:/x/muse.exe",
                &["--prompt-file".into(), "C:/T%MP/p.txt".into()]
            ),
            ""
        );
        // A .cmd launcher with a '%' argument is refused; the note names the count and launcher.
        let h = cmd_argv_hazard(
            "C:/x/fake-muse.cmd",
            &["exec".into(), "C:/T%MP/prompt.txt".into()],
        );
        assert!(
            h.contains("fake-muse.cmd is a cmd.exe script and 1 argument(s) contain '%'"),
            "{h}"
        );
        // A .cmd launcher with no '%' is safe.
        assert_eq!(
            cmd_argv_hazard("C:/x/f.cmd", &["exec".into(), "clean".into()]),
            ""
        );
    }

    #[test]
    fn engine_tree_note_per_engine() {
        assert_eq!(
            engine_tree_note("agy"),
            "agy's sandbox does not block writes"
        );
        assert_eq!(
            engine_tree_note("muse"),
            "muse ran with --disable-write --disable-shell (the check cannot tell who changed it)"
        );
    }

    // (D9 / TECH_DEBT bridge-reliability) the fail/warn decision of the engine tree check. The
    // `why`/`warn` reasons are already built; only the engine and agy's tool log decide ((0.2.5
    // R8) agy's `why` holds its throwaway worktree's own changes, as kimi's).
    #[test]
    fn engine_tree_outcome_decides_warn_vs_fail() {
        let why = vec!["the working tree changed during the run (1 file: a.rs)".to_string()];
        let warn = vec!["the working tree changed during the run (1 file: a.rs) - x".to_string()];
        let files = vec!["a.rs".to_string()];
        let changes = || TreeChanges {
            why: why.clone(),
            warn: warn.clone(),
            files: files.clone(),
        };
        let none = || TreeChanges {
            why: Vec::new(),
            warn: Vec::new(),
            files: Vec::new(),
        };
        // The agy tool log: `tools` are the names, `writing` the steps the log marks as writing.
        let log = |tools: &[&str], writing: &[&str]| AgyToolLog {
            names: tools.iter().map(|s| s.to_string()).collect(),
            writing: writing.iter().map(|s| s.to_string()).collect(),
        };
        // write-disabled engines (muse/grok/http/claude-with-read-only-init) warn; agy is not.
        let run = |engine: &str, tools: &[&str], writing: &[&str]| {
            let wd = matches!(engine, "muse" | "grok" | "http" | "claude");
            engine_tree_outcome(engine, &log(tools, writing), wd, None, changes())
        };

        // Nothing changed → clean, whatever the engine.
        let clean = engine_tree_outcome("agy", &log(&[], &[]), false, None, none());
        assert_eq!(clean.outcome, "clean");

        // (decision 1) a claude change WARNS (the reply stays usable); the warning is kept.
        let c = run("claude", &[], &[]);
        assert_eq!(c.outcome, "warned");
        assert!(c.problem.is_empty());
        assert!(!c.warnings.is_empty());

        // The other write-disabled engines still WARN.
        assert_eq!(run("muse", &[], &[]).outcome, "warned");
        assert_eq!(run("grok", &[], &[]).outcome, "warned");
        assert_eq!(run("http", &[], &[]).outcome, "warned");

        // (0.2.5 R8) agy's `why` holds its throwaway worktree's own changes: a change there FAILS
        // with or without a writing tool in its log (a reader-only log included) ...
        let r = run("agy", &["read_file", "view_file", "finish"], &[]);
        assert_eq!(r.outcome, "failed", "{}", r.problem);
        assert!(r.warnings.is_empty());
        let f = run("agy", &["view_file", "run_command"], &["run_command"]);
        assert_eq!(f.outcome, "failed");
        assert!(
            f.problem
                .contains("(its tool log names a writing tool: run_command)"),
            "{}",
            f.problem
        );
        // ... and a writing tool in its log beside an unchanged worktree is a WARNING naming it.
        let b = engine_tree_outcome(
            "agy",
            &log(&["view_file", "write_file"], &["write_file"]),
            false,
            None,
            none(),
        );
        assert_eq!(b.outcome, "warned", "{}", b.problem);
        assert!(b.problem.is_empty());
        assert_eq!(
            b.warnings,
            vec!["agy's tool log names a writing tool (write_file), but its throwaway worktree is unchanged - reply kept".to_string()]
        );
        // A read-only-only agy stream with nothing changed is still clean (no false positive).
        let ok = engine_tree_outcome("agy", &log(&["view_file"], &[]), false, None, none());
        assert_eq!(ok.outcome, "clean");
        // A writing name in another engine's (empty) log is ignored: only agy reads it.
        let other = engine_tree_outcome("muse", &log(&[], &["x"]), true, None, none());
        assert_eq!(other.outcome, "clean");

        // (Muse, review-2026-10-30) claude whose init listed a write-capable tool is NOT
        // write-disabled: a tree change FAILS (with the caller's note), not warns - a complete
        // reply does not change that (only agy's tool log can clear a change).
        let cf = engine_tree_outcome(
            "claude",
            &log(&[], &[]),
            false,
            Some("claude's init event listed tool(s) outside Read,Grep,Glob: Bash - ..."),
            changes(),
        );
        assert_eq!(cf.outcome, "failed");
        assert!(cf.problem.contains("Bash"));
        // claude with a read-only init (write_disabled) still WARNS on a change.
        let cw = engine_tree_outcome("claude", &log(&[], &[]), true, None, changes());
        assert_eq!(cw.outcome, "warned");
    }

    // (B1, item 4) a reviewer in a throwaway worktree: a live-tree change alone is only a warning
    // (kimi included - it used to fail on any main-tree change); the reviewer's own write in the
    // worktree still fails a kimi run, and the live-tree warning rides along.
    #[test]
    fn a_live_tree_change_never_fails_a_reviewer_in_a_throwaway_worktree() {
        let main_warn = || {
            vec![format!(
                "the main working tree changed during the run (1 file: a.rs) - {}",
                tree::NOT_THE_WORKTREE
            )]
        };
        let none = || TreeChanges {
            why: Vec::new(),
            warn: Vec::new(),
            files: Vec::new(),
        };
        let empty = AgyToolLog::default();
        // the worktree is clean, the live tree changed: warned, not failed (kimi is not
        // write-disabled, so the same change in the live tree used to FAIL it)
        let clean = engine_tree_outcome("kimi", &empty, false, None, none());
        let k = tree::with_live_tree_warnings(clean, main_warn());
        assert_eq!(k.outcome, "warned");
        assert!(k.problem.is_empty());
        assert!(
            k.warnings[0].contains("the reviewer ran in a throwaway worktree"),
            "{:?}",
            k.warnings
        );
        // the reviewer wrote in its worktree: kimi FAILS, the live-tree warning is kept beside it
        let wrote = TreeChanges {
            why: vec!["the reviewer's throwaway worktree changed during the run: 1 file: x".into()],
            warn: vec![
                "the reviewer's throwaway worktree changed during the run (1 file: x) - y".into(),
            ],
            files: vec!["x".into()],
        };
        let f = tree::with_live_tree_warnings(
            engine_tree_outcome("kimi", &empty, false, None, wrote),
            main_warn(),
        );
        assert_eq!(f.outcome, "failed");
        assert!(
            f.problem
                .contains("the reviewer's throwaway worktree changed"),
            "{}",
            f.problem
        );
        assert_eq!(f.warnings.len(), 1);
        // nothing changed anywhere: still clean
        let c = tree::with_live_tree_warnings(
            engine_tree_outcome("kimi", &empty, false, None, none()),
            Vec::new(),
        );
        assert_eq!(c.outcome, "clean");
    }

    // (A1) a panel member's priors are the pre-panel snapshot it was shown: a sibling's blocker
    // committed while it ran is not "prior, not-checked" in its handoff; a single run keeps the
    // whole store.
    #[test]
    fn a_panel_members_priors_are_its_pre_panel_snapshot() {
        let store: c3_core::findings::FindingsFile = serde_json::from_value(serde_json::json!({
            "task_id": "t",
            "findings": [
                {"id": "F02-1", "status": "proposed", "severity": "blocker"},
                {"id": "F04-1", "status": "proposed", "severity": "blocker"}
            ]
        }))
        .unwrap();
        let reply = StructuredReply {
            verdict: c3_core::engine::Verdict::Advise,
            verdict_reason: "r".into(),
            reply_markdown: "m".into(),
            findings: vec![],
            prior_findings: vec![],
            unproven: vec![],
            first_run_checklist: vec![],
        };
        // the member was shown only F02-1 (F04-1 is a sibling's, filed during the panel).
        let listed = vec!["F02-1".to_string()];
        let member = run_open_priors(Some(&store), Some(&listed));
        let ids: Vec<String> = super::super::semantics::prior_blocker_dispositions(&reply, &member)
            .into_iter()
            .map(|d| d.id)
            .collect();
        assert_eq!(ids, vec!["F02-1".to_string()]);
        // a single run (no member) is judged against the whole store.
        let single = run_open_priors(Some(&store), None);
        assert_eq!(single.len(), 2);
        assert!(run_open_priors(None, Some(&listed)).is_empty());
    }

    #[test]
    fn engine_prompt_via_per_engine() {
        assert_eq!(
            render::engine_prompt_via("agy"),
            "prompt on stdin as one NDJSON line"
        );
        assert_eq!(
            render::engine_prompt_via("muse"),
            "prompt from a file: --prompt-file"
        );
        assert_eq!(render::engine_prompt_via("codex"), "prompt on stdin");
    }

    #[test]
    fn cut_files_shape() {
        assert_eq!(cut_files(&["a.txt".into()]), "1 file: a.txt");
        assert_eq!(cut_files(&["a".into(), "b".into()]), "2 files: a, b");
        let many: Vec<String> = (1..=7).map(|n| format!("f{n}")).collect();
        assert_eq!(cut_files(&many), "7 files: f1, f2, f3, f4, f5, ...");
    }

    #[test]
    fn engine_kind_mapping() {
        assert_eq!(engine_kind_of("agy"), EngineKind::Agy);
        assert_eq!(engine_kind_of("muse"), EngineKind::Muse);
        assert_eq!(engine_kind_of("codex"), EngineKind::Codex);
    }
}

#[cfg(test)]
mod model_declared_tests {
    use super::model_declared;

    #[test]
    fn a_newer_member_of_a_listed_family_is_declared() {
        let zai = ["glm-5.3", "glm-5.3-flash", "glm-5-turbo", "glm-4.5-air"];
        assert!(model_declared(&zai, "glm-5.3"));
        assert!(model_declared(&zai, "glm-6"));
        assert!(model_declared(&zai, "glm-5.4-flash"));
        assert!(model_declared(&zai, "glm-6-turbo"));
        // another suffix, an older version, another family, a hostile shape: still refused
        assert!(!model_declared(&zai, "glm-9-secret"));
        assert!(!model_declared(&zai, "glm-4.4-air"));
        assert!(!model_declared(&zai, "qwen4-max"));
        assert!(!model_declared(&zai, "glm-6\"x"));
        let alibaba = ["qwen3.8-max", "qwen3.8-flash"];
        assert!(model_declared(&alibaba, "qwen4-max"));
        assert!(!model_declared(&alibaba, "qwen4-max-2026"));
        let muse = [
            "muse-spark-1.3",
            "muse-spark-1.3-contributor",
            "muse-wonder-1.0",
            "muse-ember-1.1",
        ];
        assert!(model_declared(&muse, "muse-spark-2.0"));
        assert!(model_declared(&muse, "muse-wonder-1.1"));
        assert!(!model_declared(&muse, "muse-other-9"));
    }
}

#[cfg(test)]
mod context_budget_tests {
    use super::*;

    // (wave 26b, D16) the 80% rule's estimate: (ask chars + brief bytes) / 4, ceiling. A ~120 KB
    // brief of `'word ' * 24000` (120000 bytes) plus a one-char ask estimates 30001 tokens, which
    // is > 80% of a 32000-token window (25600) — the reviewer is skipped / the mode falls back.
    #[test]
    fn prompt_token_estimate_and_80pct_threshold() {
        let dir = std::env::temp_dir().join(format!("c3-est-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let brief = dir.join("big.md");
        std::fs::write(&brief, "word ".repeat(24000)).unwrap();
        let est = estimate_prompt_tokens("x", Some(brief.as_path()));
        assert_eq!(est, 30001);
        assert!((est as f64) > 0.8 * 32000.0);
        // The ask alone is tiny; ceiling of 1/4 = 1.
        assert_eq!(estimate_prompt_tokens("x", None), 1);
        // A small brief that fits stays under 80%.
        let small = dir.join("small.md");
        std::fs::write(&small, "word ".repeat(100)).unwrap();
        assert!((estimate_prompt_tokens("x", Some(small.as_path())) as f64) <= 0.8 * 32000.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // F09-1 / RC1: an operator item whose value is Unicode (`notify` is 6 bytes, the item 35, byte
    // 20 a continuation byte) must not be sliced at the length of the context keys - the helper
    // returns normally and adds BOTH generated defaults.
    #[test]
    fn context_window_config_survives_a_unicode_operator_item() {
        let extra = vec![r#"notify=["日本日本日本日本"]"#.to_string()];
        assert!(!extra[0].is_char_boundary("model_context_window".len()));
        let (items, record) = context_window_config(256000, true, &extra);
        assert_eq!(
            items,
            vec![
                "model_context_window=256000".to_string(),
                "model_auto_compact_token_limit=204800".to_string(),
            ]
        );
        let record = record.expect("a context window record");
        assert_eq!(record["tokens"], 256000);
        assert_eq!(record["auto_compact_limit"], 204800);
        assert_eq!(record["items"].as_array().map(|a| a.len()), Some(2));
        // A Unicode KEY-shaped prefix of the same length is no match either, and never panics.
        let odd = vec![
            "日本日本日本日=1".to_string(),
            "Model_Context_Window =9".to_string(),
        ];
        let (items, _) = context_window_config(1000, true, &odd);
        assert_eq!(
            items,
            vec!["model_auto_compact_token_limit=800".to_string()]
        );
    }
}

#[cfg(test)]
mod parent_walk_tests {
    use super::*;
    use c3_core::ledger::{LedgerEntry, Reviewer};

    fn id(provider: &str, model: &str, fp: &str) -> ReviewerIdentity {
        ReviewerIdentity {
            provider: provider.into(),
            provider_source: "-Provider".into(),
            model: model.into(),
            model_source: "-Model".into(),
            lineage: c3_core::lineage::format_reviewer_lineage(provider, model, "codex"),
            resolved: true,
            note: String::new(),
            error: String::new(),
            fingerprint: fp.into(),
            compat_string: String::new(),
            host: String::new(),
            base_url: String::new(),
            wire_api: String::new(),
            engine: "codex".into(),
            provider_config: serde_json::Value::Null,
            auth: String::new(),
            endpoint: None,
        }
    }

    fn entry(n: i64, thread: &str, provider: &str, model: &str, fp: &str) -> LedgerEntry {
        LedgerEntry {
            n,
            thread: thread.into(),
            reviewer: Reviewer {
                provider: provider.into(),
                model: model.into(),
                engine: "codex".into(),
                provider_fingerprint: fp.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    // a model id that is a level already, and a model that takes none
    #[test]
    fn a_model_without_an_effort_level_is_sent_nothing() {
        let plan = |host: &str, model: &str, native: &str| {
            let mut i = id("p", model, "fp");
            i.host = host.into();
            effort_plan(&i, "max", native)
        };
        let p = plan("engine:agy", "gemini-4-neon-xhigh", "max");
        assert_eq!(p.sent, None);
        assert!(p.error.is_empty());
        assert!(
            p.basis.contains("-NativeEffort max is not sent"),
            "{}",
            p.basis
        );
        // an agy model whose id is no level takes the explicit value as before
        let p = plan("engine:agy", "claude-opus-5-5", "max");
        assert_eq!(p.sent.as_deref(), Some("max"));
        let p = plan("api.kimi.ai", "kimi-for-coding-highspeed", "");
        assert_eq!((p.sent, p.error.as_str()), (None, ""));
        let p = plan("api.kimi.ai", "k3.1-pro-highspeed", "");
        assert_eq!(p.sent.as_deref(), Some("max"));
        // verbatim is verbatim where nothing refuses it
        let p = plan("api.kimi.ai", "kimi-for-coding-highspeed", "low");
        assert_eq!(p.sent.as_deref(), Some("low"));
        // the kimi engine: a model kimi's config names no levels for
        let p = kimi_effort_plan("kimi-code/kimi-for-coding-highspeed", &[], "max", "");
        assert_eq!((p.sent, p.error.as_str()), (None, ""));
        assert!(p.basis.contains("no effort level"), "{}", p.basis);
        let p = kimi_effort_plan("kimi-code/kimi-for-coding-highspeed", &[], "max", "max");
        assert_eq!(p.sent, None);
        assert!(p.basis.contains("max is not sent"), "{}", p.basis);
    }

    #[test]
    fn a_kimi_reviewer_goes_at_the_levels_its_config_lists() {
        let levels = ["low", "high", "max"].map(String::from);
        let plan = |requested: &str, native: &str| {
            kimi_effort_plan("kimi-code/k3.1-pro", &levels, requested, native)
        };
        let p = plan("max", "");
        assert_eq!(
            (p.sent.as_deref(), p.mapping.as_str(), p.requested.as_str()),
            (Some("max"), "kimi-v1", "max")
        );
        assert!(p.basis.contains("takes low, high, max"), "{}", p.basis);
        assert_eq!(plan("medium", "").sent.as_deref(), Some("high"));
        let p = plan("max", "low");
        assert_eq!(
            (p.sent.as_deref(), p.mapping.as_str()),
            (Some("low"), "native")
        );
        // a level the model does not list would be an API error
        let p = plan("max", "bogus");
        assert_eq!((p.sent, p.error.as_str()), (None, ""));
        assert!(
            p.basis.contains("only low, high, max") && p.basis.contains("bogus is not sent"),
            "{}",
            p.basis
        );
    }

    #[test]
    fn unknown_thread_refused() {
        let e =
            select_parent_thread(&[], &id("openai", "gpt-5.1", "fp1"), "fork", "abc").unwrap_err();
        assert_eq!(
            e,
            "thread abc has unknown provenance: it is not in this task's ledger; use -Mode new"
        );
    }

    /// (C3 0.2.4) The bridge passes BOTH off switches for a codex run with no user opt-in, NONE when
    /// the user turns sub-agents on, and the switch the user did not name when the user turns them
    /// off by one key only.
    #[test]
    fn agent_config_passes_both_off_switches_unless_opted_in() {
        use c3_core::engine::EngineKind;
        assert_eq!(
            agent_config_for(EngineKind::Codex, &[]),
            vec![
                "features.multi_agent=false".to_string(),
                "agents.enabled=false".to_string()
            ]
        );
        // every other engine gets nothing
        assert!(agent_config_for(EngineKind::Grok, &[]).is_empty());
        // the user opting in via either key: the bridge stays out entirely
        assert!(
            agent_config_for(EngineKind::Codex, &["features.multi_agent=true".into()]).is_empty()
        );
        assert!(agent_config_for(EngineKind::Codex, &["agents.enabled=true".into()]).is_empty());
        // the user turning them OFF by the legacy key alone (a no-op on codex-cli 0.169.0) still
        // gets the switch that bites there; the key the user named is not repeated
        assert_eq!(
            agent_config_for(EngineKind::Codex, &["features.multi_agent=false".into()]),
            vec!["agents.enabled=false".to_string()]
        );
        assert_eq!(
            agent_config_for(EngineKind::Codex, &["agents.enabled = false".into()]),
            vec!["features.multi_agent=false".to_string()]
        );
        // both named, effective setting off (agents.enabled governs): nothing to add
        assert!(agent_config_for(
            EngineKind::Codex,
            &[
                "features.multi_agent=true".into(),
                "agents.enabled=false".into()
            ]
        )
        .is_empty());
        // a longer key with the same prefix is not the key
        assert_eq!(
            agent_config_for(EngineKind::Codex, &["agents.enabled_roles=1".into()]).len(),
            2
        );
        assert!(!subagents_allowed(&[]));
        assert!(subagents_allowed(&["agents.enabled=true".into()]));
    }

    /// (C3 0.2.5) A codex review turn runs without the operator's plugins and skill list: the
    /// bridge's items are the off switches then `features.plugins=false` and
    /// `skills.include_instructions=false`, also when the user opts into sub-agents; a key the user
    /// names is left to the user; every other engine gets nothing; a `c3 work` codex worker turn
    /// never carries them.
    #[test]
    fn a_codex_review_turn_runs_without_the_operators_plugins_and_skills() {
        use c3_core::engine::EngineKind;
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            bridge_config_for(EngineKind::Codex, &[]),
            s(&[
                "features.multi_agent=false",
                "agents.enabled=false",
                "features.plugins=false",
                "skills.include_instructions=false"
            ])
        );
        assert_eq!(
            bridge_config_for(EngineKind::Codex, &["agents.enabled=true".into()]),
            s(&[
                "features.plugins=false",
                "skills.include_instructions=false"
            ]),
            "the isolation does not depend on the sub-agent opt-in"
        );
        assert_eq!(
            review_isolation_for(EngineKind::Codex, &["features.plugins = true".into()]),
            s(&["skills.include_instructions=false"]),
            "the user's own plugins item stands"
        );
        assert_eq!(
            review_isolation_for(EngineKind::Codex, &["features.plugins_extra=1".into()]).len(),
            2,
            "a longer key with the same prefix is not the key"
        );
        assert!(bridge_config_for(EngineKind::Grok, &[]).is_empty());
        let worker = crate::work::engines::codex_work_args("gpt-6.1-sol", None, "/r", None);
        for item in c3_core::engine::REVIEW_ISOLATION {
            assert!(!worker.iter().any(|a| a == item), "{worker:?}");
        }
    }

    #[test]
    fn cross_lineage_thread_refused() {
        let entries = vec![entry(1, "t-1", "ZAI", "glm-5.3", "fpz")];
        let e = select_parent_thread(&entries, &id("openai", "gpt-5.1", "fp1"), "fork", "t-1")
            .unwrap_err();
        assert!(
            e.contains(
                "belongs to lineage ZAI :: glm-5.3 (consult n=1); this run is openai :: gpt-5.1"
            ),
            "{e}"
        );
        assert!(
            e.ends_with("use -Mode new, or run as ZAI :: glm-5.3"),
            "{e}"
        );
    }

    #[test]
    fn legacy_entry_refused_for_thread() {
        // A pre-0.3 entry (no reviewer fields at all) recorded this thread.
        let mut leg = entry(1, "t-1", "", "", "");
        leg.reviewer = Reviewer::default();
        let e = select_parent_thread(&[leg], &id("openai", "gpt-5.1", "fp1"), "fork", "t-1")
            .unwrap_err();
        assert_eq!(
            e,
            "thread t-1 has unknown provenance (recorded before 0.3.0); use -Mode new"
        );
    }

    #[test]
    fn fork_needs_parent_when_none_of_lineage() {
        let entries = vec![entry(1, "t-1", "ZAI", "glm-5.3", "fpz")];
        let e = select_parent_thread(&entries, &id("openai", "gpt-5.1", "fp1"), "fork", "")
            .unwrap_err();
        assert!(e.starts_with("-Mode fork needs a parent thread: no thread of lineage openai :: gpt-5.1 in this task's ledger"), "{e}");
        assert!(e.contains("other lineage(s): ZAI :: glm-5.3"), "{e}");
        assert!(
            e.ends_with("Pass -Thread <uuid> of lineage openai :: gpt-5.1, or use -Mode new"),
            "{e}"
        );
    }

    #[test]
    fn auto_forks_newest_same_lineage() {
        let entries = vec![
            entry(1, "t-1", "openai", "gpt-5.1", "fp1"),
            entry(2, "t-2", "openai", "gpt-5.1", "fp1"),
        ];
        let r = select_parent_thread(&entries, &id("openai", "gpt-5.1", "fp1"), "", "").unwrap();
        assert_eq!(r.parent_thread, "t-2");
        assert_eq!(r.mode, "fork");
        assert_eq!(
            r.note,
            "newest thread of lineage openai :: gpt-5.1 (consult n=2)"
        );
    }

    #[test]
    fn thread_drift_refused() {
        let entries = vec![entry(1, "t-1", "openai", "gpt-5.1", "OLDfp")];
        let e = select_parent_thread(&entries, &id("openai", "gpt-5.1", "NEWfp"), "resume", "t-1")
            .unwrap_err();
        assert!(
            e.contains("endpoint or protocol of provider openai changed since thread t-1"),
            "{e}"
        );
        assert!(e.contains("start a new thread with -Mode new"), "{e}");
    }
}

#[cfg(test)]
mod identity_display_tests {
    //! (wave 6) The reviewer line's identity display for every engine, against the plugin's
    //! `Resolve-EngineIdentity` Display (`engine <name> (<launcher>)`) and `$identity.Display`.
    use super::*;

    fn id(engine: &str, launcher: Option<&str>) -> ReviewerIdentity {
        let provider_config = match launcher {
            Some(l) => serde_json::json!({"engine": engine, "launcher": l}),
            None => serde_json::Value::Null,
        };
        ReviewerIdentity {
            provider: "p".into(),
            provider_source: "-Provider".into(),
            model: "m".into(),
            model_source: "-Model".into(),
            lineage: "p :: m".into(),
            resolved: true,
            note: String::new(),
            error: String::new(),
            fingerprint: "ab".repeat(32),
            compat_string: String::new(),
            host: String::new(),
            base_url: String::new(),
            wire_api: String::new(),
            engine: engine.into(),
            provider_config,
            auth: String::new(),
            endpoint: None,
        }
    }

    #[test]
    fn agy_and_muse_show_their_engine_and_launcher_as_the_plugin_does() {
        assert_eq!(
            identity_display(&id("agy", Some(r"C:\tools\agy.cmd"))),
            r"engine agy (C:\tools\agy.cmd)"
        );
        assert_eq!(
            identity_display(&id("muse", Some("/usr/bin/muse"))),
            "engine muse (/usr/bin/muse)"
        );
        // no launcher resolved: `<command> CLI not found`
        assert_eq!(
            identity_display(&id("agy", Some(""))),
            "engine agy (agy CLI not found)"
        );
        assert_eq!(
            identity_display(&id("muse", None)),
            "engine muse (muse CLI not found)"
        );
        // the reviewer line carries it (never the codex endpoint text)
        let line = reviewer_line(&id("agy", Some("agy.cmd")), "agy", "h");
        assert!(
            line.contains("; engine agy (agy.cmd); provider fingerprint "),
            "{line}"
        );
        assert!(!line.contains("wire_api"), "{line}");
    }

    #[test]
    fn claude_and_codex_keep_their_lines() {
        assert_eq!(
            identity_display(&id("claude", Some("claude.exe"))),
            "engine claude (claude.exe)"
        );
        assert_eq!(
            identity_display(&id("claude", None)),
            "engine claude (claude CLI not found)"
        );
        assert_eq!(
            identity_display(&id("codex", None)),
            "endpoint (default), wire_api: (default)"
        );
        // the http engine (C3's own) names its provider table's endpoint
        let mut h = id("http", None);
        h.base_url = "https://api.example.test/v1".into();
        h.wire_api = "responses".into();
        assert_eq!(
            identity_display(&h),
            "endpoint https://api.example.test/v1, wire_api: responses"
        );
    }
}

#[cfg(test)]
mod reservation_tests {
    use super::*;
    use c3_core::store::{FilesStore, PendingRecord, PendingRef, PendingState};

    fn scratch() -> (PathBuf, FilesStore, c3_core::task_slug::TaskSlug) {
        let dir = std::env::temp_dir().join(format!(
            "c3-reserve-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let task = c3_core::task_slug::TaskSlug::new("t").unwrap();
        std::fs::create_dir_all(dir.join("t")).unwrap();
        (dir.clone(), FilesStore::new(dir), task)
    }

    fn record_for(nn: u32, n: i64) -> PendingRecord {
        PendingRecord {
            state: PendingState::Reserved,
            n,
            nn: format!("{nn:02}"),
            ..Default::default()
        }
    }

    // UNIT (F66-2): the lock is released only after a verified reservation. A one-shot write
    // failure refuses the first run (nothing reserved); the second run takes fresh numbers under
    // the lock, reserves durably, and a third run gets the next numbers - no duplicate n, no
    // overwritten pending file.
    #[test]
    fn a_failed_reservation_refuses_and_the_next_run_gets_distinct_numbers() {
        let (root, store, task) = scratch();
        let flag = root.join("fail-once.flag");
        std::fs::write(&flag, "x").unwrap();
        // run 1: numbers under the lock, then the reservation write fails once
        let lock1 = store
            .take_task_lock(&task, &c3_core::store::LockRecord::now(&task, None))
            .unwrap();
        let a = store.next_numbers(&task).unwrap();
        let p1 = PendingRef::member(task.clone(), a.nn);
        let r1 = persist_reservation(&store, &p1, &record_for(a.nn, a.n), Some(flag.clone()));
        assert!(r1.is_err());
        assert!(
            !store_pending_path(&store, &p1).exists(),
            "nothing reserved"
        );
        drop(lock1);
        // run 2: the lock is free again, the numbers are the same (nothing was taken), and its
        // reservation is durable
        let lock2 = store
            .take_task_lock(&task, &c3_core::store::LockRecord::now(&task, None))
            .unwrap();
        let b = store.next_numbers(&task).unwrap();
        assert_eq!((b.n, b.nn), (a.n, a.nn));
        let p2 = PendingRef::member(task.clone(), b.nn);
        persist_reservation(&store, &p2, &record_for(b.nn, b.n), Some(flag.clone())).unwrap();
        drop(lock2);
        // run 3 sees run 2's reservation: strictly newer numbers
        let c = store.next_numbers(&task).unwrap();
        assert!(
            c.n > b.n && c.nn > b.nn,
            "{:?} {:?}",
            (b.n, b.nn),
            (c.n, c.nn)
        );
        // a second write to the same reservation file is refused, never an overwrite
        let again = persist_reservation(&store, &p2, &record_for(b.nn, b.n + 5), None);
        assert!(again.unwrap_err().contains("already exists"));
        let kept = std::fs::read_to_string(store_pending_path(&store, &p2)).unwrap();
        let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(kept["n"], b.n);
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod stall_tests {
    use super::stall_for_effort;

    #[test]
    fn the_default_stall_cut_follows_the_effort_sent() {
        for (sent, want) in [
            (Some("max"), 1800),
            (Some("xhigh"), 1800),
            (Some("high"), 900),
            (Some("low"), 900),
            (None, 900),
        ] {
            assert_eq!(stall_for_effort(900, sent), want, "{sent:?}");
        }
    }
}
