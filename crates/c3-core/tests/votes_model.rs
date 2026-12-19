//! Exhaustive state-space explorer for "arena votes, variant B"
//! (`.collab/arena/votes-b.md`, section 8 step 2).
//!
//! The protocol exists only as text. This file is an abstract model of its two transition
//! tables - C3 (section 5, rows C1-C7) and the hub (section 6, rows H1-H6 and the merge rule) -
//! and a breadth-first search over every reachable state, with the invariants I1..I10 and the
//! convergence property G5 checked after every step. Its purpose is to find counterexamples to
//! the guarantee G1..G7 inside the stated scope before a reviewer reads the text. A violation it
//! reports is a finding against the text, not a defect of this file; the rules below follow the
//! text as written, and every place where the text left a choice open is marked `AMBIGUOUS:`.
//!
//! Abstractions: no files, no network, no crypto. One task with one case. Tokens are bits
//! (three replies r1..r3 and three history events e1..e3), keys are generation numbers g1, g2,
//! a message is (generation, payload) interned to a small id, and its name is that id.
//! Bounded steps (budgets) keep the space finite: they are printed with the result.
//!
//! All bounds at once (`Cfg::full`) do not fit one search, so six `search_*` tests split them.
//! Each has every rule and the features one group of invariants needs. Common to all: M1 has
//! two process slots (interchangeable, stored in sorted order: symmetry reduction) and M2 one;
//! a folder holds 6 entries; 4 requests can be in flight; C1e's end-read and ledger write are
//! two steps; at most two key generations. A violation reached only after a lost key file
//! ("Not promised" 2) is listed apart. States, transitions and seconds of one run (release
//! profile of the test command, one thread) - each search is complete, none hits the cap:
//!
//! | Search | Bounds | States | Transitions | Time |
//! |---|---|---|---|---|
//! | 1 keys and deletion | 2 generations, 3 replies, 1 event, rules 1, damage 2 (folders lost/kept/put back, key files put back), deaths, C2 runs 2, runs 6, one machine | 1,228,960 | 4,752,619 | 14 s |
//! | 2 a second machine | 2 generations, 2 replies, 1 event, W1+W2, rules 1..2, M2 runs every program, 1 copy of M1's home, C2 runs 1, runs 5 | 1,935,640 | 10,086,918 | 27 s |
//! | 3 counting | 1 generation, 2 replies, 3 events (fixed order per copy), W1+W2 joined, rules 1..2, over above 4 tokens, C2 runs 3, runs 6, one machine | 2,185,609 | 10,928,357 | 34 s |
//! | 4 counting with folder damage | 1 generation, 2 replies, 2 events, rules 1..2, over above 3 tokens, damage 2 on folders, C2 runs 2, runs 5, one machine | 1,035,298 | 5,554,016 | 16 s |
//! | 5 two machines counting | 1 generation, 2 replies, 2 events, rules 1..2, M2 only reads and sends, 1 copy of M1's home, C2 runs 2, runs 5 | 985,832 | 4,827,164 | 15 s |
//! | 6 a lost key file | 2 generations, 2 replies, 1 event, rules 1, 1 damage step (a key file lost), C2 runs 1, runs 6, one machine | 131,054 | 460,028 | 1.4 s |
//! | GitHub rows H3-H6 | 1 machine, 2 processes, 5 runs, 2 generations, 2 codes, 1 old key file put back, 2 requests in flight | 620,031 | 3,129,630 | 6 s |
//!
//! The seven exhaustive searches are `#[ignore]`d: a default `cargo test` runs only the planted
//! tests. Run the searches (about two minutes, under 1 GB) with
//! `CARGO_PROFILE_TEST_OPT_LEVEL=2 cargo test -p c3-core --test votes_model -- --ignored --nocapture`
//! whenever the tables of `votes-b.md` change.
//!
//! The GitHub rows H3-H6 are explored in a second, smaller search (`mod github`).
//! The `planted_*` tests plant a known bug into a copy of the rules and require the explorer
//! to find it: a model that cannot fail proves nothing.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

// ------------------------------------------------------------------ bounds and encodings

/// Array size for key generations; `Cfg::gens` says how many are used.
const MAX_GENS: usize = 3;
/// Entries of one machine's message area (all voters' folders together). The C2 budget bounds
/// how many distinct messages a trace makes, so few entries suffice; overflow panics.
const CAP: usize = 6;
/// Case messages the hub accepted (ghost of I1), all voters together.
const ACC_CAP: usize = 6;
/// Requests that a run gave up on and that may still reach the hub later.
const NET_CAP: usize = 4;
/// The search stops with a panic beyond this many states (time and memory of one test).
const STATE_CAP: usize = 5_000_000;

/// Folder entry flag: the file is `<name>.ok` (else it is the queued `<name>`).
const OK: u16 = 0x100;
/// Request flag: a `forget`, the low bits are the generation (else the request is a case
/// message, the value its id).
const FORGET: u16 = 0x200;

/// Token bits of a copy of the records: replies r1..r3 (bits 0-2), events e1..e3 (bits 3-5).
const REPLY_BITS: u8 = 0b00_0111;
const EVENT_BITS: u8 = 0b11_1000;
const E2: u8 = 1 << 4;
const E3: u8 = 1 << 5;

// Process programs.
const IDLE: u8 = 0;
const CONSULT: u8 = 1;
const READ: u8 = 2;
const SEND: u8 = 3;
const FORGET_P: u8 = 4;

// Program counters (sub-steps). One sub-step is one model step.
/// C1, state none: `make`.
const PC_MAKE: u8 = 0;
/// C1e: the consultation ends; read the key state THEN and decide the mark.
const PC_END_CHECK: u8 = 1;
/// C1e/C1x: write the reply (ledger entry) with the decided mark.
const PC_END_WRITE: u8 = 2;
// (3: C2 reads the copy and 5: C3 POSTs - both are folded into the run's start step.)
/// C2: write `<name>` unless `<name>` or `<name>.ok` is there.
const PC_WRITE: u8 = 4;
/// C3: wait for the answer.
const PC_WAIT: u8 = 6;
/// C7: `410` for key j: read the key state now.
const PC_C7: u8 = 7;
/// C4 / C7: `retire(k)`.
const PC_RETIRE: u8 = 8;
/// C5: POST `forget` signed by k.
const PC5_POST: u8 = 9;
/// C5: wait for the answer.
const PC5_WAIT: u8 = 10;
/// C5 after `200`: `drop(k)`, first half: take the lock, check that `arena.key.retiring`
/// holds k, remove `arena-msg/<k>`.
const PC5_DROP1: u8 = 11;
/// `drop(k)`, second half: remove `arena.key.retiring`, release the lock.
const PC5_DROP2: u8 = 12;

// Process flags.
const F_ALLOWED: u8 = 1;
/// The run started after this machine renamed the key it read to retiring, and no key file
/// was put back on this machine since (G6: "on the machine where the deletion was asked, and
/// while its key files are as C3 left them").
const F_AFTER_LIVE: u8 = 2;
/// The run is a C4 command (`c3 arena --forget` / `c3 forget-me`).
const F_C4: u8 = 32;

// Answers a process can hold.
const ANS_NONE: u8 = 0;
const ANS_ACK: u8 = 1;
const ANS_RETIRED: u8 = 2;
const ANS_FORGOT: u8 = 3;

// Hub: voter status, case tag, case C.
const UNKNOWN: u8 = 0;
const LIVE: u8 = 1;
const RETIRED: u8 = 2;
const ABSENT: u8 = 0;
const PRESENT: u8 = 1;
const OVER: u8 = 2;
const NOTHING: u8 = 0;
const DISPUTED: u8 = 1;
// one(outcome code) is 2 + code.

// Invariants (indices into the found-table).
const I1: usize = 0;
const I2: usize = 1;
const I3: usize = 2;
const I4: usize = 3;
const I5: usize = 4;
const I6: usize = 5;
const I6L: usize = 6;
const I7: usize = 7;
const I8: usize = 8;
const I9: usize = 9;
const I10: usize = 10;
const G5: usize = 11;
const NINV: usize = 12;
const INV_NAMES: [&str; NINV] = [
    "I1 (G3): the hub's stored state differs from the order-free function of the accepted set",
    "I2 (G6): a retired voter became live, or something is stored under a retired voter",
    "I3 (G3/G4/G5): a counted outcome is not the outcome of exactly the evidence U at rules V",
    "I4 (G1): a message with players for a case not whole under its key, a snapshot of a case not mine/contested/decided, or a key/mark/message made by a run not allowed",
    "I5 (G6): something stored under g after a forget of g was answered, or a case counts on replies marked under another key",
    "I6 (G6): on the machine that renamed the key to retiring, with its key files as C3 left them, a run that started after that made or sent a case message with that key",
    "I6L (G6, row C7): a case message signed with a key whose deletion was asked (on another machine, or from a key file put back) has no continuation in which the hub refuses it and C7 retires that key file",
    "I7 (G7): local damage changed the hub, or a violation of I1-I5 needs local damage",
    "I8 (G6): a `forget` not signed with the key read from `arena.key.retiring` then, a retiring file holding a key that neither the user's command (C4) nor the hub's `410` retired, or a voter the hub accepted a message from retired by another `forget`",
    "I9 (G6, C1e): a reply carries mark(k) that was not decided on an end-read that saw active(k), with k the key remembered at the start",
    "I10 (G6 'C3 keeps the key until the hub answered'): a key file was removed by C3 before the hub retired that key",
    "G5 (convergence): after the closing sequence the hub's state of the case is not the outcome of the joined copy",
];

// ------------------------------------------------------------------ configuration

/// Bugs planted into a copy of the rules, for the self-test of the explorer.
#[derive(Clone, Copy, Default)]
struct Bugs {
    /// H1 merges a case message of a retired voter instead of answering `410 retired`.
    hub_ignores_retired: bool,
    /// The merge keeps the first message of a case and ignores later ones (no union rule).
    merge_keeps_first: bool,
    /// C2 gives players to a case that is not whole under the key.
    c2_players_not_whole: bool,
    /// Row C7 as an earlier text had it: on `410` read the key state NOW; `active(x)`: rename whatever
    /// `arena.key` holds to retiring, then C5; `retiring(x)`: C5.
    old_c7: bool,
    /// C1e marks under whatever key is active at the end-read, without comparing it with the
    /// key remembered at the start.
    c1e_ignores_remembered: bool,
    /// C7 does nothing on `410`, whatever the key state.
    c7_ignores_410: bool,
}

#[derive(Clone, Copy)]
struct Cfg {
    /// Key generations that can be made (g1..).
    gens: u8,
    /// Replies of the case that can be made (2 or 3).
    replies: u8,
    /// History events that can be appended (e1..e_n, n at most 3).
    events: u8,
    /// Each copy appends its events in a fixed order (W1: e1, e2, e3; W2: e1, e3, e2 - with
    /// two events W2: e2, e1), so the copies can still disagree ({e1,e2} against {e1,e3}).
    /// Off: any missing event may be appended to any copy.
    event_order: bool,
    /// The second copy W2 of the records exists (M2 reads it; joins need it).
    w2: bool,
    /// The highest rules number a build has (1 or 2).
    rules: u8,
    /// A snapshot with more tokens than this is `over` (the text's 1024, shrunk to the model).
    over_bound: u8,
    /// Local damage steps per trace (folder lost, a copy kept, a copy put back, key lost).
    damage: u8,
    /// Damage kinds: message folders (lost, put back), key files put back, key files lost.
    dmg_folder: bool,
    dmg_key: bool,
    dmg_lose: bool,
    /// M2 runs every program; off: M2 only reads (C2) and sends (C3).
    m2_full: bool,
    /// Restore history depth 1: a copy of a machine's home is kept at most once, and keeping
    /// it is not a damage step (only emptying and putting back are). Off: every copy kept
    /// is a damage step and a later copy replaces it.
    keep_once: bool,
    /// C2 runs per trace (the closing sequence of G5 does not count).
    reads: u8,
    /// Runs of `c3` (any program, any machine) that may start per trace.
    runs: u8,
    /// Copies of M1's telemetry home to M2 per trace.
    copies: u8,
    /// The second machine M2 (one process slot) exists.
    m2: bool,
    /// A request still in flight may be applied by the hub more than once.
    orphan_dup: bool,
    /// The hub may apply a waiting run's request again (a retry whose first answer was lost).
    dup_apply: bool,
    /// A process may be killed between two sub-steps.
    deaths: bool,
    /// C1e reads the key state and writes the ledger entry in ONE step. The text gives no
    /// lock for it (the key lock covers the key files alone), so the default is two steps.
    c1e_atomic: bool,
    /// Check convergence (G5) from every reachable state.
    convergence: bool,
    /// Stop the search as soon as this invariant is violated (planted-bug tests).
    stop_on: Option<usize>,
    bugs: Bugs,
}

impl Cfg {
    /// The bounds section 8 asks for, all at once. Too large to search in one test (with 8
    /// runs per trace it passes 5 million states before BFS depth 13); the searches below
    /// split it, each with every rule and only the features one group of invariants needs.
    fn full() -> Self {
        Cfg {
            gens: 2,
            replies: 3,
            events: 3,
            event_order: false,
            w2: true,
            rules: 2,
            over_bound: 5,
            damage: 2,
            dmg_folder: true,
            dmg_key: true,
            dmg_lose: true,
            keep_once: false,
            m2_full: true,
            reads: 3,
            runs: 8,
            copies: 1,
            m2: true,
            // Covered without them: a run that gives up leaves its request in flight and the
            // file stays queued, so the next sender POSTs the same message again.
            orphan_dup: false,
            dup_apply: false,
            deaths: true,
            c1e_atomic: false,
            convergence: true,
            stop_on: None,
            bugs: Bugs::default(),
        }
    }

    /// Search 1, keys and deletion on one machine: two generations, two processes, `forget`
    /// at any point, C7, the lock, deaths, message folders lost or put back, key files put
    /// back. Records small: one copy, one event, rules 1.
    fn keys() -> Self {
        Cfg {
            events: 1,
            w2: false,
            rules: 1,
            reads: 2,
            dmg_lose: false,
            m2: false,
            copies: 0,
            runs: 6,
            ..Cfg::full()
        }
    }

