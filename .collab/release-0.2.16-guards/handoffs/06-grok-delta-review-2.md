# Handoff 06 - Grok (grok): delta-review-2

Date: 2026-12-08 22:52 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 32 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 81be9db4-c93c-4fb5-9d68-819d4ea057bb.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-79dfa508376c4667982d6a367c0cbd61.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2579c-d636-78a3-a45c-72261a159d21` (source: events).
Brief: `.collab/release-0.2.16-guards/handoffs/05-claude-delta-review-2.md` (sha256 3161b9da035d). Reviewed: 963b331, base 963b3316a44dd2b92f008a51e1a2e428abda4a77, tree sha256 bdb8c4388f94, 0 changed files.
Bridge outcome: usable reply. Wall time: 536.6 s. Tokens: in 240388 (cached 4785024), out 38952, reasoning 30537.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - F04-1, F04-2 and F04-3 are closed, but two forms the new table allows still fetch vendor quota and write the live budget cache later consults read. Findings: 0 blocker, 0 major, 1 minor, 0 note (F06-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-grok-delta-review-2.reply.json`.
Raw event stream: `handoffs/06-grok-delta-review-2.events.jsonl`.
Verbatim reply follows.

---

**Q1.** F04-1, F04-2 and F04-3 are closed.

F04-1. `TelemetryArgs::child_gate` refuses `--backfill-ratings` (including `--dry-run`), `--flush`, `--forget` and bare `telemetry` before any lock. The new test keeps the findings bytes and creates no spool.

F04-2. `BudgetArgs::child_gate` refuses `set` before `write_snapshot`. `show` stays allowed.

F04-3. `enter_event_workspace` changes to the event cwd and then applies `child_or_reviewer_worktree`. `collect_lines`, which calls `update::hook_line`, runs only after that. `update::hook_line` returns at once for a child or a throwaway worktree. The new test covers the eight event hosts from the main checkout, including a subdirectory. `auto` and `claude-code` still judge the process cwd only; they do not read an event.

**Q2.** Yes. Two allowed forms write a cache a later run reads and send off the machine.

`c3 providers` without `--no-network` is `ChildGate::Mcp` for every flag combination (`main.rs:134`). `c3 consult --dry-run` is `LocalRead` (`consult.rs:391`). Both build `providers::Ctx` with `no_network: false` (`providers.rs:493`). Preflight calls `budget::entry_windows_and_failure` with network on, and `live_read` fetches the vendor and `write_cache`s `<codex home>/c3-budget/.cache-<source>-<plan>.json` (`budget/mod.rs:1890`). Dry-run also calls `entry_reserve_hold(..., true)` (`orchestrate/mod.rs:2401`) and, unless `--skip-preflight`, the credential probe. The child MCP path forces `no_network` (`mcp/mod.rs:356`); the CLI gate does not. The reading-form test uses `--no-network` and test mode, and `fetch_allowed` is false in test mode, so it never sees this write. `ChildGate` says local reads write nothing and send nothing (`cli/mod.rs:45`).

These do not write project state. `router replay` only reads `sessions.json`. `work --status` only prints. `maintain` with no `--run`, `--smoke` or `--models` is `run_report` (print only). `doctor` without `--fix` only scans; `--fix` is self-handled and `refresh_repo_models` returns before an edit when the helper is set.

**Q3.** No writing form reaches its module without `child_gate`. No subcommand prints help and exits 0. The only flag alias found is `snapshot --eck`, still refused. `--help` and `--version` exit inside `Cli::parse`. The gate is the first check after parse; `enable_quota_live_source` only sets an in-memory flag. `--detach-id` is classified refused; the coordinator's background is started with a null environment pointer, so it inherits a process that is not a child and `refuse_in_child` returns none. It passes the gate. MCP `run_cli` re-executes the binary. `consult --explain` returns before `consult::run`'s own refuse, but `main` already classified it `LocalRead`, and explain rejects every other flag.

**Q4.** No. `maintain --run`, `--smoke` and `--models` are refused in the table, and `refuse_in_child` still returns none for role `maintenance` outside a throwaway worktree. `spawn_detached_pass` sets that role. The smoke's `c3 consult` is marked the same way in `own_command`. The detached consult runner is not a child, so `--detach-id` is not refused. `c3 mcp` is `SelfHandled` and still starts; a child server lists only the ten read-only tools. A throwaway worktree still refuses the maintenance role, and the hook does not start the pass there.

## Requested checks

RC1. Directory: a checkout whose roster has a kimi, z.ai or MiniMax entry, with `<CODEX_HOME>/c3-budget/.cache-*` missing or older than the budget cache window. Permission: workspace-write. Command: `C3_CHILD=1` and `C3_CHILD_ROLE=reviewer`, `CODEX_CONSULT_TEST_MODE` unset, then `c3 providers` against a scratch `CODEX_HOME`. Settles finding #1 if a new `.cache-*.json` appears under that home. Budget: one command.

