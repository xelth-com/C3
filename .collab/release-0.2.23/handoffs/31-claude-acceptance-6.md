# Acceptance of release 0.2.23, sixth pass

**Range:** `f93ebc7...HEAD` (the patch handed to you; records under `.collab/` left out). Pass 1 read the whole release, passes 2 to
5 (briefs 10, 16, 21, 26; replies 11, 12, 17, 22, 27) the rounds after it. This answers your F27-1 .. F27-5. Your verdict is on the
release 0.2.23 as a whole.

**One rule instead of single repairs.** F27-2, -3 and -4 were one fault: a process the stop had met got lost from its report. Now
every process a sweep ever met stays on a list (`Sweep.tree`: of the tree; `unknown`: in doubt), and every stop ends with the same
bounded look at all of them (`look`, `look_until`): each is asked once per look, by its own start time, and only the answer "gone"
takes it off. Not the attempt to end it, not a read that failed. Alive, unreadable and in doubt each make the stop "not confirmed".

**Answers by finding** (`.collab/release-0.2.23/findings.json`, with evidence):
- **F27-1:** a held root without a start time gets the one of the table, kept for later rounds, used for the selection and for ties.
  Your RC1: `a_root_without_a_start_time_gets_the_one_of_the_table` (an older and a tied foreign child).
- **F27-2:** an entry stays when its row loses its start time (`a_process_whose_row_goes_blank_stays_on_the_list`), and when a row
  without one gets one later, unless that process started after the row had been seen
  (`a_process_whose_start_time_turns_up_late_stays_in_doubt`).
- **F27-3:** `stop_held_tree` ends with that look too (at most 3 s), the child itself included; `incomplete` goes by it
  (`an_attempt_to_end_a_process_is_not_its_end`, `a_held_stop_looks_at_the_child_itself`).
- **F27-4:** `look` replaces the two filters of the deadline stop; `left_of` uses it. Same test: alternating answers, one query per
  look, never on no list.
- **F27-5:** the CHANGELOG names the 100 ms (Linux: two seconds) for a start that cannot be read at all.
- Found while reading the whole stop again: a failed `OpenProcess` says "gone" only for "no such pid"; a process table that could
  not be read to its end is an error, not a table with rows missing; a failed query of the root's handle is not its exit.

The new tests fail when the old rules are put back. Two reviewers of other labs read this round (handoffs 29, 30): ACCEPT twice. Their
one finding F29-1 (`toolhelp_table` gives `Ok(empty)`) is rejected: a stop reads through `enumerate_processes_checked`, for which an
empty table is an error.

**Known and accepted, not findings:** those of briefs 01, 10, 16, 21 and 26; a process that takes a pid and the very same start time
without C3 having seen the first one end; a process that was never listed by any read. The next release is planned to hold a run's
processes in a Windows Job Object, so that ownership no longer rests on pid and time.

**Verified:** fmt, clippy `-D warnings`, all tests of `c3` on Windows (1299). CI on 792fc9d: Windows with the command tests and the
Linux index job green; the Linux default job failed in one test that asked for a file lock the moment it was dropped (a child another
test was starting held a copy, measured up to 2 ms). That test now waits; CI on this commit runs before you are asked.

**Please answer:**
1. Is every answer above true in the code, and does one of them open something new?
2. Is there still a sequence in which a process that is not ours is ended, or an ordinary stop that hangs or is needlessly "not
   confirmed"?
3. Is anything in README, CHANGELOG or docs untrue about this release?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input, what goes wrong, and how likely that
input is on a real machine. At most 400 words.
