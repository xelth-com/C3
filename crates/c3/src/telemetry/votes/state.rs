//! The vote state (`arena-votes.json` in the telemetry home): per case its random id, the newest
//! outcome recorded and the time of its decision, and every revision made with its payload word for
//! word and what became of it; the cases that wait, with the reason; a deletion of the votes under
//! way. Written whole (a temporary file renamed into place) under its own OS lock
//! (`arena-votes.lock`, the spool's kind of lock), sealed by the sum of its content: it reads only
//! whole, of this version and with a sum that matches. A file that does not read is moved aside and
//! said, never silently replaced: the state that follows it votes only cases decided after that
//! moment (`floor`), so no case goes to the hub twice under two ids.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use c3_core::arena::Marks;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::telemetry::spool::{lock_within, replace_atomic, FileLock};

/// The state file and its lock in the telemetry home.
pub const STATE_FILE: &str = "arena-votes.json";
pub const STATE_LOCK: &str = "arena-votes.lock";
/// The version of the state file this C3 reads and writes.
pub const VERSION: u32 = 1;
/// (R3) The member that seals the file: the SHA-256 of the canonical JSON of all the others.
const SUM: &str = "sum";

/// A vote waiting for its due time (or for an answer).
pub const DUE: &str = "due";
/// The hub took it (`stored`, `duplicate` or `withdrawn` is in `answer`).
pub const SENT: &str = "sent";
/// The hub refused it (400, 401, 403, 413): its words are in `answer`; never sent again.
pub const REFUSED: &str = "refused";
/// The hub holds a newer or another revision (409): sent again as the next one.
pub const STALE: &str = "stale";
/// It was tried without an answer and a newer revision took its place.
pub const REPLACED: &str = "replaced";

/// One player of an outcome, as the payload names it (the contract's order of members).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub m: String,
    pub proven: Vec<u32>,
    pub lost: Vec<u32>,
    pub lower: Vec<u32>,
}

/// What a case says: its units and players. A withdrawal is `units` 0 and no players.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub units: u32,
    pub players: Vec<Player>,
}

impl Outcome {
    pub fn withdrawn() -> Outcome {
        Outcome::default()
    }

    pub fn is_withdrawal(&self) -> bool {
        self.units == 0 && self.players.is_empty()
    }
}

/// The case message exactly as it is sent (the contract's members in its order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CasePayload {
    pub v: u32,
    pub kind: String,
    pub case: String,
    pub rev: u64,
    pub rules: u32,
    pub units: u32,
    pub players: Vec<Player>,
}

/// The payload text of a case's revision.
pub fn case_payload(case: &str, rev: u64, outcome: &Outcome) -> String {
    serde_json::to_string(&CasePayload {
        v: 1,
        kind: "case".into(),
        case: case.to_string(),
        rev,
        rules: 1,
        units: outcome.units,
        players: outcome.players.clone(),
    })
    .unwrap_or_default()
}

/// A payload of ours with another revision number (the same content otherwise); `None` when it does
/// not read as a case payload.
pub fn with_rev(payload: &str, rev: u64) -> Option<String> {
    let mut p: CasePayload = serde_json::from_str(payload).ok()?;
    p.rev = rev;
    serde_json::to_string(&p).ok()
}

/// One revision of a case.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vote {
    pub rev: u64,
    /// The payload exactly as it is (or was) sent.
    pub payload: String,
    /// When the revision was made, and when it may be sent (RFC 3339, UTC).
    pub made: String,
    pub due: String,
    /// [`DUE`], [`SENT`], [`REFUSED`], [`STALE`] or [`REPLACED`].
    pub state: String,
    /// Requests that got no final answer.
    #[serde(default)]
    pub attempts: u32,
    /// The hub's answer (`stored`, its refusal) or why it was not delivered.
    #[serde(default)]
    pub answer: String,
    /// When the hub took it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sent: String,
}

/// What the outcome of a case rests on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// Its replies, by the ids of their consultations.
    #[serde(default)]
    pub replies: BTreeSet<String>,
    /// How far the decisions on each finding it uses go.
    #[serde(default)]
    pub marks: Marks,
}

/// One case the installation votes on, under the digest of its content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseState {
    /// The case id the hub sees: 16 hex digits, derived from the records' salt and the digest
    /// (K4) - records put back from a copy give a case the id it was sent with.
    pub case: String,
    /// The task folder it was read from (local only, for the lines).
    pub task: String,
    /// The newest decision of the reads taken ([`super::plan`]).
    pub decided: String,
    /// The newest outcome recorded (a withdrawal: units 0, no players).
    pub outcome: Outcome,
    /// What the read last taken rests on: a read that knows less changes nothing.
    #[serde(default)]
    pub known: Known,
    /// Every revision made, oldest first.
    #[serde(default)]
    pub votes: Vec<Vote>,
    /// (K3) Since when the case is held back: a decision was written on its task and the records
    /// read for it gave no such case. Empty: not held back; a read of the case taken ends it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unread: String,
}

