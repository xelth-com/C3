# Workers Waves 1a–3 — Round-8 Remediation Handoff (for Round-9 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Review range:** `7938dab..cbbbb4b`
- **Prior review:** Round 8 (`n=13`, `openai :: gpt-6.3-astra`, verdict `HOLD`, findings `F21-1..F21-18`)
- **Mandatory reviewers status:**
  - `openai :: gpt-6.3-astra`: available — running Round-9 acceptance now.
  - `anthropic :: opus`: on quota cooldown until `2026-12-15 09:00` (~19h 25m); `anthropic-agy :: claude-opus-5-5-high` / `claude-sonnet-5-5-high` on cooldown until `2026-12-21 00:33`. Claude acceptance will be run once cooldown expires.

## Summary of Remediations (`F21-1..F21-18`)

All 18 findings from Round 8 (`F21-1..F21-6` [blocker], `F21-7..F21-17` [major], `F21-18` [minor]) are implemented, verified on both Windows and WSL Ubuntu Linux, and marked `verified` in `.collab/workers-waves-1-3/findings.json`.

| Finding | Severity | Files / Symbols | Fix & Verification |
|---|---|---|---|
| `F21-1` | blocker | `crates/c3/src/contain.rs` (`remove_file_if_verified_with_slot_in`) | Windows verifies `file_nlink(&f) == 1` before setting `FileDispositionInfo`. Unix re-opens `slot_os` (`f2`) first (never touching/restoring a competing replacement), re-verifies open `f`, holds both `f` and `f2` open across `dir.remove_file(slot_os)`, and verifies `file_nlink(&f) == 0` post-unlink. Covered by `contain::tests::remove_file_if_verified_in_preserves_writable_fd_mutation_and_detached_slot_swap`. |
| `F21-2` | blocker | `crates/c3/src/contain.rs` (`remove_file_if_verified_with_slot_in`), `crates/c3/src/work/isolate.rs` (`remove_verified_backup_storage_under_root`) | When `detach_slot` is `None` (or `s == leaf`), Unix verifies and unlinks in place idempotently without generating untracked `.c3-vdel-<uuid>` names. `remove_verified_backup_storage_under_root` passes `None` when `vf.already_vdel` is true. Covered by `work::isolate::tests::r8_double_vdel2_and_truncated_applied_journal_prefix_and_divergent_temp`. |
| `F21-3` | blocker | `crates/c3/src/work/isolate.rs` (`recover_staged_delete_if_matching`, `revert_run`) | `recover_staged_delete_if_matching` accepts `allow_absent_for_backup_restore: bool` (set to `entry.backup_rel.is_some()` for `fwd.d` and `revrb.d` in `revert_run`) so an empty `.retire` directory with an absent live leaf and verified backup reconciles cleanly instead of stranding `--revert`. Covered by `work::isolate::tests::r7_stage_retirement_preserves_competing_and_recovers_retire`. |
| `F21-4` | blocker | `crates/c3/src/work/isolate.rs` (`is_valid_or_prefix_journal_for_plan`) | Rebuilt temporary journal prefix verification to synthesize exact phase-valid `ApplyJournal` candidates from both `plan_opt` (including populated and cleared postimages) and `sample`, allowing legitimate truncated `applied` journal temps while rejecting impossible states (e.g., `applied` on `prepared`). Covered by `work::isolate::tests::r8_double_vdel2_and_truncated_applied_journal_prefix_and_divergent_temp`. |
| `F21-5` | blocker | `crates/c3/src/work/isolate.rs` (`TrustedPendingClaim.claim_protocol_v2`, `read_trusted_ledger`, `record_trusted_resume_claim_locked`), `crates/c3/src/work/mod.rs` (`is_reader_dead_claiming`) | Added `claim_protocol_v2: bool` (`#[serde(default)]`, set `true` only by v5+ `record_trusted_resume_claim_locked`). Legacy pre-v2 `claiming` rows lacking `claim_protocol_v2` are reclassified to uncertain `launching` on read and refused automatic replay. Covered by `work::isolate::tests::r7_legacy_v4_discarded_row_becomes_evictable` and `work_isolate::r8_rc1_legacy_claim_alarm_rollback_discard_child_and_mimo_continuity`. |
| `F21-6` | blocker | `crates/c3/src/work/mod.rs` (`TempPrivateRuntimeDir`) | Stores a descriptor-pinned `Root` handle instead of an ambient path, uses non-recursive `std::fs::remove_dir` if `Root::open` fails, and cleans up via `contain::remove_contents` + `contain::remove_root` in `Drop` (never `remove_dir_all`). Covered by `work::tests::temp_private_runtime_dir_drop_preserves_substituted_directory`. |
| `F21-7` | major | `crates/c3/src/contain.rs` (`remove_duplicate_link_if_id_matches_in`), `crates/c3/src/work/isolate.rs` (`delete_live_staged`, `recover_staged_delete_if_matching`) | Accepts `restored_live: Option<(&Dir, &OsStr)>`, uses handle-based `SetFileInformationByHandle(FileDispositionInfo)` on Windows without dropping the handle before delete, keeps `f` and `f2` open across Unix unlink, verifies `restored_live` shares `expected_id`, and confirms `file_nlink(&f) >= 1` post-unlink. Covered by `contain::tests::publish_refuses_and_preserves_substituted_temp_and_dup_link_guard`. |
| `F21-8` | major | `crates/c3/src/work/isolate.rs` (`discard_run`) | Checks trusted `active_child_pid` liveness and live `launching` coordinator before both `pending_discard_reconcile` and normal worktree cleanup. Covered by `work_isolate::r8_rc1_legacy_claim_alarm_rollback_discard_child_and_mimo_continuity`. |
| `F21-9` | major | `crates/c3/src/work/mod.rs` (`claim_resume`) | On `write_record_in` failure during resume claim, restores `prev_rec` before clearing `pending_claim`, retaining `pending_claim` if restoration fails so recovery remains resumable. |
| `F21-10` | major | `crates/c3/src/work/mod.rs` (`claim_resume`) | Normalizes `ResumeMode::Alarm` `waiting_quota` `rollback_rec` to `quota` with cleared owner metadata so a failed detached alarm launch never strands the run in dead `waiting_quota`. Covered by `work_isolate::r8_rc1_legacy_claim_alarm_rollback_discard_child_and_mimo_continuity` (Unix). |
| `F21-11` | major | `crates/c3/src/work/isolate.rs` (`read_trusted_ledger`) | Legacy `< 5` migration sets `cleanup_complete = true` only when `worktree_path.is_empty()` or `symlink_metadata()` specifically returns `ErrorKind::NotFound` (never on `PermissionDenied` or other I/O errors). |
| `F21-12` | major | `crates/c3/src/work/isolate.rs` (`store_blob_bytes_in`, `run_patch_in_root`), `crates/c3/src/work/mod.rs` (`refresh_artifacts_for_run`) | Isolated patch collection reads through descriptor-pinned `read_bytes_and_mode_under_root`, invokes `git` via `build_git_cmd_in_root`, and verifies `worker_end_fingerprints`. |
| `F21-13` | major | `crates/c3/src/work/mod.rs` (`prepare_engine_runtime`, `resume_env_with_prompt`) | `Vibe` and `Mcode` create private `0o700` runtime subdirectories via `isolate::open_or_create_private_child`, and `resume_env_with_prompt` regenerates Vibe `--output-dir` and Mcode `--config` arguments on resume. |
| `F21-14` | major | `crates/c3/src/work/mod.rs` (`prepare_engine_runtime`) | `WorkerEngine::Mimo` uses a persistent per-run private `0o700` `.mimo-home` inside `rec_root` via `isolate::open_or_create_private_child` so session state survives across quota resume and self-fix turns. Covered by `work_isolate::r8_rc1_legacy_claim_alarm_rollback_discard_child_and_mimo_continuity`. |
| `F21-15` | major | `crates/c3/src/work/isolate.rs` (`is_valid_or_prefix_journal_for_plan`) | Verifies candidate JSON bytes (including exact postimage hashes) against `plan_opt` and `sample`, rejecting altered-postimage journal temporary files. Covered by `work::isolate::tests::r8_double_vdel2_and_truncated_applied_journal_prefix_and_divergent_temp`. |
| `F21-16` | major | `crates/c3/src/contain.rs` (`stage_temp`, `verify_staged_temp_in`, `remove_temp_verified`, `publish`, `publish_exchange_strict`) | `stage_temp` returns `FileId`; `publish` and `publish_exchange_strict` verify staged temp identity (`id == staged_id && nlink == 1`) before rename/hard-link and use `remove_temp_verified` so competing replacements are never deleted on cleanup. Covered by `contain::tests::publish_refuses_and_preserves_substituted_temp_and_dup_link_guard`. |
| `F21-17` | major | `crates/c3/src/work/isolate.rs` (`abort_unlaunched_trusted_run`), `crates/c3/src/work/mod.rs` (`run_prepared`) | Retires registered trusted rows on pre-spawn `prepare_engine_runtime`, `set_trusted_run_launch_meta`, and initial `write_record_in` failures. |
| `F21-18` | minor | `crates/c3/src/contain.rs` (`race_point`, `SwapMode::WinChecked`), `crates/c3-cli/tests/work_isolate.rs` | Added `swap_win_checked:` hook mode that panics on unexpected Windows rename errors; added `else` assertion on `r5_rc4` unswapped `rec_live` branch; switched Windows `r6_rc1` (`tr6_cwd`) and `r7_rc1` (`tr7_f14`) hooks to `swap_win_checked:`. |

