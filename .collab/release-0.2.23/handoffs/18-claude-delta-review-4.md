# Release 0.2.23, round 7: diff review before the fourth acceptance pass

**Range:** `7246074...HEAD` (the patch handed to you; records under `.collab/` left out). It answers the HOLD of handoff 17.
The stop of a run: `crates/c3/src/bounded.rs` `sweep_rounds`; the checked kill that uses it: `crates/c3/src/engines/
subprocess.rs` `kill_tree_checked`. Read their comments first, they state the rules.

**What changed:**
- **F17-1** (a descendant seen as ended before the sweep, its pid and start time taken by another process): `descendant_tree`
  returns the processes it found ended, `stop_descendants` hands them to the sweep (`SweepRules.gone`). Found in the first
  table they are marked `ended` at once: never terminated, never a parent again. What that first table lists below them is the
  tree's; what names their pid later is in doubt and only reported.
- **F17-2:** a child with the very start time of the pid's next holder is in doubt (`orphans_of`, `<=`).
- **F17-3:** the start of the first other holder of a pid is remembered for the whole sweep (`next_holder`), for ended processes
  and for those that could not be checked, so its children stay its own after it has ended.
- In `kill_tree_checked`, a doubtful process is skipped as "listed already" only when the listed one is this very process; a pid
  alone is not enough, the listed one may have ended.
- **F17-4:** the CHANGELOG says what is bounded (the wait for a process to exit) and what is not (the output of an MCP command);
  it names the limit of equal pid and equal start time.

Four tests fail when the old behaviour is put back. All 1288 tests of `c3` pass on Windows, 92 process tests on Linux.

**Known and accepted, not findings:** a process that takes a pid and the very same start time without C3 having seen the first one
end; on Linux a helper whose parent ends between two looks; pids come back in a circle on Linux; `run_cli`'s output readers are
joined without a limit; an engine whose CLI prints log lines into its event stream fails as "malformed" (next release).

**Please answer:**
1. Is each answer above true in the code? Is there a sequence of reads in which a process that is not ours is terminated, or one of
   ours that was stopped before is now left running without being reported?
2. Can an ordinary stop hang or be needlessly "not confirmed" because of this round?
3. Is a sentence of the CHANGELOG entry "Fixed" untrue?

Verdict ACCEPT or HOLD. A finding needs the place in the code, the concrete sequence and what goes wrong. At most 350 words.