/// A case that waits, and why.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub task: String,
    pub reason: String,
    /// The newest decision the case waits with, and what it rests on: a read that knows less does not
    /// end the wait.
    #[serde(default)]
    pub decided: String,
    #[serde(default)]
    pub known: Known,
}

/// A deletion of the votes asked of the hub and not yet confirmed: nothing is planned or sent while
/// it is there; `c3 forget-me` repeats it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgetMark {
    pub since: String,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub last_error: String,
}

/// The whole state file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub v: u32,
    /// The voter these records belong to: whose key signed the first request. Empty: nothing was asked
    /// yet.
    /// [`UNREAD`]: the records before these are gone or did not read.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voter: String,
    /// (R2) The hub the first request went to, named with the voter: a key whose second line names
    /// another one sends and deletes nothing until it is put right. Empty: nothing was asked yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hub: String,
    /// Only cases decided after this time are voted (after a deletion, or a state that did not
    /// read); empty: every case.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub floor: String,
    /// Deleted cases whose decision bears a time after the floor (a clock that was ahead), with
    /// that time: not voted again before a newer decision.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub forgotten: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forget: Option<ForgetMark>,
    /// (K4) 32 random hex digits the case ids are derived from, made with the records ([`load`]
    /// gives no state without one). A deletion replaces it: the next votes are another voter's,
    /// under other ids.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub salt: String,
    #[serde(default)]
    pub cases: BTreeMap<String, CaseState>,
    #[serde(default)]
    pub waiting: BTreeMap<String, Waiting>,
}

/// The voter of records that came in the place of ones that are gone or did not read: nobody's, so
/// nothing is sent until `c3 forget-me` settled what the hub may have.
pub const UNREAD: &str = "?";

impl Default for State {
    fn default() -> State {
        State {
            v: VERSION,
            voter: String::new(),
            hub: String::new(),
            floor: String::new(),
            forgotten: BTreeMap::new(),
            forget: None,
            salt: String::new(),
            cases: BTreeMap::new(),
            waiting: BTreeMap::new(),
        }
    }
}

/// The votes to send, with their cases' digests. A case that waits sends nothing, also not what
/// was due before it began to wait: that was decided before something the hub must not be told. Nor
/// does a case held back because a decision's records did not give it ([`CaseState::unread`]).
pub fn due_votes(s: &State) -> impl Iterator<Item = (&String, &Vote)> {
    s.cases
        .iter()
        .filter(|(d, c)| !s.waiting.contains_key(*d) && c.unread.is_empty())
        .flat_map(|(d, c)| c.votes.iter().map(move |v| (d, v)))
        .filter(|(_, v)| v.state == DUE)
}

/// The cases of which the hub holds (or may hold) a revision: one that was tried.
pub fn tried_cases(s: &State) -> usize {
    s.cases
        .values()
        .filter(|c| c.votes.iter().any(|v| v.state != DUE || v.attempts > 0))
        .count()
}

/// The cases of which the hub took a revision.
pub fn sent_cases(s: &State) -> usize {
    s.cases
        .values()
        .filter(|c| c.votes.iter().any(|v| v.state == SENT))
        .count()
}

/// (R8) The cases asked without an answer that settles it - tried, not taken, not refused for good:
/// the hub may hold them or not.
pub fn open_cases(s: &State) -> usize {
    s.cases
        .values()
        .filter(|c| !c.votes.iter().any(|v| v.state == SENT))
        .filter(|c| {
            c.votes
                .iter()
                .any(|v| v.state != REFUSED && (v.state != DUE || v.attempts > 0))
        })
        .count()
}

/// The counts of a state: `(sent, due, waiting, refused)`, and the earliest due time.
pub fn counts(s: &State) -> (usize, usize, usize, usize, Option<String>) {
    let votes = || s.cases.values().flat_map(|c| c.votes.iter());
    let due: Vec<&Vote> = due_votes(s).map(|(_, v)| v).collect();
    let next = due.iter().map(|v| v.due.clone()).min();
    (
        votes().filter(|v| v.state == SENT).count(),
        due.len(),
        s.waiting.len(),
        votes().filter(|v| v.state == REFUSED).count(),
        next,
    )
}

