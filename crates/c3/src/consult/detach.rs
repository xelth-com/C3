//! The detached-run lifecycle behind `--detach`, `--status`, `--wait`, `--prune`, `--id`
//! (wave 25, R12): a port of the `-Detach`/`-DetachId`/`-Status`/`-Wait` paths of
//! `codex-consult.ps1` (`760-1305`). The pure readers/judgement/budget live in
//! [`super::detached`]; this module wires them into `c3 consult`:
//!
//! * the read-only query surface (`--status`/`--wait`/`--prune`), its refusals and exit codes
//!   (0/1/2/3/4), reading only the status files;
//! * the foreground of `--detach` ([`start_detached_run`]): pick a free detach id, write the
//!   `starting` record once, spawn `current_exe() consult ... --detach-id <id>` with the console
//!   redirected to the `.log`, print the three lines, exit 0;
//! * the background of `--detach-id` ([`background`]): the self-report `running` {pid, start_time,
//!   host}, the consultation itself in this process (with the [sink](SINK) set so the run keeps its
//!   members' states and its summary in the status file), the final `done` {exit, summary} on every
//!   exit path (exit 6 when that terminal write fails).
//!
//! The `args` field of the `starting` record is the port's JSON wire (not the plugin's base64
//! CLIXML): a JSON object of the background's options, from which [`options_from_wire`] rebuilds
//! the run.

use c3_core::run_fs;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::args::Options;
use super::detached::{
    build_death_record, detached_paths, judgement, member_guard, read_detached_status, DeathInputs,
    DeathRecord, DetachedMember, DetachedPaths, DetachedRecord, Judgement, PRUNE_DAYS,
};
use super::release::{By, Release};
use crate::providers;

const TOOL: &str = "codex-consult";

/// Print a refusal (`Stop-WithError`) and return exit 1; remember it as this run's final line.
fn refuse(msg: &str) -> i32 {
    let line = format!("{TOOL}: {msg}");
    eprintln!("{line}");
    note_line(&line);
    1
}

// ------------------------------------------------------------------ small shared helpers

/// This host's name, matching the record's `host` and the elsewhere check (`[Environment]::MachineName`).
pub fn machine_name() -> String {
    c3_core::host::machine_name()
}

fn iso_now() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

/// Write a status record (atomic replace), stamping `updated` — `Write-DetachedStatus`.
fn write_status(path: &Path, rec: &mut DetachedRecord) -> Result<(), String> {
    rec.updated = Some(iso_now());
    let bytes = super::detached::record_to_bytes(rec).map_err(|e| e.to_string())?;
    c3_core::store::write_text_atomic(path, &bytes).map_err(|e| e.to_string())
}

/// Best-effort remove of a file; returns the error text on failure (else empty).
fn remove_file(path: &Path) -> String {
    if !run_fs::exists(path) {
        return String::new();
    }
    match run_fs::remove_file(path) {
        Ok(_) => String::new(),
        Err(e) => e.to_string(),
    }
}

// ------------------------------------------------------------------ the run's status-file sink

/// The status file this process (the background) keeps, and the record it maintains as the run
/// progresses. Set once by [`background`]; the orchestrator and the panel scheduler report into it.
struct Sink {
    path: PathBuf,
    record: DetachedRecord,
    /// The last refusal / error line the run printed (the summary of a run that never reached its
    /// own summary block — a refusal after the lock, D3).
    last_line: String,
    /// (A1, F11-11) The engine stream the run named for its current turn ([`note_engine_stream`]),
    /// also persisted in the status record (`stream`): the death record falls back to it when no
    /// `.consult.pending*` record of the run is left to read.
    noted: Option<NotedStream>,
}

/// (A1, F11-11) The engine evidence a single run names: the raw event stream of its current turn
/// (at its end, of the turn that ended it) and a hint where its reply or salvage lies, with the
/// run's consult id and handoff number.
type NotedStream = super::detached::StreamNote;

fn sink() -> &'static Mutex<Option<Sink>> {
    static SINK: OnceLock<Mutex<Option<Sink>>> = OnceLock::new();
    SINK.get_or_init(|| Mutex::new(None))
}

/// Whether this process is the background of a detached run (the sink is active).
pub fn is_active() -> bool {
    sink().lock().map(|s| s.is_some()).unwrap_or(false)
}

/// The first eight characters of this background's detach id; `None` in every other process.
pub fn own_id8() -> Option<String> {
    let g = sink().lock().ok()?;
    g.as_ref().map(|s| s.record.id.chars().take(8).collect())
}

/// Remember the last refusal / error line (`refuse()` calls this so a run refused after the lock
/// records the refusal as its final summary — D3).
pub fn note_line(line: &str) {
    if let Ok(mut g) = sink().lock() {
        if let Some(s) = g.as_mut() {
            s.last_line = line.to_string();
        }
    }
}

/// (A1, F11-11) Remember the engine stream of a single run's CURRENT turn - called on every turn
/// transition and once more at the run's end with the turn that ended it - and PERSIST it in the
/// status record, so a failed run's death record points at it even after the commit removed the
/// run's `.consult.pending*` record (a read-insist re-ask writes none at all), and a reader of a
/// run whose bridge was killed finds it on disk. No-op when the sink is inactive.
pub fn note_engine_stream(note: NotedStream) {
    if let Ok(mut g) = sink().lock() {
        if let Some(s) = g.as_mut() {
            s.record.stream = Some(note.clone());
            s.noted = Some(note);
            let _ = write_status(&s.path, &mut s.record);
        }
    }
}

/// (0.2.5 R8, F10-7 / F52-4) Where a panel MEMBER notes the stream of its current turn - keyed by
/// its handoff number, in the task directory (`.consult.stream-<NN>.json`, a bridge control file
/// the tree checks ignore): a member is a process of its own, so it cannot write the panel's status
/// record. A member that ends normally removes it ([`drop_member_stream`]); one that dies leaves it,
/// and the panel's death record reads it ([`build_run_death`]).
pub fn member_stream_path(task_dir: &Path, handoff: &str) -> PathBuf {
    task_dir.join(format!(".consult.stream-{}.json", handoff.trim()))
}

/// (0.2.5 R8, F10-7) A panel member notes the stream of the turn it is starting (every turn
/// transition), replacing its earlier note by one rename. Best effort.
pub fn note_member_stream(task_dir: &Path, note: &NotedStream) {
    let path = member_stream_path(task_dir, &note.handoff);
    let Ok(text) = serde_json::to_string(note) else {
        return;
    };
    let tmp = task_dir.join(format!(
        ".consult.stream-{}.{}.tmp",
        note.handoff.trim(),
        uuid::Uuid::new_v4().simple()
    ));
    if run_fs::write(&tmp, text).is_ok() && run_fs::rename(&tmp, &path).is_err() {
        let _ = run_fs::remove_file(&tmp);
    }
}

/// (0.2.5 R8, F10-7) A panel member that ended normally removes its stream note. Best effort.
pub fn drop_member_stream(task_dir: &Path, handoff: &str) {
    let _ = run_fs::remove_file(member_stream_path(task_dir, handoff));
}

/// (0.2.5 R8, F10-7) The stream notes the run's panel members left (members that did not end
/// normally): the one whose stream was written last (by its file's modification time, resolved
/// against `bases`), `None` when no member left one.
fn member_stream_note(
    task_dir: &Path,
    bases: &[PathBuf],
    members: &[DetachedMember],
) -> Option<NotedStream> {
    let mtime = |p: &str| {
        bases
            .iter()
            .map(|b| b.join(p))
            .find(|c| run_fs::is_file(c))
            .and_then(|c| run_fs::metadata(c).and_then(|m| m.modified()).ok())
    };
    members
        .iter()
        .filter(|m| !m.handoff.trim().is_empty())
        .filter_map(|m| {
            let text = run_fs::read_to_string(member_stream_path(task_dir, &m.handoff)).ok()?;
            serde_json::from_str::<NotedStream>(&text)
                .ok()
                .filter(|n| !n.events_file.is_empty())
        })
        .max_by_key(|n| mtime(&n.events_file))
}

/// (0.4.0) One line per phase of a run's preparation, with its time, in a detached run's log. `who`:
/// the panel's member (`""` for a single run).
pub fn note_phase(who: &str, phase: &str) {
    if is_active() && !c3_core::spelling::plugin() {
        let of = if who.is_empty() { "" } else { ": " };
        println!("phase       : {} {who}{of}preparing: {phase}", iso_now());
    }
}

/// Replace the members of the detached run (a panel once its seats are known), and save.
pub fn set_members(members: Vec<DetachedMember>) {
    if let Ok(mut g) = sink().lock() {
        if let Some(s) = g.as_mut() {
            s.record.members = members;
            let _ = write_status(&s.path, &mut s.record);
        }
    }
}

/// (0.4.0) Add a panel's substitute to the detached run's members, and save.
pub fn add_member(member: DetachedMember) {
    if let Ok(mut g) = sink().lock() {
        if let Some(s) = g.as_mut() {
            s.record.members.push(member);
            let _ = write_status(&s.path, &mut s.record);
        }
    }
}

/// Update the member at `position` (mutating it), and save. No-op when the sink is inactive.
pub fn update_member<F: FnOnce(&mut DetachedMember)>(position: i64, f: F) {
    if let Ok(mut g) = sink().lock() {
        if let Some(s) = g.as_mut() {
            if let Some(m) = s.record.members.iter_mut().find(|m| m.position == position) {
                f(m);
                let _ = write_status(&s.path, &mut s.record);
            }
        }
    }
}

/// The reviewer this detached run announced for `position` (`None`: not a detached run).
pub fn own_lineage(position: i64) -> Option<String> {
    let g = sink().lock().ok()?;
    let m = g.as_ref()?.record.members.iter();
    m.into_iter()
        .find(|m| m.position == position)
        .map(|m| m.lineage.clone())
}

/// Set the summary block the run printed (a single run: its outcome lines up to `events file:`; a
/// panel: its `Panel <id8>: ...` block), and save.
pub fn note_summary(lines: &[String]) {
    if let Ok(mut g) = sink().lock() {
        if let Some(s) = g.as_mut() {
            s.record.summary = lines.join("\n");
            let _ = write_status(&s.path, &mut s.record);
        }
    }
}

/// A single run's summary is its outcome lines up to (and including) `events file:` — the same
/// slice the harness's `RunSummary` takes. Truncate the full render there.
pub fn note_single_run_summary(rendered: &[String]) {
    let end = rendered
        .iter()
        .position(|l| l.starts_with("events file:"))
        .map(|i| i + 1)
        .unwrap_or(rendered.len());
    note_summary(&rendered[..end]);
}

// ------------------------------------------------------------------ the JSON args wire

/// The background's options as a JSON object (`ConvertTo-DetachArgs` / `ConvertFrom-DetachArgs`,
/// but a JSON wire rather than base64 CLIXML). Every field a run needs; the paths are absolute and
/// an inline prompt has moved to `prompt_file`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct DetachArgs {
    #[serde(default)]
    collab_dir: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    thread: String,
    #[serde(default)]
    brief: String,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    prompt_file: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    effort: String,
    #[serde(default)]
    sandbox: String,
    #[serde(default)]
    max_words: i64,
    #[serde(default)]
    timeout_sec: i64,
    #[serde(default = "minus_one")]
    continue_sec: i64,
    #[serde(default)]
    range: String,
    /// (B1) the run's `--rev` (empty: the live tree).
    #[serde(default)]
    rev: String,
    /// (B1) the run's `--diff` (empty: no patch).
    #[serde(default)]
    diff: String,
    /// (0.2.5 D1) the run's `--diff-tracked-only`.
    #[serde(default)]
    diff_tracked_only: bool,
    /// (0.2.5 R8) the run's `--diff-untracked`.
    #[serde(default)]
    diff_untracked: bool,
    #[serde(default)]
    reply_name: String,
    #[serde(default)]
    artifacts: Vec<String>,
    #[serde(default)]
    raw: bool,
    #[serde(default)]
    codex_exe: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    key_env: String,
    #[serde(default)]
    base_url: String,
    #[serde(default = "minus_one")]
    pack_budget: i64,
    #[serde(default)]
    peer: Vec<String>,
    #[serde(default)]
    peers: Option<String>,
    #[serde(default)]
    native_effort: String,
    #[serde(default)]
    off_peak_only: bool,
    #[serde(default)]
    skip_preflight: bool,
    #[serde(default)]
    spend_reserve: bool,
    #[serde(default)]
    codex_config: Vec<String>,
    #[serde(default)]
    schema_transport: String,
    #[serde(default = "one")]
    format_retry: i64,
    #[serde(default)]
    engine: String,
    #[serde(default)]
    engine_exe: String,
    #[serde(default = "one")]
    denial_retry: i64,
    #[serde(default)]
    max_model_steps: i64,
    #[serde(default)]
    panel: bool,
    #[serde(default)]
    panel_all: bool,
    #[serde(default)]
    panel_concurrency: i64,
    #[serde(default)]
    panel_concurrency_given: bool,
    #[serde(default)]
    panel_size: i64,
    #[serde(default)]
    panel_size_given: bool,
    #[serde(default)]
    panel_order: String,
    #[serde(default)]
    panel_seed: String,
    #[serde(default)]
    require: Vec<String>,
    #[serde(default)]
    role: String,
    #[serde(default)]
    roles: Vec<String>,
    #[serde(default)]
    topic: Vec<String>,
    /// (wave 27, R13 D6) the run's `-BriefPrefix` (empty: the environment decides).
    #[serde(default)]
    brief_prefix: String,
    /// (wave 8 = plugin wave 30) the run's `-Budget` (absent: the environment decides).
    #[serde(default)]
    budget: Option<i64>,
    /// The run's `--telemetry on|off` (absent: the environment decides).
    #[serde(default)]
    telemetry: Option<bool>,
    /// Whether the starter was allowed to make arena votes when IT started: the background must not
    /// take the notice its starter has just shown for an older one.
    #[serde(default)]
    arena: bool,
    /// (0.4.0) the launcher's pick of a bare run, and its seats of a panel: one draw per run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drawn: Option<super::args::DrawnReviewer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drawn_panel: Option<crate::panel::plan::PanelRoutingResult>,
}

fn minus_one() -> i64 {
    -1
}
fn one() -> i64 {
    1
}

