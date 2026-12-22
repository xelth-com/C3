//! The steps of the votes (`docs/votes-client.md`): each reads the key state, asks
//! [`c3_votes_client::rows`] (and `cases`) what to do, and does it. Nothing here fails a run: what did
//! not go through is a clause of the run's one line ([`crate::telemetry::lines`]).
//!
//! Every C5 reads the key state anew, right before the request, and signs with the key
//! `arena.key.retiring` holds in THAT read (K17, G6) - never with one carried over from the step
//! before.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use c3_votes::limits::RETRY_AFTER_FALLBACK;
use c3_votes::{
    classify, retry_after_delay, AnswerClass, Confirmed, Limits, Nonce, Payload, RequestKind,
};
use c3_votes_client::cases::{read_task, snapshot, RecordsError, Snapshot};
use c3_votes_client::github::{self, After, Ask, Refused, Turn, Turns, C6};
use c3_votes_client::rows::{
    self, By, C1e as Mark, C2Write, C4After, C4Failure, C4Step, DropOp, FileNow, FileStep, KeyRef,
    KeyStep, KeyView, Listed, Next, RetireOp, RunContext, RunFacts, Sent, Slot, C1, C2, C4, C7,
};
use c3_votes_client::{Key, RULES};
use serde_json::Value;

use super::files::{Home, KeyRead, Pruned};
use super::{names, wire};
use crate::telemetry::lines::{
    one_line, utc, votes_display, Act, Dropped, Ended, Heard, Line, NoForget, NoGithub, NoSender,
    Said, Signer, Unmade, Unsent, READ_JUST_NOW,
};

/// This build has the votes on.
pub const BUILD_ON: bool = true;
/// The bound of a whole sender (R13).
const SENDER_BOUND: Duration = Duration::from_secs(10);
/// Less than this left: the sender stops instead of starting a request it must cut.
const LEFT_MIN: Duration = Duration::from_millis(200);

/// One request: the intake, the body, the time left for it ([`wire::post`]).
type Post = dyn Fn(&str, &[u8], Duration) -> wire::Reply + Send + Sync;
/// Fills a buffer with random bytes, or says why not.
type Random = dyn Fn(&mut [u8]) -> Result<(), String> + Send + Sync;

/// The request, the clocks and the OS source of randomness, as the steps use them.
pub struct Tools {
    pub post: Box<Post>,
    pub now: Box<dyn Fn() -> u64 + Send + Sync>,
    pub random: Box<Random>,
    /// The bound of a whole sender.
    pub bound: Duration,
    /// Waits so long.
    pub wait: Box<dyn Fn(Duration) + Send + Sync>,
    /// The time since a moment of its own, on a clock that never goes back.
    pub elapsed: Box<dyn Fn() -> Duration + Send + Sync>,
}

impl Tools {
    /// The network, this machine's clock, the OS source.
    pub fn real() -> Tools {
        let start = Instant::now();
        Tools {
            post: Box::new(wire::post),
            now: Box::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
            }),
            random: Box::new(|buf| {
                rustls::crypto::ring::default_provider()
                    .secure_random
                    .fill(buf)
                    .map_err(|_| "the system gave no random bytes".to_string())
            }),
            bound: SENDER_BOUND,
            wait: Box::new(std::thread::sleep),
            elapsed: Box::new(move || start.elapsed()),
        }
    }

    fn random<const N: usize>(&self) -> Result<[u8; N], String> {
        let mut b = [0u8; N];
        (self.random)(&mut b).map(|()| b)
    }
}

