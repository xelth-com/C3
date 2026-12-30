//! The detached-run status file and its readers (wave 25, R12): a port of the pure-logic
//! parts of `codex-consult-detached.ps1` — `Get-DetachedPaths`, `ConvertTo-DetachedRecord`,
//! `Read-DetachedStatus`, `Get-DetachedJudgement`, `Format-DetachedSpan`,
//! `Format-DetachedListLine`, `Get-DetachedPhrase` — plus `Get-DetachedBudget`.
//!
//! A detached run's state lives in `<task>/.consult.detached-<id8>.status.json` (atomic
//! replace); its console output in the sibling `.log`. Both names start with `.consult.` so the
//! collab snapshot leaves them out. Readers judge a record that is not `done` by its background's
//! liveness (pid + start time, on this host).

use c3_core::run_fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::liveness::proc::pid_alive;

pub const STATUS_VERSION: i64 = 1;
/// A `starting` record without a pid reads "starting" this long, then "never started".
pub const START_GRACE_SEC: i64 = 60;
/// `-Status -Prune` removes done/died runs after this many days.
pub const PRUNE_DAYS: i64 = 7;

/// A member's state (`$script:DetachedMemberStates`).
pub const MEMBER_STATES: &[&str] = &[
    "pending",
    "running",
    "usable",
    "failed",
    "skipped",
    "killed",
    "blocked",
    "commit_blocked",
    "orphan",
    "cancelled",
];
/// The member states that count as "finished".
pub const MEMBER_DONE: &[&str] = &[
    "usable",
    "failed",
    "killed",
    "blocked",
    "commit_blocked",
    "orphan",
    "cancelled",
];

/// One entry of a record's `members[]` (every field, in canonical order).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DetachedMember {
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub lineage: String,
    #[serde(default = "default_pending")]
    pub state: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub wall_seconds: Option<f64>,
    #[serde(default)]
    pub n: Option<i64>,
    #[serde(default)]
    pub handoff: String,
    #[serde(default)]
    pub reply: String,
}

fn default_pending() -> String {
    "pending".to_string()
}

fn default_run() -> String {
    "run".to_string()
}

/// The detached-run status record (`status_version 1`), fields in canonical order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetachedRecord {
    #[serde(default = "default_version")]
    pub status_version: i64,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub id8: String,
    #[serde(default)]
    pub task: String,
    #[serde(default = "default_run")]
    pub kind: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub exit: Option<i64>,
    #[serde(default)]
    pub started: Option<String>,
    #[serde(default)]
    pub updated: Option<String>,
    #[serde(default)]
    pub finished: Option<String>,
    #[serde(default)]
    pub wall_seconds: Option<f64>,
    #[serde(default)]
    pub pid: Option<i64>,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub budget_sec: i64,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub reply_name: String,
    #[serde(default)]
    pub brief: String,
    #[serde(default)]
    pub members: Vec<DetachedMember>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub log: String,
    /// The foreground's base64 CLIXML-equivalent argument blob (only in `starting`); the
    /// background's self-reports drop it (`None`).
    #[serde(default)]
    pub args: Option<String>,
    /// (bridge reliability) What is known about an abnormal end: written by the background on a
    /// failed terminal write, or by the first reader (`--status`/`--wait`) that judges the run
    /// `died` because its background was killed and never wrote one. Absent on a clean run.
    #[serde(default)]
    pub death: Option<DeathRecord>,
    /// (0.4.0) When the operator cancelled the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancelled: Option<String>,
    /// (0.4.0) What of a cancelled run could not be released: while something is here, it is not
    /// cancelled in full and `--cancel` may be repeated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_released: Vec<String>,
    /// (F11-11) The engine stream of the turn the run is in (or ended in), persisted on every turn
    /// transition of a detached single run - so a reader of a run whose bridge was killed still
    /// finds it. Absent until the first turn starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<StreamNote>,
}

/// (F11-11) The engine stream a run names for its current turn: whose run it is (its consult id and
/// handoff number), which turn, the stream file and a hint where its reply or salvage lies.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct StreamNote {
    #[serde(default)]
    pub consult_id: String,
    #[serde(default)]
    pub handoff: String,
    #[serde(default)]
    pub turn: String,
    #[serde(default)]
    pub events_file: String,
    #[serde(default)]
    pub partial_hint: String,
}

