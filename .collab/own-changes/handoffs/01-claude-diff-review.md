# Diff review: `c3 work --apply --own-changes <code>` (branch feat/own-changes)

You read code; you change nothing. Repository: C3 (Rust). The change is `main..feat/own-changes`
(patch attached); the design with its eight points is `.collab/own-changes/design.md`, read it first.

## What it is for
An isolated worker (`c3 work --isolate`) works in its own worktree. C3 snapshots the live checkout and
`.git`'s admin files before and after. Any difference marks the run `tampered` and blocks `--apply`,
also when the COORDINATOR made an edit, a commit or a fetch meanwhile. Now the refusal lists the paths
and a code; `--apply --id <run> --own-changes <code>` says "these are my own", and the run goes through
every other check of `--apply`.

## Invariants that must hold
1. Without the right code nothing changes: no file, no ledger row, no run.json.
2. A code fits one run, one generation and one list of paths. A longer list kills it.
3. The trusted ledger decides. An edited run.json cannot make a run appliable.
4. Never confirmable: snapshot error, incomplete snapshot, unattributed change, `.git/hooks`, a row
   without a list, an outcome other than `done` (or `check_failed` stopped by the tampering only).
5. `--check` is never waived: skipped or stopped, it runs once outside the repository lock, between two
   snapshots, and the row is validated again under the lock.
6. Scope, verified files, live-versus-start comparison, journal and backup are as before.
7. Command line only: not through `c3 mcp`, not in a C3 child (`C3_CHILD`).
8. `--resume`, `--kick` and the quota alarm refuse a tampered run, confirmed or not.

## Where to look
`crates/c3/src/work/isolate/own_changes.rs` (new, whole file); in `crates/c3/src/work/isolate.rs`
`apply_run`, `update_trusted_run_verification`, `promote_trusted_apply_eligible_locked`; in
`crates/c3/src/work/mod.rs` `run_check_and_self_fix` (what `Ok(true)` means) and every caller of
`update_trusted_run_verification`; `arena.rs`, `detach.rs`.

## Questions
1. Find a way around an invariant: an order of commands, two commands at once, a crash between the
   ledger write and the run.json write, an old ledger or run.json, a quota/resume cycle.
2. After a crash at any point in `confirm` / `settle`: is the run still usable or at least discardable?
3. Is there a path where a check that really failed can end as `done`?
4. Does the refusal say exactly what the code confirms, so that a person can decide?
5. Which case do the tests (`tests_own.rs`, `own_changes_*` in `work_isolate.rs`) not cover that matters?

Decided already, do not re-argue: the confirmation stays valid for later `--apply` calls while the list
is the same; `.git/config` is confirmable with a warning (`c3 branches --set` writes it); files the
confirmation check itself writes into the worktree make `--apply` refuse.

Report only what you verified in the code, with file and line, and how it goes wrong step by step.
