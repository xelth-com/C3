# Handoff 08 - Codex: acceptance-astra-2

Date: 2026-12-15 22:05 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 35 for -Provider openai (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 97631598-40d2-4898-9ae3-0fd59d19a867.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-44e73fe16d1d4aeca88a83d72c0442f5.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-57b42cb0a0fd4ca89950b43ff37fee9b` of revision a4ef56da39caa314dbe46b1ab6e456d8737d34d9 (--rev a4ef56da39caa314dbe46b1ab6e456d8737d34d9; removed after the run).
Parent thread: (none - new thread). Result thread: `01a27b82-97a2-7763-90ae-a8b685563a74` (source: events).
Brief: `.collab/release-0.2.21/handoffs/07-claude-acceptance-delta-2.md` (sha256 e2416248c8f0). Reviewed: a4ef56d, base a4ef56da39caa314dbe46b1ab6e456d8737d34d9, tree sha256 7c0ae60a435e, 0 changed files. Live HEAD at launch: a4ef56da39caa314dbe46b1ab6e456d8737d34d9.
Bridge outcome: usable reply. Wall time: 220.7 s. Tokens: in 763219 (cached 700899), out 7135, reasoning 680.
Quota (rollout): 5h 18% until 23:15; wk 53% until Dec 19; this run 763219 input tokens (700899 cached) in 21 calls, max 62260 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s. Range: `e9dfb3a..a4ef56da39caa314dbe46b1ab6e456d8737d34d9` - the range changes 15 files, 1300 lines (1260 insertions, 40 deletions).
Verdict: ACCEPT - The major isolation disclosure defect is fixed, and the remaining recovery-accounting edge cases and acknowledged reviewer-warning debt are nonblocking for 0.2.21. Findings: 0 blocker, 0 major, 4 minor, 1 note (F08-1..F08-5, tracked in `findings.json`). Structured reply: `handoffs/08-codex-acceptance-astra-2.reply.json`.
Raw event stream: `handoffs/08-codex-acceptance-astra-2.events.jsonl`.
Verbatim reply follows.

---

## ACCEPT — C3 0.2.21 at a4ef56da

I reviewed all nine requested changed paths, covering 106 insertions and 40 deletions, and traced the affected code into record persistence, reconciliation, scoring and reviewer selection. The scoped `git diff --check` passed.

### 1. Disposition of F06-1 through F06-9

| Finding | Result | Assessment |
|---|---|---|
| F06-1 | **Fixed** | The shipped instructions explain detection after a direct write, the limits of recovery and the need to preserve valuable changes. The integration test confirms the direct overwrite survives refusal followed by discard. |
| F06-2 | **Fixed for intact records** | A zero-exit check stopped solely by tampering is excluded after operator attribution. A nonzero check and timeout remain chargeable. The expanded fixture expects eight discards and two evaluated failures. Missing-record recovery still loses the distinction, as detailed in finding #1. |
| F06-3 | **Substantially fixed** | Ledger-only reconstruction restores `died`, trusted tampering, the check gate result and arena task kind. The integration test asserts the reconstructed death. Findings #1–#3 describe remaining recovery inconsistencies. |
| F06-4 | **Fixed** | Recovery advice directs operators to the retained worktree and describes `patch.diff` as a redacted review artifact. The mixed-binary patch limitation is disclosed. |
| F06-5 | **Fixed** | The changelog correctly distinguishes raw totals from evaluation and acknowledges independent failures. |
| F06-6 | **Fixed** | Initial and resumed completion share `print_tampered`. Foreground and alarm resumes both use `resume_once`. The alarm assertion has a small synchronization risk described in finding #5. |
| F06-7 | **Open, accepted debt** | The native Claude warning remains absent for an actual `agy` coordinator. The lab rule normally excludes that reviewer, although explicit selection and the all-own-lab fallback remain possible. |
| F06-8 | **Fixed** | The skill names Antigravity transcript-based lab selection and the host fallback. The two changed skill documents remain below 24,000 bytes with CRLF endings. |
| F06-9 | **Fixed** | The README correctly distinguishes a CLI patch-file instruction from HTTP pack delivery. |

### 2. Did the fixes introduce regressions?

The principal interaction is between F06-2 and F06-3. Restoring `check_failed` without restoring the actual command result makes an otherwise successful check chargeable again after loss of `run.json`. Restoring tampering also gives an old reconstructed run a fresh escalation window. Both affect recommendations in exceptional recovery scenarios. Neither changes the apply refusal or permits automatic landing of tampered work.

### 3. Release decision

**No release blockers.** The operator-facing isolation promise that caused the previous HOLD is corrected. I recommend accepting this delta and recording the remaining minor issues. Keep the existing tag gate on CI for this exact revision.

The Windows results in the brief are coordinator-reported. I did not execute Rust tests or inspect live CI. I excluded the detached consultation log, sessions archive, full structured reply and unrelated source from detailed review.

## Requested checks

- **RC1** — Repository root, workspace-write, 15 minutes. Extend the isolated check fixture with an operator edit during a zero-exit check, remove its public record, then discard by ID as operator and inspect `--arena --json`. Require zero evaluated failures. Repeat with exit 1 and require one. This settles finding #1.
- **RC2** — Repository root, workspace-write, 15 minutes. Run the interrupted-launch reconciliation fixture with `--task-kind feature`, once retaining the public record and once removing it. After operator discard, require `--arena --task-kind feature --json` to report one evaluated death in both cases. This settles finding #2.
- **RC3** — Repository root, workspace-write, 10 minutes. Reconstruct a trusted tampered run completed 31 days earlier, discard as `superseded`, and inspect arena and recommendation JSON. Require the historical flag to survive without a fresh tamper escalation. This settles finding #3.

---

### Findings

- **F08-1** [minor] `crates/c3/src/work/arena.rs:184`, `crates/c3/src/work/isolate.rs:638`, `crates/c3/src/work/isolate.rs:6330`, `crates/c3/src/work/isolate.rs:6369`, `crates/c3/src/work/mod.rs:2037`, `crates/c3/src/work/mod.rs:4266`, `crates/c3/src/work/mod.rs:5589` - Ledger-only reconstruction restores the failed check gate without the command exit evidence needed to exclude an operator-caused tamper failure. The recovered run can count against the worker even though the same intact run would be excluded. Trigger: An isolated check exits zero, an operator edit causes the subsequent snapshot to mark the check failed, run.json disappears, and the operator discards the run by ID with reason operator. Evidence: read-code: Tamper detection forces passed=false and stop_reason=tampered while retaining the command exit code in CheckRecord.; read-code: The trusted verification record receives the final passed boolean. It has no corresponding command exit code or check stop reason.; read-code: Reconstruction restores check_failed and arena.check_passed=false but leaves the missing CheckRecord absent.; read-code: The new exclusion requires rec.check with exit_code Some(0). Without it, the restored failed status and arena boolean establish an evaluated failure. Verify: Run RC1 and compare the intact and reconstructed versions of both the zero-exit and nonzero-exit fixtures. Remedy: Persist the independently observed check command outcome and enough attribution information in the trusted row, then restore that evidence during reconstruction. Preserve conservative handling of older rows with unknown results.
- **F08-2** [minor] `crates/c3/src/work/isolate.rs:6366`, `crates/c3/src/work/isolate.rs:6386`, `crates/c3/src/work/isolate.rs:6624`, `crates/c3/src/work/isolate/reconcile.rs:334`, `crates/c3/src/work/arena.rs:290`, `crates/c3/src/work/mod.rs:1594` - A reconciled death with its original published run.json still present can disappear from task-kind statistics. The task-kind repair only runs during trusted-only reconstruction. Trigger: A worker launched with a nonempty task kind is interrupted before normal arena population. Reconciliation marks its existing public record died, followed by an operator discard. Evidence: read-code: The initial published record already carries the task kind, generation and isolation metadata.; read-code: The reconciliation sync sets died and the end timestamp without creating an arena record.; read-code: Only the missing-record branch fills the arena task kind. The ordinary discard branch creates a default arena with an empty task kind.; read-code: Task-kind filtering reads arena.task_kind exclusively and skips a record whose value does not match the filter. Verify: Run RC2 and compare the filtered arena totals for otherwise identical reconciled runs. Remedy: Initialize an absent or empty arena task kind from rec.task_kind in mark_arena_discarded and populate the top-level task kind from the trusted row when synthesizing a record.
- **F08-3** [minor] `crates/c3/src/work/isolate.rs:6336`, `crates/c3/src/work/isolate.rs:6351`, `crates/c3/src/work/arena.rs:151`, `crates/c3/src/work/arena.rs:181`, `crates/c3/src/work/arena.rs:1010` - Restoring trusted tampering while assigning the reconstruction time as the run's end can restart the 30-day tamper escalation window for a historical run. Trigger: A tampered isolated run remains pending for more than 30 days after completion, loses its public record, and is subsequently discarded by ID with a non-operator reason. Evidence: read-code: An active isolated row is retained. The reconstruction copies its tamper flag and original start but supplies the current time for a missing end.; read-code: The tamper window prefers ended over started and a recent tamper triggers escalation.; read-code: The existing regression fixture explicitly expects a 31-day-old tampered run to avoid escalation. Verify: Run RC3 with equivalent intact and reconstructed records and compare the resulting tamper counts and candidate decisions. Remedy: Persist the original terminal timestamp in the trusted ledger and restore it during synthesis. For legacy rows, distinguish an unknown completion time from the discard timestamp and define an explicit fallback for scoring.
- **F08-4** [minor] `crates/c3-core/src/host.rs:910`, `crates/c3-core/src/host.rs:2359`, `crates/c3/src/consult/orchestrate/mod.rs:143`, `crates/c3/src/panel/plan.rs:365`, `crates/c3/src/panel/run.rs:761` - The acknowledged F06-7 warning gap remains. An Antigravity coordinator can receive a native Claude reviewer of its own model without the specific own-model warning, including through the lab fallback. Trigger: Transcript resolution produces an agy coordinator running Claude and a matching native Claude subscription reviewer is explicitly seated or retained because the lab exclusion would leave no candidate. Evidence: read-code: Transcript-derived identities are resolved with engine agy.; read-code: The native Claude warning rejects the agy engine, while its test substitutes claude and the anthropic provider before asserting the warning.; read-code: The lab rule keeps candidates when exclusion would leave none, and the panel uses the affected warning function. Verify: Exercise coordinator_reviewer_warning_auth with the unmodified transcript-derived identity and a matching native subscription model, then cover the all-own-lab fallback. Remedy: Track F06-7 as deferred debt and add a real agy identity regression test when implementing unambiguous cross-engine Claude matching or documenting the warning limitation.
- **F08-5** [note] `crates/c3-cli/tests/work_isolate.rs:3482`, `crates/c3-cli/tests/work_isolate.rs:3500`, `crates/c3/src/work/mod.rs:4311`, `crates/c3/src/work/mod.rs:4349`, `crates/c3/src/work/detach.rs:465` - The new resumed-alarm log assertion can race with the final recovery message because --wait observes terminal record publication before the alarm prints that message. Trigger: The detached alarm publishes its final record and is delayed before print_tampered while the waiting process returns and the test immediately reads .log. Evidence: read-code: The resumed record is persisted before capture cleanup, the run line and the tamper advice.; read-code: The wait loop exits when no selected record has pending status. It does not await completion of final logging.; read-code: The test reads the log once immediately after --wait and asserts that this snapshot contains the advice.; inferred: The scheduling window permits a false-negative assertion even when the resumed worker eventually prints the expected advice. Verify: Run the resumed-alarm test with a temporary synchronization delay between final record publication and print_tampered and observe whether the immediate assertion fails. Remedy: Poll the log for the expected advice with a short bounded timeout, retaining the final log contents in the failure message.

### Prior findings

_(none)_

## Verdict: ACCEPT

The major isolation disclosure defect is fixed, and the remaining recovery-accounting edge cases and acknowledged reviewer-warning debt are nonblocking for 0.2.21.

### Blockers

_(none)_

### Unproven scenarios

- The complete Linux and Windows CI matrix for a4ef56da39caa314dbe46b1ab6e456d8737d34d9. The reported Windows results were not independently executed.
- End-to-end operator edits during successful and unsuccessful checks, including ledger-only reconstruction and actual recommendation output.
- Task-kind attribution for reconciled deaths with and without a surviving public record, and the historical tamper window after reconstruction.
- Detached alarm log timing under load and a real foreground resumed tamper.
- Live Antigravity transcript resolution and native Claude warning behavior under explicit selection and lab fallback.
- No Rust build or test suite was run in this read-only worktree. The detached consultation log, sessions archive, full structured reply, unrelated source and earlier worker waves were outside detailed review.

### First-run checklist (observable)

- [ ] Verify that CI identifies revision a4ef56da39caa314dbe46b1ab6e456d8737d34d9 and that every required Linux and Windows job completes successfully without timeout or skipped required suites.
- [ ] Observe the direct-write fixture reporting tampered=true and app.txt among the affected paths. Require nonzero worker and apply exits, successful discard, and the direct overwrite still present afterward.
- [ ] Observe both initial and resumed tamper diagnostics naming the run and changed paths, blocking apply, warning that C3 does not restore the files, and giving both tampered and operator discard instructions.
- [ ] Observe the arena regression fixture reporting eight discarded runs, two evaluated failures and zero attributed tamper events. Verify that only the timeout and nonzero check are charged and that the expected worker remains selected.
- [ ] Observe the missing-record reconciliation fixture reporting died, followed by discarded and cleanup_complete=true in the ledger, a reconstructed public status of died, and removal of the retained worktree.
- [ ] For a mixed text and binary recovery run, verify that --status identifies the retained worktree and that the intended files can be recovered and checked before discard.
- [ ] For Antigravity with a recognized Claude transcript and an alternative lab available, observe the inferred model and the coordinator-lab exclusion in the dry-run output. Do not rely on the outstanding native Claude own-model warning.