/// (bridge reliability) The post-mortem of a detached run: what is known about how it ended, so a
/// `died`/failed run is not a silent `running` freeze. Written once (a reader never overwrites an
/// existing one or a newer `done`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DeathRecord {
    /// `background` (the run's own terminal write) or `reader` (a `--status`/`--wait` that found it
    /// dead on disk).
    #[serde(default)]
    pub recorded_by: String,
    /// When this record was written (RFC3339, UTC).
    #[serde(default)]
    pub recorded_at: String,
    /// Which side vanished, by the existing liveness checks: `bridge` (the detached background),
    /// `engine` (the reviewer child), `both`, `neither`, or `unknown`.
    #[serde(default)]
    pub vanished: String,
    /// The child engine's exit code, when the supervisor saw one (else `null`).
    #[serde(default)]
    pub child_exit: Option<i64>,
    /// Elapsed wall time from the run's `started` to this judgement (seconds, one decimal).
    #[serde(default)]
    pub elapsed_sec: Option<f64>,
    /// The engine event stream's last event time (its last line's timestamp), when readable.
    #[serde(default)]
    pub last_event: String,
    /// The engine event stream file's modification time (local wall-clock), when readable.
    #[serde(default)]
    pub events_mtime: String,
    /// The engine event stream file (as the pending record names it), when known.
    #[serde(default)]
    pub events_file: String,
    /// The sanitized tail of the console log (at most [`DEATH_LOG_TAIL_LINES`] lines).
    #[serde(default)]
    pub log_tail: Vec<String>,
    /// The recovery hint, when the raw stream may hold a usable partial reply (its exact path and
    /// the "it may hold a usable reply" phrasing, reused from [`crate::liveness::pending`]).
    #[serde(default)]
    pub partial_hint: String,
}

/// The console log tail kept in a death record.
pub const DEATH_LOG_TAIL_LINES: usize = 20;

/// The pure inputs of [`build_death_record`]: everything already read from disk and judged, so the
/// builder itself touches no file and no clock.
pub struct DeathInputs<'a> {
    /// `background` or `reader`.
    pub recorded_by: &'a str,
    pub now: DateTime<Utc>,
    /// The run's `started` string (for the elapsed time).
    pub started: Option<&'a str>,
    /// Is the detached background (the bridge) still alive on this host?
    pub bridge_alive: bool,
    /// Is a reviewer (engine child / survivor) still alive? `None` = no engine evidence on disk.
    pub engine_alive: Option<bool>,
    pub child_exit: Option<i64>,
    /// The raw console log text (the builder redacts it and keeps the last lines).
    pub log_text: &'a str,
    pub events_file: &'a str,
    pub events_mtime: Option<DateTime<Utc>>,
    pub last_event: &'a str,
    pub partial_hint: &'a str,
}

/// Build the death record from already-gathered inputs (pure: redacts the log, keeps its tail,
/// computes the elapsed time and decides which side vanished).
pub fn build_death_record(i: DeathInputs) -> DeathRecord {
    let elapsed = i.started.and_then(parse_when).map(|s| {
        let secs = (i.now - s.with_timezone(&Utc)).num_milliseconds() as f64 / 1000.0;
        (secs.max(0.0) * 10.0).round() / 10.0
    });
    let text = match crate::pack::redact::ready() {
        _ if i.log_text.is_empty() => String::new(),
        Ok(()) => crate::pack::redact::redact(i.log_text).0,
        Err(why) => format!("(left out, it could not be checked for secrets: {why})"),
    };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.len() > DEATH_LOG_TAIL_LINES {
        lines = lines.split_off(lines.len() - DEATH_LOG_TAIL_LINES);
    }
    let vanished = match (i.bridge_alive, i.engine_alive) {
        (false, Some(false)) => "both",
        (false, Some(true)) => "bridge",
        (false, None) => "bridge",
        (true, Some(false)) => "engine",
        (true, Some(true)) => "neither",
        (true, None) => "unknown",
    }
    .to_string();
    DeathRecord {
        recorded_by: i.recorded_by.to_string(),
        recorded_at: i.now.to_rfc3339(),
        vanished,
        child_exit: i.child_exit,
        elapsed_sec: elapsed,
        last_event: i.last_event.to_string(),
        events_mtime: i
            .events_mtime
            .map(|m| {
                m.with_timezone(&chrono::Local)
                    .format("%Y-%m-%dT%H:%M:%S%:z")
                    .to_string()
            })
            .unwrap_or_default(),
        events_file: i.events_file.to_string(),
        log_tail: lines,
        partial_hint: i.partial_hint.to_string(),
    }
}