    /// Search 2, a second machine with a copy of the key (and of the message folder): two
    /// generations, `forget` on either machine, M2 reads its copy W2 (joined from W1). Two
    /// replies (rules 2 counts them, rules 1 does not), one C2 run: both machines reading and
    /// sending is search 5.
    fn second_machine() -> Self {
        Cfg {
            replies: 2,
            events: 1,
            reads: 1,
            damage: 0,
            deaths: false,
            runs: 5,
            ..Cfg::full()
        }
    }

    /// Search 3, counting: two replies, three events, two copies that are joined, two rules
    /// numbers, three C2 runs, `forget` at any point; one machine, one generation, no damage.
    /// With two replies, "over" needs a bound of 4 tokens.
    fn counting() -> Self {
        Cfg {
            gens: 1,
            replies: 2,
            over_bound: 4,
            event_order: true,
            damage: 0,
            m2: false,
            copies: 0,
            deaths: false,
            runs: 6,
            ..Cfg::full()
        }
    }

    /// Search 4, counting with folder damage: a folder emptied, kept and put back (two damage
    /// steps); two replies, two events, two copies, two rules numbers, two C2 runs; one
    /// machine, one generation. "Over" needs a bound of 3 tokens here.
    fn counting_damage() -> Self {
        Cfg {
            gens: 1,
            replies: 2,
            events: 2,
            over_bound: 3,
            event_order: true,
            dmg_key: false,
            dmg_lose: false,
            reads: 2,
            m2: false,
            copies: 0,
            deaths: false,
            runs: 5,
            ..Cfg::full()
        }
    }

    /// Search 5, two machines counting: M2 reads its own copy W2 and sends under the copied
    /// key (it runs nothing else here; search 2 has M2's other programs); one generation, two
    /// replies, two events, two rules numbers.
    fn machines() -> Self {
        Cfg {
            gens: 1,
            replies: 2,
            events: 2,
            event_order: true,
            damage: 0,
            deaths: false,
            m2_full: false,
            reads: 2,
            runs: 5,
            ..Cfg::full()
        }
    }

    /// Search 6, a lost key file ("Not promised" 2): only safety is required afterwards.
    fn key_lost() -> Self {
        Cfg {
            replies: 2,
            events: 1,
            w2: false,
            rules: 1,
            reads: 1,
            damage: 1,
            dmg_folder: false,
            dmg_key: false,
            m2: false,
            copies: 0,
            deaths: false,
            runs: 6,
            ..Cfg::full()
        }
    }

    /// A smaller space for the planted-bug tests.
    fn small(stop_on: usize, bugs: Bugs) -> Self {
        Cfg {
            gens: 2,
            replies: 2,
            events: 1,
            event_order: false,
            w2: false,
            rules: 2,
            over_bound: 5,
            damage: 0,
            dmg_folder: false,
            dmg_key: false,
            dmg_lose: false,
            keep_once: false,
            m2_full: true,
            reads: 2,
            runs: 255,
            copies: 0,
            m2: false,
            orphan_dup: false,
            dup_apply: false,
            deaths: false,
            c1e_atomic: true,
            convergence: false,
            stop_on: Some(stop_on),
            bugs,
        }
    }

    fn describe(&self) -> String {
        format!(
            "key generations {}, replies {}, events {} (fixed order per copy {}), second copy W2 {}, \
             rules numbers 1..={}, \
             over when more than {} tokens, damage steps {} (folders {}, key put back {}, key lost {}, \
             one kept copy that is no damage step {}), C2 runs {}, runs {}, \
             home copies to M2 {}, second machine {} (every program {}), orphan requests applied twice {}, \
             waiting requests applied twice {}, process deaths {}, C1e in one step {}, convergence {}; \
             M1 has 2 process slots, M2 has 1; folder capacity {}, orphan requests {}",
            self.gens,
            self.replies,
            self.events,
            self.event_order,
            self.w2,
            self.rules,
            self.over_bound,
            self.damage,
            self.dmg_folder,
            self.dmg_key,
            self.dmg_lose,
            self.keep_once,
            self.reads,
            self.runs,
            self.copies,
            self.m2,
            self.m2_full,
            self.orphan_dup,
            self.dup_apply,
            self.deaths,
            self.c1e_atomic,
            self.convergence,
            CAP,
            NET_CAP
        )
    }
}

// ------------------------------------------------------------------ the outcome function

/// The payload of a message, packed: bits 0-5 the tokens `seen`, bit 6 rules number 2
/// (clear = rules 1), bit 7 `over`, bits 8-12 the outcome code. An `over` message holds no
/// tokens (section 1).
fn payload(seen: u8, rules: u8, over: bool, code: u8) -> u16 {
    u16::from(seen) | (u16::from(rules == 2) << 6) | (u16::from(over) << 7) | (u16::from(code) << 8)
}
fn p_seen(p: u16) -> u8 {
    (p & 0x3f) as u8
}
fn p_rules(p: u16) -> u8 {
    if p & 0x40 != 0 {
        2
    } else {
        1
    }
}
fn p_over(p: u16) -> bool {
    p & 0x80 != 0
}
fn p_code(p: u16) -> u8 {
    (p >> 8) as u8
}

/// Reply ri is by model A, B, C (all different, so any two replies make the case contested).
/// Rules number 1 lists models A and C; rules number 2 lists A, B and C.
fn listed(rules: u8, reply: usize) -> bool {
    rules == 2 || reply != 1
}

/// The fixed outcome function of the model, a pure function of (evidence, rules number, the
/// key whose marks are read). `None`: no snapshot at all (the case is not mine, not contested
/// or not decided under that key). Outcome codes: 0 = Empty; else 1 + 8*variant + players,
/// variant A after a decision (e1), B after a further decision (e2), Empty again after e3;
/// players = the listed models among the replies, at least two needed for a duel.
/// Every event counts as a coordinator's event, so "decided" = at least one event.
fn evidence_outcome(
    seen: u8,
    rules: u8,
    g: u8,
    marks: &[u8; 3],
    over_bound: u8,
    players_if_not_whole: bool,
) -> Option<u16> {
    let r = seen & REPLY_BITS;
    let e = seen & EVENT_BITS;
    let has = |i: usize| (r >> i) & 1 == 1;
    let marked = |i: usize| marks[i] == 2 + g;
    let mine = (0..3).any(|i| has(i) && marked(i));
    let contested = r.count_ones() >= 2;
    let decided = e != 0;
    if !(mine && contested && decided) {
        return None;
    }
    if seen.count_ones() > u32::from(over_bound) {
        return Some(payload(0, rules, true, 0));
    }
    let whole = (0..3).all(|i| !has(i) || marked(i));
    let mut code = 0u8;
    if whole || players_if_not_whole {
        let players = (0..3)
            .filter(|&i| has(i) && listed(rules, i))
            .fold(0u8, |a, i| a | (1 << i));
        if players.count_ones() >= 2 && e & E3 == 0 {
            code = 1 + if e & E2 != 0 { 8 } else { 0 } + players;
        }
    }
    Some(payload(seen, rules, false, code))
}

// ------------------------------------------------------------------ messages

/// Interns (generation, payload) to an id 1..=255; the id is the message's name.
#[derive(Default)]
struct Interner {
    list: Vec<(u8, u16)>,
    map: HashMap<(u8, u16), u16>,
}

impl Interner {
    fn id(&mut self, g: u8, p: u16) -> u16 {
        if let Some(&id) = self.map.get(&(g, p)) {
            return id;
        }
        self.list.push((g, p));
        let id = self.list.len() as u16;
        assert!(
            id < 256,
            "bound: more than 255 distinct messages; widen the id space"
        );
        self.map.insert((g, p), id);
        id
    }
    fn get(&self, id: u16) -> (u8, u16) {
        self.list[(id & 0xff) as usize - 1]
    }
}

// ------------------------------------------------------------------ the state

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
struct Proc {
    prog: u8,
    flags: u8,
    /// The key state the run read at its start (see `key_view`); for a consultation the key
    /// it remembers (1 + g, or 0 = nothing).
    key: u8,
    rules: u8,
    pc: u8,
    ans: u8,
    msg: u16,
    req: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Hub {
    status: u8,
    tag: u8,
    u: u8,
    v: u8,
    c: u8,
}

/// One machine's telemetry home: `arena.key` (act), `arena.key.retiring` (ret), each 0 or
/// 1 + generation, and the message area `arena-msg/<voter>/<name>[.ok]` of every voter.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Home {
    act: u8,
    ret: u8,
    folder: [u16; CAP],
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct State {
    /// Per reply: 0 not made, 1 made without a mark, 2 + g marked under generation g.
    marks: [u8; 3],
    /// Copies W1 (read by M1) and W2 (read by M2) of the records: token bits.
    copy: [u8; 2],
    next_gen: u8,
    home: [Home; 2],
    /// An earlier copy of each machine's telemetry home, to be put back.
    backup: [Option<Home>; 2],
    /// Requests in flight that no run waits for any more.
    net: [u16; NET_CAP],
    hub: [Hub; MAX_GENS],
    /// Ghost: the case messages the hub accepted (H1 with 200), by id, sorted.
    accepted: [u16; ACC_CAP],
    /// Ghost: the hub applied a `forget` of this generation (bit g).
    forgot: u8,
    /// Slots 0 and 1 run on M1, slot 2 on M2.
    procs: [Proc; 3],
    dmg: u8,
    reads: u8,
    runs: u8,
    copies: u8,
    /// Ghost: a key was lost or overwritten ("Not promised" 2): only safety is required.
    np2: bool,
    /// Ghost: machine m renamed generation g to retiring (bit 4m+g); `live` is cleared when
    /// a copy of that key is put back as `arena.key` on m.
    ren_live: u8,
    ren_ever: u8,
    /// `arena.key.lock` per machine: 0 free, else 1 + the slot holding it (only `drop(k)`
    /// holds it across two model steps; `make` and `retire(k)` are one step each).
    lock: [u8; 2],
    /// Ghost (I8): a C4 command's `retire(g)` renamed g (bit g, any machine).
    c4_retired: u8,
    /// Ghost (I8): the hub answered `410 retired` to a request signed by g (bit g).
    hub410: u8,
}

impl State {
    fn initial(cfg: &Cfg) -> Self {
        State {
            marks: [0; 3],
            copy: [0; 2],
            next_gen: 0,
            home: [Home::default(); 2],
            backup: [None; 2],
            net: [0; NET_CAP],
            hub: [Hub::default(); MAX_GENS],
            accepted: [0; ACC_CAP],
            forgot: 0,
            procs: [Proc::default(); 3],
            dmg: cfg.damage,
            reads: cfg.reads,
            runs: cfg.runs,
            copies: cfg.copies,
            np2: false,
            ren_live: 0,
            ren_ever: 0,
            lock: [0; 2],
            c4_retired: 0,
            hub410: 0,
        }
    }
}

fn mach(p: usize) -> usize {
    if p < 2 {
        0
    } else {
        1
    }
}

fn ren_bit(m: usize, g: u8) -> u8 {
    1 << (m * 4 + g as usize)
}

/// Note (e): `arena.key.retiring` there - retiring, whatever else is there; else `arena.key`
/// there - active; else none. Encoded 0 none, 1 + g active(g), 0x10 | g retiring(g).
fn key_view(h: &Home) -> u8 {
    if h.ret != 0 {
        0x10 | (h.ret - 1)
    } else {
        h.act
    }
}
fn kv_active(v: u8) -> Option<u8> {
    if v != 0 && v < 0x10 {
        Some(v - 1)
    } else {
        None
    }
}
fn kv_retiring(v: u8) -> Option<u8> {
    if v >= 0x10 {
        Some(v & 0xf)
    } else {
        None
    }
}
fn kv_gen(v: u8) -> Option<u8> {
    kv_active(v).or_else(|| kv_retiring(v))
}

fn after_flags(s: &State, m: usize, g: u8) -> u8 {
    if s.ren_live & ren_bit(m, g) != 0 {
        F_AFTER_LIVE
    } else {
        0
    }
}

/// A violation of I6 when a run with these flags makes or sends a case message.
fn i6_bits(flags: u8) -> u32 {
    if flags & F_AFTER_LIVE != 0 {
        1 << I6
    } else {
        0
    }
}

/// `retire(k)`'s condition (section 4): `arena.key` holds k. A rename over an existing
/// `arena.key.retiring` is taken not to happen - both files exist only after a key file was
/// lost or replaced ("Not promised" 2).
fn retire_holds(h: &Home, k: u8) -> bool {
    h.act == k + 1 && h.ret == 0
}

/// What row C7 does on `410` to a request key j signed, given the key state read now:
/// 0 nothing, 1 `retire(j)` then C5, 2 C5.
fn c7_next(cfg: &Cfg, view: u8, j: u8) -> u8 {
    if cfg.bugs.c7_ignores_410 {
        return 0;
    }
    match (kv_active(view), kv_retiring(view)) {
        (Some(x), _) if x == j => 1,
        (_, Some(x)) if x == j => 2,
        _ => 0,
    }
}

/// I6L: a case message `id` signed on machine m with a key g whose deletion was asked (on any
/// machine), outside I6's scope. G6: the hub settles it - deleted with the rest, or refused -
/// and row C7 retires that key file. Checked as one reachable continuation, with the model's
/// own hub rules and row C7: the deletion that was asked reaches the hub (if it has not yet),
/// the message is delivered and refused with `410`, C7 runs on m. `true` = the continuation
/// exists (or nothing is promised: a lost key; the message cannot be sent from m, note (d)).
fn settles(cfg: &Cfg, it: &Interner, t: &State, m: usize, id: u16) -> bool {
    let g = it.get(id).0;
    let asked = (0..2).any(|mm| t.ren_ever & ren_bit(mm, g) != 0);
    if t.np2 || !asked || kv_active(key_view(&t.home[m])) != Some(g) {
        return true;
    }
    let mut u = t.clone();
    if u.hub[g as usize].status != RETIRED {
        let fg = FORGET | u16::from(g);
        let pending = u.home.iter().any(|h| h.ret == g + 1)
            || u.net.contains(&fg)
            || u.procs.iter().any(|p| p.req == fg);
        if !pending {
            return false;
        }
        hub_apply(cfg, it, &mut u, fg);
    }
    if hub_apply(cfg, it, &mut u, id).0 != ANS_RETIRED {
        return false;
    }
    let h = u.home[m];
    if c7_next(cfg, key_view(&h), g) == 1 && retire_holds(&h, g) {
        u.home[m].ret = h.act;
        u.home[m].act = 0;
    }
    kv_active(key_view(&u.home[m])) != Some(g)
}

// Small sorted sets in fixed arrays (0 = empty slot, kept at the end).
fn set_norm<const N: usize>(f: &mut [u16; N]) {
    f.sort_unstable_by_key(|&x| if x == 0 { u16::MAX } else { x });
}
fn set_insert<const N: usize>(f: &mut [u16; N], e: u16) -> bool {
    if f.contains(&e) {
        return true;
    }
    match f.iter().position(|&x| x == 0) {
        Some(i) => {
            f[i] = e;
            set_norm(f);
            true
        }
        None => false,
    }
}
fn set_remove<const N: usize>(f: &mut [u16; N], e: u16) {
    for x in f.iter_mut() {
        if *x == e {
            *x = 0;
        }
    }
    set_norm(f);
}
fn folder_insert(f: &mut [u16; CAP], e: u16) {
    assert!(
        set_insert(f, e),
        "bound: message folder capacity CAP={CAP} exceeded; raise CAP"
    );
}

// ------------------------------------------------------------------ the hub (section 6)

fn join_c(a: u8, b: u8) -> u8 {
    match (a, b) {
        (NOTHING, x) | (x, NOTHING) => x,
        (DISPUTED, _) | (_, DISPUTED) => DISPUTED,
        (x, y) if x == y => x,
        _ => DISPUTED,
    }
}

/// The merge rule, items 1-3, as written.
fn merge(cfg: &Cfg, h: &mut Hub, pl: u16) {
    if cfg.bugs.merge_keeps_first && h.tag != ABSENT {
        return;
    }
    let (u, v, c) = if h.tag == PRESENT {
        (h.u, h.v, h.c)
    } else {
        (0, 0, NOTHING)
    };
    let s = p_seen(pl);
    if h.tag == OVER || p_over(pl) || (u | s).count_ones() > u32::from(cfg.over_bound) {
        h.tag = OVER;
        h.u = 0;
        h.v = 0;
        h.c = NOTHING;
        return;
    }
    let n = p_rules(pl);
    let u2 = u | s;
    let v2 = v.max(n);
    let keep = if u2 == u && v2 == v { c } else { NOTHING };
    let add = if s == u2 && n == v2 {
        2 + p_code(pl)
    } else {
        NOTHING
    };
    h.tag = PRESENT;
    h.u = u2;
    h.v = v2;
    h.c = join_c(keep, add);
}

/// The case counts (merge item 3): `Some(outcome code)`.
fn counts(h: &Hub) -> Option<u8> {
    if h.tag == PRESENT && h.c >= 2 && h.c - 2 != 0 {
        Some(h.c - 2)
    } else {
        None
    }
}

fn state_word(h: &Hub) -> &'static str {
    match h.tag {
        OVER => "over",
        PRESENT => match h.c {
            NOTHING => "incomplete",
            DISPUTED => "disputed",
            c if c - 2 == 0 => "empty",
            _ => "counts",
        },
        _ => "nothing stored",
    }
}

