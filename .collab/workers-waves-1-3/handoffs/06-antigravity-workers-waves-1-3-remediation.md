# Remediation Review Brief: Workers Waves 1a–3 (`7babc83..0334d05`)

Follow-up acceptance review of the remediation commit `0334d05` on branch `feat/workers-wave1a` against:
- Full implementation range: `e3f652d..0334d05`
- Remediation delta since panel round 1: `7babc83..0334d05`
- Previous panel task ledger: `.collab/workers-waves-1-3/findings.json` (42 findings total: 40 `verified`, 2 `wontfix` minors, 0 open).

---

## 1. Summary of Remediations (Verified Blockers, Majors, and Co-located Minors/Notes)

### A. Credentials & Child Check Environment
- **ZCode plaintext credential leak (`F02-2`, `F03-5`, `F04-3`):**
  - Made `TempZcodeProviderConfig`, `TempZcodeProviderConfig::create`, and `TempZcodeProviderConfig::path` `pub(crate)` in `crates/c3/src/engines/zcode.rs`.
  - Replaced `<rec_dir>/.zcode-personal.json` in `crates/c3/src/work/mod.rs` with `TempZcodeProviderConfig::create(...)` under the private `<codex home>/c3/zcode-prov` folder; `PreparedRuntime { launcher, argv, extra_env, _zcode_guard }` holds the RAII `Drop` guard across `run_turn_as` in `run_prepared`, `ResumeEnv`, and `run_check_and_self_fix`.
- **`--check` command child environment (`F02-4`):**
  - `run_check_cmd` in `crates/c3/src/work/mod.rs` now uses `env_clear()` + explicit non-secret allow-list + `C3_CHILD=1`, `C3_CHILD_ROLE=worker`, `GIT_OPTIONAL_LOCKS=0` (foreign vendor API keys stripped).

### B. Transactional Worktree Isolation, Tamper Guard & Permissions (`crates/c3/src/work/isolate.rs`, `record.rs`, `detach.rs`, `mod.rs`)
- **Worktree path ownership & cleanup (`F02-1`):**
  - Added `validate_worker_worktree_shape`, `validate_worker_worktree_dir_for_repo`, and `safely_cleanup_verified_worktree`: enforces `c3-work-wt-<32hex>` filename under canonical OS temp dir, non-symlink/reparse-point directory, `.git` `gitdir:` pointing inside `<repo_common_dir>/worktrees/<name>`, and propagates cleanup errors. Refused in both `revert_run` and `discard_run` without touching unrelated directories.
- **Worker output binding, scope enforcement & check gate (`F02-5`, `F03-4`):**
  - `apply_run` refuses if `!rec.scope_violations.is_empty()` or `rec.check.as_ref().is_some_and(|c| !c.passed)`.
  - `apply_run` re-computes retained worktree changes/hashes right before Phase 1 and binds them against `rec.files_changed` and `rec.worker_end_hashes` (rejecting post-check/worker drift in the retained worktree), plus re-checks `scope_violations` against `rec.scope`.
- **Two-phase Apply Journal crash recovery & rollback (`F02-6`, `F03-2`, `F04-2`):**
  - Added `intended_post_hash` and `backup_sha256` on `ApplyEntry`.
  - `apply_run` handles pre-existing `"applying"` journals safely, verifies backups before mutating live checkout, performs Phase 3 TOC/TOU `pre_live_hash` checks + atomic writes with error-propagating in-memory rollback, appends to private `work-ledger`, and only then writes `"applied"`.
  - Added `isolate::has_interrupted_apply_journal` + updated `pick_run_matching` / `run_isolation_tx` in `work/mod.rs` so `c3 work --revert` (with or without `--id`) discovers and recovers interrupted `"applying"` runs cleanly; `discard_run` refuses while `journal.state == "applying"`.
- **Preflighted & atomic Revert (`F02-7`):**
  - `revert_run` preflights journal identity (`version == 1`, `run_id`), opens `contain::Root` handles upfront, reads & SHA-256 verifies all backups (`backup_sha256`), validates live hashes (supporting both `applied` and `applying` crash recovery), snapshots live rollback bytes/modes in memory, and rolls back on write error.
