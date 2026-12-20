//! The steps of the votes (`docs/votes-client.md`): each reads the key state, asks
//! [`c3_votes_client::rows`] (and `cases`) what to do, and does it. Nothing here fails a run: what did
//! not go through is one line.
//!
//! Every C5 reads the key state anew, right before the request, and signs with the key
//! `arena.key.retiring` holds in THAT read (K17, G6) - never with one carried over from the step
//! before.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use c3_votes::{classify, AnswerClass, Confirmed, Limits, Payload, RequestKind};
use c3_votes_client::cases::{read_task, snapshot, RecordsError, Snapshot};
use c3_votes_client::rows::{
    self, By, C1e as Mark, C2Write, C4After, C4Failure, C4Step, FileNow, FileStep, KeyFileName,
    KeyRef, KeyStep, KeyView, Next, RetireOp, RunContext, RunFacts, Sent, C1, C2, C4, C7,
};
use c3_votes_client::RULES;
use serde_json::Value;

use super::files::{Home, KeyRead};
use super::{names, wire};

/// This build has the votes on.
pub const BUILD_ON: bool = true;
/// The bound of a whole sender (R13).
const SENDER_BOUND: Duration = Duration::from_secs(10);
/// Less than this left: the sender stops instead of starting a request it must cut.
const LEFT_MIN: Duration = Duration::from_millis(200);

/// Said once wherever something was deleted at the hub (R24).
pub const BACKUPS: &str =
    "The hub's nightly backups keep what was deleted there for up to 14 days.";

/// One request: the intake, the body, the time left for it ([`wire::post`]).
type Post = dyn Fn(&str, &[u8], Duration) -> wire::Reply + Send + Sync;
/// Fills a buffer with random bytes, or says why not.
type Random = dyn Fn(&mut [u8]) -> Result<(), String> + Send + Sync;

/// The request, the clock and the OS source of randomness, as the steps use them.
pub struct Tools {
    pub post: Box<Post>,
    pub now: Box<dyn Fn() -> u64 + Send + Sync>,
    pub random: Box<Random>,
    /// The bound of a whole sender.
    pub bound: Duration,
}