fn default_version() -> i64 {
    STATUS_VERSION
}

impl Default for DetachedRecord {
    fn default() -> Self {
        DetachedRecord {
            status_version: STATUS_VERSION,
            id: String::new(),
            id8: String::new(),
            task: String::new(),
            kind: "run".into(),
            state: String::new(),
            exit: None,
            started: None,
            updated: None,
            finished: None,
            wall_seconds: None,
            pid: None,
            start_time: None,
            host: String::new(),
            budget_sec: 0,
            purpose: String::new(),
            reply_name: String::new(),
            brief: String::new(),
            members: Vec::new(),
            summary: String::new(),
            log: String::new(),
            args: None,
            death: None,
            cancelled: None,
            not_released: Vec::new(),
            stream: None,
        }
    }
}

/// The files of a detached run.
pub struct DetachedPaths {
    pub id8: String,
    pub status: PathBuf,
    pub log: PathBuf,
    pub prompt: PathBuf,
}

/// `Get-DetachedPaths`: the status/log/prompt files for a detach id (`id8` = the first 8 hex
/// digits, lowercased).
pub fn detached_paths(task_dir: &Path, id: &str) -> DetachedPaths {
    let mut id8: String = id.replace('-', "");
    if id8.len() > 8 {
        id8.truncate(8);
    }
    let id8 = id8.to_lowercase();
    DetachedPaths {
        status: task_dir.join(format!(".consult.detached-{id8}.status.json")),
        log: task_dir.join(format!(".consult.detached-{id8}.log")),
        prompt: task_dir.join(format!(".consult.detached-{id8}.prompt.txt")),
        id8,
    }
}

/// `Read-DetachedStatus`: `(record, error)`. `Ok(Some)` = a usable record; `Ok(None)` = the file
/// is absent; `Err` = present but unusable (empty/unparseable/not an object/no id/bad state).
pub fn read_detached_status(path: &Path) -> Result<Option<DetachedRecord>, String> {
    if !run_fs::is_file(path) {
        return Ok(None);
    }
    let text = run_fs::read_bounded_text(path).unwrap_or_default();
    let why = |w: &str| format!("the status file '{}' cannot be used: {w}", path.display());
    if text.trim().is_empty() {
        return Err(why("it is empty or could not be read"));
    }
    let v: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => return Err(why(&format!("it does not parse: {e}"))),
    };
    if !v.is_object() {
        return Err(why("it is not a JSON object"));
    }
    let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
    if id.is_empty() {
        return Err(why("it names no id"));
    }
    let state = v.get("state").and_then(|x| x.as_str()).unwrap_or("");
    if !["starting", "running", "done"].contains(&state) {
        return Err(why(&format!(
            "its state '{state}' is not one of starting|running|done"
        )));
    }
    match serde_json::from_value::<DetachedRecord>(v) {
        Ok(r) => Ok(Some(r)),
        Err(e) => Err(why(&format!("it does not parse: {e}"))),
    }
}

/// Serialize a record to the on-disk byte stream `Write-JsonFile` would produce.
pub fn record_to_bytes(record: &DetachedRecord) -> Result<Vec<u8>, serde_json::Error> {
    c3_core::ps_json::to_ps_json_bytes(record)
}

fn parse_when(s: &str) -> Option<DateTime<FixedOffset>> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt);
    }
    let alt = s.replacen(' ', "T", 1);
    DateTime::parse_from_rfc3339(&alt).ok()
}

fn is_not_started(m: &DetachedMember) -> bool {
    m.state == "skipped" && m.outcome.starts_with("not started")
}

