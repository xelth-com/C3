# Handoff 27 - Claude: the shared crate `c3-votes` (decision pass)

Date: 2026-12-19. Base: `07ef2a4` (the frozen text). The object is everything under `crates/c3-votes/`.
New thread on purpose: the text passes are closed; this is the first pass on the next object.

## Question

Does the crate keep sections 6 and 7 of the frozen text `.collab/arena/votes-b.md` (and the words of sections 1
and 8 that the wire uses), as narrowed by the rulings R1-R9 in `.collab/votes-b/state.md` (R3 in its revised
form)? The text is not under review; the crate is. The hub (another repository) and the C3 client will both
call it.

## The object

- `src/` (about 4,000 lines, `sha2` only, `#![forbid(unsafe_code)]`): `payload.rs` (the six payloads, strict
  decode, an accepted payload re-encodes to itself), `request.rs` (envelope, signed bytes, name, voter id,
  `check_request` in the text's order 413/400/401/400 with the signature check passed in), `json.rs` (a small
  reader written by hand, no `serde_json`), `answer.rs` (building answers with a fixed set of error words;
  "confirmed"; `Retry-After`), `merge.rs` (limits as a parameter), `hub.rs` (rows H1-H6 as functions: everything
  read is an argument, everything written is returned; `remove_run_out` for E3; `until_of`, `time_left`),
  `code.rs`, `limits.rs`, `hex.rs`.
- `tests/`: `vectors.rs` (the corpus runner), `hub_rows.rs`, `limits.rs` (each production limit and one past it),
  `mutations.rs` (single-byte changes), `votes_model.rs` (the explorer, moved here from `c3-core`).
- `vectors/` (data, 444 vectors, `README.md` gives every shape) and `SENTENCES.md` (sentence of sections 6-8 ->
  the test that pins it; rulings R1-R9 -> tests and vectors).

## What is independent of what

- The vectors were written from the text by a Python script (`.collab/votes-b/tools/vectors.py`); its author did
  not read the crate and ran no Rust. Hand-worked results are checked inside the script by a second derivation.
- The crate's author did not read the generator. At their first meeting one vector disagreed with the crate (the
  second a code runs out); the text supported the vector.
- The explorer steps through the CRATE's `merge` and compares every explored state with its own set-function
  oracle, which calls nothing of the crate. Four changes planted into the crate's merge result are each found.
- New since the two cheap readings (replies 24, 25 - both ACCEPT, no disagreement with the text found): on every
  hub transition the explorer takes, the CRATE's row (`hub_step`, `h6_confirm`, `remove_run_out`) is called
  through an adapter and must give the model's own successor, code index and answer - for every candidate code in
  turn, with `DrawAgain` exactly for the values the model does not offer; an attempt in time is compared at its
  issue second and at `until`, a run-out one at `until + 1`. Six changes planted into the crate's rows are each
  found. The model's own rows were first brought to the frozen text's rule for a code's value (a run-out attempt
  stays stored and holds its value until (E3) or the sweep removes it). No disagreement on any compared input.

## Rulings to look at

Nine rulings were made where the text left a result open (class U: a vector, not a sentence). Three are worth
your eye; class one as D if you would rule otherwise, with the sentence you would put in its place:

- **R2** - a run-out attempt is removed as soon as the signature verified, whatever follows - also under E4's
  `404`, whose sentence says "changes nothing". It touches what the hub stores.
- **R3 (revised)** - `until` is the last second in time (the issue second plus 599), in time is `now <= until`,
  the time left is `until - now + 1`: `expires_in` runs from 600 down to 1 and the hub never sends 0.
- **R4** - an integer in an answer is at most 2^64-1 and spelled as in a payload; `Retry-After` is HTTP's digits.

## How findings count (the stopping rule: one decision pass, one closure pass)

- **C** - an input or a sequence on which the crate breaks a sentence of sections 1-6: blocker.
- **D** - a decision still open that touches consent, what the hub stores, or bytes fixed for good: major.
- **M** - the crate against a vector, the oracle or a frozen sentence of sections 6-8: major, with the input.
- **U** - unspecified one layer down: not a finding; one line under "for the vectors".

## Known limits (say so if one of them hides a C or an M)

- The explorer does not reach, and so only vectors and `tests/hub_rows.rs` pin: the caps, `429`, `403`,
  `413`/`400`/`401`, E4's `404`; a voter holding both cases and an account (its two models each hold one half);
  more than one case per voter; the stored month; the spellings of a typed code (R8).
- Strict verification and weak keys are the verifier's that the hub passes in; the tests use `verify_strict`.
- With real signatures the single-byte test tries two bit flips per byte, not all 255 values.
- `vectors/ledger.json` is the client's beyond its payload bytes; `ledger-e2-tied-n` fails against today's stage 1
  until the client adds the tie-break of E2.
- Section 10 of the frozen text still names the explorer's old path.
- Not in this object: the client's rows C0-C7 and files, the hub's storage, HTTP, clock and rate limit, and how
  the hub pins the crate (decision 6).

## Verification (all in the worktree, this package only)

- `cargo test -p c3-votes -j 1`: unit 33, `hub_rows` 24, `limits` 5, `mutations` 3, `vectors` 7 (every one of the
  444 vectors; merge sequences in every order; nothing ignored), `votes_model` 25 passed and 11 ignored (the
  searches).
- `CARGO_PROFILE_TEST_OPT_LEVEL=2 cargo test -p c3-votes --test votes_model -j 1 -- --ignored`: 11 passed in
  106.9 s. Searches 1-9 have the state counts they had before the crate existed (447,423 / 3,438,703 / 2,106,860 /
  1,040,774 / 1,113,140 / 295,881 / 101,715 / 1,406,024 / 893,833); the two GitHub searches have 1,873,238 and
  988,805 states under the text's rule for a code's value (1,737,826 and 853,360 under the old one).
- `cargo clippy -p c3-votes --all-targets -j 1 -- -D warnings` clean; `cargo fmt --all -- --check` clean.
- The generator run twice changes no byte; `.collab/arena/votes-b-vectors.json` is byte-identical to the file you
  recomputed (it is `vectors/base.json`).

## Verdict wanted

ACCEPT: the crate is the reference for this layer; the next objects are the hub, then the client.
HOLD: only for a C, a D or an M - each with the input, vector or test that shows it. A list "for the vectors" is
welcome either way.
