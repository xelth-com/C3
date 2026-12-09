# Handoff 02 - Gemini (agy): diff-review-gemini

Date: 2026-12-07 09:40 local. Author: Gemini (agy) (model gemini-4-hydrogen-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-hydrogen-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (20 models).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 8 of 19 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: 0ab931eb-bff7-40c1-b7c4-a4a1aea0de1b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-hydrogen-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-bff72f1c657e44828d4f2b357eebe5b0` of revision d465c4ce24885b20787f58420c6398a244647fb5 (--rev v0.2.8; removed after the run).
Parent thread: (none - new thread). Result thread: `69059ebf-84db-42d5-a7fb-e0ffc6495c3b` (source: events).
Brief: `.collab/host-codex-integration/handoffs/01-coordinator-diff-review.md` (sha256 6d0aaa81b432). Reviewed: d465c4c, base d465c4ce24885b20787f58420c6398a244647fb5, tree sha256 005d986518b5, 0 changed files. Live HEAD at launch: 30c7e59d27cb33bcb34383290a862d82c658a411.
Bridge outcome: usable reply. Wall time: 276.6 s. Tokens: in 312503 (cached 4054746), out 42691, reasoning 30567.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `v0.2.7..v0.2.8` - the range changes 21 files, 659 lines (436 insertions, 223 deletions).
Verdict: ACCEPT - The v0.2.7..v0.2.8 Codex coordinator changes preserve existing hosts, enforce marker/operator boundaries and role isolation, and have only minor waiting-notice and documentation skew. Findings: 0 blocker, 0 major, 2 minor, 1 note (F02-1..F02-3, tracked in `findings.json`). Structured reply: `handoffs/02-agy-diff-review-gemini.reply.json`.
Raw event stream: `handoffs/02-agy-diff-review-gemini.events.jsonl`.
Verbatim reply follows.

---

## Summary

Reviewed the `v0.2.7..v0.2.8` patch (`.collab/host-codex-integration/handoffs/01-coordinator-diff-review.ce483969fd0fbd17b58f848e8187ae4e96db7ba9376216107d7014a365fb7f92.patch`, 21 files) and the corresponding source at `v0.2.8`. The Codex host integration is sound with two minor issues and one documentation note.

## Answers to Brief Checks

1. **Host detection precedence and marker/operator boundary (`crates/c3-core/src/host.rs`, `crates/c3/src/engines/mod.rs`):**
   - `coordinator_host_from` preserves precedence: `C3_HOST` (valid values only) -> Claude Code -> Antigravity -> Kimi Code -> Codex (`CODEX_SESSION_ID` or `CODEX_TOOL_CALL_ID`) -> `unknown` (`CODEX_THREAD_ID` alone remains `unknown`).
   - `HOST_MARKER_NAMES` and `HOST_MARKER_PREFIXES` add Codex CLI/desktop session and IPC variables (`CODEX_TOOL_CALL_ID`, `CODEX_SHELL`, `CODEX_VERSION`, `CODEX_PERMISSION_PROFILE`, `CODEX_INTERNAL_ORIGINATOR_OVERRIDE`, `CODEX_MANAGED_PACKAGE_ROOT`, `CODEX_APP_TOOLS_PIPE_PATH`, `CODEX_TASK_WORKSPACE_VERIFYING_IDENTITY`, `NODE_REPL_TRUSTED_BROWSER_CLIENT_SHA256S`, `CODEX_MANAGED_BY_`, `BROWSER_USE_ACCESS_`) while keeping operator settings (`CODEX_HOME`, `CODEX_API_KEY`, `OPENAI_API_KEY`, `CODEX_MCP_NODE_PATH`, `CODEX_CONSULT_*`, `AGY_ACCOUNT`, `CLAUDE_CODE_USE_BEDROCK`, `KIMI_*` non-session). Verified in `crates/c3/tests/scrub_markers.rs` and `crates/c3-cli/tests/compat_wave5.rs`.

2. **Native hook config, bounded input, child fast path, and waiting advice (`plugin/.codex-plugin/plugin.json`, `plugin/hooks/codex.json`, `crates/c3/src/hook/mod.rs`, `crates/c3/src/consult/detach.rs`):**
   - `plugin/.codex-plugin/plugin.json` exposes `./skills/` and `./hooks/codex.json` (`c3 hook --host codex`, `timeout: 20`).
   - `run_json_hook` checks `in_c3_child()` before reading stdin or touching `cwd`/git, immediately printing `{}` and exiting `0`.
   - `read_hook_object` / `read_stdin_bounded` skips TTY stdin, caps at `MAX_HOOK_STDIN_BYTES` (1 MiB), falls back to `{}` after `HOOK_STDIN_TIMEOUT` (1000 ms), validates string fields via `hook_field`, honors `source` (`compact` triggers `compaction_line()`), and always exits `0`.
   - `detach.rs` omits the Claude/Kimi agent `/compact` hint for `codex` and prints `CODEX_WAITING_NOTICE` on stderr.
   - **Minor defect (finding #1):** `HookHost::Codex` passes `CODEX_WAITING_NOTICE` (post-detach wording) to `SessionStart` instead of a SessionStart-specific waiting rule.

3. **Role isolation and MCP environment forwarding (`crates/c3-core/src/engine.rs`, `crates/c3/src/consult/prompt.rs`, `crates/c3/src/mcp/mod.rs`, `plugin/templates/codex-config.toml`):**
   - Codex review turns pass `REVIEW_ISOLATION` (`features.plugins=false`, `skills.include_instructions=false`) and `SUBAGENT_OFF` via `bridge_config_for`, plus `REVIEWER_NOT_COORDINATOR` in `prompt::assemble` (never on `c3 work`).
   - `plugin/templates/codex-config.toml` sets `env_vars = ["C3_CHILD"]` and `[mcp_servers.c3.env] C3_HOST = "codex"`, matching `c3 mcp` (`handle_message_with_child` filters `tools/list` to 10 `CHILD_READ_ONLY_TOOLS` and refuses mutations when `C3_CHILD` is set; `run_cli` inherits `C3_HOST=codex`).

4. **Other hosts and version/packaging skew:**
   - No regressions found in `claude-code`, `antigravity`, or `kimi-code` hooks, detach notices, or marker scrubbing.
   - Version `0.2.8` is consistent across `Cargo.toml`, `Cargo.lock`, `.claude-plugin/marketplace.json`, `plugin/.claude-plugin/plugin.json`, `plugin/.antigravity-plugin/plugin.json`, and `plugin/.codex-plugin/plugin.json`.
   - **Minor skew (finding #2):** `plugin/README.md` still states Codex CLI has no native coordinator bundle and omits the new Codex plugin/MCP files. **Note (finding #3):** `plugin/skills/coordinate/SKILL.md` omits Codex CLI from the `Wait without blocking` and `Worker-tier contract` host lists.

## Incomplete Reading & Verification

Did not read the tail of `crates/c3/src/work/mod.rs` (lines 1201-2077), the middle/tail of `crates/c3/src/consult/orchestrate/mod.rs` (lines 1601-8455), or run `cargo test` / `cargo clippy` (`run_command` disallowed).

## Requested checks

- **RC1:** Run `cargo test -p c3-core -p c3 --test scrub_markers` and `cargo test -p c3-cli --test compat_wave5 --test hook_antigravity` from the repo root (read-only) to confirm all host-detection, scrubbing, and hook tests pass on this revision (budget: < 2 min).

---

### Findings

- **F02-1** [minor] `crates/c3/src/hook/mod.rs:32`, `crates/c3/src/hook/mod.rs:107` - HookHost::Codex reuses the post-detach CODEX_WAITING_NOTICE on SessionStart instead of a dedicated SessionStart waiting rule. Trigger: Starting a Codex CLI session with the C3 plugin enabled triggers `c3 hook --host codex` before any `--detach` command has run. Evidence: read-code: Antigravity and KimiCode pass dedicated ANTIGRAVITY_WAITING_RULE / KIMI_WAITING_RULE strings on SessionStart (c3: WAITING RULE ...), whereas HookHost::Codex passes CODEX_WAITING_NOTICE, which refers to "the printed --wait command" and omits --detach startup guidance, --wait-timeout-sec bounding, and anti-polling advice. Verify: Inspect `c3 hook --host codex` output on SessionStart startup and compare with `c3 hook --host kimi-code`. Remedy: Add a CODEX_WAITING_RULE constant (`c3: WAITING RULE (Codex CLI host). Start long reviews/panels with --detach, bound --wait with --wait-timeout-sec below your shell tool limit, use --status to reconnect, and do not poll in a loop.`) and pass it in HookHost::Codex while keeping CODEX_WAITING_NOTICE for waiting_notice("codex") on detach.
- **F02-2** [minor] `plugin/README.md:3`, `plugin/README.md:90`, `plugin/README.md:119` - plugin/README.md contradicts the v0.2.8 release by stating Codex CLI has no native coordinator bundle and omitting its plugin, hook, and MCP template files. Trigger: An operator or agent reading `plugin/README.md` to install or configure C3 for Codex CLI. Evidence: read-code: Lines 3-4 and 90-91 state native bundles exist only for Claude Code, Antigravity, and Kimi Code and that Codex CLI retains only ledger host detection and CLI surface; lines 31-41, 67-76, and 115-125 omit plugin/.codex-plugin/plugin.json, plugin/hooks/codex.json, and plugin/templates/codex-config.toml. Verify: Compare `plugin/README.md` against `docs/hosts.md` and `CHANGELOG.md` in `v0.2.8`. Remedy: Update plugin/README.md to list Codex CLI alongside the other three native hosts, document `codex plugin marketplace add` / `codex plugin add c3@c3` and `/hooks` trust, and reference `plugin/hooks/codex.json` and `plugin/templates/codex-config.toml`.
- **F02-3** [note] `plugin/skills/coordinate/SKILL.md:49`, `plugin/skills/coordinate/SKILL.md:195` - plugin/skills/coordinate/SKILL.md documents Codex CLI at the top but omits a Codex CLI bullet under Wait without blocking and Worker-tier contract. Trigger: A Codex CLI coordinator reading the Wait without blocking or Worker-tier contract sections of `c3:coordinate`. Evidence: read-code: Lines 17-19 add `### In Codex CLI`, while lines 49-56 and 197-200 list only Antigravity, Kimi Code, and Claude Code. Verify: Inspect lines 47-56 and 195-200 of `plugin/skills/coordinate/SKILL.md`. Remedy: Add a concise Codex CLI bullet under `Wait without blocking` (noting `--detach` + `--wait --wait-timeout-sec` / `--status`) and under `Worker-tier contract`.

### Prior findings

_(none)_

## Verdict: ACCEPT

The v0.2.7..v0.2.8 Codex coordinator changes preserve existing hosts, enforce marker/operator boundaries and role isolation, and have only minor waiting-notice and documentation skew.

### Blockers

_(none)_

### Unproven scenarios

- Compilation and runtime execution of the Rust test suite (`cargo test`, `cargo clippy`) on this revision were not run in this read-only consultation.
- Live Codex CLI SessionStart hook execution after `/compact` (source: "compact") and MCP server launch under `codex-cli 0.169.0` rely on the brief's empirical summary rather than direct command output.

### First-run checklist (observable)

_(none)_
