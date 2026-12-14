# Handoff 20: Workers Waves 1a–3 Remediation (Round 7 -> Round 8 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Commit range under review:** `7253ebf..7938dab`
- **Findings addressed:** All 16 Astra Round-7 findings (`F19-1`..`F19-16`, consultation `n=12`) marked `verified`; consultation `n=12` rated `yes`.
- **Reviewer availability (`c3 providers --short`):** `openai :: gpt-6.3-astra` is available; `anthropic :: opus` is on cooldown until `2026-12-15 09:00` (~20h 23m) and `anthropic-agy :: claude-opus-5-5-high` / `claude-sonnet-5-5-high` until `2026-12-21 00:33` (~6d 12h). Running Astra Round-8 acceptance now; Claude acceptance remains pending cooldown expiry.

## Point-by-Point Closure (`F19-1`..`F19-16`)

### Blockers (`F19-1`..`F19-8`)
1. **`F19-1` (Interrupted journal temp publication blocking recovery/retry):**
   - `crates/c3/src/work/isolate.rs`: Added `reconcile_stale_journal_tmp`, `is_valid_or_prefix_journal_for_plan`, and nonce-scoped `tx_tmp_suffix_for_plan`. `write_journal_under_root` reconciles stale valid/prefix journal temp files before retrying transitions, and `collect_verified_backup_storage_under_root` / `remove_verified_backup_storage_under_root` authenticate and clean journal temps during `prepared`/`cancelling` cleanup while refusing unauthenticated bytes.
   - Verified by `work::isolate::tests::r7_journal_temp_reconciliation_and_divergent_journal_swap` (Windows + WSL Linux).
2. **`F19-2` (Untracked `.c3-vdel-<uuid>` detach state on Unix verified unlink):**
   - `crates/c3/src/contain.rs`: Added `remove_file_if_verified_with_slot_in(..., detach_slot: Option<&OsStr>)` and `remove_duplicate_link_if_id_matches_in(..., detach_slot: Option<&OsStr>)` (old `remove_file_if_verified_in` restricted to `#[cfg(test)]`).
   - `crates/c3/src/work/isolate.rs`: All production callers pass deterministic caller-tracked slots (`.vdel-item`, `.vdel-rec`, `.c3-owner.vdel`, `tx_vdel_suffix_for_plan`, `tx_vdel2_suffix_for_plan`), and recovery (`recover_staged_delete_if_matching`, `collect_verified_backup_storage_under_root`) reconciles interrupted detached slots.
   - Verified by `r7_stage_retirement_preserves_competing_and_recovers_retire` and `r6_tx_cancelling_phase_temps_and_verified_backup_unlink` (Windows + WSL Linux).
3. **`F19-3` (Unix verified unlink TOCTOU & open writable fd mutation):**
   - `crates/c3/src/contain.rs`: Added `file_nlink(f: &File)` (`rustix::fs::fstat` on Unix; `GetFileInformationByHandle` `nNumberOfLinks` on Windows). `remove_file_if_verified_with_slot_in` requires `nlink == 1`, keeps `f: File` open across verify-to-unlink, re-opens `slot_os` (`f2`) to confirm inode identity, re-verifies `f` bytes/id/nlink before `remove_file`, and post-checks open `f` after unlink (recreating `leaf` with competing bytes if mutated across unlink). Added `remove_duplicate_link_if_id_matches_in` (`nlink >= 2`) for post-`hard_link` stage duplicate removal so sole copies are never unlinked.
   - Verified by `contain::tests::remove_file_if_verified_in_preserves_writable_fd_mutation_and_detached_slot_swap` (WSL Linux).
