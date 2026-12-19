# Arena votes, variant B: the guarantee, what is not promised, the transitions (draft 6, 2026-12-19)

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
- **key**: an Ed25519 key in the telemetry home; its file also names the intake it was made for, for good.
  Voter id = 32 hex of `SHA-256("c3-arena-voter-v1\n" || public key)`.
  `mac` = `SHA-256("c3-arena-mac-v1\n" || the seed)`; every derived value below is the first n hex digits of
  `HMAC-SHA256(mac, ...)`. Hex is lowercase everywhere, on the wire too.
- **allowed** (a property of one run of `c3`, read once when the run starts): this build has the votes on,
  telemetry is on for the run, and the notice that names the votes is on record.
- **usable** (a key, for a run): it is the active key and names the intake this run is configured for. Every request
  signed with a key goes to the intake that key names, whatever the run is configured for.
- **mark**: a member `"arena"` of a ledger entry, 32 hex of `HMAC(mac, "mark\n" || consult_id)`. Rows C1 and C1e say
  when it is written. Written once, never changed. It proves to the holder of the key, and to nobody else, that this
  installation ran that reply under that key.
- **case**: the eligible replies of one task with equal purpose, brief, tree, base commit and diff, as stage 1 groups
  them (`c3_core::arena::task_cases`). The task's name is the directory entry's own spelling, not what was typed.
  A case is **mine** when at least one of its replies carries the current key's mark, **whole** when all do,
  **contested** when it has replies of at least two different models, and **decided** when its evidence holds at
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
- **outcome** of a case: what stage 1 computes (`task_cases`, `case_vote`) from the replies, the findings' own
  members and their histories read in file order - status, judged severity and link are replayed from the events;
  where a finding's stored members say otherwise, the history wins. Everything the outcome reads is in a token, so
  equal token sets give equal outcomes as long as each history holds its events in one order (C3 only appends).
- **snapshot** of a case: a pure function of (records, key, rules number), no other input:
  `{"v":2,"kind":"case","case":C,"rules":N,"seen":[tokens, sorted],"units":U,"players":[...]}` with
  `C` = 32 hex of `HMAC(mac, "case\n" || case digest)`. `players` as in contract v1 when the case is whole and gives
  at least one duel between listed models; otherwise `"units":0,"players":[]` (an **empty** snapshot: nothing counts;
  it names no model). A snapshot that would break a limit of section 7 is instead
  `{"v":2,"kind":"case","case":C,"rules":N,"over":true}`.
- **rules number**: one integer for the way units are counted AND the list of models of that build. A build that
  changes either has a higher number. The hub knows which numbers it accepts.
- A **message** is a signed request (section 7). Its **name** is the SHA-256 (hex) of its payload.

## 2. The guarantee

**G1 - consent.** C3 makes a key, writes a mark, and makes or sends a case message or a GitHub request only in an
allowed run; a snapshot is made only for a case that is mine, contested and decided, and it has players only when
the case is whole. The one exception is the deletion (G6), which a command of the user starts whatever the switches
say.

**G2 - what leaves.** Of a case, a message holds nothing but the case id, the rules number, the tokens and the
outcome (keys of listed models and numbers of problems); besides that only the fixed members of section 7 (version,
kind, public key, signature). The case id and the tokens are HMAC values that only the key can make; no task name,
path, time or text of the records is in a message. The hub keeps, per case, the voter id, the case id, the merged
state of G3 and the month it first stored the case; for a voter that asked for a GitHub confirmation the attempt's
nonce, the pending code and - once confirmed - the hash of the account, until `unlink` or `forget`; for a retired
voter the id alone. No address, no message as sent.

**G3 - one result, whatever the order.** For a live voter and one case, the merged state the hub holds is a
function of the SET of case messages it accepted for that voter and case; order, repeats and timing change nothing.
(For a retired voter the hub holds nothing; the month is not part of the merged state.) With U = the union of their
tokens and V = the highest rules number among them, the case counts if and only if no accepted message said `over`,
at least one accepted message has exactly the tokens U and the number V, all such messages have one and the same
outcome, and that outcome has players.

