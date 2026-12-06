# Handoff 02 - Gemini (agy): agy-diff-review

Date: 2026-12-06 22:28 local. Author: Gemini (agy) (model gemini-4-hydrogen-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-hydrogen-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (20 models).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 8 of 19 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: a79b3a3c-8c2f-402b-8222-5e66aa96b9c5.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-hydrogen-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-ac149e8611284794bed250812a354193` of revision 09ed0a49c365069fa30c7914ef24b402e455eba7 (--rev 09ed0a4; removed after the run).
Parent thread: (none - new thread). Result thread: `674f4fff-e2a1-4223-ae39-1f88338903ec` (source: events).
Brief: `.collab/multi-host/handoffs/01-antigravity-diff-review.md` (sha256 7dcda01a4c9a). Reviewed: 09ed0a4, base 09ed0a49c365069fa30c7914ef24b402e455eba7, tree sha256 d6ef1b08472d, 0 changed files. Live HEAD at launch: 09ed0a49c365069fa30c7914ef24b402e455eba7.
Bridge outcome: usable reply. Wall time: 479.4 s. Tokens: in 377053 (cached 8208871), out 42717, reasoning 27157.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The multi-host wiring, env scrubbing, hook isolation, and MCP child restriction are solid, but agy quota grouping fails when agy entries share an explicit plan and agy_get/agy_windows lack execution tests. Findings: 0 blocker, 1 major, 2 minor, 2 note (F02-1..F02-5, tracked in `findings.json`). Structured reply: `handoffs/02-agy-agy-diff-review.reply.json`.
Raw event stream: `handoffs/02-agy-agy-diff-review.events.jsonl`.
Verbatim reply follows.

---

Review of `main..09ed0a4` (Antigravity coordinator host).

### 1. No host leakage
Verified across `crates/c3-core/src/host.rs` and every subprocess boundary:
- `HOST_MARKER_PREFIXES` (`host.rs:62`) includes `ANTIGRAVITY_`, and `is_host_marker` (`host.rs:73-81`) matches case-insensitively on Windows.
- `scrub_host_markers` (`engines/mod.rs:47-56`) strips markers and sets `C3_CHILD=1` in `run_turn` (`subprocess.rs:624`), `run_with_timeout` (`providers.rs:3252`), and `agy_get` (`budget/mod.rs:959`). `claude` children use an allow-list (`c3-core/src/claude.rs`) that omits `ANTIGRAVITY_*`.
- `AGY_ACCOUNT` survives scrubbing (`scrub_markers.rs`, `compat_wave5.rs`).
- Minor note (finding #3): `C3_HOST` is not scrubbed from non-allow-listed children.

### 2. Hook safety
Verified in `crates/c3/src/cli/hook.rs` and `crates/c3/src/hook/mod.rs`:
- `HookArgs` defaults to `HookHost::Auto`, which shares the unchanged plain-text path with `ClaudeCode` even when `ANTIGRAVITY_AGENT` is set.
- `run_antigravity` returns `{}` immediately when `in_c3_child()` is true (`hook/mod.rs:209-212`).
- Skips stdin if `stdin.is_terminal()`, caps stdin at 1 MiB (`read_stdin_capped`), treats empty stdin as `{}`, calls `set_current_dir` from `cwd` else `workspacePaths[0]`, appends `ANTIGRAVITY_WAITING_RULE` without 400-char line truncation, and always exits `0` with one `injectSteps` JSON line.
- Minor gap: `extract_antigravity_cwd` (`hook/mod.rs:190-200`) checks only `workspacePaths[0]`; an empty string at index 0 does not fall through to index 1.

### 3. MCP child safety
Verified in `crates/c3/src/mcp/mod.rs`:
- When `in_c3_child()` is true, `tools/list` exposes only the 10 `CHILD_READ_ONLY_TOOLS` (`mcp/mod.rs:97-108`) and `tools/call` refuses all 10 mutating/consult/finish/fail/manifest tools (`call_tool_with_child`, lines 280-283) with `refused inside a C3 child (C3_CHILD is set)`.
- Minor note (finding #5): `c3_providers` inside a child still runs `agy models`/`agy usage`/`codex login status` and writes `.cache-agy-*.json` under `<codex home>/c3-budget/` unless `no_network: true` is passed, and `c3_status` allows `wait: true` (blocking up to 3600s).

### 4. Quota probe safety
Verified in `crates/c3/src/budget/mod.rs`:
- `agy_get()` runs `agy usage` inside `bounded::within(30s)` + `bounded::run_registered` (`bounded.rs` drains pipes and tree-kills on timeout).
- `parse_agy` drops malformed lines, out-of-range percentages, bad dates, and non-epoch past resets (`resets_at <= now`); epoch 0 (`1970-01-01T00:00:00Z`) yields `0%` used/elapsed, no `until` date in `providers_quota_cell`, and `None` in `reserve_hold`.
- **Defect (finding #1, major):** When `agy` entries carry an explicit `plan` (e.g. `"plan": "antigravity"`), `budget_key` (`budget/mod.rs:249-263`) collapses Gemini and Claude/GPT entries into one key, and `agy_windows` (`budget/mod.rs:913-917`) picks only the first entry's `agy_model_group` (`Gemini Models`), silently applying Gemini quota to Claude/GPT models.
- **Defect (finding #2, minor):** `c3 providers` (`providers.rs:2204`) reads only `group.first()?` per `(provider, engine)` row, hiding the second quota group and reserve holds when one provider label hosts both Gemini and Claude `agy` entries.
- **Defect (finding #4, minor):** `agy_windows` cache key omits `AGY_ACCOUNT`.

### 5. Dual-host `plugin/` & Windows paths
Verified `plugin/hooks.json`, `plugin/.antigravity-plugin/plugin.json`, `plugin/mcp_config.json`, `plugin/rules/AGENTS.md`, `plugin/skills/*`, and `docs/hosts.md` against Antigravity's plugin/hooks docs (`agy-customizations/docs/plugins.md`, `hooks.md`). Structure and `SessionStart` schema match.

### What was not read
Did not run commands (read-only consultation). Did not read unrelated test suites (`http_engine`, `router` simulation) or `crates/c3-cli/src/main.rs`.

## Requested checks
- **RC1** (settles finding #1): Add a unit test in `crates/c3/src/budget/tests.rs` with two `agy` entries sharing `plan: "agy"` (`gemini-4-hydrogen-high` and `claude-opus-5-5-high`) and run `cargo test -p c3 budget::tests` in repo root (workspace-write, <30s); confirm Claude gets `"Claude and GPT models"` windows rather than `"Gemini Models"`.
- **RC2** (verifies new integration tests): Run `cargo test -p c3-cli --test compat_wave5 --test hook_antigravity --test mcp_integration` and `cargo test -p c3 scrub_markers` in repo root (read-only, <60s) to confirm all new tests pass in the target environment.

---

### Findings

- **F02-1** [major] `crates/c3/src/budget/mod.rs:249`, `crates/c3/src/budget/mod.rs:913` - When agy roster entries specify a non-empty `plan` field, `budget_key` collapses Gemini and Claude/GPT entries under that single plan key and `agy_windows` uses only the first entry's `agy_model_group`, silently applying Gemini quota windows (multiplier and `reserve_hold`) to Claude/GPT `agy` entries (or vice versa). Trigger: A roster with both a `gemini-*` and a `claude-*` (or `gpt-*`) `agy` entry sharing an explicit `"plan": "antigravity"` (or any non-empty `plan`). Evidence: read-code: `budget_key` checks `!e.plan.is_empty()` before `is_agy(e)`, returning `e.plan.clone()` regardless of model group.; read-code: `multipliers_for` and `entry_windows` group entries by `budget_key(x) == key` and pass `&group` to `plan_windows`.; read-code: `agy_windows` computes `group` with `entries.iter().find(|e| is_agy(e)).map(|e| agy_model_group(&e.model))`, taking only the first entry's group for the entire slice. Verify: Call `multipliers_for` or `entry_windows` on two `agy` `RosterEntry` values with `plan: "agy"`, one `gemini-4-hydrogen-high` and one `claude-opus-5-5-high`, against `AGY_FIXTURE` where Gemini has usage and Claude is unstarted (or exhausted). Remedy: Key `agy` budget groups by both `plan` and `agy_model_group(&e.model)` (e.g. `format!("{plan}:gemini")` / `format!("{plan}:claude-gpt")` when `!e.plan.is_empty()`), while passing the base `plan` slug to `agy_windows` for `.cache-agy-<plan>.json` and `snapshot_windows` fallback.
- **F02-2** [minor] `crates/c3/src/providers.rs:2204`, `crates/c3/src/providers.rs:2224` - In `c3 providers`, the QUOTA column and reserve-hold note for a provider row inspect only the first roster entry matching `(r.name, r.engine)`, omitting the second `agy` quota group (and any held sibling entry) when one provider label hosts both Gemini and Claude/GPT `agy` models. Trigger: A roster with two `agy` entries under the same `provider` label (e.g., `"agy"`), one `gemini-*` and one `claude-*`. Evidence: read-code: `print_table` filters `e.provider == r.name && e.engine == r.engine`, takes `let e0 = group.first()?;`, and calls `plan_windows` once using `e0`'s `budget_key`.; read-code: The held-reserve suffix uses `.find(|e| ... && e.reserve_percent > 0)` instead of checking all entries of the row. Verify: Run `c3 providers` with a roster containing two `agy` entries under one `provider` label (one `gemini-*`, one `claude-*`) and inspect the row's `QUOTA` cell. Remedy: Iterate distinct `budget_key` values across `group` in `print_table` (labeling each group if >1, e.g. `gemini: ... | claude/gpt: ...`) and check `entry_reserve_hold` across all active protected entries in the row.
- **F02-3** [note] `crates/c3-core/src/host.rs:40`, `crates/c3-core/src/host.rs:62` - `C3_HOST` is not included in `HOST_MARKER_NAMES` or `HOST_MARKER_PREFIXES`, so if the coordinator sets `C3_HOST=antigravity`, non-allow-listed reviewer/worker subprocesses (`codex`, `agy`, `muse`, `grok`, `kimi`) inherit `C3_HOST`. Trigger: Coordinator runs with `C3_HOST=antigravity` and launches a non-`claude` engine child. Evidence: read-code: `HOST_MARKER_NAMES` and `HOST_MARKER_PREFIXES` list `ANTIGRAVITY_`, `ZCODE_`, `CLAUDE*`, `CODEX_*`, `AI_AGENT`, but not `C3_HOST`.; read-code: `coordinator_host_from` checks `C3_HOST` first, ahead of host markers. Verify: Inspect the child environment of a `codex`/`agy`/`muse` launch when `C3_HOST=antigravity` is set in the parent process. Remedy: Decide whether `C3_HOST` should be removed in `scrub_host_markers` alongside host markers (while keeping it out of `child_env_scrubbed` if treated like `C3_*` internal vars, or documenting it as intentionally inherited).
- **F02-4** [minor] `crates/c3/src/budget/mod.rs:911` - `agy_windows` caches `agy usage` output under `.cache-agy-<plan>.json` without keying on `AGY_ACCOUNT`, so switching `AGY_ACCOUNT` within the 5-minute `CACHE_SECS` TTL serves the previous account's quota windows. Trigger: Running `c3 providers` or `c3 consult --panel` with `AGY_ACCOUNT=a`, then switching to `AGY_ACCOUNT=b` within 300 seconds. Evidence: read-code: `cache_plan` uses only `plan` (or `"account"` when empty) and calls `cache_path("agy", cache_plan)` without reading `AGY_ACCOUNT`. Verify: Populate `.cache-agy-account.json` with `AGY_ACCOUNT=acc1`, then invoke `agy_windows` with `AGY_ACCOUNT=acc2` within 300 s and observe stale `acc1` windows returned. Remedy: Include a sanitized `AGY_ACCOUNT` suffix (when non-empty) in `cache_plan` for `agy_windows`.
- **F02-5** [note] `crates/c3/src/mcp/mod.rs:97`, `crates/c3/src/mcp/mod.rs:506` - Inside `C3_CHILD`, `CHILD_READ_ONLY_TOOLS` permits `c3_providers` (which without `no_network: true` spawns `agy models`/`agy usage`/`codex login status` and writes `<codex home>/c3-budget/.cache-agy-*.json`) and `c3_status` with `wait: true` (which runs `c3 consult --wait` up to 3600s). Trigger: An `agy` reviewer child calls MCP `c3_providers` (default `no_network: false`) or `c3_status` with `wait: true`. Evidence: read-code: `CHILD_READ_ONLY_TOOLS` includes `c3_providers` and `c3_status` without restricting `no_network` or `wait`.; read-code: `c3_status` passes `--wait` and sets `CONSULT_TIMEOUT` (3600s) when `wait: true`. Verify: Call `tools/call` for `c3_status` with `{ "task": "t", "wait": true }` under `C3_CHILD=1`. Remedy: Consider forcing `no_network: true` for `c3_providers` and refusing `wait: true` on `c3_status` when `in_child` is true.

### Prior findings

_(none)_

## Verdict: HOLD

The multi-host wiring, env scrubbing, hook isolation, and MCP child restriction are solid, but agy quota grouping fails when agy entries share an explicit plan and agy_get/agy_windows lack execution tests.

### Blockers

_(none)_

### Unproven scenarios

- `agy_get()` and `agy_windows()` end-to-end execution (launcher resolution, Windows `.cmd`/`.bat` `cmd /c` handling, 30s `bounded::within` timeout tree-kill, cache read/write, and `network == false` behavior) have no automated tests in `crates/c3/src/budget/tests.rs`.
- Live Antigravity host integration (`SessionStart` hook invocation with real `agy` CLI stdin payload, plugin discovery via `plugins.json`, and `c3 mcp` inside a real `agy` child process) was not executed.
- Test suite and clippy/fmt checks were not run in this read-only consultation.

### First-run checklist (observable)

_(none)_
