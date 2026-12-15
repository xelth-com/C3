# Handoff 01 - Antigravity: Workers Waves 1a-3 Acceptance Review

Date: 2026-12-14. Base commit: `7babc83` (range `e3f652d..7babc83`).

## Question

Can Workers Waves 1a-3 (`feat/workers-wave1a`: isolated worktrees + transactional apply/revert/discard, all 10 CLI engines, provably disjoint parallel `--scope`, cross-lab pointer-only `board/`, Findings `--same-as`/`--odc`, and passive Arena + adaptive tiering `--arena`/`--recommend`) be accepted for merge to `main`?

## Delta since the last review

Follows: first review of this task (`feat/workers-wave1a`, 4 commits on top of `e3f652d`):
- `643ea7e` Wave 1a: `--isolate`/`--apply`/`--revert`/`--discard`, live-tree tamper guard, `--check`/`--max-self-fix`, `--status --json`, `c3_work` MCP tool, passive `WorkArenaRecord` + `c3 finish` survival ratio.
- `e3998dd` Wave 1b: expand `WorkerEngine` to all 10 CLI engines (`claude`, `codex`, `muse`, `vibe`, `zcode`, `mcode`, `mimo`, `kimi`, `grok`, `agy`), per-engine isolation requirement + allow-list child env + per-engine runtime files.
- `3906291` Wave 2: provably disjoint parallel `--scope` admission (`scopes_disjoint`, `check_parallel_admission`, `filter_sibling_applied_paths`) and cross-lab pointer-only `board/` collaboration (`<collab>/<task>/board/board.json`).
- `7babc83` Wave 3: Findings `--same-as` / `--odc` (`ODC_TAGS`), passive Arena (`--arena`) + adaptive tiering (`--recommend`), and `docs/work-mode.md`.

## CURRENT invariants claimed

1. Sandboxless worker engines (`muse`, `vibe`, `zcode`, `mcode`, `mimo`, `kimi`, `grok`, `agy`) are refused unless `--isolate` or `--unrestricted` is passed; `codex` and `muse` receive allow-listed child environments stripping foreign vendor API keys.
2. `--isolate` executes inside a retained detached worktree (`c3-work-wt-<32hex>`, marked `c3-work-keep`) seeded with `HEAD` plus a safe live dirty overlay. Before/after snapshots (`tree_check`) detect out-of-worktree writes (`tampered: true`, blocking `--apply`), while `filter_sibling_applied_paths` exempts only paths written by a sibling isolated run's `--apply` verified by its journal's `post_live_hash` and disjoint from `self_scope`.
3. `--apply` and `--revert` hold `.admission.lock`, preflight live content hashes against expectations before mutating any file, back up overwritten bytes into `.apply-backup/`, and record `journal.json`; `--discard` enforces a closed `--discard-reason`.
4. Parallel `c3 work` runs on one task are admitted only when every live run and the incoming run are `--isolate`d with non-empty, provably disjoint `--scope` (`scopes_disjoint` segment-boundary prefix check). `--apply`/`--revert` refuse if any conflicting live run overlaps changed files.
5. Cross-lab `board/` (`<collab>/<task>/board/board.json`, locked via `.board.lock`) restricts messages to closed `BOARD_KINDS`, redacts + collapses + caps summaries at 280 chars, validates repo-relative pointers against traversal/symlinks/escapes, enforces a round cap (default 6, hard cap 12), wraps injected prompt context in `<UNTRUSTED_BOARD_CONTEXT>`, and best-effort harvests `BOARD_NOTE:`, `INPUT_REQUIRED:`, and `POINTER:` lines from reports.
6. `Finding::same_as` and `Finding::odc` use `#[serde(default, skip_serializing_if = "Option::is_none")]`, keeping untagged `findings.json` byte-for-byte identical.
7. Passive Arena (`--arena`, `--recommend`) makes zero LLM, network, or subprocess calls: reads only `run.json` and local health journals, excludes `OUT` providers, prefers cheapest healthy tier (`NearFree -> Economy -> Frontier`), and auto-escalates past `tampered > 0`, `effective_rework_rate >= 0.45` (`>= 3` runs), or `mean_survival_ratio < 0.50` (`>= 3` runs).
8. `c3_work` is coordinator-only (refused inside `C3_CHILD` and `c3-work-wt-<32hex>`), and `WorkArgs::child_gate` keeps `LocalRead` strictly limited to bare `--status`.