fn clear_accepted(it: &Interner, acc: &mut [u16; ACC_CAP], g: u8) {
    for x in acc.iter_mut() {
        if *x != 0 && it.get(*x).0 == g {
            *x = 0;
        }
    }
    set_norm(acc);
}

/// The accepted messages of generation g, as (id, payload).
fn accepted_of(it: &Interner, acc: &[u16; ACC_CAP], g: u8) -> Vec<(u16, u16)> {
    acc.iter()
        .filter(|&&x| x != 0 && it.get(x).0 == g)
        .map(|&x| (x, it.get(x).1))
        .collect()
}

/// H1 (case message) and H2 (`forget`), each one step that nothing interleaves with.
/// Returns the answer and transitional violations.
fn hub_apply(cfg: &Cfg, it: &Interner, t: &mut State, req: u16) -> (u8, u32) {
    if req & FORGET != 0 {
        let g = (req & 0xf) as u8;
        let authorised = (t.c4_retired | t.hub410) & (1 << g) != 0;
        let h = &mut t.hub[g as usize];
        // I8, second half: a voter the hub accepted a message from becomes retired only by a
        // `forget` signed with a key a C4 retired or the hub called retired.
        let viol = if h.status == LIVE && !authorised {
            1 << I8
        } else {
            0
        };
        // H2: unknown -> retired; live -> deletes its cases, account and code, retired;
        // retired -> 200.
        h.status = RETIRED;
        h.tag = ABSENT;
        h.u = 0;
        h.v = 0;
        h.c = NOTHING;
        clear_accepted(it, &mut t.accepted, g);
        t.forgot |= 1 << g;
        return (ANS_FORGOT, viol);
    }
    let (g, pl) = it.get(req);
    let h = &mut t.hub[g as usize];
    let before = h.status;
    if before == RETIRED && !cfg.bugs.hub_ignores_retired {
        t.hub410 |= 1 << g;
        return (ANS_RETIRED, 0);
    }
    if before == UNKNOWN {
        h.status = LIVE;
    }
    merge(cfg, h, pl);
    let after = h.status;
    assert!(
        set_insert(&mut t.accepted, req),
        "bound: more than {ACC_CAP} accepted messages; raise ACC_CAP"
    );
    let viol = if before == RETIRED && after != RETIRED {
        1 << I2
    } else {
        0
    };
    (ANS_ACK, viol)
}

/// The oracle of I1: the hub's state of one case as a direct, order-free function of the SET
/// of accepted messages (G3 plus the merge's `over` item), computed without the merge.
fn oracle(cfg: &Cfg, it: &Interner, acc: &[u16; ACC_CAP], g: u8) -> (u8, u8, u8, u8) {
    let set = accepted_of(it, acc, g);
    let any = !set.is_empty();
    let mut over = false;
    let mut u = 0u8;
    let mut v = 0u8;
    for &(_, pl) in &set {
        if p_over(pl) {
            over = true;
        } else {
            u |= p_seen(pl);
            v = v.max(p_rules(pl));
        }
    }
    if !any {
        return (ABSENT, 0, 0, NOTHING);
    }
    if over || u.count_ones() > u32::from(cfg.over_bound) {
        return (OVER, 0, 0, NOTHING);
    }
    let mut outcomes: Vec<u8> = Vec::new();
    for &(_, pl) in &set {
        if !p_over(pl) && p_seen(pl) == u && p_rules(pl) == v && !outcomes.contains(&p_code(pl)) {
            outcomes.push(p_code(pl));
        }
    }
    let c = match outcomes.len() {
        0 => NOTHING,
        1 => 2 + outcomes[0],
        _ => DISPUTED,
    };
    (PRESENT, u, v, c)
}

// ------------------------------------------------------------------ steps (trace labels)

/// One model step, kept compact; `render` turns it into a human-readable label.
#[derive(Clone, Copy)]
enum Step {
    Init,
    Event {
        w: u8,
        e: u8,
    },
    Join {
        to: u8,
    },
    EmptyFolder {
        m: u8,
    },
    Backup {
        m: u8,
    },
    RestoreFolder {
        m: u8,
    },
    RestoreKey {
        m: u8,
        act: u8,
        ret: u8,
        both: bool,
    },
    LoseKey {
        m: u8,
    },
    CopyHome {
        act: u8,
        ret: u8,
    },
    Start {
        p: u8,
        prog: u8,
        allowed: bool,
        key: u8,
        rules: u8,
    },
    /// result: 0 made `made`, 1 a key file was there (did nothing), 2 lock held, 3 no
    /// generation left (bound).
    Make {
        p: u8,
        made: u8,
        result: u8,
        remembered: u8,
    },
    EndCheck {
        p: u8,
        mark: u8,
    },
    EndWrite {
        p: u8,
        i: u8,
        mark: u8,
    },
    StartRead {
        p: u8,
        key: u8,
        msg: u16,
    },
    StartSend {
        p: u8,
        key: u8,
        req: u16,
    },
    Unallowed {
        p: u8,
        i: u8,
    },
    WriteQueued {
        p: u8,
        msg: u16,
        written: bool,
    },
    /// req 0: C5 found no retiring file (nothing signed).
    Post {
        p: u8,
        req: u16,
    },
    Receive {
        p: u8,
        req: u16,
        ans: u8,
        renamed: bool,
    },
    Timeout {
        p: u8,
        req: u16,
        orphan: bool,
    },
    AnswerLost {
        p: u8,
        req: u16,
        ans: u8,
    },
    /// next: 0 nothing, 1 retire(j) then C5, 2 C5; for the earlier rule 3 = renamed `moved`.
    C7 {
        p: u8,
        j: u8,
        view: u8,
        next: u8,
        moved: u8,
    },
    /// result: 0 renamed, 1 condition false (did nothing) and a retiring file is there (C5),
    /// 2 lock held (command ends nonzero), 3 condition false and no retiring file (stops).
    Retire {
        p: u8,
        k: u8,
        result: u8,
    },
    /// result: 0 removed the folder (lock taken), 1 condition false, 2 lock held.
    Drop1 {
        p: u8,
        k: u8,
        result: u8,
    },
    Drop2 {
        p: u8,
        removed: u8,
    },
    Die {
        p: u8,
    },
    HubProc {
        p: u8,
        req: u16,
        ans: u8,
        state: u8,
    },
    HubOrphan {
        req: u16,
        keep: bool,
        ans: u8,
        state: u8,
    },
}

fn state_code(h: &Hub) -> u8 {
    match state_word(h) {
        "nothing stored" => 0,
        "incomplete" => 1,
        "disputed" => 2,
        "empty" => 3,
        "counts" => 4,
        _ => 5,
    }
}

// ------------------------------------------------------------------ C3 (section 5)

/// Machine m's bits of `ren_live` / `ren_ever`.
fn ren_mask(m: usize) -> u8 {
    0x0f << (m * 4)
}

/// An earlier copy of the key files is put back on machine m. "Not promised" 2: a
/// lost key is the active or the retiring key file gone, or replaced by something that is not
/// a key of C3; an OLD key file put back is not a lost key (the hub refuses it, row C7 ends it).
fn put_back_key(t: &mut State, m: usize, act: u8, ret: u8) {
    let cur = t.home[m];
    // The active key file gone, its key nowhere in the copy put back.
    if cur.act != 0 && act == 0 && ret != cur.act {
        t.np2 = true;
    }
    // The retiring key file gone or replaced (a put-back from before `retire(k)` included).
    if cur.ret != 0 && ret != cur.ret {
        t.np2 = true;
    }
    // AMBIGUOUS: the active key file replaced by an OLD key of C3 (k2 active now, the copy
    // holds k1) is read as "not a lost key", as the wording of "Not promised" 2 says - although
    // k2 then disappears from this machine and C3 can no longer delete what k2 sent.
    t.home[m].act = act;
    t.home[m].ret = ret;
    // G6's scope: this machine's key files are no longer as C3 left them.
    t.ren_live &= !ren_mask(m);
}

/// Records, local damage (section 4) and the second machine.
fn env_steps(cfg: &Cfg, s: &State, out: &mut Vec<(Step, State, u32)>) {
    let copies = if cfg.w2 { 2 } else { 1 };
    for w in 0..copies {
        let order: &[u8] = match (w, cfg.events) {
            (0, _) => &[0, 1, 2],
            (_, 2) => &[1, 0],
            _ => &[0, 2, 1],
        };
        for &e in order.iter().filter(|&&e| e < cfg.events) {
            let b = 1u8 << (3 + e);
            if s.copy[w] & b == 0 {
                let mut t = s.clone();
                t.copy[w] |= b;
                out.push((Step::Event { w: w as u8, e }, t, 0));
                if cfg.event_order {
                    break;
                }
            }
        }
        let u = s.copy[0] | s.copy[1];
        if s.copy[w] != u {
            let mut t = s.clone();
            t.copy[w] = u;
            out.push((Step::Join { to: w as u8 }, t, 0));
        }
    }
    let machines = if cfg.m2 { 2 } else { 1 };
    let first_damage = out.len();
    for m in 0..machines {
        let h = s.home[m];
        let mu = m as u8;
        // Keeping a copy once, as no damage step (restore history depth 1).
        if cfg.keep_once && s.backup[m].is_none() {
            let mut kept = h;
            if !cfg.dmg_key {
                kept.act = 0;
                kept.ret = 0;
            }
            let mut t = s.clone();
            t.backup[m] = Some(kept);
            out.push((Step::Backup { m: mu }, t, 0));
        }
        if s.dmg == 0 {
            continue;
        }
        if cfg.dmg_folder && h.folder[0] != 0 {
            let mut t = s.clone();
            t.dmg -= 1;
            t.home[m].folder = [0; CAP];
            out.push((Step::EmptyFolder { m: mu }, t, 0));
        }
        // The kept copy holds only what this search can put back.
        let mut kept = h;
        if !cfg.dmg_folder {
            kept.folder = [0; CAP];
        }
        if !cfg.dmg_key {
            kept.act = 0;
            kept.ret = 0;
        }
        if !cfg.keep_once && (cfg.dmg_folder || cfg.dmg_key) && s.backup[m] != Some(kept) {
            let mut t = s.clone();
            t.dmg -= 1;
            t.backup[m] = Some(kept);
            out.push((Step::Backup { m: mu }, t, 0));
        }
        if let Some(b) = s.backup[m] {
            if cfg.dmg_folder && b.folder != h.folder {
                let mut t = s.clone();
                t.dmg -= 1;
                t.home[m].folder = b.folder;
                out.push((Step::RestoreFolder { m: mu }, t, 0));
            }
            if cfg.dmg_key && (b.act, b.ret) != (h.act, h.ret) {
                for both in [false, true] {
                    if both && (!cfg.dmg_folder || b.folder == h.folder) {
                        continue;
                    }
                    let mut t = s.clone();
                    t.dmg -= 1;
                    put_back_key(&mut t, m, b.act, b.ret);
                    if both {
                        t.home[m].folder = b.folder;
                    }
                    let step = Step::RestoreKey {
                        m: mu,
                        act: b.act,
                        ret: b.ret,
                        both,
                    };
                    out.push((step, t, 0));
                }
            }
        }
        if cfg.dmg_lose && (h.act != 0 || h.ret != 0) {
            let mut t = s.clone();
            t.dmg -= 1;
            t.home[m].act = 0;
            t.home[m].ret = 0;
            t.np2 = true;
            t.ren_live &= !ren_mask(m);
            out.push((Step::LoseKey { m: mu }, t, 0));
        }
    }
    // I7, first half: local damage never changes the hub by itself.
    for (_, t, v) in out[first_damage..].iter_mut() {
        if t.hub != s.hub || t.accepted != s.accepted || t.forgot != s.forgot {
            *v |= 1 << I7;
        }
    }
    let h1 = s.home[1];
    let h0 = s.home[0];
    if cfg.m2 && s.copies > 0 && h1.act == 0 && h1.ret == 0 && (h0.act | h0.ret) != 0 {
        // M2 gets a copy of M1's telemetry home: the key file(s) and the message folders.
        let mut t = s.clone();
        t.copies -= 1;
        t.home[1] = h0;
        // M2's key files are not as C3 left them (G6's scope).
        t.ren_live &= !ren_mask(1);
        out.push((
            Step::CopyHome {
                act: h0.act,
                ret: h0.ret,
            },
            t,
            0,
        ));
    }
}

