# Handoff 03 - Gemini (agy): gemini-zcode-diff-review

Date: 2026-12-07 10:08 local. Author: Gemini (agy) (model gemini-4-hydrogen-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-hydrogen-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (usable reply 21 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 8 of 19 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: ff207b84-f01d-428b-a5ad-dc040d51df6c.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-hydrogen-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-f279de7dd04144efb1ca4b41289faaeb` of HEAD 6eff675c58003864e88b6e967653e5b7b8f9097e (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage gemini :: gemini-4-hydrogen-high in this task's ledger). Result thread: `0886df57-d067-4e13-bae8-9e92feeb0aff` (source: events).
Brief: `.collab/zcode-host/handoffs/01-zcode-diff-review.md` (sha256 84e3bfc74840). Reviewed: 6eff675 + uncommitted, base 6eff675c58003864e88b6e967653e5b7b8f9097e, tree sha256 d33d29a0af41, 18 changed files.
Bridge outcome: usable reply. Wall time: 322.7 s. Tokens: in 282381 (cached 3704218), out 43733, reasoning 32064.
Engine turns: 1.
Warnings: the -Diff patch includes 3 untracked file(s) with their content (--diff-untracked; redacted only where a value looks like a secret): `crates/c3-cli/tests/hook_zcode.rs`, `plugin/.zcode-plugin/plugin.json`, `plugin/hooks/zcode.json`.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Z Code host detection, child-env scrubbing, SessionStart JSON hook, plugin wiring, tests, and documentation satisfy the stated invariants with only minor wording/concurrency notes and no blocker or major defects. Findings: 0 blocker, 0 major, 3 minor, 3 note (F03-1..F03-6, tracked in `findings.json`). Structured reply: `handoffs/03-agy-gemini-zcode-diff-review.reply.json`.
Raw event stream: `handoffs/03-agy-gemini-zcode-diff-review.events.jsonl`.
Verbatim reply follows.

---

Verdict: **ACCEPT** (no blocker or major defects in the patch; three minor items and three notes below).

### Q1. Detection (`crates/c3-core/src/host.rs`)
`COORDINATOR_HOSTS` and `coordinator_host_from` check `C3_HOST` first (exact match against `claude-code`, `antigravity`, `kimi-code`, `codex`, `zcode`, `unknown`), then `ZCODE_SESSION_ID` or `ZCODE_PROJECT_DIR` non-empty -> `zcode`, before Claude Code, Antigravity, Kimi Code, and Codex.
- **Can `C3_HOST` fail to repair a mislabeling?** No: `C3_HOST` runs before all marker checks, is not scrubbed by `HOST_MARKER_NAMES`, and overrides `ZCODE_*` in every command (`c3 consult`, `c3 work`, `c3 mcp` children, `c3 telemetry`). Note that `C3_HOST` is case- and whitespace-sensitive (intentional per `host_detection_order`).
- **When is `ZCODE_PROJECT_DIR` alone wrong?** If a user or integrated terminal sets `ZCODE_PROJECT_DIR` persistently outside an agent session (or starts another host inside Z Code without setting `C3_HOST`), `ZCODE_PROJECT_DIR` alone labels it `zcode`; `C3_HOST=<actual>` repairs this.

### Q2. `run_zcode` (`crates/c3/src/hook/mod.rs`)
- **Non-zero exit:** None observed. `in_c3_child()` prints `{}` and returns `0`; all stdin/JSON/`cwd` errors route through `print_json_hook_result` and return `0`; `compaction_line()` swallows `resolve_coordinator` errors via `.ok()?`.
- **Second line printed:** None observed. `C3_CHILD` prints `{}`; `session_context_json_line` uses `serde_json::json!().to_string()`, escaping all newlines inside `additionalContext`.
- **Waiting:** Two bounded waits exist: (1) an unclosed non-TTY stdin pipe waits up to `HOOK_STDIN_TIMEOUT` (`1000 ms`) before falling back to `{}` (note: any partial <1 MiB input on a pipe that never closes is discarded); (2) `collect_lines_with_pointer` bounds git/CI/update checks (`2 s` / `3 s` / `3 s`), all well inside `timeoutMs: 20000`. Note also that `hook_source` maps unrecognized `source` strings to `""`, so an explicit `--source compact` would still fire on an unknown event `source` (tested intentionally in `hook_zcode.rs`; `hooks/zcode.json` omits `--source`).

### Q3. Scrub (`crates/c3-core/src/host.rs`, `crates/c3-core/src/claude.rs`)
- `HOST_MARKER_PREFIXES` (`ZCODE_`) removes all 24 observed `ZCODE_*` variables, and `HOST_MARKER_NAMES` removes `CLAUDE_CODE_SESSION_ID`, `CLAUDE_PROJECT_DIR`, and `CLAUDE_SESSION_ID`. `ZAI_*`, `CLAUDE_PLUGIN_ROOT`, and `CLAUDE_PLUGIN_DATA` are untouched by `scrub_host_markers` (and the `claude` engine continues using its strict allow-list in `child_environment`).
- No missing Z Code marker was found in the documented set, though any future non-`ZCODE_`/non-listed env var exported by Z Code (or an operator-set `ZCODE_*` variable like `ZCODE_HTTP_PROXY`) would be un-scrubbed or swept respectively.

### Q4. Plugin (`plugin/.zcode-plugin/plugin.json`, `plugin/hooks/zcode.json`)
- All paths (`./skills`, `./hooks/zcode.json`, `./mcp_config.json`) exist inside `plugin/` without `..`; `version` is omitted to match Kimi and resolve from `.claude-plugin/marketplace.json`; `plugin/rules/` has no Z Code file; `plugin/hooks/hooks.json` is untouched.
- **Conventional `hooks/hooks.json` risk (minor):** On Unix or when Z Code's command hook uses a POSIX shell, `hooks/hooks.json` succeeds alongside `hooks/zcode.json`. Z Code drops its plain text, so context is not duplicated, but both run `repo_models::hook_line()` concurrently at `SessionStart`.

### Q5. Docs and `CHANGELOG.md`
Code matches the docs across detection, scrubbing, `telemetry/classes.rs` (`claude-code`-only judge hint), `detach.rs`, and hook schemas, with two minor wording issues (`CHANGELOG.md` saying "the plugin roots survive" while `ZCODE_PLUGIN_ROOT`/`ZCODE_PLUGIN_DATA` are scrubbed; `docs/hosts.md` disagreeing on whether MCP servers get `CLAUDE_*` session ids) plus `ZCODE_WAITING_NOTICE` hardcoding `c3 consult --status` even for `c3 work --detach`.

### Reading gaps
Read-only consultation with no command execution: did not run `cargo test`/`clippy`/`plugin validate` locally, did not inspect Z Code's external runtime source, and did not read unrelated `c3` subcommands outside `host`, `hook`, `consult/detach`, `work/detach`, `engines`, `mcp`, `telemetry/classes`, `setup/repo_models`, and the touched tests/docs.

## Requested checks
- **RC1** (live repo checkout, `read-only`): Run `cargo test -p c3-core host; cargo test -p c3 --lib hook; cargo test -p c3 --test scrub_markers; cargo test -p c3-cli --test hook_zcode --test compat_wave5 --test wave6_live_diffs --test wave9_consilium -- --test-threads=1` to verify all unit and integration tests pass on the uncommitted tree (budget: ~2 min).
- **RC2** (live Z Code app on Windows and/or macOS/Linux, `workspace-write`): Install `plugin/` via `.claude-plugin/marketplace.json`, start a Z Code session in a test repo, and verify `plugin/.zcode-plugin/plugin.json` loads `./mcp_config.json`, `c3:coordinate` skill, and `hooks/zcode.json` `additionalContext`, and observe `hooks/hooks.json` behavior without breaking `SessionStart` (budget: 1 session start).

---

### Findings

- **F03-1** [minor] `crates/c3/src/hook/mod.rs:1481`, `crates/c3/src/work/detach.rs:182` - ZCODE_WAITING_NOTICE hardcodes `c3 consult --status`, which misnames the status command when emitted by `c3 work --detach` under Z Code. Trigger: Run `c3 work --detach` inside a Z Code session (`ZCODE_SESSION_ID` or `C3_HOST=zcode`). Evidence: read-code: ZCODE_WAITING_NOTICE says `come back with c3 consult --status, or run --wait as a background command and end your turn`.; read-code: `c3 work --detach` prints `crate::hook::waiting_notice(c3_core::host::coordinator_host())` to stderr right after printing `come back : c3 work --task ... --status --id ...` on stdout. Verify: Run `c3 work --detach` with `C3_HOST=zcode` and inspect stderr vs stdout `come back :` line. Remedy: Reword ZCODE_WAITING_NOTICE to say `come back with --status` (or `c3 consult --status / c3 work --status`), matching the subcommand-neutral style of ANTIGRAVITY_WAITING_NOTICE.
- **F03-2** [minor] `plugin/hooks/hooks.json:9`, `plugin/hooks/zcode.json:6`, `crates/c3/src/hook/mod.rs:139` - When Z Code runs on a POSIX shell (or Windows with sh/pwsh available), both `plugin/hooks/zcode.json` and the conventional `plugin/hooks/hooks.json` execute `c3 hook` at SessionStart, creating a concurrent repo-model repair race. Trigger: SessionStart in Z Code on macOS/Linux (or Windows with a POSIX shell) in a repository whose `AGENTS.md` or `.claude/agents/*.md` needs a model repair. Evidence: read-code: `plugin/hooks/hooks.json` runs `c3-hook.ps1`/`c3-hook.sh` (`c3 hook` without `--host`) on `startup|resume|compact`.; read-code: Both `HookHost::Auto` and `HookHost::Zcode` invoke `collect_lines_with_pointer`, which calls `crate::setup::repo_models::hook_line()`.; read-code: `repo_models` exchanges repaired files and moves concurrent edits to `<name>.displaced-<UTC time>`. Verify: Start a Z Code session on macOS/Linux (or run `sh plugin/hooks/c3-hook.sh` concurrently with `c3 hook --host zcode`) in a repo with a pinned `.claude/agents/*.md` and check for `.displaced-*` files. Remedy: Keep `plugin/hooks/hooks.json` untouched for Claude Code compatibility as decided, and optionally skip creating a `.displaced-*` backup in `repo_models` when the concurrent content already matches `new_content`.
- **F03-3** [minor] `CHANGELOG.md:26`, `docs/hosts.md:1962`, `docs/hosts.md:1971` - `CHANGELOG.md` and `docs/hosts.md` contain minor wording contradictions regarding scrubbed Z Code plugin roots and MCP session-id exposure. Trigger: Reading `CHANGELOG.md` and `docs/hosts.md` against `crates/c3-core/src/host.rs`. Evidence: read-code: `CHANGELOG.md` states under Added that `ZAI_*` and `the plugin roots survive`, without noting that `ZCODE_PLUGIN_ROOT` and `ZCODE_PLUGIN_DATA` are scrubbed by `HOST_MARKER_PREFIXES` (`ZCODE_`).; read-code: `docs/hosts.md` first states `a Z Code plugin's MCP server is given the workspace root but no session id` and later states `Z Code gives every command, hook and MCP server it starts the same session id and workspace root under two spellings`. Verify: Inspect `CHANGELOG.md` `[Unreleased]` and `docs/hosts.md` `## Host detection` after updating the wording. Remedy: Qualify `CHANGELOG.md` to specify that `CLAUDE_PLUGIN_ROOT`, `CLAUDE_PLUGIN_DATA`, and `KIMI_PLUGIN_ROOT` survive while `ZCODE_PLUGIN_ROOT`/`ZCODE_PLUGIN_DATA` are scrubbed, and clarify in `docs/hosts.md` whether MCP servers receive the `CLAUDE_` session id or none.
- **F03-4** [note] `crates/c3/src/hook/mod.rs:1662`, `crates/c3/src/hook/mod.rs:57` - `run_zcode` falls back to `--source` when the event JSON carries an unrecognized `source` string, and `read_stdin_bounded` waits up to 1000 ms (`HOOK_STDIN_TIMEOUT`) on an unclosed non-TTY stdin pipe. Trigger: Invoke `c3 hook --host zcode --source compact` with `{"source":"unknown"}` or keep stdin pipe open without closing. Evidence: read-code: `hook_source` returns `""` when `source` is not in `HOOK_SOURCES`, and `run_zcode` uses `fallback_source` whenever `hook_source(&obj)` is empty.; read-code: `HOOK_STDIN_TIMEOUT` is 1000 ms in `read_stdin_bounded`, discarding partial input if the pipe stays open past 1000 ms. Verify: Covered by `zcode_hook_prints_the_session_lines_as_one_json_line` in `crates/c3-cli/tests/hook_zcode.rs`. Remedy: Intentional and bounded (well under `timeoutMs: 20000`, and `hooks/zcode.json` passes no `--source`); no code change required unless strict event-source precedence over `--source` is wanted for unknown strings.
- **F03-5** [note] `crates/c3/src/hook/mod.rs:1724` - On Windows, `zcode_default_explain_command` wraps `exe` in double quotes without escaping UNC `\\` prefixes or shell metacharacters, which can break Git Bash execution for UNC paths. Trigger: Run `c3 hook --host zcode` without `--explain-command` from a Windows UNC path and execute the printed command in Git Bash. Evidence: read-code: `zcode_default_explain_command` formats `format!("\"{exe}\" consult --explain coordinate")` on Windows, noting in its docstring that `$`, backtick, `"`, and `%` are printed as-is. Verify: Inspect `zcode_default_explain_command` output for `\\server\share\c3.exe`. Remedy: No fix needed for local drive paths; optionally note UNC `\\` paths in the docstring alongside `$`, backtick, `"`, and `%`.
- **F03-6** [note] `.claude-plugin/marketplace.json:3`, `.claude-plugin/marketplace.json:13` - `.claude-plugin/marketplace.json` still describes the plugin as for Claude Code and Antigravity only, despite being Z Code's documented marketplace entry. Trigger: Browse the marketplace entry in Z Code. Evidence: read-code: Both `description` strings in `.claude-plugin/marketplace.json` name only `Claude Code and Antigravity`. Verify: Inspect `.claude-plugin/marketplace.json` lines 3 and 13. Remedy: Update the marketplace descriptions to include Kimi Code and Z Code when convenient.

### Prior findings

_(none)_

## Verdict: ACCEPT

Z Code host detection, child-env scrubbing, SessionStart JSON hook, plugin wiring, tests, and documentation satisfy the stated invariants with only minor wording/concurrency notes and no blocker or major defects.

### Blockers

_(none)_

### Unproven scenarios

- Live Z Code plugin loader acceptance of `plugin/.zcode-plugin/plugin.json`, `plugin/hooks/zcode.json` (`statusMessage`, `timeoutMs`, `type: "process"`), `mcpServers: "./mcp_config.json"`, and `~/.zcode/cli/config.json` schema could not be verified from repository files alone.
- Whether Z Code exports any environment variables outside the `ZCODE_*` prefix and the three `CLAUDE_*` names listed in `crates/c3-core/src/host.rs` (`zcode_session_names_are_scrubbed_as_read_live`) is not independently observable from this repository.
- No `cargo` test, `clippy`, `fmt`, or plugin validator commands could be executed in this read-only consultation (reported test results come from the brief).

### First-run checklist (observable)

_(none)_
