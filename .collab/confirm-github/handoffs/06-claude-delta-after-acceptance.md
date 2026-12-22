# Handoff 06 - Claude: delta since the acceptance (handoff 05, ACCEPT at `0eb895c`)

Date: 2026-12-23. Base: `0eb895c` (the tree GLM-5.4 accepted). Tip: HEAD of `feat/confirm-github`. The change is
`git diff 0eb895c..HEAD` (attached). Code changed in ONE place: the rendering of one line
(`crates/c3/src/telemetry/lines.rs`, `Line::Code`). Everything else is text, tests and the version number.

## Question

Does the delta keep the accepted behaviour, and are the acceptor's two notes answered? ACCEPT, or HOLD with a defect
stated as an input and its wrong result (file:line). A wish or a style point is a note.

## What happened since the acceptance

1. **The two notes of handoff 05** got rulings, no code (`.collab/votes-b/github.md`, "Rulings after the acceptance"):
   - F05-1 -> **R59**: R49's "makes no key" holds for reasons 1-7; reason 9 comes after row C6's `make`, so the key an
     allowed run makes may be there.
   - F05-2 -> **R60**: C3 cannot tell who started it; "typed by the person" binds the assistant. The skill's reference
     (`plugin/skills/consult/reference.md`, the paragraph on `c3 arena`) now tells an assistant not to run the two
     commands and not to ask for the code.
2. **Version 0.2.26** in the manifests, `Cargo.lock`, CHANGELOG.
3. **The first turn with a person** (the operator, in his own terminal, candidate `a23eb60`, real hub): `link` 200
   confirmed; he signed in on the hub's page and typed the code; `link_status at https://xelth.com/T: HTTP 200:
   confirmed - the votes of this key now count for that GitHub account.`, exit 0. The hub shows one confirmed voter.
   One thing went wrong: he could not find the code - it stood in the middle of a line of 270 characters.
4. **R61** (same file, "Rulings after the first turn with a person") replaces the wording of gh-2: after a confirmed
   `link` the command says four lines, the code on its own:
   ```
   arena votes: link {name} at {intake}: {heard}, confirmed.
   arena votes:   code: {code}   (good for {n} s)
   arena votes:   page: {url}
   arena votes:   open the page, sign in there with the GitHub account these votes shall count for, and type the code.
   ```
   and where R52 lets no address through: `page: the hub named no address this C3 prints` and `on the hub's page,
   signed in with the GitHub account these votes shall count for, type the code.` The four lines are one `Line::Code`,
   said and remembered as one entry; the three hints follow as before, before the waiting.

## CURRENT invariants claimed (unchanged from handoff 04 unless said)

- What is sent, when, to whom, and every exit code: unchanged. No decision of `c3-votes-client` changed; the vectors
  (240 / 32 / 23) are untouched.
- The address in the `page:` line is still only what `wire::address` (R52) let through; the code is still printed as
  `Code::written()` gives it; the lines carry nothing the old line did not carry.
- "A line equal to one this run said is not said again" holds for the block as a whole: it cannot be cut in part.
- The command still stores nothing of the attempt.

## Please check

- R61's text against `lines.rs` and the tests (`lines_tests.rs`: both blocks word for word, the hints after them, the
  block said twice standing once; `votes/tests.rs`; end to end `crates/c3-cli/tests/arena_votes.rs`).
- Whether a hub's `url` or `code` could break the block's shape (a line break inside what is printed): R52 allows
  printable ASCII without a space only; the code is `Code::written()`.
- Whether R59 and R60 say what is true, and whether the reference's sentence is one an assistant will follow.

## Evidence

Windows, `-j 1`: `cargo test -p c3 --lib telemetry::` 151 passed; `cargo test -p c3-cli --test arena_votes` 14
passed; `cargo fmt --all -- --check` clean; `cargo clippy -p c3 -p c3-cli --all-targets -- -D warnings` clean. CI of
the accepted tree and of `a23eb60` on `main`: green on Linux and Windows. CI of this tip runs on the branch.

## Known limits (not findings)

- No turn of the new wording against the real hub: the operator's key is confirmed now, and a second `link` for it is
  not a thing to try for a test of wording. The end-to-end test runs the built binary against the test hub.
- The suites outside `telemetry::` and `arena_votes` were not rerun locally after R61; CI runs all of them.
