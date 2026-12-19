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