/// C1e/C1x: write the reply (a ledger entry) with the decided mark into the machine's copy.
/// `end_view` is the key state the end-read of C1e saw (ghost for I9).
fn write_reply(cfg: &Cfg, s: &State, p: usize, mark: u8, end_view: u8) -> (Step, State, u32) {
    let pr = s.procs[p];
    let m = mach(p);
    let mut t = s.clone();
    t.procs[p] = Proc::default();
    let mut v = 0;
    let i = (0..cfg.replies as usize).find(|&i| s.marks[i] == 0);
    let Some(i) = i else {
        return (
            Step::EndWrite {
                p: p as u8,
                i: 0xff,
                mark,
            },
            t,
            0,
        );
    };
    t.marks[i] = mark;
    t.copy[m] |= 1 << i;
    if mark >= 2 {
        let g = mark - 2;
        if pr.flags & F_ALLOWED == 0 {
            v |= 1 << I4;
        }
        // I9: mark(g) only if the end-read saw active(g) and g is the key the run
        // remembered at its start. A `retire` between the end-read and this write is allowed.
        if end_view != g + 1 || pr.key != g + 1 {
            v |= 1 << I9;
        }
    }
    (
        Step::EndWrite {
            p: p as u8,
            i: i as u8,
            mark,
        },
        t,
        v,
    )
}

fn proc_steps(
    cfg: &Cfg,
    it: &mut Interner,
    s: &State,
    p: usize,
    out: &mut Vec<(Step, State, u32)>,
) {
    if s.procs[p].prog == IDLE {
        if s.runs == 0 {
            return;
        }
        let first_start = out.len();
        start_steps(cfg, it, s, p, out);
        // Every run that starts uses one of the trace's runs.
        for (_, t, _) in out[first_start..].iter_mut() {
            t.runs -= 1;
        }
        return;
    }
    busy_steps(cfg, it, s, p, out);
}

/// A run starts in an idle slot: it reads the key state (note (e)) and its program begins.
fn start_steps(
    cfg: &Cfg,
    it: &mut Interner,
    s: &State,
    p: usize,
    out: &mut Vec<(Step, State, u32)>,
) {
    let m = mach(p);
    let pu = p as u8;
    let h = s.home[m];
    // With `m2_full` off, M2 only reads (C2) and sends (C3).
    let all = m == 0 || cfg.m2_full;
    {
        let v = key_view(&h);
        let fl = kv_gen(v).map_or(0, |g| after_flags(s, m, g));
        if all && (0..cfg.replies as usize).any(|i| s.marks[i] == 0) {
            // C1: an allowed run starts a consultation. none: `make` next; active(k):
            // remember k; retiring: remember nothing.
            let mut t = s.clone();
            let (key, pc) = match (v, kv_active(v)) {
                (0, _) => (0, PC_MAKE),
                (_, Some(g)) => (g + 1, PC_END_CHECK),
                _ => (0, PC_END_CHECK),
            };
            t.procs[p] = Proc {
                prog: CONSULT,
                flags: F_ALLOWED,
                key,
                pc,
                ..Proc::default()
            };
            let step = Step::Start {
                p: pu,
                prog: CONSULT,
                allowed: true,
                key: v,
                rules: 0,
            };
            out.push((step, t, 0));
            // C1x: a consultation in a run that is not allowed: nothing, no mark. It touches
            // no key, so its start and end are one step.
            let mut t = s.clone();
            t.procs[p] = Proc {
                prog: CONSULT,
                pc: PC_END_WRITE,
                msg: 1,
                ..Proc::default()
            };
            let (step, t, v) = write_reply(cfg, &t, p, 1, 0);
            if let Step::EndWrite { i, .. } = step {
                out.push((Step::Unallowed { p: pu, i }, t, v));
            }
        }
        if let Some(g) = kv_active(v) {
            // C2: an allowed run reads the key state and the task and makes the snapshot (one
            // step; the queued file is written in a later step). No snapshot: nothing happens.
            if s.reads > 0 {
                for rules in 1..=cfg.rules {
                    let snap = evidence_outcome(
                        s.copy[m],
                        rules,
                        g,
                        &s.marks,
                        cfg.over_bound,
                        cfg.bugs.c2_players_not_whole,
                    );
                    let Some(pl) = snap else { continue };
                    let id = it.id(g, pl);
                    let mut t = s.clone();
                    t.reads -= 1;
                    t.procs[p] = Proc {
                        prog: READ,
                        flags: fl | F_ALLOWED,
                        key: v,
                        rules,
                        pc: PC_WRITE,
                        msg: id,
                        ..Proc::default()
                    };
                    out.push((
                        Step::StartRead {
                            p: pu,
                            key: v,
                            msg: id,
                        },
                        t,
                        0,
                    ));
                }
            }
            // C3: an allowed sender reads the key state and POSTs a due message (one step).
            for &e in h.folder.iter() {
                if e == 0 || e & OK != 0 || it.get(e).0 != g {
                    continue;
                }
                let mut t = s.clone();
                t.procs[p] = Proc {
                    prog: SEND,
                    flags: fl | F_ALLOWED,
                    key: v,
                    pc: PC_WAIT,
                    msg: e,
                    req: e,
                    ..Proc::default()
                };
                let mut bits = i6_bits(fl);
                if !settles(cfg, it, &t, m, e) {
                    bits |= 1 << I6L;
                }
                out.push((
                    Step::StartSend {
                        p: pu,
                        key: v,
                        req: e,
                    },
                    t,
                    bits,
                ));
            }
            // C4, active(k): `retire(k)`, then C5.
            if !all {
                return;
            }
            let mut t = s.clone();
            t.procs[p] = Proc {
                prog: FORGET_P,
                flags: fl | F_C4,
                key: v,
                pc: PC_RETIRE,
                ..Proc::default()
            };
            let step = Step::Start {
                p: pu,
                prog: FORGET_P,
                allowed: false,
                key: v,
                rules: 0,
            };
            out.push((step, t, 0));
        } else if all && kv_retiring(v).is_some() {
            // C4 or an allowed sender (C3), retiring(k): C5. Both are the same program here.
            let mut t = s.clone();
            t.procs[p] = Proc {
                prog: FORGET_P,
                flags: fl | F_C4,
                key: v,
                pc: PC5_POST,
                ..Proc::default()
            };
            let step = Step::Start {
                p: pu,
                prog: FORGET_P,
                allowed: false,
                key: v,
                rules: 0,
            };
            out.push((step, t, 0));
        }
        // C4 in state none: "no key here" - nothing to model.
    }
}

/// The next sub-step of a run that has started.
fn busy_steps(
    cfg: &Cfg,
    it: &mut Interner,
    s: &State,
    p: usize,
    out: &mut Vec<(Step, State, u32)>,
) {
    let pr = s.procs[p];
    let m = mach(p);
    let pu = p as u8;
    let h = s.home[m];
    // A run may be killed between two sub-steps (its lock goes with it). Modelled where it
    // leaves something behind: after `retire` before the `forget` is sent, and between the two
    // halves of `drop`. While a run waits for an answer, the timeout covers it; elsewhere a
    // death equals a run that never started.
    if cfg.deaths && (pr.pc == PC5_POST || pr.pc == PC5_DROP2) {
        let mut t = s.clone();
        t.procs[p] = Proc::default();
        if t.lock[m] == pu + 1 {
            t.lock[m] = 0;
        }
        out.push((Step::Die { p: pu }, t, 0));
    }

    match pr.pc {
        PC_MAKE => {
            let mut t = s.clone();
            let mut made = 0;
            let result = if s.lock[m] != 0 {
                2
            } else if h.act != 0 || h.ret != 0 {
                1
            } else if s.next_gen < cfg.gens {
                let g = s.next_gen;
                t.next_gen += 1;
                t.home[m].act = g + 1;
                made = g + 1;
                0
            } else {
                3
            };
            // `make` "answers with the active key there is afterwards, if any"; C1 remembers
            // that (also when `make` did nothing: a key file appeared, or the lock was held).
            let remembered = kv_active(key_view(&t.home[m])).map_or(0, |g| g + 1);
            t.procs[p].key = remembered;
            t.procs[p].pc = PC_END_CHECK;
            let v = if pr.flags & F_ALLOWED == 0 {
                1 << I4
            } else {
                0
            };
            out.push((
                Step::Make {
                    p: pu,
                    made,
                    result,
                    remembered,
                },
                t,
                v,
            ));
        }
        PC_END_CHECK => {
            // C1e: the state is read once, THEN; the remembered key is the active key: mark(k).
            let view = key_view(&h);
            let mark = match kv_active(view) {
                Some(g)
                    if (pr.key == g + 1 || cfg.bugs.c1e_ignores_remembered)
                        && pr.flags & F_ALLOWED != 0 =>
                {
                    2 + g
                }
                _ => 1,
            };
            if cfg.c1e_atomic {
                out.push(write_reply(cfg, s, p, mark, view));
            } else {
                // The read and the ledger write are two steps (no lock covers them; C1e: "a
                // deletion asked after that read leaves the mark, and the reply never counts").
                // The view is kept only with a mark (ghost for I9; no extra states otherwise).
                let mut t = s.clone();
                t.procs[p].msg = u16::from(mark);
                t.procs[p].req = if mark >= 2 { u16::from(view) } else { 0 };
                t.procs[p].pc = PC_END_WRITE;
                out.push((Step::EndCheck { p: pu, mark }, t, 0));
            }
        }
        PC_END_WRITE => out.push(write_reply(cfg, s, p, pr.msg as u8, pr.req as u8)),
        PC_WRITE => {
            let id = pr.msg;
            let mut t = s.clone();
            t.procs[p] = Proc::default();
            let written = !h.folder.contains(&id) && !h.folder.contains(&(id | OK));
            let mut v = 0;
            if written {
                folder_insert(&mut t.home[m].folder, id);
                v |= i6_bits(pr.flags);
                if pr.flags & F_ALLOWED == 0 {
                    v |= 1 << I4;
                }
                if !settles(cfg, it, &t, m, id) {
                    v |= 1 << I6L;
                }
            }
            out.push((
                Step::WriteQueued {
                    p: pu,
                    msg: id,
                    written,
                },
                t,
                v,
            ));
        }
        PC_WAIT | PC5_WAIT => {
            let req = pr.req;
            if pr.ans == ANS_NONE {
                // No answer (yet): the run gives up; the request may still reach the hub
                // later, or never.
                let mut t = s.clone();
                t.procs[p] = Proc::default();
                let mut t2 = t.clone();
                if set_insert(&mut t2.net, req) {
                    out.push((
                        Step::Timeout {
                            p: pu,
                            req,
                            orphan: true,
                        },
                        t2,
                        0,
                    ));
                }
                out.push((
                    Step::Timeout {
                        p: pu,
                        req,
                        orphan: false,
                    },
                    t,
                    0,
                ));
            } else {
                let mut t = s.clone();
                t.procs[p] = Proc::default();
                out.push((
                    Step::AnswerLost {
                        p: pu,
                        req,
                        ans: pr.ans,
                    },
                    t,
                    0,
                ));
                let mut t = s.clone();
                let mut renamed = false;
                match pr.ans {
                    ANS_ACK => {
                        // `200` naming this message: rename `<name>` to `<name>.ok`; no file:
                        // skipped.
                        if t.home[m].folder.contains(&req) {
                            set_remove(&mut t.home[m].folder, req);
                            folder_insert(&mut t.home[m].folder, req | OK);
                            renamed = true;
                        }
                        t.procs[p] = Proc::default();
                    }
                    ANS_RETIRED => {
                        // `410`: C7 for the key that signed it.
                        t.procs[p].pc = PC_C7;
                        t.procs[p].req = 0;
                        t.procs[p].ans = ANS_NONE;
                    }
                    _ => {
                        // `200` to the `forget`: `drop(k)`.
                        t.procs[p].pc = PC5_DROP1;
                        t.procs[p].req = 0;
                        t.procs[p].ans = ANS_NONE;
                    }
                }
                out.push((
                    Step::Receive {
                        p: pu,
                        req,
                        ans: pr.ans,
                        renamed,
                    },
                    t,
                    0,
                ));
            }
        }
        PC_C7 => {
            let j = kv_gen(pr.key).expect("C7 knows the signing key");
            let v = key_view(&h);
            let mut t = s.clone();
            let (next, moved);
            if cfg.bugs.old_c7 {
                // The earlier rule: active(x): rename whatever `arena.key` holds, then C5.
                match (kv_active(v), kv_retiring(v)) {
                    (Some(x), _) => {
                        t.home[m].ret = h.act;
                        t.home[m].act = 0;
                        t.ren_live |= ren_bit(m, x);
                        t.ren_ever |= ren_bit(m, x);
                        t.procs[p].key = 0x10 | x;
                        t.procs[p].pc = PC5_POST;
                        next = 3;
                        moved = x + 1;
                    }
                    (_, Some(x)) => {
                        t.procs[p].key = 0x10 | x;
                        t.procs[p].pc = PC5_POST;
                        next = 2;
                        moved = 0;
                    }
                    _ => {
                        t.procs[p] = Proc::default();
                        next = 0;
                        moved = 0;
                    }
                }
            } else {
                moved = 0;
                next = c7_next(cfg, v, j);
                match next {
                    1 => t.procs[p].pc = PC_RETIRE,
                    2 => t.procs[p].pc = PC5_POST,
                    _ => t.procs[p] = Proc::default(),
                }
            }
            out.push((
                Step::C7 {
                    p: pu,
                    j,
                    view: v,
                    next,
                    moved,
                },
                t,
                0,
            ));
        }
        PC_RETIRE => {
            let k = kv_gen(pr.key).expect("retire names its key");
            let mut t = s.clone();
            let result = if s.lock[m] != 0 {
                // Cannot get the lock: does nothing and says so; the command ends nonzero.
                t.procs[p] = Proc::default();
                2
            } else if retire_holds(&h, k) {
                t.home[m].ret = h.act;
                t.home[m].act = 0;
                t.ren_live |= ren_bit(m, k);
                t.ren_ever |= ren_bit(m, k);
                if pr.flags & F_C4 != 0 {
                    t.c4_retired |= 1 << k;
                }
                t.procs[p].pc = PC5_POST;
                0
            } else if h.ret != 0 {
                // The condition does not hold, does nothing; `arena.key.retiring` is there:
                // C5 (C4: "then C5 if `arena.key.retiring` is there"; C7 goes on to C5 too).
                t.procs[p].pc = PC5_POST;
                1
            } else {
                // Does nothing and no retiring file: the command stops (says so, nonzero).
                t.procs[p] = Proc::default();
                3
            };
            out.push((Step::Retire { p: pu, k, result }, t, 0));
        }
        PC5_POST => {
            // C5: the `forget` is signed with the key read from `arena.key.retiring` now, never
            // from the run's memory. No such file (another run dropped it, or it was lost):
            // nothing to sign, the command ends (nonzero).
            let mut t = s.clone();
            if h.ret == 0 {
                t.procs[p] = Proc::default();
                out.push((Step::Post { p: pu, req: 0 }, t, 0));
                return;
            }
            let k = h.ret - 1;
            let req = FORGET | u16::from(k);
            t.procs[p].key = 0x10 | k;
            t.procs[p].req = req;
            t.procs[p].ans = ANS_NONE;
            t.procs[p].pc = PC5_WAIT;
            // I8: signed with the key the retiring file holds at this moment, and that file was
            // made by the user's command (C4) or after the hub's `410` (C7).
            let v = if (s.c4_retired | s.hub410) & (1 << k) == 0 || key_view(&h) != 0x10 | k {
                1 << I8
            } else {
                0
            };
            out.push((Step::Post { p: pu, req }, t, v));
        }
        PC5_DROP1 => {
            let k = kv_gen(pr.key).expect("drop names its key");
            let mut t = s.clone();
            let result = if s.lock[m] != 0 {
                t.procs[p] = Proc::default();
                2
            } else if h.ret == k + 1 {
                for x in t.home[m].folder.iter_mut() {
                    if *x != 0 && it.get(*x).0 == k {
                        *x = 0;
                    }
                }
                set_norm(&mut t.home[m].folder);
                t.lock[m] = pu + 1;
                t.procs[p].pc = PC5_DROP2;
                0
            } else {
                t.procs[p] = Proc::default();
                1
            };
            out.push((Step::Drop1 { p: pu, k, result }, t, 0));
        }
        PC5_DROP2 => {
            let mut t = s.clone();
            let removed = h.ret;
            t.home[m].ret = 0;
            t.lock[m] = 0;
            t.procs[p] = Proc::default();
            let v = if removed != 0 && s.hub[(removed - 1) as usize].status != RETIRED {
                1 << I10
            } else {
                0
            };
            out.push((Step::Drop2 { p: pu, removed }, t, v));
        }
        _ => unreachable!("unknown program counter {}", pr.pc),
    }
}