impl DetachArgs {
    /// The background's options from this call (minus `-Detach`, paths absolute, prompt→file).
    fn from_options(o: &Options, collab_abs: &str, prompt_file: &str, arena: bool) -> DetachArgs {
        // (D8) the background runs in the caller's directory but is handed ABSOLUTE artifact paths,
        // resolved here in the foreground's cwd, so a relative `-Artifact art.bin` from a
        // subdirectory binds to `<cwd>/art.bin` (its raw arg, which the ledger records) rather than
        // a bare relative name the background could misresolve.
        let cwd = std::env::current_dir().unwrap_or_default();
        let artifacts_abs: Vec<String> = o
            .artifacts
            .iter()
            .map(|a| {
                let p = std::path::Path::new(a);
                if a.is_empty() || p.is_absolute() {
                    a.clone()
                } else {
                    cwd.join(p).to_string_lossy().to_string()
                }
            })
            .collect();
        DetachArgs {
            collab_dir: collab_abs.to_string(),
            mode: o.mode.clone(),
            thread: o.thread.clone(),
            brief: o.brief.clone(),
            prompt: if prompt_file.is_empty() {
                o.prompt.clone()
            } else {
                String::new()
            },
            prompt_file: prompt_file.to_string(),
            model: o.model.clone(),
            purpose: o.purpose.clone(),
            effort: o.effort.clone(),
            sandbox: o.sandbox.clone(),
            max_words: o.max_words,
            timeout_sec: o.timeout_sec,
            continue_sec: o.continue_sec,
            range: o.range.clone(),
            rev: o.rev.clone(),
            diff: o.diff.clone(),
            diff_tracked_only: o.diff_tracked_only,
            diff_untracked: o.diff_untracked,
            reply_name: o.reply_name.clone(),
            artifacts: artifacts_abs,
            raw: o.raw,
            codex_exe: o.codex_exe.clone(),
            provider: o.provider.clone(),
            key_env: o.key_env.clone(),
            base_url: o.base_url.clone(),
            pack_budget: o.pack_budget,
            peer: o.peer.clone(),
            peers: o.peers.clone(),
            native_effort: o.native_effort.clone(),
            off_peak_only: o.off_peak_only,
            skip_preflight: o.skip_preflight,
            spend_reserve: o.spend_reserve,
            codex_config: o.codex_config.clone(),
            schema_transport: o.schema_transport.clone(),
            format_retry: o.format_retry,
            engine: o.engine.clone(),
            engine_exe: o.engine_exe.clone(),
            denial_retry: o.denial_retry,
            max_model_steps: o.max_model_steps,
            panel: o.panel,
            panel_all: o.panel_all,
            panel_concurrency: o.panel_concurrency,
            panel_concurrency_given: o.panel_concurrency_given,
            panel_size: o.panel_size,
            panel_size_given: o.panel_size_given,
            panel_order: o.panel_order.clone(),
            panel_seed: o.panel_seed.clone(),
            require: o.require.clone(),
            role: o.role.clone(),
            roles: o.roles.clone(),
            topic: o.topic.clone(),
            brief_prefix: o.brief_prefix.clone(),
            budget: o.budget,
            telemetry: o.telemetry,
            arena,
            drawn: o.drawn.clone(),
            drawn_panel: o.drawn_panel.clone(),
        }
    }

    fn into_options(self, task: &str) -> Options {
        Options {
            task: task.to_string(),
            collab_dir: if self.collab_dir.is_empty() {
                ".collab".into()
            } else {
                self.collab_dir
            },
            mode: self.mode,
            thread: self.thread,
            brief: self.brief,
            prompt: self.prompt,
            model: self.model,
            purpose: self.purpose,
            effort: self.effort,
            sandbox: self.sandbox,
            max_words: self.max_words,
            timeout_sec: self.timeout_sec,
            continue_sec: self.continue_sec,
            continue_sec_given: self.continue_sec != -1,
            // A detached member re-derives its stall cut from its own roster entry (the panel's
            // explicit --stall-sec is not preserved across detach); -Kick acts by the kick file.
            stall_sec: -1,
            stall_sec_given: false,
            budget: self.budget,
            budget_source: String::new(),
            range: self.range,
            rev: self.rev,
            diff: self.diff,
            diff_tracked_only: self.diff_tracked_only,
            diff_untracked: self.diff_untracked,
            reply_name: self.reply_name,
            artifacts: self.artifacts,
            raw: self.raw,
            codex_exe: self.codex_exe,
            provider: self.provider,
            key_env: self.key_env,
            base_url: self.base_url,
            pack_budget: self.pack_budget,
            peer: self.peer,
            peers: self.peers,
            native_effort: self.native_effort,
            off_peak_only: self.off_peak_only,
            skip_preflight: self.skip_preflight,
            spend_reserve: self.spend_reserve,
            codex_config: self.codex_config,
            schema_transport: self.schema_transport,
            telemetry: self.telemetry,
            format_retry: self.format_retry,
            dry_run: false,
            engine: self.engine,
            engine_exe: self.engine_exe,
            denial_retry: self.denial_retry,
            max_model_steps: self.max_model_steps,
            panel: self.panel,
            panel_all: self.panel_all,
            panel_concurrency: self.panel_concurrency,
            panel_concurrency_given: self.panel_concurrency_given,
            panel_size: self.panel_size,
            panel_size_given: self.panel_size_given,
            panel_order: self.panel_order,
            panel_seed: self.panel_seed,
            require: self.require,
            role: self.role,
            roles: self.roles,
            topic: self.topic,
            panel_spec: String::new(),
            detach: false,
            status: false,
            id: String::new(),
            id_given: false,
            detach_id: String::new(),
            list: false,
            wait: false,
            wait_timeout_sec: 0,
            wait_timeout_sec_given: false,
            prune: false,
            kick: false,
            cancel: false,
            member: String::new(),
            brief_prefix: self.brief_prefix,
            drawn: self.drawn,
            drawn_panel: self.drawn_panel,
        }
    }

    /// The prompt file this args wire carries (read by the background before the run).
    fn prompt_file(&self) -> &str {
        &self.prompt_file
    }
}

// ------------------------------------------------------------------ the foreground: Start-DetachedRun

/// A planned member for the `starting` record (its lineage; state `pending`).
pub struct PlannedMember {
    pub position: i64,
    pub lineage: String,
    /// `pending` normally; `skipped` with `not started: ...` for a roster-skipped seat.
    pub state: String,
    pub outcome: String,
}

/// The foreground of `-Detach` once every pre-lock check passed (D1, D5, D8): picks a free detach
/// id, writes the `starting` record once, spawns the background, prints three lines and returns 0
/// — or refuses (exit 1) with nothing left behind.
#[allow(clippy::too_many_arguments)]
pub fn start_detached_run(
    o: &Options,
    kind: &str,
    members: &[PlannedMember],
    budget: i64,
    plan: &str,
    brief_full: &str,
    warnings: &[String],
    votes: bool,
) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = providers::resolve_repo_root(&cwd);
    // (0.2.5, S2 F36-4/F36-6) a real start may move C3's project folder for a `.c3/...` collab path;
    // under the legacy folder `.eck/` the task directory and the `starting` record are created
    // under the folder's move lock, so the run cannot begin between a mover's check and its rename
    let collab_root = providers::resolve_collab_root_moving(&repo_root, &o.collab_dir);
    // (0.2.5, acceptance F57-6) the task directory and its `handoffs/` are made ready by the run
    // start (inside C3's project folder through handles, a link at either refusing the run before
    // anything is written)
    // (0.3.0) the handles are held until this foreground returns; the background opens its own
    let mut start =
        match crate::state_dir::begin_run(&repo_root, &collab_root, &o.task, &["handoffs"]) {
            Ok(s) => s,
            Err(e) => return refuse(&e),
        };
    let collab_abs = collab_root.to_string_lossy().to_string();
    let task_dir = collab_root.join(&o.task);

    // The detach id: a guid whose id8 names no status/log/prompt file of the task yet (D7). TEST
    // HOOK CODEX_CONSULT_TEST_DETACH_GUIDS=<guid>[,<guid>...] is tried first, in that order.
    let mut tries: Vec<String> = Vec::new();
    if let Some(guids) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_DETACH_GUIDS") {
        for g in guids.split(',') {
            let g = g.trim();
            if is_guid(g) {
                tries.push(g.to_lowercase());
            }
        }
    }
    for _ in 0..16 {
        tries.push(uuid::Uuid::new_v4().to_string());
    }
    let mut chosen: Option<(String, DetachedPaths)> = None;
    for cand in &tries {
        let p = detached_paths(&task_dir, cand);
        if [&p.status, &p.log, &p.prompt].iter().any(run_fs::exists) {
            continue;
        }
        chosen = Some((cand.clone(), p));
        break;
    }
    let (new_id, paths) = match chosen {
        Some(v) => v,
        None => {
            return refuse(&format!(
                "no free detach id for task '{}' (the status or log file of every candidate exists); nothing was started.",
                o.task
            ))
        }
    };

    // (F11-2) an inline -Prompt moves to <task>/.consult.detached-<id8>.prompt.txt; the record's
    // args name only that file, so a run that never starts leaves no prompt text in its status.
    let mut prompt_file = String::new();
    if !o.prompt.is_empty() {
        prompt_file = paths.prompt.to_string_lossy().to_string();
        if let Err(e) = c3_core::store::write_text_atomic(&paths.prompt, o.prompt.as_bytes()) {
            return refuse(&format!(
                "could not write the prompt file '{prompt_file}' ({e}); nothing was started."
            ));
        }
    }

    let args = DetachArgs::from_options(o, &collab_abs, &prompt_file, votes);
    let args_wire = serde_json::to_string(&args).unwrap_or_default();

    let mut rec = DetachedRecord {
        id: new_id.clone(),
        id8: paths.id8.clone(),
        task: o.task.clone(),
        kind: kind.to_string(),
        state: "starting".into(),
        started: Some(iso_now()),
        host: machine_name(),
        budget_sec: budget,
        purpose: o.purpose.clone(),
        reply_name: o.reply_name.clone(),
        brief: brief_full.to_string(),
        members: members
            .iter()
            .map(|m| DetachedMember {
                position: m.position,
                lineage: m.lineage.clone(),
                state: if m.state.is_empty() {
                    "pending".into()
                } else {
                    m.state.clone()
                },
                outcome: m.outcome.clone(),
                ..Default::default()
            })
            .collect(),
        log: paths.log.to_string_lossy().to_string(),
        args: Some(args_wire),
        ..Default::default()
    };
    if let Err(e) = write_status(&paths.status, &mut rec) {
        if !prompt_file.is_empty() {
            let _ = run_fs::remove_file(&paths.prompt);
        }
        return refuse(&format!(
            "could not write the status file '{}' ({e}); nothing was started.",
            paths.status.display()
        ));
    }
    // the `starting` record is live: the move lock goes
    start.recorded();

    // Spawn the background: current_exe() consult --task <t> --collab-dir <abs> --detach-id <id>,
    // stdin null, stdout+stderr to the log, detached so the caller's handles close on exit.
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            let _ = run_fs::remove_file(&paths.status);
            if !prompt_file.is_empty() {
                let _ = run_fs::remove_file(&paths.prompt);
            }
            return refuse(&format!(
                "could not find this executable to start the background ({e}); nothing was started."
            ));
        }
    };
    let breakaway_denied =
        match spawn_background(&exe, &o.task, &collab_abs, &new_id, &paths.log, &cwd) {
            Ok(denied) => denied,
            Err(e) => {
                let _ = run_fs::remove_file(&paths.status);
                if !prompt_file.is_empty() {
                    let _ = run_fs::remove_file(&paths.prompt);
                }
                return refuse(&format!("{e}; nothing was started."));
            }
        };

    let test_mode_line = c3_core::test_hooks::TEST_MODE_WARNING;
    for w in warnings {
        if !w.is_empty() && w != test_mode_line {
            println!("WARNING: {}", crate::consult::flags::flags(w));
        }
    }
    let collab_for_cmd = (o.collab_dir != ".collab").then(|| collab_abs.to_string());
    println!(
        "Detached {}: {plan} - it runs in the background (detach id {new_id}; budget {budget} s).",
        paths.id8
    );
    println!(
        "status file: {} (console output: {})",
        paths.status.display(),
        paths.log.display()
    );
    let host = c3_core::host::coordinator_host();
    let wait_timeout_option = if host == "codex" && !c3_core::spelling::plugin() {
        " [--wait-timeout-sec <s>]"
    } else {
        ""
    };
    println!(
        "come back  : {} (exit 0 done and usable, 1 a failure, 2 still running); {}{wait_timeout_option} waits until it is done (default: its budget, {budget} s)",
        c3_core::spelling::status_cmd(&o.task, collab_for_cmd.as_deref(), &paths.id8),
        c3_core::spelling::wait_flags(&paths.id8)
    );
    // (wave 28b, D10) the test-mode line after the detach lines (the first line stays
    // "Detached <id8>: ...").
    if warnings.iter().any(|w| w == test_mode_line) {
        println!("WARNING: {test_mode_line}");
    }
    // Grok's `/compact` is the operator's slash command. Compaction does not re-run
    // SessionStart, and PreCompact/PostCompact drop `systemMessage`, so the hook cannot
    // rehydrate: omit the agent-directed hint, as for Codex and Muse. Vibe's `/compact` exists
    // too, but its `session_start` sources are only `startup` / `resume` / `clear` / `fork` -
    // compaction never re-fires it, so the hook cannot rehydrate either: omit the hint as well.
    // MiniMax Code compacts too, but a SessionStart re-fire after a compaction is not documented
    // (compaction raises PreCompact/PostCompact), so the hook cannot be relied on to rehydrate:
    // omit the hint as well and resume from the recorded detach id.
    if !matches!(
        host,
        "antigravity" | "codex" | "muse" | "grok" | "vibe" | "mcode"
    ) {
        // (R30 wave-boundary compaction) one stderr hint so the coordinator compacts its context
        // right here, at the wave boundary, instead of mid-review. The background is already
        // spawned; nothing below depends on it. Only the foreground reaches this (the `--detach-id`
        // background and `--panel-spec` members take other paths; `--dry-run --detach` is refused).
        // Qwen Code compacts with `/compress` (it takes the same keep-instructions); Z Code keeps
        // Claude Code's `/compact`, so it gets this hint as it is; Antigravity cannot compact at
        // all and gets no hint.
        let compact_cmd = if host == "qwen-code" {
            "/compress"
        } else {
            "/compact"
        };
        eprintln!(
            "compact now (wave boundary): {compact_cmd} keep the task {}, the detach id {} and the coordinator record; then `{}` on wake",
            o.task,
            paths.id8,
            c3_core::spelling::status_cmd(&o.task, collab_for_cmd.as_deref(), &paths.id8),
        );
    }
    // The child stayed in the caller's Job object: it survives this command (verified live
    // from a Muse shell, whose Job forbids breakaway) but dies with that Job, so say so
    // where the waiting begins instead of only in the C3_DEBUG log.
    if let Some(note) = crate::hook::breakaway_denied_note(breakaway_denied) {
        eprintln!("{note}");
    }
    // (0.2.5) the operator's waiting rule, once more where the waiting begins (stderr, like the
    // compaction hint above: stdout keeps the lines the plugin harness pins). (0.2.16, W1-6) It
    // states the breakaway the spawn measured, never the host notice's claim.
    eprintln!(
        "{}",
        crate::hook::measured_waiting_notice(host, breakaway_denied)
    );
    0
}

/// Spawn the detached background so it holds NONE of the caller's handles (the foreground must
/// return at once even when the caller captured it through a pipe).
///
/// On Windows this mirrors the plugin exactly: `cmd.exe /d /v:off /s /c "<exe> consult ... <NUL
/// 1>log 2>&1"` launched with no inherited handles (`bInheritHandles = FALSE`, `DETACHED_PROCESS`)
/// — cmd opens the log itself, so no file handle and no console pipe reaches the background.
#[cfg(windows)]
fn spawn_background(
    exe: &Path,
    task: &str,
    collab_abs: &str,
    id: &str,
    log: &Path,
    cwd: &Path,
) -> Result<bool, String> {
    let exe_s = exe.to_string_lossy().to_string();
    let log_s = log.to_string_lossy().to_string();
    // cmd.exe would expand a %NAME% in these paths: refuse rather than corrupt (matches the plugin).
    for p in [&exe_s, collab_abs, &log_s] {
        if p.contains('%') {
            return Err(format!(
                "-Detach starts its background through cmd.exe, which would expand the '%' in '{p}'; run without -Detach"
            ));
        }
    }
    // A trailing backslash before the closing quote would escape it.
    let collab_arg = if collab_abs.ends_with('\\') {
        format!("{collab_abs}.")
    } else {
        collab_abs.to_string()
    };
    let inner = format!(
        "\"{exe_s}\" consult --task {task} --collab-dir \"{collab_arg}\" --detach-id {id} <NUL 1>\"{log_s}\" 2>&1"
    );
    let raw = format!("/d /v:off /s /c \"{inner}\"");
    let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
    // SAFETY: a straight CreateProcessW with bInheritHandles=FALSE and DETACHED_PROCESS; every
    // pointer is to a local, NUL-terminated buffer that outlives the call.
    let out = unsafe { create_process_no_inherit(&comspec, &raw, cwd, None) }?;
    // The breakaway path taken is a launcher-side fact (the status file is the ps-json canonical
    // byte-identity record, and the console `.log` is written by the detached child, not us), so it
    // goes to the launcher's spawn-diagnostics channel - visible under C3_DEBUG=1.
    crate::telemetry::debug_log(&format!(
        "consult -Detach spawn: job breakaway = {} (background pid {})",
        out.breakaway.as_str(),
        out.pid
    ));
    Ok(out.breakaway == JobBreakaway::Denied)
}

