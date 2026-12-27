# Acceptance of release 0.2.23

**Range:** `v0.2.22...HEAD` of this repository; the patch handed to you holds the code and the texts and leaves out the review
records under `.collab/`. C3 is a Rust tool with which one AI coding session asks other models for reviews (`c3 consult`)
and lets them do work in isolated worktrees (`c3 work`).

**Three changes. The first carries the risk; please spend most of your time there.**

**1. A stop ends only processes C3 started.** Windows reuses pids and never clears a dead parent's pid from its children, so
the old walk by parent pid, and `taskkill /T`, could end foreign processes. Code: `crates/c3/src/liveness/proc.rs`
(`descendants_since`, `lineage`, `own_line`, `terminate_started`), `crates/c3/src/bounded.rs` (`sweep_rounds`, `tree_to_reap`,
`stop_held_tree`, `stop_seen_tree`), `crates/c3/src/engines/subprocess.rs` (`kill_tree_checked`), the callers in `panel/run.rs`
and `consult/orchestrate/`. Invariants:
- Nothing is terminated unless it is the child C3 spawned or started at or after its parent in an unbroken line from that
  child; never C3 itself or an ancestor of it. The start time is read through the handle that terminates.
- Our own tree is still stopped whole, also when a parent in the middle has exited or a child starts during the stop.
- "Confirmed" is said only when nothing of the tree is known to be left. No kill without a record. No wait without a limit.

**2. Who is asked.** The usefulness marks no longer weigh in the draw of reviewers (`RouterContext.neutral`,
`crates/c3/src/router/mod.rs`; `panel/plan.rs`, `router/replay.rs`), and the seat of a lab is drawn among its entries
(`panel/routing.rs`, `LabModel`). Invariants: one seat per lab, the upper tier, reserves, `on_request`, the coordinator's lab
rule and the acceptors' own draw are untouched; old records replay under their rule (`ext.c3.weighs`, `seating.lab_model`);
with `C3_PLUGIN_COMPAT=1` the draw is the plugin's.

**3. The arena, stage 1, local only.** `c3 findings --severity` records the judge's severity with evidence, `c3 arena` rates
the reviewers from it (`crates/c3-core/src/arena.rs`, `crates/c3/src/arena.rs`, `crates/c3/src/findings_tool/mod.rs`; design:
`.collab/arena/design.md`). Invariants: one problem has one verdict, kept at its canonical finding; commands that have nothing
to do with the arena behave as before; nothing is sent.

**Known and accepted, not findings:** the clock set back (Windows) or stepped (Linux) during a run; a helper whose own parent
had ended before the stop first looked is not found, and the stop may still say confirmed (as before, recorded as debt); Unix
signals by pid right after re-reading the start time; with an unknown start time of a held root 100 ms before the spawn count
as "after it"; strong and small models of one lab on one plan have the same chance until the arena has cases; an older C3
reports a difference when it replays a new record; the judge can be wrong; macOS is not supported.

**Verified:** fmt, clippy `-D warnings`, CI of the same code on Linux (two feature sets) and Windows; each change read by two
reviewers of other labs until both said ACCEPT (`.collab/tree-kill`, `.collab/lab-draw`, `.collab/arena`,
`.collab/neutral-draw`, each with its `findings.json`); old panel records replayed without a difference; this panel itself runs
from the candidate's binary.

**Please answer:**
1. Is there a sequence in which a process that is not ours is ended, or one of ours stays alive while the stop says confirmed
   (beyond the known limits), or an ordinary stop that hangs or wrongly blocks the next run?
2. Can the new draw seat or shut out a reviewer against the rules above, or does any record replay wrongly?
3. Can `c3 findings` lose, duplicate or misplace a verdict, or refuse something it accepted in 0.2.22?
4. Is anything in README, CHANGELOG, `plugin/skills/` or `docs/` untrue about these changes?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 700
words.
