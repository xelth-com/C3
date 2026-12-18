//! (arena, stage 2) The installation's arena votes for the hub (`.collab/arena/stage2-contract.md`,
//! "C3"): what the local arena read becomes one signed case per group of replies with a duel, sent
//! by the background sender to `<hub>/v2/arena`, one request each.
//!
//! - Two files in the telemetry home, nothing in the project: the key ([`key`], `arena.key`, made at
//!   the first request to the hub, which it names) and the state ([`state`], `arena-votes.json`, which
//!   names its voter). The two and the hub belong together ([`not_ours`]). Beside them, while they
//!   are owed: a deletion asked for ([`FORGET_OWED`]) and the tasks whose plan failed ([`OWED_DIR`]);
//!   both hold votes back.
//! - Looked at after a decision was written (`c3 findings --status/--severity`, also through the MCP
//!   tool) for that task, and by `c3 arena` for what it read ([`after_decision`], [`after_arena`]);
//!   the plan ([`plan`]) makes the revisions, due at a random time within 24 hours.
//! - Sent after the events by the flush ([`send_due`]), inside the flush's time; never before the
//!   notice that names the votes was shown, never while telemetry is off
//!   (`CODEX_CONSULT_TELEMETRY=off`: no key, no record, nothing sent), never while a deletion is
//!   under way; in test mode only to a loopback hub.
//! - `c3 arena --sent` shows every vote word for word; `c3 forget-me` sends the signed `forget`
//!   first and removes the key and the records only after the hub confirmed ([`forget_in`]).
//!
//! Nothing here fails the caller's command: a failure is one line under `C3_DEBUG=1`.

pub mod key;
pub mod plan;
pub mod read;
pub mod send;
pub mod state;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::arena::TaskRecords;
use crate::telemetry::complaint::{deletion_state, DeletionState};
use crate::telemetry::notspooled;
use crate::telemetry::spool::lock_within;
use crate::telemetry::{debug_log, switch, telemetry_dir, Hub};

use key::ArenaKey;
use plan::{floor_text, time_text, Kind, ReadCase, Step};
use send::{Answer, Verdict};
use state::{State, Vote, DUE, REFUSED, SENT, STALE};

/// The `forget` message (the contract's, byte for byte).
pub const FORGET_PAYLOAD: &str = r#"{"v":1,"kind":"forget"}"#;
/// Held by the sender of votes and by a deletion of them, never with the events' sender lock: votes
/// and events do not wait for each other.
pub const SEND_LOCK: &str = "arena-send.lock";
/// How long the sender waits for the state's lock, and a plan: no holder of the lock keeps it during
/// a request, and a plan that still cannot run owes its tasks one (R5), which holds their votes back -
/// so the command need not wait longer.
const STATE_WAIT: Duration = Duration::from_secs(2);
const PLAN_WAIT: Duration = STATE_WAIT;
/// (R5) The tasks owed a plan, one file each (named by the SHA-256 of the task; it holds the task's
/// name and the newest decision the plan that failed had read of it).
pub const OWED_DIR: &str = "arena-plan-owed";
/// A deletion of the votes was asked for and is not yet in the records (the file holds the time).
/// Written without any lock before the deletion begins, so nothing can keep the request from holding
/// the votes back; removed once the deletion is settled or its mark is in the records.
pub const FORGET_OWED: &str = "arena-forget-owed";
/// One request's bound, and the least time a request is started with.
const REQUEST_BUDGET: Duration = Duration::from_secs(8);
const REQUEST_FLOOR: Duration = Duration::from_millis(500);
/// The most requests of one flush.
const MAX_REQUESTS: usize = 64;
/// `c3 arena --confirm-github` waits this long at most, asking every [`POLL`].
const CONFIRM_WAIT: Duration = Duration::from_secs(600);
const POLL: Duration = Duration::from_secs(5);
const P: &str = "c3 arena";

/// Votes are neither planned nor sent here: the plugin's spelling (its harnesses), a reviewer or
/// worker child, a throwaway reviewer worktree.
fn kept_out() -> bool {
    c3_core::spelling::plugin() || crate::engines::child_or_reviewer_worktree().is_some()
}

/// Whether a deletion of the votes was asked for under `dir` and is not yet in the records
/// ([`FORGET_OWED`]).
fn forget_owed(dir: &Path) -> bool {
    dir.join(FORGET_OWED).is_file()
}

/// Why nothing may be planned or sent in `dir` now: a deletion of this installation's telemetry is
/// recorded (in any phase), one of its votes was asked for, or a forget is running.
fn deletion_blocks(dir: &Path) -> Option<String> {
    if !matches!(deletion_state(dir), DeletionState::None) {
        return Some("a deletion of this installation's telemetry is under way".into());
    }
    if forget_owed(dir) {
        return Some("a deletion of this installation's arena votes was asked for and is not finished: c3 forget-me repeats it".into());
    }
    if notspooled::forgetting_owner(&notspooled::local_paths(dir).marker).alive {
        return Some("c3 forget-me is running".into());
    }
    None
}

/// Whether test mode keeps a hub out: votes go only to a loopback hub there.
fn test_mode_refuses(base: &str) -> Option<String> {
    (c3_core::test_hooks::mode_on() && !send::loopback(base))
        .then(|| format!("test mode sends arena messages only to a loopback hub, not {base}"))
}

/// Why nothing may be sent to the hub `base` with the key `k` and the records `s`. The three belong
/// together: the records name the voter, the key its one hub. Where they part - a key or records
/// gone, not read or another's, another hub - a request could make a second voter, a second id of a
/// case, or votes a deletion never reaches. So nothing is sent, nothing is made anew, until
/// `c3 forget-me` settled it ([`forget_in`]).
fn not_ours(s: &State, k: &key::KeyState, base: &str) -> Option<String> {
    let settle = "c3 forget-me settles what the hub has, and votes start anew after that";
    match k {
        key::KeyState::Missing if s.voter.is_empty() => None,
        key::KeyState::Missing => Some(format!("the arena key of this installation is gone: {settle}")),
        key::KeyState::Unreadable(why) => Some(why.clone()),
        key::KeyState::Damaged(why) => Some(format!("{why}: {settle}")),
        // (R2) the records name the hub too: a key whose second line names another one is put right
        // first, or votes and their deletion would go where the others are not
        key::KeyState::Key(k) if k.voter() == s.voter && !s.hub.is_empty() && s.hub != k.hub => {
            Some(format!(
                "the arena key names {} as its hub, the vote records {}: nothing is sent until the second line of the key file is put right",
                k.hub, s.hub
            ))
        }
        key::KeyState::Key(k) if k.voter() == s.voter => (k.hub != base).then(|| {
            format!(
                "the votes of this installation are at {}, not at {base}: one key votes at one hub, until c3 forget-me deleted the votes there",
                k.hub
            )
        }),
        key::KeyState::Key(_) if s.voter.is_empty() || s.voter == state::UNREAD => Some(format!(
            "the records of the votes sent with the arena key are gone or did not read: {settle}"
        )),
        key::KeyState::Key(_) => Some(format!(
            "the arena key is not the one the votes were sent with: {settle}"
        )),
    }
}

/// [`not_ours`] for what `dir` holds and the configured hub, for the lines that say it.
fn held_back(dir: &Path, s: &State, hub: &Hub) -> Option<String> {
    if !hub.error.is_empty() {
        return Some(hub.error.clone());
    }
    not_ours(s, &key::read_key(dir), &hub.base)
}

/// The key for a request to `base`, made when nothing was asked yet, and the records bound to it (the
/// caller holds the state's lock and saves them before the request).
fn bind(dir: &Path, s: &mut State, base: &str) -> Result<ArenaKey, String> {
    if let Some(why) = not_ours(s, &key::read_key(dir), base) {
        return Err(why);
    }
    let k = key::key_or_make(dir, base)?;
    s.voter = k.voter();
    s.hub = k.hub.clone();
    Ok(k)
}

fn read_all(tasks: &[TaskRecords]) -> Vec<ReadCase> {
    tasks.iter().flat_map(read::read_task).collect()
}