/// Which Job-object breakaway path [`create_process_no_inherit`] took, for diagnostics.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobBreakaway {
    /// `CREATE_BREAKAWAY_FROM_JOB` was applied and `CreateProcessW` succeeded (the child is lifted
    /// out of the launcher's Job object, or the launcher was in no Job and the flag was ignored).
    Yes,
    /// The launcher's Job object forbade breakaway (`ERROR_ACCESS_DENIED`), so the child was started
    /// without the flag and stays in that Job (no worse than before the fix).
    Denied,
}

#[cfg(windows)]
impl JobBreakaway {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            JobBreakaway::Yes => "yes",
            JobBreakaway::Denied => "denied",
        }
    }
}

/// What [`create_process_no_inherit`] observed about the spawn, for diagnostics (the caller logs it;
/// a test harness asserts on it). The process is not waited for.
#[cfg(windows)]
pub(crate) struct SpawnOutcome {
    pub breakaway: JobBreakaway,
    pub pid: u32,
}

/// `CreateProcessW` of `"<program>" <raw_args>` in `cwd` with no inherited handle
/// (`bInheritHandles = FALSE`), hidden (`CREATE_NO_WINDOW`), in its own process group and lifted out
/// of the launcher's Windows Job object (`CREATE_BREAKAWAY_FROM_JOB`); `env` (wave 6, the telemetry
/// sender) replaces the environment block whole, else the child inherits this process's environment.
/// Not waited for; returns the breakaway path taken and the child pid for diagnostics.
#[cfg(windows)]
pub(crate) unsafe fn create_process_no_inherit(
    program: &str,
    raw_args: &str,
    cwd: &Path,
    env: Option<&[(String, String)]>,
) -> Result<SpawnOutcome, String> {
    use std::os::windows::ffi::OsStrExt;
    #[allow(non_snake_case)]
    #[repr(C)]
    struct StartupInfoW {
        cb: u32,
        lpReserved: *mut u16,
        lpDesktop: *mut u16,
        lpTitle: *mut u16,
        dwX: u32,
        dwY: u32,
        dwXSize: u32,
        dwYSize: u32,
        dwXCountChars: u32,
        dwYCountChars: u32,
        dwFillAttribute: u32,
        dwFlags: u32,
        wShowWindow: u16,
        cbReserved2: u16,
        lpReserved2: *mut u8,
        hStdInput: isize,
        hStdOutput: isize,
        hStdError: isize,
    }
    #[allow(non_snake_case)]
    #[repr(C)]
    struct ProcessInformation {
        hProcess: isize,
        hThread: isize,
        dwProcessId: u32,
        dwThreadId: u32,
    }
    #[allow(non_snake_case)]
    extern "system" {
        fn CreateProcessW(
            lpApplicationName: *const u16,
            lpCommandLine: *mut u16,
            lpProcessAttributes: *mut u8,
            lpThreadAttributes: *mut u8,
            bInheritHandles: i32,
            dwCreationFlags: u32,
            lpEnvironment: *mut u8,
            lpCurrentDirectory: *const u16,
            lpStartupInfo: *mut StartupInfoW,
            lpProcessInformation: *mut ProcessInformation,
        ) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    // CREATE_NO_WINDOW gives cmd its own hidden console (so its `>log` redirection works) without
    // a visible window; CREATE_NEW_PROCESS_GROUP detaches it from the caller's Ctrl-C. With
    // bInheritHandles=FALSE the background still holds none of the caller's handles.
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
    // (tech-debt: detached children shared the launcher's Job object) CREATE_NEW_PROCESS_GROUP does
    // NOT escape a Windows Job object: a detached run started from a console whose Job has
    // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE (e.g. the Claude Code console) was killed with that Job
    // when the console went away - both the bridge and the engine vanished. CREATE_BREAKAWAY_FROM_JOB
    // lifts the child out of the Job; a Job that forbids breakaway fails CreateProcessW with
    // ERROR_ACCESS_DENIED, so we retry once without the flag (the child then stays in the Job - no
    // worse than before). A launcher in no Job ignores the flag and the first attempt simply succeeds.
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const BASE_FLAGS: u32 =
        CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT;

    // The environment block: `NAME=value\0` per variable (the caller sorted them), then one more
    // `\0`; an empty one is two NULs.
    let mut env_block: Option<Vec<u16>> = env.map(|vars| {
        let mut b: Vec<u16> = Vec::new();
        for (k, v) in vars {
            b.extend(format!("{k}={v}").encode_utf16());
            b.push(0);
        }
        if b.is_empty() {
            b.push(0);
        }
        b.push(0);
        b
    });

    let mut app: Vec<u16> = std::path::Path::new(program)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let dir: Vec<u16> = cwd.as_os_str().encode_wide().chain([0]).collect();
    let mut si: StartupInfoW = std::mem::zeroed();
    si.cb = std::mem::size_of::<StartupInfoW>() as u32;
    // Raw pointers so the two attempts below do not re-borrow across the loop (every call is in
    // the enclosing `unsafe fn`). `cmdline` is rebuilt per attempt because CreateProcessW may
    // modify its buffer in place.
    let app_ptr = app.as_mut_ptr();
    let dir_ptr = dir.as_ptr();
    let si_ptr: *mut StartupInfoW = &mut si;
    let env_ptr: *mut u8 = env_block
        .as_mut()
        .map(|b| b.as_mut_ptr() as *mut u8)
        .unwrap_or(std::ptr::null_mut());

    // Attempt 0 adds CREATE_BREAKAWAY_FROM_JOB; attempt 1 (the retry) drops it. The retry runs only
    // when attempt 0 failed with ERROR_ACCESS_DENIED - the Job forbidding breakaway. Any other
    // failure, or a failure of the retry itself, gives up.
    let attempts = [BASE_FLAGS | CREATE_BREAKAWAY_FROM_JOB, BASE_FLAGS];
    let mut started: Option<(ProcessInformation, JobBreakaway)> = None;
    let mut last_err = std::io::Error::last_os_error();
    for (i, &flags) in attempts.iter().enumerate() {
        // The command line: "program" raw_args (program quoted, then e.g. the /d /v:off /s /c "...").
        let mut cmdline: Vec<u16> = format!("\"{program}\" {raw_args}")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut pi: ProcessInformation = std::mem::zeroed();
        let ok = CreateProcessW(
            app_ptr,
            cmdline.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0, // bInheritHandles = FALSE: the background holds none of our handles
            flags,
            env_ptr,
            dir_ptr,
            si_ptr,
            &mut pi,
        );
        if ok != 0 {
            let breakaway = if i == 0 {
                JobBreakaway::Yes
            } else {
                JobBreakaway::Denied
            };
            started = Some((pi, breakaway));
            break;
        }
        last_err = std::io::Error::last_os_error();
        // Only the breakaway attempt, rejected for breakaway, is worth retrying without the flag.
        if !(i == 0 && last_err.raw_os_error() == Some(ERROR_ACCESS_DENIED)) {
            break;
        }
    }
    let (pi, breakaway) = match started {
        Some(v) => v,
        None => {
            return Err(format!(
                "could not start the background process ({last_err})"
            ))
        }
    };
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    Ok(SpawnOutcome {
        breakaway,
        pid: pi.dwProcessId,
    })
}

#[cfg(not(windows))]
fn spawn_background(
    exe: &Path,
    task: &str,
    collab_abs: &str,
    id: &str,
    log: &Path,
    cwd: &Path,
) -> Result<bool, String> {
    let log_file = run_fs::create(log)
        .map_err(|e| format!("could not open the log file '{}' ({e})", log.display()))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| format!("could not open the log file ({e})"))?;
    let mut cmd = Command::new(exe);
    cmd.arg("consult")
        .arg("--task")
        .arg(task)
        .arg("--collab-dir")
        .arg(collab_abs)
        .arg("--detach-id")
        .arg(id)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_err));
    // Its own process group (the Unix counterpart of CREATE_NEW_PROCESS_GROUP): a Ctrl-C or a
    // group kill aimed at the foreground never reaches the background.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn()
        .map(|_| false)
        .map_err(|e| format!("could not start the background process ({e})"))
}