/// The level `notice-shown` records (R32): `None` without a record, or for anything but a number.
fn notice_level() -> Option<u32> {
    std::fs::read_to_string(crate::telemetry::notice_marker())
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Where this process runs (R15).
fn context() -> RunContext {
    if c3_core::spelling::plugin() {
        RunContext::Plugin
    } else if crate::engines::in_c3_child() {
        RunContext::Child
    } else if crate::engines::child_or_reviewer_worktree().is_some() {
        RunContext::ReviewerWorktree
    } else {
        RunContext::Run
    }
}

/// What this run's `allowed` is read from; `telemetry` is the run's own `--telemetry on|off`. The unit
/// tests of this crate are never allowed here: they would vote from the home of the machine they run on.
pub fn facts(telemetry: Option<bool>) -> RunFacts {
    RunFacts {
        build_on: BUILD_ON && !cfg!(test),
        telemetry_on: crate::telemetry::switch(telemetry).on,
        notice_level: notice_level(),
        context: context(),
    }
}

/// One run of `c3` as the votes see it: whether it is allowed - read once, when it starts (K7) - and
/// the intake it is configured for.
#[derive(Clone)]
pub struct Run {
    allowed: bool,
    intake: String,
    home: Arc<Home>,
    tools: Arc<Tools>,
}

impl Run {
    /// Read when the run starts, BEFORE it prints the notice ([`facts`]).
    pub fn read(telemetry: Option<bool>) -> Run {
        Run::with(
            rows::allowed(&facts(telemetry)),
            &crate::telemetry::hub().base,
            Home::at(&crate::telemetry::telemetry_dir()),
            Tools::real(),
        )
    }

    /// A run with everything given.
    pub fn with(allowed: bool, intake: &str, home: Home, tools: Tools) -> Run {
        Run {
            allowed,
            intake: intake.to_string(),
            home: Arc::new(home),
            tools: Arc::new(tools),
        }
    }

    /// The same run, not allowed unless `by_starter` too: a panel member and the background of a
    /// `--detach` take over what the run that started them read when IT started.
    pub fn and(mut self, by_starter: bool) -> Run {
        self.allowed &= by_starter;
        self
    }

    /// Whether the run is allowed.
    pub fn allowed(&self) -> bool {
        self.allowed
    }

    // ------------------------------------------------------------------------------ C1, C1e

    /// C1: a consultation starts. The key to remember, and a line when `make` failed.
    pub fn start(&self) -> (Option<KeyRef>, Option<String>) {
        if !self.allowed {
            return (None, None);
        }
        let made = self.home.make(&self.intake, || self.tools.random());
        let remembered = match rows::c1(made.answered.as_ref(), &self.intake) {
            C1::Remember(k) => Some(k),
            C1::Nothing => None,
        };
        let line = made.failed.and_then(|e| one_line(&[Line::NoMark(e)]));
        (remembered, line)
    }

    /// C1e: the consultation ends, its entry is about to be committed. The mark of the entry, if it
    /// gets one, and a line when the key state could not be read.
    pub fn mark_for_entry(
        &self,
        remembered: Option<&KeyRef>,
        consult_id: &str,
    ) -> (Option<String>, Option<String>) {
        if !self.allowed || remembered.is_none() {
            return (None, None);
        }
        let read = self.home.read_keys();
        match (rows::c1e(remembered, &read.view), &read.file) {
            (Mark::Mark(_), Some(file)) => (Some(file.key().mark(consult_id)), None),
            _ => {
                let failed = matches!(read.view, KeyView::NoKey(_) | KeyView::Failed);
                let line = failed.then(|| Line::NoMark(self.home.failed_read(&read.view)));
                let line = line.and_then(|l| one_line(&[l]));
                (None, line)
            }
        }
    }

    // ----------------------------------------------------------------------------------- C2

    /// C2: the run read these tasks under `collab_root` (names as typed or as listed). A line when
    /// something could not be read or queued.
    pub fn after_records(&self, collab_root: &Path, tasks: &[String]) -> Option<String> {
        one_line(&self.c2(collab_root, tasks))
    }

    /// [`Run::after_records`], its clauses.
    fn c2(&self, collab_root: &Path, tasks: &[String]) -> Vec<Line> {
        if !self.allowed || tasks.is_empty() {
            return Vec::new();
        }
        let read = self.home.read_keys();
        let k = match rows::c2(&read.view, &self.intake) {
            C2::Snapshots(k) => k,
            C2::Nothing => return Vec::new(),
            C2::Failed => return vec![Line::NoSnapshot(self.home.failed_read(&read.view))],
        };
        let Some(key) = read.file.as_ref().map(|f| f.key()) else {
            return Vec::new();
        };
        let tables = names::tables();
        let mut unread: Vec<String> = Vec::new();
        let mut unlisted: Option<String> = None;
        // each outcome with the number of its cases
        let mut unmade: Vec<(usize, Unmade)> = Vec::new();
        // once the lock was not to be had, it is not waited for again
        let mut locked_out: Option<String> = None;
        for typed in tasks {
            let task = match entry_name(collab_root, typed) {
                Ok(Some(task)) => task,
                Ok(None) => continue,
                Err(()) => {
                    unread.push(typed.clone());
                    continue;
                }
            };
            let dir = collab_root.join(&task);
            let (sessions, findings) = match (
                read_json(&dir.join("sessions.json")),
                read_json(&dir.join("findings.json")),
            ) {
                (Ok(None), _) => continue,
                (Ok(Some(s)), Ok(f)) => (s, f.unwrap_or(Value::Null)),
                _ => {
                    unread.push(task);
                    continue;
                }
            };
            let cases = match read_task(
                &task,
                &sessions,
                &findings,
                &key,
                RULES,
                &tables,
                &crate::arena::LocalIdentity,
            ) {
                Ok(c) => c,
                Err(RecordsError::FindingsUnread) => {
                    unread.push(task);
                    continue;
                }
            };
            for case in &cases {
                let Snapshot::Message(message) = snapshot(case) else {
                    continue;
                };
                let signed = key.sign(&Payload::Case(message.clone()));
                let mut step = || -> Result<(), Unmade> {
                    if let Some(e) = &locked_out {
                        return Err(Unmade::NotQueued(e.clone()));
                    }
                    let held = self.home.lock();
                    if let Err(e) = &held {
                        locked_out = Some(e.clone());
                        return Err(Unmade::NotQueued(e.clone()));
                    }
                    // R43 (b): decided on a read in this hold - signed with the key of the run's
                    // read, written only while that key is still the usable one
                    let now = self.home.read_in(&held);
                    let same = rows::usable(&now.view, &self.intake) == Some(&k);
                    let at = self.home.file_now(&k.voter, &signed.name);
                    let unread = at.queued == Slot::Unreadable || at.ok == Slot::Unreadable;
                    match rows::c2_write(&now.view, &self.intake, same, at) {
                        C2Write::Write => {
                            let random = self.tools.random().map_err(Unmade::NotQueued)?;
                            let due =
                                rows::due_time((self.tools.now)(), u64::from_be_bytes(random));
                            (self.home)
                                .queue(&k.voter, &signed.name, due, &signed.body)
                                .map_err(|e| Unmade::NotQueued(why(&e)))?;
                            match self.home.prune(&k.voter, &message) {
                                Ok(()) => Ok(()),
                                Err(Pruned::NotRemoved(e)) => Err(Unmade::OlderNotRemoved(e)),
                                Err(Pruned::NotListed(e)) => {
                                    unlisted = Some(e);
                                    Ok(())
                                }
                            }
                        }
                        C2Write::RemoveQueued => (self.home.unqueue(&k.voter, &signed.name))
                            .map(|_| ())
                            .map_err(|e| Unmade::CopyNotRemoved(why(&e))),
                        // R44: withheld while a file of the case cannot be read - said, not silent
                        C2Write::Skip if unread => Err(Unmade::Withheld),
                        C2Write::Skip | C2Write::Nothing => Ok(()),
                        C2Write::Failed => Err(Unmade::NotQueued(self.home.failed_read(&now.view))),
                    }
                };
                if let Err(what) = step() {
                    match unmade.iter_mut().find(|(_, w)| *w == what) {
                        Some((n, _)) => *n += 1,
                        None => unmade.push((1, what)),
                    }
                }
            }
        }
        let mut said = Vec::new();
        if !unread.is_empty() {
            said.push(Line::RecordsUnread(unread));
        }
        said.extend(unmade.into_iter().map(|(n, what)| Line::Unmade { n, what }));
        said.extend(unlisted.map(Line::NotListed));
        said
    }

    // ------------------------------------------------------------------------------- the sender

    /// C0: the sender of this run, once, at its end. A line when it sent, or when something did not
    /// go through. It never changes the run's exit code.
    pub fn sender(&self) -> Option<String> {
        one_line(&self.send())
    }

    /// [`Run::sender`], its clauses.
    fn send(&self) -> Vec<Line> {
        if !self.allowed {
            return Vec::new();
        }
        let _one = match self.home.sender_lock() {
            Ok(Some(lock)) => lock,
            Ok(None) => return Vec::new(),
            Err(e) => return vec![Line::NothingSent(NoSender::NoLock(e))],
        };
        let end = Instant::now() + self.tools.bound;
        self.home.wait_until(Some(end));
        let said = self.send_until(end);
        self.home.wait_until(None);
        said
    }

    /// C0's local phase (R43 (a)): the key read, the listing, the removals and the reading of the
    /// due payloads, in one hold of `arena.key.lock`, released before the first request.
    fn local_phase(&self) -> Local {
        let held = self.home.lock();
        let read = self.home.read_in(&held);
        let mut said = Vec::new();
        let listing = self.home.listing().unwrap_or_else(|e| {
            said.push(Line::NotListed(why(&e)));
            Vec::new()
        });
        let plan = rows::c0(
            true,
            true,
            &read.view,
            &self.intake,
            &listing,
            (self.tools.now)(),
        );
        if plan.failed {
            return Local {
                read,
                plan,
                due: Vec::new(),
                said,
            };
        }
        let folders = (plan.remove_folders.iter()).map(|f| self.home.remove_listed_folder(f));
        let files = (plan.remove_files.iter()).map(|(f, file)| self.home.remove_listed(f, file));
        let (removed, unremoved): (Vec<_>, Vec<_>) = folders.chain(files).partition(Result::is_ok);
        if let Some(Err(e)) = unremoved.last() {
            let (n, e) = (unremoved.len(), why(e));
            said.push(Line::NotRemoved { n, e });
        } else if read.view == KeyView::None && removed.iter().any(|r| matches!(r, Ok(true))) {
            said.push(Line::LostKeyRemoved);
        }
        let mut due: Vec<rows::MessageFile> = Vec::new();
        if let Some(k) = rows::usable(&read.view, &self.intake) {
            let own = k.voter.to_hex();
            let mut unread = (listing.iter().filter(|f| f.name == own))
                .flat_map(|f| &f.files)
                .filter(|(_, l)| *l == Listed::Unreadable)
                .count();
            for (_, file) in &plan.send {
                match self.home.message_at(&k.voter, file) {
                    Ok(m) => due.push(m),
                    Err(Slot::Unreadable) => unread += 1,
                    Err(_) => {}
                }
            }
            if unread > 0 {
                said.push(Line::FilesUnread(unread));
            }
        }
        due.sort_by_key(|m| (m.due, m.name));
        drop(held);
        Local {
            read,
            plan,
            due,
            said,
        }
    }

    /// [`Run::sender`] under its lock, until `end`.
    fn send_until(&self, end: Instant) -> Vec<Line> {
        let left = || end.saturating_duration_since(Instant::now());
        let Local {
            read,
            plan,
            due,
            mut said,
        } = self.local_phase();
        if plan.failed {
            // what the local phase read is said, too (F26-4)
            let e = self.home.failed_read(&read.view);
            said.insert(0, Line::NothingSent(NoSender::KeyUnread(e)));
            return said;
        }
        if plan.c5.is_some() {
            said.push(c5(&self.home, &self.tools, &left));
        }
        if let Some(k) = rows::usable(&read.view, &self.intake) {
            said.extend(self.send_due(k, due, &left));
        }
        said
    }

    /// C3 for the due messages of `k`, read in C0's hold and sorted by due time, then name: one
    /// record per answer, one clause per record (R45).
    fn send_due(
        &self,
        k: &KeyRef,
        due: Vec<rows::MessageFile>,
        left: &dyn Fn() -> Duration,
    ) -> Vec<Line> {
        let total = due.len();
        let mut records = Vec::new();
        let mut unsent = None;
        for (i, m) in due.into_iter().enumerate() {
            let now_left = left();
            if now_left < LEFT_MIN {
                let secs = self.tools.bound.as_secs();
                unsent = Some((total - i, Unsent::NoTime { secs }));
                break;
            }
            let reply = (self.tools.post)(&k.intake, &m.body, now_left);
            let class = classify(
                RequestKind::Case,
                &m.name,
                reply.status,
                &reply.body,
                reply.retry_after.as_deref(),
                &Limits::V2,
            );
            // R43: the file is acted on from what it holds, read in the hold it changes under
            let held = self.home.lock();
            let at = match &held {
                Ok(_) => Ok(self.home.file_now(&k.voter, &m.name)),
                Err(e) => Err(e.clone()),
            };
            // a `410` goes to C7 whatever became of the file (section 4)
            let reaction = rows::on_answer(
                &Sent::Case(k.clone()),
                &class,
                (self.tools.now)(),
                at.as_ref().copied().unwrap_or_default(),
            );
            let act = match at {
                Ok(at) => self.after_answer(&k.voter, &m.name, reaction.file, at),
                Err(e) => Act::NoLock(e),
            };
            drop(held);
            let (signer, forget) = match reaction.key {
                Some(KeyStep::C7(j)) => {
                    let (signer, forget) = c7(&self.home, &self.tools, &j, left);
                    (Some(signer), forget)
                }
                _ => (None, None),
            };
            records.push(Line::Sent {
                name: m.name.to_hex(),
                intake: k.intake.clone(),
                heard: reply.heard(),
                confirmed: matches!(class, AnswerClass::Confirmed(_)),
                act,
                signer,
            });
            records.extend(forget);
            if rows::stops(reply.status) == Next::Stop {
                if i + 1 < total {
                    unsent = Some((total - i - 1, Unsent::After(reply.heard())));
                }
                break;
            }
        }
        records.extend(unsent.map(|(n, why)| Line::NotSent { n, why }));
        records
    }

    /// The file of a message after its answer, in the hold of the read `at`: what was done (R46).
    fn after_answer(
        &self,
        voter: &c3_votes::VoterId,
        name: &c3_votes::Name,
        step: Option<FileStep>,
        at: FileNow,
    ) -> Act {
        let (act, done) = match step {
            Some(FileStep::RenameOk) => (Act::RenamedOk, self.home.acknowledge(voter, name)),
            Some(FileStep::DueAt(t)) => (Act::DueSet(t), self.home.set_due(voter, name, t)),
            Some(FileStep::RemoveQueued) => (Act::QueuedRemoved, self.home.unqueue(voter, name)),
            Some(FileStep::Keep) | None => match (at.queued, at.ok) {
                (Slot::Absent, Slot::Absent) => (Act::Gone, Ok(true)),
                (queued, ok) => (Act::Left { queued, ok }, Ok(true)),
            },
        };
        match done {
            Ok(true) => act,
            Ok(false) => Act::Gone,
            Err(e) => Act::Failed(Box::new(act), why(&e)),
        }
    }

    /// The end of a run that read `tasks`, after its own output and with no lock of a task held: C2,
    /// then the sender. The line to say.
    pub fn end(&self, collab_root: &Path, tasks: &[String]) -> Option<String> {
        let mut said = self.c2(collab_root, tasks);
        said.extend(self.send());
        one_line(&said)
    }
}

/// What C0's local phase found and did, in its one hold.
struct Local {
    read: KeyRead,
    plan: rows::SenderPlan,
    /// The due messages of the usable key, read in the hold, by due time and name.
    due: Vec<rows::MessageFile>,
    /// What it says.
    said: Vec<Line>,
}

/// One line of an error.
fn why(e: &std::io::Error) -> String {
    c3_core::one_line(&e.to_string())
}

/// The task's name as its directory entry spells it (section 1), whatever was typed: `None` when there
/// is no such task, an error when the folder of the tasks cannot be read.
fn entry_name(collab_root: &Path, typed: &str) -> Result<Option<String>, ()> {
    let entries = match std::fs::read_dir(collab_root) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    let names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    if names.iter().any(|n| n == typed) {
        return Ok(Some(typed.to_string()));
    }
    // another spelling leads to the folder only where the file system ignores case
    Ok(collab_root
        .join(typed)
        .is_dir()
        .then(|| names.into_iter().find(|n| n.eq_ignore_ascii_case(typed)))
        .flatten())
}

/// A JSON file of the records (a byte-order mark removed): `None` when it is not there.
fn read_json(path: &Path) -> Result<Option<Value>, ()> {
    match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b))
            .map(Some)
            .map_err(|_| ()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

// ----------------------------------------------------------------------------------- C7, C5, C4

/// C7: the hub answered `410` to a request that `j` signed: what became of j, and its forget when
/// that was tried.
fn c7(
    home: &Home,
    tools: &Tools,
    j: &KeyRef,
    left: &dyn Fn() -> Duration,
) -> (Signer, Option<Line>) {
    let view = home.read_keys().view;
    let signer = match rows::c7(&view, j) {
        C7::RetireThenC5(j) => match home.retire(&j) {
            (RetireOp::Failed, e) => return (Signer::NotRetired(e), None),
            (RetireOp::Rename, _) => Signer::Retired,
            // another process was there first
            (RetireOp::NoChange, _) => match home.read_keys().view {
                KeyView::Retiring(now) if now == j => Signer::Retired,
                v @ (KeyView::NoKey(_) | KeyView::Failed) => {
                    return (Signer::NotRetired(home.failed_read(&v)), None)
                }
                _ => Signer::NotHere,
            },
        },
        C7::C5(_) => Signer::Retired,
        C7::Nothing => return (Signer::NotHere, None),
        C7::Failed => return (Signer::NotRetired(home.failed_read(&view)), None),
    };
    (signer, Some(c5(home, tools, left)))
}

/// C5 outside C4: the key state is read again here, and the key of this read signs.
fn c5(home: &Home, tools: &Tools, left: &dyn Fn() -> Duration) -> Line {
    let read = home.read_keys();
    forget_once(home, tools, &read, By::Sender, left).0
}

/// C5 on one read: `forget`, signed with the retiring key of THIS read, to the intake that key names;
/// confirmed - `drop(k)`. Its clause, and whether that key is done with here. `left`: the time there is
/// for the request, asked right before it.
fn forget_once(
    home: &Home,
    tools: &Tools,
    read: &KeyRead,
    by: By,
    left: &dyn Fn() -> Duration,
) -> (Line, bool) {
    let none = |intake: Option<String>, why| (Line::NoForget { intake, why }, false);
    let (k, file) = match (&read.view, &read.file) {
        (KeyView::Retiring(k), Some(file)) => (k, file),
        (KeyView::NoKey(_) | KeyView::Failed, _) => {
            return none(None, NoForget::KeyUnread(home.failed_read(&read.view)))
        }
        _ => return none(None, NoForget::NotRetiring),
    };
    let left = left();
    if left < LEFT_MIN {
        let secs = tools.bound.as_secs();
        return none(Some(k.intake.clone()), NoForget::NoTime { secs });
    }
    let signed = file.key().sign(&Payload::Forget);
    let reply = (tools.post)(&k.intake, &signed.body, left);
    let class = classify(
        RequestKind::Forget,
        &signed.name,
        reply.status,
        &reply.body,
        reply.retry_after.as_deref(),
        &Limits::V2,
    );
    let deleted = match &class {
        AnswerClass::Confirmed(Confirmed::Forget { deleted }) => *deleted,
        _ => 0,
    };
    let reaction = rows::on_answer(
        &Sent::Forget(k.clone(), by),
        &class,
        (tools.now)(),
        FileNow::default(),
    );
    let confirmed = matches!(reaction.key, Some(KeyStep::Drop(_)));
    let dropped = match rows::c4_after(C4Step::Forget { confirmed }, k) {
        C4After::Drop(k) => Some(home.drop_key(&k)),
        _ => None,
    };
    let done = dropped.as_ref().is_some_and(|d| {
        let op = d.as_ref().copied().unwrap_or(DropOp::Failed);
        rows::c4_after(C4Step::Drop(op), k) == C4After::ReadAgain
    });
    let line = Line::Forget {
        name: signed.name.to_hex(),
        intake: k.intake.clone(),
        heard: reply.heard(),
        confirmed: dropped.map(|d| {
            let did = match d {
                Ok(DropOp::RemoveFolderThenFile) => Dropped::Removed,
                Ok(_) => Dropped::NotRetiring,
                Err((path, e)) => Dropped::Stopped { path, e },
            };
            (deleted, did)
        }),
    };
    (line, done)
}

/// C4: `c3 arena --forget`, and the first step of `c3 forget-me` - whatever the switches say, with no
/// precondition before `retire`, until the files show no key: then it ends zero (`true`).
pub fn forget(home: &Home, tools: &Tools, said: &mut Said) -> bool {
    let mut round = 0;
    let mut asked = false;
    loop {
        round += 1;
        // R46: the files of a lost key are counted in the hold of the read that shows no key
        let (read, lost) = {
            let held = home.lock();
            let read = home.read_in(&held);
            let lost = (held.is_ok() && read.view == KeyView::None)
                .then(|| home.shown().map_or(0, |(m, others)| m.len() + others));
            (read, lost.unwrap_or(0))
        };
        let (line, done) = match rows::c4(&read.view, round) {
            C4::EndZero => {
                if !asked {
                    said.say(Line::NoKey);
                }
                if lost > 0 {
                    let dir = home.message_dir();
                    said.say(Line::LostFiles { n: lost, dir });
                }
                return true;
            }
            C4::Nonzero(C4Failure::File(_) | C4Failure::Read) => {
                let why = NoForget::KeyUnread(home.failed_read(&read.view));
                (Line::NoForget { intake: None, why }, false)
            }
            C4::Nonzero(C4Failure::Rounds) => {
                let rounds = rows::MAX_ROUNDS;
                (Line::StillAKey { rounds }, false)
            }
            C4::Retire(k) => {
                let (op, e) = home.retire(&k);
                if rows::c4_after(C4Step::Retire(op), &k) == C4After::ReadAgain {
                    continue;
                }
                let line = Line::NoForget {
                    intake: Some(k.intake),
                    why: NoForget::NotRetired(e),
                };
                (line, false)
            }
            C4::C5(_) => {
                asked = true;
                forget_once(home, tools, &read, By::C4, &|| wire::REQUEST_TIMEOUT)
            }
        };
        said.say(line);
        if !done {
            return false;
        }
    }
}

// ----------------------------------------------------------------------- C6, the GitHub commands

/// The key a GitHub command signs with, decided on one read (row C6): with no key in an allowed run
/// `make`, once, then again from the state the files show.
fn github_key(
    home: &Home,
    tools: &Tools,
    facts: &RunFacts,
    intake: &str,
) -> Result<(KeyRef, Key), NoGithub> {
    let mut made = false;
    loop {
        let read = home.read_keys();
        let unusable = || NoGithub::KeyUnusable(home.failed_read(&read.view));
        match github::c6(&read.view, facts, intake) {
            C6::Go(k) => {
                let file = read.file.as_ref().ok_or_else(unusable)?;
                return Ok((k, file.key()));
            }
            C6::Make if made => {
                return Err(NoGithub::NotMade("it was gone at the next read".into()))
            }
            C6::Make => {
                made = true;
                if let Some(e) = home.make(intake, || tools.random()).failed {
                    return Err(NoGithub::NotMade(e));
                }
            }
            C6::Refused(why) => {
                return Err(match why {
                    Refused::Retiring => NoGithub::Retiring,
                    Refused::Run(why) => NoGithub::Run(why),
                    Refused::KeyUnusable => unusable(),
                    Refused::OtherIntake(key) => NoGithub::OtherIntake {
                        key,
                        run: intake.to_string(),
                    },
                })
            }
        }
    }
}

/// The seconds a `429` named: what C3 takes from its `Retry-After`, `None` where it takes the time it
/// has for an answer without one.
fn named_delay(header: Option<&[u8]>) -> Option<u64> {
    let delay = retry_after_delay(header);
    let digits = std::str::from_utf8(header?).ok()?.trim();
    (delay != RETRY_AFTER_FALLBACK || digits.parse() == Ok(delay)).then_some(delay)
}

/// One GitHub command under way: the key it signs with, read once.
struct Github<'a> {
    home: &'a Home,
    tools: &'a Tools,
    k: KeyRef,
    key: Key,
}

