# Release 0.2.23, round 10: diff review before the seventh acceptance pass

**Range:** `6f82753...HEAD` (the patch handed to you; records under `.collab/` left out). It answers the HOLD of handoff 32. The stop
of a run: `crates/c3/src/bounded.rs` (`HeldRoot`, `doubtful_children`, `tree_to_reap`, `sweep_rounds`, `look`, `stop_held_tree`),
`crates/c3/src/engines/subprocess.rs` (`descendant_tree`, `left_of`, `left_alive`, `kill_tree_checked`),
`crates/c3/src/liveness/proc.rs` (`descendants_since`).

**Two rules now carry it:**
1. What can be known of the start of the process C3 launched is asked ONCE, before anything is ended (`HeldRoot::find`), and that
   value goes through enumeration, termination and report. A start once known stays; a missing one may be filled from a later table
   (`StartedChild::learn`), not with a time from before the spawn.
2. On Windows nothing is ended below a process whose start nobody knows (`TIES_IN_DOUBT`): everything that names it is reported as in
   doubt (`doubtful_children`), and the stop is not confirmed. The 100 ms allowance no longer ends anything there. On Linux the
   parent a process names is its parent; the two seconds stay.

**Answers by finding:**
- **F32-1:** rules 1 and 2; `the_start_of_a_held_root_is_asked_once_and_kept` (Astra's RC1: 104 born at 999.950 is neither enumerated nor
  ended; one query; no answer at all: nothing ended, both reported).
- **F32-2:** `look` keeps each pid's answer for the length of one look; `left_of` is one `look` over both lists. The fixture counts.
- **F32-3:** the looks after a kill go by the start time the process table gave, also where it could not be read again (`Found`).
- **F32-4:** `Stopped::incomplete` gives every reason with every pid; `a_stop_names_all_it_could_not_do`. `kill_tree_checked` too.

The new tests fail when the old rules are put back. All unit tests of `c3` pass on Windows (1301); Linux and the command tests run in CI
on this commit.

**Known and accepted, not findings:** a process that takes a pid and the very same start time without C3 having seen the first one end;
a process no read ever listed; on Linux a helper whose parent ends between two looks, and nothing holds a pid between the read and the
signal; the clock set during a run; a child put in doubt while the root's start was unknown stays reported when a later table tells that
start; `toolhelp_table` may give `Ok(empty)`, which `enumerate_processes_checked` turns into an error (F29-1, rejected).

**Please answer:**
1. Is there still a place where a stop asks the same thing twice and goes by the worse answer, or a sequence in which a process that is
   not ours is ended?
2. Can an ordinary stop now leave something of its own running that it ended before, hang, or be needlessly "not confirmed", on Windows or
   on Linux?
3. Is a sentence of the CHANGELOG entry "Stopping a run no longer ends ..." untrue?

Verdict ACCEPT or HOLD. A finding needs the place in the code, the concrete sequence and what goes wrong. At most 350 words.
