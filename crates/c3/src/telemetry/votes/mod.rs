//! (arena, stage 2) The installation's arena votes for the hub (`.collab/arena/stage2-contract.md`,
//! "C3"): what the local arena read becomes one signed case per group of replies with a duel, sent
//! by the background sender to `<hub>/v2/arena`, one request each.
//!
//! - Two files in the telemetry home, nothing in the project: the key ([`key`], `arena.key`, made at
//!   the first vote) and the state ([`state`], `arena-votes.json`).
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
use std::path::Path;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::arena::TaskRecords;
use crate::telemetry::complaint::{deletion_state, DeletionState};
use crate::telemetry::notspooled;
use crate::telemetry::spool::{lock_within, FLUSH_LOCK};
use crate::telemetry::{debug_log, switch, telemetry_dir, Hub};

use key::ArenaKey;
use plan::{floor_text, time_text, Kind, ReadCase, Step};
use send::{Answer, Verdict};
use state::{State, Vote, DUE, REFUSED, SENT, STALE};

/// The `forget` message (the contract's, byte for byte).
pub const FORGET_PAYLOAD: &str = r#"{"v":1,"kind":"forget"}"#;
/// How long a planner or the sender waits for the state's lock.
const STATE_WAIT: Duration = Duration::from_secs(2);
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
    let _lock = state::lock(dir, STATE_WAIT)?;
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
/// (`notice_shown`), no deletion is under way or pending at the hub.
pub fn sender_due(dir: &Path, notice_shown: bool, now: DateTime<Utc>) -> bool {
    if !notice_shown || deletion_blocks(dir).is_some() {
        return false;
    }
    state::peek(dir).ok().flatten().is_some_and(|s| {
        s.forget.is_none() && state::due_votes(&s).any(|(_, v)| due_now(&v.due, now))
    })
}

