//! Exhaustive state-space explorer for "arena votes, variant B"
//! (`.collab/arena/votes-b.md`, section 10 steps 2 and 3). Written from draft 7 of the text;
//! the erratum that froze it changed none of the rows modelled here.
//!
//! This file is an abstract model of the text's two transition tables - C3 (section 5, rows
//! C0-C7 and notes a-h) and the hub (section 6, rows H1-H6 and the merge rule) - and a
//! breadth-first search over every reachable state, with the invariants I1..I13, G5 as stated
//! (G5S) and the fair end of section 10 (G5) checked after every step. Its purpose is to find
//! counterexamples to the guarantee G1..G7 inside the stated scope. A violation it reports is
//! a finding against the text (or against this crate's merge, below), not a defect of this
//! file; the rules below follow the text as written, and every place where the text left a
//! choice open is marked `AMBIGUOUS:`.
//!
//! The hub's merge of a case message is not modelled here: the explorer steps through this
//! crate's `c3_votes::merge` (`Cfg::hub_merge`), through an adapter (`mod adapter`) that maps
//! the model's token bits, outcome codes and token bound to the crate's tokens, outcomes and
//! `Limits`. The oracle of I1 - the hub's state as a function of the SET of accepted messages
//! (G3) - stays this file's own and calls nothing of the crate: it is the second
//! implementation the crate's merge is compared with after every step.
//!
//! The hub's rows are both: the model has its own (the independent side), and on every hub
//! transition the explorer takes, the crate's rows (`CrateRows`: `hub_step`, `h6_confirm`,
//! `remove_run_out`) run on the same input through a second adapter (`mod hubrows` and the
//! comparison functions) and must give the model's successor - the voter, its case, which
//! code values it holds - and the model's answer, read by this file's own reader (invariants
//! HUB and GH-CRATE). The clock is the adapter's: an attempt in time is compared at its issue
//! second and at its last second in time (`until`), a run-out one at `until + 1`. Where the
//! model branches over the pool of code values, each value is offered in turn: the crate must
//! give the model's branch for a value the model offers and `DrawAgain` for one it does not.
//! The comparison is memoised per input (the rows are pure); each search prints the number of
//! distinct compared inputs per row. Not in the model, so covered by the crate's vectors only:
//! caps, `429`, `403`, `413`/`400`/`401`, a hub without the account secret (`404`), a voter
//! with both cases and an account, more than one case per voter, and the clock beyond the
//! three values above.
//!
//! The client's rows are compared the same way (`votes_model/client.rs`: the adapter,
//! `ClientRows`, the memo; invariants CLIENT and GH-CLIENT): on every C3 transition the explorer
//! takes, the row of `c3_votes_client::rows` on the same input must give the named result that the
//! model's own rule gives - and where the model's answer is "nothing", which is no step, it is
//! compared all the same:
//! - a run starts: `key_view`, `usable`, `make`, `c1`, `c2`, `c2_write` (its refusals), `c4`
//!   (round 1), and `c0` - which folders and files go, the whole set of messages it sends (the
//!   model sends one per run), C5 or not, nothing - for a run of either intake;
//! - `make` with the lock as it is, `c1`; C1e's end-read (`c1e`); C2's write (`c2_write`);
//! - an answer to a case message and to a `forget` (`on_answer`, `c4_after`); C7 (`c7`);
//!   `retire` and `drop` with the lock as it is, and where C4 goes after each (`c4_after`);
//!   every later read of C4 and its zero end (`c4`, as round 2 and as round 8); the key C5 signs
//!   with, read at the POST (`c4`, or the `c5` of `c0`).
//!
//! `client::CELLS` lists every named result and the searches that compare it at least once; each
//! search asserts its part of that table, so a row no search reaches cannot look like a pass. The
//! comparison adds no state and no transition. Beside the model's own files the adapter puts what
//! the model does not have (R44, F05-7), on the same step, each with a planted spoil the search
//! finds - the expected result is the model's, with the rule for the file put beside it:
//! - a key read that failed in place of the model's at every C0, C2 and C2 write: the lock not
//!   got (E1), the file read first holding no key, `arena.key.retiring` that cannot be read (R12) -
//!   the step does nothing;
//! - at C0 under a usable key, at C2's write and at every answer to a case message, the model's
//!   file read as one that cannot be read, as one that holds no message, beside its pair (E10),
//!   beside an `.ok` that cannot be read or holds no message;
//! - at every queued write, `prune` over the folder as the model has it after the write, and an
//!   acknowledged snapshot of the new one's tokens but its last - alone (K6), beside a file of its
//!   name (R44), unread.
//!
//! What it does not cover, because the model does not have it, and the vectors of
//! `crates/c3-votes-client/vectors/rows.json` that do:
//! - the other rows on a key-state read that fails or meets a file that holds no key or cannot be
//!   read: `rows-*-no-lock*`, `rows-*-failed*`, `rows-*-no-key*`, `rows-*-unreadable`. The
//!   model's reads see the files whoever holds the lock - also between the two halves of a
//!   `drop` - so the adapter hands them over as reads that got it; only `make`, `retire` and
//!   `drop` meet a held lock. (What a failed read then does, the model has under other names: a
//!   sender or a C2 that never started, a C4 or a C7 that died, C1x's reply without a mark);
//! - sequences through the files put beside the model's: the model puts a folder back whole, so
//!   the pair of E10 never is there, and its files are all messages that can be read (the
//!   client's own `tests/rows.rs` and the edge's tests have such sequences);
//! - due times (the model's queued messages are all due): `rows-c0-due-*`; the sender's try-lock
//!   and a run that is not allowed (`rows-c0-try-lock-held`, `rows-c0-not-allowed`,
//!   `rows-allowed-*` - the model's runs start allowed or not);
//! - a refusal for good, `409`, `404`, `429`: `rows-on-answer-*`; the sender's `stops`:
//!   `rows-stops-*`. C4's read after its eighth round (R29; the model counts no rounds):
//!   `rows-c4-round-9-*`. How two addresses compare (two fixed ones here): `rows-usable-*`;
//! - `prune` as a step of the model: here any one `.ok` file may go, as a damage step;
//! - C6, which this model does not step against the client (its rows are `c3_votes_client::github`,
//!   checked by `github.json`; R23 is lifted by R48); what the run does between C7's `retire(j)` and its
//!   `forget`, which no row decides (the model reads the retiring file again, as C5 says); and the
//!   closing sequence of the fair end, which is no transition of a search.
//!
//! Twice the client knowingly does less than C0's "C3 for every due message": its sender stops at
//! the first no-answer, `503` or `429`, and after ten seconds (ruling R13). What it did not reach
//! stays queued: here that is a sender that died - the model's sends one message per run, so a run
//! that did not start, or one that gave up waiting - and search 1 has both.
//!
//! Abstractions: no files, no network, no crypto. One task with one case. Tokens are bits
//! (three replies r1..r3 and three history events e1..e3), keys are generation numbers g1, g2,
//! a message is (generation, payload) interned to a small id, and its name is that id. A
//! message carries the SENT outcome (section 1: empty unless the case is whole under its key).
//! A `200` that is not confirmed (section 7: `ok` not true, a member missing, ...) is the same
//! step as a lost answer. Bounded steps (budgets) keep the space finite: they are printed with
//! the result.
//!
//! All bounds at once (`Cfg::full`) do not fit one search, so nine `search_*` tests split them.
//! Each has every rule and the features one group of invariants needs; every invariant is
//! checked in every search. Common to all: M1 has two process slots (interchangeable, stored in
//! sorted order: symmetry reduction) and M2 one; a folder holds 6 entries; 4 requests can be in
//! flight; C1e's end-read and ledger write are two steps; at most two key generations; one
//! intake unless named. A violation reached only after a lost key file ("Not promised" 2) is
//! listed apart. The fair end (G5) is closed once for every rules number a build can have.
//! States, transitions and seconds of one run of all eleven searches together (release
//! profile of the test command, one thread; with other sessions busy some take up to twice as
//! long; the comparison with the client's rows is some 40 % on top in searches 2 and 3) - each
//! search is complete, none hits the cap:
//!
//! | Search | Bounds | What it is for | States | Transitions | Time |
//! |---|---|---|---|---|---|
//! | 1 keys and deletion | 2 generations, 3 replies, 1 event, rules 1, damage 2 on folders (lost, one `.ok` lost, kept, put back), deaths, C2 runs 2, runs 6, one machine | C0-C7 on one machine: C4 going round, a sender's C5, C7, the lock, deaths; I2, I5, I6, I6L, I8-I12 | 447,423 | 1,876,432 | 4 s |
//! | 2 a second machine | 2 generations, 2 replies, 1 event, W1+W2, rules 1..2, M2 runs every program, 1 copy of M1's home, no sender starts while a key is retiring, C2 runs 1, runs 5 | `forget` on either machine with a copied key; I1-I12 across machines | 3,438,703 | 17,704,615 | 49 s |
//! | 3 counting | 1 generation, 2 replies, 3 events (fixed order per copy), W1+W2 joined, rules 1..2, over above 4 tokens, no sender while retiring, C2 runs 3, runs 6, one machine | I1, I3, G5S, G5 with `forget` at any point; reaches the reviewer's `over` trace (A at the bound, then B = over) and F10-1 (a case not whole, its empty snapshot accepted alone: `empty`) | 2,106,860 | 10,352,297 | 30 s |
//! | 4 counting with folder damage | 1 generation, 2 replies, 2 events, rules 1..2, over above 3 tokens, damage 2 on folders (as search 1), no sender while retiring, C2 runs 2, runs 5, one machine | I1, I3, I4, G5S, G5, I7 | 1,040,774 | 5,494,657 | 12 s |
//! | 5 two machines counting | 1 generation, 2 replies, 2 events, rules 1..2, M2 only reads and sends, 1 copy of M1's home, the G6 witness ghost, no sender while retiring, C2 runs 2, runs 5 | I1, I3, I5, G5S on two machines; must reach G6's "a vote under k counts until H2" (a mark written on M1 after `retire(k)`, counted through M2) | 1,113,140 | 5,350,591 | 12 s |
//! | 6 a lost key file | 2 generations, 2 replies, 1 event, rules 1, 1 damage step (a key file lost), C2 runs 1, runs 6, one machine | safety after "Not promised" 2 | 295,881 | 1,094,246 | 2 s |
//! | 7 two intakes | 2 generations, 2 replies, 1 event, rules 1..2, a run configured for intake A or B, C2 runs 1, runs 5, one machine | usability (C1, C2, C0 - a sender of the other intake over a queued file sends nothing), `make` names the run's intake, C4/C5 to the key's intake; I10, I12, I13 | 101,715 | 332,736 | 1 s |
//! | 8 key files put back | 2 generations, 2 replies, 1 event, rules 1, damage 2 on key files (keep a copy, put one file back), deaths, C2 runs 1, runs 6, one machine | both key files present (an old retiring file beside a newer key), an old key over a newer one (lost); C4 going round, I8, I10-I12, I6L | 1,406,024 | 6,168,340 | 10 s |
//! | 9 a size that stops binding | 1 generation, 2 replies, 2 events, W1+W2 joined, rules 1..2, a snapshot is `over` with e1 and without e2 (the hub's token bound never binds), no sender while retiring, C2 runs 3, runs 6, one machine | F10-5: G5 at the fair end with all its conditions where `over` is not monotone; must reach `over` accepted beside an ordinary closing snapshot | 893,833 | 4,299,296 | 9 s |
//! | GitHub rows H3-H6 | 1 machine, 2 processes, 4 runs, 2 generations, a pool of 2 code values issued again once no stored attempt holds them (a run-out attempt holds its value until (E3) at the voter's next request or the sweep removes it), 2 nonces, 1 poll per attempt, 1 old key file put back, 2 requests in flight | H3-H6 with a nonce per attempt and values that come back: nothing attached to a retired or unknown voter, H6 changes only the voter that holds the typed value as its pending code then, a confirmation records the nonce its code was given for; GH-I8, GH-I10, GH-CRATE; must reach "Not promised" 12 between two voters | 1,873,238 | 9,162,217 | 16 s |
//! | GitHub, one attempt sends `link` twice | as above, 3 runs, `link` sent again with the same nonce while the first is in flight | H3 "pending with x, in time: the same code" | 988,805 | 5,268,534 | 7 s |
//!
//! The eleven exhaustive searches are `#[ignore]`d: a default `cargo test` runs only the planted
//! tests and the adapter's tests. Run the searches (about three minutes, about 1 GB) with
//! `CARGO_PROFILE_TEST_OPT_LEVEL=2 cargo test -p c3-votes --test votes_model -- --ignored --nocapture`
//! whenever the tables of `votes-b.md`, this crate's merge or hub rows or the client's rows
//! change.
//!
//! The GitHub rows H3-H6 are explored in two smaller searches (`mod github`).
//! The `planted_*` tests plant a known bug into a copy of the rules and require the explorer
//! to find it: a model that cannot fail proves nothing. They cover I1 (four rule changes of
//! the merge, each a wrapper that spoils the crate's result: `mod spoiled`), I2, I4, I6L,
//! I8-I13, G5S (with the reviewer's `over` trace), G5 (draft 6's fair-end check where `over`
//! stops binding), GH-I2, the dead code, and the comparison with the crate's rows: HUB (H1
//! merging for a retired voter) and GH-CRATE (`forget` keeping a pending code, `link` leaving
//! the replaced code alive, `link_status` saying `pending` for a run-out attempt, (E3)
//! skipped, H6 confirming a run-out code), each a wrapper that spoils the crate's row
//! (`mod spoiled_rows`). `client::tests` does the same for CLIENT: at least one wrapper per
//! function of `ClientRows` (`client::spoiled`), found on the row it spoils.

use c3_votes::{
    Account, AccountHash, CaseContent, CaseId, CaseMessage, CaseState, Code, CodeCandidate, H6Step,
    HubContext, HubResult, Limits, Month, Payload, StoredCase, Verified, Voter as CVoter,
    VoterRead,
};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::time::Instant;

#[path = "votes_model/client.rs"]
mod client;
use client::{ClientRows, Files, CLIENT_ROWS};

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
/// Request flag: sent to the intake the key does NOT name (only a planted bug does that).
const OTHER_INTAKE: u16 = 0x400;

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
/// C4 goes round (note b): read the key state again and go on from it.
const PC_C4_READ: u8 = 13;

// Process flags.
const F_ALLOWED: u8 = 1;
/// The run started after this machine renamed the key it read to retiring, and no key file
/// was put back on this machine since (G6: "on the machine where the deletion was asked, and
/// while its key files are as C3 left them").
const F_AFTER_LIVE: u8 = 2;
/// The run is a C4 command (`c3 arena --forget` / `c3 forget-me`).
const F_C4: u8 = 32;
/// The run is configured for intake B (else A).
const F_INTAKE_B: u8 = 64;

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
const I11: usize = 11;
const I12: usize = 12;
const G5S: usize = 13;
const G5: usize = 14;
const I13: usize = 15;
const HUB: usize = 16;
const CLIENT: usize = 17;
const NINV: usize = 18;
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
    "I10 (G6, C5): a key file was dropped while the hub of the key's intake still holds a case of that key (its `forget` was not applied there)",
    "I11 (C0): from a state with a retiring key, one sender run alone does not reach `drop`",
    "I12 (C4, note b): a C4 run ended zero while a key file is left on its machine, or a key it found is not retired at the hub of its intake",
    "G5S (G5 as stated): an accepted snapshot whose preconditions hold (no token it lacks, no higher rules number, no other sent outcome at its tokens and number, no `over`) is not the hub's state; or an accepted `over` and the case is not over",
    "G5 (fair end, section 10): after the closing sequence the hub's state of the case is not what G5 with all its conditions - or, where a condition fails, G3/G4 and \"Not promised\" 11 - say it is",
    "I13 (C0, F10-2): the sender of an allowed run whose active key is not usable POSTed something, removed a folder or changed a queued file",
    "HUB (section 6, the crate's rows): on a hub transition the crate's `hub_step` gives another successor or answer than the model's row for the same input",
    "CLIENT (sections 4, 5 and 7, the client's rows): on a C3 transition a row of `c3_votes_client::rows` gives another result than the model's own rule for the same input",
];

// ------------------------------------------------------------------ configuration

