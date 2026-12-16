# Diff review: a stop takes only the processes C3 started

Read-only adversarial review. One commit: `git diff e3105a5..58a731c` (branch `feat/tree-kill`).
Find what is wrong; do not restate what is right. Every finding: file:line, the concrete sequence
that goes wrong, severity. No finding is a fine answer.

## Why
C3 (a Rust bridge that runs vendor CLIs as child processes) stops a run's whole process tree on a
timeout, stall, kick, or budget stop. Windows reuses pids and never clears a dead parent's pid from its
children. So an orphan of an earlier owner of pid N looks like a child of our process N. The old walk
(`descendants_in`) and `taskkill /T` both went by parent pid only, so a stop could end foreign
processes (CI evidence: hundreds of system processes listed as children of a fresh `gh`).

## What changed
- `crates/c3/src/liveness/proc.rs`: `descendants_since` / `lineage` (parent pid AND started at or after
  the parent), `own_line` (this process and its ancestors, never taken), `terminate_started` (the start
  time is read through the handle that terminates).
- `crates/c3/src/bounded.rs`: `tree_to_reap` takes `never`; `sweep_rounds` takes `me` and `rounds`; new
  `stop_tree`, `stop_descendants`. `ScanChildren::stop` no longer falls back to a kill by pid when the
  process table cannot be read.
- `crates/c3/src/engines/subprocess.rs`: `kill_tree_checked` without `taskkill`, repeated looks
  (`KILL_ROUNDS`), not confirmed when the table cannot be read or things keep turning up;
  `descendant_tree` lists rows without a start time as unverified; `kill_tree_by_pid` = `stop_tree`.
- `crates/c3/src/panel/run.rs` `kill_tree`: the same routine.
- `crates/c3/src/engines/claude_auth.rs`: the probe's readers end after a limit (`Readers`).
- Test helpers stop by (pid, start time).

## Invariants that must hold
1. No process is terminated unless it is the child C3 spawned, or started at or after its parent in an
   unbroken line from that child. Never C3 itself or one of its ancestors.
2. Our own tree is still stopped whole: launcher shim -> node -> engine -> helpers, also when a parent
   in the middle has exited, and when a child is started while the stop runs.
3. "Confirmed" (`KillCheck.confirmed`) is said only when nothing of the tree is known to be left.
4. No kill without a record (`KillRecord::Lost` leaves everything alive).
5. Nothing waits without a limit.

## Known limits (do not report)
- The clock set back during a run on Windows can make a child look older than its parent; it is then
  left running (in the CHANGELOG).
- A grandchild whose intermediate parent exited BEFORE the stop's first look is not in the parent-pid
  line any more (no job object is used); this was so before.
- The Unix side signals by pid right after re-reading the start time (no pidfd).

## Look hardest at
- `stop_descendants`: the root's start from the table against `spawned_at` (2 s slack), a root that
  has exited but is still held, the time `reaped_at` gives to processes stopped in an earlier round.
- Callers of `kill_tree_by_pid` that pass `Utc::now()` (`consult/orchestrate/mod.rs`, tests).
- Whether any former case of a whole-tree kill now leaves something running and still says confirmed.
- Linux: zombies, start-time precision (10 ms), equal comparisons of start times.

Checked on Windows: clippy, 1256 library tests, the kill-record, claude, grok, kimi, guard and CI-check
tests. Linux runs in CI.

Verdict ACCEPT or HOLD. At most 500 words.