- **Cross-task repo locking (`F02-8`):**
  - Added `repo_mutation_lock` (`<codex home>/c3/work-ledger/<repo_key>.lock`) acquired in both `apply_run` and `revert_run`, alongside task `admission_lock` and `ensure_no_conflicting_live_runs_for_mutation`.
- **Fail-closed tamper snapshots (`F02-9`, `F03-1`, `F04-1`):**
  - Added `WorkerLiveSnapshot` + `capture_live_snapshot`: captures `revision_info_with_ignored` (including `.gitignore`d files) AND `fingerprint_git_admin` (`.git/{config,HEAD,packed-refs}` plus `hooks/`, `info/`, `refs/`).
  - `detect_live_tamper` checks both `git_admin` diffs and tree diffs cleanly across `run_prepared`, every `--max-self-fix` iteration, and `resume_once`.
- **Trusted sibling attribution (`F02-10`, `F04-9`):**
  - Added private `<codex home>/c3/work-ledger/<repo_key>.json` written by `append_trusted_apply`.
  - Hardened `filter_sibling_applied_paths`: requires valid RFC3339 timestamps, non-empty matching post-apply hashes, BOTH private `work-ledger` record AND matching `journal.json`, and returns hits when `hash_of` fails rather than dropping unhashed paths.
- **Case-insensitive `--scope` normalization (`F02-14`, `F03-9`, `F04-5`):**
  - `normalize_scope_pattern` case-folds with `.to_ascii_lowercase()`, covered by unit test `Src/a/**` vs `src/a/**`.
- **File permission preservation (`F02-17`):**
  - Added `pre_mode`, `post_mode`, `read_unix_mode`, `mode_to_cap_perm`, and `publish_under_root_with_mode` so Unix executable bits survive overlay seeding, `--apply`, and `--revert`.

### C. Worker Record Lifecycle, Resume & Status Exit Semantics
- **Deferred terminal record until checks complete (`F02-3`):**
  - Keeps `rec.status = "running"` and `rec.ended = None` on disk across `--check` and `--max-self-fix` loops; harvests `board` only when `!rec.tampered && status != "quota"`, then persists final `run.json` under `admission_lock`.
- **Placeholder `RunRecord` metadata (`F02-13`):**
  - Initial claimed placeholder in `work::run()` now persists `isolated`, `scope`, `check_cmd`, `max_self_fix`, and `task_kind` immediately under `admission_lock` so detached parallel admission checks never see empty `scope`.
- **Resume post-check + tamper + arena (`F02-15`):**
  - `resume_once` now executes `run_check_and_self_fix`, re-runs `detect_live_tamper`, and calls `populate_arena_record`.
- **Fail exit codes on tamper / scope violations (`F02-16`):**
  - `detach::exit_of` returns `1` when any run has `status != "done" || tampered || !scope_violations.is_empty()`, and `work::scope_exit` returns `1` when `rec.tampered`.
- **`c3 finish` unrelated-task survival (`F02-20`, `F03-6`):**
  - `record_finish_survival` now acquires `admission_lock` and skips runs with `in_commit == 0` instead of setting `survival_ratio = 0.0` for unrelated tasks.

### D. Cross-Lab Pointer Board (`crates/c3/src/work/board.rs`)
- **Delimiters, bounds & anchor grammar (`F02-11`, `F03-3`, `F04-4`):**
  - Added `MAX_POINTERS_PER_MESSAGE = 8`, `MAX_POINTER_CHARS = 180`, `MAX_LABEL_CHARS = 64`.
  - Strict `#L<digits>(-L?<digits>)?` / `:<digits>(-<digits>)?` anchor grammar; rejects control chars and `<`/`>`.
  - Sanitizes `author`, `to`, `provider`, `engine`, `reply_to`, and escapes `<` / `>` (`&lt;` / `&gt;`) on both ingest and `render_untrusted_board_block`.
  - `harvest_worker_directives` deduplicates and caps harvested pointers at `MAX_POINTERS_PER_MESSAGE`.
