# Handoff 18 - Antigravity: workers-waves-1-3 remediation R6

Date: 2026-12-14. Branch: `feat/workers-wave1a`, review range `b0aa43c..7253ebf` (committed via `c3 finish`).
Goal: Resolve all Round-6 blockers, majors, and minors (`F17-1..F17-17` from Astra `n=11`) and verify on both Windows and WSL Ubuntu Linux.

Note on reviewer availability: `c3 providers --short` shows `anthropic :: opus` on quota cooldown until `2026-12-15 09:00` and `anthropic-agy :: claude-opus-5-5-high` / `claude-sonnet-5-5-high` until `2026-12-21 00:33`. Round-7 runs Astra first (`--mode new`).

---

## 1. Cross-Platform Compilation & Verified Deletion / Staging (`F17-1`, `F17-2`, `F17-6`, `F17-7`)

- **`F17-1` (`crates/c3/src/work/isolate.rs`):** Replaced the invalid single-arg Unix `set_permissions` call with `create_private_dir_in` using `DirBuilderExt::mode(0o700)` + `create_dir_with` so Unix staging directories are created `0o700` atomically at `mkdir` time. Verified on WSL Ubuntu Linux (`cargo check --workspace --all-targets` 0 warnings, `work::isolate::tests` 9/9).
- **`F17-2` (`crates/c3/src/contain.rs`):** Merged `target_vendor = "apple"` with `linux`/`android` in `rename_noreplace_in` using `rustix::fs::RenameFlags::NOREPLACE` (matching locked `rustix 1.1.5`). *(Note: compiled and tested on Windows and WSL Ubuntu Linux; no macOS runner is present on this host.)*
- **`F17-6` (`crates/c3/src/contain.rs`):** Closed the Unix check-to-unlink race in `remove_file_if_verified_in` by first isolating the candidate via per-call `.c3-vdel-<uuid>` `rename_noreplace_in`, verifying `(dev, ino)` + mode + bytes via `open_read_and_id_in`, firing `race_point("contain-before-verify-unlink")` on the isolated entry, unlinking only the verified isolated name, and restoring-on-mismatch (`#[cfg(windows)] use std::io::Read;` for clean Unix compile). Extended `race_point` with `replace:<file>|<bytes>` and added unit test `contain::tests::remove_file_if_verified_in_swap_race_preserves_replacement`.
- **`F17-7` (`crates/c3/src/work/isolate.rs`):** Eliminated unmarked staging windows in `delete_live_staged`, `retire_owned_stage_dir`, and `recover_staged_delete_if_matching`:
  - Prep creates `.c3-stage-prep-<uuid>.d` (`0o700`), writes `.c3-owner` exclusively inside it, and atomically publishes `stage_dir_name` via `rename_noreplace_in` (`work-stage-after-publish`).
  - Retirement moves `stage_dir_name` to `.c3-stage-retire-<uuid>.d` (`work-stage-before-retire`) before unlinking `.c3-owner`.
  - When `rename_noreplace_in(&dir, &leaf, &stage_dir, staged_leaf)` fails, `delete_live_staged` retires only when `matches!(contain::entry(&stage_dir, staged_leaf), Ok(None))`, preserving competing items in `stage_dir/item`.
  - `recover_staged_delete_if_matching` preserves pre-existing foreign unmarked stage directories when live and staged state prove no owned item remains. Covered by `work::isolate::tests::r6_stage_dir_never_unmarked_and_preserves_foreign_unmarked`.

---

## 2. Subprocess Containment, Spawn Binding, & Error Finalizer (`F17-3`, `F17-4`, `F17-11`)