pub fn state_path(dir: &Path) -> PathBuf {
    dir.join(STATE_FILE)
}

/// Take the state's lock, waiting at most `wait`.
pub(crate) fn lock(dir: &Path, wait: Duration) -> Result<FileLock, String> {
    let path = dir.join(STATE_LOCK);
    match lock_within(&path, wait) {
        Ok(Some(l)) => Ok(l),
        Ok(None) => Err(format!(
            "the vote state's lock {} stayed busy for {:.1} s",
            path.display(),
            wait.as_secs_f64()
        )),
        Err(e) => Err(format!(
            "the vote state's lock {} cannot be taken ({})",
            path.display(),
            c3_core::one_line(&e.to_string())
        )),
    }
}

/// Whether a state file is there.
pub fn present(dir: &Path) -> bool {
    state_path(dir).exists()
}

/// Read the state (the caller holds the lock). No file: an empty state. A file that cannot be
/// read: `Err` (nothing is planned or sent until it can). A file that does not parse: copied aside
/// to `arena-votes.unreadable-<time>.json`, then an empty state with the floor `now` written in its
/// place (in this order: at no moment there is a state without a floor); the second member says so.
pub fn load(dir: &Path, now: &str) -> Result<(State, Option<String>), String> {
    let path = state_path(dir);
    // (K4, F22-1) every state this gives has a salt, so none is saved without one: a copy of the
    // records put back later derives the same case ids as the records that went on
    let salted = |mut s: State| {
        if s.salt.is_empty() {
            s.salt = super::key::random_hex16();
        }
        s
    };
    let unread = || {
        salted(State {
            floor: now.to_string(),
            voter: UNREAD.into(),
            ..State::default()
        })
    };
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // a key is used only with records: they were here
            return Ok(if super::key::key_present(dir) {
                (
                    unread(),
                    Some(format!("the vote state {} is gone", path.display())),
                )
            } else {
                (salted(State::default()), None)
            });
        }
        Err(e) => {
            return Err(format!(
                "the vote state {} cannot be read ({}): no vote is made or sent until it can",
                path.display(),
                c3_core::one_line(&e.to_string())
            ))
        }
    };
    match parse(&text) {
        Ok(s) => Ok((salted(s), None)),
        Err(e) => {
            let stamp: String = now.chars().filter(char::is_ascii_alphanumeric).collect();
            let aside = dir.join(format!("{UNREAD_FILES}{stamp}.json"));
            let state = unread();
            fs::copy(&path, &aside)
                .map_err(|re| re.to_string())
                .and_then(|_| save(dir, &state))
                .map_err(|why| {
                    format!(
                        "the vote state {} does not read ({e}) and could not be set aside ({}): no vote is made or sent until it is",
                        path.display(),
                        c3_core::one_line(&why)
                    )
                })?;
            Ok((
                state,
                Some(format!(
                    "the vote state did not read ({e}); it is kept as {}",
                    aside.display()
                )),
            ))
        }
    }
}

/// The lowercase hex SHA-256 of `bytes`.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A JSON value with every object's members in sorted order (the canonical form the sum is over,
/// whatever order the map keeps).
fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|k| (k.clone(), sorted(&m[k])))
                    .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

/// (R3) The sum of the members of a state file other than the sum: over their canonical JSON
/// (sorted members, compact).
fn sum_of(members: &Map<String, Value>) -> String {
    let canonical =
        serde_json::to_string(&sorted(&Value::Object(members.clone()))).unwrap_or_default();
    sha256_hex(canonical.as_bytes())
}

/// (R3) A state file's text as the state, only whole: it parses, is of this version and its sum
/// matches the rest - else why not. A file that lost a member is no empty bound state (it would
/// send a case under a second id); this guards against damage, it is no secret.
fn parse(text: &str) -> Result<State, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| c3_core::one_line(&e.to_string()))?;
    let Value::Object(mut m) = v else {
        return Err("it is no JSON object".into());
    };
    let Some(Value::String(sum)) = m.remove(SUM) else {
        return Err("it carries no sum".into());
    };
    match m.get("v").and_then(Value::as_u64) {
        Some(v) if v == u64::from(VERSION) => {}
        Some(v) => return Err(format!("its version is {v}, not {VERSION}")),
        None => return Err("it names no version".into()),
    }
    if sum != sum_of(&m) {
        return Err("its sum does not match its content: a member is missing or changed".into());
    }
    serde_json::from_value(Value::Object(m)).map_err(|e| c3_core::one_line(&e.to_string()))
}

