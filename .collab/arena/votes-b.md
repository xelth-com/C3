# Arena votes, variant B: the guarantee, what is not promised, the transitions (FROZEN 2026-12-19)

**Status: FROZEN on 2026-12-19.** It is draft 8 plus the erratum a council asked for (handoffs 16-20; decisions in
`.collab/votes-b/state.md`): eleven decisions, marked (E1) to (E11) where they stand; the acceptor's closure pass
(handoff 22) closed eight of them and changed three sentences - in G5 and (E1), in (E3) and "Not promised" 8, in
(E10) - which stand here as she wrote them. The text is reopened only for a counterexample, for two results it
allows where one was meant, or for a changed product decision. The layer below it is code (section 10). It replaces the section "C3" and the message format of
`stage2-contract.md`. How votes are counted (pairs, weights, the three fits, the public JSON) stays as that page has it.
The code of 0.2.24 (`crates/c3/src/telemetry/votes/`, switched off) is to be replaced, not patched.

Why a new design: four acceptance passes found 16, 13, 11 and 15 defects without converging. 53 of them concern the
votes; the kinds that came back in two or more passes all rest on one thing - rules kept in changeable files on the
user's machine (a state file, a revision counter, kept plans, a deletion marker, a floor). Here the hub keeps the
rules, and the machine keeps one file that matters.

## 1. Words

- **records**: what one checkout holds of a task - the ledger entries (`sessions.json`) and the findings with their
  histories (`findings.json`). A history only grows: every status, judged severity and link is one event of it.
- **key**: an Ed25519 key in the telemetry home; its file (section 4) holds the 32 bytes of the seed and names the
  intake it was made for, for good. Voter id = the first 32 hex digits of
  `SHA-256("c3-arena-voter-v1\n" || the 32 bytes of the public key)`. `mac` = the 32 bytes of
  `SHA-256("c3-arena-mac-v1\n" || the 32 bytes of the seed)`. Every derived value below is the first n hex digits
  of `HMAC-SHA256` with those 32 bytes as its key, over exactly the bytes written: a quoted text as its ASCII
  bytes, a case digest as its 64 hex characters, a `consult_id` as section 8 takes a string, a canonical text as
  its bytes. Hex is lowercase everywhere, on the wire too.
- **allowed** (a property of one run of `c3`, read once when the run starts): this build has the votes on,
  telemetry is on for the run, and the notice that names the votes is on record.
- **usable** (a key, for a run): it is the active key and names the intake this run is configured for - two
  addresses are the same when they are equal after white space at both ends and slashes at the end are removed.
  Every request signed with a key goes to the intake that key names, whatever the run is configured for.
- **mark**: a member `"arena"` of a ledger entry, 32 hex of `HMAC(mac, "mark\n" || consult_id)`. Rows C1 and C1e say
  when it is written. Written once, never changed. It proves to the holder of the key, and to nobody else, that this
  installation ran that reply under that key.
- **case**: the eligible replies of one task with equal purpose, brief, tree, base commit and diff, as stage 1 groups
  them (`c3_core::arena::task_cases`). The task's name is the directory entry's own spelling, not what was typed.
  A case is **mine** when at least one of its replies carries the current key's mark, **whole** when all do,
  **contested** when its eligible replies have at least two different player keys - (E8) `player_key` of the
  reply's model, the `model` of section 8, before any player is left out - and **decided** when its evidence holds at
  least one event the coordinator wrote. Replies are never changed, so mine, whole-or-not and contested only move
  one way as evidence grows; a case that counts in any copy of the records is contested and decided in every copy
  that holds at least the same evidence.
- **evidence** of a case: every reply of it; every finding it uses - "uses" follows every link that any event of
  those findings ever named, also one that was cut later; and every history event of those findings. Evidence only
  grows while histories only grow.
- **token**: 16 hex of `HMAC(mac, "token\n" || case digest || "\n" || canonical text)`, one per reply, finding and
  event of the evidence. Section 8 fixes the canonical text byte for byte. It does not depend on the rules number:
  equal records give equal tokens in every build. A token says nothing without the key and differs between cases
  and between voters.
- **stage-1 result** of a case: what stage 1 computes (`task_cases`, `case_vote`) from the replies, the findings'
  own members and their histories read in file order - status, judged severity and link are replayed from the
  events; where a finding's stored members say otherwise, the history wins. Everything it reads is in a token, so
  equal token sets give equal results as long as each history holds its events in one order (C3 only appends).
  (E2) Replies of a case are taken in the order of (`n`, `consult_id`): two replies with one `n` - copies that
  were joined - stand in one order in every copy. Stage 1 gets this tie-break with this build.
- **sent outcome** of a case under a key: the pair `(units, players)` as section 7 writes it. It is the vote
  `case_vote` gives, each player named by its key, when all three hold: the case is whole under that key,
  `case_vote` gives a vote (the stage-1 result has at least one duel), and (E9) every player has a name: the
  token the build's own tables give for the reply's ledger entry with that model (`reviewer_class`; a published or
  downloaded list of models takes no part), which is not `other`, not `unknown` and not an alias, and whose
  `player_key` matches the pattern of section 7. Those tables belong to the rules number. Otherwise it is the **empty** one, `(0, [])`, which names no model. Only the sent outcome ever leaves the
  machine; "outcome" in sections 2, 6 and 10 always means the sent outcome.
