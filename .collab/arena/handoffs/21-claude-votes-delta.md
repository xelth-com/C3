# Diff review, second reader: an installation's arena results become signed votes (stage 2, C3's side)

Range: `main...feat/arena-votes`. You read; you change nothing. Contract: `.collab/arena/stage2-contract.md` (section "C3" above all). The first reader (handoff 20) said HOLD
with five findings, F20-1..5; the last commit of the range answers them. You are a fresh pair of eyes: read the whole range, then the answers.

**What it is.** `c3-core/src/arena.rs` builds cases from the ledgers and findings. `c3/src/telemetry/votes/`: `read.rs` (records -> outcomes), `plan.rs` (known state +
outcomes -> revisions, withdrawals, waiting), `state.rs` (the file and its lock), `key.rs`, `send.rs`, `mod.rs` (planning after a decision, sending inside the flush, forget,
the GitHub confirmation). Hooks: `findings_tool/mod.rs`, `arena.rs`, `telemetry/spool.rs` (`flush_now`), `telemetry/complaint.rs` (the deletion transaction), `telemetry/mod.rs` (the notice).

**The answers to F20-1..5.** (1) `state::due_votes`: a case that waits sends nothing, also not what was due; an older state does not end a wait. (2) `forget_without_key`:
sent votes and no key is said (`KeyLost`, exit 3), the records are set aside; after a confirmation: records, key, mark, in this order. (3) `read_json` tells missing from
unreadable; a task without a findings file plans nothing; at the same newest decision a counted state wins over a withdrawal. (4) the floor is in milliseconds and after every
stored decision. (5) the state's lock is free while the hub is asked; the mark keeps plans and sends out.

**Already shown.** fmt, clippy, 1354 + 328 unit tests, CI on Windows and Linux for the commit before the answers; live against the real hub code and database: plan, send,
confirm, unlink, forget. Do not run builds.

**Look for, in this order**
1. Something leaves the machine that must not, or at the wrong moment (telemetry off, `--telemetry off`, before the notice, another host, a case that waits).
2. A wrong, lost or doubled vote: two worktrees, two processes, a crash between any two steps, a clock that goes back.
3. A deletion that claims more than it did, can never be finished, or is undone by a later plan. `c3 forget-me` with and without a reference, with and without `--local`.
4. The user's command harmed: failing, hanging or slow because of the votes.
5. Whether the five answers opened something new.

**Known and accepted**: nobody can prove that a review took place, so votes without GitHub are easy to make (the hub keeps them apart); the intake could connect a vote and an event
that arrive together; due votes go out with the next flush, there is no timer; the owner-only file mode is for Unix.

Report only what you can show at a line, with the input that triggers it. No style remarks. Do not go through the older findings of this task (F08..F17), they belong to
the design. If nothing is wrong, say ACCEPT.
