# Release 0.2.23, round 8: diff review before the fifth acceptance pass

**Range:** `7b05159...HEAD` (the patch handed to you; records under `.collab/` left out). It answers the HOLD of handoff 22. The
stop of a run: `crates/c3/src/bounded.rs` (`tree_to_reap`, `sweep_rounds`), `crates/c3/src/engines/subprocess.rs`
(`descendant_tree`, `kill_tree_checked`, `left_of`), `crates/c3/src/liveness/proc.rs` (`started_held`, `identity_in`). Their
comments state the rules.

**What changed:**
- **F22-1** (Windows keeps a dead parent's pid in its children; a foreign child as old as the pid's new holder was taken): with
  `TIES_IN_DOUBT` (Windows) a process that started at the very time its parent did is not terminated; it is reported with everything
  below it (`born_with`), and the stop is not confirmed. On Linux the parent a process names is its parent and ties are usual (10 ms
  ticks): there it is taken as before. Measured on Windows: start times have 100 ns, 152 of 152 processes differ, a child started
  63 ms or more after its parent.
- The start of a root that has exited comes from its held handle (`started_held`); until now `spawned_at` less 100 ms stood in.
- **F22-2** (a failed second read counted as "gone"): one read decides (`identity_at`). Only no process, or one with another start
  time, is gone; what cannot be read is unknown, is asked again in the next round and reported when it never answers. The final
  looks of both stops follow the same rule.
- **F22-3:** `left_of` (one look after the kill) asks for every process by its own start time; only the report names a pid once.
- The CHANGELOG headline says what was fixed instead of a guarantee.

The new tests fail when the old rules are put back. All tests of `c3` pass on Windows (1293). Linux and the command tests were
not run locally on this round (the machine ran short of memory); the CI run on this commit covers both.

**Known and accepted, not findings:** a process that takes a pid and the very same start time without C3 having seen the first one
end; on Linux a helper whose parent ends between two looks; pids come back in a circle on Linux; the clock set during a run;
`run_cli`'s output readers are joined without a limit; an engine whose CLI prints log lines into its event stream fails as
"malformed" (next release).

**Please answer:**
1. Is each answer above true in the code? Is there a sequence of reads in which a process that is not ours is terminated, or one of
   ours is left running while the stop says "confirmed"?
2. Can an ordinary stop now hang or be needlessly "not confirmed", on Windows or on Linux?
3. Is a sentence of the CHANGELOG entry "Fixed" untrue?

Verdict ACCEPT or HOLD. A finding needs the place in the code, the concrete sequence and what goes wrong. At most 350 words.
