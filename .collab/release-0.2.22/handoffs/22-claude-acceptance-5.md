# Acceptance of release 0.2.22, round 5 (delta): no way left to lose the result

**Range:** `4950d8f...HEAD`; the patch leaves out `.collab/`. Findings and their state: `.collab/release-0.2.22/findings.json` (round 4:
F20-1, F20-2 of Astra, F21-1 of Carbon). Design: `.collab/own-changes/design.md`, last section.

C3 is a Rust tool. `c3 work --apply --id <run> --own-changes <code>` applies the work of an isolated worker whose live checkout
changed while it worked, after the coordinator said "these changes are mine". A `--check` that was skipped because of the change
runs once first, outside the locks, reserved by a file lock beside the ledger. The code is
`crates/c3/src/work/isolate/own_changes.rs` (read `with_run_open`, `NotOpen`, `settle`, `say`, `settle_once` whole).

**What changed since round 4**
1. **F20-1** (proven: with stderr closed the old code lost a failed check): `say` writes a line and ignores the error. Nothing in
   `own_changes.rs` uses `eprintln!` any more.
2. **F20-2, F21-1** (proven for the admission lock): `with_run_open` returns `NotOpen::Access` (the admission lock or the ledger, for whatever
   reason; another try) or `NotOpen::Record` (the work folder, the run's folder, `run.json`; a pass is given up, as before). The ledger
   is now read before `run.json`. `record::ADMISSION_BUSY` of round 4 is gone again, `record.rs` is as it was in 7befdaa.
3. The closure of `with_run_open` returns its own result inside, so an error of the closure is never taken for an error of opening.

**Known and accepted, not findings:** a change made and taken back during the check is not seen; an orphaned check process may
outlive a killed C3; after a cut-off check any change of the checkout leaves only the way by hand, and a C3 that is stopped
while its result waits is such a case; the wait has no limit (documented); a check that PASSED beside an unreadable `run.json` is
not kept and runs again; somebody who deletes the lock file by hand in C3's private ledger directory can start a second check;
what git does not report in the worktree, the collaboration folder and the prompt folder are not compared, as for every `--check`
since 0.2.21; other commands of C3 print with `eprintln!` as before.

**Verified on Windows:** fmt, clippy `-D warnings`, unit tests of work 149, the thirteen `own_changes` tests with real worktrees and
processes. `own_changes_the_result_of_a_check_waits_for_the_locks` has three cases now: a busy admission lock, one that cannot be
opened, a busy repository lock with stderr closed; the last two fail on 4950d8f. CI of this commit on Linux and Windows is read before
the release.

**Please answer**
1. Does F20-1, F20-2 or F21-1 still fail in some way? Name the id and the way.
2. Is there another step between the end of the check and the ledger write where a result can get lost while C3 is alive?
3. Does the delta open a way to a recorded pass or an apply that the verified files did not earn?

Verdict ACCEPT or HOLD. A blocker or major needs the place, the concrete input and what goes wrong. At most 300 words.
