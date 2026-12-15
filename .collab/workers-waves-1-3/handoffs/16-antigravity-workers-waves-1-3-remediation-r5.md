# Handoff 16 - Antigravity: workers-waves-1-3 remediation R5

Date: 2026-12-14. Branch: `feat/workers-wave1a`, review range `128aa8b..b0aa43c`.
Goal: Resolve all Round-5 findings (`F14-1..F14-19` from Astra and `F15-1..F15-9` from Claude `[agy]`) and all Requested Checks (`RC1..RC5`).

---

## 1. Coordinator Resume Authorization, Launch Binding, & Finalization (`F14-1..F14-5`, `F14-12..F14-16`, `F15-2..F15-4`, `F15-6`)

- **`F14-1` / `F15-2` / `F15-3` (Coordinator-owned resume counter & non-zero cap):**
  - Aligned initial `attempt = 0, resumes = 0` across both isolated (`create_worker_worktree`) and live runs.
  - Added `effective_row_resume_cap` and `record_trusted_resume_claim_locked` in `crates/c3/src/work/isolate.rs`: computes `new_resumes` and `new_attempt` strictly from the locked `TrustedRunRecord`, validates `row.resumes == expected_resumes`, checks mode-permitted coordinator outcome (`foreground`: `quota | timeout`, `alarm`: `quota | waiting_quota`, `self_fix`: `running`), and enforces `row.resumes < eff_cap` under the lock using `MAX_RESUMES_DEFAULT` whenever `row.max_resumes <= 0` (`F15-3`). Never derives counters or exhaustion from mutable `run.json`.
  - In `resume_env_with_prompt` (`mod.rs`), checked cap exhaustion before `lifecycle != "active"` so exhausted runs keep reporting `"spent its resume cap"`.
- **`F14-2` (Immutable launch parameter binding):**
  - Added `engine`, `provider`, `model`, `session_id`, `launch_argv`, `task_kind`, `timeout_sec`, `quota_window_sec`, `effort` to `TrustedRunRecord`, bound via `set_trusted_run_launch_meta` before initial spawn (`mod.rs`).
  - Added write-once `set_trusted_run_session_id_if_empty` (called before `--check`/self-fix) and write-once `session_id` capture in `update_trusted_run_verification` (even on `quota`/`timeout`).
  - Added `verify_rec_matches_trusted_resume` (`mod.rs`) verifying `rec` matches ALL bound launch fields in `trusted` and reconstructing `ResumeEnv` exclusively from `trusted`.
- **`F14-3` (Retained worktree identity through launch):**
  - Added `wt_root: Option<contain::Root>` to `ResumeEnv`, kept alive through `claim_resume` (`cur_wt.id() == expected_wt.id()`) and re-verified via `Root::open(&renv.work_cwd)?.id() == expected_wt.id()` immediately before `run_turn_as` (`mod.rs`).
- **`F14-4` / `F15-4` / `F14-5` (Contained resume/alarm/kick + non-following `.kick`):**
  - Updated `pick_run` to return `(work_root: Root, rec_root: Root, RunRecord)`, threading verified `Root` handles into `do_resume_foreground`, `resume_env_with_prompt`, `resume_once`, `claim_resume`, `finalize_attempt_error`, `do_kick`, and `run_alarm`. Replaced ambient locking/I/O with `admission_lock_in`, `other_live_runs_in`, `read_record_for_root`, and `write_record_in`.
  - `claim_resume` re-opens `work_root` and `rec_root` via contained opens, verifies unchanged `(dev, ino)` `FileId`s, and re-runs `verify_rec_matches_trusted_resume` under lock.
  - `do_kick` inspects `.kick` via `contain::entry`, refuses `Link`/`Dir`/`Other`, and publishes via `contain::publish`; `run_alarm` inspects `.kick` via `contain::entry` and removes it via `contain::remove_file_in`. Non-isolated `.resume-prompt.md` also uses `contain::publish`.
- **`F14-12` / `F15-6` (Global lock order):**
  - Standardized global acquisition order **`repo_mutation_lock` FIRST, then `admission_lock_in` SECOND** in `claim_resume` and final persistence (matching `apply_run` / `revert_run` / `discard_run`). Added `_locked` claim helpers accepting `&RepoMutationLock`.
- **`F14-13` (Pre-spawn `"claiming"` state & rollback):**
  - `record_trusted_resume_claim_locked` stores `TrustedPendingClaim { prev_outcome, prev_attempt, prev_resumes, owner_pid, owner_start }` and enters `"claiming"`. If `write_record_in` fails before spawn, `rollback_trusted_resume_claim_locked` restores previous state; on success `commit_trusted_resume_claim_locked` transitions to `"running"`. Stale `"claiming"` rows with dead owners recover automatically.
- **`F14-14` / `F14-15` (Terminal persistence safety & deferred temp cleanup):**
  - `update_trusted_run_verification` keeps `apply_eligible = false` until final `write_record_in` succeeds under `repo_mutation_lock` + `admission_lock_in`, followed by `promote_trusted_apply_eligible_locked`. Both `run_prepared` verification update errors and final lock/write/promote errors route through `finalize_attempt_error`, which surfaces both ledger and `run.json` write errors.
  - Temporary attempt evidence (`.events-resume-*.jsonl`, `.stderr-resume-*`, and self-fix temp files) is removed ONLY after final ledger + record persistence succeeds.
- **`F14-16` (Live-run terminal eviction):**
  - Non-isolated terminal runs (`done`, `died`, `check_failed`, `artifact_error`, `tampered`, or exhausted `quota`/`timeout`) transition `lifecycle` to `"live_terminal"`, making them evictable/replaceable in `register_trusted_run`.

