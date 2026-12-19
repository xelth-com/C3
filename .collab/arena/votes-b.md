# Arena votes, variant B: the guarantee, what is not promised, the transitions (draft 4, 2026-12-19)

**Status: a text to be accepted BEFORE any code.** It replaces the section "C3" and the message format of
`stage2-contract.md`. How votes are counted (pairs, weights, the three fits, the public JSON) stays as that page has it.
The code of 0.2.24 (`crates/c3/src/telemetry/votes/`, switched off) is to be replaced, not patched.

Why a new design: four acceptance passes found 16, 13, 11 and 15 defects without converging. 53 of them concern the
votes; the kinds that came back in two or more passes all rest on one thing - rules kept in changeable files on the
user's machine (a state file, a revision counter, kept plans, a deletion marker, a floor). Here the hub keeps the
rules, and the machine keeps one file that matters.

## 1. Words

- **records**: what one checkout holds of a task - the ledger entries (`sessions.json`) and the findings with their
  histories (`findings.json`). A history only grows: every status, judged severity and link is one event of it.
- **key**: an Ed25519 key in the telemetry home. Voter id = 32 hex of `SHA-256("c3-arena-voter-v1\n" || public key)`.
  `mac` = `SHA-256("c3-arena-mac-v1\n" || the seed)`; every derived value below is `HMAC-SHA256(mac, ...)`, cut.
- **allowed** (a property of one run of `c3`, read once when the run starts): this build has the votes on,
  telemetry is on for the run, the notice that names the votes is on record, and either there is no key file or the
  key file names the intake this run is configured for. A key names the intake of the run that made it, for good.
- **mark**: a member `"arena"` of a ledger entry, 32 hex of `HMAC(mac, "mark\n" || consult_id)`, written with the
  entry when a consultation ends in an allowed run and the key that was active when it STARTED is still the active
  key when the key state is read at its end. Written once, never changed. It proves to
  the holder of the key, and to nobody else, that this installation ran that reply under that key.
- **case**: the replies of one task with equal purpose, brief, tree, base commit and diff, as stage 1 groups them
  (`c3_core::arena::task_cases`). The task's name is the directory entry's own spelling, not what was typed.
  A case is **mine** when at least one of its replies carries the current key's mark, **whole** when all do,
  **contested** when it has replies of at least two different models, and **decided** when its evidence holds at
  least one event the coordinator wrote. Replies are never changed, so mine, whole-or-not and contested only move
  one way as evidence grows; a case that counts in any copy of the records is contested and decided in every copy
  that holds at least the same evidence.
- **evidence** of a case: every reply of it, and every history event of every finding it uses - "uses" follows every
  link that any event of those findings ever named, also one that was cut later. Evidence only grows while histories
  only grow.
- **token**: 16 hex of `HMAC(mac, "token\n" || case digest || canonical text of one reply or event)`. The canonical
  text holds the finding id and every member the outcome reads (for a reply: consult id, model, its finding ids,
  whether it carries the mark; for an event: time, status, author, judge's model, severity, link, whether it has
  evidence, its place among equal events). So equal token sets give equal outcomes, as long as C3 alone wrote the
  histories (it only appends). The canonical text is fixed by this page and does not depend on the rules number:
  equal records give equal tokens in every build. A build that needs another canonical text makes new case ids
  (another prefix than `"case\n"`); the cases sent before stay as last sent ("Not promised" 4). A token says nothing
  without the key and differs between cases and between voters.
- **snapshot** of a case: a pure function of (records, key, rules number), no other input:
  `{"v":2,"kind":"case","case":C,"rules":N,"seen":[tokens, sorted],"units":U,"players":[...]}` with
  `C` = 32 hex of `HMAC(mac, "case\n" || case digest)`. `players` as in contract v1 when the case is whole and gives
  at least one duel between listed models; otherwise `"units":0,"players":[]` (an **empty** snapshot: nothing counts;
  it names no model). More than 1024 tokens: `{"v":2,"kind":"case","case":C,"rules":N,"over":true}`.
- **rules number**: one integer for the way units are counted AND the list of models of that build. A build that
  changes either has a higher number. The hub knows which numbers it accepts.
- A **message** is a snapshot signed as in v1 (prefix `c3-arena-v2\n`), at most 32 KiB. Its **name** is the SHA-256
  of its payload.