**G4 - nothing counts by default.** So a case counts nothing while it is incomplete (no message has exactly U at
V), disputed (two outcomes at U and V), empty or `over`. A message whose token set is a strict subset of U, or
whose rules number is below V, never counts again, whatever arrives later; only a message with exactly U and V can.

**G5 - it arrives.** When an allowed run with a usable key reads a task's records (the moments: note f under the C3
table), it makes the snapshot of every case that is mine, contested and decided. If such a message is accepted, and
the hub accepted for that case no token these records lack, no higher rules number, no other outcome with exactly
these tokens and this number, and no `over`, then the hub's merged state of the case is the outcome of these
records; if the snapshot itself says `over` and is accepted, the case is `over`. C3 promises no time: a queued
message becomes due at a random moment within 24 hours of being queued and goes when a sender next runs after that
(note h); a queued file that was lost is made again only at the next read; an unanswered message is sent again.

**G6 - deletion.** Once the hub applied a `forget` (row H2), it holds no case and no account link of that voter -
only the retired voter id - and refuses every other request signed with that key for good, whenever and wherever
it was signed, queued or sent. The hub applies the requests of one voter one at a time. On the machine, the
deletion of k is **recorded** when `retire(k)` renamed the key file; from then on C3 keeps that file until a
`forget` is **confirmed** (a `200` that names it, section 7), however many answers fail or are lost. A run on that
machine that starts after the recording writes no mark of k and signs nothing with k but the `forget` - as long as
no key file is put back. (A run that later finds another key active works with that key.) Until the hub applied the `forget`, a vote under k can still be made, sent and counted - by a run that
had read the key before, by a second machine with a copy of the key, on a machine where an old key file was put
back; the `forget` deletes it with the rest, and after it nothing counts under k. A `forget` is signed only with a
key read from `arena.key.retiring`, a file that only the user's command (C4) or the hub's `410` (C7) makes. A reply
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
   case): it changes nothing at the hub, is shown by `c3 arena --sent`, and is tried again at most once a day. The
   cap counts every case the hub stores for the voter, whatever its state, and never refuses a message for a case
   the hub already holds.
9. **The clock**: only the due time reads it.
10. **A time by which anything arrives**: nothing makes a sender run (note h); G5 says what is true once a message
    was accepted.
11. **A case that was ever too large**: once an accepted message said `over` - under any rules number - the case
    never counts for that voter.

## 4. Local files (telemetry home) - all of them

| File | What it is | Lost | An older copy put back | Two processes |
|---|---|---|---|---|
| `arena.key` (active) or `arena.key.retiring` | the voter and its intake | "Not promised" 2 | the same key: nothing changes; a retired one: the hub says `410`, row C7 | changed only by `make`, `retire(k)`, `drop(k)` below |
| `arena-msg/<voter>/<name>` | one queued case message with its due time; only the due time is ever rewritten (after a refusal or a `429`) | made again when the task is read again (G5) | sent again; G3 | written beside and renamed, so both write the same file |
| `arena-msg/<voter>/<name>.ok` | the same file, renamed after the hub acknowledged that name; what `c3 arena --sent` shows word for word | the message is made and sent again; G3 | nothing: the hub did acknowledge it | the second rename finds no file and is skipped |
| `notice-shown` (exists today) | level 2: the notice named the votes | the notice shows again; runs until then are not allowed | the same | as today; written after the notice was printed |

The key files change in three ways only, each under the lock `arena.key.lock`, which is held for these file
operations alone and never across a request, and each names the key it expects:
`make` - if neither key file is there, create `arena.key` with a new key that names the run's intake; it answers
with the active key there is afterwards, if any;
`retire(k)` - if `arena.key` holds k and there is no `arena.key.retiring`, rename it to `arena.key.retiring`;
`drop(k)` - if `arena.key.retiring` holds k, remove `arena-msg/<k>` and then that file.
An operation whose condition does not hold changes nothing. One that cannot get the lock, or fails at its first
file change, changes nothing and says so: C4, C5 and C6 then end nonzero; a consultation whose `make` failed
runs on as it would and gets no mark. `drop` can stop between its two removals:
the retiring file is then still there, and the next C5 ends it (H2 answers a repeat with `200`).

