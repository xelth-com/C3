# Handoff 08 - Grok (grok): delta-review-2-grok

Date: 2026-12-17 01:28 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 43 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 6b78c156-38f5-4d86-be63-164c3789fc81.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f27a817d2ba043a1828a71bb03473f47.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28158-8a3a-7671-8140-d7466ec04c91` (source: events).
Brief: `.collab/release-0.2.23/handoffs/07-claude-delta-review-2.md` (sha256 6c8fbbef8cb4). Reviewed: 477bd2f, base 477bd2f836cf7c5dd40acd06483708497756352b, tree sha256 d8581eff2af9, 0 changed files.
Bridge outcome: usable reply. Wall time: 913 s. Tokens: in 312356 (cached 886400), out 52753, reasoning 49417.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The stop still kills only a process it can tie to the run by parent, start time, and handle, and the one untrue sentence is the round cap, which does not let a foreign process be killed. Findings: 0 blocker, 0 major, 1 minor, 0 note (F08-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/08-grok-delta-review-2-grok.reply.json`.
Raw event stream: `handoffs/08-grok-delta-review-2-grok.events.jsonl`.
Verbatim reply follows.

---

1. No foreign process is terminated. `tree_to_reap` takes a row only with a matching parent pid, a start at or after the parent, and a start before any new holder of that pid. `terminate_started` kills only if the handle's creation time is that same instant. On Windows, a taken process that has left the table and was never held is not a parent afterwards: whatever then names its pid is reported, with the processes below it, unless it is older than the parent or not older than the present holder. A child that shared the parent's snapshot is still stopped. Ours still running while the stop says confirmed is only the accepted limits (parent already gone at the first look; on Linux, parent exited between looks and the child was reparented; a clock step makes a start look older). A Windows helper that appears only after the unheld exit stays up and the stop is not confirmed.

2. An ordinary stop confirms and does not hang. The held root pid keeps its children attributable until they exit; the next look is 50 ms later and the sweep ends on the first quiet round after round 0. Caps: 5 rounds (deadline) or 60 (kill), then at most 5 s, with 10 s for a panel member and the claude probe and 3 s to poll descendants. Not confirmed is the unheld-pid race, or a table that could not be read.

3. No change to the exit code, the wait, or a pipe. `try_wait` already returned the status; stdout and stderr were removed from the `Child` and stdin is null. The handle only reserves the pid until that `ScanChildren` drops. `within` drops it on return; a worker past the 1.5 s grace keeps it until the thread ends. A dead process with that handle still reads as gone (exit time set). `reaped_at` stays empty, so a later stop of the same set still claims orphans of the pid, which is safe while the handle is open.

4. The edited README, CHANGELOG, DESIGN and plugin sentences match the code. One sentence overstates the loop. CHANGELOG and `docs/port/linux-port.md` say a stop looks again until nothing of the tree is left. It stops at the round cap, and the deadline line then says new processes kept turning up when the same pids were only slow to exit.

Not read: unedited README, CHANGELOG and DESIGN; findings-tool tests. Not run: the suite, or a live pid-reuse race.

---

### Findings

- **F08-1** [minor] `CHANGELOG.md:76`, `docs/port/linux-port.md:43`, `crates/c3/src/bounded.rs:41`, `crates/c3/src/bounded.rs:129`, `crates/c3/src/bounded.rs:278` - CHANGELOG and docs/port/linux-port.md say a stop looks again until nothing of the tree is left. sweep_rounds stops after SWEEP_ROUNDS (5, deadline) or KILL_ROUNDS (60, kill) even when a taken process is still alive, and StopReport::lines then says new processes kept turning up. Trigger: A killed process is still PidIdentity::Alive on the last allowed round, or a new child appears on every look until the cap. Evidence: read-code: The loop breaks only when a round after round 0 takes nothing and sees nothing alive; otherwise it ends after rules.rounds. lines() emits the kept-turning-up sentence whenever finished is false and the table was read.; read-code: Both say a stop looks again until nothing of the tree is left, with no round cap. Verify: Drive sweep_rounds with fake_rules for 6 reads that keep one taken pid Alive and assert finished is false; call StopReport { table_read: true, finished: false, .. }.lines() and read the third sentence. Remedy: Say the stop looks again until a later look is empty or the round cap is hit, and word the deadline line as giving up while something of the tree was still alive.

### Prior findings

_(none)_

## Verdict: ACCEPT

The stop still kills only a process it can tie to the run by parent, start time, and handle, and the one untrue sentence is the round cap, which does not let a foreign process be killed.

### Blockers

_(none)_

### Unproven scenarios

- No live Windows run of a pid reused between an NtQuery or Toolhelp snapshot and OpenProcess.
- The c3 tests named in the brief were not executed in this consultation.
- Untouched sections of README, CHANGELOG and DESIGN, and the findings-tool tests, were not read.

### First-run checklist (observable)

_(none)_
