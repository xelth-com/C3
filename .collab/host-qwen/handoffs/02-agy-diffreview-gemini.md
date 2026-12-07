# Handoff 02 - Gemini (agy): diffreview-gemini

Date: 2026-12-07 03:13 local. Author: Gemini (agy) (model gemini-4-hydrogen-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-hydrogen-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (usable reply 50 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 8 of 19 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: c1e6d21a-4931-4da4-8a46-aac239f55fb2.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-hydrogen-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-b795146c2c1b4694beefee031549dadc` of HEAD abbde568383fdf76b2768cc063acc4c31fbff920 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `a45bf41d-72e7-4b30-859e-20b00f0c9a54` (source: events).
Brief: `.collab/host-qwen/handoffs/01-qwen-diffreview.md` (sha256 cdc85e6f2061). Reviewed: abbde56, base abbde568383fdf76b2768cc063acc4c31fbff920, tree sha256 4ac3d810cd36, 0 changed files.
Bridge outcome: usable reply. Wall time: 275.1 s. Tokens: in 186261 (cached 2261741), out 37034, reasoning 25201.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `main..HEAD` - the range changes 21 files, 943 lines (891 insertions, 52 deletions).
Verdict: HOLD - The Rust host detection, child-env scrub, hook, and detach logic are sound, but the Qwen extension bundle (specifically hooks/qwen.json timeout: 20 unit and non-double-loading of hooks/hooks.json) has not been verified in a live Qwen Code session. Findings: 0 blocker, 0 major, 4 minor, 1 note (F02-1..F02-5, tracked in `findings.json`). Structured reply: `handoffs/02-agy-diffreview-gemini.reply.json`.
Raw event stream: `handoffs/02-agy-diffreview-gemini.events.jsonl`.
Verbatim reply follows.

---

**Q1.** Scrubbing bare `QWEN_CODE` (`HOST_MARKER_NAMES`) and prefix `QWEN_CODE_` (`HOST_MARKER_PREFIXES`) in `crates/c3-core/src/host.rs` removes all 14 audited runtime/session vars while keeping `ALIBABA_API_KEY`, `BAILIAN_CODING_PLAN_API_KEY`, and `QWEN_HOME`. Since C3 runs no `qwen` engine child (`engines/mod.rs` only has `codex`/`agy`/`muse`/`claude`/`grok`/`kimi`), scrubbing `QWEN_CODE_*` cannot break a supported child, and `claude_auth`/`claude.rs` already uses an allow-list excluding `QWEN_CODE*`. Without auditing Qwen CLI's package source, it remains unproven whether any `QWEN_CODE_*` user config or non-`QWEN_CODE*` marker (e.g., inherited CLI flags) exists.

**Q2.** Placing `QWEN_CODE_SESSION_ID || QWEN_CODE` after `claude-code`, `antigravity`, and `codex` in `coordinator_host_from` (`crates/c3-core/src/host.rs:144-146`) is right: an inner `codex`/`claude`/`agy` session launched from a Qwen terminal still resolves to the inner host, while `C3_HOST=qwen-code` overrides the reverse nesting. Empty-string markers are ignored (`!v.is_empty()`), matching the existing markers, and no other supported host sets `QWEN_CODE` incidentally.

**Q3.** `run_qwen` (`crates/c3/src/hook/mod.rs:300-338`) returns `0` with empty stdout immediately when `in_c3_child()` is true, preventing coordinator lines from leaking into children (`c3 mcp` also restricts `C3_CHILD=1` to 10 read-only tools). On stdin, TTY is skipped; piped input uses `read_stdin_bounded` (1 MiB cap, 1000 ms timeout) so an open pipe degrades to `{}` within ~1 s without hanging. `extract_hook_cwd` and `extract_hook_source` are panic-free, non-object/bad JSON/missing-`cwd` errors print one `c3: hook check failed - ...` line plus `QWEN_WAITING_RULE`, and all paths exit `0`. Minor issues: `run_for_host` ignores `--source` for `HookHost::QwenCode` (finding #4), `pointer_line` still cites `codex-consult:coordinate` instead of `c3:coordinate` (finding #3), and `run_qwen` duplicates `run_antigravity`'s stdin/cwd setup.

**Q4.** `QWEN_WAITING_RULE`, `QWEN_WAITING_NOTICE`, `plugin/QWEN.md`, and `plugin/skills/coordinate/SKILL.md` match the handoff's Qwen CLI facts: `is_background: true` sends `<task-notification>` on exit, `loop_wakeup` `delaySeconds: 1800` sits within `[60, 3600]`, and `crates/c3/src/consult/detach.rs:719-728` emits `/compress`. The detach notice's "no task-notification" claim is accurate: `c3 consult --detach` / `c3 work --detach` exit immediately after spawning a detached process, so Qwen Code tracks no running background shell task unless chained with `--wait`.

**Q5.** `plugin/qwen-extension.json` cleanly shares `plugin/skills/` without copying, sets `contextFileName: "QWEN.md"`, configures `c3 mcp`, and sets `hooks: "hooks/qwen.json"` without touching Claude Code or Antigravity configs. However, `plugin/hooks/qwen.json:11` sets `"timeout": 20` (finding #1): if Qwen Code reads hook `timeout` in milliseconds (Gemini CLI style) rather than seconds (Claude Code style), `c3 hook --host qwen-code` will be killed before finishing. Live extension loading on Windows (`hooks/hooks.json` non-double-loading, `c3` on `PATH`) is also unverified.

**Q6.** Tests cover `host.rs`, `hook/mod.rs`, `scrub_markers.rs`, and `host_qwen.rs`, plus Qwen marker scrubbing in 6 test harnesses. Gaps: `host_qwen::consult` is `#[cfg(windows)]`-only (finding #2), `c3 work --detach` on `qwen-code` has no CLI integration test, and no test validates the JSON manifests or live extension loading. Docs: `docs/hosts.md` references `0.2.7+` while `Cargo.toml` and `plugin/qwen-extension.json` remain `0.2.6` (finding #5), and `coordinate/SKILL.md:125` mentions a Qwen "one-shot cron" not backed by evidence.

**Not read:** remaining `crates/c3-cli/tests/*.rs` files outside the diff, `crates/c3/src/providers/`, `crates/c3/src/work/` beyond `mod.rs`/`detach.rs`, and the installed Qwen CLI source (`run_command` disallowed).

## Requested checks

- **RC1** (finding #1): In the repo checkout (`workspace-write` for user extension link, or `read-only` against installed Qwen CLI source), inspect Qwen CLI's hook timeout unit and run `qwen extensions link <checkout>/plugin` then start a Qwen Code session on Windows. Settled if `timeout: 20` is confirmed as seconds (or updated to `20000` if ms), `c3: WAITING RULE (Qwen Code host).` appears once, no `ScheduleWakeup` line appears, and `c3:*` skills + `c3` MCP load. Budget: 2 min.
- **RC2** (finding #2): On Linux/macOS (or CI), run or extend `host_qwen.rs` consult/detach tests without `#[cfg(windows)]` (`cargo test --test host_qwen`, `read-only`). Settled if `qwen-code` marker detection, `child_env_scrubbed`, `/compress`, and `QWEN_WAITING_NOTICE` pass on POSIX. Budget: 2 min.

---

### Findings

- **F02-1** [minor] `plugin/hooks/qwen.json:11` - `plugin/hooks/qwen.json` specifies `"timeout": 20` without verified unit semantics in Qwen Code; if Qwen Code interprets hook `timeout` in milliseconds rather than seconds, `c3 hook --host qwen-code` will be killed prematurely. Trigger: Any Qwen Code session start where `c3 hook --host qwen-code` takes >20 ms (e.g., 1 s stdin wait, 2 s branch scan, or 3 s CI check). Evidence: read-code: Hook entry sets `"timeout": 20` alongside `"type": "command"` and `"statusMessage"`.; read-code: Handoff evidence records SessionStart schema, source values, and `hooks` precedence from Qwen CLI source, but records neither the `timeout` unit nor a live `qwen extensions link` test.; assumed: Timeout unit (seconds vs milliseconds) was not checked because `run_command` is unavailable in this consultation. Verify: Check Qwen CLI's hook runner source for `timeout` units and run a live Qwen Code session with `qwen extensions link plugin/` (RC1). Remedy: If Qwen CLI uses milliseconds, change `"timeout": 20` to `20000`; if seconds, record the verification in handoff evidence.
- **F02-2** [minor] `crates/c3-cli/tests/host_qwen.rs:428` - All `c3 consult` and `--detach` integration tests for `qwen-code` in `host_qwen.rs` are gated with `#[cfg(windows)]`, leaving Linux/macOS without end-to-end verification of ledger host recording, child scrub, `/compress`, and `QWEN_WAITING_NOTICE`. Trigger: Running `cargo test --test host_qwen` on a non-Windows target. Evidence: read-code: `mod consult` is annotated `#[cfg(windows)]` and relies on `.cmd`/`.ps1` fake codex helpers. Verify: Run `cargo test --test host_qwen -- --list` on Linux/macOS to confirm `consult::*` tests are absent. Remedy: Add a `#[cfg(not(windows))]` POSIX shell fake-codex launcher (or cross-platform unit tests over `detach::start_detached_run` / `work::detach::start_detached`) covering `qwen-code` on Unix.
- **F02-3** [minor] `crates/c3/src/hook/mod.rs:444` - `pointer_line` hardcodes `skill codex-consult:coordinate` in `c3 hook --host qwen-code` output, whereas Qwen Code registers the skill as `c3:coordinate` (and `compaction_line` already says `c3:coordinate`). Trigger: Any Qwen Code SessionStart hook run (`c3 hook --host qwen-code`). Evidence: read-code: `pointer_line` formats `codex-consult: coordinator rules - skill codex-consult:coordinate (or {cmd}); telemetry: {}`.; read-code: `docs/hosts.md` states Qwen Code discovers the shared skills as `c3:consult`, `c3:coordinate`, etc., matching `plugin/qwen-extension.json` `"name": "c3"`. Verify: Run `c3 hook --host qwen-code` and inspect the second stdout line. Remedy: Parameterize the skill prefix in `pointer_line` (or `collect_lines`) so `qwen-code` (and `antigravity`) print `c3:coordinate` while `auto`/`claude-code` keep `codex-consult:coordinate`.
- **F02-4** [minor] `crates/c3/src/hook/mod.rs:106`, `crates/c3/src/hook/mod.rs:300` - `run_for_host` drops the CLI `--source` argument for `HookHost::QwenCode`, and `run_qwen` duplicates `run_antigravity`'s stdin-read, JSON-parse, and `set_current_dir` logic. Trigger: Invoking `c3 hook --host qwen-code --source compact` with empty stdin. Evidence: read-code: `HookHost::QwenCode => run_qwen(collab_dir, explain_command)` does not pass `source`.; read-code: `run_antigravity` and `run_qwen` repeat identical stdin/JSON/`extract_hook_cwd`/`set_current_dir` blocks. Verify: Run `c3 hook --host qwen-code --source compact < /dev/null` with `CODEX_CONSULT_COORDINATOR` set and check whether the re-hydration line is omitted. Remedy: Extract a shared helper for the JSON hook stdin/cwd setup and fall back to the CLI `source` parameter when the JSON `source` field is absent.
- **F02-5** [note] `docs/hosts.md:136`, `plugin/qwen-extension.json:5`, `Cargo.toml:6` - `docs/hosts.md` states `c3 hook --host qwen-code` requires `0.2.7+`, while `Cargo.toml` and `plugin/qwen-extension.json` are still at `0.2.6`. Trigger: Checking extension manifest version parity when releasing `0.2.7`. Evidence: read-code: Docs state `needs a c3 build that knows the qwen-code host (0.2.7+)`.; read-code: `"version": "0.2.6"`.; read-code: Workspace package version is `"0.2.6"`. Verify: Compare `version` fields across `Cargo.toml` and `plugin/qwen-extension.json`. Remedy: Ensure `plugin/qwen-extension.json` (and `.claude-plugin/plugin.json`, `.antigravity-plugin/plugin.json`) are bumped together when tagging `0.2.7`.

### Prior findings

_(none)_

## Verdict: HOLD

The Rust host detection, child-env scrub, hook, and detach logic are sound, but the Qwen extension bundle (specifically hooks/qwen.json timeout: 20 unit and non-double-loading of hooks/hooks.json) has not been verified in a live Qwen Code session.

### Blockers

_(none)_

### Unproven scenarios

- Live `qwen extensions link plugin/` session startup on Windows (confirming `hooks/hooks.json` is not double-loaded, `hooks/qwen.json` `timeout: 20` unit, `QWEN.md` injection, `c3:*` skill discovery, and `c3` MCP startup).
- Whether any `QWEN_CODE_*` variable in the installed Qwen CLI is user configuration rather than a session/runtime marker, or whether Qwen CLI exports any host marker outside `QWEN_CODE` / `QWEN_CODE_*`.
- Whether Qwen Code provides a one-shot cron tool (referenced in `plugin/skills/coordinate/SKILL.md:125`) and whether `loop_wakeup` is callable outside `/loop`.
- End-to-end `c3 consult --detach` and `c3 work --detach` behavior for `qwen-code` on Linux/macOS.

### First-run checklist (observable)

_(none)_
