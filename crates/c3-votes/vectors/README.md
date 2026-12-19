# Test vectors - arena votes, variant B

Written from the frozen text `.collab/arena/votes-b.md` (sections 1, 6, 7, 8 and the marks E1..E11) by
`.collab/votes-b/tools/vectors.py`, which is not the crate and was written without reading it. Do not edit
these files by hand: change the generator and run

    python -X utf8 .collab/votes-b/tools/vectors.py

from the repository root (Python 3 and the `cryptography` package; no clock, no network; a second run
changes no byte). Bytes - keys, HMAC values, signatures, canonical texts, bodies, digests - are computed by
the script; every semantic result (accepted or refused and by which check, confirmed or not, a delay, a
merged state, a hub answer and state, a stage-1 result, an outcome) is a literal written by hand from the
text, and the script only asserts that a second derivation of its own agrees.

Where the text left a result open, the coordinator ruled on it ("rulings below the text", R1-R6, in
`.collab/votes-b/state.md`); a vector that rests on a ruling cites it in its `why` ("ruling R<n>, state.md")
beside the sentence of the text. R3 was later revised (section "two cheap readings of the crate" of
state.md); the vectors follow R3 (revised) and cite it as "ruling R3 (revised), state.md".

Common to every file: a JSON object with `about` and `vectors` (an array). Every vector has a `name`
(unique across all files of this directory) and a `why` (the section and sentence of the text it pins;
`§7`, `(E11)` and so on refer to `votes-b.md`). Hex is lowercase. Where a vector carries bytes:
`body` is the text when every byte is ASCII (encode it as UTF-8 to get the bytes), else `body_hex`
holds the bytes; exactly one of the two is present (`body: null` only in `answers.json`, see there).

Test keys (Ed25519, used nowhere else):

| name | seed | role |
|---|---|---|
| A | `000102...1f` | the key of `base.json`, `ledger.json` and most requests |
| B | `202122...3f` | a second voter |
| C | `404142...5f` | a third voter (`hub.json` only) |

Each key's `public_key`, `voter` (first 32 hex of `SHA-256("c3-arena-voter-v1\n" || public key)`) and
`mac` (`SHA-256("c3-arena-mac-v1\n" || seed)`) are written beside it where it is used.

## base.json