/// The hub applies one request: a waiting run's (possibly again: a retry whose first answer
/// was lost), or one still in flight that no run waits for (in any order, possibly twice).
fn hub_steps(cfg: &Cfg, it: &Interner, s: &State, slots: usize, out: &mut Vec<(Step, State, u32)>) {
    for p in 0..slots {
        let pr = s.procs[p];
        if (pr.pc == PC_WAIT || pr.pc == PC5_WAIT) && (pr.ans == ANS_NONE || cfg.dup_apply) {
            let mut t = s.clone();
            let (ans, v) = hub_apply(cfg, it, &mut t, pr.req);
            t.procs[p].ans = ans;
            let g = req_gen(it, pr.req);
            let state = state_code(&t.hub[g as usize]);
            out.push((
                Step::HubProc {
                    p: p as u8,
                    req: pr.req,
                    ans,
                    state,
                },
                t,
                v,
            ));
        }
    }
    for &r in s.net.iter() {
        if r == 0 {
            continue;
        }
        for keep in [false, true] {
            if keep && !cfg.orphan_dup {
                continue;
            }
            let mut t = s.clone();
            if !keep {
                set_remove(&mut t.net, r);
            }
            let (ans, v) = hub_apply(cfg, it, &mut t, r);
            let state = state_code(&t.hub[req_gen(it, r) as usize]);
            out.push((
                Step::HubOrphan {
                    req: r,
                    keep,
                    ans,
                    state,
                },
                t,
                v,
            ));
        }
    }
}

fn req_gen(it: &Interner, req: u16) -> u8 {
    if req & FORGET != 0 {
        (req & 0xf) as u8
    } else {
        it.get(req).0
    }
}

fn successors(
    cfg: &Cfg,
    it: &mut Interner,
    s: &State,
    out: &mut Vec<(Step, State, u32)>,
    swaps: &mut Vec<bool>,
) {
    out.clear();
    env_steps(cfg, s, out);
    let slots = if cfg.m2 { 3 } else { 2 };
    for p in 0..slots {
        proc_steps(cfg, it, s, p, out);
    }
    hub_steps(cfg, it, s, slots, out);
    swaps.clear();
    for (_, t, _) in out.iter_mut() {
        swaps.push(canonical(t));
    }
}

/// Symmetry reduction: M1's two process slots are interchangeable, so a state is stored with
/// them in sorted order. Returns whether the slots were swapped (the trace keeps the names
/// of the processes straight across a swap).
fn canonical(t: &mut State) -> bool {
    if t.procs[1] < t.procs[0] {
        t.procs.swap(0, 1);
        t.lock[0] = match t.lock[0] {
            1 => 2,
            2 => 1,
            x => x,
        };
        true
    } else {
        false
    }
}

// ------------------------------------------------------------------ invariants

/// G1 for one message: made only for a case mine, contested and decided under its key, and
/// with players only when every reply it holds carries that key's mark.
fn msg_ok(it: &Interner, s: &State, id: u16) -> bool {
    let (g, pl) = it.get(id);
    if p_over(pl) {
        return true;
    }
    let seen = p_seen(pl);
    let r = seen & REPLY_BITS;
    let has = |i: usize| (r >> i) & 1 == 1;
    let marked = |i: usize| s.marks[i] == 2 + g;
    let mine = (0..3).any(|i| has(i) && marked(i));
    let contested = r.count_ones() >= 2;
    let decided = seen & EVENT_BITS != 0;
    let whole = (0..3).all(|i| !has(i) || marked(i));
    mine && contested && decided && (p_code(pl) == 0 || whole)
}

/// The invariants that read one state: I1, I2, I3, I4, I5.
fn check_state(cfg: &Cfg, it: &Interner, s: &State) -> u32 {
    let mut v = 0u32;
    for g in 0..cfg.gens {
        let h = s.hub[g as usize];
        if (h.tag, h.u, h.v, h.c) != oracle(cfg, it, &s.accepted, g) {
            v |= 1 << I1;
        }
        if h.status == RETIRED && h.tag != ABSENT {
            v |= 1 << I2;
        }
        if s.forgot & (1 << g) != 0 && (h.tag != ABSENT || h.status != RETIRED) {
            v |= 1 << I5;
        }
        if let Some(code) = counts(&h) {
            match evidence_outcome(h.u, h.v, g, &s.marks, cfg.over_bound, false) {
                Some(p) if !p_over(p) && p_code(p) == code => {}
                _ => v |= 1 << I3,
            }
            // A case counts under g only on replies marked under g.
            for i in 0..3 {
                if (h.u >> i) & 1 == 1 && s.marks[i] != 2 + g {
                    v |= 1 << I5;
                }
            }
        }
    }
    // I8: `arena.key.retiring` is made only by the user's command (C4) or after the hub's
    // `410` (C7); a copy of such a file put back holds such a key too.
    for hm in &s.home {
        if hm.ret != 0 && (s.c4_retired | s.hub410) & (1 << (hm.ret - 1)) == 0 {
            v |= 1 << I8;
        }
    }
    let mut bad = false;
    let mut chk = |id: u16| {
        if id != 0 && id & FORGET == 0 && !msg_ok(it, s, id & 0xff) {
            bad = true;
        }
    };
    for hm in &s.home {
        hm.folder.iter().for_each(|&e| chk(e));
    }
    for b in s.backup.iter().flatten() {
        b.folder.iter().for_each(|&e| chk(e));
    }
    s.net.iter().for_each(|&r| chk(r));
    for pr in &s.procs {
        if pr.pc == PC_WRITE || pr.pc == PC_WAIT {
            chk(pr.msg);
            chk(pr.req);
        }
    }
    s.accepted.iter().for_each(|&id| chk(id));
    if bad {
        v |= 1 << I4;
    }
    v
}

/// G5 from this state: the deterministic closing sequence, then the hub's state of the case
/// must be the outcome of the joined copy. `Some(lines)` = violated (the closing steps and
/// what was expected); `None` = holds, or the precondition of G5 cannot hold here.
fn converge(cfg: &Cfg, it: &mut Interner, s: &State) -> Option<Vec<String>> {
    // Not promised 2 (a lost key): safety only.
    if s.np2 {
        return None;
    }
    // No forget pending: no retiring key, no run in C7/C4/C5, no `forget` in flight.
    if s.home.iter().any(|h| h.ret != 0)
        || s.procs.iter().any(|p| p.prog == FORGET_P || p.pc >= PC_C7)
        || s.net.iter().any(|&r| r & FORGET != 0)
    {
        return None;
    }
    // The key is active on M1, and the hub can accept its messages.
    let g = match s.home[0].act {
        0 => return None,
        a => a - 1,
    };
    if s.hub[g as usize].status == RETIRED {
        return None;
    }
    let joined = s.copy[0] | s.copy[1];
    // Not mine, contested and decided in the joined copy: no snapshot, nothing promised.
    let pl = evidence_outcome(
        joined,
        cfg.rules,
        g,
        &s.marks,
        cfg.over_bound,
        cfg.bugs.c2_players_not_whole,
    )?;
    // G5's third exception: the hub accepted another outcome with exactly these tokens and
    // this number.
    for (_, q) in accepted_of(it, &s.accepted, g) {
        if q != pl && !p_over(q) && p_seen(q) == p_seen(pl) && p_rules(q) == p_rules(pl) {
            return None;
        }
    }
    let mut t = s.clone();
    let mut lines = Vec::new();
    t.copy = [joined; 2];
    lines.push(format!(
        "closing: join the copies, W1 := W2 := {}",
        tokens_str(joined)
    ));
    let id = it.id(g, pl);
    let f = &mut t.home[0].folder;
    let wrote = !f.contains(&id) && !f.contains(&(id | OK));
    if wrote {
        folder_insert(f, id);
    }
    lines.push(format!(
        "closing: an allowed run on M1 with rules {} reads the joined copy (C2): {}{}",
        cfg.rules,
        msg_str(it, id),
        if wrote {
            ", writes <name>"
        } else {
            "; <name> or <name>.ok is there"
        }
    ));
    let machines = if cfg.m2 { 2 } else { 1 };
    for m in 0..machines {
        let a = t.home[m].act;
        if a == 0 {
            continue;
        }
        let ga = a - 1;
        let queued: Vec<u16> = t.home[m]
            .folder
            .iter()
            .copied()
            .filter(|&e| e != 0 && e & OK == 0 && it.get(e).0 == ga)
            .collect();
        for e in queued {
            let (ans, _) = hub_apply(cfg, it, &mut t, e);
            if ans == ANS_ACK {
                set_remove(&mut t.home[m].folder, e);
                folder_insert(&mut t.home[m].folder, e | OK);
            }
            lines.push(format!(
                "closing: {} delivers {} -> {} (case {})",
                mname(m),
                msg_str(it, e),
                ans_str(ans),
                state_word(&t.hub[ga as usize])
            ));
        }
    }
    let h = t.hub[g as usize];
    let (ok, expected) = if p_over(pl) {
        (h.tag == OVER, "over".to_string())
    } else if p_code(pl) != 0 {
        (
            counts(&h) == Some(p_code(pl)),
            format!("counts {}", code_str(p_code(pl))),
        )
    } else {
        (counts(&h).is_none(), "does not count (Empty)".to_string())
    };
    if ok {
        return None;
    }
    lines.push(format!(
        "expected for key {}: {}; the hub holds: {} (U={}, V={})",
        gname(g),
        expected,
        state_word(&h),
        tokens_str(h.u),
        h.v
    ));
    Some(lines)
}

// ------------------------------------------------------------------ rendering

