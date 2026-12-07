# Handoff 04 - Kimi (kimi): diffreview-kimi

Date: 2026-12-07 03:25 local. Author: Kimi (kimi) (model kimi-code/kimi-for-coding, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/kimi-for-coding [kimi] (provider from -Provider, model from -Model; engine kimi (C:\Users\Dmytro\.kimi-code\bin\kimi.exe); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (~/.kimi-code/credentials) - Kimi Code plan (managed oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 13 of 19 for -Provider kimi (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: 19d3ce2f-9c16-4a89-bc92-ae2489d40aa3.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-97ffd4c408e746b4a952eb1669681a37.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/kimi-for-coding` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-9ce4889d290e4663b2e38bbcbb4a613e` of HEAD abbde568383fdf76b2768cc063acc4c31fbff920 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage kimi :: kimi-code/kimi-for-coding in this task's ledger; other lineage(s): gemini :: gemini-4-hydrogen-high [agy]). Result thread: `session_aeb8e9f6-302b-4cab-8dab-91bb97766f45` (source: events).
Brief: `.collab/host-qwen/handoffs/03-qwen-diffreview-kimi.md` (sha256 7a50b20b19d4). Reviewed: abbde56, base abbde568383fdf76b2768cc063acc4c31fbff920, tree sha256 4ac3d810cd36, 0 changed files.
Bridge outcome: usable reply. Wall time: 196.5 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `main..HEAD` - the range changes 21 files, 943 lines (891 insertions, 52 deletions).
Verdict: ACCEPT - No new blockers or majors: the three still-open items are minors/notes whose fixes are already accepted and scheduled in the follow-up commit, and the first review's HOLD cause (the hook timeout unit) is now verified from the installed CLI source. Findings: 0 blocker, 0 major, 0 minor, 1 note (F04-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/04-kimi-diffreview-kimi.reply.json`.
Raw event stream: `handoffs/04-kimi-diffreview-kimi.events.jsonl`.
Verbatim reply follows.

---

**Q1 — missed items.** One new note (finding #1): `QWEN_WAITING_NOTICE` (crates/c3/src/hook/mod.rs:49) is printed on every platform, but its survival evidence is Windows-only ("Windows Job breakaway succeeds"); on Unix the notice asserts survival with a Windows-only parenthetical and no verification. Everything else the first review covered holds up on re-read: the `QWEN_CODE_` prefix plus the bare `QWEN_CODE` name (crates/c3-core/src/host.rs:56,67) scrubs every audited session marker while `ALIBABA_API_KEY`/`QWEN_HOME` survive (unit-tested, host.rs:733-786 and crates/c3/tests/scrub_markers.rs); detection order (host.rs:144) lets inner codex/claude/antigravity markers win over Qwen's, with `C3_HOST` override; `run_qwen` checks `in_c3_child()` before touching stdin (hook/mod.rs:301), bounds stdin (1 MiB / 1 s), and every failure path prints `c3:` lines and exits 0; the auto/claude-code path is untouched (only the `extract_antigravity_cwd`→`extract_hook_cwd` rename); `c3 work --detach` prints the Qwen notice via `waiting_notice` (crates/c3/src/work/detach.rs:182), and the `/compress` hint lives only in consult detach because work detach never had an R30 hint (pre-existing scope, not a qwen gap). Worst-case hook latency ≈ 1 s stdin + 3 s update + 2 s branch + 3 s CI ≈ 9 s, comfortably under the 20 s timeout.

**Q2 — fix shape.** Right, with two cautions. (a) Skill name: `pointer_line` has exactly one caller (`collect_lines`, hook/mod.rs:119); thread the name from `run_qwen` and default to today's constant so auto/claude-code/antigravity stay byte-identical. Note the Antigravity plugin is also named `c3` (plugin/.antigravity-plugin/plugin.json:2), so `codex-consult:coordinate` is arguably wrong there too — pre-existing, but the fix should not entrench it. (b) Source fallback: `extract_hook_source` collapses absent→"startup" (hook/mod.rs:286-292), so the fix must distinguish absent (return an Option) to fall back to the CLI `--source`; and keep `run_antigravity`'s hardcoded "startup" (hook/mod.rs:269) — if the shared stdin/cwd helper also starts honoring JSON `source` for Antigravity, a `compact` source would newly inject the re-hydration line and break the byte-identical invariant. Sharing the stdin/cwd block itself is safe (run_qwen:305-321 duplicates run_antigravity:252-268 verbatim today). Add the F02-4 verify command as a regression test.

**Q3 — bundle/docs.** The manifest fields, the `hooks: "hooks/qwen.json"` precedence claim, `contextFileName: "QWEN.md"` and the `c3:*` skill naming are consistent with the coordinator's installed-CLI reading; the matcher mirrors the Claude plugin's hooks.json (same `startup|resume|compact` — `clear` omitted in both, a consistent convention, not a defect); the install/uninstall steps and the 0.2.7+ note are coherent (F02-5 tracks the bump). The three new files lack a trailing newline — cosmetic. The one real install risk remains the deferred live link (RC2).

**Q4 — prior verdicts.** No disagreement. F02-1: reading the installed CLI's `readCommandHookTimeout` (seconds, ×1e3) is the correct verification source, and the headroom math above supports `timeout: 20`. F02-2: rejection matches the repo convention — every consult/engine suite is `#![cfg(windows)]` on fake `.cmd` launchers; detection/scrub/hook logic is covered cross-platform by the c3-core unit tests and the host_qwen hook tests, and the residual POSIX detach gap stays listed as unproven.

## Requested checks
- RC1 (finding #1): on Linux or macOS, in the repo: `C3_HOST=qwen-code cargo test --test host_qwen`, plus a `C3_HOST=qwen-code c3 consult --task t --prompt x --detach` against a fake codex; settled when the detached child's survival off-Windows is known and the notice text is confirmed or platform-qualified. workspace-write; 10 min.
- RC2 (Q3): on Windows, `qwen extensions link <checkout>/plugin` and start a session; settled when hooks/qwen.json loads exactly once (no hooks/hooks.json double-load), the `c3: WAITING RULE (Qwen Code host).` line appears, and the `c3:*` skills plus the `c3` MCP server load. workspace-write (user extension dir); 5 min.

---

### Findings

- **F04-1** [note] `crates/c3/src/hook/mod.rs:49` - QWEN_WAITING_NOTICE states the detached child 'survives this command's exit (Windows Job breakaway succeeds)' and is printed verbatim on every platform via waiting_notice (crates/c3/src/consult/detach.rs:733, crates/c3/src/work/detach.rs:182); the survival evidence is Windows-only, so on Linux/macOS the notice asserts an unverified claim and carries a Windows-only parenthetical. Trigger: c3 consult --detach or c3 work --detach with coordinator host qwen-code on Linux/macOS. Evidence: read-code: The constant's text names Windows Job breakaway as the survival evidence and has no platform conditional.; read-code: Both call sites print waiting_notice(host) unconditionally; waiting_notice returns QWEN_WAITING_NOTICE for qwen-code on any OS.; inferred: The non-Windows spawn path is described as a plain spawn; no qwen-specific Unix survival verification exists in the wave evidence. Verify: On Linux or macOS run `C3_HOST=qwen-code c3 consult --task t --prompt x --detach` with a fake codex and observe whether the detached child survives and how the notice reads (RC1). Remedy: Platform-qualify the notice (cfg-split the parenthetical, or verify Unix detach survival for the qwen host and drop the Windows-only aside).

### Prior findings

- F02-3 - still-open - Confirmed at crates/c3/src/hook/mod.rs:444: pointer_line hardcodes 'skill codex-consult:coordinate' and is fed to run_qwen via collect_lines (hook/mod.rs:119), while compaction_line (hook/mod.rs:427) already says c3:coordinate; the qwen-only parameterization fix is pending in the follow-up commit.
- F02-4 - still-open - Confirmed: run_for_host (hook/mod.rs:106) calls run_qwen without the CLI source, and run_qwen (hook/mod.rs:300-338) duplicates run_antigravity's stdin/JSON/cwd block (hook/mod.rs:251-268); the CLI-source fallback and shared-helper fix is pending.
- F02-5 - still-open - Cargo.toml:6 and plugin/qwen-extension.json:5 are still 0.2.6 while docs/hosts.md:141 states the hook needs 0.2.7+ (the finding cited line 136; the note now sits at line 141 — claim unchanged); bump is deferred to merge/release by wave rule with a CHANGELOG reminder pending.

## Verdict: ACCEPT

No new blockers or majors: the three still-open items are minors/notes whose fixes are already accepted and scheduled in the follow-up commit, and the first review's HOLD cause (the hook timeout unit) is now verified from the installed CLI source.

### Blockers

_(none)_

### Unproven scenarios

- Live `qwen extensions link plugin/` session on Windows (deferred by the operator): single-load of hooks/qwen.json vs hooks/hooks.json, QWEN.md context injection, c3:* skill discovery, c3 MCP startup.
- qwen-code --detach survival and notice wording on Linux/macOS (finding #1).
- Whether the installed Qwen CLI exports any session marker outside QWEN_CODE / QWEN_CODE_* (the live env audit is handoff 01's evidence; I did not re-run it).
- Qwen Code hook matcher semantics against the source values (assumed regex over source, Claude/Gemini-compatible, per the coordinator's installed-CLI reading).

### First-run checklist (observable)

_(none)_
