//! The state document of `c3 dashboard` (`/api/state`, `--once --json`), built from the files C3
//! writes anyway: the projects' ledgers, detached status files and work records, the quota windows as
//! they were last read, the machine-wide health file and the maintenance state.
//!
//! What it holds: names, numbers, times and C3's own state words. What it never holds: a credential or
//! where one lies, an endpoint, a provider's message, a reply, a brief or any other file's text.

use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::SystemTime;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use c3_core::ledger::{LedgerEntry, SessionsFile};
use c3_core::lineage::format_reviewer_lineage;
use c3_core::roster::RosterEntry;
use c3_core::run_fs::{noting_unread, read_bounded, Unread, MAX_READ};

use super::forecast::forecast;
use super::projects;
use crate::budget::BudgetWindow;
use crate::consult::detached::{judgement, read_detached_status, DetachedRecord};
use crate::work::record::{ended_with_result, is_live, read_record, run_dirs, RunRecord};

/// The finished runs shown.
const RECENT: usize = 30;
/// The two periods of the models view, in days.
const PERIODS: [i64; 2] = [7, 30];
/// A detached run that died is shown among the finished ones for this long.
const DIED_DAYS: i64 = 7;
/// A run recorded as running by another machine counts as running for this long.
const ELSEWHERE_HOURS: i64 = 24;

// --------------------------------------------------------------------------- the document

#[derive(Debug, Serialize)]
pub struct State {
    pub version: &'static str,
    pub generated_at: String,
    /// How long the collecting took.
    pub took_ms: u64,
    pub projects: Vec<ProjectRow>,
    /// Projects of the list whose folder is gone.
    pub projects_missing: usize,
    /// What could not be read; the page says that it is incomplete.
    pub problems: Vec<Problem>,
    pub plans: Vec<PlanRow>,
    pub models: Vec<ModelRow>,
    pub flow: Flow,
    pub health: Health,
}

#[derive(Debug, Serialize)]
pub struct Problem {
    /// `file` | `skipped` (not a regular file, or over [`MAX_READ`]) | `list` (of the projects) |
    /// `roster` | `health` (the machine-wide records) | `maintain`.
    pub what: &'static str,
    /// The path only: a parser's message may quote what stands in the file.
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct ProjectRow {
    pub name: String,
    pub root: String,
    pub tasks: usize,
}

#[derive(Debug, Serialize)]
pub struct PlanRow {
    pub name: String,
    pub models: Vec<String>,
    /// The one-word class of the last failed quota read.
    pub failure: String,
    pub windows: Vec<WindowRow>,
}

#[derive(Debug, Serialize)]
pub struct WindowRow {
    pub name: String,
    /// 0..1.
    pub used: f64,
    /// 0..1; `None` when the window's period is not known.
    pub elapsed: Option<f64>,
    pub resets_at: Option<String>,
    pub observed_at: String,
    pub state: &'static str,
    pub left: Option<f64>,
    pub runs_out_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ModelRow {
    /// The roster position; `None` for a reviewer that is not in the roster now.
    pub position: Option<usize>,
    pub provider: String,
    pub model: String,
    pub engine: String,
    pub plan: String,
    /// Switched off in the roster.
    pub off: bool,
    pub last_use: Option<String>,
    pub d7: Use,
    pub d30: Use,
}

/// What one model did in a period. Tokens in are those read afresh, as in `c3 scoreboard`.
#[derive(Debug, Default, Clone, Serialize)]
pub struct Use {
    pub consults: u32,
    pub worker_runs: u32,
    pub failures: u32,
    pub tokens_in: i64,
    pub tokens_cached: i64,
    pub tokens_out: i64,
    /// Runs whose CLI reported no token count.
    pub tokens_unknown: u32,
    pub wall_seconds: f64,
}

#[derive(Debug, Default, Serialize)]
pub struct Flow {
    pub running: Vec<LiveRow>,
    pub parked: Vec<LiveRow>,
    pub recent: Vec<DoneRow>,
}

#[derive(Debug, Serialize)]
pub struct LiveRow {
    pub project: String,
    pub task: String,
    /// `consult` | `work`.
    pub kind: &'static str,
    pub purpose: String,
    pub reviewers: Vec<String>,
    pub finished: i64,
    pub of: i64,
    pub started: String,
    /// When a parked run goes on.
    pub resume_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoneRow {
    pub project: String,
    pub task: String,
    pub kind: &'static str,
    pub purpose: String,
    pub reviewer: String,
    /// `ACCEPT` | `HOLD` | `REJECT` | `ADVISE`, or empty.
    pub verdict: String,
    /// `usable`, `done`, or what went wrong in one word.
    pub outcome: String,
    pub ok: bool,
    pub at: String,
    pub wall_seconds: f64,
}

#[derive(Debug, Default, Serialize)]
pub struct Health {
    pub engines: Vec<EngineRow>,
    pub maintain_on: bool,
    pub last_pass: String,
    pub next_due: String,
    /// `false`: the maintenance record is there and cannot be read.
    pub maintain_known: bool,
    /// `None`: not known, because the roster, the machine-wide records or a quota reading cannot be used.
    pub out: Option<Vec<OutRow>>,
}

#[derive(Debug, Serialize)]
pub struct EngineRow {
    pub name: String,
    pub version: String,
    pub when: String,
}

#[derive(Debug, Serialize)]
pub struct OutRow {
    pub provider: String,
    pub model: String,
    /// The verdict's kind (`quota`, `quota-unknown-reset`, `auth`, `model`, `identity`), or `reserve`.
    pub why: String,
    pub until: Option<String>,
}

// --------------------------------------------------------------------------- what is kept of a file

/// What the views need of one ledger entry.
#[derive(Debug, Clone)]
struct Consult {
    id: String,
    n: i64,
    at: Option<DateTime<Utc>>,
    purpose: String,
    provider: String,
    model: String,
    engine: String,
    verdict: String,
    /// Empty: usable.
    failure: String,
    wall: f64,
    /// (read afresh, cached, written)
    tokens: Option<(i64, i64, i64)>,
}

enum Parsed {
    Ledger(Vec<Consult>),
    Detached(Option<Box<DetachedRecord>>),
    Work(Option<Box<RunRecord>>),
    Unreadable,
    Skipped,
}

struct Kept {
    modified: SystemTime,
    len: u64,
    pass: u64,
    parsed: Arc<Parsed>,
}

/// The parsed ledgers by the SHA-256 of their bytes.
type Ledgers = HashMap<[u8; 32], Weak<Parsed>>;

/// Collects the state; keeps what it parsed by path, modification time and size, and ledgers also by
/// content (every worktree of a project carries a copy of the same ones).
#[derive(Default)]
pub struct Collector {
    files: HashMap<PathBuf, Kept>,
    ledgers: Ledgers,
    pass: u64,
}

struct Project {
    name: String,
    root: PathBuf,
    repo: PathBuf,
    collabs: Vec<PathBuf>,
}

/// A detached status file or a work record, and where it was found.
struct Found {
    project: String,
    root: PathBuf,
    repo: PathBuf,
    task: String,
    parsed: Arc<Parsed>,
}

/// One finished run on its way to the views.
struct Run {
    at: DateTime<Utc>,
    provider: String,
    model: String,
    engine: String,
    tokens: Option<(i64, i64, i64)>,
    failed: bool,
    row: DoneRow,
}

impl Collector {
    /// The state at `now`. `here`: the repository the command runs in, looked at even when the list
    /// does not name it.
    pub fn collect(&mut self, here: Option<&Path>, now: DateTime<Utc>) -> State {
        let (mut state, unread) = noting_unread(|| self.collect_noted(here, now));
        name_unread(unread, &mut state.problems);
        state
    }