/// `Format-DetachedSpan`.
pub fn format_span(secs: f64) -> String {
    let secs = secs.max(0.0);
    if secs < 90.0 {
        return format!("{} s", secs.floor() as i64);
    }
    let mins = secs / 60.0;
    if mins < 90.0 {
        return format!("{} min", mins.floor() as i64);
    }
    let hours = secs / 3600.0;
    if hours < 48.0 {
        let h = hours.floor() as i64;
        let m = ((secs - (h as f64) * 3600.0) / 60.0).floor() as i64;
        return format!("{h} h {m:02} min");
    }
    let days = (secs / 86400.0).floor() as i64;
    let h = ((secs - (days as f64) * 86400.0) / 3600.0).floor() as i64;
    format!("{days} d {h:02} h")
}

/// The verdict on one detached run.
#[derive(Debug, Clone)]
pub struct Judgement {
    /// `done` | `running` | `elsewhere` | `starting` | `died` | `never-started` | `unreadable`.
    pub state: String,
    pub exit: i32,
    pub text: String,
    pub finished: i64,
    pub of: i64,
}

/// `Get-DetachedJudgement` (D5, D6, D11). `problem` is a non-empty read error (unreadable);
/// `record` is `None` when the file was absent. `machine_name` is this host's name (for the
/// other-host check).
pub fn judgement(
    record: Option<&DetachedRecord>,
    problem: &str,
    now: DateTime<Utc>,
    machine_name: &str,
) -> Judgement {
    let record = match (problem.is_empty(), record) {
        (true, Some(r)) => r,
        _ => {
            let text = if problem.is_empty() {
                "no status record".to_string()
            } else {
                problem.to_string()
            };
            return Judgement {
                state: "unreadable".into(),
                exit: 1,
                text,
                finished: 0,
                of: 0,
            };
        }
    };
    let members: Vec<&DetachedMember> = record.members.iter().collect();
    let of = members
        .iter()
        .filter(|m| m.state != "skipped" || is_not_started(m))
        .count() as i64;
    let finished = members
        .iter()
        .filter(|m| MEMBER_DONE.contains(&m.state.as_str()) || is_not_started(m))
        .count() as i64;
    let started = record.started.as_deref().and_then(parse_when);
    let started_text = record
        .started
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("(unknown)");

    if record.state == "done" {
        let exit_text = record
            .exit
            .map(|c| c.to_string())
            .unwrap_or_else(|| "unknown".into());
        let ok = record.exit == Some(0);
        return Judgement {
            state: "done".into(),
            // (0.4.0) a panel without a required member's reply keeps its own exit
            exit: match record.exit {
                _ if ok => 0,
                Some(5) if !c3_core::spelling::plugin() => 5,
                _ => 1,
            },
            text: match &record.cancelled {
                Some(when) if record.not_released.is_empty() => {
                    format!("cancelled by the operator at {when}")
                }
                Some(when) => format!(
                    "stopped by the operator at {when}, not cancelled in full (--cancel tries again); left as it was: {}",
                    record.not_released.join("; ")
                ),
                None => format!("done, exit {exit_text}"),
            },
            finished,
            of,
        };
    }

    let bg_pid = record.pid.unwrap_or(0);
    if bg_pid <= 0 {
        let age_secs = started
            .map(|s| (now - s.with_timezone(&Utc)).num_seconds())
            .unwrap_or(i64::MAX);
        if age_secs < START_GRACE_SEC {
            return Judgement {
                state: "starting".into(),
                exit: 2,
                text: format!(
                    "starting - the background has not reported yet (started {} ago)",
                    format_span(age_secs.max(0) as f64)
                ),
                finished,
                of,
            };
        }
        return Judgement {
            state: "never-started".into(),
            exit: 1,
            text: format!(
                "never started - no background process reported within {START_GRACE_SEC} s of {started_text}; if one starts late it still reports and the run reads running again (its log may say why)"
            ),
            finished,
            of,
        };
    }

    if !record.host.is_empty() && !record.host.eq_ignore_ascii_case(machine_name) {
        return Judgement {
            state: "elsewhere".into(),
            exit: 2,
            text: format!(
                "running on host {} since {started_text} (pid {bg_pid}) - its liveness cannot be checked from this host",
                record.host
            ),
            finished,
            of,
        };
    }

    let start_time = record.start_time.clone().unwrap_or_default();
    if pid_alive(bg_pid as u32, &start_time) {
        let since = started
            .map(|s| {
                format!(
                    " ({})",
                    format_span((now - s.with_timezone(&Utc)).num_seconds().max(0) as f64)
                )
            })
            .unwrap_or_default();
        return Judgement {
            state: "running".into(),
            exit: 2,
            text: format!(
                "running since {started_text}{since}, {finished} of {of} members finished"
            ),
            finished,
            of,
        };
    }
    Judgement {
        state: "died".into(),
        exit: 1,
        text: format!(
            "died - its background process (pid {bg_pid}) is gone without a final status, {finished} of {of} members finished; its recovery records are judged by the next run of the task as usual"
        ),
        finished,
        of,
    }
}

