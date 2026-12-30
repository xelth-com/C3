//! The rows of section 5 (C0-C7) as decisions over one key-state read, the answer table of section
//! 7, and the bytes of the key file and of a message file (section 4). No records: the model's
//! `ClientRows` adapter steps these functions without the `records` feature (ruling R11).
//!
//! The edge (`crates/c3/src/telemetry/votes/`) reads the files under `arena.key.lock`, hands what
//! it read to these functions and does what they answer: a key-state read is ONE step ((E1)), and
//! a row acts on one such read. The result names are those of `crates/c3-votes-client/vectors/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use c3_votes::answer::wire_int;
use c3_votes::{
    check_request, encode_body, AnswerClass, CaseContent, CaseMessage, Checked, Confirmed, Limits,
    Name, Payload, VoterId,
};

use crate::words::Key;

/// A day, in seconds: a message refused for good is due again in a day (section 7), and a due
/// time is drawn within one (ruling R14).
pub const DAY: u64 = 86_400;
/// A due time more than this far ahead of now counts as due (ruling R14: a clock set back).
pub const DUE_AHEAD_MAX: u64 = 2 * DAY;
/// C4's rounds of read-and-act (note b, ruling R29).
pub const MAX_ROUNDS: u32 = 8;
/// The level of `notice-shown` that named the votes (rulings R18, R32).
pub const NOTICE_LEVEL: u32 = 2;
/// The active key file.
pub const ACTIVE_FILE: &str = "arena.key";
/// The retiring key file.
pub const RETIRING_FILE: &str = "arena.key.retiring";
/// The lock every key-file change and key-state read is made under.
pub const LOCK_FILE: &str = "arena.key.lock";
/// The folder of the queued and acknowledged messages, one folder per voter.
pub const MESSAGE_DIR: &str = "arena-msg";
/// The suffix of an acknowledged message.
pub const OK_SUFFIX: &str = ".ok";

// --------------------------------------------------------------------------------- key files

/// What a key file holds (section 4): the seed and the intake it names for good. Its `Debug`
/// shows the intake only - never the seed (K21).
#[derive(Clone, PartialEq, Eq)]
pub struct KeyFile {
    /// The 32 bytes of the seed.
    pub seed: [u8; 32],
    /// The intake's address: the second line with white space at both ends removed.
    pub intake: String,
}

impl fmt::Debug for KeyFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyFile")
            .field("intake", &self.intake)
            .finish_non_exhaustive()
    }
}

impl KeyFile {
    /// The key of the seed.
    pub fn key(&self) -> Key {
        Key::from_seed(self.seed)
    }

    /// The key as the rows name it: its voter id and its intake.
    pub fn key_ref(&self) -> KeyRef {
        KeyRef {
            voter: self.key().voter(),
            intake: self.intake.clone(),
        }
    }
}

/// The bytes C3 writes as a key file (section 4, K2): the seed as 64 lowercase hex, a line feed,
/// the intake's address, a line feed. `None` for an intake that would not read back - blank, or
/// holding a line feed.
pub fn encode_key_file(seed: &[u8; 32], intake: &str) -> Option<Vec<u8>> {
    if intake.trim().is_empty() || intake.contains('\n') {
        return None;
    }
    let mut out = c3_votes::hex::encode(seed).into_bytes();
    out.push(b'\n');
    out.extend_from_slice(intake.as_bytes());
    out.push(b'\n');
    Some(out)
}

/// A file read as a key (section 4, K2, ruling R31): the file is UTF-8 text; ONE byte-order mark
/// is removed, only at the very start of the file; a line ends at a line feed; the first line,
/// white space at both ends removed, is 64 hex digits in either case, and the second line, trimmed
/// the same way, is not empty (a byte-order mark is no white space there). What follows the second
/// line takes no part. `None`: the file holds no key ("Not promised" 2; white space before the
/// mark, a second mark, a file that is not UTF-8 among them).
pub fn decode_key_file(bytes: &[u8]) -> Option<KeyFile> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split('\n');
    let first = lines.next()?.trim();
    let second = lines.next()?.trim();
    if first.len() != 64 || second.is_empty() {
        return None;
    }
    let seed = c3_votes::hex::decode_lower::<32>(first.to_ascii_lowercase().as_bytes())?;
    Some(KeyFile {
        seed,
        intake: second.to_string(),
    })
}

// ------------------------------------------------------------------------------- the key state

/// A key as the rows name it: the voter id and the intake its file names. Two reads name one key
/// when both are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyRef {
    /// The voter id of the key.
    pub voter: VoterId,
    /// The intake the key file names.
    pub intake: String,
}

/// Which key file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyFileName {
    /// `arena.key`.
    Active,
    /// `arena.key.retiring`.
    Retiring,
}

