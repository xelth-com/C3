# Task `votes-b` - decisions

## 2026-12-19 - the council on "where does the text stop" (brief 15; replies 16, 17, 19, 20; 18 failed on quota)

Asked after three passes of the acceptor on the text (blocker+major: 15, 10, 11; pass 3 without a counterexample at
the level of the tables). Four of four usable replies choose the same path - gpt-6.3-astra calls it D, "a bounded
revision of B"; GLM-5.4, mistral-large-4 and DeepSeek-Flash call it B with an erratum first. The coordinator
(claude-fable-5-2) is the judge and takes it:

1. **One bounded erratum, then the text is frozen.** Eleven decisions E1..E11 for F14-1..12 (draft 9). The
   acceptor's closure pass reads the erratum, not the whole text again. The text is reopened only for a concrete
   counterexample, for two results it allows where one was meant, or for a changed product decision.
2. **The layer below is code.** A small pure crate that the hub and C3 both use: encoding, decoding and validating
   the six payloads and the answers (own strict parsers, no `serde_json` in it - F17-5), the merge with its limits
   as a parameter (F16-2, F17-4), the hub's rows as a function. Nothing impure and no policy in it: no clock, no
   files, no HTTP; the closed list, the rules number, caps and delays are inputs (F17-2, F19-2).
3. **What only C3 does stays in C3, once**: key files, message files, the predicates over the records. Their
   decisions are pure functions over what was read, with named results (F20-3); real-file-system tests cover the
   two assumptions - a key-state read is one step, a file operation happened or it did not (F19-4).
4. **Sections 7 and 8 stay** - they are what an independent encoder is written from (F17-3). Beside the crate: a
   table "sentence of sections 6-8 -> the test that pins it".
5. **Independent checks stay independent** (F16-1, F19-1, F19-5, F20-1): the vectors are written from the text by a
   script that is not the crate, before the crate; vectors at each limit and one past it (1024/1025 tokens,
   200/201 units, 32/33 players, 32768/32769 bytes); negative parser vectors (a member name twice, U+0085,
   U+FEFF); at least one whole, decided, contested ledger fixture with an independently worked-out payload and its
   empty and ineligible neighbours. The explorer steps through the crate's merge and KEEPS its set-function oracle
   (where F19-5 and F20-1 pull apart, this is the answer to both); the planted rule changes are planted again.
6. **Sharing** (F17-6, F20-4): the hub takes the crate by git at an annotated tag, the real pin is the commit in
   its committed `Cargo.lock`, `--locked` in CI, and its CI runs the crate's tests by name; vectors and the table
   live in the crate's directory. A change that touches canonical bytes is a new prefix and a new rules number.
7. **Stopping rule**: per object (this text, the crate, the hub, the client) one decision pass and one closure
   pass. A finding counts when it is C (a counterexample to sections 1-6 under the two assumptions), D (an open
   decision that touches consent, the hub's storage or fixed bytes) or M (code against a vector, the oracle or a
   frozen sentence). U (unspecified one layer down) becomes a vector, not a sentence. If the crate's closure pass
   repeats a kind: the crate's tested behaviour is frozen as the reference, open M become tracked bugs with failing
   tests, and scope is cut before method is changed again (first candidate: the GitHub confirmation, later).