/// `Format-DetachedListLine`: the `findings --list` line for a not-done run (`""` for a done
/// one).
pub fn list_line(
    record: Option<&DetachedRecord>,
    error: &str,
    id8: &str,
    task: &str,
    now: DateTime<Utc>,
    machine_name: &str,
) -> String {
    let j = judgement(record, error, now, machine_name);
    if j.state == "done" {
        return String::new();
    }
    format!(
        "detached {id8}: {} ({})",
        j.text,
        c3_core::spelling::status_cmd(task, None, id8)
    )
}

/// `Get-DetachedBudget` (D4): `-Wait`'s default timeout. `groups` = `(limit, member_count)` per
/// endpoint group; `guard_of` maps a roster position to its kill guard; the per-group max guard
/// is derived from `positions` + `guard_of`. Here we take each group's `(limit, positions)` and
/// its max guard directly for a self-contained port.
pub fn detached_budget(
    groups: &[(i64, Vec<i64>)],
    guard_of: &dyn Fn(i64) -> i64,
    cap: i64,
    slack: i64,
) -> i64 {
    let mut by_groups = 0i64;
    let mut longest = 0i64;
    let mut count = 0i64;
    for (limit, positions) in groups {
        if positions.is_empty() {
            continue;
        }
        let g_max = positions.iter().map(|p| guard_of(*p)).max().unwrap_or(0);
        let limit = (*limit).max(1);
        let waves = (positions.len() as f64 / limit as f64).ceil() as i64;
        if waves * g_max > by_groups {
            by_groups = waves * g_max;
        }
        if g_max > longest {
            longest = g_max;
        }
        count += positions.len() as i64;
    }
    let mut by_cap = 0i64;
    if cap > 0 && count > 0 {
        by_cap = ((count as f64 / cap as f64).ceil() as i64) * longest;
    }
    by_groups.max(by_cap) + slack
}

/// `Get-PanelMemberGuard`: a panel member's kill guard.
/// The longest denial-retry turn, in seconds: it is the review itself asked again, at the same effort.
pub const DENIAL_RETRY_SEC: i64 = 900;