impl Tools {
    /// The network, this machine's clock, the OS source.
    pub fn real() -> Tools {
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
        }
    }

    /// Why a sender stops before its next request.
    fn over(&self) -> String {
        format!("the {} s of a run are over", self.bound.as_secs())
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
    /// Read when the run starts, BEFORE it prints the notice; `telemetry` is the run's own
    /// `--telemetry on|off`. The unit tests of this crate are never allowed here: they would vote
    /// from the home of the machine they run on.
    pub fn read(telemetry: Option<bool>) -> Run {
        let allowed = rows::allowed(&RunFacts {
            build_on: BUILD_ON && !cfg!(test),
            telemetry_on: crate::telemetry::switch(telemetry).on,
            notice_level: notice_level(),
            context: context(),
        });
        Run::with(
            allowed,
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
        let line = made
            .failed
            .map(|why| format!("arena votes: this consultation gets no mark: {why}"));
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
                let line = failed.then(|| {
                    format!(
                        "arena votes: this consultation gets no mark: {}",
                        self.home.failed_read(&read.view)
                    )
                });
                (None, line)
            }
        }
    }

    // ----------------------------------------------------------------------------------- C2

    /// C2: the run read these tasks under `collab_root` (names as typed or as listed). A line when
    /// something could not be read or queued.
    pub fn after_records(&self, collab_root: &Path, tasks: &[String]) -> Option<String> {
        if !self.allowed || tasks.is_empty() {
            return None;
        }
        let read = self.home.read_keys();
        let k = match rows::c2(&read.view, &self.intake) {
            C2::Snapshots(k) => k,
            C2::Nothing => return None,
            C2::Failed => {
                return Some(format!(
                    "arena votes: no snapshot was made: {}",
                    self.home.failed_read(&read.view)
                ))
            }
        };
        let key = read.file.as_ref()?.key();
        let tables = names::tables();
        let mut unread: Vec<String> = Vec::new();
        let (mut unqueued, mut why) = (0usize, String::new());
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
                let mut step = || -> Result<(), String> {
                    if let Some(why) = &locked_out {
                        return Err(why.clone());
                    }
                    let _lock = self
                        .home
                        .lock()
                        .inspect_err(|why| locked_out = Some(why.clone()))?;
                    let at = self
                        .home
                        .file_now(&k.voter, &signed.name)
                        .map_err(|e| e.to_string())?;
                    match rows::c2_write(&read.view, &self.intake, true, at.queued, at.ok) {
                        C2Write::Write => {
                            let random = u64::from_be_bytes(self.tools.random()?);
                            let due = rows::due_time((self.tools.now)(), random);
                            self.home
                                .queue(&k.voter, &signed.name, due, &signed.body)
                                .map_err(|e| e.to_string())?;
                            self.home.prune(&k.voter, &message);
                            Ok(())
                        }
                        C2Write::RemoveQueued => self
                            .home
                            .unqueue(&k.voter, &signed.name)
                            .map_err(|e| e.to_string()),
                        C2Write::Skip | C2Write::Nothing | C2Write::Failed => Ok(()),
                    }
                };
                if let Err(e) = step() {
                    unqueued += 1;
                    why = c3_core::one_line(&e);
                }
            }
        }
        let mut said = Vec::new();
        if !unread.is_empty() {
            said.push(format!(
                "the records of {} could not be read, so nothing was made of them",
                unread.join(", ")
            ));
        }
        if unqueued > 0 {
            said.push(format!(
                "{unqueued} could not be queued ({why}); made again when the task is read again"
            ));
        }
        (!said.is_empty()).then(|| format!("arena votes: {}", said.join("; ")))
    }

    // ------------------------------------------------------------------------------- the sender

    /// C0: the sender of this run, once, at its end. A line when it sent, or when something did not
    /// go through. It never changes the run's exit code.
    pub fn sender(&self) -> Option<String> {
        if !self.allowed {
            return None;
        }
        let _one = match self.home.sender_lock() {
            Ok(Some(lock)) => lock,
            Ok(None) => return None,
            Err(why) => return Some(format!("arena votes: nothing was sent: {why}")),
        };
        let end = Instant::now() + self.tools.bound;
        self.home.wait_until(Some(end));
        let said = self.send_until(end);
        self.home.wait_until(None);
        said
    }

    /// [`Run::sender`] under its lock, until `end`.
    fn send_until(&self, end: Instant) -> Option<String> {
        let left = || end.saturating_duration_since(Instant::now());
        let read = self.home.read_keys();
        let (listing, unlisted) = match self.home.listing() {
            Ok(l) => (l, None),
            Err(e) => (Vec::new(), Some(c3_core::one_line(&e.to_string()))),
        };
        let plan = rows::c0(
            true,
            true,
            &read.view,
            &self.intake,
            &listing,
            (self.tools.now)(),
        );
        if plan.failed {
            return Some(format!(
                "arena votes: nothing was sent: {}",
                self.home.failed_read(&read.view)
            ));
        }
        let mut said: Vec<String> = Vec::new();
        if let Some(why) = unlisted {
            said.push(format!("the messages could not be listed ({why})"));
        }
        let mut unremoved = None;
        for folder in &plan.remove_folders {
            if let Err(e) = self.home.remove_listed_folder(folder) {
                unremoved = Some(e);
            }
        }
        for (folder, file) in &plan.remove_files {
            if let Err(e) = self.home.remove_listed(folder, file) {
                unremoved = Some(e);
            }
        }
        if let Some(e) = unremoved {
            said.push(format!(
                "a file could not be removed ({})",
                c3_core::one_line(&e.to_string())
            ));
        } else if read.view == KeyView::None && !plan.remove_folders.is_empty() {
            said.push("no key here any more, so the messages of the lost one were removed; what it sent stays at the hub".into());
        }
        if plan.c5.is_some() {
            said.extend(self.c5(By::Sender, &left).words());
        }
        if let Some(k) = rows::usable(&read.view, &self.intake) {
            said.extend(self.send_due(k, &plan.send, &left));
        }
        (!said.is_empty()).then(|| format!("arena votes: {}", said.join("; ")))
    }

    /// C3 for the due messages of `k`, by due time, then name.
    fn send_due(
        &self,
        k: &KeyRef,
        send: &BTreeSet<rows::FileAt>,
        left: &dyn Fn() -> Duration,
    ) -> Vec<String> {
        let mut due: Vec<rows::MessageFile> = send
            .iter()
            .filter_map(|(_, file)| self.home.message_at(&k.voter, file))
            .collect();
        due.sort_by_key(|m| (m.due, m.name));
        let (mut sent, mut refused, mut missing) = (0usize, 0usize, 0usize);
        let (mut kept, mut away) = (String::new(), String::new());
        let mut refusals = String::new();
        let mut said = Vec::new();
        let total = due.len();
        let mut gone = false;
        for m in due {
            let now_left = left();
            if now_left < LEFT_MIN {
                name_once(&mut kept, &self.tools.over());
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
            let one_line = |e: std::io::Error| c3_core::one_line(&e.to_string());
            let lock = self.home.lock();
            let at = match &lock {
                Ok(_) => self.home.file_now(&k.voter, &m.name).map_err(one_line),
                Err(why) => Err(why.clone()),
            };
            let reaction = rows::on_answer(
                &Sent::Case(k.clone()),
                &class,
                (self.tools.now)(),
                at.as_ref().copied().unwrap_or_default(),
            );
            let at_hand = at.as_ref().ok().copied();
            let done = at.and_then(|_| {
                match reaction.file {
                    Some(FileStep::RenameOk) => self.home.acknowledge(&k.voter, &m.name),
                    Some(FileStep::DueAt(t)) => self.home.set_due(&k.voter, &m.name, t),
                    Some(FileStep::RemoveQueued) => self.home.unqueue(&k.voter, &m.name),
                    Some(FileStep::Keep) | None => Ok(()),
                }
                .map_err(one_line)
            });
            drop(lock);
            let noted = done.is_ok();
            // gone meanwhile - deleted, or acknowledged by another sender: nothing of it waits here
            let there = at_hand.is_none_or(|f| f.queued && !f.ok);
            if let Err(why) = done {
                said.push(format!(
                    "a message file could not be changed after its answer ({why}), so the message may be sent again"
                ));
            }
            match class {
                AnswerClass::Confirmed(_) => sent += 1,
                // what a `410` did is said with C7
                _ if reaction.key.is_some() => {}
                // (a leftover that could not be removed is still here)
                _ if !there && noted => {
                    missing += 1;
                    name_once(&mut away, &reply.words());
                }
                AnswerClass::RefusedForGood(_) if noted => {
                    refused += 1;
                    name_once(&mut refusals, &reply.words());
                }
                _ => name_once(&mut kept, &reply.words()),
            }
            if let Some(KeyStep::C7(j)) = reaction.key {
                said.extend(self.c7(&j, left));
                gone = true;
            }
            if rows::stops(reply.status) == Next::Stop {
                break;
            }
        }
        let mut counts = Vec::new();
        if sent > 0 {
            counts.push(format!("{sent} sent to {}", k.intake));
        }
        let because = |count: String, why: &str| match why {
            "" => count,
            _ => format!("{count} ({why})"),
        };
        if refused > 0 {
            let count = format!("{refused} refused, tried again in a day");
            counts.push(because(count, &refusals));
        }
        // after a `410` nothing more is sent with this key: what C7 did is said instead
        let waiting = total - sent - refused - missing;
        if waiting > 0 && !gone {
            counts.push(because(format!("{waiting} kept for a later run"), &kept));
        }
        if missing > 0 {
            counts.push(format!(
                "{missing} not confirmed, and no longer queued here ({away})"
            ));
        }
        counts.extend(said);
        counts
    }

    /// C7: the hub answered `410` to a request that `j` signed.
    fn c7(&self, j: &KeyRef, left: &dyn Fn() -> Duration) -> Vec<String> {
        let view = self.home.read_keys().view;
        let retired = "the hub has deleted this voter before, so its key is retired".to_string();
        match rows::c7(&view, j) {
            C7::RetireThenC5(j) => match self.home.retire(&j) {
                (RetireOp::Failed, why) => vec![format!(
                    "the hub has deleted this voter before, but its key could not be retired: {why}"
                )],
                _ => [retired]
                    .into_iter()
                    .chain(self.c5(By::Sender, left).words())
                    .collect(),
            },
            C7::C5(_) => self.c5(By::Sender, left).words().into_iter().collect(),
            C7::Nothing => Vec::new(),
            C7::Failed => vec![self.home.failed_read(&view)],
        }
    }

    /// C5 of a sender: the key state is read again here, and the key of this read signs.
    fn c5(&self, by: By, left: &dyn Fn() -> Duration) -> Forget {
        forget_once(&self.home, &self.tools, &self.home.read_keys(), by, left)
    }

    /// The end of a run that read `tasks`, after its own output and with no lock of a task held: C2,
    /// then the sender. The lines to say.
    pub fn end(&self, collab_root: &Path, tasks: &[String]) -> Vec<String> {
        let made = self.after_records(collab_root, tasks);
        let sent = self.sender();
        let mut lines: Vec<String> = made.into_iter().collect();
        // one failed read of the key is said once, not by both steps
        let same = |a: &str, b: &str| a.rsplit(": ").next() == b.rsplit(": ").next();
        lines.extend(sent.filter(|s| !lines_hold(&lines, s, same)));
        lines
    }
}

