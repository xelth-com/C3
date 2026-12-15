# Handoff 03 - Grok (grok): diff-review-grok

Date: 2026-12-15 21:13 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: a1cbf58c-bfe9-4a1d-8de7-e803ca721ad5.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f2fa6f976c6f415db7896d872b8bfbc5.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-ace87548735941858b9e0615b72d54aa` of revision 036bdf0361b642bc86ef35df68d1d0d67dd8dacc (--rev 036bdf0361b642bc86ef35df68d1d0d67dd8dacc; removed after the run).
Parent thread: (none - new thread). Result thread: `01a27b4b-943e-7ce3-8eb6-c1b972f379a6` (source: events).
Brief: `.collab/release-0.2.21/handoffs/02-claude-diff-review-brief.md` (sha256 609c609e565a). Reviewed: 036bdf0, base 036bdf0361b642bc86ef35df68d1d0d67dd8dacc, tree sha256 85acba7ad31f, 0 changed files. Live HEAD at launch: 036bdf0361b642bc86ef35df68d1d0d67dd8dacc.
Bridge outcome: usable reply. Wall time: 697.7 s. Tokens: in 140787 (cached 2916352), out 39652, reasoning 30530.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Warnings: the brief names the git range `efd0e04..036bdf0`, but the grok reviewer has no shell to run git: pass -Diff efd0e04..036bdf0 so the change reaches it as a patch file.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `efd0e04..036bdf0` - the range changes 156 files, 117673 lines (116594 insertions, 1079 deletions).
Verdict: HOLD - The new tamper guidance says an operator discard does not count against the worker, but the line printed when the run ends still says to discard as tampered, and an operator discard still counts as rework. Findings: 0 blocker, 2 major, 2 minor, 1 note (F03-1..F03-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/03-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

## 1
`resolve_coordinator` reads the transcript only when `CODEX_CONSULT_COORDINATOR` trims empty, the host is `antigravity`, `C3_PLUGIN_COMPAT` is not `1`, and `C3_HOST_MODEL` is not `off` (trimmed, any case). A missing path, an I/O or seek failure, or no valid model returns none and the old inferred host record is used. That path does not fail the command.

## 2
The conversation id must be 1 to 64 bytes of ASCII letters, digits or hyphen. Dot-dot, a slash, a backslash or a space yields no path. App data must be an absolute directory (`ANTIGRAVITY_APP_DATA_DIR`, else home plus `.gemini/antigravity`). The file is opened read-only, last 1 MiB only. The id cannot leave that directory. Open follows a symlink already at the path.

## 3
A line counts only as one JSON object. Source USER_EXPLICIT or TOOL is ignored. A missing source is treated as a model turn. Text inside a string is not scanned. A forged line must itself be an object with source MODEL, or with no source, and a model id of 1 to 80 characters from ASCII alphanumerics and `.` `_` `-` `/`. A wrong name changes the skipped lab and the own-model warning. It does not launch a process or write a file. An id the coordinator grammar rejects falls back to the host lab.

## 4
`Coordinator::named` is true for `explicit` and `host-model`. The lab rule and both own-model warnings use it. The hook compaction line still requires source `explicit`, so a host-model identity is not reprinted there.

## 5
One active `agy` row with the same model, ignoring case, supplies that row's provider and model. No row, an inactive-only row, or two active rows fall through to the prefix lab, or the provider `antigravity` when the table has no lab, then the normal match. No roster hit is stored with `in_roster` false and the usual warning. A custom id listed twice, or only on an inactive row, drops a declared roster lab and can be treated as google. A `claude-` or `gemini-` id still takes that prefix's lab.

## B
The tampered worktree stays until `--discard`. Apply and revert remove a worktree only after they succeed. `patch.diff` is written before the tamper flag, then redacted, and a binary blob becomes a Binary-files-differ line. Operator discard clears only the tamper counter. The run still counts as discarded rework, and three of them escalate (threshold 3; the test plants two). The end-of-run line still says to discard as `tampered`, which raises that counter. `docs/work-mode.md` says an operator discard does not count against the worker. A tampered completion that never wrote `arena` (quota finish, or the resume finish while tampered) never stores the operator reason, so `rec.tampered` still counts.

## C
Lines 1-140 match the code for install, consult flags, and worker needs: `codex` and `claude` have no isolate requirement, `muse` needs `--unrestricted`, and `agy`, `grok`, `kimi`, `vibe`, `mcode`, `zcode` and `mimo` need `--isolate` or `--unrestricted`. `http` is not a worker. Sizes: decision and framing 3, acceptance and core-contract 4, diff-review 2, stuck 0 (every eligible seat, then one per lab). The `agy` row says that engine runs Gemini; this change treats the same CLI as able to run Claude.

## Not read
No `git diff` (shell disabled). The other files in the 156-file range were not reviewed. Isolation was read only at tamper, patch, discard and arena.

---

### Findings

- **F03-1** [major] `crates/c3/src/work/mod.rs:2114`, `crates/c3/src/work/isolate.rs:5090`, `crates/c3/src/work/arena.rs:181` - When an isolated run ends tampered, the printed line tells the operator to discard with reason tampered. That reason, together with rec.tampered, increments the arena tamper counter, and a tamper count above zero escalates the worker on the next recommend. The apply refusal and the release docs tell the operator to use reason operator when the edit was theirs. Trigger: An isolated run sets tampered, the operator follows the end-of-run stderr, and c3 work --recommend runs within 30 days. Evidence: read-code: The finish line says to use --discard --discard-reason tampered and does not mention the worktree, patch.diff, or reason operator.; read-code: apply_run refuses and, for the operator's own edit, says to take the work from the worktree or patch.diff and then discard with reason operator.; read-code: is_tampered is true when rec.tampered or the discard reason is tampered, unless the reason is operator. tampered > 0 escalates immediately. Verify: Finish one tampered isolated run, follow the printed discard reason, then run c3 work --recommend for that worker: tampered is 1 and the worker is escalated. Remedy: Make the end-of-run line match apply_run: keep the worktree until discard, point at patch.diff, and say to use --discard-reason operator when the edit was the operator's.
- **F03-2** [major] `crates/c3/src/work/arena.rs:191`, `docs/work-mode.md:335`, `crates/c3/src/work/mod.rs:4283`, `crates/c3/src/work/arena.rs:1004` - An operator discard does not clear the worker's score. push_kind exempts reason operator from the tamper counter only; a discarded run is still rework, so three done runs discarded as operator reach a rework rate of 1.0 and escalate (minimum evaluated runs is 3). The unit test plants only two runs, so it stays under that minimum. If the run never stored arena (a quota finish skips populate_arena_record, and the resume finish skips it while tampered), discard writes the reason only when arena is Some, and rec.tampered still increments the tamper counter. Trigger: Three false-positive tampers are discarded with --discard-reason operator, or one tampered run whose run.json has no arena object is discarded that way, then --recommend runs. Evidence: read-code: operator_discard suppresses is_tampered only. is_discarded still sets is_rework_run. MIN_EVALUATED_FOR_ESCALATION is 3 and the rework threshold is 0.45.; read-code: The release text says discard with --discard-reason operator, which does not count against the worker.; read-code: The first finish skips arena population when status is quota. The resume finish skips it when tampered. discard_run sets discard_reason only inside if let Some(arena).; read-code: The test that says operator discards do not escalate writes one old tampered run and one operator run, then expects xiaomi still chosen. Two evaluated discards cannot trip a threshold of 3. Verify: Write three done runs for one worker, each with apply_state discarded and arena.discard_reason operator, and run recommend: the worker is escalated for high rework. Repeat with one tampered run that has no arena object and an operator discard: tampered stays 1. Remedy: Exclude an operator discard from rework_runs and from the tamper counter, and persist the discard reason even when arena was missing. Extend the test to three operator discards and to a record with no arena.
- **F03-3** [minor] `crates/c3-core/src/host.rs:489` - last_model_in_transcript_tail treats a JSON object with no source field as a MODEL turn. The latest such object whose model string passes the id grammar becomes the coordinator model, including a non-model record that simply has a model field. Trigger: The last 1 MiB of transcript.jsonl ends with an object that has a valid model string and no source field, and CODEX_CONSULT_COORDINATOR is unset. Evidence: read-code: source_ok is true when source is absent or the string MODEL. USER_EXPLICIT and TOOL are rejected. The unit test covers those two sources and does not cover a missing source. Verify: Call last_model_in_transcript_tail on a tail whose last object is {"model":"gemini-2.5-pro"} with no source; it returns that id. Remedy: Accept a line only when source is the string MODEL.
- **F03-4** [minor] `crates/c3-core/src/host.rs:467` - A MODEL id that carries the Claude [1m] suffix is rejected by valid_host_model_id because brackets are not allowed. The explicit coordinator parser strips that suffix. If no earlier plain id is in the tail, host-model fails closed and the session keeps the google host lab. Trigger: The latest MODEL line's model is a claude id ending in [1m], and CODEX_CONSULT_COORDINATOR is unset. Evidence: read-code: The id charset is ASCII alphanumerics plus dot, underscore, hyphen and slash. [ and ] fail the check, so the line is skipped.; read-code: resolve_coordinator_match strips a trailing [1m] from a claude model before identity checks. Verify: Pass a one-line tail whose model is claude-opus-4-6[1m] through last_model_in_transcript_tail; the result is None. Remedy: Strip a trailing [1m] from a claude id before the charset check, matching the explicit coordinator parser.
- **F03-5** [note] `README.md:129` - The engine table says the agy engine runs Gemini. This release reads an Antigravity transcript so a Claude model in that CLI is the coordinator, and the worker column (needs --isolate) is the part that matches launch_requirement. Trigger: A reader uses README lines 1-140 to decide what an agy roster entry runs. Evidence: read-code: The agy row's Runs cell is Google Antigravity CLI: Gemini, and the worker cell is needs --isolate.; read-code: agy is isolate_or_unrestricted, with claude and codex at none and muse at unrestricted, matching the rest of the table. Verify: Compare the agy row with a roster entry whose engine is agy and whose model id starts with claude-. Remedy: Say the agy CLI runs the roster's model (Gemini or Claude), and keep the worker requirement as --isolate or --unrestricted.

### Prior findings

_(none)_

## Verdict: HOLD

The new tamper guidance says an operator discard does not count against the worker, but the line printed when the run ends still says to discard as tampered, and an operator discard still counts as rework.

### Blockers

_(none)_

### Unproven scenarios

- No real Antigravity transcript.jsonl was available, so whether user or tool text is stored as its own JSONL object is unchecked.
- The host-model integration tests were not executed (Windows-only suite; shell disabled).
- A symlink planted at the transcript path was not opened.
- Files in efd0e04..036bdf0 other than the host-model path, the tamper message, arena accounting, and README lines 1-140 were not read.

### First-run checklist (observable)

_(none)_
