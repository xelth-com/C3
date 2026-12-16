# Handoff 12 - Grok (grok): delta-review-2-grok

Date: 2026-12-16 12:59 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 98d68753-72fb-4978-a57d-0dbea33b15c6.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f4f6666571254979aca9a84b170e8d47.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage grok :: grok-4.7 in this task's ledger; other lineage(s): openai :: gpt-6.3-astra, gemini :: gemini-4-neon-high [agy], mistral :: mistral-large-4 [vibe], zai :: GLM-5.4 [zcode]). Result thread: `01a27ea9-4b74-7810-bf16-fb392abf5f32` (source: events).
Brief: `.collab/release-0.2.22/handoffs/10-claude-delta-2.md` (sha256 fca2d6cca4ca). Reviewed: 4913106, base 4913106fbda5af326785813e6f055c454b7cfab4, tree sha256 a3804e110c5b, 0 changed files.
Bridge outcome: usable reply. Wall time: 1023.9 s. Tokens: in 145589 (cached 2444800), out 67040, reasoning 61980.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Round-2 reservation bugs are closed by reserving under the lock before any snapshot and by a process-lifetime file lock; the only extra gaps are a one-minute repository-lock timeout and an outside delete of the lock path. Findings: 0 blocker, 0 major, 1 minor, 1 note (F12-1..F12-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/12-grok-delta-review-2-grok.reply.json`.
Raw event stream: `handoffs/12-grok-delta-review-2-grok.events.jsonl`.
Verbatim reply follows.

---

## 1

F08-1 and F09-1 are fixed for the reported failure. `busy_reason` counts a held `own_check` (`reconcile.rs` 91-93), and worker admission uses `trusted_busy_runs` (`work/mod.rs` 2294, 2310). `settle` writes the ledger under the repository lock alone, so a live worker cannot drop a finished failure. A disjoint isolated worker can still be admitted under the old scope rule; that does not block the ledger write.

F08-2 and F09-4 are fixed. `is_running` is a shared lock on the lock file (`own_changes.rs` 55-66). Process exit releases `flock` / `LockFileEx`, so a reused pid does not hold the run.

F08-3 is fixed. `reserve_check` runs before `prepare_check` (`confirm` 990-1004). A second caller is refused while the lock is held and does not read the worktree.

F09-2 is fixed. The holder snapshots only after it owns the lock; `arm_check` stores that digest or records `<interrupted-check>` (692-722). An attempt that stops first keeps a non-empty digest (`give_back` 1039-1048).

## 2

One case is outside the known list. `settle` tries the repository lock six times (784-786), and each try returns after 10 seconds (`isolate.rs` 810-812). If all fail, the check outcome is dropped, the handle closes, and `own_check` stays. A retry over the same digest runs the check again, so a failure that never reached the ledger can pass later. That is not a permanent lock-out. The known orphan, a change put back during the check, a cut-off checkout change, and a crash between the two writes behave as documented.

## 3

No further way to a recorded pass or an apply. The verified set is compared before and after the check (590-622, 763). A pass is stored only with no drift, no live hits, the same row, and no refusal (854-871). `apply_run` compares fingerprints again before copying bytes (5351-5451). F09-3 and a change put back during the check remain the accepted gaps. An unreadable `run.json` blocks storing a pass; a failure and live hits are still written (801-804).

## 4

A leftover file does not hold the run: after the handle closes, the shared lock succeeds. `discard_run` unlinks only once `is_running` is false, under the repository lock (6514-6522). `release` closes, then unlinks, under that lock (113-117).

The check does not inherit the lock. Unix open sets `O_CLOEXEC`, Windows sets `inherit_handle` false, and `run_check_cmd` does not pass this file to `Command` (`work/mod.rs` 5430-5506).

Removing the path while the handle is still open does cause a second check. `NotFound` means not running (63-65). The Windows open allows delete-sharing, so a new file can be locked on its own. C3 unlinks only after close and while it holds the repository lock, so another C3 call cannot reserve in that gap. An outside delete can.

## Not read

Tests and git were not run (shell disabled). `compute_isolated_changed`, `capture_live_snapshot`, and `detect_live_tamper` were not read through.

## Requested checks

RC1: On macOS, in `/tmp`, `flock` a file `LOCK_EX`, `posix_spawn` `/usr/bin/true`, then from a second process `flock` `LOCK_SH|LOCK_NB` while the parent handle stays open. Permission: workspace-write. Observation: if the second lock is acquired, the check child can drop this reservation (question 4). Budget: one program, under a minute.

---

### Findings

- **F12-1** [minor] `crates/c3/src/work/isolate/own_changes.rs:784`, `crates/c3/src/work/isolate.rs:810` - If the repository mutation lock stays busy for the whole of settle's six attempts, the finished check is not written to the ledger, the file lock is dropped, and own_check remains. A later confirmation over the same checkout digest runs the check again, so a failure that never reached the ledger can pass on the retry. Trigger: The confirmation check has finished and every repo_mutation_lock attempt hits the 10-second busy timeout (about 60 seconds of continuous contention). Evidence: read-code: settle calls repo_mutation_lock up to six times and returns on Err before write_result. written stays false, so CheckHold is dropped without release(), leaving own_check in the ledger.; read-code: repo_mutation_lock returns the error 'repository mutation lock stayed busy for 10s' after a WouldBlock loop; it does not wait beyond that. Verify: Hold the repository mutation lock for longer than 60 seconds across race point work-own-changes-after-check, fail the gated check, release the lock, and retry --apply --own-changes on an unchanged checkout. The check counter increases by two. Remedy: Keep waiting for the repository lock until it is acquired, or write the check outcome to the ledger before giving up the reservation so a retry cannot treat the check as not run.
- **F12-2** [note] `crates/c3/src/work/isolate/own_changes.rs:65`, `crates/c3/src/work/isolate/own_changes.rs:90` - Deleting the lock path while CheckHold still has the file open makes is_running return false, and a second confirmation can create a new file at that path and run the check beside the first. C3's own unlink runs only after the handle is closed and while the repository lock is held. Trigger: Unlink or DeleteFile the path in own_check.lock during run_check_once, then start a second --apply --own-changes for the same run. Evidence: read-code: is_running opens own_check.lock by path and treats ErrorKind::NotFound as not held. A shared-lock success also means not held.; read-code: The default open includes FILE_SHARE_DELETE, so the lock file can be deleted while CheckHold's handle is open and a later create is a different file.; read-code: release and discard_run unlink only after the lock is no longer held, and both do so while the repository lock is held. Verify: On Linux, after race point work-own-changes-before-check, unlink the lock path from the ledger row and start a second confirmation. The check run counter becomes 2 while the first process is still alive. Remedy: Open the lock file without delete sharing on Windows. Treat an external unlink as a broken reservation only after the exclusive lock is taken and a nonce stored in the file still matches the ledger, so a recreated file cannot pass for the holder.

### Prior findings

_(none)_

## Verdict: ACCEPT

Round-2 reservation bugs are closed by reserving under the lock before any snapshot and by a process-lifetime file lock; the only extra gaps are a one-minute repository-lock timeout and an outside delete of the lock path.

### Blockers

_(none)_

### Unproven scenarios

- Linux and macOS runs of this commit were not executed here; the coordinator reported Windows only.
- On macOS/BSD, whether fork/exec of the check closes a duplicated flock fd and releases the parent's lock was not executed (RC1).
- A passing check with an unreadable run.json was not executed; the code treats the read error as a refusal and does not store the pass.
- A disjoint-scope isolated worker admitted during the check was not executed.

### First-run checklist (observable)

_(none)_
