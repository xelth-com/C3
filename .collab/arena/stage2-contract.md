# Arena, stage 2: the contract between C3 and the hub (2026-12-17)

> **Status (2026-12-18): not in force.** 0.2.24 ships with the votes switched off. The client part of this contract
> (section "C3") is replaced by a design in which the hub keeps the invariants; the reasons and the council's answers
> are in `.collab/votes-determinism/handoffs/`. Kept as the record of what was built and reviewed.

Built from `design-stage2.md` (the operator's answers are there). Both sides are written against this page; a change here is a change on
both sides. `c3` = the program on a user's machine, `hub` = `crates/telemetry` of xelth.com.

## The envelope
`POST https://xelth.com/T/v2/arena`, one request per message, JSON, at most 16 KiB:

    {"key": "<64 lowercase hex: Ed25519 public key>", "payload": "<a JSON text, as a string>", "sig": "<128 lowercase hex>"}

The signature covers the bytes `c3-arena-v1\n` followed by the UTF-8 bytes of `payload` exactly as sent (verify strictly, refuse weak keys).
`payload` is a string so that no side ever re-serialises what was signed. The voter's id is the first 32 hex digits of
`SHA-256("c3-arena-voter-v1\n" || the 32 key bytes)`. The hub stores the id, not the key and never an address.

## The messages (`payload`, unknown members refused, every number an integer)
1. A case: `{"v":1,"kind":"case","case":"<16 hex>","rev":1,"rules":1,"units":3,"players":[{"m":"gpt-6-3-astra","proven":[1,2],"lost":[],"lower":[]}, ...]}`
   - `case`: random, made once by C3 for this case; `rev` starts at 1 and grows with every change; `rules`: 1.
   - `units`: how many decided problems the case has (1..=200), numbered 1..=units. `players`: 2..=32, each model once. `m` = the arena's
     player key of a model of C3's closed list (`^[a-z0-9][a-z0-9-]{1,63}$`).
   - `proven`: proven problems this model named. `lost`: refuted blocker/major claims it made. `lower`: refuted ones it named only as minor
     or note. Sorted, no duplicates. A unit is either proven (only in `proven` lists) or refuted (only in `lost`/`lower` lists), never both; each
     unit is in the `proven` or the `lost` list of at least one player; `lost` and `lower` of one player share nothing.
   - A withdrawal: higher `rev`, `"units":0,"players":[]`.
2. `{"v":1,"kind":"forget"}`: delete every case, the voter and its confirmation. Repeating it is fine (`cases: 0`).
3. `{"v":1,"kind":"link","nonce":"<16 hex>"}`: start a GitHub confirmation. 4. `{"v":1,"kind":"link_status"}`. 5. `{"v":1,"kind":"unlink"}`.

## The answers
- case: 200 `{"ok":true,"state":"stored"|"duplicate"|"withdrawn","rev":N}`. `duplicate` = the same `rev` with the same payload.
- 409 `{"ok":false,"error":"stale","rev":N}`: the stored revision N is the same or higher and differs; C3 sends again as N+1.
- forget: 200 `{"ok":true,"deleted":{"cases":N}}`.
- link: 200 `{"ok":true,"code":"ABCD-2345","url":"https://xelth.com/C3/ARENA/confirm","expires_in":600}`; 404 when the hub has no account secret.
- link_status: 200 `{"ok":true,"confirmed":true|false,"pending":true|false}`. unlink: 200 `{"ok":true}`.
- 400 malformed, 401 bad signature, 403 over the cap of cases per voter: sending the same again will not help. 429 (`Retry-After`), 502, 503:
  later.

## The hub
- Storage: `t_arena_case` (record id `<voter>_<case>`: voter, case, rev, rules, units, players, payload hash, month `YYYY-MM` of arrival) and
  `t_arena_voter` (id, account hash or none, first and last month). No day, no address, no key. A withdrawn case stays as an empty row, so an old
  message cannot bring it back. Not swept by the event retention.
- Writes of one hub go through one async lock: read the stored `rev`, compare, write.
- Caps: the usual 60 requests a minute per /24; 500 stored revisions a day per voter; 2000 cases per voter; 20 new voters a day per /24 (in memory).
- The account: `HMAC-SHA256(secret, "github:<id>")`, secret from the file `T_ARENA_SECRET_FILE`; without it there is no confirmation.
- Only models of the hub's own list (`models.rs`: key, shown name, lab) reach the public answer; a case keeps its other players in storage, the
  admin view counts them. Nothing a voter sends is ever shown as text.

## How it is counted
1. A pair of players of a case: A = proven units only `a` named + refuted claims `b` lost that `a` named neither as `lost` nor as `lower`; B the
   mirror; S = proven units both named. `A+B>0`: weight 1, score of a `(A+S/8)/(A+B+S/4)`; else `S>0`: weight 1/4, score 1/2; else nothing.
   Times `1/(k-1)`, k = players of the case (all of them, also those not on the list).
2. A voter is an account (all its keys together) or an unconfirmed key. A duel of weight b counts `b / (5 + sum of all b of this voter)`.
3. Three fits: `github` (confirmed voters only), `all` (everyone), `bounded` (everyone, unconfirmed weights times `min(1, C/U)`, C and U the total
   weights of confirmed and unconfirmed voters). `bounded` is for the admin view only.
4. Bradley-Terry with one virtual draw of weight 1 against a fixed player at 1500, 400 points = 10:1 (C3's `c3_core::arena::fit`). Models not
   connected through duels are in separate groups; no order between groups. The range: 200 resamples of the VOTERS, 5 % and 95 %.
5. `places: true` only from 10 confirmed voters on (then for both views).

`GET /T/v2/public/arena` (public, CORS, cached 10 minutes, computed off the async threads):

    {"ok":true,"rules":1,"generated":"<iso>","places":false,"cut":false,"voters":{"all":3,"github":1},"cases":{"all":41,"github":12},
     "views":{"all":{"groups":[[{"key","name","lab","rating","low","high","voters","cases","found_alone","missed","shared","refuted"}]],
                     "pairs":[{"a","b","cases_a","cases_b","cases_even","voters_a","voters_b","voters_even"}]},
              "github":{...}}}

`cut`: more cases than the hub counts (200 000); those of confirmed voters are read first. `rating`, `low`, `high` are null while `places` is false. In `pairs`, `cases_a` = duels with a score of a above 1/2; `voters_a` = voters whose weighted
mean score of that pair is above 1/2. `GET /T/v2/admin/arena` (admin key): the same for all three fits with ratings always, plus keys of
unlisted models with their counts.

## C3
- The case id belongs to the CONTENT, not to a folder: local key = SHA-256 of task, purpose, brief, tree, base commit and diff hashes. Two worktrees of
  one project are one case. The id the hub sees is derived: the first 16 hex digits of SHA-256 over the records' salt (32 random hex digits, made with the
  records - no state is saved without one - and replaced by a deletion) and that local key - records put back from a copy give a case the id it was sent with.
- Only a reply whose ledger entry says `"telemetry": "on"` enters a case (written since 0.2.24); every other one is left out before the cases are made.
- What is known of a case: its replies, and of every finding it uses (links included) the events of its history that were seen (an id per event:
  SHA-256 over its time, status, model, severity, link and note). A read is taken only when it knows all that: it holds every reply, and its folder
  has seen every one of those events. No time decides it: of two copies of a task's records that each hold a decision the other lacks, the one read
  first stands, and the other changes nothing until one copy holds both. Any other read changes
  nothing. A read that is taken says what the case is: another outcome makes a revision. A case whose records are gone is left as it is - but after a decision on its
  task its vote not yet sent is held back until the case is read again (`c3 arena --sent` says so); a case that
  is read and no longer gives a duel is withdrawn. A link (`--same-as`) is an event of the finding. What is known of a case only grows: a
  finding that is no longer used keeps its mark, so an older copy that links it again is behind.
- The time of a case (the floor after a deletion, the list of forgotten cases) is its newest decision of the coordinator; a later reply is none.
- Only a case with at least one duel is sent. A model outside the closed list: the whole case waits, with the reason; what was due of it is held back too.
  A withdrawal names no model, so it goes out also when an unlisted one is in the case.
- Looked at after a decision was written (`c3 findings --status/--severity/--same-as`) for that task, and by `c3 arena` for what it read. A new revision
  becomes due at a random time within 24 hours and goes with the next flush after that; a later change before it was sent replaces it. Sent by the
  background sender, apart from the other events and under a lock of its own.
- The key file names its one hub (second line); the records name their voter and the same hub. The three belong together: a key or records that are
  gone, do not read or are another's, a key and records that name different hubs, or another hub than the key's - nothing is sent, nothing is made anew
  (no key, no second id of a case), and the reason is said in `c3 arena`. `c3 forget-me` settles it at the key's hub (with another intake address configured, or a key whose second line names another hub than the records, it first says what to put right by hand); a key is never used against
  records that name another voter (it is kept aside); beside records that do not read the key deletes what it sent, and the command says that it
  could not check them. A 200 counts only when it names the revision sent.
- The records read only whole: this version, and a member `sum` (SHA-256 of the canonical JSON of the other members) that matches. Anything else is a
  state that does not read: kept aside, nothing sent until `c3 forget-me`.
- A plan that could not be made (the records' lock, a read, a write) is kept whole: one file in `arena-plan-owed/`, named by the SHA-256 of its
  content (what was read, the task a decision was written on, the time), written under another name and renamed, never changed. Whoever next holds
  the records' lock - a plan or the sender - first makes the kept plans in the order they were asked for, saves, and removes them; no vote goes while
  one is there. A kept plan that does not read (or a directory that cannot be listed) holds every vote back until the file is removed by hand or
  `c3 forget-me` ran; the lines name it. A plan waits 2 s for the records. No sender is started after a plan that was not made.
- A deletion of the votes that was asked for is recorded first in `arena-forget-owed` (the time; written without any lock, before anything else of
  the forget): while it is there nothing is planned and no request is started (the sender looks again before each request). It goes only when the deletion
  is settled (the hub confirmed, or no key is left to ask with) - the mark in the records does not replace it, so records put back from a copy made
  before the request send nothing; when it cannot be written the forget stops there.
- The deletion is one critical section: the votes' sender lock (it waits up to 10 s for a vote on its way, which is then deleted with the rest), then
  the records' lock, both held to the end - through the hub's request and the removal here. The key and the records are read once under them and
  everything is decided on that read. A second `c3 forget-me` waits for the first. When the locks are not got the request stays recorded.
- Every question of `c3 forget-me` names the arena votes and their hub, also while none exists; a reference that is no public reference is refused
  before anything is asked.
- Files in the telemetry home (`~/.codex/c3/telemetry`): `arena.key` (made at the first request: a vote or a `link`), `arena-votes.json`, `arena-plan-owed/`, `arena-forget-owed`. Nothing in the project.
- `CODEX_CONSULT_TELEMETRY=off`: no key, no record, nothing sent. The first-run notice names the votes; whoever saw the old one sees the new
  one once, and nothing of this kind is sent before it was shown.
- `c3 arena --sent`: every vote word for word with its state. `c3 forget-me` (with `--local` too): the deletion is recorded first, so no vote is
  planned and no request started from then on (one already on its way ends and is deleted with the rest; a record that cannot be written: the forget stops, nothing is asked or removed, a vote that could go before still can, and that is said); then the signed `forget`; the key is deleted only after the hub confirmed; a half-done deletion says so, can be repeated, and names the way out when it can never go through (the key file removed by hand); a
  lost or foreign key - also a key file that holds no key, which is kept aside (one that cannot be moved waits like one that does not read) - is said, with the cases that stay (a GitHub confirmation made with it stays too). `c3 arena --confirm-github`, `--forget-github`.

## Test vectors
`stage2-vectors.json` beside this file: seed, public key, voter id, payload, signature; both sides test against it.
