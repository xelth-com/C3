# Handoff 16 - Codex: council-openai

Date: 2026-12-19 15:11 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from roster, model from roster; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 54022a74-41d5-4499-b7fd-33422ebbdb78.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: decision). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-53f5b867e6f548af80e0cf1d20b89108.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a28ea3-4434-7461-b048-ebfa21121574` (source: events).
Brief: `.collab/votes-b/handoffs/15-claude-council-where-text-stops.md` (sha256 3cfbb54d4a53). Reviewed: 55b1550, base 55b15500be9094cfbd69accd05b331c9fc2fe23e, tree sha256 de3a955886fe, 0 changed files.
Bridge outcome: usable reply. Wall time: 127 s. Tokens: in 429953 (cached 367884), out 3682, reasoning 291.
Quota (rollout): 5h 38% until 18:11; wk 45% until Dec 23; this run 429953 input tokens (367884 cached) in 10 calls, max 62042 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 1800 s (the default of purpose decision); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - Choose D, a bounded revision of B that freezes observable behavior before implementation, shares deterministic protocol code, and preserves independent acceptance checks. Findings: 0 blocker, 2 major, 0 minor, 0 note (F16-1..F16-2, tracked in `findings.json`). Structured reply: `handoffs/16-codex-council-openai.reply.json`.
Raw event stream: `handoffs/16-codex-council-openai.events.jsonl`.
Verbatim reply follows.

---

## Decision — D, then B, C, A

Choose **D**. Make one bounded amendment to the abstract contract, accept the guarantee and revised model, then implement a shared protocol crate against independently approved examples. Build the hub first and the client second. Give each implementation pass a fixed comparison target.

| Rank | Path | Deciding factor | Failure mode |
|---|---|---|---|
| 1 | D | Separates decisions about observable behavior from executable definitions and independent checks. | Expected results derived from the implementation can conceal a common error. |
| 2 | B | Eliminates duplicate protocol implementations. | Freezing sections 1–6 today leaves product decisions to programmers. A pure crate cannot enforce filesystem atomicity. |
| 3 | C | Independent implementations expose disagreements. | Each uncovered input reopens interpretation and doubles maintenance. |
| 4 | A | Makes individual choices inspectable before coding. | Every new operational description creates another surface for disagreement. |

## 1. What stays in prose?

Keep G1–G7, exclusions, disclosure and retention limits, consent, deletion boundaries, eligibility policy, version compatibility, observable command results, and the transition tables. Retain the compact wire inventory, limits and canonicalization compatibility promise. These define what an implementation may do and what future changes require a version bump.

Share deterministic types, codecs, validation, canonical bytes, snapshot predicates and merge. Keep ledger access, actual key and queue operations, locking, randomness acquisition, clocks, transport, database transactions, cleanup scheduling and CLI reporting outside. Pure functions can decide operations from observations and classify their results. Adapter tests must demonstrate that real operations satisfy those assumptions.

## 2. Which findings change the abstract contract?

I would accept G3–G4 and the H1 merge today. I would amend the following before freezing the rest.

- **F14-1, 4, 7, 11, 12** as proposed. Prefer a deterministic `(n, consult_id)` tie-break, logical expiry with explicit cleanup, and a defined unavailable-link response without mutation.
- **F14-5** also changes G5. Promise publication conditional on success, report failure and regenerate on the next eligible read.
- **F14-2, 3** require policy decisions because they govern whether anything leaves and which names leave. Choose distinct nonempty stage-1 player keys and a frozen, rules-versioned membership mapping independent of local published-model state. Leave normalization mechanics to code.
- **F14-6, 10** need observable postconditions. A valid `.ok` wins, stale retries cannot resurrect a queue entry, immediate diagnostics report refusal, and later listings show only persisted facts.
- **F14-8, 9** belong in the executable grammar and frozen negative or boundary vectors. Reject duplicate decoded member names.

## 3. Stopping rule

Freeze when every in-scope trace has a specified observable result or explicit allowed set, every guarantee has an independent check, and no blocker or major remains at that layer. Require the revised bounded searches and planted failures to pass.

Allow **one decision pass and one closure pass per layer**. Count findings as the same kind when they expose the same missing decision boundary, even in different rows. If that class recurs at closure, stop prose iteration and replace the affected rule with a finite decision table or executable test before further review. Reopen accepted text only for a concrete counterexample, incompatible observable outcomes or a changed product decision.

## 4. Sharing across repositories

Use a release tag with the exact Git commit pinned and locked. Vendor with CI hash verification only if builds require it. Publish fixtures alongside the crate. Test both repositories against frozen expectations and supported older releases.

The explorer already separates `merge` from its accepted-set `oracle`. Share the former and preserve the latter, the independent fair-end check and planted mutations. Add real ledger-to-player fixtures and production-limit tests before accepting the module. Agreement between two consumers alone establishes interoperability, not correctness.

---

### Findings

- **F16-1** [major] `.collab/arena/votes-b-vectors.json:270`, `.collab/arena/votes-b-vectors.json:285`, `crates/c3-core/tests/votes_model.rs:616`, `crates/c3-core/tests/votes_model.rs:662`, `.collab/votes-b/handoffs/15-claude-council-where-text-stops.md:49` - Using the existing vectors and abstract traces as the complete acceptance suite would leave the real positive ledger-to-player conversion without an independent expected result. Trigger: A snapshot implementation always emits an empty outcome for real ledger records while its codec correctly accepts and emits independently supplied player payloads. Evidence: read-code: The ledger-derived example yields an empty snapshot. The player-bearing example explicitly uses an invented outcome unrelated to those entries.; read-code: The explorer uses three distinct abstract models, reply bits and synthetic outcome codes. It does not derive actual wire player lists from ledger records.; inferred: Testing the existing codec examples and replaying abstract outcomes alone would not exercise the missing positive conversion. Verify: Temporarily force the real snapshot converter to return an empty outcome for every eligible ledger case and require a frozen ledger-to-wire fixture to fail independently of codec round trips. Remedy: Approve at least one literal whole, decided, contested ledger fixture with independently calculated player keys, units, lists, tokens and complete expected payload. Include adjacent empty and ineligible variants and require the converter mutation to be detected.
- **F16-2** [major] `.collab/arena/votes-b.md:265`, `.collab/arena/votes-b.md:309`, `crates/c3-core/tests/votes_model.rs:398`, `crates/c3-core/tests/votes_model.rs:646`, `crates/c3-core/tests/votes_model.rs:1096`, `crates/c3-core/tests/votes_model.rs:1224` - Reusing the production merge in the bounded explorer needs an explicit mapping between model bounds and production limits. Passing the bounded searches alone cannot validate the deployed thresholds. Trigger: The shared merge uses the production limit of 1024 while a search expects overflow above four tokens, or the test adapter supplies four correctly while the production entry point mistakenly supplies 1023. Evidence: read-code: The model uses a configurable small token bound for snapshots, incremental merging and the independent accepted-set oracle.; read-code: The deployed merge has a 1024-token union limit. Snapshot generation additionally has unit, player and serialized-body limits.; inferred: The explorer's six token bits cannot directly exercise a production union of 1024 or 1025 tokens. Verify: Replay two ordinary messages whose union is exactly 1024 tokens followed by a message introducing one additional token through the production entry point. Require an ordinary state followed by absorbing over, and verify that changing the production limit to 1023 fails the test. Remedy: Expose a parameterized pure merge to the explorer while retaining its independent set oracle. Freeze separate tests at and immediately above each real production limit through the actual public entry points.

### Prior findings

- F14-1 - still-open - Section 4 locks mutations but does not require a consistent key-state observation or define observation failure.
- F14-2 - still-open - Distinct model identity remains unspecified. Select the equality policy before freezing G1 and C2.
- F14-3 - still-open - The frozen membership inputs and wire-key mapping remain unspecified. Mutable published-model state would violate snapshot purity.
- F14-4 - still-open - The text still qualifies equal results only by history ordering. Stage 1 sorts by n and keeps the first entry for a player.
- F14-5 - still-open - G5 and C2 still require queue publication without an unsuccessful-publication transition.
- F14-6 - still-open - The queue rules still lack postconditions for simultaneous names, stale responses and failed updates.
- F14-7 - still-open - G2's cleanup deadline still conflicts with exclusion 9. The explorer clears an expired code immediately and does not model deferred cleanup.
- F14-8 - still-open - The success-object grammar still lacks a duplicate decoded member-name rule.
- F14-9 - still-open - Whitespace and blankness still lack an exact normative operation or character set.
- F14-10 - still-open - The persisted message still contains only its due time and request body, while the reporting promise leaves durable refusal classification ambiguous.
- F14-11 - still-open - H3 still lacks an availability precondition or a response for missing account-hash configuration. The earlier contract specified 404.
- F14-12 - still-open - Section 10 still lacks the snapshot-time qualification already implemented by the model's msg_ok check.

## Verdict: ADVISE

Choose D, a bounded revision of B that freezes observable behavior before implementation, shares deterministic protocol code, and preserves independent acceptance checks.

### Blockers

_(none)_

### Unproven scenarios

- The reported exhaustive search totals, planted failures and cryptographic vector calculations were not independently rerun during this read-only decision review.
- The proposed crate and production adapters do not yet exist. Actual locking, publication failure recovery, cross-version interoperability and hub cleanup remain unverified.
- The proposed dependency pinning approach assumes the hub build can access the selected Git repository. Its repository and build environment were not inspected.

### First-run checklist (observable)

_(none)_