    fn collect_noted(&mut self, here: Option<&Path>, now: DateTime<Utc>) -> State {
        let started = std::time::Instant::now();
        self.pass += 1;
        let mut problems = Vec::new();
        let mut missing = 0;
        let projects = known_projects(here, &mut missing, &mut problems);

        let mut runs: Vec<Run> = Vec::new();
        let mut flow = Flow::default();
        let mut rows = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut found: Vec<Found> = Vec::new();
        for p in &projects {
            let mut tasks = 0;
            for collab in &p.collabs {
                for (task, dir) in task_dirs(collab, &mut problems) {
                    tasks += 1;
                    self.consults(p, &task, &dir, &mut seen, &mut runs, &mut problems);
                    self.records(p, &task, &dir, &mut found, &mut problems);
                }
            }
            rows.push(ProjectRow {
                name: p.name.clone(),
                root: p.root.to_string_lossy().to_string(),
                tasks,
            });
        }
        let pass = self.pass;
        self.files.retain(|_, k| k.pass == pass);
        self.ledgers.retain(|_, w| w.strong_count() > 0);
        let live_tasks = detached_rows(&found, now, &mut flow, &mut runs);
        work_rows(&found, now, &mut flow, &mut runs);
        let records_known = health_records_known(&mut problems);
        if records_known {
            foreground(&live_tasks, &mut flow);
        }
        flow.running.sort_by(|a, b| b.started.cmp(&a.started));
        flow.parked.sort_by(|a, b| a.resume_at.cmp(&b.resume_at));

        let (judged, unread) =
            noting_unread(|| crate::providers::recorded_state(now, records_known));
        let (entries, plans, out) = match judged {
            Ok(r) => (
                r.entries,
                plan_rows(r.plans, now),
                // who is out hangs on every one of these files
                (records_known && unread.is_empty()).then(|| out_rows(r.out)),
            ),
            Err(_) => {
                problems.push(problem("roster", &crate::providers::roster_path()));
                Default::default()
            }
        };
        name_unread(unread, &mut problems);
        let models = model_rows(&entries, &runs, now);
        runs.sort_by_key(|r| std::cmp::Reverse(r.at));
        flow.recent = runs.into_iter().take(RECENT).map(|r| r.row).collect();
        let health = health(out, &mut problems);
        State {
            version: env!("CARGO_PKG_VERSION"),
            generated_at: iso(now),
            took_ms: started.elapsed().as_millis() as u64,
            projects: rows,
            projects_missing: missing,
            problems,
            plans,
            models,
            flow,
            health,
        }
    }