/// (R5) The file that says the task `task` is owed a plan by a read whose newest decision is
/// `decided`: one file per task and time, named by both - an entry never changes, so settling one
/// cannot take with it a newer one written at the same moment.
fn owed_path(dir: &Path, task: &str, decided: &str) -> PathBuf {
    let name = state::sha256_hex(format!("{task}\n{decided}").as_bytes());
    dir.join(OWED_DIR).join(name)
}

/// The newest decision among the reads of each task in `read` (empty: none bears a time).
fn newest_by_task(read: &[ReadCase]) -> BTreeMap<&str, &str> {
    let mut out: BTreeMap<&str, &str> = BTreeMap::new();
    for r in read {
        let t = out.entry(r.task.as_str()).or_insert("");
        if c3_core::arena::newer(&r.decided, t) {
            *t = r.decided.as_str();
        }
    }
    out
}

/// What an owed file holds: the task, and the newest decision the failed plan had read of it.
fn owed_of(text: &str) -> (String, String) {
    let mut lines = text.lines();
    let task = lines.next().unwrap_or("").to_string();
    (task, lines.next().unwrap_or("").trim().to_string())
}

/// (R5) The task `task` is owed a plan, by a read whose newest decision is `decided` (may be empty):
/// an entry of its own beside those already there. The error says what was not written.
fn owe_task(dir: &Path, task: &str, decided: &str) -> Result<(), String> {
    let p = owed_path(dir, task, decided);
    fs::create_dir_all(dir.join(OWED_DIR))
        .and_then(|()| fs::write(&p, format!("{task}\n{decided}\n")))
        .map_err(|e| format!("{}: {}", p.display(), c3_core::one_line(&e.to_string())))
}

/// (R5) The entries under `dir`: the file, its task and its time.
fn owed_entries(dir: &Path) -> Vec<(PathBuf, String, String)> {
    fs::read_dir(dir.join(OWED_DIR))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let (task, time) = owed_of(&fs::read_to_string(e.path()).ok()?);
                    Some((e.path(), task, time))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `why`, and what could not be recorded as owed a plan.
fn owed_said(why: String, failed: &[String]) -> String {
    if failed.is_empty() {
        why
    } else {
        format!(
            "{why}; the task could not be recorded as owed a plan ({}), so a vote it changes may still go out",
            failed.join(", ")
        )
    }
}

/// (R5) A plan of `read` that could not be made (`why`): its tasks are owed one, recorded without
/// the state's lock - their votes are held back until a plan of them succeeds. The text says why,
/// and what could not be recorded.
fn owe(dir: &Path, read: &[ReadCase], why: String) -> String {
    let failed: Vec<String> = newest_by_task(read)
        .into_iter()
        .filter_map(|(t, decided)| owe_task(dir, t, decided).err())
        .collect();
    owed_said(why, &failed)
}

/// (R5) A plan of `read` was made: a task it read is owed none any more - when its read is as new as
/// the one that owed it (F15-2): an older read, taken before the decision whose plan failed, does not
/// know that decision. A task it did not read keeps its entries, and so does a newer entry.
fn owed_settled(dir: &Path, read: &[ReadCase]) {
    let newest = newest_by_task(read);
    for (p, task, time) in owed_entries(dir) {
        let settled = (newest.get(task.as_str())).is_some_and(|n| !c3_core::arena::newer(&time, n));
        if settled {
            let _ = fs::remove_file(&p);
        }
    }
}

/// (R5) The tasks owed a plan under `dir`.
fn owed_tasks(dir: &Path) -> BTreeSet<String> {
    (owed_entries(dir).into_iter())
        .map(|(_, task, _)| task)
        .collect()
}

/// (R5) A deletion took the votes: no plan is owed for them any more.
fn owed_cleared(dir: &Path) {
    let _ = fs::remove_dir_all(dir.join(OWED_DIR));
}

/// (R5) The due votes that may go: [`state::due_votes`] without the cases of a task owed a plan.
fn sendable<'a>(
    s: &'a State,
    owed: &'a BTreeSet<String>,
) -> impl Iterator<Item = (&'a String, &'a Vote)> + 'a {
    state::due_votes(s).filter(move |(d, _)| {
        !s.cases
            .get(d.as_str())
            .is_some_and(|c| owed.contains(&c.task))
    })
}

/// What a case of a task owed a plan says of its due vote.
fn owed_line(task: &str) -> String {
    format!(
        "held back: a decision of task {task} is not planned yet - c3 arena or the next decision plans it"
    )
}

/// What a plan did.
#[derive(Debug, Default)]
pub struct Planned {
    pub steps: Vec<Step>,
    /// The state did not read and was moved aside: said.
    pub note: Option<String>,
}

/// Plan the votes of what was read into the state under `dir` at `now`.
pub fn plan_in(dir: &Path, read: &[ReadCase], now: DateTime<Utc>) -> Result<Planned, String> {
    if let Some(why) = deletion_blocks(dir) {
        return Err(format!("no vote is planned: {why}"));
    }
    // a fresh state with nothing to record makes no file (not even the lock's)
    if !state::present(dir) && read.iter().all(|r| r.kind == Kind::NotCounted) {
        owed_settled(dir, read);
        return Ok(Planned::default());
    }
    // (R5) a plan that cannot be made - the lock, a load, a save - owes its tasks one
    let _lock = state::lock(dir, PLAN_WAIT).map_err(|why| owe(dir, read, why))?;
    let (mut s, note) = state::load(dir, &floor_text(now)).map_err(|why| owe(dir, read, why))?;
    if s.forget.is_some() {
        return Err(
            "no vote is planned: a deletion of the votes is pending at the hub (c3 forget-me repeats it)"
                .into(),
        );
    }
    let before = s.clone();
    let steps = plan::plan(
        &mut s,
        read,
        now,
        &mut key::random_u64,
        &mut key::random_hex8,
    );
    if s != before || note.is_some() {
        state::save(dir, &s).map_err(|why| owe(dir, read, why))?;
    }
    owed_settled(dir, read);
    Ok(Planned { steps, note })
}

/// Whether votes are recorded and sent at all: the installation's switch
/// (`CODEX_CONSULT_TELEMETRY`), and not a run's own `--telemetry off`.
fn votes_on(run: Option<bool>) -> bool {
    run != Some(false) && switch(None).on
}

/// After `c3 findings --status/--severity` wrote a decision: plan the votes of that task. Never
/// fails the command.
pub fn after_decision(collab_root: &Path, task: &str, telemetry: Option<bool>) {
    if kept_out() || task.trim().is_empty() || !votes_on(telemetry) {
        return;
    }
    let mut notes = Vec::new();
    let dir = telemetry_dir();
    let tasks = match crate::arena::read_tasks(collab_root, task, &mut notes) {
        Ok(t) => t,
        // (R5, F19-2) a task that cannot be read is owed a plan like one that gave no records
        Err(why) => {
            let failed: Vec<String> = owe_task(&dir, task, "").err().into_iter().collect();
            debug_log(&format!("arena votes: {}", owed_said(why, &failed)));
            return;
        }
    };
    match plan_decision(&dir, task, &tasks, Utc::now()) {
        Ok(p) => {
            if let Some(n) = p.note {
                debug_log(&format!("arena votes: {n}"));
            }
            start_sender_if_due(&dir);
        }
        // (R5) no sender after a plan that did not happen: what it was to change would go out
        Err(why) => debug_log(&format!("arena votes: {why}")),
    }
}

/// The plan after a decision on `task`, of what was read of it (`tasks`). (F15-2) A task that gave no
/// records to read (its ledger does not parse, say) is owed a plan with no time, and nothing is
/// planned: a plan of nothing would settle nothing, and the sender after it would let the vote go
/// that the decision was to change.
fn plan_decision(
    dir: &Path,
    task: &str,
    tasks: &[TaskRecords],
    now: DateTime<Utc>,
) -> Result<Planned, String> {
    if tasks.is_empty() {
        let why =
            format!("the task {task} gave no records to read, so its decision is not planned");
        let failed: Vec<String> = owe_task(dir, task, "").err().into_iter().collect();
        return Err(owed_said(why, &failed));
    }
    plan_in(dir, &read_all(tasks), now)
}