impl KeyFileName {
    /// The file's name in the telemetry home.
    pub fn file_name(self) -> &'static str {
        match self {
            KeyFileName::Active => ACTIVE_FILE,
            KeyFileName::Retiring => RETIRING_FILE,
        }
    }
}

/// What the edge found at one name, under the lock.
#[derive(Clone, PartialEq, Eq)]
pub enum FileRead {
    /// No such file.
    Absent,
    /// The file's bytes.
    Bytes(Vec<u8>),
    /// The file is there but cannot be read now (another program holds it, the disk).
    Unreadable,
}

/// A key file's bytes hold the seed, so they are never shown (K21).
impl core::fmt::Debug for FileRead {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            FileRead::Absent => f.write_str("Absent"),
            FileRead::Bytes(b) => write!(f, "Bytes({} bytes)", b.len()),
            FileRead::Unreadable => f.write_str("Unreadable"),
        }
    }
}

/// The key state as one read shows it (section 4, (E1), ruling R12).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum KeyView {
    /// Neither key file is there.
    None,
    /// `arena.key` holds k, and there is no `arena.key.retiring`.
    Active(KeyRef),
    /// `arena.key.retiring` holds k - whatever else is there.
    Retiring(KeyRef),
    /// (R12) The file the read decides by is there and holds no key, or cannot be read now: a
    /// failed step for every row; C4 ends nonzero and names the file.
    NoKey(KeyFileName),
    /// (E1) The read did not get the lock.
    Failed,
}

/// The key state of one read (section 4): `lock` - the read held `arena.key.lock`; `retiring` and
/// `active` - what the two names held. "`arena.key.retiring` there - retiring, whatever else is
/// there; else `arena.key` there - active; else none." A read without the lock is a failed step
/// (E1). R12: "a key file that holds no key, or cannot be read now ... A failed step for every row;
/// C4 ends nonzero and names the file" - the file the read decides by, so `arena.key.retiring`
/// holding k beside an `arena.key` that holds no key reads `Retiring(k)` (R12, made exact).
pub fn key_view(lock: bool, retiring: &FileRead, active: &FileRead) -> KeyView {
    if !lock {
        return KeyView::Failed;
    }
    for (name, read) in [
        (KeyFileName::Retiring, retiring),
        (KeyFileName::Active, active),
    ] {
        match read {
            FileRead::Absent => continue,
            FileRead::Unreadable => return KeyView::NoKey(name),
            FileRead::Bytes(b) => {
                return match decode_key_file(b) {
                    None => KeyView::NoKey(name),
                    Some(k) => match name {
                        KeyFileName::Retiring => KeyView::Retiring(k.key_ref()),
                        KeyFileName::Active => KeyView::Active(k.key_ref()),
                    },
                }
            }
        }
    }
    KeyView::None
}

/// Two intake addresses are the same when they are equal after white space at both ends and
/// slashes at the end are removed (section 1, "usable").
pub fn same_intake(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_end_matches('/').to_string();
    norm(a) == norm(b)
}

/// The usable key of a run (section 1): the active key, when it names the intake the run is
/// configured for (ruling R31: the intake as the key file's second line stands, trimmed).
pub fn usable<'v>(view: &'v KeyView, run_intake: &str) -> Option<&'v KeyRef> {
    match view {
        KeyView::Active(k) if same_intake(&k.intake, run_intake) => Some(k),
        _ => None,
    }
}

// ----------------------------------------------------------------------------------- allowed

/// Where a run of `c3` runs (ruling R15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunContext {
    /// An ordinary run.
    #[default]
    Run,
    /// A child run (`C3_CHILD`).
    Child,
    /// A run in a reviewer's worktree.
    ReviewerWorktree,
    /// A run under the plugin's own spelling.
    Plugin,
}

/// What `allowed` is read from, once when a run starts (section 1, K7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunFacts {
    /// This build has the votes on (its switch).
    pub build_on: bool,
    /// Telemetry is on for the run (environment and `--telemetry`; the switch of the votes too,
    /// ruling R16).
    pub telemetry_on: bool,
    /// The level `notice-shown` records; `None` when there is no record or it cannot be read.
    pub notice_level: Option<u32>,
    /// Where the run runs.
    pub context: RunContext,
}

/// Why a run is not `allowed` (section 1), in the order the reasons are asked (ruling R49).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotAllowed {
    /// This build has the votes off.
    BuildOff,
    /// A child run (R15).
    Child,
    /// A run in a reviewer's worktree (R15).
    ReviewerWorktree,
    /// A run under the plugin's spelling (R15).
    Plugin,
    /// Telemetry is off for the run.
    TelemetryOff,
    /// No notice of level 2 or more is on record (R18, R32).
    NoNotice,
}