fn lines_hold(lines: &[String], line: &str, same: impl Fn(&str, &str) -> bool) -> bool {
    lines.iter().any(|l| same(l, line))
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

// --------------------------------------------------------------------------------------- C5, C4

/// What one C5 did.
enum Forget {
    /// The read shows no retiring key: nothing was asked.
    NothingRetiring,
    /// Confirmed, and the key and its messages are gone here.
    Done { intake: String, deleted: u64 },
    /// Confirmed, but the key file or its messages could not be removed.
    NotDropped { intake: String, why: String },
    /// Not confirmed.
    NotConfirmed { intake: String, why: String },
    /// The key could not be read.
    Failed(String),
}

impl Forget {
    /// What a sender says.
    fn words(self) -> Option<String> {
        Some(match self {
            Forget::NothingRetiring => return None,
            Forget::Done { intake, .. } => {
                format!("the votes sent with the retired key are deleted at {intake}. {BACKUPS}")
            }
            Forget::NotDropped { intake, why } => {
                format!("the votes sent with the retired key are deleted at {intake}, but {why}. {BACKUPS}")
            }
            Forget::NotConfirmed { intake, why } => format!(
                "the deletion at {intake} is not confirmed ({why}); a later run that may send votes tries again"
            ),
            Forget::Failed(why) => why,
        })
    }
}

/// C5 on one read: `forget`, signed with the retiring key of THIS read, to the intake that key names;
/// confirmed - `drop(k)`. `left`: the time there is for the request, asked right before it.
fn forget_once(
    home: &Home,
    tools: &Tools,
    read: &KeyRead,
    by: By,
    left: &dyn Fn() -> Duration,
) -> Forget {
    let (k, file) = match (&read.view, &read.file) {
        (KeyView::Retiring(k), Some(file)) => (k, file),
        (KeyView::NoKey(_) | KeyView::Failed, _) => {
            return Forget::Failed(home.failed_read(&read.view))
        }
        _ => return Forget::NothingRetiring,
    };
    let intake = k.intake.clone();
    let left = left();
    if left < LEFT_MIN {
        return Forget::NotConfirmed {
            intake,
            why: tools.over(),
        };
    }
    let signed = file.key().sign(&Payload::Forget);
    let reply = (tools.post)(&intake, &signed.body, left);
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
    match rows::c4_after(C4Step::Forget { confirmed }, k) {
        C4After::Drop(k) => {
            let (op, why) = home.drop_key(&k);
            match rows::c4_after(C4Step::Drop(op), &k) {
                C4After::ReadAgain => Forget::Done { intake, deleted },
                _ => Forget::NotDropped { intake, why },
            }
        }
        _ => Forget::NotConfirmed {
            intake,
            why: if reply.status == Some(200) {
                "its answer does not confirm it".into()
            } else {
                reply.words()
            },
        },
    }
}

/// What C4 ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forgotten {
    /// No key file is left: C4 ends zero.
    pub done: bool,
    /// Something was deleted at the hub ([`BACKUPS`] goes with it).
    pub deleted: bool,
    /// What to say, in order.
    pub lines: Vec<String>,
}

