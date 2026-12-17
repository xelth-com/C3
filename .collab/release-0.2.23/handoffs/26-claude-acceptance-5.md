# Acceptance of release 0.2.23, fifth pass

**Range:** `7b05159...HEAD` (the patch handed to you; records under `.collab/` left out). Pass 1 read the whole release, passes 2 to
4 (briefs 10, 16, 21; replies 11, 12, 17, 22) the rounds after it. This answers your F22-1 .. F22-3. Your verdict is on the release
0.2.23 as a whole.

**Answers by finding** (`.collab/release-0.2.23/findings.json`, with evidence):
- **F22-1** (a foreign child as old as the new holder of its parent's pid): on Windows (`TIES_IN_DOUBT`) a process that started at
  the very time its parent did is never terminated, below the root or deeper; it is reported with everything below it
  (`born_with`), and the stop is not confirmed. On Linux the parent a process names is its parent and ties are usual, so it is
  taken. The start of a root that has exited is read from its held handle (`started_held`) instead of `spawned_at` less 100 ms.
  Your RC1: `a_recycled_parent_pid_makes_no_descendants` (nested tie), `a_child_as_old_as_its_parent_is_in_doubt_on_windows` (root
  level and nested, the actual termination set and the report), `a_held_child_tells_its_start_after_its_end`. The CHANGELOG
  headline says what was fixed, no guarantee. Measured here: start times have 100 ns, 152 of 152 processes differ, a child started
  63 ms or more after its parent.
- **F22-2** (a failed second read taken for an end): one read decides, with three outcomes (`identity_at`): only no process, or one
  with another start time, is gone. What cannot be read stays unknown in `descendant_tree` and in the sweep, is asked again in the
  next round under whatever parent it has then, and is reported when it never answers; the looks after the kill follow the same
  rule in both stops. Your RC2: `an_unreadable_start_time_is_not_the_end_of_a_process`,
  `a_process_that_could_not_be_asked_once_is_asked_again`.
- **F22-3:** `left_of`, one look after the kill, asks for every process by its own start time; only the report names a pid once.
  Your RC2: `a_look_after_a_kill_asks_for_each_process_by_its_own_start_time`.

The new tests fail when the old rules are put back. Two reviewers of other labs read this round (handoffs 24, 25): neither found a
fault in the code; two CHANGELOG sentences untrue for Linux (F24-1, F24-2) are corrected.

**Known and accepted, not findings:** those of briefs 01, 10, 16 and 21; on Linux the pid is read and then signalled, nothing holds
it in between; the clock set during a run; an unreadable or tied process is reported, not ended.

**Verified:** fmt, clippy `-D warnings`, all tests of `c3` on Windows (1293); CI green on the commit of this round (a700078) on
Windows and Linux, the command tests included. Only CHANGELOG and records changed since.

**Please answer:**
1. Is every answer above true in the code, and does one of them open something new?
2. Is there still a sequence in which a process that is not ours is ended, or an ordinary stop that hangs or is needlessly "not
   confirmed"?
3. Is anything in README, CHANGELOG or docs untrue about this release?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input, what goes wrong, and how likely that
input is on a real machine. At most 400 words.