## 2. The guarantee

**G1 - consent.** C3 makes a key, writes a mark, and makes or sends a message only in an allowed run; a snapshot is
made only for a case that is mine, contested and decided, and it has players only when the case is whole. The one exception is
the deletion (G6), which a command of the user starts whatever the switches say.

**G2 - what leaves.** A message holds nothing but the case id, the rules number, the tokens and the outcome (keys
of listed models and numbers of problems). The case id and the tokens are HMAC values that only the key can make;
no text, path, name or time is in a message. The hub stores it under the voter id with the month, and no address.

**G3 - one result, whatever the order.** For one voter and one case the hub's state is a function of the SET of
case messages it accepted; order, repeats and timing change nothing. With U = the union of their tokens and V = the
highest rules number among them, the case counts if and only if at least one accepted message has exactly the tokens
U and the number V, all such messages have one and the same outcome, that outcome has players, and no accepted
message said `over`.

**G4 - nothing counts by default.** So a case counts nothing while it is incomplete (no message has exactly U at
V), disputed (two outcomes at U and V), empty or over the bound. A message whose tokens are not all of U, or whose
number is below V, never counts again, whatever arrives later; only a message with exactly U and V can.

**G5 - it arrives.** When an allowed run with an active key reads a task's records (the moments are listed under
the C3 table, note f), it makes the snapshot of every case that is mine, contested and decided. If those messages are accepted,
and the hub was never sent a token of that case that these records lack, nor a higher rules number, nor another
outcome with exactly these tokens and this number, then the hub's state of the case is the outcome of these records. C3 promises no time: a message goes at a random moment within 24
hours and again until the hub answers.

**G6 - deletion.** A `forget` the hub answered leaves at the hub no case and no account link of that voter - only
the retired voter id - and the hub then refuses every other message signed with that key for good, whenever and
wherever it was signed, queued or sent. The hub applies the requests of one voter (case, forget, link,
confirmation, unlink) one at a time. C3 keeps the key until the hub answered. On the machine where the deletion was
asked, and while its key files are as C3 left them, a run that starts after the deletion was asked signs nothing but
the `forget` with that key. A run that had read the key before may still write a mark, queue or send; so may a
second machine with a copy of the key, or a machine where an old key file was put back - none of them can know - and
the hub settles all of it: deleted with the rest, or refused. A `forget` is signed only with a key read from
`arena.key.retiring`, a file that only the user's command or the hub's `retired` answer makes. A reply marked under
a retired or lost key never counts under another key.

**G7 - only the key decides.** The other local files - the queued and the acknowledged messages - may
be lost, put back from any earlier copy, present on a second machine, or used by two processes at once: G3 to G6
hold. That can delay a message or send it twice; the hub's state stays the function of G3 over the messages it accepted.

## 3. Not promised

1. **A user who lies**: invented or edited records, a changed program, many keys. The page does not say "cannot be
   forged". Whether votes without GitHub get a bound is the operator's open question, decided on real votes.
2. **A lost key**: the active or the retiring key file gone, or replaced by something that is not a key of C3. The
   votes sent with it stay at the hub and C3 cannot delete them (`c3 arena --sent` says so); a new key starts with
   nothing. (An OLD key file put back is not this: the hub refuses it and row C7 ends it. Put back over a newer key
   file, it removes that newer key - and that one is lost.)
3. **The hub's own storage**: a hub put back from a backup, its operator, two hub processes that write without the
   one-at-a-time rule of G6.
4. **Records that lost what the hub was sent**: copies of a task that went different ways and were never joined, a
   history that was rewritten or reset, a task folder deleted. The case then counts nothing or stays as last sent.
   A task folder that was renamed is a new case under the new name, and the same replies may then count under both
   names. C3 does not repair either.
5. **Records nobody reads again**: C3 learns of a change only at the moments G5 names. With telemetry switched off
   later nothing more goes out, a correction neither.
6. **Unlinkability**: votes are pseudonymous. The hub sees a request's address (and does not store it), the number
   of events of a case (its tokens) and the month. A case that has a reply without the mark - telemetry was off for
   it, or another key ran it - is reported as an empty snapshot: the hub learns that it exists and does not count.
7. **Other installations**: a teammate's C3 never votes on replies it did not run. Two machines with one copied key
   are one voter; the hub joins what they send.
