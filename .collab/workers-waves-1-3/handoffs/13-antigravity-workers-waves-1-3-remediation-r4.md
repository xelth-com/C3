# Handoff 13 - Antigravity: Workers Waves 1a-3 Round-4 Remediation

- **Branch:** `feat/workers-wave1a`
- **Commit delta:** `0feb20f..128aa8b` (full feature range `e3f652d..128aa8b`)
- **Findings addressed:** `F12-1..F12-18` (9 blockers, 7 majors, 2 minors — all `verified` in `findings.json`; 0 open `proposed` findings)

## Summary of Fixes (`0feb20f..128aa8b`)

### 1. Coordinator Resume Authorization & Unified Error Finalization (`F12-1`, `F12-2`, `F12-3`, `F12-4`)
- `crates/c3/src/work/isolate.rs`, `crates/c3/src/work/mod.rs`:
  - `run_prepared` now registers EVERY run (both isolated AND live runs) in the private `work-ledger` (`LEDGER_VERSION = 3`) with `collab_id`, `attempt`, `resumes`, `max_resumes`, `outcome`, `lifecycle`, `baseline_red`, and updates verification on every exit (`isolated` runs only set `apply_eligible = true` when `outcome == "done"`, `!tampered`, `scope_violations.is_empty()`, and check passes).
  - `resume_env_with_prompt` takes `ResumeMode { Foreground, Alarm, SelfFix }`, always calls `isolate::load_trusted_run` (no unregistered `None => live` fallback), verifies `trusted.lifecycle == "active"`, `trusted.tx_plan.is_none()`, `!trusted.tampered`, exact mode-specific `trusted.outcome`, and coordinator resume cap `trusted.resumes < trusted.max_resumes`.
  - `claim_resume` advances `TrustedRunRecord` `attempt`, `resumes`, and `outcome = "running"` atomically via `isolate::record_trusted_resume_claim`.
  - `run_alarm` re-reads `rec` via contained `open_contained_rec_root` + `read_record_for_root` and rebuilds `resume_env(..., ResumeMode::Alarm)` inside the retry loop immediately before every attempt; `resume_once` returns `Ok("tampered")` immediately whenever post-attempt live tampering occurs so the alarm never launches another retry (`F12-3`).
  - Added unified `finalize_attempt_error` for all `read_events_strict`, `append_resume`, `refresh_artifacts_for_run`, `run_check_and_self_fix`, and ledger-update failures: runs post-attempt tamper detection when `live_before` exists, accumulates `elapsed_wall_ms`, updates the coordinator ledger (`outcome = "artifact_error"`, `apply_eligible = false`, `tampered`), and keeps temporary attempt files.

### 2. True Handle-Derived Containment & Side-Effect-Free Selection (`F12-5`, `F12-6`)
- `crates/c3/src/contain.rs`, `crates/c3/src/work/record.rs`, `crates/c3/src/work/isolate.rs`, `crates/c3/src/work/mod.rs`:
  - Added `Root::open_child_root` on `contain::Root` to wrap verified non-following subdirectory `Dir` handles without reopening by ambient pathname.
  - Switched `open_contained_work_root`, `open_contained_work_root_if_exists`, `open_contained_rec_root`, and `revert_run`'s `backup_root` to `Root::open_child_root`.
  - Added handle-bound `read_record_in`, `read_record_for_root`, `write_record_in`, `admission_lock_in`, `scan_run_dirs_in`, and `other_live_runs_in`; updated `apply_run`, `revert_run`, `discard_run`, and `has_recoverable_apply_journal` to operate through verified handles (`Root`) end-to-end.
  - Refactored `pick_run` and `pick_run_matching` to scan purely via `open_contained_work_root_if_exists` + `scan_run_dirs_in` (filtering by `--id` prefix before opening candidates, refusing linked numeric dirs without reading or dead-owner mutating external targets).

### 3. Single-Read Hash Derivation, Strict Restoration, Directory Delete Staging, Phase Machine & Policy (`F12-7..F12-16`)
- `crates/c3/src/work/record.rs`, `crates/c3/src/work/isolate.rs`:
  - Added `hash_bytes_for_path` (`git hash-object --stdin --path=<rel>`) and updated `compute_isolated_changed`, `apply_run` preflight/post-write check, `revert_run` preflight/post-restore check, `apply_run`/`revert_run` `"prepared"` checks, and `filter_sibling_applied_paths` to derive both Git blob hash and raw fingerprint from one `read_bytes_and_mode_under_root` read (`F12-7`).
  - Refused `0o7000` special Unix permission bits upfront on overlay preimages (`create_worker_worktree`), retained outputs (`compute_isolated_changed`/`apply_run`), and `revert_run` `pre_mode` (`F12-14`).
  - Rejected unsupported object ledger versions (`< 2` or `> 3`) and removed all `collab_id.is_empty()` wildcard fallbacks in coordinator ledger queries/updates (`F12-16`).
  - Required matching active `TrustedRunRecord` (`lifecycle == "applied"` and `tx_plan.phase == "applied"`) in `filter_sibling_applied_paths` (`F12-15`).
