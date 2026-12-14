# Handoff 11 - Antigravity: Workers Waves 1a-3 Round-3 Remediation

- **Branch:** `feat/workers-wave1a`
- **Commit delta:** `ca25b92..0feb20f` (full feature range `e3f652d..0feb20f`)
- **Findings addressed:** `F10-1..F10-18` (8 blockers, 8 majors, 2 minors — all `verified` in `findings.json`; 0 open `proposed` findings)

## Summary of Fixes (`ca25b92..0feb20f`)

### 1. Coordinator Identity Binding, Fail-Closed Resume & Execution Eligibility (`F10-1`, `F10-2`, `F10-4`, `F10-10`, `F10-15`, `F10-17`, `F10-18`)
- `crates/c3/src/work/isolate.rs`, `crates/c3/src/work/record.rs`, `crates/c3/src/work/mod.rs`:
  - Upgraded `WorkLedger` to `LEDGER_VERSION = 3` with `collab_id = collab_identity(repo_root, collab_root)`, explicit legacy array migration (`legacy_array_work_ledger_migrates_and_preserves_entries`), and active-run eviction protection (only `is_terminal_evictable_run` entries are trimmed above 512).
  - Added `TrustedRunRecord` coordinator-owned fields: `collab_id`, `started`, `baseline_red`, `outcome`, `apply_eligible`, `lifecycle`, `pre_live_modes`, and `tx_plan: Option<TrustedTxPlan>`.
  - `read_record_for_dir` validates `rec.task == expected_task && rec.id == dir_basename`; `load_trusted_run` / `find_trusted_run` bind `collab_id`, `task`, `run_id`, and `generation`; `verify_rec_matches_trusted` rejects mutable substitutions in `worktree_path`, `isolated`, `generation`, `base_head`, `scope`, or `check_cmd`.
  - `resume_env_with_prompt` resolves `isolate::find_trusted_run(&repo_root, &collab_root, expected_task, dir_id)?` BEFORE deciding isolation/live mode and enforces `TrustedExecMeta` (`task`, `id`, `generation`, `isolated`, `base_head`, `baseline_red`, `started`) across `refresh_artifacts_for_run`, `resume_once`, and `run_check_and_self_fix`.
  - `apply_run` enforces `trusted.outcome == "done" && trusted.apply_eligible` and `trusted.lifecycle` independently of mutable `run.json` (`F10-4`).
  - `run_prepared` and `resume_once` update `update_trusted_run_verification` on every terminal/quota/artifact-error outcome (`F10-15`), accumulate `elapsed_wall_ms` on `RunRecord` across all attempts (`F10-17`), and defer deleting `tmp_events`/`tmp_stderr` until after `refresh_artifacts_for_run` succeeds (`F10-18`).

### 2. Coordinator-Authenticated `TrustedTxPlan`, Strict Exchange, Staged Deletion & Contained Storage (`F10-3`, `F10-5`, `F10-6`, `F10-7`, `F10-8`, `F10-9`, `F10-14`)
- `crates/c3/src/contain.rs`:
  - Added `ExchangeExpect { Any, MustExist, MustNotExist }`, `read_file_and_mode_in(&Dir, &OsStr)`, `publish_exchange_strict(..., expected_mode, expect)` (refusing creation when `MustExist`, refusing overwrite when `MustNotExist`, and matching `mode & 0o7777` in `settle_displaced`), `restore_displaced_if_matching` (atomic compare-and-exchange instead of unconditional `rename`), and `preserve_file_next_to`.
- `crates/c3/src/engines/worktree.rs`:
  - Added `remove_throwaway_worktree_root(repo, root)` invoking `remove_worktree_dir(..., Some(root), &REAL_REMOVAL)` so cleanup never drops and reopens a verified worktree by pathname (`F10-8`).
