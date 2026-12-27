# Handoff 06 - Mistral Vibe (vibe): delta-review-mistral

Date: 2026-12-16 11:57 local. Author: Mistral Vibe (vibe) (model mistral-large-4, effort high), vibe 3.2.3.
Reviewer: mistral :: mistral-large-4 [vibe] (provider from roster, model from roster; engine vibe (C:\users\dmytro\.local\bin\vibe.exe); provider fingerprint db3eb348e7b4; harness vibe 3.2.3).
Preflight: ok: signed in (~/.vibe/auth_mechanism.json) - Mistral Vibe plan.
Effort: high sent (requested high, mapping vibe-v1, by caps-v1: engine:vibe, any model; not confirmed by the provider). Consultation id: 0f28f106-710c-451b-b292-37a2c11a2333.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `vibe --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-d11e77c7fa8449b7b06ac904097b474b.txt --output streaming --approval-policy ask --enabled-tools read_file --model mistral-large-4 --thinking high` (prompt from a file: --prompt-file).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-bd312653193841a1b6a4ea7ad07639ab` of HEAD fe803b760877a071ad4547544775f30f3486e9a7 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage mistral :: mistral-large-4 in this task's ledger; other lineage(s): openai :: gpt-6.3-astra, gemini :: gemini-4-neon-high [agy]). Result thread: `d959cfc7-9953-fdf1-c5c3-f36eedfb48d0` (source: events).
Brief: `.collab/release-0.2.22/handoffs/04-claude-delta-1.md` (sha256 26ba25211fc8). Reviewed: fe803b7, base fe803b760877a071ad4547544775f30f3486e9a7, tree sha256 2d2aa6e5c1bb, 0 changed files.
Bridge outcome: usable reply. Wall time: 570.1 s. Tokens: in 3118373 (cached 2946048), out 30486, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All twelve fixed findings check out in the code except a minor F03-7 residual on the Antigravity transcript path; no new lock-out, double-check, or unearned-pass path beyond the brief's known list was found, so the delta is accepted with two minor findings and one note. Findings: 0 blocker, 0 major, 2 minor, 1 note (F06-1..F06-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-vibe-delta-review-mistral.reply.json`.
Raw event stream: `handoffs/06-vibe-delta-review-mistral.events.jsonl`.
Verbatim reply follows.

---

Read: the full patch (1657 lines), `crates/c3/src/work/isolate/own_changes.rs` whole (826 lines), the `apply_run` gate and worktree re-verification in `isolate.rs` (~5100-5480), `verify_rec_matches_trusted` (isolate.rs:5057), `update_trusted_run_verification` (isolate.rs:1590+), `discard_run` and `live_coordinator` (isolate.rs:6498+, reconcile.rs:46-68), `record.rs` (is_owner_alive/self_owner/is_pending), `liveness/proc.rs` (pid_alive), `host.rs` (tail scanners), `findings.json`, the design addendum.