/// C4: `c3 arena --forget`, and the first step of `c3 forget-me` - whatever the switches say, with no
/// precondition before `retire`, until the files show no key.
pub fn forget(home: &Home, tools: &Tools) -> Forgotten {
    let mut out = Forgotten {
        done: false,
        deleted: false,
        lines: Vec::new(),
    };
    let mut say = |l: String| out.lines.push(format!("arena votes: {l}"));
    let again = "run the command again";
    let mut round = 0;
    let mut acted = false;
    loop {
        round += 1;
        let read = home.read_keys();
        match rows::c4(&read.view, round) {
            C4::EndZero => {
                if !acted {
                    say("there is no key here, so nothing can be deleted at the hub; what a lost key sent stays there.".into());
                }
                let left = home.shown().map_or(0, |(m, others)| m.len() + others);
                if left > 0 {
                    say(format!("{left} message file(s) of a lost key are still under {}; a later c3 consult, c3 findings with a decision or c3 arena that may send votes removes them.", home.message_dir().display()));
                }
                out.done = true;
                return out;
            }
            C4::Nonzero(C4Failure::File(f)) => {
                say(format!(
                    "NOT finished: {}. What its key sent can be deleted at the hub only with that key; if the file is beyond repair, remove it yourself - the votes then stay there.",
                    home.failed_read(&KeyView::NoKey(f))
                ));
                return out;
            }
            C4::Nonzero(C4Failure::Read) => {
                say(format!(
                    "NOT finished: {}; {again}.",
                    home.failed_read(&KeyView::Failed)
                ));
                return out;
            }
            C4::Nonzero(C4Failure::Rounds) => {
                say(format!("NOT finished: after {} rounds there is still a key here - something puts it back; {again}.", rows::MAX_ROUNDS));
                return out;
            }
            C4::Retire(k) => {
                let (op, why) = home.retire(&k);
                if rows::c4_after(C4Step::Retire(op), &k) != C4After::ReadAgain {
                    say(format!("NOT finished: {why}; {again}."));
                    return out;
                }
                acted = true;
            }
            C4::C5(_) => {
                match forget_once(home, tools, &read, By::C4, &|| wire::REQUEST_TIMEOUT) {
                    Forget::Done { intake, deleted } => {
                        say(format!("deleted at {intake} ({deleted} {}), and the key and its messages here are gone.", if deleted == 1 { "case" } else { "cases" }));
                        out.deleted = true;
                    }
                    Forget::NotDropped { intake, why } => {
                        say(format!("deleted at {intake}, but {why}; {again}."));
                        out.deleted = true;
                        return out;
                    }
                    Forget::NotConfirmed { intake, why } => {
                        say(format!(
                            "the deletion at {intake} is NOT confirmed: {why}. The key stays in {} for this deletion alone: no run that starts now sends a vote with it, one that is sending already still may. To have those deleted as well, {again}; a later c3 consult, c3 findings with a decision or c3 arena that may send votes tries it, too.",
                            home.key_path(KeyFileName::Retiring).display()
                        ));
                        return out;
                    }
                    Forget::Failed(why) => {
                        say(format!("NOT finished: {why}; {again}."));
                        return out;
                    }
                    Forget::NothingRetiring => {}
                }
                acted = true;
            }
        }
    }
}

