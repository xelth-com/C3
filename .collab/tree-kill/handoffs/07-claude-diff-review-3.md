# Delta review, third round: a stop takes only the processes C3 started

Read-only adversarial review of `git diff e3105a5..HEAD` (branch `feat/tree-kill`; round 2 saw 2026313).
Brief 01 in this folder has the why and the invariants 1-5; they stand. Find what is wrong; every finding:
file:line, the concrete sequence, severity. No finding is a fine answer. At most 500 words, verdict ACCEPT or
HOLD. First say for each of F05-1..4 and F06-1..5 whether it is closed.

## What changed since 2026313
- The sweep does not end while the root that was told to stop still runs (F05-1).
- Two ways to stop a tree by pid (`bounded.rs`): `stop_held_tree` (the caller holds the pid: production) and
  `stop_seen_tree` (exact start time or nothing: the tests' clean-up) (F05-4, F06-4). A held root without a
  readable start time is stopped by its held pid (F06-1).
- `on_running` gets the moment just before the spawn as a third argument; the registration failure stops by it
  (F05-2).
- A pid whose new holder has no readable start time has no children of ours (F05-3).
- Processes without a readable start time, and what is below them, are collected in every round and make the
  kill "not confirmed" (`unreadable_below`, F06-3). A foreign root has its own reason (F06-5).
- `work_isolate.rs`: every test has its own fake session id (a parallel test was taken for a run's worker).

## Known limits (do not report)
- Clock set back on Windows, or stepped on Linux, during a run or a stop.
- A helper whose own parent had already ended when the tree was first looked at is not found, on Windows as on
  Linux, and the stop may still say confirmed. This was so before; a job object / process group / subreaper is
  recorded as its own work (F03-1, F06-2).
- The reader thread of a held pipe ends with the pipe or with c3.
- Unix signals by pid right after re-reading the start time.

## Look hardest at
- A process that is not ours and is terminated.
- A stop that used to work and now hangs, runs into its rounds, or says "not confirmed" for an ordinary tree
  (a refusal blocks the next run of the task).
- Zombies on Linux in `unreadable_below` and in the "root still runs" test.
