# Handoff 08 - Grok (grok): delta-review-3

Date: 2026-12-09 00:17 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 32 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 6c371446-5e0a-44dd-bf53-3a6ecf55b4f8.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-4d49e946955046f8944d30b8976c2896.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a257eb-59e6-73a1-abe0-94f97bd3506b` (source: events).
Brief: `.collab/release-0.2.16-guards/handoffs/07-claude-delta-review-3.md` (sha256 acac3b45a0af). Reviewed: 33e8157, base 33e8157b61432f4669e8982bbcfea1fb1f474065, tree sha256 9d1144ab4605, 0 changed files.
Bridge outcome: usable reply. Wall time: 467.3 s. Tokens: in 162859 (cached 2407040), out 32203, reasoning 26001.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - F06-1's quota fetch, quota-cache write and named sign-in probes are off in a reading child, live reads stay on for an ordinary session and the maintenance role, and the budget-base hook is ignored unless test mode is on. Findings: 0 blocker, 0 major, 0 minor, 2 note (F08-1..F08-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/08-grok-delta-review-3.reply.json`.
Raw event stream: `handoffs/08-grok-delta-review-3.events.jsonl`.
Verbatim reply follows.

---

**Q1. ACCEPT.** F06-1 is closed.

Live quota is off in a reading child. `fetch_allowed` is machine reads and not `in_reading_child` (`crates/c3/src/budget/mod.rs:1833`). In the `c3` binary that flag is `run_refusal().is_some()` (`budget/mod.rs:1818`). c3's unit tests compile it as false (`budget/mod.rs:1819`). `live_read` folds it into `network` (`budget/mod.rs:1893`) and, with network off, returns the cached body without `write_cache` or `write_cache_failure` (`budget/mod.rs:1929`). Kimi, z.ai, MiniMax, muse and agy all go through `live_read`. Grok only reads the local log (`budget/mod.rs:431`) and writes nothing.

`c3 providers` sets `no_network` (`providers.rs:262`). `Ctx::for_consult` does the same (`providers.rs:497`), so a dry-run plan verdict does too. The reserve hold passes `!in_reading_child()` (`consult/orchestrate/mod.rs:2402`). `get_codex_login_status` returns before a spawn (`providers.rs:3638`). The claude preflight passes the same flag (`providers.rs:4342`). `agy models` returns before a spawn (`providers.rs:4366`). A dry run never reaches the post-commit health update (`orchestrate/mod.rs:6790`) or the telemetry spool (`orchestrate/mod.rs:6823`).

The new test checks reviewer and worker `c3 providers` and `consult --dry-run`: zero stub hits and an empty `c3-budget`. Unmarked and maintenance hit the stub and write `.cache-zai-zai.json`. That dry run uses `--skip-preflight`, so the test does not execute the login probes; the early returns above cover those.

A dry run still starts `codex --version` (`orchestrate/mod.rs:3268`) and, for a CLI engine, the harness `--version` (`orchestrate/mod.rs:2108`). That is a local process. The claude endpoint probe environment does not carry the route token (`engines/claude_auth.rs:61`). It does not write `c3-budget`. See finding #1. That does not reopen F06-1.

**Q2. ACCEPT.** An ordinary session and the maintenance pass still fetch.

`run_refusal` is none when `C3_CHILD` is unset and the working directory is outside a throwaway reviewer worktree. Role `maintenance` is exempt from the mark (`engines/mod.rs:166`). The detached pass sets `C3_CHILD=1` and `C3_CHILD_ROLE=maintenance` (`maintain/mod.rs:2104`). `c3 maintain --run` is refused whenever `run_refusal` is set, so the pass does not start inside that worktree (`cli/maintain.rs:41`). Inside the worktree a reading form is cached-only on purpose, including an unmarked `c3 providers`. That matches the invariant.

**Q3. ACCEPT.** The hook is not honored outside test mode.

