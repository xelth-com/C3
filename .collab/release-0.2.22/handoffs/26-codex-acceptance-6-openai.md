# Handoff 26 - Codex: acceptance-6-openai

Date: 2026-12-16 14:29 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from roster, model from roster; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 4cdd95bb-99b4-4b0e-ac58-fbaba366f0d5.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-882ac37642b140bea47b83bb61f50c52.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a27f09-b622-7112-8ae6-5302b23ff6f9` (source: events).
Brief: `.collab/release-0.2.22/handoffs/25-claude-acceptance-6.md` (sha256 989a7dba754a). Reviewed: 49d440f, base 49d440fa204e58649a89813bb6d24ab3058d71e5, tree sha256 718e118795cf, 0 changed files.
Bridge outcome: usable reply. Wall time: 116.4 s. Tokens: in 346668 (cached 312525), out 2445, reasoning 90.
Quota (rollout): 5h 28% until 17:22; wk 59% until Dec 19; this run 346668 input tokens (312525 cached) in 16 calls, max 34098 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The delta closes F23-1 by retrying settlement whenever the reserved generation is missing, and I found no new release blocker. Findings: none. Structured reply: `handoffs/26-codex-acceptance-6-openai.reply.json`.
Raw event stream: `handoffs/26-codex-acceptance-6-openai.events.jsonl`.
Verbatim reply follows.

---

1. **F23-1 is fixed.** `write_result` now returns an error when the matching row is absent (`own_changes.rs:974–980`). Both branches of `settle_once` translate that error into `NotNow`. `settle` retains the reservation and completed result while retrying. An existing row with a different or cleared reservation still produces `NotOurs`. The new regression test covers disappearance, restoration, recording the failure and rejecting a duplicate write.

2. **No regression found.** A confirmation requires an active isolated run. Normal eviction excludes that state, and discard checks the held reservation before proceeding. The new retry therefore fits the documented unlimited wait. The successful-write and reservation-mismatch behavior remains unchanged.

3. **No additional release blocker found in this delta.** The supplied patch hash matches, both source diffs match the patch, and `git diff --check` passed for both paths.

**ACCEPT.** No blockers. This was a read-only review. I did not rerun tests, inspect CI, read the complete earlier findings archive or review unrelated release code. The regression test exercises `write_result` directly, so the complete missing-ledger retry sequence remains unverified at process level.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

The delta closes F23-1 by retrying settlement whenever the reserved generation is missing, and I found no new release blocker.

### Blockers

_(none)_

### Unproven scenarios

- The complete process-level sequence in which the ledger disappears between the successful initial lookup and the settlement reread, then returns unchanged.
- Linux and Windows CI results for commit 49d440f were not independently inspected.
- The reported Windows formatting, Clippy and test results were not independently reproduced.

### First-run checklist (observable)

- [ ] Observe the new a_ledger_that_is_away_is_no_proof_of_another_reservation test passing and both own-changes test suites completing without failures on the release commit.
- [ ] During a controlled missing-ledger settlement, observe the run ID, completed check outcome and waiting diagnostic. The confirming process must remain alive and the check invocation count must stay at one.
- [ ] After restoring the unchanged ledger for a failed check, observe check_failed, check_passed=false, no own_check reservation, a nonzero confirmation exit and an unchanged live checkout.
- [ ] Retry the same confirmation and observe the refusal stating that its --check failed, with no second check invocation.
- [ ] On a separate passing run, verify that exit 0 accompanies check_passed=true, a cleared reservation, the expected confirmation and the intended applied files.
