# Handoff 23 - Codex: acceptance-5-openai

Date: 2026-12-16 14:18 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from roster, model from roster; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: db294277-42b9-4953-a630-36fa415fa1b0.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-bc51219450914f26af75387fe170c51c.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a27efd-cde4-7ac1-aab8-480eb0519202` (source: events).
Brief: `.collab/release-0.2.22/handoffs/22-claude-acceptance-5.md` (sha256 4b242da1e279). Reviewed: 4141d74, base 4141d744066150c6bff917fb53f548cd77b8fb3e, tree sha256 f47302a05dc4, 0 changed files.
Bridge outcome: usable reply. Wall time: 194.5 s. Tokens: in 535376 (cached 485293), out 3587, reasoning 421.
Quota (rollout): 5h 25% until 17:22; wk 59% until Dec 19; this run 535376 input tokens (485293 cached) in 18 calls, max 50032 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A transient missing ledger during the second settlement read can still discard a completed check while C3 is alive. Findings: 0 blocker, 1 major, 0 minor, 0 note (F23-1, tracked in `findings.json`). Structured reply: `handoffs/23-codex-acceptance-5-openai.reply.json`.
Raw event stream: `handoffs/23-codex-acceptance-5-openai.events.jsonl`.
Verbatim reply follows.

---

1. **F20-1 and F20-2 are fixed.** Diagnostic write errors are ignored, and every admission-lock acquisition error retries. F21-1's original `load_trusted_run` failure also retries. A related gap remains in the subsequent ledger read (finding #1).

2. **Yes.** `write_result` rereads the ledger through `edit_ledger_row`. A transient `NotFound` becomes an empty ledger, then `Ok(None)`, then `Settled::NotOurs`. C3 returns and drops its reservation lock without recording the result. Restoring the original ledger leaves a reservation that another confirmation can take over and rerun. This can lose a failure as well as a pass.

3. **No new route to an unearned pass or apply found.** The verified file sets and fingerprints, reservation identity, unchanged run state, confirmation code and live-checkout comparisons remain enforced. Ordinary apply independently rechecks the verified output.

**HOLD** pending finding #1. I read all three patch paths, the named design section and findings, and the relevant settlement and apply paths. I did not read unrelated implementation sections or excluded collaboration history, run tests, or inspect CI.

## Requested checks

RC1 — Repository root, workspace-write, one focused regression test. Inject a single `NotFound` from ledger metadata inspection during `write_result` after `with_run_open` succeeds for a failed check. Restore normal reads immediately. Require the original process to record `check_passed=false`, clear `own_check`, and refuse another confirmation with the invocation counter unchanged. Budget 20 minutes.

---

### Findings

- **F23-1** [major] `crates/c3/src/work/isolate.rs:829`, `crates/c3/src/work/isolate/own_changes.rs:429`, `crates/c3/src/work/isolate/own_changes.rs:436`, `crates/c3/src/work/isolate/own_changes.rs:888`, `crates/c3/src/work/isolate/own_changes.rs:902`, `crates/c3/src/work/isolate/own_changes.rs:837` - Settlement treats a temporarily missing ledger as proof that the reservation is no longer owned and discards a completed result. A later confirmation can rerun a failed check. Trigger: A gated check fails with unchanged verified files and live checkout. The ledger lookup in with_run_open succeeds, but symlink_metadata reports NotFound during the subsequent edit_ledger_row read, for example while the ledger file is temporarily moved aside and then restored unchanged. Evidence: read-code: read_trusted_ledger converts metadata NotFound into a successful empty WorkLedger.; read-code: edit_ledger_row rereads the ledger and returns Ok(None) when the generation cannot be found. write_result propagates that absence.; read-code: Both settlement branches translate Ok(None) to NotOurs, which exits the retry loop without recording the result.; read-code: An unlocked reservation can be taken over and its check armed again when the live digest is unchanged.; inferred: Restoring the original ledger after the holder returns restores the unfinished reservation without the completed failure. This fault was not injected during the read-only review. Verify: Run RC1 with a one-shot missing-ledger fault on the second settlement read and inspect the trusted row and check invocation counter. Remedy: Require an existing ledger when settling an already reserved check. Map a missing ledger to a retryable access error, preserving the reservation and in-memory result. Keep NotOurs for an actually observed conflicting reservation or generation. Add the focused regression test.

### Prior findings

_(none)_

## Verdict: HOLD

A transient missing ledger during the second settlement read can still discard a completed check while C3 is alive.

### Blockers

_(none)_

### Unproven scenarios

- The transient NotFound scenario was established by code inspection and has not been reproduced dynamically.
- The coordinator-reported Windows regression results were not independently rerun. Linux and Windows CI were not inspected.
- The review covered the complete supplied patch and targeted surrounding functions, excluding unrelated source sections and collaboration history.

### First-run checklist (observable)

- [ ] Observe the three lock regression cases complete, with waiting diagnostics for both passing cases and successful settlement despite closed stderr in the failing case.
- [ ] For each passing case, observe exactly one check invocation, trusted check_passed=true, no own_check reservation, and the verified worker content in app.txt.
- [ ] For the failing case, observe trusted check_passed=false, no own_check reservation, unchanged live app.txt, and a repeated confirmation refused without another invocation.
- [ ] For the missing-ledger regression, observe the original holder retry after access returns and persist the failure before releasing its reservation.
- [ ] Confirm the Linux and Windows test reports include the intended own_changes tests and contain no failures or unexpected skips.