A put-back adds or overwrites files; a key file that was removed is a lost key ("Not promised" 2).

The state is read from the files: `arena.key.retiring` there - retiring, whatever else is there; else `arena.key`
there - active; else none. Both files there is reached only by a put-back; row C4 says how it ends.

There is no state file, no revision counter, no kept plan, no salt, no deletion marker, no floor. "Is this case
already sent" is not kept: it is a file of that name being there, and losing it only repeats a message. A folder
`arena-msg/<v>` of any voter other than the active key's is removed by whichever sender sees it (a run that raced a
deletion, or a copy put back, can leave one; nothing is ever sent from it). When C2 writes a snapshot it removes,
in the same folder, the files of the same case whose tokens are a strict subset of the new one's and whose rules
number is not higher: they could never count again (G4), and for the guarantee a removed file is a lost one (G7).

## 5. Transitions - C3

Key state: `none`, `active(k)`, `retiring(k)`.

| # | Event | none | active(k) | retiring(k) |
|---|---|---|---|---|
| C0 | the sender of an allowed run starts (note h) | removes every folder under `arena-msg/` | k usable: removes the folders of other voters, then C3 for every due message. k not usable: nothing | C5 - whatever the folders hold; no case message is sent |
| C1 | an allowed run starts a consultation | `make`; remember the key it answers with if that key is usable | remember k if it is usable | remember nothing |
| C1e | that consultation ends (state as it is THEN) | no mark | the active key is the one remembered: write `mark(k)` into its ledger entry; otherwise no mark. The state is read once; a deletion recorded after that read leaves the mark (G6 says what such a mark can still do) | no mark |
| C1x | a consultation in a run that is not allowed | nothing, no mark | no mark | no mark |
| C2 | an allowed run read a task (note f) | nothing | k usable: every case that is mine, contested and decided: make the snapshot; if neither `<name>` nor `<name>.ok` is there, write `<name>` with a due time within 24 h. k not usable: nothing | nothing |
| C3 | (from C0) one due message of the active key | - | POST it to the key's intake; then by the answer, section 7: confirmed - rename the file to `<name>.ok`; `410` - C7 for the key that signed it; refused for good - keep it, due again in a day; anything else - keep it | - |
| C4 | `c3 arena --forget`, and the FIRST step of `c3 forget-me` (with `--local` too), in any run | says: no key here; what a lost key sent stays at the hub. Ends zero | `retire(k)`; then again from the state the files show | C5; when it was confirmed, again from the state the files show |
| C5 | send `forget`, signed with the key read from `arena.key.retiring`, to that key's intake | - | - | confirmed: `drop(k)`. Otherwise the file stays; a command says so and ends nonzero. C0 and every repeat of C4 try again |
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
else makes a snapshot. (g) `--confirm-github`: make a nonce, send `link`, print the code and the address, then ask
`link_status` with that nonce every few seconds until it says `confirmed` (ends zero), `gone` (nonzero: replaced,
unlinked or run out), `410` (C7, nonzero) or ten minutes passed (nonzero). `--forget-github`: send `unlink`. The
code is kept at the hub only; C3 stores nothing for either. (h) A sender starts once at the end of every allowed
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

A code is unique among the pending codes of all voters while it is in time. H6 is not signed by the key; it runs in
the same one-at-a-time step of the voter the code belongs to.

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

