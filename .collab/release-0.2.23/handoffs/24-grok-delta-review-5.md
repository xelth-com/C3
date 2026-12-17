# Handoff 24 - Grok (grok): delta-review-5

Date: 2026-12-17 05:03 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 37 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: e152b100-77c2-4bfe-a754-1620a81b3008.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-a40fa91123504ea8b4148a5238b963aa.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2821c-bd67-7913-9e4e-ef435a21a6fb` (source: events).
Brief: `.collab/release-0.2.23/handoffs/23-claude-delta-review-5.md` (sha256 04f935acf440). Reviewed: a700078, base a7000786dd1afa4dafa4cc6a7a3d7d1975dbd95a, tree sha256 f9d22771d1f0, 0 changed files.
Bridge outcome: usable reply. Wall time: 935.2 s. Tokens: in 131641 (cached 1136384), out 68220, reasoning 64421.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The three HOLD fixes hold in the kill and confirm paths, and an ordinary stop stays bounded and confirmable; two Fixed sentences overclaim Linux. Findings: 0 blocker, 0 major, 2 minor, 0 note (F24-1..F24-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/24-grok-delta-review-5.reply.json`.
Raw event stream: `handoffs/24-grok-delta-review-5.events.jsonl`.
Verbatim reply follows.

---

## 1

The three fixes match the code.

F22-1. `TIES_IN_DOUBT` is Windows-only. `tree_to_reap` skips a row whose start equals its parent's when the flag is set, under a root and deeper. `sweep_rounds` feeds those pids through `born_with` into `doubtful`, and `unreadable_below` keeps every descendant that is not older. They are not killed. While that pid is still that process, `incomplete` and `kill_tree_checked` leave the stop unconfirmed. On Linux the flag is off, so the same tick is taken.

An exited root's start comes from `started_held` in `listed_start`, `descendants_since`, and registration. On Windows that is `GetProcessTimes`, which still works after exit. On Linux `started_held` is `process_started`, and a zombie is `None`, so `spawned_at` minus slack remains the floor.

F22-2. `identity_at` uses one answer: no process, or another instant, is gone; empty or unparseable is unknown. The sweep does not kill unknown, asks again next round, and reports it if it never answers.

F22-3. `left_of` asks with each pid's own start and emits each pid once.

No new read sequence kills a non-member, or leaves one of ours running while the stop says confirmed, beyond the accepted limits (clock stepped back, a Linux helper reparented between looks, a reused pid with the same start).

The two final looks are not one rule. The deadline stop re-reads only `terminated` via `identity_at` and copies `sweep.unknown` from the last table. The engine look uses `identity_in` (10 ms on Linux) for the enumerated list and `identity_at` for the sweep lists.

## 2

No hang, and an ordinary stop is not refused. Sweep rounds, the 5 s reap wait, the 10 s root wait and the 3 s engine poll are capped. After a successful kill the next read is gone (Windows exit time, Linux zombie), so unknown does not hold the wait. A Windows equal-start row, or a start time that never reads, waits out that cap and is not confirmed. That is F22-1 and F22-2. A real Windows child starts later than its parent.

## 3

Yes, two sentences. "Checked once more through the handle that ends it" is true on Windows (`terminate_started` reads the creation time on the handle it then terminates) and false on Linux, which re-reads `/proc` and signals the pid with nothing holding it. "Where the process table cannot be read, only the run's own process is stopped" is false for a deadline stop on Unix: `ScanChildren::stop` calls `kill_group` before the sweep even when every read fails. "Taken only when it started after its parent" matches the walk when that start is known (Linux includes the same tick). When it is missing, Linux still takes a row up to 2 s earlier.

Not read: test bodies beyond the new F22 tests, callers of `StopReport::lines` outside `bounded.rs`, CI logs.


---

### Findings

- **F24-1** [minor] `CHANGELOG.md:75`, `crates/c3/src/liveness/proc.rs:1695` - The Fixed entry says a taken process is checked again through the handle that ends it. On Linux terminate_started only re-reads process_started and then signals the pid; the pid is not held between the read and the signal. Trigger: On Linux, the process exits and its pid is reused after process_started matches and before kill -9 runs. Evidence: read-code: Linux terminate_started returns None after process_started(pid) == Some(created) and terminate_pid; there is no HeldProcess.; read-code: The Windows path reads GetProcessTimes on the same handle it passes to TerminateProcess and returns that handle.; read-code: The sentence is not limited to Windows, in a paragraph that also describes Linux. Verify: On Linux, read terminate_started and confirm it calls kill by pid with no intervening hold; the Windows function in the same file returns HeldProcess. Remedy: Say the second check is on the terminating handle on Windows, and a fresh start-time read immediately before the signal on Linux.
- **F24-2** [minor] `CHANGELOG.md:76`, `crates/c3/src/bounded.rs:615` - The Fixed entry says that when the process table cannot be read, only the run's own process is stopped. A deadline stop on Unix still signals the child's process group before the sweep, including when every table read fails. Trigger: ScanChildren::stop on Unix with live_table returning Err, and a descendant still in the child's process group. Evidence: read-code: kill_group(child.id()) and child.kill() run for every held child before the sweep; the first.is_err branch calls kill_group again for reaped roots.; read-code: kill_group is kill -9 of the process group on Unix and a no-op on Windows.; read-code: A failed table read continues the sweep without taking rows, so finished stays false, but the group signal has already been sent. Verify: On Linux, run a registered child that forks a same-group grandchild, force enumerate_processes_checked to fail, and see whether the grandchild dies while the stop reports the table unread. Remedy: Say that on Unix the child's process group is still signalled when the table cannot be read, and that the stop is not confirmed.

### Prior findings

_(none)_

## Verdict: ACCEPT

The three HOLD fixes hold in the kill and confirm paths, and an ordinary stop stays bounded and confirmable; two Fixed sentences overclaim Linux.

### Blockers

_(none)_

### Unproven scenarios

- Whether NtQuery CreateTime and GetProcessTimes can differ for one live process; a mismatch would make identity_at say Gone and descendant_tree mark the row <gone> without killing it.
- Whether a real Windows child can share its parent's 100 ns FILETIME; the brief's measurement was not rechecked.
- How often a Linux pid can be reused between process_started and kill -9 inside terminate_started.

### First-run checklist (observable)

_(none)_
