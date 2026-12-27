//! All that the votes' sender, C2, C4, the deletion of events and complaints and `c3 forget-me` say
//! (`.collab/votes-b/deletion.md`, section 7), and the two GitHub commands (`.collab/votes-b/github.md`,
//! R54): one enum, one renderer. A variant holds what it states - an answer, the result of an act of this
//! run, a read - and nothing else. There is no other sentence.

use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};

use c3_votes_client::github::{Ask, Says};
use c3_votes_client::rows::{NotAllowed, Slot};

use super::deletion::{Change, Fault, Phase, Plan, RecordSlot, Refs, Refusal, Salt};
use super::spool::FORGET_PENDING;

/// What came back from one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// An answer: its status, and the words it gave (empty: none).
    Status(u16, String),
    /// None: why.
    Nothing(String),
}

impl Heard {
    /// An answer whose `error`, if it has one, is its words.
    pub fn answer(status: u16, body: &[u8]) -> Heard {
        let words = serde_json::from_slice::<serde_json::Value>(body)
            .ok()
            .and_then(|v| Some(c3_core::one_line(v.get("error")?.as_str()?)))
            .unwrap_or_default();
        let shown = |c: &char| !crate::unicode::garbles_a_line(*c);
        Heard::Status(status, words.chars().filter(shown).take(200).collect())
    }
}

/// Why a deletion was refused.
#[derive(Debug, Clone)]
pub enum Why {
    Plan(Refusal),
    Changed(Box<Change>),
    LockHeld { path: PathBuf, secs: u64 },
    LockFailed { path: PathBuf, e: String },
    MarkerNotWritten { path: PathBuf, e: String },
    RecordNotWritten { e: String },
}

/// Where a deletion stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Read(PathBuf, String),
    List(PathBuf, String),
    Write(PathBuf, String),
    Remove(PathBuf, String),
    TwoInstances { record: String, salt: String },
}

/// The deletion record after a deletion that stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// Its own: as its last write left it.
    As(PathBuf, Phase),
    /// That of a pending deletion.
    Kept(PathBuf),
}

/// What a confirmed `forget` did here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    Removed,
    NotRetiring,
    Stopped { path: PathBuf, e: String },
}

/// Why a step asked no `forget`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoForget {
    NoTime { secs: u64 },
    KeyUnread(String),
    NotRetired(String),
    NotRetiring,
}

/// What was done to a message file after an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    RenamedOk,
    DueSet(u64),
    QueuedRemoved,
    Gone,
    Left { queued: Slot, ok: Slot },
    Failed(Box<Act>, String),
    NoLock(String),
}

/// What became of the key that signed a request the hub answered with `410`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signer {
    Retired,
    NotHere,
    NotRetired(String),
}

/// Why a GitHub command sent nothing (R49).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoGithub {
    Retiring,
    Run(NotAllowed),
    KeyUnusable(String),
    /// The active key's intake, and the run's (empty: the one C3 is set to is refused).
    OtherIntake {
        key: String,
        run: String,
    },
    NotMade(String),
    NoNonce(String),
}

/// What ended a GitHub request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// Its answer; for a `429` the seconds the hub named, if it named any.
    Says(Says, Option<u64>),
    /// A `410`: what became of the key that signed it.
    Signer(Signer),
}

/// What C2 did not do for a case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmade {
    NotQueued(String),
    Withheld,
    CopyNotRemoved(String),
    OlderNotRemoved(String),
}

/// How C3 works, for who has to go on. It carries nothing. In the order they are said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hint {
    NothingWhileRecorded,
    ForgetMeAgain,
    LocalAsksFirst,
    NameAReference,
    ArenaForgetAgain,
    Backups,
    // the GitHub commands
    HubKeepsTheHash,
    TellNobody,
    AsksInTurns,
    VotesStay,
    ForgetWithTelemetryOff,
    ConsultShowsTheNotice,
    ForgetFinishes,
    ConfirmAgain,
    UnlinkAgain,
}