---

## 2. Transactions, Staging Ownership, Overlay Hashing, & Upgrade Notes (`F14-6..F14-11`, `F14-17`, `F14-18`, `F15-1`, `F15-5`, `F15-7..F15-9`)

- **`F14-6` / `F15-1` & `F14-7` (Phase recovery completeness):**
  - Added `("reverting", "applying")` to `validate_journal_against_plan`.
  - Unified `cancel_unstarted_tx` supporting `("preparing", None)`, `("prepared", None)`, and `("prepared", Some("applying"))` across `--apply`, `--revert`, and `--discard`, checking untouched `pre_live` hashes/fingerprints and authenticated backups first.
  - All Phase 2 errors in `apply_run` route through `cleanup_unstarted_backup_and_plan` without `let _ =` swallowing.
- **`F14-8` & `F14-9` (Atomic staging ownership & verified removal):**
  - `crates/c3/src/contain.rs`: added `rename_noreplace_in` (`MoveFileExW` flags `0` on Windows, `renameat_with(NOREPLACE/EXCL)` on Linux/macOS), `open_read_and_id_in`, and `remove_file_if_verified_in` (`share_mode(0)` + `SetFileInformationByHandle(FileDispositionInfo)` on Windows; open-handle `(dev, ino)` + bytes + mode + `symlink_metadata` check on Unix).
  - `isolate.rs`: `delete_live_staged` returns typed `DeleteStageError::NotAcquired | AfterAcquire` (recovery never runs on `NotAcquired`!). Stages use Unix `0o700`, exclusive `.c3-owner` marker (`create_new`), `rename_noreplace_in`, race points `work-del-before-rename` & `work-del-after-verify`, and `remove_file_if_verified_in`. `recover_staged_delete_if_matching` verifies `.c3-owner`, `staged_id`, and `leaf_id == staged_id` when both exist (`restore_to_leaf = true`).
- **`F14-10` & `F14-11` (Plan-first backup protocol & authenticated cleanup):**
  - `apply_run` persists `tx_plan` with `phase = "preparing"` BEFORE writing any file under `.apply-backup/pre/`.
  - `remove_authenticated_backup_storage_under_root` validates every entry in `.apply-backup` and `.apply-backup/pre` against `plan` digests before deleting anything, propagating all errors.
- **`F14-17` / `F15-5` / `F15-9` (Non-deadlocking stdin hashing & single-read overlay):**
  - `record.rs`: `git_hash_object_stdin` streams `bytes` via `std::thread::scope` concurrently with `wait_with_output()`, shared by `hash_bytes_for_path` and new `store_blob_bytes`. `create_worker_worktree` uses `store_blob_bytes` directly on the single contained read.
- **`F14-18` & `F15-7` (`reverted` worktree cleanup & `rolled_back` message):**
  - `has_recoverable_apply_journal` and `revert_run`'s `"reverted"` branch check whether `trusted.worktree_path` still exists on disk and idempotently finish `safely_cleanup_verified_worktree` before refusing `"already reverted"`.
  - Already-reconciled `("rolled_back", "rolled_back")` returns an explicit error directing to `--discard --id <id>`.
- **`F15-8` (Upgrade compatibility note - `wontfix` in docs):**
  - Pre-upgrade v0/v1 object ledgers, empty `collab_id` rows, and unregistered legacy live runs fail closed by design; documented here for operators.

---

## 3. Regression Tests & Full Post-Final-Edit Verification (`128aa8b..b0aa43c`, `F14-19`)

- Strengthened `r4_rc1` (`tr4_alm`) asserting `a2` execution, `alm_tamper.txt` creation, `run.json` & ledger `tampered=true`, `resumes=1`, and `!a3_ran`.
- Added 4 end-to-end integration tests in `crates/c3-cli/tests/work_isolate.rs`:
  - `r5_rc1_timeout_cap_rewind_launch_binding_and_live_eviction` (`F14-1`, `F14-2`, `F14-13..F14-16`, `F15-2`)
  - `r5_rc2_tx_crash_matrix_and_reconciliation` (`F14-6`, `F14-7`, `F14-10`, `F14-11`, `F14-18`, `F15-1`, `F15-7`)
  - `r5_rc3_delete_staging_barriers_and_competing_items` (`F14-8`, `F14-9`)
  - `r5_rc4_claim_barrier_swaps_and_linked_kick` (`F14-3`, `F14-4`, `F14-5`, `F15-4`)
- Added unit tests `rename_noreplace_and_remove_file_if_verified_preserve_competing_entries` (`contain.rs`) and `store_blob_bytes_matches_hash_bytes_for_large_payload` (`record.rs`).

Observed post-final-edit test & build run (`task-2725`, all exit 0, 0 failures, 0 skipped, `-j 2 -- --test-threads=1`):
- `cargo fmt --check`: PASS
- `cargo clippy --workspace --all-targets -j 2 -- -D warnings`: PASS (0 warnings)
- `cargo test -p c3-core`: **335 passed; 0 failed** (291 lib + 8 + 27 + 9)
- `cargo test -p c3 --lib`: **1161 passed; 0 failed**
- `cargo test -p c3-cli --bin c3`: **2 passed; 0 failed**
- `cargo test -p c3-cli --test branches --test child_guard --test finish --test mcp_integration`: **65 passed; 0 failed** (18 + 14 + 28 + 5)
- `cargo test -p c3-cli --test work --test work_isolate`: **59 passed; 0 failed** (`work` 32/32, `work_isolate` 27/27)
- Total: **1,622 passed; 0 failed**
- `cargo build -p c3-cli --bin c3 -j 2`: PASS