Open check (GLM's RC1): `cargo tree -e features -i serde_json` in the hub's repository - moot while the crate has
no `serde_json`.

## 2026-12-19 - the closure pass on the erratum (brief 21, reply 22): the text is frozen

gpt-6.3-astra: eight of the eleven decisions closed; HOLD for two C and one D inside the erratum, each with the
sentence to change, and "I would freeze after the three sentence changes, then review the crate". The three are in
the text as she wrote them (F22-1: G5 needs a successful key-state read, a failed read at C2 makes no snapshot;
F22-2: the late-answer rule speaks of message files only, a `410` always goes to C7; F22-3: a run-out attempt is
removed at the voter's next verified request, before the row and the cap). By the stopping rule - one decision
pass, one closure pass - there is no further reading of the text: **`.collab/arena/votes-b.md` is frozen.** The
three sentences are named in the brief of the next object, where a counterexample can still be raised.

Her list "for the vectors" (the start of the crate's test list, with decision 5 above):
- failed queue creation, write beside and rename, followed by regeneration;
- both message names present; a delayed `200`, `403`, `429` and `410`, also with another key active by then;
- tied `n`, players that normalize to one key, resolved aliases, models that are only on a published list;
- expiry at the boundary, a code value issued again after clean-up, an escaped member name twice, U+0085, U+FEFF.

## 2026-12-19 - rulings below the text (class U; each becomes a vector, none a sentence)

The vector corpus was written from the frozen text by a script that is not the crate
(`.collab/votes-b/tools/vectors.py` -> `crates/c3-votes/vectors/`, 386 vectors). Its author left out what the text
does not decide. The coordinator rules on each; the rulings are named to the acceptor in the crate's brief, where
she may class one as D.

- **R1 - an escape that gives no character.** A JSON string with a lone surrogate escape (`\ud800`) has no decoded
  value: the body is not the JSON object the text asks for. The hub answers `400` at the envelope; an answer with
  one is not confirmed. The same for a member name.
- **R2 - the order before the rows, and E3 against E4.** A rate-limit `429` is decided first, before the body is
  read: it changes nothing. Then `413`, `400` (envelope), `401`. From there the request is "of that voter whose
  signature verified": a run-out attempt of that voter is removed now, whatever follows - a payload refused with
  `400`, a `404` of E4, a `403`, a `409`. E4's "changes nothing" is read as exclusion 8 reads it: nothing but that
  removal. (The one ruling that touches what the hub stores; the removal is invisible to every row, since a
  run-out attempt is dead at once.)
- **R3 - the second `now == until`.** The hub's clock is whole seconds; "in time" is `now <= until`, as the text
  says ("run out" is past `until`). At `now == until` a repeated `link` with the same nonce is answered with
  `expires_in: 0`, which C3 does not confirm ("anything else"); `link_status` says `pending`; H6 confirms. One
  second later the attempt has run out.
- **R4 - how an integer is spelled.** In an answer an integer is a JSON number written as in a payload: decimal
  digits, no sign, no fraction, no exponent, no leading zero, value at most 2^64-1; any other spelling is not
  confirmed. `Retry-After` is HTTP's own: after spaces and tabs at both ends are removed, digits only (leading
  zeros allowed), value 0 to 86400; anything else - a sign, a fraction, a date, more than one value - gives 3600.
- **R5 - E9's "that model".** It is the `model` of section 8 (the resolved one first), put in the place of
  `reviewer.model` before the build's tables are asked - what `player_m` does today, and how the acceptor read E9
  in her closure pass. An alias that was resolved has the name of the resolved model. (Client side.)
- **R6 - small ones.** The month of a stored case is the hub clock's month in UTC. "A new code" is new: a candidate
  value is not issued while any stored attempt holds it, the one being replaced included - the hub draws again.
  A cap of 0 is not a configuration the contract speaks of. The `arena` member of an entry is compared with the
  mark after section 8's trimming, byte for byte, no case folding; what an alias is, is `claude::is_alias` of the
  build (both client side, pinned when the client is written).

Known and expected: `ledger-e2-tied-n` fails against today's stage 1 (it sorts by `n` alone) until the client
step adds the tie-break the text promises.

Rulings on what the crate's author marked open (2026-12-19, same class):

- **R7 - a member name twice, how deep.** E11 speaks of the answer's own object: only its member names count. What
  stands inside a member that is ignored is not looked at, beyond the body being JSON at all.
- **R8 - a typed code.** As the text says and no more: case and hyphens (wherever they stand) are disregarded;
  white space is not - a value with white space matches nothing. The page that takes the input may trim it before
  it hands the value over; that is the hub's page, not the rule.
- **R9 - two that change no result.** A rules number above 2^64-1 is refused as malformed (`400` either way). The
  body of a refusal is `{"ok":false,"error":"<a fixed word>"}`; the text fixes none and C3 reads none.
- The crate's author read R6 so: a voter's own run-out value may be issued to it again in the same step, because
  E3 removed that attempt before the row and no stored attempt holds the value. That is the text ("free again once
  no stored attempt holds it"); only an attempt still stored - in time, being replaced - blocks its value.
- R3 stands as ruled, with its cost named: at the one second `now == until` the hub's `200` to a repeated `link`
  says `expires_in: 0`, the client does not confirm it and the command ends nonzero; a second later a new code is
  issued. The alternative readings each contradict a sentence ("past `until`", one meaning of "in time").

## 2026-12-19 - the crate exists (before its decision pass)

- `crates/c3-votes` and the corpus (436 vectors) were written by two workers who did not read each other's work;
  one mismatch at their first meeting (the second a code runs out), decided by the text for the vector.
- The explorer moved to `crates/c3-votes/tests/votes_model.rs` and steps through the crate's `merge`; its oracle
  calls nothing of the crate; no disagreement on any explored state; eleven searches with the same state counts;
  four changes planted into the crate's merge result are found. (Section 10 of the frozen text still names the
  old path; the text is not edited for it.)
- Not done, assessed as feasible: a refinement check of the crate's hub rows against the model's own rows
  ("every step of the crate is one of the model's branches"; about two minutes for all searches). It is named to
  the acceptor as a known limit.
- Brief 23 puts the crate before two cheap readers and then the acceptor (decision pass).

## 2026-12-19 - two cheap readings of the crate (brief 23; replies 24 GLM-5.4, 25 Muse; 26 Grok failed on its plan's balance)

Both ACCEPT: no input found on which the crate and sections 6-7 disagree. What they brought, and what is done:

- **R3 is revised** (GLM, F24-5). The text never says that `until` is the issue time plus 600; it says a code "is
  in time for 600 seconds", has run out "past `until`", and that `expires_in` is "from 1 to 600: seconds left".
  One reading keeps all three: **`until` is the last second in time - the issue second plus 599; in time is
  `now <= until`; the time left is `until - now + 1`**, 600 at the issue and 1 at `until`. The hub then never sends
  a `200` its own client does not confirm. The earlier R3 (`until` = issue + 600, `expires_in: 0` at the boundary)
  is withdrawn; an answer with `expires_in` 0 stays a vector of what C3 does not confirm.
- **The model's free-value rule and the rows** (GLM, F24-2; Muse names the same gap): the explorer's GitHub rows
  freed a value as soon as its attempt had run out; the frozen text frees it "once no stored attempt holds it".
  The model takes the text's rule (a run-out attempt stays stored and holds its value until the voter's next
  verified request or the sweep removes it), and the refinement check of the crate's rows against the model's own
  rows - until now a known limit - is done before the acceptor's pass.
- `free()` in `hub.rs` fails closed (F24-3): a value the index says this voter holds is free only when this very
  step's (E3) removal took it.
- Wording: `SENTENCES.md` lines 42 and 60 (F24-1, F25-1), the doc of `Player::new` (F24-4).
- For the vectors (GLM): `link` of an unknown voter to a hub without the account secret while new voters are full
  is `404`, not `429` (E4 comes before any row); a 20-digit rules number with a leading zero is `400`; a repeated
  `link` at `until - 1`, `until`, `until + 1` answers 2, 1, then a new code with 600.

Done after the two cheap readings (2026-12-19, before the acceptor's pass): the corpus has 444 vectors under the
revised R3; `free()` fails closed; the model's GitHub rows take the text's rule for a code's value (state counts
1,873,238 and 988,805); the crate's rows are compared with the model's own rows on every hub transition, for every
candidate code and at three clock values, with six planted changes found; no disagreement. Brief 27 is the
acceptor's decision pass on the crate (brief 23 was the cheap readings').

