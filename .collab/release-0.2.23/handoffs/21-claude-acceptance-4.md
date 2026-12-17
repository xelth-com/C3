# Acceptance of release 0.2.23, fourth pass

**Range:** `7246074...HEAD` (the patch handed to you; records under `.collab/` left out). Pass 1 read the whole release, passes 2
and 3 (briefs 10 and 16, replies 11, 12 and 17) the rounds after it. This answers your F17-1 .. F17-4. Your verdict is on the
release 0.2.23 as a whole.

**Answers by finding** (`.collab/release-0.2.23/findings.json`, with evidence):
- **F17-1** (an earlier observation that a descendant ended was thrown away): `descendant_tree` returns what it found ended, with
  the start time of the table; `kill_tree_checked` hands it to `stop_descendants`, the sweep marks those `ended` in round 0
  (`SweepRules.gone`). They are never terminated and never a parent again; what the first table lists below them is the tree's,
  what names their pid later is in doubt and reported. Your RC1 in two tests:
  `a_process_found_ended_before_the_sweep_is_never_terminated` (injected reads) and
  `a_stop_leaves_alone_what_its_caller_found_ended` (a live process in the place of the replacement goes on running; without the
  hand-over the same call ends it). The test of `descendant_tree` checks the list it returns.
- **F17-2:** a child with the very start time of the pid's next holder is in doubt (`orphans_of`, `<=`). Your RC2: row 107 in
  `processes_without_a_start_time_are_reported_in_every_round`.
- **F17-3:** the start of the first other holder of a pid is remembered for the whole sweep (`next_holder`), for ended and for
  unchecked processes. Your RC2: `the_child_of_a_later_holder_is_not_reported_when_that_one_has_ended`, both kinds.
- **F17-4:** the CHANGELOG speaks of waits for a process to exit, says that the output of an MCP command still waits for whoever
  holds it, and names the limit of equal pid and equal start time.
- Found on the way: in `kill_tree_checked` a doubtful process was skipped as "listed already" by its pid alone; now only when the
  listed one is this very process.

The tests named here fail when the old behaviour is put back. Two reviewers of other labs read this round: Muse ACCEPT without a
finding, Grok ACCEPT with one wording (F20-1, done): handoffs 19 and 20.

**Known and accepted, not findings:** those of briefs 01, 10 and 16; a process that takes a pid and the very same start time
without C3 having seen the first one end; a replacement that came and went between two reads of the table leaves the children in
doubt (reported, not ended).

**Verified:** fmt, clippy `-D warnings`, all tests of `c3` (1288) on Windows, the process tests (92) on Linux, four command test
files; CI green on the commits of rounds 5 and 6, under way on this round; a red one stops the release.

**Please answer:**
1. Is every answer above true in the code, and does one of them open something new?
2. Is there still a sequence in which a process that is not ours is ended, or an ordinary stop that hangs or is needlessly "not
   confirmed"?
3. Is anything in README, CHANGELOG or docs untrue about this release?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input, what goes wrong, and how likely that
input is on a real machine. At most 400 words.
