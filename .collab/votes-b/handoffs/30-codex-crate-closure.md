# Handoff 30 - Codex: crate-closure

Date: 2026-12-19 18:39 local. Author: Codex (model gpt-6.3-astra, effort xhigh), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: xhigh sent (requested xhigh, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 9891c4da-c810-4394-b67a-af89f11c1e37.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: core-contract). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="xhigh" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-1491b0f7736b4c279b9460007be42621.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a28f60-ec66-7902-9abc-e9732068ccaf` (source: events).
Brief: `.collab/votes-b/handoffs/29-claude-crate-closure.md` (sha256 320d2a0987fa). Reviewed: 01f8128, base 01f81285663ecc0a43fd82f4e1d04d0059a65085, tree sha256 a8a646e4ac2c, 0 changed files.
Bridge outcome: usable reply. Wall time: 175.9 s. Tokens: in 792018 (cached 743376), out 4626, reasoning 463.
Quota (rollout): 5h 20% until 23:12; wk 51% until Dec 23; this run 792018 input tokens (743376 cached) in 26 calls, max 48567 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 2400 s (the default of purpose core-contract); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - I recommend ACCEPT because the fix closes F28-1 and R10 is consistent with the frozen clock and expiry rules. Findings: 0 blocker, 0 major, 1 minor, 0 note (F30-1, tracked in `findings.json`). Structured reply: `handoffs/30-codex-crate-closure.reply.json`.
Raw event stream: `handoffs/30-codex-crate-closure.events.jsonl`.
Verbatim reply follows.

---

## 1. Closure decision — ACCEPT

**C 0 · D 0 · M 0.** F28-1 is closed. The crate can become the reference for this layer. Finding #1 is a minor arithmetic typo in a vector explanation and does not reopen the pass.

### F28-1 and RC1

Both H3 issuance and repetition now call `time_left(until, now, lifetime)` (`hub.rs:225,443,467`). Saturating arithmetic followed by the lifetime cap keeps every in-time V2 answer within 1–600. The client retains its independent range check (`answer.rs:314`).

RC1 covers both earlier samples. At issue − 1 and issue − 1000, the uncapped values are 601 and 1600. Both answers carry the original code and 600 seconds. The test checks client confirmation and every write field. The stored `until` remains unchanged. The ordinary boundary still gives 2, 1, then a fresh 600.

The public helper gains a third argument. I found no remaining two-argument Rust callers in the repository.

## 2. R10 — retain

E3 defines expiry by being past `until` **by the hub's clock** (`votes-b.md:83–86`). Section 6 defines H6 eligibility at the moment of confirmation and separately reserves a code value while a stored attempt holds it (`votes-b.md:283–287`). Neither sentence requires the pure row to remember an earlier observation of expiry. I would retain R10 without a replacement sentence.

- **H3 and H4.** An eligible unknown voter or live voter with no account can acquire a pending attempt. An in-time matching nonce repeats without writes. A different nonce replaces the attempt. Missing or occupied candidates produce `DrawAgain` without committing anything. Missing secret, voter cap, confirmed account and retirement preserve their respective refusals. Polling returns pending or confirmed for the matching nonce, otherwise gone, with retirement returning 410.
- **Verified request and sweep.** Past `until`, cleanup changes pending to none and returns the expired value. Verified-request cleanup survives subsequent refusal. An older sample after either removal finds no attempt to confirm. Repeating cleanup is harmless.
- **H6.** A malformed, absent, mismatched or expired code gives `NoSuchCode` without writes or release. A matching in-time code changes pending to confirmed, retains the nonce and releases the value. Consequently, the H6-only backward-clock sequence is correct for the pure interface. The running hub must supply nondecreasing samples across all these paths.
- **Restart.** The lower-clock fixture begins with a stored pending attempt. Polling returns pending and repetition returns 600 without moving its expiry. R10 does not promise a durable clock maximum across restarts.

## 3. Evidence and limits

I read the scoped diff, the relevant frozen sentences and rulings, the immediate reader and transition paths, and all five new sequences. I ran nine targeted tests using existing debug executables, including RC1, the time boundary, H6, cleanup, answers and `hub_sequences`. All passed. I independently checked the three earlier-clock repeat calculations and unchanged fixture states. The scoped diff whitespace check passed.

I did not rebuild the executables, rerun the explorer, read unrelated crate paths or review the full generator. The evidence covers in-memory transitions. Durable application, crash recovery and the actual hub clock remain for the hub review.

---

### Findings

- **F30-1** [minor] `crates/c3-votes/vectors/hub.json:4516`, `.collab/votes-b/tools/vectors.py:1381` - The restart vector's explanation gives min(609, 600), but inclusive expiry makes the uncapped value 610. The expected answer of 600 and the implementation are correct. Trigger: The stored attempt has until = 1797336599 and the repeated link uses at = 1797335990. Evidence: read-code: The explanation says 609 while the fixture supplies the stated timestamps and expects 600.; read-code: The generator contains the same typo in its explanation and correctly computes the inclusive formula in its simulator.; ran-command: For the restart repeat, until - at + 1 was 610, the capped value and expected value were both 600, and the stored state was unchanged. Verify: From the repository root, evaluate `1797336599 - 1797335990 + 1` in PowerShell and compare the result with the restart vector's explanation. Remedy: Change the generator's explanation to `min(610, 600)` and regenerate the fixture. Leave its expected answer unchanged.

### Prior findings

_(none)_

## Verdict: ADVISE

I recommend ACCEPT because the fix closes F28-1 and R10 is consistent with the frozen clock and expiry rules.

### Blockers

_(none)_

### Unproven scenarios

- The existing debug executables were exercised without rebuilding them from HEAD.
- The pure-row tests do not establish nondecreasing clock delivery by the running hub or elapsed-time guarantees across restart.
- The fixtures do not establish atomic durable application of voter and code-index changes, recovery after failed writes, or concurrent confirmation and sweep behavior.
- The explorer and full vector generator were not rerun in this closure pass.

### First-run checklist (observable)

_(none)_
