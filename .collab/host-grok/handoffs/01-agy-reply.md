# Handoff 01 - Gemini (agy): reply

Date: 2026-12-07 17:42 local. Author: Gemini (agy) (model gemini-4-hydrogen-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-hydrogen-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (20 models).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 8 of 19 for -Provider gemini (nothing applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: 494f57d7-0bec-4134-9cc4-c4854fb46c86.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-hydrogen-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-9dc98e2984d648df9367dc76ab2e63c6` of HEAD 9efdb1dcd4929440118127847c66404c4c75169e (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `e4c5caa1-b90e-4a25-8af3-468a7fd31a7b` (source: events).
Brief: (none, prompt only). Reviewed: 9efdb1d, base 9efdb1dcd4929440118127847c66404c4c75169e, tree sha256 d810da4216cd, 0 changed files.
Bridge outcome: usable reply. Wall time: 261.8 s. Tokens: in 261991 (cached 6890396), out 35549, reasoning 23758.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `main..HEAD` - the range changes 17 files, 1058 lines (1019 insertions, 39 deletions).
Verdict: HOLD - Grok host detection, marker scrubbing, SessionStart hook, C3_CHILD isolation, and waiting notices are sound, but grok_log_windows_at breaks on >1 MiB logs when the tail seek splits a multi-byte UTF-8 character and lacks tests for the tail-seek path. Findings: 0 blocker, 1 major, 2 minor, 0 note (F01-1..F01-3, tracked in `findings.json`). Structured reply: `handoffs/01-agy-reply.reply.json`.
Raw event stream: `handoffs/01-agy-reply.events.jsonl`.
Verbatim reply follows.

---

Diff review of `feat/host-grok` (`main..HEAD`, 17 files in `.collab/host-grok/handoffs/01-claude-diff.81ec718f5e879d35c1c05d8f5e643d3260fd8ccb5ef84cae0c4af4fcea9d3ae2.patch`). No commands were run (read-only consultation).

### 1. Detection and marker scrub
`crates/c3-core/src/host.rs` places `C3_HOST=grok` first and detects `GROK_SESSION_ID` or `GROK_AGENT` (non-empty) immediately after Z Code (`ZCODE_SESSION_ID` / `ZCODE_PROJECT_DIR`) and before Claude Code, Antigravity, Kimi, Codex, Qwen, and Muse. `HOST_MARKER_NAMES` scrubs the five exact names `GROK_SESSION_ID`, `GROK_AGENT`, `GROK_WORKSPACE_ROOT`, `GROK_HOOK_EVENT`, and `GROK_HOOK_NAME` with no `GROK_` prefix scrub, preserving `GROK_HOME`, `GROK_PLUGIN_ROOT`, `GROK_PLUGIN_DATA`, `GROK_SANDBOX`, `GROK_AUTH_PATH`, `GROK_AGENT_DASHBOARD`, `XAI_API_KEY`, and `GROK_CODE_XAI_API_KEY`. This matches `docs/hosts.md` and is covered by unit tests in `host.rs`, `crates/c3/tests/scrub_markers.rs`, and `crates/c3-cli/tests/compat_wave5.rs`.

### 2. SessionStart hook
`plugin/.grok-plugin/plugin.json` wires `./skills`, `./hooks/grok.json`, and `./mcp_config.json` without duplicating skills/rules or modifying `plugin/hooks/hooks.json` (whose `startup|resume|compact` matcher does not match Grok's `new|load`). `crates/c3/src/hook/mod.rs` (`run_grok`) prints `{}` inside `C3_CHILD`, reads bounded stdin JSON (1 MiB / 1 s timeout), resolves `cwd` (or `workspacePaths[0]`) then `workspaceRoot`, honours only `new` and `load` from the event (falling back to `--source`), appends `GROK_WAITING_RULE` on both success and failure, and prints one `{"systemMessage":...}` line with exit `0`. One unproven detail: on Windows `run_grok` uses `pointer_line_with_skill`, which emits PowerShell `& "<exe>" ...` syntax rather than `zcode_pointer_line`; whether Grok CLI's Windows tool shell accepts `& "..."` is unverified (`RC3`).

### 3. Reviewer isolation under `C3_CHILD`
`crates/c3-core/src/engine.rs` (`plan_grok`) restricts a `grok` reviewer to `--tools read_file,list_dir,grep`, `--disallowed-tools use_tool,search_tool,write,run_terminal_command`, `--permission-mode dontAsk`, `--disable-web-search`, and `--no-subagents`, while `crates/c3/src/engines/grok.rs` (`grok_child_env`) strips `XAI_API_KEY`/`GROK_CODE_XAI_API_KEY` unless `C3_GROK_ALLOW_API_KEY=1`. `crates/c3/src/engines/subprocess.rs` (`run_turn`) always calls `scrub_host_markers`, removing the five Grok session/hook variables and setting `C3_CHILD=1`. `crates/c3/src/mcp/mod.rs` restricts `c3 mcp` under `C3_CHILD` to the 10 read-only tools even when Grok markers remain in the environment (verified by `crates/c3-cli/tests/hook_grok.rs`).

### 4. Waiting notice
`GROK_WAITING_RULE` and `GROK_WAITING_NOTICE` (`crates/c3/src/hook/mod.rs`) direct Grok sessions to prefer non-detached background commands (`block_until_ms` 0), explain Windows kill-on-close Job behavior and Unix process-group survival on `--detach`, and state that `/compact` does not re-run SessionStart. `crates/c3/src/consult/detach.rs` omits the R30 `/compact` hint for `grok` and prints `waiting_notice("grok")`; `crates/c3/src/work/detach.rs` also prints `waiting_notice`.

### 5. `grok-log` budget window
`crates/c3/src/budget/mod.rs` reads `GROK_HOME/logs/unified.jsonl` (or `~/.grok/logs/unified.jsonl`) before the manual snapshot when a plan seats the `grok` engine, picking the last open `USAGE_PERIOD_TYPE_WEEKLY` `billing: fetched credits config` entry. However, **finding #1 (major)**: `grok_log_windows_at` seeks to `len - 1 MiB` and calls `read_to_string`, which fails with `InvalidData` and drops the window if the byte offset lands mid-UTF-8 (or on any invalid UTF-8 byte in the tail), and the `> 1 MiB` path is untested. Minor gaps are in `providers_quota_cell` (`finding #2`) and `plugin/skills/coordinate/SKILL.md` (`finding #3`).

### Reading coverage
I read the full patch and inspected `host.rs`, `hook/mod.rs`, `cli/hook.rs`, `consult/detach.rs`, `work/detach.rs`, `engines/grok.rs`, `engines/mod.rs`, `engines/subprocess.rs`, `c3-core/src/engine.rs`, `mcp/mod.rs`, `budget/mod.rs`, `providers.rs`, `plugin/mcp_config.json`, `plugin/hooks/hooks.json`, and `plugin/skills/coordinate/SKILL.md`. I did not run builds or tests.

## Requested checks
- **RC1** (addresses **finding #1**): Run `cargo test -p c3 budget::tests` after adding a `> 1 MiB` `unified.jsonl` test with multi-byte UTF-8 around the `len - 1 MiB` boundary. Working directory: repo root. Permission: read-only (with test added in workspace-write). Observation: current code fails to return the open weekly window when `start` lands inside a multi-byte UTF-8 sequence. Budget: < 30 s.
- **RC2**: Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` per `.c3/DEPLOY_CHECKLIST.md`. Working directory: repo root. Permission: read-only. Observation: all formatting, lint, unit, and integration tests (`hook_grok`, `compat_wave5`, `scrub_markers`) pass. Budget: full test suite.
- **RC3**: In a live Grok CLI session on Windows, run `grok plugin validate plugin`, install `c3@c3`, start a new and resumed session, and execute the exact `consult --explain coordinate` pointer line from `systemMessage`. Working directory: repo root. Permission: workspace-write / live Grok CLI. Observation: SessionStart surfaces `systemMessage`, `c3:coordinate` and `c3` MCP load, and the pointer command executes without a shell syntax error. Budget: 1 session.
- **RC4**: Run `c3 work --detach` under `C3_HOST=grok` in a test or scratch repo and inspect stderr. Working directory: repo root. Permission: workspace-write. Observation: stderr prints `GROK_WAITING_NOTICE`. Budget: 1 command.

---

### Findings

- **F01-1** [major] `crates/c3/src/budget/mod.rs:456`, `crates/c3/src/budget/mod.rs:461`, `crates/c3/src/budget/tests.rs:945` - grok_log_windows_at seeks to an arbitrary byte offset (len - 1 MiB) and calls read_to_string, causing any multi-byte UTF-8 character split at the seek boundary (or any invalid UTF-8 byte in the tail) to fail the read and silently drop the grok-log budget window. Trigger: A unified.jsonl file larger than 1 MiB where len - 1048576 falls inside a multi-byte UTF-8 character (e.g., non-ASCII text in a prior log line) or where the last 1 MiB contains invalid UTF-8 bytes. Evidence: read-code: start is computed as len.saturating_sub(1024 * 1024), seeked via SeekFrom::Start(start), and read with file.read_to_string(&mut buf) before splitting on '\n'; read_to_string errors return Vec::new().; read-code: grok_log_windows_at_reads_a_temp_file_and_not_other_engines only writes a single short JSON line, leaving the start > 0 seek/truncation path untested. Verify: Write a >1 MiB unified.jsonl whose byte at (len - 1048576) is the continuation byte of a multi-byte UTF-8 sequence followed by a valid open weekly billing line, and call grok_log_windows_at. Remedy: Read raw bytes with file.read_to_end(&mut bytes); when start > 0, locate the first b'\n' byte and slice past it (returning empty if none), then decode lines lossily (e.g. String::from_utf8_lossy or per-line from_utf8) before calling windows_from_grok_log.
- **F01-2** [minor] `crates/c3/src/budget/mod.rs:1470`, `crates/c3/src/budget/mod.rs:56` - providers_quota_cell does not show the observation age (seen Nd ago) for grok-log windows even when !w.fresh and days old, and BudgetWindow::source's doc comment omits grok-log. Trigger: Running `c3 providers` when a grok plan's newest open weekly reading in unified.jsonl is >= 1 day old (which grok-log returns and budget_multiplier treats as a floor only). Evidence: read-code: providers_quota_cell only appends '(seen Nd ago)' when w.source is 'snapshot', 'codex-rollout-8d', or 'codex-recorded'.; read-code: BudgetWindow::source doc comment lists `codex-rollout` | `kimi-usages` | `zai-quota` | `muse-usage` | `agy-usage` | `snapshot` without `grok-log`. Verify: Inspect `c3 providers` output with a grok-log reading whose ts is 3 days before now and resets_at is 4 days ahead. Remedy: Append `(seen {days}d ago)` in providers_quota_cell when w.source == "grok-log" and days >= 1 (or !w.fresh), and add `grok-log` to BudgetWindow::source's doc comment.
- **F01-3** [minor] `plugin/skills/coordinate/SKILL.md:63`, `plugin/skills/coordinate/SKILL.md:92` - plugin/skills/coordinate/SKILL.md leaves the Grok CLI waiting bullet as a one-liner that omits --detach recovery and /compact non-rehydration, and omits GROK_WORKSPACE_ROOT, GROK_HOOK_EVENT, and GROK_HOOK_NAME from the scrubbed-markers list. Trigger: A Grok CLI coordinator reading only the coordinate skill after a detached run or compaction, or checking which GROK_* variables are scrubbed. Evidence: read-code: Line 63 states only 'background command (`block_until_ms` 0), not `--detach`; no polling', whereas lines 59-62 for Kimi, Qwen, Muse, and Z Code document --status/--wait and compaction; line 92 lists only GROK_SESSION_ID / GROK_AGENT while crates/c3-core/src/host.rs:76-80 also scrubs GROK_WORKSPACE_ROOT, GROK_HOOK_EVENT, and GROK_HOOK_NAME. Verify: Compare plugin/skills/coordinate/SKILL.md lines 63 and 92 against docs/hosts.md and crates/c3-core/src/host.rs:76-80. Remedy: Expand the Grok CLI bullet in SKILL.md to note --status / --wait recovery if --detach is used and that /compact does not rehydrate via SessionStart, and list GROK_WORKSPACE_ROOT, GROK_HOOK_EVENT, and GROK_HOOK_NAME alongside GROK_SESSION_ID / GROK_AGENT.

### Prior findings

_(none)_

## Verdict: HOLD

Grok host detection, marker scrubbing, SessionStart hook, C3_CHILD isolation, and waiting notices are sound, but grok_log_windows_at breaks on >1 MiB logs when the tail seek splits a multi-byte UTF-8 character and lacks tests for the tail-seek path.

### Blockers

_(none)_

### Unproven scenarios

- All cargo build, clippy, and test targets (run_command was unavailable in this read-only consultation).
- Live Grok CLI 1.0.100 behavior: whether `grok plugin install` honors plugin/.grok-plugin/plugin.json's `hooks` and `mcpServers` paths, interprets `timeout: 20` in seconds, and injects `systemMessage` on `new` and `load`.
- Whether Grok CLI's Windows tool shell executes PowerShell `& "<exe>" consult --explain coordinate` printed by `run_grok` via `pointer_line_with_skill` without syntax error.
- `grok_log_windows_at` behavior on files > 1 MiB (including when the last billing entry precedes the 1 MiB tail window).
- `c3 work --detach` stderr output under `C3_HOST=grok` (tested only for `c3 consult --detach` in compat_wave5.rs).

### First-run checklist (observable)

_(none)_
