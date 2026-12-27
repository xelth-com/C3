# Handoff 01 - Claude: diff review of `c3 arena --confirm-github` / `--forget-github`

Date: 2026-12-22. Base `3b35b9d` (main, release 0.2.25). Tip `a335687` on `feat/confirm-github`. The change is
`git diff main..HEAD` (25 files; `vectors/github.json` is 5300 lines of data). First review of this task.

## Question

The votes' contract (`.collab/arena/votes-b.md`, frozen, accepted in 0.2.25) has two commands that had no code: a
person asks the hub for a code, types it on the hub's page signed in with GitHub, and the votes of this machine's key
then count for that account; the second command removes that link. This change gives them code. Is it wrong anywhere,
by your role's list? HOLD only for a defect you can state with its input and its wrong result; say what would refute it.

## What was decided before the code

`.collab/votes-b/github.md`: rulings R48-R56 (what the frozen text leaves open) and one erratum written after the code
and its vectors met. The contract is not changed. Where a ruling and the contract differ, the contract holds - that
would be a finding.

## CURRENT invariants claimed

- A `link`, `link_status` or `unlink` is sent only by its command, in an allowed run, signed with the usable active key,
  to that key's intake; a refused command sends nothing and makes no key (K24, R49).
- `allowed` and the reason of a refusal are one decision (`rows::not_allowed`); no caller of `allowed` changed.
- The command stores nothing: no nonce, code or answer in any file; the nonce and the key's seed are in no line, Debug
  output or log (K25, K27).
- Every answer is sorted by `c3_votes::classify` and handled by `github::after` (section 7's third column); the waiting
  is `github::Turns` (R51): a question every 5 s after the previous answer was handled, none after 600 s.
- The hub's `url` is printed only through `wire::address` (R52); the code only as `Code::written()` gives it.
- After a `410` the key is retired and its forget tried by the same functions the sender uses (C7); nonzero.
- The two commands read no task and start no sender (erratum, note h).

## Known limits (not findings)

- Whoever types a pending code confirms that voter with their own account ("Not promised" 12).
- An interrupted `--confirm-github` may still be confirmed: the attempt lives at the hub until it runs out.
- In a child run and a reviewer's worktree the child guard refuses both commands before row C6, as it does `--forget`.
- No turn against the real hub yet (it follows before the tag, with a person's GitHub sign-in); no Linux run yet (CI).

## Evidence

- By the implementing worker, `-j 1`: `cargo test -p c3-votes-client` all binaries ok (`github` 5 tests over 240 + 32 +
  23 vectors); `cargo test -p c3 --lib telemetry::` 149 passed; `cargo test -p c3-cli --test arena_votes` 14 passed;
  `--bin c3 --test child_guard` 2 and 14 passed; `cargo fmt --all -- --check` and clippy on the three crates clean.
- The vectors were written from the texts by a second worker that did not see the code; all agree with the code. Its
  generator caught ten planted misreadings (order of the reasons, the timeout tested after asking, `gone` ending zero,
  a `429` ending a poll, ...).
- Running while you read: `c3-votes` (the model test), the whole `c3` library and `c3-cli`, clippy on the workspace.
  Treat them as not yet shown.

## Reply format

Verdict ACCEPT or HOLD; findings with file:line, the input and the wrong result; then what you did not check.