pub fn member_guard(timeout_sec: i64, continue_sec: i64, repair: bool, denial_retry: bool) -> i64 {
    let mut g = timeout_sec + 60 + 120;
    if repair {
        g += timeout_sec.min(300);
    }
    if denial_retry {
        g += timeout_sec.min(DENIAL_RETRY_SEC);
    }
    if continue_sec > 0 {
        g += continue_sec;
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec_json(json: serde_json::Value) -> DetachedRecord {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn paths_lowercase_and_truncate_id8() {
        let p = detached_paths(
            Path::new("/collab/my-task"),
            "ABCDEF12-3456-7890-abcd-ef1234567890",
        );
        assert_eq!(p.id8, "abcdef12");
        assert!(p
            .status
            .to_string_lossy()
            .ends_with(".consult.detached-abcdef12.status.json"));
        assert!(p
            .log
            .to_string_lossy()
            .ends_with(".consult.detached-abcdef12.log"));
    }

    #[test]
    fn record_round_trips_through_ps_json() {
        let mut r = DetachedRecord {
            id: "abcdef12-0000".into(),
            id8: "abcdef12".into(),
            task: "my-task".into(),
            kind: "panel".into(),
            state: "running".into(),
            pid: Some(4321),
            host: "HOST".into(),
            budget_sec: 1920,
            purpose: "framing".into(),
            ..Default::default()
        };
        r.members.push(DetachedMember {
            position: 1,
            lineage: "openai :: gpt-6".into(),
            state: "usable".into(),
            wall_seconds: Some(12.5),
            n: Some(3),
            handoff: "04".into(),
            ..Default::default()
        });
        let bytes = record_to_bytes(&r).unwrap();
        let back: DetachedRecord = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back.id8, "abcdef12");
        assert_eq!(back.kind, "panel");
        assert_eq!(back.members.len(), 1);
        assert_eq!(back.members[0].n, Some(3));
        assert_eq!(back.pid, Some(4321));
        // The canonical order puts status_version first.
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.trim_start().starts_with('{'));
        let sv = text.find("status_version").unwrap();
        let idpos = text.find("\"id\"").unwrap();
        assert!(sv < idpos, "status_version precedes id");
    }

    #[test]
    fn judgement_done_maps_exit() {
        let r = rec_json(serde_json::json!({"id":"x","state":"done","exit":0}));
        let j = judgement(Some(&r), "", Utc::now(), "HOST");
        assert_eq!((j.state.as_str(), j.exit), ("done", 0));
        let r = rec_json(serde_json::json!({"id":"x","state":"done","exit":1}));
        let j = judgement(Some(&r), "", Utc::now(), "HOST");
        assert_eq!((j.state.as_str(), j.exit), ("done", 1));
        // done with a null exit is a failure.
        let r = rec_json(serde_json::json!({"id":"x","state":"done","exit":null}));
        let j = judgement(Some(&r), "", Utc::now(), "HOST");
        assert_eq!(j.exit, 1);
    }

    #[test]
    fn judgement_starting_then_never_started() {
        let now = Utc::now();
        let recent = (now - chrono::Duration::seconds(10)).to_rfc3339();
        let r = rec_json(serde_json::json!({"id":"x","state":"starting","started":recent}));
        let j = judgement(Some(&r), "", now, "HOST");
        assert_eq!((j.state.as_str(), j.exit), ("starting", 2));
        let old = (now - chrono::Duration::seconds(120)).to_rfc3339();
        let r = rec_json(serde_json::json!({"id":"x","state":"starting","started":old}));
        let j = judgement(Some(&r), "", now, "HOST");
        assert_eq!((j.state.as_str(), j.exit), ("never-started", 1));
    }

    #[test]
    fn judgement_elsewhere_is_never_judged() {
        let now = Utc::now();
        let r = rec_json(serde_json::json!({
            "id":"x","state":"running","pid":999999,"host":"OTHER-HOST",
            "started": now.to_rfc3339()
        }));
        let j = judgement(Some(&r), "", now, "THIS-HOST");
        assert_eq!((j.state.as_str(), j.exit), ("elsewhere", 2));
    }

    #[test]
    fn judgement_died_when_pid_gone_on_this_host() {
        let now = Utc::now();
        // pid 999999 with an explicit start time is not alive on this host -> died.
        let r = rec_json(serde_json::json!({
            "id":"x","state":"running","pid":999999,"host":"THIS-HOST",
            "start_time":"2020-01-01T00:00:00.0000000Z","started": now.to_rfc3339()
        }));
        let j = judgement(Some(&r), "", now, "THIS-HOST");
        assert_eq!((j.state.as_str(), j.exit), ("died", 1));
    }

    #[test]
    fn judgement_unreadable_on_problem() {
        let j = judgement(
            None,
            "the status file cannot be used: it is empty",
            Utc::now(),
            "HOST",
        );
        assert_eq!((j.state.as_str(), j.exit), ("unreadable", 1));
    }

    #[test]
    fn member_of_and_finished_counts() {
        let now = Utc::now();
        let r = rec_json(serde_json::json!({
            "id":"x","state":"running","pid":999999,"host":"OTHER",
            "started": now.to_rfc3339(),
            "members":[
                {"position":1,"state":"usable"},
                {"position":2,"state":"running"},
                {"position":3,"state":"skipped","outcome":"weighty reviewer"},
                {"position":4,"state":"skipped","outcome":"not started: the run ended"}
            ]
        }));
        let j = judgement(Some(&r), "", now, "THIS");
        // of = usable + running + the not-started skip = 3 (the weighty skip never ran).
        assert_eq!(j.of, 3);
        // finished = usable + the not-started skip = 2.
        assert_eq!(j.finished, 2);
    }

    #[test]
    fn format_span_thresholds() {
        assert_eq!(format_span(45.0), "45 s");
        assert_eq!(format_span(89.0), "89 s");
        assert_eq!(format_span(120.0), "2 min");
        assert_eq!(format_span(3.0 * 3600.0 + 5.0 * 60.0), "3 h 05 min");
        assert_eq!(format_span(3.0 * 86400.0 + 4.0 * 3600.0), "3 d 04 h");
    }

    #[test]
    fn list_line_blank_for_done() {
        let r = rec_json(serde_json::json!({"id":"x","state":"done","exit":0}));
        assert_eq!(
            list_line(Some(&r), "", "abcd1234", "t", Utc::now(), "HOST"),
            ""
        );
        let now = Utc::now();
        let r =
            rec_json(serde_json::json!({"id":"x","state":"starting","started":now.to_rfc3339()}));
        let l = list_line(Some(&r), "", "abcd1234", "my-task", now, "HOST");
        assert!(l.starts_with("detached abcd1234: starting"));
        assert!(l.contains("--status --id abcd1234"));
    }

    #[test]
    fn budget_takes_the_larger_of_group_and_cap_plus_slack() {
        // one group of 3 members, limit 1, each guard 100 -> waves 3 * 100 = 300.
        let guard = |_p: i64| 100i64;
        let groups = vec![(1i64, vec![1, 2, 3])];
        assert_eq!(detached_budget(&groups, &guard, 0, 120), 300 + 120);
        // with a cap of 2: ceil(3/2)=2 waves * longest(100)=200; group=300 dominates.
        assert_eq!(detached_budget(&groups, &guard, 2, 120), 300 + 120);
        // a single run: one group of one, guard 100 -> 100 + 120.
        assert_eq!(detached_budget(&[(1, vec![1])], &guard, 0, 120), 220);
    }

    #[test]
    fn member_guard_adds_repair_and_continuation() {
        assert_eq!(member_guard(1800, 0, false, false), 1800 + 180);
        assert_eq!(
            member_guard(1800, 900, true, true),
            1800 + 180 + 300 + 900 + 900
        );
        // a short run caps both at its own timeout
        assert_eq!(member_guard(100, 0, true, true), 100 + 180 + 100 + 100);
    }

    #[test]
    fn read_status_rejects_bad_records() {
        let dir =
            std::env::temp_dir().join(format!("c3-detach-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("bad.status.json");
        std::fs::write(&p, "{}").unwrap();
        assert!(read_detached_status(&p)
            .unwrap_err()
            .contains("names no id"));
        std::fs::write(&p, "{\"id\":\"x\",\"state\":\"weird\"}").unwrap();
        assert!(read_detached_status(&p)
            .unwrap_err()
            .contains("not one of starting|running|done"));
        std::fs::write(&p, "not json").unwrap();
        assert!(read_detached_status(&p)
            .unwrap_err()
            .contains("does not parse"));
        // a good one parses.
        std::fs::write(&p, "{\"id\":\"x\",\"state\":\"running\"}").unwrap();
        assert!(read_detached_status(&p).unwrap().is_some());
        // an absent file is Ok(None).
        assert!(read_detached_status(&dir.join("absent.json"))
            .unwrap()
            .is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn death_builder_redacts_and_tails_the_log() {
        crate::pack::redact::install_for_this_test(&[], "");
        let now = Utc::now();
        let started = (now - chrono::Duration::seconds(42)).to_rfc3339();
        // 25 lines, one carrying a secret: the tail keeps 20 and the secret is redacted.
        let mut log = String::new();
        for i in 1..=24 {
            log.push_str(&format!("line {i}\n"));
        }
        log.push_str("token = \"hunter2hunter2hunter2\"\n");
        let d = build_death_record(DeathInputs {
            recorded_by: "reader",
            now,
            started: Some(&started),
            bridge_alive: false,
            engine_alive: Some(false),
            child_exit: None,
            log_text: &log,
            events_file: "handoffs/03-x.events.jsonl",
            events_mtime: Some(now - chrono::Duration::seconds(50)),
            last_event: "2026-10-22T11:00:57Z",
            partial_hint: "the raw event stream of that run is at handoffs/03-x.events.jsonl (it may hold a usable reply)",
        });
        assert_eq!(d.recorded_by, "reader");
        assert_eq!(d.vanished, "both");
        assert_eq!(d.log_tail.len(), DEATH_LOG_TAIL_LINES);
        // the oldest kept line is "line 6" (25 lines -> last 20 -> lines 6..=24 + the secret line)
        assert_eq!(d.log_tail[0], "line 6");
        assert!(
            d.log_tail.last().unwrap().contains("[REDACTED:assignment]"),
            "{:?}",
            d.log_tail.last()
        );
        assert!(!d.log_tail.last().unwrap().contains("hunter2"));
        // elapsed is ~42 s.
        assert!((d.elapsed_sec.unwrap() - 42.0).abs() < 2.0, "{d:?}");
        assert_eq!(d.last_event, "2026-10-22T11:00:57Z");
        assert!(!d.events_mtime.is_empty());
        assert!(d.partial_hint.contains("it may hold a usable reply"));
    }

    // A process that does not know what to look for writes nothing of the log down.
    #[test]
    fn a_death_record_holds_no_log_nobody_could_clean() {
        let d = build_death_record(DeathInputs {
            recorded_by: "reader",
            now: Utc::now(),
            started: None,
            bridge_alive: false,
            engine_alive: None,
            child_exit: None,
            log_text: "our wK7Zp2Kd9Xw4Lm8R\n",
            events_file: "",
            events_mtime: None,
            last_event: "",
            partial_hint: "",
        });
        assert_eq!(d.log_tail.len(), 1);
        assert!(d.log_tail[0].starts_with("(left out"), "{:?}", d.log_tail);
    }

    #[test]
    fn death_builder_decides_which_side_vanished() {
        let now = Utc::now();
        let mk = |bridge: bool, engine: Option<bool>| {
            build_death_record(DeathInputs {
                recorded_by: "reader",
                now,
                started: None,
                bridge_alive: bridge,
                engine_alive: engine,
                child_exit: Some(1),
                log_text: "",
                events_file: "",
                events_mtime: None,
                last_event: "",
                partial_hint: "",
            })
            .vanished
        };
        assert_eq!(mk(false, Some(false)), "both");
        assert_eq!(mk(false, Some(true)), "bridge");
        assert_eq!(mk(false, None), "bridge");
        assert_eq!(mk(true, Some(false)), "engine");
        assert_eq!(mk(true, Some(true)), "neither");
        assert_eq!(mk(true, None), "unknown");
        // no started -> no elapsed; the log tail of an empty log is empty.
        let d = build_death_record(DeathInputs {
            recorded_by: "background",
            now,
            started: None,
            bridge_alive: true,
            engine_alive: Some(false),
            child_exit: Some(2),
            log_text: "",
            events_file: "",
            events_mtime: None,
            last_event: "",
            partial_hint: "",
        });
        assert!(d.elapsed_sec.is_none());
        assert!(d.log_tail.is_empty());
        assert_eq!(d.child_exit, Some(2));
        assert_eq!(d.recorded_by, "background");
    }

    #[test]
    fn death_round_trips_through_ps_json() {
        let mut r = DetachedRecord {
            id: "abcdef12-0000".into(),
            state: "running".into(),
            ..Default::default()
        };
        r.death = Some(DeathRecord {
            recorded_by: "reader".into(),
            vanished: "both".into(),
            child_exit: None,
            elapsed_sec: Some(42.0),
            log_tail: vec!["line a".into(), "line b".into()],
            partial_hint: "it may hold a usable reply".into(),
            ..Default::default()
        });
        let bytes = record_to_bytes(&r).unwrap();
        let back: DetachedRecord = serde_json::from_slice(&bytes).unwrap();
        let d = back.death.expect("death survives the round trip");
        assert_eq!(d.vanished, "both");
        assert_eq!(d.log_tail.len(), 2);
        assert_eq!(d.elapsed_sec, Some(42.0));
    }
}
