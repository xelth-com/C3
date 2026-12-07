# Handoff 01 - Qwen: diff-review of the Qwen Code host wave

Date: 2026-12-07. Base commit: `f5c7b68` (v0.2.6, = main); reviewed commit `abbde56` (main..HEAD, one commit). The patch is in this task's handoffs (`--diff main..HEAD`).

## Question

Is the `qwen-code` coordinator-host wave correct and safe to merge: host detection and the child-env scrub, the `c3 hook --host qwen-code` stdin/output contract, the waiting rules vs Qwen Code's actual means, and the extension packaging?

## Delta since the last review

First review of this task. One commit adds Qwen Code (`qwen-code`) as a coordinator host alongside `claude-code`/`antigravity`:

- `crates/c3-core/src/host.rs`: `C3_HOST=qwen-code` accepted; markers `QWEN_CODE_SESSION_ID`/`QWEN_CODE` resolve `qwen-code` AFTER claude-code/antigravity/codex; `HOST_MARKER_NAMES` += bare `QWEN_CODE`, `HOST_MARKER_PREFIXES` += whole `QWEN_CODE_`.
- `crates/c3/src/hook/mod.rs`: `HookHost::QwenCode`; `run_qwen` (plain lines + `QWEN_WAITING_RULE`, bounded stdin 1 MiB/1 s, enters input `cwd`, honours `source`, silent under `C3_CHILD`, always exit 0); `waiting_notice("qwen-code")`; `extract_antigravity_cwd` renamed `extract_hook_cwd` (shared); new `extract_hook_source`.
- `crates/c3/src/consult/detach.rs`: R30 wave-boundary hint prints `/compress` on `qwen-code` (Antigravity still gets none, others `/compact`).
- `plugin/qwen-extension.json`, `plugin/hooks/qwen.json`, `plugin/QWEN.md`: the Qwen extension bundle over the SHARED `skills/` (no copies). Claude Code's `hooks/hooks.json` and Antigravity's files untouched.
- Tests: new `crates/c3-cli/tests/host_qwen.rs` (6), host/hook unit tests, `scrub_markers` witnesses; six existing test env-scrub helpers also remove `QWEN_CODE`/`QWEN_CODE_*`.
- Docs: `docs/hosts.md`, CHANGELOG `[Unreleased]`, README, plugin/README, coordinate/setup-providers skills.

## CURRENT invariants claimed

- A reviewer/worker child never inherits a Qwen session marker; `ALIBABA_API_KEY` and every operator API key survive the scrub (no scrubbed prefix matches them).
- `c3 hook` default/`claude-code`/`antigravity` output is byte-unchanged; `qwen-code` mode prints plain lines (Qwen injects SessionStart stdout as context), never the Antigravity `injectSteps` JSON.
- Every hook failure path prints one `c3:` line and exits 0; inside `C3_CHILD` the qwen hook prints nothing.
- The detached child on Windows survives the shell command's exit (Job breakaway) but sends no host notification; the waiting notice arms `loop_wakeup` + `--status` instead.
- `c3 mcp` under `C3_CHILD=1` exposes only the 10 read-only tools and refuses the rest (host-agnostic guard).

## Changed files

Base commit `f5c7b68`, fingerprint not computed (the ledger records `tree_sha256`).

| File | Change |
|---|---|
| `crates/c3-core/src/host.rs` | detection step 5, marker lists, unit tests |
| `crates/c3/src/hook/mod.rs` | Qwen constants, `run_qwen`, shared cwd extractor, source extractor, tests |
| `crates/c3/src/cli/hook.rs` | `--host` doc |
| `crates/c3/src/consult/detach.rs` | `/compress` hint branch |
| `crates/c3/tests/scrub_markers.rs` | Qwen witnesses, `ALIBABA_API_KEY` kept |
| `crates/c3-cli/tests/host_qwen.rs` | new: hook + consult integration (Windows consult part) |
| `crates/c3-cli/tests/{claude_engine,compat_wave5,hook_antigravity,wave6_live_diffs,wave9_consilium,work}.rs` | env-scrub helpers remove Qwen markers |
| `plugin/qwen-extension.json`, `plugin/hooks/qwen.json`, `plugin/QWEN.md` | new extension bundle |
| `plugin/skills/{coordinate,setup-providers}/SKILL.md`, `plugin/README.md`, `README.md`, `docs/hosts.md`, `CHANGELOG.md` | host docs |

## Open findings

_(none - new task)_

## Evidence

- Live env audit (names only) in a Qwen Code session: `QWEN_CODE` + 13 `QWEN_CODE_*` (session/agent/prompt ids, launcher pid, project dir, model identity, managed-npm pins, relaunch controls); API keys outside the prefix.
- Live Windows probe: `consult --detach` printed `job breakaway = yes`; the background (pid 22404) stayed `running` across later shell commands after the launching command exited; probe tree killed afterwards.
- Installed Qwen CLI facts (package source): SessionStart is a plain-text context event; hook stdin carries `session_id/cwd/hook_event_name/source/model/permission_mode`; sources `startup|resume|compact` (`compact` fired after compression); the compaction command is `/compress` (altNames `summarize`, custom keep-instructions) - there is no `/compact`; an explicit extension `hooks` path takes precedence over `hooks/hooks.json` discovery; background tasks send `<task-notification>` on exit; `loop_wakeup` delaySeconds clamped [60, 3600].
- Checks: fmt clean; clippy `-D warnings` clean; `c3-core`+`c3` units 0 failures; targeted `hook_antigravity`/`compat_wave5`/`mcp_integration`/`host_qwen` pass; full `c3-cli` single-threaded 378 passed / 0 failed.
- Live MCP probe: `C3_CHILD=1` -> 10 tools, `c3_finish_task` refused; without it 20 tools.

## Questions

- **Q1.** Any `QWEN_CODE_*` name that is operator CONFIG rather than a session marker (would the whole-prefix scrub break a legitimate child), or any live marker the lists miss?
- **Q2.** Is the detection order (qwen after codex) and the empty-marker semantics right? Any host that sets `QWEN_CODE` incidentally?
- **Q3.** `run_qwen` stdin handling: bounds, failure paths, cwd/source extraction - any way it hangs, panics, or leaks coordinator lines into a child?
- **Q4.** Are the waiting rule and the `/compress` hint accurate for Qwen Code's real tools? Is the detach notice's "no task-notification for a detached run" claim right?
- **Q5.** Extension manifest: hooks precedence, MCP server shape, context file, skill discovery - anything that would double-load Claude's hook or fail to load on Windows?
- **Q6.** Test coverage gaps and doc inaccuracies.

Answer by number. Keep it under 900 words.