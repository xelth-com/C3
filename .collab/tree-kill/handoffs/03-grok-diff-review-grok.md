# Handoff 03 - Grok (grok): diff-review-grok

Date: 2026-12-16 16:47 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 48 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: e46b3c19-97eb-472a-9524-af2c49126369.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-0e9187d289aa49659de6aa65b1cc6d2f.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27f7b-9715-7b63-8982-a1d7ef82cc2a` (source: events).
Brief: `.collab/tree-kill/handoffs/01-claude-diff-review.md` (sha256 43f039e45132). Reviewed: 58a731c, base 58a731c1f1b87abd1c3fe7615d9987df578d191e, tree sha256 eb5dfef712b2, 0 changed files.
Bridge outcome: usable reply. Wall time: 940.5 s. Tokens: in 187625 (cached 1660288), out 63453, reasoning 57156.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The recycled-pid kill is closed when the root is still listed, but a child reparented during the sweep can be confirmed gone, and the registration-failure kill anchors its cutoff at Utc::now(). Findings: 0 blocker, 2 major, 3 minor, 1 note (F03-1..F03-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/03-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

### 1
A row is killed only when it started at or after its parent, and `terminate_started` checks that start on the handle it uses. `own_line` keeps this process and its ancestors out of the sweep. That closes the reported failure: an old tree glued to a recycled pid, and `taskkill /T`. Leftovers: the root itself is still `terminate_pid`'d with no start check (finding #4); a root missing from the table is accepted back to `spawned_at` minus 2s on Windows (finding #3); on Linux the same 10 ms tick compares equal and equality is accepted (finding #5).

### 2
The checked kill passes the pre-spawn `launch` and looks again. On Windows a child whose parent died after the first look is still found (the parent pid stays, and `created <= reaped_at`). A child forked during the stop and reparented before the next look is missed. `stop_descendants` supplies a group function that returns none, and engine spawns are not put in their own group, so the group walk `ScanChildren::stop` uses does not run here. The next round is empty, `finished` is set, and the kill is confirmed (finding #1). Registration failure calls `kill_tree_by_pid(pid, Utc::now())` and clears `child_start`. With the root already gone from the table, the cutoff is now minus 2s, so an older child stays up and the note says the engine was stopped (finding #2).

### 3
Confirmed is cleared for an unread table, an unfinished sweep, an unreadable start in the first list, or a pid that is still the recorded process. It remains set when a later round finds no acceptable row, which is finding #1. The late-grandchild sweep test builds rows at Unix time 1001 while `reaped_at` is `Utc::now()`, so the cap accepts every fixture child (finding #6).

### 4
`KillRecord::Lost` returns before `child.kill` and before `stop_descendants`. Holds.

### 5
Sweep rounds, the reap wait, the 10s root wait, the 3s survivor poll, and the probe readers (5s after exit, 2s on the timeout path) are bounded. A reader still blocked on a pipe is detached. Holds.

Not read in full: `proc.rs` below the start-time and terminate helpers, the kill-record tests beyond one assertion edit, and the durable-kill tests beyond the reaper.

## Requested checks
RC1. Working directory: repository root. Permission: workspace-write. Budget: one Linux run, under two minutes. Procedure: spawn `sh -c 'sleep 60 & exec sleep 5'` as an ordinary child (no new process group), call `kill_tree_checked` once the grandchild exists, and print `KillCheck.confirmed` plus whether that grandchild is alive afterward. Observation that settles finding #1: the grandchild is alive and `confirmed` is true.

---

### Findings

- **F03-1** [major] `crates/c3/src/bounded.rs:399`, `crates/c3/src/bounded.rs:231`, `crates/c3/src/engines/subprocess.rs:1282`, `crates/c3/src/engines/subprocess.rs:1294` - On Unix, a child forked after the first look and reparented before the next look is left running, and kill_tree_checked still reports the kill confirmed. stop_descendants never consults the process group, and engine spawns are not given their own group, so the ppid walk is the only net. Once that child is gone from the walk the next round is empty, finished is set, and the child is in neither the first descendant list nor the stopped list, so the survivor poll does not see it. Trigger: During a checked kill, an intermediate parent forks a helper and then exits in the 50 ms gap before the next process-table read, so the helper's ppid is init (or a subreaper) by the time of that read. Evidence: read-code: stop_descendants calls sweep_rounds with a group function that always returns None.; read-code: A row is taken only when its ppid is the parent (or a taken ancestor). An empty later round sets finished.; read-code: confirmed starts true and is cleared for an unfinished sweep, but a reparented new child is not added to unknown, alive, or stopped.; read-code: process_group(0) is set for ScanChildren registrations. A search of subprocess.rs shows no process_group call on the engine spawn. Verify: Add a sweep_rounds fixture whose round 0 contains parent 101 under root 100, and whose round 1 contains child 102 with ppid 1 and a start after 101. Assert 102 is absent from terminated and finished is true; kill_tree_checked would then confirm. Remedy: Spawn the engine launcher in its own process group, as run_registered does, and pass the real group_of into stop_descendants for that group only. Until then, leave confirmed false when a parent seen in an earlier round has left the table and its group was not swept.
- **F03-2** [major] `crates/c3/src/consult/orchestrate/mod.rs:4738`, `crates/c3/src/bounded.rs:143`, `crates/c3/src/engines/subprocess.rs:774` - When the registration write fails, the callback kills with Utc::now() and then clears child_start, which it just recorded. If the launcher pid is already absent from the table, stop_descendants cuts descendants off at now minus 2s. A child started more than 2s earlier is left alive, and the pending note says the engine was stopped. Trigger: on_running's pending write fails after the launcher has exited (a short-lived .cmd or shell shim) and more than 2s after its children were created. The turn still holds the handle, so the pid is not reused, but the root row is gone. Evidence: read-code: On write failure it calls kill_tree_by_pid(child_pid, Utc::now()), sets child_start_time to empty, and notes that the engine was stopped.; read-code: The callback is invoked synchronously with the Child still in scope and is given process_start_iso of that pid.; read-code: stop_descendants stores reaped_at None and, when the pid has no created time in the table, uses spawned_at minus SPAWN_SLACK_SECS (2) as the cutoff.; inferred: On Windows a held exited process reads as gone once its exit FILETIME is set, so the root is missing from the table and the slack cutoff is what the walk uses. Verify: In a lib test, call stop_descendants with spawned_at = Utc::now(), a table that has no row for the root, and one child with that ppid created 3s earlier, and same always true. The child is absent from the returned list. Remedy: Pass the captured child_start instant when it is non-empty. When it is empty, pass the pre-spawn launch time from the turn. Do not pass Utc::now().
- **F03-3** [minor] `crates/c3/src/bounded.rs:49`, `crates/c3/src/bounded.rs:143` - The 2s spawn slack, justified for Linux btime whole seconds, is also applied on Windows whenever the root has no table start. A stale child of the previous owner of that pid, started up to 2s before spawned_at, is then eligible to be killed. Trigger: The root has exited and is absent from the Windows table, the caller still holds the pid, and a foreign process with that ppid started inside the 2s before spawned_at. Evidence: read-code: SPAWN_SLACK_SECS is 2 and is subtracted whenever StartedChild.start is None, with no platform split.; read-code: stop_descendants sets start from the table row only, so a missing row forces the slack path and leaves reaped_at None, which puts no upper bound on the stale ppid. Verify: Unit-test tree_to_reap with a root whose start is None, spawned_at = T, and a row ppid = root created at T minus 1s. It is returned today; on a Windows-only zero slack it would not be. Remedy: Use the 2s slack only for start times built from Linux btime. On Windows, when the root row is missing, cut off at the captured creation time with no extra slack.
- **F03-4** [minor] `crates/c3/src/bounded.rs:365`, `crates/c3-cli/tests/wave9_consilium.rs:420` - stop_tree kills the root with terminate_pid before any start-time check. wave9_consilium calls kill_tree_by_pid with Utc::now() on a detached pid taken from a status file, which the test does not hold, so a pid reused since that read is killed, and if the new process is listed its recent children are swept with it. Trigger: The detached background exits and the pid is recycled between the status read and kill_tree_by_pid. Evidence: read-code: stop_tree enumerates, then terminate_pid(pid), then stop_descendants. terminate_pid only refuses pid 0 and this process.; read-code: The test reads pid from the detached status file and calls kill_tree_by_pid(pid, Utc::now()) with no Child handle and no recorded start. Verify: Replace the wave9 call with a pid that has already exited and been reused by a sleeper, and observe the sleeper die. Remedy: Have stop_tree call terminate_started with the table start when the row exists, and require callers that do not hold the handle to pass a recorded start and skip the kill when still_same is false. Point the wave9 test at that start.
- **F03-5** [minor] `crates/c3/src/bounded.rs:147`, `crates/c3/src/bounded.rs:161`, `crates/c3/src/liveness/proc.rs:1764` - Parent and child start times are compared with created < start and created >= parent_start, so an equal stamp is treated as this tree. Linux start times are quantized to 10 ms (USER_HZ 100), so a foreign process that shares the parent's tick and still names that pid as its parent is killed with the tree. Trigger: A stale ppid heir and the new root both start inside the same 10 ms tick, and the root is listed so the table start is the cutoff. Evidence: read-code: Rows strictly older than the root are skipped; an equal created time is inserted and then walked with created >= parent_start.; read-code: start_iso_from_stat converts ticks with USER_HZ 100, so distinct starts inside one tick format as the same instant. Verify: Unit-test tree_to_reap with a root created at tick T and a foreign row with the same created, ppid equal to the root. The foreign pid is in the result. Remedy: State the equal-tick window beside the clock-setback limit. Closing it without missing a real same-tick child needs the process group or a job object from finding #1.
- **F03-6** [note] `crates/c3/src/bounded.rs:245`, `crates/c3/src/bounded.rs:989` - The test that a grandchild forked after a read is caught builds every row at Unix time 1001, while sweep_rounds stamps reaped_at with Utc::now(). created <= reaped_at is therefore true for every fixture child, so the test does not prove the cap. That stamp is also left at the first terminate attempt, so a child born after a failed attempt stays over the cap on every later round. Trigger: A sweep fixture, or a live parent that survives the first terminate_started, then forks before a later attempt succeeds. Evidence: read-code: After terminate, the process is pushed with reaped_at Some(Utc::now()) and is not pushed again, so the stamp does not move.; read-code: row() uses from_timestamp(at, 0) and the late-grandchild fixture uses 1001, about 1970, which is always <= Utc::now(). Verify: Replay a_grandchild_forked_after_a_read with the late child's created set to Utc::now() plus 1s and assert whether it is terminated. Remedy: Add that fixture. Advance reaped_at on each terminate attempt so a child born after a failed attempt remains eligible.

### Prior findings

_(none)_

## Verdict: HOLD

The recycled-pid kill is closed when the root is still listed, but a child reparented during the sweep can be confirmed gone, and the registration-failure kill anchors its cutoff at Utc::now().

### Blockers

_(none)_

### Unproven scenarios

- No process was spawned. Finding #1 is the control flow; RC1 is the execution that would show a live grandchild with confirmed true.
- Whether a registration write can actually exceed 2s was not timed. The cutoff math holds whenever the root row is missing and spawned_at is Utc::now().
- NtQuery CreateTime and GetProcessTimes were not compared here. The new terminate_started test is reported to have passed on Windows, which requires those two reads to match for a normal child. If they ever diverge, still_same drops the row, descendant_tree labels it <gone>, and confirmed can be set while it runs.
- The frozen reaped_at cap was not executed against a clock near now.

### First-run checklist (observable)

_(none)_
