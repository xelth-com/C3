# Release 0.2.23, round 9: diff review before the sixth acceptance pass

**Range:** `f93ebc7...HEAD` (the patch handed to you; records under `.collab/` left out). It answers the HOLD of handoff 27. The stop
of a run: `crates/c3/src/bounded.rs` (`sweep_rounds`, `look`, `stop_held_tree`, `ScanChildren::stop`),
`crates/c3/src/engines/subprocess.rs` (`left_of`, `kill_tree_checked`), `crates/c3/src/liveness/proc.rs`.

**The rule now, one for all stops:** every process the sweep ever met stays on a list (`Sweep.tree`: of the tree; `unknown`: in
doubt) and has its last word from `look`, which asks each of them once, by its own start time. Only an answer "gone" takes it off:
not the attempt to end it, not a read that failed. Alive and of the tree: a survivor; alive and nobody can tell: in doubt; unreadable:
unread. Each of these makes the stop "not confirmed".

**What changed:**
- **F27-1:** a held root without a start time gets the one of the table; used for the selection and for ties.
- **F27-2:** an entry stays when its row loses its start time; also the other way round: a process listed without a start time and
  later with one stays in doubt, unless it started after it had been seen.
- **F27-3:** `stop_held_tree` ends with a bounded look (3 s) like the others, at the child itself too; `incomplete` goes by it.
- **F27-4:** `look` replaces the two filters of the deadline stop; `left_of` uses it too.
- **F27-5:** the CHANGELOG names the 100 ms (Linux: two seconds).
- Found on the way: a failed `OpenProcess` says "gone" only for "no such pid"; a process table that could not be read to its end is an
  error, not a table with rows missing; a failed query of the root's handle is not its exit.

The new tests fail when the old rules are put back. All unit tests of `c3` pass on Windows (1299). Linux and the command tests run in
CI on this commit.

**Known and accepted, not findings:** a process that takes a pid and the very same start time without C3 having seen the first one
end; on Linux a helper whose parent ends between two looks, pids in a circle, nothing holds a pid between the read and the signal;
the clock set during a run; `run_cli`'s output readers are joined without a limit; an engine whose CLI prints log lines into its event
stream fails as "malformed" (next release).

**Please answer:**
1. Is there still a way in which a process the stop met is left running while the stop says "confirmed", or one that is not ours is
   terminated?
2. Can an ordinary stop now hang, take seconds longer, or be needlessly "not confirmed", on Windows or on Linux?
3. Is a sentence of the CHANGELOG entry "Fixed" untrue?

Verdict ACCEPT or HOLD. A finding needs the place in the code, the concrete sequence and what goes wrong. At most 350 words.