/// (R3) The text of a state file: what the state writes, sealed by the sum of it.
fn sealed(s: &State) -> Result<String, String> {
    let Value::Object(mut m) = serde_json::to_value(s).map_err(|e| e.to_string())? else {
        return Err("the vote state is no JSON object".into());
    };
    let sum = sum_of(&m);
    m.insert(SUM.into(), Value::String(sum));
    serde_json::to_string_pretty(&Value::Object(m)).map_err(|e| e.to_string())
}

/// Read the state without the lock and without moving anything (the lines of `c3 arena`, `--sent`,
/// `--status`): `Ok(None)` without a file, `Err` when it does not read.
pub fn peek(dir: &Path) -> Result<Option<State>, String> {
    let path = state_path(dir);
    match fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "{} cannot be read ({})",
            path.display(),
            c3_core::one_line(&e.to_string())
        )),
        Ok(t) => parse(&t).map(Some).map_err(|e| {
            format!(
                "{} does not read ({e}); the next vote moves it aside",
                path.display()
            )
        }),
    }
}

/// The state files kept aside because they did not read, and those a deletion without the key left
/// ([`super::forget_in`]): what their names begin with.
pub const UNREAD_FILES: &str = "arena-votes.unreadable-";
pub const LEFT_FILES: &str = "arena-votes.left-at-hub-";

/// The files kept aside under names that begin with `prefix`.
pub fn aside_files(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with(prefix))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Write the state whole, with its sum (the caller holds the lock).
pub fn save(dir: &Path, s: &State) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| c3_core::one_line(&e.to_string()))?;
    let text = sealed(s)?;
    replace_atomic(&state_path(dir), format!("{text}\n").as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "c3-arena-state-{tag}-{}-{}",
            std::process::id(),
            super::super::key::random_hex8()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    // The payload is the contract's text: members in its order, no spaces; a new revision keeps
    // every other byte.
    #[test]
    fn the_payload_is_the_contracts() {
        let o = Outcome {
            units: 1,
            players: vec![
                Player {
                    m: "a-1".into(),
                    proven: vec![1],
                    ..Default::default()
                },
                Player {
                    m: "b-2".into(),
                    ..Default::default()
                },
            ],
        };
        let p = case_payload("0123456789abcdef", 1, &o);
        assert_eq!(
            p,
            r#"{"v":1,"kind":"case","case":"0123456789abcdef","rev":1,"rules":1,"units":1,"players":[{"m":"a-1","proven":[1],"lost":[],"lower":[]},{"m":"b-2","proven":[],"lost":[],"lower":[]}]}"#
        );
        assert_eq!(
            with_rev(&p, 2).unwrap(),
            p.replace("\"rev\":1", "\"rev\":2")
        );
        assert_eq!(
            case_payload("0123456789abcdef", 2, &Outcome::withdrawn()),
            r#"{"v":1,"kind":"case","case":"0123456789abcdef","rev":2,"rules":1,"units":0,"players":[]}"#
        );
        assert!(with_rev(r#"{"v":1,"kind":"forget"}"#, 2).is_none());
    }

    // A state that does not read is moved aside and said; the new one votes only what is decided
    // from now on. One that reads round-trips.
    #[test]
    fn an_unreadable_state_is_kept_aside_and_said() {
        let d = temp("aside");
        // (F22-1) no records yet: the state that is given has its salt already
        let (mut s, note) = load(&d, "2026-12-17T10:00:00Z").unwrap();
        assert_eq!(s.salt.len(), 32, "{:?}", s.salt);
        s.salt.clear();
        assert_eq!((s, note), (State::default(), None));
        let mut s = State {
            salt: "ab".repeat(16),
            ..State::default()
        };
        s.waiting.insert(
            "d".into(),
            Waiting {
                task: "t".into(),
                reason: "r".into(),
                decided: String::new(),
                known: Known::default(),
            },
        );
        save(&d, &s).unwrap();
        assert_eq!(load(&d, "x").unwrap().0, s);
        fs::write(state_path(&d), "{ not json").unwrap();
        let (s, note) = load(&d, "2026-12-17T10:00:00Z").unwrap();
        assert_eq!(s.floor, "2026-12-17T10:00:00Z");
        assert!(s.cases.is_empty());
        assert!(s.salt.len() == 32 && s.salt != "ab".repeat(16));
        let note = note.unwrap();
        assert!(note.contains("did not read"), "{note}");
        let aside = d.join("arena-votes.unreadable-20261217T100000Z.json");
        assert_eq!(fs::read_to_string(&aside).unwrap(), "{ not json");
        assert_eq!(peek(&d).unwrap().unwrap(), s);
        let _ = fs::remove_dir_all(&d);
    }
}