## 2026-12-19 - the acceptor's decision pass on the crate (brief 27, reply 28): HOLD for one M

gpt-6.3-astra: C 0, D 0, M 1. All rulings retained (R2, R3 revised, R4 named; R1, R6-R9 agree). The one finding
(F28-1): a repeated `link` with the same nonce at a clock value EARLIER than the issue second gives a `200` with
`expires_in` above 600, which section 7 does not allow and the crate's own reader does not confirm. Valid.

- **R10 - the clock the rows are given.** The rows are functions of the clock value they are given and of nothing
  else about time. The time left that a `link` answers is never above the lifetime: `min(until - now + 1, 600)`;
  the stored `until` is not moved. The hub hands the rows a clock that does not go back while it runs (the largest
  value it has handed out); that is the hub's, named in the hub's brief. What a row answers for an older sample is
  what the function gives, pinned by vectors: after a verified request or the sweep removed a run-out attempt,
  nothing is left for an older sample to revive; H6 removes nothing, so after "no such code" an older sample that
  is in time confirms.

Her line for the vectors: the clock handed across H6, the sweep and a restart, with an older sample after the
expiry was already seen. By the stopping rule the next pass on the crate is the closure pass, on this fix alone.

## 2026-12-19 - the crate is accepted (closure pass, brief 29, reply 30)

gpt-6.3-astra: **ACCEPT - C 0, D 0, M 0.** F28-1 is closed; R10 is retained without a replacement sentence
("neither sentence requires the pure row to remember an earlier observation of expiry"). One minor (F30-1, a
wrong number in a vector's explanation) is corrected. **`crates/c3-votes` is the reference for the layer below the
frozen text.** The passes on this object: decision 0/1/0 (blocker/major/minor), closure 0/0/1 - against 15, 10, 11
blocker+major on the text before the method changed.

What she leaves for the hub's review, in her words: "Durable application, crash recovery and the actual hub clock",
and "the hub must atomically persist voter, case and code-index changes before answering"; the running hub must
supply nondecreasing clock samples; R10 does not promise a durable clock maximum across restarts.

Next object: the hub (xelth.com). Then the client.

## 2026-12-20 - the hub is accepted and deployed; the client starts

The hub (xelth.com, task `arena-hub-b` there): two HOLDs of the acceptor with only true findings, none against the
step logic, the fence or the records - they hit what had been wrapped around it. A council (GLM, Muse, Mistral,
MiniMax; unanimous) and four rulings, which hold for the client as well:

- **H1** the acceptance object is the BEHAVIOUR; tests, fixtures, CI and "what has been shown" are instruments: a
  defect there is fixed or its claim retracted, it is a note and never a HOLD on the object.
- **H2** a gate has no memory (no cache of "already proved").
- **H3** a witness comes from the system under test, not from timers of the caller; a "shown" line says what was
  measured and no more.
- **H4** a fix round changes code or deletes or narrows words and adds no promise; only a counterexample through the
  object's behaviour holds; everything else is a note; a HOLD names its falsifier.

Then: ACCEPT, no counterexample (her third pass, 4 minutes). Deployed 2026-12-20; `POST /T/v2/arena` answers.
The server's forum has NO GitHub sign-in configured, so `/F/arena` says "not available": no account can be confirmed
there yet.

## 2026-12-20 - the client: rulings on what the text leaves open (page `docs/votes-client.md`, its O1..O15)

The page is a draft by a worker from the frozen text: obligations K1.., each with its source and its falsifier, the
shape, the instruments apart. Its list "Open, for a ruling" is ruled here. As before: a ruling becomes a vector or a
test, never a sentence of the text; the acceptor is asked to class any of them as D if she disagrees. Those that
touch consent, storage or deletion are marked **(D - reported to the operator, his to change)**.

- **R11 - below the files (O1).** The votes' files lie in `telemetry_dir()`; `notice-shown` stays where it is today
  (the text's row says "as today"). A key file is owner-only (`0600`, folder `0700` on Unix; the profile's ACL on
  Windows). A file is written beside, synced and renamed; `make` and `retire` check under the lock and then rename.
  The lock is the spool's `FileLock` with a 2 s wait. Randomness from the OS source. Test mode keeps "loopback
  intakes only". The pure functions of the client live in a NEW small crate (`crates/c3-votes-client`: no I/O,
  no clock, no randomness - values come in as arguments; it depends on `c3-votes`, `sha2` and the signature crate,
  and - behind a feature, for the functions that read records - on `c3-core` (stage 1's order and replay are shared,
  R21) and `serde_json`; never on `crates/c3`). `crates/c3-votes/src` stays byte for byte as accepted - only its
  `tests/` and its dev-dependencies may gain the adapter through which the explorer steps the client's rows (the
  adapter needs the rows without the records feature).
- **R12 - a key file that holds no key, or cannot be read now (O2).** A failed step for every row; C4 ends nonzero and
  names the file; the user removes it. No fourth way to change a key file (section 4 allows three). **(D)**
