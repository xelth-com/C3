# Workers Waves 1a–3 — Round-10 Remediation Handoff (for Round-11 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Review range:** `fbbdc66..c774ba1` (`c774ba10525b3ec0ddb9faf3deb5a24296a1b412`)
- **Prior review:** Round 10 (`n=15`, `openai :: gpt-6.3-astra`, findings `F25-1..F25-19`), rated `useful: yes`
- **Implementer:** Claude Opus 5.5. No acceptance consultation was run for this handoff; nothing was pushed.

## Result

- **16 findings `verified`:** `F25-3`, `F25-5..F25-19`.
- **3 blockers `wontfix`, narrowed but not closed:** `F25-1`, `F25-2`, `F25-4`. What is left is the POSIX boundary below. **These need the reviewer's explicit agreement.**

New files: `crates/c3/src/work/attempt.rs`, `crates/c3/src/work/isolate/{runtime,reconcile,tests_r10}.rs`.
New operator command: `c3 work --task <t> --reconcile --id <id>` (MCP action `reconcile`, refused in worker/reviewer children).

## POSIX boundary (`F25-1`, `F25-2`, `F25-4`)

Documented at `contain.rs::remove_file_if_verified_with_slot_in` and in `docs/work-mode.md`. `unlinkat`, `renameat` and `renameat2` resolve the name again; no call acts on a verified descriptor. Between the last check and the call there is one step in which a process that may write to the directory can swap the name.

**What is NOT detected.** A file renamed *over* the slot in exactly that step takes the verified file's last link with it. The `unlinkat` then removes the foreign file, the link count reads as intended, and the call returns success. The link count finds only an exchange that leaves the verified file another name.

**Which directories are private.**

| Directory | Mode | Who can race |
|---|---|---|
| Delete stages, `.apply-backup`, ledger, `run-rt/` | `0o700`, used under the repository `flock` | the same UID only, which can write the ledger anyway |
| Temporary of a publication and the version it displaced (beside the destination; for `--apply` a directory of the checkout) | the checkout's own | whoever may write there; names are unique per transaction |
| Run record directory (attempt output files) | the checkout's own | whoever may write there; names are predictable |

Handoff 24 said that transactional deletions all happen inside `0o700` directories. That holds only for the first row.

**Publication (`F25-4`)** is checked after the fact on both platforms: a swapped staged name is an error, not a success, but foreign bytes can stand at the destination when the error is reported. The finding asks that they never do.

Windows removes the verified handle itself, so a *removal* has no such gap there.

## Findings

Tests named `f25_*` without a path are in `crates/c3/src/work/isolate/tests_r10.rs`; `r10_*` are in `crates/c3-cli/tests/work_isolate.rs`.

