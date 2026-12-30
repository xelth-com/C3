# Handoff 01 - Grok (grok): reply

Date: 2026-12-30 05:39 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.122.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from roster; engine grok (/home/radxa/.local/bin/grok); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.122).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 12 of 42 for -Provider grok (engine, model applied).
Effort: high sent (requested max, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 188ab51c-4e40-4475-afc1-7aff5ffa493c.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file /tmp/codex-consult-prompt-509540f37970460aa38e61b2d12d870b.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2c52d-b4b7-7580-b553-1846704655a6` (source: events).
Brief: `.collab/rev031-workers/brief.md` (sha256 d5df2cccb845). Reviewed: d907b5a, base d907b5af2efb18eb69f86b7fd8b79a06c26fbecd, tree sha256 c4737394d109, 0 changed files.
Bridge outcome: usable reply. Wall time: 1100.7 s. Tokens: in 299488 (cached 6316928), out 79842, reasoning 69672.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A vibe worker with no export.json is died for one damaged line even when the stream ends as a finished turn, which the changelog says stays done. Findings: 0 blocker, 1 major, 1 minor, 0 note (F01-1..F01-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-grok-reply.reply.json`.
Raw event stream: `handoffs/01-grok-reply.events.jsonl`.
Verbatim reply follows.

---

## 1. Stop

A stop still signals the root pid the caller holds. `stop_known_tree` (`bounded.rs` 860-866) uses `terminate_started` only when the table start is present and not earlier than the launch minus slack (2s on Linux, 100ms on Windows). That re-check is exact equality (`proc.rs` 1701). An earlier start, or no start, uses `terminate_pid` on that held pid; the comment records the hold (unreaped child, or an open handle) so the pid is not someone else's. Descendants whose start is before the launch are not signalled.

A process found only by `C3_TURN` is named with pid and command, left running, and the stop is not confirmed (`name_marked`). Zombies are omitted. A helper that cleared its environment, and any helper on Windows or macOS, is not found, so the stop can still be confirmed while it runs. The same happens if `/proc` cannot be listed: `carriers` returns an empty list (`turn_mark.rs` 62-63).

## 2. Copy, reconcile, discard

`--reconcile` refuses a readable `run.json` whose task, id, or non-empty generation is another run's before copying (`refuse_foreign_record`). A missing or unreadable `run.json` is not a refusal. A taken name is not overwritten; the new bytes go beside it as `.kept-<uuid>`, and a copy counts only after the same identity and the same bytes are read back.

`--discard` errors in `read_record_for_root` when task or id differ, before `keep_output_before_discard`. It checks the worktree and that leftovers can be read before it changes anything. A failed copy leaves the private files. An isolated reconcile that cannot copy still closes the run as `died` and does not delete that storage. A non-isolated copy failure does not close the run. A directory whose recorded identity no longer matches is not copied and not removed.

An eligible `done` run whose `run.json` is already present and matches the ledger is rewritten to `done` and `apply_eligible`. No `run.json` makes `complete_finished_run` return an error and that error stops the rest of `--reconcile`. The test whose comment says the file is missing first writes a `running` record (`tests_r14.rs` 192-210).

## 3. A good run called failed

A turn whose engine has its own end stays `done` when an earlier line is damaged; the numbers are `stream_damage`. The new test shows this for codex. A grok `stopReason` other than `end_turn` is `died` and named. A vibe export whose outcome is `finished` stays `done` across a damaged line. A vibe stream whose last deed is a completed non-todo tool is `died` under the new last-deed rule.

The failure is vibe, exit 0, no `export.json`, one damaged line, and a committed message as the last deed with no tool call open. `parse_vibe_stream` sets `malformed` and `vibe_worker_verdict` returns that error before `unfinished`. Status is `died`. The same stream without the damaged line is `done`. The changelog says a damaged line no longer fails a run that has the engine's own end, and it defines that end, without an export, as this last-deed rule.

A grok end with no string `stopReason` is `done` (`engines.rs` 1233). The changelog says only `end_turn`. `docs/work-mode.md` says "or none recorded", and the new test locks `{"type":"end"}`. The reviewer fails that stream (`grok.rs` 716). 0.3.0 treated every grok end as success, so this is a changelog overclaim, not a new false success.

Also held in the code that was read: mimo endpoint refusal in the launch guard, including resume; home wait clamped to 60s; `--kick` and `--resume` refuse a discarded run; check-only files stay out of the worker's list by fingerprint; a new hidden git flag fails a check that passed; an agy model id whose last segment is a level is started without `--effort`.

## Not read

The rest of `work/mod.rs` and `isolate.rs`; `record.rs` beyond `read_record_for_root`; most of `codex.rs` and the consult detach/secondary hunks; the Windows body of `terminate_started`; `plugin/skills/coordinate/workers.md` beyond a search. Tests were not executed.

---

### Findings

- **F01-1** [major] `crates/c3/src/engines/vibe.rs:899`, `crates/c3/src/engines/vibe.rs:668`, `crates/c3/src/work/engines.rs:1221`, `CHANGELOG.md:47` - A vibe worker with exit 0, no export.json, one damaged line, and a committed message as its last deed with no tool call open is classified died. The changelog says a damaged line no longer fails a run that has the engine's own end, and defines that end, without an export, as this last-deed rule. Trigger: Vibe worker, exit code 0, export None, a line that starts with '{' and is not JSON, then a committed assistant message and no in-flight or later completed non-todo tool. Evidence: read-code: A Damaged line sets malformed unless it is the excused last line. With no export, vibe_worker_verdict returns Err on any malformed string before it calls unfinished.; read-code: unfinished is empty when there is a non-blank committed message, no in-flight effect, and no later completed non-todo effect. That path is not reached once malformed is set.; read-code: classify_attempt maps that Err to status died. The new damage test asserts done only for a codex turn.completed after a damaged line.; read-code: Both say a damaged line no longer fails a run that has the engine's own end, and that a vibe worker with no export is done when a message was the last thing it did and no tool call was open. Verify: Call classify_attempt(WorkerEngine::Vibe, a stream of one broken '{' line plus a committed message, stderr empty, timed_out false, exit Some(0), export None) and observe status died. The same stream without the broken line returns done. Remedy: When export is absent and unfinished is empty and at least one record exists, return Ok(true) and leave the damaged line to stream_damage. Keep the error when the last-deed rule fails, or when a damaged line is the only candidate for an end.
- **F01-2** [minor] `crates/c3/src/work/engines.rs:1233`, `crates/c3/src/engines/grok.rs:492`, `crates/c3/src/engines/grok.rs:716`, `CHANGELOG.md:49` - A grok worker end whose stopReason is missing or not a string is done. The changelog says done only on end_turn. The reviewer fails that same end. work-mode.md documents the empty case as success, and 0.3.0 treated every grok end as success. Trigger: Grok worker, exit 0, a single {"type":"end"} or an end whose stopReason is a number or object. Evidence: read-code: Success when stop_reason is empty or end_turn. The test asserts {"type":"end"} is Success and max_turn_requests is Error.; read-code: A non-string stopReason is stored as "". The reviewer fails any stop_reason other than end_turn, including empty, as grok stopped: (none).; read-code: The changelog says only end_turn. work-mode.md says end_turn or none recorded.; read-code: 0.3.0 returned Success for every grok stream with has_end, whatever the stop reason. Verify: Call verdict(WorkerEngine::Grok, "{\"type\":\"end\"}", false, None) and the same with stopReason set to a JSON number; both outcomes are Success, while read_grok_events plus the reviewer check at grok.rs 716 fails the empty reason. Remedy: Treat only the string end_turn as Success, and name an empty or non-string stopReason as died, matching the reviewer and the changelog sentence. If an omitted reason is meant to be success, put that exception in the changelog.

### Prior findings

_(none)_

## Verdict: HOLD

A vibe worker with no export.json is died for one damaged line even when the stream ends as a finished turn, which the changelog says stays done.

### Blockers

_(none)_

### Unproven scenarios

- Live git ls-files -v -s -z bytes were not executed, so a tag or separator this parser skips would leave a hidden flag unseen and a passed check proven.
- The WSL publish retry handles ErrorKind::NotFound only; a different errno on a Windows drive mounted into WSL was not observed.
- Whether a finished isolated run can reach --reconcile with no run.json at all, rather than a stale running one, was not traced through the start-of-run publish.
- The Windows body of terminate_started was not read.
- No test in the patch was executed.

### First-run checklist (observable)

_(none)_
