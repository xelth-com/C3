# Handoff 05 - Grok (grok): delta-review-grok

Date: 2026-12-16 17:25 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 39 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 48b1857f-a8a3-4399-afb9-c9c462987f43.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-965b3e0478594035aa1facbe004fe672.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27f9f-add5-74c3-996c-e69d9dbfef14` (source: events).
Brief: `.collab/tree-kill/handoffs/04-claude-diff-review-2.md` (sha256 5767c5d566aa). Reviewed: 2026313, base 2026313fa00fd1857302b51c0219b6d90cf806fc, tree sha256 3dbce12d6cfd, 0 changed files.
Bridge outcome: usable reply. Wall time: 832 s. Tokens: in 139248 (cached 719232), out 53745, reasoning 48988.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The sweep can mark the tree finished, and KillCheck.confirmed stays true, while the root is still alive and can start a helper that no later read looks for. Findings: 1 blocker, 1 major, 2 minor, 0 note (F05-1..F05-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/05-grok-delta-review-grok.reply.json`.
Raw event stream: `handoffs/05-grok-delta-review-grok.events.jsonl`.
Verbatim reply follows.

---

## 1. Foreign process

With the `Child` held, the root pid cannot be reused, and `stop_descendants` never sets `reaped_at`, so `next_start` does not apply to that root. It does apply to a taken pid that has left the table and is not held, when the new row has a creation time. The sweep test covers that case.

If the new row has no creation time, `next_start` is absent and `left_at` is `Utc::now()` after the snapshot, so `created <= reaped_at` drops nothing in that read. Every child of the reused pid with a time at or after the old process is taken.

Without a held handle, `listed_start` rejects only a start older than `started` minus the slack. A newer occupant is accepted, and `stop_tree` calls `terminate_started` with that newer time, which matches and kills it. The durable-test reaper checks the start time and then calls `kill_tree_by_pid` with no `Child`.

On registration failure an unparseable start becomes `Utc::now() - 1s`, not the `launch` instant taken before spawn. `process_start_iso` is `None` once an exit time is set, so an already-exited child always takes this path. The root is absent, the floor is that instant minus 100 ms, and there is no end cap. On Windows a process that still names the pid and started in that ~1.1 s is killed, including an orphan of the previous owner.

## 2. Confirmed while ours is alive

`alive` counts only `taken` rows. The root is in `seen` and is never taken, so a later round that takes nothing and sees no live taken pid sets `finished` while `child.kill()` has not reaped the root. `kill_tree_checked` then waits up to 10 s for the root and does not read the table again. A helper that shim starts in that window is in neither the pre-kill descendant list nor `stopped`. The poll does not discover it, `finished` stays true, and `confirmed` stays true. Panel `kill_tree` uses the same sweep (`SWEEP_ROUNDS` is 5) and then `child.wait()`. The fork tests put the parent in `taken`, not in the root slot.

## 3. Is 100 ms too little when the root has left?

No, for our own children. Creation time uses the same Windows clock as `Utc::now()`, which is taken before `spawn`, so they sit above `spawned_at - 100 ms`. The fixture keeps a 50 ms skew. It is too little only if the creation clock is more than 100 ms behind `Utc::now()`, the excluded clock step. The miss that matters is a foreign orphan inside the window, widened to ~1.1 s by the registration fallback (question 1).

## Invariants

1 fails for the registration floor and for an untimed reused pid. 2 and 3 fail for a helper forked after the sweep goes quiet. 4 holds: `KillRecord::Lost` returns before any terminate. 5 holds: reader, sweep, and root waits are capped; the detached pipe reader is the stated limit.

Not read: Linux `/proc` start-time arithmetic, `recovery_wave3a.rs` past the hunk, and the kill-record test bodies past the reaper.

---

### Findings