/// Why the votes are off for a run whatever its switches say: the build's switch, then where it runs.
fn votes_off(build_on: bool, context: RunContext) -> Option<NotAllowed> {
    if !build_on {
        return Some(NotAllowed::BuildOff);
    }
    match context {
        RunContext::Run => None,
        RunContext::Child => Some(NotAllowed::Child),
        RunContext::ReviewerWorktree => Some(NotAllowed::ReviewerWorktree),
        RunContext::Plugin => Some(NotAllowed::Plugin),
    }
}

/// "This build has the votes on" for a run (ruling R15, made exact): the build's switch, and false
/// in a child run, a reviewer's worktree and under the plugin's spelling.
pub fn votes_on(build_on: bool, context: RunContext) -> bool {
    votes_off(build_on, context).is_none()
}

/// `allowed` (section 1) as the first reason against it; `None`: the run is allowed. This build has
/// the votes on ([`votes_on`]), telemetry is on for the run, and the notice that names the votes is on
/// record (a level of 2 or more, rulings R18, R32).
pub fn not_allowed(f: &RunFacts) -> Option<NotAllowed> {
    if let Some(why) = votes_off(f.build_on, f.context) {
        Some(why)
    } else if !f.telemetry_on {
        Some(NotAllowed::TelemetryOff)
    } else if f.notice_level.is_none_or(|l| l < NOTICE_LEVEL) {
        Some(NotAllowed::NoNotice)
    } else {
        None
    }
}

/// `allowed` (section 1): nothing is against it ([`not_allowed`]).
pub fn allowed(f: &RunFacts) -> bool {
    not_allowed(f).is_none()
}

// ------------------------------------------------------------------- make, retire, drop (§4)

/// What `make` does on a read (section 4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Make {
    /// Neither key file is there: create `arena.key` with a new key that names the run's intake;
    /// it then answers with that key.
    Create,
    /// The condition does not hold: nothing changes; it answers with the active key.
    Answer(KeyRef),
    /// The condition does not hold and there is no active key (a retiring one): no answer.
    NoAnswer,
    /// A failed step (E1, R12): nothing changes; the consultation gets no mark.
    Failed,
}

/// `make` (section 4).
pub fn make(view: &KeyView) -> Make {
    match view {
        KeyView::None => Make::Create,
        KeyView::Active(k) => Make::Answer(k.clone()),
        KeyView::Retiring(_) => Make::NoAnswer,
        KeyView::NoKey(_) | KeyView::Failed => Make::Failed,
    }
}

/// What C1 remembers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C1 {
    /// The key `make` answered with, which is usable.
    Remember(KeyRef),
    /// Nothing.
    Nothing,
}

/// Row C1: remember the key `make` answered with (the created one, or the active one) if it is
/// usable for the run; nothing otherwise.
pub fn c1(answered: Option<&KeyRef>, run_intake: &str) -> C1 {
    match answered {
        Some(k) if same_intake(&k.intake, run_intake) => C1::Remember(k.clone()),
        _ => C1::Nothing,
    }
}

/// What `retire(k)` does on a read (section 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetireOp {
    /// `arena.key` holds k and there is no `arena.key.retiring`: rename it to `arena.key.retiring`.
    Rename,
    /// The condition does not hold: nothing changes.
    NoChange,
    /// A failed step (no lock, R12): nothing changes, and it is said.
    Failed,
}

/// `retire(k)`: if `arena.key` holds k and there is no `arena.key.retiring`.
pub fn retire(k: &KeyRef, view: &KeyView) -> RetireOp {
    match view {
        KeyView::Active(j) if j == k => RetireOp::Rename,
        KeyView::NoKey(_) | KeyView::Failed => RetireOp::Failed,
        _ => RetireOp::NoChange,
    }
}

/// What `drop(k)` does on a read (section 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropOp {
    /// `arena.key.retiring` holds k: remove `arena-msg/<k>`, then that file.
    RemoveFolderThenFile,
    /// The condition does not hold: nothing changes.
    NoChange,
    /// A failed step (no lock, R12): nothing changes, and it is said.
    Failed,
}

/// `drop(k)`: if `arena.key.retiring` holds k.
pub fn drop(k: &KeyRef, view: &KeyView) -> DropOp {
    match view {
        KeyView::Retiring(j) if j == k => DropOp::RemoveFolderThenFile,
        KeyView::NoKey(_) | KeyView::Failed => DropOp::Failed,
        _ => DropOp::NoChange,
    }
}

// ---------------------------------------------------------------------------------- C1e, C2

/// C1e: what a consultation writes at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C1e {
    /// Write `"arena": mark(k)` into its ledger entry.
    Mark(KeyRef),
    /// No mark.
    NoMark,
}

/// C1e (state as it is THEN, read once): `mark(k)` only when the active key is the one remembered.
pub fn c1e(remembered: Option<&KeyRef>, view: &KeyView) -> C1e {
    match (remembered, view) {
        (Some(r), KeyView::Active(k)) if r == k => C1e::Mark(k.clone()),
        _ => C1e::NoMark,
    }
}

