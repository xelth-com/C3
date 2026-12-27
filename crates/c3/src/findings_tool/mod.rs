//! The findings tool behind `c3 findings` (milestone 3): `--list` with orphan
//! detection, status transitions with their required note/evidence, ratings, and
//! `--stats`, all through `c3_core::store` under the task's write lock and refused
//! while a consultation holds the task lock.
//!
//! A byte-for-byte port of `codex-findings.ps1`. It reuses `c3_core`'s store contracts:
//! [`EvidenceStore::take_task_lock`] (fail-fast ownership lock), `take_write_lock` (the
//! commit lock), [`c3_core::store::write_text_atomic`], the typed [`FindingsFile`] (which
//! round-trips byte-for-byte) for the rewrite, and [`c3_core::findings::Finding::set_status`]
//! for the gated transition. The refusal wording, the `-List`/`-Stats` layout and the
//! ratings-replace semantics are reproduced here to match the plugin exactly.

mod revision;

use crate::liveness::{pending, proc};
use c3_core::run_fs;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use c3_core::findings::{Finding, FindingStatus, FindingsFile};
use c3_core::lineage::format_reviewer_lineage;
use c3_core::store::{write_text_atomic, EvidenceStore, FilesStore, LockRecord};
use c3_core::task_slug::{is_slug, TaskSlug};

use crate::cli::findings::FindingsArgs;
use crate::providers::{resolve_collab_root, resolve_repo_root};

const TOOL: &str = "codex-findings";
const FINDING_STATUSES: [&str; 6] = [
    "proposed",
    "implemented",
    "verified",
    "rejected",
    "wontfix",
    "superseded",
];
const OPEN_STATUSES: [&str; 2] = ["proposed", "implemented"];

/// Run `c3 findings`; returns the process exit code.
pub fn run(args: FindingsArgs) -> i32 {
    match run_inner(args) {
        Ok(code) => code,
        Err(msg) => {
            // Stop-WithError: `codex-findings: <msg>`, exit 1.
            println!("{TOOL}: {msg}");
            1
        }
    }
}

// ----------------------------------------------------------------------------- Value access

fn pv<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|x| !x.is_null())
}