8. **A message the hub refuses for good** (a rules number it does not know yet, the cap of cases per voter for a NEW
   case): it changes nothing at the hub, is shown by `c3 arena --sent`, and is tried again at most once a day. The
   cap never refuses a message for a case the hub already holds.
9. **The clock**: only the random delay reads it.

## 4. Local files (telemetry home) - all of them

| File | What it is | Lost | An older copy put back | Two processes |
|---|---|---|---|---|
| `arena.key` (active) or `arena.key.retiring` | the voter; names its intake | "Not promised" 2 | the same key: nothing changes; a retired one: the hub says `retired`, row C7 | changed only by `make`, `retire(k)`, `drop(k)` below |
| `arena-msg/<voter>/<name>` | one queued message with its due time; only the due time is ever rewritten (after a refusal) | the message is made again when the task is read again (G5) | sent again; G3 | written beside and renamed, so both write the same file |
| `arena-msg/<voter>/<name>.ok` | the same file, renamed after the hub acknowledged that name; what `c3 arena --sent` shows word for word | the message is made and sent again; G3 | nothing: the hub did acknowledge it | the second rename finds no file and is skipped |
| `notice-shown` (exists today) | level 2: the notice named the votes | the notice shows again; runs until then are not allowed | the same | as today; written after the notice was printed |

The key files change in three ways only, each under the lock `arena.key.lock`, which is held for these file
operations alone and never across a request, and each names the key it expects:
`make` - if neither key file is there, create `arena.key` with a new key; it answers with the active key there
is afterwards, if any;
`retire(k)` - if `arena.key` holds k and there is no `arena.key.retiring`, rename it to `arena.key.retiring`;
`drop(k)` - if `arena.key.retiring` holds k, remove `arena-msg/<k>` and then that file.
An operation whose condition does not hold does nothing. One that cannot get the lock or write does nothing and
says so (a command then ends nonzero).

There is no state file, no revision counter, no kept plan, no salt, no deletion marker, no floor. "Is this case
already sent" is not kept: it is a file of that name being there, and losing it only repeats a message. A folder
`arena-msg/<v>` of any voter other than the active key's is removed by whichever run sees it (a run that raced a
deletion, or a copy put back, can leave one; nothing is ever sent from it).

## 5. Transitions - C3

Key state: `none`, `active(k)`, `retiring(k)`.