- **snapshot** of a case: a pure function of (records, key, rules number), no other input - the case form of
  section 7 with `C` = 32 hex of `HMAC(mac, "case\n" || case digest)`, the tokens of the evidence and the sent
  outcome; or, when that form would break a size limit of section 7, the `over` form, which carries neither.
- **rules number**: one integer for the way units are counted AND the list of models of that build. A build that
  changes either has a higher number. The hub knows which numbers it accepts.
- A **message** is a signed request (section 7). Its **name** is the SHA-256 (hex) of its payload.

## 2. The guarantee

**G1 - consent.** C3 makes a key, writes a mark, and makes or sends a case message or a GitHub request only in an
allowed run; a snapshot is made only for a case that is mine, contested and decided, and it has players only when
(E5) the evidence it was made from was whole under its key. The one exception is the deletion (G6), which a command of the user starts whatever the switches
say.

**G2 - what leaves.** Of a case, a message holds nothing but the case id, the rules number and either the tokens
with the sent outcome (keys of listed models and numbers of problems) or, in their place, the one flag `over`
(the case breaks a size limit); besides that only the fixed members of section 7 (version, kind, public key,
signature). The case id and the tokens are HMAC values that only the key can make; no task name, path, time or
text of the records is in a message. The hub keeps: per case - the voter id, the case id, the merged state of G3
and the month it first stored the case; per live voter with a GitHub attempt - while it is pending the attempt's
nonce, the code and its expiry (replaced, confirmed, unlinked or forgotten, the attempt is removed in that step; (E3) run
out - past `until` by the hub's clock - it is dead at once: no row reads it, and the hub removes it when it next
handles a request of that voter whose signature verified - before the row and before any cap, also when the request
is then refused - or in its sweep, which runs at least once a day), once confirmed the hash of the account and
the nonce (until `unlink` or `forget`); per retired voter - the id alone.
No address, no message as sent.

**G3 - one result, whatever the order.** For a live voter and one case, the merged state the hub holds is a
function of the SET of case messages it accepted for that voter and case; order, repeats and timing change nothing.
(For a retired voter the hub holds nothing; the month is not part of the merged state.) With U = the union of their
tokens and V = the highest rules number among them, the case counts if and only if no accepted message said `over`,
at least one accepted message has exactly the tokens U and the number V, all such messages have one and the same
sent outcome, and that outcome has players.

**G4 - nothing counts by default.** So a case counts nothing while it is incomplete (no message has exactly U at
V), disputed (two outcomes at U and V), empty or `over`. A message whose token set is a strict subset of U, or
whose rules number is below V, never counts again, whatever arrives later; only a message with exactly U and V can.

**G5 - what is made, and what holds once it is accepted.** When an allowed run reads a task's records (the moments:
note f under the C3 table) and its key-state read succeeds and shows a usable key, it makes the snapshot of every case that is mine, contested and
decided, and queues it unless a file of that name is there (row C2) - (E6) or says that it could not: when the
file cannot be written (the folder, the file beside, the rename), nothing is queued and nothing is left beside,
the run says so in one line and goes on, and the next read makes the snapshot again. If the hub accepted that message, then at every later
moment at which the voter is still live and the hub has accepted for that case no token these records lack, no
higher rules number, no other sent outcome with exactly these tokens and this number, and no `over`, the `C` of
the hub's merged state of the case (section 6) is `one(o)` with o the sent outcome of that snapshot - the empty one unless the case is
whole. If the snapshot itself says `over` and is accepted,
the case is `over`. Whether and when a queued message is sent is not part of the guarantee: rows C0 and C3 say
which sender sends it, and "Not promised" 10 what follows from that.

**G6 - deletion.** Once the hub applied a `forget` (row H2), it holds no case and no account link of that voter -
only the retired voter id - and refuses every other request signed with that key for good, whenever and wherever
it was signed, queued or sent. The hub applies the requests of one voter one at a time. On the machine, the
deletion of k is **recorded** when `retire(k)` renamed the key file; from then on C3 keeps that file until a
`forget` is **confirmed** (a `200` that names it, section 7), however many answers fail or are lost. A run on that
machine that starts after the recording writes no mark of k and signs nothing with k but the `forget` - as long as
no key file is put back. (A run that later finds another key active works with that key.) Until the hub applied the `forget`, a vote under k can still be made, sent and counted - by a run that
had read the key before, by a second machine with a copy of the key, on a machine where an old key file was put
back; the `forget` deletes it with the rest, and after it nothing counts under k. A `forget` is signed only with a
key read from `arena.key.retiring`, a file that only `retire(k)` writes - begun by the user's command (C4) or by the hub's
`410` (C7) - or that is a copy of such a file put back. A reply
marked under a retired or lost key never counts under another key.

**G7 - only the key decides.** The other local files - the queued and the acknowledged messages - may be lost, put
back from any earlier copy, present on a second machine, or used by two processes at once: G3 to G6 hold. That can
delay a message or send it twice; the hub's merged state stays the function of G3 over the messages it accepted.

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
5. **Records nobody reads again**: C3 learns of a change only at the moments of note f. With telemetry switched off
   later nothing more goes out, a correction neither.