- **R13 - the sender (O3, O4).** IN the process, at the end of the allowed run, after the run's own output - the text
  says "of its run" and "in one line, at once", which a detached process cannot keep. No detached sender, so no switch
  to hand over; `allowed` is the one read at the run's start. Bounds: connect 3 s, 8 s a request, 10 s for the whole
  sender; it stops at the first no-answer, `503` or `429`; a try-lock, so two senders do not send one folder at once.
  What it did not reach stays queued - to the hub a sender that stopped looks like one that died (model search 1,
  "Not promised" 10). **(D: consent - nothing is sent by a process the run did not show)**
- **R14 - the due time (O5).** Uniform in [now, now + 24 h) from the OS source; a due time more than two days ahead
  of now (a clock that was set back) counts as due.
- **R15 - children, reviewer worktrees, the plugin's spelling (O6).** Not allowed there: no key, mark, snapshot or
  sender in a child run (`C3_CHILD`), in a reviewer's worktree or under the plugin's own spelling. **(D)**
- **R16 - no switch for the votes alone (O7).** The telemetry switch is the switch (the operator, 2026-12-15:
  telemetry off = no collected ratings either; on by default, never opt-in). **(D)**
- **R17 - panels (O8).** C1/C1e per member; C2 and the sender once, at the end of the panel's `c3 consult`.
- **R18 - the notice (O9).** Level 2, with a NEW text - as the text's row says ("level 2: the notice named the
  votes"). No released build ever wrote `2`: 0.2.24 writes `1` while the votes are off and `switched_on()` was
  `cfg!(test)`. The text names the mark in ledger files that may be committed (P4), what the hub learns (P3,
  "Not promised" 6) and the deletion (P5). **(D)**
- **R19 - the rules number (O10).** `RULES = 1`. A test pins a digest of the build's closed lists and of stage 1's
  counting to `RULES`; a change fails until `RULES` and the hub's accepted list move. (An instrument.)
- **R20 - an unexpected JSON type in the canonical text (O11).** A string: trimmed; a non-negative integer: its
  decimal; anything else (a negative, a fraction, a boolean, null, an array, an object): empty. Vectors.
- **R21 - what a replay is (O12).** What C3's own finding mutators do - status, `--severity` (`none` takes a judgment
  back), a rejection that drops the judged severity, `same_as` set and cut - as ONE function that stage 1 and the
  votes share. Vectors: stored members against the history, a link cut later.
- **R22 - a player's name (O13).** `player_key(token)`; two players of one case whose names coincide make the
  outcome empty. Vector.
- **R23 - GitHub (C6) is out of the first client (O14).** The two flags are absent; row C6, note g and "Not
  promised" 12 have no code. The council named it the first cut, and the server cannot show it (no sign-in). The
  votes are then all "without GitHub" until a later release. **(D: scope - reported)**
- **R24 - the sentences (O15).** Written from the tables after this page is read; the server's nightly export keeps
  what a deletion removed for up to 14 days - said in `c3 forget-me`'s result, `c3 arena --forget`'s result and
  the README, unless the operator takes the arena out of the export. **(D)**

Order from here (as for the crate): the page aligned with R11..R24 and read by two cheap readers; vectors for
R20..R22 and the key-file bytes from the generator, by a worker who does not read the client's code; the pure crate
by another who does not read the generator; their first meeting; then the edge in `crates/c3`, the old module
deleted; the explorer steps the client's rows; one decision pass and one closure pass of the acceptor, the object
and its instruments named in the FIRST brief.

## 2026-12-20 - the vectors' author asked; rulings R25..R33 and three made exact

The author of the client's vectors (`crates/c3-votes-client/vectors/`: `ledger2.json` 44, `keyfile.json` 26,
`rows.json` 438; script `.collab/votes-b/tools/vectors_client.py`) left out fifteen expectations the text and
R11..R24 do not determine, and named five places where a ruling rubs against the text. Ruled, by KIND where one
rule serves several:

- **R12, made exact.** "Not promised" 2 holds for a file that holds no key: what its key sent stays at the hub.
  C4 ends nonzero because a key file is left (note b) and names it. With `arena.key.retiring` holding k and
  `arena.key` holding no key the read is `Retiring(k)` (section 4 reads retiring first) and `drop(k)` acts as
  usual; the read after it meets the file that holds no key.
- **R15, made exact.** No fourth condition is added to section 1's `allowed`: in a child run, a reviewer's
  worktree and under the plugin's spelling "this build has the votes on" - its first condition - is false.