## Post-Final-Edit Verification

### Windows (native, `CARGO_INCREMENTAL=0`, `-j 2 -- --test-threads=1`)
- `cargo fmt --check`: **pass**
- `cargo clippy --workspace --all-targets -j 2 -- -D warnings`: **pass (0 warnings)**
- `cargo test -p c3-core`: **335 passed, 0 failed** (lib 291, `contracts` 8, `formats` 27, `store` 9)
- `cargo test -p c3 --lib`: **1,172 passed, 0 failed**
- `cargo test -p c3-cli --bin c3`: **2 passed, 0 failed**
- `cargo test -p c3-cli --test branches --test child_guard --test finish --test mcp_integration --test work --test work_isolate`:
  - `branches`: **18 passed, 0 failed**
  - `child_guard`: **14 passed, 0 failed**
  - `finish`: **28 passed, 0 failed**
  - `mcp_integration`: **5 passed, 0 failed**
  - `work`: **32 passed, 0 failed**
  - `work_isolate`: **32 passed, 0 failed**
- `cargo build -p c3-cli --bin c3 -j 2`: **pass**
- **Windows total: 1,638 passed, 0 failed.**

### WSL Ubuntu Linux (`rustc 1.95.0`, `-j 2 -- --test-threads=1`)
- `cargo check --workspace --all-targets -j 2`: **pass (0 warnings)**
- `cargo test -p c3 --lib contain::tests`: **16 passed, 0 failed**
- `cargo test -p c3 --lib work::isolate::tests`: **13 passed, 0 failed**
- `cargo test -p c3 --lib work::record::tests`: **13 passed, 0 failed**
- `cargo test -p c3 --lib work::tests`: **15 passed, 0 failed**
- `cargo test -p c3-cli --test work`: **32 passed, 0 failed**
- `cargo test -p c3-cli --test work_isolate`: **32 passed, 0 failed**

### Platform Note
- macOS (`RC5`, `target_vendor = "apple"`): no macOS host is available on this machine; Apple `renameat_with(RENAME_EXCL / EXCHANGE)` paths were audited by inspection alongside the verified Linux Unix code paths.