| Finding | Severity | Status | Files / symbols | Fix | Tests |
|---|---|---|---|---|---|
| `F25-1` | blocker | `wontfix` | `contain.rs`: `remove_file_if_verified_with_slot_in` | Last check is the statement before the unlink; an exchange that leaves the verified file a name is an error. Remainder: boundary above | existing slot-swap case at `contain-after-verify-before-unlink` (`contain::tests`) |
| `F25-2` | blocker | `wontfix` | `contain.rs`: `remove_duplicate_link_if_id_matches_in`; `isolate.rs`: `restore_staged_item` | The slot is checked again after the hook the finding names; C3 no longer makes second links itself (one no-replace rename back). Remainder: boundary above | `contain::tests::f25_2_a_file_that_takes_the_name_of_a_duplicate_link_survives` |
| `F25-3` | blocker | `verified` | `contain.rs`: `recreate_from_open` | Read-back, create, write, chmod and sync errors are all returned, with where the bytes are or that they are in no complete file | `contain::tests::f25_3_a_failed_recovery_of_the_last_copy_is_reported` (Unix) |
| `F25-4` | blocker | `wontfix` | `contain.rs`: `open_staged_in`, `verify_staged_temp_in`, `share_staged`, `verify_published_in` | Verified handle held through the publication; published identity, bytes and mode read back; uncertain files kept. Windows also forbids writes to the staged file until `ReplaceFileW`. Remainder: boundary above | `contain::tests::f25_4_a_staged_file_swapped_after_its_check_is_not_a_success`, `f25_4_the_verified_staged_file_cannot_be_written_to` (Windows) |
| `F25-5` | blocker | `verified` | `engines/worktree.rs`: `ThrowawayWorktree`; `isolate.rs`: `IsolatedWorktree.root`; `mod.rs`: `run_prepared`, `Prelaunch` | The original `Root` moves into the launch and is used for preparation and abort | `f25_5_the_launch_keeps_the_handle_of_the_worktree_it_made` |
| `F25-6` | blocker | `verified` | `isolate.rs`: `TrustedRunRecord.initial_launch_v2`; `reconcile.rs`: `launch_is_uncertain` | A legacy v5 `running` row without a trustworthy child is uncertain: `--discard` and `--resume` refuse and name `--reconcile` | `f25_6_*`, `r10_an_interrupted_launch_is_reconciled_and_discarded_without_its_record` |
| `F25-7` | blocker | `verified` | `runtime.rs`: `open_private_run_runtime_root`, `remove_recorded_runtime`; `TrustedRunRecord.runtime_dirs` | Exclusive creation, recorded `FileId`s, checked before use and before removal; a replacement is kept | `f25_7_*` (2), `r10_a_replaced_private_home_is_preserved_and_its_cleanup_stays_owed` |
| `F25-8` | major | `verified` | `contain.rs` (creation path) | No hard-link fallback: without a no-replace rename the publication is refused before any change | `contain::tests::f25_8_a_creation_without_a_no_replace_rename_leaves_nothing` |
| `F25-9` | major | `verified` | `reconcile.rs`: `reconcile_run`, `possible_workers`; `cli/work.rs`, `mcp/mod.rs`; `mod.rs`: `init_on_running` | `--reconcile` closes an interrupted launch as `died` when no process of it is found; a first child the ledger could not record makes the attempt an `artifact_error` | `f25_9_*` (3), `r10_an_interrupted_launch_…` |
| `F25-10` | major | `verified` | `reconcile.rs`: `trusted_busy_runs`; `mod.rs`: `check_parallel_admission`, `claim_start`, `first_conflict` | Trusted live children and unresolved launches count in admission and in the apply/revert conflict check | `f25_10_*` (here and in `work::tests`), `r10_a_live_trusted_worker_refuses_new_runs_and_mutations` |
| `F25-11` | major | `verified` | `mod.rs`: `run_alarm`, `alarm_loop`, `update_parked`, `is_dead_parked_alarm`, `pick_resumable`, `do_kick` | One hand-back for every exit before a claim; write errors are reported; a dead alarm is resumable from the ledger | `work::tests::f25_11_*` (2), `r10_an_alarm_that_cannot_lock_the_ledger_hands_the_run_back` (lock held > 10 s), `r10_an_alarm_refused_before_its_claim_hands_the_run_back`, `r10_a_run_whose_alarm_died_is_continued` |
| `F25-12` | major | `verified` | `mod.rs`: `pick_discardable`; `isolate.rs`: `discard_trusted_only` | `--discard --id` works without a public record and writes a closing `run.json` | `work::tests::f25_12_a_run_is_selected_by_one_id_only`, `r10_an_interrupted_launch_…` |
| `F25-13` | major | `verified` | `runtime.rs`: `stage_private_prompt`, `StagedPrompt::verify` | One new prompt file per turn in `run-rt/`, checked right before the spawn (initial, resume, self-fix) | `f25_13_*`, `r10_prompt_files_lie_outside_the_worktree_and_the_public_record` |
| `F25-14` | major | `verified` | `runtime.rs`: `retire_row_runtime`, `retry_owed_runtime_cleanups`; `TrustedRunRecord.runtime_cleanup_pending` / `_error` | Retirement on every terminal path; a failed one stays owed, is tried again, and blocks eviction of the row | `f25_14_*` (2), `r10_a_finished_live_run_keeps_no_private_storage` (vibe, mcode, mimo), `r10_a_replaced_private_home_…` |
| `F25-15` | major | `verified` | `attempt.rs`: `AttemptFile::create_fresh` | An unknown file under an attempt name is moved aside (`<name>.unknown-<id>`) and named on stderr | `work::attempt::tests` (4), `r10_an_attempt_keeps_the_unknown_files_under_its_names` |
| `F25-16` | major | `verified` | `attempt.rs`: `AttemptFile::finish`; `mod.rs`: `append_resume` | Classification, report and session come from the file the attempt made; a mismatch is `artifact_error` | `work::attempt::tests`, `r10_an_attempt_is_judged_by_its_own_output_files_only` (initial, resume, self-fix) |
| `F25-17` | major | `verified` | `isolate.rs`: `is_valid_or_prefix_journal_for_plan` | Candidates come from the transitions the phase really makes; no empty file in `preparing` | `f25_17_*` (2) |
| `F25-18` | major | `verified` | `isolate.rs`: `validate_journal_against_plan`, `journal_for_phase`, `write_journal_under_root` | Postimages are checked for every published state; transition journals are built from the plan | `f25_18_*`, `r10_a_divergent_published_journal_stops_the_revert_untouched` |
| `F25-19` | major | `verified` | `isolate.rs`: `run_patch_in_root`, `patch_section`, `git_mode_of_fingerprint` | Git headers for empty-file adds and deletes and for mode-only changes | `f25_19_*` (2), `r10_the_patch_names_every_changed_file` (mode-only on WSL) |