/// Whether a vote under `dir` is due now and may go: the notice that names the votes was shown
/// (`notice_shown`), no deletion is under way or pending at the hub, nothing holds the votes back.
pub fn sender_due(dir: &Path, hub: &Hub, notice_shown: bool, now: DateTime<Utc>) -> bool {
    if !notice_shown || deletion_blocks(dir).is_some() {
        return false;
    }
    let owed = owed_tasks(dir);
    state::peek(dir).ok().flatten().is_some_and(|s| {
        s.forget.is_none()
            && sendable(&s, &owed).any(|(_, v)| due_now(&v.due, now))
            && held_back(dir, &s, hub).is_none()
    })
}

/// After a plan (the caller is no child and telemetry is on): when a vote is due already, start
/// the detached sender quietly - once per command; a vote due later starts nothing.
fn start_sender_if_due(dir: &Path) {
    let hub = crate::telemetry::hub();
    if sender_due(
        dir,
        &hub,
        crate::telemetry::votes_notice_shown(),
        Utc::now(),
    ) {
        crate::telemetry::start_sender_quietly();
    }
}

/// After `c3 arena` read its tasks: plan their votes; the one line about the votes (`None` where
/// votes are kept out).
pub fn after_arena(tasks: &[TaskRecords]) -> Option<String> {
    if kept_out() {
        return None;
    }
    let sw = switch(None);
    if !sw.on {
        return Some(format!(
            "votes: off ({}) - nothing is recorded or sent",
            sw.source
        ));
    }
    let dir = telemetry_dir();
    let mut note = None;
    match plan_in(&dir, &read_all(tasks), Utc::now()) {
        Ok(p) => {
            note = p.note;
            start_sender_if_due(&dir);
        }
        // (R5) no sender after a plan that did not happen
        Err(why) => debug_log(&format!("arena votes: {why}")),
    }
    Some(status_line(
        &dir,
        &crate::telemetry::hub(),
        crate::telemetry::votes_notice_shown(),
        note,
    ))
}

/// `2026-12-18 09:12 UTC` from a time of the state.
fn short_time(t: &str) -> String {
    DateTime::parse_from_rfc3339(t)
        .map(|d| {
            d.with_timezone(&Utc)
                .format("%Y-%m-%d %H:%M UTC")
                .to_string()
        })
        .unwrap_or_else(|_| t.to_string())
}

/// The one line about the votes under `dir` for `hub`: sent, due (from when), waiting (and why),
/// refused; what holds them back.
pub fn status_line(dir: &Path, hub: &Hub, notice_shown: bool, note: Option<String>) -> String {
    let s = match state::peek(dir) {
        Ok(s) => s.unwrap_or_default(),
        Err(why) => return format!("votes: {why}"),
    };
    let (sent, due, waiting, refused, next) = state::counts(&s);
    let mut line = format!("votes: {sent} sent, {due} due");
    if let Some(n) = next.filter(|_| due > 0) {
        line.push_str(&format!(" (from {})", short_time(&n)));
    }
    line.push_str(&format!(", {waiting} waiting"));
    if waiting > 0 {
        let reasons: BTreeSet<&str> = s.waiting.values().map(|w| w.reason.as_str()).collect();
        let shown: Vec<&str> = reasons.iter().take(2).copied().collect();
        line.push_str(&format!(
            " ({}{})",
            shown.join("; "),
            if reasons.len() > 2 { "; ..." } else { "" }
        ));
    }
    if refused > 0 {
        line.push_str(&format!(", {refused} refused by the hub"));
    }
    if let Some(f) = &s.forget {
        line.push_str(&format!(
            " - a deletion of the votes is pending at the hub since {}: none is sent; c3 forget-me repeats it",
            f.since
        ));
    } else if let Some(why) = deletion_blocks(dir) {
        line.push_str(&format!(" - none is planned or sent: {why}"));
    } else if let Some(why) = held_back(dir, &s, hub) {
        line.push_str(&format!(" - none is sent: {why}"));
    } else if !notice_shown && due > 0 {
        line.push_str(" - none is sent before the telemetry notice that names them was shown (the next consultation shows it)");
    }
    // (R5) the due votes of a task whose decision was not planned
    let owed = owed_tasks(dir);
    let held: BTreeSet<&str> = state::due_votes(&s)
        .filter_map(|(d, _)| s.cases.get(d.as_str()))
        .map(|c| c.task.as_str())
        .filter(|t| owed.contains(*t))
        .collect();
    for t in held {
        line.push_str(&format!(" - {}", owed_line(t)));
    }
    line.push_str(" - c3 arena --sent shows each word for word");
    if let Some(n) = note {
        line.push_str(&format!("\nvotes: {n}"));
    }
    line
}

// --------------------------------------------------------------------------- sending

/// What one run of the sender did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SendReport {
    /// Revisions the hub took.
    pub sent: usize,
    /// Revisions the hub refused (not sent again).
    pub refused: usize,
    /// Revisions sent again under the next number (409).
    pub stale: usize,
    /// Why the run stopped before every due vote was sent (`""`: it did not stop).
    pub stopped: String,
    /// Why nothing was tried.
    pub skipped: String,
}

impl SendReport {
    pub fn line(&self) -> String {
        if !self.skipped.is_empty() {
            return format!("arena votes: skipped - {}", self.skipped);
        }
        let mut l = format!(
            "arena votes: {} sent, {} refused, {} again as the next revision",
            self.sent, self.refused, self.stale
        );
        if !self.stopped.is_empty() {
            l.push_str(&format!("; stopped: {}", self.stopped));
        }
        l
    }
}

/// Whether a due time has come (one that does not read has).
fn due_now(due: &str, now: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(due)
        .map(|d| d.with_timezone(&Utc) <= now)
        .unwrap_or(true)
}

/// The vote a request goes out with, and the key that signs it.
struct Picked {
    key: ArenaKey,
    digest: String,
    rev: u64,
    payload: String,
}

/// Under the state's lock: the next due vote not tried in this run, its attempt counted before it
/// goes out (a revision tried is never replaced in place); the state bound to its key, made for the
/// hub `base` when nothing was asked yet ([`bind`]).
fn pick(
    dir: &Path,
    base: &str,
    now: DateTime<Utc>,
    tried: &BTreeSet<(String, u64)>,
    wait: Duration,
) -> Result<Option<Picked>, String> {
    let _lock = state::lock(dir, wait)?;
    let (mut s, _) = state::load(dir, &floor_text(now))?;
    if s.forget.is_some() {
        return Err("a deletion of the votes is pending at the hub".into());
    }
    // a deletion asked for while this sender was under way: no request after it
    if forget_owed(dir) {
        return Err("a deletion of the votes was asked for".into());
    }
    let owed = owed_tasks(dir);
    let next = sendable(&s, &owed)
        .filter(|(d, v)| due_now(&v.due, now) && !tried.contains(&((*d).clone(), v.rev)))
        .min_by(|a, b| a.1.due.cmp(&b.1.due))
        .map(|(d, v)| (d.clone(), v.rev));
    let Some((digest, rev)) = next else {
        return Ok(None);
    };
    let key = bind(dir, &mut s, base)?;
    let Some(v) = s
        .cases
        .get_mut(&digest)
        .and_then(|c| c.votes.iter_mut().find(|v| v.rev == rev))
    else {
        return Ok(None);
    };
    v.attempts += 1;
    let payload = v.payload.clone();
    state::save(dir, &s)?;
    Ok(Some(Picked {
        key,
        digest,
        rev,
        payload,
    }))
}

