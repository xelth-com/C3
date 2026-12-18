//! (arena, stage 2) The installation's arena votes for the hub (`.collab/arena/stage2-contract.md`,
//! "C3"): what the local arena read becomes one signed case per group of replies with a duel, sent
//! by the background sender to `<hub>/v2/arena`, one request each.
//!
//! - Two files in the telemetry home, nothing in the project: the key ([`key`], `arena.key`, made at
//!   the first request to the hub, which it names) and the state ([`state`], `arena-votes.json`, which
//!   names its voter). The two and the hub belong together ([`not_ours`]).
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
/// How long the sender waits for the state's lock, and a plan: it runs inside `c3 findings`, so it
/// gives way at once - the next decision or `c3 arena` reads the same records again.
const STATE_WAIT: Duration = Duration::from_secs(2);
const PLAN_WAIT: Duration = Duration::from_millis(200);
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

/// Why nothing may be planned or sent in `dir` now: a deletion of this installation's telemetry is
/// recorded (in any phase), or a forget is running.
fn deletion_blocks(dir: &Path) -> Option<String> {
    if !matches!(deletion_state(dir), DeletionState::None) {
        return Some("a deletion of this installation's telemetry is under way".into());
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
    Ok(k)
}

fn read_all(tasks: &[TaskRecords]) -> Vec<ReadCase> {
    tasks.iter().flat_map(read::read_task).collect()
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
        return Ok(Planned::default());
    }
    let _lock = state::lock(dir, PLAN_WAIT)?;
    let (mut s, note) = state::load(dir, &floor_text(now))?;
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
        state::save(dir, &s)?;
    }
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
    let tasks = match crate::arena::read_tasks(collab_root, task, &mut notes) {
        Ok(t) => t,
        Err(why) => {
            debug_log(&format!("arena votes: {why}"));
            return;
        }
    };
    let dir = telemetry_dir();
    match plan_in(&dir, &read_all(&tasks), Utc::now()) {
        Ok(p) => {
            if let Some(n) = p.note {
                debug_log(&format!("arena votes: {n}"));
            }
        }
        Err(why) => debug_log(&format!("arena votes: {why}")),
    }
    start_sender_if_due(&dir);
}

/// Whether a vote under `dir` is due now and may go: the notice that names the votes was shown
/// (`notice_shown`), no deletion is under way or pending at the hub, nothing holds the votes back.
pub fn sender_due(dir: &Path, hub: &Hub, notice_shown: bool, now: DateTime<Utc>) -> bool {
    if !notice_shown || deletion_blocks(dir).is_some() {
        return false;
    }
    state::peek(dir).ok().flatten().is_some_and(|s| {
        s.forget.is_none()
            && state::due_votes(&s).any(|(_, v)| due_now(&v.due, now))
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
        Ok(p) => note = p.note,
        Err(why) => debug_log(&format!("arena votes: {why}")),
    }
    start_sender_if_due(&dir);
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
    let next = state::due_votes(&s)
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
    /// Nothing was asked and nothing new recorded: why, and whether a request of an earlier run is
    /// recorded still (`None`: the records do not say).
    NotBegun(String, Option<bool>),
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
            ForgetVotes::NotBegun(why, pending) => {
                let recorded = match pending {
                    Some(true) => " this time; the request of an earlier run is still recorded, so no vote is sent",
                    Some(false) => " and the request is not recorded, so a vote that could be sent before still can be",
                    None => "",
                };
                (Some(format!("the deletion of this installation's arena votes did not begin ({why}): nothing was asked of the hub{recorded} - run c3 forget-me again.")), true)
            }
        }
    }
}

/// [`ForgetVotes::NotBegun`] for `why`, with what the records say of a request made earlier.
fn not_begun(dir: &Path, why: String) -> ForgetVotes {
    let pending = state::peek(dir)
        .ok()
        .map(|s| s.is_some_and(|s| s.forget.is_some()));
    ForgetVotes::NotBegun(why, pending)
}