const STATE_WORDS: [&str; 6] = [
    "nothing stored",
    "incomplete",
    "disputed",
    "empty",
    "counts",
    "over",
];
const MODELS: [&str; 3] = ["A", "B", "C"];

fn gname(g: u8) -> String {
    format!("g{}", g + 1)
}
fn mname(m: usize) -> &'static str {
    ["M1", "M2"][m]
}
fn tokens_str(seen: u8) -> String {
    let names = ["r1", "r2", "r3", "e1", "e2", "e3"];
    let v: Vec<&str> = (0..6)
        .filter(|&i| (seen >> i) & 1 == 1)
        .map(|i| names[i])
        .collect();
    format!("{{{}}}", v.join(","))
}
fn code_str(code: u8) -> String {
    if code == 0 {
        return "Empty".into();
    }
    let c = code - 1;
    let variant = if c & 8 != 0 { "B" } else { "A" };
    let ps: Vec<&str> = (0..3)
        .filter(|&i| (c >> i) & 1 == 1)
        .map(|i| MODELS[i])
        .collect();
    format!("Players(variant {variant}, models {})", ps.join("+"))
}
fn msg_str(it: &Interner, id: u16) -> String {
    let (g, p) = it.get(id);
    if p_over(p) {
        format!("over{{key={}, rules={}}}", gname(g), p_rules(p))
    } else {
        format!(
            "case{{key={}, seen={}, rules={}, outcome={}}}",
            gname(g),
            tokens_str(p_seen(p)),
            p_rules(p),
            code_str(p_code(p))
        )
    }
}
fn req_str(it: &Interner, req: u16) -> String {
    if req & FORGET != 0 {
        format!("forget({})", gname((req & 0xf) as u8))
    } else {
        msg_str(it, req)
    }
}
fn ans_str(a: u8) -> &'static str {
    match a {
        ANS_ACK => "200 ack naming it",
        ANS_RETIRED => "410 retired",
        ANS_FORGOT => "200 deleted",
        _ => "no answer",
    }
}
fn key_str(v: u8) -> String {
    if v == 0 {
        "none".into()
    } else if let Some(g) = kv_active(v) {
        format!("active({})", gname(g))
    } else {
        format!("retiring({})", gname(v & 0xf))
    }
}
fn remembered_str(k: u8) -> String {
    if k == 0 {
        "nothing".into()
    } else {
        gname(k - 1)
    }
}
fn mark_str(mark: u8) -> String {
    if mark >= 2 {
        format!("mark({})", gname(mark - 2))
    } else {
        "no mark".into()
    }
}
fn files_str(act: u8, ret: u8) -> String {
    let f = |x: u8| {
        if x == 0 {
            "-".to_string()
        } else {
            gname(x - 1)
        }
    };
    format!("arena.key={}, arena.key.retiring={}", f(act), f(ret))
}

/// `map` gives the display name of each stored slot (the symmetry reduction may have swapped
/// M1's two slots since the trace began).
fn render(it: &Interner, st: &Step, map: &[u8; 3]) -> String {
    let pname = |p: u8| ["M1.P1", "M1.P2", "M2.P1"][map[p as usize] as usize];
    match *st {
        Step::Init => "initial state".into(),
        Step::Event { w, e } => format!("W{}: the coordinator appends history event e{}", w + 1, e + 1),
        Step::Join { to } => format!("records joined: W{} := W1 ∪ W2", to + 1),
        Step::EmptyFolder { m } => format!("{}: the message folder is lost (emptied)", mname(m as usize)),
        Step::Backup { m } => format!(
            "{}: an earlier copy of the telemetry home is kept (to be put back later)",
            mname(m as usize)
        ),
        Step::RestoreFolder { m } => {
            format!("{}: the message folder is put back from the earlier copy", mname(m as usize))
        }
        Step::RestoreKey { m, act, ret, both } => format!(
            "{}: the key file{} put back from the earlier copy ({})",
            mname(m as usize),
            if both { " and the message folder are" } else { " is" },
            files_str(act, ret)
        ),
        Step::LoseKey { m } => {
            format!("{}: the key file is lost (\"Not promised\" 2)", mname(m as usize))
        }
        Step::CopyHome { act, ret } => format!(
            "M2 gets a copy of M1's telemetry home ({}, and the message folder)",
            files_str(act, ret)
        ),
        Step::Start { p, prog, allowed, key, rules } => match prog {
            CONSULT if allowed => format!(
                "{}: an allowed run starts a consultation (C1), key state {}",
                pname(p),
                key_str(key)
            ),
            CONSULT => format!("{}: a consultation in a run that is not allowed (C1x)", pname(p)),
            READ => format!(
                "{}: an allowed run reads the task (C2), key state {}, rules {}",
                pname(p),
                key_str(key),
                rules
            ),
            SEND => format!("{}: an allowed sender starts (C3), key state {}", pname(p), key_str(key)),
            _ if kv_retiring(key).is_some() => format!(
                "{}: `c3 arena --forget` (C4) or an allowed sender (C3), key state {}: C5",
                pname(p),
                key_str(key)
            ),
            _ => format!("{}: `c3 arena --forget` starts (C4), key state {}", pname(p), key_str(key)),
        },
        Step::Make { p, made, result, remembered } => {
            let what = match result {
                0 => format!("`make` creates arena.key = {}", gname(made - 1)),
                1 => "`make` does nothing (a key file is there)".into(),
                2 => "`make` cannot get the lock, does nothing".into(),
                _ => "`make`: no key generation left (bound of the model)".into(),
            };
            format!("{}: C1 {}; remembers {}", pname(p), what, remembered_str(remembered))
        }
        Step::EndCheck { p, mark } => format!(
            "{}: the consultation ends (C1e), reads the key state: {}",
            pname(p),
            mark_str(mark)
        ),
        Step::EndWrite { p, i, mark } => {
            if i == 0xff {
                format!("{}: no reply left to make (bound of the model)", pname(p))
            } else {
                format!(
                    "{}: writes reply r{} (model {}) into the ledger of its copy with {}",
                    pname(p),
                    i + 1,
                    MODELS[i as usize],
                    mark_str(mark)
                )
            }
        }
        Step::StartRead { p, key, msg } => format!(
            "{}: an allowed run reads the task (C2), key state {}, makes {}",
            pname(p),
            key_str(key),
            msg_str(it, msg)
        ),
        Step::StartSend { p, key, req } => format!(
            "{}: an allowed sender (C3), key state {}, POSTs {}",
            pname(p),
            key_str(key),
            msg_str(it, req)
        ),
        Step::Unallowed { p, i } => {
            if i == 0xff {
                format!("{}: a run that is not allowed: no reply left (bound)", pname(p))
            } else {
                format!(
                    "{}: a consultation in a run that is not allowed (C1x): reply r{} (model {}) without a mark",
                    pname(p),
                    i + 1,
                    MODELS[i as usize]
                )
            }
        }
        Step::WriteQueued { p, msg, written } => {
            if written {
                format!("{}: C2 writes queued <name> of {}", pname(p), msg_str(it, msg))
            } else {
                format!("{}: C2: <name> or <name>.ok is there, writes nothing", pname(p))
            }
        }
        Step::Post { p, req: 0 } => format!(
            "{}: C5: no arena.key.retiring to read a key from; nothing is signed, the command ends nonzero",
            pname(p)
        ),
        Step::Post { p, req } => format!(
            "{}: {} POST {}",
            pname(p),
            if req & FORGET != 0 {
                "C5 reads arena.key.retiring and"
            } else {
                "C3"
            },
            req_str(it, req)
        ),
        Step::Receive { p, req, ans, renamed } => {
            let then = match ans {
                ANS_ACK if renamed => "renames <name> to <name>.ok",
                ANS_ACK => "no <name> file, the rename is skipped",
                ANS_RETIRED => "C7 for the key that signed it",
                _ => "drop",
            };
            format!("{}: receives {} to {} -> {}", pname(p), ans_str(ans), req_str(it, req), then)
        }
        Step::Timeout { p, req, orphan } => format!(
            "{}: gets no answer to {} and gives up; the request {}",
            pname(p),
            req_str(it, req),
            if orphan { "is still in flight" } else { "is lost" }
        ),
        Step::AnswerLost { p, req, ans } => format!(
            "{}: the answer ({}) to {} is lost; the run ends",
            pname(p),
            ans_str(ans),
            req_str(it, req)
        ),
        Step::C7 { p, j, view, next, moved } => match next {
            0 => format!("{}: C7 for {}: key state now {}: nothing", pname(p), gname(j), key_str(view)),
            1 => format!(
                "{}: C7 for {}: key state now {}: retire({}), then C5",
                pname(p),
                gname(j),
                key_str(view),
                gname(j)
            ),
            2 => format!("{}: C7 for {}: key state now {}: C5", pname(p), gname(j), key_str(view)),
            _ => format!(
                "{}: C7 (earlier rule) for {}: key state now {}: renames arena.key ({}) to arena.key.retiring, then C5 with {}",
                pname(p),
                gname(j),
                key_str(view),
                gname(moved - 1),
                gname(moved - 1)
            ),
        },
        Step::Retire { p, k, result } => match result {
            0 => format!("{}: retire({}) renames arena.key to arena.key.retiring", pname(p), gname(k)),
            1 => format!(
                "{}: retire({}): arena.key does not hold {}, does nothing; arena.key.retiring is there: C5",
                pname(p),
                gname(k),
                gname(k)
            ),
            3 => format!(
                "{}: retire({}): arena.key does not hold {}, does nothing; no arena.key.retiring: the command stops nonzero",
                pname(p),
                gname(k),
                gname(k)
            ),
            _ => format!("{}: retire({}) cannot get the lock; the run ends nonzero", pname(p), gname(k)),
        },
        Step::Drop1 { p, k, result } => match result {
            0 => format!(
                "{}: drop({}) takes the lock, arena.key.retiring holds {}: removes arena-msg/{}",
                pname(p),
                gname(k),
                gname(k),
                gname(k)
            ),
            1 => format!(
                "{}: drop({}): arena.key.retiring does not hold {}, does nothing",
                pname(p),
                gname(k),
                gname(k)
            ),
            _ => format!("{}: drop({}) cannot get the lock; the run ends nonzero", pname(p), gname(k)),
        },
        Step::Drop2 { p, removed } => format!(
            "{}: drop removes arena.key.retiring ({}) and releases the lock -> {}",
            pname(p),
            if removed == 0 { "-".into() } else { gname(removed - 1) },
            "key state as the files say"
        ),
        Step::Die { p } => format!("{}: the process is killed", pname(p)),
        Step::HubProc { p, req, ans, state } => format!(
            "hub applies {}'s {} -> {} (case {})",
            pname(p),
            req_str(it, req),
            ans_str(ans),
            STATE_WORDS[state as usize]
        ),
        Step::HubOrphan { req, keep, ans, state } => format!(
            "hub applies a request still in flight: {} -> {} (case {}){}",
            req_str(it, req),
            ans_str(ans),
            STATE_WORDS[state as usize],
            if keep { "; a duplicate stays in flight" } else { "" }
        ),
    }
}

// ------------------------------------------------------------------ the search

struct Run {
    states: usize,
    transitions: u64,
    depth: u32,
    secs: f64,
    messages: usize,
    /// The search stopped at `STATE_CAP` before it reached every state.
    truncated: bool,
    found: Vec<Option<Vec<String>>>,
    /// Violations reached only after a lost key file ("Not promised" 2).
    found_np2: Vec<Option<Vec<String>>>,
}

impl Run {
    fn print(&self, title: &str, cfg: &Cfg) {
        eprintln!(
            "[votes model] {title}: {} states, {} transitions, BFS depth {}, {} distinct messages, {:.1} s{}",
            self.states,
            self.transitions,
            self.depth,
            self.messages,
            self.secs,
            if self.truncated {
                " - TRUNCATED at the state cap"
            } else {
                " - complete"
            }
        );
        eprintln!("[votes model]   bounds: {}", cfg.describe());
        let short = |k: usize| INV_NAMES[k].split(':').next().unwrap_or("").to_string();
        let names: Vec<String> = (0..NINV)
            .filter(|&k| self.found[k].is_some())
            .map(short)
            .chain(
                (0..NINV)
                    .filter(|&k| self.found_np2[k].is_some())
                    .map(|k| format!("{} after a lost key", short(k))),
            )
            .collect();
        eprintln!(
            "[votes model]   violated: {}",
            if names.is_empty() {
                "none".into()
            } else {
                names.join(", ")
            }
        );
    }
}

fn render_found(found: &[Option<Vec<String>>]) -> String {
    let mut s = String::new();
    for (k, f) in found.iter().enumerate() {
        if let Some(trace) = f {
            s.push_str(&format!("\n{}\n", INV_NAMES[k]));
            for (i, line) in trace.iter().enumerate() {
                s.push_str(&format!("  {}. {}\n", i + 1, line));
            }
        }
    }
    s
}

/// Parent-id flag: the state was stored with M1's two slots swapped (see `canonical`).
const SWAPPED: u32 = 1 << 31;

/// The steps from the initial state to state `id`, and the slot-name map at its end.
fn trace_of(parent: &[(u32, Step)], it: &Interner, id: u32) -> (Vec<String>, [u8; 3]) {
    let mut chain = Vec::new();
    let mut cur = id;
    while cur != 0 {
        let (p, st) = parent[cur as usize];
        chain.push((st, p & SWAPPED != 0));
        cur = p & !SWAPPED;
    }
    chain.reverse();
    let mut map = [0u8, 1, 2];
    let mut lines = Vec::with_capacity(chain.len());
    for (st, swapped) in chain {
        lines.push(render(it, &st, &map));
        if swapped {
            map.swap(0, 1);
        }
    }
    (lines, map)
}

/// Records the first violation of each invariant: in `found`, or in `found_np2` when the
/// state is after a lost key ("Not promised" 2).
fn record(
    found: &mut [Option<Vec<String>>],
    found_np2: &mut [Option<Vec<String>>],
    bits: u32,
    np2: bool,
    trace: &mut dyn FnMut() -> Vec<String>,
) {
    let slots = if np2 { found_np2 } else { found };
    for (k, slot) in slots.iter_mut().enumerate() {
        if bits & (1 << k) != 0 && slot.is_none() {
            *slot = Some(trace());
        }
    }
}

