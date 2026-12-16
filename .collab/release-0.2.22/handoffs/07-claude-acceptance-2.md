# Acceptance of release 0.2.22, round 2 (delta)

**Range:** `cb6a2d0...HEAD`; the patch handed to you leaves out `.collab/`. Findings and their state: `.collab/release-0.2.22/findings.json`
(round 1 raised 13: 12 fixed, 1 kept on purpose; two diff reviews of the fixes raised 9 small ones, both ACCEPT). Design with the addendum: `.collab/own-changes/design.md`, last section.

C3 is a Rust tool. `c3 work --apply --id <run> --own-changes <code>` applies the work of an isolated worker whose live checkout
changed while it worked, after the coordinator said "these changes are mine". The code is in
`crates/c3/src/work/isolate/own_changes.rs`; please read that file whole, it is about 840 lines.

**What changed**
1. **The check counts only for the verified files** (F02-1, F03-1): `holds_verified_output` compares set, content and mode with
   the ledger before the check (else it does not run) and after it (else its result is not kept, neither pass nor fail).
2. **Reservation** (F03-2, F03-3): `reserve_check` writes `own_check {pid, start, time, digest of the live checkout}` into the
   ledger before the check. A live holder refuses a second confirmation and `--discard`. A dead holder: taken over only when the
   checkout still has that digest, else `<interrupted-check>` joins the list and the run can never be confirmed.
3. **One ledger write in `settle`** carries everything the check did; `check.log` and `run.json` come after it.
4. **Crashes** (F02-2, F02-3, F03-4): `run.json` may be behind the ledger in everything; `Locked::mirror` completes it.
   `confirmation_unfinished` makes the plain `--apply` print the finishing command again.
5. **The code** also covers `tamper_sightings` (F03-5), raised by every sighting, also of a listed path.
6. Small: `[1m]` on the ladder (F02-4); a latest journal turn without a readable model means unknown (F03-7); texts (F03-8, F03-9).
7. From the diff reviews: a pid whose start time cannot be read holds a reservation only when its program can be C3 (F05-1);
   the mirror completes every stale status (F06-3); "C3 ended before" is said only while that is so (F05-6).

**Kept on purpose:** F05-2: a commit, a fetch or an index refresh after an interrupted check counts as a change (documented).
F05-5: `run.json` may keep showing the older status when C3 dies between the two writes about a failed check; `--apply` still says
the truth. Rejected with a measurement: F05-4 and F06-1, 70 % of the real Antigravity MODEL lines name no model, so they are skipped.
F03-6. When the ledger cannot be written at an artifact error, `run.json` is the only place that says the
checkout changed. Nothing is permitted on its word.

**Known and accepted, not findings:** a change that is made and taken back during the check is not seen; an orphaned check
process may outlive a killed C3; an interrupted check plus an edit leaves only the way by hand; files git ignores are not part of
the verified files (as for every `--check`); an ordinary run (no change in the checkout) whose C3 dies in the milliseconds
between its last two writes must be taken over by hand, as in 0.2.21.

**Verified on Windows:** fmt, clippy `-D warnings`; `work_isolate` 66 passed (four new tests with real worktrees: drift before and
during the check, an unwritable `check.log`, two confirmations at once, a C3 killed during the check); unit tests of work and panel 259,
host 35. CI of fe803b7 (without point 7): Linux green; CI of this commit is read before the release.

**Please answer**
1. Is each fixed finding really fixed? Name the id and the way it still fails.
2. Can the new reservation lock a run out for good, or let a check run twice, in a case not listed as known?
3. Is there any way left to a recorded pass or an apply that the worker's verified files did not earn?
4. Does the new mirror code ever write something into `run.json` that the ledger does not say?

Verdict ACCEPT or HOLD. A blocker or major needs the place, the concrete input and what goes wrong. At most 500 words.
