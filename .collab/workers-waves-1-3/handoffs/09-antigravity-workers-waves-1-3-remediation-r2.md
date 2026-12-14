# Handoff 09 - Antigravity: Workers Waves 1a-3 Round-2 Remediation

- **Branch:** `feat/workers-wave1a`
- **Commit delta:** `0334d05..ca25b92` (full feature range `e3f652d..ca25b92`)
- **Findings addressed:** `F07-1..F07-21` (7 blockers, 11 majors, 3 minors — all `verified` in `findings.json`; 0 open `proposed` findings)

## Summary of Fixes (`0334d05..ca25b92`)

### 1. Coordinator Trusted Ledger & Immutable Worktree Ownership (`F07-1`, `F07-2`, `F07-11`, `F07-12`)
- `crates/c3/src/work/isolate.rs`, `crates/c3/src/work/record.rs`, `crates/c3/src/work/mod.rs`:
  - Upgraded private `WorkLedger` (`<codex_home>/c3/work-ledger/<repo_key>.json`, fallback `<git_common_dir>/c3-work-ledger`, `LEDGER_VERSION = 2`) storing coordinator-authoritative `TrustedRunRecord` (task, run_id, generation UUID, isolated, base_head, worktree_path, worktree_git_admin, scope, check_cmd, max_self_fix, overlay_hashes, overlay_fingerprints, verified_files, verified_fingerprints, check_passed, tampered, scope_violations) and `TrustedApplyRecord`.
  - Keyed `TrustedRunRecord` and `TrustedApplyRecord` lookups and ledger deduplication by `(task, run_id, generation)` (`filter_sibling_applied_paths` checks `rec.task == entry.task`, preventing cross-task `run_id` collisions).
  - Bound worktree admin directories with `c3-work-owner` (`<task>\n<run_id>\n<generation>\n`) in `create_worker_worktree`; validated ownership + canonical worktree/admin bindings in `validate_worker_worktree_dir_for_run`; extended `verify_rec_matches_trusted` to reject mutated `generation`, `isolated`, `base_head`, `scope`, `check_cmd`, and `worktree_path`.
  - `refresh_artifacts_for_run` receives authoritative `(task, id, generation)`, `scope`, and `overlay_fingerprints` (refuses missing/altered `run.json`); `resume_env_with_prompt` validates against `load_trusted_run` + `validate_worker_worktree_dir_for_run`.

### 2. Contained Backup Storage, Compare-and-Exchange I/O & Crash-Safe Recovery (`F07-3`, `F07-4`, `F07-5`, `F07-6`, `F07-7`)
- `crates/c3/src/work/isolate.rs`:
  - Switched `.apply-backup`, `pre/`, and `journal.json` staging/reads to `contain::Root::open(rec_dir)` + `publish_under_root` + `ensure_clean_backup_storage_for_apply` + read-back SHA-256 verification before live mutation.
  - Upgraded `ApplyJournal` to `JOURNAL_VERSION = 2` (`validate_journal_v2`) requiring nonempty `pre_live_fp`, `intended_post_hash`, `intended_post_fp`, `post_live_fp`, and `backup_sha256` on applicable entries.
  - Ordered `append_trusted_apply` BEFORE `journal.state = "applied"`; added `has_recoverable_apply_journal` covering `applying | applied | reverting | reverted`; added durable `journal.state = "reverting"` persistence + idempotent pre/post recovery in `revert_run`; blocked `discard_run` when any v2 journal is unreadable/invalid or in `applying | applied | reverting`.
  - Switched live file publication, deletion, and rollback to `publish_live_exchange` and `remove_live_checked` backed by `contain::publish_exchange`, preserving any concurrently modified file in place and aborting without clobber.

### 3. Complete Retained Rescan, Raw Fingerprints & Fail-Closed Snapshots (`F07-8`, `F07-9`, `F07-10`)
- `crates/c3/src/work/isolate.rs`:
  - Added `raw_file_fingerprint` (`sha256:<hex>:mode:<oct>`) and recorded `overlay_fingerprints` / `worker_end_fingerprints` on `RunRecord` and `TrustedRunRecord`.
  - `apply_run` recomputes the full changed-file set (`compute_isolated_changed`), verifies equality with `trusted.verified_files`, re-checks `scope_violations`, and enforces `CheckRecord.passed && trusted.check_passed == Some(true)` when `check_cmd` is nonempty.
  - Upgraded `capture_live_snapshot` and `fingerprint_git_admin` to `Result<..., String>`: fails closed on unreadable entries/dirs, monitors both `git-common-dir` and linked-worktree `gitdir` (`HEAD`, `config`, `index`), and diffs Unix `live_modes` in `detect_live_tamper`.

