# Handoff 09 - Codex: acceptance-2-openai

Date: 2026-12-16 12:27 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from roster, model from roster; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: dbb345f8-843c-4cb6-bf8f-60638bfc2f80.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-cedcc54b9b4f487da1870c159982896b.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a27e96-a6a7-7243-b7d5-403f39169429` (source: events).
Brief: `.collab/release-0.2.22/handoffs/07-claude-acceptance-2.md` (sha256 ab82cd4e0938). Reviewed: 383b56c, base 383b56cee21eb5673570daebb0c62cd8d37d5a38, tree sha256 ca916cea130a, 0 changed files.
Bridge outcome: usable reply. Wall time: 334.3 s. Tokens: in 1562946 (cached 1474481), out 7856, reasoning 1543.
Quota (rollout): 5h 8% until 17:22; wk 56% until Dec 19; this run 1562946 input tokens (1474481 cached) in 31 calls, max 88375 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A competing worker can prevent settlement of a completed failed check, and interrupted-check takeover can rely on a snapshot taken before the previous holder died. Findings: 0 blocker, 3 major, 1 minor, 0 note (F09-1..F09-4, tracked in `findings.json`). Structured reply: `handoffs/09-codex-acceptance-2-openai.reply.json`.
Raw event stream: `handoffs/09-codex-acceptance-2-openai.events.jsonl`.
Verbatim reply follows.

---

**HOLD.** The original regression cases are substantially covered, but two reservation races and a remaining verification gap prevent acceptance.

1. **Fixed findings.** F02-2, F02-3, F02-4, F03-4, F03-5, F03-7, F03-8, F03-9, F05-3, F05-6 and F06-3 look fixed within their stated scope. F02-1/F03-1 now compare the manifest correctly, subject to finding #3. F03-2/F03-3 cover the reported log-write and simultaneous-confirmation cases, but settlement can still lose a failure (finding #1). F05-1 remains partial when process inspection fails (finding #4). I accept the brief's intentional exceptions.

2. **Reservation.** A competing worker can start while a confirmation check runs. Its presence can prevent settlement, allowing the completed check to run again. A competing confirmation can also prepare its takeover snapshot while the old holder is alive and reuse it after that holder dies (finding #2). An uninspectable reused PID can retain the reservation indefinitely.

3. **Unearned pass or apply.** The new comparisons correctly reject changed verified files and ordinary additional files. They still depend on Git reporting every additional changed path. A tracked helper whose executable mode changes under `core.fileMode=false` can make the check pass without that mode reaching the live checkout. The settlement race also permits retry after a genuine failure.

4. **Mirror.** No new permission-bearing value appears to be invented. Repair still supplies the current time for missing `ended`, infers exit zero from success and defaults missing duration to zero. A reconstructed check no longer claims a log exists. The accepted F03-6 and F05-5 exceptions remain.

I read all supplied patch hunks, the complete `own_changes.rs`, the design addendum, finding claims and dispositions, and relevant surrounding functions. I did not read every historical evidence entry, unrelated source, or CI logs. The patch SHA-256 matches and `git diff --check` was clean. I did not execute tests.

## Requested checks

- RC1 — Repository root, workspace-write, 15 minutes. Extend the gated confirmation integration test with a concurrent overlapping worker and failing check. Verify admission refuses the worker or the ledger retains `check_failed` (finding #1).
- RC2 — Repository root, workspace-write, 15 minutes. Pause a second confirmation after preparation, change the checkout and terminate the first holder, then resume the second. Require `<interrupted-check>` without another execution (finding #2).
- RC3 — Linux repository root, workspace-write, 10 minutes. Exercise a tracked helper's executable-mode drift with `core.fileMode=false`. Require refusal before recording a pass (finding #3).

---

### Findings

- **F09-1** [major] `crates/c3/src/work/isolate/own_changes.rs:440`, `crates/c3/src/work/isolate/own_changes.rs:833`, `crates/c3/src/work/isolate/reconcile.rs:86`, `crates/c3/src/work/mod.rs:2310`, `crates/c3/src/work/isolate.rs:134` - A new overlapping worker can be admitted during a reserved confirmation check and prevent settlement of its completed failure. The stale reservation subsequently permits another execution when the checkout digest remains unchanged. Trigger: Start a gated confirmation check for a completed tampered run. While it waits, start a long-lived non-isolated worker on the same task that makes no checkout changes. Let the confirmation check fail while that worker remains live. After both coordinators exit, retry confirmation with the same code. Evidence: read-code: live_coordinator considers own_check for discard, but busy_reason omits it. live_owner considers only running, claiming and launching outcomes.; read-code: Worker admission relies on public pending records and trusted_busy_runs. A completed tampered run undergoing confirmation is absent from both sets.; read-code: The post-check lock wrapper refuses a conflicting live worker before calling settle. The reservation remains, and a later dead-owner takeover accepts the original digest.; inferred: The failed check never reaches the ledger. An unchanged checkout allows the same confirmation to execute again and potentially pass. Verify: Run RC1 with an invocation counter and a check that fails on its first confirmation execution. Inspect the ledger before and after the competing worker exits. Remedy: Count live confirmation reservations in trusted worker admission and ensure settlement can durably record its own completed check and observations even when a newly detected conflict prevents application. Keep the conflict gate for actual application.
- **F09-2** [major] `crates/c3/src/work/isolate/own_changes.rs:584`, `crates/c3/src/work/isolate/own_changes.rs:620`, `crates/c3/src/work/isolate/own_changes.rs:627`, `crates/c3/src/work/isolate/own_changes.rs:815`, `crates/c3/src/work/isolate/own_changes.rs:826` - Interrupted-check takeover compares against a snapshot that can predate the previous holder's death and final checkout changes. This permits another check where the documented rule requires permanent refusal. Trigger: Confirmation A holds a reservation. Confirmation B completes prepare_check while A is alive and the checkout still matches A's original digest. Before B reserves, A's check changes a live file and A dies. B proceeds with its earlier snapshot. Evidence: read-code: Initial admission does not reject a live own_check. Preparation captures the checkout outside the locks before reservation examines holder liveness.; read-code: same_run_state excludes the reservation. reserve_check tests current holder liveness but compares the old reservation digest with prepared.live_digest without obtaining a new snapshot.; inferred: B can execute despite the interrupted checkout change. Its subsequent snapshot can classify the change as an ordinary confirmable hit instead of the permanent interrupted-check marker. Verify: Run RC2 with a barrier between preparation and reservation. Assert the execution count stays unchanged and the ledger contains the interrupted-check marker. Remedy: Reject live reservations during initial admission. Bind preparation to the exact reservation observed dead and revalidate that reservation under the lock before takeover. Restart preparation whenever the reservation changes.
- **F09-3** [major] `crates/c3/src/work/isolate/own_changes.rs:525`, `crates/c3/src/work/isolate.rs:4225`, `crates/c3/src/work/isolate.rs:4603`, `crates/c3/src/work/isolate.rs:4615`, `crates/c3/src/work/isolate.rs:5353` - The confirmation check can receive a persistent mode change in a tracked file outside the verified manifest because candidate discovery depends on Git status and overlay keys. The resulting check pass can authorize applying worker output without the mode required for that pass. Trigger: On Linux with core.fileMode=false, start with a clean tracked non-executable helper. The worker changes app.txt so the requested check now requires executing that helper. The check is skipped because the live checkout changed. Make the helper executable only in the retained worktree before confirmation. Git status can omit that mode-only change, and the helper was never an overlay key. Evidence: read-code: holds_verified_output compares only the paths and fingerprints returned by compute_isolated_changed against the ledger manifest.; read-code: Only status entries and initially dirty overlay paths become fingerprint candidates. Clean tracked paths outside that set receive no raw mode comparison.; read-code: Ordinary apply repeats the same candidate discovery and applies the verified changed set.; inferred: The helper can remain executable throughout both comparisons while the live helper remains non-executable. This does not require an ignored file or a change reversed during the check. Verify: Run RC3 using a check that executes the helper only for the worker's new app.txt content. Compare retained and live helper modes and rerun the check against the applied checkout. Remedy: Include tracked-file mode drift independently of Git status in the trusted verification baseline and confirmation comparisons, or explicitly refuse confirmation where the required mode coverage cannot be established.
- **F09-4** [minor] `crates/c3/src/work/isolate/own_changes.rs:60`, `crates/c3/src/liveness/proc.rs:114`, `crates/c3/src/liveness/proc.rs:1499`, `crates/c3/src/work/isolate/tests_own.rs:503` - F05-1 remains possible when both start time and process name are unreadable. A reused PID is then treated as the original holder for as long as that unrelated process lives. Trigger: A dead confirmation coordinator's PID is reused by a long-lived process whose start time and process-table identity cannot be inspected. Evidence: read-code: Unknown identity counts as running whenever process_info returns inspected=false, regardless of the executable.; read-code: An existing process whose name lookup fails receives inspected=false. The non-Windows name lookup relies on /proc.; read-code: The new regression test makes start time unreadable but leaves the unrelated process's name readable. Verify: Extend a_reservation_is_not_held_by_another_program_with_its_pid to set both CODEX_CONSULT_TEST_START_UNREADABLE and CODEX_CONSULT_TEST_INFO_UNREADABLE for the unrelated process and observe both confirmation and discard behavior. Remedy: Use an additional process-bound reservation mechanism that releases on coordinator exit, or explicitly document the residual uninspectable-PID lockout and provide a safe recovery procedure.

### Prior findings

_(none)_

## Verdict: HOLD

A competing worker can prevent settlement of a completed failed check, and interrupted-check takeover can rely on a snapshot taken before the previous holder died.

### Blockers

_(none)_

### Unproven scenarios

- The concurrent worker admission and stale takeover sequences were derived from code and were not reproduced in a running binary.
- Linux mode-only drift with core.fileMode=false was not exercised.
- The simultaneous unreadable-start and unreadable-name PID case was not exercised.
- Windows test counts and earlier Linux CI results were supplied by the brief. I did not independently verify them or inspect final-commit CI.
- The full historical findings evidence, unrelated implementation files and historical consultation transcripts were not read.

### First-run checklist (observable)

- [ ] Plain --apply lists every trusted changed path, identifies worker overlap and prints a usable confirmation command only for confirmable changes.
- [ ] During a gated confirmation check, the ledger shows one own_check with PID, start identity and checkout digest. A second confirmation and discard refuse, and the check invocation count stays at one.
- [ ] A competing overlapping worker is refused or cannot prevent a completed failure from reaching the trusted ledger. A failed check leaves check_passed=false, outcome=check_failed and apply_eligible=false.
- [ ] After an interrupted check with a changed checkout, the ledger contains <interrupted-check>, no further confirmation code is offered and no additional check starts.
- [ ] Pre-check or post-check worktree drift leaves no recorded pass or confirmation. A repeated live change on an already listed path invalidates the previous code.
- [ ] After successful confirmation, the ledger has no own_check, retains tampered=true, records the current confirmation and passing check, and agrees with run.json before eligibility is promoted.
- [ ] The applied live files match the verified content and modes, unrelated coordinator edits remain intact, the apply journal reports completion and the requested check succeeds against the resulting checkout.
- [ ] Claude journal output with a missing latest main-thread model reports unknown, and panel output treats the [1m] suffix consistently with its unsuffixed family.
