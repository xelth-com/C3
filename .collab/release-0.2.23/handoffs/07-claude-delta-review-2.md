# Review of round 3 of release candidate 0.2.23

**Range:** `0a7fece...HEAD` (the patch handed to you; records under `.collab/` left out): rounds 2 and 3 together, the answer
to the findings F02-1 .. F06-4 in `.collab/release-0.2.23/findings.json`. C3 is a Rust tool with which one AI coding session
asks other models for reviews; a stop ends the reviewer's process with everything it started.

**The rule** (`crates/c3/src/bounded.rs`, `sweep_rounds`). A stop ends the child C3 spawned and what started at or after its
parent in an unbroken line from it - nothing else on the machine, never C3 itself or an ancestor of it. Windows never clears
an ended parent's pid from its children and gives pids out again at once. Round 3 made the rule simpler:
- A process taken in some round is a parent for later rounds only while it is listed or C3 holds a handle on it.
- Once it ended by itself before C3 held it (Windows, `stale_parents`), nothing that newly names its pid is terminated. It is
  reported (`doubtful` -> `unreadable_below` -> `Sweep.unknown`) with everything below it, whatever its start time says, also
  without a start time (F06-1, F06-2) - unless it is older than that parent or not older than the pid's present holder. One
  snapshot lists a parent with all the children it has, so nothing that was already running then turns up later (F05-1).
- A scan set keeps the handles of its exited children on Windows (`ScanChildrenInner.exited`): their pids cannot be reused
  while the set lives, so `reaped_at` stays empty there.
- On Linux the rule is as before: an orphan gets a new parent at once.

**The rest is round 2, unchanged:** the fallback table takes a start time only when it is clearly older than the list;
`kill_tree_checked` records a doubtful process as unverified; two waits are bounded; a judgment moves with the canonical
finding; the compat run goes by an endpoint's host alone; README, CHANGELOG and docs corrected (F06-3, F06-4).

**Known and accepted, not findings:** the clock set back or stepped during a run; a helper whose parent ended by itself before
C3 looked, and on Linux also one whose parent started it and ended while C3 was stopping the run: not found, the stop still
says confirmed (as in 0.2.22; in README and CHANGELOG); on Windows such a late helper is now left running and reported, so
the stop is not confirmed (wanted); macOS is not supported.

**Verified:** fmt, clippy `-D warnings`, all tests of `c3`, the command tests that stop processes; one test drives every
sequence named in F02-1, F05-1, F06-1 and F06-2 (`nothing_started_under_a_pid_that_was_free_is_terminated`).

**Please answer:**
1. Is there still a sequence in which a process that is not ours is terminated? Or one of ours, still running, while the stop
   says confirmed (beyond the known limits)?
2. Can an ordinary stop (nothing reused, children ending as their parent dies) end "not confirmed" often, or hang?
3. Do the kept handles change anything else: an exit code, a wait, a pipe that stays open, a set that lives long?
4. Is any sentence in README, CHANGELOG or docs untrue?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 400
words.