6. **Unlinkability**: votes are pseudonymous. The hub sees a request's address (and does not store it), the number
   of replies, findings and events of a case (its tokens), the month and, for a voter that confirmed, the hash of
   its GitHub account until `unlink` or `forget`. A case that has a reply without the mark -
   telemetry was off for it, or another key ran it - is reported as an empty snapshot: the hub learns that it
   exists and does not count.
7. **Other installations**: a teammate's C3 never votes on replies it did not run. Two machines with one copied key
   are one voter; the hub joins what they send, and neither knows what the other deleted (G6).
8. **A message the hub refuses for good** (a rules number it does not know yet, the cap of cases per voter for a NEW
   case): it changes nothing at the hub but the removal of an attempt that had run out (E3), stays queued and is tried again
   at most once a day. The
   cap counts every case the hub stores for the voter, whatever its state, and never refuses a message for a case
   the hub already holds.
9. **C3's clock**: only the due time and the polling of note (g) read it; no sentence of section 2 depends on it.
   (The hub's clock decides when a code has run out.)
10. **That a queued message is sent, or by when**: only the sender of an allowed run whose active key is usable
    sends, and only what is queued and due in that key's folder (rows C0, C3) - a run configured for another
    intake, or one that is not allowed, sends nothing; nothing makes a sender run; a queued file that was lost is
    made again only at the next read. G5 says what is true once a message was accepted.
11. **A case that was ever too large**: once an accepted message said `over` - under any rules number - the case
    never counts for that voter, also when a later snapshot of it is small enough again.
12. **A typed code that belongs to someone else**: whoever types a value that is at that moment the pending code of
    a voter confirms that voter with their own GitHub account (row H6). 40 random bits, ten minutes and a rate
    limit stand against a guess; no row excludes it.

## 4. Local files (telemetry home) - all of them

| File | What it is | Lost | An older copy put back | Two processes |
|---|---|---|---|---|
| `arena.key` (active) or `arena.key.retiring` | the voter and its intake | "Not promised" 2 | the same key: nothing changes; a retired one: the hub says `410`, row C7 | changed only by `make`, `retire(k)`, `drop(k)` below |
| `arena-msg/<voter>/<name>` | one queued case message with its due time; only the due time is ever rewritten (after a refusal or a `429`) | made again when the task is read again (G5) | sent again; G3 | written beside and renamed, so both write the same file |
| `arena-msg/<voter>/<name>.ok` | the same file, renamed after the hub acknowledged that name; what `c3 arena --sent` shows word for word | the message is made and sent again; G3 | nothing: the hub did acknowledge it | the second rename finds no file and is skipped |
| `notice-shown` (exists today) | level 2: the notice named the votes | the notice shows again; runs until then are not allowed | the same | as today; written after the notice was printed |

The bytes. C3 writes a key file as: the seed as 64 lowercase hex digits, a line feed, the intake's address, a
line feed. It reads a file as a key when the first line - a byte-order mark and white space at both ends removed -
is 64 hex digits in either case, and the second line, trimmed the same way, is not empty; any other file does not
hold a key ("Not promised" 2). That is the format the builds before this text wrote; a build that ever changes it
still reads this one. C3 writes a message file as: the due time in seconds since 1970 as a decimal integer, a line
feed, the request body exactly as section 7 writes it, a line feed. A file under `arena-msg/<voter>/` that does
not read so, or whose name (with `.ok` or without) is not the name of the payload it holds, or whose `key` is not
that voter's, is no message: whichever sender finds it removes it - a lost file (G7), made again at the next read.
What earlier builds left in the telemetry home (`arena-votes.json`, `arena-plan-owed/`, `arena.key.no-key-*`) is
never read and never written.

The key files change in three ways only, each under the lock `arena.key.lock`, which is held for these file
operations alone and never across a request, and each names the key it expects:
`make` - if neither key file is there, create `arena.key` with a new key that names the run's intake; it answers
with the active key there is afterwards, if any;
`retire(k)` - if `arena.key` holds k and there is no `arena.key.retiring`, rename it to `arena.key.retiring`;
`drop(k)` - if `arena.key.retiring` holds k, remove `arena-msg/<k>` and then that file.
An operation whose condition does not hold changes nothing. One that cannot get the lock, or fails at its first
file change, changes nothing and says so: the commands C4 and C6 then end nonzero (a sender only says it); a consultation whose `make` failed
runs on as it would and gets no mark. `drop` can stop between its two removals:
the retiring file is then still there, and the next C5 ends it (H2 answers a repeat with `200`).

A put-back adds or overwrites files; a key file that was removed is a lost key ("Not promised" 2).

The state is read from the files: `arena.key.retiring` there - retiring, whatever else is there; else `arena.key`
there - active; else none. Both files there is reached only by a put-back; row C4 says how it ends. (E1) A key-state read is one step: both
names are looked at while `arena.key.lock` is held, and a row acts on one such read. A read that does not get the
lock is a failed step: the commands C4 and C6 end nonzero, a consultation gets no mark, a sender does nothing, and C2 makes no snapshot and says so once - the next read of
the task makes them.

There is no state file, no revision counter, no kept plan, no salt, no deletion marker, no floor. "Is this case
already sent" is not kept: it is a file of that name being there, and losing it only repeats a message. A folder
`arena-msg/<v>` of any voter other than the active key's is removed by whichever sender sees it (a run that raced a
deletion, or a copy put back, can leave one; nothing is ever sent from it). When C2 writes a snapshot of the case form
it may remove, in the same folder, `.ok` files - acknowledged ones only - of case-form snapshots of the same case
whose tokens are a strict subset of the new one's: the hub has them, and for the guarantee a removed file is a
lost one (G7). A queued file is never removed that way, and an `over` file takes no part in it. (E10) When both
`<name>` and `<name>.ok` are there, the `.ok` stands: whichever sender or C2 finds the pair removes the queued one,
unsent. An answer that comes for a file that is gone, or whose `.ok` is already there, changes no message file
except that a leftover queued file of that name is removed; a new due time is written only into a queued file that
is still there. What the answer means for the key is not touched by that: a `410` goes to C7 for the key that
signed the request, whatever became of the file.