`vendor_url` reads `CODEX_CONSULT_TEST_BUDGET_BASE` only through `test_hooks::hook` (`budget/mod.rs:1846`). `hook` returns an environment value only when `CODEX_CONSULT_TEST_MODE` is on; otherwise it returns none and warns once (`crates/c3-core/src/test_hooks.rs:112`). A thread-local value is set only by test code (`test_hooks.rs:81`). Without the hook the original vendor URL is kept. Inside test mode the base is not required to be a loopback literal (finding #2). The bearer is attached only when `CODEX_CONSULT_TEST_BUDGET_NETWORK=on` as well, because test mode otherwise disables the fetch (`budget/mod.rs:1806`). A reading child never reaches `keyed_get`.

F02-3 and F02-6 are unchanged by this delta.

---

### Findings

- **F08-1** [note] `crates/c3/src/consult/orchestrate/mod.rs:2108`, `crates/c3/src/consult/orchestrate/mod.rs:3268`, `crates/c3/src/engines/claude_auth.rs:66` - A reading child's c3 consult --dry-run still starts codex --version, and for a CLI engine the harness --version, before the preflight F06-1 gated. These are local processes, not the quota GET and not codex login status, claude auth status or agy models. The claude endpoint probe environment omits the route token. This path does not write <codex home>/c3-budget. The new child-guard test counts only the quota stub and that directory, and its dry run passes --skip-preflight, so it cannot see these starts. Trigger: C3_CHILD=1, C3_CHILD_ROLE=reviewer, CODEX_CONSULT_EXE and CODEX_CONSULT_CLAUDE_EXE pointed at tracers, then c3 consult --task t --dry-run --skip-preflight --prompt x --provider ZAI-claude --model glm-5.3. Evidence: read-code: build_context always calls engine_harness for a non-codex engine and later always calls get_codex_version, including on a dry run, before dispatch returns.; read-code: harness calls version_probe. probe_env for auth endpoint uses the turn environment without the route token.; read-code: The sealed test asserts stub hit count and an empty c3-budget. It does not record launcher argv. The dry-run argv includes --skip-preflight. Verify: Point CODEX_CONSULT_EXE and CODEX_CONSULT_CLAUDE_EXE at scripts that append argv to a log. With C3_CHILD=1 and C3_CHILD_ROLE=reviewer, run the dry-run command above. Confirm the log contains --version and that <CODEX_HOME>/c3-budget stays empty. Remedy: When in_reading_child is set, skip get_codex_version and engine_harness and print a version-unknown harness. Leave the quota and sign-in gates as they are.
- **F08-2** [note] `crates/c3/src/budget/mod.rs:1845`, `crates/c3-core/src/test_hooks.rs:112` - CODEX_CONSULT_TEST_BUDGET_BASE is ignored unless CODEX_CONSULT_TEST_MODE is on. When test mode and CODEX_CONSULT_TEST_BUDGET_NETWORK=on are both set, and the process is not a reading child, vendor_url replaces the quota host with the hook value with no loopback-literal check, and keyed_get sends the bearer token to that host. Trigger: CODEX_CONSULT_TEST_MODE=1, CODEX_CONSULT_TEST_BUDGET_NETWORK=on, CODEX_CONSULT_TEST_BUDGET_BASE set to an http listener that is not the vendor, C3_CHILD unset, then c3 providers with a z.ai or kimi key whose cache is stale. Evidence: read-code: hook returns the environment value only when mode_on is true. Otherwise it returns None and warns once. A thread hook is returned first and is set only by set_thread_hook.; read-code: vendor_url concatenates any non-empty hook base with the vendor path. keyed_get calls that URL with Authorization: Bearer.; read-code: In test mode the fetch stays off unless CODEX_CONSULT_TEST_BUDGET_NETWORK=on, and a reading child forces fetch_allowed false, so keyed_get does not run there. Verify: Outside a child, with the three variables set and a stale quota cache, run c3 providers and confirm the listener receives Authorization: Bearer. Repeat with CODEX_CONSULT_TEST_MODE unset and confirm the listener receives nothing. Remedy: In vendor_url, keep the vendor URL unless the base is http and its host is a loopback IP literal, the same rule roster base URLs already use.

### Prior findings

- F02-3 - still-open - run_refusal still exempts role maintenance, and the mark is still C3_CHILD. This delta uses that same condition for in_reading_child. The cd-out-of-worktree limit is unchanged. Not re-filed.
- F02-6 - still-open - ensure_private_dir still create_dir_all's parents at state_dir.rs:2585 and does not reject a symlink or junction in those parents. This delta does not touch it. Not re-filed.
- F06-1 - fixed - Reading-child providers and consult --dry-run no longer fetch vendor quota, write the quota cache or failure record, or start codex login status, claude auth status or agy models. Maintenance and an unmarked process still fetch.

## Verdict: ACCEPT

F06-1's quota fetch, quota-cache write and named sign-in probes are off in a reading child, live reads stay on for an ordinary session and the maintenance role, and the budget-base hook is ignored unless test mode is on.

### Blockers

_(none)_

### Unproven scenarios

- The library suite and child_guard test were not re-run; the shell is disabled in this consultation.
- A process whose working directory is inside a throwaway reviewer worktree, with C3_CHILD unset, was not executed.
- Whether codex --version or claude --version writes a file outside c3-budget was not observed.
- index query, telemetry status and findings list were not re-read for writes outside this diff.

### First-run checklist (observable)

_(none)_
