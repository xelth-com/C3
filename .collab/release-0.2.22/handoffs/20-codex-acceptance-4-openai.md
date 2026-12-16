# Handoff 20 - Codex: acceptance-4-openai

Date: 2026-12-16 13:50 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from roster, model from roster; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 750bb90d-3317-450d-9c27-83211efb4256.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-13091570cde4428bbb39fa33d8256094.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a27ee4-f610-7473-b4fc-e47107eeba88` (source: events).
Brief: `.collab/release-0.2.22/handoffs/19-claude-acceptance-4.md` (sha256 fc56e383de80). Reviewed: 4950d8f, base 4950d8f98c5daae450cbd8ebeb51190a925cc525, tree sha256 9e0500dfd9c6, 0 changed files.
Bridge outcome: usable reply. Wall time: 185.8 s. Tokens: in 691563 (cached 641486), out 3910, reasoning 555.
Quota (rollout): 5h 21% until 17:22; wk 58% until Dec 19; this run 691563 input tokens (641486 cached) in 21 calls, max 50017 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Two settlement error paths still lose completed checks, including a failed check when the retry diagnostic itself cannot be written. Findings: 1 blocker, 1 major, 0 minor, 0 note (F20-1..F20-2, tracked in `findings.json`). Structured reply: `handoffs/20-codex-acceptance-4-openai.reply.json`.
Raw event stream: `handoffs/20-codex-acceptance-4-openai.events.jsonl`.
Verbatim reply follows.

---

1. **F15-2 and F15-3 remain partially open.** The original timeout cases are fixed. However, the retry diagnostic can terminate settlement when stderr fails, and an admission-lock open error still discards a pass despite a readable `run.json`. I found no remaining defect in F14-1, F14-2, F15-1, F15-4 or the documentation correction for F15-5.

2. **Yes, a result can be lost and the check repeated.** A full filesystem shared by the ledger and redirected stderr makes the new `eprintln!` particularly consequential. [Rust documents that this macro panics on write failure](https://doc.rust-lang.org/std/macro.eprintln.html#panics). Separately, a temporarily non-writable `.admission.lock` takes the same fallback as an unreadable public record. Both cases fall outside the stated exceptions. I found no additional permanent wait in the lock protocol itself.

3. **No new direct bypass of verified-file comparison was found.** Settlement requires the matching reservation, unchanged run state and no output drift. Ordinary apply independently rechecks the manifest, fingerprints and live conflicts. Finding #1 nevertheless allows a failed check to disappear and a later invocation to pass on unchanged files.

**HOLD** pending both fixes. I read all seven supplied patch paths, the named design section, relevant findings and surrounding implementation. I did not read unrelated repository code, historical consultation logs or CI logs, and did not execute tests.

## Requested checks

- **RC1** — Repository root, workspace-write, Linux, one gated failure test (two minutes). Adapt `own_changes_the_result_of_a_check_waits_for_busy_locks` to redirect the confirming process's stderr to `/dev/full`. Hold the repository lock for 14 seconds. The failure must reach the ledger after release and retry must leave the invocation count unchanged.
- **RC2** — Repository root, workspace-write, one gated pass test (two minutes). Temporarily make `.admission.lock` read-only for a nonprivileged caller while the check finishes, then restore permissions. The same confirmation must settle successfully with exactly one invocation.

---

### Findings

- **F20-1** [blocker] `crates/c3/src/work/isolate/own_changes.rs:819` - The settlement retry diagnostic can panic before the result reaches the ledger, losing a completed failure and allowing the check to run again. Trigger: A check fails while the repository lock remains busy past the first timeout, and the confirming process has stderr redirected to a failing output such as Linux /dev/full. A full volume containing both the ledger and the redirected diagnostic log is another case. Evidence: read-code: The only completed result is held in memory while the retry loop calls eprintln! before sleeping and retrying.; read-code: Once the holder exits, a later confirmation can take over the reservation when the live digest is unchanged.; inferred: Rust specifies that eprintln! panics on stderr write failure. This can terminate the holder without any external request to stop it. Verify: Run RC1 and inspect the ledger and invocation counter after the repository lock is released. Remedy: Make settlement progress reporting fallible and explicitly ignore diagnostic write errors, for example by using writeln! on stderr with its Result discarded. Preserve the retry loop and reservation independently of diagnostic success.
- **F20-2** [major] `crates/c3/src/work/isolate/own_changes.rs:521`, `crates/c3/src/work/isolate/own_changes.rs:868`, `crates/c3/src/work/isolate/own_changes.rs:912`, `crates/c3/src/work/isolate/own_changes.rs:928`, `crates/c3/src/work/record.rs:846` - A transient admission-lock access error discards a completed pass even when run.json remains readable and unchanged. Trigger: After a confirmation starts its gated check, make the existing task admission-lock file temporarily non-writable to the caller. Let the check pass, restore permissions after settlement returns, and repeat confirmation with the same code. Evidence: read-code: The admission lock requires a writable handle. An open failure returns a distinct error string, while only a WouldBlock timeout returns ADMISSION_BUSY.; read-code: Admission acquisition precedes reading run.json. Only ADMISSION_BUSY triggers another attempt. Other errors call record(Some(&why)) even when reading run.json was never attempted.; read-code: The fallback clears own_check, and a passing result requires refused.is_none() to be recorded. An unchanged retry consequently still needs the check. Verify: Run RC2 and compare the invocation counter and trusted check_passed field before and after restoring admission-lock access. Remedy: Distinguish admission acquisition and transient ledger access errors from public-record refusal using typed error categories. Retry recoverable acquisition errors with the reservation held, retaining the existing fail-closed behavior for genuinely unsafe records.

### Prior findings

_(none)_

## Verdict: HOLD

Two settlement error paths still lose completed checks, including a failed check when the retry diagnostic itself cannot be written.

### Blockers

- **F20-1** `crates/c3/src/work/isolate/own_changes.rs:819` - The settlement retry diagnostic can panic before the result reaches the ledger, losing a completed failure and allowing the check to run again. Verify: Run RC1 and inspect the ledger and invocation counter after the repository lock is released. Remedy: Make settlement progress reporting fallible and explicitly ignore diagnostic write errors, for example by using writeln! on stderr with its Result discarded. Preserve the retry loop and reservation independently of diagnostic success.

### Unproven scenarios

- The two reported failure scenarios were traced statically and were not reproduced in this read-only consultation.
- The reported Windows test results and Linux CI results were not independently executed or inspected.
- Recovery after prolonged ledger publication failure and repeated minute diagnostics was not exercised.
- The review covered the supplied patch and relevant surrounding functions, excluding unrelated code, earlier consultation transcripts and CI logs.

### First-run checklist (observable)

- [ ] Observe the initial tamper refusal listing the expected paths and confirmation code, followed by exactly one invocation of the skipped check.
- [ ] From a different working directory using the same ledger, observe overlapping work, discard and duplicate confirmation refuse with the same check-lock path.
- [ ] With contention exceeding ten seconds, observe the waiting diagnostic identify the run, check outcome and reason. Confirm the reservation remains held until settlement.
- [ ] After contention clears, observe the trusted ledger clear own_check and persist the actual check outcome. A failed check must remain failed on retry without another invocation.
- [ ] For a successful apply, verify the trusted confirmation and run.json agree, the applied files match the verified fingerprints, and unrelated live edits remain intact.
- [ ] Observe RC1 and RC2 retain their respective results across diagnostic and admission-lock errors before accepting a successful release run.
