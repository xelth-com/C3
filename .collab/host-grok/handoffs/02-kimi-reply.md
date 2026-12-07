# Handoff 02 - Kimi (kimi): reply

Date: 2026-12-07 17:53 local. Author: Kimi (kimi) (model kimi-code/kimi-for-coding, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/kimi-for-coding [kimi] (provider from -Provider, model from -Model; engine kimi (C:\Users\Dmytro\.kimi-code\bin\kimi.exe); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (~/.kimi-code/credentials) - Kimi Code plan (managed oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 13 of 19 for -Provider kimi (nothing applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: 75380fb0-6d73-46bd-9d52-9c06e825fa2e.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-dd25c716478f427d9bddd162b4f1879d.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/kimi-for-coding` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-9cc4b11be05e4369913158c4d22c0f0d` of HEAD 9efdb1dcd4929440118127847c66404c4c75169e (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage kimi :: kimi-code/kimi-for-coding in this task's ledger; other lineage(s): gemini :: gemini-4-hydrogen-high [agy]). Result thread: `session_a2597289-9f18-4967-9532-8a44f669b9ba` (source: events).
Brief: (none, prompt only). Reviewed: 9efdb1d, base 9efdb1dcd4929440118127847c66404c4c75169e, tree sha256 d810da4216cd, 0 changed files.
Bridge outcome: usable reply. Wall time: 581.8 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `main..HEAD` - the range changes 17 files, 1058 lines (1019 insertions, 39 deletions).
Verdict: HOLD - The host integration is coherent and well tested, but two confirmed prior findings in the new grok-log budget window remain unfixed in this range, one of which can silently nullify the feature. Findings: 0 blocker, 0 major, 1 minor, 0 note (F02-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-kimi-reply.reply.json`.
Raw event stream: `handoffs/02-kimi-reply.events.jsonl`.
Verbatim reply follows.

---

# Review: Grok CLI coordinator host (feat/host-grok, main..HEAD)

Read: the full handoff patch (1446 lines), then targeted reads of `crates/c3-core/src/host.rs`, `crates/c3/src/hook/mod.rs`, `crates/c3/src/cli/hook.rs`, `crates/c3/src/consult/detach.rs`, `crates/c3/src/engines/{grok,subprocess,mod}.rs`, `crates/c3/src/budget/mod.rs` (+ tests), `crates/c3-cli/tests/hook_grok.rs`, `compat_wave5.rs`, `scrub_markers.rs`, `plugin/hooks/grok.json`, `plugin/.grok-plugin/plugin.json`, `docs/hosts.md`. Grep sweeps for host-conditional lists (`zcode`, R30, waiting_notice). Not read line-by-line: the rest of the pre-existing engine/test corpus; nothing was executed (read-only consultation).

## 1. Detection and marker scrub — sound
`coordinator_host_from` accepts `C3_HOST=grok` and detects non-empty `GROK_SESSION_ID`/`GROK_AGENT` after Z Code, before Claude/antigravity/kimi/codex/qwen/muse (host.rs:181, host.rs:201). The innermost-host rule is applied consistently; Z Code's precedence over Grok is an explicit, documented trade-off with a `C3_HOST=grok` escape hatch. The scrub adds five exact names with deliberately no `GROK_` prefix (host.rs:76-80), matching the established Muse/Kimi exact-names pattern; `is_host_marker` stays case-insensitive on Windows. Unit tests cover ordering, empty values, and surviving operator names; `compat_wave5.rs` verifies `host=grok`/`host_by=markers` and the ledger scrub list.

## 2. SessionStart hook — sound
`run_grok` (hook/mod.rs:521) prints `{}` inside a C3 child before touching stdin; otherwise it reads bounded stdin, resolves the workspace `cwd` → `workspacePaths[0]` → `workspaceRoot`, honours only `new`/`load` (both R30-free), falls back to `--source` (default `""`, so no accidental rehydration line; a bare `--source compact` emitting the line is documented), appends `GROK_WAITING_RULE` on success and on failure, and prints exactly one `{"systemMessage": ...}` line, always exit 0. `grok_hook_cwd` fails closed on a non-string `workspaceRoot`. The integration test covers the single-line shape, both sources, the fallback, the missing-workspace failure message, and the `{}` child path.

## 3. Reviewer isolation under C3_CHILD — sound
Every engine/worker child is built by `run_turn`, which calls `scrub_host_markers` (subprocess.rs:624), so the new GROK names are swept automatically and `C3_CHILD=1` is set (engines/mod.rs:47-56). The `hook_grok.rs` MCP test drives `tools/list` and a refused `c3_finish_task` inside a child still carrying Grok markers; the hook `{}` test closes the SessionStart re-entry path. `grok_child_env`'s API-key billing guard is untouched and composes with the scrub.

## 4. Waiting notice — sound
`waiting_notice` maps `grok` to a cfg-split Windows/Unix notice (hook/mod.rs:101-110); both detach paths reach it (consult/detach.rs:752, work/detach.rs:189). The R30 `/compact` hint is omitted for `grok` with a correct rationale (detach.rs:721-724), consistent with the docs.

## 5. grok-log budget window — two prior findings still open
Selection logic (last open weekly line, ended periods skipped, 0..=100 filter) is clean and tested, but F01-1 and F01-2 below are unfixed in this range, plus finding #1.

## Prior findings
- **F01-1 — still-open**: `grok_log_windows_at` still seeks to `len - 1 MiB` and `read_to_string`s the tail (budget/mod.rs:456-462); a multi-byte UTF-8 char split at the cut (or any invalid byte) fails the whole read and silently drops the window. The new test only exercises a tiny ASCII file.
- **F01-2 — still-open**: `providers_quota_cell` shows "(seen Nd ago)" only for `snapshot` and the codex rollout fallbacks (budget/mod.rs:1470-1486), never for `grok-log`, and the `BudgetWindow::source` doc comment (budget/mod.rs:56) still omits `grok-log` — only the module header was updated. A days-old grok-log reading drives routing as a silent floor-only window while displaying as fresh.

## Requested checks
- **RC1** (settles F01-1): in a scratch dir, write a `logs/unified.jsonl` > 1 MiB whose byte at offset `len - 1048576` is the continuation byte of a multi-byte UTF-8 sequence, followed by a valid open weekly billing line; point `GROK_HOME` at it and run `c3 router explain` / the `grok_log_windows_at` test with a grok-seated roster. Workspace-write, ~15 min. Settled when the grok-log window appears (after a lossy-decode or skip-to-boundary fix).
- **RC2** (settles F01-2): `GROK_HOME=<tmp>` with one open weekly line whose `ts` is 3 days old; run `c3 providers` and inspect the grok plan cell. Workspace-write (tmp dir only), ~10 min. Settled by the presence of "(seen 3d ago)".
- **RC3**: on a machine with Grok CLI, `grok plugin validate <checkout>/plugin`, then open a new trusted session and confirm the SessionStart `systemMessage` arrives within the hook timeout; confirms the manifest `hooks` path is honoured and that `timeout: 20` uses the units Grok expects (Z Code's hook spells them `timeoutMs`). Read-only, ~10 min.

---

### Findings

- **F02-1** [minor] `crates/c3/src/budget/mod.rs:497`, `crates/c3/src/budget/tests.rs:830` - grok_log_line_window rejects a weekly reading whose creditUsagePercent is above 100 instead of clamping it, so when the operator's newest open weekly reading reports overage (e.g. 150%), the plan silently falls back to an older, lower reading or to no grok-log window at all — masking the exact moment the plan is exhausted. The shipped test locks this in (the 150 line at tests.rs:830 must be ignored). Trigger: A unified.jsonl whose newest open weekly `billing: fetched credits config` line has creditUsagePercent > 100 (subscription overage) and either no older open weekly line in the last 1 MiB, or an older much-lower line. Evidence: read-code: `percent = config.get("creditUsagePercent")?.as_f64()?` followed by `if !(0.0..=100.0).contains(&percent) { return None; }` — an over-100 reading is discarded outright.; read-code: windows_from_grok_log keeps only the last surviving line (`next_back`), so skipping the >100 line silently promotes an older reading or yields an empty vec (snapshot fallback).; read-code: The test builds a 150% line newer than a valid 25.5% line and asserts the 25.5% window wins — the discard behavior is intentional per the test, but the exhaustion-masking consequence is not addressed. Verify: Craft a log with a single open weekly line at 150% and call windows_from_grok_log: it returns empty. Then decide whether overage should read as a clamped 100%+ window (used_ratio > 1) so the multiplier penalizes instead of going silent. Remedy: Clamp percent to the 0..=100 range (or accept >100 and let used_ratio exceed 1.0 so budget_multiplier penalizes hard) instead of returning None; keep rejecting negatives and non-numbers.

### Prior findings

- F01-1 - still-open - Unchanged in this range: grok_log_windows_at still seeks to len - 1 MiB and read_to_string's the tail (budget/mod.rs:456-462); a split multi-byte UTF-8 char or invalid byte fails the read and silently drops the grok-log window. The new test only covers a small ASCII file (budget/tests.rs:889).
- F01-2 - still-open - Unchanged: providers_quota_cell adds "(seen Nd ago)" only for snapshot and codex-rollout-8d/codex-recorded (budget/mod.rs:1470-1486), never for grok-log; the BudgetWindow::source field doc (budget/mod.rs:56) still omits grok-log — only the module-level doc comment was extended.

## Verdict: HOLD

The host integration is coherent and well tested, but two confirmed prior findings in the new grok-log budget window remain unfixed in this range, one of which can silently nullify the feature.

### Blockers

_(none)_

### Unproven scenarios

- `GROK_AGENT`'s semantics (session identity vs a persistent operator toggle) rest on a claimed live audit I cannot repeat; if it is a user-level setting, both host detection and its scrub from children misfire for users who export it globally.
- The Grok-side schemas are asserted, not verified here: the manifest `hooks`/`mcpServers` path honouring, the `timeout: 20` unit (Z Code's hook spells it `timeoutMs`), and the `new|load` matcher syntax.
- Behavior of the 1-second open-pipe timeout in read_hook_object under a slow Grok hook spawn (pre-existing pattern shared with the other JSON hosts).

### First-run checklist (observable)

_(none)_
