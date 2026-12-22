# Handoff 04 - Claude: acceptance of `c3 arena --confirm-github` / `--forget-github`

Date: 2026-12-22. Base `3b35b9d` (main, release 0.2.25). Tip: HEAD of `feat/confirm-github`. The change is
`git diff main..HEAD` (the patch is attached; `crates/c3-votes-client/vectors/github.json` is 5300 lines of data).

## Question

Can this be released as C3 0.2.26? The votes' contract (`.collab/arena/votes-b.md`, frozen, accepted in 0.2.25) has two
commands that had no code: `c3 arena --confirm-github` asks the hub for a code, the person types it on the hub's page
signed in with GitHub, and the votes of this machine's key then count for that account; `--forget-github` removes that
link. This change gives them code. Answer ACCEPT, or HOLD with a defect you can state as an input and its wrong result
(file:line), and say what would refute it. A wish, a style point or a missing test of correct code is a note, not a HOLD.

## What is the object

The behaviour of the two commands against the frozen contract: section 5 row C6 and note (g), row C7, section 7 (forms
4-6, the answers, the third column of the table "What C3 does with an answer"), G1, "Not promised" 12. What the frozen
text leaves open is ruled in `.collab/votes-b/github.md`: R48-R56, one erratum, and R57-R58 written after the first
readings. Where a ruling and the contract differ, the contract holds - that is a finding. The obligations of the client
are `docs/votes-client.md` K24-K27.

## Where the code is

- Decisions, pure: `crates/c3-votes-client/src/github.rs` (`c6`, `after`, `Turns`), `rows::not_allowed` (the one
  decision `allowed` is made of). Vectors `vectors/github.json` (240 + 32 + 23), written from the texts by a second
  hand that did not see the code; read by `tests/github.rs`.
- The command: `crates/c3/src/cli/arena.rs`; `crates/c3/src/telemetry/votes/client.rs` from "C6, the GitHub commands"
  (`github_key`, `Github::ask`, `end`, `turns`, `confirm_github`, `forget_github`; `c7` and its forget are now functions
  shared with the sender); `votes/wire.rs` `address` (R52); `crates/c3/src/telemetry/lines.rs` (gh-1..gh-5, hints).
- Tests: `votes/tests.rs`, the fake hub `votes/test_hub.rs`, end to end `crates/c3-cli/tests/arena_votes.rs`.

## CURRENT invariants claimed

- A `link`, `link_status` or `unlink` is sent only by its command, in an allowed run, signed with the usable active key,
  to that key's intake; a refused command sends nothing (K24, R49). `allowed` and a refusal's reason are one decision.
- The command stores nothing: no nonce, code or answer in any file. The key's seed is in no line, Debug output or log.
  C3 puts the nonce into no line of its own making; what the hub sent is printed as it came (R57).
- Every answer is sorted by `c3_votes::classify` and handled by `github::after`; the waiting is `github::Turns` (R51):
  a question 5 s after the previous answer was handled, none once 600 s have passed since the answer to `link`.
- The hub's `url` is printed only through `wire::address` (R52): https, the intake's own host, at most 200 bytes,
  printable ASCII without a space. The code is printed as `Code::written()` gives it.
- After a `410` the key is retired and its forget tried by the functions the sender uses (C7); the command ends nonzero.
- The two commands read no task and start no sender (erratum, note h). What the sender and `--forget` do is unchanged.

## What the first readings found (both answered; see `handoffs/02-*`, `03-*` and the ledger)

- Grok (role: the command), HOLD: the redaction of the nonce in the hub's words could not hold (the forget line after a
  `410`, a percent-encoded address, split or cut words). True. Answered by R57: the nonce is no secret - the hub has it,
  and without the key's signature it does nothing - so the words were narrowed and the redaction removed.
- Muse (role: the decisions), ACCEPT with four gaps in the tests (floors instead of exact counts, a view never built,
  an incomplete wrong-kind table, what the vectors alone do not tell apart). True; the tests were extended (R58).

## Known limits (not findings)

- Whoever types a pending code confirms that voter with their own GitHub account ("Not promised" 12).
- An interrupted `--confirm-github` may still be confirmed: the attempt lives at the hub until it runs out.
- In a child run and a reviewer's worktree the child guard refuses both commands before row C6, as it does `--forget`.
- A key retired by another process while the command waits still signs its questions until the hub ends them.
- No turn against the real hub yet: it follows before the tag, with a person's GitHub sign-in. No Linux run yet: CI
  runs on the pushed branch; green is required before the tag.
- The version number and the CHANGELOG date are set at the release commit, after this pass.

## Evidence

On the final tree (this commit), Windows, `-j 1`:

| Command | Result |
|---|---|
| `cargo test -p c3-votes-client` | 36 passed, 0 failed (`github`: the 240 + 32 + 23 vectors, exact counts) |
| `cargo test -p c3-votes` | 129 passed, 0 failed, 11 ignored (the long model runs) |
| `cargo test -p c3 --lib` (the whole library) | 1456 passed, 0 failed |
| `cargo test -p c3-cli` (45 binaries, `arena_votes` end to end among them) | 570 passed, 0 failed |
| `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |

- The vectors' generator caught ten planted misreadings (the order of R49's reasons, the timeout tested after asking,
  the 5 s counted from the previous question, `gone` ending zero, a `409` or `429` ending a poll, ...).
- Not run: Linux (CI on the pushed branch), the real hub (before the tag), the ignored model runs of `c3-votes`.
- The hub's side is live since today: `link`, `link_status`, `unlink` and the page `/F/arena` (xelth.com `7453432`).

## Reply format

Verdict ACCEPT or HOLD; findings with file:line, the input and the wrong result; then what you did not check.