/// One answer to a GitHub request, and what the table says to do.
struct Got {
    ask: Ask,
    name: String,
    heard: Heard,
    /// The seconds a `429` named.
    delay: Option<u64>,
    /// When it was received ([`Tools::elapsed`]).
    at: Duration,
    after: After,
}

impl Github<'_> {
    /// One POST to the key's intake. `nonce` is the attempt's, and stands in nothing the answer leaves
    /// here: words of the hub that repeat it are not kept (K27).
    fn ask(&self, ask: Ask, payload: &Payload, nonce: Option<&Nonce>) -> Got {
        let signed = self.key.sign(payload);
        let reply = (self.tools.post)(&self.k.intake, &signed.body, wire::REQUEST_TIMEOUT);
        let at = (self.tools.elapsed)();
        let class = classify(
            payload.kind(),
            &signed.name,
            reply.status,
            &reply.body,
            reply.retry_after.as_deref(),
            &Limits::V2,
        );
        let mut heard = reply.heard();
        if let (Heard::Status(_, words), Some(nonce)) = (&mut heard, nonce) {
            if holds(words, nonce) {
                words.clear();
            }
        }
        Got {
            ask,
            name: signed.name.to_hex(),
            heard,
            delay: named_delay(reply.retry_after.as_deref()),
            at,
            after: github::after(ask, &class),
        }
    }

    /// The command ends with this answer: its line and, after a `410`, C7 with its forget. Whether it
    /// ends zero.
    fn end(&self, got: Got, said: &mut Said) -> bool {
        let (ended, forget, zero) = match got.after {
            After::End(says) => (Ended::Says(says, got.delay), None, says.zero()),
            After::Retire => {
                let (signer, forget) =
                    c7(self.home, self.tools, &self.k, &|| wire::REQUEST_TIMEOUT);
                (Ended::Signer(signer), forget, false)
            }
            // these two do not end a command
            After::Turns { .. } | After::Again => return false,
        };
        said.say(Line::Github {
            ask: got.ask,
            name: got.name,
            intake: self.k.intake.clone(),
            heard: got.heard,
            ended,
        });
        forget.into_iter().for_each(|line| said.say(line));
        zero
    }

    /// The turns of R51, from `t0`, when the confirmed answer to `link` was received.
    fn turns(&self, nonce: Nonce, t0: Duration, said: &mut Said) -> bool {
        let (mut turns, mut last) = (Turns::default(), None);
        loop {
            (self.tools.wait)(Duration::from_secs(github::TURN));
            let since = (self.tools.elapsed)().saturating_sub(t0);
            if turns.turn(since.as_secs()) == Turn::TimedOut {
                let asked = turns.asked();
                said.say(Line::NotInTime { asked, last });
                return false;
            }
            let got = self.ask(Ask::LinkStatus, &Payload::LinkStatus(nonce), Some(&nonce));
            if got.after != After::Again {
                return self.end(got, said);
            }
            last = Some(got.heard);
        }
    }
}