    /// The parsed form of `path`, from memory while its time and size are the same. `None`: no file.
    fn file(&mut self, path: &Path, parse: impl FnOnce() -> Parsed) -> Option<Arc<Parsed>> {
        self.cached(path, |_| Arc::new(parse()))
    }

    /// [`Collector::file`] for a ledger: the same bytes elsewhere are not parsed twice.
    fn ledger(&mut self, path: &Path) -> Option<Arc<Parsed>> {
        self.cached(path, |ledgers| {
            let Ok(bytes) = read_bounded(path) else {
                return Arc::new(Parsed::Unreadable);
            };
            let key: [u8; 32] = Sha256::digest(&bytes).into();
            if let Some(same) = ledgers.get(&key).and_then(Weak::upgrade) {
                return same;
            }
            let parsed = Arc::new(match SessionsFile::read(&bytes) {
                Ok(f) => Parsed::Ledger(f.codex.consults.iter().map(consult).collect()),
                Err(_) => Parsed::Unreadable,
            });
            ledgers.insert(key, Arc::downgrade(&parsed));
            parsed
        })
    }

    fn cached(
        &mut self,
        path: &Path,
        parse: impl FnOnce(&mut Ledgers) -> Arc<Parsed>,
    ) -> Option<Arc<Parsed>> {
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => return Some(Arc::new(Parsed::Unreadable)),
        };
        // a pipe or a device could hold the reader for ever
        if !meta.is_file() || meta.len() > MAX_READ {
            return Some(Arc::new(Parsed::Skipped));
        }
        let (modified, len) = (
            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            meta.len(),
        );
        if let Some(k) = self.files.get_mut(path) {
            if k.modified == modified && k.len == len {
                k.pass = self.pass;
                return Some(k.parsed.clone());
            }
        }
        let parsed = parse(&mut self.ledgers);
        self.files.insert(
            path.to_path_buf(),
            Kept {
                modified,
                len,
                pass: self.pass,
                parsed: parsed.clone(),
            },
        );
        Some(parsed)
    }

    fn consults(
        &mut self,
        p: &Project,
        task: &str,
        dir: &Path,
        seen: &mut HashSet<String>,
        runs: &mut Vec<Run>,
        problems: &mut Vec<Problem>,
    ) {
        let path = dir.join("sessions.json");
        let Some(parsed) = self.ledger(&path) else {
            return;
        };
        let Parsed::Ledger(consults) = &*parsed else {
            return problems.push(not_read(&parsed, &path));
        };
        for c in consults {
            let Some(at) = c.at else { continue };
            let key = if c.id.is_empty() {
                format!("{}/{task}/{}/{at}", p.repo.display(), c.n)
            } else {
                c.id.clone()
            };
            if !seen.insert(key) {
                continue; // a copy of the ledger in another worktree
            }
            let ok = c.failure.is_empty();
            runs.push(Run {
                at,
                provider: c.provider.clone(),
                model: c.model.clone(),
                engine: c.engine.clone(),
                tokens: c.tokens,
                failed: !ok,
                row: DoneRow {
                    project: p.name.clone(),
                    task: task.to_string(),
                    kind: "consult",
                    purpose: c.purpose.clone(),
                    reviewer: format_reviewer_lineage(&c.provider, &c.model, &c.engine),
                    verdict: c.verdict.clone(),
                    outcome: if ok {
                        "usable".into()
                    } else {
                        c.failure.clone()
                    },
                    ok,
                    at: iso(at),
                    wall_seconds: c.wall,
                },
            });
        }
    }