/// After a plan (the caller is no child and telemetry is on): when a vote is due already, start
/// the detached sender quietly - once per command; a vote due later starts nothing.
fn start_sender_if_due(dir: &Path) {
    if sender_due(dir, crate::telemetry::votes_notice_shown(), Utc::now()) {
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

/// The one line about the votes under `dir`: sent, due (from when), waiting (and why), refused;
/// what holds them back.
pub fn status_line(dir: &Path, notice_shown: bool, note: Option<String>) -> String {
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

/// The vote a request goes out with.
struct Picked {
    digest: String,
    rev: u64,
    payload: String,
}

/// Under the state's lock: the next due vote not tried in this run, its attempt counted before it
/// goes out (a revision tried is never replaced in place); the key, made at the first vote.
fn pick(
    dir: &Path,
    now: DateTime<Utc>,
    tried: &BTreeSet<(String, u64)>,
    key: &mut Option<ArenaKey>,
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
    if key.is_none() {
        *key = Some(key::key_or_make(dir)?);
    }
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

/// Send the due votes under `dir` to `base`, within `budget`: the sender lock (none waits for
/// another flush), no deletion under way, then one request per vote, each answer applied at once.
pub fn send_due_in(
    dir: &Path,
    base: &str,
    budget: Duration,
    post: &dyn Fn(&str, Duration) -> Answer,
) -> SendReport {
    let started = Instant::now();
    let mut r = SendReport::default();
    let _sender = match lock_within(&dir.join(FLUSH_LOCK), Duration::ZERO) {
        Ok(Some(l)) => l,
        _ => {
            r.skipped = "another flush is running".into();
            return r;
        }
    };
    if let Some(why) = deletion_blocks(dir) {
        r.skipped = why;
        return r;
    }
    if !state::present(dir) {
        return r;
    }
    if let Some(why) = test_mode_refuses(base) {
        r.skipped = why;
        return r;
    }
    let mut tried: BTreeSet<(String, u64)> = BTreeSet::new();
    let mut renumbered: BTreeSet<String> = BTreeSet::new();
    let mut key: Option<ArenaKey> = None;
    for _ in 0..MAX_REQUESTS {
        let left = budget.saturating_sub(started.elapsed());
        if left < REQUEST_FLOOR {
            r.stopped = "the flush's deadline was reached".into();
            break;
        }
        let picked = match pick(dir, Utc::now(), &tried, &mut key, STATE_WAIT.min(left)) {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(why) => {
                r.stopped = why;
                break;
            }
        };
        tried.insert((picked.digest.clone(), picked.rev));
        let Some(k) = key.as_ref() else { break };
        let left = budget.saturating_sub(started.elapsed());
        let answer = post(&k.envelope(&picked.payload), REQUEST_BUDGET.min(left));
        let verdict = send::verdict(&answer);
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
    /// The hub did not confirm (or could not be asked): why. The key and the records are kept, the
    /// state says a deletion is pending (no vote is planned or sent until it is repeated).
    NotDeleted(String),
    /// The arena key is gone, so nobody can ask the hub to delete what was sent: what to say. The
    /// records are set aside (the case ids are in them), the rest of a deletion goes on.
    KeyLost(String),
}

/// The votes' part of a deletion, run while the caller holds the sender lock: the signed `forget`
/// to the hub FIRST (the state records the deletion before it is asked), then - only once the hub
/// confirmed - the records, the key, and last the mark of the deletion (the state keeps only the
/// time from which cases count again, so nothing forgotten is voted anew). The state's lock is not
/// held while the hub is asked: the mark keeps every plan and every send out. Without a key see
/// [`forget_without_key`].
pub fn forget_in(dir: &Path, hub: &Hub, post: &dyn Fn(&str, Duration) -> Answer) -> ForgetVotes {
    const WAIT: Duration = Duration::from_secs(5);
    let at = Utc::now();
    let k = match key::read_key(dir) {
        key::KeyState::Missing => return forget_without_key(dir, at),
        key::KeyState::Unreadable(why) => {
            return ForgetVotes::NotDeleted(format!(
                "{why}: the votes cannot be deleted at the hub without it"
            ))
        }
        key::KeyState::Key(k) => k,
    };
    if !hub.error.is_empty() {
        return ForgetVotes::NotDeleted(hub.error.clone());
    }
    if let Some(why) = test_mode_refuses(&hub.base) {
        return ForgetVotes::NotDeleted(why);
    }
    let open = || -> Result<(crate::telemetry::spool::FileLock, State), String> {
        let l = state::lock(dir, WAIT)?;
        Ok((l, state::load(dir, &floor_text(at))?.0))
    };
    {
        let (_lock, mut s) = match open() {
            Ok(x) => x,
            Err(why) => return ForgetVotes::NotDeleted(why),
        };
        let mark = s.forget.get_or_insert_with(|| state::ForgetMark {
            since: time_text(at),
            ..Default::default()
        });
        mark.attempts += 1;
        if let Err(why) = state::save(dir, &s) {
            return ForgetVotes::NotDeleted(format!(
                "the deletion could not be recorded before asking the hub ({why})"
            ));
        }
    }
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
    let opened = open();
    let cases = match deleted {
        Ok(n) => n,
        Err(why) => {
            if let Ok((_lock, mut s)) = opened {
                if let Some(m) = s.forget.as_mut() {
                    m.last_error = why.clone();
                }
                let _ = state::save(dir, &s);
            }
            return ForgetVotes::NotDeleted(why);
        }
    };
    let unfinished = |what: &str| {
        ForgetVotes::NotDeleted(format!(
            "the hub deleted the votes ({cases} case(s)), but {what}"
        ))
    };
    // fewer than it took: said once, with the key still here - if another intake holds the rest,
    // only this key can delete it there. Asked again, the deletion ends.
    let sent = opened.as_ref().map_or(0, |(_, s)| state::sent_cases(s)) as u64;
    let opened = match opened {
        Ok((_lock, mut s)) if cases < sent && s.forget.as_ref().is_some_and(|m| !m.fewer_said) => {
            let why = format!(
                "this hub had {cases} of the {sent} case(s) the records show as sent: if another intake took them (CODEX_CONSULT_TELEMETRY_URL), name it again and repeat c3 forget-me; if not, repeat it as it is, that ends the deletion"
            );
            if let Some(m) = s.forget.as_mut() {
                m.last_error = why.clone();
                m.fewer_said = true;
            }
            let _ = state::save(dir, &s);
            return ForgetVotes::NotDeleted(why);
        }
        other => other,
    };
    let counted = if cases < sent {
        format!("{cases} case(s); the records showed {sent} as sent, the others were not there any more")
    } else {
        format!("{cases} case(s)")
    };
    // confirmed: the records first, the mark still on them - without the key nothing can be asked
    // again, so no record of a vote may outlive it
    let (_lock, mut s) = match opened {
        Ok(x) => x,
        Err(why) => return unfinished(&format!("the vote records could not be removed ({why})")),
    };
    s = emptied(&s, at);
    if let Err(why) = state::save(dir, &s) {
        return unfinished(&format!("the vote records could not be removed ({why})"));
    }
    if let Err(e) = fs::remove_file(key::key_path(dir)) {
        if e.kind() != std::io::ErrorKind::NotFound {
            let what = format!(
                "the arena key {} could not be removed ({})",
                key::key_path(dir).display(),
                c3_core::one_line(&e.to_string())
            );
            if let Some(m) = s.forget.as_mut() {
                m.last_error = what.clone();
            }
            let _ = state::save(dir, &s);
            return unfinished(&what);
        }
    }
    s.forget = None;
    ForgetVotes::Deleted(match state::save(dir, &s) {
        Ok(()) => format!(
            "the hub deleted this installation's arena votes ({counted}); the arena key and the vote records are removed"
        ),
        Err(why) => format!(
            "the hub deleted this installation's arena votes ({counted}); the arena key and the vote records are removed, but the mark of the deletion could not be ({why}) - no vote is made until the next c3 forget-me removes it"
        ),
    })
}

/// The state without its cases, for a deletion at `at`: what was decided up to then is not voted
/// again, nor is a case of the records, sent or waiting, up to the newest time it ever bore. The mark
/// of the deletion stays.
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

/// [`forget_in`] without an arena key. No record was ever tried: nothing reached the hub, the
/// records go. Something was sent: it stays there, because only the key could delete it - said
/// plainly, and the records are set aside, since the case ids in them are what its operator needs
/// to remove them.
fn forget_without_key(dir: &Path, at: DateTime<Utc>) -> ForgetVotes {
    if !state::present(dir) {
        return ForgetVotes::Nothing;
    }
    let _lock = match state::lock(dir, Duration::from_secs(5)) {
        Ok(l) => l,
        Err(why) => return ForgetVotes::NotDeleted(why),
    };
    let known = match state::peek(dir) {
        Ok(Some(s)) => Some(s),
        Ok(None) => return ForgetVotes::Nothing,
        Err(_) => None,
    };
    let mut fresh = emptied(&known.clone().unwrap_or_default(), at);
    fresh.forget = None;
    let sent = known.as_ref().map(state::tried_cases);
    if sent == Some(0) {
        return match state::save(dir, &fresh) {
            Ok(()) => ForgetVotes::Deleted(
                "the hub holds no arena vote of this installation; the vote records here are removed".into(),
            ),
            Err(why) => ForgetVotes::NotDeleted(format!(
                "the vote records could not be removed ({why})"
            )),
        };
    }
    let stamp: String = floor_text(at)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let aside = dir.join(format!("arena-votes.left-at-hub-{stamp}.json"));
    // the copy first, then the fresh state over the old one: never a moment without a floor
    if let Err(why) = fs::copy(state::state_path(dir), &aside)
        .map_err(|e| c3_core::one_line(&e.to_string()))
        .and_then(|_| state::save(dir, &fresh))
    {
        return ForgetVotes::NotDeleted(format!("the vote records could not be set aside ({why})"));
    }
    ForgetVotes::KeyLost(format!(
        "the arena key is gone, and only it could delete what was sent: {} at the hub (model names and numbers of problems, nothing else). The case ids are in {} - with them the operator of xelth.com can remove the votes",
        match sent {
            Some(1) => "1 case stays".to_string(),
            Some(n) => format!("{n} cases stay"),
            None => "the records do not read, so any case sent earlier stays".to_string(),
        },
        aside.display()
    ))
}

/// Whether there is anything of the votes to forget: a key, or records of cases.
pub fn to_forget(dir: &Path) -> bool {
    key::key_present(dir)
        || match state::peek(dir) {
            Ok(s) => s.is_some_and(|s| {
                !s.cases.is_empty() || !s.waiting.is_empty() || s.forget.is_some()
            }),
            Err(_) => true,
        }
}

/// Whether a key file is in the telemetry home (a forget has votes to delete).
pub fn key_present(dir: &Path) -> bool {
    key::key_present(dir)
}

/// `c3 forget-me` without a public reference: the votes alone (they need none - the key proves
/// them), under the sender lock. `(exit, lines)`.
pub fn forget_alone(hub: &Hub, dir: &Path) -> (i32, Vec<String>) {
    const F: &str = "codex-telemetry";
    let Ok(Some(_sender)) = lock_within(&dir.join(FLUSH_LOCK), Duration::from_secs(10)) else {
        return (
            1,
            vec![format!(
                "{F}: the arena votes were not deleted - another flush is running (its lock is held); try again when it is done."
            )],
        );
    };
    let base = hub.base.clone();
    match forget_in(dir, hub, &|b, t| send::post(&base, b, t)) {
        ForgetVotes::Nothing => (0, vec![]),
        ForgetVotes::Deleted(l) => (0, vec![format!("{F}: {l}.")]),
        ForgetVotes::KeyLost(l) => (3, vec![format!("{F}: {l}.")]),
        ForgetVotes::NotDeleted(why) => (
            3,
            vec![format!(
                "{F}: the deletion of this installation's arena votes is not finished ({why}); the arena key and the vote records are kept - without the key the votes could no longer be deleted there; c3 forget-me repeats it (until then no vote is sent)."
            )],
        ),
    }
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
    let voter = match key::read_key(&dir) {
        key::KeyState::Key(k) => format!("voter {}", k.voter()),
        key::KeyState::Missing => "no arena key yet (made at the first vote sent)".into(),
        key::KeyState::Unreadable(why) => why,
    };
    println!("arena votes ({}), {voter}:", path.display());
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
pub fn status_lines(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let kp = key::key_path(dir);
    out.push(match key::read_key(dir) {
        key::KeyState::Missing => format!(
            "arena key  : none yet ({} is made at the first vote sent)",
            kp.display()
        ),
        key::KeyState::Unreadable(why) => format!("arena key  : {why}"),
        key::KeyState::Key(k) => format!(
            "arena key  : {} (voter {}; the key never leaves it, the hub keeps the voter id)",
            kp.display(),
            k.voter()
        ),
    });
    let sp = state::state_path(dir);
    out.push(match state::peek(dir) {
        Ok(None) => format!("arena votes: none yet ({})", sp.display()),
        Ok(Some(_)) => format!(
            "arena votes: {} - {}",
            sp.display(),
            status_line(dir, crate::telemetry::votes_notice_shown(), None)
                .trim_start_matches("votes: ")
        ),
        Err(why) => format!("arena votes: {why}"),
    });
    for f in state::aside_files(dir) {
        out.push(format!(
            "arena votes: a state that did not read is kept as {}",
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
        &|b, t| send::post(&base, b, t),
        poll,
        &mut |l| println!("{l}"),
    )
}

/// Start a GitHub confirmation of the key under `dir` (made when there is none) and wait for the
/// hub to see it confirmed: `link` with a fresh nonce, the address and the code said, then
/// `link_status` every `poll` until confirmed, no longer pending, or the code's life (at most 10
/// minutes) is over. Nothing is written while it waits, so Ctrl-C is harmless.
pub fn link_and_wait(
    dir: &Path,
    post: &dyn Fn(&str, Duration) -> Answer,
    poll: Duration,
    say: &mut dyn FnMut(String),
) -> i32 {
    let k = match state::lock(dir, Duration::from_secs(5)).and_then(|_l| key::key_or_make(dir)) {
        Ok(k) => k,
        Err(why) => {
            say(format!("{P}: {why}; nothing was sent."));
            return 1;
        }
    };
    let nonce = key::random_hex8();
    let link = format!(r#"{{"v":1,"kind":"link","nonce":"{nonce}"}}"#);
    let a = post(&k.envelope(&link), REQUEST_BUDGET);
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
    let k = match key::read_key(dir) {
        key::KeyState::Missing => {
            say(format!(
                "{P}: there is no arena key: this installation never voted or confirmed anything."
            ));
            return 0;
        }
        key::KeyState::Unreadable(why) => {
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
