# Handoff 03 - Grok (grok): diff-review-grok

Date: 2026-12-09 02:44 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: ba55640a-7413-45c8-a0e5-66f30ae5bb2e.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-5c906a9b90844903ae0b77ecbf0be44f.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2586f-9224-7e12-93a8-4054efc12dd5` (source: events).
Brief: `.collab/release-0.2.17/handoffs/01-claude-diff-review.md` (sha256 adb3b64e5ef0). Reviewed: 3282e41, base 3282e41a3fd23f63304c313905b8e69d5d8286b3, tree sha256 5750de75fdfe, 0 changed files.
Bridge outcome: usable reply. Wall time: 632.4 s. Tokens: in 155178 (cached 2087680), out 42914, reasoning 37165.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The sign-in link follows a planted reparse point under mimo-home/data, and an incomplete event stream can be replaced by an export that drops or mis-attributes the reply. Findings: 0 blocker, 3 major, 0 minor, 0 note (F03-1..F03-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/03-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

**Q1 — HOLD.** A normal turn drops the link on `SignInLink` drop, early return, unwind, and `LoginHome::end`. `remove_file` unlinks one name; `same_entry` refuses when that path is the operator file, and the unit test keeps those bytes. C3 never opens the file. A hard kill skips `Drop`, so `data/auth.json` stays until the next locked start or sign-in check.

`ensure_private_dir` rejects a reparse point only on `mimo-home` itself. `link_sign_in` does `create_dir_all("data")`, then deletes and re-links `data/auth.json`, with no reparse check. A same-user junction on `data` to some other directory fails `same_entry` (it only matches the operator path), so removal deletes that directory's `auth.json` and `hard_link` plants the operator sign-in there. Another account cannot write the private DACL.

The read tool is worktree-scoped in the measured fixture: `mimo_denied_read.events.jsonl` denies a path outside the worktree under `* deny`. The only external allow is `<home>/data/tool-output/*`, not `data/auth.json`. Parsed errors keep name, message, and status, not headers or body. No C3 log reads the file.

**Q2 — HOLD.** Turns and the sign-in check share `c3-run.lock`. The link ends before the lock drops. `mimo_login_sign_in` removes a leftover only after it takes the lock (wait zero while a turn holds it). A dead process does not keep the fd lock; it leaves the link for the next holder. `mimo_version` runs `mimo --version` in that same home with no lock, so a harness or `c3 providers` probe can meet a live turn on one SQLite database.

**Q3 — ACCEPT.** The child env is an allow-list, inherited `MIMOCODE_*` is dropped, and the 16 isolation switches plus `MIMOCODE_PERMISSION` are set for the private home and for fallback. Fallback omits `MIMOCODE_HOME` and does read the operator's global config. I found no C3 path that grants edit, bash, or a command. Whether that global config can still add MCP, hooks, or a later permission allow is unproven.

**Q4 — ACCEPT.** `xiaomi` without `api_billing: "accepted"` fails roster validation and `login_billing_problem`. Discovery keeps only `plan_provider` ids. A slashed `--model` fails `model_problem`; login rewrites `-m` to the guarded provider. Login children receive neither `XIAOMI_API_KEY` nor `MIMO_API_KEY`. Endpoint mode passes only the named variable after the host guard. A direct `--base-url` cannot accept per-token billing.

**Q5 — ACCEPT.** F08-1: a reading child returns before any process or link in the harness probe, `mimo_version`, `mimo_login_providers`, and `mimo_login_sign_in`. Dry-run does not discover and returns before `run_detailed`. F08-2: `vendor_url` honors `CODEX_CONSULT_TEST_BUDGET_BASE` only for `is_http_loopback_base` (`localhost` stays on the vendor host). `--no-network` uses `MimoCheck::NotChecked`.

**Q6 — HOLD.** Exit 0 is not success: an error record, non-zero exit, incomplete stream, empty reply, or session mismatch is not usable. Killed turns are `Stopped`/`TimedOut` with stream salvage, not `Completed`. 401 is auth (headers not copied), 402 is quota, `Model not found` is capability, `Session not found` is unknown. Hole: a stream that has the answer but no `step_finish: stop` is replaced when `turn_from_export` returns `Some` for a user message with no assistant text yet, so the stream answer is dropped. The 2s slack can also select the previous user message on a fast resume.

Did not read: `fake-mimo.ps1`, the docs diffs, or Linux/macOS runs.

---

### Findings

- **F03-1** [major] `crates/c3/src/engines/mimo.rs:679`, `crates/c3/src/engines/mimo.rs:627`, `crates/c3/src/engines/mimo.rs:687` - link_sign_in follows a reparse point at <mimo-home>/data. If that directory is a junction or symlink to some other folder, remove_sign_in_link deletes that folder's auth.json and the Windows hard link (or Unix symlink) then publishes the operator sign-in there. same_entry only refuses when the resolved path is the operator's own auth.json. Trigger: A same-user process replaces mimo-home/data with a junction to another directory that already contains auth.json, then a login turn or sign-in probe runs. Evidence: read-code: link_sign_in calls create_dir_all on data, then remove_sign_in_link, then hard_link or symlink. It never checks that data is a real directory.; read-code: remove_sign_in_link refuses only when symlink_metadata says the leaf is a directory, or when same_entry matches mimo_user_auth_path. A junction on the parent is followed by canonicalize inside same_entry and by remove_file.; read-code: ensure_private_dir rejects a reparse point only for mimo-home itself, not for children created later. Verify: Point mimo-home/data at a second directory that holds a distinct auth.json, then run the sign-in link unit path and check whether that other auth.json is deleted and replaced. Remedy: Refuse the link unless data is a real directory created under the private home. Use the existing no-follow link walk; do not remove or hard-link through a reparse point. On failure, do not fall back by operating on the redirected path.
- **F03-2** [major] `crates/c3/src/engines/mimo.rs:350`, `crates/c3/src/providers.rs:4235` - mimo_version starts mimo --version inside the private mimo home without lock_home, so it can run beside a turn that holds c3-run.lock. The engine's own comment says two mimo processes on one home collide on its SQLite database. Trigger: A consult turn is inside run_detailed while another process builds a harness or probes the endpoint credential, both calling mimo_version. Evidence: read-code: After the reading-child return, mimo_version calls run_mimo_local with mimo_base_env(home) and never calls lock_home.; read-code: The turn lock exists specifically because two mimo processes on one home collide, and run_detailed holds it for the whole turn.; read-code: get_mimo_harness calls mimo_version and swallows the error into 'version unknown'. Verify: Hold the home lock in one process with a live mimo session open, and from a second process call the harness probe; observe a SQLite lock error on one of the two. Remedy: Take lock_home with a zero wait around mimo --version. If the lock is busy, report version unknown and start nothing.
- **F03-3** [major] `crates/c3/src/engines/mimo.rs:1436`, `crates/c3/src/engines/mimo.rs:1976` - When an exit-0 stream has no step_finish stop and no parsed error, any Some from turn_from_export replaces it. turn_from_export returns Some as soon as a user message falls in the time window, even with no assistant text, so an answer already in the stream is discarded. The 2s slack can also select the previous user message on a fast resume and treat that older answer as this turn. Trigger: Stdout contains the answer but the final step_finish line is missing, and mimo export already has the user row and not the assistant row. Or a resume starts within 2s of the previous user message and stdout is empty. Evidence: read-code: If the stream is not completed and has no error, a successful turn_from_export unconditionally replaces events.; read-code: The function returns Some(r) after finding a user message at or after started_ms minus 2000ms. Assistant messages are optional; completed is whatever the last assistant finish was, or false if there were none.; read-code: A killed turn never consults export; only a flushed stream is salvaged, and it is not Completed. Verify: Feed mimo_turn_outcome a stream with answer text and no stop, and an export that contains only the new user message; confirm the answer is gone. Repeat with an export whose previous user message is 1s before started_ms and whose assistant finish is stop. Remedy: Keep the stream unless the export is completed or its final text is non-empty and newer. Do not treat a user message inside the slack window as this turn when a later user message exists. Match the resume's own user row, not the first row in the window.

### Prior findings

_(none)_

## Verdict: HOLD

The sign-in link follows a planted reparse point under mimo-home/data, and an incomplete event stream can be replaced by an export that drops or mis-attributes the reply.

### Blockers

_(none)_

### Unproven scenarios

- Where a token the CLI refreshes during a turn is written, and whether that write goes through the hard link into the operator's auth.json.
- Whether a symlink inside the worktree to auth.json is treated as external_directory after realpath resolution.
- Whether, on the cross-volume fallback, the operator's global mimo config can add MCP, hooks, or a permission rule that wins over MIMOCODE_PERMISSION.
- A 402 whose message is only 'Insufficient account balance' and whose statusCode is absent: provider_failure_class looks for 'insufficient balance' and would miss the extra word.
- Linux and macOS link behavior, and any CLI newer or older than the measured 0.1.18.

### First-run checklist (observable)

_(none)_
