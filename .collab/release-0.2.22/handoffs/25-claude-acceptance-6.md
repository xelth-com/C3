# Acceptance of release 0.2.22, round 6 (delta): a missing ledger is no proof

**Range:** `4141d74...HEAD`, about 15 lines of code; the patch leaves out `.collab/`. Findings: `.collab/release-0.2.22/findings.json`
(round 5: F23-1 of Astra; Grok ACCEPT without findings). Design: `.collab/own-changes/design.md`, last section. The code is
`crates/c3/src/work/isolate/own_changes.rs` (`settle`, `settle_once`, `write_result`, `edit_ledger_row`).

**What changed since round 5 (F23-1):** `write_result` returns an error when the ledger has no row of the run, so `settle` tries again and
says why. `Settled::NotOurs` is left for a row that is there and carries another reservation, or none. A run with a reservation
cannot leave the ledger by itself: only reverted and discarded runs are evicted, and `--discard` is refused while the check runs.
New unit test: `a_ledger_that_is_away_is_no_proof_of_another_reservation`.

**Known and accepted, not findings** (as before): a change made and taken back during the check is not seen; an orphaned check process
may outlive a killed C3; after a cut-off check any change of the checkout leaves only the way by hand, and a C3 that is stopped
while its result waits is such a case; the wait has no limit (documented); a check that PASSED beside an unreadable `run.json` is
not kept and runs again; a check is not kept when the worker's files cannot be compared with the verified ones right after it
(documented: it counts only for those files); somebody who deletes or edits files in C3's private ledger directory by hand can make
it run a second check; what git does not report in the worktree, the collaboration folder and the prompt folder are not
compared, as for every `--check` since 0.2.21; other commands of C3 print with `eprintln!` as before.

**Verified on Windows:** fmt, clippy `-D warnings`, `tests_own` 13, the thirteen `own_changes` tests with real worktrees and processes. CI of
this commit on Linux and Windows is read before the release.

**Please answer**
1. Does F23-1 still fail in some way?
2. Does the delta break anything that was right before it?
3. Is there any other reason not to release 0.2.22 that was not said in the earlier rounds?

Verdict ACCEPT or HOLD. A blocker or major needs the place, the concrete input and what goes wrong. At most 250 words.
