# Handoff 28 - Codex: crate-decision

Date: 2026-12-19 18:20 local. Author: Codex (model gpt-6.3-astra, effort xhigh), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: xhigh sent (requested xhigh, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: edf444e5-3a7e-4d97-8a10-30b4819d30e0.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: core-contract). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="xhigh" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-928a2755c9484c7b9284d4e530699853.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a28f4a-69d4-76c3-a13d-4235c662a5be` (source: events).
Brief: `.collab/votes-b/handoffs/27-claude-crate-decision.md` (sha256 0d5cd0caa7c7). Reviewed: 32f517d, base 32f517def2e3151fbd07e8dcbbc0bfd797ea181a, tree sha256 f3d2d241259d, 0 changed files.
Bridge outcome: usable reply. Wall time: 464.2 s. Tokens: in 3596310 (cached 3477670), out 10931, reasoning 4208.
Quota (rollout): 5h 14% until 23:12; wk 50% until Dec 23; this run 3596310 input tokens (3477670 cached) in 51 calls, max 118411 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 2400 s (the default of purpose core-contract); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - The decision pass recommends HOLD because H3 can emit a 200 with expires_in above 600 under a clock input the crate accepts. Findings: 0 blocker, 1 major, 0 minor, 0 note (F28-1, tracked in `findings.json`). Structured reply: `handoffs/28-codex-crate-decision.reply.json`.
Raw event stream: `handoffs/28-codex-crate-decision.events.jsonl`.
Verbatim reply follows.

---

## 1. Decision — HOLD

**C 0 · D 0 · M 1.** Finding #1 is the reason to hold the crate before making it the shared reference.

A repeated `link` can produce a `200` that the crate's own client rejects. Take `hub-r3-until-minus-one-to-plus-one`, issue at `1797336000`, then repeat with the same nonce at `1797335999`. The stored `until` is `1797336599`. H3 returns the same code with `expires_in = 601`. Section 7 requires 1–600, and `ans-link-expires-601` explicitly rejects 601.

The clock source belongs to the hub. The pure interface nevertheless accepts these arguments, and `in_time_boundary` explicitly accepts the equivalent `in_time(600, 0)`. Neither the interface nor the rulings require nondecreasing clock samples. The explorer and all 33 hub sequences miss this combination.

## 2. Rulings

- **R2 — retain.** G2 expressly requires cleanup after verification even on refusal. E4 prevents the link transition. The implementation preserves E3's removal on the `404` and leaves an in-time attempt alone.
- **R3 revised — retain.** Issue through issue + 599 gives exactly 600 whole seconds. The ordinary boundary answers 2, 1, then a fresh 600. Close the earlier-clock input in finding #1.
- **R4 — retain.** Canonical unsigned JSON integers and the separate HTTP digit rule are implemented consistently, including overflow and fallback.
- **R1, R6–R9 — retain.** The relevant parser, month, code ownership, typed-code and refusal paths agree. R5 and R6's ledger decisions remain client work.

## 3. State machines and persistence boundary

- **Request.** Size, envelope and signature failures return 413/400/401 without a voter. Payload or rules failure retains the verified voter for E3 before returning 400. The six templates, canonical re-encoding, structural rules and four size limits agree with section 7.
- **H1 and merge.** Unknown becomes live unless capped. A new case can fail with 403. Existing cases retain their month. Union or rules growth discards stale evidence of agreement. Exact matches join to `one` or `disputed`. `nothing` is incomplete, and `over` absorbs later messages.
- **H2.** Unknown and live become retired. Live deletion returns the case deletion flag, count and code removal. Replay returns zero. Retired voters cannot become live again.
- **H3–H6.** Issuance, repeat, replacement, collision redraw, confirmation, polling and unlink agree on the ordinary clock domain. Missing secret, cap, confirmed and retired branches give the prescribed refusals. H6 rejects absent, mismatched and run-out codes without performing E3. Sweep and verified-request cleanup return the released value. A redraw commits no partial step.
- **Answers.** Decoded duplicate names, acknowledgment, kind-specific fields and status classification agree. The hub must atomically persist voter, case and code-index changes before answering.

## 4. Evidence and limits

Existing binaries passed 97 default tests and all 11 ignored searches. I did not rebuild. I read the production paths, relevant test and explorer ranges, and selected vectors. I did not read every fixture, the complete generator, every explorer transition or the out-of-scope hub and client implementations.

## For the vectors

Pin the clock handoff across H6, sweep and restart, including an older sample after expiry has already been observed.

## Requested checks

RC1 — Repository root, workspace-write, one test and under two minutes. Extend `h3_repeated_link_around_until` with `(NOW - 1, 600)` in its repeat loop and run `cargo test -p c3-votes --test hub_rows h3_repeated_link_around_until -j 1`. Finding #1 predicts `client` returns `None` today. Closure requires a confirmed answer within the lifetime or an enforced clock precondition excluding that input.

---

### Findings

- **F28-1** [major] `crates/c3-votes/src/hub.rs:137`, `crates/c3-votes/src/hub.rs:214`, `crates/c3-votes/src/hub.rs:429`, `crates/c3-votes/src/hub.rs:656`, `crates/c3-votes/src/answer.rs:314`, `crates/c3-votes/tests/hub_rows.rs:367` - M — A same-nonce H3 repeat with a clock sample earlier than issuance returns a 200 whose expires_in exceeds the section 7 maximum of 600. The shared client's confirmed reader rejects that answer. Trigger: Under Limits::V2, issue a link at t = 1797336000 and preserve its returned pending voter with until = 1797336599. Repeat the verified link with the same nonce at now = 1797335999, with the account secret available. No candidate is needed. The supplied seconds satisfy the documented HubContext input type and the in_time predicate. Evidence: read-code: Section 7 requires expires_in from 1 through 600. Revised R3 says the hub never sends a 200 its own client cannot confirm.; read-code: The clock input is seconds since 1970. The predicate accepts now <= until, including the unit test's in_time(600, 0). H3 writes until - now + 1 without an upper bound.; read-code: The writer emits the supplied value unchanged. The reader rejects values above the lifetime. The 601 vector expects anything-else.; read-code: The explorer samples issuance, until and until + 1. The repeated-link test also covers until - 1, but no sample earlier than issuance.; ran-command: All 33 hub sequences have nondecreasing timestamps. The first state of hub-r3-until-minus-one-to-plus-one yielded 601, 600 and 1 under the implementation's formula at issue - 1, issue and until respectively. The 601 answer fixture expects confirmed=false.; ran-command: The current in_time_boundary, what_is_not_confirmed, h3_repeated_link_around_until, h6_confirms_the_holder_in_time_only, answers and hub_sequences tests all passed.; inferred: The pending branch is taken, its answer contains 601, and confirmed returns None. The new combined Rust regression was not executed under the read-only constraint. Verify: Extend the existing h3_repeated_link_around_until test with a repeat at NOW - 1 expecting a confirmed answer with 600 seconds and run cargo test -p c3-votes --test hub_rows h3_repeated_link_around_until -j 1. Remedy: Bound H3's repeated-link time left by the configured lifetime without extending the stored expiry, and add the regression vector. Alternatively, enforce a nondecreasing effective clock at the row interface and test that earlier samples cannot reach H3. Document the same clock assumption for H6 and cleanup.

### Prior findings

_(none)_

## Verdict: ADVISE

The decision pass recommends HOLD because H3 can emit a 200 with expires_in above 600 under a clock input the crate accepts.

### Blockers

_(none)_

### Unproven scenarios

- The combined earlier-clock H3 regression was derived from source and fixture values. It was not compiled or executed.
- The existing test executables were run without rebuilding. The optimized explorer executable predates the latest votes_model.rs timestamp, so its exact correspondence to HEAD was not established.
- The explorer does not prove arbitrary clock histories, simultaneous case and account histories, multiple stored cases per voter, caps, malformed wire inputs or the external verifier's behavior.
- No evidence here establishes atomic durable application of Step, concurrent code-index reservation, recovery after a failed write, clock behavior across restart, sweep scheduling or HTTP header handling.
- The complete vector generator, every individual fixture and all explorer branches were not independently reviewed. Client ledger derivation, file recovery and the hub implementation remain outside the consultation.

### First-run checklist (observable)

_(none)_
