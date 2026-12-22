# Test vectors - the C3 client of the arena votes, variant B

Written from the frozen text `.collab/arena/votes-b.md`, the rulings R1..R37 (`.collab/votes-b/state.md`) and the page
`docs/votes-client.md` by `.collab/votes-b/tools/vectors_client.py`, whose author does not read the client's code. Do
not edit these files by hand: change the generator and run, from the repository root,

    python -X utf8 .collab/votes-b/tools/vectors_client.py

(Python 3 and `cryptography`; it imports the helpers of `vectors.py` and changes neither that script's output nor
anything under `crates/c3-votes/`; a second run changes no byte). The crate's own vectors stay in
`crates/c3-votes/vectors/`; `rows.json` names vectors of its `answers.json` by name.

Common to the three files: every vector has a unique `name` and a `source` - a list of ids, each a sentence, table row,
erratum or ruling; the table at the end of this page gives each id with the words it stands for (the generator checks
that every id is in the table and that its words occur in the text or the rulings). `why`, where present, is prose. A
named result is written as serde writes an externally tagged enum: a variant without data is a string (`"None"`), a
variant with one value an object of one member (`{"Active": "k1"}`). JSON `null` is "none" / "no value".

## ledger2.json

The format of `crates/c3-votes/vectors/ledger.json` (its README says what each member means), with the same key A
(`key`: seed 000102..1f) and `rules: 1`. What differs:

- each vector has `group` (`r20`, `r25`, `r34`, `r36`, `r21`, `r22`, `e9`, `e2`) and `source`;
- `expect` has three forms: the object of `ledger.json` (the task has one case); `{"cases": [...]}` - the task has
  several, each in that same shape; compare them as a set by `case` (`ledger2-r34-number-and-empty-two-cases`);
  the string `"TaskNotRead"` - stage 1 cannot read the task's `findings.json`, so the task has no cases and no snapshot
  is made of it in that run, which C2 says once (R36; `ledger2-r36-event-not-object`);
- numbers in `sessions_json` are written as spelled: `3.0`, `1e2`, `-0` and `18446744073709551616` stand in the file
  so. R20 made exact: a number spelled with digits only whose value is at most 2^64-1 is an integer (its decimal);
  every other number is empty - with serde_json, exactly the numbers for which `is_u64()` holds;