- **`F17-3` (`crates/c3/src/contain.rs`, `crates/c3/src/engines/subprocess.rs`, `crates/c3/src/work/mod.rs`):**
  - Added `create_file_nofollow_in` and `append_file_nofollow_in` in `contain.rs`, plus `ContainedSpawnHandles { stdout: File, stderr: File, cwd_root: Option<&'a contain::Root> }` and `run_turn_as_with_handles` in `subprocess.rs` (existing `run_turn_as` delegates with `None`).
  - Kept verified `rec_root` handles end-to-end through `prepare_engine_runtime`, `run_prepared`, `resume_once`, and `run_check_and_self_fix`, converting ambient artifact/event/report/brief I/O in `work/mod.rs` to `write_contained_file`, `read_contained_string`, `cleanup_temp_files_in`, `read_events_strict_in`, `append_resume`, `refresh_artifacts_for_run`, and `populate_arena_record`.
- **`F17-4` (`crates/c3/src/engines/subprocess.rs`, `crates/c3/src/work/mod.rs`):**
  - When `ContainedSpawnHandles.cwd_root` is `Some(root)`, `run_turn_as_with_handles` fires `contain::race_point("work-pre-spawn")`, binds child cwd on `#[cfg(unix)]` directly via `pre_exec` `rustix::process::fchdir(BorrowedFd::borrow_raw(cwd_fd))` (omitting `cmd.current_dir(req.cwd)`), and on `#[cfg(not(unix))]` re-verifies `Root::open(req.cwd)?.id() == root.id()` immediately prior to `cmd.spawn()`. Both `resume_once` and `run_check_and_self_fix` pass `wt_root.as_ref()`.
- **`F17-11` (`crates/c3/src/work/mod.rs`):**
  - `finalize_attempt_error` now takes `fallback_rec: &RunRecord` instead of defaulting to `RunRecord::default()`, preserves fallback identity/generation and surfaces reread failures alongside finalize errors when `run.json` is unreadable/missing, and refuses to overwrite conflicting record identities. Covered by `work_isolate::r6_rc1_contained_artifacts_prespawn_cwd_and_error_identity`.

---

## 3. Claim/Self-Fix Accounting, Status Recovery, & Self-Fix Classification (`F17-8`, `F17-9`, `F17-10`, `F17-14`)

