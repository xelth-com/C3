# Handoff 03 - Qwen: second diff-review of the Qwen Code host wave (kimi)

Date: 2026-12-07. Base commit: `f5c7b68` (v0.2.6, = main); reviewed commit `abbde56` (main..HEAD, one commit, same revision the first review saw). The patch is in this task's handoffs (`--diff main..HEAD`).

Reviewer note: the second seat was planned for `meta` (muse), but its subscription hit its usage limit at 02:19 (reset 03:29); the operator confirmed muse is out, so the second non-Alibaba lab is `kimi` (Kimi Code, window reset 02:16, available).

## Question

Independent second read of the `qwen-code` coordinator-host wave: is it correct and safe to merge, and did the first review miss anything?

## Delta since the last review

Follows: `handoffs/02-agy-diffreview-gemini.md` (gemini :: gemini-4-hydrogen-high, verdict HOLD, 0 blockers). The CODE is unchanged since that review (fixes land in the follow-up commit). What changed is the findings state, verified by the coordinator:

- **F02-1 verified (no change needed)**: Qwen Code's hook `timeout` is SECONDS - the installed CLI's `readCommandHookTimeout` returns `value * 1e3` for a configured value (legacy-ms only for large values, with a warning); `timeout: 20` = 20 s. The live extension link is deferred by the operator (after merge + reinstall).
- **F02-2 rejected**: Windows-only consult tests are the repo convention - all 14 consult/engine integration suites are `#![cfg(windows)]` (fake `.cmd` launchers; CI runs Linux workspace tests, the Windows gate is local). `host_qwen`'s hook tests are cross-platform.
- **F02-3 accepted, fix pending**: `pointer_line` cites `skill codex-consult:coordinate` in qwen mode; the Qwen extension registers `c3:coordinate`. Will be parameterized for `qwen-code` only (auto/claude-code/antigravity output stays byte-identical).
- **F02-4 accepted, fix pending**: `run_for_host` drops the CLI `--source` for `QwenCode` (empty stdin + `--source compact` loses the re-hydration line), and `run_qwen` duplicates `run_antigravity`'s stdin/cwd block. Will fall back to the CLI source and share one helper.
- **F02-5 (note)**: versions bump at merge/release by wave rule; a CHANGELOG reminder will name `plugin/qwen-extension.json` in the bump set.
- Settled from this coordinator session's own tool schemas: Qwen Code HAS a one-shot cron (`cron_create` with `recurring: false`), and `loop_wakeup` is directly callable (the coordinator armed one this session) - the coordinate skill's wording is accurate.

## CURRENT invariants claimed

- A reviewer/worker child never inherits a Qwen session marker; `ALIBABA_API_KEY` and every operator API key survive the scrub.
- `c3 hook` default/`claude-code`/`antigravity` output is byte-unchanged; `qwen-code` prints plain lines + the Qwen waiting rule, never `injectSteps` JSON.
- Every hook failure path prints `c3:` lines and exits 0; inside `C3_CHILD` the qwen hook prints nothing.
- On Windows a `--detach` child survives the shell command's exit (Job breakaway verified live) but sends no host notification; the notice arms `loop_wakeup` + `--status`.
- `c3 mcp` under `C3_CHILD=1` exposes only the 10 read-only tools (host-agnostic guard, verified live).

## Changed files

Base commit `f5c7b68`, fingerprint not computed (the ledger records `tree_sha256`). Same 21 files as handoff 01's table: `crates/c3-core/src/host.rs`, `crates/c3/src/hook/mod.rs`, `crates/c3/src/cli/hook.rs`, `crates/c3/src/consult/detach.rs`, `crates/c3/tests/scrub_markers.rs`, `crates/c3-cli/tests/host_qwen.rs` (new), six test env-scrub helpers, `plugin/qwen-extension.json` + `plugin/hooks/qwen.json` + `plugin/QWEN.md` (new), skills/README/docs/CHANGELOG.

## Open findings

From `c3 findings --task host-qwen --list`:

- **F02-3** proposed - `crates/c3/src/hook/mod.rs:444` - pointer skill name in qwen mode (fix pending).
- **F02-4** proposed - `crates/c3/src/hook/mod.rs:106,300` - dropped CLI `--source` + duplicated stdin/cwd block (fix pending).
- **F02-5** proposed (note) - version parity at release time (CHANGELOG reminder pending).
- F02-1 verified, F02-2 rejected (see delta).

## Evidence

- Everything in handoff 01's Evidence section still holds (live env audit, detach survival probe, hook probes, MCP child guard, full check suite: fmt/clippy clean, 378 c3-cli integration tests passed / 0 failed).
- `handoffs/02-agy-diffreview-gemini.md` + `.reply.json` - the first review verbatim.
- Installed Qwen CLI source: `readCommandHookTimeout` (seconds), SessionStart plain-text context, `source: compact` after `/compress`, explicit hooks-path precedence.

## Questions

- **Q1.** Anything the first review missed in detection/scrub/hook/detach (correctness, failure paths, security)?
- **Q2.** Is the planned F02-3/F02-4 fix shape right (qwen-only skill name; CLI-source fallback; one shared stdin/cwd helper), and does it risk the byte-identical output of the other hosts?
- **Q3.** Extension bundle and docs: any inaccuracy that would bite a real Qwen Code install on Windows?
- **Q4.** Any finding you disagree with (F02-1 verified / F02-2 rejected)?

Answer by number. Keep it under 700 words.