---

### Findings

- **F06-1** [minor] `crates/c3-cli/src/main.rs:134`, `crates/c3/src/cli/consult.rs:391`, `crates/c3/src/cli/mod.rs:45`, `crates/c3/src/providers.rs:493`, `crates/c3/src/consult/orchestrate/mod.rs:2401`, `crates/c3/src/budget/mod.rs:1890`, `crates/c3/src/mcp/mod.rs:356` - c3 providers without --no-network and c3 consult --dry-run are classified as allowed reads, but both run the live budget preflight with network on. budget::live_read then fetches the vendor quota endpoint and write_cache's <codex home>/c3-budget/.cache-<source>-<plan>.json, which later consults read. Dry-run also calls entry_reserve_hold with network true and, unless --skip-preflight, the credential probe. The child MCP server forces no_network on c3_providers; the CLI gate allows the network form. The reading-form test passes --no-network and CODEX_CONSULT_TEST_MODE, and fetch_allowed is false in test mode, so the test cannot observe the write. Trigger: C3_CHILD=1, C3_CHILD_ROLE=reviewer, CODEX_CONSULT_TEST_MODE unset, a roster entry on kimi, z.ai or MiniMax whose live cache is missing or older than the budget cache window, then c3 providers or c3 consult --task t --dry-run --prompt x --provider <that> --model <m>. Evidence: read-code: Commands::Providers(_) is always ChildGate::Mcp, with or without --no-network.; read-code: A --dry-run that passes reads_only is LocalRead. The enum comment at cli/mod.rs:45 says local reads write nothing and send nothing.; read-code: Ctx::for_consult sets no_network to false. Dry-run still calls resolve_preflight, which reaches budget_verdict, and calls entry_reserve_hold with network true.; read-code: When network is on and the cache is not fresh, live_read calls fetch and write_cache of the response body.; read-code: A child tools/call of c3_providers inserts no_network true before build_argv. The CLI classification does not.; read-code: fetch_allowed is false while test mode is on unless CODEX_CONSULT_TEST_BUDGET_NETWORK=on, so the sealed child-guard test cannot take the write path. Verify: With C3_CHILD=1, C3_CHILD_ROLE=reviewer, CODEX_CONSULT_TEST_MODE unset, and a scratch CODEX_HOME, run c3 providers in a repo whose roster has a kimi, z.ai or MiniMax entry and confirm a new file under <CODEX_HOME>/c3-budget/.cache-*.json. Remedy: In a child, allow c3 providers only with --no-network, the same force call_tool_with_child already applies, and run consult --dry-run preflight with network off and without the login probe, as router explain already sets no_network on its context.

### Prior findings

- F02-1 - fixed - findings writes, snapshot, update, init, and index build/rebuild/embed are Refused in the exhaustive child_gate match and in the writing-form test.
- F02-2 - fixed - Branch edits are Refused by child_gate. doctor --fix and the hook still use child_or_reviewer_worktree, which includes every role and a throwaway cwd.
- F02-3 - still-open - run_refusal still exempts role maintenance and the mark is still an environment variable. CHANGELOG Known limits states that. Not re-filed.
- F02-4 - fixed - is_throwaway_worktree lowercases the name, then requires is_throwaway_name (prefix plus 32 hex) and a .git file. This delta does not change that.
- F02-6 - still-open - ensure_private_dir still create_dir_all's parents with no link check. CHANGELOG Known limits now names it. Not re-filed.
- F02-7 - fixed - Priors refresh still requires a real non-dry run outside the helper. --status is excluded. The new gate still allows --status.
- F04-1 - fixed - Backfill, flush and forget are refused before the lock, in a child and in a throwaway worktree. The new test checks the findings bytes and the spool.
- F04-2 - fixed - budget set is Refused before write_snapshot. budget show still runs. The live quota cache is a different write (finding #1).
- F04-3 - fixed - Event hosts enter the payload cwd before collect_lines, and update::hook_line returns for a child or throwaway worktree. The new test starts in the main checkout.

## Verdict: HOLD

F04-1, F04-2 and F04-3 are closed, but two forms the new table allows still fetch vendor quota and write the live budget cache later consults read.

### Blockers

_(none)_

### Unproven scenarios

- The reported gate (1902 passed, 0 failed, 1 ignored) was not re-run; the shell is disabled.
- A live vendor fetch and the resulting cache file were not executed (RC1).
- Whether SurrealKv open_read creates a store file on c3 index query was not checked.
- Unix detach spawn was not read line by line; the Windows spawn passes a null environment, so the background inherits.
- panel/plan.rs was left unread past the diff hunk, as the brief set it aside.
- index query against a configured ws connection or embedder URL was not traced past open_read.

### First-run checklist (observable)

_(none)_