4. **`F19-4` (Stage retirement handle drop and unauthenticated rename/unlink):**
   - `crates/c3/src/contain.rs`: Added `dir_id(dir: &Dir) -> io::Result<FileId>`.
   - `crates/c3/src/work/isolate.rs`: `retire_owned_stage_dir` captures `dir_id`, renames to deterministic `{stage_os}.retire`, re-opens and verifies `dir_id` + single `.c3-owner` entry + exact owner bytes before verified unlink (`remove_file_if_verified_with_slot_in` with `.c3-owner.vdel`), restoring `{stage_os}.retire -> {stage_os}` untouched on any mismatch. `recover_staged_delete_if_matching` reconciles interrupted `{st}.retire` directories.
   - Verified by `work::isolate::tests::r7_stage_retirement_preserves_competing_and_recovers_retire` (Windows + WSL Linux).
5. **`F19-5` (Unix engines re-resolving worktree pathname via `-C`/`--cwd`/`--workspace`):**
   - `crates/c3/src/work/mod.rs`: `run_prepared` passes `"."` for Unix isolated CLI workdir flags (`-C`, `--cwd`, `--workspace`) since `pre_exec` `fchdir` binds child cwd to `wt_root`, and `resume_env_with_prompt` normalizes any legacy absolute workdir flag values to `"."` on Unix when `wt_root.is_some()`.
   - Verified by argument-aware `tr6_cwd` in `r6_rc1_contained_artifacts_prespawn_cwd_and_error_identity` (Windows + WSL Linux).
6. **`F19-6` (Hard-link truncation/mutation on output and append helpers):**
   - `crates/c3/src/contain.rs`: Replaced `create_file_nofollow_in` with exclusive `create_new_file_nofollow_in` (`O_CREAT | O_EXCL` + `file_nlink == 1`) and removed `append_file_nofollow_in`.
   - `crates/c3/src/work/mod.rs`: Added `prepare_fresh_attempt_file_in` (`nlink == 1` check before clearing leftover + exclusive create) and rewrote `append_resume` to require `file_nlink == 1` and atomically publish via `write_contained_file`.
   - Verified by `contain::tests::create_new_file_nofollow_in_refuses_existing_hardlink` and `tr6_hlev` in `r6_rc1` (Windows + WSL Linux).
7. **`F19-7` (Initial launch ambient `run.json` refusal fallback):**
   - `crates/c3/src/work/mod.rs`: Replaced ambient `refuse_record` with `refuse_record_in(Option<&Root>, ...)`; `run_prepared` opens `work_root_handle` and `rec_root_handle` up front and never touches ambient paths when containment fails.
   - Verified by `tr6_init_lnk` in `r6_rc1_contained_artifacts_prespawn_cwd_and_error_identity` (Windows + WSL Linux).
8. **`F19-8` (Child can spawn while durable claim still reads recoverable pre-spawn `claiming`):**
   - `crates/c3/src/engines/subprocess.rs`: Added `ContainedSpawnHandles.before_spawn` hook invoked immediately before `cmd.spawn()`, plus `work-after-spawn-before-commit` race point immediately after `cmd.spawn()` before `on_running`.
   - `crates/c3/src/work/isolate.rs`: Added 3-state claim progression (`claiming -> launching -> running`) with `mark_trusted_resume_launching_locked`, `downgrade_trusted_launching_to_claiming_locked`, and `active_child_pid`/`active_child_start` tracking on `TrustedRunRecord`.
   - `crates/c3/src/work/mod.rs`: Wired `before_spawn_cb` (`launching`) + `on_running_cb(child_pid, child_start)` in both `resume_once` and `run_check_and_self_fix`; explicit uncertain-launch refusal in `resume_or_kick`, `do_resume_foreground`, and `resume_env_with_prompt`.
   - Verified by `tr7_launch` in `r7_rc1_uncertain_launch_rollback_recovery_and_discard_retry` (Windows + WSL Linux).

### Majors (`F19-9`..`F19-15`) & Minor (`F19-16`)
9. **`F19-9` (Predictable tx temp filename ownership):**
   - `crates/c3/src/work/isolate.rs`: Added fresh per-transaction `TrustedTxPlan.tmp_nonce` minted in `apply_run`, `ensure_clean_backup_storage_for_apply` creating `0o700` `.apply-backup` / `.apply-backup/pre` and rejecting any pre-existing top-level entry before persisting `tx_plan`, and content/prefix authentication (`is_valid_or_prefix_journal_for_plan`, `is_valid_or_prefix_backup_for_plan`).
   - Verified by `r7_journal_temp_reconciliation_and_divergent_journal_swap`.