/// One line, or one clause of the sender's line.
#[derive(Debug, Clone)]
pub enum Line {
    // the deletion of events and complaints
    Refused {
        dir: PathBuf,
        why: Why,
    },
    Asked {
        instance: String,
        reference: String,
        intake: String,
        heard: Heard,
        confirmed: bool,
    },
    Removed {
        names: Vec<String>,
        way_out: bool,
        kept: Option<PathBuf>,
    },
    Stopped {
        why: Stop,
        removed: Vec<String>,
        record: Left,
    },
    NoReference,
    AskedNothing {
        confirmed: Option<String>,
        unused: bool,
    },
    AnsweredNo,
    // C4, and the sender's forget
    NoKey,
    LostFiles {
        n: usize,
        dir: PathBuf,
    },
    Forget {
        name: String,
        intake: String,
        heard: Heard,
        /// Confirmed: the cases deleted there, and what was done here.
        confirmed: Option<(u64, Dropped)>,
    },
    NoForget {
        intake: Option<String>,
        why: NoForget,
    },
    StillAKey {
        rounds: u32,
    },
    // the sender
    Sent {
        name: String,
        intake: String,
        heard: Heard,
        confirmed: bool,
        act: Act,
        signer: Option<Signer>,
    },
    NotSent {
        n: usize,
        why: Unsent,
    },
    NothingSent(NoSender),
    NotListed(String),
    NotRemoved {
        n: usize,
        e: String,
    },
    LostKeyRemoved,
    FilesUnread(usize),
    // C1, C1e, C2
    Unmade {
        n: usize,
        what: Unmade,
    },
    RecordsUnread(Vec<String>),
    NoMark(String),
    NoSnapshot(String),
    // the GitHub commands
    GithubRefused(NoGithub),
    /// A confirmed `link`; `url`: the address the hub named, if it is one C3 prints (R52). Four lines on
    /// the screen, the code on its own (R61); said, and remembered as said, as one.
    Code {
        name: String,
        intake: String,
        heard: Heard,
        code: String,
        secs: u64,
        url: Option<String>,
    },
    /// A request that ended its command.
    Github {
        ask: Ask,
        name: String,
        intake: String,
        heard: Heard,
        ended: Ended,
    },
    /// The ten minutes passed; `last`: what the last question heard.
    NotInTime {
        asked: u32,
        last: Option<Heard>,
    },
    Hint(Hint),
}

/// Why a sender did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoSender {
    KeyUnread(String),
    NoLock(String),
}

/// Why due messages were not sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsent {
    NoTime { secs: u64 },
    After(Heard),
}

impl Line {
    /// What stands before it.
    fn topic(&self) -> &'static str {
        match self {
            Line::Refused { .. }
            | Line::Asked { .. }
            | Line::Removed { .. }
            | Line::Stopped { .. }
            | Line::NoReference
            | Line::AskedNothing { .. }
            | Line::AnsweredNo => "codex-telemetry",
            Line::Hint(_) => "hint",
            _ => VOTES,
        }
    }

    /// What is said once, at the end, after this line.
    fn hints(&self) -> &'static [Hint] {
        match self {
            Line::Refused { .. }
            | Line::NoReference
            | Line::Asked {
                confirmed: false, ..
            } => &[Hint::LocalAsksFirst, Hint::NameAReference],
            // T3: the key is still here
            Line::Forget {
                confirmed: Some((_, Dropped::Stopped { .. })),
                ..
            } => &[Hint::ArenaForgetAgain, Hint::Backups],
            Line::Asked { .. }
            | Line::Forget {
                confirmed: Some(_), ..
            } => &[Hint::Backups],
            Line::Forget { .. } | Line::NoForget { .. } | Line::StillAKey { .. } => {
                &[Hint::ArenaForgetAgain]
            }
            Line::Code { .. } => &[Hint::HubKeepsTheHash, Hint::TellNobody, Hint::AsksInTurns],
            Line::GithubRefused(NoGithub::Retiring) => &[Hint::ForgetFinishes],
            Line::GithubRefused(NoGithub::Run(NotAllowed::TelemetryOff)) => {
                &[Hint::ForgetWithTelemetryOff]
            }
            Line::GithubRefused(NoGithub::Run(NotAllowed::NoNotice)) => {
                &[Hint::ConsultShowsTheNotice]
            }
            Line::Github {
                ended: Ended::Says(Says::Unlinked, _),
                ..
            } => &[Hint::VotesStay],
            Line::Github {
                ask,
                ended: Ended::Says(says, _),
                ..
            } if !says.zero() => match ask {
                Ask::Link | Ask::LinkStatus => &[Hint::ConfirmAgain],
                Ask::Unlink => &[Hint::UnlinkAgain],
            },
            Line::NotInTime { .. } => &[Hint::ConfirmAgain],
            _ => &[],
        }
    }
}

