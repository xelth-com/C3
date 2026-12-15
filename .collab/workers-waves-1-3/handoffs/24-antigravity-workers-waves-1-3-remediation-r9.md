# Workers Waves 1a–3 — Round-9 Remediation Handoff (for Round-10 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Review range:** `cbbbb4b..fbbdc66`
- **Prior review:** Round 9 (`n=14`, `openai :: gpt-6.3-astra`, verdict `HOLD`, findings `F23-1..F23-16`)
- **Mandatory reviewers status:**
  - `openai :: gpt-6.3-astra`: available — running Round-10 acceptance now.
  - `anthropic :: opus`: on quota cooldown until `2026-12-15 09:00`; `anthropic-agy :: claude-opus-5-5-high` / `claude-sonnet-5-5-high` on cooldown until `2026-12-21 00:33`. Claude acceptance will be run once cooldown expires.

## Summary of Remediations (`F23-1..F23-16`)

All 16 findings from Round 9 (`F23-1..F23-6` [blocker], `F23-7..F23-15` [major], `F23-16` [minor]) are implemented, verified on both Windows and WSL Ubuntu Linux, and marked `verified` in `.collab/workers-waves-1-3/findings.json`.

| Finding | Severity | Files / Symbols | Fix & Verification |
|---|---|---|---|
| `F23-1` | blocker | `crates/c3/src/contain.rs` (`remove_file_if_verified_with_slot_in`) | On Unix, re-verifies `file_nlink(&f) == 1 && file_nlink(&f2) == 1` immediately before `dir.remove_file(slot_os)` so a rename-over replacement that already dropped `f`'s link count cannot produce a false-positive `nlink == 0` success. Transactional callers execute under coordinator `flock` inside private `0o700` directories; Windows uses kernel-atomic `share_mode(0)` + `FileDispositionInfo`. |
| `F23-2` | blocker | `crates/c3/src/contain.rs` (`remove_duplicate_link_if_id_matches_in`) | On Windows, opens `restored_live` without `FILE_SHARE_DELETE` and holds that handle open across `SetFileInformationByHandle(FileDispositionInfo)` and `drop(f)`, preventing kernel-level deletion/rename of the restored copy. On Unix, snapshots bytes & mode from open `f` before unlink and immediately recreates the sole surviving copy from open `f` if `file_nlink(&f) == 0` post-unlink. Covered by `contain::tests::publish_refuses_and_preserves_substituted_temp_and_dup_link_guard` (case 4, `RC1`). |
| `F23-3` | blocker | `crates/c3/src/contain.rs` (`verify_staged_temp_in`, `remove_temp_verified`, `remove_partial_temp_verified`, `publish`, `publish_exchange_strict`) | `verify_staged_temp_in` verifies exact bytes and optional Unix mode in addition to `FileId` and `nlink == 1`, and is re-run on every retry iteration in `publish_exchange_strict`. Full and partial temp cleanups use verified removal (`remove_file_if_verified_with_slot_in`). Covered by `contain::tests::publish_refuses_and_preserves_substituted_temp_and_dup_link_guard` (case 3, `RC1`) and `publish_writes_by_rename_and_leaves_nothing_on_failure`. |
| `F23-4` | blocker | `crates/c3/src/work/mod.rs` (`run_prepared`) | All prelaunch abort branches retain the authenticated `wt_root` handle and call `engines::worktree::remove_throwaway_worktree_root` instead of dropping `wt_root` and reopening the ambient pathname; `Root::open` failure retires the trusted row with `worktree_removed = false` without touching the ambient path. |
| `F23-5` | blocker | `crates/c3/src/work/isolate.rs` (`mark_trusted_initial_launching`, `set_trusted_initial_active_child`, `discard_run`), `crates/c3/src/work/mod.rs` (`run_prepared`) | Initial launches now transition into durable `"launching"` before spawn and install an `on_running` callback that records `active_child_pid` / `active_child_start` and transitions `"launching"` -> `"running"`. `discard_run` unconditionally refuses uncertain `"launching"` state even when the coordinator is dead and `active_child_pid` is absent. Covered by `work_isolate::r9_rc_patch_baselines_tampered_resume_baseline_uncertain_discard_and_mimo_planted` (`RC3`). |
| `F23-6` | blocker | `crates/c3/src/contain.rs` (`publish_exchange_strict`), `crates/c3/src/work/isolate.rs` (`publish_live_exchange`) | `ExchangeExpect::MustNotExist` and `Exchange::Missing` now use atomic `rename_noreplace_in` (`MoveFileExW(..., 0)` / `RENAME_NOREPLACE` / `RENAME_EXCL`) with zero duplicate hard links; `hard_link` fallback is restricted to `ErrorKind::Unsupported`, and `publish_live_exchange` now propagates `exchanged.cleanup` as `Err`. Covered by `contain::tests::publish_refuses_and_preserves_substituted_temp_and_dup_link_guard` (case 6, `RC2`). |
| `F23-7` | major | `crates/c3/src/work/isolate.rs` (`run_patch_in_root`), `crates/c3/src/work/mod.rs` (`refresh_artifacts_for_run`) | `run_patch_in_root` now takes authenticated `base_head`, maps `"<absent>"` overlay entries to `None`, resolves clean tracked baselines via descriptor-pinned `git rev-parse --verify --quiet <base_head>:<path>`, and distinguishes genuine absence (exit 1, empty stderr) from Git lookup failures. Covered by `work_isolate::r9_rc_patch_baselines_tampered_resume_baseline_uncertain_discard_and_mimo_planted` (`RC4`). |
| `F23-8` | major | `crates/c3/src/work/mod.rs` (`ResumeEnv`, `resume_env_with_prompt`, `resume_once`) | `ResumeEnv` carries coordinator-owned `trusted.overlay_hashes`, and `resume_once` uses `renv.overlay_hashes` instead of mutable `run.json` `baseline_hashes` for isolated artifact refreshes. Covered by `work_isolate::r9_rc_patch_baselines_tampered_resume_baseline_uncertain_discard_and_mimo_planted` (`RC4`). |
| `F23-9` | major | `crates/c3/src/work/isolate.rs` (`open_private_run_runtime_root`, `cleanup_private_run_runtime_roots`), `crates/c3/src/work/mod.rs` (`prepare_engine_runtime`, `rewrite_flag_value`) | Allocated generation-bound coordinator-owned `0o700` runtime storage under `<work-ledger>/run-rt/<repo_key>-<generation>/` outside mutable worktrees and public `.collab/`. `Vibe` (`vibe-out`) and `Mcode` (`mcode-cfg/.mcode-worker.yaml`) stage there and rewrite `--output-dir` / `--config` accordingly. |
| `F23-10` | major | `crates/c3/src/engines/mimo.rs` (`private_home_ready`), `crates/c3/src/work/isolate.rs` (`open_private_run_runtime_root`, `cleanup_private_run_runtime_roots`), `crates/c3/src/work/mod.rs` (`prepare_engine_runtime`) | Mimo persistent home now lives in generation-bound coordinator-owned `<work-ledger>/run-rt/<repo_key>-<generation>/mimo-home`, validated before every launch via `engines::mimo::private_home_ready` (refusing planted `.mimocode` / `managed` / `programdata` layers) and cleaned up safely on terminal `--discard`/`--revert`/abort. Covered by `work_isolate::r9_rc_patch_baselines_tampered_resume_baseline_uncertain_discard_and_mimo_planted` (`RC5`). |
| `F23-11` | major | `crates/c3/src/work/isolate.rs` (`is_valid_or_prefix_journal_for_plan`) | Replaced Cartesian state/entry combination with explicit phase-valid `(state, entries)` candidate pairs: `"applied"` requires populated postimages, `"preparing"` permits no published/terminal journal candidates, and `sample` entries/postimages are authenticated strictly against the trusted plan. Covered by `work::isolate::tests::r8_double_vdel2_and_truncated_applied_journal_prefix_and_divergent_temp`. |
| `F23-12` | major | `crates/c3/src/work/mod.rs` (`run_alarm_loop`) | On definite pre-claim `resume_env` failure, acquires the admission lock, verifies `generation` and owner `pid`, and normalizes `waiting_quota` back to foreground-resumable `quota` with cleared owner metadata. |
| `F23-13` | major | `crates/c3/src/work/mod.rs` (`run_prepared`), `crates/c3/src/work/isolate.rs` (`discard_run`) | Every prelaunch failure after trusted registration (worktree open, prompt staging, live snapshot, runtime prep, launch metadata, initial `run.json`, initial `launching`) calls `abort_unlaunched_trusted_run` and surfaces abort errors; `discard_run` supports trusted-only reconciliation when `lifecycle == "discarded" && !cleanup_complete` even if initial `run.json` was never written. |
| `F23-14` | major | `crates/c3/src/work/mod.rs` (`DeferredTemp`, `prepare_fresh_attempt_file_in`, `cleanup_temp_files_in`, `snapshot_attempt_temp_for_cleanup`) | Tracks authenticated `FileId`, bytes, and mode for attempt outputs and retires both leftovers and deferred attempt outputs strictly via `contain::remove_file_if_verified_with_slot_in`, preserving any concurrent replacement. |
| `F23-15` | major | `crates/c3/src/contain.rs` (`settle_displaced`, `place_displaced`) | `settle_displaced` uses `open_read_and_id_in` + `remove_file_if_verified_with_slot_in` (preserving substituted displaced entries in `Kept`); `place_displaced` prefers atomic `rename_noreplace_in` with verified duplicate-link fallback. Covered by `contain::tests::publish_refuses_and_preserves_substituted_temp_and_dup_link_guard` (case 5, `RC1`). |
| `F23-16` | minor | `crates/c3/src/contain.rs` (`RACE_LOG_HOOK`, `race_point`, `swap_for_link`), `crates/c3-cli/tests/work_isolate.rs` | Added `CODEX_CONSULT_TEST_CONTAIN_RACE_LOG` recording positive hook execution outcomes (`swapped` / `denied:<code>` / etc.); asserted `st2` exit on `r5_rc4` Windows pinned branch and verified positive race log entries on `r6_rc1` (`tr6_cwd`) and `r7_rc1` (`tr7_f14`). |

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
  - `work_isolate`: **33 passed, 0 failed**