/// C2: what an allowed run that read a task does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C2 {
    /// A usable key: make the snapshot of every case that is mine, contested and decided, into the
    /// folder of this key.
    Snapshots(KeyRef),
    /// None, retiring, or an active key that is not usable: nothing.
    Nothing,
    /// A failed step (E1, R12): no snapshot, and the run says so once.
    Failed,
}

/// C2 on one read.
pub fn c2(view: &KeyView, run_intake: &str) -> C2 {
    match view {
        KeyView::NoKey(_) | KeyView::Failed => C2::Failed,
        v => usable(v, run_intake).map_or(C2::Nothing, |k| C2::Snapshots(k.clone())),
    }
}

/// What C2 does about one case's file `<name>` (row C2, (E10), rulings R30, R44).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C2Write {
    /// No message is at `<name>` and none can be: write `<name>` (beside, then renamed) - over a
    /// file there that is no message, too, unless an `.ok` that is a message or cannot be read
    /// stands beside it (R44).
    Write,
    /// A message is at `<name>`, or one cannot be read there, or an `.ok` that is a message or
    /// cannot be read stands: nothing is written or removed.
    Skip,
    /// A message at `<name>` beside an `.ok` that is one: the `.ok` stands, C2 removes the queued
    /// one, unsent (E10).
    RemoveQueued,
    /// No usable key, or no snapshot of the case: no file changes (R30).
    Nothing,
    /// A failed read (E1, R12): no snapshot, and the run says so once.
    Failed,
}

/// C2 for one case on one read taken in the hold it writes under (R43): `snapshot` - the case is
/// mine, contested and decided, so C2 makes its snapshot named `<name>`; `file` - what `<name>` and
/// `<name>.ok` hold, read in that hold (R44).
pub fn c2_write(view: &KeyView, run_intake: &str, snapshot: bool, file: FileNow) -> C2Write {
    match c2(view, run_intake) {
        C2::Failed => C2Write::Failed,
        C2::Nothing => C2Write::Nothing,
        C2::Snapshots(_) if !snapshot => C2Write::Nothing,
        C2::Snapshots(_) => match (file.queued, file.ok) {
            (Slot::Message, Slot::Message) => C2Write::RemoveQueued,
            (_, Slot::Message | Slot::Unreadable) => C2Write::Skip,
            (Slot::Absent | Slot::NoMessage, Slot::Absent | Slot::NoMessage) => C2Write::Write,
            (Slot::Message | Slot::Unreadable, _) => C2Write::Skip,
        },
    }
}

/// A file of the key's folder as [`prune`] sees it: every listed file, whatever it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PruneEntry {
    /// The file's name.
    pub file: String,
    /// The case message it holds; `None`: it holds none, or it cannot be read now.
    pub message: Option<CaseMessage>,
}

/// The files C2 MAY remove when it writes the snapshot `new` (section 4, K6): `.ok` files that are
/// messages - acknowledged ones only - of case-form snapshots of the same case whose tokens are a
/// strict subset of the new one's, and only while no file named `<name>` is listed, in any state
/// (E10 before K6, R44). Never a queued file, never an `over` file; an `over` snapshot is not of
/// the case form and removes nothing.
pub fn prune(new: &CaseMessage, folder: &[PruneEntry]) -> BTreeSet<String> {
    let CaseContent::Seen { seen: new_seen, .. } = new.content() else {
        return BTreeSet::new();
    };
    let listed: BTreeSet<&str> = folder.iter().map(|f| f.file.as_str()).collect();
    folder
        .iter()
        .filter(|f| {
            f.file
                .strip_suffix(OK_SUFFIX)
                .is_some_and(|stem| !listed.contains(stem))
        })
        .filter(|f| {
            f.message.as_ref().is_some_and(|m| {
                m.case() == new.case()
                    && matches!(m.content(), CaseContent::Seen { seen, .. }
                        if seen.len() < new_seen.len() && seen.is_subset(new_seen))
            })
        })
        .map(|f| f.file.clone())
        .collect()
}

// ------------------------------------------------------------------------------ message files

/// A message file that reads as one (section 4, ruling R33).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageFile {
    /// The name: hex of SHA-256 of the payload it holds.
    pub name: Name,
    /// `<name>.ok`: acknowledged; else queued.
    pub ok: bool,
    /// The due time, seconds since 1970.
    pub due: u64,
    /// The request body, byte for byte.
    pub body: Vec<u8>,
    /// The case message the body holds (form 1 or 2).
    pub message: CaseMessage,
}

impl MessageFile {
    /// The file's name: `<name>` or `<name>.ok`.
    pub fn file_name(&self) -> String {
        message_file_name(&self.name, self.ok)
    }
}

/// `<name>` (queued) or `<name>.ok` (acknowledged).
pub fn message_file_name(name: &Name, ok: bool) -> String {
    let mut s = name.to_hex();
    if ok {
        s.push_str(OK_SUFFIX);
    }
    s
}