- **Containment against symlinks & junctions (`F02-12`):**
  - `ensure_board_paths_not_linked` checks `<collab>/<task>/board/{board.json,.board.lock}` via `worktree::is_link` and fails closed on non-`NotFound` `symlink_metadata` errors; `validate_pointer` checks every path component under `repo_root` via `is_link` fail-closed.
- **Round-cap message (`F04-6`):**
  - Updated error text in `post_message` to point to `--board-max-rounds (up to 12)` or starting a new task.

### E. Passive Arena, Recommendations, Findings & Docs
- **Rework math & terminal failure coverage (`F02-18`, `F03-7`):**
  - `KindAccum` tracks deduplicated per-run `rework_runs` (`reverted`, `discarded`, `check_failed`, `died`, `timeout`, `exhausted`, `artifact_error`), counts `"check_failed"` as evaluated, and clamps `effective_rework_rate <= 1.0`.
- **Tamper window & strict worker role filter (`F02-19`, `F03-10`):**
  - `recommend_worker` filters strictly with `e.roles.iter().any(|r| r == "worker")` (matching `select_worker`) and populates `CandidateScore::requires_isolate`.
  - Added 30-day decay window (`is_within_tamper_window`) and `discard_reason == "operator"` exclusion on tamper escalation; preserves fallback to strongest non-tampered healthy worker.
- **Zero-subprocess `--arena` / `--recommend` (`F02-21`):**
  - `run_arena_or_recommend` now discovers `repo_root` via pure-FS `discover_repo_root_fs` without spawning `git`.
- **Findings cycle prevention & clearing (`F02-22`, `F04-8`):**
  - Added `resolve_same_as_no_cycle` in `crates/c3/src/findings_tool/mod.rs` and `--same-as none` / `--odc none` clearing support.
- **Docs (`F02-23`):**
  - Updated `docs/work-mode.md` lines 314–322 to document `--isolate` tamper coverage limits and accurate `muse` (`--unrestricted`) vs 7 sandboxless engines (`--isolate` or `--unrestricted`).
- **Remaining `wontfix` minors (`F03-8`, `F04-7`):**
  - `F03-8`: `serde` `Option<String>` with `#[serde(default)]` already accepts `null`; non-string `same_as`/`odc` values are invalid schema.
  - `F04-7`: Deterministic name-based cost tiering with `Economy` default is kept for Wave 3 until roster schema gains an explicit `tier` field.

---

## 2. Verification Results (All Run After Final Code Edit)

1. `cargo fmt --all -- --check` — **PASS** (exit 0)
2. `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -j 2 -- -D warnings` — **PASS** (exit 0, 0 warnings)
3. `cargo test -p c3-core -j 2` — **PASS** (`291 + 8 + 27 + 9 = 335` passed, `0` failed)
4. `cargo test -p c3 --lib -j 2 -- --test-threads=1` — **PASS** (`1155` passed, `0` failed, including new `board`, `arena`, `isolate`, and `findings_tool` unit tests)
5. `cargo test -p c3-cli --bin c3 --test work --test work_isolate --test mcp_integration --test child_guard --test branches --test finish -j 2 -- --test-threads=1` — **PASS**:
   - `c3` bin: `2 passed; 0 failed`
   - `branches`: `18 passed; 0 failed`
   - `child_guard`: `14 passed; 0 failed`
   - `finish`: `28 passed; 0 failed`
   - `mcp_integration`: `5 passed; 0 failed`
   - `work`: `32 passed; 0 failed`
   - `work_isolate`: `15 passed; 0 failed` (including 5 new end-to-end remediation regression tests: `zcode_private_provider_config_and_check_cmd_scrubbed_env`, `tamper_guard_catches_gitignored_git_hooks_and_forged_sibling_ledger`, `unsafe_worktree_path_refused_and_sentinel_intact`, `transaction_guards_drift_scope_applying_recovery_and_corrupt_backup`, `unrelated_finish_leaves_other_task_survival_none`)