## Changed files (`e3f652d..7babc83`, 25 files, +7663/-197)

| File | Change |
|---|---|
| `crates/c3-core/src/findings.rs`, `effort.rs` | `ODC_TAGS`, optional `same_as` / `odc` on `Finding`; effort helper |
| `crates/c3/src/work/isolate.rs` | Retained isolated worktrees, overlay, tamper/sibling filter, `scopes_disjoint`, transactional apply/revert/discard |
| `crates/c3/src/work/engines.rs`, `work/mod.rs` | 10-engine `WorkerEngine`, per-engine runtime/env, `--check` self-fix, parallel admission, board & arena dispatch |
| `crates/c3/src/work/board.rs` | Locked cross-lab pointer board, 280-char redaction, `<UNTRUSTED_BOARD_CONTEXT>`, directive harvest |
| `crates/c3/src/work/arena.rs` | Passive Arena aggregator, `WorkerTier`, local `OUT` detection, adaptive escalation advisor |
| `crates/c3/src/work/record.rs`, `detach.rs` | `WorkArenaRecord`, `CheckRecord`, `other_live_runs`, `--status --json` + `board` digest |
| `crates/c3/src/cli/work.rs`, `cli/findings.rs`, `findings_tool/mod.rs` | Wave 1-3 CLI flags, `--same-as` / `--odc` validation & atomic update |
| `crates/c3/src/mcp/mod.rs`, `crates/c3-cli/src/main.rs` | Coordinator-only `c3_work` MCP tool (`arena`/`recommend`/`board_*`/tx), `c3_findings_status` tags, `child_gate_tests::FORMS` |
| `crates/c3/src/engines/{kimi,worktree}.rs`, `setup/branches.rs`, `finish/*`, `panel/plan.rs`, `contain.rs`, `consult/orchestrate/mod.rs`, `telemetry/classes.rs` | Shared `c3-work-keep` prefix, `never_commit` work artifacts, `c3 finish` survival update, `muse-ember-1.1` route |
| `docs/work-mode.md`, `crates/c3-cli/tests/work_isolate.rs` | Waves 1-3 docs and 10 end-to-end integration tests |

## Open findings

_(none open — first review of this task)_

## Evidence (all run after commit `7babc83`)

- `cargo fmt --all -- --check` — ok
- `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -- -D warnings` — ok
- `cargo test -p c3-core -j 2`: `lib` 291 passed, `contracts` 8 passed, `formats` 27 passed, `store` 9 passed
- `cargo test -p c3 --lib -j 2 -- --test-threads=1`: 1152 passed, 0 failed
- `cargo test -p c3-cli --bin c3 -j 2 -- --test-threads=1`: 2 passed (`child_gate_tests`)
- `cargo test -p c3-cli --test branches --test child_guard --test finish --test mcp_integration --test work --test work_isolate -j 2 -- --test-threads=1`: 18, 14, 28, 5, 32, 10 all passed (0 failed)

## Questions

- **Q1 (Isolation & tamper guard):** Are there any bypass paths in `--isolate` overlay, `scopes_disjoint`, `worker_child_env`, or `filter_sibling_applied_paths` where a sandboxless engine could corrupt the live checkout or bypass tamper detection?
- **Q2 (Parallel admission & transactions):** Does `.admission.lock` + `apply_run` / `revert_run` / `discard_run` journal + hash preflight cover all crash/concurrency races cleanly?
- **Q3 (Cross-lab board):** Does `board/` safely prevent prompt injection, secret leakage, path escapes, and unbounded chatter across heterogeneous labs?
- **Q4 (Findings & passive Arena):** Does adding `same_as`/`odc` preserve compatibility, and is `--recommend` free of edge-case traps or hidden costs?

Answer by number. Keep it under 900 words.
