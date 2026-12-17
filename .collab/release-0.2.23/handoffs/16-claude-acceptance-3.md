# Acceptance of release 0.2.23, third pass

**Range:** `b148498...HEAD` (the patch handed to you; records under `.collab/` left out). Pass 1 read the whole release, pass 2
(brief 10, replies 11 and 12) rounds 2 to 4: one ACCEPT, one HOLD with F11-1 .. F11-5. This is the answer to those. Your
verdict is on the release 0.2.23 as a whole.

**Answers by finding** (`.collab/release-0.2.23/findings.json`, with evidence):
- **F11-1** (an ended process taken back by pid and equal start time): a taken process that is not held is marked `ended` for
  good as soon as a read does not list it, lists another start time under its pid, or the identity check says Gone - before or
  after the attempt to end it. It is never asked again and never a parent again. What newly names its pid is reported, never
  terminated; a holder with the very same start time does not count as another process, so its children are in doubt too. One
  rule for Windows and Linux; the flag `stale_parents` is gone. `bounded.rs`: `sweep_rounds`, `orphans_of`. Test:
  `a_process_found_ended_is_never_taken_back` (your RC1).
- **F11-2** (Linux: parent and start time from two reads): name, state, parent and start time of a row come from one
  `/proc/<pid>/stat` line. `liveness/proc.rs` `row_from_stat`, with a test on a fixed line and one on the live table.
- **F11-3** (an unchecked parent whose pid is another's by now): what names that pid, is older than the new holder and not older
  than the tree is reported with everything below it. Test: `processes_without_a_start_time_are_reported_in_every_round`
  (your RC3, both orders, and a process older than the tree).
- **F11-4:** the notice on a refutation left behind is printed in the compat run too.
- **F11-5:** CHANGELOG, README and `docs/port/linux-port.md` say "by itself or stopped by C3".
- F12-1, F12-2 (GLM): two more waits after a kill end after ten seconds (`mcp/mod.rs`, `providers.rs`); the texts name the
  compat run as the exception of the neutral draw.

The two tests of the stop fail when the old behaviour is put back. Two reviewers of other labs read round 5 and said ACCEPT: Grok
without a finding (handoff 14); MiniMax's reply is whole in its event stream, but C3 rejected the stream because that CLI
printed log lines after the answer (handoff 15). Its points: the boot time is read again when the one read at the start of the
table fails (done), and a test for the process group of an ended process (done).

**Known and accepted, not findings:** those of briefs 01 and 10; Linux gives pids out in a circle, so one does not come back
within a stop or one walk of `/proc`; `run_cli`'s reader threads are joined without a limit, as in 0.2.22; an engine whose CLI
prints log lines into its event stream fails as "malformed", as in 0.2.22 (next release).

**Verified:** fmt, clippy `-D warnings` on Windows and Linux, all tests of `c3` on Windows, the process tests on Linux, four
command test files; CI green on round 4, the run on this commit is under way and a red one stops the release. Live with the
binary of round 4: MiniMax and Grok stopped by a 12 s timeout, both stops confirmed, every other process of the machine intact.

**Please answer:**
1. Is every answer above true in the code, and does one of them open something new?
2. Is there still a sequence in which a process that is not ours is ended, or an ordinary stop that hangs or is needlessly "not
   confirmed"?
3. Is anything in README, CHANGELOG or docs untrue about this release?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 400
words.