    /// The task's detached status files and work records.
    fn records(
        &mut self,
        p: &Project,
        task: &str,
        dir: &Path,
        found: &mut Vec<Found>,
        problems: &mut Vec<Problem>,
    ) {
        let mut keep =
            |parsed: Option<Arc<Parsed>>, path: &Path, problems: &mut Vec<Problem>| match parsed
                .as_deref()
            {
                Some(Parsed::Detached(Some(_)) | Parsed::Work(Some(_))) => found.push(Found {
                    project: p.name.clone(),
                    root: p.root.clone(),
                    repo: p.repo.clone(),
                    task: task.to_string(),
                    parsed: parsed.unwrap(),
                }),
                Some(bad @ (Parsed::Unreadable | Parsed::Skipped)) => {
                    problems.push(not_read(bad, path));
                }
                _ => {}
            };
        match std::fs::read_dir(dir) {
            Ok(files) => {
                for f in files.flatten() {
                    let name = f.file_name().to_string_lossy().to_string();
                    if !name.starts_with(".consult.detached-") || !name.ends_with(".status.json") {
                        continue;
                    }
                    let path = f.path();
                    let parsed = self.file(&path, || match read_detached_status(&path) {
                        Ok(r) => Parsed::Detached(r.map(Box::new)),
                        Err(_) => Parsed::Unreadable,
                    });
                    keep(parsed, &path, problems);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => problems.push(unreadable(dir)),
        }
        let root = dir.join("work");
        let Ok(dirs) = run_dirs(&root) else {
            return problems.push(unreadable(&root));
        };
        for (_, run_dir) in dirs {
            let path = run_dir.join("run.json");
            let parsed = self.file(&path, || match read_record(&run_dir) {
                Ok(r) => Parsed::Work(r.map(Box::new)),
                Err(_) => Parsed::Unreadable,
            });
            keep(parsed, &path, problems);
        }
    }
}

/// One of every record that several worktrees carry a copy of: the one that knows most (the lowest
/// `rank`), at equal rank the one found first.
fn one_of_each<'a, R, K: std::hash::Hash + Eq, O: Ord>(
    found: impl Iterator<Item = (&'a Found, R)>,
    key: impl Fn(&Found, &R) -> K,
    rank: impl Fn(&R) -> O,
) -> Vec<(&'a Found, R)> {
    let mut at: HashMap<K, usize> = HashMap::new();
    let mut out: Vec<(&Found, R)> = Vec::new();
    for (f, r) in found {
        match at.entry(key(f, &r)) {
            Entry::Vacant(e) => {
                e.insert(out.len());
                out.push((f, r));
            }
            Entry::Occupied(e) => {
                let held = &mut out[*e.get()];
                if rank(&r) < rank(&held.1) {
                    *held = (f, r);
                }
            }
        }
    }
    out
}

/// The detached runs; the tasks in which one runs now, in every checkout that has its record.
fn detached_rows(
    found: &[Found],
    now: DateTime<Utc>,
    flow: &mut Flow,
    runs: &mut Vec<Run>,
) -> HashSet<(PathBuf, String)> {
    let host = crate::consult::detach::machine_name();
    let records = || {
        found.iter().filter_map(|f| match &*f.parsed {
            Parsed::Detached(Some(r)) => Some((f, r.as_ref())),
            _ => None,
        })
    };
    let mut live: HashSet<&str> = HashSet::new();
    let once = one_of_each(
        records().map(|(f, r)| (f, (r, judgement(Some(r), "", now, &host)))),
        |_, (r, _)| r.id.clone(),
        |(_, j)| match j.state.as_str() {
            "done" => 0,
            "running" => 1,
            "starting" | "elsewhere" => 2,
            _ => 3,
        },
    );
    for (p, (record, judged)) in once {
        if record.state == "done" {
            continue;
        }
        let task = &p.task;
        let started = record.started.as_deref().and_then(when);
        let since = started.map(|s| now - s);
        let reviewers: Vec<String> = record
            .members
            .iter()
            .filter(|m| m.state != "skipped")
            .map(|m| m.lineage.clone())
            .filter(|l| !l.is_empty())
            .collect();
        match judged.state.as_str() {
            "elsewhere" if since.is_none_or(|s| s > Duration::hours(ELSEWHERE_HOURS)) => {}
            "running" | "starting" | "elsewhere" => {
                live.insert(&record.id);
                flow.running.push(LiveRow {
                    project: p.project.clone(),
                    task: task.to_string(),
                    kind: "consult",
                    purpose: record.purpose.clone(),
                    reviewers,
                    finished: judged.finished,
                    of: judged.of,
                    started: started.map(iso).unwrap_or_default(),
                    resume_at: None,
                });
            }
            _ => {
                let (Some(at), Some(since)) = (started, since) else {
                    continue;
                };
                if since > Duration::days(DIED_DAYS) {
                    continue;
                }
                // no reviewer is named: its consultations, if any, are in the ledger
                runs.push(Run {
                    at,
                    provider: String::new(),
                    model: String::new(),
                    engine: String::new(),
                    tokens: None,
                    failed: true,
                    row: DoneRow {
                        project: p.project.clone(),
                        task: task.to_string(),
                        kind: "consult",
                        purpose: record.purpose.clone(),
                        reviewer: match reviewers.as_slice() {
                            [one] => one.clone(),
                            _ => String::new(),
                        },
                        verdict: String::new(),
                        outcome: "died".into(),
                        ok: false,
                        at: iso(at),
                        wall_seconds: 0.0,
                    },
                });
            }
        }
    }
    records()
        .filter(|(_, r)| live.contains(r.id.as_str()))
        .map(|(f, _)| (f.root.clone(), f.task.clone()))
        .collect()
}

fn work_rows(found: &[Found], now: DateTime<Utc>, flow: &mut Flow, runs: &mut Vec<Run>) {
    let records = found.iter().filter_map(|f| match &*f.parsed {
        Parsed::Work(Some(r)) => Some((f, r.as_ref())),
        _ => None,
    });
    // `<NN>-<provider>-<model>` is counted per task: with its start it names one run of a repository
    let once = one_of_each(
        records,
        |f, r| {
            (
                f.repo.clone(),
                f.task.clone(),
                r.id.clone(),
                r.started.clone(),
            )
        },
        |r| {
            let state = match crate::work::record::is_pending(&r.status) {
                false => 0,
                true if is_live(r) => 1,
                true => 2,
            };
            (std::cmp::Reverse(r.attempt), state)
        },
    );
    for (p, r) in once {
        let task = &p.task;
        let started = when(&r.started);
        let reviewer = format_reviewer_lineage(&r.provider, &r.model, &r.engine);
        let pending = crate::work::record::is_pending(&r.status);
        if pending && is_live(r) {
            let parked = r.status == "waiting_quota";
            let row = LiveRow {
                project: p.project.clone(),
                task: task.to_string(),
                kind: "work",
                purpose: "work".into(),
                reviewers: vec![reviewer],
                finished: 0,
                of: 1,
                started: started.map(iso).unwrap_or_default(),
                resume_at: r
                    .quota
                    .as_ref()
                    .filter(|_| parked)
                    .and_then(|q| when(&q.resume_at))
                    .map(iso),
            };
            if parked {
                flow.parked.push(row);
            } else {
                flow.running.push(row);
            }
            continue;
        }
        let ended = r.ended.as_deref().and_then(when);
        let Some(at) = ended.or(started).filter(|t| *t <= now + Duration::hours(1)) else {
            continue;
        };
        let wall = if r.elapsed_wall_ms > 0 {
            r.elapsed_wall_ms as f64 / 1000.0
        } else {
            match (started, ended) {
                (Some(s), Some(e)) => (e - s).num_seconds().max(0) as f64,
                _ => 0.0,
            }
        };
        let outcome = if pending { "died" } else { r.status.as_str() };
        let ok = ended_with_result(outcome);
        runs.push(Run {
            at,
            provider: r.provider.clone(),
            model: r.model.clone(),
            engine: r.engine.clone(),
            tokens: r.usage.as_ref().and_then(work_tokens),
            failed: !ok,
            row: DoneRow {
                project: p.project.clone(),
                task: task.to_string(),
                kind: "work",
                purpose: "work".into(),
                reviewer,
                verdict: String::new(),
                outcome: word(outcome),
                ok,
                at: iso(at),
                wall_seconds: wall,
            },
        });
    }
}

// --------------------------------------------------------------------------- the pieces

fn iso(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn when(s: &str) -> Option<DateTime<Utc>> {
    crate::budget::parse_when(s).map(|t| t.to_utc())
}

fn problem(what: &'static str, path: &Path) -> Problem {
    Problem {
        what,
        path: path.display().to_string(),
    }
}

fn unreadable(path: &Path) -> Problem {
    problem("file", path)
}

/// Name every file a reader met and could not use, once.
fn name_unread(unread: Vec<Unread>, problems: &mut Vec<Problem>) {
    for u in unread {
        let p = problem(if u.refused { "skipped" } else { "file" }, &u.path);
        if !problems.iter().any(|have| have.path == p.path) {
            problems.push(p);
        }
    }
}

/// Why `path` is missing from the page.
fn not_read(parsed: &Parsed, path: &Path) -> Problem {
    match parsed {
        Parsed::Skipped => problem("skipped", path),
        _ => unreadable(path),
    }
}

/// Whether the machine-wide health records can be used; no file is a machine without a failure. Their
/// own reader takes a damaged file for an empty one, which here would say that everybody is available.
fn health_records_known(problems: &mut Vec<Problem>) -> bool {
    let home = crate::providers::get_codex_home();
    let Some(path) = c3_core::health::machine_health_path(&home) else {
        return true;
    };
    let known = match read_bounded(&path) {
        Ok(b) => serde_json::from_slice::<Value>(&b).is_ok_and(|v| v.is_object()),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    if !known {
        problems.push(problem("health", &path));
    }
    known
}

/// A state word of a record, held to what such a word looks like.
fn word(s: &str) -> String {
    let ok = !s.is_empty()
        && s.len() <= 32
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if ok { s } else { "failed" }.to_string()
}

/// What a checkout and its linked worktrees have in common: the git common directory; without one
/// the folder itself.
fn repository(root: &Path) -> PathBuf {
    let dir = crate::state_dir::git_common_dir(root).unwrap_or_else(|| root.to_path_buf());
    std::fs::canonicalize(&dir).unwrap_or(dir)
}

/// Where a repository's consultations lie without a `--collab-dir`, and in C3's project folder
/// (`.eck/` where it has not moved): the paths a consultation started with them would use.
fn collab_places(root: &Path) -> [PathBuf; 2] {
    ["", ".c3/collab"].map(|dir| crate::providers::resolve_collab_root(root, dir))
}

/// The list's projects whose folder is there, and `here`. A main checkout comes before the linked
/// worktrees, so that a consultation both carry counts for the project itself.
fn known_projects(
    here: Option<&Path>,
    missing: &mut usize,
    problems: &mut Vec<Problem>,
) -> Vec<Project> {
    let path = projects::list_path().unwrap_or_default();
    let mut list = projects::read(&path).unwrap_or_else(|_| {
        problems.push(problem("list", &path));
        Vec::new()
    });
    // one folder by two names (a link, a short Windows name) is one project
    let mut roots = HashSet::new();
    for p in &mut list {
        p.root = projects::canonical(Path::new(&p.root));
    }
    list.retain(|p| roots.insert(p.root.clone()));
    if let Some(here) = here.map(projects::canonical) {
        let used = collab_places(Path::new(&here)).iter().any(|c| c.is_dir());
        if used && !list.iter().any(|p| p.root == here) {
            list.push(projects::Project {
                root: here,
                ..Default::default()
            });
        }
    }
    let mut out = Vec::new();
    for p in list {
        let root = PathBuf::from(&p.root);
        if !root.is_dir() {
            *missing += 1;
            continue;
        }
        let mut collabs: Vec<PathBuf> = Vec::new();
        for c in p
            .collabs
            .iter()
            .map(PathBuf::from)
            .chain(collab_places(&root))
        {
            // one directory by two names is one
            let c = std::fs::canonicalize(&c).map_or(c, crate::providers::dunce_simplify);
            if !collabs.contains(&c) {
                collabs.push(c);
            }
        }
        out.push(Project {
            name: root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.root.clone()),
            repo: repository(&root),
            root,
            collabs,
        });
    }
    out.sort_by_key(|p| !p.root.join(".git").is_dir());
    out
}

/// The task directories of a collab directory; none when there is no such directory.
fn task_dirs(collab: &Path, problems: &mut Vec<Problem>) -> Vec<(String, PathBuf)> {
    let entries = match std::fs::read_dir(collab) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => {
            problems.push(unreadable(collab));
            return Vec::new();
        }
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
        .filter(|(name, _)| c3_core::task_slug::is_slug(name))
        .collect()
}

fn consult(e: &LedgerEntry) -> Consult {
    let engine = if e.reviewer.engine.is_empty() {
        "codex"
    } else {
        &e.reviewer.engine
    };
    Consult {
        id: e.consult_id.clone(),
        n: e.n,
        at: when(&e.finished_at).or_else(|| when(&e.when)),
        purpose: e.purpose.clone(),
        provider: e.reviewer.provider.clone(),
        model: e.reviewer.model.clone(),
        engine: engine.to_string(),
        verdict: match e.verdict.as_str() {
            v @ ("ACCEPT" | "HOLD" | "REJECT" | "ADVISE") => v.to_string(),
            _ => String::new(),
        },
        failure: failure(e),
        wall: e.wall_seconds,
        tokens: tokens(e, engine),
    }
}

/// Why a consultation gave no usable reply, in one word of ours; empty when it did. The outcome line
/// itself may quote the vendor and is not shown.
fn failure(e: &LedgerEntry) -> String {
    let outcome = if e.bridge_outcome.is_empty() {
        e.extra.get("outcome").and_then(Value::as_str).unwrap_or("")
    } else {
        &e.bridge_outcome
    };
    if c3_core::health::is_usable_outcome(outcome) {
        return String::new();
    }
    for (part, word) in [
        ("timeout after", "timeout"),
        ("stalled after", "stalled"),
        ("stopped at the quota budget", "budget"),
        ("stopped by the operator", "stopped"),
        ("changed during", "files-changed"),
    ] {
        if outcome.contains(part) {
            return word.to_string();
        }
    }
    match e.provider_failure.as_ref().map(|f| f.class.as_str()) {
        Some(class @ ("quota" | "auth" | "permission" | "capability" | "transport" | "burst")) => {
            class.to_string()
        }
        _ => "failed".to_string(),
    }
}

/// The run's tokens: what the CLI reported, else what the codex rollout says of a run cut short.
fn tokens(e: &LedgerEntry, engine: &str) -> Option<(i64, i64, i64)> {
    if let Some(u) = &e.usage {
        let (input, cached) = (u.input_tokens, u.cached_input_tokens);
        // these CLIs count the cache beside the input, the others inside it
        let beside = matches!(engine, "agy" | "grok" | "mcode") || cached > input;
        let fresh = if beside { input } else { input - cached };
        return Some((fresh, cached, u.output_tokens));
    }
    let t = e.tokens.as_ref()?.as_ref()?;
    let input = t["input"].as_i64()?;
    let cached = t["cached"].as_i64().unwrap_or(0);
    Some((
        (input - cached).max(0),
        cached,
        t["output"].as_i64().unwrap_or(0),
    ))
}

/// A work record's tokens: `input_tokens` there are the fresh ones, the cache stands beside them.
fn work_tokens(u: &Value) -> Option<(i64, i64, i64)> {
    let n = |k: &str| u[k].as_i64();
    let input = n("input_tokens")?;
    Some((
        input + n("cache_creation_input_tokens").unwrap_or(0),
        n("cache_read_input_tokens").unwrap_or(0),
        n("output_tokens").unwrap_or(0),
    ))
}

/// The foreground consultations the machine-wide health file names as running, by task; those of a
/// task whose detached run is listed already are left out.
fn foreground(listed: &HashSet<(PathBuf, String)>, flow: &mut Flow) {
    let home = crate::providers::get_codex_home();
    let Some(path) = c3_core::health::machine_health_path(&home) else {
        return;
    };
    let mut at: HashMap<(String, String, String), usize> = HashMap::new();
    for r in c3_core::health::read_machine_health(&path).running {
        let repo = PathBuf::from(&r.repo);
        if listed.contains(&(repo.clone(), r.task.clone()))
            || !crate::liveness::proc::pid_alive(r.pid, &r.start_time)
        {
            continue;
        }
        let key = (r.repo.clone(), r.task.clone(), r.panel.clone());
        if let Some(i) = at.get(&key) {
            let row = &mut flow.running[*i];
            row.reviewers.push(r.label);
            row.of += 1;
            continue;
        }
        at.insert(key, flow.running.len());
        flow.running.push(LiveRow {
            project: repo
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            task: r.task,
            kind: "consult",
            purpose: String::new(),
            reviewers: vec![r.label],
            finished: 0,
            of: 1,
            started: when(&r.since).map(iso).unwrap_or_default(),
            resume_at: None,
        });
    }
}

/// One row per budget group: two groups never share one, whatever their names.
fn plan_rows(groups: Vec<crate::providers::PlanGroup>, now: DateTime<Utc>) -> Vec<PlanRow> {
    let mut out: Vec<PlanRow> = Vec::new();
    for g in groups {
        let name = plan_name(&g.key);
        let taken = |n: &str| out.iter().any(|p| p.name == n);
        let name = (2..)
            .map(|n| format!("{name} ({n})"))
            .find(|n| !taken(n))
            .filter(|_| taken(&name))
            .unwrap_or(name);
        let mut models: Vec<String> = Vec::new();
        for m in g.models {
            if !models.contains(&m) {
                models.push(m);
            }
        }
        out.push(PlanRow {
            name,
            models,
            failure: word_or_empty(&g.failure),
            windows: g.windows.iter().map(|w| window_row(w, now)).collect(),
        });
    }
    // what needs a look first, what has no reading last
    out.sort_by_key(|p| {
        let rank = |s: &str| match s {
            "spent" => 0,
            "runs_out" => 1,
            "left" => 2,
            "on_track" | "early" => 3,
            _ => 4,
        };
        p.windows.iter().map(|w| rank(w.state)).min().unwrap_or(5)
    });
    out
}

fn word_or_empty(s: &str) -> String {
    if s.is_empty() {
        String::new()
    } else {
        word(s)
    }
}

/// The name a person knows the plan by; else its slug from the roster. A group of one model family
/// names it: `Claude: Fable`.
fn plan_name(key: &str) -> String {
    match key {
        "openai-account" => return "ChatGPT".into(),
        "agy-gemini" => return "Antigravity: Gemini".into(),
        "agy-claude-gpt" => return "Antigravity: Claude, GPT".into(),
        _ => {}
    }
    let (plan, family) = key.split_once(':').unwrap_or((key, ""));
    let plan = match plan {
        "claude@login" => "Claude",
        // a key without a plan names the variable its key is in: the source alone is enough
        p => p.split('@').next().unwrap_or(p),
    };
    let family = match family {
        "" => return plan.to_string(),
        "claude-gpt" => "Claude, GPT".to_string(),
        f => {
            let mut letters = f.chars();
            let first = letters.next().map(|c| c.to_ascii_uppercase());
            first.into_iter().chain(letters).collect()
        }
    };
    format!("{plan}: {family}")
}

fn window_row(w: &BudgetWindow, now: DateTime<Utc>) -> WindowRow {
    let f = forecast(w, now);
    WindowRow {
        name: w.name.clone(),
        used: w.used_ratio,
        elapsed: (w.period_secs > 0.0).then_some(w.elapsed_ratio),
        resets_at: (w.resets_at != DateTime::<Utc>::UNIX_EPOCH).then(|| iso(w.resets_at)),
        observed_at: iso(w.observed_at),
        state: f.state,
        left: f.left,
        runs_out_at: f.runs_out_at.map(iso),
    }
}

fn model_rows(entries: &[RosterEntry], runs: &[Run], now: DateTime<Utc>) -> Vec<ModelRow> {
    let row = |provider: &str, model: &str, engine: &str| ModelRow {
        position: None,
        provider: provider.to_string(),
        model: model.to_string(),
        engine: engine.to_string(),
        plan: String::new(),
        off: false,
        last_use: None,
        d7: Use::default(),
        d30: Use::default(),
    };
    // `GLM-5.4` and `glm-5.4` are one model
    let key = |lineage: &str| lineage.to_lowercase();
    let mut rows: Vec<ModelRow> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for e in entries {
        let engine = if e.engine.is_empty() {
            "codex"
        } else {
            &e.engine
        };
        at.entry(key(&format_reviewer_lineage(&e.provider, &e.model, engine)))
            .or_insert(rows.len());
        rows.push(ModelRow {
            position: Some(e.position),
            plan: e.plan.clone(),
            off: e.inactive,
            ..row(&e.provider, &e.model, engine)
        });
    }
    let mut last: HashMap<usize, DateTime<Utc>> = HashMap::new();
    for r in runs {
        if r.provider.is_empty() && r.model.is_empty() {
            continue;
        }
        let i = *at.entry(key(&r.row.reviewer)).or_insert_with(|| {
            rows.push(row(&r.provider, &r.model, &r.engine));
            rows.len() - 1
        });
        last.entry(i)
            .and_modify(|t| *t = (*t).max(r.at))
            .or_insert(r.at);
        let m = &mut rows[i];
        for (days, u) in PERIODS.into_iter().zip([&mut m.d7, &mut m.d30]) {
            if now - r.at <= Duration::days(days) {
                u.add(r);
            }
        }
    }
    for (i, t) in last {
        rows[i].last_use = Some(iso(t));
    }
    // a reviewer that left the roster is shown while the longer period still has its runs
    rows.retain(|m| m.position.is_some() || m.d30.consults + m.d30.worker_runs > 0);
    rows
}

impl Use {
    fn add(&mut self, r: &Run) {
        if r.row.kind == "work" {
            self.worker_runs += 1;
        } else {
            self.consults += 1;
        }
        self.failures += u32::from(r.failed);
        match r.tokens {
            Some((input, cached, output)) => {
                self.tokens_in += input;
                self.tokens_cached += cached;
                self.tokens_out += output;
            }
            None => self.tokens_unknown += 1,
        }
        self.wall_seconds += r.row.wall_seconds;
    }
}

fn out_rows(out: Vec<crate::providers::OutNow>) -> Vec<OutRow> {
    out.into_iter()
        .map(|o| OutRow {
            provider: o.provider,
            model: o.model,
            why: o.kind,
            until: o.until.map(iso),
        })
        .collect()
}

fn health(out: Option<Vec<OutRow>>, problems: &mut Vec<Problem>) -> Health {
    let mut h = Health {
        maintain_on: crate::maintain::enabled(),
        maintain_known: true,
        out,
        ..Default::default()
    };
    match crate::maintain::recorded_state() {
        Ok(Some(s)) => {
            h.last_pass = s.last_pass;
            h.next_due = s.next_due;
            h.engines = s
                .engines
                .into_iter()
                .map(|e| EngineRow {
                    name: e.name,
                    version: e.installed,
                    when: e.when,
                })
                .collect();
        }
        Ok(None) => {}
        Err(_) => {
            h.maintain_known = false;
            problems.push(problem("maintain", &crate::maintain::recorded_state_path()));
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_is_taken_out_of_the_input_only_where_it_is_inside() {
        let entry = |input: i64, cached: i64| -> LedgerEntry {
            serde_json::from_value(serde_json::json!({
                "usage": { "input_tokens": input, "cached_input_tokens": cached, "output_tokens": 7 }
            }))
            .unwrap()
        };
        assert_eq!(tokens(&entry(100, 40), "codex"), Some((60, 40, 7)));
        assert_eq!(tokens(&entry(100, 40), "grok"), Some((100, 40, 7)));
        assert_eq!(tokens(&entry(100, 900), "mcode"), Some((100, 900, 7)));
    }

    #[test]
    fn every_budget_group_has_a_row_and_a_name_of_its_own() {
        let now = DateTime::from_timestamp(1_798_000_000, 0).unwrap();
        let group = |key: &str, model: &str, used: f64| crate::providers::PlanGroup {
            key: key.into(),
            grouped: true,
            models: vec![model.into()],
            windows: vec![BudgetWindow {
                plan: key.into(),
                name: "week".into(),
                used_ratio: used,
                elapsed_ratio: 0.5,
                period_secs: 7.0 * 86400.0,
                resets_at: now + Duration::hours(84),
                source: "snapshot".into(),
                observed_at: now,
                stale: false,
                fresh: true,
                fetch_failure: String::new(),
            }],
            failure: String::new(),
        };
        let rows = plan_rows(
            vec![
                group("claude@login:opus", "opus", 0.1),
                group("claude@login:fable", "fable", 1.0),
                group("max:sonnet", "sonnet", 0.5),
                group("kimi@FIRST_KEY", "k3", 0.5),
                group("kimi@SECOND_KEY", "k3", 0.5),
            ],
            now,
        );
        let got: Vec<(&str, f64)> = (rows.iter())
            .map(|p| (p.name.as_str(), p.windows[0].used))
            .collect();
        assert_eq!(
            got,
            [
                ("Claude: Fable", 1.0), // used up: first
                ("Claude: Opus", 0.1),
                ("max: Sonnet", 0.5),
                ("kimi", 0.5),
                ("kimi (2)", 0.5),
            ]
        );
    }
}