Byte for byte the file `.collab/arena/votes-b-vectors.json` that section 8 names ("examples in
votes-b-vectors.json beside this page"); its shape is its own and older than the rest:

- `seed`, `public_key`, `voter`, `mac` - key A.
- `mark` - `{consult_id, value}`: `value` = 32 hex of `HMAC(mac, "mark\n" || consult_id)`.
- `task`, `case` - the case members, `digest` (the case digest of §8) and `id` (32 hex of
  `HMAC(mac, "case\n" || digest)`).
- `entries[]` - `{what, entry, model, marked, text_hex, token}`: a ledger entry as `sessions.json` holds
  it, the model §8 reads from it, whether its `arena` equals key A's mark, its canonical text and token.
- `findings[]` - `{record, text_hex, token, events[]}`: a finding as `findings.json` holds it, its
  canonical text and token; `events[] = {k, text_hex, token}` in history order.
- `messages.{case_empty, case_with_players, case_over, forget, link}` - `{payload, name, signed_bytes_hex,
  sig, request_body, request_body_bytes}` and, for three of them, `answer_confirmed` (one body) and
  `answers_not_confirmed` (bodies), each a `200` answer to that message. `case_with_players` is a form
  example only: its outcome does not follow from the entries.

## requests.json

POST bodies and what the hub's checks of §7 ("What the hub checks, in this order") answer before any
stored state is read.

- `accepted_rules` - the rules numbers the hub accepts in these vectors: `[1, 2]`.
- `keys.A`, `keys.B` - see above.
- `checks` - the order: `size` (413), `envelope` (400), `signature` (401), `payload` (400; the rules
  number is part of it).
- `vectors[]`:
  - `name`, `why`, `body` or `body_hex` - the whole request body.
  - `expect` - either
    `{"result": "accepted", "kind", "voter", "name", ...}`: every check passes; `kind` is one of `case`,
    `forget`, `link`, `link_status`, `unlink`; `voter` the voter id of the body's key; `name` the hex
    SHA-256 of the decoded payload P. A `case` adds `form` (`case` for form 1, `over` for form 2),
    `case`, `rules`, and for form 1 `tokens` (how many), `units`, `players` (how many); `link` and
    `link_status` add `nonce`.
    Or `{"result": "refused", "status", "check"}`: the first check of the list that refuses it.
  - `encoder` (only on the limit vectors `req-limit-*` of a case) - what C3's own encoder sends for the
    same case content: `form 1` (this payload) or `form 2` (the `over` form in its place, §7 form 2).

Every payload vector (`check: payload`) is signed correctly, so only the payload check can refuse it;
every signature vector would pass the payload check. Two vectors pin the order of the checks
(`req-order-*`).

## answers.json

Hub answers as the client sees them, and what §7 ("The answers" and the table "What C3 does with an
answer") makes of them.

- `vectors[]`:
  - `request` - `{kind, name}`: the kind of the request answered and the name of its payload (what `ack`
    must equal).
  - `status` - the HTTP status, or `null` for no answer at all.
  - `headers` - present only on `429` vectors: `{}` (no `Retry-After`) or `{"Retry-After": "<value>"}`.
  - `body` / `body_hex` - the answer body; `body: null` only with `status: null`.
  - `expect`:
    - `confirmed` - true or false.
    - `row` - the row of the table in §7 the answer falls in: `confirmed`, `410`, `refused-for-good`
      (400, 401, 403, 413), `409`, `404`, `429`, `anything-else` (another status, no answer, a `200` that
      is not confirmed). What C3 then does depends on the column (the kind of request) as the table
      says; a `410` to a `forget` is "as anything else" in that column.
    - `values` (when confirmed) - the members C3 reads by kind: `state` (case message, link_status),
      `deleted` (forget), `code`, `url`, `expires_in` (link), nothing (unlink).
    - `delay` (only with `row: "429"`) - seconds C3 takes from `Retry-After` (ruling R4): spaces and tabs
      at both ends removed, then digits only (leading zeros allowed) with a value from 0 to 86400; anything
      else - absent, empty, a sign, a fraction, a date, more than one value - gives 3600.
- An integer member of an answer (`deleted`, `expires_in`) is confirmed only when it is spelled as in a
  payload - decimal digits, no sign, no fraction, no exponent, no leading zero - with a value of at most
  2^64-1 (ruling R4). A lone surrogate escape anywhere in an answer (a value or a member name) makes it
  not confirmed (ruling R1).

## merge.json

The merge of §6 as a function of (stored case, accepted case message, token limit).

- `outcomes` - the outcomes used: `O1`, `O2` (with players) and `empty`.
- A **stored case** is `null` (absent: U = {}, V = 0, C = nothing), `{"over": true}`, or
  `{"U": [tokens, ascending], "V": n, "C": c}` with `c` one of `"nothing"`, `"disputed"`,
  `{"one": outcome}`.
- An **outcome** is `{"units": U, "players": "<PL>"}` - `<PL>` exactly as the payload's bytes between
  `"players":[` and `]` (empty for the empty outcome). Two outcomes are the same when both members are
  equal (§7 "Two sent outcomes are the same when <U> and <PL> are the same bytes").
- A **message** is `{"S": [tokens], "N": rules number, "o": outcome}` or `{"over": true, "N": n}`.
- `vectors[]` - `{name, why, limit, before, message, after, state, counts}`: `limit` is the token limit
  of rule 1 (1024 in production; some vectors state 4); `after` the stored case after the merge;
  `state` the word of the answer (`counts`, `empty`, `incomplete`, `disputed`, `over`); `counts`
  whether the case counts (rule 3).
- `sequences[]` - `{name, why, limit, messages, after, state, counts}`: merging the messages one by one
  into an absent case, in EVERY order (G3), gives `after`, `state` and `counts`.

## hub.json

Short sequences through the rows H1-H6 of §6, the marks E3, E4 and the rulings R2, R3 (revised), R6,
R10. The order before the rows (ruling R2): a per-address rate limit (`429`, before the body is read,
changes nothing), then `413`, `400` (envelope), `401`; from there the request is "of that voter whose
signature verified".
A request step is one that passed the size, envelope and signature checks (unless it says
`rate_limited`): the hub function gets the voter id and the payload P and does the rest, in this order -
the (E3) removal of a run-out attempt of that voter, the payload and rules check (`400`), E4 (`404`), the
row (with its caps: `429` for a new voter, `403` for a new case). The removal stands whatever follows
(ruling R2). So "verified, payload refused" is a request step whose P is refused by the payload check.

- `clock` - `T0` (2026-12-15T12:00:00Z), `T1` (2027-01-15T12:00:00Z) and `TL` (2026-12-31T23:59:59Z) in
  seconds since 1970. The clock is whole seconds (R3 (revised)). R10 (state.md, "the acceptor's decision
  pass on the crate"): the rows are functions of the clock value a step gives them (`at`) and of nothing
  else about time. A step's `at` may be lower than an earlier step's - an older sample, or a restart (the
  same stored state with a clock that starts lower); the row answers what its function gives for that
  value. The time left a `link` answers is `min(until - at + 1, 600)`; the stored `until` is not moved.
  After a verified request or the sweep removed a run-out attempt, nothing is left for an older sample to
  revive; H6 removes nothing, so after "no such code" an older sample that is in time confirms. (The hub
  itself hands its rows a clock that does not go back while it runs; that is not part of these vectors.)
- `voters` - the voter ids of keys A, B, C.
- `vectors[]` - one sequence each:
  - `params` - `accepted_rules`, `case_cap` (the cap of stored cases per voter), `account_secret`
    (whether the hub has its account secret, E4).
  - `initial` - the hub state before the first step (empty, except in the two `hub-r2-e4-*` vectors and
    `hub-r10-restart-lower-clock`, which start with a stored attempt).
  - `steps[]` - each one of:
    - a request: `{"at", "request": {"voter", "payload"}, "inject"?, "expect", "after"}`. `inject` holds
      what the text leaves to the hub and the vector fixes:
      - `code` - the value the hub issues if this step issues a new code (it is free then);
      - `codes` - the candidate values in the order the hub draws them; it issues the first that no
        stored attempt holds, the attempt being replaced and attempts that have run out but are still
        stored included (ruling R6). (`code` is `codes` with one value.)
      - `new_voters_full` - true when the cap of new voters refuses a new voter in this step (default
        false); the cap is a row, so a `link` to a hub without the account secret is `404` first (E4);
      - `rate_limited` - true when the per-address rate limit refuses this request before its body is
        read (ruling R2): the answer is `429` and nothing changes, not even the E3 removal.
      `expect` is `{"status": n}` and, for a `200`, `"body"`: the members the answer must hold (`ok`,
      `ack`, and `state` / `deleted` / `code` and `expires_in` by kind; a link's `url` is the hub's and not
      pinned; other members are free).
    - a confirmation from the browser (H6): `{"at", "confirm": {"typed", "account"}, "expect", "after"}`;
      `expect` is `{"confirm": "confirmed", "voter": id}` or `{"confirm": "no such code"}`.
    - the hub's sweep: `{"at", "sweep": true, "after"}` - removes every attempt that has run out.
  - `after` - the whole hub state after the step.
- **Hub state**: `{"voters": {id: voter}}`; an unknown voter is absent. A voter is `{"state": "retired"}`
  or `{"state": "live", "account": a, "cases": {case id: stored case}}` where `a` is `"none"`,
  `{"pending": {"nonce", "code", "until"}}` (`until` = the last second in time: the second the code
  was issued + 599, R3 (revised)) or
  `{"confirmed": {"account", "nonce"}}` (`account` is the signed-in account as given to H6; the hub
  stores its hash - compare through the same hash). A stored case is a stored case of `merge.json` with
  `"month": "YYYY-MM"` - the UTC month of the step that first stored it (G2, ruling R6; not part of the
  merged state).
- The expiry rule is R3 (revised) (state.md, "two cheap readings of the crate"; the earlier R3 is
  withdrawn): a code issued at `t` is in time for the 600 seconds `t` to `until = t + 599`; in time is
  `at <= until`, run out is `at > until` (E3 "past until"). A repeated `link` with the same nonce is
  answered with the same code and `expires_in = min(until - at + 1, 600)` (the bound is R10) - 600 at the
  issue and at any clock below it, 2 at `until - 1`, 1 at `until`; the hub never answers `expires_in: 0`.
  At `until` `link_status` says `pending` and H6 confirms; at `until + 1` H6 says no such code,
  `link_status` says `gone`, and a `link` gets a new code with 600.

## ledger.json

Literal records of one task, the predicates of §1, the stage-1 result, the canonical texts of §8 and the
snapshot of §7, all under key A and rules number 1.

- `key` - key A; `rules` - 1.
- `vectors[]`:
  - `task` - the task folder's name (the directory entry's spelling).
  - `sessions_json`, `findings_json` - the two files as JSON (the replies are
    `sessions_json.codex.consults`).
  - `expect`:
    - `digest`, `case` - the case digest (§8) and the case id `C`.
    - `replies` - the consult ids of the case's replies (the eligible ones) in the order (`n`,
      `consult_id`) of (E2).
    - `findings_used` - the ids of the findings of the evidence, sorted.
    - `mine`, `whole`, `contested`, `decided` - the predicates of §1 under key A.
    - `player_keys` - the distinct `player_key`s of the case's replies, before any player is left out (E8).
    - `stage1` - `null` when no snapshot is made; else `players[]` (`name`, `key`, `n`, `consult_id` of
      the reply that counts, `proven`, `refuted`, `named_lower` as canonical finding ids, in the case's
      order of players), `left_out` (names), `units` (canonical ids; unit k is the k-th), `vote` (`null`
      when `case_vote` gives none; else `units` and `players[]` with `key`, `proven`, `lost`, `lower`).
    - `names` - per reply of the case, the token the build's tables give (E9) for the entry with §8's
      `model` (the resolved one first) in the place of `reviewer.model` (ruling R5); `null` when no
      snapshot is made. A name is no name when it is `other`, `unknown` or an alias (`claude::is_alias`,
      ruling R6).
    - `marked`, `mine` and `whole` compare an entry's `arena` with the mark after §8's trimming, byte for
      byte, without case folding (ruling R6).
    - `evidence` - `replies[]` (`consult_id`, `model`, `marked`, `text_hex`, `token`) and `findings[]`
      (`id`, `text_hex`, `token`, `events[]` with `k`, `text_hex`, `token`).
    - `seen` - every token of the evidence, ascending.
    - `outcome` - the sent outcome `{"units", "players"}` (as in `merge.json`), or `null` when no
      snapshot is made (not mine, not contested or not decided).
    - `snapshot` - `null`, or the message: `payload` (P), `name`, `sig` (key A), `body` (the request
      body as C3 writes it).

## Left out on purpose

Everything the first corpus left open is now pinned by a ruling (R1-R6). What stays without a vector:

- The E3 removal before a `409` (ruling R2 names it): a `409` answers a `link` of a confirmed voter, and a
  live voter's account is ONE of `none`, `pending(...)`, `confirmed(...)` (§6) - a confirmed voter holds no
  attempt, so there is nothing to remove. No state reaches it.
- A cap of cases of 0: "not a configuration the contract speaks of" (ruling R6).
