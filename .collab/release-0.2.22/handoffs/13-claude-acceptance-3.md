# Acceptance of release 0.2.22, round 3 (delta): the reservation reworked

**Range:** `383b56c...HEAD`; the patch leaves out `.collab/`. Findings and their state: `.collab/release-0.2.22/findings.json` (round 2:
F08-1 to F08-3, F09-1 to F09-4; two diff reviews of this rework, both ACCEPT: F11-1 to F12-2). Design: `.collab/own-changes/design.md`, last section.

C3 is a Rust tool. `c3 work --apply --id <run> --own-changes <code>` applies the work of an isolated worker whose live checkout
changed while it worked, after the coordinator said "these changes are mine". A `--check` that was skipped because of the change
runs once first, outside the locks. All of it is in `crates/c3/src/work/isolate/own_changes.rs` (about 1,100 lines); please read that
file whole, above all `confirm` and what it calls.

**What changed since round 2**
1. **Order in `confirm`:** under the locks refuse or reserve (`reserve_check`) -> only the holder verifies the worktree and reads the
   checkout (`prepare_check`) -> `arm_check` puts the digest of the checkout into the reservation, or finds that a cut-off check
   left another checkout -> the check -> `settle`. So no snapshot is older than the reservation (F09-2, F08-3).
2. **A file lock instead of a pid** (F05-1, F08-2, F09-4): the holder keeps an exclusive lock on a file beside the ledger until the
   result is written; the system ends it with the process. Askers try a shared lock. The pid is for messages only.
3. **Busy** (F08-1, F09-1): `busy_reason` counts a run whose check is running, so an overlapping worker of the task, a second
   confirmation and `--discard` are refused.
4. **The result needs only the repository lock:** `write_result` is one ledger write; another run, a busy admission lock or an
   unreadable `run.json` cannot keep a failure or a change out of it. `tell_result` does `check.log`, `run.json`, the eligibility.
5. From the diff reviews: the result waits up to ten minutes for a busy repository lock (F11-2, F12-1); askers open the lock file for
   reading only (F11-1); `--discard` removes only the path it builds itself (F11-3).

**Kept on purpose:** F09-3. What git does not report in the worktree (ignored files; a mode under `core.fileMode=false`) is not compared,
as for every `--check` and `--apply` since 0.2.21. Nothing unseen is applied. Documented, recorded as a debt.

**Known and accepted, not findings:** a change made and taken back during the check is not seen; an orphaned check process may
outlive a killed C3; a check that PASSED beside an unreadable `run.json` is not kept and runs again; somebody who deletes the lock
file by hand, in C3's private ledger directory, can start a second check; after a cut-off check any change of the checkout (also a commit, a fetch, an index refresh) leaves only the
way by hand; an ordinary run whose C3 dies in the milliseconds between its last two writes must be taken over by hand, as in
0.2.21; `run.json` may show an older status when C3 dies between the two writes about a failed check.

**Verified on Windows:** fmt, clippy `-D warnings`, unit tests of work 149, the eleven `own_changes` tests with real worktrees and
processes (two confirmations at once, a worker beside a running check, a C3 killed during the check, an unreadable `run.json`).
CI of 4913106 (without point 5): Linux green; CI of this commit is read before the release.

**Please answer**
1. Does each finding of round 2 that is marked fixed still fail in some way? Name the id and the way.
2. Can a check run twice, can its result get lost, or can a run be locked out for good, in a case not listed as known?
3. Is there a way to a recorded pass or an apply that the verified files did not earn, other than F09-3?
4. Can the lock file itself do harm: a leftover, a deletion at the wrong moment, a lock inherited by the check's process?

Verdict ACCEPT or HOLD. A blocker or major needs the place, the concrete input and what goes wrong. At most 500 words.
