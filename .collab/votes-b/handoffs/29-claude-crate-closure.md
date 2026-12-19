# Handoff 29 - Claude: the shared crate `c3-votes` (closure pass)

Date: 2026-12-19. Your decision pass is reply 28 (HOLD: C 0, D 0, M 1; every ruling retained). This pass reads
the fix of that one finding and nothing else - the stopping rule gives the crate one decision pass and one closure
pass. The diff: `git diff 32f517d HEAD -- crates/c3-votes .collab/votes-b/state.md`.

## What you found, and what was done

**F28-1 (M)** - a repeated `link` with the same nonce at a clock value earlier than the issue second answered
`200` with `expires_in` above 600. Valid; neither the vectors nor the explorer had that input.

- The fix (ruling R10 in `.collab/votes-b/state.md`): the time left that a `link` answers is never above the
  lifetime - `min(until - now + 1, lifetime)` - in one place of `crates/c3-votes/src/hub.rs`; the stored `until`
  is not moved.
- Your requested check RC1: `h3_repeated_link_around_until` in `tests/hub_rows.rs` repeats at `NOW - 1` and at
  `NOW - 1000` - the same code, `expires_in` 600, confirmed by the client-side reader, `until` unchanged.
- The clock, as R10 rules it: the rows are functions of the clock value they are given; the hub is to hand them a
  clock that does not go back while it runs (the hub's obligation, to be named in the hub's brief); for an older
  sample a row answers what the function gives. Documented on `HubContext.now` and in `SENTENCES.md`.
- Your line for the vectors is in `vectors/hub.json` as five sequences: `hub-r10-link-before-issue` (repeats at
  issue - 1 and issue - 1000 answer 600), `hub-r10-older-sample-after-request` and `-after-sweep` (a removed
  attempt is not revived by an older sample), `hub-r10-h6-older-sample-confirms` (H6 removes nothing: after "no
  such code" at `until + 1` an older sample `until` confirms), `hub-r10-restart-lower-clock` (the stored state
  with a clock that starts below the issue second).

## One thing to judge

`hub-r10-h6-older-sample-confirms` pins what the pure row gives when the clock went back between two H6 calls. If
you read (E3)'s "it is dead at once: no row reads it" as dead for good from the first time the expiry was seen,
class it D and give the sentence; R10 reads "dead" as "past `until` by the clock value given", and leaves the
never-goes-back clock to the hub.

## How findings count

As in brief 27: C, D, M count; U is a line for the vectors. Scope: the fix and R10. A new M elsewhere in the
crate, if you meet one, is welcome and will be fixed, but by the stopping rule it does not reopen the pass: the
crate's tested behaviour becomes the reference and the finding a tracked bug with a failing test.

## Verification

- `cargo test -p c3-votes -j 1`: unit 33, `hub_rows` 24 (with RC1), `limits` 5, `mutations` 3, `vectors` 7 (the
  whole corpus incl. the five `hub-r10-*` sequences; `hub.json` has 38 sequences; nothing ignored), `votes_model`
  25 passed and 11 ignored (the searches; the explorer was not changed by this fix).
- `cargo clippy -p c3-votes --all-targets -j 1 -- -D warnings` clean; `cargo fmt --all -- --check` clean.
- The generator run twice changes no byte; its simulator has the same bound, written by the vectors' author from
  R10 without reading the crate.

## Verdict wanted

ACCEPT: the crate is the reference for this layer; next objects: the hub (xelth.com), then the client.
HOLD: only if the fix does not close F28-1, or R10 is a D.