- **`F17-8` (`crates/c3/src/work/mod.rs`):** Added `is_reader_dead_claiming` and wired it through `resume_or_kick`, `do_resume_foreground`, and `claim_resume` so a `--status`/`--wait` reader marking a dead `"claiming"` run's `run.json` as `died` (`recorded_by == "reader"`) still permits coordinator recovery without blocking `--resume`.
- **`F17-9` (`crates/c3/src/work/mod.rs`):** `claim_resume` returns `ClaimedTurn` while leaving ledger in recoverable `"claiming"` state until `run_turn_as_with_handles` confirms child launch inside `on_running_cb` (calling `commit_trusted_resume_claim_locked` under `repo_mutation_lock`, without clobbering `run.json`'s child pid/start). Pre-spawn snapshot/worktree/file-creation/spawn failures call `rollback_failed_claim_and_record`. Covered by `work_isolate::r6_rc2_dead_claiming_status_recovery_and_prespawn_rollback`.
- **`F17-10` & `F17-14` (`crates/c3/src/work/mod.rs`):**
  - `run_check_and_self_fix` now claims each fix turn via `claim_resume(..., ResumeMode::SelfFix)` + deferred `on_running_cb` + rollback, runs via `run_turn_as_with_handles` with `ctx.wt_root.as_ref()`, and passes `classify_attempt` over the self-fix `TurnResult`: if `!started || sf_status != "done"`, the check stops failed without re-running `check_cmd` and without promoting `apply_eligible`. Covered by `work_isolate::r6_rc3_selffix_failed_turn_blocks_apply_and_advances_attempt`.

---

## 4. Transactions, Temp Tracking, Ledger Eviction, Tests & Upgrade Note (`F17-5`, `F17-12`, `F17-13`, `F17-15`, `F17-16`, `F17-17`)

- **`F17-5`, `F17-12`, `F17-13` (`crates/c3/src/work/isolate.rs`):**
  - `cancel_unstarted_tx` validates complete backup + live preimages read-only first, durably persists `phase = "cancelling"` (`work-cancel-after-phase`) before unlinking anything, and then removes backups/journal/temp files cleanly on retries (`validate_journal_against_plan` allows `("cancelling", "applying")`, supported by `has_recoverable_apply_journal`, `apply_run`, `revert_run`, `discard_run`).
  - `collect_verified_backup_storage_under_root` records verified `(name, sha256, len)` and unlinks via `contain::remove_file_if_verified_in` (`work-backup-before-unlink`).
  - `tx_tmp_suffix` + `publish_under_root_with_tmp` use deterministic `.c3tmp-<gen8>` temporary names tracked and cleaned by transaction recovery. Covered by `work::isolate::tests::r6_tx_cancelling_phase_temps_and_verified_backup_unlink`.
- **`F17-15` (`crates/c3/src/work/isolate.rs`):** Added `cleanup_complete: bool` on `TrustedRunRecord`, updated `is_terminal_evictable_run` so `reverted`/`discarded` rows remain un-evictable until `mark_trusted_run_cleanup_complete` runs after verified worktree cleanup (`live_terminal` sets `true`). Covered by `work::isolate::tests::r6_ledger_eviction_waits_for_cleanup_complete`.
- **`F17-16` (`crates/c3-cli/tests/work_isolate.rs`):** Strengthened `r5_rc4_claim_barrier_swaps_and_linked_kick` to assert replacement link creation, decoy target resolution, Windows `PermissionDenied`/raw error 5/32 refusal on pinned handles, and independent renameability of an equivalent unpinned sibling directory.
- **`F17-17` (Upgrade Compatibility Note):**
  - **Pre-R5 ledger rows (`version: 2` and `version: 3`, even with valid non-empty `collab_id`):** These rows deserialize cleanly after upgrade, **but resumable `quota` / `timeout` runs created before R5 lack the bound launch metadata fields (`engine`, `provider`, `model`, `launch_argv`, etc.) and fail closed when `--resume` / `--kick` is invoked.**
  - **Operator procedure:** Before upgrading to this revision, finish, apply, or discard any open resumable pre-R5 runs (`c3 work --status`, `c3 work --resume`, `--apply`, or `--discard`); any remaining pre-R5 rows after upgrade must be inspected/discarded rather than resumed.

---

## 5. Observed Verification Results (Post-Final-Edit, `-j 2 -- --test-threads=1`)

**Windows (`task-3173`, exit 0):**
- `cargo fmt --check`: **PASS**
- `cargo clippy --workspace --all-targets -j 2 -- -D warnings`: **PASS** (0 warnings)
- `cargo test -p c3-core`: **335 passed; 0 failed** (291 unit, 8 `contracts`, 27 `formats`, 9 `store`, 0 doc)
- `cargo test -p c3 --lib`: **1,165 passed; 0 failed**
- `cargo test -p c3-cli --bin c3`: **2 passed; 0 failed**
- `cargo test -p c3-cli --test branches --test child_guard --test finish --test mcp_integration --test work --test work_isolate`: **127 passed; 0 failed** (`branches` 18/18, `child_guard` 14/14, `finish` 28/28, `mcp_integration` 5/5, `work` 32/32, `work_isolate` 30/30)
- `cargo build -p c3-cli --bin c3 -j 2`: **PASS**

**WSL Ubuntu Linux (`stable-x86_64-unknown-linux-gnu` `rustc 1.95.0`):**
- `cargo check --workspace --all-targets -j 2`: **PASS** (0 warnings) (`task-3193`)
- `cargo test -p c3 --lib contain::tests`: **13 passed; 0 failed** (`task-3193`)
- `cargo test -p c3 --lib work::isolate::tests`: **9 passed; 0 failed** (`task-3193`)
- `cargo test -p c3 --lib work::record::tests`: **13 passed; 0 failed** (`task-3193`)
- `cargo test -p c3 --lib work::tests`: **14 passed; 0 failed** (verified after `task-3264`)
- `cargo test -p c3-cli --test work_isolate`: **30 passed; 0 failed** (`task-3264`, 70.47s)
