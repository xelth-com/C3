# Handoff 29 - Gemini (agy): acceptance-r12-gemini

Date: 2026-12-15 15:39 local. Author: Gemini (agy) (model gemini-4-neon-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-neon-high [agy] (provider from roster, model from roster; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (20 models).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: 66ac1415-1a2d-4175-8c20-9125ec294954.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-neon-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-7957cd521e57420b99529be273b4af96` of revision 83121d7c5b016e272ababac0a16dcfd4baa27e03 (--rev 83121d7c5b016e272ababac0a16dcfd4baa27e03; removed after the run).
Parent thread: (none - new thread; no thread of lineage gemini :: gemini-4-neon-high in this task's ledger; other lineage(s): openai :: gpt-6.3-astra, anthropic-agy :: claude-opus-5-5-high [agy], minimax :: MiniMax-M4 [mcode]). Result thread: `82b9ef7b-f2fa-4ddd-a0f9-bb9df5376e1b` (source: events).
Brief: `.collab/workers-waves-1-3/handoffs/28-claude-workers-waves-1-3-remediation-r11.md` (sha256 c5f9582078ad). Reviewed: 83121d7, base 83121d7c5b016e272ababac0a16dcfd4baa27e03, tree sha256 9ccb326ebed2, 0 changed files. Live HEAD at launch: 83121d7c5b016e272ababac0a16dcfd4baa27e03.
Bridge outcome: usable reply. Wall time: 429.8 s. Tokens: in 584827 (cached 2673872), out 50410, reasoning 40587.
Engine turns: 1.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s. Range: `c774ba1..83121d7` - the range changes 21 files, 5160 lines (4405 insertions, 755 deletions).
Verdict: ACCEPT - All 13 remediated Round-11 findings (F27-1..F27-5, F27-7..F27-14) are verified with effective regression tests, the F27-6 legacy-only POSIX boundary is acceptable as documented, docs/work-mode.md matches the code, and only minor non-blocking follow-ups were found. Findings: 0 blocker, 0 major, 2 minor, 1 note (F29-1..F29-3, tracked in `findings.json`). Structured reply: `handoffs/29-agy-acceptance-r12-gemini.reply.json`.
Raw event stream: `handoffs/29-agy-acceptance-r12-gemini.events.jsonl`.
Verbatim reply follows.

---

### 1. Verification of `F27-1`..`F27-14`

Reviewed patch `c774ba1..83121d7` (4,829 diff lines) and the current source at `83121d7c`.

| ID | Verdict | Code read | Named test would fail without fix? |
|---|---|---|---|
| **F27-1** | **verified** | `isolate.rs:2016,2025,3763-3786,3898-4027`; `branches.rs:963` (deleted pathname helpers); `work/mod.rs:1198-1208`. `admin` `Root` stays open beside worktree; `clear_worker_keep` verifies `admin` identity and unlinks via `admin.dir()`, never re-reading `.git`. | **Yes** (`f25_5_*` in `tests_r10.rs:153-214`): redirected `.git` points at `other_admin/c3-work-keep`, which old `clear_worker_keep(wtr.path())` would delete. |
| **F27-2** | **verified** | `reconcile.rs:282-315,458-495`; `cli/work.rs:110-113`; `c3-cli/src/main.rs:370-381`; `work/mod.rs:3127-3129,4913`. `why_absence_is_unproven` uses ledger-only `known_owners`; `--confirm-no-worker` bypasses only unproven absence (not live coordinator/child/matches) and is absent from MCP. | **Yes** (`f27_2_*` in `tests_r11.rs:64-134`, `r11_an_unrecognizable_worker_*` in `work_isolate.rs`): non-Linux reconcile would close a live silent worker or accept a public PID. |
| **F27-3** | **verified** | `reconcile.rs:48-57` (`live_coordinator` covers `live_owner` plus `quota`/`waiting_quota` sleeper); `isolate.rs:6358-6364` checks it immediately after locks before both discard branches. | **Yes** (`f27_3_*` in `tests_r11.rs:137-174`, `r11_a_discard_believes_the_ledger_*`): forged `run.json` would allow discarding a live coordinator/alarm. |
| **F27-4** | **verified** | `backup.rs:18-126` (`require_private` checks `uid == geteuid()` and `mode & 0o777 == 0o700` on open handles); wired across `isolate.rs:2525,2719,2776,3135,3237,3346,3355,4600,4789,4868,5401,5448,5933-5936`. | **Yes** (`f27_4_*` in `tests_r11.rs:178-227`, `r11_an_apply_refuses_a_backup_*`): old `open_or_create_private_child` adopted `0o755` backup dirs. |
| **F27-5** | **verified** | `contain.rs:662-752,1122,1191`; `work/mod.rs:4677`. `Gone::IsAFailure` is default for `publish` and `publish_exchange_strict` (keeping displaced copy on failure); only `do_kick` calls `publish_consumable_marker`. | **Yes** (`contain::tests::f27_5_*`): old `verify_published_in` returned `Ok(())` on `Step::Missing`. |
| **F27-6** | **wontfix (agreed)** | `contain.rs:1731,2029-2035`; `docs/work-mode.md:333`. | None (documented boundary; see §2). |
| **F27-7** | **verified** | `runtime.rs:100-111,377-382,398-401`. `create_exclusive` and `remove_recorded_runtime` never remove or adopt unrecorded directories, empty or not. | **Yes** (`f25_7_*` in `tests_r10.rs:316-352`): asserts empty pre-existing `gen` and child dirs keep their identity and `runtime_cleanup_pending`. |
| **F27-8** | **verified** | `runtime.rs:225-263`; `work/mod.rs:1118-1143,1725,3896,5684`. All three spawn callbacks verify held `runtime_dirs`, prompt root, and `capture.root` against ledger + path, re-run `mimo::private_home_ready`, and re-verify staged prompt. | **Yes** (`f27_8_*` in `tests_r11.rs:230-266`, `r11_a_private_home_exchanged_*`): Unix swap during baseline check or pre-spawn would launch the worker without this check. |
| **F27-9** | **verified** | `work/mod.rs:4836-4854` (`pick_discardable` unions unfiltered `trusted_run_ids` and `scan_run_dirs_in` before `only_run_id`, propagating scan errors). | **Yes** (`r11_a_discard_prefix_*`): old fallback dropped public ambiguity error and selected the lone active row. |
| **F27-10** | **verified** | `attempt.rs:39-153`; `runtime.rs:266-354`; `work/mod.rs:1635,1747-1765,2698-2708,3864,4007-4045,5645,5770-5793`; `record.rs:538-542`. Captures live in private `run-rt/.../attempts/`; public `events.jsonl`/`.stderr` are copies; leftover captures are copied on failure/reconcile/discard. | **Yes** (`r11_the_public_event_stream_*`, `f27_10_*`): in-place write to public `events.jsonl` would forge `done` + `apply_eligible` without private captures. |
| **F27-11** | **verified** | `isolate.rs:671-675`; `events.rs:1-155`; `work/mod.rs:1752,2065,3788-3809,4033,4270,5786`. SHA-256 + `nlink==1` checked before resume spawn and before every append; two-digest bracket across publish; directives harvested from verified in-memory `events_text`. | **Yes** (`f27_11_*` in `tests_r11.rs:269-341`, `r11_an_edited_history_*`): old `append_resume(..., None, ...)` trusted edited public `events.jsonl`. |
| **F27-12** | **verified** | `isolate.rs:4733-4765` enforces whole-journal `all_cleared` or `all_of_the_plan` per phase. | **Yes** (`f27_12_*` in `tests_r11.rs:382-440`): tests all 6 mixed masks across 3 entries; old per-entry check accepted them for `reverting`/`reverted`. |
| **F27-13** | **verified** | `isolate.rs:668-670`; `reconcile.rs:319-331,394-405,506-521`. `public_sync_pending` persisted with `died`, retried idempotently by `--reconcile`, skipped if discarded. | **Yes** (`f27_13_*` in `tests_r11.rs:443-482`): retry previously failed with "nothing to reconcile" while `run.json` stayed `running`. |
| **F27-14** | **verified** | `work/mod.rs:3107-3132` counts `tx_modes` before `status`/`wait` dispatch and rejects standalone `--confirm-no-worker`. | **Yes** (`r11_status_and_wait_refuse_*`): all 14 combinations previously dispatched to `detach::query`. |

### 2. `F27-6` (`wontfix` boundary)

**I explicitly agree** with marking `F27-6` `wontfix` as a documented legacy-only POSIX boundary. This version never creates a second hard link in a delete stage (restoration uses a single atomic `rename_noreplace_in` at `isolate.rs:2616,2847`), Windows prevents the race via `_live_guard` without `FILE_SHARE_DELETE` (`contain.rs:2076-2095`), and POSIX data loss requires both an external removal during the `unlinkat` window and a process/machine kill before `recreate_from_open` finishes. Handoff 26's over-claim is corrected in `contain.rs:1731,2029-2035` and `docs/work-mode.md:333`.

### 3. Audit of Remediation Code

No merge blockers were introduced. Three small post-merge defects were found (detailed in `findings[]`):
1. **Minor (`isolate.rs:6388`)**: `discard_run` calls `keep_leftover_captures` before `verify_rec_matches_trusted`, `other_live_runs_in`, lifecycle/apply_state checks, and active `tx_plan` checks, so a refused `--discard` can write new capture copies into `rec_root` (even a conflicting one) before returning `Err`.
2. **Minor (`work/mod.rs:1747-1900`)**: On initial launch `!result.started` (e.g., `verify_runtime_before_spawn` refusal), `run_prepared` still calls `capture.finish()`, publishes an empty `events.jsonl` + digest, writes empty `.stderr`, and returns early without calling `remove_captures` (unlike `resume_once:3974` and `run_check_and_self_fix:5758`, which call `capture.discard()` immediately).
3. **Note (`work/mod.rs:3108-3132`)**: `--status`/`--wait` combined with read-only `--arena`/`--recommend` still silently runs `detach::query`.

### 4. `docs/work-mode.md` Accuracy

`docs/work-mode.md:62-69,118-125,325-334` accurately describes the implemented behavior, failure modes, platform boundaries (Windows ACLs, permissionless filesystems, POSIX rename/unlink and legacy `F27-6` limits), and the same-UID trust boundary. One minor nuance (already disclosed in Handoff 28): `.stderr` copy is written on the initial attempt, and for a live-checkout resumed run its private stderr is retired before the final `run.json` write.

### 5. Merge Triage, Verdict & Scope

- **Before merge (blockers):** None.
- **After merge (follow-up):** Finding #1 (minor), Finding #2 (minor), Finding #3 (note).
- **Verdict: `ACCEPT`.**
- **Not run / not read:** Read-only review; did not execute cargo build/clippy/tests (relying on Handoff 28's counts for coordinator re-run), did not inspect unchanged code outside touched paths, `mcp/mod.rs` body past line 120 (untouched by diff), or macOS-only paths.

---

### Findings

- **F29-1** [minor] `crates/c3/src/work/isolate.rs:6388` - discard_run copies leftover private attempt captures into the public record directory before validating record identity, live-run status, terminal lifecycle/apply_state, or active transaction plans, so a refused --discard can write files into rec_root before returning Err. Trigger: Invoke c3 work --task <t> --id <id> --discard --discard-reason operator on an isolated run that has leftover files in private attempts/ and fails a later guard (e.g., mismatched run.json generation, active applying tx_plan, or already applied/live state). Evidence: read-code: discard_run calls runtime::keep_leftover_captures at line 6388 before verify_rec_matches_trusted (line 6405), other_live_runs_in (line 6406), apply_state/lifecycle refusals (lines 6474-6491), and active tx_plan refusals (lines 6510-6532).; read-code: keep_public_copy creates new files in rec_root without overwriting existing entries, so refusal does not clobber existing files but still mutates rec_root (including a conflicting record directory whose run.json fails verify_rec_matches_trusted). Verify: In a unit test, place a leftover file in attempts/, set a mismatched generation in run.json (or active applying tx_plan), invoke discard_run expecting Err, and assert no capture file was copied into rec_root. Remedy: Move runtime::keep_leftover_captures to run only after all discard refusal checks pass, immediately before discard_trusted_only or before mark_trusted_run_cleanup_complete retires runtime storage.
- **F29-2** [minor] `crates/c3/src/work/mod.rs:1747`, `crates/c3/src/work/mod.rs:1857` - When an initial launch fails before the worker starts (!result.started, including verify_runtime_before_spawn refusals), run_prepared still calls capture.finish(), publishes an empty events.jsonl with a recorded digest, writes an empty .stderr, and returns early without calling remove_captures, unlike resume_once and run_check_and_self_fix. Trigger: Initial launch where before_spawn_init fails (e.g., exchanged runtime directory during baseline check) or the engine binary fails to spawn (!result.started) on an isolated run. Evidence: read-code: run_prepared runs capture.finish() (line 1747), events::append_attempt() (line 1752), and write_contained_file(".stderr") (line 1754) before checking if !result.started (line 1857), and the !result.started branch returns at line 1895 without calling remove_captures(&run_key, &deferred_temps).; read-code: Both resume_once (lines 3974-3985) and run_check_and_self_fix (lines 5758-5769) check !started immediately after run_turn_as_with_handles and call capture.discard() before capture.finish() or events::append_attempt(). Verify: After a failed initial spawn on an isolated run, inspect rec_dir/events.jsonl and run-rt/<key>-<gen>/attempts/ to confirm whether empty events.jsonl was published and empty .events-resume-0.jsonl/.stderr-resume-0 files were left behind. Remedy: Check if !result.started before capture.finish() and events::append_attempt() in run_prepared, call capture.discard() on that path, and avoid publishing an empty events.jsonl or leaving empty capture files in private storage for an unstarted worker.
- **F29-3** [note] `crates/c3/src/work/mod.rs:3108`, `crates/c3/src/work/mod.rs:3124` - --status or --wait combined with --arena or --recommend still dispatches silently to detach::query because tx_modes excludes o.arena and o.recommend. Trigger: Invoke c3 work --task <t> --status --arena or c3 work --task <t> --wait --recommend. Evidence: read-code: work::run checks (o.status || o.wait) && tx_modes > 0 where tx_modes covers apply/revert/discard/reconcile/resume/kick/board-*, then dispatches detach::query at line 3130 before checking o.arena || o.recommend at line 3136. Verify: Run c3 work --task t --status --arena and observe whether it exits 0 printing status instead of refusing the mode combination. Remedy: Include o.arena and o.recommend in the incompatibility check with o.status || o.wait so mutually exclusive read-only modes also fail explicitly.

### Prior findings

_(none)_

## Verdict: ACCEPT

All 13 remediated Round-11 findings (F27-1..F27-5, F27-7..F27-14) are verified with effective regression tests, the F27-6 legacy-only POSIX boundary is acceptable as documented, docs/work-mode.md matches the code, and only minor non-blocking follow-ups were found.

### Blockers

_(none)_

### Unproven scenarios

- Build, clippy, and test suites (WSL 177/1,203 and Windows 1,696) were not independently executed because this consultation is read-only.
- macOS (target_vendor = "apple") compilation and runtime behavior were neither compiled nor executed.
- Unix foreign-UID refusal in backup::require_private (m.uid() != geteuid()) has no automated test (requires a second UID).
- End-to-end self-fix pre-spawn runtime-root substitution (covered by unit test and shared helper, not an E2E fixture).
- Real process-kill interruptions (SIGKILL / power loss) at work-events-before-publish, work-reconcile-closed, and legacy F27-6 unlink boundaries (tested via race hooks and synthetic states).
- Real prior-binary legacy worker survival across upgrade on Windows without a public record.

### First-run checklist (observable)

- [ ] Confirm both run.json and the trusted ledger record the expected task, run_id, and generation; during launch observe launching then running with worker PID/start time, and no events.jsonl growth in rec_dir until the attempt finishes.
- [ ] After an attempt ends, verify events.jsonl and .stderr appear in rec_dir, trusted events_digests holds the single SHA-256 of events.jsonl, private attempts/ capture files are removed on success, and report.md/usage/directives reflect only verified worker output.
- [ ] On a resumed or self-fix run, confirm pre-spawn verification passes against the private runtime roots (mimo-home, vibe-out, mcode-cfg, prompts, attempts); on an edited or legacy digestless events.jsonl, confirm resume ends as artifact_error without spawning a worker.
- [ ] On an interrupted launch, confirm --reconcile refuses while any coordinator, recorded child, or detected worker exists; on non-Linux without identifying provenance, confirm refusal naming --confirm-no-worker until explicitly confirmed; if run.json fails to sync, confirm rerunning --reconcile prints the catch-up message and clears public_sync_pending.
- [ ] On Unix --apply and --revert, verify .apply-backup and .apply-backup/pre are 0700 owned by the current user (and permissive pre-existing dirs or permissionless filesystems refuse cleanly without modifying live files).
- [ ] On --discard, verify a live coordinator or sleeping quota alarm in the ledger refuses discard even if run.json is edited or missing, an ambiguous --id prefix refuses across all runs, and successful discard clears the keep marker through the verified admin handle and removes only the verified worktree and private runtime directory.