10. **`F19-10` (Journal cleanup authenticating divergent replacement by identity only):**
    - `crates/c3/src/work/isolate.rs`: `collect_verified_backup_storage_under_root` runs full `validate_journal_against_plan` and exact `expected_journal` equality; `cancel_unstarted_tx` retains the validated `VerifiedBackupSet` across the `"prepared" -> "cancelling"` transition into `remove_verified_backup_storage_under_root`.
    - Verified by `r7_journal_temp_reconciliation_and_divergent_journal_swap`.
11. **`F19-11` (Failed-launch rollback leaving non-resumable public record after clearing trusted claim):**
    - `crates/c3/src/work/mod.rs`: `claim_resume` reconstructs resumable `rollback_rec` from `pending_claim` on dead-claim recovery; `rollback_failed_claim_and_record` downgrades `launching -> claiming` (if needed), writes `rollback_rec` FIRST while `pending_claim` still exists, and clears the trusted claim SECOND.
    - Verified by `tr7_f11` in `r7_rc1_uncertain_launch_rollback_recovery_and_discard_retry` (Windows + WSL Linux).
12. **`F19-12` (Initial-launch fallback record & conflicting public `run.json` leaving trusted ledger stuck `running`):**
    - `crates/c3/src/work/mod.rs`: `run_prepared` requires authenticated `read_record_for_root` (removing `RunRecord::default()` fallback); `finalize_attempt_error` runs live tamper detection and updates the trusted ledger row to `"artifact_error"` (`apply_eligible = false`) even when public `run.json` has a conflicting identity, while preserving the conflicting public file untouched.
    - Verified by `tr7_f12` in `r7_rc1_uncertain_launch_rollback_recovery_and_discard_retry` (Windows + WSL Linux).
13. **`F19-13` (Interrupted discard permanently non-evictable & legacy row migration):**
    - `crates/c3/src/work/isolate.rs`: Bumped `LEDGER_VERSION` to `5`; `read_trusted_ledger` reconciles legacy `< 5` `reverted`/`discarded` rows with absent worktree and `tx_plan.is_none()` to `cleanup_complete = true`; `discard_run` supports `pending_discard_reconcile` retry (`work-discard-before-cleanup-complete`).
    - Verified by `r7_legacy_v4_discarded_row_becomes_evictable` and `tr7_f13` in `r7_rc1` (Windows + WSL Linux).
14. **`F19-14` (Post-launch git/artifact collection and `--check` resolving worktree by pathname):**
    - `crates/c3/src/work/isolate.rs`: Added descriptor-pinned `build_git_cmd_in_root` (Unix `pre_exec` `fchdir`; non-Unix `Root::open` id check) and wired `resolve_commit_in`, `status_porcelain_z_in`, `status_short_in`, `diff_stat_in`, `hash_bytes_for_path_in`, `validate_worker_worktree_dir_for_run`, and `compute_isolated_changed`.
    - `crates/c3/src/work/mod.rs`: `run_check_cmd` binds via `cwd_root` (`work-check-pre-spawn` + Unix `fchdir` / non-Unix `Root::open` id check); `refresh_artifacts_for_run` verifies `Root::open(wt_root.path()).id() == wt_root.id()` immediately before pathname-sensitive `record::run_patch` / `scope_violations`.
    - Verified by `tr7_f14` in `r7_rc1_uncertain_launch_rollback_recovery_and_discard_retry` (Windows + WSL Linux).