- `cargo build -p c3-cli --bin c3 -j 2`: **pass**
- **Windows total: 1,639 passed, 0 failed.**

### WSL Ubuntu Linux (`rustc 1.95.0`, `-j 2 -- --test-threads=1`)
- `cargo check --workspace --all-targets -j 2`: **pass (0 warnings)**
- `cargo test -p c3 --lib contain::tests`: **16 passed, 0 failed**
- `cargo test -p c3 --lib work::isolate::tests`: **13 passed, 0 failed**
- `cargo test -p c3 --lib work::record::tests`: **13 passed, 0 failed**
- `cargo test -p c3 --lib work::tests`: **15 passed, 0 failed**
- `cargo test -p c3-cli --test work`: **32 passed, 0 failed**
- `cargo test -p c3-cli --test work_isolate`: **33 passed, 0 failed**

### Platform & POSIX Boundary Note
- POSIX does not provide an atomic handle-based `funlinkat` syscall; on Unix, transactional file deletions operate inside coordinator-owned `0o700` directories serialized by the repo/admission `flock`, while Windows enforces kernel-level `share_mode(0)` + `FileDispositionInfo` and non-share-delete live guards.
- macOS (`target_vendor = "apple"`): no macOS host is available on this machine; Apple `renameat_with(RENAME_EXCL / EXCHANGE)` paths were audited by inspection alongside the verified Linux Unix code paths.
