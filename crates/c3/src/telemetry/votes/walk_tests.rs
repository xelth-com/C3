//! (release-0.2.24, round 4) Random walks over the votes. One telemetry home and a second one whose
//! key can be swapped in ("another installation"); one task with two cases and two copies of its
//! records ("worktrees" A and B) that go their own ways and are merged; plans that cannot be made and
//! are kept; a model hub that keeps what the real one keeps; deletions in between; damaged, put back
//! and swapped files. After every step the invariants 1 to 5 of the contract ("C3") are checked; the
//! sixth (the hub says what both copies merged say) once, at the end of a walk that has no damage and
//! no open deletion left. A walk that breaks one is cut down to the fewest steps that still break it
//! and printed with its seed.
//!
//! A lock "held" is a directory in the place of its file: taking it fails at once, the branch a busy
//! lock takes after its wait (for the sender lock: another reason, the same outcome), so no step
//! waits. One walk costs about 0.35 s in a debug build (a key is derived and a request signed in
//! about 10 ms each, every save syncs), so the suite runs a few dozen walks; longer hunts are
//! asked for by the variables named at the test.
//!
//! Left out: the kinds `Waits` and links, a reply that is not known, more than one task, two
//! processes at once (a held lock stands for them), the hub's own refusals (400/401/403/413) and a
//! 200 for another revision.

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};

use c3_core::arena::{newer, Mark, Marks};

use super::plan::Kind;
use super::state::{CasePayload, Known, Outcome, Player, STATE_LOCK, UNREAD};
use super::tests::{answer, hub_at, temp, BASE};
use super::*;

/// Walks of one run of the suite (about 11 s), and steps of one walk.
const SEEDS: u64 = 30;
const STEPS: usize = 40;
const CASES: usize = 2;

std::thread_local! {
    /// What the walks of this thread did: per kind of step its count and time, and what came of
    /// the requests and deletions (printed, seen with `--nocapture`).
    static STATS: RefCell<BTreeMap<String, (u32, Duration)>> = RefCell::default();
}

fn count(what: &str, took: Duration) {
    STATS.with(|s| {
        let mut s = s.borrow_mut();
        let e = s.entry(what.to_string()).or_default();
        e.0 += 1;
        e.1 += took;
    });
}

/// xorshift64*: the walk's own random numbers.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// What one event of a finding decides of its case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    /// The case counts, with one of three outcomes.
    Prove(u8),
    /// It counts no more.
    Withdraw,
}

/// How the model hub fails the next request (once).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fail {
    /// 503, nothing done.
    Down,
    /// No answer, nothing done.
    NoAnswer,
    /// Done, and the answer is lost.
    Lost,
}

/// A lock another process holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lock {
    Records,
    Sender,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    /// One more event in one copy only; `planned`: the decision's own plan of that copy follows at
    /// once, as `c3 findings --status` runs it.
    Decide {
        copy: usize,
        case: usize,
        what: Decision,
        planned: bool,
    },
    /// `plan_in` of a copy, or `plan_call` with the decision's task (`decided`); `held`: the
    /// records' lock is taken, so the plan is kept.
    Plan {
        copy: usize,
        decided: bool,
        held: bool,
    },
    /// The other copy's events into `into`.
    Merge {
        into: usize,
    },
    /// Everything due, then the sender.
    Send {
        fail: Option<Fail>,
        held: Option<Lock>,
    },
    Forget {
        fail: Option<Fail>,
        held: Option<Lock>,
    },
    /// A copy of `arena-votes.json` kept for a later `PutBack`.
    Save,
    // the damage
    Truncate {
        empty: bool,
    },
    /// The copy saved `back` saves before the newest put in place of the records.
    PutBack {
        back: usize,
    },
    RemoveKey,
    SwapKey,
    BreakKept,
}

/// The kinds of step, with their weights before a walk changes them.
const KINDS: [(&str, u64); 11] = [
    ("decide", 20),
    ("plan", 20),
    ("merge", 6),
    ("send", 19),
    ("forget", 10),
    ("save", 8),
    ("truncate", 3),
    ("put back", 6),
    ("remove key", 3),
    ("swap key", 3),
    ("break kept", 2),
];