`POST <intake>/v2/arena`, `Content-Type: application/json`, one request per message, the body at most 32 KiB:
`{"key":"<64 hex: Ed25519 public key>","payload":"<a JSON text, as a string>","sig":"<128 hex>"}`. The signature
covers the bytes `c3-arena-v2\n` followed by the UTF-8 bytes of the VALUE of `payload` (the string after the
envelope's JSON decoding) - the same bytes its name is the SHA-256 of (verified strictly, weak keys refused). Hex
is lowercase; the hub refuses anything else (`400`). Unknown members are refused, every number is an integer. C3 writes a payload with its members in the order shown
here and no white space outside strings, so equal content has one name; the hub does not depend on that - it
checks the signature over the bytes as sent and names what it got. This replaces every payload of contract v1.

Payloads:
1. a snapshot (section 1): `case` 32 hex, `rules` 1 or more, `seen` 1..=1024 tokens of 16 hex, sorted, no
   duplicates. `players` is empty, and then `units` is 0; or it holds 2..=32 objects
   `{"m":"<key>","proven":[...],"lost":[...],"lower":[...]}` sorted by `m`, each `m` once and matching
   `^[a-z0-9][a-z0-9-]{1,63}$`, and then `units` is 1..=200 and the three lists hold unit numbers 1..=units, sorted,
   no duplicates: `proven` - proven problems this model named, `lost` - refuted blocker or major claims it made,
   `lower` - refuted ones it named only as minor or note. A unit is proven (only in `proven` lists) or refuted
   (only in `lost` and `lower` lists), never both; every unit is in the `proven` or the `lost` list of at least one
   player; `lost` and `lower` of one player share nothing. These lists are what `case_vote` yields by construction; the
   hub refuses a snapshot that breaks them (`400`). The `over` form is for size alone - more than 1024 tokens, more
   than 200 units, more than 32 players, or a request body (the envelope as C3 would POST it, the payload escaped
   inside) over 32 KiB - and has no other member than `v`, `kind`, `case`, `rules`, `over`. These limits belong to
   `"v":2`: a build with other limits speaks another version. Two outcomes are the same when `units` and `players` are equal as values.
2. `{"v":2,"kind":"forget"}`
3. `{"v":2,"kind":"link","nonce":"<32 hex, made new for each attempt>"}`
4. `{"v":2,"kind":"link_status","nonce":"<the attempt's>"}`
5. `{"v":2,"kind":"unlink"}`

Answers. Every `200` body is a JSON object with `"ok":true` and `"ack":"<the name of the payload it answers>"`;
besides that: case - `"state"`; forget - `"deleted":n`; link - `"code"`, `"url"`, `"expires_in"`; link_status -
`"state"` (`pending`, `confirmed`, `gone`); unlink - nothing more.
The code is eight characters of `A`-`Z` without `I` and `O` and of `2`-`9`, written as two groups of four with a
hyphen; the hub compares it without regard to case and the hyphen. It is in time for 600 seconds, and `expires_in`
says how many seconds are left. `url` is the hub's page where a signed-in GitHub account types the code; that page
and its requests are the hub's own and not part of this wire - what a confirmation does to the state is row H6.
What C3 makes of an answer:
- **confirmed**: status `200`, the body parses, and `ack` is the name of what was sent.
- `410`: the voter is retired (row C7).
- **refused for good**: `400` (malformed, or a rules number the hub does not accept), `401` (signature), `403` (cap
  of cases), `413` (too large). A case message is kept and due again in a day.
- **anything else** - `429` (a case message is then due at now plus its `Retry-After`), any `5xx`, no answer, a `200` that is not confirmed, any
  other status: the request is not done. A case message stays queued; a `forget` stays owed (C5); a GitHub command
  says so and ends nonzero. `409` comes only to `link` on a confirmed voter: the command says "already confirmed".

## 8. The canonical text (fixed; examples in `votes-b-vectors.json` beside this page)

`F(x)` = the length of x in bytes as 8 bytes, big-endian, then the bytes of x (UTF-8). `B(c)` = `F("1")` when c
holds, else `F("0")`. A member that is missing or null is the empty string, and "has" means present and not null. A string is the
value of the JSON string (decoded), with white space at both ends removed and nothing else changed; numbers are
decimal without sign or leading zeros.

- case digest = hex of `SHA-256("c3-arena-case-v1\n" || F(task) F(purpose) F(brief_sha256) F(tree_sha256)
  F(base_commit) F(diff.sha256))` - the function `content_digest` of today, with the task's name as the directory
  entry spells it.
- a reply: `F("reply") F(consult_id) F(n) F(reviewer.provider) F(model) F(coordinator.provider)
  F(coordinator.model) F(coordinator.engine) F(coordinator.host) F(coordinator.source) F(ids) B(marked)`, where
  `model` is the first that is not empty of `engine_run.model_resolved`, `reviewer.model`, `model`; `ids` is the
  entry's `finding_ids`, empty ones dropped, joined by one line feed, in the entry's order; `marked` - the entry's
  `"arena"` equals the mark of the key that makes the token.
- a finding: `F("finding") F(id) F(severity)`.
- an event: `F("event") F(finding id) F(when) F(status) F(by) B(has by_model) F(by_model) B(has severity)
  F(severity) B(has same_as) F(same_as) B(evidence is not blank) F(k)`, where `status` is spelled as the file
  spells it and `k` is the number of earlier events of that finding with the same members up to here ("0" for the
  first).

A build that needs another canonical text makes other case ids (another prefix than `"case\n"`); the cases sent
before stay as last sent ("Not promised" 4). The vectors hold, for one test seed: the public key, the voter id, `mac`, a mark, a case
digest and id, the text and token of two replies (one with missing members), a finding, and four events (a
creation, a judged severity, the same event once more, a link), and a signed `forget` as it is POSTed. Both sides are tested against them.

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
   nothing is stored under a retired voter; a case that counts has the outcome of the evidence U; no message with
   players exists for a case that is not whole; a `forget` is signed only with a key from a retiring file that C4
   or C7 made, and a voter the hub accepted a message from becomes retired only by such a `forget`; when a key
   file is dropped the hub that holds its cases has applied its `forget`; no reply carries the mark of a key that
   was not the active key when its consultation started and when the key state was read at its end. After a fair
   end (every queued message delivered, a copy that holds all events read): the hub's state is that copy's outcome,
   or `over` when its snapshot says so.
3. The vectors of section 8, and traces of the model written as vectors, test the hub's merge and C3's snapshot.
4. Code: the hub (xelth.com) first, then C3. 5. Acceptance asks one thing: does the code keep sections 2, 5, 6, 7, 8.

State of step 2 on 2026-12-19: explored for draft 5 - ten searches (keys and deletion; a second machine; counting;
counting with a damaged folder; two machines counting; a lost key file; two intakes; key files put back; the GitHub
rows; one GitHub attempt that sends `link` twice), 11.4 million states, every search complete, no check fails.
Twelve planted rule changes are each found: the row C7 of draft 1; a sender that acts only on a due message; a C4
that stops after the first `drop`; a `forget` sent to the run's intake; the G5 of draft 4 (without "and no
`over`"); a replaced code that still confirms; and six more. The searches also REACH the two traces draft 4 was
refused for: `over` delivered before the snapshot at the bound, and a mark written after `retire` that counts
through a second machine before H2. Before that, on draft 2, the model had shown three sentences of G6 to be
stronger than the tables. GLM-5.4 read draft 5 (handoff 08): no counterexample; its eleven remarks on wording and
bytes are in draft 6, which changed no row the model reads.
Limits of the model: two key generations, two intakes, the lock as one step, a put-back of one key file at a time,
no sender start while a key is retiring in the four counting searches (the sender's own row is checked in the
others), "what a second machine does after a deletion elsewhere" along one continuation, the caps and the rate
limit left out.

## 11. What changes for the user against the design of 0.2.24 (the operator's decisions, not part of the acceptance)

- P1. Copies that disagree: the case counts nothing until one copy holds everything ("the first read stands" is gone).
- P2. After a deletion the hub keeps the retired voter id for good, and nothing else.
- P3. The hub learns how many replies, findings and events a case has, and learns of a case that does not count
  (an empty snapshot).
- P4. Only the installation that ran a review votes on it: a mark (32 hex, meaningless without the key) is written
  into the ledger entry, which is a file people commit.
- P5. `c3 forget-me` always deletes the votes at the hub, with `--local` too; `c3 arena --forget` deletes only them.
