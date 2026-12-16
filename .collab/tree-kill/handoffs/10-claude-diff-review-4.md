# Delta review, fourth and last round: a stop takes only the processes C3 started

Read-only adversarial review of `git diff 8b9ba47..HEAD -- crates` (branch `feat/tree-kill`), in the light of the
whole change `git diff e3105a5..HEAD -- crates`. Brief 01 in this folder has the why and the invariants 1-5, brief
07 the known limits; both stand. At most 400 words, verdict ACCEPT or HOLD; HOLD only for something that loses or
kills a process wrongly, hangs, or refuses an ordinary run. First say whether F08-1, F08-2, F09-1, F09-2, F09-4
are closed.

## What changed since 8b9ba47 (`bounded.rs`, its callers)
- `stop_seen_tree` (nobody holds the pid) gives the process to the sweep as "taken" from the start, so it is
  stopped by the same checks as any other and the next owner of its pid is left alone (F08-1 = F09-3).
- `live_table`: the process table without the rows of processes that ended already (Linux zombies, F08-2).
- A process that is listed with a start time but cannot be asked for it when it is to be stopped goes to
  `unknown`: not stopped, reported, the kill is not confirmed (F09-1). `StopReport` carries it too (F09-2).
- `stop_held_tree` returns what it could not do; the registration failure, the panel and the probe say so
  (F09-4). It looks up to `KILL_ROUNDS` (60 x 50 ms) instead of 5 times.

## Known limits (do not report), beside those of brief 07
- With an unknown start time of a held root, 100 ms before the spawn are still counted as "after it" (F09-5).
