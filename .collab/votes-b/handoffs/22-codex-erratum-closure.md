# Handoff 22 - Codex: erratum-closure

Date: 2026-12-19 15:44 local. Author: Codex (model gpt-6.3-astra, effort xhigh), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: xhigh sent (requested xhigh, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 41876183-c838-456d-ab52-11674de4f798.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: core-contract). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="xhigh" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-41f04b431eb748c59359e622fa5416c1.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a28ebe-a55b-7290-ac90-380c5605a8cd` (source: events).
Brief: `.collab/votes-b/handoffs/21-claude-erratum-closure.md` (sha256 1c865b165e26). Reviewed: a48ad9a, base a48ad9a52322b6056f98f40a3b8a76f26290b61e, tree sha256 69505548792b, 0 changed files.
Bridge outcome: usable reply. Wall time: 281.9 s. Tokens: in 651190 (cached 598790), out 9054, reasoning 4732.
Quota (rollout): 5h 51% until 18:11; wk 47% until Dec 23; this run 651190 input tokens (598790 cached) in 20 calls, max 52343 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 2400 s (the default of purpose core-contract); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - I recommend HOLD on freezing draft 9 because two transition conflicts and one storage decision remain in the erratum. Findings: 2 blocker, 1 major, 0 minor, 0 note (F22-1..F22-3, tracked in `findings.json`). Structured reply: `handoffs/22-codex-erratum-closure.reply.json`.
Raw event stream: `handoffs/22-codex-erratum-closure.events.jsonl`.
Verbatim reply follows.

---

## Closure verdict

**HOLD — 2 C, 1 D.** All eleven decisions appear in the text. Three need a bounded correction before freezing it. No implementation-level U items count toward this verdict.

## Decisions

1. **E1 — C, finding #1.** The locked read and retiring-over-active precedence are explicit. Lock failure covers commands, consultations and senders, but C2 can fail its read while G5 still requires a snapshot. Change G5 to require a successful key-state read and specify that a failed C2 read skips the snapshot and reports the failure.
2. **E2 — closed.** Ordering by `(n, consult_id)` resolves joined copies before stage 1 selects the first reply for each player key. The existing stage-1 implementation still sorts by `n` alone, as expected before implementation.
3. **E3 — D, finding #3.** Expiry, the hub clock, the sweep and reuse after removal are specified. Decide whether a valid request refused at the case cap also removes an expired attempt. Make expiry cleanup precede the refusal and qualify exclusion 8 accordingly.
4. **E4 — closed.** Missing account secret gives `link` a pre-row `404`, without creating a voter or attempt. C6 reports the unavailable feature and exits nonzero. Other requests retain their specified handling.
5. **E5 — closed.** G1 and the model invariant now agree on evidence at snapshot creation. Later evidence can make the case non-whole without invalidating the earlier message. The next eligible snapshot carries the empty outcome.
6. **E6 — closed for queue writes.** Failed creation or rename leaves no queued or adjacent file, reports once and permits regeneration. Finding #1 concerns the preceding read.
7. **E7 — closed.** The immediate answer and later listing have distinct persistence requirements. Refusal and throttling update the queued due time, confirmation produces `.ok`, and other answers retain the file. No refusal reason is persisted.
8. **E8 — closed.** Distinct eligible player keys establish contention before exclusions. Subsequent exclusions may leave no duel and therefore an empty outcome.
9. **E9 — closed.** The build's tables, model selection, alias exclusion and rules number fix the naming policy. The implementation must supply the section 8 model and exclude published names when adapting `reviewer_class`.
10. **E10 — C, finding #2.** `.ok` wins over a queued duplicate. The blanket late-answer rule also suppresses C7 on a delayed `410`. Limit that rule to message-file updates and explicitly preserve C7.
11. **E11 — closed.** Duplicate decoded member names invalidate confirmation or the envelope. The whitespace list and first-line BOM exception fix the canonicalization decision.

## Persistence and recovery

The remaining key transitions agree. `make` establishes an active key, `retire` records deletion, and confirmed `forget` permits `drop`. A failed first change preserves state. A partial drop retains the retiring file for another C5. H2 permanently retires the voter and makes retries safe. H3–H6 distinguish pending, confirmed and absent accounts, with replacement, unlink and expiry invalidating the old attempt.

Section 10 follows the council's implementation boundary and preserves the independent oracle and vectors. I would freeze after the three sentence changes, then review the crate.

## For the vectors

- Failed queue creation, adjacent write and rename, followed by regeneration.
- Both message names present, delayed `200`, `403`, `429` and `410`, including a different active key.
- Tied `n`, normalized duplicate players, resolved aliases and published-only models.
- Expiry at the boundary, code reuse after cleanup, duplicate escaped member names, U+0085 and U+FEFF.

I reviewed the erratum, decisions, relevant standing rows and selected identity and stage-1 dependencies. I did not reread the entire draft, earlier consultations, counting formula, public JSON or section 11. I did not run the model or tests.

---

### Findings

- **F22-1** [blocker] `.collab/arena/votes-b.md:28`, `.collab/arena/votes-b.md:99`, `.collab/arena/votes-b.md:201`, `.collab/arena/votes-b.md:227`, `.collab/arena/votes-b.md:247` - C — E1 permits a failed key-state read at C2 while G5 still requires the run to make a snapshot. The definition of usable depends on the active key and matching intake, so a failed lock acquisition does not itself make the key unusable. Trigger: An allowed findings command reads a mine, contested, decided task with a matching active key. Another process holds arena.key.lock when C2 attempts its read. The read fails, the key remains active and no queue-file operation has failed. Evidence: read-code: Usability depends on active state and intake. G5 requires snapshot creation on the task read and describes failure of the subsequent file write.; read-code: E1 requires one locked read for a row and permits that read to fail. C2 runs on the specified task reads, but its failed-read outcome is absent from E1's list.; inferred: The task-read trigger and usability predicate remain true, while C2 cannot obtain the key-state observation required to make the snapshot. This precedes every queue-write failure addressed by E6. Verify: Walk C2 for an allowed findings command with a matching active key and eligible case, forcing only its lock acquisition to fail. Check whether G5 can be satisfied without using an unlocked or stale key read. Remedy: Change G5 to say that an allowed run which reads a task and successfully reads a usable key makes the snapshots. Add to E1 that a failed C2 read makes no snapshot, reports the failure once and leaves regeneration to the next task read.
- **F22-2** [blocker] `.collab/arena/votes-b.md:124`, `.collab/arena/votes-b.md:213`, `.collab/arena/votes-b.md:232`, `.collab/arena/votes-b.md:269`, `.collab/arena/votes-b.md:364` - C — E10's unconditional late-answer no-op conflicts with mandatory C7 processing of a case request's 410 when the queued file disappears or its acknowledgement already exists. Trigger: Machine A sends a due case signed by active key k. Machine B with a copy of k completes H2 before the hub processes the case. A loses its queued file while the request is in flight. H1 returns 410 while k remains active on A. Evidence: read-code: G7 permits queued-file loss and the text admits two machines sharing a key.; read-code: E10 says an answer for a disappeared or acknowledged file changes nothing except removal of a leftover queued file.; read-code: H2 retires the shared voter. H1 then returns 410. The answer table directs every such case answer to C7, which retires the matching active key and invokes C5.; inferred: E10 leaves k active while C7 requires retirement and a forget retry. The trace requires neither a torn key read nor a partial file operation. Verify: Replay that trace with successful local key operations and a confirmed repeated forget. Compare the final local key state under E10 and C7. Remedy: Replace the late-answer sentence with wording that limits the no-op to updates of the message files and states that a 410 always invokes C7 for the signing key, even when the message file has disappeared or its .ok exists.
- **F22-3** [major] `.collab/arena/votes-b.md:83`, `.collab/arena/votes-b.md:151`, `.collab/arena/votes-b.md:278`, `.collab/arena/votes-b.md:293` - D — E3 leaves the physical retention of an expired attempt ambiguous when the voter's next authenticated request is refused for good. This determines when the hub may issue that code value again. Trigger: A live voter at the case cap has an expired pending attempt that the daily sweep has not removed. Its next request is a valid, signed new case, which the hub refuses with 403. Evidence: read-code: G2 requires removal on the next request or sweep. A code value becomes free once no stored attempt holds it.; read-code: Exclusion 8 says a permanently refused message changes nothing at the hub. The new-case cap supplies a refusal for an authenticated live voter.; inferred: Treating expiry as independent cleanup frees the value immediately. Treating the refusal as leaving all stored state unchanged reserves it until a later request or sweep. The text does not explicitly separate those effects. Verify: Apply a valid over-cap H1 request to a voter holding an expired attempt before the sweep, then test whether the same code value is available for issuance to another voter. Remedy: Specify that the hub removes an expired attempt when handling the next authenticated voter request, before applying the case cap, and that exclusion 8's no-change rule allows this expiry cleanup. Alternatively explicitly defer cleanup on refused requests and narrow G2 accordingly.

### Prior findings

_(none)_

## Verdict: ADVISE

I recommend HOLD on freezing draft 9 because two transition conflicts and one storage decision remain in the erratum.

### Blockers

- **F22-1** `.collab/arena/votes-b.md:28`, `.collab/arena/votes-b.md:99`, `.collab/arena/votes-b.md:201`, `.collab/arena/votes-b.md:227`, `.collab/arena/votes-b.md:247` - C — E1 permits a failed key-state read at C2 while G5 still requires the run to make a snapshot. The definition of usable depends on the active key and matching intake, so a failed lock acquisition does not itself make the key unusable. Verify: Walk C2 for an allowed findings command with a matching active key and eligible case, forcing only its lock acquisition to fail. Check whether G5 can be satisfied without using an unlocked or stale key read. Remedy: Change G5 to say that an allowed run which reads a task and successfully reads a usable key makes the snapshots. Add to E1 that a failed C2 read makes no snapshot, reports the failure once and leaves regeneration to the next task read.
- **F22-2** `.collab/arena/votes-b.md:124`, `.collab/arena/votes-b.md:213`, `.collab/arena/votes-b.md:232`, `.collab/arena/votes-b.md:269`, `.collab/arena/votes-b.md:364` - C — E10's unconditional late-answer no-op conflicts with mandatory C7 processing of a case request's 410 when the queued file disappears or its acknowledgement already exists. Verify: Replay that trace with successful local key operations and a confirmed repeated forget. Compare the final local key state under E10 and C7. Remedy: Replace the late-answer sentence with wording that limits the no-op to updates of the message files and states that a 410 always invokes C7 for the signing key, even when the message file has disappeared or its .ok exists.

### Unproven scenarios

- The draft 9 crate, hub and client implementations do not form part of this consultation. Their conformance is untested.
- The existing model was not run or independently audited. Failed queue writes, paired message names and tied reply ordering remain future model coverage.
- Actual filesystem lock acquisition, atomicity, interrupted cleanup and concurrent sender behavior require implementation tests.
- Independent canonical-byte vectors and strict parser behavior were not executed.
- Unchanged portions of draft 8 outside the immediate erratum dependencies, earlier council replies, the counting formula, public JSON and section 11 were not reviewed.

### First-run checklist (observable)

_(none)_