/// Why a file under `arena-msg/<voter>/` is no message (section 4, K5, ruling R33): whichever
/// sender finds it removes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAMessage {
    /// The file's name is not 64 lowercase hex, with `.ok` or without.
    FileName,
    /// The bytes are not: the due time, a line feed, the body, a line feed.
    Layout,
    /// The due time is not decimal digits without sign or leading zeros (R33, R4's spelling).
    DueTime,
    /// The body is not a request C3 writes: section 7's envelope and payload rules, the exact bytes.
    Body,
    /// The payload is not a case-form or an `over`-form message (R33).
    NotACase,
    /// The file's name is not the name of the payload it holds.
    NameMismatch,
    /// Its `key` is not the folder's voter.
    KeyMismatch,
}

/// The bytes C3 writes as a message file (section 4, K5): the due time as a decimal integer, a line
/// feed, the request body exactly as section 7 writes it, a line feed.
pub fn encode_message_file(due: u64, body: &[u8]) -> Vec<u8> {
    let mut out = due.to_string().into_bytes();
    out.push(b'\n');
    out.extend_from_slice(body);
    out.push(b'\n');
    out
}

/// A message file with only its due time rewritten (section 4: "only the due time is ever
/// rewritten"); `None` when the bytes do not have the layout of a message file.
pub fn with_due(file: &[u8], due: u64) -> Option<Vec<u8>> {
    let (_, body) = split_message(file)?;
    Some(encode_message_file(due, body))
}

/// `(due time text, body)` of a message file's bytes.
fn split_message(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = bytes.iter().position(|&b| b == b'\n')?;
    let (due, rest) = bytes.split_at(at);
    let body = rest.get(1..)?.strip_suffix(b"\n")?;
    if body.contains(&b'\n') {
        return None;
    }
    Some((due, body))
}

/// Read a file of `arena-msg/<folder_voter>/` (section 4, K5, ruling R33): it is a message when its
/// name is `<name>` or `<name>.ok` (64 lowercase hex), its bytes are the due time (decimal digits
/// without sign or leading zeros), LF, the body, LF; the body is exactly what C3 writes for a
/// case-form or an `over`-form message whose payload's name is `<name>`; and its `key` is the
/// folder's voter (`folder_voter`, 32 lowercase hex). A signature is not checked locally (R33: a
/// file with a bad one is the hub's to refuse, `401`, due in a day).
pub fn decode_message_file(
    file_name: &str,
    folder_voter: &str,
    bytes: &[u8],
) -> Result<MessageFile, NotAMessage> {
    let (stem, ok) = match file_name.strip_suffix(OK_SUFFIX) {
        Some(stem) => (stem, true),
        None => (file_name, false),
    };
    let name = Name::from_hex(stem).ok_or(NotAMessage::FileName)?;
    let (due, body) = split_message(bytes).ok_or(NotAMessage::Layout)?;
    let due = wire_int(due).ok_or(NotAMessage::DueTime)?;
    let Checked::Verified(v) = check_request(body, &Limits::V2, |_, _, _| true, |_| true) else {
        return Err(NotAMessage::Body);
    };
    let payload = v.payload.map_err(|_| NotAMessage::Body)?;
    if encode_body(&v.key, &payload, &v.sig) != body {
        return Err(NotAMessage::Body);
    }
    let Payload::Case(message) = payload else {
        return Err(NotAMessage::NotACase);
    };
    if v.name != name {
        return Err(NotAMessage::NameMismatch);
    }
    if v.voter.to_hex() != folder_voter {
        return Err(NotAMessage::KeyMismatch);
    }
    Ok(MessageFile {
        name,
        ok,
        due,
        body: body.to_vec(),
        message,
    })
}

/// The due time of a new message (ruling R14): uniform in [now, now + 24 h) - `random` is a number
/// from the OS source, taken modulo a day.
pub fn due_time(now: u64, random: u64) -> u64 {
    now.saturating_add(random % DAY)
}

/// A queued message is due: its due time is at most now (ruling R26), or it lies more than two days
/// ahead of now (ruling R14: a clock that was set back).
pub fn is_due(due: u64, now: u64) -> bool {
    due <= now || due > now.saturating_add(DUE_AHEAD_MAX)
}

// ------------------------------------------------------------------------------- the sender (C0)

/// One file of a folder under `arena-msg/` as the edge read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed {
    /// It reads as a message ([`decode_message_file`] against the folder's name): its name, whether
    /// it is the `.ok`, its due time.
    Message {
        /// The message's name.
        name: Name,
        /// `<name>.ok`.
        ok: bool,
        /// Its due time.
        due: u64,
    },
    /// It does not read as a message.
    NoMessage,
    /// It cannot be read now: neither sent nor removed.
    Unreadable,
}