const VOTES: &str = "arena votes";

/// The votes' line of a display ([`READ_JUST_NOW`]).
pub fn votes_display(text: &str) -> String {
    format!("{VOTES}: {text}")
}

/// What a display says once: it takes no lock.
pub const READ_JUST_NOW: &str = "as read just now, without the lock";

/// The clauses of the sender and of C2, one line of a run, each once, the hints at its end; `None` without
/// a clause.
pub fn one_line(clauses: &[Line]) -> Option<String> {
    let mut hints: Vec<Hint> = clauses.iter().flat_map(|c| c.hints()).copied().collect();
    hints.sort();
    hints.dedup();
    let mut said: Vec<String> = Vec::new();
    for text in (clauses.iter().map(Line::to_string)).chain(hints.iter().map(Hint::to_string)) {
        if !said.contains(&text) {
            said.push(text);
        }
    }
    (!clauses.is_empty()).then(|| format!("{VOTES}: {}", said.join("; ")))
}

/// What a command says: each line once, the hints at its end.
#[derive(Debug, Default)]
pub struct Said {
    pub lines: Vec<String>,
    hints: Vec<Hint>,
    aloud: bool,
}

impl Said {
    /// Each line is printed as it is said.
    pub fn aloud() -> Said {
        Said {
            aloud: true,
            ..Said::default()
        }
    }

    pub fn say(&mut self, line: Line) {
        self.hints.extend(line.hints());
        let text = format!("{}: {line}", line.topic());
        if !self.lines.contains(&text) {
            if self.aloud {
                println!("{text}");
            }
            self.lines.push(text);
        }
    }

    /// A deletion record is left: what that means, at the end.
    pub fn record_left(&mut self) {
        self.hints
            .extend([Hint::NothingWhileRecorded, Hint::ForgetMeAgain]);
    }

    /// The hints, each once.
    pub fn end(&mut self) {
        let mut hints = std::mem::take(&mut self.hints);
        hints.sort();
        for h in hints {
            self.say(Line::Hint(h));
        }
    }
}

/// The question before a deletion: with `votes` (C4 comes first), what `c3 forget-me` asks; without, what
/// `c3 telemetry --forget` asks of a local-only plan.
pub fn question(votes: bool, plan: &Plan, intake: &str, dir: &Path) -> String {
    let files = "the telemetry salt, spool and references";
    let dir = dir.display();
    let then = match plan {
        Plan::Remote {
            instance,
            references,
            way_out,
            ..
        } => Some(format!(
            "asks {intake} to erase every event and complaint of instance {instance} ({}), and once that is confirmed{} removes {files} under {dir}",
            references.join(", "),
            if *way_out {
                " or, as --local asks, once it answers that it has no such complaint"
            } else {
                ""
            }
        )),
        Plan::Finish { instance, .. } => Some(format!(
            "finishes the recorded deletion of {0}: it removes {files} of {0} under {dir} and asks the intake nothing",
            whose(instance)
        )),
        Plan::LocalOnly { instance, .. } => Some(format!(
            "removes {files} of {} under {dir} and asks the intake nothing",
            whose(instance)
        )),
        Plan::Refused(_) | Plan::Nothing => None,
    };
    let first = "This asks the hub that the arena key here names, if there is a key by then, to delete the votes sent with it, and then - once the hub confirmed it - removes the key and its messages here (what a lost key sent stays at the hub)";
    match then {
        Some(then) if votes => format!("{first}; then it {then}."),
        Some(then) => format!("This {then}."),
        None => format!("{first}."),
    }
}