| # | Event | none | active(k) | retiring(k) |
|---|---|---|---|---|
| C1 | an allowed run starts a consultation | `make` (a key for the configured intake); remember the key it answers with, if any | remember k | remember nothing |
| C1e | that consultation ends (state as it is THEN) | no mark | the active key is the one remembered: write `mark(k)` into its ledger entry (the state is read once; a deletion asked after that read leaves the mark, and the reply never counts); another key: no mark | no mark |
| C1x | a consultation in a run that is not allowed | nothing, no mark | no mark | no mark |
| C2 | an allowed run read a task (note f) | nothing | every case that is mine, contested and decided: make the snapshot; if neither `<name>` nor `<name>.ok` is there, write `<name>` with a due time within 24 h | nothing |
| C3 | the sender of an allowed run finds a due message | nothing is sent (a folder found without a key is another voter's: removed) | POST it. `200` naming this message: rename the file to `<name>.ok`. `410`: C7 for the key that signed it. Refused for good (`400`, `401`, `403`, `413`): keep it, try at most once a day. Later (`429`, `5xx`, no answer): keep it | first C5; no case message is sent |
| C4 | `c3 arena --forget`, and the FIRST step of `c3 forget-me` (with `--local` too), in any run | says: no key here; what a lost key sent stays at the hub | `retire(k)`; then C5 if `arena.key.retiring` is there | C5 |
| C5 | send `forget`, signed with the key read from `arena.key.retiring` | not reached | not reached (only after `retire`) | `200`: `drop(k)` -> none. Otherwise it stays retiring, the command ends nonzero and says so; every allowed sender and every repeat of the command tries again |
| C6 | `c3 arena --confirm-github` / `--forget-github` in an allowed run | make a key as C1, then as active | note (g) | refused: a deletion is on its way |
| C7 | the hub answers `410 retired` to a request that key j signed (anything but a `forget`) | nothing | j is k: `retire(k)`, then C5 (the hub answers a retired voter's `forget` with `200`). j is another key: nothing | j is k: C5. Another: nothing |

Notes. (a) C4 has no precondition that can fail before `retire`: no reference, no intake check, no request. (b) A
message already on its way when C4 runs is harmless: the hub applies it before the `forget` (then it is deleted with
the rest) or after it (then it is refused). (c) After C5 the next allowed consultation that STARTS makes a new key by C1; a consultation that was running
through the deletion gets no mark (C1e); the
replies made under the old key carry the old mark and are never whole under the new one - that is what keeps a
forgotten vote from coming back, on this machine or on one where an old key file was put back. (d) The sender sends
only from the folder of the active key. (e) The state is read from the files: `arena.key.retiring` there - retiring,
whatever else is there; else `arena.key` there - active; else none. A file that does not hold a key is "Not
promised" 2: nothing is sent and `c3 arena` says so. (f) C2 runs for one task at the end of `c3 findings --status`,
`--severity` and `--same-as` on it and at the end of `c3 consult` on it (after C1e), and for every task `c3 arena`
reads. Nothing else makes a snapshot. (g) `--confirm-github` sends `link`, prints the code and the address, then
asks `link_status` until it says confirmed or the code ran out; `--forget-github` sends `unlink`. The code is kept
at the hub only; C3 stores nothing for it.

## 6. Transitions - the hub

Voter: `unknown`, `live`, `retired` (`retired` is kept for good and holds only the voter id). A live voter's
account: `none`, `pending(code, until)`, `confirmed(account hash)`. A live voter's case: absent, or
`(U, V, C)` with `C` one of `nothing`, `one(outcome)`, `disputed`; or `over`.
Every row reads the voter's state and writes in one step that no other row of the same voter interleaves with.

| # | Request | unknown | live | retired |
|---|---|---|---|---|
| H1 | a case message (signature good, well formed, rules number accepted) | becomes live (cap of new voters: `429`, later), then as live | merge, see below; `200 {"ack": name, "state": ...}` | `410 retired` |
| H2 | `forget` | becomes retired; `200 {"deleted":0}` | deletes its cases, account and pending code; becomes retired; `200 {"deleted":n}` | `200 {"deleted":0}` |
| H3 | `link` | becomes live with `pending` | `none` or `pending`: a new `pending` code; `confirmed`: `409` | `410 retired` |
| H4 | `link_status` | `200`, nothing | `200`, the account state | `410 retired` |
| H5 | `unlink` | `200` | account becomes `none` | `410 retired` |
| H6 | a confirmation from the browser (a signed-in GitHub account types a code) | "no such code" (a code exists only for a live voter) | `pending` with that code and in time: `confirmed`; else "no such code" | "no such code"; nothing is attached |

The merge of a message `(S, N, o)` or `over` into a case:
1. the case is `over`, or the message says `over`, or `U ∪ S` has more than 1024 tokens: the case is `over` (it
   keeps no tokens and never counts; only a `forget` removes it);
2. otherwise `U' = U ∪ S`, `V' = max(V, N)`;
   `C' = (C if U' = U and V' = V, else nothing) ⊔ (one(o) if S = U' and N = V', else nothing)`, where
   `nothing ⊔ x = x`, `one(o) ⊔ one(o) = one(o)`, `one(o) ⊔ one(p) = disputed` for `o ≠ p`, `disputed ⊔ x = disputed`.
3. The case counts when `C' = one(o)` and `o` has players. `state` in the answer: `counts`, `empty`, `incomplete`,
   `disputed`, `over`.
A new case over the voter's cap of cases is refused (`403`) and nothing is stored; a message for a stored case is
never refused by that cap. The hub stores per case: voter id, case id, U, V, C with the outcome, the month.

Answers a client can get, and what C3 does with each: `200` (done); `410 retired` (C7); for good - `400` malformed
or a rules number the hub does not accept, `401` signature, `403` cap of cases, `413` too large - kept and tried at
most once a day; later - `429` (after its `Retry-After`), any `5xx`, no answer. `409` only to `link` on a confirmed
voter.

`disputed` is a safety net. One honest build cannot reach it: equal tokens mean equal records as far as the outcome
reads them (section 1). It is reached by records changed outside C3 or by two builds that disagree under one rules
number.

## 7. Where the 53 findings of the four passes go

| Kind (count) | What it rested on | Here |
|---|---|---|
| a local file as authority (13): state put back or half written, kept plans lost, a floor | `arena-votes.json`, `arena-plan-owed/`, the salt, the revision counter | the files do not exist; G7, section 4 |
| ... the wrong key signs a deletion (4 of the 13) | key and state read apart, compared | `retire(k)` and `drop(k)` name the key they expect; a `forget` is signed only with a key so retired; another's key file: "Not promised" 2 |
| copies of the records disagree (4, one in every pass) | "the first read stands", times | G3, G4: the union; nothing counts until one copy holds all |
| two deletions overlap (2) | a marker one of them clears | no marker; the rename and H2 can both be repeated |
| a changed case, the old vote still goes (5) | a plan that failed or was settled wrongly | no plan: C2 makes the snapshot anew; an old message is harmless (G4) |
| a forgotten vote comes back (2) | a floor compared with times | marks, note (c) |
| deletion not recorded before a check failed (4, one in every pass) | reference and intake checks before the marker | C4, note (a) |
| success reported while the deletion is owed (3) | several steps with one exit code | C5: zero only after the hub's `200` |
| a request starts after the deletion was asked (2) | a check before the request | note (b): the hub's order decides |
| GitHub requests ignore the deletion (1) | no common gate | C6, H3-H6 |
| the same case under two names on Windows (1) | the typed task name | the directory entry's spelling |
| consent (4) | `"telemetry": "on"` of any build; the marker written early | the mark; "allowed" is read at the start of the run |
| an answer accepted without naming what was sent (1) | - | `ack` must be the message's name |
| texts (7) | help and README written beside the code | written from these tables after they are accepted; not in this text |

## 8. The check before code (the order the operator approved)

1. This text and the two tables are accepted.
2. A model of both tables is explored exhaustively, as a Rust test without new dependencies: two copies of one
   task's records that take events from a set of three (and can be joined), two rules numbers, two processes whose
   steps interleave (read key, write a queued file, POST, rename to `.ok`, `make`, `retire`, `drop`),
   a message folder that can be lost or put back to any earlier content, a second machine with the same key,
   two key generations, the hub applying, repeating and reordering requests, `forget` at any point. After every
   step: the hub's state equals the function of G3 over the accepted set; nothing is stored under a retired voter;
   a case that counts has the outcome of some copy whose tokens are exactly U; no message with players exists for a
   case that is not whole; a `forget` is signed only with a key that C4 retired or that the hub called retired, and
   a voter the hub accepted a message from becomes retired only by such a `forget`; no reply carries the mark of a
   key that was not the active key when its consultation started and when the key state was read at its end. After a fair end (every queued message delivered, a copy that holds all events read):
   the hub's state is that copy's outcome.
   **Done for draft 4 (2026-12-19):** `crates/c3-core/tests/votes_model.rs`. The bounds above did not fit one
   search, so six searches split them (each has every rule; the file's header lists the bounds of each), plus one
   for the GitHub rows: 8.1 million states, every search complete, no check fails. Run on draft 2 the same explorer
   had shown three sentences of G6 to be stronger than the tables (a mark written a moment after a deletion was
   asked; an old key file put back; a second machine) and one open choice in C4/C5 (which key signs the `forget`);
   draft 4 words them as they are. Seven planted rule changes are each found, among them the C7 of draft 1 (a
   21-step trace). Limits of the model: two key generations, the lock as one step, "what a second machine does
   after a deletion elsewhere" checked along one continuation.
3. The model writes its traces as vectors (JSON) that the hub's merge and C3's snapshot are both tested against.
4. Code: the hub (xelth.com) first, then C3. 5. Acceptance asks one thing: does the code keep sections 2, 5 and 6.

## 9. What changes for the user against the design of 0.2.24 (the operator's decisions, not part of the acceptance)

- P1. Copies that disagree: the case counts nothing until one copy holds everything ("the first read stands" is gone).
- P2. After a deletion the hub keeps the retired voter id for good, and nothing else.
- P3. The hub learns how many events a case has, and learns of a case that does not count (an empty snapshot).
- P4. Only the installation that ran a review votes on it: a mark (32 hex, meaningless without the key) is written
  into the ledger entry, which is a file people commit.
- P5. `c3 forget-me` always deletes the votes at the hub, with `--local` too; `c3 arena --forget` deletes only them.