/// Whether a text of the hub repeats the attempt's nonce.
fn holds(text: &str, nonce: &Nonce) -> bool {
    text.to_ascii_lowercase().contains(&nonce.to_hex())
}

/// `c3 arena --confirm-github`: `link`, the code and the address, then the turns of the waiting. Whether
/// it ends zero. Nothing of the attempt is stored (K25).
pub fn confirm_github(
    home: &Home,
    tools: &Tools,
    facts: &RunFacts,
    intake: &str,
    said: &mut Said,
) -> bool {
    let ready = github_key(home, tools, facts, intake).and_then(|key| {
        let nonce = tools.random().map_err(NoGithub::NoNonce)?;
        Ok((key, Nonce(nonce)))
    });
    let ((k, key), nonce) = match ready {
        Ok(ready) => ready,
        Err(why) => {
            said.say(Line::GithubRefused(why));
            return false;
        }
    };
    let github = Github {
        home,
        tools,
        k,
        key,
    };
    let got = github.ask(Ask::Link, &Payload::Link(nonce), Some(&nonce));
    let After::Turns {
        code,
        url,
        expires_in,
    } = &got.after
    else {
        return github.end(got, said);
    };
    let test = cfg!(test) || c3_core::test_hooks::mode_on();
    let url = wire::address(url, &github.k.intake, test).filter(|url| !holds(url, &nonce));
    said.say(Line::Code {
        name: got.name.clone(),
        intake: github.k.intake.clone(),
        heard: got.heard.clone(),
        code: code.written(),
        secs: *expires_in,
        url: url.map(str::to_string),
    });
    // what to know before the code is typed is said before the waiting, not after it
    said.end();
    github.turns(nonce, got.at, said)
}