- **R20, made exact.** An integer is a JSON number spelled with digits only whose value is at most 2^64-1: its
  decimal. `3.0`, `1e2`, `-0`, a larger one, a negative, a fraction: empty (section 8's "decimal without sign or
  leading zeros" says how an integer is written and gives no text to the others). A parent that should be an
  object and is not: its members are absent, each empty. A slot that should be a list and is not: the empty list.
- **R25 - two readings, one rule.** Which records belong together - whether a reply is eligible, the grouping into
  cases, the order (`n` as stage 1 holds it, then `consult_id`), which reply a finding id names, the links - is as
  STAGE 1 reads the records. The text that is digested is section 8's text of the RAW value, by R20. Where the two
  read one member differently, each keeps its own reading.
- **R26 - due.** A message is due when its due time is at most now.
- **R27 - the sender's removals follow C0.** The folders of other voters are removed only by a sender whose read is
  none, or active and usable. With a retiring key, or an active key that is not usable, it removes nothing (C0's
  "nothing"; section 4's "whichever sender sees it" is such a sender).
- **R28 - after a `410`.** The sender does C7 for the signing key (retire, then C5) and sends no further case
  message in that run (G6).
- **R29 - C4's end.** At most eight rounds of read-and-act; after the last action one more read: no key file -
  zero; anything else - nonzero.
- **R30 - C2 without a snapshot** changes no file. A queued `<name>` beside `<name>.ok` is the sender's to remove
  (E10).
- **R31 - reading a key file.** The file is UTF-8 text or it holds no key. One byte-order mark is removed, only at
  the very start of the file; then white space at both ends of each of the two lines; then `usable` judges the
  intake as it then stands. White space before the mark, a second mark, a second line that is not UTF-8: no key.
- **R32 - the notice level.** A marker that says 2 or more is "on record"; anything else, or unreadable, is not.
- **R33 - what a message file is.** The due time is decimal digits without sign or leading zeros (R4's spelling);
  the body's payload is a case-form or an `over`-form message; anything else "does not read so" and a sender
  removes it. A signature is not checked locally: a file with a bad one is the hub's to refuse (`401`, due in a
  day).

Left as they are, known to rub and to be named to the acceptor: R13 against C0's "C3 for every due message" (a
sender that stopped is one that died, "Not promised" 10), R23 against row C6's "refused, with the reason" (the
flags do not exist in this client).

## 2026-12-20 - the first meeting of the client's code and its vectors; rulings R34..R37

The pure crate (`crates/c3-votes-client`, by a worker who did not read the vectors or their script until his code
passed the accepted corpus) met the new vectors: `keyfile.json` 29, `rows.json` 463, `ledger2.json` 68. Three
misreadings in the code, each against a sentence, corrected there (a key file that cannot be read is `NoKey(file)`,
R12; the reason of C4's last read is kept, R12; a player's name reads only the entry's `reviewer`, E9). Two
vectors were wrong and are corrected there (stage 1's display name drops the reasoning level; it is never sent).
One place was left open in the code and five in the vectors:

- **R34 - one key, one digest (replaces R25 for the case key).** The case digest is `content_digest` of the key by
  which STAGE 1 grouped the case - section 8 names that very function ("the function `content_digest` of today").
  So one case has one digest and two cases have two, whatever type a member has. R20's reading of raw values is
  for the replies', findings' and events' texts only. (C3 writes strings there; this concerns records written by
  hand or by another build.)
- **R35 - a mark on the second line.** "Only the first line of a key file drops one" (section 8): a byte-order mark
  on line 2 is part of the intake, and the file holds a key. `usable` then finds another intake.
- **R36 - records stage 1 cannot read.** When stage 1 cannot read a task's `findings.json` the task has no cases: C2
  makes no snapshot of it in that run and says so once. Replies tied on `n` and `consult_id`, both as stage 1
  reads them, stand in the file's order.
- **R37 - comparing intakes.** Both sides alike: white space at both ends first, then slashes at the end.
- **R38 - a link no event names (the local table only).** Measured 2026-12-20 over this machine's own records (278
  tasks, 11,421 findings): status and judged severity replay to the stored members everywhere; 76 findings (38 without
  the copies in worktrees) store a `same_as` that no event names - builds before 0.2.24 wrote links without an
  event; 15 contested groups of C3's own records use one. No two replies of a task share an `n`. The votes read the
  history alone, as section 1 says (only what is in a token may move an outcome). Every such case here is older than
  any mark; a newer, marked reply can still reach such a finding through a link event, and then the table counts the
  old link and the vote does not (F32-1). The local table of `c3 arena` keeps counting such a link as before: before stage 1 reads
  them, its loader gives a finding whose history names no link at all its stored one as a last event, in memory.
  The ONE replay of R21 stays as it is.

**The first meeting is closed (2026-12-20).** Code and vectors agree: 14 accepted and 73 own cases, 31 key files, 467
rows. Of the disagreements three were misreadings in the code, two slips in the vectors and one a defect of the test;
R34-R37 ruled what the text left open, R38 came from this machine's own records. Next: two cheap readings (brief 31), the model's
comparison with the client's rows, the edge.

**The model steps the client's rows (2026-12-20).** `crates/c3-votes/tests/votes_model/client.rs`: on every client transition
of all eleven searches the crate's row must give what the model's own rule gives (invariants CLIENT, GH-CLIENT). No
disagreement; states and transitions per search unchanged; 44 named results, each reached and asserted; 19 planted
spoils, each found. Not compared, and covered by `rows.json` or owed by the edge's tests: failed reads (E1, R12),
`<name>` beside `<name>.ok` (E10), `prune`, due times, the try-lock, the sender's stops (R13), C4's ninth round (R29).
CI ran neither `c3-votes` nor `c3-votes-client`: a job `votes` now lints and tests both and runs the searches.