- R25: which replies are eligible, the grouping, the order (`n` as stage 1 holds it - an integer that fits i64, else 0 -
  then `consult_id` as stage 1 reads it, then the file's order, R36), which finding a finding id names and the links are
  STAGE 1's reading of the records; the texts of replies, findings and events are section 8's texts of the RAW values
  (R20). R34: the case digest is over the key by which stage 1 grouped the case - purpose, brief_sha256, tree_sha256,
  base_commit, diff.sha256, each a string trimmed, a number as serde_json prints it (`-7`, `7.5`, `3.0`; `1e2` is
  `100.0`, `-0` is `-0.0`, 2^64 is `1.8446744073709552e+19`: serde_json 1.0.151 with zmij 1.0.23, as `Cargo.lock` pins
  them), anything else empty. Vectors whose expectation rests on stage 1's own
  coercion name one of the `stage 1 ...` sources (crates/c3-core at commit b66f5354cee0, the branch's HEAD when they were written; see the table);
- `expect.replies` and `expect.evidence.replies[].consult_id` hold the consult id AS SECTION 8 READS IT (R20);
  `expect.names` is keyed by that string;
- `name_table` (only `ledger2-r22-names-coincide*`): a SUBSTITUTED name function - the model as section 8 gives it ->
  the token. A test passes it in place of the build's tables; one that cannot, skips these vectors. (The build's own
  tables give no two players of one case one name, so R22's empty outcome is reachable only this way.)
- `published` (only `e9`): a list of `[class, model]` that a catalog might have published. E9: it takes no part. A test
  of the build's name function feeds it where a published list would go and must get `expect.names` unchanged.

How the members were made: `replies`, `findings_used`, `mine`, `whole`, `contested`, `decided`, `player_keys`, `names`
and `outcome` are written by hand from the text (each vector's `why` works them out); `digest`, `case`, `evidence`,
`seen`, `stage1` and `snapshot` are computed, and the generator re-derives everything a second way and asserts that
both agree (the same second way reproduces every vector of `ledger.json`). `stage1` follows the shape of `ledger.json`;
`stage1.players[].n` is the entry's `n` as stage 1 holds it (R25); `stage1.players[].name` is the name stage 1 SHOWS
(`model_key_name`: the last path part, one reasoning level dropped), which is never sent - the payload's names are in
`outcome`.

Groups:
- `r20` - an unexpected JSON type (R20 made exact). `n`: a case of one reply; `consult_id`: the third reply of
  ledger-main (its `n` is 3), its mark made over the consult id as section 8 reads it; `members-<type>`: every other
  value of the LEDGER ENTRY that section 8 reads (reviewer.provider, engine_run.model_resolved, the five coordinator
  members, a finding id in `finding_ids`, purpose, base_commit, diff.sha256) of one type - and in `members-string`
  also the finding's severity and the members of a third event (with another type there stage 1 does not read
  findings.json, R36); `arena-*`: a mark that is not a string; `parents-not-objects`, `slot-not-list`: R20's parent and list rules.
  Types: a string with E11 white space at both ends, an integer, 2^64-1, 2^64, `3.0`, `1e2`, `-0`, a negative, a
  fraction, `true`, `false`, `null`, an array, an object.
- `r25` - where stage 1's reading and section 8's differ: a non-integer `n` in the order (a string, a negative, a
  fraction, `3.0`), numbers in purpose / brief / tree, finding ids in another case, padded or not a string, a link
  in another case.
- `r34` - the case key of mixed types: `"-1"` and `-1` are one case with one id; `-1` and an empty string are two.
- `r36` - a `findings.json` stage 1 cannot read; replies tied on `n` and `consult_id`; the order by a `consult_id` that
  is a number.
- `r21` - the history wins over the stored `status`, `judged`, `same_as`; `--severity none`; a rejection that drops the
  judged severity; a link set and cut (the evidence still follows it).
- `r22` - the name is `player_key(token)`: a reasoning level and a path part dropped; two players with one name.
- `e9` - a model only a published list knows: `other`, the empty outcome.
- `e2` - three replies of one player with one `n`, the file order against the (`n`, `consult_id`) order.

## keyfile.json

`vectors[]`, two groups:
- `write`: `input.seed` (64 hex) and `input.intake` -> `expect.hex` / `expect.text`, the bytes C3 writes (section 4).
- `read`: `input.hex` (the file's bytes; `input.text` is the same bytes as UTF-8, for reading only) -> `expect`:
  `{"Key": {"seed": <64 lowercase hex>, "intake": <line 2 with white space at both ends removed>}}` or `"NoKey"`.
  R31: a file that is not UTF-8 text holds no key; ONE byte-order mark (U+FEFF) is removed, only at the very start of
  the file; lines end at a line feed (U+000A); then white space at both ends of each of the two lines is removed (E11's
  white space - Unicode White_Space, what Rust's `str::trim` removes); the intake is line 2 as it then stands, which
  `usable` judges. A mark on line 2 is part of the intake (R35). `"NoKey"` is a file that does not hold a key (NP2; R12 makes that a failed step for every row).

## rows.json

`keys`: the labels `k1`, `k2` (keys whose files are meant) and `v9` (a voter of no key file); `now`: the clock value of
every vector that needs one. Each vector has `fn` (the function), `input` and `expect`. The inputs, by function:

| fn | input | expect |
|---|---|---|
| `key_view` | `lock` (bool: the lock `arena.key.lock` was got), `arena.key`, `arena.key.retiring`: each `null` (no file), a key label (the file holds that key), `"no-key"` (it holds no key), `"unreadable"` (it cannot be read now) | `"None"`, `{"Active": k}`, `{"Retiring": k}`, `{"NoKey": <file name>}` (R12: a failed step that names the file), `"Failed"` (E1) |
| `usable` | `view` (a `key_view` result), `key_intake` (the key's intake; `null` without a key), `run_intake` | `"Usable"`, `"NotUsable"` (R37: of both addresses white space at both ends is removed first, then slashes at the end) |
| `allowed` | `build_on`, `telemetry_on` (the run's telemetry switch, R16), `notice_level` (`null` - no record, an integer - the level the marker says, `"other"` - another content, `"unreadable"`; R32: 2 or more is on record), `context` (`run`, `child`, `reviewer-worktree`, `plugin`) | `"Allowed"`, `"NotAllowed"` |
| `make` | `lock`, `arena.key`, `arena.key.retiring` as for `key_view` | `"Create"` (create `arena.key`), `{"Answer": k}`, `"NoAnswer"`, `"Failed"` |
| `c1` | `make` (a `make` result), `usable` (of the answered key; `null` where none) | `{"Remember": k}` (`"new"`: the created key), `"Nothing"` |
| `retire` | `k`, `lock`, `arena.key`, `arena.key.retiring` | `"Rename"`, `"NoChange"`, `"Failed"` |
| `drop` | `k`, `lock`, `arena.key`, `arena.key.retiring` | `"RemoveFolderThenFile"`, `"NoChange"`, `"Failed"` |
| `c1e` | `remembered` (a key label or `null`), `view` (the end-read) | `{"Mark": k}`, `"NoMark"` |
| `c0` | `allowed`, `try_lock` (the sender's try-lock was got), `view`, `usable`, `now`, `listing`: folders under `arena-msg/` - `folder` (a voter: the voter of a key label, or `v9`) and its `files`: `file` (a name label; `.ok` as in the folder), `message` (whether `message_file` reads it as a message), `due` (queued files), `unreadable` (`true`: it is listed and cannot be read now; then `message` is absent) | a plan: `remove_folders` (folder labels), `remove_files` (`<folder>/<file>`), `send` (`<folder>/<file>`, the C3 requests), `c5` (the key label C5 is tried for, or `null`). All lists are sets, sorted. The plan with every list empty and `c5` null is "nothing". Due: a due time at most `now` (R26), or more than two days after it (R14) |
| `stops` | `status` (`null`: no answer) and `confirmed` of one answer within a sender | `"Stop"`, `"GoOn"` (R13; R28 for `410`: no further case message in that run) |
| `message_file` | `folder` (the voter id of the folder), `file` (the file name), `text` (the file's bytes, UTF-8) | `{"Message": {"name", "ok", "due"}}`, `"NoMessage"` (R33: the due time in R4's spelling, a case-form or over-form payload; the signature is not checked) |
| `c2_write` | `view`, `usable`, `case` (`snapshot`: mine, contested and decided, so C2 makes a snapshot; `no-snapshot`), `queued` / `ok` (what `<name>` / `<name>.ok` holds, read from its content, R44: `absent`, `unreadable`, `no-message`, `message`) | `"Write"`, `"Skip"`, `"RemoveQueued"`, `"Nothing"`, `"Failed"` |
| `prune` | `new` (`form` `case` or `over`, `case` label, `seen` token labels) and `folder` (every listed file: `file`, `form` - `case`, `over`, or `no-message` / `unreadable` (it holds no message, or cannot be read now; no `case`) -, `case`, `seen`; no `.ok` = queued) | `{"MayRemove": [file]}`: the files C2 MAY remove (a set) |
| `on_answer` | `kind` (`case` - row C3, `forget` - row C5), `answer` (a vector of `crates/c3-votes/vectors/answers.json`) and `class` (its `expect.row`) with `delay` (its `expect.delay`, for `429`), `now`, `signed_by`, and `file` (case: `queued` - only `<name>`, `gone` - neither, `ok` - only `<name>.ok`, `both`; R44: `ok-unreadable` - `<name>` beside an `.ok` that cannot be read, `ok-no-message` - beside an `.ok` that is no message, `queued-no-message` / `queued-unreadable` - `<name>` is no message / cannot be read, no `.ok`; a file named is a message unless so said) or `by` (forget: `c4` or `sender`) | `{"file", "key", "exit"}`: `file` - `"RenameOk"`, `{"DueAt": t}`, `"Keep"` (no message file changes), `"RemoveQueued"`, or `null` (forget: no message file); `key` - `{"C7": j}`, `{"Drop": k}` or `null`; `exit` - `"Nonzero"` (the command C4's exit code) or `null` (unchanged) |
| `c7` | `j` (the key that signed the request answered `410`), `view` | `{"RetireThenC5": k}`, `{"C5": k}`, `"Nothing"`, `"Failed"` |
| `c4` | `round` (1..8: a round's read; 9: the one read after the eighth round's action, R29), `allowed`, `view` | `"EndZero"`, `{"Retire": k}`, `{"C5": k}`, `{"Nonzero": "read"}` (a failed read, E1), `{"Nonzero": <file name>}` (R12), `{"Nonzero": "rounds"}` (round 9 finds a key, R29) |
| `c4_after` | `step` (`retire`, `forget`, `drop`), `result` (that step's result; `forget`: `Confirmed` or `NotConfirmed`), `k` | `"ReadAgain"`, `{"Drop": k}` (then `drop`), `{"Nonzero": "step"}` |

`on_answer` covers every vector of `answers.json` in the `case` and the `forget` columns of section 7's table, except a
confirmed answer to another kind of request (it means nothing in that column). GitHub's column is `github::after`,
checked by `github.json` (rulings R48-R56, `.collab/votes-b/github.md`; R23 is lifted).
A test reader may classify the named answer with `c3_votes::classify` and check it against `class` first.

## github.json

The two GitHub commands (row C6 and note g of section 5, the third column of section 7's table; rulings R49 and R51 of
`.collab/votes-b/github.md`). Written from those texts by a hand that did not see the code; `tests/github.rs` reads it.
240 `c6` vectors (the whole table of five states, the build's switch, four contexts, the telemetry switch and three
notice levels), 32 `after` (every pair of request and answer that can occur), 23 `turns`.

- `c6`: `state` is `none` (no key file), `active` (an active key that names the run's intake), `active_other_intake`,
  `retiring` (a retiring key file) or `key_unusable` (a key file that holds no key or cannot be read); `build_on`,
  `context` (`run`, `child`, `reviewer_worktree`, `plugin`), `telemetry_on`, `notice_level` (null or an integer).
  `expect`: `make` (state none in an allowed run: make a key, decide again), `go` (send with the active key) or
  `refused:<reason>` with the FIRST reason of R49 that holds: `retiring`, `build_off`, `child`, `reviewer_worktree`,
  `plugin`, `telemetry_off`, `no_notice`, `key_unusable`, `other_intake`.
- `after`: `request` is `link`, `link_status` or `unlink`; `answer` is `confirmed` (a confirmed `200` to `link` or
  `unlink`), `confirmed:pending|confirmed|gone` (to `link_status`), an HTTP status (`410`, `400`, `401`, `403`, `413`,
  `409`, `404`, `429`) or `else` (another status, no answer, a `200` that is not confirmed). `expect`: `turns` (print
  code and address, start the turns), `again` (a poll asked again at the next turn), `retire` (C7 for the signing key,
  the command ends nonzero) or `end:<0|1>:<says>` (the exit code, 1 = nonzero, and one of `confirmed`,
  `already_confirmed`, `gone`, `not_offered`, `try_later`, `refused_for_good`, `not_confirmed`, `unlinked`).
- `turns`: the clock starts at 0 when the confirmed answer to `link` was received. A turn: the clock goes on 5 seconds;
  if it shows 600 or more the command ends `1:timeout` without asking; otherwise it asks, the clock goes on by the
  answer's `latency`, and the answer is handled as `after` says. `expect.asked` counts the questions sent, `expect.end`
  is `0:<says>`, `1:<says>` or `retire`.

## Sources

| id | where | the words |
|---|---|---|
| `§1 allowed` | votes-b.md | **allowed** (a property of one run of `c3`, read once when the run starts) |
| `§1 usable` | votes-b.md | **usable** (a key, for a run): it is the active key and names the intake this run is configured for |
| `§1 hex` | votes-b.md | Hex is lowercase everywhere, on the wire too. |
| `§1 mark` | votes-b.md | **mark**: a member `"arena"` of a ledger entry |
| `§1 case` | votes-b.md | **case**: the eligible replies of one task |
| `§1 evidence` | votes-b.md | "uses" follows every link that any event of those findings ever named, also one that was cut later |
| `§1 stage-1 result` | votes-b.md | status, judged severity and link are replayed from the events; where a finding's stored members say otherwise, the history wins |
| `§1 sent outcome` | votes-b.md | **sent outcome** of a case under a key |
| `§1 snapshot` | votes-b.md | **snapshot** of a case: a pure function of (records, key, rules number) |
| `E1` | votes-b.md | (E1) A key-state read is one step |
| `E2` | votes-b.md | (E2) Replies of a case are taken in the order of (`n`, `consult_id`) |
| `E7` | votes-b.md | (E7) A later `c3 arena` or `--sent` shows only what the files hold |
| `E8` | votes-b.md | (E8) `player_key` of the reply's model, the `model` of section 8, before any player is left out |
| `E9` | votes-b.md | (E9) every player has a name: the token the build's own tables give |
| `E10` | votes-b.md | (E10) When both `<name>` and `<name>.ok` are there, the `.ok` stands |
| `G1` | votes-b.md | **G1 - consent.** |
| `G5` | votes-b.md | **G5 - what is made, and what holds once it is accepted.** |
| `G6` | votes-b.md | **G6 - deletion.** |
| `NP2` | votes-b.md | 2. **A lost key** |
| `NP10` | votes-b.md | 10. **That a queued message is sent, or by when** |
| `§4 notice` | votes-b.md | \| `notice-shown` (exists today) \| level 2: the notice named the votes \| |
| `§4 message row` | votes-b.md | \| `arena-msg/<voter>/<name>` \| one queued case message with its due time; only the due time is ever rewritten (after a refusal or a `429`) \| |
| `§4 ok row` | votes-b.md | the second rename finds no file and is skipped |
| `§4 key write` | votes-b.md | C3 writes a key file as: the seed as 64 lowercase hex digits, a line feed, the intake's address, a line feed. |
| `§4 key read` | votes-b.md | It reads a file as a key when the first line - a byte-order mark and white space at both ends removed - is 64 hex digits in either case, and the second line, trimmed the same way, is not empty |
| `§4 message bytes` | votes-b.md | C3 writes a message file as: the due time in seconds since 1970 as a decimal integer, a line feed, the request body exactly as section 7 writes it, a line feed. |
| `§4 no message` | votes-b.md | or whose name (with `.ok` or without) is not the name of the payload it holds, or whose `key` is not that voter's, is no message |
| `§4 make` | votes-b.md | `make` - if neither key file is there, create `arena.key` with a new key that names the run's intake; it answers with the active key there is afterwards, if any |
| `§4 retire` | votes-b.md | `retire(k)` - if `arena.key` holds k and there is no `arena.key.retiring`, rename it to `arena.key.retiring` |
| `§4 drop` | votes-b.md | `drop(k)` - if `arena.key.retiring` holds k, remove `arena-msg/<k>` and then that file. |
| `§4 no change` | votes-b.md | An operation whose condition does not hold changes nothing. |
| `§4 no lock` | votes-b.md | One that cannot get the lock, or fails at its first file change, changes nothing and says so |
| `§4 state` | votes-b.md | The state is read from the files: `arena.key.retiring` there - retiring, whatever else is there; else `arena.key` there - active; else none. |
| `§4 other voters` | votes-b.md | A folder `arena-msg/<v>` of any voter other than the active key's is removed by whichever sender sees it |
| `§4 prune` | votes-b.md | When C2 writes a snapshot of the case form it may remove, in the same folder, `.ok` files - acknowledged ones only - of case-form snapshots of the same case whose tokens are a strict subset of the new one's |
| `§4 prune not` | votes-b.md | A queued file is never removed that way, and an `over` file takes no part in it. |
| `C0` | votes-b.md | \| C0 \| the sender of an allowed run starts (note h) \| |
| `C1` | votes-b.md | \| C1 \| an allowed run starts a consultation \| |
| `C1e` | votes-b.md | \| C1e \| that consultation ends (state as it is THEN) \| |
| `C2` | votes-b.md | \| C2 \| an allowed run read a task (note f) \| |
| `C3` | votes-b.md | \| C3 \| (from C0) one due message of the active key \| |
| `C4` | votes-b.md | \| C4 \| `c3 arena --forget`, and the FIRST step of `c3 forget-me` |
| `C5` | votes-b.md | \| C5 \| send `forget`, signed with the key read from `arena.key.retiring`, to that key's intake \| |
| `C7` | votes-b.md | \| C7 \| the hub answers `410` to a request that key j signed |
| `note a` | votes-b.md | (a) C4 has no precondition that can fail before `retire` |
| `note b` | votes-b.md | (b) C4 goes round until the files show no key |
| `note d` | votes-b.md | (d) Case messages are sent only from the folder of the active key and only while that key is usable. |
| `note e` | votes-b.md | (e) A file that does not hold a key is "Not promised" 2 |
| `note h` | votes-b.md | (h) A sender starts once at the end of every allowed run of `c3 consult`, of `c3 findings` that wrote a decision, and of `c3 arena` |
| `§7 forms` | votes-b.md | The six payloads, byte for byte |
| `§7 answers` | votes-b.md | What C3 does with an answer - every request, every answer: |
| `§7 exit` | votes-b.md | "Nonzero" in the `forget` column is the exit code of the command C4. A sender (row C0) never changes the exit code of its run |
| `§8 strings` | votes-b.md | A member that is missing or null is the empty string, and "has" means present and not null. |
| `§8 white space` | votes-b.md | (E11) White space is what Unicode calls White_Space |
| `§8 BOM` | votes-b.md | A byte-order mark is not white space; only the first line of a key file drops one. |
| `§8 digest` | votes-b.md | case digest = hex of `SHA-256("c3-arena-case-v1\n" \|\| F(task) F(purpose) F(brief_sha256) F(tree_sha256) |
| `§8 reply` | votes-b.md | - a reply: `F("reply") F(consult_id) F(n) F(reviewer.provider) F(model) |
| `§8 finding` | votes-b.md | - a finding: `F("finding") F(id) F(severity)` |
| `§8 event` | votes-b.md | - an event: `F("event") F(finding id) F(when) F(status) F(by) B(has by_model) |
| `R4` | state.md | **R4 - how an integer is spelled.** |
| `R5` | state.md | **R5 - E9's "that model".** |
| `R6` | state.md | **R6 - small ones.** |
| `R11` | state.md | **R11 - below the files (O1).** |
| `R12` | state.md | **R12 - a key file that holds no key, or cannot be read now (O2).** A failed step for every row; C4 ends nonzero and names the file |
| `R13` | state.md | **R13 - the sender (O3, O4).** |
| `R13 stop` | state.md | it stops at the first no-answer, `503` or `429`; a try-lock, so two senders do not send one folder at once. |
| `R14` | state.md | **R14 - the due time (O5).** Uniform in [now, now + 24 h) from the OS source; a due time more than two days ahead of now (a clock that was set back) counts as due. |
| `R15` | state.md | **R15 - children, reviewer worktrees, the plugin's spelling (O6).** |
| `R16` | state.md | **R16 - no switch for the votes alone (O7).** |
| `R18` | state.md | **R18 - the notice (O9).** Level 2 |
| `R20` | state.md | **R20 - an unexpected JSON type in the canonical text (O11).** A string: trimmed; a non-negative integer: its decimal; anything else (a negative, a fraction, a boolean, null, an array, an object): empty. |
| `R21` | state.md | **R21 - what a replay is (O12).** |
| `R22` | state.md | **R22 - a player's name (O13).** `player_key(token)`; two players of one case whose names coincide make the outcome empty. |
| `R23` | state.md | **R23 - GitHub (C6) is out of the first client (O14).** Lifted by R48 (`github.md`). |
| `R12 exact` | state.md | **R12, made exact.** |
| `R15 exact` | state.md | **R15, made exact.** No fourth condition is added to section 1's `allowed` |
| `R20 exact` | state.md | **R20, made exact.** An integer is a JSON number spelled with digits only whose value is at most 2^64-1: its decimal. |
| `R20 parents` | state.md | A parent that should be an object and is not: its members are absent, each empty. A slot that should be a list and is not: the empty list. |
| `R25` | state.md | **R25 - two readings, one rule.** |
| `R26` | state.md | **R26 - due.** A message is due when its due time is at most now. |
| `R27` | state.md | **R27 - the sender's removals follow C0.** |
| `R28` | state.md | **R28 - after a `410`.** |
| `R29` | state.md | **R29 - C4's end.** |
| `R30` | state.md | **R30 - C2 without a snapshot** changes no file. |
| `R31` | state.md | **R31 - reading a key file.** |
| `R32` | state.md | **R32 - the notice level.** |
| `R33` | state.md | **R33 - what a message file is.** |
| `R34` | state.md | **R34 - one key, one digest (replaces R25 for the case key).** |
| `R35` | state.md | **R35 - a mark on the second line.** |
| `R36` | state.md | **R36 - records stage 1 cannot read.** When stage 1 cannot read a task's `findings.json` the task has no cases |
| `R36 order` | state.md | Replies tied on `n` and `consult_id`, both as stage 1 reads them, stand in the file's order. |
| `R37` | state.md | **R37 - comparing intakes.** Both sides alike: white space at both ends first, then slashes at the end. |
| `R44` | state.md | **R44 - nothing unread is taken for absent or for whole.** A decision on a message file reads one of four slots from its content in the |
| `R44 pair` | state.md | an `.ok` that cannot be read vetoes, while it cannot be read, sending the queued copy and every removal or rewrite of either |
| `R44 no message` | state.md | an `.ok` that is no message has no authority |
| `R44 c2` | state.md | C2 may replace a queued file that is no message unless a message or an unreadable `.ok` stands beside it. |
| `R44 prune` | state.md | `prune` never removes an `.ok` while a |
| `stage 1 n` | crates/c3-core/src/arena.rs at b66f5354cee0 | n: v.get("n").and_then(Value::as_i64).unwrap_or(0), |
| `stage 1 strings` | crates/c3-core/src/arena.rs at b66f5354cee0 | Some(Value::String(s)) => s.trim().to_string(), Some(Value::Number(n)) => n.to_string(), _ => String::new(), |
| `stage 1 case key` | crates/c3-core/src/arena.rs at b66f5354cee0 | pub fn case_key(&self) -> (String, String, String, String, String) { |
| `stage 1 digest` | crates/c3-core/src/arena.rs at b66f5354cee0 | for f in [task, &key.0, &key.1, &key.2, &key.3, &key.4] { |
| `stage 1 display name` | crates/c3/src/arena.rs at b66f5354cee0 | (player_key(model), model_key_name(model)) |
| `stage 1 loader` | crates/c3/src/arena.rs at b66f5354cee0 | "left out: {} does not read as findings ({})", |
| `stage 1 finding ids` | crates/c3-core/src/arena.rs at b66f5354cee0 | .filter_map(Value::as_str) .map(\|s\| s.trim().to_string()) .filter(\|s\| !s.is_empty()) |
| `stage 1 model` | crates/c3-core/src/arena.rs at b66f5354cee0 | pub fn reply_model(v: &Value) -> String { |
| `stage 1 eligible` | crates/c3-core/src/arena.rs at b66f5354cee0 | pub fn eligible(&self) -> bool { |
| `stage 1 find` | crates/c3-core/src/arena.rs at b66f5354cee0 | .find(\|f\| f.id == id) .or_else(\|\| findings.iter().find(\|f\| f.id.eq_ignore_ascii_case(id))) |
| `stage 1 links` | crates/c3-core/src/findings.rs at b66f5354cee0 | pub fn canonical_of<'a>(findings: &'a [Finding], id: &str) -> Option<&'a Finding> { let find = \|id: &str\| { let id = id.trim(); |