- `crates/c3/src/work/isolate.rs`, `crates/c3/src/work/mod.rs`:
  - Added `open_contained_work_root` and `open_contained_rec_root` via `contain::Root::open` + `open_dir` from `repo_root` / verified external `collab_root` (`F10-9`).
  - Persisted coordinator `TrustedTxPlan` (`set_trusted_tx_plan`, `update_trusted_tx_phase_and_lifecycle`, `mark_tx_applied_and_append_apply`) before journal writes and live mutations; `validate_journal_against_plan` authenticates `ApplyJournal` (task, run_id, generation, phase, entry count, pre/intended-post/backup/mode/stage fields) against `TrustedTxPlan` (`F10-3`).
  - Replaced unjournaled deletion markers with `delete_live_staged` (journaled `delete_stage_name`, atomic `dir.rename` into stage, inode bytes+mode verify, `hard_link` restore on mismatch, `unlink` after verify) and `recover_staged_delete_if_matching` (including `{st}.rev` under `"reverting"`); fixed `apply_run` rollback to inspect `0..=idx` (`F10-6`, `F10-7`).
  - `has_recoverable_apply_journal` ignores `"reverted"` journals once `rec.apply_state == "reverted"` (`F10-14`).

### 3. Retained HEAD Drift, Mode Parity, Snapshot Completeness & Board Sanitization (`F10-11`, `F10-12`, `F10-13`, `F10-16`)
- `crates/c3/src/work/isolate.rs`:
  - `validate_worker_worktree_dir_for_run` verifies retained `HEAD == trusted.base_head` and returns the verified `Root`; `compute_isolated_changed` re-verifies `HEAD == expected_base_head` before and after scanning (`F10-11`).
  - `read_bytes_and_mode_under_root`, `format_raw_fingerprint`, `capture_live_modes`, and `mode_to_cap_perm` use `mode & 0o7777` parity; `apply_run` rejects `post_mode & 0o7000 != 0` and checks `pre_live_modes` for initially clean files (`F10-12`).
  - `capture_live_snapshot` fails closed when `tree.content_sha256` is empty (`ls-files` failure), and `walk_git_admin_dir` records symlink target via `read_link` plus full raw bytes+mode (`F10-13`).
- `crates/c3/src/work/board.rs`:
  - Added `sanitize_rfc3339_ts` for `ts`/`resolved_at` and `validate_pointer_opt_root` on `read_board_from_dir` / `sanitize_loaded_board` (`F10-16`).

### 4. Integration & Unit Tests Added
- `crates/c3/src/contain.rs`: Added `strict_exchange_must_exist_must_not_exist_and_restore_preserve_edits`.
- `crates/c3/src/work/isolate.rs`: Added `legacy_array_work_ledger_migrates_and_preserves_entries`; updated `exchange_publish_and_remove_preserve_competing_writes` & `journal_v2_validation_rejects_legacy_and_incomplete_entries`.
- `crates/c3/src/work/board.rs`: Extended `pointer_validation_blocks_escapes_and_absolute_paths` for invalid `ts`/`resolved_at`/stored pointers.
- `crates/c3-cli/tests/work_isolate.rs`: Extended `rc4_genuine_disjoint_sibling_and_cross_task_run_id_ledger_isolation` (v3 ledger applies retention + `--board-read --json` sanitization); added `r3_rc1_isolation_downgrade_cross_task_sub_truncated_journal_and_failed_status` (`F10-1..F10-4`) and `r3_rc2_implicit_revert_reconciled_head_drift_tampered_quota_and_linked_work` (`F10-9`, `F10-11`, `F10-14`, `F10-15`, `F10-17`).

## Verification Results (Post-Final-Edit on `0feb20f`)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -j 2 -- -D warnings`: **PASS** (0 warnings)
- `cargo test -p c3-core -j 2`: **PASS** (291 unit + 8 + 27 + 9 = **335 passed; 0 failed**)
- `cargo test -p c3 --lib -j 2 -- --test-threads=1`: **PASS** (**1159 passed; 0 failed**)
- `cargo test -p c3-cli --bin c3 --test work --test work_isolate --test mcp_integration --test child_guard --test branches --test finish -j 2 -- --test-threads=1`:
  - bin `c3`: **2 passed; 0 failed**
  - `tests/branches.rs`: **18 passed; 0 failed**
  - `tests/child_guard.rs`: **14 passed; 0 failed**
  - `tests/finish.rs`: **28 passed; 0 failed**
  - `tests/mcp_integration.rs`: **5 passed; 0 failed**
  - `tests/work.rs`: **32 passed; 0 failed**
  - `tests/work_isolate.rs`: **21 passed; 0 failed**
- `cargo build -p c3-cli --bin c3 -j 2`: **PASS**

Total verified passing across workspace suites above: **1614 passed; 0 failed; 0 ignored**.