/// How one walk draws its steps ("swarm"): every kind but deciding, planning and sending is left
/// out one time in three and weighs one to three times its weight otherwise, and the hub fails a
/// walk's sends and deletions with odds of its own - so a walk dwells on a few kinds and their
/// sequences come up far more often. A calm walk (every third) has no damage, so the convergence at
/// its end is checked often.
struct Swarm {
    weights: [u64; 11],
    /// Out of `3 + ok`, three draws fail a request.
    send_ok: u64,
    forget_ok: u64,
}

fn swarm(r: &mut Rng, calm: bool) -> Swarm {
    let mut weights = [0; 11];
    for (i, (_, base)) in KINDS.iter().enumerate() {
        let damage = i >= 6;
        weights[i] = if i == 0 || i == 1 || i == 3 {
            *base
        } else if (calm && damage) || r.below(3) == 0 {
            0
        } else {
            base * (1 + r.below(3))
        };
    }
    let odds = [0, 3, 9, 21];
    Swarm {
        weights,
        send_ok: odds[1 + r.below(3) as usize],
        forget_ok: odds[r.below(3) as usize],
    }
}

/// One step, of a kind the swarm draws.
fn op(r: &mut Rng, s: &Swarm) -> Op {
    let fail = |r: &mut Rng, ok: u64| match r.below(3 + ok) {
        0 => Some(Fail::Down),
        1 => Some(Fail::NoAnswer),
        2 => Some(Fail::Lost),
        _ => None,
    };
    let held = |r: &mut Rng| match r.below(10) {
        0 => Some(Lock::Records),
        1 => Some(Lock::Sender),
        _ => None,
    };
    let copy = r.below(2) as usize;
    let mut n = r.below(s.weights.iter().sum());
    let kind = s.weights.iter().position(|&x| {
        let here = n < x;
        n = n.saturating_sub(x);
        here
    });
    match kind.unwrap_or(0) {
        0 => Op::Decide {
            copy,
            case: r.below(CASES as u64) as usize,
            what: match r.below(4) {
                0 => Decision::Withdraw,
                n => Decision::Prove(n as u8 - 1),
            },
            planned: r.below(4) != 0,
        },
        1 => Op::Plan {
            copy,
            decided: r.below(2) == 0,
            held: r.below(6) == 0,
        },
        2 => Op::Merge { into: copy },
        3 => Op::Send {
            fail: fail(r, s.send_ok),
            held: held(r),
        },
        4 => Op::Forget {
            fail: fail(r, s.forget_ok),
            held: held(r),
        },
        5 => Op::Save,
        6 => Op::Truncate {
            empty: r.below(2) == 0,
        },
        7 => Op::PutBack {
            back: [0, 0, 1, 1, 2, 3, 5, 8][r.below(8) as usize],
        },
        8 => Op::RemoveKey,
        9 => Op::SwapKey,
        _ => Op::BreakKept,
    }
}

/// The steps of the walk `seed`.
fn ops_of(seed: u64, steps: usize) -> Vec<Op> {
    let mut r = Rng::new(seed);
    let s = swarm(&mut r, seed.is_multiple_of(3));
    (0..steps).map(|_| op(&mut r, &s)).collect()
}

// ------------------------------------------------------------------------- the records of the task

/// One event of the finding of a case, in one copy (or both, once merged).
#[derive(Debug, Clone)]
struct Event {
    id: u32,
    when: String,
    case: usize,
    what: Decision,
}

fn digest(c: usize) -> String {
    format!("d{c}")
}

fn finding(c: usize) -> String {
    format!("F0{c}-1")
}

fn outcome_of(v: u8) -> Outcome {
    let a = match v {
        0 => (vec![1], vec![]),
        1 => (vec![], vec![]),
        _ => (vec![], vec![1]),
    };
    Outcome {
        units: 2,
        players: vec![
            Player {
                m: "a-model".into(),
                proven: a.0,
                lost: a.1,
                ..Default::default()
            },
            Player {
                m: "b-model".into(),
                proven: vec![2],
                ..Default::default()
            },
        ],
    }
}

/// The newest event of the case `c` in `copy`: what the copy says of it.
fn last(copy: &[Event], c: usize) -> Option<&Event> {
    copy.iter()
        .filter(|e| e.case == c)
        .max_by(|a, b| a.when.cmp(&b.when))
}

/// The mark of the finding of case `c` in `copy`: the events this copy has seen.
fn mark(copy: &[Event], c: usize) -> Option<Mark> {
    let newest = last(copy, c)?;
    let events: Vec<&Event> = copy.iter().filter(|e| e.case == c).collect();
    Some(Mark {
        when: newest.when.clone(),
        events: events.len(),
        seen: events.iter().map(|e| format!("e{}", e.id)).collect(),
    })
}