/// `c3 arena --forget-github`: `unlink`. Whether it ends zero.
pub fn forget_github(
    home: &Home,
    tools: &Tools,
    facts: &RunFacts,
    intake: &str,
    said: &mut Said,
) -> bool {
    match github_key(home, tools, facts, intake) {
        Ok((k, key)) => {
            let github = Github {
                home,
                tools,
                k,
                key,
            };
            github.end(github.ask(Ask::Unlink, &Payload::Unlink, None), said)
        }
        Err(why) => {
            said.say(Line::GithubRefused(why));
            false
        }
    }
}

// ------------------------------------------------------------------------- what the files hold

/// The key state in words, for a command that shows it; `messages`: there are some here.
fn key_words(home: &Home, view: &KeyView, messages: bool, intake: &str) -> String {
    match view {
        KeyView::None if messages => {
            "no key here, and a run that finds none sends none of them; what a lost key sent stays at the hub as it is: C3 cannot delete it".into()
        }
        KeyView::None => "no key here".into(),
        KeyView::Active(k) if rows::usable(view, intake).is_none() => {
            let now = if intake.is_empty() {
                "the intake C3 is set to is refused".to_string()
            } else {
                format!("C3 is set to {intake} now")
            };
            format!(
                "voter {} at {}; {now}, and a run with that setting marks and sends no vote with this key; c3 arena --forget still asks {} to delete",
                k.voter.to_hex(),
                k.intake,
                k.intake
            )
        }
        KeyView::Active(k) => format!("voter {} at {}", k.voter.to_hex(), k.intake),
        KeyView::Retiring(k) => format!(
            "a key here is kept to delete the votes sent with it to {}; c3 arena --forget finishes that",
            k.intake
        ),
        KeyView::NoKey(_) | KeyView::Failed => {
            format!("{}, and a run that finds it so sends nothing", home.failed_read(view))
        }
    }
}

