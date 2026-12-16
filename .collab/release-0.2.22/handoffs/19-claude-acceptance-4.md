# Acceptance of release 0.2.22, round 4 (delta): the lock is derived, the result waits

**Range:** `7befdaa...HEAD`; the patch leaves out `.collab/`. Findings and their state: `.collab/release-0.2.22/findings.json` (round 3:
F14-1, F14-2 of Neon, F15-1 to F15-5 of Astra; then two diff reviews of this delta: F17-1, F18-1, F18-2). Design: `.collab/own-changes/design.md`, last section.

C3 is a Rust tool. `c3 work --apply --id <run> --own-changes <code>` applies the work of an isolated worker whose live checkout
changed while it worked, after the coordinator said "these changes are mine". A `--check` that was skipped because of the change
runs once first, outside the locks, reserved by a file lock beside the ledger. The code is
`crates/c3/src/work/isolate/own_changes.rs` (read `check_runs`, `CheckHold`, `settle`, `settle_once`, `give_back` whole).

**What changed since round 3**
1. **F15-1** (proven: the new test made the old code start to remove the worktree of a running check): the reservation stores no path.
   `check_lock_path(ledger_path, generation)` is computed from the ledger the asker reads; `busy_reason` and `live_coordinator` take
   that ledger's path. `--discard` removes the file only after it took the lock itself.
2. **F15-2, F15-3** (proven: the old code lost a pass after 10 s of a busy admission lock): `settle` keeps the reservation and tries
   until the ledger took the result, without a limit, with a line every minute. `settle_once` tells "written", "not this
   reservation's" and "not now" apart; a busy admission lock (`record::ADMISSION_BUSY`) is "not now".
3. **F15-4:** an existing lock file is opened for reading only, also by the one who takes it.
4. **F14-1:** `give_back` removes the file only while the ledger still holds this reservation. **F14-2:** one text for every refusal, with
   the path of the lock. **F15-5:** documented beside the other exclusions.

5. Since the diff reviews only one sentence in `docs/work-mode.md`: the wait of point 2 has no limit. That is meant so (F17-1, F18-1): a
   limit would lose the result again (F15-2); the waiting C3 says every minute what it waits for and can be stopped; while the
   ledger of a repository cannot be written, no other work in it goes on either.

**Known and accepted, not findings:** a change made and taken back during the check is not seen; an orphaned check process may
outlive a killed C3; after a cut-off check any change of the checkout leaves only the way by hand, and a C3 that is stopped
while its result waits for the ledger is such a case; a check that PASSED beside an unreadable `run.json` is not kept and runs
again; somebody who deletes the lock file by hand in C3's private ledger directory can start a second check; what git does not
report in the worktree, the collaboration folder and the prompt folder are not compared, as for every `--check` since 0.2.21.

**Verified on Windows:** fmt, clippy `-D warnings`, unit tests of work 149, the thirteen `own_changes` tests with real worktrees and
processes. New: a relative `CODEX_HOME` with the other C3 in a subdirectory; both locks held for 14 s; the lock of a killed C3 is free
while its orphaned check still runs. The first two fail on 7befdaa. One live turn with a real worker on 7befdaa went as described.
CI of 4913106 was green on Linux and Windows, of e9a61a5 (all code of this delta) on Linux so far; CI of this commit is read before
the release.

**Please answer**
1. Does a finding of round 3 still fail in some way? Name the id and the way.
2. Can a check run twice, can its result get lost, or can a run or a C3 hang for good, in a case not listed as known?
3. Does the delta open a way to a recorded pass or an apply that the verified files did not earn?

Verdict ACCEPT or HOLD. A blocker or major needs the place, the concrete input and what goes wrong. At most 400 words.