/// Breadth-first search over every reachable state; the first violation of each invariant
/// is recorded with a shortest trace, and the search goes on (unless `stop_on` is met).
fn explore(cfg: &Cfg) -> Run {
    let start = Instant::now();
    let mut it = Interner::default();
    let init = State::initial(cfg);
    let mut index: HashMap<State, u32> = HashMap::new();
    let mut parent: Vec<(u32, Step)> = vec![(0, Step::Init)];
    let mut found: Vec<Option<Vec<String>>> = vec![None; NINV];
    let mut found_np2: Vec<Option<Vec<String>>> = vec![None; NINV];
    let mut queue: VecDeque<(u32, u32, State)> = VecDeque::new();
    index.insert(init.clone(), 0);
    queue.push_back((0, 0, init));
    let mut buf = Vec::new();
    let mut swaps = Vec::new();
    let mut transitions = 0u64;
    let mut depth = 0u32;
    let mut next_report = 1_000_000usize;
    let mut truncated = false;
    'bfs: while let Some((id, d, s)) = queue.pop_front() {
        depth = depth.max(d);
        if index.len() >= next_report {
            eprintln!(
                "[votes model]   ... {} states, depth {}, queue {}, {:.0} s",
                index.len(),
                d,
                queue.len(),
                start.elapsed().as_secs_f64()
            );
            next_report += 1_000_000;
            if index.len() > STATE_CAP {
                truncated = true;
                break 'bfs;
            }
        }
        successors(cfg, &mut it, &s, &mut buf, &mut swaps);
        for ((step, t, tv), &swapped) in buf.drain(..).zip(swaps.iter()) {
            transitions += 1;
            if tv != 0 {
                let mut trace = || {
                    let (mut tr, map) = trace_of(&parent, &it, id);
                    tr.push(render(&it, &step, &map));
                    tr
                };
                record(&mut found, &mut found_np2, tv, t.np2, &mut trace);
            }
            if !index.contains_key(&t) {
                let tid = u32::try_from(parent.len()).expect("state ids fit in u32");
                assert!(tid < SWAPPED, "state ids fit in 31 bits");
                parent.push((id | if swapped { SWAPPED } else { 0 }, step));
                let sv = check_state(cfg, &it, &t);
                if sv != 0 {
                    let mut trace = || trace_of(&parent, &it, tid).0;
                    record(&mut found, &mut found_np2, sv, t.np2, &mut trace);
                }
                if cfg.convergence && found[G5].is_none() {
                    if let Some(extra) = converge(cfg, &mut it, &t) {
                        let mut tr = trace_of(&parent, &it, tid).0;
                        tr.extend(extra);
                        found[G5] = Some(tr);
                    }
                }
                index.insert(t.clone(), tid);
                queue.push_back((tid, d + 1, t));
            }
            if let Some(k) = cfg.stop_on {
                if found[k].is_some() {
                    break 'bfs;
                }
            }
        }
    }
    Run {
        states: index.len(),
        transitions,
        depth,
        secs: start.elapsed().as_secs_f64(),
        messages: it.list.len(),
        truncated,
        found,
        found_np2,
    }
}

// ------------------------------------------------------------------ tests: the text as written

