# Handoff 29 - Grok (grok): delta-review-6

Date: 2026-12-17 05:51 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 45 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 37 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 9ab4c8b9-ad25-449c-a5df-67b951245481.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-8a44d9953e2342b697ee918b86a26126.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28246-5a1f-7fa0-82fb-59cb907a4a10` (source: events).
Brief: `.collab/release-0.2.23/handoffs/28-claude-delta-review-6.md` (sha256 6b492dfadb76). Reviewed: 792fc9d, base 792fc9d68ab31ee7c3880bc7c18e227175b097d2, tree sha256 08e68aff785c, 0 changed files.
Bridge outcome: usable reply. Wall time: 1129.6 s. Tokens: in 127635 (cached 1279872), out 72957, reasoning 69407.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The five HOLD items are closed, and an ordinary stop neither confirms over a process it has listed nor waits longer once that list is gone. Findings: 0 blocker, 0 major, 1 minor, 0 note (F29-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/29-grok-delta-review-6.reply.json`.
Raw event stream: `handoffs/29-grok-delta-review-6.events.jsonl`.
Verbatim reply follows.

---

## 1
No. A process the stop has listed stays until `look` returns `PidIdentity::Gone`, and the new selection does not take a foreign child.

A held root with no start copies its own row's creation time before the walk (`r.start = r.start.or(listed)`). That value is the age floor and the Windows tie, so a child older than the root, or tied with it, is not killed. A met row that loses its creation time stays in `unknown` (`created == c || created.is_none()`). A blank row that later shows a time stays in doubt unless that time is more than `SPAWN_SLACK_MS` after the sighting (100 ms on Windows, 2 s elsewhere). `look` asks once; only Gone drops the pid. `stop_held_tree` runs that look and `incomplete` follows `left`, not the kill attempt. `left_of` uses the same result. `OpenProcess` is gone only for error 87. A `Process32NextW` or Linux `read_dir` failure is `Err`, and a failed round does not clear `unknown`.

The brief's accepted limits are unchanged (unseen Linux helper, same pid and same start with no observed exit, clock change). Finding #1 is a fallback empty table; those children never enter the list.

## 2
No hang. `look_until` returns when `alive` and `unread` are both empty, otherwise at `until`: 3 s after a held-tree sweep, or the deadline's existing 5 s reap budget. An ordinary stop whose processes are already gone returns on the first look. `unsure` does not extend the wait and still blocks confirmation. A `try_wait` error other than Unix `ECHILD` (10) is not an exit, so only a persistent error burns the 10 s root budget in `kill_tree_checked` or the panel and then leaves the root unconfirmed.

## 3
No untrue sentence in the Fixed stop entry. "from 100 ms, on Linux two seconds, before the launch" is `SPAWN_SLACK_MS`, and only while the launched process's start is still unknown. The same tick still counts only off Windows (`TIES_IN_DOUBT`). A failed identity read stays unread; a failed table read does not drop `unknown`.

Not read: the rest of 0.2.23, the NT structure layout, and the tests were not run.


---

### Findings

- **F29-1** [minor] `crates/c3/src/liveness/proc.rs:1294`, `crates/c3/src/liveness/proc.rs:1336` - If NtQuerySystemInformation fails and Process32FirstW then returns 0, toolhelp_table still returns Ok(empty). A deadline sweep that sees only that empty table sets finished, look sees nobody, and StopReport::lines is empty while children of the killed root still run. Those children were never listed. Trigger: The NT process query fails, CreateToolhelp32Snapshot succeeds, and Process32FirstW returns 0 for any error other than a truly empty snapshot. Evidence: read-code: Process32NextW failure other than ERROR_NO_MORE_FILES returns Err, but Process32FirstW == 0 skips the loop, closes the snapshot, and returns Ok(out) with out still empty.; read-code: An Ok table is a successful read. On a later round, an empty table with nothing alive and nothing new sets finished. unknown.retain keeps nothing that the empty table does not list.; inferred: tree and unknown are then empty, so look adds no survivors and lines() stays empty when table_read is true. Verify: On Windows, force the NT query to fail and Process32FirstW to return 0, call the toolhelp reader, and assert it is Err rather than Ok(empty). A deadline stop fed only that result must not produce an empty StopReport::lines while a child of the root still exists. Remedy: If Process32FirstW returns 0, read GetLastError and return Err for every code other than ERROR_NO_MORE_FILES, the same way Process32NextW already does. Do not return Ok with an empty vector.

### Prior findings

_(none)_

## Verdict: ACCEPT

The five HOLD items are closed, and an ordinary stop neither confirms over a process it has listed nor waits longer once that list is gone.

### Blockers

_(none)_

### Unproven scenarios

- The reported 1299 Windows tests and the Linux CI run were not executed.
- OpenProcess error 87 was not observed on a live process; the mapping is taken from the new branch and MSDN's invalid-pid case.
- Process32FirstW actually returning 0 after a successful snapshot was not reproduced.
- A live race where left_of queries one pid twice, once from the descendant list and once from look, was not executed.

### First-run checklist (observable)

_(none)_