/// Apply one answer to the vote it answers (found again by case, revision and payload).
fn apply(s: &mut State, p: &Picked, verdict: &Verdict, now: DateTime<Utc>) {
    let Some(c) = s.cases.get_mut(&p.digest) else {
        return;
    };
    let Some(i) = c
        .votes
        .iter()
        .position(|v| v.rev == p.rev && v.payload == p.payload)
    else {
        return;
    };
    match verdict {
        Verdict::Sent(st) => {
            let v = &mut c.votes[i];
            v.state = SENT.into();
            v.answer = st.clone();
            v.sent = time_text(now);
        }
        Verdict::Refused(words) => {
            let v = &mut c.votes[i];
            v.state = REFUSED.into();
            v.answer = words.clone();
        }
        Verdict::Later { why, .. } => c.votes[i].answer = why.clone(),
        Verdict::Stale(held) => {
            c.votes[i].state = STALE.into();
            c.votes[i].answer = format!("the hub holds revision {held}");
            let top = c.votes.iter().map(|v| v.rev).max().unwrap_or(p.rev);
            let next = top.max(*held) + 1;
            match c
                .votes
                .last_mut()
                .filter(|l| l.state == DUE && l.rev > p.rev)
            {
                // a newer revision is due already: it goes out under a number above the hub's
                Some(l) if l.rev <= *held => {
                    if let Some(t) = state::with_rev(&l.payload, next) {
                        l.rev = next;
                        l.payload = t;
                    }
                }
                Some(_) => {}
                None => c.votes.push(Vote {
                    rev: next,
                    payload: state::case_payload(&c.case, next, &c.outcome),
                    made: time_text(now),
                    due: time_text(now),
                    state: DUE.into(),
                    ..Default::default()
                }),
            }
        }
    }
}

/// Send the due votes under `dir` to `base`, within `budget`: the votes' sender lock (none waits for
/// another one), no deletion under way, then one request per vote, each answer applied at once.
pub fn send_due_in(
    dir: &Path,
    base: &str,
    budget: Duration,
    post: &dyn Fn(&str, Duration) -> Answer,
) -> SendReport {
    let started = Instant::now();
    let mut r = SendReport::default();
    if !state::present(dir) {
        return r;
    }
    let _sender = match lock_within(&dir.join(SEND_LOCK), Duration::ZERO) {
        Ok(Some(l)) => l,
        _ => {
            r.skipped = "votes are being sent already".into();
            return r;
        }
    };
    if let Some(why) = deletion_blocks(dir) {
        r.skipped = why;
        return r;
    }
    if let Some(why) = test_mode_refuses(base) {
        r.skipped = why;
        return r;
    }
    let mut tried: BTreeSet<(String, u64)> = BTreeSet::new();
    let mut renumbered: BTreeSet<String> = BTreeSet::new();
    for _ in 0..MAX_REQUESTS {
        let left = budget.saturating_sub(started.elapsed());
        if left < REQUEST_FLOOR {
            r.stopped = "the flush's deadline was reached".into();
            break;
        }
        let picked = match pick(dir, base, Utc::now(), &tried, STATE_WAIT.min(left)) {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(why) => {
                r.stopped = why;
                break;
            }
        };
        tried.insert((picked.digest.clone(), picked.rev));
        let left = budget.saturating_sub(started.elapsed());
        let answer = post(
            &picked.key.envelope(&picked.payload),
            REQUEST_BUDGET.min(left),
        );
        let verdict = send::verdict(&answer, picked.rev);
        // the answer into the CURRENT state (a plan may have run meanwhile)
        let applied = (|| -> Result<(), String> {
            let _lock = state::lock(dir, STATE_WAIT)?;
            let (mut s, _) = state::load(dir, &floor_text(Utc::now()))?;
            apply(&mut s, &picked, &verdict, Utc::now());
            state::save(dir, &s)
        })();
        if let Err(why) = applied {
            // the vote stays due with its attempt counted: sent again, the hub answers `duplicate`
            debug_log(&format!(
                "arena votes: an answer could not be recorded ({why})"
            ));
        }
        match verdict {
            Verdict::Sent(_) => r.sent += 1,
            Verdict::Refused(_) => r.refused += 1,
            Verdict::Stale(_) => {
                r.stale += 1;
                // the next number was above the one it named: asking on would never end
                if !renumbered.insert(picked.digest.clone()) {
                    r.stopped = "the hub refused a revision above its own as old".into();
                    break;
                }
            }
            Verdict::Later { why, stop } => {
                r.stopped = why;
                if stop {
                    break;
                }
            }
        }
    }
    r
}

/// The flush's part (after the events): the due votes, within what is left of the flush's time.
/// Nothing while telemetry is off, before the notice that names the votes was shown, with an intake
/// URL that is refused.
pub fn send_due(budget: Duration) -> SendReport {
    if kept_out() || !switch(None).on {
        return SendReport::default();
    }
    let hub = crate::telemetry::hub();
    let base = hub.base.clone();
    let r = send_due_with(
        &telemetry_dir(),
        &crate::telemetry::real_home_telemetry_dir(),
        &hub,
        budget,
        &|body, t| send::post(&base, body, t),
    );
    if r != SendReport::default() {
        debug_log(&r.line());
    }
    r
}

/// [`send_due`] at `dir`, with the notice's marker under `marker_dir`: nothing without a state,
/// nothing before the marker says the notice that names the votes was shown, nothing to a refused
/// intake URL; else [`send_due_in`].
pub fn send_due_with(
    dir: &Path,
    marker_dir: &Path,
    hub: &Hub,
    budget: Duration,
    post: &dyn Fn(&str, Duration) -> Answer,
) -> SendReport {
    if !state::present(dir) {
        return SendReport::default();
    }
    if !crate::telemetry::votes_notice_shown_in(marker_dir) {
        return SendReport {
            skipped: "none is sent before the notice that names the votes was shown".into(),
            ..Default::default()
        };
    }
    if !hub.error.is_empty() {
        return SendReport {
            skipped: format!("not sent - {}", hub.error),
            ..Default::default()
        };
    }
    send_due_in(dir, &hub.base, budget, post)
}

// --------------------------------------------------------------------------- forget

/// What the votes' part of a deletion did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForgetVotes {
    /// No key and no records: nothing to delete.
    Nothing,
    /// Done: what to say.
    Deleted(String),
    /// The hub did not confirm (or could not be asked): why. The state says a deletion is pending (no
    /// vote is planned or sent until it is repeated), and the key file stays.
    NotDeleted(String),
    /// The hub confirmed, and what follows here did not finish: what. The deletion stays pending (no
    /// vote is planned or sent); the next `c3 forget-me` finishes it.
    Unfinished(String),
    /// Nothing was asked of the hub: why, and whether the request is recorded ([`FORGET_OWED`]
    /// written - then no vote is planned or sent until it is repeated).
    NotBegun(String, bool),
    /// The arena key is gone, so nobody can ask the hub to delete what was sent: what to say. Records
    /// that hold what was sent are set aside (the case ids are in them), the rest of a deletion goes
    /// on.
    KeyLost(String),
}

impl ForgetVotes {
    /// The line for the user (`None`: nothing to say), and whether the votes are not settled (some
    /// stay at the hub, or the deletion is not finished). Every line that is no end names the step
    /// that leads to one.
    pub fn line(&self) -> (Option<String>, bool) {
        match self {
            ForgetVotes::Nothing => (None, false),
            ForgetVotes::Deleted(l) => (Some(format!("{l}.")), false),
            ForgetVotes::KeyLost(l) => (Some(format!("{l}.")), true),
            ForgetVotes::NotDeleted(why) => (Some(format!("the deletion of this installation's arena votes is not finished ({why}); c3 forget-me repeats it, and until it went through no vote is sent and the arena key stays - without it the votes could no longer be deleted at the hub. If it can never go through, remove the arena key by hand (c3 telemetry --status names the file): c3 forget-me then says what stays at the hub.")), true),
            ForgetVotes::Unfinished(what) => (Some(format!("the deletion of this installation's arena votes is not finished here ({what}); the next c3 forget-me finishes it, and until then no vote is sent.")), true),
            ForgetVotes::NotBegun(why, recorded) => {
                let recorded = if *recorded {
                    "; the request is recorded, so no vote is sent"
                } else {
                    " and the request could not be recorded, so a vote that could be sent before still can be"
                };
                (Some(format!("the deletion of this installation's arena votes did not begin ({why}): nothing was asked of the hub{recorded} - run c3 forget-me again.")), true)
            }
        }
    }
}

