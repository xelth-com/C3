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