/// `instance <id>`, or `this machine's data` where there is none.
pub(super) fn whose(instance: &str) -> String {
    if instance.is_empty() {
        "this machine's data".into()
    } else {
        format!("instance {instance}")
    }
}

/// An instance as a record or a salt names it.
fn named(instance: &str) -> &str {
    if instance.is_empty() {
        "no instance"
    } else {
        instance
    }
}

fn names(names: &[String]) -> String {
    if names.is_empty() {
        "nothing".into()
    } else {
        names.join(", ")
    }
}

/// A time, for people.
pub fn utc(secs: u64) -> String {
    i64::try_from(secs)
        .ok()
        .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map_or_else(
            || secs.to_string(),
            |t| t.format("%Y-%m-%d %H:%M UTC").to_string(),
        )
}

fn confirmed(yes: bool) -> &'static str {
    if yes {
        "confirmed"
    } else {
        "not confirmed"
    }
}

impl Display for Heard {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Heard::Status(status, words) if words.is_empty() => write!(f, "HTTP {status}"),
            Heard::Status(status, words) => write!(f, "HTTP {status}: {words}"),
            Heard::Nothing(e) => write!(f, "no answer ({e})"),
        }
    }
}

impl Display for Fault {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Unreadable(e) => write!(f, "cannot be read ({e})"),
            Fault::NoRecord(e) => write!(f, "holds no record ({e})"),
        }
    }
}

impl Why {
    fn words(&self, dir: &Path) -> String {
        let record = dir.join(FORGET_PENDING);
        let (record, salt, refs) = (
            record.display(),
            dir.join("salt").display().to_string(),
            dir.join("refs.ndjson").display().to_string(),
        );
        match self {
            Why::Plan(Refusal::Record(fault)) => format!("the deletion record {record} {fault}"),
            Why::Plan(Refusal::Salt(e)) => format!("the salt {salt} cannot be read ({e})"),
            Why::Plan(Refusal::References(Some(e))) => {
                format!("the references {refs} cannot be read ({e})")
            }
            Why::Plan(Refusal::References(None)) => format!("no line of {refs} holds a reference"),
            Why::Plan(Refusal::TwoInstances { record, salt }) => {
                format!("the record names {}, the salt {salt}", named(record))
            }
            Why::Plan(Refusal::NoInstance) => {
                "there is no instance here to name in a DELETE".into()
            }
            Why::Plan(Refusal::Address(why)) => why.clone(),
            Why::Changed(change) => {
                let (what, before, now) = match &**change {
                    Change::Record(a, b) => {
                        (format!("the deletion record {record}"), slot(a), slot(b))
                    }
                    Change::Salt(a, b) => (format!("the salt {salt}"), salted(a), salted(b)),
                    Change::Refs(a, b) => (
                        format!("the last reference in {refs}"),
                        referred(a),
                        referred(b),
                    ),
                };
                format!("{what} was {before} at the first look and is {now} under the locks")
            }
            Why::LockHeld { path, secs } => {
                format!("the lock {} was held for {secs} s", path.display())
            }
            Why::LockFailed { path, e } => {
                format!("the lock {} could not be taken ({e})", path.display())
            }
            Why::MarkerNotWritten { path, e } => {
                format!("the marker {} could not be written ({e})", path.display())
            }
            Why::RecordNotWritten { e } => {
                format!("the record {record} could not be written ({e})")
            }
        }
    }
}

/// A record in a difference: every value that is compared.
fn slot(r: &RecordSlot) -> String {
    match r {
        RecordSlot::Absent => "absent".into(),
        RecordSlot::Unread(_) => "unread".into(),
        RecordSlot::Is(r) => format!(
            "\"{}\" for {} with {} since {}, the local files {}",
            r.phase.as_str(),
            named(&r.instance_id),
            r.reference().unwrap_or("no reference"),
            r.since,
            if r.duty { "owed" } else { "not owed" }
        ),
    }
}

fn salted(s: &Salt) -> String {
    match s {
        Salt::Absent => "absent".into(),
        Salt::Unread(_) => "unread".into(),
        Salt::Blank => "blank".into(),
        Salt::Names(id) => format!("that of instance {id}"),
    }
}