**Reading of brief 31, Muse (n=20): HOLD on two sentences of the page, no counterexample.** F33-1 (K11 did not name the
exception R38) and F33-2 (K10 did not say that the rules number stands for the build's tables, R19): both true, both
answered by narrowing the sentence.

**Reading of brief 31, GLM (n=19): ACCEPT, no counterexample.** F32-1 (K11, as F33-1; and R38 said more than its count shows),
F32-2 (K5 without R27, K9 without E10's pair, K13 without R28), F32-3 (a mark missed at the end of a run is missed for good) and
F32-4 (two stale ranges, `Refused`, K21's falsifier): all true, all in the words, the code follows the text. Answered by
narrowing; no code changed. GLM would class R15 as D and keep it: it stays a named rub in the acceptance brief.
**The pure crate is done; the object of the next readings is the edge.**

**The edge is built (2026-12-20), and what it left open is ruled.** The worker's report: every K has a test, the old module is gone.
- **R39 - `c3 consult --detach`.** Its background is the run its starter asked for: the starter's `--telemetry` and what the
  starter was allowed (as a panel member, R17; so the run that shows the notice makes no vote, not even in its background). Found
  on the way: since 2026-09-28 the background always ran with telemetry OFF, whatever the switch said (`detach.rs` wrote
  `Some(false)`), so no `--detach` run ever sent its event either. It is fixed for both.
- **`c3 forget-me` without a reference** deletes the votes when a key is here and says that events and complaints are
  untouched; without a key it refuses as before. `c3 telemetry --forget` leaves the votes alone and names `c3 arena --forget`.
- **A crash while a key is made** can leave `.arena.key.<id>.tmp` with a seed nothing was ever signed with. A note, nothing depends on it.
- **Stage 1's counting** is pinned by a digest over the corpus of 87 tasks, the closed lists by `Tables::digest()` with the four
  Mistral names of 2026-12-17; `RULES` stays 1, because no vote was sent before.

**The client, Astra's decision pass (brief 38, handoff 39, 2026-12-20, effort max): HOLD, 16 C and a note; all true.** Seven were in
the behaviour (F39-1..7), nine in what is said (F39-8..16). Answered in one round; each test of the behaviour was seen to fail on the
old code. Two rulings:
- **R40 - what did not come whole.** An answer of the hub longer than 64 KiB, or cut off, is its status without a body: a `200` of
  that kind confirms nothing. A key file longer than 1 MiB is one that cannot be read (R12), whatever it begins with. A message file that long is no
  message and goes (K5).
- **R41 - a typed reference.** `c3 forget-me --public-ref <x>` with an `<x>` that is no reference is a usage error: the command does
  not run, C4 included. A stored line that is none is no reference and stops nothing.
- **R42 - the names of rules 1 are those of the first release that sends.** The closed lists grew twice before it (Mistral 5, Gemini
  Helium), each time with a new digest and the same number. Only one build ever sent votes before: the live turn of 2026-12-20, five
  messages of one voter, deleted at the hub the same day with `c3 arena --forget` (confirmed). From the release on, a new name needs the
  three steps the pin in `votes/names.rs` gives.

**Readings of these answers (task `votes-b-delta`, 2026-12-20):** MiniMax-M4 HOLD (F06-1..6: three answered, one refuted by the library's
source, two left), GLM-5.4 ACCEPT (F08-1..8: all answered, the cap of `c3_work`'s wait as debt), Muse contributor ACCEPT (F09-1:
answered). Two of GLM's findings were faults of my own answers: the length bound of F39-3 had reached the message files, and the line
about a retry was untrue for the record that F06-3 had made harmless.
Muse contributor and Mistral 5 Flash then read the answers to GLM and Muse: both ACCEPT (F11-1..2, F12-1..3). What C3 says about a
recorded deletion now comes from one function, `retry_words`, for every state of the record.

**The client, Astra's closure pass (brief 40, handoff 41, 2026-12-20, effort max): HOLD, 11 C and a note; all true.** F39-1 was still open
for an answer sent in chunks, the other sixteen are closed. Eight of the eleven were in my answers, two in the older deletion of events.
Answered by kind, not one by one; every test of the behaviour was seen to fail on the old code:
- **What confirms a deletion** (F41-1, 3, 4). One function, `telemetry/answer.rs` `whole_body`, reads the answers of `/v2/arena` and of the
  instance's DELETE: a body counts when it is as long as its `Content-Length` says. Without one it is a status without a body (R40, made
  exact); the hub's answers carry one. The DELETE follows no redirect and takes only `"ok": true`.
- **A record that cannot be read is not one that is gone** (F41-2, 11). One reader, `read_record`, tells the three cases apart.
- **What is displayed names what the files hold** (F41-8, 9, 11), not what another run will do: those predictions are deleted.
- **What was typed is judged as typed** (F41-5): a blank `--public-ref` is a usage error, for `c3 telemetry --forget` too.
- **The run says what the hub answered** (F41-6), also about a message whose file is gone; a wait for a lock ends at its end (F41-7).
- **A refused intake starts no sender** (F41-10). The environment is read without a panic at a value that is no text (F41-12).

**Readings of these answers (task `votes-b-delta`, n=9..11):** GLM-5.4 ACCEPT, Muse contributor and MiniMax-M4 HOLD, fifteen findings, eight
different ones: one refuted (F16-2), the others answered. All three saw that a chunked answer which also names a length still counted as
whole: a body sent in chunks never counts now. `c3 complain` was the last request that followed a redirect. Three sentences lost a promise.
Looked for afterwards, the kind of F41-2 (a failed read taken for absence) once more: `c3 forget-me` took an unreadable `refs.ndjson` for
"no reference is stored", and with `--local` removed it.

**Second acceptor, Gemini Neon (n=27, handoff 44, brief 42, whole client read): ACCEPT, 0 C, three notes**, all true, answered. Gemini Helium,
its first live run, read the same change (`votes-b-delta` n=12): HOLD, nine findings, two of them Neon's; eight answered, one left (a pause
of zero length). Its main one is the kind of F41-1 in the sender of the telemetry events, outside the votes: a cut "yes" emptied the spool.
Every "yes" to it is read by `whole_body` now.

**Readings of these answers (`votes-b-delta` n=13, 14, brief 18):** GLM-5.4 ACCEPT, Mistral 5 Flash HOLD, twelve findings, nine different
ones, all true; eight answered, one is debt (an unreadable forgetting marker). None is in the votes' own files but one on words. A refusal
(`400`) removed an event on a cut answer, too: every answer of the intake is read by `whole_body` now. An event made while the salt could not
be read went out under a name that no deletion could reach: events and complaints name the instance with one function now.

**Readings of these answers (`votes-b-delta` n=15, 16, brief 21):** Muse contributor and DeepSeek-Flash ACCEPT, ten notes, six different:
three answered (one line of `--status` instead of two, a reason of its own for an answer that is not known to be whole, a stale link), three
left with their reason (a whole `400` that is no JSON drops its event as the plugin does; a test-only function; a missing system reason).

**The client, Astra's third pass (brief 45, handoff 47, 2026-12-20, effort max): HOLD, 7 blockers, 1 major, 1 note; all
true.** (A first try, handoff 46, stopped at the quota guard before it wrote anything.) The three passes: 16, 11, 8 contract
findings - falling, not converging. By the agreed rule no fourth patch round: a council (`.collab/votes-b-council/`,
brief 01) on five classes - decided before the lock (F47-1, -7, -8), unreadable taken for absent (F47-5), the K15 report
(F47-2, -3, -9), words beyond what was seen (F47-6, -7, -9), E10 before pruning (F47-4).

**The council on the client (2026-12-20, `.collab/votes-b-council/`, brief 01, answers 02-07):** GLM-5.4, Muse contributor,
MiniMax-M4, DeepSeek-Flash, Mistral 5 Flash (effort max) and Gemini Carbon; Grok's plan was out of credit, and the panel then
stopped before MiMo. Unanimous: no lock over a whole command (§4, K3, K12, K13, R13). The classes were resorted (F47-2 is C,
F47-7 is D, B and E are one class) and twelve more instances found, three by Carbon alone. The decision - R43 one hold for a
decision and its act, R44 nothing unread taken for absent, R45 a clause for every answer, R46 words of what was received, done
and read, R47 the scope - is `handoffs/48-claude-council-decision.md`, for the acceptor's decision pass before any code.

## 2026-12-20 - the decision pass on the council's rules (brief 48, handoff 49): HOLD on four words; the erratum

Astra (effort max) found four faults in the rules' words, all true (F49-1..4): too wide a lock sentence, an `.ok` that is no message given
authority, "nothing is changed" read command-wide, and the scope cut through `forget-me`. This erratum is the one the stopping rule allows;
R43-R47 below are FROZEN. The closure pass reads the code against them and reads nothing else of the rules again.

- **R43 - a decision and its act share one hold.** Every act on a message or key file, and every removal of a telemetry file, is decided
  from reads taken in the same hold of the lock it acts under. `arena.key.lock` is never held across a request or a prompt (§4);
  `arena-send.lock` is held for the whole sender, its requests included (R13, K13); the telemetry deletion keeps holding its flush and spool
  locks across its DELETE (F09-2); no lock is held across a prompt. A read taken before a hold, a request or a prompt shapes a question or a
  line, never an act. What the user approved - the operation (asking the intake with a reference; local only; finishing a recorded
  cleanup), the instance, the reference, the record's `since` - travels to every locked part that acts on it, across C4. When what is read
  there does not allow exactly that, the refused operation changes none of its own files (deletion record, salt, spool, references) and
  the command ends nonzero; what C4 did before stands and is said (K16). Code shape (a)-(d) of brief 48.
- **R44 - nothing unread is taken for absent or for whole.** A decision on a message file reads one of four slots from its content in the
  hold: absent, unreadable, no message, message. The pair, by name: an `.ok` that is a message acknowledges (E10: the queued copy goes,
  unsent); an `.ok` that cannot be read vetoes, while it cannot be read, sending the queued copy and every removal or rewrite of either
  file; an `.ok` that is no message has no authority - it is removed as no message (K5) and the queued copy is handled as if alone. C2 may
  replace a queued file that is no message unless a message or an unreadable `.ok` stands beside it. `prune` never removes an `.ok` while a
  file named `<name>` is listed in any state. A deletion record that cannot be read or parsed is unreadable, never absent: the deletion is
  refused, nothing is written over it and nothing removed.
- **R45 - every answer has its clause** (as in brief 48).
- **R46 - a line says what this run received, did and read** (as in brief 48).
- **R47 - scope.** The object is K1-K23 and what `forget-me` owes by brief 38: its question, the operation it approved, what it says.
  A counterexample reached through `forget-me` counts (F47-1, F47-6, F02-4, F02-8 and F07-2 there). Only the standalone
  `c3 telemetry --forget` (F47-8) is outside the count; it shares the fix and its tests.
- **The operator's decision (2026-12-20, consent; F02-10):** an approved remote deletion that meets an interrupted local-only cleanup of the
  same instance sends the DELETE with the approved reference first, then finishes the cleanup once the intake confirmed it (until then the
  record is the pending deletion). If the cleanup names another instance than the one approved, the deletion is refused (R43).

**The code of R43-R47 (2026-12-21).** Every instance of brief 48 has a test that failed on b57d70b and passes now (one, F04-6, passed
before). A pure slot of four values and the pair by name in `c3-votes-client`; C0 in one hold; C2 on a read in its hold; a clause per
answer; an approved deletion carried as a value across C4 and checked under the locks; narrowed words. The model's adapter checks failed
key reads, the R44 and E10 file states and prune on every step (single-step checks, not sequences); eleven new planted spoils are found.
Known limit: the vectors' generator was extended by the same hand that wrote the code, so for R44 the vectors are not independent; the
model's adapter is the independent witness there.

## 2026-12-21 - the closure pass on R43-R47 (brief 50, handoff 51): HOLD; the second council

Astra (effort max): nine blockers, two majors, six notes, all true. By kind over her four passes on the code: the sender and its files 5, 2,
2, 1; the report loses an answer 0, 1, 2, 1; deleting 2, 4, 2, 4; words 9, 4, 2, 5. No patch round. The operator chose the council
(2026-12-21): `.collab/votes-b-council/handoffs/09-claude-council-2.md`.

**The second council (six members, 2026-12-21):** one cause, named by all - the deletion has no decision over its whole state, the sentences are
tied to no read. Fourteen new counterexamples, two of them seen by more than one member. The decision D1-D5 (a pure table for the deletion, the
approval compared whole, a closed set of lines, the evidence and the acceptor's three closed questions, the boundary) is
`.collab/votes-b-council/handoffs/15-claude-council-2-decision.md`; D5 and the time (0.2.25 or 0.2.26) are the operator's.

**The operator's decision (2026-12-21, on D5 and the time):** D5 is accepted - files edited, renamed or put back by hand in the telemetry folder,
and the displays that read without a lock, do not hold a release; they are named under "Not promised". D1-D4 go into 0.2.25.

**The deletion's page (2026-12-21):** `.collab/votes-b/deletion.md`, draft 4, with its model `tools/deletion_model.py`. The search showed two dead ends
(a DELETE whose answer was lost; a dead reference), closed by the way out. Read by GLM-5.4 and Muse (`votes-b-table`, 24 findings: 20 true, 3 wontfix, 1
rejected). Next: the acceptor's decision pass (brief 52), then the page is frozen.

**The page is FROZEN (2026-12-21 05:35):** Astra's decision pass (handoff 53, ADVISE: "an erratum before freezing", 14 findings, all true) and its one
erratum: every known reference is tried in the order record, typed, stored, and none is dropped before the intake said it does not know it. The vectors
`crates/c3/tests/deletion_table.json` are made from the model. The code is written from the page by another hand; a gap in the page gets a numbered
ruling at its end.

**The code from the page (2026-12-21 06:45):** written by a worker from the frozen page alone, read by me against it. Three rulings after the freeze (T1-T3 at the
page's end); besides T3 I corrected one false line the page does not name (a flush and an event said "pending at the intake" of a record that cannot be read) and
README, CHANGELOG, `docs/votes-client.md`. Next: two readings (`votes-b-table`, brief 07), a live turn, then one closure pass with the three closed questions.

**Two readings of that code (2026-12-21 07:21):** Muse ACCEPT without a finding, GLM-5.4 HOLD on one minor and three notes, no property broken, all true
(`votes-b-table` F08-1 to F08-4): rulings T4-T6, one more file in the cleanup's list, four lines. Live turn `live8` on 547d246 green. Next: the closure pass,
brief 54.

**The closure pass on that code (2026-12-21 08:11, brief 54, handoff 55): HOLD.** The table itself held: no missing decision, all 4576 rows matched by an
independent transcription. Nine findings, all true: three at steps around the table (the flush's own fold beside a record, a cut write's copy, a
machine's name that cannot be read), six sentences that said more than the run knew. Answered by kind, not one by one: rulings T7-T11, one source for the
words about a record and a marker, one write that cleans up after itself, a machine name that can fail. While tracing F55-3 I found that the detached
sender on Windows got no machine name, named another instance and so could finish no cleanup: its environment list now has both names. Next: two readings
of this delta, a live turn, Astra's delta confirmation and Fable's pass. If those bring as many findings again: the council, no further round.

**R42 used a third time (2026-12-22):** `claude-opus-5-6` and `claude-sonnet-5-6` joined the closed lists before the first release that sends; `RULES` stays 1,
the digest of the lists is pinned anew.

**Two readings of that delta (2026-12-22 10:20, `votes-b-table`, brief 10, handoffs 11 and 12):** GLM-5.4 and Mistral 5 Flash, both HOLD with one major and
two minor findings, the same three: the closed lists under `RULES` 1 (rejected: R42, 0.2.25 is not released and no tag exists; the brief had not said so);
a flush that ended before its look at the record still folded (true: the question is asked now where the fold is made, the flag is gone); an unread lock
record of the sender was said as "pid 0" (true: a state of its own). GLM's note on "c3 forget-me goes on with it" beside another instance's salt: true,
the line names the command and foretells nothing.

**The two acceptors on e75c189 (2026-12-22, brief 56):** **Fable ACCEPT** (`votes-b-fable`, handoff 02, five notes), **Astra HOLD** (handoff 57: two blockers, two
majors, one minor, all true; nine before, five now). She calls her nine reproductions closed; the five lie beside three of the answers: a marker whose look-up fails
other than with "not found", a machine name that is no text, the copy of a cut write of the last flush's record, a deletion said to have begun, a rename that takes
effect and reports an error. Two are Fable's notes, too (F02-4, F02-5). Answered by kind, with Fable's F02-1 to F02-3; T8 to T11 made exact. Her week stands at 97 %
until 2026-12-26, so her next look needs the operator's saved reset or his word.

**The operator's decision (2026-12-22, about 11:30):** the release does not wait for Astra (her week is used up until 2026-12-26). Fable, who accepted e75c189, is the
acceptor of the last change (4f9728e). Astra's look (brief 58) is owed after her reset, on the released state; what she finds goes into the next release.

**ACCEPTED (2026-12-22 12:03):** Fable on 4f9728e (`votes-b-fable` handoff 03: ACCEPT, one minor finding older than the change, six notes, all debt); Muse and Mistral 5 Flash
ACCEPT (`votes-b-table` handoffs 14, 15). CI 51033441319 green on all four jobs. Live turn green (six votes confirmed and deleted, three events). Released as 0.2.25.
