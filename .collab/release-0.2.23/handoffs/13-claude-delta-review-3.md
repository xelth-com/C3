# Review of round 5 of release candidate 0.2.23

**Range:** `b148498...HEAD` (the patch handed to you; records under `.collab/` left out). C3 is a Rust tool with which one AI
coding session asks other models for reviews; a stop ends the reviewer's process with everything it started. This answers the
second acceptance pass: GLM-5.4 ACCEPT (F12-1, F12-2), Astra HOLD (F11-1 .. F11-5), see `.collab/release-0.2.23/findings.json`.

**The rule** (`crates/c3/src/bounded.rs`, `sweep_rounds`, `orphans_of`, `unreadable_below`). A stop ends the child C3 spawned
and what started at or after its parent in an unbroken line from it - nothing else on the machine, never C3 itself or an
ancestor of it. One rule for Windows and Linux now, `stale_parents` is gone:
- A taken process is a parent for later rounds while it is listed with its start time or C3 holds a handle on it.
- It is marked `ended` for good when it is not held and a read does not list it (or lists another start time under its pid),
  or the identity check says Gone before or after the attempt to end it. An ended one is never asked again and never a parent
  again (F11-1). What newly names its pid is reported, not terminated (`orphans_of`): not older than it, and older than the
  pid's present holder; a holder with the very same start time does not count as another one. On Unix it stays the leader of
  its process group, as before.
- The same for a process that could not be checked and has ended (F11-3), from the start of the tree on.
- Below a process in doubt only what is not older than it is reported.

**The rest:** a row of the Linux table comes from one `/proc/<pid>/stat` line (`liveness/proc.rs`, `row_from_stat`, F11-2);
two more waits after a kill end after ten seconds (`mcp/mod.rs`, `providers.rs`); a refutation left behind by a link is named in
the compat run too (`findings_tool/mod.rs`); sentences in CHANGELOG, README, `docs/port/linux-port.md`.

**Known and accepted, not findings:** the clock set back or stepped during a run; a helper whose parent ended before C3 looked,
and on Linux one whose parent started it after a look and ended before the next (named in README and CHANGELOG); a genuine
helper that turns up only after its parent ended unheld is left running and reported (wanted); Linux gives pids out in a circle,
so one does not come back within a stop or one walk of `/proc`; signals by pid on Unix right after re-reading the start time;
`run_cli`'s reader threads are joined without a limit, as in 0.2.22; macOS is not supported.

**Verified:** fmt, clippy `-D warnings` on Windows and Linux, all tests of `c3` on Windows, the process tests on Linux, the
command tests that stop processes.

**Please answer:**
1. Is there still a sequence in which a process that is not ours is terminated? Or one of ours, still running, while the stop
   says confirmed (beyond the known limits)?
2. Can an ordinary stop (nothing reused, children ending as their parent dies) now end "not confirmed" often, leave something
   running that round 4 would have stopped on Linux, or hang?
3. Is the new Linux table the same as before for every reader of it (name, parent, start time, zombie, unreadable entry)?
4. Is any changed sentence untrue?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 400
words.