fn referred(r: &Refs) -> String {
    match r {
        Refs::Absent => "absent".into(),
        Refs::Unread(_) => "unread".into(),
        Refs::Damaged => "in no line".into(),
        Refs::Newest(r) => r.clone(),
    }
}

impl Display for Stop {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (path, what, e) = match self {
            Stop::Read(path, e) => (path, "read", e),
            Stop::List(path, e) => (path, "listed", e),
            Stop::Write(path, e) => (path, "written", e),
            Stop::Remove(path, e) => (path, "removed", e),
            Stop::TwoInstances { record, salt } => {
                return write!(f, "the record names {}, the salt {salt}", named(record))
            }
        };
        write!(f, "{} cannot be {what} ({e})", path.display())
    }
}

/// What a slot of the message files held.
fn held(s: Slot) -> &'static str {
    match s {
        Slot::Absent => "absent",
        Slot::Unreadable => "unread",
        Slot::NoMessage => "no message",
        Slot::Message => "a message",
    }
}

impl Display for Act {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Act::RenamedOk => f.write_str("renamed to .ok"),
            Act::DueSet(t) => write!(f, "due set to {}", utc(*t)),
            Act::QueuedRemoved => f.write_str("the queued copy removed"),
            Act::Gone => f.write_str("its file was gone"),
            Act::Left { queued, ok } => write!(f, "left: {}, .ok {}", held(*queued), held(*ok)),
            Act::Failed(act, e) => write!(f, "{act} failed ({e})"),
            Act::NoLock(e) => write!(f, "the lock was not got ({e})"),
        }
    }
}

impl Display for Signer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Signer::Retired => f.write_str("the key that signed it was retired here"),
            Signer::NotHere => f.write_str("the key that signed it was not the one here any more"),
            Signer::NotRetired(e) => write!(
                f,
                "this run could not confirm that the key that signed it is retired ({e})"
            ),
        }
    }
}

impl Display for NoGithub {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            NoGithub::Retiring => f.write_str("a deletion of this machine's votes is on its way"),
            NoGithub::Run(why) => f.write_str(match why {
                NotAllowed::BuildOff => "this build sends no votes",
                NotAllowed::Child => "this is a child run of C3",
                NotAllowed::ReviewerWorktree => "this run is in a reviewer's worktree",
                NotAllowed::Plugin => "this run goes under the plugin's spelling",
                NotAllowed::TelemetryOff => "telemetry is off",
                NotAllowed::NoNotice => "the notice that names the votes was not shown here yet",
            }),
            NoGithub::KeyUnusable(e) => write!(f, "the key file cannot be used ({e})"),
            NoGithub::OtherIntake { key, run } => {
                let run = if run.is_empty() { "none" } else { run };
                write!(f, "the key here is for {key}, this run for {run}")
            }
            NoGithub::NotMade(e) => write!(f, "no key could be made ({e})"),
            NoGithub::NoNonce(e) => write!(f, "no nonce could be made ({e})"),
        }
    }
}

/// How the line of a GitHub request goes on after what it heard.
impl Display for Ended {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let says = match self {
            Ended::Signer(signer) => return write!(f, "; {signer}"),
            Ended::Says(says, _) => says,
        };
        f.write_str(match says {
            Says::Confirmed => {
                ": confirmed - the votes of this key now count for that GitHub account"
            }
            Says::Gone => ": gone - the attempt was replaced, unlinked or ran out",
            Says::AlreadyConfirmed => ", this key is already confirmed",
            Says::NotOffered => ", this intake offers no GitHub confirmation",
            Says::TryLater => ", try later",
            Says::RefusedForGood => ", refused for good",
            Says::NotConfirmed => ", not confirmed",
            Says::Unlinked => ", confirmed: the hub holds no GitHub link of this key",
        })?;
        match self {
            Ended::Says(Says::TryLater, Some(secs)) => write!(f, ", in {secs} s"),
            _ => Ok(()),
        }
    }
}