- **F05-1** [blocker] `crates/c3/src/bounded.rs:270`, `crates/c3/src/bounded.rs:278`, `crates/c3/src/bounded.rs:446`, `crates/c3/src/engines/subprocess.rs:1237`, `crates/c3/src/engines/subprocess.rs:1294` - sweep_rounds sets finished while the root is still alive, because the root is never in taken. kill_tree_checked then waits for that root without reading the process table again, so a helper the root starts in that window is neither killed nor polled, and KillCheck.confirmed stays true. Trigger: child.kill() has run but the root has not exited; a sweep round after round 0 takes nothing new and sees no live taken pid; the root then starts a helper and exits before the survivor poll. Evidence: read-code: tree_to_reap inserts every root pid into seen and does not emit it. alive is set only inside the taken loop. finished is set when !alive && !grew && round > 0. stop_descendants builds the root with reaped_at: None and never adds the root to taken.; read-code: The comment says a shim that outlives its children may start new processes. The code kills the root, calls stop_descendants, then root_exited_within(child, 10_000). The poll rechecks only the pre-kill descendants list and stopped. confirmed is cleared for !finished, but finished is already true.; read-code: The fork tests keep the spawning parent inside taken (pid 101). None asserts the finish condition while the unreaped root is the process that forks. Verify: Drive sweep_rounds with a root that stays listed at its original start time, a second read with no taken pid, and a third read that adds a child of the root. The sweep must not report finished before that child is terminated. Repeat through kill_tree_checked: confirmed must be false or the helper must be dead. Remedy: Count the root as live until a read shows it gone or replaced. Do not set finished on that round. After the root has exited, enumerate once more and kill or unconfirm any new row in the lineage.
- **F05-2** [major] `crates/c3/src/consult/orchestrate/mod.rs:4719`, `crates/c3/src/engines/subprocess.rs:774`, `crates/c3/src/liveness/proc.rs:1518`, `crates/c3/src/bounded.rs:136`, `crates/c3/src/bounded.rs:446` - When the registration start iso does not parse, the stop uses Utc::now() minus one second. An already-exited child always produces that iso, because process_start_iso returns None once the exit FILETIME is set. With the root absent, every Windows process that still has that parent pid and started after that floor minus 100 ms is taken, and next_start is not applied to the root. Trigger: on_running runs after the child has exited, the pid was reused from a process that left a child in the previous 1.1 s, and that child still names the dead pid as its parent. Evidence: read-code: launch is Utc::now() truncated to milliseconds just before spawn. on_running is called with process_start_iso(pid).unwrap_or_default(), not with launch.; read-code: If the exit FILETIME is non-zero, process_start_iso returns None even when the process object is still openable.; read-code: A failed RFC3339 parse becomes Utc::now() - 1s, then kill_tree_by_pid. The callback still records that the engine was stopped.; read-code: An absent root stores start: None and reaped_at: None, so the floor is spawned_at minus SPAWN_SLACK_MS and the holder/next_start test is skipped. Verify: Call tree_to_reap with one root, start None, spawned_at = now-1s, reaped_at None, and a row whose ppid is that pid and whose created time is 500 ms earlier. Assert that row is not returned. Remedy: Pass launch into the callback when the iso is empty. For an absent root, do not walk children of that pid except those started at or after the pre-spawn instant, and if any live row holds the pid apply next_start.
- **F05-3** [minor] `crates/c3/src/bounded.rs:141`, `crates/c3/src/bounded.rs:149`, `crates/c3/src/bounded.rs:242` - If a reused pid's new row has no creation time, next_start is None. left_at is Utc::now() after the snapshot, so created <= reaped_at excludes no row in that read, and every child of the reused pid started at or after the old process is terminated. Trigger: A taken or already-reaped process has left the table, the same pid is listed again with created None, and that process has children whose creation times are after the old start. Evidence: read-code: holder is any row with that pid once reaped_at is set. next_start is holder.created, and next_start.is_none_or skips the cutoff when created is None. pid_reused only disables the process-group arm.; read-code: left_at is set to Utc::now() at processing time, which is after every creation time in the snapshot just read.; inferred: NtQuery maps a zero or pre-1970 create time to None. The Toolhelp fallback maps a failed or empty process_start_iso to None, so a holder without a time is representable. Verify: Unit-test tree_to_reap with a reaped root, a holder row at that pid with created None, and a child of that pid started after the old process. The child must not be returned. Remedy: When a holder exists but its creation time is missing, take no child of that pid.
- **F05-4** [minor] `crates/c3/src/bounded.rs:404`, `crates/c3/src/bounded.rs:420`, `crates/c3-cli/tests/kill_record_durable.rs:666` - listed_start accepts any occupant that did not start before started minus the slack. stop_tree then terminate_started's the pid using the listed creation time, so a newer process that reused the pid is killed when the caller does not hold the old process. Trigger: The caller observed the start time, dropped or never held the process, and before stop_tree's enumerate a newer process received the pid. The durable-test Drop reaper does that check then kill_tree_by_pid. Evidence: read-code: listed_start returns Err only when the listed time is older than started minus SPAWN_SLACK_MS. stop_tree maps Ok(Some(at)) to terminate_started(pid, at), so at can be the new process's own start.; read-code: terminate_started kills when GetProcessTimes on the opened handle equals the created value it was given.; read-code: Drop compares process_started to the saved time and, on a match, calls kill_tree_by_pid with no Child kept open across the call. Verify: Simulate listed_start with the live row's creation time later than started: it returns Ok(Some(newer)). Passing that at into terminate_started against a real sleeper kills the sleeper. Remedy: If the caller does not hold a Child, pin the pid and require the listed time to equal the time just read. Keep treating a pre-spawn lower bound as a floor only while the Child handle is held.

### Prior findings

_(none)_

## Verdict: HOLD

The sweep can mark the tree finished, and KillCheck.confirmed stays true, while the root is still alive and can start a helper that no later read looks for.

### Blockers

- **F05-1** `crates/c3/src/bounded.rs:270`, `crates/c3/src/bounded.rs:278`, `crates/c3/src/bounded.rs:446`, `crates/c3/src/engines/subprocess.rs:1237`, `crates/c3/src/engines/subprocess.rs:1294` - sweep_rounds sets finished while the root is still alive, because the root is never in taken. kill_tree_checked then waits for that root without reading the process table again, so a helper the root starts in that window is neither killed nor polled, and KillCheck.confirmed stays true. Verify: Drive sweep_rounds with a root that stays listed at its original start time, a second read with no taken pid, and a third read that adds a child of the root. The sweep must not report finished before that child is terminated. Repeat through kill_tree_checked: confirmed must be false or the helper must be dead. Remedy: Count the root as live until a read shows it gone or replaced. Do not set finished on that round. After the root has exited, enumerate once more and kill or unconfirm any new row in the lineage.

### Unproven scenarios

- Whether a Windows process that has exited but is still held ever remains in the NtQuerySystemInformation list (this would change the registration floor from 'absent root' to listed_start Err).
- Linux start-tick ordering around next_start: a foreign child recorded one tick before the new holder would be taken; not measured.
- Whether chrono Utc::now and process FILETIME ever differ by more than 100 ms on a steady clock.

### First-run checklist (observable)

_(none)_