15. **`F19-15` (File-based engine inputs and runtime directories exposed to pathname substitution):**
    - `crates/c3/src/work/mod.rs`: Added `TempPrivateRuntimeDir` (`0o700` RAII with held `Root` for `Mimo`), kept open `runtime_dirs` handles in `PreparedRuntime`/`ResumeEnv`, and staged `Vibe` & `Mcode` isolated Unix files under `wt_root/.c3-work-prompt/` via relative paths and contained `publish`.
    - `crates/c3/src/work/isolate.rs`: `stage_prompt_file_in` returns relative `.c3-work-prompt/<name>` on Unix.
    - Verified by `seven_new_cli_engines_require_isolation_and_run_isolated` (Windows + WSL Linux).
16. **`F19-16` (Test harness false passes on setup failures):**
    - `crates/c3/src/contain.rs`: Added `swap_strict:`, `swap_dir:`, and `write_append:` to `race_point`.
    - `crates/c3-cli/tests/work_isolate.rs`: Restricted handle-pinning denial branches strictly to `#[cfg(windows)]` with same-parent unpinned sibling rename controls for both worktree and record dirs (`r5_rc4`), required strict Unix swap & argument-aware `-C` check in `r6_rc1` (`tr6_cwd`), added `tr6_hlev` (`F19-6`) and `tr6_init_lnk` (`F19-7`), and added `r7_rc1` (`F19-8`, `F19-11`, `F19-12`, `F19-13`, `F19-14`).
    - Also made `foreground_quota`'s `AlarmAction::Sleep(d)` interruptible on `.kick` in 250 ms slices (keeping `next_action` and `ALARM_SLICE_SEC = 30` unchanged) so `--kick` wakes `waiting_quota` promptly without exposing detached alarm tests to 30 s WSL2 `/proc/stat` `btime` clock-sync drift.

## Post-Final-Edit Verification

### Windows (native host)
- `cargo fmt --check`: **0 issues**
- `cargo clippy --workspace --all-targets -j 2 -- -D warnings`: **0 warnings**
- `cargo test -p c3-core -j 2 -- --test-threads=1`: **335 passed, 0 failed** (291 lib + 8 contracts + 27 formats + 9 store)
- `cargo test -p c3 --lib -j 2 -- --test-threads=1`: **1,169 passed, 0 failed**
- `cargo test -p c3-cli --bin c3 -j 2 -- --test-threads=1`: **2 passed, 0 failed**
- `cargo test -p c3-cli --test branches --test child_guard --test finish --test mcp_integration --test work --test work_isolate -j 2 -- --test-threads=1`:
  - `branches`: **18 passed, 0 failed**
  - `child_guard`: **14 passed, 0 failed**
  - `finish`: **28 passed, 0 failed**
  - `mcp_integration`: **5 passed, 0 failed**
  - `work`: **32 passed, 0 failed**
  - `work_isolate`: **31 passed, 0 failed** (re-run post-final-edit in `task-3847`)
- **Total Windows:** **1,634 passed, 0 failed**
- `cargo build -p c3-cli --bin c3 -j 2`: **succeeded**

### WSL Ubuntu Linux (`CARGO_TARGET_DIR=/home/dimi/c3-linux-target`)
- `cargo check --workspace --all-targets -j 2`: **0 warnings** (re-run post-final-edit in `task-3853`)
- `cargo test -p c3 --lib contain::tests -j 2 -- --test-threads=1`: **15 passed, 0 failed**
- `cargo test -p c3 --lib work::isolate::tests -j 2 -- --test-threads=1`: **12 passed, 0 failed**
- `cargo test -p c3 --lib work::record::tests -j 2 -- --test-threads=1`: **13 passed, 0 failed**
- `cargo test -p c3 --lib work::tests -j 2 -- --test-threads=1`: **14 passed, 0 failed**
- `cargo test -p c3-cli --test work -j 2 -- --test-threads=1`: **32 passed, 0 failed**
- `cargo test -p c3-cli --test work_isolate -j 2 -- --test-threads=1`: **31 passed, 0 failed** (re-run post-final-edit in `task-3853`)
- **Platform note:** macOS (`RC5`) cannot be executed on this Windows + WSL2 Ubuntu host; Windows and Linux Unix paths were both executed directly.