impl Display for Hint {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Hint::NothingWhileRecorded => "while a deletion record is there C3 queues and sends no events and complaints",
            Hint::ForgetMeAgain => "c3 forget-me asks again, or finishes what the record says",
            Hint::LocalAsksFirst => "c3 forget-me --local without --public-ref asks the intake first when C3 has a reference, and removes the local files also when it answers to each that it has no such complaint; without a reference it removes the local files alone",
            Hint::NameAReference => "--public-ref <ref> names a reference",
            Hint::ArenaForgetAgain => "c3 arena --forget asks again",
            Hint::Backups => "the nightly backups there keep what was deleted for up to 14 days",
            Hint::HubKeepsTheHash => "the hub keeps a keyed hash of that account's id with this key until c3 arena --forget-github or c3 arena --forget",
            Hint::TellNobody => "whoever types the code while it is good links their own GitHub account: give it to nobody",
            Hint::AsksInTurns => "C3 asks every 5 s for up to ten minutes; ending the command does not end the attempt",
            Hint::VotesStay => "the votes stay at the hub and count without GitHub; c3 arena --forget deletes them",
            Hint::ForgetWithTelemetryOff => "c3 arena --forget deletes the votes and the GitHub link also while telemetry is off",
            Hint::ConsultShowsTheNotice => "a c3 consult shows the notice",
            Hint::ForgetFinishes => "c3 arena --forget finishes it",
            Hint::ConfirmAgain => "c3 arena --confirm-github asks again",
            Hint::UnlinkAgain => "c3 arena --forget-github asks again",
        })
    }
}