/// [`ForgetVotes::NotBegun`] inside a deletion whose request is recorded ([`forget_in_at`]).
fn not_begun(why: String) -> ForgetVotes {
    ForgetVotes::NotBegun(why, true)
}

/// The votes' part of a deletion. Its request is recorded FIRST, without a lock ([`FORGET_OWED`]),
/// then in the state, before anything can refuse it, so from then on no vote is planned or sent;
/// then the sender lock of the votes (one on its way ends), the signed `forget` to the hub the votes
/// are at, and only once the hub confirmed the records, the key, and last the mark of the deletion
/// (the state keeps the time from which cases count again, so nothing forgotten is voted anew). The
/// state's lock is not held while the hub is asked. Without a key see [`forget_without_key`].
pub fn forget_in(dir: &Path, hub: &Hub, post: &dyn Fn(&str, Duration) -> Answer) -> ForgetVotes {
    forget_in_at(dir, hub, post, Utc::now())
}

/// [`forget_in`] at the time `at`. (F15-1, F15-4) The request is recorded first, without any lock
/// ([`FORGET_OWED`]): whatever keeps the deletion from beginning - a lock, a file - no vote is planned
/// or sent after the yes until it is repeated. The record goes once the deletion is settled or its
/// mark is in the records; one that cannot be written ends it there, said.
fn forget_in_at(
    dir: &Path,
    hub: &Hub,
    post: &dyn Fn(&str, Duration) -> Answer,
    at: DateTime<Utc>,
) -> ForgetVotes {
    let owed = dir.join(FORGET_OWED);
    if !state::present(dir) && !key::key_present(dir) {
        // a request left with nothing behind it is owed nothing
        let _ = fs::remove_file(&owed);
        return ForgetVotes::Nothing;
    }
    if let Err(e) = fs::write(&owed, time_text(at)) {
        // (F19-6) the way out is said: until that file can be written every forget stops here
        return ForgetVotes::NotBegun(
            format!(
                "{} could not be written ({}) - remove or rename what is in its way",
                owed.display(),
                c3_core::one_line(&e.to_string())
            ),
            false,
        );
    }
    let r = forget_begun(dir, hub, post, at);
    if !matches!(r, ForgetVotes::NotBegun(..)) {
        let _ = fs::remove_file(&owed);
    }
    r
}

/// [`forget_in_at`] once its request is recorded.
fn forget_begun(
    dir: &Path,
    hub: &Hub,
    post: &dyn Fn(&str, Duration) -> Answer,
    at: DateTime<Utc>,
) -> ForgetVotes {
    const WAIT: Duration = Duration::from_secs(5);
    let open = || -> Result<(crate::telemetry::spool::FileLock, State), String> {
        let l = state::lock(dir, WAIT)?;
        Ok((l, state::load(dir, &floor_text(at))?.0))
    };
    // the key is read under the state's lock, under which the sender makes it
    let held = match state::lock(dir, WAIT) {
        Ok(l) => l,
        Err(why) => return not_begun(why),
    };
    // the key file kept aside under `prefix`: the deletion ends as one without a key does - else no
    // `c3 forget-me` would ever lead out. One that cannot be moved stays in the way like one that does
    // not read: the deletion is recorded and waits
    let key_aside = |prefix: &str, why: &str| {
        let aside = dir.join(format!("{prefix}{}", stamp(at)));
        match fs::rename(key::key_path(dir), &aside) {
            Ok(()) => {
                let lost = format!("{why}; it is kept as {}", aside.display());
                Ok(forget_without_key(dir, at, &lost, true))
            }
            Err(e) => Err(format!(
                "{why}, and it could not be set aside ({})",
                c3_core::one_line(&e.to_string())
            )),
        }
    };
    let key = match key::read_key(dir) {
        key::KeyState::Missing => {
            return forget_without_key(dir, at, "the arena key is gone", false)
        }
        // (R1) records that name another voter: nothing is signed with this key - its deletion would
        // take another installation's votes and leave these. Records that name none, or did not
        // read, have no other voter: the key is the only witness left and deletes what it sent
        // (refusing it would leave the votes of a damaged installation at the hub for good), and
        // the closing line says what could not be checked (F16-1)
        key::KeyState::Key(k) => {
            let voter = state::peek(dir).ok().flatten().map(|s| s.voter);
            match voter {
                Some(v) if !v.is_empty() && v != state::UNREAD && v != k.voter() => {
                    // (F15-5) which side was replaced is not known here
                    let why = "the arena key here is not the one these vote records were made with (the key or the records were replaced)";
                    match key_aside(key::OTHER_KEY_FILES, why) {
                        Ok(done) => return done,
                        Err(why) => Err(why),
                    }
                }
                _ => Ok(k),
            }
        }
        key::KeyState::Unreadable(why) => Err(format!(
            "{why}: the votes cannot be deleted at the hub without it - make the file readable"
        )),
        // a file that holds no key is a lost key
        key::KeyState::Damaged(why) => match key_aside(key::NO_KEY_FILES, &why) {
            Ok(done) => return done,
            Err(why) => Err(why),
        },
    };
    let begun = state::load(dir, &floor_text(at)).and_then(|(mut s, _)| {
        let mark = s.forget.get_or_insert_with(|| state::ForgetMark {
            since: time_text(at),
            ..Default::default()
        });
        mark.attempts += 1;
        state::save(dir, &s)?;
        Ok(s)
    });
    drop(held);
    let begun = match begun {
        Ok(s) => s,
        Err(why) => return not_begun(why),
    };
    let not_deleted = |why: String| {
        if let Ok((_lock, mut s)) = open() {
            if let Some(m) = s.forget.as_mut() {
                m.last_error = why.clone();
            }
            let _ = state::save(dir, &s);
        }
        ForgetVotes::NotDeleted(why)
    };
    let k = match key {
        Ok(k) => k,
        Err(why) => return not_deleted(why),
    };
    // (R2) the key and the records name the hub the votes are at: where they part, a deletion at the
    // key's would end with the votes left at the other - the key stays until it is put right
    if !begun.hub.is_empty() && begun.hub != k.hub {
        return not_deleted(format!(
            "the arena key names {} as its hub, the vote records {}: the votes went to the hub the records name - put the second line of the key file right and repeat it",
            k.hub, begun.hub
        ));
    }
    if !hub.error.is_empty() {
        return not_deleted(hub.error.clone());
    }
    if let Some(why) = test_mode_refuses(&hub.base) {
        return not_deleted(why);
    }
    if k.hub != hub.base {
        return not_deleted(format!(
            "the votes are at {}, not at {}: name that hub (CODEX_CONSULT_TELEMETRY_URL) and repeat it",
            k.hub, hub.base
        ));
    }
    let Ok(Some(_sender)) = lock_within(&dir.join(SEND_LOCK), Duration::from_secs(10)) else {
        return not_deleted("a vote is being sent at this moment".into());
    };
    let a = post(&k.envelope(FORGET_PAYLOAD), REQUEST_BUDGET);
    let deleted = a
        .json()
        .filter(|j| a.status == Some(200) && j.get("ok") == Some(&Value::Bool(true)))
        .and_then(|j| {
            j.get("deleted")
                .and_then(|d| d.get("cases"))
                .and_then(Value::as_u64)
        })
        .ok_or_else(|| match a.status {
            Some(200) => "the hub's answer is not a deletion".to_string(),
            _ => a.words(),
        });
    let cases = match deleted {
        Ok(n) => n,
        Err(why) => return not_deleted(why),
    };
    // the hub has nothing of it any more: what is left is here, and the next `c3 forget-me` does it
    let unfinished = |what: String| match not_deleted(format!(
        "the hub deleted the votes ({cases} case(s)), but {what}"
    )) {
        ForgetVotes::NotDeleted(why) => ForgetVotes::Unfinished(why),
        other => other,
    };
    // confirmed: the records first, the mark still on them - without the key nothing can be asked
    // again, so no record of a vote may outlive it
    let emptied = open().and_then(|(_lock, s)| {
        let fresh = emptied(&s, at);
        state::save(dir, &fresh)?;
        Ok((s, fresh))
    });
    let (old, mut s) = match emptied {
        Ok(x) => x,
        Err(why) => return unfinished(format!("the vote records could not be removed ({why})")),
    };
    owed_cleared(dir);
    if let Err(e) = fs::remove_file(key::key_path(dir)) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return unfinished(format!(
                "the arena key {} could not be removed ({})",
                key::key_path(dir).display(),
                c3_core::one_line(&e.to_string())
            ));
        }
    }
    s.forget = None;
    // (R6) a mark that stays holds every vote back: the deletion is not finished, and the next
    // `c3 forget-me` takes it off. Said directly - recording the error needs the same lock
    if let Err(why) = state::lock(dir, WAIT).and_then(|_lock| state::save(dir, &s)) {
        return ForgetVotes::Unfinished(format!(
            "the hub deleted the votes ({cases} case(s)), but the mark of the deletion could not be taken off the vote records ({why})"
        ));
    }
    // fewer than it took: a deletion whose answer was lost had been there before
    let sent = state::sent_cases(&old) as u64;
    let counted = if cases < sent {
        format!("{cases} case(s); the records showed {sent} as sent, the others were not there any more")
    } else {
        format!("{cases} case(s)")
    };
    // (F16-1) records that did not read name no voter, so the key was the only witness of what was
    // sent: it deleted what IT sent, and whether those records were its own nobody can tell
    let unread = state::aside_files(dir, state::UNREAD_FILES);
    if unread.is_empty() {
        return ForgetVotes::Deleted(format!(
            "the hub deleted this installation's arena votes ({counted}); the arena key and the vote records are removed"
        ));
    }
    let files: Vec<String> = unread.iter().map(|f| f.display().to_string()).collect();
    ForgetVotes::Deleted(format!(
        "the hub deleted what the arena key here had sent ({counted}); the arena key and the vote records are removed. Records that did not read are still here ({}): whether they were made with this key cannot be told - if they were not, their cases stay at the hub; they may be removed by hand",
        files.join(", ")
    ))
}