## Post-Final-Edit Verification

WSL first, then Windows, one after the other. A hash over `crates/`, `docs/`, `Cargo.toml` and `Cargo.lock` taken before the first and after the last run is the same.

### Windows (`CARGO_INCREMENTAL=0`, `-j 2 -- --test-threads=1`)

- `cargo fmt --check`: pass; `cargo clippy --workspace --all-targets -j 2 -- -D warnings`: pass, 0 warnings
- `cargo test -p c3-core`: **335 passed, 0 failed** (291 + 8 + 27 + 9)
- `cargo test -p c3 --lib`: **1,200 passed, 0 failed**
- `cargo test -p c3-cli --bin c3`: **2 passed, 0 failed**
- CLI integration: **142 passed, 0 failed** (`branches` 18, `child_guard` 14, `finish` 28, `mcp_integration` 5, `work` 32, `work_isolate` 45)
- `cargo build -p c3-cli --bin c3 -j 2`: pass
- **Windows total: 1,679 passed, 0 failed** (Round 9: 1,639)

### WSL Ubuntu Linux (`rustc 1.95.0`, `-j 2 -- --test-threads=1`)

- `cargo check --workspace --all-targets -j 2`: pass, 0 warnings
- `contain::tests` **20**, `work::isolate::tests` **29**, `work::record::tests` **13**, `work::tests` **19**: all passed, 0 failed
- `c3-cli` `work` **32**, `work_isolate` **45**: all passed, 0 failed
- **Required list: 158 passed, 0 failed.** In addition the whole `cargo test -p c3 --lib`: **1,192 passed, 0 failed**

## For the reviewer to look at

1. **Changed older tests.** Three CLI fixtures (`trecov`, `tr5_rev`, `tr5_prep2`) wrote finished postimages into a published `applying` or `rolled_back` journal. C3 writes both states with empty postimages, so `F25-18` now refuses them. The fixtures use the new helper `journal_before_the_apply`; `trecov` also asserts the refusal. `journal_v2_validation_…` was adapted the same way.
2. **`F25-3`:** a kill between the unlink and the write-back still loses the bytes if the restored file was removed in that very step. Not tested; part of the boundary above.
3. **`F25-6`:** the test removes the new fields from a real ledger row; the previous binary was not run.
4. **`F25-9`:** the search goes by recorded pids, their children, and command lines that name the worktree, the private storage or the session; on Linux also by working directory. A detached grandchild on Windows that names none of them is not found.
5. **`F25-10`:** the live child in the tests is a live pid written into the ledger, not a worker that outlived a killed coordinator.
6. **`F25-13`:** the end-to-end test covers the initial and the resumed turn; the self-fix turn uses the same functions but has no end-to-end test of its own.

## Known and not changed

- `work/record.rs::file_patch` (runs in the live checkout) has the same missing headers as `F25-19`; the finding is about isolated runs.
- `--discard --id` still says "is not there" when the whole `.collab/<task>` directory is gone, not only the run directory.
- The Apple paths (`target_vendor = "apple"`) were neither compiled nor run; there is no macOS host here.
- `CHANGELOG.md` has no entry: none of this branch's earlier commits wrote one.