/// Bugs planted into a copy of the rules, for the self-test of the explorer.
#[derive(Clone, Copy, Default)]
struct Bugs {
    /// H1 merges a case message of a retired voter instead of answering `410 retired`.
    hub_ignores_retired: bool,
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
    /// C0 as an earlier text had it: in state retiring the sender sends the `forget` only when
    /// it finds a due message.
    sender_needs_due: bool,
    /// C4 stops after its first `drop` and reports zero (no round, note b).
    c4_stops_after_drop: bool,
    /// C5 sends the `forget` to the intake the RUN is configured for, not the key's.
    c5_to_run_intake: bool,
    /// G5 checked without its precondition "the hub accepted no `over`".
    g5_without_over: bool,
    /// The fair-end check of draft 6 (F10-5): the closing read uses the highest rules number,
    /// and the hub's state must be `one` of the closing snapshot's sent outcome - or `over`
    /// when that snapshot says so - whatever the hub accepted before.
    old_fair_end: bool,
    /// C0 of a run configured for the intake the active key does not name sends as if the
    /// key were usable.
    c0_ignores_usable: bool,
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
    /// A snapshot with more tokens than this is `over`, and so is a case at the hub whose
    /// union has more (the text's 1024 tokens, shrunk to the model).
    over_bound: u8,
    /// Besides the token bound, a snapshot is `over` when its evidence holds event e1 and not
    /// e2: a limit of units, players or body bytes (section 7, form 2) that a later judgment
    /// can make the case stop breaking (F10-5: 201 units, then a judgment that makes it 200).
    /// Off: `over` follows the token count alone, which only grows.
    over_shrinks: bool,
    /// Local damage steps per trace (folder lost, a copy kept, a copy put back, key lost).
    damage: u8,
    /// Damage kinds: message folders (lost, put back), key files put back, key files lost.
    dmg_folder: bool,
    dmg_key: bool,
    dmg_lose: bool,
    /// M2 runs every program; off: M2 only reads (C2) and sends (C3).
    m2_full: bool,
    /// Intakes a run can be configured for (1: A only; 2: A or B).
    intakes: u8,
    /// A sender starts while a key is retiring (row C0: C5). Off: no such run starts - a bound
    /// on which runs happen, not a change of a rule; I11 checks that run from every state
    /// either way.
    sender_c5: bool,
    /// Keep the ghost of the G6 witness (`late_vote_counted`): which replies were marked on M1
    /// after `retire` there. A ghost only - it splits states, so one search keeps it.
    late_witness: bool,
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
    /// The hub's merge of a case message: the crate's `c3_votes::merge`; a planted test puts
    /// a wrapper from `mod spoiled` here.
    hub_merge: Merge,
    /// The crate's hub rows the model's rows are compared with (`CRATE_ROWS`; a planted test
    /// puts wrappers from `mod spoiled_rows` here).
    hub_rows: CrateRows,
    /// The crate's client rows the model's C3 is compared with (`CLIENT_ROWS`; a planted test
    /// puts wrappers from `client::spoiled` here).
    client_rows: ClientRows,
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
            over_shrinks: false,
            damage: 2,
            dmg_folder: true,
            dmg_key: true,
            dmg_lose: true,
            keep_once: false,
            m2_full: true,
            intakes: 1,
            sender_c5: true,
            late_witness: false,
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
            hub_merge: c3_votes::merge,
            hub_rows: CRATE_ROWS,
            client_rows: CLIENT_ROWS,
        }
    }

    /// Search 1, keys and deletion on one machine: two generations, two processes, `forget`
    /// at any point (C4 going round, a sender's C5), C7, the lock, deaths, message folders
    /// lost, kept or put back. Records small: one copy, one event, rules 1. Key files put back
    /// are search 8.
    fn keys() -> Self {
        Cfg {
            events: 1,
            w2: false,
            rules: 1,
            reads: 2,
            dmg_key: false,
            dmg_lose: false,
            m2: false,
            copies: 0,
            runs: 6,
            ..Cfg::full()
        }
    }

    /// Search 8, key files put back on one machine, each file alone (two damage steps: keep a
    /// copy, put one file back): an old `arena.key.retiring` beside a newer active key, an old
    /// `arena.key` beside a retiring one or over a newer one (lost); C4 going round, a
    /// sender's C5, C7, deaths. Two generations, two replies, one event, rules 1, one C2 run.
    fn key_files() -> Self {
        Cfg {
            replies: 2,
            events: 1,
            w2: false,
            rules: 1,
            reads: 1,
            damage: 2,
            dmg_folder: false,
            dmg_key: true,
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
    /// sending is search 5. No sender starts while a key is retiring (searches 1 and 8).
    fn second_machine() -> Self {
        Cfg {
            replies: 2,
            events: 1,
            reads: 1,
            damage: 0,
            deaths: false,
            sender_c5: false,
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
            sender_c5: false,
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
            sender_c5: false,
            runs: 5,
            ..Cfg::full()
        }
    }

    /// Search 5, two machines counting: M2 reads its own copy W2 and sends under the copied
    /// key (it runs nothing else here; search 2 has M2's other programs); one generation, two
    /// replies, two events, two rules numbers. Keeps the ghost of the G6 witness.
    fn machines() -> Self {
        Cfg {
            gens: 1,
            replies: 2,
            events: 2,
            event_order: true,
            damage: 0,
            deaths: false,
            m2_full: false,
            sender_c5: false,
            late_witness: true,
            reads: 2,
            runs: 5,
            ..Cfg::full()
        }
    }

    /// Search 7, two intakes: a run is configured for intake A or B; a key names the intake
    /// of the run that made it; one machine, two generations, two replies, one event.
    fn intakes() -> Self {
        Cfg {
            replies: 2,
            events: 1,
            w2: false,
            rules: 2,
            reads: 1,
            damage: 0,
            m2: false,
            copies: 0,
            deaths: false,
            intakes: 2,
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

    /// Search 9, a size that stops binding while the evidence grows (F10-5): a snapshot is
    /// `over` when it holds e1 and not e2, so `over` can be accepted and a later judgment (e2)
    /// make the closing snapshot ordinary. The hub's own token bound never binds here (four
    /// tokens at most). One machine, one generation, two replies, two copies that are
    /// joined, two rules numbers.
    fn over_shrinking() -> Self {
        Cfg {
            gens: 1,
            replies: 2,
            events: 2,
            event_order: true,
            over_bound: 6,
            over_shrinks: true,
            damage: 0,
            m2: false,
            copies: 0,
            deaths: false,
            sender_c5: false,
            reads: 3,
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
            over_shrinks: false,
            damage: 0,
            dmg_folder: false,
            dmg_key: false,
            dmg_lose: false,
            keep_once: false,
            m2_full: true,
            intakes: 1,
            sender_c5: true,
            late_witness: false,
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
            hub_merge: c3_votes::merge,
            hub_rows: CRATE_ROWS,
            client_rows: CLIENT_ROWS,
        }
    }

    fn describe(&self) -> String {
        format!(
            "key generations {}, replies {}, events {} (fixed order per copy {}), second copy W2 {}, \
             rules numbers 1..={}, \
             over when more than {} tokens (and when e1 without e2: {}), \
             damage steps {} (folders {}, key put back {}, key lost {}, \
             one kept copy that is no damage step {}), C2 runs {}, runs {}, \
             home copies to M2 {}, second machine {} (every program {}), orphan requests applied twice {}, \
             waiting requests applied twice {}, process deaths {}, C1e in one step {}, convergence {}, \
             intakes {}, a sender starts while a key is retiring {}, G6 witness ghost {}; \
             M1 has 2 process slots, M2 has 1; folder capacity {}, orphan requests {}",
            self.gens,
            self.replies,
            self.events,
            self.event_order,
            self.w2,
            self.rules,
            self.over_bound,
            self.over_shrinks,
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
            self.intakes,
            self.sender_c5,
            self.late_witness,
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
/// Rules number 1 lists models A and B (C3's closed list of that build); rules number 2 lists
/// A, B and C.
fn listed(rules: u8, reply: usize) -> bool {
    rules == 2 || reply != 2
}

/// Which outcome `evidence_outcome` puts into the payload.
#[derive(Clone, Copy, PartialEq)]
enum Out {
    /// The sent outcome (section 1).
    Sent,
    /// The planted bug `c2_players_not_whole`: the whole-case check skipped.
    NotWholeBug,
    /// The stage-1 result (`case_vote` over every model of the case, whole or not, listed or
    /// not): only for the witness of F10-1.
    Stage1,
}

/// The outcome C2 puts into a snapshot under these rules.
fn c2_out(cfg: &Cfg) -> Out {
    if cfg.bugs.c2_players_not_whole {
        Out::NotWholeBug
    } else {
        Out::Sent
    }
}

/// Section 7, form 2: the snapshot is `over` - more tokens than the bound, or (search 9) a
/// limit of units, players or bytes that the evidence breaks while it holds e1 and not e2.
fn snapshot_over(cfg: &Cfg, seen: u8) -> bool {
    let e1 = 1u8 << 3;
    seen.count_ones() > u32::from(cfg.over_bound)
        || (cfg.over_shrinks && seen & e1 != 0 && seen & E2 == 0)
}

/// The snapshot of the model, a pure function of (evidence, rules number, the key whose marks
/// are read). `None`: no snapshot at all (the case is not mine, not contested or not decided
/// under that key). The payload carries the SENT outcome (section 1, draft 7): the vote
/// `case_vote` gives when the case is whole under the key, the stage-1 result has a duel, and
/// the model of every player is on the closed list of that rules number; otherwise Empty.
/// Outcome codes: 0 = Empty; else 1 + players + 8*variant + 16*(rules number 2): players =
/// every model among the replies (at least two make a duel); variant A after a decision (e1),
/// B after a further decision (e2), no duel again after e3; units are counted another way
/// under each rules number. Every event counts as a coordinator's event, so "decided" = at
/// least one event.
fn evidence_outcome(
    cfg: &Cfg,
    seen: u8,
    rules: u8,
    g: u8,
    marks: &[u8; 3],
    out: Out,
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
    if snapshot_over(cfg, seen) {
        return Some(payload(0, rules, true, 0));
    }
    let whole = (0..3).all(|i| !has(i) || marked(i));
    let all_listed = (0..3).all(|i| !has(i) || listed(rules, i));
    let vote = r.count_ones() >= 2 && e & E3 == 0;
    let sent = match out {
        Out::Sent => whole && all_listed,
        Out::NotWholeBug => all_listed,
        Out::Stage1 => true,
    };
    let code = if vote && sent {
        1 + r + if e & E2 != 0 { 8 } else { 0 } + if rules == 2 { 16 } else { 0 }
    } else {
        0
    };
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
    /// C4 (ghost for I12): the keys it found on its machine (bit g).
    found: u8,
}

/// The hub of a key's intake, for that key. Every request signed with a key goes to the
/// intake the key names (section 1, "usable"), so a key's cases are only ever at that hub;
/// the other intake sees nothing of the key unless a planted bug sends it there (`other`).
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
    /// Key g names intake B (bit g), else A; fixed by `make`.
    kintake: u8,
    /// The intake key g does NOT name has retired that voter (bit g): only a planted bug sends
    /// anything there.
    other: u8,
    /// Ghost (witness of G6): reply i was marked under the key of M1 after M1 recorded the
    /// deletion of that key (bit i).
    late: u8,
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
            kintake: 0,
            other: 0,
            late: 0,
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

/// The intake a run is configured for (0 = A, 1 = B).
fn run_intake(flags: u8) -> u8 {
    u8::from(flags & F_INTAKE_B != 0)
}

/// The intake key g names (fixed by `make`).
fn key_intake(s: &State, g: u8) -> u8 {
    (s.kintake >> g) & 1
}

/// Section 1, "usable": the active key, and it names the intake this run is configured for.
fn usable(s: &State, view: u8, flags: u8) -> Option<u8> {
    kv_active(view).filter(|&g| key_intake(s, g) == run_intake(flags))
}

/// Row C0 in state retiring(k): C5, "whatever the folders hold". The planted earlier rule
/// sends the `forget` only when the sender finds a due message.
fn c0_retiring_sends(cfg: &Cfg, h: &Home) -> bool {
    !cfg.bugs.sender_needs_due || h.folder.iter().any(|&e| e != 0 && e & OK == 0)
}

/// I11: from a state with a retiring key on machine m, one allowed sender run alone - no
/// other run (so no lock is held), the hub answering every request, no answer lost - reaches
/// `drop`: the retiring file is gone at its end. It runs the model's own steps (C0, C5, the
/// hub's H2, `drop`). Nothing is promised after a lost key ("Not promised" 2).
fn sender_alone_drops(cfg: &Cfg, it: &Interner, s: &State, m: usize) -> bool {
    if s.home[m].ret == 0 || s.np2 || (m == 1 && !cfg.m2_full) {
        return true;
    }
    let p = if m == 0 { 0 } else { 2 };
    let mut u = s.clone();
    u.procs = [Proc::default(); 3];
    u.lock = [0; 2];
    let mut out = Vec::new();
    let intakes: &[u8] = if cfg.intakes == 2 && cfg.bugs.c5_to_run_intake {
        &[0, F_INTAKE_B]
    } else {
        &[0]
    };
    let cfg = &Cfg {
        sender_c5: true,
        ..*cfg
    };
    sender_start(cfg, it, &u, p, intakes, &mut out);
    let Some((_, t, _)) = out.drain(..).next() else {
        return false;
    };
    u = t;
    for _ in 0..8 {
        if u.procs[p].prog == IDLE {
            break;
        }
        out.clear();
        busy_steps(cfg, it, &u, p, &mut out);
        hub_steps(cfg, it, &u, 3, &mut out);
        let next = out.drain(..).find(|(st, _, _)| match *st {
            Step::Die { .. } | Step::Timeout { .. } | Step::AnswerLost { .. } => false,
            Step::HubOrphan { .. } => false,
            Step::HubProc { p: q, .. } => q as usize == p,
            _ => true,
        });
        match next {
            Some((_, t, _)) => u = t,
            None => return false,
        }
    }
    u.procs[p].prog == IDLE && u.home[m].ret == 0
}

/// I12: a C4 run ends zero (note b: it found a key, every `forget` it sent was confirmed, no
/// key file is left). Then no key file is left on its machine, and every key it found there
/// is retired at the hub of its intake. Not checked after a lost key ("Not promised" 2: what
/// a lost key sent stays at the hub).
fn c4_zero_end(s: &State, m: usize, found: u8) -> u32 {
    if s.np2 {
        return 0;
    }
    let h = s.home[m];
    let left = h.act != 0 || h.ret != 0;
    let unretired =
        (0..MAX_GENS as u8).any(|g| found & (1 << g) != 0 && s.hub[g as usize].status != RETIRED);
    if left || unretired {
        1 << I12
    } else {
        0
    }
}

/// I10: the hub of g's intake has applied the `forget` of g, or holds no case of g and none
/// can still reach it (no case message of g in flight or waiting for an answer).
fn forgotten_where_held(it: &Interner, s: &State, g: u8) -> bool {
    let hub = s.hub[g as usize];
    if hub.status == RETIRED {
        return true;
    }
    let of_g = |r: u16| r != 0 && r & FORGET == 0 && it.get(r & 0xff).0 == g;
    hub.status != LIVE
        && !s.net.iter().any(|&r| of_g(r))
        && !s.procs.iter().any(|pr| pr.pc == PC_WAIT && of_g(pr.req))
}

/// `retire(k)`'s condition (section 4): "`arena.key` holds k and there is no
/// `arena.key.retiring`".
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

/// The merge the hub runs on a case message, with the crate's signature: the crate's own
/// `c3_votes::merge`, or in a planted test a wrapper that spoils its result (`mod spoiled`).
type Merge = fn(Option<&CaseState>, u64, &CaseContent, &Limits) -> CaseState;

/// The merge rule of section 6 (items 1-3), run by the crate: the stored case and the message
/// go to `cfg.hub_merge` through the adapter, and its result comes back the same way.
fn merge(cfg: &Cfg, h: &mut Hub, pl: u16) {
    let stored = adapter::case_state(h);
    let (rules, content) = adapter::content(pl);
    let limits = adapter::limits(cfg.over_bound);
    let merged = (cfg.hub_merge)(stored.as_ref(), rules, &content, &limits);
    let (tag, u, v, c) = adapter::hub_case(&merged);
    h.tag = tag;
    h.u = u;
    h.v = v;
    h.c = c;
}

/// The adapter between the model's packed values and the crate's types.
/// - Tokens: bit i of the model's token bits (r1..r3, e1..e3) is the token whose eight bytes
///   are i + 1, big-endian.
/// - Outcomes: code 0 is the empty outcome. Code `1 + r + 8 * hi` (r: the reply bits, at
///   least two of them - a sent outcome with players has a duel) has one player per reply,
///   models `model-a`, `model-b`, `model-c` for r1, r2, r3, and `hi + 1` units, all proven
///   by the first player. Two codes are equal exactly when their outcomes are.
/// - A stored case: absent is `None`, `over` is `CaseState::Over`, `(U, V, C)` is
///   `CaseState::Open` with C = nothing, disputed or `one` of the outcome of its code.
/// - Limits: the model's bound (`Cfg::over_bound`: "more than this many tokens is `over`") is
///   `Limits::max_tokens`; the other limits stay the production ones, far above any outcome
///   the model makes.
mod adapter {
    use super::{p_code, p_over, p_rules, p_seen, Hub, ABSENT, DISPUTED, NOTHING, OVER, PRESENT};
    use c3_votes::{CaseContent, CaseState, Limits, Merged, Outcome, Player, Token};
    use std::collections::BTreeSet;

    /// The model names of replies r1, r2, r3.
    const MODELS: [&str; 3] = ["model-a", "model-b", "model-c"];
    /// The model's token bits: r1..r3, e1..e3.
    const TOKEN_BITS: u8 = 6;

    pub fn tokens(bits: u8) -> BTreeSet<Token> {
        (0..TOKEN_BITS)
            .filter(|i| (bits >> i) & 1 == 1)
            .map(|i| Token((u64::from(i) + 1).to_be_bytes()))
            .collect()
    }

    pub fn bits(tokens: &BTreeSet<Token>) -> u8 {
        tokens.iter().fold(0, |acc, t| {
            let n = u64::from_be_bytes(t.0);
            assert!(
                (1..=u64::from(TOKEN_BITS)).contains(&n),
                "adapter: the crate returned a token the model never made: {t:?}"
            );
            acc | 1 << (n - 1)
        })
    }

    pub fn outcome(code: u8) -> Outcome {
        if code == 0 {
            return Outcome::EMPTY;
        }
        let k = code - 1;
        let r = k & 0b111;
        let units = u32::from(k >> 3) + 1;
        let players: Vec<Player> = (0..3)
            .filter(|i| (r >> i) & 1 == 1)
            .enumerate()
            .map(|(j, i)| {
                let proven = if j == 0 {
                    (1..=units).collect()
                } else {
                    Vec::new()
                };
                Player::new(MODELS[i], proven, Vec::new(), Vec::new())
                    .expect("adapter: a player of a model outcome")
            })
            .collect();
        Outcome::new(units, players)
            .unwrap_or_else(|e| panic!("adapter: outcome code {code} is no outcome: {e:?}"))
    }

    pub fn code(o: &Outcome) -> u8 {
        if !o.has_players() {
            return 0;
        }
        let r = o.players().iter().fold(0u8, |acc, p| {
            let i = MODELS
                .iter()
                .position(|m| *m == p.model().as_str())
                .unwrap_or_else(|| panic!("adapter: a player the model never named: {p:?}"));
            acc | 1 << i
        });
        let hi = u8::try_from(o.units() - 1)
            .unwrap_or_else(|_| panic!("adapter: more units than the model makes: {o:?}"));
        1 + r + 8 * hi
    }

    /// A message's rules number and content.
    pub fn content(pl: u16) -> (u64, CaseContent) {
        let rules = u64::from(p_rules(pl));
        if p_over(pl) {
            return (rules, CaseContent::Over);
        }
        (
            rules,
            CaseContent::Seen {
                seen: tokens(p_seen(pl)),
                outcome: outcome(p_code(pl)),
            },
        )
    }

    /// The case part of a hub (the voter's status stays in the model).
    pub fn case_state(h: &Hub) -> Option<CaseState> {
        match h.tag {
            ABSENT => None,
            OVER => Some(CaseState::Over),
            _ => Some(CaseState::Open {
                seen: tokens(h.u),
                rules: u64::from(h.v),
                merged: match h.c {
                    NOTHING => Merged::Nothing,
                    DISPUTED => Merged::Disputed,
                    c => Merged::One(outcome(c - 2)),
                },
            }),
        }
    }

    /// The crate's case as the model's (tag, U, V, C).
    pub fn hub_case(s: &CaseState) -> (u8, u8, u8, u8) {
        match s {
            CaseState::Over => (OVER, 0, 0, NOTHING),
            CaseState::Open {
                seen,
                rules,
                merged,
            } => (
                PRESENT,
                bits(seen),
                u8::try_from(*rules)
                    .unwrap_or_else(|_| panic!("adapter: a rules number the model never made")),
                match merged {
                    Merged::Nothing => NOTHING,
                    Merged::Disputed => DISPUTED,
                    Merged::One(o) => 2 + code(o),
                },
            ),
        }
    }

    /// The limits of a model run: its token bound, the rest as in production.
    pub fn limits(over_bound: u8) -> Limits {
        Limits {
            max_tokens: usize::from(over_bound),
            ..Limits::V2
        }
    }
}

/// Planted rule changes of the merge, each a wrapper that spoils the crate's result in one
/// way (G3, G4; section 6, merge items 1-2). I1 - the crate's state against the oracle - must
/// find every one.
mod spoiled {
    use c3_votes::{merge, CaseContent, CaseState, Limits, Merged};

    /// The merge keeps the first message of a case and ignores later ones.
    pub fn keeps_first(
        case: Option<&CaseState>,
        rules: u64,
        content: &CaseContent,
        limits: &Limits,
    ) -> CaseState {
        let merged = merge(case, rules, content, limits);
        case.cloned().unwrap_or(merged)
    }

    /// A message whose tokens are a strict subset of U (at the case's rules number) counts
    /// again: its outcome becomes C.
    pub fn subset_counts_again(
        case: Option<&CaseState>,
        rules: u64,
        content: &CaseContent,
        limits: &Limits,
    ) -> CaseState {
        match (merge(case, rules, content, limits), content) {
            (
                CaseState::Open {
                    seen: u, rules: v, ..
                },
                CaseContent::Seen { seen: s, outcome },
            ) if s.is_subset(&u) && *s != u && rules == v => CaseState::Open {
                seen: u,
                rules: v,
                merged: Merged::One(outcome.clone()),
            },
            (merged, _) => merged,
        }
    }

    /// `over` does not stay: a form-1 message after `over` is merged as into an absent case.
    pub fn over_does_not_stay(
        case: Option<&CaseState>,
        rules: u64,
        content: &CaseContent,
        limits: &Limits,
    ) -> CaseState {
        let merged = merge(case, rules, content, limits);
        if matches!(case, Some(CaseState::Over)) && matches!(content, CaseContent::Seen { .. }) {
            return merge(None, rules, content, limits);
        }
        merged
    }

    /// A lower rules number overwrites: a form-1 message with N below V replaces the stored
    /// case.
    pub fn lower_rules_overwrites(
        case: Option<&CaseState>,
        rules: u64,
        content: &CaseContent,
        limits: &Limits,
    ) -> CaseState {
        let merged = merge(case, rules, content, limits);
        match case {
            Some(CaseState::Open { rules: v, .. })
                if rules < *v && matches!(content, CaseContent::Seen { .. }) =>
            {
                merge(None, rules, content, limits)
            }
            _ => merged,
        }
    }
}

// ------------------------------------------------------------------ the crate's hub rows

/// The crate's hub rows as the explorer calls them - `hub_step` (H1-H5 with (E3) before the
/// row), `h6_confirm` and `remove_run_out` (the hub's sweep) - or, in a planted test, wrappers
/// that spoil their results (`mod spoiled_rows`). On every hub transition the explorer takes,
/// the crate's row on the same input must give the model's own successor and answer (the
/// model's rows stay the independent side): a difference is the violation `HUB` (main
/// model) or `GH-CRATE` (`mod github`).
#[derive(Clone, Copy)]
struct CrateRows {
    step: StepFn,
    h6: H6Fn,
    sweep: SweepFn,
}
type StepFn = fn(&Verified, &VoterRead<'_>, &HubContext<'_>, Option<&CodeCandidate>) -> HubResult;
type H6Fn = fn(&str, AccountHash, Option<&CVoter>, u64) -> H6Step;
type SweepFn = fn(&CVoter, u64) -> (CVoter, Option<Code>);

/// The crate's own rows.
const CRATE_ROWS: CrateRows = CrateRows {
    step: c3_votes::hub_step,
    h6: c3_votes::h6_confirm,
    sweep: c3_votes::remove_run_out,
};

/// The adapter between the model's hub and the crate's rows: the clock, the hub's context,
/// the request envelope, and a small reader of the crate's answers that is this file's own
/// (not the crate's client reader).
mod hubrows {
    use c3_votes::{Answer, HubContext, Limits, Name, Payload, Verified, VoterId};

    /// The second an attempt that is in time was issued, on the adapter's clock (2026-12-19).
    pub const T0: u64 = 1_797_638_400;
    /// Section 7: "It is in time for 600 seconds."
    pub const LIFE: u64 = 600;
    /// The last second in time of an attempt issued at `T0` (ruling R3, revised); one second
    /// later it has run out. An attempt in time is compared at `T0` and at `UNTIL`, a run-out
    /// one at `UNTIL + 1`, a voter without an attempt at `T0`.
    pub const UNTIL: u64 = T0 + LIFE - 1;
    pub const URL: &str = "https://hub.example/arena/link";

    /// The hub the model has: no caps, new voters allowed, the account secret present. (Caps,
    /// `429`, `403` and (E4)'s `404` are not in the model: they stay with the vectors.)
    pub fn ctx(limits: Limits, now: u64) -> HubContext<'static> {
        HubContext {
            now,
            limits,
            max_cases: u64::MAX,
            new_voter_allowed: true,
            retry_after: 0,
            account_secret: true,
            url: URL,
        }
    }

    pub fn name(tag: u8) -> Name {
        Name([tag; 32])
    }

    /// A request whose signature verified, of the voter with id byte `voter`. (Signatures are
    /// outside the model: the crate takes the check injected, and its rows read only the voter
    /// id, the name and the payload.)
    pub fn verified(voter: u8, name: Name, payload: Payload) -> Verified {
        Verified {
            key: [voter; 32],
            sig: [0; 64],
            voter: VoterId([voter; 16]),
            name,
            p: Vec::new(),
            payload: Ok(payload),
        }
    }

    /// An answer as this file reads it.
    #[derive(PartialEq, Eq, Debug)]
    pub enum Heard {
        /// `200` with `ok` true and `ack` naming the request: its other members in their
        /// order, each value as written (a string without its quotes, or digits).
        Ok(Vec<(String, String)>),
        /// Any other status (section 7: C3 reads no body of those).
        Status(u16),
    }

    pub fn ok(members: &[(&str, &str)]) -> Heard {
        Heard::Ok(
            members
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        )
    }

    /// Reads an answer of the crate: exactly `{"ok":true,"ack":"<name>"` then members
    /// `,"<k>":"<text>"` or `,"<k>":<digits>`, then `}`.
    pub fn read(a: &Answer, name: &Name) -> Result<Heard, String> {
        if a.retry_after.is_some() && a.status != 429 {
            return Err(format!("a Retry-After on a {} answer", a.status));
        }
        if a.status != 200 {
            return Ok(Heard::Status(a.status));
        }
        let body = std::str::from_utf8(&a.body).map_err(|_| "a 200 body that is not UTF-8")?;
        let bad = || format!("a 200 body this file cannot read: {body}");
        let hex: String = name.0.iter().map(|b| format!("{b:02x}")).collect();
        let head = format!("{{\"ok\":true,\"ack\":\"{hex}\"");
        let mut rest = body
            .strip_prefix(head.as_str())
            .and_then(|r| r.strip_suffix('}'))
            .ok_or_else(bad)?;
        let mut members = Vec::new();
        while !rest.is_empty() {
            let r = rest.strip_prefix(",\"").ok_or_else(bad)?;
            let (key, r) = r.split_once("\":").ok_or_else(bad)?;
            let (value, r) = if let Some(r) = r.strip_prefix('"') {
                let (v, r) = r.split_once('"').ok_or_else(bad)?;
                if v.contains('\\') {
                    return Err(bad());
                }
                (v, r)
            } else {
                let end = r.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(r.len());
                if end == 0 {
                    return Err(bad());
                }
                r.split_at(end)
            };
            members.push((key.to_string(), value.to_string()));
            rest = r;
        }
        Ok(Heard::Ok(members))
    }
}

/// The rows the comparison covers, for the count of distinct compared inputs.
const ROW_NAMES: [&str; 11] = [
    "H1 case message",
    "H1 `410` (retired voter)",
    "H2 forget",
    "H2 forget at the other intake",
    "H2 forget (GitHub rows)",
    "H3 link",
    "H4 link_status",
    "H5 unlink",
    "H6 typed value",
    "(E3) removal before a row",
    "sweep",
];
const R_H1: u8 = 0;
const R_H1_410: u8 = 1;
const R_H2: u8 = 2;
const R_H2_OTHER: u8 = 3;
const R_H2_GH: u8 = 4;
const R_H3: u8 = 5;
const R_H4: u8 = 6;
const R_H5: u8 = 7;
const R_H6: u8 = 8;
const R_E3: u8 = 9;
const R_SWEEP: u8 = 10;

/// The comparison of the crate's rows with the model's, memoised per input (the voter's state,
/// the request, who holds each pool value, and the model's successor): the rows are pure, so
/// one comparison decides every transition with that input. `None`: the same.
#[derive(Default)]
struct RowsMemo {
    seen: HashMap<(u8, u128), Option<String>>,
    /// The first difference found, with its row.
    first: Option<String>,
}

thread_local! {
    static ROWS_MEMO: RefCell<RowsMemo> = RefCell::new(RowsMemo::default());
}

fn rows_memo(row: u8, key: u128, compare: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some(v) = ROWS_MEMO.with(|m| m.borrow().seen.get(&(row, key)).cloned()) {
        return v;
    }
    let v = compare();
    ROWS_MEMO.with(|m| {
        let mut m = m.borrow_mut();
        if let (None, Some(d)) = (&m.first, &v) {
            m.first = Some(format!("{}: {d}", ROW_NAMES[usize::from(row)]));
        }
        m.seen.insert((row, key), v.clone());
    });
    v
}

fn rows_memo_reset() {
    ROWS_MEMO.with(|m| *m.borrow_mut() = RowsMemo::default());
}

/// Distinct compared inputs per row (rows with none left out), and the first difference.
fn rows_memo_summary() -> (String, Option<String>) {
    ROWS_MEMO.with(|m| {
        let m = m.borrow();
        let mut n = [0usize; ROW_NAMES.len()];
        for &(row, _) in m.seen.keys() {
            n[usize::from(row)] += 1;
        }
        let list: Vec<String> = ROW_NAMES
            .iter()
            .zip(n)
            .filter(|&(_, k)| k > 0)
            .map(|(name, k)| format!("{name} {k}"))
            .collect();
        (list.join(", "), m.first.clone())
    })
}

/// The model's stored case and voter status, packed (40 bits).
fn hub_key(h: &Hub) -> u128 {
    u128::from(h.status)
        | u128::from(h.tag) << 8
        | u128::from(h.u) << 16
        | u128::from(h.v) << 24
        | u128::from(h.c) << 32
}

fn hub_str(h: &Hub) -> String {
    let status = ["unknown", "live", "retired"][usize::from(h.status)];
    match h.tag {
        ABSENT => format!("{status}, no case"),
        OVER => format!("{status}, case over"),
        _ => format!(
            "{status}, case (U {:#08b}, V {}, {})",
            h.u,
            h.v,
            state_word(h)
        ),
    }
}

/// A case message of the model as the crate's value (form 1, or form 2 for `over`).
fn case_message(cfg: &Cfg, pl: u16) -> CaseMessage {
    let case = CaseId([0x0c; 16]);
    let (rules, content) = adapter::content(pl);
    match content {
        CaseContent::Over => CaseMessage::over(case, rules),
        CaseContent::Seen { seen, outcome } => {
            CaseMessage::seen(case, rules, seen, outcome, &adapter::limits(cfg.over_bound))
        }
    }
    .unwrap_or_else(|e| panic!("adapter: a model message the crate refuses to build: {e:?}"))
}

/// Part of every hub transition the main model takes (H1, H1's `410`, H2, and H2 at the other
/// intake): the crate's `hub_step` on the same input must give the model's successor - the
/// voter's status and its case - and the model's answer. `Some`: the difference.
fn crate_rows_main(
    cfg: &Cfg,
    it: &Interner,
    s: &State,
    req: u16,
    t: &State,
    ans: u8,
) -> Option<String> {
    if req & OTHER_INTAKE != 0 {
        // The intake the key does not name: there the voter is unknown, or retired by an
        // earlier such `forget`.
        let bit = 1 << (req & 0xf);
        let (before, after) = (s.other & bit != 0, t.other & bit != 0);
        let key = u128::from(before) | u128::from(after) << 1 | u128::from(ans) << 8;
        return rows_memo(R_H2_OTHER, key, || {
            let pre = Hub {
                status: if before { RETIRED } else { UNKNOWN },
                ..Hub::default()
            };
            let post = Hub {
                status: if after { RETIRED } else { UNKNOWN },
                ..Hub::default()
            };
            compare_main(cfg, &pre, None, &post, ans)
        });
    }
    let g = req_gen(it, req);
    let (pre, post) = (s.hub[g as usize], t.hub[g as usize]);
    let (row, pl) = if req & FORGET != 0 {
        (R_H2, None)
    } else if pre.status == RETIRED {
        (R_H1_410, Some(it.get(req).1))
    } else {
        (R_H1, Some(it.get(req).1))
    };
    let key = hub_key(&pre)
        | hub_key(&post) << 40
        | u128::from(ans) << 80
        | u128::from(pl.map_or(0x1_0000, u32::from)) << 88;
    rows_memo(row, key, || compare_main(cfg, &pre, pl, &post, ans))
}

/// One input of the main model's hub: the crate's step against the model's (`pre` -> `post`,
/// answer `ans`); `pl`: the case message's payload, `None` for `forget`.
fn compare_main(cfg: &Cfg, pre: &Hub, pl: Option<u16>, post: &Hub, ans: u8) -> Option<String> {
    let voter = match pre.status {
        UNKNOWN => CVoter::Unknown,
        LIVE => CVoter::Live {
            account: Account::None,
        },
        _ => CVoter::Retired,
    };
    let stored = adapter::case_state(pre).map(|state| StoredCase {
        state,
        month: Month::of(hubrows::T0),
    });
    let read = VoterRead {
        voter: &voter,
        stored_cases: u64::from(stored.is_some()),
        case: stored.as_ref(),
    };
    let payload = match pl {
        None => Payload::Forget,
        Some(pl) => Payload::Case(case_message(cfg, pl)),
    };
    let name = hubrows::name(0x31);
    let req = hubrows::verified(1, name, payload);
    let ctx = hubrows::ctx(adapter::limits(cfg.over_bound), hubrows::T0);
    let st = match (cfg.hub_rows.step)(&req, &read, &ctx, None) {
        HubResult::Step(st) => st,
        HubResult::DrawAgain => {
            return Some("the crate asks for another code candidate where no row needs one".into())
        }
    };
    if st.expired.is_some() || st.released.is_some() || st.issued.is_some() {
        return Some(format!(
            "the crate's step moves a code (expired {:?}, released {:?}, issued {:?}) of a voter without an account",
            st.expired, st.released, st.issued
        ));
    }
    let status = match st.voter.as_ref().unwrap_or(&voter) {
        CVoter::Unknown => UNKNOWN,
        CVoter::Retired => RETIRED,
        CVoter::Live {
            account: Account::None,
        } => LIVE,
        CVoter::Live { account } => return Some(format!("an account appeared: {account:?}")),
    };
    let (tag, u, v, c) = if st.delete_cases {
        (ABSENT, 0, 0, NOTHING)
    } else if let Some(sc) = &st.case {
        adapter::hub_case(&sc.state)
    } else {
        (pre.tag, pre.u, pre.v, pre.c)
    };
    let got = Hub {
        status,
        tag,
        u,
        v,
        c,
    };
    if got != *post {
        return Some(format!(
            "from ({}) the crate's successor is ({}), the model's ({})",
            hub_str(pre),
            hub_str(&got),
            hub_str(post)
        ));
    }
    let heard = match hubrows::read(&st.answer, &name) {
        Ok(h) => h,
        Err(e) => return Some(e),
    };
    let deleted = u64::from(pre.status == LIVE && pre.tag != ABSENT).to_string();
    let want = match ans {
        ANS_ACK => hubrows::ok(&[("state", state_word(post))]),
        ANS_RETIRED => hubrows::Heard::Status(410),
        ANS_FORGOT => hubrows::ok(&[("deleted", &deleted)]),
        _ => return Some(format!("the model's answer {ans} has no reading")),
    };
    (heard != want).then(|| {
        format!(
            "from ({}) the crate answers {heard:?}, the model {want:?}",
            hub_str(pre)
        )
    })
}

/// Planted rule changes of the hub rows, each a wrapper that spoils the crate's result in one
/// way; the comparison with the model's rows must find every one.
mod spoiled_rows {
    use c3_votes::{
        h6_confirm, hub_step, Account, AccountHash, Answer, CodeCandidate, H6Step, HubContext,
        HubResult, LinkState, Payload, Verified, Voter, VoterRead,
    };

    /// H2: `forget` keeps the voter's pending code - its value is not released.
    pub fn forget_keeps_pending(
        req: &Verified,
        read: &VoterRead<'_>,
        ctx: &HubContext<'_>,
        cand: Option<&CodeCandidate>,
    ) -> HubResult {
        let mut r = hub_step(req, read, ctx, cand);
        if let (Ok(Payload::Forget), HubResult::Step(st)) = (&req.payload, &mut r) {
            st.released = None;
        }
        r
    }

    /// H3: `link` with another nonce leaves the old code alive - the replaced value is not
    /// released.
    pub fn link_keeps_old_code(
        req: &Verified,
        read: &VoterRead<'_>,
        ctx: &HubContext<'_>,
        cand: Option<&CodeCandidate>,
    ) -> HubResult {
        let mut r = hub_step(req, read, ctx, cand);
        if let (Ok(Payload::Link(_)), HubResult::Step(st)) = (&req.payload, &mut r) {
            st.released = None;
        }
        r
    }

    /// H4: `link_status` says `pending` for a run-out attempt of that nonce.
    pub fn status_pending_when_run_out(
        req: &Verified,
        read: &VoterRead<'_>,
        ctx: &HubContext<'_>,
        cand: Option<&CodeCandidate>,
    ) -> HubResult {
        let mut r = hub_step(req, read, ctx, cand);
        if let (
            Ok(Payload::LinkStatus(x)),
            Voter::Live {
                account: Account::Pending { nonce, until, .. },
            },
            HubResult::Step(st),
        ) = (&req.payload, read.voter, &mut r)
        {
            if nonce == x && ctx.now > *until {
                st.answer = Answer::link_status(&req.name, LinkState::Pending);
            }
        }
        r
    }

    /// (E3) skipped: a run-out attempt is not removed before the row.
    pub fn e3_skipped(
        req: &Verified,
        read: &VoterRead<'_>,
        ctx: &HubContext<'_>,
        cand: Option<&CodeCandidate>,
    ) -> HubResult {
        let mut r = hub_step(req, read, ctx, cand);
        if let HubResult::Step(st) = &mut r {
            let cleaned = Some(Voter::Live {
                account: Account::None,
            });
            if st.expired.take().is_some() && st.voter == cleaned {
                st.voter = None;
            }
        }
        r
    }

    /// H1: a case message of a retired voter is merged as if the voter were live.
    pub fn case_from_retired(
        req: &Verified,
        read: &VoterRead<'_>,
        ctx: &HubContext<'_>,
        cand: Option<&CodeCandidate>,
    ) -> HubResult {
        if matches!(read.voter, Voter::Retired) && matches!(req.payload, Ok(Payload::Case(_))) {
            let live = Voter::Live {
                account: Account::None,
            };
            let read = VoterRead {
                voter: &live,
                ..*read
            };
            return hub_step(req, &read, ctx, cand);
        }
        hub_step(req, read, ctx, cand)
    }

    /// H6 confirms a code that has run out.
    pub fn h6_confirms_run_out(
        typed: &str,
        account: AccountHash,
        holder: Option<&Voter>,
        now: u64,
    ) -> H6Step {
        if let Some(Voter::Live {
            account: Account::Pending { until, .. },
        }) = holder
        {
            if now > *until {
                return h6_confirm(typed, account, holder, *until);
            }
        }
        h6_confirm(typed, account, holder, now)
    }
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
    if req & OTHER_INTAKE != 0 {
        // The intake the key does not name: that voter is unknown there; H2: becomes retired,
        // `200`, `deleted: 0`.
        t.other |= 1 << (req & 0xf);
        return (ANS_FORGOT, 0);
    }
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
/// of accepted messages (G3 plus the merge's `over` item), computed without the merge and
/// without anything of the crate - the second implementation the crate's merge is compared
/// with after every step.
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
    /// One `<name>.ok` file lost (or removed by C2's pruning, section 4).
    LoseOk {
        m: u8,
        msg: u16,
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
        /// The intake the run is configured for (0 = A, 1 = B).
        intake: u8,
    },
    /// Not a step of the model: a run starts in slot p, and one of the crate's client rows gives
    /// another result than the model's rule on what the start reads.
    StartDiffers {
        p: u8,
        view: u8,
    },
    /// Row C0. `swept`: removed folders; `req`: 0 nothing sent, `FORGET` C5 next, else the
    /// case message C3 POSTs.
    Sender {
        p: u8,
        key: u8,
        swept: bool,
        req: u16,
    },
    /// Row C0 of a run configured for the intake the active key does not name (k not usable):
    /// nothing. `sent`: what it POSTed anyway (0 under the rules; only a planted bug sends).
    SenderUnusable {
        p: u8,
        key: u8,
        intake: u8,
        sent: u16,
    },
    /// C4 goes round (note b): the key state now (none: the command ends zero); `found`: the
    /// keys the run found so far.
    C4Read {
        p: u8,
        view: u8,
        found: u8,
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
    Unallowed {
        p: u8,
        i: u8,
    },
    WriteQueued {
        p: u8,
        msg: u16,
        written: bool,
    },
    /// req 0: C5 found no retiring file (nothing signed); `round`: C4 reads the files next.
    Post {
        p: u8,
        req: u16,
        round: bool,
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
    /// 2 lock held (command ends nonzero), 3 condition false and no retiring file (stops),
    /// 4 condition false in C4 (again from the files). In C4, 0 also reads the files next.
    Retire {
        p: u8,
        k: u8,
        result: u8,
        c4: bool,
    },
    /// result: 0 removed the folder (lock taken), 1 condition false, 2 lock held, 3 condition
    /// false in C4 (again from the files).
    Drop1 {
        p: u8,
        k: u8,
        result: u8,
    },
    /// next: 0 the run ends, 1 C4 goes round, 2 C4 ends zero at once (planted bug).
    Drop2 {
        p: u8,
        removed: u8,
        next: u8,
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

/// One key file of an earlier copy is put back on machine m, beside or over what is there
/// (`act`: `arena.key` holding that key, else `ret`: `arena.key.retiring`; the other is 0).
/// Section 4 (draft 7): "A put-back adds or overwrites files; a key file that was removed is a
/// lost key" - that is `LoseKey`, search 6.
/// "Not promised" 2: an OLD key file put back is not a lost key (the hub refuses it, row C7
/// ends it); put back over a newer key file, it removes that newer key - and that one is lost.
/// Section 4: both files there is reached only this way (an old retiring file beside a newer
/// active key, or an old active file beside the retiring one).
fn put_back_file(t: &mut State, m: usize, act: u8, ret: u8) {
    let cur = t.home[m];
    if act != 0 {
        if cur.act != 0 && cur.act != act {
            t.np2 = true;
        }
        t.home[m].act = act;
    } else {
        if cur.ret != 0 && cur.ret != ret {
            t.np2 = true;
        }
        t.home[m].ret = ret;
    }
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
        // One acknowledged file `<name>.ok` lost alone. This is also section 4's pruning: "When
        // C2 writes a snapshot of the case form it may remove ... `.ok` files - acknowledged
        // ones only - of case-form snapshots of the same case whose tokens are a strict subset
        // of the new one's ... for the guarantee a removed file is a lost one (G7)". Any one
        // `.ok` file may go here, which covers the few that rule removes (queued files and
        // `over` files are never among them); within the damage budget of the trace.
        if cfg.dmg_folder {
            for &e in h.folder.iter().filter(|&&e| e & OK != 0) {
                let mut t = s.clone();
                t.dmg -= 1;
                set_remove(&mut t.home[m].folder, e);
                out.push((
                    Step::LoseOk {
                        m: mu,
                        msg: e & 0xff,
                    },
                    t,
                    0,
                ));
            }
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
            if cfg.dmg_key {
                // Each key file the copy holds, put back alone (with or without the folder).
                let files = [(b.act, 0), (0, b.ret)];
                for (act, ret) in files {
                    if act == 0 && ret == 0
                        || (act != 0 && act == h.act)
                        || (ret != 0 && ret == h.ret)
                    {
                        continue;
                    }
                    for both in [false, true] {
                        if both && (!cfg.dmg_folder || b.folder == h.folder) {
                            continue;
                        }
                        let mut t = s.clone();
                        t.dmg -= 1;
                        put_back_file(&mut t, m, act, ret);
                        if both {
                            t.home[m].folder = b.folder;
                        }
                        let step = Step::RestoreKey {
                            m: mu,
                            act,
                            ret,
                            both,
                        };
                        out.push((step, t, 0));
                    }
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
        // Ghost for the witness of G6: written on M1 after `retire(g)` renamed g there.
        if cfg.late_witness && m == 0 && s.ren_ever & ren_bit(0, g) != 0 {
            t.late |= 1 << i;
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
        let differs = start_steps(cfg, it, s, p, out);
        // Every run that starts uses one of the trace's runs.
        for (_, t, _) in out[first_start..].iter_mut() {
            t.runs -= 1;
        }
        // The rows of a start are compared also where the model has no step ("nothing"), so a
        // difference is a step of its own that changes nothing.
        if differs {
            let step = Step::StartDiffers {
                p: p as u8,
                view: key_view(&s.home[mach(p)]),
            };
            out.push((step, s.clone(), client::bit(true)));
        }
        return;
    }
    busy_steps(cfg, it, s, p, out);
}

/// A run starts in an idle slot: it reads the key state (note (e)) and its program begins.
/// Returns whether one of the crate's client rows differs on what a run starting here reads.
fn start_steps(
    cfg: &Cfg,
    it: &mut Interner,
    s: &State,
    p: usize,
    out: &mut Vec<(Step, State, u32)>,
) -> bool {
    let m = mach(p);
    let pu = p as u8;
    let h = s.home[m];
    // With `m2_full` off, M2 only reads (C2) and sends (C0/C3).
    let all = m == 0 || cfg.m2_full;
    // The intake a run is configured for: it decides usability (C1, C2, C0 in state active).
    // For C4 and C5 it changes nothing under the rules (every request goes to the key's
    // intake), so it is branched there only for the planted bug that reads it.
    let intakes: &[u8] = if cfg.intakes == 2 {
        &[0, F_INTAKE_B]
    } else {
        &[0]
    };
    let c5_intakes: &[u8] = if cfg.intakes == 2 && cfg.bugs.c5_to_run_intake {
        &[0, F_INTAKE_B]
    } else {
        &[0]
    };
    let rows = &cfg.client_rows;
    let files = Files::read(&h, s.kintake);
    let mut differs = client::read(rows, files, key_view(&h));
    for &ib in intakes {
        let key = usable(s, key_view(&h), ib);
        differs |= client::usable(rows, files, run_intake(ib), key);
    }
    {
        let v = key_view(&h);
        let fl = kv_gen(v).map_or(0, |g| after_flags(s, m, g));
        if all && (0..cfg.replies as usize).any(|i| s.marks[i] == 0) {
            // C1: an allowed run starts a consultation. none: `make` next (the new key names
            // the run's intake); active(k): remember k if it is usable; retiring: remember
            // nothing. A run configured for the intake the active key does not name remembers
            // nothing and its reply gets no mark: the same as C1x below, so only the run whose
            // intake matches is a step of its own.
            let ibs: &[u8] = if v == 0 { intakes } else { &[0] };
            for &ib in ibs {
                let mut t = s.clone();
                let (key, pc) = match kv_active(v) {
                    _ if v == 0 => (0, PC_MAKE),
                    Some(g) => (g + 1, PC_END_CHECK),
                    None => (0, PC_END_CHECK),
                };
                t.procs[p] = Proc {
                    prog: CONSULT,
                    flags: F_ALLOWED | ib,
                    key,
                    pc,
                    ..Proc::default()
                };
                let step = Step::Start {
                    p: pu,
                    prog: CONSULT,
                    allowed: true,
                    key: v,
                    intake: if v == 0 {
                        run_intake(ib)
                    } else {
                        kv_gen(v).map_or(0, |g| key_intake(s, g))
                    },
                };
                // With no key file `make` is a step of its own, compared there.
                if v != 0 {
                    let answered = kv_active(v);
                    let run = answered.map_or(0, |g| key_intake(s, g));
                    let remembered = key.checked_sub(1);
                    differs |= client::make(rows, files, client::Made::Answer(answered))
                        | client::c1(rows, answered, s.kintake, run, remembered);
                }
                out.push((step, t, 0));
            }
            // The run configured for the other intake, folded into C1x's step: it remembers
            // nothing at its start, and its end-read gives no mark whatever it sees.
            if cfg.intakes == 2 {
                if let Some(g) = kv_active(v) {
                    differs |= client::c1(rows, Some(g), s.kintake, 1 - key_intake(s, g), None);
                }
                differs |= client::c1e(rows, files, None, None);
            }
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
        // C2 where the key is not usable for the run - none, retiring, the other intake: nothing,
        // whatever the task holds. Where it is, snapshots under it.
        if s.reads > 0 {
            for &ib in intakes {
                let (run, key) = (run_intake(ib), usable(s, v, ib));
                differs |= client::c2(rows, files, run, key);
                if key.is_none() {
                    let file = client::file_now(false, false);
                    differs |= client::c2_write(rows, files, run, true, file, None);
                }
            }
        }
        if let Some(g) = kv_active(v) {
            // C2: an allowed run reads the key state and the task and makes the snapshot (one
            // step; the queued file is written in a later step). No snapshot: nothing happens.
            // Only the run whose intake the key names does it (k usable); a run configured for
            // the other intake does nothing, which is no step.
            if s.reads > 0 {
                for rules in 1..=cfg.rules {
                    let snap = evidence_outcome(cfg, s.copy[m], rules, g, &s.marks, c2_out(cfg));
                    let Some(pl) = snap else {
                        let (run, file) = (key_intake(s, g), client::file_now(false, false));
                        differs |= client::c2_write(rows, files, run, false, file, None);
                        continue;
                    };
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
        }
        // C0: the sender of an allowed run starts.
        differs |= sender_start(cfg, it, s, p, c5_intakes, out);
        // C4 (`c3 arena --forget`, the first step of `c3 forget-me`; any run): active(k):
        // `retire(k)`; retiring(k): C5; then again from the state the files show (note b).
        // none: "no key here" - nothing to model (it ends zero).
        if all {
            differs |= client::c4(rows, files, true, client::c4_goes(v));
            if let Some(k) = kv_gen(v) {
                for &ib in c5_intakes {
                    // C5 reads its key from the retiring file; only `retire` needs one.
                    let active = v == k + 1;
                    let mut t = s.clone();
                    t.procs[p] = Proc {
                        prog: FORGET_P,
                        flags: F_C4 | ib,
                        key: if active { v } else { 0 },
                        pc: if active { PC_RETIRE } else { PC5_POST },
                        found: 1 << k,
                        ..Proc::default()
                    };
                    let step = Step::Start {
                        p: pu,
                        prog: FORGET_P,
                        allowed: false,
                        key: v,
                        intake: run_intake(ib),
                    };
                    out.push((step, t, 0));
                }
            }
        }
    }
    differs
}

/// Row C0: the sender of an allowed run starts and reads the key state. none: removes every
/// folder under `arena-msg/`. active(k), k usable: removes the folders of other voters, then C3
/// for every due message - here one message per run: a run that sends several is, step for
/// step, several runs that read the same key state (M1 has two slots, the hub applies
/// requests in any order, and C3 changes nothing but the message's own file). active(k), k
/// not usable (a run configured for the other intake): nothing - a step of its own over a
/// queued file, checked by I13. retiring(k): C5, whatever the folders hold.
/// Returns whether the crate's `c0` gives another plan than the steps made here.
fn sender_start(
    cfg: &Cfg,
    it: &Interner,
    s: &State,
    p: usize,
    c5_intakes: &[u8],
    out: &mut Vec<(Step, State, u32)>,
) -> bool {
    let first = out.len();
    let m = mach(p);
    let pu = p as u8;
    let h = s.home[m];
    let v = key_view(&h);
    let all = m == 0 || cfg.m2_full;
    let fl = kv_gen(v).map_or(0, |g| after_flags(s, m, g));
    match (kv_active(v), kv_retiring(v)) {
        (Some(g), _) => {
            // The run is configured for the intake k names (k usable); the folders of other
            // voters go first, in the same step (C3 never reads them).
            let mut base = s.clone();
            for x in base.home[m].folder.iter_mut() {
                if *x != 0 && it.get(*x & 0xff).0 != g {
                    *x = 0;
                }
            }
            set_norm(&mut base.home[m].folder);
            let swept = base.home[m].folder != h.folder;
            let ib = if key_intake(s, g) == 1 { F_INTAKE_B } else { 0 };
            let mut sent = false;
            for &e in base.home[m].folder.iter() {
                if e == 0 || e & OK != 0 {
                    continue;
                }
                sent = true;
                // C3: POST it to the key's intake.
                let mut t = base.clone();
                t.procs[p] = Proc {
                    prog: SEND,
                    flags: fl | F_ALLOWED | ib,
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
                let step = Step::Sender {
                    p: pu,
                    key: v,
                    swept,
                    req: e,
                };
                out.push((step, t, bits));
            }
            if !sent && swept {
                let step = Step::Sender {
                    p: pu,
                    key: v,
                    swept,
                    req: 0,
                };
                out.push((step, base.clone(), 0));
            }
            let mut differs = client::c0(cfg, it, s, p, key_intake(s, g), &out[first..]);
            let first = out.len();
            // F10-2: an allowed run configured for the OTHER intake starts its sender while a
            // message of k is queued: k is not usable, so C0 does nothing - no POST, no folder
            // removed, the queued file stays as it is (and "Not promised" 10: a run configured
            // for another intake sends nothing). I13 compares the state after the step with the
            // state before it. Only with two intakes; only over a queued file (else it is a
            // step that changes nothing but the run budget).
            let queued = h
                .folder
                .iter()
                .any(|&e| e != 0 && e & OK == 0 && it.get(e & 0xff).0 == g);
            if cfg.intakes == 2 && queued {
                let other = F_INTAKE_B ^ ib;
                debug_assert!(usable(s, v, other).is_none());
                let mut t = s.clone();
                let mut sent = 0;
                if cfg.bugs.c0_ignores_usable {
                    // The planted bug: it sweeps and POSTs as if k were usable.
                    if let Some(&e) = base.home[m].folder.iter().find(|&&e| e != 0 && e & OK == 0) {
                        t = base.clone();
                        t.procs[p] = Proc {
                            prog: SEND,
                            flags: fl | F_ALLOWED | other,
                            key: v,
                            pc: PC_WAIT,
                            msg: e,
                            req: e,
                            ..Proc::default()
                        };
                        sent = e;
                    }
                }
                let changed =
                    t.home[m] != s.home[m] || t.net != s.net || t.procs[p] != Proc::default();
                let step = Step::SenderUnusable {
                    p: pu,
                    key: v,
                    intake: run_intake(other),
                    sent,
                };
                out.push((step, t, if changed { 1 << I13 } else { 0 }));
            }
            if cfg.intakes == 2 {
                differs |= client::c0(cfg, it, s, p, 1 - key_intake(s, g), &out[first..]);
            }
            differs
        }
        (_, Some(_)) => {
            // C5. With `m2_full` off, M2 runs no C5 (search 2 has it). Where no such sender
            // starts there is nothing to compare.
            if !all || !cfg.sender_c5 || !c0_retiring_sends(cfg, &h) {
                return false;
            }
            for &ib in c5_intakes {
                let mut t = s.clone();
                t.procs[p] = Proc {
                    prog: FORGET_P,
                    flags: ib,
                    pc: PC5_POST,
                    ..Proc::default()
                };
                let step = Step::Sender {
                    p: pu,
                    key: v,
                    swept: false,
                    req: FORGET,
                };
                out.push((step, t, 0));
            }
            client::c0(cfg, it, s, p, 0, &out[first..])
        }
        _ => {
            if h.folder[0] != 0 {
                let mut t = s.clone();
                t.home[m].folder = [0; CAP];
                let step = Step::Sender {
                    p: pu,
                    key: v,
                    swept: true,
                    req: 0,
                };
                out.push((step, t, 0));
            }
            client::c0(cfg, it, s, p, 0, &out[first..])
        }
    }
}

/// What a C4 run does after a step of its round, read from its slot after the step: it ended, or
/// it goes to the next read - its own, or after `retire` the one merged into C5's.
fn c4_next(after: &Proc) -> client::After {
    if after.prog == IDLE {
        client::After::Nonzero
    } else {
        client::After::ReadAgain
    }
}

/// The next sub-step of a run that has started.
fn busy_steps(cfg: &Cfg, it: &Interner, s: &State, p: usize, out: &mut Vec<(Step, State, u32)>) {
    let pr = s.procs[p];
    let m = mach(p);
    let pu = p as u8;
    let h = s.home[m];
    // The crate's client rows on the same input as the step below: a row that reads the key
    // state gets the files; `make`, `retire` and `drop` also the lock.
    let rows = &cfg.client_rows;
    let files = Files::read(&h, s.kintake);
    let held = files.locked(s.lock[m] != 0);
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
                // The new key names the intake of the run that made it, for good.
                t.kintake &= !(1 << g);
                t.kintake |= run_intake(pr.flags) << g;
                made = g + 1;
                0
            } else {
                3
            };
            // `make` "answers with the active key there is afterwards, if any"; C1 remembers
            // it if that key is usable (also when `make` did nothing: a key file appeared, or
            // the lock was held).
            let remembered = usable(&t, key_view(&t.home[m]), pr.flags).map_or(0, |g| g + 1);
            t.procs[p].key = remembered;
            t.procs[p].pc = PC_END_CHECK;
            let mut v = if pr.flags & F_ALLOWED == 0 {
                1 << I4
            } else {
                0
            };
            let there = kv_active(key_view(&h));
            let (did, answered) = match result {
                0 => (client::Made::Create, Some(made - 1)),
                1 => (client::Made::Answer(there), there),
                2 => (client::Made::Failed, None),
                _ => (client::Made::Create, None),
            };
            let mut differs = client::make(rows, held, did);
            // (At the bound on generations no key was made, so there is none to remember.)
            if result != 3 {
                let (run, key) = (run_intake(pr.flags), remembered.checked_sub(1));
                differs |= client::c1(rows, answered, t.kintake, run, key);
            }
            v |= client::bit(differs);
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
            let (remembered, marks) = (pr.key.checked_sub(1), mark.checked_sub(2));
            let bits = client::bit(
                client::read(rows, files, view) | client::c1e(rows, files, remembered, marks),
            );
            if cfg.c1e_atomic {
                let (step, t, v) = write_reply(cfg, s, p, mark, view);
                out.push((step, t, v | bits));
            } else {
                // The read and the ledger write are two steps (no lock covers them; C1e: "a
                // deletion asked after that read leaves the mark, and the reply never counts").
                // The view is kept only with a mark (ghost for I9; no extra states otherwise).
                let mut t = s.clone();
                t.procs[p].msg = u16::from(mark);
                t.procs[p].req = if mark >= 2 { u16::from(view) } else { 0 };
                t.procs[p].pc = PC_END_WRITE;
                out.push((Step::EndCheck { p: pu, mark }, t, bits));
            }
        }
        PC_END_WRITE => out.push(write_reply(cfg, s, p, pr.msg as u8, pr.req as u8)),
        PC_WRITE => {
            let id = pr.msg;
            let mut t = s.clone();
            t.procs[p] = Proc::default();
            let written = !h.folder.contains(&id) && !h.folder.contains(&(id | OK));
            // The row acts on the read of the run's start, which the run keeps in `key`; what is
            // there of the file is what this step finds.
            let file = client::file_now(h.folder.contains(&id), h.folder.contains(&(id | OK)));
            let read = Files::of_view(pr.key, s.kintake);
            let run = key_intake(s, it.get(id).0);
            let mut v = client::bit(client::c2_write(rows, read, run, true, file, Some(written)));
            if written {
                folder_insert(&mut t.home[m].folder, id);
                // K6, R44: what C2 may remove beside the file it queued
                let (g, pl) = it.get(id);
                v |= client::bit(client::prune(cfg, it, &t.home[m].folder, g, pl));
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
            let c4 = pr.flags & F_C4 != 0;
            let signer = (kv_gen(pr.key).expect("a request names its key"), s.kintake);
            let file = client::file_now(h.folder.contains(&req), h.folder.contains(&(req | OK)));
            // Anything else (no answer, a lost one, a `200` that is not confirmed): the file and
            // the keys stay, the run ends - a C4 nonzero.
            let other = client::bit(if pr.pc == PC_WAIT {
                client::answer_case(rows, signer, client::Heard::Other, file, false, false)
            } else {
                client::answer_forget(rows, signer, client::Heard::Other, c4, false)
            });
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
                        other,
                    ));
                }
                out.push((
                    Step::Timeout {
                        p: pu,
                        req,
                        orphan: false,
                    },
                    t,
                    other,
                ));
            } else {
                // Section 7: a `200` that is not confirmed - a body that does not parse, `ok`
                // not true, no `ack` or one that names something else, a member of its kind
                // missing or out of range (`state`, `deleted`) - is "anything else" (F10-8), for
                // every kind of request: the same branch as an answer that is lost on its way.
                // The run ends, the file is kept as it is (C3) or the retiring file stays (C5; C4
                // stops nonzero). So it is this step, with the hub's state as the request left it.
                let mut t = s.clone();
                t.procs[p] = Proc::default();
                out.push((
                    Step::AnswerLost {
                        p: pu,
                        req,
                        ans: pr.ans,
                    },
                    t,
                    other,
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
                let heard = if pr.ans == ANS_RETIRED {
                    client::Heard::Gone
                } else {
                    client::Heard::Confirmed
                };
                let differs = if pr.pc == PC_WAIT {
                    let c7 = t.procs[p].pc == PC_C7;
                    client::answer_case(rows, signer, heard, file, renamed, c7)
                } else {
                    let drops = t.procs[p].pc == PC5_DROP1;
                    client::answer_forget(rows, signer, heard, c4, drops)
                };
                out.push((
                    Step::Receive {
                        p: pu,
                        req,
                        ans: pr.ans,
                        renamed,
                    },
                    t,
                    client::bit(differs),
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
            let x = kv_gen(t.procs[p].key);
            let bits =
                client::bit(client::read(rows, files, v) | client::c7(rows, files, j, next, x));
            out.push((
                Step::C7 {
                    p: pu,
                    j,
                    view: v,
                    next,
                    moved,
                },
                t,
                bits,
            ));
        }
        PC_RETIRE => {
            let k = kv_gen(pr.key).expect("retire names its key");
            let c4 = pr.flags & F_C4 != 0;
            let mut t = s.clone();
            let result = if s.lock[m] != 0 {
                // Cannot get the lock: does nothing and says so; the command ends nonzero
                // (note a; for C4 the first failing step, note b).
                t.procs[p] = Proc::default();
                2
            } else if retire_holds(&h, k) {
                t.home[m].ret = h.act;
                t.home[m].act = 0;
                t.ren_live |= ren_bit(m, k);
                t.ren_ever |= ren_bit(m, k);
                if c4 {
                    t.c4_retired |= 1 << k;
                }
                // C4: "then again from the state the files show"; C7: "then C5". For C4 that
                // read is merged into C5's own read of `arena.key.retiring` (one step less): C5
                // reads that file anyway, signs with what it holds, and when it finds none C4
                // reads the files again - the states and outcomes of a separate read, one
                // stutter step shorter.
                t.procs[p].pc = PC5_POST;
                0
            } else if c4 {
                // The condition does not hold, `retire` does nothing (another run changed the
                // files since C4 read them). Note (b), draft 7: "a step whose condition no
                // longer holds because another process did it is not a failure: C4 reads the
                // files again". (Its "gives up, nonzero, after eight rounds" is not modelled:
                // the model's C4 goes on with more `retire`/`forget`/`drop` steps of its own,
                // and I12 reads only zero ends. A limit of the model: a C4 that stopped after
                // eight rounds would free its process slot, which the model's C4 keeps.)
                t.procs[p].pc = PC_C4_READ;
                4
            } else if h.ret != 0 {
                // C7: the condition does not hold, does nothing; `arena.key.retiring` is there:
                // C5.
                t.procs[p].pc = PC5_POST;
                1
            } else {
                // Does nothing and no retiring file: the run stops.
                t.procs[p] = Proc::default();
                3
            };
            let op = match result {
                0 => client::Op::Done,
                2 => client::Op::Failed,
                _ => client::Op::NoChange,
            };
            let mut differs = client::retire(rows, held, k, op);
            if c4 {
                let next = c4_next(&t.procs[p]);
                differs |= client::c4_after_retire(rows, (k, s.kintake), op, next);
            }
            out.push((
                Step::Retire {
                    p: pu,
                    k,
                    result,
                    c4,
                },
                t,
                client::bit(differs),
            ));
        }
        PC_C4_READ => {
            // Note b: C4 goes round until the files show no key; it ends zero only when it
            // found a key, every `forget` it sent was confirmed (a run that reaches this step
            // stopped at no failing step) and no key file is left.
            let view = key_view(&h);
            let mut t = s.clone();
            let mut v = client::bit(
                client::read(rows, files, view)
                    | client::c4(rows, files, false, client::c4_goes(view)),
            );
            match kv_gen(view) {
                None => {
                    t.procs[p] = Proc::default();
                    v |= c4_zero_end(&t, m, pr.found);
                }
                Some(k) => {
                    let active = view == k + 1;
                    t.procs[p].found |= 1 << k;
                    t.procs[p].key = if active { view } else { 0 };
                    t.procs[p].pc = if active { PC_RETIRE } else { PC5_POST };
                }
            }
            let step = Step::C4Read {
                p: pu,
                view,
                found: pr.found,
            };
            out.push((step, t, v));
        }
        PC5_POST => {
            // C5: the `forget` is signed with the key read from `arena.key.retiring` now, never
            // from the run's memory, and goes to that key's intake. No such file (another run
            // dropped it, or it was lost): nothing to sign; C7 and the sender end. C4 reads the
            // files again (note b, draft 7: a step whose condition no longer holds because
            // another process did it is not a failure).
            let c4 = pr.flags & F_C4 != 0;
            let signs = kv_retiring(key_view(&h));
            let bits = client::bit(
                client::read(rows, files, key_view(&h)) | client::c5_key(rows, files, c4, signs),
            );
            let mut t = s.clone();
            if h.ret == 0 {
                if c4 {
                    t.procs[p].pc = PC_C4_READ;
                    t.procs[p].key = 0;
                } else {
                    t.procs[p] = Proc::default();
                }
                out.push((
                    Step::Post {
                        p: pu,
                        req: 0,
                        round: c4,
                    },
                    t,
                    bits,
                ));
                return;
            }
            let k = h.ret - 1;
            let mut req = FORGET | u16::from(k);
            if cfg.bugs.c5_to_run_intake && run_intake(pr.flags) != key_intake(s, k) {
                req |= OTHER_INTAKE;
            }
            if c4 {
                t.procs[p].found |= 1 << k;
            }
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
            out.push((
                Step::Post {
                    p: pu,
                    req,
                    round: false,
                },
                t,
                v | bits,
            ));
        }
        PC5_DROP1 => {
            let k = kv_gen(pr.key).expect("drop names its key");
            let c4 = pr.flags & F_C4 != 0;
            let mut t = s.clone();
            let result = if s.lock[m] != 0 {
                // A failing step: the run ends nonzero (C4 stops, note b).
                t.procs[p] = Proc::default();
                2
            } else if h.ret == k + 1 {
                for x in t.home[m].folder.iter_mut() {
                    if *x != 0 && it.get(*x & 0xff).0 == k {
                        *x = 0;
                    }
                }
                set_norm(&mut t.home[m].folder);
                t.lock[m] = pu + 1;
                t.procs[p].pc = PC5_DROP2;
                0
            } else if c4 {
                // The condition does not hold (another run dropped k after the `forget` was
                // confirmed): no failing step (note b, draft 7); C4 reads the files again.
                t.procs[p].pc = PC_C4_READ;
                t.procs[p].key = 0;
                3
            } else {
                t.procs[p] = Proc::default();
                1
            };
            let op = match result {
                0 => client::Op::Done,
                2 => client::Op::Failed,
                _ => client::Op::NoChange,
            };
            let mut differs = client::drop(rows, held, k, op);
            // A `drop` that acts is done with its second half (below).
            if c4 && op != client::Op::Done {
                let next = c4_next(&t.procs[p]);
                differs |= client::c4_after_drop(rows, (k, s.kintake), op, next);
            }
            out.push((Step::Drop1 { p: pu, k, result }, t, client::bit(differs)));
        }
        PC5_DROP2 => {
            let c4 = pr.flags & F_C4 != 0;
            let mut t = s.clone();
            let removed = h.ret;
            t.home[m].ret = 0;
            t.lock[m] = 0;
            let mut v = 0;
            let next = if !c4 {
                // C7 and the sender never go round: after `drop` an active key stays active.
                t.procs[p] = Proc::default();
                0
            } else if cfg.bugs.c4_stops_after_drop {
                t.procs[p] = Proc::default();
                v |= c4_zero_end(&t, m, pr.found);
                2
            } else {
                t.procs[p].pc = PC_C4_READ;
                t.procs[p].key = 0;
                t.procs[p].req = 0;
                t.procs[p].ans = ANS_NONE;
                1
            };
            if c4 {
                let k = kv_gen(pr.key).expect("drop names its key");
                let next = c4_next(&t.procs[p]);
                v |= client::bit(client::c4_after_drop(
                    rows,
                    (k, s.kintake),
                    client::Op::Done,
                    next,
                ));
            }
            // I10: the hub of the key's intake, which holds or held its cases, applied its
            // `forget` before the file goes.
            if removed != 0 && !forgotten_where_held(it, s, removed - 1) {
                v |= 1 << I10;
            }
            out.push((
                Step::Drop2 {
                    p: pu,
                    removed,
                    next,
                },
                t,
                v,
            ));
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
            let (ans, mut v) = hub_apply(cfg, it, &mut t, pr.req);
            if crate_rows_main(cfg, it, s, pr.req, &t, ans).is_some() {
                v |= 1 << HUB;
            }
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
            let (ans, mut v) = hub_apply(cfg, it, &mut t, r);
            if crate_rows_main(cfg, it, s, r, &t, ans).is_some() {
                v |= 1 << HUB;
            }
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

/// The invariants that read one state: I1, I2, I3, I4, I5, I8 (the retiring file), I11 (a
/// sender run from here) and G5S.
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
            match evidence_outcome(cfg, h.u, h.v, g, &s.marks, Out::Sent) {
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
        if !g5_as_stated(it, s, g, cfg.bugs.g5_without_over) {
            v |= 1 << G5S;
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
    let machines = if cfg.m2 { 2 } else { 1 };
    for m in 0..machines {
        if !sender_alone_drops(cfg, it, s, m) {
            v |= 1 << I11;
        }
    }
    v
}

/// The witness of G6's "until the hub applied the `forget`, a vote under k can still be made,
/// sent and counted": the hub, applying a case message that M2 sent, counts the case under k
/// on a reply that was marked on M1 after `retire(k)` there.
fn late_vote_counted(it: &Interner, step: &Step, t: &State) -> bool {
    let Step::HubProc { p: 2, req, .. } = *step else {
        return false;
    };
    if req & FORGET != 0 {
        return false;
    }
    let h = t.hub[it.get(req & 0xff).0 as usize];
    counts(&h).is_some() && h.u & t.late != 0
}

/// The reviewer's counterexample to draft 4's G5: the hub, its case already `over`, accepts an
/// ordinary snapshot (A at the bound, after B = `over`); the draft-4 check (without "and no
/// `over`") fails there. Not a violation of draft 5: a situation the search must see.
fn old_g5_fails(it: &Interner, step: &Step, s: &State, t: &State) -> bool {
    let req = match *step {
        Step::HubProc {
            req, ans: ANS_ACK, ..
        }
        | Step::HubOrphan {
            req, ans: ANS_ACK, ..
        } => req,
        _ => return false,
    };
    if req & FORGET != 0 {
        return false;
    }
    let (g, pl) = it.get(req & 0xff);
    !p_over(pl) && s.hub[g as usize].tag == OVER && !g5_as_stated(it, t, g, true)
}

/// G5 as written, for every accepted message of the case of key g (each is the snapshot of a
/// read by an allowed run with a usable key): an `over` snapshot - the case is `over`; any
/// other - if the hub accepted for the case no token it lacks, no higher rules number, no
/// other sent outcome with exactly its tokens and number, and no `over`, the hub's merged
/// state is `one` of its sent outcome (the payload carries the sent outcome: counts that
/// outcome, or `empty`). `without_over`: the draft-4 check, without the precondition "and no
/// `over`".
fn g5_as_stated(it: &Interner, s: &State, g: u8, without_over: bool) -> bool {
    let h = s.hub[g as usize];
    let acc = accepted_of(it, &s.accepted, g);
    for &(_, q) in &acc {
        if p_over(q) {
            if h.tag != OVER {
                return false;
            }
            continue;
        }
        let pre = acc.iter().all(|&(_, a)| {
            if p_over(a) {
                return without_over;
            }
            p_seen(a) & !p_seen(q) == 0
                && p_rules(a) <= p_rules(q)
                && !(p_seen(a) == p_seen(q) && p_rules(a) == p_rules(q) && a != q)
        });
        if pre && !(h.tag == PRESENT && h.c == 2 + p_code(q)) {
            return false;
        }
    }
    true
}

/// F10-1, a situation the searches must see (not a violation): a case contested, decided and
/// mine but not whole under g (one reply marked, one not) whose stage-1 result has players;
/// its snapshot - empty, the sent outcome of a case that is not whole - is the one message
/// the hub accepted for it, and the hub's state is `empty`.
fn not_whole_empty(cfg: &Cfg, it: &Interner, step: &Step, t: &State) -> bool {
    let req = match *step {
        Step::HubProc {
            req, ans: ANS_ACK, ..
        }
        | Step::HubOrphan {
            req, ans: ANS_ACK, ..
        } => req,
        _ => return false,
    };
    if req & FORGET != 0 {
        return false;
    }
    let (g, pl) = it.get(req & 0xff);
    if p_over(pl) || p_code(pl) != 0 || accepted_of(it, &t.accepted, g).len() != 1 {
        return false;
    }
    let seen = p_seen(pl);
    let whole = (0..3).all(|i| (seen >> i) & 1 == 0 || t.marks[i] == 2 + g);
    let stage1 = evidence_outcome(cfg, seen, p_rules(pl), g, &t.marks, Out::Stage1);
    !whole
        && matches!(stage1, Some(q) if !p_over(q) && p_code(q) != 0)
        && state_word(&t.hub[g as usize]) == "empty"
}

/// What the fair end of section 10 leaves at the hub, read from the text sentence by
/// sentence (not from the merge, and not from I1's oracle): `acc` is the set the hub accepted
/// for the case after the closing sequence, `closing` the closing snapshot. Returns (tag, C,
/// the sentence that decides).
fn fair_end_expected(acc: &[(u16, u16)], closing: u16) -> (u8, u8, &'static str) {
    if acc.iter().any(|&(_, q)| p_over(q)) {
        return (
            OVER,
            NOTHING,
            "an accepted message said `over`: the case is `over`, whatever the closing snapshot says (section 10; \"Not promised\" 11; G5's last sentence when it is the closing one)",
        );
    }
    let u = acc.iter().fold(0u8, |a, &(_, q)| a | p_seen(q));
    let v = acc.iter().fold(0u8, |a, &(_, q)| a.max(p_rules(q)));
    let mut at: Vec<u8> = Vec::new();
    for &(_, q) in acc {
        if p_seen(q) == u && p_rules(q) == v && !at.contains(&p_code(q)) {
            at.push(p_code(q));
        }
    }
    if p_seen(closing) == u && p_rules(closing) == v {
        // No token the copy lacks, no higher rules number.
        return if at == [p_code(closing)] {
            (
                PRESENT,
                2 + p_code(closing),
                "G5: no token the copy lacks, no higher rules number, no other sent outcome at these tokens and this number, no `over`: one(sent outcome of the closing snapshot)",
            )
        } else {
            (
                PRESENT,
                DISPUTED,
                "G4: another sent outcome at exactly these tokens and this number: disputed",
            )
        };
    }
    // A token the copy lacks, or a higher rules number: the closing snapshot is a strict
    // subset of U or below V and never counts (G4); only a message with exactly U and V can.
    match at.len() {
        0 => (
            PRESENT,
            NOTHING,
            "G4: the closing snapshot is below V (or a strict subset of U) and no message has exactly U at V: incomplete",
        ),
        1 => (
            PRESENT,
            2 + at[0],
            "G3/G4: the closing snapshot is below V (or a strict subset of U); one(the sent outcome of the messages at exactly U and V)",
        ),
        _ => (
            PRESENT,
            DISPUTED,
            "G3/G4: the closing snapshot is below V (or a strict subset of U); two sent outcomes at exactly U and V: disputed",
        ),
    }
}

/// What one state's fair ends show: a violation, and the F10-5 trace (an `over` accepted
/// before, an ordinary closing snapshot, the hub stays `over`) if one of them is it.
#[derive(Default)]
struct FairEnd {
    violation: Option<Vec<String>>,
    shrunk: Option<Vec<String>>,
}

/// Section 10's fair end from this state, once for every rules number a build can have: the
/// copies are joined (a copy that holds all events), an allowed run with a usable key on M1
/// reads it (C2) and queues its snapshot unless a file of that name is there, and every
/// queued message of each machine's active key is delivered to the live voter. Then G5 with
/// every one of its conditions, and where a condition fails what G3/G4 and "Not promised" 11
/// say instead (`fair_end_expected`). Not checked: after a lost key ("Not promised" 2); while
/// a deletion is under way (a retiring key, a C4/C5/C7 run, a `forget` in flight - G5 is
/// stated for a live voter); when M1 has no active key, or the hub retired it; when the
/// joined copy has no snapshot (not mine, contested and decided: G5 makes none).
fn converge(cfg: &Cfg, it: &mut Interner, s: &State) -> FairEnd {
    let mut res = FairEnd::default();
    if s.np2 {
        return res;
    }
    if s.home.iter().any(|h| h.ret != 0)
        || s.procs.iter().any(|p| p.prog == FORGET_P || p.pc >= PC_C7)
        || s.net.iter().any(|&r| r & FORGET != 0)
    {
        return res;
    }
    let g = match s.home[0].act {
        0 => return res,
        a => a - 1,
    };
    if s.hub[g as usize].status == RETIRED {
        return res;
    }
    let joined = s.copy[0] | s.copy[1];
    let over_before = accepted_of(it, &s.accepted, g)
        .iter()
        .any(|&(_, q)| p_over(q));
    // The planted check of draft 6 reads at the highest rules number only.
    let first = if cfg.bugs.old_fair_end { cfg.rules } else { 1 };
    for n in first..=cfg.rules {
        let Some(pl) = evidence_outcome(cfg, joined, n, g, &s.marks, c2_out(cfg)) else {
            continue;
        };
        let (lines, t, id) = closing(cfg, it, s, g, joined, n, pl);
        let h = t.hub[g as usize];
        let acc = accepted_of(it, &t.accepted, g);
        let (ok, expected) = if cfg.bugs.old_fair_end {
            // Draft 6's check: the closing copy's sent outcome, or `over` when its snapshot
            // says so; skipped only for another outcome at the same tokens and number.
            if acc.iter().any(|&(_, q)| {
                q != pl && !p_over(q) && p_seen(q) == p_seen(pl) && p_rules(q) == p_rules(pl)
            }) {
                continue;
            }
            if p_over(pl) {
                (
                    h.tag == OVER,
                    "over (the closing snapshot says so)".to_string(),
                )
            } else {
                (
                    h.tag == PRESENT && h.c == 2 + p_code(pl),
                    format!(
                        "one({}), the closing copy's sent outcome",
                        code_str(p_code(pl))
                    ),
                )
            }
        } else if !acc.iter().any(|&(x, _)| x == id) {
            // The closing snapshot was queued or acknowledged before: either way the hub
            // must hold it after the closing sequence.
            (
                false,
                "the closing snapshot among the accepted messages (\"every queued message delivered\")"
                    .to_string(),
            )
        } else {
            let (tag, c, why) = fair_end_expected(&acc, pl);
            let word = match (tag, c) {
                (OVER, _) => "over".to_string(),
                (_, NOTHING) => "incomplete".to_string(),
                (_, DISPUTED) => "disputed".to_string(),
                (_, c) => format!("one({})", code_str(c - 2)),
            };
            let ok = h.tag == tag && (tag != PRESENT || h.c == c);
            (ok, format!("{word} - {why}"))
        };
        if !ok {
            let mut lines = lines;
            lines.push(format!(
                "expected for key {}: {}; the hub holds: {} (U={}, V={})",
                gname(g),
                expected,
                state_word(&h),
                tokens_str(h.u),
                h.v
            ));
            res.violation = Some(lines);
            return res;
        }
        if res.shrunk.is_none() && over_before && !p_over(pl) && h.tag == OVER {
            let mut lines = lines;
            lines.push(format!(
                "the closing snapshot is ordinary; the hub stays over for key {} (an `over` was accepted before)",
                gname(g)
            ));
            res.shrunk = Some(lines);
        }
    }
    res
}

/// The closing sequence of one fair end at rules number n: join, C2 on M1, deliver.
fn closing(
    cfg: &Cfg,
    it: &mut Interner,
    s: &State,
    g: u8,
    joined: u8,
    n: u8,
    pl: u16,
) -> (Vec<String>, State, u16) {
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
        "closing: an allowed run on M1 with rules {} and a usable key reads the joined copy (C2): {}{}",
        n,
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
    (lines, t, id)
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
    let units = if c & 16 != 0 { 2 } else { 1 };
    let ps: Vec<&str> = (0..3)
        .filter(|&i| (c >> i) & 1 == 1)
        .map(|i| MODELS[i])
        .collect();
    format!(
        "Players(variant {variant}, units of rules {units}, models {})",
        ps.join("+")
    )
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
    if req & OTHER_INTAKE != 0 {
        format!(
            "forget({}) to the intake the key does not name",
            gname((req & 0xf) as u8)
        )
    } else if req & FORGET != 0 {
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
/// The run's configured intake, shown only where the search has two.
fn intake_str(intake: u8) -> &'static str {
    if intake == 1 {
        " configured for intake B"
    } else {
        ""
    }
}
fn gens_str(bits: u8) -> String {
    let v: Vec<String> = (0..MAX_GENS as u8)
        .filter(|g| bits & (1 << g) != 0)
        .map(gname)
        .collect();
    if v.is_empty() {
        "no key".into()
    } else {
        v.join(", ")
    }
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
        Step::LoseOk { m, msg } => format!(
            "{}: the acknowledged file <name>.ok of {} is lost (or pruned by C2, section 4)",
            mname(m as usize),
            msg_str(it, msg)
        ),
        Step::Backup { m } => format!(
            "{}: an earlier copy of the telemetry home is kept (to be put back later)",
            mname(m as usize)
        ),
        Step::RestoreFolder { m } => {
            format!("{}: the message folder is put back from the earlier copy", mname(m as usize))
        }
        Step::RestoreKey { m, act, ret, both } => format!(
            "{}: {} = {} is put back from the earlier copy{}",
            mname(m as usize),
            if act != 0 {
                "arena.key"
            } else {
                "arena.key.retiring"
            },
            gname(act.max(ret) - 1),
            if both {
                ", with the message folder"
            } else {
                ""
            }
        ),
        Step::LoseKey { m } => {
            format!("{}: the key file is lost (\"Not promised\" 2)", mname(m as usize))
        }
        Step::CopyHome { act, ret } => format!(
            "M2 gets a copy of M1's telemetry home ({}, and the message folder)",
            files_str(act, ret)
        ),
        Step::Start { p, prog, allowed, key, intake } => match prog {
            CONSULT if allowed => format!(
                "{}: an allowed run{} starts a consultation (C1), key state {}",
                pname(p),
                intake_str(intake),
                key_str(key)
            ),
            CONSULT => format!("{}: a consultation in a run that is not allowed (C1x)", pname(p)),
            _ if kv_retiring(key).is_some() => format!(
                "{}: `c3 arena --forget` starts (C4){}, key state {}: C5",
                pname(p),
                intake_str(intake),
                key_str(key)
            ),
            _ => format!(
                "{}: `c3 arena --forget` starts (C4){}, key state {}: retire",
                pname(p),
                intake_str(intake),
                key_str(key)
            ),
        },
        Step::StartDiffers { p, view } => format!(
            "{}: a run starts, key state {}: a client row of the crate gives another result than the model's rule (the first difference is printed with the search)",
            pname(p),
            key_str(view)
        ),
        Step::Sender { p, key, swept, req } => {
            let sweep = if !swept {
                String::new()
            } else if key == 0 {
                ", removes every folder under arena-msg/".to_string()
            } else {
                ", removes the folders of other voters".to_string()
            };
            let then = match req {
                0 => String::new(),
                FORGET => ": C5".to_string(),
                r => format!(", C3 POSTs {} to the key's intake", msg_str(it, r)),
            };
            format!(
                "{}: the sender of an allowed run starts (C0), key state {}{}{}",
                pname(p),
                key_str(key),
                sweep,
                then
            )
        }
        Step::SenderUnusable { p, key, intake, sent } => format!(
            "{}: the sender of an allowed run configured for intake {} starts (C0), key state {} - not usable: {}",
            pname(p),
            if intake == 1 { "B" } else { "A" },
            key_str(key),
            if sent == 0 {
                "sends nothing, the queued file stays".to_string()
            } else {
                format!("C3 POSTs {} (planted bug)", msg_str(it, sent))
            }
        ),
        Step::C4Read { p, view, found } => match kv_gen(view) {
            None => format!(
                "{}: C4 goes round: key state none - the command ends zero (found {})",
                pname(p),
                gens_str(found)
            ),
            Some(_) => format!(
                "{}: C4 goes round: key state {}: {}",
                pname(p),
                key_str(view),
                if kv_active(view).is_some() {
                    "retire"
                } else {
                    "C5"
                }
            ),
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
        Step::Post { p, req: 0, round } => format!(
            "{}: C5: no arena.key.retiring to read a key from; nothing is signed, {}",
            pname(p),
            if round {
                "C4 reads the files again"
            } else {
                "the run ends"
            }
        ),
        Step::Post { p, req, .. } => format!(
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
        Step::Retire { p, k, result, c4 } => match result {
            0 => format!(
                "{}: retire({}) renames arena.key to arena.key.retiring; {}",
                pname(p),
                gname(k),
                if c4 {
                    "C4 again from the files: C5"
                } else {
                    "C5"
                }
            ),
            4 => format!(
                "{}: retire({}): the files no longer show active({}), does nothing; C4 reads the files again",
                pname(p),
                gname(k),
                gname(k)
            ),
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
            1 | 3 => format!(
                "{}: drop({}): arena.key.retiring does not hold {}, does nothing{}",
                pname(p),
                gname(k),
                gname(k),
                if result == 3 {
                    "; C4 reads the files again"
                } else {
                    ""
                }
            ),
            _ => format!("{}: drop({}) cannot get the lock; the run ends nonzero", pname(p), gname(k)),
        },
        Step::Drop2 { p, removed, next } => format!(
            "{}: drop removes arena.key.retiring ({}) and releases the lock; {}",
            pname(p),
            if removed == 0 { "-".into() } else { gname(removed - 1) },
            match next {
                0 => "the run ends",
                1 => "C4 reads the files again",
                _ => "C4 ends zero at once (planted bug)",
            }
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
    /// A shortest trace to the situation `late_vote_counted` describes, if reached.
    late: Option<Vec<String>>,
    /// A shortest trace to the situation `old_g5_fails` describes, if reached.
    old_g5: Option<Vec<String>>,
    /// A shortest trace to the situation `not_whole_empty` describes (F10-1), if reached.
    not_whole: Option<Vec<String>>,
    /// A shortest trace to a fair end after an accepted `over` whose closing snapshot is
    /// ordinary (F10-5: the hub stays `over`), if reached.
    shrunk: Option<Vec<String>>,
    /// The crate's hub rows: distinct compared inputs per row, and the first difference.
    compared: String,
    crate_diff: Option<String>,
    /// The same of the crate's client rows.
    client: client::Summary,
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
        eprintln!(
            "[votes model]   the crate's hub rows compared, distinct inputs: {}",
            self.compared
        );
        if let Some(d) = &self.crate_diff {
            eprintln!("[votes model]   the crate's rows differ - {d}");
        }
        self.client.print();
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
        match &self.late {
            _ if !cfg.late_witness => {}
            Some(tr) => {
                eprintln!(
                    "[votes model]   reached (G6): a reply marked on M1 after retire(k) there is counted at the hub through M2, before H2 - shortest trace, {} steps:",
                    tr.len()
                );
                for (i, line) in tr.iter().enumerate() {
                    eprintln!("[votes model]     {}. {}", i + 1, line);
                }
            }
            None => eprintln!(
                "[votes model]   not reached: a reply marked on M1 after retire(k) there, counted through M2"
            ),
        }
        if let Some(tr) = &self.old_g5 {
            eprintln!(
                "[votes model]   reached (G5): an ordinary snapshot accepted after the case is over, where draft 4's check fails and draft 5's holds - shortest trace, {} steps",
                tr.len()
            );
        }
        if let Some(tr) = &self.not_whole {
            eprintln!(
                "[votes model]   reached (F10-1): a case contested, decided and mine but not whole, its stage-1 result with players, its empty snapshot accepted alone, the hub `empty` - shortest trace, {} steps",
                tr.len()
            );
        }
        if let Some(tr) = &self.shrunk {
            eprintln!(
                "[votes model]   reached (F10-5): `over` accepted, then a closing snapshot that is ordinary, the hub stays `over` - shortest trace with the closing, {} lines",
                tr.len()
            );
        }
    }
}

fn print_trace(what: &str, tr: &[String]) {
    eprintln!("[votes model]   {what} ({} lines):", tr.len());
    for (i, line) in tr.iter().enumerate() {
        eprintln!("[votes model]     {}. {}", i + 1, line);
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
    rows_memo_reset();
    client::memo_reset();
    let mut it = Interner::default();
    let init = State::initial(cfg);
    let mut index: HashMap<State, u32> = HashMap::new();
    let mut parent: Vec<(u32, Step)> = vec![(0, Step::Init)];
    let mut found: Vec<Option<Vec<String>>> = vec![None; NINV];
    let mut found_np2: Vec<Option<Vec<String>>> = vec![None; NINV];
    let mut late: Option<Vec<String>> = None;
    let mut old_g5: Option<Vec<String>> = None;
    let mut not_whole: Option<Vec<String>> = None;
    let mut shrunk: Option<Vec<String>> = None;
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
            let mut trace = || {
                let (mut tr, map) = trace_of(&parent, &it, id);
                tr.push(render(&it, &step, &map));
                tr
            };
            if tv != 0 {
                record(&mut found, &mut found_np2, tv, t.np2, &mut trace);
            }
            if late.is_none() && late_vote_counted(&it, &step, &t) {
                late = Some(trace());
            }
            if old_g5.is_none() && old_g5_fails(&it, &step, &s, &t) {
                old_g5 = Some(trace());
            }
            if not_whole.is_none() && not_whole_empty(cfg, &it, &step, &t) {
                not_whole = Some(trace());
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
                    let fe = converge(cfg, &mut it, &t);
                    if let Some(extra) = fe.violation {
                        let mut tr = trace_of(&parent, &it, tid).0;
                        tr.extend(extra);
                        found[G5] = Some(tr);
                    }
                    if let (None, Some(extra)) = (&shrunk, fe.shrunk) {
                        let mut tr = trace_of(&parent, &it, tid).0;
                        tr.extend(extra);
                        shrunk = Some(tr);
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
    let (compared, crate_diff) = rows_memo_summary();
    Run {
        compared,
        crate_diff,
        client: client::memo_summary(),
        states: index.len(),
        transitions,
        depth,
        secs: start.elapsed().as_secs_f64(),
        messages: it.list.len(),
        truncated,
        found,
        found_np2,
        late,
        old_g5,
        not_whole,
        shrunk,
    }
}

// ------------------------------------------------------------------ tests: the text as written

/// The text as written, one search. The bounds of `Cfg::full` at once are too large for one
/// test, so eight searches split them (the tests `search_*`); every rule is the same in all of
/// them. Panics with every invariant that is violated, each with the shortest trace found
/// (violations reached only after a lost key are listed apart), and if the search was cut at
/// the state cap - or if the crate's client rows were compared in another set of searches than
/// `client::CELLS` says (`number`: this search there).
fn search(number: u8, title: &str, cfg: Cfg) -> Reached {
    let _one_at_a_time = serial();
    let run = explore(&cfg);
    run.print(title, &cfg);
    let mut found = run.found.clone();
    let found_np2 = run.found_np2.clone();
    let truncated = run.truncated;
    let reached = Reached {
        late: run.late.is_some(),
        not_whole: run.not_whole.clone(),
        shrunk: run.shrunk.clone(),
    };
    let compared = run.client;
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
    compared.assert_covers(number);
    reached
}

/// Situations a search reached that are not violations (witnesses).
struct Reached {
    late: bool,
    not_whole: Option<Vec<String>>,
    shrunk: Option<Vec<String>>,
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_1_keys_and_deletion() {
    search(1, "search 1, keys and deletion", Cfg::keys());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_2_second_machine() {
    search(2, "search 2, a second machine", Cfg::second_machine());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_3_counting() {
    let r = search(3, "search 3, counting", Cfg::counting());
    // F10-1: G5 is stated over the SENT outcome. The case the reviewer built - mine,
    // contested and decided but not whole, its stage-1 result with players - is sent empty;
    // accepted alone it leaves the hub `empty`. The search must see it.
    let tr = r
        .not_whole
        .expect("search 3 must reach a case not whole whose empty snapshot the hub accepts alone");
    print_trace(
        "F10-1: an empty snapshot of a case not whole, accepted alone, the hub `empty`",
        &tr,
    );
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_4_counting_with_damage() {
    search(
        4,
        "search 4, counting with folder damage",
        Cfg::counting_damage(),
    );
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_5_two_machines_counting() {
    let r = search(5, "search 5, two machines counting", Cfg::machines());
    // G6: "until the hub applied the `forget`, a vote under k can still be made, sent and
    // counted". Nothing forbids it; this search must see it happen, so that I5 ("after the hub
    // applied `forget(k)` nothing counts under k") is checked on such traces too.
    assert!(
        r.late,
        "search 5 must reach a reply marked on M1 after retire(k) there that the hub counts through M2"
    );
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_6_key_lost() {
    search(6, "search 6, a lost key file", Cfg::key_lost());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_7_two_intakes() {
    search(7, "search 7, two intakes", Cfg::intakes());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_8_key_files_put_back() {
    search(8, "search 8, key files put back", Cfg::key_files());
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn search_9_over_stops_binding() {
    let r = search(
        9,
        "search 9, a size that stops binding",
        Cfg::over_shrinking(),
    );
    // F10-5: `over` accepted, then a judgment makes the case small enough again; the closing
    // snapshot is ordinary and the hub stays `over` ("Not promised" 11). The search must see
    // that fair end, where section 10 (draft 7) holds and draft 6's check fails (planted).
    let tr = r
        .shrunk
        .expect("search 9 must reach `over` accepted beside an ordinary closing snapshot");
    print_trace(
        "F10-5: `over` accepted, the closing snapshot ordinary, the hub stays `over`",
        &tr,
    );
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

/// A planted rule change of the merge: the hub runs the crate's merge through `spoil`; I1 (the
/// crate's state against this file's oracle) must find it.
fn planted_merge(title: &str, spoil: Merge, cfg: Cfg) {
    let cfg = Cfg {
        hub_merge: spoil,
        stop_on: Some(I1),
        ..cfg
    };
    let run = planted(title, cfg);
    assert!(
        run.found[I1].is_some(),
        "the explorer must find a hub state that is not the oracle's"
    );
}

/// Counting bounds for the merge plants: one generation, two events in a fixed order per
/// copy (so that one snapshot's tokens can be a strict subset of another's), two C2 runs.
fn merge_plant_cfg() -> Cfg {
    Cfg {
        gens: 1,
        events: 2,
        event_order: true,
        ..Cfg::small(I1, Bugs::default())
    }
}

#[test]
fn planted_merge_keeps_first_is_found() {
    planted_merge(
        "planted: the crate's merge keeps the first message",
        spoiled::keeps_first,
        Cfg::small(I1, Bugs::default()),
    );
}

#[test]
fn planted_merge_subset_counts_again_is_found() {
    planted_merge(
        "planted: the crate's merge lets a strict subset count again",
        spoiled::subset_counts_again,
        merge_plant_cfg(),
    );
}

#[test]
fn planted_merge_over_does_not_stay_is_found() {
    planted_merge(
        "planted: the crate's merge lets `over` go",
        spoiled::over_does_not_stay,
        Cfg {
            over_bound: 3,
            ..merge_plant_cfg()
        },
    );
}

#[test]
fn planted_merge_lower_rules_overwrites_is_found() {
    planted_merge(
        "planted: the crate's merge lets a lower rules number overwrite",
        spoiled::lower_rules_overwrites,
        Cfg::small(I1, Bugs::default()),
    );
}

// ------------------------------------------------------------------ tests: the adapter

/// Every value the model makes goes to the crate's type and back unchanged, and distinct
/// values stay distinct there.
#[test]
fn adapter_round_trip() {
    for b in 0..64u8 {
        let t = adapter::tokens(b);
        assert_eq!(t.len(), b.count_ones() as usize);
        assert_eq!(adapter::bits(&t), b);
    }
    // Every outcome code the model makes: 0 (empty), and a duel (two or three replies) with
    // either variant under either rules number.
    let mut codes = vec![0u8];
    for r in 0..8u8 {
        if r.count_ones() >= 2 {
            for hi in 0..4u8 {
                codes.push(1 + r + 8 * hi);
            }
        }
    }
    let mut seen_outcomes = Vec::new();
    for &c in &codes {
        let o = adapter::outcome(c);
        assert_eq!(adapter::code(&o), c, "outcome code {c}");
        assert_eq!(o.has_players(), c != 0);
        assert!(!seen_outcomes.contains(&o), "two codes, one outcome: {c}");
        seen_outcomes.push(o);
    }
    // Payloads, and the stored case of a hub in every form.
    for &c in &codes {
        for seen in 1..64u8 {
            for rules in 1..=2u8 {
                let pl = payload(seen, rules, false, c);
                let (n, content) = adapter::content(pl);
                assert_eq!(n, u64::from(rules));
                let CaseContent::Seen { seen: s, outcome } = &content else {
                    panic!("form 1 became `over`: {pl:#x}");
                };
                assert_eq!(adapter::bits(s), seen);
                assert_eq!(adapter::code(outcome), c);
            }
        }
    }
    for rules in 1..=2u8 {
        assert_eq!(
            adapter::content(payload(0, rules, true, 0)),
            (u64::from(rules), CaseContent::Over)
        );
    }
    let mut hubs = vec![
        Hub::default(),
        Hub {
            status: LIVE,
            tag: OVER,
            ..Hub::default()
        },
    ];
    for u in 1..64u8 {
        for v in 1..=2u8 {
            for c in [NOTHING, DISPUTED]
                .into_iter()
                .chain(codes.iter().map(|c| 2 + c))
            {
                hubs.push(Hub {
                    status: LIVE,
                    tag: PRESENT,
                    u,
                    v,
                    c,
                });
            }
        }
    }
    for h in hubs {
        let state = adapter::case_state(&h);
        assert_eq!(state.is_none(), h.tag == ABSENT);
        if let Some(s) = state {
            assert_eq!(adapter::hub_case(&s), (h.tag, h.u, h.v, h.c));
        }
    }
}

/// The model's bound maps to the limit that makes a case `over`: through the adapter, the
/// crate's merge is `over` exactly when the model's rule says so - the case or the message
/// `over`, or more than `over_bound` tokens in `U ∪ S` - for every bound the searches use.
#[test]
fn adapter_bound_is_the_over_limit() {
    for over_bound in 1..=6u8 {
        let limits = adapter::limits(over_bound);
        assert_eq!(limits.max_tokens, usize::from(over_bound));
        assert_eq!(
            Limits {
                max_tokens: Limits::V2.max_tokens,
                ..limits
            },
            Limits::V2
        );
        let mut stored = vec![
            Hub::default(),
            Hub {
                tag: OVER,
                ..Hub::default()
            },
        ];
        for u in 1..64u8 {
            if u.count_ones() <= u32::from(over_bound) {
                stored.push(Hub {
                    tag: PRESENT,
                    u,
                    v: 1,
                    ..Hub::default()
                });
            }
        }
        for h in &stored {
            for seen in 0..64u8 {
                let pl = if seen == 0 {
                    payload(0, 1, true, 0)
                } else {
                    payload(seen, 1, false, 0)
                };
                let model_over = h.tag == OVER
                    || p_over(pl)
                    || (h.u | seen).count_ones() > u32::from(over_bound);
                let mut after = *h;
                merge(
                    &Cfg {
                        over_bound,
                        ..Cfg::full()
                    },
                    &mut after,
                    pl,
                );
                assert_eq!(
                    after.tag == OVER,
                    model_over,
                    "bound {over_bound}, stored ({}, {:#b}), message {seen:#b}",
                    h.tag,
                    h.u
                );
            }
        }
    }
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

/// Row C0 as draft 4 read: the sender acts only when it finds a due message, so a retiring
/// key with an empty folder is never finished by a sender (I11, liveness).
#[test]
fn planted_sender_needs_due_message_is_found() {
    let bugs = Bugs {
        sender_needs_due: true,
        ..Bugs::default()
    };
    let mut cfg = Cfg::small(I11, bugs);
    cfg.reads = 0;
    let run = planted("planted: the sender needs a due message", cfg);
    assert!(
        run.found[I11].is_some(),
        "the explorer must find a retiring key that no sender run finishes"
    );
}

/// C4 without its round (note b): it stops after its first `drop` and reports zero. A retiring
/// file put back beside a newer active key then ends zero with the newer key left.
#[test]
fn planted_c4_stops_after_first_drop_is_found() {
    let bugs = Bugs {
        c4_stops_after_drop: true,
        ..Bugs::default()
    };
    let mut cfg = Cfg::small(I12, bugs);
    cfg.reads = 0;
    cfg.events = 0;
    cfg.damage = 2;
    cfg.dmg_key = true;
    let run = planted("planted: C4 stops after the first drop", cfg);
    assert!(
        run.found[I12].is_some(),
        "the explorer must find a C4 run that ends zero with a key file left"
    );
}

/// C5 sends the `forget` to the intake the RUN is configured for: intake B answers `200` for a
/// voter it does not know, the key is dropped, intake A still holds the case (I10).
#[test]
fn planted_c5_to_run_intake_is_found() {
    let bugs = Bugs {
        c5_to_run_intake: true,
        ..Bugs::default()
    };
    let mut cfg = Cfg::small(I10, bugs);
    cfg.intakes = 2;
    cfg.reads = 1;
    let run = planted("planted: C5 sends to the run's intake", cfg);
    assert!(
        run.found[I10].is_some(),
        "the explorer must find a key dropped while the hub of its intake holds its case"
    );
}

/// G5 without its precondition "and no `over`" (the reviewer's counterexample to draft 4): A
/// at the bound queued, one more event, B = `over` queued, B delivered, A delivered - the case
/// is `over`, not A's outcome.
#[test]
fn planted_g5_without_over_is_found() {
    let bugs = Bugs {
        g5_without_over: true,
        ..Bugs::default()
    };
    // No stop at the first violation: the search runs to the end so that it also reaches the
    // reviewer's order (B delivered before A); A before B violates the old check as well.
    // Six runs: two consultations, two reads, two senders.
    let mut cfg = Cfg::small(G5S, bugs);
    cfg.stop_on = None;
    cfg.runs = 6;
    cfg.gens = 1;
    cfg.events = 2;
    cfg.event_order = true;
    cfg.over_bound = 3;
    cfg.reads = 2;
    cfg.convergence = false;
    let _one_at_a_time = serial();
    let title = "planted: G5 without its `over` precondition";
    let run = explore(&cfg);
    run.print(title, &cfg);
    assert!(
        run.found[G5S].is_some(),
        "the explorer must find an `over` accepted beside a snapshot at the bound"
    );
    let tr = run.old_g5.as_ref().expect(
        "the explorer must reach: A at the bound queued, B = over queued, B delivered, A delivered",
    );
    eprintln!(
        "[votes model]   {title}: the reviewer's trace ({} steps):",
        tr.len()
    );
    for (i, line) in tr.iter().enumerate() {
        eprintln!("[votes model]     {}. {}", i + 1, line);
    }
}

/// The fair-end check of draft 6 ("the hub's state is the closing copy's outcome, or `over`
/// when its snapshot says so", closing at the highest rules number) where `over` stops
/// binding as the evidence grows (F10-5): `over` accepted, a judgment makes the case small
/// again, the closing snapshot is ordinary, the hub stays `over` - draft 6's check fails.
#[test]
fn planted_old_fair_end_is_found() {
    let bugs = Bugs {
        old_fair_end: true,
        ..Bugs::default()
    };
    let cfg = Cfg {
        w2: false,
        reads: 1,
        runs: 4,
        stop_on: Some(G5),
        bugs,
        ..Cfg::over_shrinking()
    };
    let _one_at_a_time = serial();
    let title = "planted: the fair-end check of draft 6";
    let run = explore(&cfg);
    run.print(title, &cfg);
    let tr = run.found[G5]
        .as_ref()
        .expect("the explorer must find a fair end where draft 6's check fails");
    print_trace(&format!("{title}: found"), tr);
    let last = tr.last().map_or("", String::as_str);
    assert!(
        last.contains("the hub holds: over") && !last.starts_with("expected for key g1: over"),
        "the fair end found must be the reviewer's: an ordinary closing snapshot, the hub `over`"
    );
}

/// C0 of a run configured for the intake the active key does not name sends anyway (F10-2):
/// I13 must see the POST.
#[test]
fn planted_c0_ignores_usable_is_found() {
    let bugs = Bugs {
        c0_ignores_usable: true,
        ..Bugs::default()
    };
    let mut cfg = Cfg::small(I13, bugs);
    cfg.intakes = 2;
    cfg.reads = 1;
    let run = planted("planted: C0 sends with a key that is not usable", cfg);
    assert!(
        run.found[I13].is_some(),
        "the explorer must find a sender of the other intake that POSTs"
    );
}

// ------------------------------------------------------------------ the GitHub rows H3-H6

/// Smaller searches for the account rows (section 6, H3-H6; note g): one machine, two
/// processes, two key generations, a nonce per `--confirm-github` attempt, `link(x)` -> code
/// -> `link_status(x)`, `unlink`, `forget` (C4 going round, C5 reading `arena.key.retiring`,
/// `retire(k)` and `drop(k)`), C7 for the key that signed a refused request (`410` to `link`,
/// `link_status` and `unlink` alike, section 7), a browser that types any value ever shown
/// (also a replaced or unlinked one, also after a deletion, also after the value was issued
/// again to another voter), codes that run out, requests applied in any order, and an old
/// key file put back. Code VALUES come from a pool of two and are issued again once no stored
/// attempt holds them (section 6: "a value is free again once no stored attempt holds it"; a
/// replaced attempt holds its value until the step that replaces it, ruling R6). A run-out
/// attempt is dead at once - no row reads it - but stays stored and holds its value until
/// (E3) removes it: at that voter's next request (every request of the model is one whose
/// signature verified), before the row, or by the hub's sweep, a step that may come at any
/// time. On every hub transition the crate's rows are compared with the model's (`CrateRows`;
/// the violation GH-CRATE), on every step of C4, C5, C7, `make`, `retire` and `drop` the
/// client's (`ClientRows`; GH-CLIENT). Two searches:
/// `ROWS` (four runs) and `RESENT` (three runs; one attempt sends `link` a second time with
/// the same nonce while the first is in flight - the row "pending with x, in time: the same
/// code").
/// One intake only: a run configured for another intake has no usable key, and C6 refuses it
/// before any request is made (row C6), which leaves nothing to search here.
mod github {
    use super::client::{self, After, Files, Heard, Made, Op};
    use super::{
        hubrows, rows_memo, rows_memo_reset, rows_memo_summary, ClientRows, CrateRows, CLIENT_ROWS,
        R_E3, R_H2_GH, R_H3, R_H4, R_H5, R_H6, R_SWEEP,
    };
    use c3_votes::{
        Account, AccountHash, Code, CodeCandidate, H6Answer, HubResult, Limits, Nonce, Payload,
        Step as CStep, Voter as CVoter, VoterId, VoterRead,
    };
    use hubrows::{T0, UNTIL};
    use std::collections::{BTreeSet, HashMap, VecDeque};

    const GENS: u8 = 2;
    /// The pool of code values the hub issues from (1..=CODES, each issued again once it is no
    /// voter's pending code), nonces C6 can make (1..=NONCES).
    const CODES: u8 = 2;
    const NONCES: u8 = 2;
    /// A search's bounds: runs of `c3` (C4 or C6) per trace, and whether one attempt may send
    /// `link` a second time (the same nonce) while the first is still in flight.
    #[derive(Clone, Copy)]
    pub struct GhCfg {
        pub runs: u8,
        pub resend: bool,
        /// The crate's client rows that C4, C5, C7, `make`, `retire` and `drop` are compared with.
        pub client: ClientRows,
    }
    /// The account rows: four runs (five pass 3 million states with a nonce per attempt).
    pub const ROWS: GhCfg = GhCfg {
        runs: 4,
        resend: false,
        client: CLIENT_ROWS,
    };
    /// One attempt sends `link` twice: three runs.
    pub const RESENT: GhCfg = GhCfg {
        runs: 3,
        resend: true,
        client: CLIENT_ROWS,
    };
    /// `link_status` polls per attempt; after the last one "ten minutes passed".
    const POLLS: u8 = 1;
    const GH_STATE_CAP: usize = 3_000_000;

    const UNKNOWN: u8 = 0;
    const LIVE: u8 = 1;
    const RETIRED: u8 = 2;
    // A live voter's account.
    const NONE: u8 = 0;
    const PENDING: u8 = 1;
    const CONFIRMED: u8 = 2;

    // Requests: kind << 8 | nonce << 4 | generation.
    const LINK: u16 = 1;
    const STATUS: u16 = 2;
    const UNLINK: u16 = 3;
    const FORGET: u16 = 4;

    const A_NONE: u8 = 0;
    const A_OK: u8 = 1;
    const A_409: u8 = 2;
    const A_410: u8 = 3;
    const A_FORGOT: u8 = 4;
    const A_PENDING: u8 = 5;
    const A_CONFIRMED: u8 = 6;
    const A_GONE: u8 = 7;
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
    /// C4 goes round (note b): read the key state again.
    const READ: u8 = 10;

    const GH_I2: usize = 0;
    const GH_ATTACH: usize = 1;
    const GH_DEAD: usize = 2;
    const GH_POLL: usize = 3;
    const GH_I8: usize = 4;
    const GH_I10: usize = 5;
    const GH_CRATE: usize = 6;
    const GH_CLIENT: usize = 7;
    pub const NAMES: [&str; 8] = [
        "GH-I2 (G6): a retired voter holds an account or a pending code, or became live again",
        "GH-H6: a confirmation attached an account to a voter that is not live (unknown or retired)",
        "GH-H6 (H3, H5, H2): a typed value changed a voter whose pending code in time it is not at that moment (dead for that voter: replaced, unlinked, deleted, used or run out), or changed more than one voter",
        "GH-H4 (note g): a confirmation recorded nonce x with a code that was not given for x (a poller with x would read `confirmed`)",
        "GH-I8 (G6): a `forget` signed with a key that no C4 retired and the hub never called retired",
        "GH-I10 (G6): a key file was removed before the hub retired that key",
        "GH-CRATE (section 6, the crate's rows): on a hub transition the crate's `hub_step`, `h6_confirm` or `remove_run_out` gives another successor, code index or answer than the model's row for the same input",
        "GH-CLIENT (sections 4, 5 and 7, the client's rows): on a step of C4, C5, C7, `make`, `retire` or `drop` a row of `c3_votes_client::rows` gives another result than the model's own rule for the same input",
    ];
    pub const I2_INDEX: usize = GH_I2;
    pub const DEAD_INDEX: usize = GH_DEAD;
    pub const CRATE_INDEX: usize = GH_CRATE;
    /// Not a violation: the flag of a step that is the witness of "Not promised" 12 (a value
    /// shown for one voter confirms another that holds it as its pending code now).
    const WITNESS: u32 = 1 << 31;

    #[derive(Clone, Copy, Default)]
    pub struct Bugs {
        /// H2 deletes the voter's cases but leaves its pending code.
        pub h2_keeps_pending: bool,
        /// H3 gives a new attempt a new code, but the replaced code still confirms.
        pub replaced_code_confirms: bool,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
    struct Voter {
        status: u8,
        acc: u8,
        /// pending: the attempt's nonce; confirmed: the nonce the confirmation recorded.
        nonce: u8,
        /// pending: its code.
        code: u8,
        expired: bool,
        /// Kept only by the planted bug: the code the last replacement killed, and the nonce it
        /// was given for.
        prev: u8,
        prev_nonce: u8,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
    struct Proc {
        prog: u8,
        /// 1 + the generation the run uses.
        key: u8,
        pc: u8,
        req: u16,
        ans: u8,
        /// C6 `--confirm-github`: the attempt's nonce, polls left, `link` already sent again.
        nonce: u8,
        polls: u8,
        resent: bool,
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
        /// Values the user has seen, and for which voter: bit `shown_bit(c, g)`.
        shown: u8,
        next_nonce: u8,
        procs: [Proc; 2],
        net: [u16; 2],
        c4_retired: u8,
        hub410: u8,
    }

    pub struct GhRun {
        pub states: usize,
        pub transitions: u64,
        /// The search stopped at `GH_STATE_CAP` before it reached every state.
        pub truncated: bool,
        pub found: Vec<Option<Vec<String>>>,
        /// A shortest trace to "Not promised" 12 between two voters, if reached.
        pub reused: Option<Vec<String>>,
        /// The crate's hub rows: distinct compared inputs per row, and the first difference.
        pub compared: String,
        pub crate_diff: Option<String>,
        /// The same of the crate's client rows.
        pub client: client::Summary,
    }

    fn g(x: u8) -> String {
        format!("g{}", x + 1)
    }

    fn shown_bit(c: u8, gen: u8) -> u8 {
        1 << ((c - 1) * GENS + gen)
    }

    /// Voter h holds value c as its pending code, in time.
    fn pending_in_time(h: &Voter, c: u8) -> bool {
        h.status == LIVE && h.acc == PENDING && !h.expired && h.code == c
    }

    /// H3 needs a new code for this request (else it answers without issuing one).
    fn needs_code(s: &S, req: u16) -> bool {
        let v = s.hub[(req & 0xf) as usize];
        let x = ((req >> 4) & 0xf) as u8;
        req >> 8 == LINK
            && v.status != RETIRED
            && !(v.status == LIVE && v.acc == CONFIRMED)
            && !(v.status == LIVE && v.acc == PENDING && v.nonce == x && !v.expired)
    }

    /// The voter's stored attempt has run out (it is dead, and stored until (E3) removes it).
    fn run_out(h: &Voter) -> bool {
        h.status == LIVE && h.acc == PENDING && h.expired
    }

    /// The value the voter's stored attempt holds, in time or run out.
    fn held(h: &Voter) -> Option<u8> {
        (h.status == LIVE && h.acc == PENDING && h.code != 0).then_some(h.code)
    }

    /// The values H3 may issue now: those no stored attempt holds (section 6: "a value is free
    /// again once no stored attempt holds it") - an attempt in time, the one being replaced
    /// included (ruling R6), and one that has run out but is still stored.
    fn free_codes(s: &S) -> Vec<u8> {
        (1..=CODES)
            .filter(|&c| !s.hub.iter().any(|h| held(h) == Some(c)))
            .collect()
    }

    /// (E3): the voter's run-out attempt is removed (when the hub handles a request of that
    /// voter, before the row, or by the sweep). Answers whether there was one.
    fn e3(s: &mut S, gi: usize) -> bool {
        if run_out(&s.hub[gi]) {
            s.hub[gi] = Voter {
                status: LIVE,
                ..Voter::default()
            };
            true
        } else {
            false
        }
    }

    /// Every way the hub can apply `req` now: (E3) first, then one successor, or one per value
    /// H3 may issue; and the comparison of the crate's `hub_step` with these successors
    /// (`Some`: the difference - then every successor carries GH-CRATE, and when the model has
    /// none, a step that changes nothing carries it).
    fn apply_all(
        bugs: Bugs,
        rows: CrateRows,
        s: &S,
        req: u16,
    ) -> (Vec<(S, u8, u32)>, Option<String>) {
        let gi = (req & 0xf) as usize;
        let mut u = s.clone();
        let removed = e3(&mut u, gi);
        let needs = needs_code(&u, req);
        let picks = if needs { free_codes(&u) } else { vec![0] };
        let mut out: Vec<(S, u8, u32)> = picks
            .iter()
            .map(|&c| {
                let mut t = u.clone();
                let (a, v) = apply(bugs, &mut t, req, c);
                (t, a, v)
            })
            .collect();
        let diff = compare_request(rows, s, req, removed, needs, &picks, &out);
        if diff.is_some() {
            for o in &mut out {
                o.2 |= 1 << GH_CRATE;
            }
            if out.is_empty() {
                out.push((s.clone(), A_NONE, 1 << GH_CRATE));
            }
        }
        (out, diff)
    }

    // ---- the comparison with the crate's rows (`CrateRows`)

    /// The one GitHub account the browser is signed in with.
    const ACCOUNT: AccountHash = AccountHash([0xac; 32]);

    fn code_of(c: u8) -> Code {
        Code::from_bits(u64::from(c))
    }

    fn value_of(code: Code) -> Result<u8, String> {
        (1..=CODES)
            .find(|&c| code_of(c) == code)
            .ok_or_else(|| format!("a code value outside the pool: {}", code.written()))
    }

    fn nonce(x: u8) -> Nonce {
        Nonce([x; 16])
    }

    fn nonce_of(n: &Nonce) -> Result<u8, String> {
        let x = n.0[0];
        if n.0.iter().all(|&b| b == x) && (1..=NONCES).contains(&x) {
            Ok(x)
        } else {
            Err(format!("a nonce the model never made: {n:?}"))
        }
    }

    /// The model's voter as the crate stores it; an attempt (in time or run out) has its last
    /// second in time at `UNTIL`.
    fn crate_voter(v: &Voter) -> CVoter {
        match v.status {
            UNKNOWN => CVoter::Unknown,
            RETIRED => CVoter::Retired,
            _ => CVoter::Live {
                account: match v.acc {
                    NONE => Account::None,
                    PENDING => Account::Pending {
                        nonce: nonce(v.nonce),
                        code: code_of(v.code),
                        until: UNTIL,
                    },
                    _ => Account::Confirmed {
                        account: ACCOUNT,
                        nonce: nonce(v.nonce),
                    },
                },
            },
        }
    }

    /// What the model keeps of a voter, as compared: status, account, nonce, code, run out.
    type Fields = (u8, u8, u8, u8, bool);

    fn fields(v: &Voter) -> Fields {
        (v.status, v.acc, v.nonce, v.code, v.expired)
    }

    /// The crate's voter as the model's, at clock `now`.
    fn model_fields(v: &CVoter, now: u64) -> Result<Fields, String> {
        Ok(match v {
            CVoter::Unknown => (UNKNOWN, NONE, 0, 0, false),
            CVoter::Retired => (RETIRED, NONE, 0, 0, false),
            CVoter::Live { account } => match account {
                Account::None => (LIVE, NONE, 0, 0, false),
                Account::Pending { nonce, code, until } => (
                    LIVE,
                    PENDING,
                    nonce_of(nonce)?,
                    value_of(*code)?,
                    now > *until,
                ),
                Account::Confirmed { account, nonce } => {
                    if *account != ACCOUNT {
                        return Err(format!("confirmed with another account: {account:?}"));
                    }
                    (LIVE, CONFIRMED, nonce_of(nonce)?, 0, false)
                }
            },
        })
    }

    /// The clock values an input is compared at: an attempt in time at its issue second and
    /// at its last second in time, a run-out one a second after that, any other voter at `T0`.
    fn nows(v: &Voter) -> Vec<u64> {
        if v.status == LIVE && v.acc == PENDING {
            if v.expired {
                vec![UNTIL + 1]
            } else {
                vec![T0, UNTIL]
            }
        } else {
            vec![T0]
        }
    }

    fn clock(now: u64) -> &'static str {
        match now {
            T0 => "at the issue second",
            UNTIL => "at `until`",
            _ => "at `until` + 1",
        }
    }

    /// The model's voter, packed (21 bits).
    fn voter_key(v: &Voter) -> u128 {
        u128::from(v.status)
            | u128::from(v.acc) << 2
            | u128::from(v.nonce) << 4
            | u128::from(v.code) << 8
            | u128::from(v.expired) << 12
            | u128::from(v.prev) << 13
            | u128::from(v.prev_nonce) << 17
    }

    /// The code index of one voter after a step of the crate: the value it held, less what
    /// the step says it removed or released, plus what it issued.
    fn index_after(
        before: Option<u8>,
        removed: Option<Code>,
        released: Option<Code>,
        issued: Option<Code>,
    ) -> Result<BTreeSet<u8>, String> {
        let mut held: BTreeSet<u8> = before.into_iter().collect();
        for (what, code) in [("removed (E3)", removed), ("released", released)] {
            if let Some(code) = code {
                let c = value_of(code)?;
                if !held.remove(&c) {
                    return Err(format!(
                        "the step {what} c{c}, a value the voter did not hold"
                    ));
                }
            }
        }
        if let Some(code) = issued {
            held.insert(value_of(code)?);
        }
        Ok(held)
    }

    /// The crate's answer against the model's (`expires_in`: what a `link` answer must say).
    fn same_answer(
        st: &CStep,
        name: &c3_votes::Name,
        a: u8,
        expires_in: u64,
    ) -> Result<(), String> {
        let heard = hubrows::read(&st.answer, name)?;
        let code;
        let secs = expires_in.to_string();
        let want = match a {
            A_OK => hubrows::ok(&[]),
            A_409 => hubrows::Heard::Status(409),
            A_410 => hubrows::Heard::Status(410),
            A_FORGOT => hubrows::ok(&[("deleted", "0")]),
            A_PENDING => hubrows::ok(&[("state", "pending")]),
            A_CONFIRMED => hubrows::ok(&[("state", "confirmed")]),
            A_GONE => hubrows::ok(&[("state", "gone")]),
            x if x & A_CODE != 0 => {
                code = code_of(x & 0xf).written();
                hubrows::ok(&[
                    ("code", &code),
                    ("url", hubrows::URL),
                    ("expires_in", &secs),
                ])
            }
            _ => return Err(format!("the model's answer {a} has no reading")),
        };
        if heard == want {
            Ok(())
        } else {
            Err(format!("the crate answers {heard:?}, the model {want:?}"))
        }
    }

    /// One request (H2-H5 with (E3) before the row): every clock value of the input, every
    /// candidate (none, and each pool value with the voter that holds it); the crate must give
    /// the model's successor for a value the model offers and `DrawAgain` for one it does not
    /// (a row that needs no code: the model's one successor for every candidate).
    fn compare_request(
        rows: CrateRows,
        s: &S,
        req: u16,
        removed: bool,
        needs: bool,
        picks: &[u8],
        out: &[(S, u8, u32)],
    ) -> Option<String> {
        let gi = (req & 0xf) as usize;
        let v = s.hub[gi];
        let holder = |c: u8| (0..GENS as usize).find(|&i| held(&s.hub[i]) == Some(c));
        let mut key = voter_key(&v) | u128::from(req >> 4) << 24;
        for c in 1..=CODES {
            let who = match holder(c) {
                None => 0u8,
                Some(i) if i == gi => 1,
                Some(_) => 2,
            };
            key |= u128::from(who) << (32 + 2 * c);
        }
        let row = match req >> 8 {
            LINK => R_H3,
            STATUS => R_H4,
            UNLINK => R_H5,
            _ => R_H2_GH,
        };
        let diff = rows_memo(row, key, || {
            let me = gi as u8 + 1;
            let pre = crate_voter(&v);
            let read = VoterRead {
                voter: &pre,
                stored_cases: 0,
                case: None,
            };
            let x = ((req >> 4) & 0xf) as u8;
            let payload = match req >> 8 {
                LINK => Payload::Link(nonce(x)),
                STATUS => Payload::LinkStatus(nonce(x)),
                UNLINK => Payload::Unlink,
                _ => Payload::Forget,
            };
            let name = hubrows::name(0x47);
            let verified = hubrows::verified(me, name, payload);
            for now in nows(&v) {
                let ctx = hubrows::ctx(Limits::V2, now);
                for value in 0..=CODES {
                    let cand = (value != 0).then(|| CodeCandidate {
                        code: code_of(value),
                        held_by: holder(value).map(|i| VoterId([i as u8 + 1; 16])),
                    });
                    let want = if !needs {
                        out.first()
                    } else {
                        picks
                            .iter()
                            .position(|&p| value != 0 && p == value)
                            .map(|i| &out[i])
                    };
                    let at = format!(
                        "{} for {} {}, candidate {}",
                        req_str(req),
                        g(gi as u8),
                        clock(now),
                        if value == 0 {
                            "none".to_string()
                        } else {
                            format!("c{value}")
                        }
                    );
                    match ((rows.step)(&verified, &read, &ctx, cand.as_ref()), want) {
                        (HubResult::DrawAgain, None) => {}
                        (HubResult::DrawAgain, Some(_)) => {
                            return Some(format!(
                                "{at}: the crate draws again, the model issues that value"
                            ))
                        }
                        (HubResult::Step(_), None) => {
                            return Some(format!(
                                "{at}: the crate takes the candidate, the model does not offer it"
                            ))
                        }
                        (HubResult::Step(st), Some((t, a, _))) => {
                            // A new code: 600 seconds left; the same code again: `until - now + 1`
                            // (ruling R3, revised: 600 at the issue second, 1 at `until`).
                            let expires_in = if needs {
                                hubrows::LIFE
                            } else {
                                (UNTIL + 1).saturating_sub(now)
                            };
                            if let Err(e) =
                                same_step(&v, &st, now, &t.hub[gi], *a, &name, expires_in)
                            {
                                return Some(format!("{at}: {e}"));
                            }
                        }
                    }
                }
            }
            None
        });
        if removed {
            rows_memo(R_E3, key, || diff.clone());
        }
        diff
    }

    /// The crate's step against the model's successor `post` and answer `a` of voter `pre`.
    fn same_step(
        pre: &Voter,
        st: &CStep,
        now: u64,
        post: &Voter,
        a: u8,
        name: &c3_votes::Name,
        expires_in: u64,
    ) -> Result<(), String> {
        let voter = st.voter.clone().unwrap_or_else(|| crate_voter(pre));
        let got = model_fields(&voter, now)?;
        if got != fields(post) {
            return Err(format!(
                "the crate's voter {got:?}, the model's {:?} (status, account, nonce, code, run out)",
                fields(post)
            ));
        }
        if st.issued.is_some() {
            match &voter {
                CVoter::Live {
                    account: Account::Pending { until, .. },
                } if *until == now + hubrows::LIFE - 1 => {}
                other => {
                    return Err(format!(
                        "a code issued {} is not in time for 600 seconds: {other:?}",
                        clock(now)
                    ))
                }
            }
        }
        // (H2 of a live voter deletes its cases - none here, so `delete_cases` changes nothing.)
        if st.case.is_some() {
            return Err("the step writes a case for a request that is no case message".into());
        }
        let index = index_after(held(pre), st.expired, st.released, st.issued)?;
        let want: BTreeSet<u8> = held(post).into_iter().collect();
        if index != want {
            return Err(format!(
                "the code index after the crate's step holds {index:?} for the voter (expired {:?}, released {:?}, issued {:?}), the model's {want:?}",
                st.expired.map(|c| c.written()),
                st.released.map(|c| c.written()),
                st.issued.map(|c| c.written())
            ));
        }
        same_answer(st, name, a, expires_in)
    }

    /// H6: the crate's `h6_confirm` with the voter that holds the typed value (run out or
    /// not) against the model's step from `s` to `t`.
    fn compare_h6(rows: CrateRows, s: &S, c: u8, t: &S) -> Option<String> {
        let key = u128::from(c)
            | voter_key(&s.hub[0]) << 8
            | voter_key(&s.hub[1]) << 32
            | voter_key(&t.hub[0]) << 56
            | voter_key(&t.hub[1]) << 80;
        rows_memo(R_H6, key, || {
            let holder = (0..GENS as usize).find(|&i| held(&s.hub[i]) == Some(c));
            let hv = holder.map(|i| crate_voter(&s.hub[i]));
            let confirmed =
                (0..GENS as usize).any(|i| t.hub[i].acc == CONFIRMED && s.hub[i].acc != CONFIRMED);
            for now in holder.map_or_else(|| vec![T0], |i| nows(&s.hub[i])) {
                let at = format!("c{c} typed {}", clock(now));
                let r = (rows.h6)(&code_of(c).written(), ACCOUNT, hv.as_ref(), now);
                if (r.answer == H6Answer::Confirmed) != confirmed {
                    return Some(format!(
                        "{at}: the crate answers {:?}, the model {}",
                        r.answer,
                        if confirmed {
                            "confirms"
                        } else {
                            "no such code"
                        }
                    ));
                }
                for i in 0..GENS as usize {
                    let got = match (&r.voter, holder == Some(i)) {
                        (Some(nv), true) => match model_fields(nv, now) {
                            Ok(f) => f,
                            Err(e) => return Some(format!("{at}: {e}")),
                        },
                        _ => fields(&s.hub[i]),
                    };
                    if got != fields(&t.hub[i]) {
                        return Some(format!(
                            "{at}: {} after the crate's step {got:?}, the model's {:?}",
                            g(i as u8),
                            fields(&t.hub[i])
                        ));
                    }
                }
                let before = holder.and_then(|i| held(&s.hub[i]));
                let want: BTreeSet<u8> = holder.and_then(|i| held(&t.hub[i])).into_iter().collect();
                match index_after(before, None, r.released, None) {
                    Ok(index) if index == want => {}
                    Ok(index) => {
                        return Some(format!(
                        "{at}: the code index holds {index:?} for the holder, the model's {want:?}"
                    ))
                    }
                    Err(e) => return Some(format!("{at}: {e}")),
                }
            }
            None
        })
    }

    /// The sweep: the crate's `remove_run_out` on a run-out attempt against the model's.
    fn compare_sweep(rows: CrateRows, pre: &Voter, post: &Voter) -> Option<String> {
        rows_memo(R_SWEEP, voter_key(pre), || {
            let now = UNTIL + 1;
            let (nv, code) = (rows.sweep)(&crate_voter(pre), now);
            match model_fields(&nv, now) {
                Ok(f) if f == fields(post) => {}
                Ok(f) => {
                    return Some(format!(
                        "the crate's voter {f:?}, the model's {:?}",
                        fields(post)
                    ))
                }
                Err(e) => return Some(e),
            }
            (code != Some(code_of(pre.code))).then(|| {
                format!(
                    "the sweep frees {:?}, the attempt held c{}",
                    code.map(|c| c.written()),
                    pre.code
                )
            })
        })
    }
    fn req_str(r: u16) -> String {
        let k = ["?", "link", "link_status", "unlink", "forget"][(r >> 8) as usize];
        let x = (r >> 4) & 0xf;
        if x == 0 {
            format!("{k}({})", g((r & 0xf) as u8))
        } else {
            format!("{k}({}, nonce n{x})", g((r & 0xf) as u8))
        }
    }
    fn ans_str(a: u8) -> String {
        match a {
            A_OK => "200".into(),
            A_409 => "409".into(),
            A_410 => "410 retired".into(),
            A_FORGOT => "200 deleted".into(),
            A_PENDING => "200 pending".into(),
            A_CONFIRMED => "200 confirmed".into(),
            A_GONE => "200 gone".into(),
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

    /// H2-H5 for one request, after (E3) removed the voter's run-out attempt (`apply_all`), so
    /// no row here reads one; `pick` is the value H3 issues when it needs a new code (one of
    /// `free_codes`).
    fn apply(bugs: Bugs, s: &mut S, req: u16, pick: u8) -> (u8, u32) {
        let kind = req >> 8;
        let x = ((req >> 4) & 0xf) as u8;
        let gi = (req & 0xf) as usize;
        let v = s.hub[gi];
        let before = v.status;
        let mut viol = 0u32;
        let ans = match kind {
            // H3 `link` with nonce x.
            LINK => {
                if before == RETIRED {
                    A_410
                } else if before == LIVE && v.acc == CONFIRMED {
                    A_409
                } else if before == LIVE && v.acc == PENDING && v.nonce == x && !v.expired {
                    // The same attempt again, in time: "the same code again, with the time it
                    // has left" (H3, draft 7) - `until` is kept.
                    A_CODE | v.code
                } else {
                    let c = pick;
                    debug_assert!(c != 0 && free_codes(s).contains(&c));
                    // Another attempt: the old code is dead and its value free once this step
                    // replaced it (only the planted bug keeps it).
                    let (prev, prev_nonce) =
                        if bugs.replaced_code_confirms && before == LIVE && v.acc == PENDING {
                            (v.code, v.nonce)
                        } else {
                            (0, 0)
                        };
                    s.hub[gi] = Voter {
                        status: LIVE,
                        acc: PENDING,
                        nonce: x,
                        code: c,
                        expired: false,
                        prev,
                        prev_nonce,
                    };
                    A_CODE | c
                }
            }
            // H4 `link_status` with nonce x.
            STATUS => match before {
                RETIRED => A_410,
                LIVE if v.acc == PENDING && v.nonce == x && !v.expired => A_PENDING,
                LIVE if v.acc == CONFIRMED && v.nonce == x => A_CONFIRMED,
                _ => A_GONE,
            },
            // H5 `unlink`: account none (a pending code is dead).
            UNLINK => match before {
                RETIRED => A_410,
                UNKNOWN => A_OK,
                _ => {
                    s.hub[gi] = Voter {
                        status: LIVE,
                        ..Voter::default()
                    };
                    A_OK
                }
            },
            // H2 `forget`.
            _ => {
                if before == LIVE && (s.c4_retired | s.hub410) & (1 << gi) == 0 {
                    viol |= 1 << GH_I8;
                }
                if bugs.h2_keeps_pending {
                    s.hub[gi].status = RETIRED;
                } else {
                    s.hub[gi] = Voter {
                        status: RETIRED,
                        ..Voter::default()
                    };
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
        (ans, viol)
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

    /// A step label, with the difference of the crate's row when there is one.
    fn labelled(label: String, diff: &Option<String>) -> String {
        match diff {
            Some(d) => format!("{label} [the crate's row differs: {d}]"),
            None => label,
        }
    }

    fn successors(bugs: Bugs, rows: CrateRows, cfg: GhCfg, s: &S, out: &mut Vec<(String, S, u32)>) {
        out.clear();
        // An old key file is put back (when there is none, so no key is lost).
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
        // H6, the browser: a signed-in account types any value ever shown, at any time - also
        // one shown for another voter, or for an attempt long replaced. Section 6, draft 7: it
        // "confirms whichever live voter holds that value as its pending code, in time, at that
        // moment": `confirmed(hash, its nonce)`.
        for c in 1..=CODES {
            let shown_for: Vec<u8> = (0..GENS)
                .filter(|&x| s.shown & shown_bit(c, x) != 0)
                .collect();
            if shown_for.is_empty() {
                continue;
            }
            let mut t = s.clone();
            let mut v = 0;
            let target = (0..GENS as usize).find(|&i| {
                let h = s.hub[i];
                pending_in_time(&h, c)
                    || (bugs.replaced_code_confirms
                        && h.status == LIVE
                        && h.acc == PENDING
                        && !h.expired
                        && h.prev == c)
            });
            let what = match target {
                Some(i) => {
                    let h = s.hub[i];
                    // GH-H4: the confirmation records the voter's nonce; the code must have been
                    // given for that nonce.
                    let given_for = if h.code == c { h.nonce } else { h.prev_nonce };
                    if given_for != h.nonce {
                        v |= 1 << GH_POLL;
                    }
                    t.hub[i].acc = CONFIRMED;
                    t.hub[i].code = 0;
                    t.hub[i].expired = false;
                    t.hub[i].prev = 0;
                    t.hub[i].prev_nonce = 0;
                    // "Not promised" 12 between two voters: the value was shown for another
                    // voter (an older attempt of theirs), and it is this voter's pending code
                    // now. Allowed by the text; the search reports that it reaches it.
                    if shown_for.iter().any(|&x| x as usize != i) {
                        v |= WITNESS;
                    }
                    format!(
                        "confirmed for {} (nonce n{}); the value was shown for {}",
                        g(i as u8),
                        s.hub[i].nonce,
                        shown_for
                            .iter()
                            .map(|&x| g(x))
                            .collect::<Vec<_>>()
                            .join(" and ")
                    )
                }
                None => "no such code".to_string(),
            };
            // GH-H6, the property of draft 7, read from the states before and after the step
            // (not from the rule): every voter the step changed held the typed value as its
            // pending code in time at that moment, and it changed one voter at most.
            let mut changed = 0;
            for i in 0..GENS as usize {
                if t.hub[i] != s.hub[i] {
                    changed += 1;
                    if !pending_in_time(&s.hub[i], c) {
                        v |= 1 << GH_DEAD;
                    }
                }
                if t.hub[i].acc == CONFIRMED && s.hub[i].acc != CONFIRMED && t.hub[i].status != LIVE
                {
                    v |= 1 << GH_ATTACH;
                }
            }
            if changed > 1 {
                v |= 1 << GH_DEAD;
            }
            let diff = compare_h6(rows, s, c, &t);
            if diff.is_some() {
                v |= 1 << GH_CRATE;
            }
            out.push((
                labelled(
                    format!("browser: value c{c} is typed (H6) -> {what}"),
                    &diff,
                ),
                t,
                v,
            ));
        }
        // Time passes: a pending code runs out. The attempt is dead at once - no row reads it -
        // but stays stored and holds its value until (E3) removes it.
        for i in 0..GENS as usize {
            if s.hub[i].acc == PENDING && !s.hub[i].expired {
                let mut t = s.clone();
                t.hub[i].expired = true;
                out.push((
                    format!(
                        "the pending code c{} of {} runs out (still stored)",
                        s.hub[i].code,
                        g(i as u8)
                    ),
                    t,
                    0,
                ));
            }
        }
        // (E3), the hub's sweep: a run-out attempt is removed, at any time; its value is free.
        for i in 0..GENS as usize {
            if run_out(&s.hub[i]) {
                let mut t = s.clone();
                e3(&mut t, i);
                let diff = compare_sweep(rows, &s.hub[i], &t.hub[i]);
                let v = if diff.is_some() { 1 << GH_CRATE } else { 0 };
                out.push((
                    labelled(
                        format!(
                            "the hub's sweep removes the run-out attempt of {} (c{} free)",
                            g(i as u8),
                            s.hub[i].code
                        ),
                        &diff,
                    ),
                    t,
                    v,
                ));
            }
        }
        for p in 0..2 {
            proc_steps(cfg, s, p, out);
        }
        // The hub applies requests: waiting ones, and ones still in flight (in any order).
        for p in 0..2 {
            let pr = s.procs[p];
            if matches!(pr.pc, WAIT | WAIT_STATUS | C5WAIT) && pr.ans == A_NONE {
                let (results, diff) = apply_all(bugs, rows, s, pr.req);
                for (mut t, a, v) in results {
                    t.procs[p].ans = a;
                    out.push((
                        labelled(
                            format!(
                                "hub applies P{}'s {} -> {}",
                                p + 1,
                                req_str(pr.req),
                                ans_str(a)
                            ),
                            &diff,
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
            let mut u = s.clone();
            for x in u.net.iter_mut() {
                if *x == r {
                    *x = 0;
                }
            }
            u.net
                .sort_unstable_by_key(|&x| if x == 0 { u16::MAX } else { x });
            let (results, diff) = apply_all(bugs, rows, &u, r);
            for (t, a, v) in results {
                out.push((
                    labelled(
                        format!(
                            "hub applies a request still in flight: {} -> {}",
                            req_str(r),
                            ans_str(a)
                        ),
                        &diff,
                    ),
                    t,
                    v,
                ));
            }
        }
    }

    /// The request stays in flight (a free slot, or the same request is there already).
    fn to_net(t: &mut S, req: u16) -> bool {
        match t.net.iter().position(|&x| x == 0 || x == req) {
            Some(slot) => {
                t.net[slot] = req;
                t.net
                    .sort_unstable_by_key(|&x| if x == 0 { u16::MAX } else { x });
                true
            }
            None => false,
        }
    }

    fn proc_steps(cfg: GhCfg, s: &S, p: usize, out: &mut Vec<(String, S, u32)>) {
        let pr = s.procs[p];
        let n = format!("P{}", p + 1);
        let (act, ret) = view(s);
        // The client's rows on the same input: one intake, and no lock (`retire` and `drop` are
        // one step each here). C6 is not stepped here: its rows are `c3_votes_client::github`.
        let rows = &cfg.client;
        let files = Files::of(s.act, s.ret, 0);
        let seen = if ret != 0 { 0x10 | (ret - 1) } else { act };
        let bit = |differs: bool| if differs { 1u32 << GH_CLIENT } else { 0 };
        if pr.prog == IDLE {
            if s.runs == 0 {
                return;
            }
            // C6 (allowed runs; one not allowed is refused before any request): none: `make`,
            // then by the state the files show; active: note g; retiring: refused (a deletion
            // is on its way). `--confirm-github` makes a nonce first.
            if ret == 0 {
                for prog in [P_CONFIRM, P_UNLINK] {
                    if prog == P_CONFIRM && s.next_nonce > NONCES {
                        continue;
                    }
                    let mut t = s.clone();
                    t.runs -= 1;
                    let nonce = if prog == P_CONFIRM {
                        t.next_nonce += 1;
                        s.next_nonce
                    } else {
                        0
                    };
                    t.procs[p] = Proc {
                        prog,
                        key: act,
                        pc: if act == 0 { MAKE } else { POST },
                        nonce,
                        polls: POLLS,
                        ..Proc::default()
                    };
                    let name = if prog == P_CONFIRM {
                        format!("--confirm-github` (nonce n{nonce})")
                    } else {
                        "--forget-github`".to_string()
                    };
                    out.push((format!("{n}: `c3 arena {name} starts (C6)"), t, 0));
                }
            }
            // C4: active(k): `retire(k)`; retiring(k): C5; then again from the files (note b).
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
            if client::read(rows, files, seen)
                | client::c4(rows, files, true, client::c4_goes(seen))
            {
                let label = format!("{n}: C4 starts: the client's row differs");
                out.push((label, s.clone(), bit(true)));
            }
            return;
        }
        let k = pr.key.wrapping_sub(1);
        let mut t = s.clone();
        let end = Proc::default();
        match pr.pc {
            MAKE => {
                // `make`: if neither key file is there, create `arena.key`; it answers with the
                // active key afterwards, and C6 goes on by the state the files show.
                if s.act == 0 && s.ret == 0 && s.next_gen < GENS {
                    t.act = s.next_gen + 1;
                    t.next_gen += 1;
                }
                let (a, _) = view(&t);
                let made = if seen == 0 {
                    Made::Create
                } else {
                    Made::Answer(a.checked_sub(1))
                };
                let v = bit(client::make(rows, files, made));
                if a == 0 {
                    t.procs[p] = end;
                    out.push((
                        format!("{n}: `make`: no active key afterwards; C6 is refused"),
                        t,
                        v,
                    ));
                } else {
                    t.procs[p].key = a;
                    t.procs[p].pc = POST;
                    out.push((format!("{n}: `make`; the active key is {}", g(a - 1)), t, v));
                }
            }
            POST | POST_STATUS | C5POST => {
                let mut c5_bits = 0;
                let (kind, gen) = match (pr.pc, pr.prog) {
                    (C5POST, _) => {
                        // C5 reads the key from `arena.key.retiring` now. None: nothing to sign;
                        // C4 reads the files again, C7 ends.
                        let signs = ret.checked_sub(1);
                        c5_bits = bit(client::read(rows, files, seen)
                            | client::c5_key(rows, files, pr.c4, signs));
                        if s.ret == 0 {
                            if pr.c4 {
                                t.procs[p].pc = READ;
                            } else {
                                t.procs[p] = end;
                            }
                            out.push((
                                format!("{n}: C5: no arena.key.retiring, nothing is signed"),
                                t,
                                c5_bits,
                            ));
                            return;
                        }
                        (FORGET, s.ret - 1)
                    }
                    (POST_STATUS, _) => (STATUS, k),
                    (_, P_CONFIRM) => (LINK, k),
                    _ => (UNLINK, k),
                };
                let nonce = if kind == LINK || kind == STATUS {
                    pr.nonce
                } else {
                    0
                };
                let req = (kind << 8) | (u16::from(nonce) << 4) | u16::from(gen);
                let mut v = c5_bits;
                if kind == FORGET && (s.c4_retired | s.hub410) & (1 << gen) == 0 {
                    v |= 1 << GH_I8;
                }
                t.procs[p].key = gen + 1;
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
                let link = pr.req >> 8 == LINK;
                // `link` sent again within the attempt (the same nonce), the first one still in
                // flight: the hub can apply both, in either order. (The first one lost, or its
                // answer lost, adds nothing: one `link(x)` then reaches the hub, as without the
                // repeat.)
                if cfg.resend && link && !pr.resent && pr.ans == A_NONE {
                    let mut again = s.clone();
                    again.procs[p].pc = POST;
                    again.procs[p].resent = true;
                    if to_net(&mut again, pr.req) {
                        out.push((
                            format!(
                                "{n}: no answer yet to {}; sends it again, the first is still in flight",
                                req_str(pr.req)
                            ),
                            again,
                            0,
                        ));
                    }
                }
                // The `forget` column of section 7's table; the answers to C6's own requests have
                // no row in the client.
                let forget = |heard: Heard, drops: bool| {
                    bit(pr.pc == C5WAIT && client::answer_forget(rows, (k, 0), heard, pr.c4, drops))
                };
                let other = forget(Heard::Other, false);
                let mut lost = s.clone();
                lost.procs[p] = end;
                if pr.ans == A_NONE {
                    let mut orphan = lost.clone();
                    if to_net(&mut orphan, pr.req) {
                        out.push((
                            format!(
                                "{n}: no answer to {}; gives up, the request is still in flight",
                                req_str(pr.req)
                            ),
                            orphan,
                            other,
                        ));
                    }
                    out.push((
                        format!(
                            "{n}: no answer to {}; gives up, the request is lost",
                            req_str(pr.req)
                        ),
                        lost,
                        other,
                    ));
                    return;
                }
                // Section 7: a `200` that is not confirmed (a body that does not parse, `ok`
                // not true, no `ack` naming the request, a member of its kind missing or out of
                // range) is "anything else" (F10-8): the same as this lost answer.
                out.push((
                    format!("{n}: the answer to {} is lost", req_str(pr.req)),
                    lost,
                    other,
                ));
                let a = pr.ans;
                t.procs[p].ans = A_NONE;
                let then = if a == A_410 {
                    // Section 7 (F10-10): `410` to `link`, `link_status` or `unlink` - "C7 for
                    // the key that signed it" (the command ends nonzero whatever C7 did; exit
                    // codes are not modelled). A `forget` never gets it (H2).
                    t.procs[p].pc = C7;
                    "C7"
                } else if pr.pc == C5WAIT && a == A_FORGOT {
                    t.procs[p].pc = DROP;
                    "drop"
                } else if pr.pc == WAIT && a & A_CODE != 0 {
                    t.shown |= shown_bit(a & 0xf, k);
                    t.procs[p].pc = POST_STATUS;
                    "prints the code; polls link_status"
                } else if pr.pc == WAIT_STATUS && a == A_PENDING && pr.polls > 1 {
                    t.procs[p].polls -= 1;
                    t.procs[p].pc = POST_STATUS;
                    "polls again"
                } else {
                    t.procs[p] = end;
                    match a {
                        A_CONFIRMED => "ends zero",
                        A_PENDING => "ten minutes passed, ends nonzero",
                        A_GONE => "ends nonzero",
                        _ => "ends",
                    }
                };
                let v = forget(Heard::Confirmed, t.procs[p].pc == DROP);
                out.push((
                    format!(
                        "{n}: receives {} to {} -> {then}",
                        ans_str(a),
                        req_str(pr.req)
                    ),
                    t,
                    v,
                ));
            }
            C7 => {
                // C7 for the key that signed the refused request.
                let next = if act == pr.key {
                    t.procs[p].pc = RETIRE;
                    1
                } else if ret == pr.key {
                    t.procs[p].pc = C5POST;
                    2
                } else {
                    t.procs[p] = end;
                    0
                };
                let x = t.procs[p].key.checked_sub(1);
                let v = bit(client::read(rows, files, seen) | client::c7(rows, files, k, next, x));
                out.push((format!("{n}: C7 for {}", g(k)), t, v));
            }
            RETIRE => {
                let done = s.act == pr.key && s.ret == 0;
                if done {
                    t.ret = s.act;
                    t.act = 0;
                    if pr.c4 {
                        t.c4_retired |= 1 << k;
                    }
                }
                // C4: again from the files; C7: then C5.
                t.procs[p].pc = if pr.c4 { READ } else { C5POST };
                let op = if done { Op::Done } else { Op::NoChange };
                let again = After::ReadAgain;
                let v = bit(client::retire(rows, files, k, op)
                    | (pr.c4 && client::c4_after_retire(rows, (k, 0), op, again)));
                out.push((
                    format!(
                        "{n}: retire({}){}",
                        g(k),
                        if done { "" } else { " does nothing" }
                    ),
                    t,
                    v,
                ));
            }
            DROP => {
                let op = if s.ret == pr.key {
                    Op::Done
                } else {
                    Op::NoChange
                };
                let again = After::ReadAgain;
                let mut v = bit(client::drop(rows, files, k, op)
                    | (pr.c4 && client::c4_after_drop(rows, (k, 0), op, again)));
                if s.ret == pr.key {
                    t.ret = 0;
                    if s.hub[k as usize].status != RETIRED {
                        v |= 1 << GH_I10;
                    }
                }
                if pr.c4 {
                    t.procs[p].pc = READ;
                } else {
                    t.procs[p] = end;
                }
                out.push((format!("{n}: drop({})", g(k)), t, v));
            }
            READ => {
                let what = if act != 0 {
                    t.procs[p].key = act;
                    t.procs[p].pc = RETIRE;
                    format!("active({}): retire", g(act - 1))
                } else if ret != 0 {
                    t.procs[p].key = ret;
                    t.procs[p].pc = C5POST;
                    format!("retiring({}): C5", g(ret - 1))
                } else {
                    t.procs[p] = end;
                    "none: ends zero".to_string()
                };
                let v = bit(client::read(rows, files, seen)
                    | client::c4(rows, files, false, client::c4_goes(seen)));
                out.push((format!("{n}: C4 goes round, key state {what}"), t, v));
            }
            _ => unreachable!(),
        }
    }

    pub fn explore(bugs: Bugs, rows: CrateRows, stop_on: Option<usize>, cfg: GhCfg) -> GhRun {
        rows_memo_reset();
        client::memo_reset();
        let init = S {
            next_nonce: 1,
            putback: 1,
            runs: cfg.runs,
            ..S::default()
        };
        let mut truncated = false;
        let mut index: HashMap<S, u32> = HashMap::new();
        let mut parent: Vec<(u32, String)> = vec![(0, String::new())];
        let mut found: Vec<Option<Vec<String>>> = vec![None; NAMES.len()];
        let mut reused: Option<Vec<String>> = None;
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
            if index.len() > GH_STATE_CAP {
                truncated = true;
                break 'bfs;
            }
            successors(bugs, rows, cfg, &s, &mut buf);
            for (label, t, tv) in buf.drain(..) {
                transitions += 1;
                if tv & WITNESS != 0 && reused.is_none() {
                    let mut tr = trace(&parent, id);
                    tr.push(label.clone());
                    reused = Some(tr);
                }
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
        let (compared, crate_diff) = rows_memo_summary();
        GhRun {
            states: index.len(),
            transitions,
            truncated,
            found,
            reused,
            compared,
            crate_diff,
            client: client::memo_summary(),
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

    pub fn bounds(cfg: GhCfg) -> String {
        format!(
            "1 machine, 2 processes, {} runs, {GENS} key generations, a pool of {CODES} code values \
             (issued again once no stored attempt holds them; a run-out attempt holds its value \
             until (E3) or the sweep removes it), {NONCES} nonces, {POLLS} poll per attempt, \
             `link` sent again within an attempt {}, 1 old key file put back, 2 requests in flight",
            cfg.runs, cfg.resend
        )
    }
}

fn github_search(number: u8, title: &str, cfg: github::GhCfg) -> Option<Vec<String>> {
    let _one_at_a_time = serial();
    let start = Instant::now();
    let run = github::explore(github::Bugs::default(), CRATE_ROWS, None, cfg);
    eprintln!(
        "[votes model] {title}: {} states, {} transitions, {:.1} s{}; bounds: {}",
        run.states,
        run.transitions,
        start.elapsed().as_secs_f64(),
        if run.truncated {
            " - TRUNCATED at the state cap"
        } else {
            " - complete"
        },
        github::bounds(cfg)
    );
    eprintln!(
        "[votes model]   the crate's hub rows compared, distinct inputs: {}",
        run.compared
    );
    if let Some(d) = &run.crate_diff {
        eprintln!("[votes model]   the crate's rows differ - {d}");
    }
    run.client.print();
    match &run.reused {
        Some(tr) => eprintln!(
            "[votes model]   reached (\"Not promised\" 12): a value shown for one voter confirms another that holds it as its pending code now - shortest trace, {} steps",
            tr.len()
        ),
        None => eprintln!(
            "[votes model]   not reached: a value shown for one voter confirms another"
        ),
    }
    let report = github::render(&run.found);
    assert!(
        !run.truncated && report.is_empty(),
        "{title}: cut at the state cap {}; violations found (shortest traces):\n{report}",
        run.truncated
    );
    run.client.assert_covers(number);
    run.reused
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn github_rows_h3_h6() {
    let reused = github_search(10, "GitHub rows H3-H6", github::ROWS);
    // F10-6: the trace "A got z, the code stops being A's, B gets z, the confirmation typed
    // for A arrives -> B is confirmed" is allowed by the text ("Not promised" 12); the search
    // must reach it, so that GH-H6 is checked where values come back.
    let tr = reused.expect("the GitHub search must reach a value of one voter confirming another");
    print_trace(
        "F10-6: a value shown for one voter, issued again, confirms the other voter",
        &tr,
    );
}

#[test]
#[ignore = "exhaustive search: run with the command in the header of this file"]
fn github_one_attempt_sends_link_twice() {
    github_search(
        11,
        "GitHub rows, one attempt sends `link` twice",
        github::RESENT,
    );
}

/// A planted test of the GitHub rows: `bugs` in the model's rows or `rows` spoiling the
/// crate's; the search stops at the first violation of `index` and must find one.
fn planted_github(title: &str, bugs: github::Bugs, rows: CrateRows, index: usize) {
    let _one_at_a_time = serial();
    let run = github::explore(bugs, rows, Some(index), github::ROWS);
    let shown: Vec<Option<Vec<String>>> = run
        .found
        .iter()
        .enumerate()
        .map(|(k, f)| if k == index { f.clone() } else { None })
        .collect();
    eprintln!(
        "[votes model] planted: {title}: {} states; the crate's rows compared, distinct inputs: {}{}{}",
        run.states,
        run.compared,
        run.crate_diff
            .as_ref()
            .map_or(String::new(), |d| format!("\n    the crate's rows differ - {d}")),
        github::render(&shown).replace('\n', "\n    ")
    );
    assert!(
        run.found[index].is_some(),
        "the explorer must find it: {}",
        github::NAMES[index]
    );
}

#[test]
fn planted_h2_keeps_pending_code_is_found() {
    let bugs = github::Bugs {
        h2_keeps_pending: true,
        ..github::Bugs::default()
    };
    planted_github(
        "H2 keeps the pending code",
        bugs,
        CRATE_ROWS,
        github::I2_INDEX,
    );
}

#[test]
fn planted_replaced_code_confirms_is_found() {
    let bugs = github::Bugs {
        replaced_code_confirms: true,
        ..github::Bugs::default()
    };
    planted_github(
        "a replaced code still confirms",
        bugs,
        CRATE_ROWS,
        github::DEAD_INDEX,
    );
}

/// The crate's rows spoiled in one way each: the comparison with the model's rows must find
/// every one (it shows that the comparison runs on that row).
fn planted_crate_row(title: &str, rows: CrateRows) {
    planted_github(title, github::Bugs::default(), rows, github::CRATE_INDEX);
}

#[test]
fn planted_crate_forget_keeps_pending_is_found() {
    planted_crate_row(
        "the crate's `forget` keeps the pending code",
        CrateRows {
            step: spoiled_rows::forget_keeps_pending,
            ..CRATE_ROWS
        },
    );
}

#[test]
fn planted_crate_link_keeps_old_code_is_found() {
    planted_crate_row(
        "the crate's `link` with another nonce leaves the old code alive",
        CrateRows {
            step: spoiled_rows::link_keeps_old_code,
            ..CRATE_ROWS
        },
    );
}

#[test]
fn planted_crate_status_pending_when_run_out_is_found() {
    planted_crate_row(
        "the crate's `link_status` says `pending` for a run-out attempt",
        CrateRows {
            step: spoiled_rows::status_pending_when_run_out,
            ..CRATE_ROWS
        },
    );
}

#[test]
fn planted_crate_e3_skipped_is_found() {
    planted_crate_row(
        "the crate skips the (E3) removal",
        CrateRows {
            step: spoiled_rows::e3_skipped,
            ..CRATE_ROWS
        },
    );
}

#[test]
fn planted_crate_h6_confirms_run_out_is_found() {
    planted_crate_row(
        "the crate's H6 confirms a run-out code",
        CrateRows {
            h6: spoiled_rows::h6_confirms_run_out,
            ..CRATE_ROWS
        },
    );
}

#[test]
fn planted_crate_case_from_retired_is_found() {
    let cfg = Cfg {
        hub_rows: CrateRows {
            step: spoiled_rows::case_from_retired,
            ..CRATE_ROWS
        },
        ..Cfg::small(HUB, Bugs::default())
    };
    let run = planted(
        "planted: the crate accepts a case message from a retired voter",
        cfg,
    );
    assert!(
        run.found[HUB].is_some(),
        "the explorer must find the crate's H1 merging for a retired voter"
    );
}