/// The state without its cases, for a deletion at `at`: what was decided up to then is not voted
/// again, nor is a case of the records, sent or waiting, up to the newest time it ever bore. The mark
/// of the deletion stays; the next votes are another voter's.
fn emptied(s: &State, at: DateTime<Utc>) -> State {
    let floor = floor_text(at);
    let cases = s.cases.iter().map(|(d, c)| (d, &c.decided));
    let waiting = s.waiting.iter().map(|(d, w)| (d, &w.decided));
    let mut forgotten: BTreeMap<String, String> = BTreeMap::new();
    for (d, t) in cases.chain(waiting).chain(s.forgotten.iter()) {
        let known = forgotten.get(d).unwrap_or(&floor);
        if c3_core::arena::newer(t, known) {
            forgotten.insert(d.clone(), t.clone());
        }
    }
    State {
        floor,
        forgotten,
        forget: s.forget.clone(),
        ..State::default()
    }
}

/// A time as a part of a file name.
fn stamp(at: DateTime<Utc>) -> String {
    floor_text(at)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// A copy of the vote records beside them, for a deletion at `at` that leaves votes at the hub.
fn set_aside(dir: &Path, at: DateTime<Utc>) -> Result<PathBuf, String> {
    let aside = dir.join(format!("{}{}.json", state::LEFT_FILES, stamp(at)));
    fs::copy(state::state_path(dir), &aside)
        .map(|_| aside)
        .map_err(|e| c3_core::one_line(&e.to_string()))
}

/// What stays at the hub without the key that sent it; `files` hold the records of it. (R8) It claims
/// only what the records say: `counts` - the cases the hub took, and those asked without an answer
/// that settles it (a refusal for good is neither) - or `None` for records that do not read, of which
/// nothing is claimed.
fn left_at_hub(counts: Option<(usize, usize)>, files: &[PathBuf]) -> String {
    let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    let files = files.join(", ");
    let (stays, ids) = match counts {
        Some((sent, open)) => {
            let sent = match sent {
                1 => "1 case stays".to_string(),
                n => format!("{n} cases stay"),
            };
            let more = match open {
                0 => String::new(),
                n => format!(" and up to {n} more may (asked without an answer that settles it)"),
            };
            (
                format!("{sent} at the hub{more}"),
                format!("The voter id and the case ids are in {files} - with them the operator of xelth.com can remove both"),
            )
        }
        None => (
            "the records do not read, so any case sent earlier stays at the hub".to_string(),
            format!("What is left of the records is in {files}: where the voter id and the case ids still read there, the operator of xelth.com can remove both with them"),
        ),
    };
    format!(
        "Only the key could delete what was sent: {stays} (model names and numbers of problems, nothing else), and so does a GitHub confirmation if one was made with that key. {ids}"
    )
}

/// What stays at the hub when the key is lost and no record of what it sent is left.
fn nothing_says(lost: &str) -> String {
    format!("{lost}. The vote records that belonged to it are gone, so nothing says what was sent with it: any case sent earlier stays at the hub (model names and numbers of problems, nothing else), and so does a GitHub confirmation if one was made with that key")
}

/// [`forget_in`] without an arena key (`lost` says how it went; `moved`: a key file was set aside for
/// it just now, and `lost` names it - then every outcome says so); the caller holds the state's lock.
/// Nothing was ever asked of the hub: the records go. Something
/// was: it stays there, because only the key could delete it - said plainly, and the records are set
/// aside, since the case ids in them are what its operator needs to remove them. Records made after
/// the key's own were gone or did not read hold nothing of it: they go, and the line names the files
/// that did not read, or says that nothing is left.
fn forget_without_key(dir: &Path, at: DateTime<Utc>, lost: &str, moved: bool) -> ForgetVotes {
    // (R5) the records saved for a deletion: no plan is owed for votes that are gone
    let saved = |s: &State| state::save(dir, s).map(|()| owed_cleared(dir));
    let known = match state::peek(dir) {
        Ok(Some(s)) => Some(s),
        Ok(None) if !moved => return ForgetVotes::Nothing,
        // a key file without its records: a key is made with them, so they were here, and nothing
        // says what they sent. The next votes count from now, as after every deletion
        Ok(None) => {
            let floor = match saved(&emptied(&State::default(), at)) {
                Ok(()) => String::new(),
                Err(why) => format!("; the time from which cases count again could not be recorded ({why}), so a case decided before may be voted once more"),
            };
            return ForgetVotes::KeyLost(format!("{}{floor}", nothing_says(lost)));
        }
        Err(_) => None,
    };
    let mut fresh = emptied(&known.clone().unwrap_or_default(), at);
    fresh.forget = None;
    let removed = |why: String| {
        let key = if moved {
            format!("{lost}; ")
        } else {
            String::new()
        };
        format!("{key}the vote records could not be removed ({why})")
    };
    if (known.as_ref()).is_some_and(|s| s.voter.is_empty() && state::tried_cases(s) == 0) {
        // (F15-7) a mark on such records is of a deletion the hub may have confirmed (the records
        // were emptied before it was to go): nothing claims that no vote was sent
        let mark = (known.as_ref()).and_then(|s| s.forget.as_ref());
        return match (saved(&fresh), mark) {
            (Ok(()), Some(m)) if moved => ForgetVotes::Deleted(format!(
                "{lost}. The mark of the deletion begun {} is taken off; the records left name no vote",
                m.since
            )),
            (Ok(()), Some(m)) => ForgetVotes::Deleted(format!(
                "the mark of the deletion begun {} is taken off; the records left name no vote",
                m.since
            )),
            (Ok(()), None) if moved => ForgetVotes::Deleted(format!(
                "{lost}. No arena vote was sent with the records beside it; they are removed"
            )),
            (Ok(()), None) => ForgetVotes::Deleted(
                "no arena vote was sent with these records; they are removed".into(),
            ),
            (Err(why), _) => not_begun(removed(why)),
        };
    }
    // records made after the key's own were gone or did not read: no id of a case at the hub is in
    // them - those are in the files that did not read, or nowhere
    if (known.as_ref()).is_some_and(|s| s.voter == state::UNREAD) {
        let unread = state::aside_files(dir, state::UNREAD_FILES);
        return match saved(&fresh) {
            Ok(()) if unread.is_empty() => ForgetVotes::KeyLost(nothing_says(lost)),
            Ok(()) => ForgetVotes::KeyLost(format!("{lost}. {}", left_at_hub(None, &unread))),
            Err(why) => not_begun(removed(why)),
        };
    }
    // the copy first, then the fresh state over the old one: never a moment without a floor
    let aside = match set_aside(dir, at).and_then(|p| saved(&fresh).map(|()| p)) {
        Ok(p) => p,
        Err(why) => return not_begun(removed(why)),
    };
    // records that do not read now may still hold the ids, and so may those that did not earlier
    let counts = (known.as_ref()).map(|s| (state::sent_cases(s), state::open_cases(s)));
    let mut files = vec![aside];
    if counts.is_none() {
        files.extend(state::aside_files(dir, state::UNREAD_FILES));
    }
    ForgetVotes::KeyLost(format!("{lost}. {}", left_at_hub(counts, &files)))
}

/// Whether there is anything of the votes to forget: a key, records of cases, a request once made.
pub fn to_forget(dir: &Path) -> bool {
    key::key_present(dir)
        || forget_owed(dir)
        || match state::peek(dir) {
            Ok(s) => s.is_some_and(|s| {
                !(s.cases.is_empty() && s.waiting.is_empty() && s.voter.is_empty())
                    || s.forget.is_some()
            }),
            Err(_) => true,
        }
}

/// Whether a deletion of the votes was asked for or begun and is not finished (or its record does not
/// read).
pub fn forget_pending(dir: &Path) -> bool {
    forget_owed(dir) || state::peek(dir).map_or(true, |s| s.is_some_and(|s| s.forget.is_some()))
}

/// What the line says of a deletion asked for and not in the records yet ([`FORGET_OWED`]).
fn forget_owed_line(dir: &Path) -> Option<String> {
    let p = dir.join(FORGET_OWED);
    let since = fs::read_to_string(&p).ok()?;
    Some(format!(
        "a deletion of the votes was asked for at {} and is not in the records yet ({}): none is planned or sent - c3 forget-me repeats it",
        since.trim(),
        p.display()
    ))
}

/// `c3 forget-me` without a public reference: the votes alone (they need none - the key proves
/// them). `(exit, lines)`.
pub fn forget_alone(hub: &Hub, dir: &Path) -> (i32, Vec<String>) {
    let base = hub.base.clone();
    let r = forget_in(dir, hub, &|b, t| send::post(&base, b, t));
    let (line, left) = r.line();
    let lines = line.map(|l| format!("codex-telemetry: {l}"));
    // (F19-6) 3 is a deletion that is recorded and waits; one whose request could not even be
    // written is a plain failure, as in [`crate::telemetry::forget_with`]
    let exit = match (&r, left) {
        (ForgetVotes::NotBegun(_, false), _) => 1,
        (_, true) => 3,
        (_, false) => 0,
    };
    (exit, lines.into_iter().collect())
}

// --------------------------------------------------------------------------- the lines

/// `c3 arena --sent`: every vote word for word, with its state; the cases that wait.
pub fn print_sent() -> i32 {
    let dir = telemetry_dir();
    let path = state::state_path(&dir);
    let sw = switch(None);
    if !sw.on {
        println!(
            "{P}: telemetry is off ({}): no vote is recorded or sent.",
            sw.source
        );
    }
    if let Some(l) = forget_owed_line(&dir) {
        println!("{P}: {l}.");
    }
    let s = match state::peek(&dir) {
        Ok(Some(s)) => s,
        Ok(None) => {
            println!(
                "{P}: no arena vote is recorded ({} does not exist).",
                path.display()
            );
            return 0;
        }
        Err(why) => {
            println!("{P}: {why}");
            return 1;
        }
    };
    let not_sent = held_back(&dir, &s, &crate::telemetry::hub());
    let voter = match key::read_key(&dir) {
        key::KeyState::Key(k) => format!("voter {} at {}", k.voter(), k.hub),
        key::KeyState::Missing if s.voter.is_empty() => {
            "no arena key yet (made at the first request to the hub)".into()
        }
        key::KeyState::Missing => "the arena key is gone".into(),
        key::KeyState::Unreadable(why) | key::KeyState::Damaged(why) => why,
    };
    println!("arena votes ({}), {voter}:", path.display());
    if let Some(why) = not_sent {
        println!("none is sent: {why}");
    }
    if !s.floor.is_empty() {
        println!("only cases decided after {} are voted", s.floor);
    }
    if let Some(f) = &s.forget {
        println!(
            "a deletion of the votes is pending at the hub since {} ({} attempt(s), the last: {}) - c3 forget-me repeats it",
            f.since, f.attempts, f.last_error
        );
    }
    let owed = owed_tasks(&dir);
    for (digest, c) in &s.cases {
        let held = s.waiting.contains_key(digest);
        println!("case {} (task {}, decided {}):", c.case, c.task, c.decided);
        if c.votes.is_empty() {
            println!("  never sent; withdrawn before it was due");
        }
        for v in &c.votes {
            let when = match v.state.as_str() {
                SENT => format!("sent {}", v.sent),
                DUE if held => "held back while the case waits".to_string(),
                DUE if owed.contains(&c.task) => owed_line(&c.task),
                DUE => format!("due from {}", v.due),
                _ => format!("made {}", v.made),
            };
            let answer = if v.answer.is_empty() {
                String::new()
            } else {
                format!(" - {}", v.answer)
            };
            println!("  rev {} {} ({when}{answer}):", v.rev, v.state);
            println!("    {}", v.payload);
        }
    }
    for w in s.waiting.values() {
        println!("waiting (task {}): {}", w.task, w.reason);
    }
    if s.cases.is_empty() && s.waiting.is_empty() {
        println!("no case is recorded");
    }
    0
}

/// The lines of `c3 telemetry --status` about the two files.
pub fn status_lines(dir: &Path, hub: &Hub) -> Vec<String> {
    let mut out = Vec::new();
    let kp = key::key_path(dir);
    let bound = state::peek(dir).is_ok_and(|s| s.is_some_and(|s| !s.voter.is_empty()));
    out.push(match key::read_key(dir) {
        key::KeyState::Missing if bound => format!("arena key  : gone ({})", kp.display()),
        key::KeyState::Missing => format!(
            "arena key  : none yet ({} is made at the first request to the hub)",
            kp.display()
        ),
        key::KeyState::Unreadable(why) | key::KeyState::Damaged(why) => {
            format!("arena key  : {why}")
        }
        key::KeyState::Key(k) => format!(
            "arena key  : {} (voter {} at {}; the key never leaves it, the hub keeps the voter id)",
            kp.display(),
            k.voter(),
            k.hub
        ),
    });
    let sp = state::state_path(dir);
    out.push(match state::peek(dir) {
        Ok(None) => format!("arena votes: none yet ({})", sp.display()),
        Ok(Some(_)) => format!(
            "arena votes: {} - {}",
            sp.display(),
            status_line(dir, hub, crate::telemetry::votes_notice_shown(), None)
                .trim_start_matches("votes: ")
        ),
        Err(why) => format!("arena votes: {why}"),
    });
    if let Some(l) = forget_owed_line(dir) {
        out.push(format!("arena votes: {l}"));
    }
    for (prefix, what) in [
        (state::UNREAD_FILES, "a state that did not read is kept as"),
        (
            state::LEFT_FILES,
            "votes of an earlier key stay at the hub, their ids are in",
        ),
    ] {
        for f in state::aside_files(dir, prefix) {
            out.push(format!("arena votes: {what} {}", f.display()));
        }
    }
    for f in state::aside_files(dir, key::NO_KEY_FILES) {
        out.push(format!(
            "arena key  : a file that held no key is kept as {}",
            f.display()
        ));
    }
    for f in state::aside_files(dir, key::OTHER_KEY_FILES) {
        out.push(format!(
            "arena key  : a key that was not the votes' own is kept as {}",
            f.display()
        ));
    }
    out
}

// --------------------------------------------------------------------------- GitHub

/// The hub's answer to a message that needs no case state: the JSON object of a 200 with `ok`.
fn ok_json(a: &Answer) -> Result<Value, String> {
    match a.json() {
        Some(j) if a.status == Some(200) && j.get("ok") == Some(&Value::Bool(true)) => Ok(j),
        _ => Err(a.words()),
    }
}

/// A hub for an arena message, or why there is none.
fn arena_hub() -> Result<String, String> {
    let hub = crate::telemetry::hub();
    if !hub.error.is_empty() {
        return Err(hub.error);
    }
    if let Some(why) = test_mode_refuses(&hub.base) {
        return Err(why);
    }
    Ok(hub.base)
}

/// `c3 arena --confirm-github`: telemetry on and an arena hub, then [`link_and_wait`].
pub fn confirm_github() -> i32 {
    let sw = switch(None);
    if !sw.on {
        println!(
            "{P}: telemetry is off ({}): no vote is sent, so there is nothing to confirm.",
            sw.source
        );
        return 1;
    }
    let base = match arena_hub() {
        Ok(b) => b,
        Err(why) => {
            println!("{P}: {why}; nothing was sent.");
            return 1;
        }
    };
    let poll = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_ARENA_POLL_MS")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis)
        .unwrap_or(POLL);
    link_and_wait(
        &telemetry_dir(),
        &base,
        &|b, t| send::post(&base, b, t),
        poll,
        &mut |l| println!("{l}"),
    )
}

/// Start a GitHub confirmation of the key under `dir` (made when there is none) at the hub `base` and
/// wait for the hub to see it confirmed: `link` with a fresh nonce, the address and the code said, then
/// `link_status` every `poll` until confirmed, no longer pending, or the code's life (at most 10
/// minutes) is over. Nothing is written while it waits, so Ctrl-C is harmless.
pub fn link_and_wait(
    dir: &Path,
    base: &str,
    post: &dyn Fn(&str, Duration) -> Answer,
    poll: Duration,
    say: &mut dyn FnMut(String),
) -> i32 {
    let bound = || -> Result<(ArenaKey, crate::telemetry::spool::FileLock), String> {
        if let Some(why) = deletion_blocks(dir) {
            return Err(why);
        }
        // a deletion waits for this lock, so its message comes after the link's and ends it
        let Ok(Some(sender)) = lock_within(&dir.join(SEND_LOCK), Duration::from_secs(10)) else {
            return Err("votes are being sent or deleted at this moment".into());
        };
        let _lock = state::lock(dir, Duration::from_secs(5))?;
        let (mut s, _) = state::load(dir, &floor_text(Utc::now()))?;
        if s.forget.is_some() {
            return Err(
                "a deletion of the votes is pending at the hub (c3 forget-me repeats it)".into(),
            );
        }
        let k = bind(dir, &mut s, base)?;
        state::save(dir, &s)?;
        Ok((k, sender))
    };
    let (k, sender) = match bound() {
        Ok(x) => x,
        Err(why) => {
            say(format!("{P}: {why}; nothing was sent."));
            return 1;
        }
    };
    let nonce = key::random_hex8();
    let link = format!(r#"{{"v":1,"kind":"link","nonce":"{nonce}"}}"#);
    let a = post(&k.envelope(&link), REQUEST_BUDGET);
    drop(sender);
    if a.status == Some(404) {
        say(format!(
            "{P}: the hub offers no GitHub confirmation now ({}).",
            a.words()
        ));
        return 1;
    }
    let j = match ok_json(&a) {
        Ok(j) => j,
        Err(why) => {
            say(format!(
                "{P}: the hub did not start a confirmation ({why})."
            ));
            return 1;
        }
    };
    let text = |k: &str| j.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (code, url) = (text("code"), text("url"));
    if code.is_empty() || url.is_empty() {
        say(format!(
            "{P}: the hub's answer names no code and no address; nothing is confirmed."
        ));
        return 1;
    }
    let lives = j
        .get("expires_in")
        .and_then(Value::as_u64)
        .map(Duration::from_secs)
        .unwrap_or(CONFIRM_WAIT)
        .min(CONFIRM_WAIT);
    let minutes = lives.as_secs().div_ceil(60);
    say(format!(
        "{P}: open {url}, sign in with GitHub and type the code {code}"
    ));
    say(format!("{P}: waiting up to {minutes} min for the hub to see it confirmed (Ctrl-C stops waiting and changes nothing; run this again for a new code)"));
    let started = Instant::now();
    let status = r#"{"v":1,"kind":"link_status"}"#;
    let mut last = String::new();
    while started.elapsed() < lives {
        std::thread::sleep(poll.min(lives.saturating_sub(started.elapsed())));
        let a = post(&k.envelope(status), REQUEST_BUDGET);
        match ok_json(&a) {
            Ok(j) => {
                if j.get("confirmed") == Some(&Value::Bool(true)) {
                    say(format!("{P}: confirmed - the hub counts this installation's votes as GitHub votes (c3 arena --forget-github takes it back)."));
                    return 0;
                }
                if j.get("pending") == Some(&Value::Bool(false)) {
                    say(format!("{P}: the code is no longer pending at the hub (expired or replaced): nothing is confirmed; run c3 arena --confirm-github again."));
                    return 1;
                }
            }
            Err(why) => last = why,
        }
    }
    say(format!(
        "{P}: no confirmation within {minutes} min{}; nothing is confirmed - run c3 arena --confirm-github again.",
        if last.is_empty() {
            String::new()
        } else {
            format!(" (the hub's last answer: {last})")
        }
    ));
    1
}

/// `c3 arena --forget-github`.
pub fn forget_github() -> i32 {
    unlink_in(&telemetry_dir(), arena_hub(), &mut |l| println!("{l}"))
}

/// Take the GitHub confirmation of the key under `dir` back at the hub `base` (`Err`: why there is
/// no hub). No key: nothing was ever confirmed.
pub fn unlink_in(dir: &Path, base: Result<String, String>, say: &mut dyn FnMut(String)) -> i32 {
    let s = state::peek(dir).ok().flatten().unwrap_or_default();
    let key = key::read_key(dir);
    let apart = match &base {
        Ok(b) => not_ours(&s, &key, b),
        Err(_) => None,
    };
    if let Some(why) = apart {
        say(format!("{P}: {why}; nothing was sent."));
        return 1;
    }
    let k = match key {
        key::KeyState::Missing => {
            say(format!(
                "{P}: there is no arena key: this installation never voted or confirmed anything."
            ));
            return 0;
        }
        key::KeyState::Unreadable(why) | key::KeyState::Damaged(why) => {
            say(format!("{P}: {why}; nothing was sent."));
            return 1;
        }
        key::KeyState::Key(k) => k,
    };
    let base = match base {
        Ok(b) => b,
        Err(why) => {
            say(format!("{P}: {why}; nothing was sent."));
            return 1;
        }
    };
    let a = send::post(
        &base,
        &k.envelope(r#"{"v":1,"kind":"unlink"}"#),
        REQUEST_BUDGET,
    );
    match ok_json(&a) {
        Ok(_) => {
            say(format!(
                "{P}: the hub took the GitHub confirmation of this installation's votes back."
            ));
            0
        }
        Err(why) => {
            say(format!(
                "{P}: the hub did not take the confirmation back ({why}); run this again."
            ));
            3
        }
    }
}

#[cfg(test)]
mod tests;