/// What a copy gives the plan, as `read::read_task` builds it: per case with an event, its newest
/// decision, the mark of its finding, and the marks of every finding of the folder.
fn read_of(copy: &[Event]) -> Vec<ReadCase> {
    let folder: Marks = (0..CASES)
        .filter_map(|c| Some((finding(c), mark(copy, c)?)))
        .collect();
    (0..CASES)
        .filter_map(|c| {
            let newest = last(copy, c)?;
            Some(ReadCase {
                task: "t".into(),
                digest: digest(c),
                decided: newest.when.clone(),
                known: Known {
                    replies: ["x", "y"].map(String::from).into(),
                    marks: [(finding(c), mark(copy, c)?)].into(),
                },
                folder: folder.clone(),
                kind: match newest.what {
                    Decision::Prove(v) => Kind::Counted(outcome_of(v)),
                    Decision::Withdraw => Kind::NotCounted,
                },
            })
        })
        .collect()
}

/// Both copies' events.
fn union(a: &[Event], b: &[Event]) -> Vec<Event> {
    let mut out = a.to_vec();
    for e in b {
        if !out.iter().any(|x| x.id == e.id) {
            out.push(e.clone());
        }
    }
    out.sort_by(|x, y| x.when.cmp(&y.when));
    out
}

// --------------------------------------------------------------------------------------- the world

/// The hub, in memory: per voter, every case id with its newest revision and payload (a withdrawn
/// case stays, as at the hub).
#[derive(Default)]
struct ModelHub {
    held: BTreeMap<String, BTreeMap<String, (u64, String)>>,
    fail: Option<Fail>,
}

/// The first invariant broken: which, and how.
#[derive(Debug)]
struct Failure {
    step: usize,
    invariant: u8,
    why: String,
}

struct World {
    home: PathBuf,
    other: PathBuf,
    copies: [Vec<Event>; 2],
    clock: DateTime<Utc>,
    made: u32,
    hub: RefCell<ModelHub>,
    /// Public key -> voter id, of every key seen in either home.
    keys: RefCell<BTreeMap<String, String>>,
    /// Case id -> digest, from the records at the time of each request.
    digests: RefCell<BTreeMap<String, String>>,
    /// (4) A deletion ended not settled, and none settled since.
    open: Cell<bool>,
    /// The time of the last deletion that emptied the records.
    floor: Option<String>,
    /// Damage since the last settled deletion.
    damaged: bool,
    saved: Vec<Vec<u8>>,
    broken: RefCell<Option<(u8, String)>>,
    /// A known defect fails the walk (always, but with `C3_WALK_LENIENT=1` to hunt past it).
    strict: bool,
    /// (A defect found in round 4, fixed since; the walk still watches for the state.) Records put
    /// back from a copy older than the mark of a deletion that did not go through: the marker went
    /// when the mark was in the records, the copy has no mark, so nothing said a deletion was
    /// pending and votes went again. Set by that
    /// put-back, cleared when a deletion ends again.
    lost_mark: bool,
}

std::thread_local! {
    /// The home of "another installation", one per run: only its key is used.
    static OTHER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

fn other_home() -> PathBuf {
    OTHER.with(|o| {
        o.borrow_mut()
            .get_or_insert_with(|| {
                let d = temp("walk-other");
                key::key_or_make(&d, BASE).unwrap();
                d
            })
            .clone()
    })
}

/// A key's public key and voter.
type KeyIds = (String, String);

std::thread_local! {
    /// Key file -> its ids: a key is derived once (slow in a debug build).
    static KEYS: RefCell<BTreeMap<Vec<u8>, Option<KeyIds>>> = RefCell::default();
}

/// The public key and the voter of the key under `dir`, if one reads.
fn key_in(dir: &Path) -> Option<KeyIds> {
    let bytes = fs::read(key::key_path(dir)).ok()?;
    KEYS.with(|k| {
        k.borrow_mut()
            .entry(bytes)
            .or_insert_with(|| match key::read_key(dir) {
                key::KeyState::Key(k) => Some((k.public_hex(), k.voter())),
                _ => None,
            })
            .clone()
    })
}

fn voter_in(dir: &Path) -> Option<String> {
    key_in(dir).map(|k| k.1)
}

/// `f` while the lock `name` under `dir` cannot be taken.
fn blocked<T>(dir: &Path, name: Option<&str>, f: impl FnOnce() -> T) -> T {
    let Some(name) = name else { return f() };
    let p = dir.join(name);
    let _ = fs::remove_file(&p);
    fs::create_dir_all(&p).unwrap();
    let r = f();
    fs::remove_dir(&p).unwrap();
    r
}

fn lock_name(l: Lock) -> &'static str {
    match l {
        Lock::Records => STATE_LOCK,
        Lock::Sender => SEND_LOCK,
    }
}

