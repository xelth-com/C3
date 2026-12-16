# Design: `--apply --own-changes <code>` (2026-12-16)

## Problem
While an isolated worker runs, any change in the checkout, or a commit, fetch, branch switch or
`c3 branches --set` in ANY worktree of the repository, marks the run `tampered` and blocks `--apply`.
C3 cannot tell the coordinator's own change from a worker that broke out, so finished work has to be
carried over by hand.

## Decision
The guard stays as it is. After a refusal the coordinator can state that the NAMED changes are its own,
and the run then goes through every other check of `--apply` unchanged.

1. **The refusal names a code.** `--apply` of a tampered run still refuses. When the run can be confirmed
   (3.) the refusal lists every path, marks those the worker changed too, and prints the full command
   `c3 work --task <t> --id <run> --apply --own-changes <code>`. The code is the first 12 hex digits of
   sha256 over run id, generation and the sorted paths (length-prefixed, so two lists never give one
   text). It cannot be known without having been shown the list, and it dies when the list changes.
2. **The trusted ledger decides, not `run.json`.** The trusted row gets `tampered_paths` (written wherever
   `tampered` is set; the union over attempts) and `own_changes: {code, paths, confirmed_at}`. `tampered`
   is never cleared. One function answers "does tampering block this row": `tampered` and no
   `own_changes` whose code equals the code of the row's CURRENT paths. `run.json` mirrors both for
   `--status`. If the lists in `run.json` and in the row differ, refuse.
3. **Never confirmable** (refuse and say why; the way by hand stays): a snapshot error, an incomplete
   snapshot, an unattributed change, anything under `.git/hooks`, a row without stored paths (older than
   this version), an outcome other than `done`, or than `check_failed` whose check stopped because of the
   tampering and not because it failed.
4. **The check is not waived.** A tampered run skipped its `--check`, or stopped in it. With the code given,
   C3 runs that check once in the run's worktree, no self-fix, live snapshots before and after, outside
   the repository lock. It passes: go on. It fails: refuse, `check_failed`. The checkout changes during
   it: the new paths join the list, the old code is dead, refuse with the new one.
5. **Everything else in `--apply` stays:** scope, the verified file set and fingerprints, the comparison
   of each live file with what the worker started from (an own edit in a file the worker changed is a
   conflict, as today), the journal, the backup.
6. **Who may:** the command line only. Not offered by `c3 mcp`; refused in a C3 child like `--apply`.
   `--own-changes` without `--apply` and `--id` is refused before anything is done.
7. **Arena:** a confirmed run counts like any other applied run, not as `tampered`.
8. `--resume`, `--kick` and the quota alarm keep refusing a tampered run, confirmed or not.

## After the acceptance of 0.2.22, round 1 (panel 6412fb46)

- The check counts only for the files C3 verified when the worker ended: set, content and mode are compared right before
  and right after it. Otherwise it is not run, or its result is not kept.
- It is reserved in the ledger before anything is read for it (`own_check`: pid for messages, digest of the live
  checkout). Whoever reserved it holds an exclusive lock on a file beside the ledger until the result is in it; the system ends it
  with the process, so no pid has to be judged (round 2: F08-2, F09-4). While it is held the run is busy: a second
  confirmation, `--discard` and an overlapping worker of the task are refused (F08-1, F09-1). Only the holder reads the
  worktree and the checkout, so nothing it read is older than its reservation (F08-3, F09-2). A reservation nobody holds is
  taken over only when the digest of the checkout is still the same; else `<interrupted-check>` joins the list, never
  confirmable.
- The path of that file is nowhere stored: whoever reads a ledger derives it from that ledger and the run's generation.
  Stored, it was relative when `CODEX_HOME` was, and a C3 in another directory saw no lock (round 3: F15-1).
- The result goes into the ledger under the repository lock alone: neither another run of the task nor an unreadable
  `run.json` can keep a failure or a change out of it. While a lock cannot be had or the ledger cannot be read or written,
  the C3 that has the result keeps the reservation and tries again, without a limit and with a line every minute; stopping it is the case of
  a cut-off check (F15-2, F15-3, round 4: F20-2, F21-1).
  Its lines are written with the error ignored, because `eprintln!` panics on a closed pipe (F20-1). The one result that is given up is a pass beside a `run.json` that cannot be read.
- What the check did is one ledger write before `check.log` and `run.json`.
- The code also covers how often changes were seen (`tamper_sightings`): a listed path that changes again kills it.
- `run.json` may be behind the ledger in everything the end of a run writes, not only in the list. A confirmation that was
  not written down to its end is finished by the same command, which `--apply` prints again.
- `run.json` can name a change the ledger does not know in one case C3 causes itself: the ledger could not be written when
  an attempt ended in an artifact error. It stays the only place that says so; nothing is ever permitted on its word.