### 4. Resume Self-Fix Parity, Error Propagation & Child Env Allow-List (`F07-13`, `F07-14`, `F07-21`)
- `crates/c3/src/work/mod.rs`:
  - Extracted shared `CheckCtx` + `run_check_and_self_fix` used by both `run_prepared` and `resume_once` with wall-clock timing (`wall_ms`), strict `read_events_strict` / `append_resume` / `refresh_artifacts_for_run` error propagation (keeping temp resume files on failure).
  - Replaced blanket `CARGO_*` inheritance in `codex_or_muse_env_allowed` with explicit non-secret build vars plus generic secret denylist (`CARGO_REGISTRY_TOKEN`, `CARGO_REGISTRIES_*`, `GITHUB_TOKEN`, `*_SECRET`, `*_PASSWORD`, `*_CREDENTIAL`).

### 5. Board Containment, Bounds, `--wait --json` & Arena/MCP (`F07-15`, `F07-16`, `F07-17`, `F07-18`, `F07-19`, `F07-20`)
- `crates/c3/src/work/board.rs` & `crates/c3/src/work/mod.rs`:
  - Implemented `open_contained_board_dir` + `acquire_board_lock` using `contain::Root` from `repo_root` (or non-link external `collab_root`) and `contain::publish`; called `append_board_context` in `run()` after `state_dir::begin_run` (preserving `F57-6` task-dir link errors and guard ordering) and in `run_prepared()`.
  - Added `MAX_BOARD_FILE_BYTES`, `MAX_RENDERED_BOARD_CHARS`, `sanitize_loaded_board` on load, and `redact` validation on `validate_pointer` and `resolved_by`.
- `crates/c3/src/work/detach.rs`: Suppressed the waiting banner on stdout when `o.json == true`.
- `crates/c3/src/mcp/mod.rs`: Permitted `odc: "none"` clearing sentinel in `c3_findings_status` + unit test.
- `crates/c3/src/work/engines.rs` & `crates/c3/src/work/arena.rs`: Added `WorkerEngine::launch_requirement` (`"none"`, `"unrestricted"` for `Muse`, `"isolate_or_unrestricted"` for sandboxless engines) and removed duplicate `machine_health_consults` extension in `passive_out_providers`.
- `crates/c3-cli/tests/work_isolate.rs`: Added `rc1_apply_revert_crash_recovery_and_discard_guards`, `rc2_trusted_metadata_worktree_substitution_and_rescan_guards`, `rc3_resume_self_fix_and_wait_json_clean_stdout`, `rc4_genuine_disjoint_sibling_and_cross_task_run_id_ledger_isolation`, and strengthened Case 3 of `tamper_guard_catches_gitignored_git_hooks_and_forged_sibling_ledger`.

## Verification Results (Post-Final-Edit on `ca25b92`)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -j 2 -- -D warnings`: **PASS** (0 warnings)
- `cargo test -p c3-core -j 2`: **PASS** (291 unit + 8 + 27 + 9 = **335 passed; 0 failed**)
- `cargo test -p c3 --lib -j 2 -- --test-threads=1`: **PASS** (**1157 passed; 0 failed**)
- `cargo test -p c3-cli --bin c3 --test work --test work_isolate --test mcp_integration --test child_guard --test branches --test finish -j 2 -- --test-threads=1`:
  - bin `c3`: **2 passed; 0 failed**
  - `tests/branches.rs`: **18 passed; 0 failed**
  - `tests/child_guard.rs`: **14 passed; 0 failed**
  - `tests/finish.rs`: **28 passed; 0 failed**
  - `tests/mcp_integration.rs`: **5 passed; 0 failed**
  - `tests/work.rs`: **32 passed; 0 failed**
  - `tests/work_isolate.rs`: **19 passed; 0 failed**
- `cargo build -p c3-cli --bin c3 -j 2`: **PASS**

Total verified passing across workspace suites above: **1610 passed; 0 failed; 0 ignored**.
