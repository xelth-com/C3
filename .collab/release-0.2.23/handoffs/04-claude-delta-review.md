# Review of round 2 of release candidate 0.2.23

**Range:** `0a7fece...HEAD` (the patch handed to you; records under `.collab/` left out). C3 is a Rust tool with which one AI
coding session asks other models for reviews. The acceptance of 0a7fece ended in one ACCEPT and one HOLD (findings F02-1 ..
F02-10 and F03-1 .. F03-6 in `.collab/release-0.2.23/findings.json`). This change answers them.

**The rule that carries the risk** (`crates/c3/src/bounded.rs`, `sweep_rounds`). A stop ends the child C3 spawned and what
started at or after its parent in an unbroken line from it - nothing else on the machine, never C3 itself or an ancestor.
Windows never clears an ended parent's pid from its children and gives pids out again at once. New:
- A process taken in some round that ended by itself before C3 held a handle on it is a parent only for what started before
  the last read that still listed it (`Taken.listed_at`). What names its pid and started later is **reported, never
  terminated** (`doubtful` -> `unreadable_below` -> `Sweep.unknown`), with everything below it; when the pid has a new holder,
  only what started before that holder. On Linux (`stale_parents: false`) the old rule stays: an orphan gets a new parent at
  once, so what still names the pid is its own.
- `Sweep.unknown` carries pid and start time, and at the end only those still listed and not terminated remain.
- The fallback table (`liveness/proc.rs`, `toolhelp_table`) reads start times after the list: only one clearly older than
  the list counts (`start_of_listed`), any other is "unreadable".
- `kill_tree_checked` (`engines/subprocess.rs`) records such a process as unverified with its start time and says "whether
  pid N belongs to the stopped tree cannot be told".
- `stop_held_tree` ends the child by its held pid also when its start time lies before its spawn (clock set back).
- No wait without a limit in `panel/run.rs` `kill_tree` and `engines/claude_auth.rs`; a deadline stop says when it was blind.

**The rest:** a judgment moves with the canonical finding when a link of a stored cycle is cut, in every mode, or the change is
refused before anything is written (`findings_tool/mod.rs`, `apply_change`); with `C3_PLUGIN_COMPAT=1` an endpoint's lab is
its host's alone (`panel/plan.rs`, `member_lab`); README, CHANGELOG, `docs/`, the skill's reference corrected.

**Known and accepted, not findings:** the clock set back or stepped during a run; a helper whose parent ended by itself before
C3 looked, and on Linux also one whose parent started it and ended while C3 was stopping the run: not found, the stop still
says confirmed (as in 0.2.22; now in README and CHANGELOG); a foreign value under `judged` or a history event's `severity` is
refused like any broken field (no version wrote them before); macOS is not supported.

**Verified:** fmt, clippy `-D warnings`, all tests of `c3` and `c3-core`, the command tests that stop processes; a test for
every fixed finding; the three tests of the stop, the fallback table and the cut cycle fail when the old rule is put back.

**Please answer:**
1. Is there still a sequence in which a process that is not ours is terminated? Or one of ours, still running, while the stop
   says confirmed (beyond the known limits)?
2. Can an ordinary stop now end "not confirmed" without need, hang, or lose a process it used to report?
3. Can `apply_change` lose, duplicate or misplace a judgment, or refuse an ordinary change?
4. Is any sentence in README, CHANGELOG or docs untrue?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 500
words.