impl Listed {
    /// What a file's bytes are, read against its folder.
    pub fn of(file_name: &str, folder_voter: &str, read: &FileRead) -> Listed {
        match read {
            FileRead::Bytes(b) => match decode_message_file(file_name, folder_voter, b) {
                Ok(m) => Listed::Message {
                    name: m.name,
                    ok: m.ok,
                    due: m.due,
                },
                Err(_) => Listed::NoMessage,
            },
            FileRead::Absent | FileRead::Unreadable => Listed::Unreadable,
        }
    }
}

/// One folder under `arena-msg/`, as the edge listed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// The folder's name (a voter id, as C3 writes it).
    pub name: String,
    /// Each file's name and what it is.
    pub files: Vec<(String, Listed)>,
}

/// A file under `arena-msg/`: (folder, file).
pub type FileAt = (String, String);

/// What a sender does (row C0, note d, rulings R13, R27). Sets, sorted; all empty and `c5` `None`
/// is "nothing".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SenderPlan {
    /// Folders removed first: every folder (no key), or those of other voters (an active, usable key).
    pub remove_folders: BTreeSet<String>,
    /// Files of the key's folder removed: no message (K5), or a queued `<name>` beside its `.ok` (E10).
    pub remove_files: BTreeSet<FileAt>,
    /// The due messages: C3 for each (sent by due time, then name, until the sender stops, R13).
    pub send: BTreeSet<FileAt>,
    /// The key C5 is tried for (a retiring key): `forget`, signed with it, to its intake.
    pub c5: Option<KeyRef>,
    /// The read failed (E1, R12): the sender does nothing and says it.
    pub failed: bool,
}

impl SenderPlan {
    /// Whether the plan does nothing.
    pub fn is_nothing(&self) -> bool {
        self.remove_folders.is_empty()
            && self.remove_files.is_empty()
            && self.send.is_empty()
            && self.c5.is_none()
    }
}

/// Row C0: the sender of a run starts. `allowed` - the run is allowed (only an allowed run has a
/// sender, note h); `try_lock` - its try-lock was got (R13: held elsewhere, it does nothing); `view`
/// - one key-state read; `run_intake`; `listing` - the folders under `arena-msg/`; `now`.
///
/// none - remove every folder; active and usable - remove the folders of other voters, the files of
/// its own that are no message (K5) and a queued `<name>` beside an `.ok` that is a message (E10),
/// then C3 for every due message; active, not usable - nothing (R27); retiring - C5, nothing else
/// (R27). The pair is resolved by name (R44): an `.ok` that cannot be read withholds the file named
/// `<name>` - whatever it holds - from sending and from removal; an `.ok` that is no message has no
/// authority (it goes as no message, and its queued copy is handled as if alone).
pub fn c0(
    allowed: bool,
    try_lock: bool,
    view: &KeyView,
    run_intake: &str,
    listing: &[Folder],
    now: u64,
) -> SenderPlan {
    let mut plan = SenderPlan::default();
    if !allowed || !try_lock {
        return plan;
    }
    match view {
        KeyView::NoKey(_) | KeyView::Failed => plan.failed = true,
        KeyView::None => plan.remove_folders = listing.iter().map(|f| f.name.clone()).collect(),
        KeyView::Retiring(k) => plan.c5 = Some(k.clone()),
        KeyView::Active(_) => {
            let Some(k) = usable(view, run_intake) else {
                return plan;
            };
            let own = k.voter.to_hex();
            for folder in listing {
                if folder.name != own {
                    plan.remove_folders.insert(folder.name.clone());
                    continue;
                }
                let at = |file: &str| (folder.name.clone(), file.to_string());
                // the `.ok` of a name, as listed: one that is a message acknowledges, one that
                // cannot be read withholds (R44)
                let by_name: BTreeMap<&str, &Listed> =
                    folder.files.iter().map(|(f, l)| (f.as_str(), l)).collect();
                let ok_of =
                    |file: &str| by_name.get(format!("{file}{OK_SUFFIX}").as_str()).copied();
                for (file, l) in &folder.files {
                    let pair = if file.ends_with(OK_SUFFIX) {
                        None
                    } else {
                        ok_of(file)
                    };
                    match (l, pair) {
                        (_, Some(Listed::Unreadable)) => {}
                        (Listed::NoMessage, _) => {
                            plan.remove_files.insert(at(file));
                        }
                        (Listed::Unreadable | Listed::Message { ok: true, .. }, _) => {}
                        (Listed::Message { .. }, Some(Listed::Message { ok: true, .. })) => {
                            plan.remove_files.insert(at(file));
                        }
                        (Listed::Message { due, .. }, _) => {
                            if is_due(*due, now) {
                                plan.send.insert(at(file));
                            }
                        }
                    }
                }
            }
        }
    }
    plan
}