/// The text as written, one search. The bounds of `Cfg::full` at once are too large for one
/// test, so six searches split them (the tests `search_*`); every rule is the same in all of
/// them. Panics with every invariant that is violated, each with the shortest trace found
/// (violations reached only after a lost key are listed apart), and if the search was cut at
/// the state cap.
fn search(title: &str, cfg: Cfg) {
    let _one_at_a_time = serial();
    let run = explore(&cfg);
    run.print(title, &cfg);
    let mut found = run.found.clone();
    let found_np2 = run.found_np2.clone();
    let truncated = run.truncated;
    drop(run);
    // I7, second half: a violation of I1-I5 that is reachable only with local damage.
    let core = [I1, I2, I3, I4, I5];
    if cfg.damage > 0 && core.iter().any(|&k| found[k].is_some()) {
        let quiet = Cfg {
            damage: 0,
            convergence: false,
            ..cfg
        };
        let r2 = explore(&quiet);
        r2.print(&format!("{title}, without local damage (I7)"), &quiet);
        for &k in &core {
            if found[k].is_some() && r2.found[k].is_none() && found[I7].is_none() {
                found[I7] = found[k].clone();
            }
        }
    }
    let report = render_found(&found);
    let report_np2 = render_found(&found_np2);
    assert!(
        !truncated && report.is_empty() && report_np2.is_empty(),
        "votes model, {title}:{}{}{}",
        if truncated {
            format!(" cut at the state cap {STATE_CAP};")
        } else {
            String::new()
        },
        if report.is_empty() {
            String::new()
        } else {
            format!(" violations found (shortest traces):\n{report}")
        },
        if report_np2.is_empty() {
            String::new()
        } else {
            format!(
                "\n--- after a lost key file (\"Not promised\" 2; the text requires only safety there):\n{report_np2}"
            )
        }
    );
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_1_keys_and_deletion() {
    search("search 1, keys and deletion", Cfg::keys());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_2_second_machine() {
    search("search 2, a second machine", Cfg::second_machine());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_3_counting() {
    search("search 3, counting", Cfg::counting());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_4_counting_with_damage() {
    search(
        "search 4, counting with folder damage",
        Cfg::counting_damage(),
    );
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_5_two_machines_counting() {
    search("search 5, two machines counting", Cfg::machines());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_6_key_lost() {
    search("search 6, a lost key file", Cfg::key_lost());
}

// ------------------------------------------------------------------ tests: planted bugs

/// The tests of this file run one at a time (memory): each holds this lock.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn planted(title: &str, mut cfg: Cfg) -> Run {
    let _one_at_a_time = serial();
    cfg.convergence = false;
    let run = explore(&cfg);
    run.print(title, &cfg);
    let k = cfg.stop_on.expect("a planted test names its invariant");
    if run.found[k].is_some() {
        let only: Vec<Option<Vec<String>>> = (0..NINV)
            .map(|i| if i == k { run.found[k].clone() } else { None })
            .collect();
        eprintln!(
            "[votes model]   {title}: found{}",
            render_found(&only).replace('\n', "\n    ")
        );
    }
    run
}

#[test]
fn planted_hub_ignores_retired_is_found() {
    let bugs = Bugs {
        hub_ignores_retired: true,
        ..Bugs::default()
    };
    let run = planted("planted: H1 ignores `retired`", Cfg::small(I2, bugs));
    assert!(
        run.found[I2].is_some(),
        "the explorer must find a case stored under a retired voter"
    );
}

#[test]
fn planted_merge_keeps_first_is_found() {
    let bugs = Bugs {
        merge_keeps_first: true,
        ..Bugs::default()
    };
    let run = planted(
        "planted: the merge keeps the first message",
        Cfg::small(I1, bugs),
    );
    assert!(
        run.found[I1].is_some(),
        "the explorer must find a hub state that is not the oracle's"
    );
}

#[test]
fn planted_c2_players_not_whole_is_found() {
    let bugs = Bugs {
        c2_players_not_whole: true,
        ..Bugs::default()
    };
    let run = planted(
        "planted: C2 gives players to a case that is not whole",
        Cfg::small(I4, bugs),
    );
    assert!(
        run.found[I4].is_some(),
        "the explorer must find a message with players for a case not whole"
    );
}

/// Row C7 as an earlier text had it (rename whatever `arena.key` holds on a late `410`): the
/// counterexample the first reviewer found by hand.
#[test]
fn planted_old_c7_is_found() {
    let bugs = Bugs {
        old_c7: true,
        ..Bugs::default()
    };
    let mut cfg = Cfg::small(I8, bugs);
    cfg.replies = 3;
    cfg.rules = 1;
    cfg.reads = 1;
    let run = planted("planted: the earlier row C7", cfg);
    assert!(
        run.found[I8].is_some(),
        "the explorer must find a retiring file or a `forget` of a key nobody retired"
    );
}

/// C1e marks under the active key without comparing it with the remembered one.
#[test]
fn planted_c1e_ignores_remembered_is_found() {
    let bugs = Bugs {
        c1e_ignores_remembered: true,
        ..Bugs::default()
    };
    let run = planted(
        "planted: C1e ignores the remembered key",
        Cfg::small(I9, bugs),
    );
    assert!(
        run.found[I9].is_some(),
        "the explorer must find a mark of a key the consultation did not remember"
    );
}

/// C7 does nothing on `410`: an old key file put back keeps signing for good.
#[test]
fn planted_c7_ignores_410_is_found() {
    let bugs = Bugs {
        c7_ignores_410: true,
        ..Bugs::default()
    };
    let mut cfg = Cfg::small(I6L, bugs);
    cfg.damage = 2;
    cfg.dmg_key = true;
    let run = planted("planted: C7 ignores `410`", cfg);
    assert!(
        run.found[I6L].is_some(),
        "the explorer must find a signed message that C7 never ends"
    );
}

// ------------------------------------------------------------------ the GitHub rows H3-H6

/// A second, smaller search for the account rows: one machine, two processes, two key
/// generations, three codes, `link` -> code -> `link_status`, `unlink`, `forget` (C4/C5 with
/// `retire(k)` and `drop(k)`), C7 for the key that signed a refused request, a browser that
/// types any code ever shown (also after a deletion: a late confirmation), codes that expire,
/// requests applied in any order or twice, and an old key file put back.
/// The property: nothing is attached to or stored under a retired voter.
mod github {
    use std::collections::{HashMap, VecDeque};

    const GENS: u8 = 2;
    const CODES: u8 = 2;
    /// Runs of `c3` (C4 or C6) per trace.
    pub const RUNS: u8 = 5;
    const GH_STATE_CAP: usize = 3_000_000;

    const UNKNOWN: u8 = 0;
    const LIVE: u8 = 1;
    const RETIRED: u8 = 2;
    const NONE: u8 = 0;
    const PENDING: u8 = 1;
    const CONFIRMED: u8 = 2;

    // Requests: kind << 4 | generation.
    const LINK: u8 = 1;
    const STATUS: u8 = 2;
    const UNLINK: u8 = 3;
    const FORGET: u8 = 4;

    const A_NONE: u8 = 0;
    const A_OK: u8 = 1;
    const A_409: u8 = 2;
    const A_410: u8 = 3;
    const A_FORGOT: u8 = 4;
    /// `200` with a pending code (low bits).
    const A_CODE: u8 = 0x10;

    const IDLE: u8 = 0;
    const P_CONFIRM: u8 = 1;
    const P_UNLINK: u8 = 2;
    const P_FORGET: u8 = 3;

    const MAKE: u8 = 0;
    const POST: u8 = 1;
    const WAIT: u8 = 2;
    const POST_STATUS: u8 = 3;
    const WAIT_STATUS: u8 = 4;
    const C7: u8 = 5;
    const RETIRE: u8 = 6;
    const C5POST: u8 = 7;
    const C5WAIT: u8 = 8;
    const DROP: u8 = 9;

    const GH_I2: usize = 0;
    const GH_ATTACH: usize = 1;
    const GH_I8: usize = 2;
    const GH_I10: usize = 3;
    pub const NAMES: [&str; 4] = [
        "GH-I2 (G6): a retired voter holds an account or a pending code, or became live again",
        "GH-H6 (G6): a confirmation attached an account to a voter that is not live with that code",
        "GH-I8 (G6): a `forget` signed with a key that no C4 retired and the hub never called retired",
        "GH-I10 (G6): a key file was removed before the hub retired that key",
    ];

    #[derive(Clone, Copy, Default)]
    pub struct Bugs {
        /// H2 deletes the voter's cases but leaves its pending code.
        pub h2_keeps_pending: bool,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
    struct Voter {
        status: u8,
        acc: u8,
        code: u8,
        expired: bool,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
    struct Proc {
        prog: u8,
        /// 1 + the generation the run uses.
        key: u8,
        pc: u8,
        req: u8,
        ans: u8,
        c4: bool,
    }

    #[derive(Clone, PartialEq, Eq, Hash, Default)]
    struct S {
        act: u8,
        ret: u8,
        next_gen: u8,
        putback: u8,
        /// Runs that may still start (budget per trace).
        runs: u8,
        hub: [Voter; GENS as usize],
        /// Codes the user has seen (bit c).
        shown: u8,
        next_code: u8,
        procs: [Proc; 2],
        net: [u8; 2],
        c4_retired: u8,
        hub410: u8,
    }

    pub struct GhRun {
        pub states: usize,
        pub transitions: u64,
        pub found: Vec<Option<Vec<String>>>,
    }

    fn g(x: u8) -> String {
        format!("g{}", x + 1)
    }
    fn req_str(r: u8) -> String {
        let k = ["?", "link", "link_status", "unlink", "forget"][(r >> 4) as usize];
        format!("{k}({})", g(r & 0xf))
    }
    fn ans_str(a: u8) -> String {
        match a {
            A_OK => "200".into(),
            A_409 => "409".into(),
            A_410 => "410 retired".into(),
            A_FORGOT => "200 deleted".into(),
            x if x & A_CODE != 0 => format!("200 pending code c{}", x & 0xf),
            _ => "no answer".into(),
        }
    }

    fn view(s: &S) -> (u8, u8) {
        // (active 1+g or 0, retiring 1+g or 0) as note (e) reads them: retiring wins.
        if s.ret != 0 {
            (0, s.ret)
        } else {
            (s.act, 0)
        }
    }

    fn apply(bugs: Bugs, s: &mut S, req: u8) -> Option<(u8, u32)> {
        let kind = req >> 4;
        let gi = (req & 0xf) as usize;
        let before = s.hub[gi].status;
        let mut viol = 0u32;
        let ans = match kind {
            LINK => {
                let v = s.hub[gi];
                if v.status == RETIRED {
                    A_410
                } else if v.status == LIVE && v.acc == CONFIRMED {
                    A_409
                } else {
                    if s.next_code > CODES {
                        return None; // bound of the model: no more codes
                    }
                    let c = s.next_code;
                    s.next_code += 1;
                    s.hub[gi] = Voter {
                        status: LIVE,
                        acc: PENDING,
                        code: c,
                        expired: false,
                    };
                    A_CODE | c
                }
            }
            STATUS => {
                if before == RETIRED {
                    A_410
                } else {
                    A_OK
                }
            }
            UNLINK => match before {
                RETIRED => A_410,
                UNKNOWN => A_OK,
                _ => {
                    s.hub[gi].acc = NONE;
                    s.hub[gi].code = 0;
                    s.hub[gi].expired = false;
                    A_OK
                }
            },
            _ => {
                if before == LIVE && (s.c4_retired | s.hub410) & (1 << gi) == 0 {
                    viol |= 1 << GH_I8;
                }
                s.hub[gi].status = RETIRED;
                if !bugs.h2_keeps_pending {
                    s.hub[gi].acc = NONE;
                    s.hub[gi].code = 0;
                    s.hub[gi].expired = false;
                }
                A_FORGOT
            }
        };
        if ans == A_410 {
            s.hub410 |= 1 << gi;
        }
        if before == RETIRED && s.hub[gi].status != RETIRED {
            viol |= 1 << GH_I2;
        }
        Some((ans, viol))
    }

    fn check(s: &S) -> u32 {
        let mut v = 0;
        for x in &s.hub {
            if x.status == RETIRED && (x.acc != NONE || x.code != 0) {
                v |= 1 << GH_I2;
            }
        }
        v
    }

    fn successors(bugs: Bugs, s: &S, out: &mut Vec<(String, S, u32)>) {
        out.clear();
        // An old key file put back (when there is none, so no key is lost).
        if s.putback > 0 && s.act == 0 && s.ret == 0 {
            for h in 0..s.next_gen {
                let mut t = s.clone();
                t.putback -= 1;
                t.act = h + 1;
                out.push((
                    format!("an old key file is put back: arena.key={}", g(h)),
                    t,
                    0,
                ));
            }
        }
        // The browser: a signed-in account types any code ever shown, at any time.
        for c in 1..=CODES {
            if s.shown & (1 << c) == 0 {
                continue;
            }
            let mut t = s.clone();
            let mut v = 0;
            let target =
                (0..GENS as usize).find(|&i| s.hub[i].acc == PENDING && s.hub[i].code == c);
            let what = match target {
                Some(i) if s.hub[i].status == LIVE && !s.hub[i].expired => {
                    t.hub[i].acc = CONFIRMED;
                    t.hub[i].code = 0;
                    format!("confirmed for {}", g(i as u8))
                }
                _ => "no such code".to_string(),
            };
            for i in 0..GENS as usize {
                if t.hub[i].acc == CONFIRMED && s.hub[i].acc != CONFIRMED && t.hub[i].status != LIVE
                {
                    v |= 1 << GH_ATTACH;
                }
            }
            out.push((format!("browser: code c{c} is typed (H6) -> {what}"), t, v));
        }
        // Time passes: a pending code expires.
        for i in 0..GENS as usize {
            if s.hub[i].acc == PENDING && !s.hub[i].expired {
                let mut t = s.clone();
                t.hub[i].expired = true;
                out.push((format!("the pending code of {} expires", g(i as u8)), t, 0));
            }
        }
        for p in 0..2 {
            proc_steps(s, p, out);
        }
        // The hub applies requests: waiting ones, and ones still in flight (in any order). A
        // request applied twice: a run gives up, its request stays in flight, and the next run
        // sends the same request again.
        for p in 0..2 {
            let pr = s.procs[p];
            if matches!(pr.pc, WAIT | WAIT_STATUS | C5WAIT) && pr.ans == A_NONE {
                let mut t = s.clone();
                if let Some((a, v)) = apply(bugs, &mut t, pr.req) {
                    t.procs[p].ans = a;
                    out.push((
                        format!(
                            "hub applies P{}'s {} -> {}",
                            p + 1,
                            req_str(pr.req),
                            ans_str(a)
                        ),
                        t,
                        v,
                    ));
                }
            }
        }
        for &r in &s.net {
            if r == 0 {
                continue;
            }
            let mut t = s.clone();
            for x in t.net.iter_mut() {
                if *x == r {
                    *x = 0;
                }
            }
            t.net
                .sort_unstable_by_key(|&x| if x == 0 { u8::MAX } else { x });
            if let Some((a, v)) = apply(bugs, &mut t, r) {
                out.push((
                    format!(
                        "hub applies a request still in flight: {} -> {}",
                        req_str(r),
                        ans_str(a)
                    ),
                    t,
                    v,
                ));
            }
        }
    }

    fn proc_steps(s: &S, p: usize, out: &mut Vec<(String, S, u32)>) {
        let pr = s.procs[p];
        let n = format!("P{}", p + 1);
        let (act, ret) = view(s);
        if pr.prog == IDLE {
            if s.runs == 0 {
                return;
            }
            for prog in [P_CONFIRM, P_UNLINK] {
                let name = if prog == P_CONFIRM {
                    "--confirm-github"
                } else {
                    "--forget-github"
                };
                // C6: none: make a key as C1, then as active; active: the request;
                // retiring: refused (a deletion is on its way).
                let pc = if act == 0 && ret == 0 {
                    MAKE
                } else if act != 0 {
                    POST
                } else {
                    continue;
                };
                let mut t = s.clone();
                t.runs -= 1;
                t.procs[p] = Proc {
                    prog,
                    key: act,
                    pc,
                    ..Proc::default()
                };
                out.push((format!("{n}: `c3 arena {name}` starts (C6)"), t, 0));
            }
            if act != 0 || ret != 0 {
                let mut t = s.clone();
                t.runs -= 1;
                let (key, pc) = if act != 0 {
                    (act, RETIRE)
                } else {
                    (ret, C5POST)
                };
                t.procs[p] = Proc {
                    prog: P_FORGET,
                    key,
                    pc,
                    c4: true,
                    ..Proc::default()
                };
                out.push((format!("{n}: `c3 arena --forget` starts (C4)"), t, 0));
            }
            return;
        }
        let k = pr.key.wrapping_sub(1);
        let mut t = s.clone();
        let end = Proc::default();
        match pr.pc {
            MAKE => {
                // `make`: if neither key file is there, create `arena.key`.
                if s.act == 0 && s.ret == 0 && s.next_gen < GENS {
                    t.act = s.next_gen + 1;
                    t.next_gen += 1;
                }
                // AMBIGUOUS (as in C1): the run then uses the key that is active now.
                let (a, _) = view(&t);
                if a == 0 {
                    t.procs[p] = end;
                    out.push((
                        format!("{n}: `make` leaves no active key; the command ends"),
                        t,
                        0,
                    ));
                } else {
                    t.procs[p].key = a;
                    t.procs[p].pc = POST;
                    out.push((format!("{n}: `make`; uses {}", g(a - 1)), t, 0));
                }
            }
            POST | POST_STATUS | C5POST => {
                let kind = match (pr.pc, pr.prog) {
                    (C5POST, _) => FORGET,
                    (POST_STATUS, _) => STATUS,
                    (_, P_CONFIRM) => LINK,
                    _ => UNLINK,
                };
                let req = (kind << 4) | k;
                let mut v = 0;
                if kind == FORGET && (s.c4_retired | s.hub410) & (1 << k) == 0 {
                    v |= 1 << GH_I8;
                }
                t.procs[p].req = req;
                t.procs[p].ans = A_NONE;
                t.procs[p].pc = match pr.pc {
                    C5POST => C5WAIT,
                    POST_STATUS => WAIT_STATUS,
                    _ => WAIT,
                };
                out.push((format!("{n}: POST {}", req_str(req)), t, v));
            }
            WAIT | WAIT_STATUS | C5WAIT => {
                let mut lost = s.clone();
                lost.procs[p] = end;
                if pr.ans == A_NONE {
                    let mut orphan = lost.clone();
                    if let Some(slot) = orphan.net.iter().position(|&x| x == 0 || x == pr.req) {
                        orphan.net[slot] = pr.req;
                        orphan
                            .net
                            .sort_unstable_by_key(|&x| if x == 0 { u8::MAX } else { x });
                        out.push((
                            format!(
                                "{n}: no answer to {}; gives up, the request is still in flight",
                                req_str(pr.req)
                            ),
                            orphan,
                            0,
                        ));
                    }
                    out.push((
                        format!(
                            "{n}: no answer to {}; gives up, the request is lost",
                            req_str(pr.req)
                        ),
                        lost,
                        0,
                    ));
                    return;
                }
                out.push((
                    format!("{n}: the answer to {} is lost", req_str(pr.req)),
                    lost,
                    0,
                ));
                let a = pr.ans;
                t.procs[p].ans = A_NONE;
                if a == A_410 {
                    t.procs[p].pc = C7;
                } else if pr.pc == C5WAIT && a == A_FORGOT {
                    t.procs[p].pc = DROP;
                } else if pr.pc == WAIT && a & A_CODE != 0 {
                    t.shown |= 1 << (a & 0xf);
                    t.procs[p].pc = POST_STATUS;
                } else {
                    t.procs[p] = end;
                }
                out.push((
                    format!("{n}: receives {} to {}", ans_str(a), req_str(pr.req)),
                    t,
                    0,
                ));
            }
            C7 => {
                // C7 for the key that signed the refused request.
                if act == pr.key {
                    t.procs[p].pc = RETIRE;
                } else if ret == pr.key {
                    t.procs[p].pc = C5POST;
                } else {
                    t.procs[p] = end;
                }
                out.push((format!("{n}: C7 for {}", g(k)), t, 0));
            }
            RETIRE => {
                if s.act == pr.key && s.ret == 0 {
                    t.ret = s.act;
                    t.act = 0;
                    if pr.c4 {
                        t.c4_retired |= 1 << k;
                    }
                }
                t.procs[p].pc = C5POST;
                out.push((format!("{n}: retire({})", g(k)), t, 0));
            }
            DROP => {
                let mut v = 0;
                if s.ret == pr.key {
                    t.ret = 0;
                    if s.hub[k as usize].status != RETIRED {
                        v |= 1 << GH_I10;
                    }
                }
                t.procs[p] = end;
                out.push((format!("{n}: drop({})", g(k)), t, v));
            }
            _ => unreachable!(),
        }
    }

    pub fn explore(bugs: Bugs, stop_on: Option<usize>) -> GhRun {
        let init = S {
            next_code: 1,
            putback: 1,
            runs: RUNS,
            ..S::default()
        };
        let mut index: HashMap<S, u32> = HashMap::new();
        let mut parent: Vec<(u32, String)> = vec![(0, String::new())];
        let mut found: Vec<Option<Vec<String>>> = vec![None; NAMES.len()];
        let mut queue = VecDeque::new();
        index.insert(init.clone(), 0);
        queue.push_back((0u32, init));
        let mut buf = Vec::new();
        let mut transitions = 0u64;
        let trace = |parent: &[(u32, String)], mut id: u32| {
            let mut v = Vec::new();
            while id != 0 {
                v.push(parent[id as usize].1.clone());
                id = parent[id as usize].0;
            }
            v.reverse();
            v
        };
        'bfs: while let Some((id, s)) = queue.pop_front() {
            assert!(
                index.len() <= GH_STATE_CAP,
                "bound: the GitHub search passed {GH_STATE_CAP} states; shrink it"
            );
            successors(bugs, &s, &mut buf);
            for (label, t, tv) in buf.drain(..) {
                transitions += 1;
                for (k, slot) in found.iter_mut().enumerate() {
                    if tv & (1 << k) != 0 && slot.is_none() {
                        let mut tr = trace(&parent, id);
                        tr.push(label.clone());
                        *slot = Some(tr);
                    }
                }
                if !index.contains_key(&t) {
                    let tid = parent.len() as u32;
                    parent.push((id, label));
                    let sv = check(&t);
                    for (k, slot) in found.iter_mut().enumerate() {
                        if sv & (1 << k) != 0 && slot.is_none() {
                            *slot = Some(trace(&parent, tid));
                        }
                    }
                    index.insert(t.clone(), tid);
                    queue.push_back((tid, t));
                }
                if let Some(k) = stop_on {
                    if found[k].is_some() {
                        break 'bfs;
                    }
                }
            }
        }
        GhRun {
            states: index.len(),
            transitions,
            found,
        }
    }

    pub fn render(found: &[Option<Vec<String>>]) -> String {
        let mut s = String::new();
        for (k, f) in found.iter().enumerate() {
            if let Some(tr) = f {
                s.push_str(&format!("\n{}\n", NAMES[k]));
                for (i, l) in tr.iter().enumerate() {
                    s.push_str(&format!("  {}. {}\n", i + 1, l));
                }
            }
        }
        s
    }

    pub const I2_INDEX: usize = GH_I2;
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn github_rows_h3_h6() {
    let _one_at_a_time = serial();
    let start = Instant::now();
    let run = github::explore(github::Bugs::default(), None);
    eprintln!(
        "[votes model] GitHub rows H3-H6: {} states, {} transitions, {:.1} s; bounds: 1 machine, \
         2 processes, {} runs, 2 key generations, 2 codes, 1 old key file put back, 2 requests in flight",
        run.states,
        run.transitions,
        start.elapsed().as_secs_f64(),
        github::RUNS
    );
    let report = github::render(&run.found);
    assert!(
        report.is_empty(),
        "GitHub rows: violations found (shortest traces):\n{report}"
    );
}

#[test]
fn planted_h2_keeps_pending_code_is_found() {
    let _one_at_a_time = serial();
    let bugs = github::Bugs {
        h2_keeps_pending: true,
    };
    let run = github::explore(bugs, Some(github::I2_INDEX));
    eprintln!(
        "[votes model] planted: H2 keeps the pending code: {} states{}",
        run.states,
        github::render(&run.found).replace('\n', "\n    ")
    );
    assert!(
        run.found[github::I2_INDEX].is_some(),
        "the explorer must find a pending code stored under a retired voter"
    );
}
