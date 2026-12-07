# Handoff 05 - Kimi (kimi): kimi-zcode-port-review

Date: 2026-12-07 12:39 local. Author: Kimi (kimi) (model kimi-code/kimi-for-coding, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/kimi-for-coding [kimi] (provider from -Provider, model from -Model; engine kimi (C:\Users\Dmytro\.kimi-code\bin\kimi.exe); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (~/.kimi-code/credentials) - Kimi Code plan (managed oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 13 of 19 for -Provider kimi (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: ae4ac18a-dec3-4bea-b151-53e45b475281.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-1496e409531d48c2aaf390da215b1b19.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/kimi-for-coding` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-bf0bf12fdbec4b379f3a072c2b605e2b` of HEAD ddde20700df63b192957e358b41fdd676c9141d3 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage kimi :: kimi-code/kimi-for-coding in this task's ledger; other lineage(s): gemini :: gemini-4-hydrogen-high [agy]). Result thread: `session_ed8919dc-5ed9-4a93-8ec6-df0ac6e0f06d` (source: events).
Brief: `.collab/zcode-host/handoffs/04-zcode-port-diff-review.md` (sha256 a28e264cc43e). Reviewed: ddde207 + uncommitted, base ddde20700df63b192957e358b41fdd676c9141d3, tree sha256 1f2b6c8e745b, 21 changed files.
Bridge outcome: usable reply. Wall time: 520.1 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All six pre-existing hosts are intact on main's surfaces, the three wrapper refactors are behaviour-preserving, the Z Code hook arm meets every stated invariant, and the only residual item is the now-documented F03-5 UNC-quoting limitation (note severity). Findings: none. Structured reply (prompt-only transport): `handoffs/05-kimi-kimi-zcode-port-review.reply.json`.
Raw event stream: `handoffs/05-kimi-kimi-zcode-port-review.events.jsonl`.
Verbatim reply follows.

---

Verdict: **ACCEPT** — the port preserves the three newer hosts (and the other three) exactly, and the Z Code behaviour is correct and well tested.

### Q1. Detection (`crates/c3-core/src/host.rs`)
The six pre-existing arms of `coordinator_host_from` are untouched: the patch inserts only the `"zcode" => return "zcode"` `C3_HOST` arm and the Z Code marker check before the Claude Code arm. No marker set that resolved to an existing host on main resolves differently now unless it also carries a non-empty `ZCODE_SESSION_ID` or `ZCODE_PROJECT_DIR` — and only Z Code sets those, so the affected sets are exactly Z Code sessions nested inside another host's shell (innermost host wins; `C3_HOST` overrides both ways, unit-tested). Empty markers and other `ZCODE_*` names (`ZCODE_HTTP_PROXY`) stay non-hints. The removed Codex-wave assertion `ZCODE_SESSION_ID -> unknown` is rightly replaced by `zcode`, covered by unit tests and the dry-run matrix in `hook_zcode.rs`. One deliberate, documented side effect: children of ALL hosts (e.g. a Claude Code coordinator's `claude` reviewer) now lose `CLAUDE_PROJECT_DIR`/`CLAUDE_SESSION_ID` (new exact `HOST_MARKER_NAMES`); nothing in the codebase reads them and the docs state the rationale.

### Q2. The Z Code arm and the wrapper refactors (`crates/c3/src/hook/mod.rs`)
The `Zcode` arm reuses `run_json_hook`: `{}` at once inside a C3 child, always exit 0, 1 MiB stdin cap, TTY skip, 1 s open-pipe fallback — invariant 3 holds by construction; failures travel in-band as `c3: hook check failed - …` in the same `hookSpecificOutput` JSON shape. `zcode_hook_source` lower-cases and accepts only `startup|resume|clear|compact`, else falls back to `--source`, matching tests and docs. The three refactors are behaviour-preserving: the pointer text (built from `--explain-command` or `current_exe()` plus the telemetry env switch) has no cwd dependence, so building it before `set_current_dir` is safe; line order, `Printed` de-duplication and the 400-char cap are unchanged. The other six modes keep their exact signatures via unchanged wrappers, and the passing suites (hook_kimi, hook_antigravity, host_qwen, work, claude_engine) pin their output. Minor intentional asymmetry, documented: unlike the codex/kimi arms, the zcode arm honours the CLI `--source` as fallback.

### Q3. Harnesses
The added `|| c3_core::host::is_host_marker(&k)` disjunct only strips marker variables from the parent environment; each harness then sets its own env (verified in `work.rs:566`, `claude_engine.rs:119`, `hook_antigravity.rs:29`, `hook_kimi.rs:29`, `host_qwen.rs:42`). `compat_wave5`, `wave6_live_diffs`, `wave9_consilium` already cleared through `is_host_marker` on main, so the suites are now uniform. `hook_zcode.rs` additionally clears `CLAUDE*` and `ZAI_*`. Nothing a test needs is removed.

### Q4. Other host dispatch
All coordinator-host dispatch is zcode-aware where required: `waiting_notice` has the `zcode` arm (F03-1 fixed); the compact-hint condition at `consult/detach.rs:716` already includes `zcode` (`/compact`; only qwen-code gets `/compress`); `work/detach.rs:189` prints `waiting_notice(host)`; `build_coordinator` and the dry-run `coordinator :` line are host-agnostic; the telemetry judge-class hint is `claude-code`-only and the docs say so. The MCP read-only guard and `repo_models` are host-agnostic (C3_CHILD), and the docs' "Claude Code hook under Z Code" section addresses the dual-hook concurrency. `c3 doctor` has no host dispatch. No main addition for codex/qwen/muse was dropped or bent.

### Q5. Docs
No contradictions found. The duplicated Kimi-markers paragraph is now once; the CHANGELOG scrub wording now says exactly which plugin roots survive (`CLAUDE_PLUGIN_ROOT`/`CLAUDE_PLUGIN_DATA`) and that the `ZCODE_` twins are swept; the MCP session-id wording is consistent (workspace root, no session id). The detection doc's "a Claude Code started from a Z Code shell" names one example — the same holds for every host's session started inside Z Code (the code comment covers all).

### Prior findings
- **F03-1 fixed.** `ZCODE_WAITING_NOTICE` names no subcommand — "come back with the printed --status command" — matching both the `c3 consult` and `c3 work` `come back :` lines.
- **F03-3 fixed.** CHANGELOG and `docs/hosts.md` now agree with `host.rs`.
- **F03-5 still-open (documented).** The double-quote wrapping is unchanged; the doc comment now discloses that `$`, backtick, `"`, `%` and UNC paths print unescaped/untested. Claim unchanged, so not re-filed; a UNC-installed `c3.exe` would still print a Git-Bash-broken pointer command.

### Not verified here
Live Z Code loader behaviour (CLI 0.18.3) is taken from the recorded checks; no cargo/validator runs were possible in this read-only worktree.

## Requested checks
- **RC1** (live checkout, workspace-write): run what the recorded checks skipped — `cargo test -p c3-cli` in full plus `cargo test -p c3-core -p c3` — to prove no untouched c3-cli test regressed (budget: one full run, ~10 min).

---

### Findings

_(none)_

### Prior findings

- F03-1 - fixed - ZCODE_WAITING_NOTICE now reads 'come back with the printed --status command' and names no subcommand, so it is correct for both `c3 consult --detach` and `c3 work --detach` (hook/mod.rs patch lines 1526-1529; work/detach.rs:176,189 prints the work-specific come-back line first).
- F03-3 - fixed - CHANGELOG [Unreleased] now states the CLAUDE_-spelled plugin roots survive while their ZCODE_ twins are swept, and docs/hosts.md consistently says a plugin's MCP server gets the workspace root under both spellings and no session id — both agree with host.rs marker lists.
- F03-5 - still-open - zcode_default_explain_command still wraps the exe in double quotes without escaping; the new doc comment documents that `$`, backtick, '"', '%' print as-is and that a UNC path was never tried. Behaviour unchanged, so the claim stands; it is now disclosed text (note severity). Not re-filed as a new finding.

## Verdict: ACCEPT

All six pre-existing hosts are intact on main's surfaces, the three wrapper refactors are behaviour-preserving, the Z Code hook arm meets every stated invariant, and the only residual item is the now-documented F03-5 UNC-quoting limitation (note severity).

### Blockers

_(none)_

### Unproven scenarios

- Live Z Code CLI 0.18.3 acceptance of .zcode-plugin/plugin.json, hooks/zcode.json and ~/.zcode/cli/config.json is asserted from the brief's recorded checks, not independently observable in this worktree.
- POSIX-side (non-Windows) execution of the zcode hook arm: the integration tests are Windows-only (repo convention); unit tests cover the text functions cross-platform.
- A future Z Code build sending a SessionStart source outside the four known names is handled by design (falls back to --source, no compact line) but is only testable when such a build exists.

### First-run checklist (observable)

- [ ] First real Z Code session: the session context shows exactly one hookSpecificOutput JSON line (pointer naming c3:coordinate, Z Code waiting rule last) and Z Code's log records no failed hook for hooks/zcode.json.
- [ ] A `c3 consult --detach` under Z Code prints `compact now (wave boundary): /compact …` and `waiting rule (Z Code):` on stderr, and stdout's `come back :` line names `c3 consult --task … --status --id …`.
- [ ] The ledger records coordinator.host = zcode, host_by = markers, and child_env_scrubbed lists only ZCODE_*/CLAUDE_PROJECT_DIR/CLAUDE_SESSION_ID names — never values.
- [ ] A reviewer child started from a Z Code session sees none of the scrubbed names but keeps ZAI_API_KEY and CLAUDE_PLUGIN_ROOT.