impl World {
    fn new(strict: bool) -> World {
        let other = other_home();
        World {
            home: temp("walk"),
            other,
            copies: [Vec::new(), Vec::new()],
            clock: Utc::now(),
            made: 0,
            hub: RefCell::new(ModelHub::default()),
            keys: RefCell::new(BTreeMap::new()),
            digests: RefCell::new(BTreeMap::new()),
            open: Cell::new(false),
            floor: None,
            damaged: false,
            saved: Vec::new(),
            broken: RefCell::new(None),
            strict,
            lost_mark: false,
        }
    }

    fn time(&self) -> String {
        self.clock.to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    fn broke(&self, invariant: u8, why: String) {
        let mut b = self.broken.borrow_mut();
        if b.is_none() {
            *b = Some((invariant, why));
        }
    }

    fn voter_of(&self, public: &str) -> Option<String> {
        for d in [&self.home, &self.other] {
            if let Some((public, voter)) = key_in(d) {
                self.keys.borrow_mut().insert(public, voter);
            }
        }
        self.keys.borrow().get(public).cloned()
    }

    /// One request at the model hub, and the invariants that look at a request.
    fn post(&self, body: &str) -> Answer {
        let t0 = Instant::now();
        let a = self.post_(body);
        count("(inside the model hub)", t0.elapsed());
        a
    }

    fn post_(&self, body: &str) -> Answer {
        let env: Value = serde_json::from_str(body).unwrap();
        let payload = env["payload"].as_str().unwrap().to_string();
        let p: Value = serde_json::from_str(&payload).unwrap();
        let Some(voter) = self.voter_of(env["key"].as_str().unwrap()) else {
            self.broke(2, "a request signed by a key in neither home".into());
            return answer(401, r#"{"ok":false,"error":"bad signature"}"#);
        };
        let records = state::peek(&self.home);
        // (2) the key that signs is the one the records name
        if let Ok(Some(s)) = &records {
            if !s.voter.is_empty() && s.voter != UNREAD && s.voter != voter {
                self.broke(
                    2,
                    format!(
                        "a {} request signed by {voter}, the records name {}",
                        p["kind"], s.voter
                    ),
                );
            }
        }
        // (4) no case is sent while a deletion is not settled (answered or not)
        if p["kind"] == "case" && self.open.get() {
            if self.lost_mark && !self.strict {
                count(
                    "known defect: a case after records put back",
                    Duration::ZERO,
                );
            } else {
                self.broke(
                    4,
                    format!("a case was sent while a deletion is not settled: {payload}"),
                );
            }
        }
        let mut hub = self.hub.borrow_mut();
        match hub.fail.take() {
            Some(Fail::Down) => return answer(503, ""),
            Some(Fail::NoAnswer) => {
                return Answer {
                    why: "no answer".into(),
                    ..Default::default()
                }
            }
            Some(Fail::Lost) => {
                drop(hub);
                self.take(&voter, &p, &payload, &records);
                return Answer {
                    why: "the answer was lost".into(),
                    ..Default::default()
                };
            }
            None => {}
        }
        drop(hub);
        self.take(&voter, &p, &payload, &records)
    }

    /// What the hub does with one request of `voter`.
    fn take(
        &self,
        voter: &str,
        p: &Value,
        payload: &str,
        records: &Result<Option<State>, String>,
    ) -> Answer {
        let mut hub = self.hub.borrow_mut();
        count(
            &format!("request: {}", p["kind"].as_str().unwrap_or("?")),
            Duration::ZERO,
        );
        match p["kind"].as_str() {
            Some("forget") => {
                let n = hub.held.remove(voter).map_or(0, |c| c.len());
                answer(200, &format!(r#"{{"ok":true,"deleted":{{"cases":{n}}}}}"#))
            }
            Some("case") => {
                let case = p["case"].as_str().unwrap().to_string();
                let rev = p["rev"].as_u64().unwrap();
                let known = records.as_ref().ok().and_then(|s| s.as_ref());
                match known.and_then(|s| s.cases.iter().find(|(_, c)| c.case == case)) {
                    Some((d, _)) => {
                        self.digests.borrow_mut().insert(case.clone(), d.clone());
                    }
                    None => self.broke(3, format!("case {case} is in no records it was sent from")),
                }
                let withdrawal =
                    p["units"] == 0 && p["players"].as_array().is_some_and(Vec::is_empty);
                let rows = hub.held.entry(voter.to_string()).or_default();
                let reply = match rows.get(&case) {
                    Some((r, q)) if *r == rev && q == payload => answer(
                        200,
                        &format!(r#"{{"ok":true,"state":"duplicate","rev":{rev}}}"#),
                    ),
                    Some((r, _)) if *r >= rev => {
                        answer(409, &format!(r#"{{"ok":false,"error":"stale","rev":{r}}}"#))
                    }
                    _ => {
                        rows.insert(case.clone(), (rev, payload.to_string()));
                        let st = if withdrawal { "withdrawn" } else { "stored" };
                        answer(200, &format!(r#"{{"ok":true,"state":"{st}","rev":{rev}}}"#))
                    }
                };
                // (3) one case id per digest and key
                let digests = self.digests.borrow();
                let mut ids: BTreeMap<&String, Vec<&String>> = BTreeMap::new();
                for id in rows.keys() {
                    if let Some(d) = digests.get(id) {
                        ids.entry(d).or_default().push(id);
                    }
                }
                if let Some((d, two)) = ids.iter().find(|(_, v)| v.len() > 1) {
                    self.broke(3, format!("the hub holds {two:?} for {d} of voter {voter}"));
                }
                reply
            }
            _ => answer(400, r#"{"ok":false,"error":"malformed"}"#),
        }
    }

    /// Every vote due now (the test's clock is ahead of the due times it makes).
    fn make_due(&self) {
        const PAST: &str = "2000-01-01T00:00:00Z";
        if let Ok(Some(mut s)) = state::peek(&self.home) {
            let votes = || s.cases.values().flat_map(|c| c.votes.iter());
            if votes().all(|v| v.state != DUE || v.due == PAST) {
                return;
            }
            for v in s.cases.values_mut().flat_map(|c| c.votes.iter_mut()) {
                v.due = PAST.into();
            }
            state::save(&self.home, &s).unwrap();
        }
    }

    /// A plan of `copy`: `plan_in`, or `plan_call` with the decision's task; `held`: while the
    /// records' lock is taken, so it is kept.
    fn plan(&self, copy: usize, decided: bool, held: bool) {
        let call = Call::new(
            decided.then_some("t"),
            read_of(&self.copies[copy]),
            self.clock,
        );
        let lock = held.then_some(STATE_LOCK);
        let r = blocked(&self.home, lock, || {
            plan_call(&self.home, &call, self.clock)
        });
        let what = match &r {
            Ok(p) if p.steps.is_empty() => "nothing".to_string(),
            Ok(p) => format!("{:?}", p.steps[0])
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_string(),
            Err(e) => format!("refused: {}", e.split(['(', ':']).next().unwrap_or("")),
        };
        count(&format!("plan: {what}"), Duration::ZERO);
    }

    fn step(&mut self, op: &Op) {
        let sp = state::state_path(&self.home);
        let kp = key::key_path(&self.home);
        match *op {
            Op::Decide {
                copy,
                case,
                what,
                planned,
            } => {
                self.made += 1;
                let e = Event {
                    id: self.made,
                    when: self.time(),
                    case,
                    what,
                };
                self.copies[copy].push(e);
                if planned {
                    self.plan(copy, true, false);
                }
            }
            Op::Plan {
                copy,
                decided,
                held,
            } => self.plan(copy, decided, held),
            Op::Merge { into } => {
                self.copies[into] = union(&self.copies[0], &self.copies[1]);
            }
            Op::Send { fail, held } => {
                let t0 = Instant::now();
                self.make_due();
                count("send: make_due", t0.elapsed());
                self.hub.borrow_mut().fail = fail;
                let t0 = Instant::now();
                let r = blocked(&self.home, held.map(lock_name), || {
                    send_due_in(&self.home, BASE, Duration::from_secs(30), &|b, _| {
                        self.post(b)
                    })
                });
                let why = if r.skipped.is_empty() {
                    &r.stopped
                } else {
                    &r.skipped
                };
                let why = format!(
                    "{} sent {} stale {}",
                    why.split(['(', ':']).next().unwrap_or(""),
                    r.sent,
                    r.stale
                );
                count(&format!("send: {why}"), t0.elapsed());
                self.hub.borrow_mut().fail = None;
            }
            Op::Forget { fail, held } => {
                let before = voter_in(&self.home);
                self.hub.borrow_mut().fail = fail;
                let at = self.clock;
                let r = blocked(&self.home, held.map(lock_name), || {
                    forget_in_at(&self.home, &hub_at(BASE), &|b, _| self.post(b), at)
                });
                self.hub.borrow_mut().fail = None;
                let what = format!("{r:?}");
                count(
                    &format!("forget: {}", what.split('(').next().unwrap_or("")),
                    Duration::ZERO,
                );
                match &r {
                    ForgetVotes::Deleted(_) | ForgetVotes::KeyLost(_) => {
                        self.open.set(false);
                        self.lost_mark = false;
                        self.damaged = false;
                        self.floor = Some(self.time());
                    }
                    ForgetVotes::Nothing => {
                        self.open.set(false);
                        self.lost_mark = false;
                        self.damaged = false;
                    }
                    // (carve-out, the product's own words) a request that could not even be
                    // recorded: "a vote that could be sent before still can be"
                    ForgetVotes::NotBegun(_, false) => {}
                    ForgetVotes::NotDeleted(_)
                    | ForgetVotes::Unfinished(_)
                    | ForgetVotes::NotBegun(_, true) => {
                        self.open.set(true);
                        self.lost_mark = false;
                    }
                }
                // (5) a deletion said done left nothing of the key it began with at the hub
                if let (ForgetVotes::Deleted(_), Some(v)) = (&r, before) {
                    let left = self.hub.borrow().held.get(&v).map_or(0, |c| c.len());
                    if left > 0 {
                        self.broke(5, format!("{r:?}, and the hub holds {left} case(s) of {v}"));
                    }
                }
            }
            Op::Save => {
                if let Ok(b) = fs::read(&sp) {
                    self.saved.push(b);
                }
            }
            Op::Truncate { empty } => {
                if sp.is_file() {
                    fs::write(&sp, if empty { "" } else { "{" }).unwrap();
                    self.damaged = true;
                }
            }
            Op::PutBack { back } => {
                if !self.saved.is_empty() {
                    let i = self.saved.len() - 1 - back.min(self.saved.len() - 1);
                    fs::write(&sp, &self.saved[i]).unwrap();
                    self.damaged = true;
                    // the known defect: nothing left that says a deletion is pending
                    let unmarked = state::peek(&self.home).is_ok_and(|s| {
                        s.is_some_and(|s| {
                            s.forget.is_none() && !s.voter.is_empty() && s.voter != UNREAD
                        })
                    });
                    if self.open.get() {
                        self.lost_mark = unmarked && !self.home.join(FORGET_OWED).exists();
                        if self.lost_mark {
                            count(
                                "known defect: records put back without the mark",
                                Duration::ZERO,
                            );
                        }
                    }
                }
            }
            Op::RemoveKey => {
                if kp.is_file() {
                    fs::remove_file(&kp).unwrap();
                    self.damaged = true;
                }
            }
            Op::SwapKey => {
                fs::copy(key::key_path(&self.other), &kp).unwrap();
                self.damaged = true;
            }
            Op::BreakKept => {
                let kept = fs::read_dir(self.home.join(OWED_DIR)).ok().and_then(|rd| {
                    rd.flatten()
                        .map(|e| e.path())
                        .find(|p| !p.file_name().unwrap().to_string_lossy().starts_with('.'))
                });
                if let Some(p) = kept {
                    fs::write(p, "").unwrap();
                    self.damaged = true;
                }
            }
        }
        self.clock += chrono::Duration::minutes(1);
    }

    /// (6) At the end: both copies merged, the merged copy planned, sent until nothing is due - then
    /// the hub says what the merged copy says of every case. Checked only where nothing is left that
    /// only `c3 forget-me` settles (damage since the last settled deletion, or one not settled): the
    /// contract holds every vote back then. `false`: not checked.
    fn converge(&mut self) -> bool {
        if self.damaged || self.open.get() {
            return false;
        }
        let merged = union(&self.copies[0], &self.copies[1]);
        self.copies = [merged.clone(), merged.clone()];
        if let Err(e) = plan_in(&self.home, &read_of(&merged), self.clock) {
            self.broke(6, format!("the plan of the merged copy failed: {e}"));
            return true;
        }
        for _ in 0..8 {
            self.make_due();
            send_due_in(&self.home, BASE, Duration::from_secs(30), &|b, _| {
                self.post(b)
            });
            let s = state::peek(&self.home).ok().flatten();
            if !s.is_some_and(|s| state::due_votes(&s).next().is_some()) {
                break;
            }
        }
        let s = state::peek(&self.home).ok().flatten().unwrap_or_default();
        let voter = voter_in(&self.home);
        let hub = self.hub.borrow();
        let digests = self.digests.borrow();
        for c in 0..CASES {
            let Some(newest) = last(&merged, c) else {
                continue;
            };
            let d = digest(c);
            // (carve-out) held back for a reason the lines name: not owed to the hub yet
            if s.cases.get(&d).is_some_and(|k| !k.unread.is_empty()) || s.waiting.contains_key(&d) {
                continue;
            }
            let rows: Vec<&(u64, String)> = (voter.as_ref().and_then(|v| hub.held.get(v)))
                .into_iter()
                .flatten()
                .filter(|(id, _)| digests.get(*id) == Some(&d))
                .map(|(_, r)| r)
                .collect();
            let at_hub = (rows.iter().max_by_key(|r| r.0))
                .map(|r| serde_json::from_str::<CasePayload>(&r.1).unwrap());
            // (carve-out, the contract) after a deletion only cases decided after it are voted
            let forgotten = (self.floor.as_ref()).is_some_and(|f| !newer(&newest.when, f));
            let ok = match (forgotten, newest.what) {
                (true, _) => rows.is_empty(),
                (false, Decision::Prove(v)) => {
                    let o = outcome_of(v);
                    at_hub
                        .as_ref()
                        .is_some_and(|p| p.units == o.units && p.players == o.players)
                }
                (false, Decision::Withdraw) => at_hub
                    .as_ref()
                    .is_none_or(|p| p.units == 0 && p.players.is_empty()),
            };
            if !ok {
                self.broke(
                    6,
                    format!(
                        "{d}: the merged copy says {:?} (forgotten: {forgotten}), the hub {:?}; the records {:?}",
                        newest.what,
                        at_hub,
                        s.cases.get(&d)
                    ),
                );
            }
        }
        true
    }
}

fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "a panic".into())
}

/// One walk of `ops`: `Ok(true)` when the convergence at its end was checked.
fn run(ops: &[Op], strict: bool) -> Result<bool, Failure> {
    let started = Instant::now();
    let mut w = World::new(strict);
    count("(a new world)", started.elapsed());
    let mut out = Ok(false);
    for (i, o) in ops.iter().enumerate() {
        let t0 = Instant::now();
        let done = catch_unwind(AssertUnwindSafe(|| w.step(o)));
        let kind = format!("{o:?}");
        count(kind.split([' ', '{']).next().unwrap_or(""), t0.elapsed());
        if let Err(p) = done {
            out = Err(Failure {
                step: i,
                invariant: 1,
                why: panic_text(p),
            });
            break;
        }
        if let Some((invariant, why)) = w.broken.take() {
            out = Err(Failure {
                step: i,
                invariant,
                why,
            });
            break;
        }
    }
    if out.is_ok() {
        let t0 = Instant::now();
        let done = catch_unwind(AssertUnwindSafe(|| w.converge()));
        count("(the convergence)", t0.elapsed());
        out = match done {
            Err(p) => Err(Failure {
                step: ops.len(),
                invariant: 1,
                why: panic_text(p),
            }),
            Ok(checked) => match w.broken.take() {
                Some((invariant, why)) => Err(Failure {
                    step: ops.len(),
                    invariant,
                    why,
                }),
                None => Ok(checked),
            },
        };
    }
    let _ = fs::remove_dir_all(&w.home);
    out
}

/// The fewest steps of `ops` that still break the invariant `invariant`: one step left out at a
/// time, kept out when the rest still breaks it.
fn shrink(ops: &[Op], invariant: u8, strict: bool) -> Vec<Op> {
    let mut cur = ops.to_vec();
    let mut i = 0;
    while i < cur.len() {
        let mut fewer = cur.clone();
        fewer.remove(i);
        if matches!(run(&fewer, strict), Err(f) if f.invariant == invariant) {
            cur = fewer;
        } else {
            i += 1;
        }
    }
    cur
}

/// The walks of `seeds`: what broke an invariant, each walk's first failure with its shortest
/// sequence (once per invariant), and in how many walks the convergence was checked.
fn walks(seeds: &[u64], steps: usize, strict: bool) -> (Vec<String>, usize) {
    let mut failed = Vec::new();
    let mut converged = 0;
    for &seed in seeds {
        let ops = ops_of(seed, steps);
        match run(&ops, strict) {
            Ok(checked) => converged += usize::from(checked),
            Err(f) => failed.push((seed, ops, f)),
        }
    }
    let mut shown = BTreeSet::new();
    let mut text = Vec::new();
    for (seed, ops, f) in &failed {
        text.push(format!(
            "seed {seed}: invariant {} at step {}: {}",
            f.invariant, f.step, f.why
        ));
        if shown.insert(f.invariant) {
            let short = shrink(ops, f.invariant, strict);
            let again = run(&short, strict).err();
            text.push(format!(
                "  shortest ({} steps): {short:?}\n  it says: {again:?}",
                short.len()
            ));
        }
    }
    (text, converged)
}

fn var(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|s| s.trim().parse().ok())
}

// Random walks keep the invariants: (1) nothing panics; (2) a request signed with another key than
// the records name does not reach the hub; (3) per key, one case id per digest; (4) no case is sent
// between a deletion not settled and the next settled one; (5) after `Deleted` the hub holds nothing
// of the key it began with; (6) at the end the hub says what both copies merged say. Longer hunts:
// `C3_WALK_SEEDS=<n>` walks from `C3_WALK_FROM` (1), `C3_WALK_SEED=<n>` that walk alone,
// `C3_WALK_STEPS=<n>` steps a walk, `C3_WALK_LENIENT=1` a known defect is counted, not failed; with
// `--nocapture` what the walks did and their time.
#[test]
fn random_walks_keep_the_invariants() {
    let seeds: Vec<u64> = match (var("C3_WALK_SEED"), var("C3_WALK_SEEDS")) {
        (Some(one), _) => vec![one],
        (None, Some(n)) => {
            let from = var("C3_WALK_FROM").unwrap_or(1);
            (from..from + n).collect()
        }
        (None, None) => (1..=SEEDS).collect(),
    };
    let started = Instant::now();
    let steps = var("C3_WALK_STEPS").map_or(STEPS, |n| n as usize);
    let (failed, converged) = walks(&seeds, steps, var("C3_WALK_LENIENT") != Some(1));
    let _ = fs::remove_dir_all(other_home());
    eprintln!(
        "{} walks of {steps} steps in {:?}; the convergence checked in {converged}",
        seeds.len(),
        started.elapsed()
    );
    STATS.with(|s| {
        for (what, (n, took)) in s.borrow().iter() {
            eprintln!("  {what}: {n} ({took:?})");
        }
    });
    assert!(
        failed.is_empty(),
        "{} of {} walks broke an invariant\n{}",
        failed.iter().filter(|l| l.starts_with("seed")).count(),
        seeds.len(),
        failed.join("\n")
    );
    // the convergence is not left out of most walks
    assert!(
        seeds.len() == 1 || converged * 4 >= seeds.len(),
        "the convergence was checked in {converged} of {} walks",
        seeds.len()
    );
}

// (Found by the walk in round 4: seed 349, invariant 4, cut down to these six steps; fixed since.)
// A deletion the hub did not confirm left its mark in the records only - `forget_in_at` removed
// `arena-forget-owed` for every result but `NotBegun`. Records put back from a copy saved before it
// have no mark, nothing else said a deletion was pending, and the vote due in the copy went to the
// hub. The request now stays until the deletion is settled, so it outlives such a copy.
#[test]
fn records_put_back_keep_a_deletion_not_confirmed() {
    let ops = [
        Op::Decide {
            copy: 1,
            case: 1,
            what: Decision::Prove(0),
            planned: true,
        },
        // the request goes out unanswered: the records name the voter, the vote stays due
        Op::Send {
            fail: Some(Fail::NoAnswer),
            held: None,
        },
        Op::Save,
        Op::Forget {
            fail: Some(Fail::Down),
            held: None,
        },
        Op::PutBack { back: 0 },
        Op::Send {
            fail: None,
            held: None,
        },
    ];
    let r = run(&ops, true);
    let _ = fs::remove_dir_all(other_home());
    assert!(r.is_ok(), "{r:?}");
}