**1. Is each fixed finding really fixed?**
- **F02-1 / F03-1: yes.** `holds_verified_output` compares set, content and mode against `verified_files`/`verified_fingerprints` before the check (`prepare_check`) and after it (`run_check_once.drift`); `settle` keeps a pass only when `drift.is_none()`, `hits.is_empty()` and `refused.is_none()`; `apply_run` re-verifies the worktree set and fingerprints against the ledger at apply time (isolate.rs:5344-5360). No residual path found.
- **F02-2: yes.** `confirmation_unfinished` is in the apply gate (isolate.rs:5165-5172) and `tampered_refusal` prints the finishing `--own-changes <code>` command when `!tamper_blocks`.
- **F02-3 / F03-4: yes.** `mirror_agrees` is gone; `unknown_to_ledger` is one-directional (run.json may lag), `mirror` backfills pending/`died` records, and the pending-live-owner guard refuses while the original coordinator still writes. `verify_rec_matches_trusted` never compared `tampered`.
- **F03-2: yes.** `settle` commits everything in one `edit_row` before `check.log`; an unwritable log only loses the log (eprintln + empty `log_path`).
- **F03-3: yes.** `reserve_check` writes `own_check` under repo+admission locks; a second confirmation and `--discard` (via `live_coordinator`) are refused while the holder lives.
- **F03-5: yes.** `tamper_sightings` is in `code_for`; `note_changes` is used at every sighting site (end-of-run, settle hits, interrupted takeover).
- **F02-4: yes.** `[1m]` stripped after lowercasing; the test's `Sonnet[1M]` case works.
- **F03-7: only half.** The Claude journal fails closed, but the Antigravity transcript still falls back to an older valid MODEL line (finding #1).
- **F03-8 / F03-9: yes**, texts in CHANGELOG/docs/hosts.md match the code I read.

**2. Can the reservation lock a run for good or run a check twice, in a case not listed?** No new case found. Dead holder + changed digest gives the permanent `<interrupted-check>` (brief item 2); dead holder + same digest is taken over; live holder refuses. Two concurrent confirmations serialize on the locks; the loser sees `own_check != mine` in `settle`. One unlisted window: on non-Windows the owner start time is blank, so `is_running` is pid-existence only and a reused pid holds the reservation until that process exits (finding #2). A hung check command with a live C3 likewise holds it; killing C3 opens the takeover path.

**3. Any way left to a recorded pass or an apply the verified files did not earn?** No. A pass is recorded only by `settle` with before/after drift checks, or by the run's own end path (unchanged); `apply_run` re-computes the worktree set and fingerprints against the ledger before writing anything. Made-and-taken-back edits during the check stay unseen (listed as known).

**4. Does the mirror write into run.json what the ledger does not say?** Only cosmetics: `rec.ended` is stamped with "now" during backfill, and a passed `CheckRecord` is fabricated with `exit_code Some(0)`, `duration_ms 0`, `log_path "check.log"` that the ledger never stored; a stale non-pending status is overwritten without backfilling `files_changed`/`error` (finding #3, note). Nothing is permitted on those words — `--apply` decides from the ledger.

## Requested checks
- **RC1** (workspace-write to `target/`, read-only on the repo): `cargo test -p c3-cli --test work_isolate own_changes` on Linux — observe the four new tests pass there, especially `own_changes_an_interrupted_check_is_taken_up_only_over_an_unchanged_checkout`, which exercises blank-start liveness (finding #2). Budget: one test run.
- **RC2** (workspace-write, test only): add a c3-core host unit test feeding `last_model_in_transcript_tail` a tail whose last `source: "MODEL"` line has `"model": 7` after a valid MODEL line; expect `None`. It currently returns the older model (finding #1).
- **RC3** (workspace-write, throwaway repo): on Linux run an isolated `--check` run, start `--apply --own-changes`, `kill -9` the c3, then occupy its pid with a sleeper and retry `--own-changes`; observe "its check runs already" while the reused pid lives (finding #2).

---

### Findings

- **F06-1** [minor] `crates/c3-core/src/host.rs:542`, `crates/c3-core/src/host.rs:552`, `crates/c3-core/src/host.rs:532` - F03-7 is fixed only for the Claude journal: `last_model_in_transcript_tail` keeps the validity filter inside `pick` (`.filter(|m| valid_host_model_id(m))`), so a latest `source: "MODEL"` line with a missing or invalid model makes `pick` return None and the reverse scan continues to an earlier valid MODEL line. The shared `last_model_in_tail` doc claims an invalid id ends the search, which only the journal pick satisfies. The Antigravity coordinator model can therefore be taken from an older turn, letting a reviewer senior to the wrong (recorded) model be seated on a weighty purpose. Trigger: An Antigravity transcript tail whose last MODEL line names no valid model id (e.g. `"model": 7` or `"a model; with words"`), preceded by a MODEL line with a valid older id; `antigravity_agent_model_from` returns the older id. Evidence: read-code: last_model_in_tail returns `valid_host_model_id(model).then(...)` only when pick yields Some; the transcript pick filters invalid models to None, so the loop continues past the latest MODEL line, while the journal pick returns Some(raw) and fails closed.; read-code: antigravity_agent_model_from feeds the transcript through last_model_in_transcript_tail, so the fallback reaches the coordinator model. Verify: RC2: a unit test with a valid older MODEL line plus a latest MODEL line with an invalid model must assert None; today it returns the older model. Remedy: Move the validity filter out of the transcript pick (return the raw model string and let `last_model_in_tail` fail closed), exactly as the journal pick now does.
- **F06-2** [minor] `crates/c3/src/liveness/proc.rs:150`, `crates/c3/src/liveness/proc.rs:9`, `crates/c3/src/work/isolate/own_changes.rs:55` - On non-Windows the process start time is left blank (proc.rs module doc), so `pid_alive(pid, "")` is a bare existence check and `OwnCheck::is_running()` is true for any process holding the pid. A confirming C3 killed during its check whose pid is then reused keeps the reservation "running": every further `--own-changes` and `--discard` is refused until the reusing process exits. Not permanent, but a lock-out window not in the brief's known list. Trigger: On Linux: c3 is `kill -9`ed while a confirmation's check runs; the pid is reused by an unrelated long-lived process; the operator retries `--apply --own-changes` and gets "its check runs already" although no check runs. Evidence: read-code: pid_alive returns true whenever the pid exists if start_time is empty (`!start_time.is_empty() && ...` guard skips the start-time comparison).; read-code: Module doc: off Windows liveness is a best-effort existence check and the start time is left blank.; read-code: OwnCheck::is_running delegates to is_owner_alive(owner_pid, owner_start), i.e. pid_alive; reserve_check refuses a second confirmation while it holds. Verify: RC3: reproduce the reused-pid refusal on Linux as described; a cheaper unit check is `pid_alive(reused_pid, "") == true`. Remedy: Record the real `/proc` start time on non-Windows (`same_start_time` already parses it) so pid reuse reads Gone, or list the reuse window explicitly as a known limitation in the brief/docs.
- **F06-3** [note] `crates/c3/src/work/isolate/own_changes.rs:369`, `crates/c3/src/work/isolate/own_changes.rs:386` - Answer to question 4 is "no" for anything that permits work, but `Locked::mirror` writes details the ledger does not store: when completing a lagging run.json it stamps `rec.ended` with the current time, and when the ledger says check passed but run.json lacks the check it fabricates a `CheckRecord` with `exit_code Some(0)`, `duration_ms 0` and `log_path "check.log"`. It also overwrites `rec.status` from a stale non-pending status (e.g. `artifact_error`) without backfilling `files_changed`/`error`. All permission-relevant fields (tampered, paths, own_changes, outcome, verified files) are copied from the ledger, and `--apply` re-decides from the ledger and re-verifies the worktree, so no unearned apply results. Trigger: C3 crashes between the ledger write and the run.json write at the end of a run (status still `running`/`died`/`artifact_error` in run.json, ledger `done` + check passed); the next confirmation's mirror fills run.json. Evidence: read-code: mirror sets rec.ended via `get_or_insert_with(iso_now)` and fabricates the CheckRecord with exit_code Some(0), log_path "check.log", duration default; the status backfill of files_changed/error only happens when the stale status is pending or "died".; read-code: The apply gate and the worktree set/fingerprint comparison read only the trusted row, so the cosmetic run.json fields grant nothing. Verify: Craft a row with outcome done + check_passed Some(true) and a run.json still `running` with no check block; run one confirmation and inspect the written run.json's check block and ended field. Remedy: Store the end time and check exit data in the ledger row, or mark the reconstructed CheckRecord as reconstructed; extend the backfill condition to any stale status so run.json never shows `done` with leftover error text.

### Prior findings

_(none)_

## Verdict: ACCEPT

All twelve fixed findings check out in the code except a minor F03-7 residual on the Antigravity transcript path; no new lock-out, double-check, or unearned-pass path beyond the brief's known list was found, so the delta is accepted with two minor findings and one note.

### Blockers

_(none)_

### Unproven scenarios

- live_digest hashes base_commit, content_sha256, git_admin and live_modes but not snap.tree.tree_sha256; I assumed tree_sha256 is redundant with those (revision.rs doc says it is the manifest of changed files), but did not read compare_tree_content to prove it.
- Whether run_check_cmd has a timeout is unknown; if a check command can hang forever, a live confirming C3 holds the reservation indefinitely and only killing it opens the dead-holder takeover.
- The four new work_isolate tests are reported passed on Windows; this read-only consultation did not execute them, on Linux or otherwise.
- Whether a stale non-pending run.json status (artifact_error/quota) behind a done ledger row is reachable via resume after artifact_error — the mirror's missing backfill in that branch (finding #3) is untested.

### First-run checklist (observable)

_(none)_
