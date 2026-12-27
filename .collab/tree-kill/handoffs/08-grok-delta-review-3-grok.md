# Handoff 08 - Grok (grok): delta-review-3-grok

Date: 2026-12-16 18:17 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 48 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 6fd4ad94-760d-4aea-b168-55873518935d.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-59b00ab6565e4bf189781d3a644782c6.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27fcd-6eed-7b93-aa08-adaf5f9bef9a` (source: events).
Brief: `.collab/tree-kill/handoffs/07-claude-diff-review-3.md` (sha256 232904217c24). Reviewed: 8b9ba47, base 8b9ba477779d0a9bc112ac237554acee802b3c72, tree sha256 c9c245a306e3, 0 changed files.
Bridge outcome: usable reply. Wall time: 972.6 s. Tokens: in 140323 (cached 1766400), out 64571, reasoning 59404.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - On Unix an unheld stop still terminates children of a pid reused after the signal, because that root's reaped_at stays unset for the whole sweep. Findings: 0 blocker, 1 major, 1 minor, 0 note (F08-1..F08-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/08-grok-delta-review-3-grok.reply.json`.
Raw event stream: `handoffs/08-grok-delta-review-3-grok.events.jsonl`.
Verbatim reply follows.

---

## Prior findings

- **F05-1 closed.** The sweep stays unfinished while the root row is still the process that was stopped (`bounded.rs` 312-316). A Linux zombie is stored with no start time, so it does not count as running; a zombie cannot fork.
- **F05-2 closed.** `launch` is taken before `spawn` and passed through `on_running` into `kill_tree_by_pid` on registration failure.
- **F05-3 closed.** A holder with no start time sets `next_start` to `DateTime::MIN_UTC`, so no row that names that pid is taken.
- **F05-4 closed at the gate.** `stop_seen_tree` returns unless the table still shows that exact start. The Unix sweep after the signal is finding 1.
- **F06-1 closed.** No readable start: `terminate_pid`, then the sweep.
- **F06-2 open.** A helper whose parent had already exited before the first look is still missed, and the stop can still say confirmed. `stop_descendants` passes no process group. This is the excluded limit.
- **F06-3 closed** for a live row with no start time: collected every round, not killed, and the survivor poll clears `confirmed` while it still exists. A zombie has the same table shape and is finding 2.
- **F06-4 closed** before the signal, and on Windows when the handle was not kept. The Unix sweep after a match is finding 1.
- **F06-5 closed.** `foreign_root` names that pid and stops nothing below it.

## Defects

1. **Unheld Unix stop kills the next owner's children.** `stop_seen_tree` (`bounded.rs` 461-470) signals and on Unix always enters `stop_descendants`. The root is fixed with `reaped_at: None` (526-531). The reuse cutoff in `tree_to_reap` runs only when `reaped_at` is set (137-150). After the victim is reaped and the pid is given out again, a later round terminates children of the new process that started at or after the old start. Windows returns when `terminate_started` keeps no handle; the Unix function always returns `None` (`proc.rs` 1620-1627). `kill_tree_of` is what the durable-kill reaper and `wave9_consilium` call. The sleeper test reaps only after `stop_seen_tree` returns, so the pid cannot be reused during that call. Production `kill_tree_checked` holds the `Child` across the sweep, so the hole is the unheld path.

2. **A Linux zombie is recorded as an unverified pid.** Enumerate copies `process_start_iso`, which is `None` for state `Z`, into `created` (`proc.rs` 1590-1600, 1699-1700). `unreadable_below` (174-193) lists that zombie. `kill_tree_checked` stores it with start `""` (1253-1257), then waits for the root (1258). `pid_identity` (65-74) returns Unknown for every live process when the recorded start is empty, including whoever next receives that pid. `confirmed` becomes false and the task is refused. `the_sweep_waits_for_a_root_that_still_runs` and `processes_without_a_start_time_are_reported_in_every_round` never leave a pid in the table with `created: None`.