fn is_guid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    let dashes = [8usize, 13, 18, 23];
    for (i, &c) in b.iter().enumerate() {
        if dashes.contains(&i) {
            if c != b'-' {
                return false;
            }
        } else if !c.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// The `member_guard`-based budget of a single detached run (one group of one member, D4).
pub fn single_run_budget(timeout_sec: i64, continue_sec: i64, repair: bool, denial: bool) -> i64 {
    let guard = member_guard(timeout_sec, continue_sec, repair, denial);
    super::detached::detached_budget(&[(1, vec![1])], &|_| guard, 0, 120)
}

// ------------------------------------------------------------------ the background: --detach-id

/// The background process of `-Detach` (`--detach-id <guid>`): self-report `running`, run the
/// consultation in this process (sink set), write the final `done` status. Returns the exit code
/// (6 when the terminal write fails).
/// `run_flow` gets the options and whether the starter was allowed to make arena votes.
pub fn background(o: Options, run_flow: impl FnOnce(Options, bool) -> i32) -> i32 {
    if o.detach || o.dry_run || !o.panel_spec.is_empty() {
        return refuse("-DetachId is internal to -Detach; never pass it yourself.");
    }
    if !is_guid(&o.detach_id) {
        return refuse(&format!(
            "-DetachId is internal to -Detach (a detach id is a lowercase guid; got '{}').",
            o.detach_id
        ));
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = providers::resolve_repo_root(&cwd);
    let collab_root = providers::resolve_collab_root(&repo_root, &o.collab_dir);
    let task_dir = collab_root.join(&o.task);
    // (0.3.0) The starter hands over paths, not handles: this process checks the directories itself
    // and holds them until its last status write. (No task directory: no status file either, which
    // is refused below - nothing is made for it.)
    let _held;
    if task_dir.exists() {
        _held = match crate::state_dir::run_dirs(
            &repo_root,
            &collab_root,
            o.task.trim(),
            &["handoffs"],
        ) {
            Ok(held) => held,
            Err(e) => return refuse(&format!("{e}; nothing was started")),
        };
    }
    crate::contain::race_point("background-started");
    let paths = detached_paths(&task_dir, &o.detach_id);
    // (0.4.0) a `--cancel` writes under this lock: it sees the run either starting or running
    let lock = take_status_lock(&task_dir);
    let (mut rec, err) = match read_detached_status(&paths.status) {
        Ok(Some(r)) => (r, String::new()),
        Ok(None) => {
            return refuse(&format!(
                "-DetachId is internal to -Detach: there is no status file {}.",
                paths.status.display()
            ))
        }
        Err(e) => return refuse(&format!("-DetachId is internal to -Detach: {e}")),
    };
    let _ = err;
    if rec.id != o.detach_id {
        return refuse(&format!(
            "-DetachId is internal to -Detach: the status file {} belongs to detach id {}.",
            paths.status.display(),
            rec.id
        ));
    }
    if !(rec.state == "starting" && rec.pid.is_none()) {
        return refuse(&format!(
            "-DetachId is internal to -Detach: the status file {} is in state {}{}, not this process's.",
            paths.status.display(),
            rec.state,
            rec.pid.map(|p| format!(" (pid {p})")).unwrap_or_default()
        ));
    }

    // (D5) the self-report first: running, this process, this host.
    let pid = std::process::id();
    let args_text = rec.args.take().unwrap_or_default();
    rec.state = "running".into();
    rec.pid = Some(pid as i64);
    rec.start_time = crate::liveness::proc::process_start_iso(pid);
    rec.host = machine_name();
    if let Err(e) = write_status(&paths.status, &mut rec) {
        eprintln!(
            "{TOOL}: the detached run could not report to its status file {} ({e}); nothing was started.",
            paths.status.display()
        );
        return 1;
    }
    drop(lock);
    println!(
        "{TOOL}: detached run {} (detach id {}) - pid {pid} on {}, started {}; status file {}",
        paths.id8,
        o.detach_id,
        machine_name(),
        iso_now(),
        paths.status.display()
    );

    // Install the sink so the run keeps its members and summary in the status file, then run.
    if let Ok(mut g) = sink().lock() {
        *g = Some(Sink {
            path: paths.status.clone(),
            record: rec.clone(),
            last_line: String::new(),
            noted: None,
        });
    }

    if rec.kind != "panel" {
        note_phase("", "provider check");
    }
    let mut line = String::new();
    let code = match decode_and_run(&o.task, &args_text, run_flow) {
        Ok(c) => c,
        Err(e) => {
            line = format!(
                "{TOOL}: the detached run stopped on an error: {}",
                c3_core::one_line(&e)
            );
            eprintln!("{line}");
            1
        }
    };

    // The final status (D3): the record as the run left it (in the sink), made final.
    let mut noted: Option<NotedStream> = None;
    let mut final_rec = sink()
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .map(|s| {
            if line.is_empty() && !s.last_line.is_empty() {
                line = s.last_line.clone();
            }
            noted = s.noted;
            s.record
        })
        .unwrap_or(rec);
    let summed_up = !final_rec.summary.is_empty();
    complete_record(&mut final_rec, code, &line);
    // (bridge reliability) A failed terminal write carries a death record the supervisor itself
    // writes (the bridge is alive here; the child exit is this run's code), so the diagnostics are
    // on disk even when no reader is called. A clean `done, exit 0` carries none.
    // (0.4.0) A panel that reached its summary ended in order: its summary names the lost members.
    let panel_ended = summed_up && final_rec.kind == "panel" && !c3_core::spelling::plugin();
    if code != 0 && final_rec.death.is_none() && !panel_ended {
        let bases = vec![task_dir.clone(), repo_root.clone(), collab_root.clone()];
        final_rec.death = Some(build_run_death(&RunDeathInputs {
            record: &final_rec,
            log_path: &paths.log,
            task_dir: &task_dir,
            bases: &bases,
            noted: noted.as_ref(),
            recorded_by: "background",
            bridge_alive: true,
            child_exit: Some(code as i64),
            now: Utc::now(),
        }));
    }
    // The terminal `done` write takes the task lock the readers also take, so a `--status`/`--wait`
    // reader's death-record write and this final write cannot clobber each other (Muse,
    // review-2026-10-30). The orchestrator released this lock when `decode_and_run` returned, so it
    // is free here; the lock is held until this function returns (dropped after the write).
    let _final_lock = take_status_lock(&task_dir);
    match write_status_retry(&paths.status, &mut final_rec) {
        Ok(()) => code,
        Err(_) => {
            eprintln!(
                "{TOOL}: the detached run {} ended with exit {code}, but its status file could not be made final - the result exists only in this log ({}); -Status will judge the run by its background (exit 6).",
                paths.id8,
                paths.log.display()
            );
            6
        }
    }
}

fn decode_and_run(
    task: &str,
    args_text: &str,
    run_flow: impl FnOnce(Options, bool) -> i32,
) -> Result<i32, String> {
    if args_text.trim().is_empty() {
        return Err("the status file carries no arguments for the background".into());
    }
    let mut args: DetachArgs =
        serde_json::from_str(args_text).map_err(|e| format!("its arguments are unusable: {e}"))?;
    // (F11-2) the prompt from its file, then the file goes.
    if !args.prompt_file().is_empty() {
        let pf = args.prompt_file.clone();
        let pfp = Path::new(&pf);
        if !run_fs::is_file(pfp) {
            return Err(format!("its prompt file '{pf}' is gone"));
        }
        args.prompt = run_fs::read_to_string(pfp).map_err(|e| e.to_string())?;
        args.prompt_file = String::new();
        let _ = run_fs::remove_file(pfp);
    }
    let votes = args.arena;
    let o = args.into_options(task);
    Ok(run_flow(o, votes))
}

/// `Complete-DetachedRecord` (D3): make a record final and fold its unfinished members.
fn complete_record(rec: &mut DetachedRecord, exit: i32, line: &str) {
    rec.state = "done".into();
    rec.exit = Some(exit as i64);
    if rec.finished.is_none() {
        rec.finished = Some(iso_now());
    }
    if rec.wall_seconds.is_none() {
        if let Some(st) = rec.started.as_deref().and_then(parse_when) {
            let secs = (Utc::now() - st.with_timezone(&Utc)).num_milliseconds() as f64 / 1000.0;
            rec.wall_seconds = Some((secs.max(0.0) * 10.0).round() / 10.0);
        }
    }
    if rec.summary.is_empty() {
        rec.summary = if !line.is_empty() {
            line.to_string()
        } else {
            format!(
                "{TOOL}: the detached run ended with exit {exit} without a summary; its console output is in {}",
                rec.log
            )
        };
    }
    let why = {
        let first = rec.summary.split('\n').next().unwrap_or("");
        let stripped = first.strip_prefix("codex-consult:").unwrap_or(first).trim();
        let mut w = c3_core::one_line(stripped);
        if w.chars().count() > 200 {
            w = format!("{}...", w.chars().take(197).collect::<String>());
        }
        w
    };
    for m in &mut rec.members {
        if m.state == "pending" {
            m.state = "skipped".into();
            m.outcome = format!("not started: {why}");
        } else if m.state == "running" {
            m.state = "failed".into();
            m.outcome = format!("stopped: the run ended (exit {exit}) before this member finished");
        }
    }
}

/// A terminal status write, up to 3 attempts 250 ms apart (`Write-DetachedStatusRetry`, F08-2).
fn write_status_retry(path: &Path, rec: &mut DetachedRecord) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 1..=3 {
        match write_status(path, rec) {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
        if attempt < 3 {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    Err(last)
}

fn parse_when(s: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .or_else(|| chrono::DateTime::parse_from_rfc3339(&s.replacen(' ', "T", 1)).ok())
}

// ------------------------------------------------------------------ the death record (bridge reliability)

/// The engine-side evidence read from the task's `.consult.pending*` records: the partial-reply
/// hint, the raw event stream path, its last event time and mtime, and whether any reviewer
/// process is still alive. Every piece is best-effort (missing records leave it blank/`None`).
struct EngineEvidence {
    partial_hint: String,
    events_file: String,
    last_event: String,
    events_mtime: Option<chrono::DateTime<Utc>>,
    /// `Some(true)` a reviewer process is still alive, `Some(false)` records exist but none alive,
    /// `None` no pending records at all.
    engine_alive: Option<bool>,
}

/// The time of the last event of the stream in the file ([`crate::engines::stream::last_event_time`]).
fn last_event_time(path: &Path) -> String {
    let text = run_fs::read_to_string(path).unwrap_or_default();
    crate::engines::stream::last_event_time(&text)
}

/// Whether two handoff numbers name the same handoff (`"07"` / `"7"`).
fn same_handoff(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    !a.is_empty()
        && !b.is_empty()
        && match (a.parse::<u32>(), b.parse::<u32>()) {
            (Ok(x), Ok(y)) => x == y,
            _ => a == b,
        }
}

/// (F11-11) The newest `handoffs/<NN>-*.events.jsonl` of the run's handoffs under `task_dir` (a
/// read-insist re-ask's, a continuation's or the primary's stream - whichever was written last).
fn newest_run_events(task_dir: &Path, run_handoffs: &[String]) -> String {
    let dir = task_dir.join("handoffs");
    let Ok(rd) = run_fs::read_dir(&dir) else {
        return String::new();
    };
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for e in rd {
        let name = e.name.to_string_lossy().to_string();
        let Some((nn, _)) = name.split_once('-') else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".events.jsonl")
            || !run_handoffs.iter().any(|h| same_handoff(h, nn))
        {
            continue;
        }
        let Ok(m) = run_fs::metadata(&e.path).and_then(|m| m.modified()) else {
            continue;
        };
        if best.as_ref().is_none_or(|(t, _)| m > *t) {
            best = Some((m, format!("handoffs/{name}")));
        }
    }
    best.map(|(_, p)| p).unwrap_or_default()
}

/// Read the engine evidence of a run (`bases` are the directories a recorded `events` path may be
/// relative to: the task dir first, then the repo and collab roots). (F11-11) Only evidence of THIS
/// run counts: a `.consult.pending*` record whose handoff number is one of the run's
/// (`run_handoffs` - a sibling's or another run's pending record of the task is never read; no
/// known handoff reads none). (A1) What no such record supplies - the commit removed the run's
/// record, or the turn that ended the run was a read-insist re-ask, which writes none - comes from
/// the stream the run `noted` (in memory, or persisted in its status record for a reader); and
/// failing that, the newest events file of the run's handoffs.
fn engine_evidence(
    task_dir: &Path,
    bases: &[PathBuf],
    noted: Option<&NotedStream>,
    run_handoffs: &[String],
) -> EngineEvidence {
    use crate::liveness::pending;
    let mut ev = EngineEvidence {
        partial_hint: String::new(),
        events_file: String::new(),
        last_event: String::new(),
        events_mtime: None,
        engine_alive: None,
    };
    let listed = pending::pending_paths(task_dir);
    let mut any = false;
    let mut alive = false;
    for p in listed.paths {
        let rd = pending::read_pending_file(&p);
        let record = match rd.record {
            Some(r) => r,
            None => continue,
        };
        let nn = record
            .get("nn")
            .map(|v| match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .unwrap_or_default();
        if !run_handoffs.iter().any(|h| same_handoff(h, &nn)) {
            continue; // another run's record
        }
        any = true;
        if pending::test_pending_active(&record, &p).active {
            alive = true;
        }
        if ev.partial_hint.is_empty() {
            let note = pending::pending_original_note(&record);
            if !note.is_empty() {
                ev.partial_hint = note;
            }
        }
        if ev.events_file.is_empty() {
            if let Some(evf) = record
                .get("events")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                ev.events_file = evf.to_string();
            }
        }
    }
    ev.engine_alive = any.then_some(alive);
    if let Some(n) = noted {
        if ev.events_file.is_empty() || noted_stream_wins(&ev.events_file, &n.events_file, bases) {
            ev.events_file = n.events_file.clone();
        }
        if ev.partial_hint.is_empty() {
            ev.partial_hint = n.partial_hint.clone();
        }
    }
    if ev.events_file.is_empty() {
        ev.events_file = newest_run_events(task_dir, run_handoffs);
    }
    if !ev.events_file.is_empty() {
        for base in bases {
            let cand = base.join(&ev.events_file);
            if run_fs::is_file(&cand) {
                if let Ok(m) = run_fs::metadata(&cand).and_then(|m| m.modified()) {
                    ev.events_mtime = Some(chrono::DateTime::<Utc>::from(m));
                }
                ev.last_event = last_event_time(&cand);
                break;
            }
        }
    }
    ev
}

/// (0.2.5 D1, F24-2 / F10-7 / F11-11) Whether the stream the run NOTED (`noted`, persisted in its
/// status record on every turn transition) replaces the one its own pending record names
/// (`pending`): when the two name different streams (by file name), the stream written LAST wins -
/// the events file with the newer modification time (paths resolved against `bases`) - and the
/// note on a tie or when EITHER time is unknown ((0.2.5 R8, F51-6 / F52-4) a noted file that cannot
/// be resolved included), since the note carries the turn transitions. A pending record that still
/// names the main stream (its rewrite failed, or a later rewrite of the record kept its old
/// `events`) therefore never hides a later continuation stream.
fn noted_stream_wins(pending: &str, noted: &str, bases: &[PathBuf]) -> bool {
    if noted.is_empty() {
        return false;
    }
    let name = |p: &str| {
        Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    };
    if name(pending) == name(noted) {
        return false;
    }
    let mtime = |p: &str| {
        bases
            .iter()
            .map(|b| b.join(p))
            .find(|c| run_fs::is_file(c))
            .and_then(|c| run_fs::metadata(c).and_then(|m| m.modified()).ok())
    };
    match (mtime(pending), mtime(noted)) {
        (Some(p), Some(n)) => n >= p,
        _ => true,
    }
}

/// The last `max_lines` lines of a console log (`""` when it cannot be read).
fn read_log_tail(path: &Path, max_lines: usize) -> String {
    let text = run_fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

/// Inputs to [`build_run_death`]: the run's status `record`, its log and task directory, the
/// snapshot `bases` to search for engine evidence, who is recording, and the observed liveness/exit
/// at this moment. Borrowed so callers pass without cloning.
struct RunDeathInputs<'a> {
    record: &'a DetachedRecord,
    log_path: &'a Path,
    task_dir: &'a Path,
    bases: &'a [PathBuf],
    /// (A1, F11-11) the stream the run named for its last turn (in memory for the background; the
    /// one persisted in its status record for a reader of a dead run).
    noted: Option<&'a NotedStream>,
    recorded_by: &'a str,
    bridge_alive: bool,
    child_exit: Option<i64>,
    now: chrono::DateTime<Utc>,
}

/// Gather the on-disk evidence of a detached run that ended abnormally and build its death record.
fn build_run_death(input: &RunDeathInputs) -> DeathRecord {
    let &RunDeathInputs {
        record,
        log_path,
        task_dir,
        bases,
        noted,
        recorded_by,
        bridge_alive,
        child_exit,
        now,
    } = input;
    let log_text = read_log_tail(log_path, 40);
    // (0.2.5 R8, F10-7) a panel names no stream of its own: the stream a member that did not end
    // normally noted on its last turn transition describes it
    let member_note = if noted.is_none() {
        member_stream_note(task_dir, bases, &record.members)
    } else {
        None
    };
    let noted = noted.or(member_note.as_ref());
    // (F11-11) the run's own handoffs: its members' numbers, and the one its stream note names
    let mut run_handoffs: Vec<String> = record
        .members
        .iter()
        .map(|m| m.handoff.clone())
        .filter(|h| !h.trim().is_empty())
        .collect();
    if let Some(n) = noted.filter(|n| !n.handoff.trim().is_empty()) {
        if !run_handoffs.iter().any(|h| same_handoff(h, &n.handoff)) {
            run_handoffs.push(n.handoff.clone());
        }
    }
    let ev = engine_evidence(task_dir, bases, noted, &run_handoffs);
    build_death_record(DeathInputs {
        recorded_by,
        now,
        started: record.started.as_deref(),
        bridge_alive,
        engine_alive: ev.engine_alive,
        child_exit,
        log_text: &log_text,
        events_file: &ev.events_file,
        events_mtime: ev.events_mtime,
        last_event: &ev.last_event,
        partial_hint: &ev.partial_hint,
    })
}

/// The task ownership lock (`.consult.lock`) the detached status writers share, taken with a short
/// bounded retry as this process's own lock record. `None` when it stayed held for the whole window
/// (the caller then proceeds without it — best-effort serialization, never a hang). A detached
/// run's terminal `done` write and a `--status`/`--wait` reader's death-record write BOTH take this
/// lock so one cannot clobber the other in the gap between its re-read and its atomic replace
/// (Muse, review-2026-10-30). A live run holds this same lock while running, so a reader can only
/// take it once the run's process is gone (the OS releases a dead owner's lock) — exactly when a
/// reader may record a death.
fn take_status_lock(task_dir: &Path) -> Option<c3_core::store::TaskLock> {
    let task = task_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let record = c3_core::store::LockRecord {
        pid: c3_core::store::bridge_pid(),
        start_time: String::new(),
        host: machine_name(),
        task,
        started: Utc::now().to_rfc3339(),
        panel: None,
    };
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match c3_core::store::take_task_lock_at(task_dir, &record) {
            Ok(Some(lock)) => return Some(lock),
            Ok(None) => {
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

/// (bridge reliability, review-2026-10-30) Whether a reader should write its death record, given the
/// record FRESHLY re-read under the task lock: only when the run has not reached `done` and carries
/// no death record yet. A late background that wrote `done`, or a death record another reader
/// already wrote, between this reader's judgement and its locked re-read is thus never overwritten.
fn reader_should_record_death(fresh: &DetachedRecord, bridge_alive: bool) -> bool {
    // (Muse, review-2026-10-30) Never record a death while the bridge process is still alive: the
    // run has not reached `done` only because it is still running, not because it died.
    fresh.state != "done" && fresh.death.is_none() && !bridge_alive
}

/// A reader that found a run dead records its death ONCE: UNDER the task lock the status writers
/// share, it re-reads the status file and writes only when the fresh record is still not `done` and
/// carries no death record yet — a late background that reached `done`, or a death record another
/// reader already wrote, is never overwritten. Returns the death record now on disk.
fn ensure_reader_death_record(
    status_path: &Path,
    log_path: &Path,
    task_dir: &Path,
    bases: &[PathBuf],
    now: chrono::DateTime<Utc>,
) -> Option<DeathRecord> {
    // Hold the task lock across the re-read AND the write, so the background cannot land its own
    // terminal `done` in the gap (it takes the same lock for that write).
    let _lock = take_status_lock(task_dir);
    let mut fresh = match read_detached_status(status_path) {
        Ok(Some(r)) => r,
        _ => return None,
    };
    let bridge_alive = {
        let pid = fresh.pid.unwrap_or(0);
        pid > 0
            && crate::liveness::proc::pid_alive(
                pid as u32,
                fresh.start_time.as_deref().unwrap_or(""),
            )
    };
    if !reader_should_record_death(&fresh, bridge_alive) {
        return fresh.death;
    }
    // (F11-11) the stream the run persisted on its last turn transition
    let persisted = fresh.stream.clone();
    let death = build_run_death(&RunDeathInputs {
        record: &fresh,
        log_path,
        task_dir,
        bases,
        noted: persisted.as_ref(),
        recorded_by: "reader",
        bridge_alive,
        child_exit: fresh.exit,
        now,
    });
    fresh.death = Some(death.clone());
    // Keep the on-disk state as-is (the judgement still reads `died` by the pid); only add the
    // record, so a reader never masks the run's own terminal write if one lands later.
    let _ = write_status(status_path, &mut fresh);
    Some(death)
}

/// Print the death block of a run under its report (`write_report`).
/// (0.4.0) `ended`: the run ended in order and failed - the block is its evidence, not a death.
fn print_death_block(d: &DeathRecord, ended: bool) {
    let elapsed = d
        .elapsed_sec
        .map(|s| format!(", elapsed {} s", fmt_num(s)))
        .unwrap_or_default();
    let exit = d
        .child_exit
        .map(|c| format!("child exit {c}"))
        .unwrap_or_else(|| "child exit unknown".into());
    if ended {
        println!("  ended with a failure{elapsed}; {exit}");
    } else {
        println!(
            "  death ({}): {} vanished{elapsed}; {exit}",
            d.recorded_by, d.vanished
        );
    }
    let le = (!d.last_event.is_empty()).then(|| format!("last engine event {}", d.last_event));
    let mt =
        (!d.events_mtime.is_empty()).then(|| format!("stream last written {}", d.events_mtime));
    let joined = [le, mt]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("; ");
    if !joined.is_empty() {
        println!("    {joined}");
    }
    if !d.partial_hint.is_empty() {
        println!("    {}", d.partial_hint);
    } else if !d.events_file.is_empty() {
        println!("    raw event stream: {}", d.events_file);
    }
    if !d.log_tail.is_empty() {
        println!(
            "    console log tail (sanitized, last {} lines):",
            d.log_tail.len()
        );
        for l in &d.log_tail {
            println!("    | {l}");
        }
    }
}

// ------------------------------------------------------------------ the query surface: -Status / -Wait / -Prune

/// A detached run of a task: its status file, id8, parsed record (or read error), and log path.
pub(super) struct RunEntry {
    pub(super) path: PathBuf,
    pub(super) id8: String,
    pub(super) record: Option<DetachedRecord>,
    error: String,
    log: PathBuf,
    when: chrono::DateTime<Utc>,
}

/// `Read-DetachedRuns`: every detached run of a task directory, newest first (by `started`, else
/// the file's last-write; then id8 ascending).
pub(super) fn read_detached_runs(task_dir: &Path) -> Vec<RunEntry> {
    let mut runs: Vec<RunEntry> = Vec::new();
    let rd = match run_fs::read_dir(task_dir) {
        Ok(rd) => rd,
        Err(_) => return runs,
    };
    for entry in rd {
        let name = entry.name.to_string_lossy().to_string();
        let id8 = match parse_status_name(&name) {
            Some(v) => v,
            None => continue,
        };
        let path = entry.path;
        let (record, error) = match read_detached_status(&path) {
            Ok(r) => (r, String::new()),
            Err(e) => (None, e),
        };
        let when = record
            .as_ref()
            .and_then(|r| r.started.as_deref())
            .and_then(parse_when)
            .map(|d| d.with_timezone(&Utc))
            .or_else(|| {
                run_fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .map(chrono::DateTime::<Utc>::from)
            })
            .unwrap_or_else(|| chrono::DateTime::<Utc>::from(std::time::UNIX_EPOCH));
        let log = task_dir.join(format!(".consult.detached-{id8}.log"));
        runs.push(RunEntry {
            path,
            id8,
            record,
            error,
            log,
            when,
        });
    }
    runs.sort_by(|a, b| b.when.cmp(&a.when).then(a.id8.cmp(&b.id8)));
    runs
}

/// (0.2.5, S1) Whether a detached consultation of the task directory is still live by its status
/// records (the hook phrase's "running" class: running, elsewhere or starting). Read-only.
pub fn has_live_detached_run(task_dir: &Path) -> bool {
    let now = Utc::now();
    read_detached_runs(task_dir).iter().any(|run| {
        matches!(
            judge(run, now).state.as_str(),
            "running" | "elsewhere" | "starting"
        )
    })
}

/// (0.2.5, S2 F36-6) [`has_live_detached_run`] failing closed, for the move of the project folder:
/// a status record that cannot be read counts as a run that may be live.
pub fn detached_run_may_be_live(task_dir: &Path) -> bool {
    let now = Utc::now();
    read_detached_runs(task_dir).iter().any(|run| {
        matches!(
            judge(run, now).state.as_str(),
            "running" | "elsewhere" | "starting" | "unreadable"
        )
    })
}

/// (0.4.0) Write that a run was cancelled: final, its unfinished members `cancelled`. Its process
/// `ended` is gone; a final record that appeared meanwhile stays. `left` is what could not be
/// released. `Ok(false)`: another process has reported since, nothing was written.
pub(super) fn record_cancelled(
    task_dir: &Path,
    path: &Path,
    ended: Option<i64>,
    left: &[String],
) -> Result<bool, String> {
    let _lock = take_status_lock(task_dir).ok_or("the task is locked by another run")?;
    let mut rec = read_detached_status(path)?.ok_or("it is gone")?;
    let owed = super::cancel::owes(&rec);
    if left.is_empty() {
        for m in &mut rec.members {
            if let Some((said, _)) = m.outcome.split_once(super::cancel::NOT_RELEASED) {
                m.outcome = said.to_string();
            }
        }
    }
    if rec.state == "done" {
        // cancelled before, or a panel that ended after a member was: only what is left changes
        if owed {
            if rec.cancelled.is_some() {
                rec.not_released = left.to_vec();
                if left.is_empty() {
                    rec.summary = format!("{TOOL}: {}", super::cancel::CANCELLED);
                }
            }
            write_status_retry(path, &mut rec)?;
        }
        return Ok(true);
    }
    if rec.pid.is_some() && rec.pid != ended {
        return Ok(false);
    }
    rec.cancelled = Some(iso_now());
    rec.not_released = left.to_vec();
    rec.args = None;
    for m in &mut rec.members {
        if matches!(m.state.as_str(), "pending" | "running") {
            m.state = "cancelled".into();
            m.outcome = super::cancel::CANCELLED.into();
        }
    }
    let line = if left.is_empty() {
        format!("{TOOL}: {}", super::cancel::CANCELLED)
    } else {
        format!("{TOOL}: stopped by the operator, not cancelled in full")
    };
    complete_record(&mut rec, 1, &line);
    write_status_retry(path, &mut rec).map(|_| true)
}

/// (0.4.0) What a member of a live run is doing, for the report: `running` means that its engine turn
/// runs. Before that its recovery record names the phase.
fn shown_state(task_dir: &Path, live: bool, single: bool, m: &DetachedMember) -> String {
    if !live || c3_core::spelling::plugin() {
        return m.state.clone();
    }
    if m.state != "running" {
        return if single && m.state == "pending" {
            "preparing: provider check".into()
        } else {
            m.state.clone()
        };
    }
    let nn = m.handoff.parse::<u32>().unwrap_or(0);
    let record = run_fs::read(task_dir.join(format!(".consult.pending-{nn:02}.json")))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let text = |k: &str| {
        record
            .as_ref()
            .and_then(|r| r.get(k))
            .and_then(|v| v.as_str())
            .unwrap_or("")
    };
    match (text("state"), text("phase")) {
        ("reserved", "") => "preparing: provider check".into(),
        ("reserved", phase) => format!("preparing: {phase}"),
        ("launching", _) => "preparing: the reviewer is being started".into(),
        _ => m.state.clone(),
    }
}

/// The id8 of a `.consult.detached-<id8>.status.json` file name (else `None`).
fn parse_status_name(name: &str) -> Option<String> {
    let rest = name.strip_prefix(".consult.detached-")?;
    let id8 = rest.strip_suffix(".status.json")?;
    if !id8.is_empty() && id8.chars().all(|c| c.is_ascii_alphanumeric()) {
        Some(id8.to_lowercase())
    } else {
        None
    }
}

pub(super) fn judge(run: &RunEntry, now: chrono::DateTime<Utc>) -> Judgement {
    judgement(run.record.as_ref(), &run.error, now, &machine_name())
}

/// A `-Status` / `-Wait` query. Reads status files only (`-Prune` deletes old ones); no lock, no
/// roster, no launcher. Returns the exit code (0/1/2/3/4).
pub fn query(o: &Options) -> i32 {
    if o.detach {
        return status_query_refusal(
            "-Detach does not go with -Status or -Wait: -Detach starts a consultation, -Status and -Wait look at detached ones.",
        );
    }
    // Only the query options are allowed (`codex-consult.ps1:1103`). Which ones were "given" is
    // known from the *_given flags and the non-empty run fields (the shim forwards only bound
    // parameters for a query).
    let mut extra: Vec<&str> = Vec::new();
    if !o.mode.is_empty() {
        extra.push("Mode");
    }
    if !o.thread.is_empty() {
        extra.push("Thread");
    }
    if !o.brief.is_empty() {
        extra.push("Brief");
    }
    if !o.prompt.is_empty() {
        extra.push("Prompt");
    }
    if !o.provider.is_empty() {
        extra.push("Provider");
    }
    if !o.model.is_empty() {
        extra.push("Model");
    }
    if !o.purpose.is_empty() {
        extra.push("Purpose");
    }
    if o.panel || o.panel_all {
        extra.push("Panel");
    }
    if !o.engine.is_empty() {
        extra.push("Engine");
    }
    if !extra.is_empty() {
        extra.sort_unstable();
        return status_query_refusal(&format!(
            "-Status and -Wait take only -Task, -CollabDir, -Id, -Prune (with -Status) and -WaitTimeoutSec (with -Wait); not -{}.",
            extra.join(", -")
        ));
    }
    if o.prune && o.wait {
        return status_query_refusal(
            "-Prune goes with -Status, not with -Wait (-Status -Prune is the one form that writes: it deletes old files).",
        );
    }
    if o.wait_timeout_sec_given {
        if !o.wait {
            return status_query_refusal("-WaitTimeoutSec goes with -Wait.");
        }
        if o.wait_timeout_sec <= 0 {
            return status_query_refusal(&format!(
                "-WaitTimeoutSec must be greater than 0 (got {}); leave it out for the run's own budget.",
                o.wait_timeout_sec
            ));
        }
    }
    if o.task.is_empty() || !c3_core::task_slug::is_slug(&o.task) {
        return status_query_refusal(
            "-Task must be a slug (letters, digits, dot, dash, underscore).",
        );
    }
    let want = o.id.trim().to_lowercase();
    if o.id_given && !is_id_prefix(&want) {
        return status_query_refusal(&format!(
            "-Id takes a detach id or its beginning (hexadecimal, as -Detach printed it); got '{}'.",
            o.id
        ));
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = providers::resolve_repo_root(&cwd);
    let collab_root = providers::resolve_collab_root(&repo_root, &o.collab_dir);
    // -CollabDir given but missing: the id of a detached run goes with -Id (a bare positional id
    // binds to -CollabDir).
    if o.collab_dir != ".collab" && !collab_root.is_dir() {
        return status_query_refusal(&format!(
            "-CollabDir '{}' does not exist ({}); the id of a detached run goes with -Id (-Status -Id <id8>).",
            o.collab_dir,
            collab_root.display()
        ));
    }
    let task_dir = collab_root.join(&o.task);
    let hold = || crate::state_dir::hold_task(&collab_root, &o.task, &["handoffs"]);
    let mut held = hold();

    let select = |want: &str| -> Vec<RunEntry> {
        let w8: String = {
            let mut s = want.replace('-', "");
            if s.len() > 8 {
                s.truncate(8);
            }
            s
        };
        read_detached_runs(&task_dir)
            .into_iter()
            .filter(|r| {
                if want.is_empty() {
                    return true;
                }
                if !r.id8.starts_with(&w8) {
                    return false;
                }
                if want.len() > 8 {
                    return r
                        .record
                        .as_ref()
                        .map(|rec| rec.id.to_lowercase().starts_with(want))
                        .unwrap_or(false);
                }
                true
            })
            .collect()
    };

    let mut runs = select(&want);
    if !want.is_empty() {
        if runs.is_empty() {
            let all = read_detached_runs(&task_dir);
            let known: Vec<String> = all.iter().map(|r| r.id8.clone()).collect();
            return status_query_refusal(&format!(
                "no detached run of task '{}' has an id starting with '{want}' ({}).",
                o.task,
                if known.is_empty() {
                    "it has none".to_string()
                } else {
                    format!("its detached runs: {}", known.join(", "))
                }
            ));
        }
        if runs.len() > 1 {
            return status_query_refusal(&format!(
                "-Id '{want}' matches {} detached runs of task '{}': {}; give more of the id.",
                runs.len(),
                o.task,
                runs.iter()
                    .map(|r| r.id8.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    if o.prune {
        prune(&runs, &repo_root);
        runs = select(&want);
    }

    let mut timed_out = false;
    let mut wait_limit = 0i64;
    let mut limit_text = String::new();
    if o.wait {
        let is_open = |r: &RunEntry| {
            matches!(
                judge(r, Utc::now()).state.as_str(),
                "running" | "starting" | "elsewhere"
            )
        };
        let waiting_ids: Vec<String> = runs
            .iter()
            .filter(|r| is_open(r))
            .map(|r| r.id8.clone())
            .collect();
        if !waiting_ids.is_empty() {
            if o.wait_timeout_sec > 0 {
                wait_limit = o.wait_timeout_sec;
                limit_text = "-WaitTimeoutSec".into();
            } else {
                wait_limit = runs
                    .iter()
                    .filter(|r| waiting_ids.contains(&r.id8))
                    .map(|r| r.record.as_ref().map(|x| x.budget_sec).unwrap_or(0))
                    .max()
                    .unwrap_or(0);
                if wait_limit <= 0 {
                    wait_limit = 3600;
                }
                limit_text = format!(
                    "the budget of the run{}",
                    if waiting_ids.len() > 1 { "s" } else { "" }
                );
            }
            println!(
                "{TOOL}: waiting for {} detached run{} of task '{}' ({}) - up to {wait_limit} s ({limit_text}), checking every 2 s",
                waiting_ids.len(),
                if waiting_ids.len() != 1 { "s" } else { "" },
                o.task,
                waiting_ids.join(", ")
            );
            let watch = Instant::now();
            loop {
                runs = select(&want);
                if let Some(gone) = waiting_ids
                    .iter()
                    .find(|w| !runs.iter().any(|r| r.id8 == **w))
                {
                    println!(
                        "{TOOL}: the record of run {gone} is not in {} any more; stopped waiting, the run was not touched.",
                        task_dir.display()
                    );
                    return 1;
                }
                let still: Vec<&RunEntry> = runs
                    .iter()
                    .filter(|r| waiting_ids.contains(&r.id8) && is_open(r))
                    .collect();
                if still.is_empty() {
                    break;
                }
                let left = wait_limit as f64 - watch.elapsed().as_secs_f64();
                if left <= 0.0 {
                    timed_out = true;
                    break;
                }
                let ms = (left * 1000.0).clamp(100.0, 2000.0) as u64;
                let pause = std::time::Duration::from_millis(ms);
                held = match crate::state_dir::pause_held(held, &hold, &[&task_dir], pause) {
                    Ok(h) => h,
                    Err(why) => {
                        println!("{TOOL}: {why}.");
                        return 1;
                    }
                };
            }
        }
    }

    if runs.is_empty() {
        println!(
            "{TOOL}: no detached consultation in task '{}' ({}).",
            o.task,
            task_dir.display()
        );
        return 0;
    }
    let now = Utc::now();
    // (bridge reliability) Record the death of any run judged dead whose background was killed and
    // never wrote one, then re-read so the report prints what is now on disk. Written once per run.
    let bases = vec![task_dir.clone(), repo_root.clone(), collab_root.clone()];
    for run in runs.iter_mut() {
        if run.record.is_some() && judge(run, now).state == "died" {
            ensure_reader_death_record(&run.path, &run.log, &task_dir, &bases, now);
            if let Ok(r) = read_detached_status(&run.path) {
                run.record = r;
            }
        }
    }
    write_report(&runs, now);
    if timed_out {
        println!();
        println!(
            "{TOOL}: still running after {wait_limit} s ({limit_text}); the run was not touched - -Wait again, or -Status later."
        );
        return 3;
    }
    // The worst state decides: 2 running > 1 failed/died > 0 all done and usable.
    // (0.4.0) a missing required reviewer (5) ranks above a failure, a running run above both
    let rank = |e: i32| match e {
        0 => 0,
        1 => 1,
        5 => 2,
        _ => 3,
    };
    runs.iter()
        .map(|r| judge(r, now).exit)
        .max_by_key(|e| rank(*e))
        .unwrap_or(0)
}

/// `-Status -Prune` (D6): delete the files of done/died/never-started/unreadable runs last written
/// more than 7 days ago.
/// (0.4.0) Whatever its age, a run that ended gives up what it still owns ([`super::release`]); its
/// recovery records stay for the next run of the task.
fn prune(runs: &[RunEntry], repo: &Path) {
    let now = Utc::now();
    for run in runs {
        let j = judge(run, now);
        let mut whole = true;
        if let (true, Some(rec)) = (j.state == "died" || j.state == "done", run.record.as_ref()) {
            let dir = run.path.parent().unwrap_or(Path::new("."));
            let say = |line: &str| println!("{TOOL}: detached {}: {line}", run.id8);
            let mut left = Vec::new();
            let records = super::cancel::records_of(dir, rec).unwrap_or_else(|why| {
                left.push(why.clone());
                say(&why);
                Vec::new()
            });
            for path in records {
                match super::release::release(repo, dir, &path, By::Prune) {
                    Release::Released(lines) => lines.iter().for_each(|l| say(l)),
                    Release::Nothing => {}
                    Release::Kept(why) => {
                        why.iter().for_each(|l| say(l));
                        left.extend(why);
                    }
                }
            }
            whole = left.is_empty();
            if super::cancel::owes(rec) {
                if let Err(why) = record_cancelled(dir, &run.path, rec.pid, &left) {
                    whole = false;
                    say(&format!("the status record could not be written: {why}"));
                }
            }
        }
        // the record of a run that still owns something is what a later prune finds it by
        if !whole {
            continue;
        }
        if !["done", "died", "never-started", "unreadable"].contains(&j.state.as_str()) {
            continue;
        }
        let last: Option<chrono::DateTime<Utc>> = if j.state == "unreadable" {
            run_fs::metadata(&run.path)
                .and_then(|m| m.modified())
                .ok()
                .map(chrono::DateTime::<Utc>::from)
        } else {
            let rec = run.record.as_ref();
            ["finished", "updated", "started"].iter().find_map(|f| {
                rec.and_then(|r| match *f {
                    "finished" => r.finished.as_deref(),
                    "updated" => r.updated.as_deref(),
                    _ => r.started.as_deref(),
                })
                .and_then(parse_when)
                .map(|d| d.with_timezone(&Utc))
            })
        };
        let last = match last {
            Some(l) if (now - l).num_seconds() as f64 / 86400.0 >= PRUNE_DAYS as f64 => l,
            _ => continue,
        };
        // (F07-2) a never-started run stays if its log was written within the window (a late
        // background may have started).
        if j.state == "never-started" && run_fs::is_file(&run.log) {
            if let Some(log_last) = run_fs::metadata(&run.log)
                .and_then(|m| m.modified())
                .ok()
                .map(chrono::DateTime::<Utc>::from)
            {
                if (now - log_last).num_seconds() as f64 / 86400.0 < PRUNE_DAYS as f64 {
                    continue;
                }
            }
        }
        let prompt = run
            .path
            .parent()
            .map(|d| d.join(format!(".consult.detached-{}.prompt.txt", run.id8)))
            .unwrap_or_default();
        let mut errs: Vec<String> = Vec::new();
        for f in [&run.path, &run.log, &prompt] {
            let e = remove_file(f);
            if !e.is_empty() {
                errs.push(e);
            }
        }
        if !errs.is_empty() {
            println!(
                "{TOOL}: could not prune detached {}: {}",
                run.id8,
                errs.join("; ")
            );
        } else {
            println!(
                "pruned     : detached {} ({}, last written {}): its status file and log were removed",
                run.id8,
                j.state,
                last.with_timezone(&chrono::Local)
                    .format("%Y-%m-%dT%H:%M:%S%:z")
            );
        }
    }
}

fn status_query_refusal(message: &str) -> i32 {
    eprintln!("{TOOL}: {}", crate::consult::flags::flags(message));
    4
}

pub(super) fn is_id_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 36 {
        return false;
    }
    if !b[0].is_ascii_hexdigit() {
        return false;
    }
    b[1..].iter().all(|&c| c.is_ascii_hexdigit() || c == b'-')
}

/// `Write-DetachedReport`: per run its state, one line per member, and (done) the summary block.
fn write_report(runs: &[RunEntry], now: chrono::DateTime<Utc>) {
    let mut first = true;
    for run in runs {
        if !first {
            println!();
        }
        first = false;
        let j = judge(run, now);
        let rec = match &run.record {
            Some(r) => r,
            None => {
                println!("detached {}: {}", run.id8, j.text);
                let file_age = run_fs::metadata(&run.path)
                    .and_then(|m| m.modified())
                    .ok()
                    .map(|t| {
                        (now - chrono::DateTime::<Utc>::from(t)).num_seconds() as f64 / 86400.0
                    });
                if file_age.map(|d| d >= PRUNE_DAYS as f64).unwrap_or(false) {
                    let age = file_age.unwrap() * 86400.0;
                    println!(
                        "  -Status -Prune removes it (last written {} ago)",
                        super::detached::format_span(age)
                    );
                } else {
                    println!(
                        "  -Status -Prune removes it {PRUNE_DAYS} days after its last write; to remove it now: Remove-Item -LiteralPath '{}', '{}' (the log may say what happened)",
                        run.path.display(),
                        run.log.display()
                    );
                }
                continue;
            }
        };
        let mut what = if rec.kind == "panel" {
            "review panel".to_string()
        } else {
            "single run".to_string()
        };
        if !rec.purpose.is_empty() {
            what.push_str(&format!(", purpose {}", rec.purpose));
        }
        if !rec.reply_name.is_empty() {
            what.push_str(&format!(", reply name {}", rec.reply_name));
        }
        println!("detached {} ({what}): {}", run.id8, j.text);
        let pid_text = match rec.pid {
            Some(p) if p > 0 => format!("pid {p} on {}", rec.host),
            _ => format!("no background pid yet (host {})", rec.host),
        };
        let wall_text = if j.state == "done" {
            rec.wall_seconds
                .map(|w| format!("; wall {} s", fmt_num(w)))
                .unwrap_or_default()
        } else {
            String::new()
        };
        println!(
            "  detach id {}, started {}, {pid_text}; budget {} s{wall_text}",
            rec.id,
            rec.started.as_deref().unwrap_or(""),
            rec.budget_sec
        );
        for m in &rec.members {
            let mut outcome = m.outcome.clone();
            let prefix = format!("{}: ", m.state);
            if let Some(rest) = outcome.strip_prefix(&prefix) {
                outcome = rest.to_string();
            }
            if outcome == m.state {
                outcome = String::new();
            }
            let dir = run.path.parent().unwrap_or(Path::new("."));
            let shown = shown_state(dir, j.state == "running", rec.kind != "panel", m);
            let mut details: Vec<String> = Vec::new();
            if let Some(n) = m.n {
                details.push(format!("n={n}"));
            }
            if !m.handoff.is_empty() {
                details.push(format!("handoff {}", m.handoff));
            }
            if let Some(w) = m.wall_seconds {
                details.push(format!("{} s", fmt_num(w)));
            }
            println!(
                "  #{} {} - {}{}{}",
                m.position,
                m.lineage,
                shown,
                if outcome.is_empty() {
                    String::new()
                } else {
                    format!(": {outcome}")
                },
                if details.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", details.join(", "))
                }
            );
        }
        let log = if rec.log.is_empty() {
            run.log.to_string_lossy().to_string()
        } else {
            rec.log.clone()
        };
        println!("  log: {log}");
        if let Some(d) = &rec.death {
            let ended = j.state == "done" && !c3_core::spelling::plugin();
            print_death_block(d, ended);
        }
        if j.state == "done" && !rec.summary.is_empty() {
            println!();
            for l in rec.summary.split('\n') {
                println!("{l}");
            }
        }
    }
}

/// A number as the plugin prints it (`3.2`, `2`), dropping a trailing `.0`.
fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < f64::EPSILON {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v}");
        s
    }
}

// ------------------------------------------------------------------ the hook phrase (Get-DetachedPhrase)

/// (0.2.16, W1-8) A task folder's name as the hook phrase prints it: the name when it is a task id
/// (`c3_core::task_slug::is_slug`, the rule `--task` is validated by), else `<invalid name>` - a
/// committed folder named with a line break or other text never reaches a host's context.
fn phrase_task_name(name: &str) -> String {
    if c3_core::task_slug::is_slug(name) {
        name.to_string()
    } else {
        "<invalid name>".to_string()
    }
}

/// `Get-DetachedPhrase`: the SessionStart hook's one phrase over every task of the collab root.
pub fn detached_phrase(
    collab_root: &Path,
    now: chrono::DateTime<Utc>,
    finished_hours: i64,
) -> String {
    if !collab_root.is_dir() {
        return String::new();
    }
    let mut counts = [0i64; 3]; // running, finished, died
    let mut tasks: [Vec<String>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let dirs = match std::fs::read_dir(collab_root) {
        Ok(d) => d,
        Err(_) => return String::new(),
    };
    for entry in dirs.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        // (0.2.16, W1-8) the folder name is repository text and the phrase goes into every host's
        // SessionStart context: only a name of the task-id character set is printed as it is
        let task = phrase_task_name(&entry.file_name().to_string_lossy());
        for run in read_detached_runs(&entry.path()) {
            let j = judge(&run, now);
            let cat = match j.state.as_str() {
                "running" | "elsewhere" | "starting" => 0,
                "died" | "never-started" | "unreadable" => 2,
                "done" => {
                    let fin = run
                        .record
                        .as_ref()
                        .and_then(|r| r.finished.as_deref())
                        .and_then(parse_when)
                        .map(|d| d.with_timezone(&Utc));
                    match fin {
                        Some(f) if (now - f).num_seconds() < finished_hours * 3600 => 1,
                        _ => continue,
                    }
                }
                _ => continue,
            };
            counts[cat] += 1;
            if !tasks[cat].contains(&task) {
                tasks[cat].push(task.clone());
            }
        }
    }
    let names = ["running", "finished", "died"];
    let mut parts: Vec<(usize, String)> = Vec::new();
    for cat in 0..3 {
        if counts[cat] == 0 {
            continue;
        }
        let t = &tasks[cat];
        let mut shown = t.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        if t.len() > 3 {
            shown.push_str(", ...");
        }
        let word = if t.len() == 1 { "task" } else { "tasks" };
        parts.push((cat, format!("{} ({word} {shown})", names[cat])));
    }
    if parts.is_empty() {
        return String::new();
    }
    let total: i64 = counts.iter().sum();
    if parts.len() == 1 {
        let (_, p) = &parts[0];
        return format!(
            "; {total} detached consultation{} {p}",
            if total != 1 { "s" } else { "" }
        );
    }
    let with_counts: Vec<String> = parts
        .iter()
        .map(|(cat, p)| format!("{} {p}", counts[*cat]))
        .collect();
    format!("; detached consultations: {}", with_counts.join(", "))
}

/// `Format-DetachedListLine`: the `findings --list` line for a not-done run of a task ('' for a
/// done one). Reads the task's status files.
pub fn list_lines(task_dir: &Path, task: &str, now: chrono::DateTime<Utc>) -> Vec<String> {
    read_detached_runs(task_dir)
        .into_iter()
        .filter_map(|run| {
            let line = super::detached::list_line(
                run.record.as_ref(),
                &run.error,
                &run.id8,
                task,
                now,
                &machine_name(),
            );
            if line.is_empty() {
                None
            } else {
                Some(line)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // (0.2.16, W1-8) The SessionStart phrase names a task folder only when its name is a task id;
    // any other folder name (a space, a non-ASCII letter, a line break on POSIX) is printed as
    // `<invalid name>`, so repository text never reaches a host's context.
    #[test]
    fn the_hook_phrase_prints_only_task_id_names() {
        let root = std::env::temp_dir().join(format!(
            "c3-phrase-names-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let mut names = vec!["good-task.1", "bad name", "\u{e9}vil", "-dash"];
        if cfg!(unix) {
            names.push("two\nc3: injected line");
        }
        for name in &names {
            let d = root.join(name);
            std::fs::create_dir_all(&d).unwrap();
            // an unreadable status file: the run counts as died
            std::fs::write(d.join(".consult.detached-0123abcd.status.json"), "not json").unwrap();
        }
        let p = detached_phrase(&root, Utc::now(), 24);
        assert!(p.contains("good-task.1"), "{p}");
        assert!(p.contains("<invalid name>"), "{p}");
        for bad in ["bad name", "\u{e9}vil", "-dash", "injected", "\n"] {
            assert!(!p.contains(bad), "{bad:?} in {p:?}");
        }
        assert_eq!(phrase_task_name("t_1-x.y"), "t_1-x.y");
        assert_eq!(phrase_task_name(""), "<invalid name>");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A background that reported while `--cancel` was at work is not written off: it is named.
    #[test]
    fn a_cancel_does_not_overwrite_a_background_that_reported() {
        let dir = std::env::temp_dir().join(format!("c3-cancel-race-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".consult.detached-0123abcd.status.json");
        let mut rec = DetachedRecord {
            id: "0123abcd-0000-4000-8000-000000000000".into(),
            state: "running".into(),
            pid: Some(4242),
            ..Default::default()
        };
        write_status(&path, &mut rec).unwrap();
        assert_eq!(record_cancelled(&dir, &path, None, &[]), Ok(false));
        let state = || read_detached_status(&path).unwrap().unwrap().state;
        assert_eq!(state(), "running");
        assert_eq!(record_cancelled(&dir, &path, Some(4242), &[]), Ok(true));
        assert_eq!(state(), "done");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detach_args_round_trip_json() {
        let mut o = Options {
            task: "t".into(),
            collab_dir: ".collab".into(),
            prompt: "the ask".into(),
            reply_name: "sd".into(),
            format_retry: 1,
            continue_sec: -1,
            ..Default::default()
        };
        o.artifacts = vec!["C:/a b/x.bin".into(), "y\"z".into()];
        let a = DetachArgs::from_options(&o, "C:/repo/.collab", "C:/repo/.collab/t/p.txt", true);
        // an inline prompt goes to the file; the wire carries the file, not the text.
        assert!(a.prompt.is_empty());
        assert_eq!(a.prompt_file, "C:/repo/.collab/t/p.txt");
        let wire = serde_json::to_string(&a).unwrap();
        assert!(!wire.contains("the ask"));
        let back: DetachArgs = serde_json::from_str(&wire).unwrap();
        assert!(back.arena);
        let o2 = back.into_options("t");
        assert_eq!(o2.reply_name, "sd");
        assert_eq!(o2.artifacts.len(), 2);
        assert_eq!(o2.collab_dir, "C:/repo/.collab");
    }

    // The background is the run its starter asked for: it once always ran with telemetry off.
    #[test]
    fn the_background_takes_over_the_telemetry_switch() {
        for telemetry in [None, Some(true), Some(false)] {
            let o = Options {
                task: "t".into(),
                telemetry,
                ..Default::default()
            };
            let a = DetachArgs::from_options(&o, "C:/repo/.collab", "", false);
            let wire = serde_json::to_string(&a).unwrap();
            let back: DetachArgs = serde_json::from_str(&wire).unwrap();
            assert!(!back.arena);
            assert_eq!(back.into_options("t").telemetry, telemetry);
        }
        // a status file of an older build says nothing of either
        let old: DetachArgs = serde_json::from_str("{}").unwrap();
        assert!(!old.arena);
        assert_eq!(old.into_options("t").telemetry, None);
    }

    #[test]
    fn single_run_budget_default() {
        // timeout 900, continuation 900, repair on -> guard 2280, budget 2400.
        assert_eq!(single_run_budget(900, 900, true, false), 2400);
    }

    #[test]
    fn guid_and_id_prefix() {
        assert!(is_guid("abcdef12-3456-4000-8000-000000000000"));
        assert!(!is_guid("abcdef12"));
        assert!(is_id_prefix("abcd"));
        assert!(is_id_prefix("abcd1234-0000"));
        assert!(!is_id_prefix("xyz!"));
    }

    #[test]
    fn status_name_parse() {
        assert_eq!(
            parse_status_name(".consult.detached-abcd1234.status.json").as_deref(),
            Some("abcd1234")
        );
        assert!(parse_status_name(".consult.detached-abcd1234.log").is_none());
        assert!(parse_status_name("sessions.json").is_none());
    }

    // (A1) a run that failed in a read-insist re-ask: the commit removed its pending record and the
    // re-ask wrote none, so the death record's engine fields come from the stream the run noted.
    #[test]
    fn the_death_record_falls_back_to_the_stream_the_run_noted() {
        let dir = std::env::temp_dir().join(format!("c3-noted-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("handoffs")).unwrap();
        let events = dir
            .join("handoffs")
            .join("01-grok-reply.read-insist-1.events.jsonl");
        std::fs::write(
            &events,
            "{\"type\":\"tool_call\",\"ts\":\"2026-11-15T10:00:00Z\"}\n{\"type\":\"text\",\"ts\":\"2026-11-15T10:09:58Z\"}\n",
        )
        .unwrap();
        let bases = vec![dir.clone()];
        // no pending record and nothing noted: the four fields stay empty (the old behaviour).
        let bare = engine_evidence(&dir, &bases, None, &[]);
        assert!(bare.events_file.is_empty() && bare.partial_hint.is_empty());
        assert!(bare.engine_alive.is_none());
        let noted = NotedStream {
            events_file: events.to_string_lossy().to_string(),
            partial_hint: "the raw event stream of the turn that ended it is at x".into(),
            ..Default::default()
        };
        let ev = engine_evidence(&dir, &bases, Some(&noted), &[]);
        assert_eq!(ev.events_file, noted.events_file);
        assert_eq!(ev.last_event, "2026-11-15T10:09:58Z");
        assert!(ev.events_mtime.is_some());
        assert_eq!(ev.partial_hint, noted.partial_hint);
        // the background's death record carries them.
        let id = "abcdef12-0000-0000-0000-00000000aaaa";
        let paths = detached_paths(&dir, id);
        let rec = DetachedRecord {
            id: id.into(),
            id8: paths.id8.clone(),
            state: "done".into(),
            started: Some((Utc::now() - chrono::Duration::seconds(30)).to_rfc3339()),
            ..Default::default()
        };
        let d = build_run_death(&RunDeathInputs {
            record: &rec,
            log_path: &paths.log,
            task_dir: &dir,
            bases: &bases,
            noted: Some(&noted),
            recorded_by: "background",
            bridge_alive: true,
            child_exit: Some(1),
            now: Utc::now(),
        });
        assert_eq!(d.events_file, noted.events_file);
        assert_eq!(d.last_event, "2026-11-15T10:09:58Z");
        assert!(!d.events_mtime.is_empty());
        assert_eq!(d.partial_hint, noted.partial_hint);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (0.2.5 R8, F51-6 / F52-4) the note wins whenever the two times cannot be compared: the noted
    // stream does not resolve while the pending one does, or both carry the same time.
    #[test]
    fn the_note_wins_when_the_stream_times_cannot_be_compared() {
        let dir = std::env::temp_dir().join(format!("c3-tie-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("handoffs")).unwrap();
        let bases = vec![dir.clone()];
        let main = "handoffs/03-codex-me.events.jsonl";
        let cont = "handoffs/03-codex-me.continue.events.jsonl";
        std::fs::write(dir.join(main), "{}\n").unwrap();
        // the noted continuation cannot be resolved under the bases: the note wins
        assert!(noted_stream_wins(
            main,
            "elsewhere/03-codex-me.continue.events.jsonl",
            &bases
        ));
        // both resolve with the same modification time: the note wins
        std::fs::write(dir.join(cont), "{}\n").unwrap();
        let t = std::fs::metadata(dir.join(main))
            .unwrap()
            .modified()
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(dir.join(cont))
            .unwrap()
            .set_modified(t)
            .unwrap();
        assert!(noted_stream_wins(main, cont, &bases));
        // a strictly older noted stream loses
        std::fs::File::options()
            .write(true)
            .open(dir.join(cont))
            .unwrap()
            .set_modified(t - std::time::Duration::from_secs(60))
            .unwrap();
        assert!(!noted_stream_wins(main, cont, &bases));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (0.2.5 R8, F10-7) a panel member notes its stream on every turn transition, keyed by its
    // handoff number: a member that died in a later turn describes the panel's death record by its
    // own stream; a member that ended normally removed its note.
    #[test]
    fn a_panel_death_record_takes_the_stream_its_dead_member_noted() {
        let dir = std::env::temp_dir().join(format!("c3-member-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("handoffs")).unwrap();
        let bases = vec![dir.clone()];
        let cont = dir
            .join("handoffs")
            .join("04-grok-me.continue.events.jsonl");
        std::fs::write(&cont, "{\"ts\":\"2026-11-15T10:05:00Z\"}\n").unwrap();
        let note = |h: &str, ev: &Path| NotedStream {
            handoff: h.into(),
            turn: "continuation".into(),
            events_file: ev.to_string_lossy().to_string(),
            ..Default::default()
        };
        // member 03 ended normally (noted, then dropped); member 04 died in its continuation
        note_member_stream(
            &dir,
            &note("03", &dir.join("handoffs").join("03-codex-me.events.jsonl")),
        );
        drop_member_stream(&dir, "03");
        note_member_stream(
            &dir,
            &note("04", &dir.join("handoffs").join("04-grok-me.events.jsonl")),
        );
        note_member_stream(&dir, &note("04", &cont));
        assert!(!member_stream_path(&dir, "03").exists());
        let id = "abcdef12-0000-0000-0000-00000000bbbb";
        let paths = detached_paths(&dir, id);
        let member = |h: &str| DetachedMember {
            handoff: h.into(),
            ..Default::default()
        };
        let rec = DetachedRecord {
            id: id.into(),
            id8: paths.id8.clone(),
            kind: "panel".into(),
            state: "running".into(),
            members: vec![member("03"), member("04")],
            started: Some((Utc::now() - chrono::Duration::seconds(30)).to_rfc3339()),
            ..Default::default()
        };
        let d = build_run_death(&RunDeathInputs {
            record: &rec,
            log_path: &paths.log,
            task_dir: &dir,
            bases: &bases,
            noted: None,
            recorded_by: "reader",
            bridge_alive: false,
            child_exit: None,
            now: Utc::now(),
        });
        assert_eq!(d.events_file, cont.to_string_lossy());
        assert_eq!(d.last_event, "2026-11-15T10:05:00Z");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (0.2.5 D1, F24-2, the reviewer's Verify) the run's own pending record still names the MAIN
    // stream while its status note names the continuation written after it: the death record takes
    // the stream written last - the continuation; and when the pending record names the newer
    // stream, it keeps it. The same file named both ways is no conflict.
    #[test]
    fn the_death_record_prefers_the_newest_stream_of_its_own_run() {
        let dir = std::env::temp_dir().join(format!("c3-newest-{}", uuid::Uuid::new_v4().simple()));
        let h = dir.join("handoffs");
        std::fs::create_dir_all(&h).unwrap();
        let bases = vec![dir.clone()];
        std::fs::write(
            h.join("03-codex-me.events.jsonl"),
            "{\"ts\":\"2026-11-15T10:00:00Z\"}\n",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let cont = h.join("03-codex-me.continue.events.jsonl");
        std::fs::write(&cont, "{\"ts\":\"2026-11-15T10:05:00Z\"}\n").unwrap();
        std::fs::write(
            dir.join(".consult.pending-03.json"),
            r#"{"state":"running","nn":"03","events":"handoffs/03-codex-me.events.jsonl"}"#,
        )
        .unwrap();
        let noted = NotedStream {
            handoff: "03".into(),
            turn: "continuation".into(),
            events_file: cont.to_string_lossy().to_string(),
            ..Default::default()
        };
        let ev = engine_evidence(&dir, &bases, Some(&noted), &["03".to_string()]);
        assert_eq!(ev.events_file, noted.events_file);
        assert_eq!(ev.last_event, "2026-11-15T10:05:00Z");
        // the reverse: the pending record names the newer stream, the note the older one
        std::fs::write(
            dir.join(".consult.pending-03.json"),
            r#"{"state":"running","nn":"03","events":"handoffs/03-codex-me.continue.events.jsonl"}"#,
        )
        .unwrap();
        let old_note = NotedStream {
            events_file: h
                .join("03-codex-me.events.jsonl")
                .to_string_lossy()
                .to_string(),
            ..noted.clone()
        };
        let ev = engine_evidence(&dir, &bases, Some(&old_note), &["03".to_string()]);
        assert_eq!(ev.events_file, "handoffs/03-codex-me.continue.events.jsonl");
        // one file named both ways (relative and absolute): the pending record's form stays
        let same = NotedStream {
            events_file: cont.to_string_lossy().to_string(),
            ..noted
        };
        let ev = engine_evidence(&dir, &bases, Some(&same), &["03".to_string()]);
        assert_eq!(ev.events_file, "handoffs/03-codex-me.continue.events.jsonl");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (F11-11) A death record reads only its OWN run's evidence: a sibling's pending record of the
    // task is never taken for it; the run's own record (its handoff number) is; a reader with no
    // record and no note falls back to the NEWEST events file of the run's handoffs (a later turn's
    // stream over the primary's), never another run's; the stream a run persisted in its status
    // record reaches a reader's death record.
    #[test]
    fn a_death_record_reads_only_its_own_runs_evidence() {
        let dir = std::env::temp_dir().join(format!("c3-own-{}", uuid::Uuid::new_v4().simple()));
        let h = dir.join("handoffs");
        std::fs::create_dir_all(&h).unwrap();
        let bases = vec![dir.clone()];
        // a sibling's live-looking pending record (nn 01) and its stream
        std::fs::write(
            dir.join(".consult.pending-01.json"),
            r#"{"state":"running","nn":"01","events":"handoffs/01-codex-sib.events.jsonl","note":"the sibling's"}"#,
        )
        .unwrap();
        std::fs::write(
            h.join("01-codex-sib.events.jsonl"),
            "{\"ts\":\"2026-11-15T09:00:00Z\"}\n",
        )
        .unwrap();
        let ev = engine_evidence(&dir, &bases, None, &["03".to_string()]);
        assert!(ev.events_file.is_empty(), "{:?}", ev.events_file);
        assert!(
            ev.engine_alive.is_none(),
            "the sibling's record is not this run's"
        );
        // this run's own streams: the primary, then (later) its continuation
        std::fs::write(
            h.join("03-codex-me.events.jsonl"),
            "{\"ts\":\"2026-11-15T10:00:00Z\"}\n",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::write(
            h.join("03-codex-me.continue.events.jsonl"),
            "{\"ts\":\"2026-11-15T10:05:00Z\"}\n",
        )
        .unwrap();
        let ev = engine_evidence(&dir, &bases, None, &["3".to_string()]);
        assert_eq!(ev.events_file, "handoffs/03-codex-me.continue.events.jsonl");
        assert_eq!(ev.last_event, "2026-11-15T10:05:00Z");
        // its own pending record (nn 03) names its current stream: taken
        std::fs::write(
            dir.join(".consult.pending-03.json"),
            r#"{"state":"running","nn":"03","events":"handoffs/03-codex-me.events.jsonl"}"#,
        )
        .unwrap();
        let ev = engine_evidence(&dir, &bases, None, &["03".to_string()]);
        assert_eq!(ev.events_file, "handoffs/03-codex-me.events.jsonl");
        assert!(ev.engine_alive.is_some(), "its own record is read");
        // a reader's death record uses the stream the run persisted in its status record
        let _ = std::fs::remove_file(dir.join(".consult.pending-03.json"));
        let rec = DetachedRecord {
            id: "abcdef12-0000-0000-0000-00000000bbbb".into(),
            state: "running".into(),
            members: vec![DetachedMember {
                position: 1,
                handoff: "03".into(),
                ..Default::default()
            }],
            stream: Some(super::super::detached::StreamNote {
                consult_id: "c-1".into(),
                handoff: "03".into(),
                turn: "timeout continuation".into(),
                events_file: "handoffs/03-codex-me.continue.events.jsonl".into(),
                partial_hint: "the continuation's stream".into(),
            }),
            ..Default::default()
        };
        let paths = detached_paths(&dir, &rec.id);
        let d = build_run_death(&RunDeathInputs {
            record: &rec,
            log_path: &paths.log,
            task_dir: &dir,
            bases: &bases,
            noted: rec.stream.as_ref(),
            recorded_by: "reader",
            bridge_alive: false,
            child_exit: None,
            now: Utc::now(),
        });
        assert_eq!(d.events_file, "handoffs/03-codex-me.continue.events.jsonl");
        assert_eq!(d.partial_hint, "the continuation's stream");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reader_writes_the_death_record_once_and_never_over_a_done() {
        let dir = std::env::temp_dir().join(format!("c3-death-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let id = "abcdef12-0000-0000-0000-000000000000";
        let paths = detached_paths(&dir, id);
        let bases = vec![dir.clone()];

        // a running record whose pid is dead on this host -> the reader records its death
        let mut rec = DetachedRecord {
            id: id.into(),
            id8: paths.id8.clone(),
            state: "running".into(),
            started: Some((Utc::now() - chrono::Duration::seconds(30)).to_rfc3339()),
            pid: Some(999999),
            start_time: Some("2020-01-01T00:00:00.0000000Z".into()),
            host: machine_name(),
            ..Default::default()
        };
        write_status(&paths.status, &mut rec).unwrap();

        let d1 = ensure_reader_death_record(&paths.status, &paths.log, &dir, &bases, Utc::now())
            .expect("the reader records the death");
        assert_eq!(d1.recorded_by, "reader");
        // no engine evidence on disk -> only the bridge is known gone.
        assert_eq!(d1.vanished, "bridge");

        // a second reader keeps the first record (written once, not rebuilt)
        let on_disk = read_detached_status(&paths.status)
            .unwrap()
            .unwrap()
            .death
            .unwrap();
        let d2 = ensure_reader_death_record(&paths.status, &paths.log, &dir, &bases, Utc::now())
            .unwrap();
        assert_eq!(d2, on_disk, "the second reader keeps the first record");

        // a run that reached `done` is never given a death record by a reader
        let done_id = "beefbeef-0000-0000-0000-000000000000";
        let done_paths = detached_paths(&dir, done_id);
        let mut done = DetachedRecord {
            id: done_id.into(),
            id8: done_paths.id8.clone(),
            state: "done".into(),
            exit: Some(0),
            ..Default::default()
        };
        write_status(&done_paths.status, &mut done).unwrap();
        assert!(ensure_reader_death_record(
            &done_paths.status,
            &done_paths.log,
            &dir,
            &bases,
            Utc::now()
        )
        .is_none());
        assert!(read_detached_status(&done_paths.status)
            .unwrap()
            .unwrap()
            .death
            .is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reader_records_death_only_when_not_done_and_undeath() {
        // A still-running record with no death yet and a dead bridge: the reader writes.
        let mut rec = DetachedRecord {
            state: "running".into(),
            ..Default::default()
        };
        assert!(reader_should_record_death(&rec, false));
        // (Muse, review-2026-10-30) the bridge is still alive: never record a death.
        assert!(!reader_should_record_death(&rec, true));
        // Already `done`: never overwritten (a late background won the race).
        rec.state = "done".into();
        assert!(!reader_should_record_death(&rec, false));
        // Not done but a death record already present (another reader won): left as is.
        rec.state = "running".into();
        rec.death = Some(DeathRecord::default());
        assert!(!reader_should_record_death(&rec, false));
        // Done AND a death record: still not re-written.
        rec.state = "done".into();
        assert!(!reader_should_record_death(&rec, false));
    }

    #[test]
    fn complete_record_folds_members() {
        let mut rec = DetachedRecord {
            id: "x".into(),
            state: "running".into(),
            started: Some(iso_now()),
            members: vec![
                DetachedMember {
                    position: 1,
                    state: "usable".into(),
                    ..Default::default()
                },
                DetachedMember {
                    position: 2,
                    state: "pending".into(),
                    ..Default::default()
                },
                DetachedMember {
                    position: 3,
                    state: "running".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        complete_record(
            &mut rec,
            1,
            "codex-consult: another consultation is running: x",
        );
        assert_eq!(rec.state, "done");
        assert_eq!(rec.exit, Some(1));
        assert!(rec.finished.is_some());
        assert_eq!(rec.members[0].state, "usable");
        assert_eq!(rec.members[1].state, "skipped");
        assert!(rec.members[1]
            .outcome
            .starts_with("not started: another consultation"));
        assert_eq!(rec.members[2].state, "failed");
        assert!(rec.members[2]
            .outcome
            .starts_with("stopped: the run ended (exit 1)"));
        assert!(rec
            .summary
            .starts_with("codex-consult: another consultation"));
    }

    // ---------------------------------------------------------------- the Job-object spawn harness
    //
    // Proves the `CREATE_BREAKAWAY_FROM_JOB` fix in [`create_process_no_inherit`] against a real
    // Windows Job object. The test is its own helper: run once as the top-level "parent" (no env
    // marker), it re-execs this very test binary as a short-lived "probe" that is assigned to a Job
    // and then calls `create_process_no_inherit` to start a long-lived grandchild (`cmd /c ping`).
    //
    // Two Jobs, both with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE:
    //   * one that also allows breakaway (JOB_OBJECT_LIMIT_BREAKAWAY_OK): the helper breaks the
    //     grandchild out, the probe reports "yes", and the grandchild SURVIVES closing the Job.
    //   * one that forbids breakaway: the helper's first attempt is ERROR_ACCESS_DENIED, the retry
    //     without the flag succeeds (the spawn does NOT fail), the probe reports "denied", and the
    //     grandchild is KILLED when the Job closes.
    //
    // The probe is isolated from any ambient Job first (CREATE_BREAKAWAY_FROM_JOB at creation); if
    // an ambient Job forbids even that, the test cannot set up a clean Job and skips rather than
    // flaking.
    #[cfg(windows)]
    const JOBTEST_NAME: &str = "consult::detach::tests::job_object_breakaway_harness";
    #[cfg(windows)]
    const JOBTEST_PROBE_ENV: &str = "C3_JOBTEST_PROBE";
    #[cfg(windows)]
    const JOBTEST_RESULT_ENV: &str = "C3_JOBTEST_RESULT";

    #[cfg(windows)]
    mod winjob {
        #[allow(non_snake_case)]
        #[repr(C)]
        pub struct StartupInfoW {
            pub cb: u32,
            pub lpReserved: *mut u16,
            pub lpDesktop: *mut u16,
            pub lpTitle: *mut u16,
            pub dwX: u32,
            pub dwY: u32,
            pub dwXSize: u32,
            pub dwYSize: u32,
            pub dwXCountChars: u32,
            pub dwYCountChars: u32,
            pub dwFillAttribute: u32,
            pub dwFlags: u32,
            pub wShowWindow: u16,
            pub cbReserved2: u16,
            pub lpReserved2: *mut u8,
            pub hStdInput: isize,
            pub hStdOutput: isize,
            pub hStdError: isize,
        }
        #[allow(non_snake_case)]
        #[repr(C)]
        pub struct ProcessInformation {
            pub hProcess: isize,
            pub hThread: isize,
            pub dwProcessId: u32,
            pub dwThreadId: u32,
        }
        #[repr(C)]
        pub struct IoCounters {
            pub read_op: u64,
            pub write_op: u64,
            pub other_op: u64,
            pub read_tx: u64,
            pub write_tx: u64,
            pub other_tx: u64,
        }
        #[repr(C)]
        pub struct JobBasicLimit {
            pub per_process_user_time: i64,
            pub per_job_user_time: i64,
            pub limit_flags: u32,
            pub minimum_ws: usize,
            pub maximum_ws: usize,
            pub active_process_limit: u32,
            pub affinity: usize,
            pub priority_class: u32,
            pub scheduling_class: u32,
        }
        #[repr(C)]
        pub struct JobExtendedLimit {
            pub basic: JobBasicLimit,
            pub io: IoCounters,
            pub process_memory_limit: usize,
            pub job_memory_limit: usize,
            pub peak_process_memory_used: usize,
            pub peak_job_memory_used: usize,
        }
        #[allow(non_snake_case)]
        extern "system" {
            pub fn CreateJobObjectW(attrs: *mut u8, name: *const u16) -> isize;
            pub fn SetInformationJobObject(h: isize, class: u32, info: *mut u8, cb: u32) -> i32;
            pub fn AssignProcessToJobObject(h: isize, proc_: isize) -> i32;
            pub fn ResumeThread(thread: isize) -> u32;
            pub fn WaitForSingleObject(h: isize, ms: u32) -> u32;
            pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            pub fn TerminateProcess(h: isize, code: u32) -> i32;
            pub fn CloseHandle(h: isize) -> i32;
            pub fn CreateProcessW(
                app: *const u16,
                cmdline: *mut u16,
                proc_attrs: *mut u8,
                thread_attrs: *mut u8,
                inherit: i32,
                flags: u32,
                env: *mut u8,
                dir: *const u16,
                si: *mut StartupInfoW,
                pi: *mut ProcessInformation,
            ) -> i32;
        }

        pub const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
        pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
        pub const JOB_OBJECT_LIMIT_BREAKAWAY_OK: u32 = 0x0000_0800;
        pub const CREATE_SUSPENDED: u32 = 0x0000_0004;
        pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        pub const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        pub const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
        pub const WAIT_OBJECT_0: u32 = 0;
        pub const WAIT_TIMEOUT: u32 = 0x0000_0102;
        pub const ERROR_ACCESS_DENIED: i32 = 5;
        pub const PROCESS_TERMINATE: u32 = 0x0001;
        pub const SYNCHRONIZE: u32 = 0x0010_0000;
        pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

        /// Is the process behind this handle still running? (`WaitForSingleObject` times out.)
        pub unsafe fn is_alive(h: isize) -> bool {
            WaitForSingleObject(h, 0) == WAIT_TIMEOUT
        }

        /// A UTF-16, NUL-terminated copy of `s`.
        pub fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain([0]).collect()
        }

        /// A UTF-16 environment block = this process's environment plus the two overrides, in the
        /// `K=V\0` ... `\0` shape `CREATE_UNICODE_ENVIRONMENT` wants.
        pub fn env_block(result_path: &str) -> Vec<u16> {
            let mut b: Vec<u16> = Vec::new();
            for (k, v) in std::env::vars_os() {
                let (k, v) = (
                    k.to_string_lossy().to_string(),
                    v.to_string_lossy().to_string(),
                );
                // Our own markers are forced below; drop any inherited copy.
                if k == super::JOBTEST_PROBE_ENV || k == super::JOBTEST_RESULT_ENV {
                    continue;
                }
                b.extend(format!("{k}={v}").encode_utf16());
                b.push(0);
            }
            b.extend(format!("{}=1", super::JOBTEST_PROBE_ENV).encode_utf16());
            b.push(0);
            b.extend(format!("{}={result_path}", super::JOBTEST_RESULT_ENV).encode_utf16());
            b.push(0);
            b.push(0);
            b
        }
    }

    /// The probe side of [`job_object_breakaway_harness`]: start a long-lived grandchild through the
    /// helper under test and record the breakaway path + grandchild pid, then exit. Never returns.
    #[cfg(windows)]
    fn job_probe_main(result_path: &str) -> ! {
        let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
        // A grandchild that lives ~59 s (localhost ping, one per second) - long enough for the
        // parent to make its checks and close the Job.
        let out = unsafe {
            super::create_process_no_inherit(
                &comspec,
                "/c ping -n 60 127.0.0.1",
                &std::env::temp_dir(),
                None,
            )
        };
        let line = match out {
            Ok(o) => format!("{}\n{}", o.breakaway.as_str(), o.pid),
            Err(e) => format!("spawn_failed\n0\n{e}"),
        };
        let _ = std::fs::write(result_path, line);
        std::process::exit(0);
    }

    /// Spawn this test binary as a suspended, Job-free probe (inherits no handles). Returns its
    /// process + main-thread handles and pid, or the Win32 error code on failure.
    #[cfg(windows)]
    unsafe fn spawn_suspended_probe(result_path: &str) -> Result<(isize, isize, u32), i32> {
        use winjob::*;
        let exe = std::env::current_exe().expect("current_exe");
        let exe_s = exe.to_string_lossy().to_string();
        let mut app = wide(&exe_s);
        // Run exactly this one test in the probe; it detects the env marker and takes the probe path.
        let cmdline_s = format!("\"{exe_s}\" --exact {JOBTEST_NAME}");
        let mut cmdline = wide(&cmdline_s);
        let dir = wide(&std::env::temp_dir().to_string_lossy());
        let mut env = env_block(result_path);
        let mut si: StartupInfoW = std::mem::zeroed();
        si.cb = std::mem::size_of::<StartupInfoW>() as u32;
        let mut pi: ProcessInformation = std::mem::zeroed();
        // CREATE_BREAKAWAY_FROM_JOB lifts the probe out of any ambient Job so only OUR Job governs
        // it; CREATE_SUSPENDED lets us assign it to the Job before its first instruction.
        let flags = CREATE_SUSPENDED
            | CREATE_BREAKAWAY_FROM_JOB
            | CREATE_NO_WINDOW
            | CREATE_UNICODE_ENVIRONMENT;
        let ok = CreateProcessW(
            app.as_mut_ptr(),
            cmdline.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            flags,
            env.as_mut_ptr() as *mut u8,
            dir.as_ptr(),
            &mut si,
            &mut pi,
        );
        if ok == 0 {
            return Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(-1));
        }
        Ok((pi.hProcess, pi.hThread, pi.dwProcessId))
    }

    /// Build a Job with KILL_ON_JOB_CLOSE (and BREAKAWAY_OK when `allow_breakaway`).
    #[cfg(windows)]
    unsafe fn make_kill_on_close_job(allow_breakaway: bool) -> isize {
        use winjob::*;
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        assert!(job != 0, "CreateJobObjectW failed");
        let mut info: JobExtendedLimit = std::mem::zeroed();
        info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | if allow_breakaway {
                JOB_OBJECT_LIMIT_BREAKAWAY_OK
            } else {
                0
            };
        let ok = SetInformationJobObject(
            job,
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
            &mut info as *mut _ as *mut u8,
            std::mem::size_of::<JobExtendedLimit>() as u32,
        );
        assert!(ok != 0, "SetInformationJobObject failed");
        job
    }

    /// One case: build the Job, run the probe inside it, and assert the breakaway path and the
    /// kill-on-close fate of the grandchild. Returns `false` if an ambient Job blocked the setup
    /// (the whole test then skips).
    #[cfg(windows)]
    unsafe fn run_job_case(allow_breakaway: bool) -> bool {
        use winjob::*;
        let result = std::env::temp_dir().join(format!(
            "c3-jobtest-{}-{}.txt",
            if allow_breakaway { "ok" } else { "no" },
            uuid::Uuid::new_v4().simple()
        ));
        let result_s = result.to_string_lossy().to_string();
        let _ = std::fs::remove_file(&result);

        let job = make_kill_on_close_job(allow_breakaway);

        let (hproc, hthread, _probe_pid) = match spawn_suspended_probe(&result_s) {
            Ok(v) => v,
            Err(code) => {
                CloseHandle(job);
                if code == ERROR_ACCESS_DENIED {
                    eprintln!(
                        "job_object_breakaway_harness: an ambient Job forbids breakaway; skipping."
                    );
                    return false;
                }
                panic!("could not start the probe (Win32 error {code})");
            }
        };

        assert!(
            AssignProcessToJobObject(job, hproc) != 0,
            "AssignProcessToJobObject failed"
        );
        ResumeThread(hthread);

        // The probe is short: it spawns the grandchild and exits.
        assert_eq!(
            WaitForSingleObject(hproc, 20_000),
            WAIT_OBJECT_0,
            "the probe did not exit in time"
        );
        CloseHandle(hproc);
        CloseHandle(hthread);

        // Read the probe's result (breakaway path + grandchild pid).
        let mut text = String::new();
        for _ in 0..50 {
            if let Ok(s) = std::fs::read_to_string(&result) {
                if !s.trim().is_empty() {
                    text = s;
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let mut it = text.lines();
        let breakaway = it.next().unwrap_or("").trim().to_string();
        let gc_pid: u32 = it.next().unwrap_or("0").trim().parse().unwrap_or(0);
        assert!(
            breakaway != "spawn_failed",
            "the helper's spawn failed: {text}"
        );
        assert!(gc_pid != 0, "no grandchild pid was recorded: {text}");

        let expected = if allow_breakaway { "yes" } else { "denied" };
        assert_eq!(
            breakaway, expected,
            "breakaway path (allow_breakaway={allow_breakaway})"
        );

        // Open the grandchild while it is still alive (the Job handle is still open).
        let gc = OpenProcess(
            PROCESS_TERMINATE | SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            gc_pid,
        );
        assert!(gc != 0, "the grandchild (pid {gc_pid}) was not openable");
        assert!(
            is_alive(gc),
            "the grandchild should be alive before Job close"
        );

        // Close the Job: KILL_ON_JOB_CLOSE kills everything still in the Job.
        CloseHandle(job);

        let outcome_ok = if allow_breakaway {
            // Broke away -> not in the Job -> survives the close.
            std::thread::sleep(std::time::Duration::from_millis(750));
            let survived = is_alive(gc);
            TerminateProcess(gc, 0); // cleanup: do not leave a 59 s ping behind
            survived
        } else {
            // In the Job -> killed with it. Poll a bounded while for the kill to land.
            let mut dead = false;
            for _ in 0..50 {
                if !is_alive(gc) {
                    dead = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if !dead {
                TerminateProcess(gc, 0); // cleanup if the expectation was wrong
            }
            dead
        };
        CloseHandle(gc);
        let _ = std::fs::remove_file(&result);

        if allow_breakaway {
            assert!(
                outcome_ok,
                "with BREAKAWAY_OK the grandchild must survive the Job close"
            );
        } else {
            assert!(
                outcome_ok,
                "without BREAKAWAY_OK the grandchild must be killed with the Job"
            );
        }
        true
    }

    /// The Job-object harness (see the block comment above). Dispatches to the probe path when this
    /// process is a re-exec'd probe, else runs both Job cases as the parent.
    #[cfg(windows)]
    #[test]
    fn job_object_breakaway_harness() {
        if std::env::var(JOBTEST_PROBE_ENV).is_ok() {
            let result = std::env::var(JOBTEST_RESULT_ENV).unwrap_or_default();
            job_probe_main(&result);
        }
        unsafe {
            // Case 1: the Job forbids breakaway -> the helper's retry path, grandchild killed.
            if !run_job_case(false) {
                return;
            }
            // Case 2: the Job allows breakaway -> grandchild lifted out, survives the close.
            run_job_case(true);
        }
    }
}