/// The lines of `c3 arena --sent`: every message the files hold, word for word, queued and
/// acknowledged; `intake` is the one this run would send to. Reads only.
pub fn sent(home: &Home, intake: &str) -> Vec<String> {
    let view = home.peek_keys().view;
    let shown = home.shown();
    let some = !matches!(&shown, Ok((m, 0)) if m.is_empty());
    let mut out = vec![format!(
        "Arena votes, word for word as the files under {} hold them ({}), {READ_JUST_NOW}.",
        home.message_dir().display(),
        key_words(home, &view, some, intake)
    )];
    let (messages, others) = match shown {
        Ok(s) => s,
        Err(e) => {
            out.push(format!(
                "They could not be listed ({}).",
                c3_core::one_line(&e.to_string())
            ));
            return out;
        }
    };
    for (voter, m) in &messages {
        let state = match &view {
            _ if m.ok => "acknowledged by the hub".to_string(),
            KeyView::Active(k) if k.voter == *voter && rows::usable(&view, intake).is_none() => {
                if intake.is_empty() {
                    "queued; the intake C3 is set to is refused".into()
                } else {
                    "queued; its key names another intake".into()
                }
            }
            KeyView::Active(k) if k.voter == *voter => format!("queued, due {}", utc(m.due)),
            KeyView::Retiring(k) if k.voter == *voter => {
                "queued; its key is kept to delete the votes sent with it".into()
            }
            KeyView::Retiring(_) => {
                "queued; the key of other votes is kept here to delete them".into()
            }
            KeyView::NoKey(_) | KeyView::Failed => {
                "queued; which keys are here cannot be told now".into()
            }
            _ => "queued; its key is not here".into(),
        };
        out.push(format!("{} - {state}", m.name.to_hex()));
        out.push(String::from_utf8_lossy(&m.body).into_owned());
    }
    if others > 0 {
        out.push(format!(
            "Not shown: {others} more file(s) there that hold no message or cannot be read now."
        ));
    } else if messages.is_empty() {
        out.push("There is none.".into());
    }
    out
}