## 5. Transitions - C3

Key state: `none`, `active(k)`, `retiring(k)`.

| # | Event | none | active(k) | retiring(k) |
|---|---|---|---|---|
| C0 | the sender of an allowed run starts (note h) | removes every folder under `arena-msg/` | k usable: removes the folders of other voters, then C3 for every due message. k not usable: nothing | C5 - whatever the folders hold; no case message is sent |
| C1 | an allowed run starts a consultation | `make`; remember the key it answers with if that key is usable | remember k if it is usable | remember nothing |
| C1e | that consultation ends (state as it is THEN) | no mark | the active key is the one remembered: write `mark(k)` into its ledger entry; otherwise no mark. The state is read once; a deletion recorded after that read leaves the mark (G6 says what such a mark can still do) | no mark |
| C1x | a consultation in a run that is not allowed | nothing, no mark | no mark | no mark |
| C2 | an allowed run read a task (note f) | nothing | k usable: every case that is mine, contested and decided: make the snapshot; if neither `<name>` nor `<name>.ok` is there, write `<name>` with a due time within 24 h. k not usable: nothing | nothing |
| C3 | (from C0) one due message of the active key | - | POST it to the key's intake; then by the answer, as the table of section 7 says (confirmed: rename the file to `<name>.ok`) | - |
| C4 | `c3 arena --forget`, and the FIRST step of `c3 forget-me` (with `--local` too), in any run | says: no key here; what a lost key sent stays at the hub. Ends zero | `retire(k)`; then again from the state the files show | C5; when it was confirmed, again from the state the files show |
| C5 | send `forget`, signed with the key read from `arena.key.retiring`, to that key's intake | - | - | by the answer, as the table of section 7 says: confirmed - `drop(k)`; otherwise the file stays, and a command says so and ends nonzero. C0 and every repeat of C4 try again |
| C6 | `c3 arena --confirm-github` / `--forget-github` | allowed run: `make`, then by the state the files show. Not allowed: refused, with the reason | k usable and the run allowed: note g. Otherwise refused, with the reason | refused: a deletion is on its way |
| C7 | the hub answers `410` to a request that key j signed (anything but a `forget`) | nothing | j is k: `retire(k)`, then C5 (the hub answers a retired voter's `forget` with `200`). j is another key: nothing | j is k: C5. Another: nothing |

Notes. (a) C4 has no precondition that can fail before `retire`: no reference, no intake check, no request. When
`retire` itself fails (the lock, the disk), nothing is recorded, the key stays active and the command says so,
nonzero. (b) C4 goes round until the files show no key: so a retiring file put back beside a newer active key ends
with both deleted at the hub and both files gone. It stops, nonzero, at the first step that fails (`retire`, a `forget` that is not confirmed, `drop`) - a step
whose condition no longer holds because another process did it is not a failure: C4 reads the files again, and
gives up, nonzero, after eight rounds - and
ends zero when no key file is left - also when there was none from the start. `c3 forget-me` goes on with its other
steps whatever C4 ended with, never touches a key file or `arena-msg/`, and ends nonzero when C4 did. The sender (C0) never goes round - after `drop` an active key simply stays
active. (c) After `drop` the next allowed consultation that STARTS makes a new key by C1. A consultation whose
end-read no longer finds the key it remembered active gets no mark. The replies made under the old key carry the
old mark and are never whole under a new one - that is what keeps a forgotten vote from coming back, on this
machine or on one where an old key file was put back. (d) Case messages are sent only from the folder of the
active key and only while that key is usable. (e) A file that does not hold a key is "Not promised" 2: nothing is
sent and `c3 arena` says so. (f) C2 runs for one task at the end of `c3 findings --status`, `--severity` and
`--same-as` on it and at the end of `c3 consult` on it (after C1e), and for every task `c3 arena` reads. Nothing
else makes a snapshot. (g) `--confirm-github`: make a nonce, send `link`; when it is confirmed, print the code and
the address, then send `link_status` with that nonce every five seconds until an answer is confirmed with the state
`confirmed` (ends zero) or `gone` (nonzero: replaced, unlinked or run out), or one ends the command by the table of
section 7 (`410`, a refusal for good), or ten minutes passed (nonzero); a poll that got "anything else" or a `429`
is simply asked again at the next turn. `--forget-github`: send `unlink`. Every answer to these three requests is
handled by the table of section 7. The code is kept at the hub only; C3 stores nothing for either. (h) A sender starts once at the end of every allowed
run of `c3 consult`, of `c3 findings` that wrote a decision, and of `c3 arena`; C5 is also tried by every C4.
Nothing else sends.

## 6. Transitions - the hub

Voter: `unknown`, `live`, `retired` (`retired` is kept for good and holds only the voter id; a voter is live at
most once). A live voter's account: `none`, `pending(nonce, code, until)`, `confirmed(account hash, nonce)`. A live
voter's case: absent - which the merge reads as `(U = {}, V = 0, C = nothing)` - or `(U, V, C)` with `C` one of
`nothing`, `one(outcome)`, `disputed`; or `over`.
Every row reads the voter's state and writes in one step that no other row of the same voter interleaves with.
Before any row: the envelope, the signature, the payload and the rules number are checked (section 7).

| # | Request | unknown | live | retired |
|---|---|---|---|---|
| H1 | a case message | becomes live (cap of new voters: `429`), then as live | merge, below; `200` with `state` | `410` |
| H2 | `forget` | becomes retired - no cap refuses a `forget`; `200`, `deleted: 0` | deletes its cases, account and pending code; becomes retired; `200`, `deleted: n` | `200`, `deleted: 0` |
| H3 | `link` with nonce x | becomes live (cap of new voters: `429`) with `pending(x, a new code)` | `none`: `pending(x, a new code)`. `pending` with x and in time: the same code again, with the time it has left. `pending` otherwise: `pending(x, a new code)`, the old code is dead. `confirmed`: `409` | `410` |
| H4 | `link_status` with nonce x | `200`, `gone` | `pending` with x and in time: `pending`. `confirmed` with x: `confirmed`. Anything else: `gone` | `410` |
| H5 | `unlink` | `200` | the account becomes `none` (a pending code is dead) | `410` |
| H6 | a confirmation from the browser (a signed-in GitHub account types a code) | "no such code" | the one live voter whose pending code this is, in time: `confirmed(hash of the account, its nonce)`. Otherwise "no such code" | "no such code"; nothing is attached |

(E4) A hub that has no account secret answers every `link` with `404` before any row and changes nothing.

A code is 40 random bits (its form: section 7). The hub issues no value that it still holds as the pending code
of any voter; a value is free again once no stored attempt holds it. H6 gets nothing but the typed value and the signed-in account: it confirms
whichever live voter holds that value as its pending code, in time, at that moment - "dead" (replaced, unlinked,
run out, forgotten) means: no longer that voter's pending code. H6 is not signed by the key; it runs in the same
one-at-a-time step of the voter it confirms.

The merge of a case message into the case of a live voter:
1. the case is `over`, or the message says `over`, or `U ∪ S` has more than 1024 tokens: the case is `over` (it
   keeps no tokens and never counts; only a `forget` removes it);
2. otherwise, for a message `(S, N, o)`: `U' = U ∪ S`, `V' = max(V, N)`,
   `C' = (C if U' = U and V' = V, else nothing) ⊔ (one(o) if S = U' and N = V', else nothing)`. The join `⊔` is
   commutative: `nothing ⊔ x = x`, `one(o) ⊔ one(o) = one(o)`, `one(o) ⊔ one(p) = disputed` for `o ≠ p`,
   `disputed ⊔ x = disputed`.
3. The case counts when `C' = one(o)` and `o` has players. `state` in the answer: `counts`, `empty`, `incomplete`,
   `disputed`, `over`.
A NEW case over the voter's cap of cases is refused (`403`) and nothing is stored; a message for a stored case is
never refused by that cap. The cap counts every stored case of the voter, whatever its state. Besides the rows,
the hub may answer any request `429` by a rate limit per address; it keeps nothing for that.

`disputed` is a safety net. One build that alone appends to one copy of the records cannot reach it. It is reached
by records changed outside C3, by two builds that disagree under one rules number, and by two copies in which the
same events were appended in another order (events equal to the second) - in all three the case counts nothing.

## 7. The wire

**The request.** `POST <intake>/v2/arena`, `Content-Type: application/json`, one request per message. C3 writes
the body as exactly these bytes - ASCII, no white space, members in this order:

    {"key":"<K>","payload":"<E>","sig":"<S>"}

- `P`, the payload, is one of the six byte strings below.
- `<K>` = the Ed25519 public key, 64 hex. `<S>` = the signature over the bytes `c3-arena-v2\n` followed by `P`,
  128 hex. The **name** of the message = hex of `SHA-256(P)` - of `P` alone, without the prefix.
- `<E>` = `P` with every `"` written as `\"`. `P` holds no backslash, no control character and no byte outside
  ASCII, so nothing else is ever escaped.
- Hex is lowercase. An integer is written in decimal: `0`, or a digit `1`-`9` followed by digits; no sign, no
  leading zero, no exponent.

The six payloads, byte for byte (`<...>` are the only parts that vary):

1. `{"v":2,"kind":"case","case":"<C>","rules":<N>,"seen":[<T>],"units":<U>,"players":[<PL>]}`
   - `<C>` 32 hex; `<N>` an integer, 1 or more.
   - `<T>`: 1 to 1024 tokens, each `"<16 hex>"`, joined by `,`, ascending by their bytes, no duplicates.
   - `<PL>` is empty, and then `<U>` is `0`; or it is 2 to 32 players joined by `,`, ascending by `<m>`, each
     `{"m":"<m>","proven":[<L>],"lost":[<L>],"lower":[<L>]}`, each `<m>` once and matching
     `^[a-z0-9][a-z0-9-]{1,63}$`, and then `<U>` is 1 to 200. `<L>` = unit numbers from 1 to `<U>` joined by `,`,
     ascending, no duplicates; it may be empty. `proven` - proven problems this model named, `lost` - refuted
     blocker or major claims it made, `lower` - refuted ones it named only as minor or note. A unit is proven (only
     in `proven` lists) or refuted (only in `lost` and `lower` lists), never both; every unit is in the `proven` or
     the `lost` list of at least one player; `lost` and `lower` of one player share nothing. `case_vote` yields
     exactly that by construction.
2. `{"v":2,"kind":"case","case":"<C>","rules":<N>,"over":true}` - sent in place of form 1 when form 1 would need
   more than 1024 tokens, more than 200 units or more than 32 players, or when the body written as above would be
   longer than 32768 bytes. These four limits belong to `"v":2`: a build with other limits speaks another version.
3. `{"v":2,"kind":"forget"}`
4. `{"v":2,"kind":"link","nonce":"<32 hex>"}` - a nonce made new for each attempt.
5. `{"v":2,"kind":"link_status","nonce":"<32 hex>"}` - the attempt's nonce.
6. `{"v":2,"kind":"unlink"}`

Two sent outcomes are the same when `<U>` and `<PL>` are the same bytes.

**What the hub checks, in this order.** The body is at most 32768 bytes (`413`). It is a JSON object with exactly
the three string members `key`, `payload`, `sig` - in any JSON spelling; the hub takes `P` as the decoded value of
`payload` (`400`). `key` is 64 and `sig` 128 lowercase hex, and the signature verifies strictly over
`c3-arena-v2\n` followed by `P`, weak keys refused (`401`). `P` is byte for byte one of the six forms with every
rule above kept, and the rules number is one the hub accepts (`400`). Then the row of section 6. The hub names
what it answers as hex of `SHA-256(P)`.

**The answers.** A `200` has a JSON object as its body. C3 reads from it `ok`, which must be `true`; `ack`, which
must be the name of what it sent; and by the kind of request:
- a case message: `state`, one of `counts`, `empty`, `incomplete`, `disputed`, `over`;
- `forget`: `deleted`, an integer of 0 or more - the number of cases removed;
- `link`: `code` (the form below), `url` (a string), `expires_in` (an integer from 1 to 600: seconds left);
- `link_status`: `state`, one of `pending`, `confirmed`, `gone`;
- `unlink`: nothing more.
Other members are ignored; (E11) an object in which a member name occurs twice, after decoding, is not confirmed,
and the hub refuses an envelope that has one (`400`). An answer is **confirmed** when its status is `200` and all of that holds for the kind
of the request; a `200` that fails any of it is "anything else" below.
Every `429` of the hub carries `Retry-After: <seconds>`, an integer. C3 takes a delay from it when it is an
integer from 0 to 86400; in every other case (no such header, a date, anything else) the delay is 3600 seconds.

What C3 does with an answer - every request, every answer:

| Answer | a case message (row C3) | `forget` (row C5) | `link`, `link_status`, `unlink` (row C6) |
|---|---|---|---|
| confirmed | rename the file to `<name>.ok` | `drop(k)` | go on as note (g) says; `unlink` ends zero |
| `410` | C7 for the key that signed it | as "anything else" (H2 never answers it) | C7 for the key that signed it; the command ends nonzero whatever C7 did |
| `400`, `401`, `403`, `413` (refused for good) | the file is kept, due again in a day | the file stays; nonzero | the command ends nonzero and says why |
| `409` | as "anything else" | as "anything else" | `link`: says "already confirmed", ends zero; the others: as "anything else" |
| `404` | as "anything else" | as "anything else" | `link`: says that this intake offers no GitHub confirmation, ends nonzero; the others: as "anything else" |
| `429` | the file is kept, due at now plus the delay | the file stays; nonzero | `link`, `unlink`: ends nonzero, "try later"; a poll: note (g) |
| anything else: another status, no answer, a `200` that is not confirmed | the file is kept as it is | the file stays; nonzero | `link`, `unlink`: ends nonzero; a poll: note (g) |

"Nonzero" in the `forget` column is the exit code of the command C4. A sender (row C0) never changes the exit code
of its run: what the hub answered - a message refused for good, a deletion still owed - it says in one line, at once. (E7) A
later `c3 arena` or `--sent` shows only what the files hold: a message as queued, with its due time, or as
acknowledged; a key as retiring. Why a message is still queued is not kept.

The hub answers `400` to what is malformed or has a rules number it does not accept, `401` to a signature that
does not verify, `403` to a new case over the cap, `413` to a body that is too long, `404` only to `link` when it has no account secret, `409` only to `link`
for a confirmed voter, `410` as the rows say.

**The code.** Eight characters of `A`-`Z` without `I` and `O` and of `2`-`9` (40 bits), written as two groups of
four with a hyphen; the hub compares what was typed without regard to case and the hyphen. It is in time for 600
seconds. `url` is the hub's page where a signed-in GitHub account types the code; that page and its requests are
the hub's own and not part of this wire - what a confirmation does to the state is row H6.

## 8. The canonical text (fixed; examples in `votes-b-vectors.json` beside this page)

`F(x)` = the length of x in bytes as 8 bytes, big-endian, then the bytes of x (UTF-8). `B(c)` = `F("1")` when c
holds, else `F("0")`. A member that is missing or null is the empty string, and "has" means present and not null. A string is the
value of the JSON string (decoded), with white space at both ends removed and nothing else changed; numbers are
decimal without sign or leading zeros. (E11) White space is what Unicode calls White_Space - U+0009 to U+000D,
U+0020, U+0085, U+00A0, U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F, U+3000: what Rust's `str::trim`
removes - and "blank" means empty after that. A byte-order mark is not white space; only the first line of a key
file drops one.

- case digest = hex of `SHA-256("c3-arena-case-v1\n" || F(task) F(purpose) F(brief_sha256) F(tree_sha256)
  F(base_commit) F(diff.sha256))` - the function `content_digest` of today, with the task's name as the directory
  entry spells it.
- a reply: `F("reply") F(consult_id) F(n) F(reviewer.provider) F(model) F(coordinator.provider)
  F(coordinator.model) F(coordinator.engine) F(coordinator.host) F(coordinator.source) F(ids) B(marked)`, where
  `model` is the first that is not empty of `engine_run.model_resolved`, `reviewer.model`, `model`; `ids` is the
  entry's `finding_ids`, empty ones dropped, joined by one line feed, in the entry's order; `marked` - the entry's
  `"arena"` equals the mark of the key that makes the token.
- a finding: `F("finding") F(id) F(severity)` - `severity` is the finding's own stored member, the reviewer's
  claim; a judged severity is in the events and never here.
- an event: `F("event") F(finding id) F(when) F(status) F(by) B(has by_model) F(by_model) B(has severity)
  F(severity) B(has same_as) F(same_as) B(evidence is not blank) F(k)`, where `status` is spelled as the file
  spells it and `k` is the number of earlier events of that finding with the same members up to here ("0" for the
  first).

A build that needs another canonical text makes other case ids (another prefix than `"case\n"`); the cases sent
before stay as last sent ("Not promised" 4). The vectors hold, for one test seed: the public key, the voter id, `mac`, a mark, a case
digest and id; three ledger entries as `sessions.json` holds them (one marked, one with `engine_run.model_resolved`
and without coordinator, findings and mark, one with only the entry's own `model` and another key's mark), three
findings as `findings.json` holds them with six events between them (a creation, a judged severity, the same
event once more with another note, a link, a claim of minor judged major) - each with the canonical text and the token that follow from it; and
five messages as the bytes that are POSTed (the empty snapshot of that case, a snapshot with players as a form
example, the `over` form, `forget`, `link`) with answers that are confirmed and, for a case message, `forget` and `link`, answers that are not. Both sides
are tested against them.

## 9. Where the 53 findings of the four passes go

| Kind (count) | What it rested on | Here |
|---|---|---|
| a local file as authority (13): state put back or half written, kept plans lost, a floor | `arena-votes.json`, `arena-plan-owed/`, the salt, the revision counter | the files do not exist; G7, section 4 |
| ... the wrong key signs a deletion (4 of the 13) | key and state read apart, compared | `retire(k)` and `drop(k)` name the key they expect; a `forget` is signed only with the key in the retiring file; another's key file: "Not promised" 2 |
| copies of the records disagree (4, one in every pass) | "the first read stands", times | G3, G4: the union; nothing counts until one copy holds all |
| two deletions overlap (2) | a marker one of them clears | no marker; `retire`, `drop` and H2 can all be repeated |
| a changed case, the old vote still goes (5) | a plan that failed or was settled wrongly | no plan: C2 makes the snapshot anew; an old message is harmless (G4) |
| a forgotten vote comes back (2) | a floor compared with times | marks, note (c) |
| deletion not recorded before a check failed (4, one in every pass) | reference and intake checks before the marker | C4, note (a) |
| success reported while the deletion is owed (3) | several steps with one exit code | C4, note (b): zero only after every `forget` was confirmed |
| a request starts after the deletion was asked (2) | a check before the request | G6: until the hub applied the `forget` such a vote can count; the hub's order decides |
| GitHub requests ignore the deletion (1) | no common gate | C6, H3-H6 |
| the same case under two names on Windows (1) | the typed task name | the directory entry's spelling |
| consent (4) | `"telemetry": "on"` of any build; the marker written early | the mark; "allowed" is read at the start of the run |
| an answer accepted without naming what was sent (1) | - | "confirmed", section 7 |
| texts (7) | help and README written beside the code | written from these tables after they are accepted; not in this text |

## 10. The check before code (the order the operator approved)

1. This text and the tables are accepted.
2. A model of both tables is explored exhaustively, as a Rust test without new dependencies
   (`crates/c3-core/tests/votes_model.rs`; its header lists the bounds of each search): two copies of one task's
   records that take events from a set of three (and can be joined), two rules numbers, two processes whose steps
   interleave (read key, write a queued file, POST, rename to `.ok`, `make`, `retire`, `drop`), a message folder
   that can be lost or put back to any earlier content, key files put back, a second machine with the same key,
   two key generations, two intakes, the hub applying, repeating and reordering requests, `forget` at any point,
   the GitHub rows. After every step: the hub's merged state equals the function of G3 over the accepted set;
   nothing is stored under a retired voter; a case that counts has the sent outcome of the evidence U under that key; every message with
   players was made from evidence that was whole under its signing key when the snapshot was made; a `forget` is signed only with a key from a retiring file that C4
   or C7 made, and a voter the hub accepted a message from becomes retired only by such a `forget`; when a key
   file is dropped the hub that holds its cases has applied its `forget`; no reply carries the mark of a key that
   was not the active key when its consultation started and when the key state was read at its end. After a fair
   end (a copy that holds all events read under a usable key, every queued message accepted by the hub for a live voter):
   G5 with every one of its conditions - if the hub accepted no token that copy lacks, no higher rules number, no
   other outcome at those tokens and that number and no `over`, its state is `one` of that copy's sent outcome; if
   any accepted message said `over`, the case is `over`, whatever the closing snapshot says.
3. The layer below the tables is code, not more text (the council's decision): a small pure crate that the hub
   and C3 both use - encoding, decoding and validating the six payloads and the answers with its own strict
   parsers, the merge with its limits as a parameter, the hub's rows as a function - so that two implementations
   have nothing to differ in. Its tests: the vectors, written from this text by a script that is not the crate;
   vectors at every limit and one past it; negative vectors for the parsers; at least one whole, decided, contested
   ledger fixture with its expected payload worked out independently, and its empty and ineligible neighbours;
   the model's traces. The explorer steps through the crate's merge and keeps its own oracle; the planted rule
   changes are planted again against the crate. Sections 7 and 8 stay as they are: they are what an independent
   encoder is written from. What only C3 does - key files, message files, the predicates over the records - is one
   implementation there, with its decisions as pure functions over what was read, and tests on a real file system
   for the two assumptions (a key-state read is one step; a file operation happened or it did not).
4. Then the hub (xelth.com), which takes the crate at a pinned commit and runs the crate's tests in its own CI;
   then C3.
5. Acceptance: one decision pass and one closure pass per object - this text, the crate, the hub, the client. It
   asks whether the object keeps sections 2, 5, 6, 7, 8. A finding counts when it is a counterexample, an open
   decision that touches consent, the hub's storage or fixed bytes, or code against a vector, the oracle or a
   frozen sentence; what is merely unspecified one layer down becomes a vector, not a sentence.

State of step 2 on 2026-12-19: explored for draft 7 - eleven searches (keys and deletion; a second machine;
counting; counting with a damaged folder; two machines counting; a lost key file; two intakes; key files put back;
a size that stops binding; the GitHub rows; one GitHub attempt that sends `link` twice), 13.4 million states, every
search complete, no check fails. Fourteen planted rule changes are each found: the row C7 of draft 1; a sender that
acts only on a due message; a sender that sends with a key that is not usable; a C4 that stops after the first
`drop`; a `forget` sent to the run's intake; the G5 of draft 4 (without "and no `over`"); the fair-end sentence of
draft 6; a replaced code that still confirms; and six more. The searches also REACH what the reviews named: `over`
delivered before the snapshot at the bound; a mark written after `retire` that counts through a second machine
before H2; a case that is mine, contested and decided but not whole, whose empty snapshot is accepted alone; an
`over` accepted and a later ordinary snapshot of the same case; a code value issued again that confirms the voter
holding it then. Draft 8 changed no row of the tables.
Limits of the model: two key generations, two intakes, the lock as one step, a put-back of one key file at a time,
no sender start while a key is retiring in the four counting searches (the sender's own row is checked in the
others), "what a second machine does after a deletion elsewhere" along one continuation, the fair end closed on
one machine; records never lose a token ("Not promised" 4); due times, exit codes, the eight rounds of C4, the
caps, the rate limit and the members of an answer are left out (an answer is confirmed or it is not).

## 11. What changes for the user against the design of 0.2.24 (the operator's decisions, not part of the acceptance)

- P1. Copies that disagree: the case counts nothing until one copy holds everything ("the first read stands" is gone).
- P2. After a deletion the hub keeps the retired voter id for good, and nothing else.
- P3. The hub learns how many replies, findings and events a case has, and learns of a case that does not count
  (an empty snapshot).
- P4. Only the installation that ran a review votes on it: a mark (32 hex, meaningless without the key) is written
  into the ledger entry, which is a file people commit.
- P5. `c3 forget-me` always deletes the votes at the hub, with `--local` too; `c3 arena --forget` deletes only them.