/// Whether a sender goes on after an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// It stops: what it did not reach stays queued.
    Stop,
    /// It sends the next due message.
    GoOn,
}

/// Whether a sender stops after an answer (`status` `None`: no answer came): at the first
/// no-answer, `503` or `429` (ruling R13); after a `410` it does C7 and sends no further case
/// message in that run (ruling R28).
pub fn stops(status: Option<u16>) -> Next {
    match status {
        None | Some(503) | Some(429) | Some(410) => Next::Stop,
        _ => Next::GoOn,
    }
}

// ------------------------------------------------------------------------------ the answer (§7)

/// Who sent a `forget`: the command C4 (its exit code is the table's "nonzero"), or a sender (row
/// C0, which never changes its run's exit code).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The command C4 (`c3 arena --forget`, the first step of `c3 forget-me`).
    C4,
    /// The sender of a run.
    Sender,
}

/// What was sent: a case message signed with a key (row C3), or the `forget` of a retiring key (row
/// C5). The GitHub requests have a table of their own ([`crate::github::after`], ruling R55).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// A case message, signed with this key.
    Case(KeyRef),
    /// `forget`, signed with the key read from `arena.key.retiring`, sent by C4 or a sender.
    Forget(KeyRef, By),
}

/// What one message file holds, read from its content in the hold a decision is taken in (R44).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    /// Nothing is there.
    #[default]
    Absent,
    /// Something is there that cannot be read now: neither sent, nor removed, nor rewritten.
    Unreadable,
    /// Its bytes are no message of that name and folder ([`decode_message_file`]).
    NoMessage,
    /// A message.
    Message,
}

impl Slot {
    /// The slot of the file `file_name` of `arena-msg/<folder_voter>/`, as read.
    pub fn of(file_name: &str, folder_voter: &str, read: &FileRead) -> Slot {
        match read {
            FileRead::Absent => Slot::Absent,
            FileRead::Unreadable => Slot::Unreadable,
            FileRead::Bytes(b) => match decode_message_file(file_name, folder_voter, b) {
                Ok(_) => Slot::Message,
                Err(_) => Slot::NoMessage,
            },
        }
    }
}

/// What is there of a case message's file when C2 writes it or its answer comes: the slots of
/// `<name>` and `<name>.ok`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileNow {
    /// The queued `<name>`.
    pub queued: Slot,
    /// `<name>.ok`.
    pub ok: Slot,
}

/// What happens to the message file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileStep {
    /// Rename `<name>` to `<name>.ok`.
    RenameOk,
    /// Rewrite the due time of the queued file ([`with_due`]).
    DueAt(u64),
    /// No message file changes.
    Keep,
    /// (E10) Remove the leftover queued `<name>`: its `.ok` is there.
    RemoveQueued,
}

/// What happens to the keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyStep {
    /// C7 for the key that signed the request (a `410`).
    C7(KeyRef),
    /// `drop(k)` (a confirmed `forget`).
    Drop(KeyRef),
}

/// The exit code of the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// C4 ends nonzero (the `forget` column's "nonzero").
    Nonzero,
}

/// What C3 does with one answer (section 7's table, the columns of rows C3 and C5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    /// The message file; `None` for a `forget` (no message file).
    pub file: Option<FileStep>,
    /// The keys; `None`: nothing.
    pub key: Option<KeyStep>,
    /// The exit code; `None`: unchanged.
    pub exit: Option<Exit>,
}

/// Section 7's table: what C3 does with `class`, the answer to `sent`, at `now`; `file` - what is
/// there of a case message's file (section 4: an answer for a file that is gone, or whose `.ok` is
/// there, changes no message file except that a leftover queued one is removed; a new due time is
/// written only into a queued file still there; a `410` goes to C7 whatever became of the file). By
/// R44 the queued file is acted on only while it is a message: beside an `.ok` that is a message it
/// goes (E10); beside an `.ok` that cannot be read it stays as it is; an `.ok` that is no message
/// has no authority. A confirmed answer of another kind of request is "anything else".
pub fn on_answer(sent: &Sent, class: &AnswerClass, now: u64, file: FileNow) -> Reaction {
    match sent {
        Sent::Forget(k, by) => match class {
            AnswerClass::Confirmed(Confirmed::Forget { .. }) => Reaction {
                file: None,
                key: Some(KeyStep::Drop(k.clone())),
                exit: None,
            },
            // 410 "as anything else"; 400/401/403/413, 409, 404, 429, anything else: the file
            // stays; nonzero is the exit code of C4 - a sender never changes its run's
            _ => Reaction {
                file: None,
                key: None,
                exit: (*by == By::C4).then_some(Exit::Nonzero),
            },
        },
        Sent::Case(k) => {
            let (wanted, key) = match class {
                AnswerClass::Confirmed(Confirmed::Case(_)) => (FileStep::RenameOk, None),
                AnswerClass::Gone => (FileStep::Keep, Some(KeyStep::C7(k.clone()))),
                AnswerClass::RefusedForGood(_) => (FileStep::DueAt(now.saturating_add(DAY)), None),
                AnswerClass::TooMany { delay } => {
                    (FileStep::DueAt(now.saturating_add(*delay)), None)
                }
                // 409, 404, anything else (a 200 not confirmed, another status, no answer)
                _ => (FileStep::Keep, None),
            };
            let file = match (file.queued, file.ok) {
                (Slot::Message, Slot::Message) => FileStep::RemoveQueued,
                (Slot::Message, Slot::Absent | Slot::NoMessage) => wanted,
                _ => FileStep::Keep,
            };
            Reaction {
                file: Some(file),
                key,
                exit: None,
            }
        }
    }
}

