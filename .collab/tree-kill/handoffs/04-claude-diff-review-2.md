# Delta review: a stop takes only the processes C3 started, second round

Read-only adversarial review of `git diff e3105a5..HEAD` (branch `feat/tree-kill`; the first round saw
58a731c). Brief 01 in this folder has the why and the invariants 1-5; they stand. Find what is wrong;
every finding: file:line, the concrete sequence, severity. No finding is a fine answer. At most 500 words,
verdict ACCEPT or HOLD.

## What changed since 58a731c
- `bounded.rs` `sweep_rounds`: no time cap set at the attempt to terminate. A process taken earlier may
  have children as long as it is listed or its pid is held (Windows: the handle it was terminated through
  stays open, `HeldProcess`); once it left the table, those started before the read that missed it and
  before another process got the pid (`tree_to_reap`, `next_start`). The sweep ends only when a round takes
  nothing new AND finds nothing alive. `sweep_rounds` is generic over what holds a pid.
- `stop_tree` ends the root as the process with the listed start time, not by pid alone; `listed_start`
  refuses a root that started before its spawn.
- The slack before the spawn time is 100 ms on Windows (2 s stays on Linux, whole-second boot time).
- Callers pass the real start (registration failure: `child_start`; panel: `Slot.spawned_at`, taken just
  before the spawn; tests: the start time read).

## Known limits (do not report)
- Clock set back on Windows, or stepped on Linux, during a run or a stop.
- Linux: a helper whose own parent ended before a look saw the helper gets a new parent and is not found
  (recorded as debt: process group or subreaper).
- The reader thread of a held pipe ends with the pipe or with c3.
- Unix signals by pid right after re-reading the start time.

## Look hardest at
- Any sequence in which a process that is not ours is terminated (pid reuse between two rounds, with and
  without a held handle; the 100 ms slack; `next_start`).
- Any sequence on Windows in which something of ours stays alive and `KillCheck.confirmed` is true.
- Whether 100 ms can be too little when `spawned_at` is taken just before `spawn()` and the root has
  already left the table.