## Not read

Signature-only `on_running` hunks in the engines after `claude.rs`. `work_isolate.rs` past the session-id rewrite. Durable-kill tests outside the reaper hunks. Nothing was executed.


---

### Findings

- **F08-1** [major] `crates/c3/src/bounded.rs:461`, `crates/c3/src/bounded.rs:530`, `crates/c3/src/bounded.rs:148`, `crates/c3/src/liveness/proc.rs:1620`, `crates/c3/src/engines/subprocess.rs:1397` - On Unix, stop_seen_tree / kill_tree_of signals the matched pid and then sweeps with that root's reaped_at left None, so after the pid is reused a later round terminates children of the new process that started at or after the old start. Trigger: kill_tree_of on a process the caller does not hold, whose parent reaps it during the sweep, and whose pid is then taken by a process that already has a child. Evidence: read-code: stop_seen_tree returns early only when cfg(windows) and terminate_started returned None; otherwise it always calls stop_descendants.; read-code: The root is built with reaped_at: None and tree_to_reap computes holder and next_start only when reaped_at is Some, so every child with ppid equal to the root and created >= the old start is taken.; read-code: Unix terminate_started always returns None, so nothing keeps the pid after the signal.; read-code: The sleeper test calls try_wait only after stop_seen_tree returns, so the pid stays unreaped for the whole sweep and the new owner's children are never present. Verify: Unit-test sweep_rounds with round 0 showing pid 100 at start T and round 1 showing pid 100 at a later start plus a child of 100; assert that child is absent from terminated. Remedy: Give the stop_descendants root the same left_at/reaped_at update taken rows get, and on Unix return before the sweep when a re-read no longer shows the exact start (as Windows does when the handle was not kept).
- **F08-2** [minor] `crates/c3/src/liveness/proc.rs:1699`, `crates/c3/src/bounded.rs:184`, `crates/c3/src/engines/subprocess.rs:1253`, `crates/c3/src/liveness/proc.rs:72`, `crates/c3/src/bounded.rs:1258` - A Linux zombie is enumerated with created None, recorded by unreadable_below, and polled with an empty start string, so a live process that reuses that pid before the survivor poll makes KillCheck.confirmed false. Trigger: An ordinary Linux tree kill whose descendant is a zombie during a sweep round, then that pid is reused after the zombie is reaped and before pid_identity runs. Evidence: read-code: Enumerate sets created from process_start_iso, and a stat line in state Z returns None, so the zombie row has created: None.; read-code: unreadable_below appends every child of a tree parent whose created is None, and the sweep keeps those pids in unknown.; read-code: Those pids are pushed with start "", then the root is waited up to 10s; pid_identity returns Unknown whenever a process exists and the recorded start is empty.; read-code: The root-still-runs test and the unreadable-start test never leave the same pid in the table with created: None. Verify: Drive kill_tree_checked's poll inputs with a descendant (pid, "") whose process_start_iso is a new process's start, and assert confirmed is false with that pid in unverified. Remedy: Do not record a zombie as an empty start. Treat state Z as gone in unreadable_below (or drop unknown pids whose pid_identity is Gone before the refusal decision) so a later owner of the pid is not an unverified member of this tree.

### Prior findings

_(none)_

## Verdict: HOLD

On Unix an unheld stop still terminates children of a pid reused after the signal, because that root's reaped_at stays unset for the whole sweep.

### Blockers

_(none)_

### Unproven scenarios

- How often a Linux CI runner reuses a pid inside the five 50 ms sweep rounds of kill_tree_of.
- Whether any consistent /proc snapshot still lists live children of a zombie; if the kernel has already reparented them, the F05-3 holder rule does not hide a live grandchild.
- Windows NtQuery CreateTime versus GetProcessTimes equality was not executed.

### First-run checklist (observable)

_(none)_