fn pv_str(v: &Value, key: &str) -> String {
    match pv(v, key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => (if *b { "True" } else { "False" }).to_string(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// A canonical `8-4-4-4-12` hex guid (`codex-findings.ps1`'s consult_id guard).
fn is_uuid(s: &str) -> bool {
    let parts: [usize; 5] = [8, 4, 4, 4, 12];
    let segs: Vec<&str> = s.split('-').collect();
    segs.len() == 5
        && segs
            .iter()
            .zip(parts.iter())
            .all(|(seg, &n)| seg.len() == n && seg.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn pv_str_or(v: &Value, key: &str, default: &str) -> String {
    match pv(v, key) {
        Some(_) => pv_str(v, key),
        None => default.to_string(),
    }
}

fn pv_i64(v: &Value, key: &str) -> Option<i64> {
    match pv(v, key) {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

fn finding_consult(f: &Value) -> Option<i64> {
    let src = pv(f, "source")?;
    pv_i64(src, "consult")
}

fn orphan_check_consults(f: &Value, ledger_ns: &HashSet<i64>) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    if let Some(Value::Array(checks)) = pv(f, "reviewer_checks") {
        for rc in checks {
            if rc.is_null() {
                continue;
            }
            if let Some(v) = pv_i64(rc, "consult") {
                if !ledger_ns.contains(&v) && !out.contains(&v) {
                    out.push(v);
                }
            }
        }
    }
    out
}

fn comparable_path(p: &str) -> String {
    p.replace('\\', "/").to_lowercase()
}

// ----------------------------------------------------------------------------- formatting

/// Pad `value` to `width` (by character count); left-justify when `left`, else right.
/// .NET composite formatting never truncates an over-long value.
fn pad(value: &str, width: usize, left: bool) -> String {
    let len = value.chars().count();
    if len >= width {
        return value.to_string();
    }
    let sp = " ".repeat(width - len);
    if left {
        format!("{value}{sp}")
    } else {
        format!("{sp}{value}")
    }
}

/// `Format-Locations` for the first location shown by `Format-FindingLine`.
fn format_one_location(loc: &Value) -> Option<String> {
    let p = pv_str(loc, "path");
    let line = pv(loc, "line");
    let mut text = p.clone();
    if let Some(l) = line {
        let ls = match l {
            Value::Number(n) => n.to_string(),
            Value::String(s) => s.clone(),
            _ => String::new(),
        };
        if !ls.is_empty() {
            text = format!("{p}:{ls}");
        }
    }
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// `Format-FindingLine`: `id  status  severity  location  claim` (claim clipped to 100).
fn format_finding_line(f: &Value, orphan: bool) -> String {
    let id = {
        let s = pv_str(f, "id");
        if s.is_empty() {
            "?".to_string()
        } else {
            s
        }
    };
    let status = {
        let s = pv_str(f, "status");
        if s.is_empty() {
            "?".to_string()
        } else {
            s
        }
    };
    let severity = {
        let s = pv_str(f, "severity");
        if s.is_empty() {
            "?".to_string()
        } else {
            s
        }
    };
    let locs: Vec<&Value> = match pv(f, "locations") {
        Some(Value::Array(a)) => a.iter().filter(|x| !x.is_null()).collect(),
        _ => Vec::new(),
    };
    let mut loc = "-".to_string();
    if !locs.is_empty() {
        if let Some(first) = format_one_location(locs[0]) {
            loc = first;
        } else {
            loc = "(no location)".to_string();
        }
        if locs.len() > 1 {
            loc += &format!(" (+{})", locs.len() - 1);
        }
    }
    let mut claim = c3_core::one_line(&pv_str(f, "claim"));
    if claim.chars().count() > 100 {
        claim = claim.chars().take(100).collect();
    }
    let mut line = format!(
        "{} {} {} {} {}",
        pad(&id, 9, true),
        pad(&status, 11, true),
        pad(&severity, 7, true),
        pad(&loc, 28, true),
        claim
    );
    if orphan {
        line += "  [ORPHAN: no ledger entry for its consult]";
    }
    let odc = pv_str(f, "odc");
    if !odc.is_empty() {
        line += &format!("  [odc={odc}]");
    }
    let same_as = pv_str(f, "same_as");
    if !same_as.is_empty() {
        line += &format!("  (same_as={same_as})");
    }
    let judged = pv(f, "judged")
        .map(|j| pv_str(j, "severity"))
        .unwrap_or_default();
    if !judged.is_empty() {
        line += &format!("  [judged={judged}]");
    }
    line
}

// ----------------------------------------------------------------------------- store reads

/// `Read-JsonStore` + `Read-FindingsFile`, returning the tolerant `Value` store (with a
/// guaranteed `findings` array), `None` when the file does not exist, or the plugin's exact
/// refusal message.
fn read_findings_value(path: &Path, _task: &str) -> Result<Option<Value>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = run_fs::read_to_string(path).unwrap_or_default();
    let restore = "An existing store is never replaced by a new one - restore it (e.g. from git) or move it aside deliberately, then retry.";
    if text.trim().is_empty() {
        return Err(format!(
            "refusing to use '{}': it is empty or could not be read. {restore}",
            path.display()
        ));
    }
    let value: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            return Err(format!(
                "refusing to use '{}': it does not parse: {}. {restore}",
                path.display(),
                c3_core::one_line(&e.to_string())
            ))
        }
    };
    if !value.is_object() {
        return Err(format!(
            "refusing to use '{}': it is not a JSON object. {restore}",
            path.display()
        ));
    }
    if value.get("findings").is_none() {
        return Err(format!(
            "refusing to use '{}': it has no findings array. Restore it (e.g. from git) or move it aside deliberately, then retry.",
            path.display()
        ));
    }
    Ok(Some(value))
}

/// The `findings[]` array (nulls dropped), as `Read-FindingsFile` keeps it.
fn findings_of(store: &Value) -> Vec<Value> {
    match store.get("findings") {
        Some(Value::Array(a)) => a.iter().filter(|x| !x.is_null()).cloned().collect(),
        _ => Vec::new(),
    }
}

/// The ledger's `codex.consults` (nulls dropped).
fn read_ledger(sessions_path: &Path) -> Vec<Value> {
    let text = match run_fs::read_to_string(sessions_path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    let v: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    match v.get("codex").and_then(|c| c.get("consults")) {
        Some(Value::Array(a)) => a.iter().filter(|x| !x.is_null()).cloned().collect(),
        _ => Vec::new(),
    }
}

// ----------------------------------------------------------------------------- pending line

/// `Write-PendingLine`: one line per interrupted consultation of the task. (Wave 7c, F40-1) The
/// codex home's kill records that cannot be listed: a `pending:` line naming the directory and the
/// error first (a status change or a rating is refused on it). (Wave 7d, F42-1) A record that
/// cannot be inspected: a `pending:` line naming it and the error (its error is read before its
/// absence - only a record that is gone is skipped).
fn write_pending_line(task_dir: &Path) {
    let listed = pending::pending_paths(task_dir);
    if let Some(err) = &listed.error {
        println!("pending: {err}");
    }
    for path in listed.paths {
        let rd = pending::read_pending_file(&path);
        if let Some(err) = rd.error {
            println!("pending: {err}");
            continue;
        }
        if !rd.exists {
            continue;
        }
        let r = match rd.record {
            Some(r) => r,
            None => continue,
        };
        let mut line = format!(
            "pending: state={}, n={}, nn={}, reply={}, started {} - an interrupted consultation; the next consultation consumes it ({})",
            pv_disp(&r, "state"),
            pv_disp(&r, "n"),
            pv_disp(&r, "nn"),
            pv_disp(&r, "reply"),
            pv_disp(&r, "started"),
            path.display()
        );
        let note = pending::pending_original_note(&r);
        if !note.is_empty() {
            line += &format!("; {note}");
        }
        // (wave 28e, E23) the unknown tree of a kill that was not confirmed: which record, and why
        let ku = pv_str(&r, "kill_unconfirmed");
        if !ku.is_empty() {
            line += &format!(
                "; the kill of that run was not confirmed ({ku}): its process tree is unknown - the next consultation scans for it and is refused while one of it may run (outside Windows: delete this record by hand once none does)"
            );
        }
        println!("{line}");
    }
}

fn pv_disp(v: &Value, key: &str) -> String {
    let s = pv_str(v, key);
    if pv(v, key).is_none() {
        "?".to_string()
    } else {
        s
    }
}

// ----------------------------------------------------------------------------- lock refusals

fn read_lock_content(path: &Path) -> Option<Value> {
    let text = run_fs::read_to_string(path).ok()?;
    if text.trim().is_empty() {
        return None;
    }
    let v: Value = serde_json::from_str(&text).ok()?;
    if v.is_object() {
        Some(v)
    } else {
        None
    }
}

/// The `Enter-TaskLock` refusal message (the ownership lock is held by another handle).
fn task_lock_refusal(path: &Path, task: &str) -> String {
    let mut who = "a live process".to_string();
    for _ in 0..8 {
        if let Some(rec) = read_lock_content(path) {
            let pid = pv_i64(&rec, "pid").unwrap_or(0);
            let start = pv_str(&rec, "start_time");
            if pid > 0 && proc::pid_alive(pid as u32, &start) {
                who = format!(
                    "pid {} on {} since {}",
                    pv_str(&rec, "pid"),
                    pv_disp(&rec, "host"),
                    pv_disp(&rec, "started")
                );
                let panel = pv_str(&rec, "panel");
                if !panel.is_empty() {
                    let short: String = panel.chars().take(8).collect();
                    who += &format!(" (review panel {short})");
                }
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(125));
    }
    format!(
        "another consultation or status update for task '{task}' is running: {} is held open by {who}. Wait for it to finish; the lock is released when that process exits.",
        path.display()
    )
}

fn write_lock_timeout() -> f64 {
    // (wave 27c, D14) a test hook counts only together with CODEX_CONSULT_TEST_MODE=1.
    c3_core::test_hooks::hook("CODEX_CONSULT_TEST_WRITE_LOCK_SEC")
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| *v > 0.0)
        .unwrap_or(60.0)
}

fn fmt_secs(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// The `Enter-WriteLock` timeout refusal (the write lock was held past the timeout).
fn write_lock_refusal(path: &Path, task: &str) -> String {
    let mut who = "a live process".to_string();
    if let Some(rec) = read_lock_content(path) {
        let pid = pv_i64(&rec, "pid").unwrap_or(0);
        let start = pv_str(&rec, "start_time");
        if pid > 0 && proc::pid_alive(pid as u32, &start) {
            who = format!(
                "pid {} on {} since {}",
                pv_str(&rec, "pid"),
                pv_disp(&rec, "host"),
                pv_disp(&rec, "started")
            );
        }
    }
    format!(
        "the write lock '{}' of task '{task}' was not acquired within {} s: it is held open by {who}",
        path.display(),
        fmt_secs(write_lock_timeout())
    )
}

// ----------------------------------------------------------------------------- entry point

struct Ctx {
    args: FindingsArgs,
    status: String,
    useful: String,
    rating: bool,
    telemetry: Option<bool>,
    repo_root: PathBuf,
    collab_root: PathBuf,
    task_dir: PathBuf,
    findings_path: PathBuf,
    sessions_path: PathBuf,
    store: FilesStore,
    slug: TaskSlug,
    /// What this run may do with the arena votes, read when it started.
    votes: crate::telemetry::votes::Run,
}

/// The derived, validated arguments (`-Status`/`-Useful` are lower-cased/trimmed here, as
/// the plugin does before it uses them).
#[derive(Debug)]
struct Validated {
    status: String,
    useful: String,
    rating: bool,
    /// (R24) the rating's `-Telemetry on|off` (`None` = `CODEX_CONSULT_TELEMETRY`).
    telemetry: Option<bool>,
    /// (arena) `--severity`, lower-cased: a judged severity, `none`, or empty.
    severity: String,
}

/// (arena) The refusal of `--severity` in the plugin-compatible run (the MCP tool gives the same).
pub const SEVERITY_IN_PLUGIN_MODE: &str = "--severity is not available with C3_PLUGIN_COMPAT=1: the plugin's findings format has no judged severity. Run it without that switch.";

/// The plugin's argument validation (`codex-findings.ps1` lines 100-136), returning the
/// derived status/useful/rating or the exact `Stop-WithError` message.
fn validate(args: &FindingsArgs) -> Result<Validated, String> {
    validate_in(args, c3_core::spelling::plugin())
}

/// [`validate`] with the plugin-compatible run named (`plugin`).
fn validate_in(args: &FindingsArgs, plugin: bool) -> Result<Validated, String> {
    let mut actions = 0;
    if args.list {
        actions += 1;
    }
    if args.stats {
        actions += 1;
    }
    if !args.id.is_empty() || !args.status.is_empty() {
        actions += 1;
    }
    let rating = args.rate.is_some() || !args.useful.is_empty();
    if rating {
        actions += 1;
    }
    if actions != 1 {
        return Err("choose exactly one of: -List [-All], -Stats, -Id <F..> -Status <status>, or -Rate <n> -Useful yes|partly|no.".to_string());
    }
    if args.all && !args.list {
        return Err("-All only goes with -List.".to_string());
    }
    if !args.evidence.is_empty() && args.id.is_empty() {
        return Err("-Evidence only goes with -Id/-Status.".to_string());
    }
    if !args.note.is_empty() && args.id.is_empty() && !rating {
        return Err("-Note only goes with -Id/-Status or -Rate.".to_string());
    }
    // (R24) the telemetry switch of a rating: -Telemetry on|off, else CODEX_CONSULT_TELEMETRY
    let tele = args.telemetry.trim().to_lowercase();
    if !tele.is_empty() && !rating {
        return Err("-Telemetry only goes with -Rate.".to_string());
    }
    if !tele.is_empty() && tele != "on" && tele != "off" {
        return Err(format!(
            "-Telemetry must be on or off (got '{tele}'); leave it out for CODEX_CONSULT_TELEMETRY (unset: on)."
        ));
    }
    let telemetry = match tele.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    };
    let mut useful = args.useful.clone();
    if rating {
        let rate = match args.rate {
            Some(r) => r,
            None => return Err("-Useful needs -Rate <consult n>.".to_string()),
        };
        if rate <= 0 {
            return Err(format!(
                "-Rate takes a consult number n greater than 0 (got {rate})."
            ));
        }
        useful = useful.trim().to_lowercase();
        if useful.is_empty() {
            return Err("-Rate needs -Useful yes|partly|no.".to_string());
        }
        if !["yes", "partly", "no"].contains(&useful.as_str()) {
            return Err(format!(
                "-Useful must be yes, partly or no (got '{useful}')."
            ));
        }
        if useful == "no" && args.note.trim().is_empty() {
            return Err(
                "-Useful no needs -Note (why the consultation was not useful).".to_string(),
            );
        }
    }
    if !is_slug(&args.task) {
        return Err("-Task must be a slug (letters, digits, dot, dash, underscore).".to_string());
    }
    let mut status = args.status.clone();
    if !args.odc.trim().is_empty() {
        let odc = args.odc.trim().to_ascii_lowercase();
        if odc != "none" && !c3_core::findings::ODC_TAGS.contains(&odc.as_str()) {
            return Err(format!(
                "--odc must be one of: {}, none (got '{}').",
                c3_core::findings::ODC_TAGS.join(", "),
                args.odc.trim()
            ));
        }
    }
    // (arena) the judged severity: one of the judged severities with the evidence of the check,
    // or none with a note
    let severity = args.severity.trim().to_ascii_lowercase();
    if !severity.is_empty() && plugin {
        return Err(SEVERITY_IN_PLUGIN_MODE.to_string());
    }
    if !severity.is_empty() {
        let judged = c3_core::findings::JUDGED_SEVERITIES;
        if severity != "none" && !judged.contains(&severity.as_str()) {
            return Err(format!(
                "--severity must be one of: {}, none (got '{}').",
                judged.join(", "),
                args.severity.trim()
            ));
        }
        if severity != "none" && args.evidence.trim().is_empty() {
            return Err(
                "--severity needs --evidence (the check that confirmed it: what was run)."
                    .to_string(),
            );
        }
        if severity == "none" && args.note.trim().is_empty() {
            return Err(
                "--severity none needs --note (why the judged severity is taken back).".to_string(),
            );
        }
    }
    if (!args.same_as.trim().is_empty() || !args.odc.trim().is_empty() || !severity.is_empty())
        && args.id.trim().is_empty()
    {
        return Err("--same-as/--odc/--severity require -Id <finding id>.".to_string());
    }
    if !args.id.is_empty() || !args.status.is_empty() {
        if args.id.is_empty() {
            return Err("-Status needs -Id <finding id>.".to_string());
        }
        if args.status.is_empty() {
            if args.same_as.trim().is_empty() && args.odc.trim().is_empty() && severity.is_empty() {
                return Err(format!(
                    "-Id needs -Status <{}>.",
                    FINDING_STATUSES.join("|")
                ));
            }
        } else {
            status = status.trim().to_lowercase();
            if !FINDING_STATUSES.contains(&status.as_str()) {
                return Err(format!(
                    "-Status must be one of: {} (got '{status}').",
                    FINDING_STATUSES.join(", ")
                ));
            }
            if status == "verified" && args.evidence.trim().is_empty() {
                return Err(
                    "-Status verified requires -Evidence (what was run, or where the proof is)."
                        .to_string(),
                );
            }
            if status == "rejected" && args.note.trim().is_empty() {
                return Err(
                    "-Status rejected requires -Note (why the finding is rejected).".to_string(),
                );
            }
        }
    }
    Ok(Validated {
        status,
        useful,
        rating,
        telemetry,
        severity,
    })
}

fn run_inner(mut args: FindingsArgs) -> Result<i32, String> {
    // (`--telemetry` goes only with a rating, which is no decision)
    let votes = crate::telemetry::votes::Run::read(None);
    let Validated {
        status,
        useful,
        rating,
        telemetry,
        severity,
    } = validate(&args)?;

    // ------------------------------------------------------------------- paths
    let slug = TaskSlug::new(args.task.clone()).map_err(|e| e.to_string())?;
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo_root = resolve_repo_root(&cwd);
    let collab_root = resolve_collab_root(&repo_root, &args.collab_dir);
    let task_dir = collab_root.join(&args.task);
    let _held = crate::state_dir::hold_task(&collab_root, &args.task, &["handoffs"]);
    let findings_path = task_dir.join("findings.json");
    let sessions_path = task_dir.join("sessions.json");

    args.status = status.clone();
    args.severity = severity;
    let store = FilesStore::new(collab_root.clone());
    let ctx = Ctx {
        args,
        status,
        useful,
        rating,
        telemetry,
        repo_root,
        collab_root,
        task_dir,
        findings_path,
        sessions_path,
        store,
        slug,
        votes,
    };

    if ctx.args.list {
        return mode_list(&ctx);
    }
    if ctx.args.stats {
        return mode_stats(&ctx);
    }
    if ctx.rating {
        return mode_rate(&ctx);
    }
    mode_status(&ctx)
}

// ----------------------------------------------------------------------------- -List

fn mode_list(ctx: &Ctx) -> Result<i32, String> {
    if !ctx.findings_path.exists() {
        println!(
            "{TOOL}: no findings recorded for task '{}' ({} does not exist).",
            ctx.args.task,
            ctx.findings_path.display()
        );
        write_pending_line(&ctx.task_dir);
        write_detached_lines(&ctx.task_dir, &ctx.args.task);
        return Ok(0);
    }
    let store =
        read_findings_value(&ctx.findings_path, &ctx.args.task)?.expect("exists checked above");
    let ledger = read_ledger(&ctx.sessions_path);

    let mut ledger_replies: std::collections::HashMap<i64, String> =
        std::collections::HashMap::new();
    for c in &ledger {
        if let Some(n) = pv_i64(c, "n") {
            ledger_replies.insert(n, pv_str(c, "reply"));
        }
    }
    let findings = findings_of(&store);
    let ledger_ns: HashSet<i64> = ledger_replies.keys().copied().collect();

    let mut shown = 0usize;
    let mut orphans = 0usize;
    let mut orphan_checks = 0usize;
    let mut by_status: Vec<(String, usize)> = FINDING_STATUSES
        .iter()
        .map(|s| (s.to_string(), 0))
        .collect();
    let mut other = 0usize;

    for f in &findings {
        let st = pv_str(f, "status");
        if let Some(entry) = by_status.iter_mut().find(|(k, _)| *k == st) {
            entry.1 += 1;
        } else {
            other += 1;
        }
        let n = finding_consult(f);
        let src_reply = pv(f, "source")
            .map(|s| pv_str(s, "reply"))
            .unwrap_or_default();
        let mut orphan = true;
        if let Some(n) = n {
            if let Some(ledger_reply) = ledger_replies.get(&n) {
                orphan = !src_reply.is_empty()
                    && !ledger_reply.is_empty()
                    && comparable_path(&src_reply) != comparable_path(ledger_reply);
            }
        }
        if orphan {
            orphans += 1;
        }
        let bad_checks = orphan_check_consults(f, &ledger_ns);
        orphan_checks += bad_checks.len();
        if !ctx.args.all && !OPEN_STATUSES.contains(&st.as_str()) && bad_checks.is_empty() {
            continue;
        }
        let mut line = format_finding_line(f, orphan);
        if !bad_checks.is_empty() {
            let joined = bad_checks
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            line += &format!("  [ORPHAN reviewer check: consult {joined} has no ledger entry]");
        }
        println!("{line}");
        shown += 1;
    }

    let mut parts: Vec<String> = by_status.iter().map(|(k, c)| format!("{k} {c}")).collect();
    if other > 0 {
        parts.push(format!("other {other}"));
    }
    let scope = if ctx.args.all {
        "all"
    } else {
        "open only, plus any with an orphan check; -All for every finding"
    };
    println!();
    println!(
        "{TOOL}: {shown} shown ({scope}); total {}: {}; orphans: {orphans} finding(s), {orphan_checks} reviewer check(s).",
        findings.len(),
        parts.join(", ")
    );
    write_pending_line(&ctx.task_dir);
    write_detached_lines(&ctx.task_dir, &ctx.args.task);
    Ok(0)
}

/// `Format-DetachedListLine` for every not-done detached run of the task (R12): the `-List` line
/// naming the come-back `-Status -Id <id8>` command.
fn write_detached_lines(task_dir: &Path, task: &str) {
    for line in crate::consult::detach::list_lines(task_dir, task, chrono::Utc::now()) {
        println!("{line}");
    }
}

// ----------------------------------------------------------------------------- -Stats

fn mode_stats(ctx: &Ctx) -> Result<i32, String> {
    let ledger = read_ledger(&ctx.sessions_path);
    let mut findings: Vec<Value> = Vec::new();
    let mut store: Option<Value> = None;
    if ctx.findings_path.exists() {
        let s = read_findings_value(&ctx.findings_path, &ctx.args.task)?.expect("exists checked");
        findings = findings_of(&s);
        store = Some(s);
    }
    if ledger.is_empty() {
        println!(
            "{TOOL}: no consultations recorded for task '{}' ({}).",
            ctx.args.task,
            ctx.sessions_path.display()
        );
        write_pending_line(&ctx.task_dir);
        return Ok(0);
    }

    // Per-consultation table.
    let row = |a: &str, b: &str, c: &str, d: &str, e: &str, f: &str, g: &str| {
        format!(
            "{}  {}  {}  {}  {}  {}  {}",
            pad(a, 4, false),
            pad(b, 13, true),
            pad(c, 6, true),
            pad(d, 7, false),
            pad(e, 11, false),
            pad(f, 7, true),
            g
        )
    };
    println!(
        "{}",
        row(
            "n",
            "purpose",
            "effort",
            "wall_s",
            "tokens(out)",
            "verdict",
            "findings: proposed/implemented/verified/rejected"
        )
    );
    let mut seen: HashSet<i64> = HashSet::new();
    for c in &ledger {
        let n = pv_i64(c, "n");
        let mine: Vec<&Value> = findings
            .iter()
            .filter(|f| n.is_some() && finding_consult(f) == n)
            .collect();
        if let Some(n) = n {
            seen.insert(n);
        }
        let count = |s: &str| mine.iter().filter(|f| pv_str(f, "status") == s).count();
        let (cp, ci, cv, cr) = (
            count("proposed"),
            count("implemented"),
            count("verified"),
            count("rejected"),
        );
        let purpose = {
            let p = pv_str(c, "purpose");
            if p.is_empty() {
                "-".to_string()
            } else {
                p
            }
        };
        let effort = pv_str_or(c, "effort", "-");
        let wall = {
            let w = pv_str(c, "wall_seconds");
            if pv(c, "wall_seconds").is_none() {
                "-".to_string()
            } else {
                w
            }
        };
        let mut tokens = "-".to_string();
        if let Some(u) = pv(c, "usage") {
            if let Some(ot) = pv(u, "output_tokens") {
                tokens = match ot {
                    Value::Number(n) => n.to_string(),
                    Value::String(s) => s.clone(),
                    _ => "-".to_string(),
                };
            }
        }
        let mut verdict = pv_str(c, "verdict");
        if verdict.is_empty() {
            verdict = "-".to_string();
            let outcome = {
                let bo = pv_str(c, "bridge_outcome");
                if bo.is_empty() {
                    pv_str(c, "outcome")
                } else {
                    bo
                }
            };
            if outcome.starts_with("failed") {
                verdict = "failed".to_string();
            } else if !pv_str(c, "validation_error").is_empty() {
                verdict = "invalid".to_string();
            }
        }
        let label = n.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string());
        let mut findings_text = format!("{cp}/{ci}/{cv}/{cr}");
        if !mine.is_empty() {
            findings_text += &format!(" ({} total)", mine.len());
        }
        println!(
            "{}",
            row(
                &label,
                &purpose,
                &effort,
                &wall,
                &tokens,
                &verdict,
                &findings_text
            )
        );
    }

    // Per-reviewer board.
    let mut lineage_of: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
    let mut lineage_order: Vec<String> = Vec::new();
    for c in &ledger {
        let n = match pv_i64(c, "n") {
            Some(n) => n,
            None => continue,
        };
        let label = match pv(c, "reviewer") {
            Some(rev) => format_reviewer_lineage(
                &pv_str(rev, "provider"),
                &pv_str(rev, "model"),
                &pv_str(rev, "engine"),
            ),
            None => "unknown provenance".to_string(),
        };
        lineage_of.insert(n, label.clone());
        if label != "unknown provenance" && !lineage_order.contains(&label) {
            lineage_order.push(label);
        }
    }
    let mut board: std::collections::HashMap<String, Vec<Value>> = std::collections::HashMap::new();
    for f in &findings {
        let label = finding_consult(f)
            .and_then(|fn_| lineage_of.get(&fn_).cloned())
            .unwrap_or_else(|| "unknown provenance".to_string());
        board.entry(label).or_default().push(f.clone());
    }
    if board.contains_key("unknown provenance") {
        lineage_order.push("unknown provenance".to_string());
    }
    if !lineage_order.is_empty() {
        let w_name = lineage_order
            .iter()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0)
            .max(8);
        let brow = |label: &str,
                    raised: &str,
                    verified: &str,
                    implemented: &str,
                    proposed: &str,
                    rejected: &str,
                    wontfix: &str,
                    superseded: &str,
                    yes: &str,
                    partly: &str,
                    no: &str| {
            format!(
                "{}  {}  {}  {}  {}  {}  {}  {}  {}  {}  {}",
                pad(label, w_name, true),
                pad(raised, 6, false),
                pad(verified, 8, false),
                pad(implemented, 11, false),
                pad(proposed, 8, false),
                pad(rejected, 8, false),
                pad(wontfix, 7, false),
                pad(superseded, 10, false),
                pad(yes, 3, false),
                pad(partly, 6, false),
                pad(no, 2, false)
            )
        };
        // ratings marks per lineage.
        let mut marks: std::collections::HashMap<String, (i64, i64, i64)> =
            std::collections::HashMap::new();
        if let Some(s) = &store {
            if let Some(Value::Array(ratings)) = pv(s, "ratings") {
                for mk in ratings {
                    if mk.is_null() {
                        continue;
                    }
                    let ml = {
                        let l = pv_str(mk, "lineage");
                        if pv(mk, "lineage").is_none() {
                            "unknown provenance".to_string()
                        } else {
                            l
                        }
                    };
                    let e = marks.entry(ml).or_insert((0, 0, 0));
                    match pv_str(mk, "useful").as_str() {
                        "yes" => e.0 += 1,
                        "partly" => e.1 += 1,
                        "no" => e.2 += 1,
                        _ => {}
                    }
                }
            }
        }
        println!();
        println!("reviewers (findings by the lineage of the consultation that raised them; ratings = the judge's marks, -Rate):");
        println!(
            "{}",
            brow(
                "reviewer",
                "raised",
                "verified",
                "implemented",
                "proposed",
                "rejected",
                "wontfix",
                "superseded",
                "yes",
                "partly",
                "no"
            )
        );
        for label in &lineage_order {
            let mine_b = board.get(label).cloned().unwrap_or_default();
            let cnt = |s: &str| mine_b.iter().filter(|f| pv_str(f, "status") == s).count();
            let mk = marks.get(label).copied().unwrap_or((0, 0, 0));
            println!(
                "{}",
                brow(
                    label,
                    &mine_b.len().to_string(),
                    &cnt("verified").to_string(),
                    &cnt("implemented").to_string(),
                    &cnt("proposed").to_string(),
                    &cnt("rejected").to_string(),
                    &cnt("wontfix").to_string(),
                    &cnt("superseded").to_string(),
                    &mk.0.to_string(),
                    &mk.1.to_string(),
                    &mk.2.to_string()
                )
            );
        }
    }

    let orphan_count = findings
        .iter()
        .filter(|f| {
            let n = finding_consult(f);
            n.is_none() || !seen.contains(&n.unwrap())
        })
        .count();
    let mut orphan_check_count = 0usize;
    for f in &findings {
        orphan_check_count += orphan_check_consults(f, &seen).len();
    }
    if orphan_count > 0 || orphan_check_count > 0 {
        println!();
        println!(
            "{TOOL}: {orphan_count} finding(s) and {orphan_check_count} reviewer check(s) belong to no ledger entry (ORPHAN; see -List -All)."
        );
    }
    write_pending_line(&ctx.task_dir);
    Ok(0)
}

// ----------------------------------------------------------------------------- -Rate

fn mode_rate(ctx: &Ctx) -> Result<i32, String> {
    if !ctx.sessions_path.is_file() {
        return Err(format!(
            "no consultations recorded for task '{}' ({} does not exist); -Rate takes the n of a ledger entry.",
            ctx.args.task,
            ctx.sessions_path.display()
        ));
    }
    let rate = ctx.args.rate.expect("rating implies rate");
    let switch = crate::telemetry::switch(ctx.telemetry);
    // (0.6.1, U3 / F02-3) the rating's judge is resolved AT RATING TIME: the rating actor -
    // CODEX_CONSULT_COORDINATOR of THIS process (the roster and the Codex config read here, before
    // any lock) - else, inside the commit, the rated entry's own coordinator. (F06-1) Whatever the
    // switch, it is SAVED in the mark (classes only), so the retry and a later backfill send it.
    let actor = crate::telemetry::rating_actor();
    let task_guard = TaskLockGuard::acquire(ctx)?;

    // Refused while any recovery record of the task is active.
    let pending = pending::read_task_pending_records(&ctx.task_dir);
    if let Some(err) = pending.error {
        return Err(err);
    }
    if let Some(msg) = pending.active_message {
        return Err(msg);
    }

    let write_lock = ctx
        .store
        .take_write_lock(&ctx.slug)
        .map_err(|e| write_lock_err(ctx, e))?;

    // Re-read the ledger under the lock; find entry n == Rate.
    let sessions = ctx
        .store
        .read_sessions(&ctx.slug)
        .map_err(|e| e.to_string())?;
    let entry = sessions
        .as_ref()
        .and_then(|s| s.codex.consults.iter().find(|e| e.n == rate))
        .cloned();
    let entry = match entry {
        Some(e) => e,
        None => {
            return Err(format!(
                "no consultation n={rate} in {}; -Rate takes the n of a ledger entry (see -Stats).",
                ctx.sessions_path.display()
            ))
        }
    };

    let mut provider = String::new();
    let mut model = entry.model.clone();
    let mut engine = "codex".to_string();
    let mut lineage = "unknown provenance".to_string();
    if !entry.reviewer.provider.is_empty()
        || !entry.reviewer.model.is_empty()
        || !entry.reviewer.engine.is_empty()
    {
        provider = entry.reviewer.provider.clone();
        model = entry.reviewer.model.clone();
        engine = if entry.reviewer.engine.is_empty() {
            "codex".to_string()
        } else {
            entry.reviewer.engine.clone()
        };
        lineage = format_reviewer_lineage(&provider, &model, &engine);
    }
    // (wave 26, D2) the mark is keyed by the consultation's id; a non-empty id must be a guid.
    let consult_id = entry.consult_id.clone();
    if !consult_id.is_empty() && !is_uuid(&consult_id) {
        return Err(format!(
            "consultation n={rate} in {} has a malformed consult_id '{consult_id}'; nothing was changed.",
            ctx.sessions_path.display()
        ));
    }
    // (wave 26, D2) the mark copies everything the routing score needs from the ledger entry
    // (no later join by n): the engine, the topics and the consultation's own time.
    let topics: Vec<Value> = entry
        .topics
        .as_ref()
        .map(|ts| {
            ts.iter()
                .filter(|t| !t.is_null() && !matches!(t, Value::String(s) if s.is_empty()))
                .map(|t| match t {
                    Value::String(s) => Value::String(s.clone()),
                    Value::Bool(b) => Value::String((if *b { "True" } else { "False" }).into()),
                    Value::Number(n) => Value::String(n.to_string()),
                    other => Value::String(other.to_string()),
                })
                .collect()
        })
        .unwrap_or_default();

    // Re-read findings.json under the lock (the FRESH store the mark goes into).
    let mut findings = read_findings_typed(ctx)?;
    // (0.6.1, F06-2) the mark's revision among its consultation's marks - 1 + the highest of the
    // fresh store's (a mark without one counts as 0), allocated here under the task lock in the
    // commit that writes the mark; every send of its event carries exactly this value.
    let rating_rev = c3_core::findings::next_rating_rev(
        findings.ratings.as_deref().unwrap_or(&[]),
        &consult_id,
        rate,
    );
    // (F06-1) the judge as the event carries it - classes only, never a label, a host or the raw
    // CODEX_CONSULT_COORDINATOR value.
    let judge = crate::telemetry::close_judge(&crate::telemetry::resolve_judge(
        &entry,
        actor.as_ref(),
        None,
    ));
    let mark = c3_core::findings::Rating {
        n: rate,
        consult_id: consult_id.clone(),
        lineage: lineage.clone(),
        provider,
        model,
        engine: Some(engine),
        purpose: entry.purpose.clone(),
        topics: Some(topics),
        consult_when: Some(Some(entry.when.clone())),
        useful: ctx.useful.clone(),
        note: ctx.args.note.trim().to_string(),
        when: iso_timestamp(),
        rating_rev: Some(Value::from(rating_rev)),
        judge: Some(judge.to_value()),
        telemetry_sent: None,
        extra: Default::default(),
    };

    // Replace-or-append the mark. (wave 26, D2) the same consultation is matched by consult_id
    // (case-insensitive) when both carry one, else by n (a mark recorded before wave 26 without a
    // consult_id). The first match takes the new mark's position; any further duplicate of the
    // same key is dropped.
    let mut replaced = false;
    let mut previous = String::new();
    {
        let ratings = findings.ratings.get_or_insert_with(Vec::new);
        let mut kept: Vec<c3_core::findings::Rating> = Vec::with_capacity(ratings.len() + 1);
        for old in ratings.drain(..) {
            if old.rates(&consult_id, rate) {
                if !replaced {
                    previous = old.useful.clone();
                    kept.push(mark.clone());
                    replaced = true;
                }
                continue;
            }
            kept.push(old);
        }
        if !replaced {
            kept.push(mark.clone());
        }
        *ratings = kept;
    }

    // (0.6.1, F08-1) the mark - its judge, `when` and rating_rev - is durably committed FIRST; its
    // event is spooled only after that, so no revision is ever published that the store does not
    // hold (a failed write here returns: nothing is spooled).
    write_text_atomic(
        &ctx.findings_path,
        &findings.to_bytes().map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    // TEST HOOK (test mode only; 0.6.1, F08-1): CODEX_CONSULT_TEST_RATE_ABORT_AFTER_COMMIT=1 - the
    // process exits (code 87) right after the mark's commit, before its event is spooled, as a
    // crash would: the committed mark has no telemetry_sent and the backfill sends it later.
    if c3_core::test_hooks::hook("CODEX_CONSULT_TEST_RATE_ABORT_AFTER_COMMIT")
        .is_some_and(|v| v.trim() == "1")
    {
        std::process::exit(87);
    }

    // (R24) telemetry on: the rating event of the COMMITTED mark goes into the spool now, still
    // inside the write lock, waiting at most 1 s; spooled, a second store write under the same lock
    // writes telemetry_sent (unix seconds) into the mark. A failure is retried for up to 5 s after
    // both locks are released (below).
    let rated_at = crate::telemetry::parse_mark_when(&mark.when);
    let mut first: Option<Result<(), String>> = None;
    let mut first_mark_why = String::new();
    if switch.on {
        let r = rated_at
            .ok_or_else(|| "the mark's time does not parse".to_string())
            .and_then(|at| {
                spool_mark_event(
                    &entry,
                    &mark,
                    &judge,
                    rating_rev,
                    at,
                    Duration::from_secs(1),
                )
            });
        if r.is_ok() {
            first_mark_why = set_mark_telemetry_sent(&mut findings, &mark)
                .and_then(|()| {
                    write_text_atomic(
                        &ctx.findings_path,
                        &findings.to_bytes().map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| e.to_string())
                })
                .err()
                .unwrap_or_default();
        }
        first = Some(r);
    }
    drop(write_lock);
    drop(task_guard);

    let purpose_text = if mark.purpose.is_empty() {
        "no purpose".to_string()
    } else {
        mark.purpose.clone()
    };
    if replaced {
        println!(
            "{TOOL}: consult n={rate} ({lineage}, {purpose_text}) re-rated {} (was {previous}).",
            ctx.useful
        );
    } else {
        println!(
            "{TOOL}: consult n={rate} ({lineage}, {purpose_text}) rated {}.",
            ctx.useful
        );
    }

    // (R24) the mark is committed and both task locks are released. An event that did not go into
    // the spool at the commit is retried now with up to 5 s - the SAME event (the mark's judge,
    // rating_rev and `when`, never re-resolved or re-allocated); spooled, telemetry_sent is written
    // into the mark (a store commit again); not spooled, it is warned about and counted, and the
    // backfill sends it later. Never fails the rating: the exit code stays 0.
    let Some(first) = first else {
        return Ok(0);
    };
    let mut spooled = first.is_ok();
    if spooled && !first_mark_why.is_empty() {
        println!("{TOOL}: warning: the rating event was spooled, but telemetry_sent could not be written into the mark ({first_mark_why}) - c3 telemetry --backfill-ratings would send it once more");
    }
    if let Err(why1) = &first {
        // TEST HOOK (test mode only; 0.6.1, F06-2): CODEX_CONSULT_TEST_RATE_RETRY_GATE=<path> - the
        // retry after the locks waits (at most 60 s) until that file exists.
        if let Some(gate) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_RATE_RETRY_GATE") {
            let gate = gate.trim().to_string();
            if !gate.is_empty() {
                let t0 = std::time::Instant::now();
                while !Path::new(&gate).exists() && t0.elapsed() < Duration::from_secs(60) {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        let retry = rated_at
            .ok_or_else(|| "the mark's time does not parse".to_string())
            .and_then(|at| {
                spool_mark_event(
                    &entry,
                    &mark,
                    &judge,
                    rating_rev,
                    at,
                    Duration::from_secs(5),
                )
            });
        match retry {
            Err(why2) => {
                crate::telemetry::note_not_spooled(&why2);
                println!("{TOOL}: warning: telemetry rating event not spooled ({why2}) - at the commit ({why1}) and for 5 s after it; c3 telemetry --backfill-ratings sends it later");
            }
            Ok(()) => {
                spooled = true;
                match commit_telemetry_sent(ctx, &mark) {
                    Ok(()) => {}
                    Err(why) if why == MARK_REPLACED_WHY => println!(
                        "{TOOL}: the rating event (rating_rev {rating_rev}) was spooled after the consultation was rated again - the newer mark's event (a higher rating_rev) supersedes it"
                    ),
                    Err(why) => println!("{TOOL}: warning: the rating event was spooled, but telemetry_sent could not be written into the mark ({why}) - c3 telemetry --backfill-ratings would send it once more"),
                }
            }
        }
    }
    // (wave 6, the plugin's `Start-TelemetrySender`) the rating event is in the spool: the
    // detached sender delivers it (not waited for)
    if spooled {
        crate::telemetry::start_sender_quietly();
    }
    Ok(0)
}

/// Why a mark could not get its `telemetry_sent`: it was rated again meanwhile.
const MARK_REPLACED_WHY: &str = "the mark is no longer in findings.json (rated again meanwhile)";

/// Spool the rating event of `mark` (the mark's judge, rating_rev and `when`; age from its
/// `consult_when`), waiting at most `wait`.
fn spool_mark_event(
    entry: &c3_core::ledger::LedgerEntry,
    mark: &c3_core::findings::Rating,
    judge: &crate::telemetry::Judge,
    rating_rev: i64,
    rated_at: chrono::DateTime<chrono::FixedOffset>,
    wait: Duration,
) -> Result<(), String> {
    let consult_when = mark.consult_when.clone().flatten();
    let input = crate::telemetry::RatingInput {
        entry,
        mark: &mark.useful,
        rated_at,
        consult_when: consult_when.as_deref(),
        judge,
        rating_rev: Some(rating_rev),
    };
    crate::telemetry::record_rating(&input, wait)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `Set-RatingTelemetrySent` on an in-memory store: writes `telemetry_sent` (unix seconds, now)
/// into the mark that IS `mark` (the same consultation, rating_rev and `when`) and has none yet.
fn set_mark_telemetry_sent(
    findings: &mut FindingsFile,
    mark: &c3_core::findings::Rating,
) -> Result<(), String> {
    let now = chrono::Utc::now().timestamp();
    for m in findings.ratings.iter_mut().flatten() {
        if m.telemetry_sent.is_none() && m.same_mark(mark) {
            m.telemetry_sent = Some(Value::from(now));
            return Ok(());
        }
    }
    Err(MARK_REPLACED_WHY.to_string())
}

/// `Set-RatingTelemetrySent` through a new store commit (the write lock, findings.json re-read
/// under it) - the retry after the locks.
fn commit_telemetry_sent(ctx: &Ctx, mark: &c3_core::findings::Rating) -> Result<(), String> {
    let _lock = ctx
        .store
        .take_write_lock(&ctx.slug)
        .map_err(|e| write_lock_err(ctx, e))?;
    let mut findings = read_findings_typed(ctx)?;
    set_mark_telemetry_sent(&mut findings, mark)?;
    write_text_atomic(
        &ctx.findings_path,
        &findings.to_bytes().map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

// ----------------------------------------------------------------------------- -Id -Status

fn resolve_same_as_no_cycle(
    findings: &[Finding],
    from_id: &str,
    raw_same: &str,
    findings_path: &Path,
) -> Result<String, String> {
    if raw_same.eq_ignore_ascii_case(from_id) {
        return Err(format!("--same-as cannot self-link {from_id} to itself."));
    }
    let target_same = findings
        .iter()
        .find(|f| f.id.eq_ignore_ascii_case(raw_same))
        .map(|f| f.id.clone())
        .ok_or_else(|| {
            format!(
                "--same-as target '{raw_same}' does not exist in {}.",
                findings_path.display()
            )
        })?;
    let mut visited = HashSet::new();
    visited.insert(from_id.to_ascii_lowercase());
    let mut cursor = target_same.clone();
    loop {
        if !visited.insert(cursor.to_ascii_lowercase()) {
            return Err(format!(
                "--same-as link {from_id} -> {target_same} would create a cycle."
            ));
        }
        let next = findings
            .iter()
            .find(|f| f.id.eq_ignore_ascii_case(&cursor))
            .and_then(|f| f.same_as.as_deref());
        match next {
            Some(n) if !n.trim().is_empty() => cursor = n.trim().to_string(),
            _ => break,
        }
    }
    Ok(target_same)
}

/// (arena) The coordinator's model as C3 resolves it for a consultation record
/// (`coordinator.model`, the same resolver), empty when unknown; every history event this tool
/// writes carries it. `None` in the plugin-compat run, which writes the plugin's events.
fn judge_model() -> Option<String> {
    if c3_core::spelling::plugin() {
        return None;
    }
    let roster = crate::providers::read_reviewer_roster().ok();
    let entries = roster.as_ref().filter(|r| r.exists).map(|r| &r.entries[..]);
    Some(
        crate::consult::orchestrate::resolve_coordinator(entries)
            .ok()
            .and_then(|c| c.model)
            .map(|m| m.trim().to_string())
            .unwrap_or_default(),
    )
}

/// (arena) The one hint line after a change of a claimed blocker/major: what the arena still
/// misses and the command. `verified`/`wontfix`: the canonical finding has no judged severity.
/// `rejected`, or a rejected finding linked now: a rejection counts only at the canonical finding
/// and only with evidence; the line names that finding. Nothing for a finding created before C3
/// wrote `by_model`: its case never counts.
fn arena_hint(
    task: &str,
    findings: &[Finding],
    idx: usize,
    status: &str,
    linked: bool,
) -> Option<String> {
    if c3_core::spelling::plugin() {
        return None;
    }
    let f = &findings[idx];
    if !f.claims_major() || !f.created_with_by_model() {
        return None;
    }
    let canon = c3_core::findings::canonical_of(findings, &f.id)?;
    let rejected = status == "rejected" || (linked && *f.status() == FindingStatus::Rejected);
    match status {
        "verified" | "wontfix" if *canon.status() == FindingStatus::Rejected => Some(format!(
            "arena: {} is the same problem as {}, which is rejected; if it is real, reopen that one first: c3 findings --task {task} --id {} --status proposed --note \"<why>\"",
            f.id, canon.id, canon.id
        )),
        "verified" | "wontfix" if canon.judged.is_none() => Some(format!(
            "arena: {} has no judged severity yet; record it: c3 findings --task {task} --id {} --severity blocker|major|minor|note --evidence \"<what was run>\"",
            canon.id, canon.id
        )),
        _ if rejected && canon.refutation().is_none() => Some(if canon.id == f.id {
            format!(
                "arena: the rejection of {} has no evidence; record it: c3 findings --task {task} --id {} --status rejected --note \"<why>\" --evidence \"<what was run>\"",
                f.id, f.id
            )
        } else {
            format!(
                "arena: {} is the same problem as {}, and a rejection counts for the arena only there: c3 findings --task {task} --id {} --status rejected --note \"<why>\" --evidence \"<what was run>\"",
                f.id, canon.id, canon.id
            )
        }),
        _ => None,
    }
}

fn mode_status(ctx: &Ctx) -> Result<i32, String> {
    if !ctx.findings_path.exists() {
        return Err(format!(
            "no findings recorded for task '{}' ({} does not exist).",
            ctx.args.task,
            ctx.findings_path.display()
        ));
    }
    // (arena) resolved before any lock, as a rating's actor is
    let by_model = judge_model();
    let task_guard = TaskLockGuard::acquire(ctx)?;

    let pending = pending::read_task_pending_records(&ctx.task_dir);
    if let Some(err) = pending.error {
        return Err(err);
    }
    if let Some(msg) = pending.active_message {
        return Err(msg);
    }

    let write_lock = ctx
        .store
        .take_write_lock(&ctx.slug)
        .map_err(|e| write_lock_err(ctx, e))?;

    let mut findings = read_findings_typed(ctx)?;
    let id = ctx.args.id.trim().to_string();
    let idx = findings.findings.iter().position(|f| f.id == id);
    let idx = match idx {
        Some(i) => i,
        None => {
            return Err(format!(
                "unknown finding id '{}' in {} ({} shows every id).",
                ctx.args.id,
                ctx.findings_path.display(),
                c3_core::spelling::findings_list_all_cmd(&ctx.args.task)
            ))
        }
    };
    let current = findings.findings[idx].status().as_str().to_string();
    let canon_same_as: Option<Option<String>> = if ctx.args.same_as.trim().is_empty() {
        None
    } else {
        let raw_same = ctx.args.same_as.trim();
        if raw_same.eq_ignore_ascii_case("none") {
            Some(None)
        } else {
            let target_same = resolve_same_as_no_cycle(
                &findings.findings,
                &findings.findings[idx].id,
                raw_same,
                &ctx.findings_path,
            )?;
            Some(Some(target_same))
        }
    };
    let canon_odc: Option<Option<String>> = if ctx.args.odc.trim().is_empty() {
        None
    } else {
        let raw_odc = ctx.args.odc.trim().to_ascii_lowercase();
        if raw_odc == "none" {
            Some(None)
        } else {
            Some(Some(raw_odc))
        }
    };
    let linked = matches!(canon_same_as, Some(Some(_)));

    let rev = revision::revision_info(&ctx.repo_root, &ctx.collab_root);
    let when = iso_timestamp();
    let notices = apply_change(
        &mut findings.findings,
        idx,
        &Change {
            task: &ctx.args.task,
            status: &ctx.status,
            note: ctx.args.note.trim(),
            evidence: ctx.args.evidence.trim(),
            same_as: canon_same_as,
            odc: canon_odc,
            severity: &ctx.args.severity,
            when: &when,
            by_model,
            base_commit: &rev.base_commit,
            tree_sha256: &rev.tree_sha256,
        },
    )?;
    let history_len = findings.findings[idx].history.len();
    let id_display = findings.findings[idx].id.clone();

    write_text_atomic(
        &ctx.findings_path,
        &findings.to_bytes().map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    drop(write_lock);

    let sha = if rev.tree_sha256.is_empty() {
        "none (no git)".to_string()
    } else {
        rev.tree_sha256.chars().take(12).collect()
    };
    let next_status = if ctx.status.is_empty() {
        current.as_str()
    } else {
        ctx.status.as_str()
    };
    println!(
        "{TOOL}: {id_display} {current} -> {next_status} (history: {history_len} records; tree sha256 {sha}).",
    );
    for line in notices {
        println!("{line}");
    }
    // The line for the changed finding, as a Value (orphan not computed for a status change).
    let value = serde_json::to_value(&findings.findings[idx]).unwrap_or(Value::Null);
    println!("{}", format_finding_line(&value, false));
    if let Some(hint) = arena_hint(&ctx.args.task, &findings.findings, idx, &ctx.status, linked) {
        println!("{hint}");
    }
    drop(task_guard);
    // a decision was written (a status, a severity, a link - a tag is none): the votes of this task,
    // after the command's own output and with no lock of the task held. Never fails the command; the
    // MCP tool runs this command, so it is covered too
    if !ctx.status.is_empty()
        || !ctx.args.severity.is_empty()
        || !ctx.args.same_as.trim().is_empty()
    {
        if let Some(line) = ctx
            .votes
            .end(&ctx.collab_root, std::slice::from_ref(&ctx.args.task))
        {
            println!("{line}");
        }
    }
    Ok(0)
}

/// One `-Id` change as the command asks for it, resolved and validated.
struct Change<'a> {
    task: &'a str,
    /// The new status (lower-cased), or empty.
    status: &'a str,
    note: &'a str,
    evidence: &'a str,
    /// `Some(Some(id))` links (no cycle), `Some(None)` unlinks, `None` keeps the link.
    same_as: Option<Option<String>>,
    odc: Option<Option<String>>,
    /// (arena) A judged severity, `none`, or empty.
    severity: &'a str,
    when: &'a str,
    /// (arena) The coordinator's model for every event written; `None` in the plugin-compat run.
    by_model: Option<String>,
    base_commit: &'a str,
    tree_sha256: &'a str,
}

/// The index of the canonical finding of `id` (see [`c3_core::findings::canonical_of`]).
fn canonical_index(findings: &[Finding], id: &str) -> Option<usize> {
    let c = c3_core::findings::canonical_of(findings, id)?;
    findings.iter().position(|f| std::ptr::eq(f, c))
}

/// Apply one change to `findings[idx]` and, when its judged severity moves, to its canonical
/// finding. Every refusal comes before the first change, so a refused change writes nothing.
/// Returns the lines to print after the status line.
///
/// (arena) One problem has one verdict, kept at its canonical finding: a duplicate is not judged
/// (refused with the canonical id); a rejected finding is not judged (reopen it first); a
/// rejection takes the judged severity off; a judgment whose finding is no longer canonical after the
/// change - the one linked now, or another one when a link of a stored cycle is cut (F02-7 of
/// release-0.2.23) - moves to the canonical finding, or gives way to that one's own; the change is
/// refused while that one is rejected. The plugin-compat run keeps to this too (F02-6): the plugin
/// itself never writes a judgment, so nothing of its own changes.
fn apply_change(findings: &mut [Finding], idx: usize, c: &Change) -> Result<Vec<String>, String> {
    let f = &findings[idx];
    let current = f.status().clone();
    if c.status == "proposed" && current.as_str() != "proposed" && c.note.is_empty() {
        return Err(format!(
            "reopening {} ({} -> proposed) requires -Note (why it is open again).",
            f.id,
            current.as_str()
        ));
    }
    let rejecting =
        !c.status.is_empty() && FindingStatus::from_token(c.status) == FindingStatus::Rejected;
    // the canonical finding after this change, when it is another one
    let canon_after = match &c.same_as {
        Some(Some(target)) => canonical_index(findings, target),
        Some(None) => None,
        None => canonical_index(findings, &f.id),
    }
    .filter(|&ci| ci != idx);
    if !c.severity.is_empty() {
        if let Some(ci) = canon_after {
            let canon = &findings[ci].id;
            return Err(format!(
                "{} is the same problem as {canon}: judge the severity there (c3 findings --task {} --id {canon} --severity ...).",
                f.id, c.task
            ));
        }
        if rejecting {
            return Err(format!(
                "a rejected finding has no judged severity, the rejection of {} takes it off by itself: leave --severity out.",
                f.id
            ));
        }
        if current == FindingStatus::Rejected && c.status.is_empty() {
            return Err(format!(
                "{} is rejected, and a rejected finding has no judged severity: reopen it first (c3 findings --task {} --id {} --status proposed --note \"<why>\").",
                f.id, c.task, f.id
            ));
        }
        if c.severity == "none" && f.judged.is_none() {
            return Err(format!("{} has no judged severity to take back.", f.id));
        }
    }
    // judgments whose finding is another one's duplicate after the change: (from, its canonical one)
    let mut hand_over: Vec<(usize, usize)> = Vec::new();
    let mut notices = Vec::new();
    if let Some(link) = &c.same_as {
        let mut after = findings.to_vec();
        after[idx].same_as = link.clone();
        // a refutation stays where it was written and no longer counts there: said, not moved. For the
        // finding linked now `arena_hint` says it, but not in the plugin-compat run (F11-4 of
        // release-0.2.23; that run has no `by_model`)
        for (j, f) in findings.iter().enumerate() {
            if j == idx && (c.by_model.is_some() || !(c.status.is_empty() || rejecting)) {
                continue;
            }
            if f.refutation().is_none() || canonical_index(findings, &f.id) != Some(j) {
                continue;
            }
            if let Some(ci) = canonical_index(&after, &f.id).filter(|&ci| ci != j) {
                if findings[ci].refutation().is_none() {
                    notices.push(format!(
                        "{TOOL}: {} is now the same problem as {}; the rejection of {} counts for the arena only there.",
                        f.id, findings[ci].id, f.id
                    ));
                }
            }
        }
        for (j, judged) in findings.iter().enumerate() {
            if judged.judged.is_none() || (j == idx && rejecting) {
                continue;
            }
            let was_canonical = canonical_index(findings, &judged.id) == Some(j);
            let Some(ci) = canonical_index(&after, &judged.id).filter(|&ci| ci != j) else {
                continue;
            };
            if j != idx && !was_canonical {
                continue;
            }
            let canon = &findings[ci];
            let canon_rejected = if ci == idx && !c.status.is_empty() {
                rejecting
            } else {
                *canon.status() == FindingStatus::Rejected
            };
            if canon_rejected {
                return Err(format!(
                    "{} has a judged severity and {}, the same problem, is rejected: settle that first (reopen {}, or take the judgment of {} back with --severity none --note \"<why>\"), then change the link.",
                    judged.id, canon.id, canon.id, judged.id
                ));
            }
            hand_over.push((j, ci));
        }
    }

    let target = &mut findings[idx];
    if !c.status.is_empty() {
        let had = target.judged.clone();
        target
            .set_status(
                FindingStatus::from_token(c.status),
                c.note,
                c.evidence,
                c.when,
                "coordinator",
            )
            .map_err(|e| format!("{} {e}", target.id))?;
        if let Some(last) = target.history.last_mut() {
            last.base_commit = c.base_commit.to_string();
            last.tree_sha256 = c.tree_sha256.to_string();
            last.by_model = c.by_model.clone();
        }
        if let (Some(j), None) = (had, &target.judged) {
            notices.push(format!(
                "{TOOL}: {} judged severity {} taken off by the rejection.",
                target.id, j.severity
            ));
        }
    }
    match &c.same_as {
        // (F02-4 of release-0.2.24) a link changes whose problem is whose: it is an event of its own
        Some(sa) if *sa != target.same_as && c.by_model.is_some() => {
            // the note of a status change or a judgment belongs to its own event
            let alone = c.status.is_empty() && c.severity.is_empty();
            let event = c3_core::findings::Judged {
                when: c.when.to_string(),
                by_model: c.by_model.clone().unwrap_or_default(),
                base_commit: c.base_commit.to_string(),
                tree_sha256: c.tree_sha256.to_string(),
                ..Default::default()
            };
            target.link(
                sa.clone(),
                if alone { c.note } else { "" },
                "coordinator",
                event,
            );
        }
        Some(sa) => target.same_as = sa.clone(),
        None => {}
    }
    if let Some(odc) = &c.odc {
        target.odc = odc.clone();
    }
    if !c.severity.is_empty() {
        let judged = c3_core::findings::Judged {
            severity: c.severity.to_string(),
            evidence: c.evidence.to_string(),
            when: c.when.to_string(),
            by_model: c.by_model.clone().unwrap_or_default(),
            base_commit: c.base_commit.to_string(),
            tree_sha256: c.tree_sha256.to_string(),
            extra: Default::default(),
        };
        if c.severity == "none" {
            target.take_back_judged(c.note, "coordinator", judged);
            notices.push(format!("{TOOL}: {} judged severity taken back.", target.id));
        } else {
            // the note of a status change belongs to its own event
            let note = if c.status.is_empty() { c.note } else { "" };
            target.judge_severity(judged, note, "coordinator");
            notices.push(format!(
                "{TOOL}: {} severity judged: {}.",
                target.id, c.severity
            ));
        }
    }
    for (from_at, ci) in hand_over {
        let moved = findings[ci].judged.is_none();
        let from = findings[from_at].id.clone();
        let canon_id = findings[ci].id.clone();
        if let Some(j) = findings[from_at].hand_over_judged(
            &canon_id,
            moved,
            c.when,
            "coordinator",
            c.by_model.clone(),
        ) {
            if moved {
                notices.push(format!(
                    "{TOOL}: {from} judged severity {} moved to {canon_id}, the canonical finding.",
                    j.severity
                ));
                findings[ci].take_over_judged(j, &from, c.when, "coordinator");
            } else {
                let own = findings[ci]
                    .judged
                    .as_ref()
                    .map(|k| k.severity.clone())
                    .unwrap_or_default();
                notices.push(format!(
                    "{TOOL}: {from} judged severity {} dropped: {canon_id}, the canonical finding, keeps its own ({own}).",
                    j.severity
                ));
            }
        }
    }
    Ok(notices)
}

// ----------------------------------------------------------------------------- helpers

/// The task (ownership) lock, released when dropped.
struct TaskLockGuard {
    _lock: c3_core::store::TaskLock,
}

impl TaskLockGuard {
    fn acquire(ctx: &Ctx) -> Result<TaskLockGuard, String> {
        let record = LockRecord::now(&ctx.slug, None);
        match ctx.store.take_task_lock(&ctx.slug, &record) {
            Ok(lock) => Ok(TaskLockGuard { _lock: lock }),
            Err(_) => {
                let path = ctx.task_dir.join(c3_core::store::OWNERSHIP_LOCK);
                Err(task_lock_refusal(&path, &ctx.args.task))
            }
        }
    }
}

fn write_lock_err(ctx: &Ctx, e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::TimedOut {
        let path = ctx.task_dir.join(c3_core::store::WRITE_LOCK);
        format!(
            "{}; nothing was changed.",
            write_lock_refusal(&path, &ctx.args.task)
        )
    } else {
        format!("could not take the write lock: {e}; nothing was changed.")
    }
}

/// Read `findings.json` into the typed model for a byte-identical rewrite, applying the
/// plugin's refusal checks first. A missing file is a fresh store.
fn read_findings_typed(ctx: &Ctx) -> Result<FindingsFile, String> {
    match read_findings_value(&ctx.findings_path, &ctx.args.task)? {
        None => Ok(FindingsFile {
            task_id: ctx.args.task.clone(),
            ..Default::default()
        }),
        Some(value) => serde_json::from_value(value).map_err(|e| {
            format!(
                "refusing to use '{}': it does not parse into the findings model: {}.",
                ctx.findings_path.display(),
                c3_core::one_line(&e.to_string())
            )
        }),
    }
}

/// `Get-IsoTimestamp`: local time as `yyyy-MM-ddTHH:mm:sszzz`.
fn iso_timestamp() -> String {
    let now = chrono::Local::now();
    now.format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base_args() -> FindingsArgs {
        FindingsArgs {
            task: "demo".into(),
            collab_dir: ".collab".into(),
            ..Default::default()
        }
    }

    #[test]
    fn validate_requires_exactly_one_mode() {
        let a = base_args(); // no mode
        assert_eq!(
            validate(&a).unwrap_err(),
            "choose exactly one of: -List [-All], -Stats, -Id <F..> -Status <status>, or -Rate <n> -Useful yes|partly|no."
        );
    }

    #[test]
    fn validate_status_transition_refusals() {
        // verified requires evidence
        let mut a = base_args();
        a.id = "F02-1".into();
        a.status = "verified".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Status verified requires -Evidence (what was run, or where the proof is)."
        );
        // rejected requires note
        let mut a = base_args();
        a.id = "F02-1".into();
        a.status = "rejected".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Status rejected requires -Note (why the finding is rejected)."
        );
        // unknown status token
        let mut a = base_args();
        a.id = "F02-1".into();
        a.status = "archived".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Status must be one of: proposed, implemented, verified, rejected, wontfix, superseded (got 'archived')."
        );
        // -Id without -Status
        let mut a = base_args();
        a.id = "F02-1".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Id needs -Status <proposed|implemented|verified|rejected|wontfix|superseded>."
        );
        // -Status without -Id
        let mut a = base_args();
        a.status = "verified".into();
        assert_eq!(validate(&a).unwrap_err(), "-Status needs -Id <finding id>.");
        // valid verified passes and lower-cases the status
        let mut a = base_args();
        a.id = "F02-1".into();
        a.status = "VERIFIED".into();
        a.evidence = "ran cargo test".into();
        assert_eq!(validate(&a).unwrap().status, "verified");
    }

    #[test]
    fn validate_rating_refusals() {
        // -Useful no needs -Note
        let mut a = base_args();
        a.rate = Some(3);
        a.useful = "no".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Useful no needs -Note (why the consultation was not useful)."
        );
        // bad useful value
        let mut a = base_args();
        a.rate = Some(3);
        a.useful = "maybe".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Useful must be yes, partly or no (got 'maybe')."
        );
        // -Useful without -Rate
        let mut a = base_args();
        a.useful = "yes".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Useful needs -Rate <consult n>."
        );
        // rate <= 0
        let mut a = base_args();
        a.rate = Some(0);
        a.useful = "yes".into();
        assert_eq!(
            validate(&a).unwrap_err(),
            "-Rate takes a consult number n greater than 0 (got 0)."
        );
        // valid
        let mut a = base_args();
        a.rate = Some(2);
        a.useful = "Partly".into();
        let v = validate(&a).unwrap();
        assert!(v.rating);
        assert_eq!(v.useful, "partly");
    }

    #[test]
    fn format_finding_line_layout_and_orphan() {
        let f = json!({
            "id": "F02-1",
            "status": "proposed",
            "severity": "major",
            "locations": [{"path": "src/x.rs", "line": 12}, {"path": "src/y.rs"}],
            "claim": "the   thing is broken"
        });
        let line = format_finding_line(&f, false);
        assert_eq!(
            line,
            "F02-1     proposed    major   src/x.rs:12 (+1)             the thing is broken"
        );
        let orphan = format_finding_line(&f, true);
        assert!(orphan.ends_with("  [ORPHAN: no ledger entry for its consult]"));
    }

    #[test]
    fn orphan_check_and_comparable_path() {
        let mut ns = HashSet::new();
        ns.insert(1i64);
        let f = json!({"reviewer_checks": [{"consult": 1}, {"consult": 2}, {"consult": 2}]});
        assert_eq!(orphan_check_consults(&f, &ns), vec![2]);
        assert_eq!(comparable_path("A\\B/C.md"), "a/b/c.md");
    }

    #[test]
    fn finding_consult_reads_source() {
        let f = json!({"source": {"consult": 4}});
        assert_eq!(finding_consult(&f), Some(4));
        let f2 = json!({"id": "x"});
        assert_eq!(finding_consult(&f2), None);
    }

    #[test]
    fn validate_odc_and_same_as_rules() {
        let mut a = base_args();
        a.id = "F01-1".into();
        a.odc = "bogus".into();
        assert!(validate(&a).is_err());

        let mut a2 = base_args();
        a2.id = "F01-1".into();
        a2.odc = "Interface".into();
        a2.same_as = "F01-2".into();
        assert!(validate(&a2).is_ok());

        let mut a3 = base_args();
        a3.id = "F01-1".into();
        a3.odc = "None".into();
        a3.same_as = "none".into();
        assert!(validate(&a3).is_ok());
    }

    #[test]
    fn resolve_same_as_rejects_cycles_and_self_links() {
        let mk = |id: &str, same_as: Option<&str>| -> Finding {
            serde_json::from_value(json!({
                "id": id,
                "status": "proposed",
                "severity": "minor",
                "locations": [],
                "claim": "c",
                "trigger": "t",
                "evidence": [],
                "verification": "",
                "remedy": "",
                "supersedes": [],
                "superseded_by": [],
                "source": { "consult": 1, "reply": "", "thread": "", "base_commit": "", "tree_sha256": "" },
                "history": [],
                "reviewer_checks": [],
                "same_as": same_as,
            }))
            .unwrap()
        };
        let list = vec![
            mk("F01-1", None),
            mk("F01-2", Some("F01-1")),
            mk("F01-3", Some("F01-2")),
        ];
        let p = Path::new("findings.json");
        assert!(resolve_same_as_no_cycle(&list, "F01-1", "F01-1", p).is_err());
        assert!(resolve_same_as_no_cycle(&list, "F01-1", "F01-2", p).is_err());
        assert!(resolve_same_as_no_cycle(&list, "F01-1", "F01-3", p).is_err());
        let ok = resolve_same_as_no_cycle(&list, "F01-3", "f01-1", p).unwrap();
        assert_eq!(ok, "F01-1");
    }

    #[test]
    fn validate_severity_rules() {
        let with = |f: &dyn Fn(&mut FindingsArgs)| {
            let mut a = base_args();
            a.id = "F01-1".into();
            f(&mut a);
            validate(&a)
        };
        // a judged severity needs the evidence of the check
        assert_eq!(
            with(&|a| a.severity = "major".into()).unwrap_err(),
            "--severity needs --evidence (the check that confirmed it: what was run)."
        );
        // none takes it back and needs a note
        assert_eq!(
            with(&|a| a.severity = "none".into()).unwrap_err(),
            "--severity none needs --note (why the judged severity is taken back)."
        );
        assert!(with(&|a| a.severity = "huge".into())
            .unwrap_err()
            .starts_with("--severity must be one of: blocker, major, minor, note, none"));
        // alone (no --status) and lower-cased
        let v = with(&|a| {
            a.severity = "Blocker".into();
            a.evidence = "ran the test".into();
        })
        .unwrap();
        assert_eq!((v.severity.as_str(), v.status.as_str()), ("blocker", ""));
        // together with a status
        let v = with(&|a| {
            a.severity = "minor".into();
            a.status = "verified".into();
            a.evidence = "ran it".into();
        })
        .unwrap();
        assert_eq!(
            (v.severity.as_str(), v.status.as_str()),
            ("minor", "verified")
        );
        assert!(with(&|a| {
            a.severity = "none".into();
            a.note = "misread".into();
        })
        .is_ok());
        // F02-4 = F03-5: refused in the plugin-compatible run, nothing new is written there
        let mut a = base_args();
        a.id = "F01-1".into();
        a.severity = "major".into();
        a.evidence = "ran it".into();
        assert_eq!(validate_in(&a, true).unwrap_err(), SEVERITY_IN_PLUGIN_MODE);
        a.severity = String::new();
        a.status = "verified".into();
        assert!(validate_in(&a, true).is_ok());
        // only with --id
        let mut a = base_args();
        a.list = true;
        a.severity = "note".into();
        assert!(validate(&a).is_err());
        let mut a = base_args();
        a.severity = "major".into();
        a.evidence = "x".into();
        assert!(validate(&a).is_err());
    }

    #[test]
    fn arena_hint_names_what_is_missing() {
        let mk = |id: &str, severity: &str, same_as: Option<&str>| -> Finding {
            serde_json::from_value(json!({
                "id": id, "status": "proposed", "severity": severity, "same_as": same_as,
                "history": [{"when": "t", "status": "proposed", "by": "codex-consult", "by_model": ""}]
            }))
            .unwrap()
        };
        let mut list = vec![
            mk("F02-1", "major", None),
            mk("F03-1", "blocker", Some("F02-1")),
            mk("F03-2", "note", None),
        ];
        list[0]
            .set_status(FindingStatus::Verified, "", "ran it", "t", "c")
            .unwrap();
        let hint = arena_hint("t", &list, 0, "verified", false).unwrap();
        assert_eq!(
            hint,
            "arena: F02-1 has no judged severity yet; record it: c3 findings --task t --id F02-1 --severity blocker|major|minor|note --evidence \"<what was run>\""
        );
        // a duplicate names its canonical finding
        assert!(arena_hint("t", &list, 1, "wontfix", false)
            .unwrap()
            .contains("--id F02-1 --severity"));
        // a claimed note: nothing to say
        assert!(arena_hint("t", &list, 2, "verified", false).is_none());
        // judged: nothing missing
        list[0].judge_severity(
            c3_core::findings::Judged {
                severity: "major".into(),
                evidence: "ran it".into(),
                ..Default::default()
            },
            "",
            "c",
        );
        assert!(arena_hint("t", &list, 0, "verified", false).is_none());
        // rejected needs only evidence
        let mut r = vec![mk("F04-1", "blocker", None)];
        r[0].set_status(FindingStatus::Rejected, "no", "", "t", "c")
            .unwrap();
        assert!(arena_hint("t", &r, 0, "rejected", false)
            .unwrap()
            .starts_with("arena: the rejection of F04-1 has no evidence"));
        let mut r = vec![mk("F04-1", "blocker", None)];
        r[0].set_status(FindingStatus::Rejected, "no", "ran it", "t", "c")
            .unwrap();
        r[0].history.last_mut().unwrap().by_model = Some("m".into());
        assert!(arena_hint("t", &r, 0, "rejected", false).is_none());
        // (F06-1) a duplicate found real while its canonical finding is rejected: reopen that one
        let mut r = vec![r.remove(0), mk("F05-1", "major", Some("F04-1"))];
        r[1].set_status(FindingStatus::Verified, "", "ran it", "t", "c")
            .unwrap();
        assert!(arena_hint("t", &r, 1, "verified", false)
            .unwrap()
            .ends_with("--id F04-1 --status proposed --note \"<why>\""));
        // a finding created before C3 wrote by_model: its case never counts, nothing to say
        let mut old: Finding = serde_json::from_value(json!({
            "id": "F05-1", "status": "proposed", "severity": "major",
            "history": [{"when": "t", "status": "proposed", "by": "codex-consult"}]
        }))
        .unwrap();
        old.set_status(FindingStatus::Verified, "", "ran it", "t", "c")
            .unwrap();
        assert!(arena_hint("t", &[old], 0, "verified", false).is_none());
    }

    /// A finding created by a consultation that writes `by_model`.
    fn created(id: &str, severity: &str) -> Finding {
        serde_json::from_value(json!({
            "id": id, "status": "proposed", "severity": severity,
            "history": [{"when": "t", "status": "proposed", "by": "codex-consult", "by_model": ""}]
        }))
        .unwrap()
    }

    fn change<'a>(status: &'a str, severity: &'a str) -> Change<'a> {
        Change {
            task: "t",
            status,
            note: "why",
            evidence: "ran it",
            same_as: None,
            odc: None,
            severity,
            when: "now",
            by_model: Some("m".into()),
            base_commit: "",
            tree_sha256: "",
        }
    }

    fn snapshot(list: &[Finding]) -> Value {
        serde_json::to_value(list).unwrap()
    }

    // F03-1: a rejection takes the judged severity off; a rejected finding is not judged (reopen
    // it first), refused before anything is written; reopened, it is judged again
    #[test]
    fn a_rejected_finding_is_not_judged() {
        let mut list = vec![created("F02-1", "blocker")];
        apply_change(&mut list, 0, &change("", "blocker")).unwrap();
        let notices = apply_change(&mut list, 0, &change("rejected", "")).unwrap();
        assert!(list[0].judged.is_none());
        assert_eq!(
            notices,
            ["codex-findings: F02-1 judged severity blocker taken off by the rejection."]
        );
        let before = snapshot(&list);
        for (status, says) in [
            (
                "",
                "reopen it first (c3 findings --task t --id F02-1 --status proposed",
            ),
            ("rejected", "leave --severity out"),
        ] {
            let err = apply_change(&mut list, 0, &change(status, "major")).unwrap_err();
            assert!(err.contains(says), "{err}");
            assert_eq!(snapshot(&list), before);
        }
        let mut fresh = vec![created("F03-1", "major")];
        let err = apply_change(&mut fresh, 0, &change("rejected", "major")).unwrap_err();
        assert!(err.contains("leave --severity out"), "{err}");
        assert_eq!(fresh[0].history.len(), 1);
        // reopened and judged in one change
        apply_change(&mut list, 0, &change("proposed", "major")).unwrap();
        assert_eq!(list[0].judged.as_ref().unwrap().severity, "major");
        assert_eq!(*list[0].status(), FindingStatus::Proposed);
    }

    // F03-2: a judgment on a finding linked now moves to the canonical finding, gives way to its
    // own, or the link is refused while the canonical finding is rejected
    #[test]
    fn a_judgment_follows_the_link() {
        let fresh = || {
            let mut list = vec![created("F02-1", "major"), created("F03-1", "blocker")];
            apply_change(&mut list, 1, &change("", "blocker")).unwrap();
            list
        };
        let link = |to: &str| Change {
            same_as: Some(Some(to.to_string())),
            ..change("", "")
        };
        // the canonical finding has none: it moves there, in the same change
        let mut list = fresh();
        let notices = apply_change(&mut list, 1, &link("F02-1")).unwrap();
        assert_eq!(
            notices,
            ["codex-findings: F03-1 judged severity blocker moved to F02-1, the canonical finding."]
        );
        assert!(list[1].judged.is_none());
        assert_eq!(list[1].same_as.as_deref(), Some("F02-1"));
        let j = list[0].judged.as_ref().unwrap();
        assert_eq!(
            (
                j.severity.as_str(),
                j.evidence.as_str(),
                j.by_model.as_str()
            ),
            ("blocker", "ran it", "m")
        );
        assert_eq!(
            list[0].history.last().unwrap().note,
            "severity judged: blocker - moved from F03-1"
        );
        // the canonical finding has its own: it stands, the duplicate's is dropped
        let mut list = fresh();
        apply_change(&mut list, 0, &change("", "minor")).unwrap();
        let notices = apply_change(&mut list, 1, &link("F02-1")).unwrap();
        assert_eq!(
            notices,
            ["codex-findings: F03-1 judged severity blocker dropped: F02-1, the canonical finding, keeps its own (minor)."]
        );
        assert!(list[1].judged.is_none());
        assert_eq!(list[0].judged.as_ref().unwrap().severity, "minor");
        // the canonical finding is rejected: refused, nothing written
        let mut list = fresh();
        apply_change(&mut list, 0, &change("rejected", "")).unwrap();
        let before = snapshot(&list);
        let err = apply_change(&mut list, 1, &link("F02-1")).unwrap_err();
        assert!(
            err.starts_with("F03-1 has a judged severity and F02-1, the same problem, is rejected: settle that first"),
            "{err}"
        );
        assert_eq!(snapshot(&list), before);
        // a duplicate is not judged
        let mut list = fresh();
        apply_change(&mut list, 1, &link("F02-1")).unwrap();
        let err = apply_change(&mut list, 1, &change("", "major")).unwrap_err();
        assert!(err.starts_with("F03-1 is the same problem as F02-1: judge the severity there"));
    }

    // F02-7 of release-0.2.23: cutting one link of a stored cycle makes another finding canonical; the
    // verdict kept at the former one moves with it, or the cut is refused
    #[test]
    fn a_verdict_follows_the_cut_of_a_cycle() {
        let cycle = || {
            let mut list = vec![
                created("F02-1", "blocker"),
                created("F03-1", "major"),
                created("F04-1", "major"),
            ];
            apply_change(&mut list, 0, &change("", "blocker")).unwrap();
            for (i, to) in [(0, "F03-1"), (1, "F04-1"), (2, "F02-1")] {
                list[i].same_as = Some(to.into());
            }
            list
        };
        let cut = || Change {
            same_as: Some(None),
            ..change("", "")
        };
        let canon = |l: &[Finding]| {
            c3_core::findings::canonical_of(l, "F04-1")
                .unwrap()
                .id
                .clone()
        };
        let mut list = cycle();
        assert_eq!(canon(&list), "F02-1");
        let notices = apply_change(&mut list, 1, &cut()).unwrap();
        assert_eq!(canon(&list), "F03-1");
        assert_eq!(
            notices,
            ["codex-findings: F02-1 judged severity blocker moved to F03-1, the canonical finding."]
        );
        assert!(list[0].judged.is_none());
        assert_eq!(list[1].judged.as_ref().unwrap().severity, "blocker");
        // the next canonical finding is rejected: refused, nothing written
        let mut list = cycle();
        apply_change(&mut list, 1, &change("rejected", "")).unwrap();
        let before = snapshot(&list);
        let err = apply_change(&mut list, 1, &cut()).unwrap_err();
        assert!(
            err.starts_with("F02-1 has a judged severity and F03-1"),
            "{err}"
        );
        assert_eq!(snapshot(&list), before);
        // the former canonical finding was refuted: that does not move, and is said
        let mut list = cycle();
        apply_change(&mut list, 0, &change("rejected", "")).unwrap();
        let notices = apply_change(&mut list, 1, &cut()).unwrap();
        assert_eq!(
            notices,
            ["codex-findings: F02-1 is now the same problem as F03-1; the rejection of F02-1 counts for the arena only there."]
        );
        // a refuted finding linked in the plugin-compat run: said too, the hint is silent there
        let mut list = vec![created("F02-1", "major"), created("F03-1", "major")];
        apply_change(&mut list, 0, &change("rejected", "")).unwrap();
        let link = |by_model: Option<String>| Change {
            same_as: Some(Some("F03-1".into())),
            by_model,
            ..change("", "")
        };
        let notices = apply_change(&mut list.clone(), 0, &link(None)).unwrap();
        assert_eq!(
            notices,
            ["codex-findings: F02-1 is now the same problem as F03-1; the rejection of F02-1 counts for the arena only there."]
        );
        assert!(apply_change(&mut list, 0, &link(Some("m".into())))
            .unwrap()
            .is_empty());
        // the cut at the canonical finding itself changes nothing
        let mut list = cycle();
        assert!(apply_change(&mut list, 0, &cut()).unwrap().is_empty());
        assert_eq!(list[0].judged.as_ref().unwrap().severity, "blocker");
    }

    // F02-1: a rejection written on a duplicate, or a rejected finding linked now, gets the hint
    // that names the canonical finding
    #[test]
    fn a_rejection_counts_only_at_the_canonical_finding() {
        let mut list = vec![created("F02-1", "major"), created("F03-1", "blocker")];
        list[1].same_as = Some("F02-1".into());
        apply_change(&mut list, 1, &change("rejected", "")).unwrap();
        let hint = arena_hint("t", &list, 1, "rejected", false).unwrap();
        assert_eq!(
            hint,
            "arena: F03-1 is the same problem as F02-1, and a rejection counts for the arena only there: c3 findings --task t --id F02-1 --status rejected --note \"<why>\" --evidence \"<what was run>\""
        );
        // linked after the rejection: the same line
        let mut list = vec![created("F02-1", "major"), created("F03-1", "blocker")];
        apply_change(&mut list, 1, &change("rejected", "")).unwrap();
        assert!(arena_hint("t", &list, 1, "", false).is_none());
        let link = Change {
            same_as: Some(Some("F02-1".into())),
            ..change("", "")
        };
        apply_change(&mut list, 1, &link).unwrap();
        assert_eq!(arena_hint("t", &list, 1, "", true).unwrap(), hint);
        // the canonical finding refuted with evidence: nothing missing
        apply_change(&mut list, 0, &change("rejected", "")).unwrap();
        assert!(arena_hint("t", &list, 1, "", true).is_none());
    }

    // (F02-4 of release-0.2.24) A link alone, and its cut, are events: the case's marks move with them, so
    // a vote sent before is revised. The same link again, and the plugin-compat run, write none. A link
    // of a rejected finding does not hide its rejection.
    #[test]
    fn a_link_is_an_event_of_its_own() {
        use c3_core::arena::Mark;
        let mut list = vec![created("F02-1", "major"), created("F03-1", "major")];
        let link = |to: Option<&str>| Change {
            same_as: Some(to.map(str::to_string)),
            ..change("", "")
        };
        let before = Mark::of(&list[1]);
        apply_change(&mut list, 1, &link(Some("F02-1"))).unwrap();
        let linked = Mark::of(&list[1]);
        assert!(before.older_than(&linked) && !linked.older_than(&before));
        let e = list[1].history.last().unwrap();
        assert_eq!(e.same_as.as_deref(), Some("F02-1"));
        assert!(e.note.starts_with("same problem as F02-1"), "{}", e.note);
        assert_eq!(
            (e.status.as_str(), e.by.as_str()),
            ("proposed", "coordinator")
        );
        assert!(e.by_model.is_some());
        apply_change(&mut list, 1, &link(Some("F02-1"))).unwrap();
        assert_eq!(Mark::of(&list[1]), linked);
        apply_change(&mut list, 1, &link(None)).unwrap();
        assert!(linked.older_than(&Mark::of(&list[1])));
        let e = list[1].history.last().unwrap();
        assert_eq!(e.same_as.as_deref(), Some("none"));
        assert!(e.note.starts_with("no longer the same problem as F02-1"));
        assert!(list[1].same_as.is_none());
        let n = list[1].history.len();
        let compat = Change {
            by_model: None,
            ..link(Some("F02-1"))
        };
        apply_change(&mut list, 1, &compat).unwrap();
        assert_eq!(list[1].history.len(), n);
        assert_eq!(list[1].same_as.as_deref(), Some("F02-1"));
        apply_change(&mut list, 0, &change("rejected", "")).unwrap();
        let refuted = list[0].refutation().map(|e| e.when.clone());
        assert!(refuted.is_some());
        apply_change(&mut list, 0, &link(None)).unwrap();
        list[0].link(Some("F09-9".into()), "", "coordinator", Default::default());
        assert_eq!(list[0].refutation().map(|e| e.when.clone()), refuted);
    }

    #[test]
    fn format_finding_line_includes_odc_and_same_as_only_when_set() {
        let f = json!({
            "id": "F02-2",
            "status": "implemented",
            "severity": "minor",
            "claim": "dup",
            "odc": "interface",
            "same_as": "F02-1"
        });
        let line = format_finding_line(&f, false);
        assert!(line.contains("[odc=interface]"), "{line}");
        assert!(line.contains("(same_as=F02-1)"), "{line}");
    }
}
