# Acceptance of release 0.2.23, seventh pass

**Range:** `6f82753...HEAD` (the patch handed to you; records under `.collab/` left out). Pass 1 read the whole release, passes 2 to
6 (briefs 10, 16, 21, 26, 31; replies 11, 12, 17, 22, 27, 32) the rounds after it. This answers your F32-1 .. F32-4. Your verdict is on
the release 0.2.23 as a whole.

**Two rules now carry the ownership of a process:**
1. What can be known of the start of the process C3 launched is asked once, before anything is ended (`HeldRoot::find`); that value
   goes through enumeration, termination and report. A start once known stays; a missing one may be filled from a later table
   (`StartedChild::learn`), never with a time from before the spawn.
2. On Windows nothing is ended below a process whose start nobody knows. Everything that names it is reported as in doubt
   (`doubtful_children`) and the stop is not confirmed. The 100 ms allowance no longer ends anything there. On Linux the parent a
   process names is its parent; the two seconds stay.

**Answers by finding** (`.collab/release-0.2.23/findings.json`, with evidence):
- **F32-1:** rules 1 and 2, in the held stop and in the checked engine (`descendant_tree` and `stop_descendants` get the same
  `HeldRoot`). Your RC1: `the_start_of_a_held_root_is_asked_once_and_kept`: 104 born at 999.950 is neither enumerated nor ended, one
  query; with no answer at all nothing is ended and both children are reported.
- **F32-2:** `look` keeps each pid's answer for the length of one look, and `left_of` is one `look` over both lists. Your RC2: the
  fixture `a_look_after_a_kill_asks_for_each_process_by_its_own_start_time` counts the queries.
- **F32-3:** the looks after a kill go by the start time the process table gave, also where it could not be read again (`Found`).
  Same fixture: pid 112 replaced by a process started at 2012 leaves nothing.
- **F32-4:** `Stopped::incomplete` and the checked kill give every reason with every pid (`a_stop_names_all_it_could_not_do`).
- The CHANGELOG entry says both rules; no allowance is claimed for Windows any more.

Six tests fail when the old rules are put back. Two reviewers of other labs read this round (handoffs 34, 35): no path that ends a
foreign process, no second ask. F34-1 is rule 2's price, accepted. F34-2 (an empty `why` when only a survivor is left) is rejected:
the survivors travel beside the check, and `format_kill_text`, `main_kill_outcome` and `kill_check_warning` name them.

**Known and accepted, not findings:** those of briefs 01, 10, 16, 21, 26 and 31; a child put in doubt while the root's start was unknown
stays reported when a later table tells that start. The next release is planned to hold a run's processes in a Windows Job Object.

**Verified:** fmt, clippy `-D warnings`, all tests of `c3` on Windows (1301). CI run 49999572739 on 0150496, the last change of code, is
green on all three jobs: Windows and Linux with the command tests, and the Linux index job. Only records changed since.

**Please answer:**
1. Is every answer above true in the code, and does one of them open something new?
2. Is there still a sequence in which a process that is not ours is ended, or an ordinary stop that hangs or is needlessly "not
   confirmed"?
3. Is anything in README, CHANGELOG or docs untrue about this release?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input, what goes wrong, and how likely that
input is on a real machine. At most 400 words.