/// The votes' part of a deletion. The state records it FIRST, before anything can refuse it, so from
/// then on no vote is planned or sent; then the sender lock of the votes (one on its way ends), the
/// signed `forget` to the hub the votes are at, and only once the hub confirmed the records, the key,
/// and last the mark of the deletion (the state keeps the time from which cases count again, so
/// nothing forgotten is voted anew). The state's lock is not held while the hub is asked. Without a
/// key see [`forget_without_key`].
pub fn forget_in(dir: &Path, hub: &Hub, post: &dyn Fn(&str, Duration) -> Answer) -> ForgetVotes {
    forget_in_at(dir, hub, post, Utc::now())
}

/// [`forget_in`] at the time `at`.
fn forget_in_at(
    dir: &Path,
    hub: &Hub,
    post: &dyn Fn(&str, Duration) -> Answer,
    at: DateTime<Utc>,
) -> ForgetVotes {
    const WAIT: Duration = Duration::from_secs(5);
    if !state::present(dir) && !key::key_present(dir) {
        return ForgetVotes::Nothing;
    }
    let open = || -> Result<(crate::telemetry::spool::FileLock, State), String> {
        let l = state::lock(dir, WAIT)?;
        Ok((l, state::load(dir, &floor_text(at))?.0))
    };
    // the key is read under the state's lock, under which the sender makes it
    let held = match state::lock(dir, WAIT) {
        Ok(l) => l,
        Err(why) => return not_begun(dir, why),
    };
    let key = match key::read_key(dir) {
        key::KeyState::Missing => {
            return forget_without_key(dir, at, "the arena key is gone", false)
        }
        key::KeyState::Key(k) => Ok(k),
        key::KeyState::Unreadable(why) => Err(format!(
            "{why}: the votes cannot be deleted at the hub without it - make the file readable"
        )),
        // a file that holds no key is a lost key: it is kept aside, and the deletion ends as one
        // without a key does - else no `c3 forget-me` would ever lead out. One that cannot be moved
        // stays in the way like one that does not read: the deletion is recorded and waits
        key::KeyState::Damaged(why) => {
            let aside = dir.join(format!("{}{}", key::NO_KEY_FILES, stamp(at)));
            match fs::rename(key::key_path(dir), &aside) {
                Ok(()) => {
                    let lost = format!("{why}; it is kept as {}", aside.display());
                    return forget_without_key(dir, at, &lost, true);
                }
                Err(e) => Err(format!(
                    "{why}, and it could not be set aside ({})",
                    c3_core::one_line(&e.to_string())
                )),
            }
        }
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
        Err(why) => return not_begun(dir, why),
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
    // another key in the place of the votes' own: it deletes what it may have sent itself, and what
    // the records name stays at the hub
    let foreign = !["", state::UNREAD, &k.voter()].contains(&begun.voter.as_str());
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
        let aside = match foreign {
            true => Some(set_aside(dir, at)?),
            false => None,
        };
        let fresh = emptied(&s, at);
        state::save(dir, &fresh)?;
        Ok((s, fresh, aside))
    });
    let (old, mut s, aside) = match emptied {
        Ok(x) => x,
        Err(why) => return unfinished(format!("the vote records could not be removed ({why})")),
    };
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
    let mark = match state::lock(dir, WAIT).and_then(|_lock| state::save(dir, &s)) {
        Ok(()) => String::new(),
        Err(why) => format!(", but the mark of the deletion could not be ({why}) - no vote is made until the next c3 forget-me removes it"),
    };
    if let Some(aside) = aside {
        return ForgetVotes::KeyLost(format!(
            "the arena key here was not the one the votes were sent with; it is removed{mark}. {}",
            left_at_hub(Some(state::tried_cases(&old)), &[aside])
        ));
    }
    // fewer than it took: a deletion whose answer was lost had been there before
    let sent = state::sent_cases(&old) as u64;
    let counted = if cases < sent {
        format!("{cases} case(s); the records showed {sent} as sent, the others were not there any more")
    } else {
        format!("{cases} case(s)")
    };
    let unread = match state::aside_files(dir, state::UNREAD_FILES).as_slice() {
        [] => String::new(),
        files => format!(
            "; what earlier did not read is still here and may be removed by hand: {}",
            files
                .iter()
                .map(|f| f.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    ForgetVotes::Deleted(format!(
        "the hub deleted this installation's arena votes ({counted}); the arena key and the vote records are removed{mark}{unread}"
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

/// What stays at the hub without the key that sent it; `files` hold the records of it.
fn left_at_hub(cases: Option<usize>, files: &[PathBuf]) -> String {
    let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    format!(
"Only the key could delete what was sent: {} at the hub (model names and numbers of problems, nothing else), and so does a GitHub confirmation if one was made with that key. The voter id and the case ids are in {} - with them the operator of xelth.com can remove both",
        match cases {
            Some(1) => "1 case stays".to_string(),
            Some(n) => format!("{n} cases stay"),
            None => "the records do not read, so any case sent earlier stays".to_string(),
        },
        files.join(", ")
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
    let known = match state::peek(dir) {
        Ok(Some(s)) => Some(s),
        Ok(None) if !moved => return ForgetVotes::Nothing,
        // a key file without its records: a key is made with them, so they were here, and nothing
        // says what they sent. The next votes count from now, as after every deletion
        Ok(None) => {
            let floor = match state::save(dir, &emptied(&State::default(), at)) {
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
        return match state::save(dir, &fresh) {
            Ok(()) if moved => ForgetVotes::Deleted(format!(
                "{lost}. No arena vote was sent with the records beside it; they are removed"
            )),
            Ok(()) => ForgetVotes::Deleted(
                "no arena vote was sent with these records; they are removed".into(),
            ),
            Err(why) => not_begun(dir, removed(why)),
        };
    }
    // records made after the key's own were gone or did not read: no id of a case at the hub is in
    // them - those are in the files that did not read, or nowhere
    if (known.as_ref()).is_some_and(|s| s.voter == state::UNREAD) {
        let unread = state::aside_files(dir, state::UNREAD_FILES);
        return match state::save(dir, &fresh) {
            Ok(()) if unread.is_empty() => ForgetVotes::KeyLost(nothing_says(lost)),
            Ok(()) => ForgetVotes::KeyLost(format!("{lost}. {}", left_at_hub(None, &unread))),
            Err(why) => not_begun(dir, removed(why)),
        };
    }
    // the copy first, then the fresh state over the old one: never a moment without a floor
    let aside = match set_aside(dir, at).and_then(|p| state::save(dir, &fresh).map(|()| p)) {
        Ok(p) => p,
        Err(why) => return not_begun(dir, removed(why)),
    };
    // records that do not read now hold the ids themselves, and so may those that did not earlier
    let cases = known.as_ref().map(state::tried_cases);
    let mut files = vec![aside];
    if cases.is_none() {
        files.extend(state::aside_files(dir, state::UNREAD_FILES));
    }
    ForgetVotes::KeyLost(format!("{lost}. {}", left_at_hub(cases, &files)))
}

/// Whether there is anything of the votes to forget: a key, records of cases, a request once made.
pub fn to_forget(dir: &Path) -> bool {
    key::key_present(dir)
        || match state::peek(dir) {
            Ok(s) => s.is_some_and(|s| {
                !(s.cases.is_empty() && s.waiting.is_empty() && s.voter.is_empty())
                    || s.forget.is_some()
            }),
            Err(_) => true,
        }
}

/// Whether a deletion of the votes was begun and is not finished (or its record does not read).
pub fn forget_pending(dir: &Path) -> bool {
    state::peek(dir).map_or(true, |s| s.is_some_and(|s| s.forget.is_some()))
}

/// `c3 forget-me` without a public reference: the votes alone (they need none - the key proves
/// them). `(exit, lines)`.
pub fn forget_alone(hub: &Hub, dir: &Path) -> (i32, Vec<String>) {
    let base = hub.base.clone();
    let (line, left) = forget_in(dir, hub, &|b, t| send::post(&base, b, t)).line();
    let lines = line.map(|l| format!("codex-telemetry: {l}"));
    (if left { 3 } else { 0 }, lines.into_iter().collect())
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