impl Display for Line {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Line::Refused { dir, why } => write!(
                f,
                "refused: {}; no deletion of events and complaints was asked for, and nothing of their salt, spool and references removed.",
                why.words(dir)
            ),
            Line::Asked { instance, reference, intake, heard, confirmed: yes } => write!(
                f,
                "DELETE of instance {instance} with {reference} at {intake}: {heard}, {}.",
                confirmed(*yes)
            ),
            Line::Removed { names: n, way_out, kept } => {
                f.write_str("removed here")?;
                if *way_out {
                    f.write_str(" without the intake's confirmation, as --local asks")?;
                }
                write!(f, ": {}", names(n))?;
                if let Some(record) = kept {
                    write!(f, "; the record {} of a pending deletion was kept", record.display())?;
                }
                f.write_str(".")
            }
            Line::Stopped { why, removed, record } => {
                write!(f, "stopped: {why}; removed before that: {}; ", names(removed))?;
                match record {
                    Left::As(path, phase) => write!(
                        f,
                        "this run left the record {} as \"{}\".",
                        path.display(),
                        phase.as_str()
                    ),
                    Left::Kept(path) => write!(f, "the record {} was kept.", path.display()),
                }
            }
            Line::NoReference => f.write_str("this run found no instance with a reference of a delivered complaint, so it asks for no deletion of events and complaints."),
            Line::AskedNothing { confirmed, unused } => {
                f.write_str("about events and complaints this run asked the intake nothing")?;
                if let Some(instance) = confirmed {
                    write!(f, ": the record says it confirmed the deletion of instance {instance}")?;
                }
                if *unused {
                    f.write_str("; the reference given was not used")?;
                }
                f.write_str(".")
            }
            Line::AnsweredNo => f.write_str("nothing was asked and nothing removed."),
            Line::NoKey => f.write_str("there is no key here; what a lost key sent stays at the hub as it is: C3 cannot delete it."),
            Line::LostFiles { n, dir } => write!(
                f,
                "{n} file(s) under {} when this run read the keys; it removed none of them.",
                dir.display()
            ),
            Line::Forget { name, intake, heard, confirmed: did } => {
                write!(f, "forget {name} at {intake}: {heard}, {}", confirmed(did.is_some()))?;
                let Some((n, dropped)) = did else {
                    return Ok(());
                };
                write!(f, ", {n} case(s) deleted; ")?;
                match dropped {
                    Dropped::Removed => f.write_str("this run removed the key and its messages here"),
                    Dropped::NotRetiring => f.write_str("the key was not the retiring one any more, this run removed nothing"),
                    Dropped::Stopped { path, e } => write!(
                        f,
                        "the removal of the key and its messages stopped ({}: {e})",
                        path.display()
                    ),
                }
            }
            Line::NoForget { intake, why } => {
                f.write_str("this step asked no forget")?;
                if let Some(intake) = intake {
                    write!(f, " at {intake}")?;
                }
                match why {
                    NoForget::NoTime { secs } => write!(f, ": too little of the {secs} s of a run was left"),
                    NoForget::KeyUnread(e) => write!(f, ": the key could not be read ({e})"),
                    NoForget::NotRetired(e) => write!(f, ": this run could not confirm that the key is retired ({e})"),
                    NoForget::NotRetiring => f.write_str(": the key was not the retiring one any more"),
                }
            }
            Line::StillAKey { rounds } => write!(f, "after {rounds} rounds there was still a key here."),
            Line::Sent { name, intake, heard, confirmed: yes, act, signer } => {
                write!(f, "{name} at {intake}: {heard}, {}; {act}", confirmed(*yes))?;
                signer.as_ref().map_or(Ok(()), |s| write!(f, "; {s}"))
            }
            Line::NotSent { n, why } => {
                write!(f, "{n} due message(s) not sent (")?;
                match why {
                    Unsent::NoTime { secs } => write!(f, "too little of the {secs} s of a run was left)"),
                    Unsent::After(heard) => write!(f, "{heard})"),
                }
            }
            Line::NothingSent(NoSender::KeyUnread(e)) => write!(f, "nothing was sent: the key could not be read ({e})"),
            Line::NothingSent(NoSender::NoLock(e)) => write!(f, "nothing was sent: the lock was not got ({e})"),
            Line::NotListed(e) => write!(f, "the messages could not be listed ({e})"),
            Line::NotRemoved { n, e } => write!(f, "{n} file(s) could not be removed ({e})"),
            Line::LostKeyRemoved => f.write_str("the messages of a lost key were removed"),
            Line::FilesUnread(n) => write!(f, "{n} message file(s) could not be read and were left"),
            Line::Unmade { n, what } => {
                write!(f, "{n} case(s): ")?;
                match what {
                    Unmade::NotQueued(e) => write!(f, "could not be queued ({e})"),
                    Unmade::Withheld => f.write_str("withheld: a file of the case cannot be read"),
                    Unmade::CopyNotRemoved(e) => write!(f, "a queued copy beside its .ok could not be removed ({e})"),
                    Unmade::OlderNotRemoved(e) => write!(f, "an older message of the case could not be removed ({e})"),
                }
            }
            Line::RecordsUnread(tasks) => write!(f, "the records of {} could not be read", tasks.join(", ")),
            Line::NoMark(e) => write!(f, "no mark for this consultation ({e})"),
            Line::NoSnapshot(e) => write!(f, "no snapshot was made ({e})"),
            Line::GithubRefused(why) => write!(f, "refused: {why}; no GitHub request was sent."),
            Line::Code { name, intake, heard, code, secs, url } => {
                let (page, then) = match url {
                    Some(url) => (url.as_str(), "open the page, sign in there with the GitHub account these votes shall count for, and type the code."),
                    None => ("the hub named no address this C3 prints", "on the hub's page, signed in with the GitHub account these votes shall count for, type the code."),
                };
                writeln!(f, "link {name} at {intake}: {heard}, confirmed.")?;
                writeln!(f, "{VOTES}:   code: {code}   (good for {secs} s)")?;
                writeln!(f, "{VOTES}:   page: {page}")?;
                write!(f, "{VOTES}:   {then}")
            }
            Line::Github { ask, name, intake, heard, ended } => match ask {
                Ask::Link => write!(f, "link {name} at {intake}: {heard}{ended}."),
                Ask::LinkStatus => write!(f, "link_status at {intake}: {heard}{ended}."),
                Ask::Unlink => write!(f, "unlink {name} at {intake}: {heard}{ended}."),
            },
            Line::NotInTime { asked, last } => {
                write!(f, "not confirmed within ten minutes; {asked} question(s) asked, the last: ")?;
                match last {
                    Some(heard) => write!(f, "{heard}."),
                    None => f.write_str("none."),
                }
            }
            Line::Hint(h) => h.fmt(f),
        }
    }
}
