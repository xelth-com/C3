# Acceptance of release 0.2.23, second pass

**Range:** `0a7fece...HEAD` (the patch handed to you; records under `.collab/` left out). The first pass read the whole release
(`v0.2.22...0a7fece`, brief `01-claude-acceptance.md`, replies 02 and 03 beside it): one ACCEPT, one HOLD with F02-1 .. F02-10.
This is the answer. Your verdict is on the release 0.2.23 as a whole; what the first pass found in order has not changed.

**Answers by finding** (all in `.collab/release-0.2.23/findings.json`, with evidence):
- **F02-1** (pid of an unheld, ended descendant reused): once a process that a stop saw ended by itself before C3 held a handle
  on it (Windows), nothing that newly names its pid is terminated, whatever its start time says; it is reported with everything
  below it, and the stop is not confirmed. One snapshot lists a parent with all the children it has, so nothing that was
  already running turns up later. A process no read lists any more is not asked again. A scan set keeps the handles of its
  exited children, so their pids cannot be reused while it lives. Code: `bounded.rs` `sweep_rounds`. Closing test:
  `nothing_started_under_a_pid_that_was_free_is_terminated` (your RC1 and six neighbours); it fails with the old rule.
- **F02-2** (fallback table mixes two generations): a start time read after the list counts only when it is at least 50 ms older
  than the list; any other process has none, is not terminated, and earns one more look. Code: `liveness/proc.rs`
  `start_of_listed`. Test: `a_start_read_after_the_list_counts_only_when_it_is_older_than_the_list`.
- **F02-3** (Linux: the parent forks and ends by itself during the stop): **not closed, a named limit.** It is exactly as in
  0.2.22, and of one kind with the accepted one, a parent that ended before the first look. README "Known limits" and the
  CHANGELOG now name both and say that the stop then reads as confirmed. An own process group for engine turns would take them
  out of the terminal's Ctrl-C; a mark in the children's environment is planned for a later release. If you hold the release
  for this one, say why it is worse than 0.2.22.
- **F02-4, F02-9:** both waits end after ten seconds and say that the process still runs; a deadline stop says when it could not
  read the table or gave up.
- **F02-5:** with `C3_PLUGIN_COMPAT=1` an endpoint's lab is its host's alone, as in 0.2.22 (`member_lab_in`, tested).
- **F02-6, F02-7:** every judgment whose finding is no longer canonical after a change of a link moves in the same change, in
  every mode, or the change is refused before anything is written; a refutation left behind is named. Test:
  `a_verdict_follows_the_cut_of_a_cycle`.
- **F02-8:** wontfix: no version before this one wrote `judged` or a history event's `severity`.
- **F02-10:** README, DESIGN, linux-port, the skill's reference and the CHANGELOG corrected; README has a section on the arena.

In between two reviewers of other labs read it twice (handoffs 05, 06, 08, 09); the last round ended in two ACCEPTs, its small
points are in the patch too.

**Known and accepted, not findings:** those of brief 01, and: on Windows a genuine helper that turns up only after its parent
ended by itself is left running and reported (wanted: not confirmed instead of a guess).

**Verified:** fmt, clippy `-D warnings`, all tests of `c3` and `c3-core`, the command tests that stop processes; CI of rounds 1
and 2 green on Linux (two feature sets) and Windows, the run on this commit is under way and a red one stops the release.

**Please answer:**
1. Is every answer above true in the code, and does one of them open something new?
2. Is there still a sequence in which a process that is not ours is ended, or an ordinary stop that hangs or is needlessly
   "not confirmed"?
3. Is anything in README, CHANGELOG or docs untrue about this release?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 500
words.