/// The votes' line of `c3 telemetry --status`. Reads only.
pub fn status_line(home: &Home, intake: &str) -> String {
    votes_display(&status_of(home, intake).0)
}

/// What [`status_line`] says, and whether there is any message file.
fn status_of(home: &Home, intake: &str) -> (String, bool) {
    let (counts, some) = match home.shown() {
        Ok((messages, others)) => {
            let ok = messages.iter().filter(|(_, m)| m.ok).count();
            let mut s = format!(
                "{} queued, {ok} acknowledged by the hub",
                messages.len() - ok
            );
            if others > 0 {
                s.push_str(&format!(
                    ", {others} more file(s) that hold no message or cannot be read now"
                ));
            }
            (s, others > 0 || !messages.is_empty())
        }
        Err(_) => ("the messages could not be listed".into(), true),
    };
    let words = key_words(home, &home.peek_keys().view, some, intake);
    (format!("{counts} ({words})"), some)
}

/// What `c3 arena` says when its run itself said nothing (it may not be an allowed one): the key file
/// holds no key, the key is gone while messages of it are here (note e), or it names another intake.
/// Reads only.
pub fn key_trouble(home: &Home, intake: &str) -> Option<String> {
    let view = home.peek_keys().view;
    let (words, some) = status_of(home, intake);
    let trouble = match &view {
        KeyView::NoKey(_) => true,
        KeyView::None => some,
        KeyView::Active(_) => rows::usable(&view, intake).is_none(),
        KeyView::Retiring(_) | KeyView::Failed => false,
    };
    trouble.then(|| votes_display(&format!("{words}, {READ_JUST_NOW}")))
}

/// Whether a key file is there at all - one that holds no key included. Reads only.
pub fn key_here(home: &Home) -> bool {
    home.peek_keys().view != KeyView::None
}