- `crates/c3/src/contain.rs`, `crates/c3/src/work/isolate.rs`:
  - Updated `restore_displaced_if_matching` to enforce `our_written_mode` in `settle_displaced` and fail closed on `Exchange::Missing` without recreating concurrently deleted live files (`F12-11`).
  - Replaced pathname staging in `delete_live_staged` with atomic non-overwriting `dir.create_dir(stage_os)` directory reservation, handle-bound rename (`stage_dir/item`) & bytes+mode verification, handle drop before `remove_dir`, and 4-direction recovery (`.fwd.d`, `.aprb.d`, `.rev.d`, `.revrb.d`) plus complete post-rollback verification in `revert_run` (`F12-12`, `F12-13`).
  - Introduced coordinator `"prepared"` transaction phase (`TrustedTxPlan` persisted `"prepared"` -> journal written -> `"applying"`, with clean cancellation via `remove_backup_storage_under_root`), strict `(plan.phase, journal.state)` transition table with mandatory `task`/`generation`/`base_head` identity checks, terminal `"reverted"`/`"rolled_back"` reconciliation in `revert_run`, and error propagation on rollback ledger/journal writes (`F12-8`, `F12-9`, `F12-10`).

### 4. Regression & Unit Test Coverage (`F12-10`, `F12-12`, `F12-16`, `F12-17`, `F12-18`, `F12-1..F12-15`)
- `crates/c3/src/contain.rs`: Updated `strict_exchange_must_exist_must_not_exist_and_restore_preserve_edits` to probe exchange capability, test Unix mode-only preservation and missing-target refusal, and verify `NO_EXCHANGE_HOOK` safe refusal (`F12-18`).
- `crates/c3/src/work/isolate.rs`: Extended `journal_v2_validation_rejects_legacy_and_incomplete_entries` (`("applied","reverting")` refused vs `("reverted","reverting")` accepted), `exchange_publish_and_remove_preserve_competing_writes` (`AlreadyExists` staging dir collision refusal), and `legacy_array_work_ledger_migrates_and_preserves_entries` (unsupported version & unbound empty `collab_id` non-matching).
- `crates/c3-cli/tests/work.rs`: Updated `a_delayed_status_recovery_cannot_overwrite_a_live_resume_claim` to launch run `01` through coordinator admission before simulating the dead-owner barrier.
- `crates/c3-cli/tests/work_isolate.rs`:
  - Updated `rc1` Part B (`F12-10` refuses journal `"reverting"` under `"applied"` `tx_plan`, then verifies realistic `"reverting"` `tx_plan` recovery).
  - Strengthened `r3_rc2` cumulative `elapsed_wall_ms` assertion (`post_wall_ms > pre_wall_ms` and `== arena.wall_ms`, `F12-17`).
  - Added `r4_rc1_unregistered_resume_terminal_resume_and_tampered_alarm` (`F12-1..F12-4`) and `r4_rc2_phase_recovery_prepared_rollback_and_linked_run_selection` (`F12-5`, `F12-8`, `F12-9`, `F12-15`).

## Verification Results (Post-Final-Edit on `128aa8b`)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -j 2 -- -D warnings`: **PASS** (0 warnings)
- `cargo test -p c3-core -j 2`: **PASS** (291 + 8 + 27 + 9 = **335 passed; 0 failed**)
- `cargo test -p c3 --lib -j 2 -- --test-threads=1`: **PASS** (**1159 passed; 0 failed**)
- `cargo test -p c3-cli --bin c3 --test work --test work_isolate --test mcp_integration --test child_guard --test branches --test finish -j 2 -- --test-threads=1`:
  - bin `c3`: **2 passed; 0 failed**
  - `tests/branches.rs`: **18 passed; 0 failed**
  - `tests/child_guard.rs`: **14 passed; 0 failed**
  - `tests/finish.rs`: **28 passed; 0 failed**
  - `tests/mcp_integration.rs`: **5 passed; 0 failed**
  - `tests/work.rs`: **32 passed; 0 failed**
  - `tests/work_isolate.rs`: **23 passed; 0 failed**
- `cargo build -p c3-cli --bin c3 -j 2`: **PASS**

Total verified passing across workspace suites above: **1616 passed; 0 failed; 0 ignored**.