// ------------------------------------------------------------------------- what the files hold

/// Add `words` to `said`, unless they are there.
fn name_once(said: &mut String, words: &str) {
    if said.split("; ").any(|w| w == words) {
        return;
    }
    if !said.is_empty() {
        said.push_str("; ");
    }
    said.push_str(words);
}

/// The key state in words, for a command that shows it; `messages`: there are some here.
fn key_words(home: &Home, view: &KeyView, messages: bool, intake: &str) -> String {
    match view {
        KeyView::None if messages => {
            "no key here, and a run that finds none sends none of them; what a lost key sent stays at the hub".into()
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
        "Arena votes, word for word as the files under {} hold them ({}).",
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

/// A time of a message file, for people.
fn utc(secs: u64) -> String {
    i64::try_from(secs)
        .ok()
        .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map_or_else(
            || secs.to_string(),
            |t| t.format("%Y-%m-%d %H:%M UTC").to_string(),
        )
}

/// The votes' line of `c3 telemetry --status`. Reads only.
pub fn status_line(home: &Home, intake: &str) -> String {
    status_of(home, intake).0
}

/// [`status_line`], and whether there is any message file.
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
    (format!("arena votes: {counts} ({words})"), some)
}

/// What `c3 arena` says when its run itself said nothing (it may not be an allowed one): the key file
/// holds no key, the key is gone while messages of it are here (note e), or it names another intake.
/// Reads only.
pub fn key_trouble(home: &Home, intake: &str) -> Option<String> {
    let view = home.peek_keys().view;
    let (line, some) = status_of(home, intake);
    let trouble = match &view {
        KeyView::NoKey(_) => true,
        KeyView::None => some,
        KeyView::Active(_) => rows::usable(&view, intake).is_none(),
        KeyView::Retiring(_) | KeyView::Failed => false,
    };
    trouble.then_some(line)
}

/// Whether a key file is there at all - one that holds no key included. Reads only.
pub fn key_here(home: &Home) -> bool {
    home.peek_keys().view != KeyView::None
}