// --------------------------------------------------------------------------------- C4, C7

/// One round of C4 (`c3 arena --forget`, the first step of `c3 forget-me`) on one read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C4 {
    /// No key file is left (also when there was none from the start): C4 ends zero.
    EndZero,
    /// `retire(k)`, then read again.
    Retire(KeyRef),
    /// C5: send `forget` signed with the retiring key to its intake; confirmed - `drop(k)`, then
    /// read again.
    C5(KeyRef),
    /// C4 ends nonzero.
    Nonzero(C4Failure),
}

/// Why C4 ends nonzero at a read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C4Failure {
    /// (E1) The read did not get the lock.
    Read,
    /// (R12) This key file holds no key, or cannot be read now: C4 names it; the user removes it.
    File(KeyFileName),
    /// (R29) Eight rounds of read-and-act, and the read after them still finds a key.
    Rounds,
}

/// C4 on one read (notes a, b; ruling R29): `round` counts the reads from 1; rounds 1 to 8 act,
/// the read after the eighth action (round 9) only decides the exit - no key file: zero; anything
/// else: nonzero, a failed read and a file that holds no key with their own reason (E1; R12: "C4
/// ends nonzero and names the file"). C4 runs whatever the switches say, and has no precondition
/// before `retire`.
pub fn c4(view: &KeyView, round: u32) -> C4 {
    match view {
        KeyView::None => C4::EndZero,
        KeyView::NoKey(f) => C4::Nonzero(C4Failure::File(*f)),
        KeyView::Failed => C4::Nonzero(C4Failure::Read),
        _ if round > MAX_ROUNDS => C4::Nonzero(C4Failure::Rounds),
        KeyView::Active(k) => C4::Retire(k.clone()),
        KeyView::Retiring(k) => C4::C5(k.clone()),
    }
}

/// A step of a C4 round, with its result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C4Step {
    /// `retire(k)` and what it did.
    Retire(RetireOp),
    /// The `forget` of C5: confirmed or not.
    Forget {
        /// The answer was confirmed.
        confirmed: bool,
    },
    /// `drop(k)` and what it did.
    Drop(DropOp),
}

/// What C4 does after a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C4After {
    /// Read the files again: the next round.
    ReadAgain,
    /// The `forget` was confirmed: `drop(k)`.
    Drop(KeyRef),
    /// Stop: C4 ends nonzero.
    Nonzero,
}

/// C4 after a step of its round for key k (note b): a step that was done, or whose condition no
/// longer holds because another process did it, goes on with the next read; a confirmed `forget`
/// is followed by `drop(k)`; a failing step - `retire`, a `forget` that is not confirmed, `drop` -
/// stops it, nonzero. (A failed file change is reported by the edge as the step's `Failed`.)
pub fn c4_after(step: C4Step, k: &KeyRef) -> C4After {
    match step {
        C4Step::Retire(RetireOp::Rename | RetireOp::NoChange)
        | C4Step::Drop(DropOp::RemoveFolderThenFile | DropOp::NoChange) => C4After::ReadAgain,
        C4Step::Forget { confirmed: true } => C4After::Drop(k.clone()),
        C4Step::Retire(RetireOp::Failed)
        | C4Step::Drop(DropOp::Failed)
        | C4Step::Forget { confirmed: false } => C4After::Nonzero,
    }
}

/// What C7 does for the key j that signed a request the hub answered `410`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C7 {
    /// j is the active key: `retire(j)`, then C5.
    RetireThenC5(KeyRef),
    /// j is the retiring key: C5.
    C5(KeyRef),
    /// None, or another key: nothing.
    Nothing,
    /// A failed read (E1, R12): nothing, and it is said.
    Failed,
}

/// Row C7 on one read.
pub fn c7(view: &KeyView, j: &KeyRef) -> C7 {
    match view {
        KeyView::Active(k) if k == j => C7::RetireThenC5(j.clone()),
        KeyView::Retiring(k) if k == j => C7::C5(j.clone()),
        KeyView::NoKey(_) | KeyView::Failed => C7::Failed,
        _ => C7::Nothing,
    }
}
