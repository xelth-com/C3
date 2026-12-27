# Handoff 32 - Codex: acceptance-6

Date: 2026-12-17 07:01 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 96cf55e4-7bd7-4e54-b9ce-66b0b37a2de5.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-165e74fb67fe4ed3bf92b2eed897d177.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a28291-4a6f-7b53-ab01-2c0d122df2b9` (source: events).
Brief: `.collab/release-0.2.23/handoffs/31-claude-acceptance-6.md` (sha256 40cc2c4d5271). Reviewed: 6f82753, base 6f82753324c9abaae96bd08069e228ba9b62e8bd, tree sha256 852b09e58d5a, 0 changed files.
Bridge outcome: usable reply. Wall time: 371.7 s. Tokens: in 1640368 (cached 1559833), out 8264, reasoning 1599.
Quota (rollout): 5h 15% until 10:07; wk 8% until Dec 23; this run 1640368 input tokens (1559833 cached) in 33 calls, max 80439 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A Windows stop can discard an already established root creation time and consequently terminate an unrelated process belonging to a previous PID holder. Findings: 1 blocker, 0 major, 3 minor, 0 note (F32-1..F32-4, tracked in `findings.json`). Structured reply: `handoffs/32-codex-acceptance-6.reply.json`.
Raw event stream: `handoffs/32-codex-acceptance-6.events.jsonl`.
Verbatim reply follows.

---

## HOLD — release 0.2.23

**1. Are the answers correct?** The five original F27 examples are addressed. The deadline sweep adopts the table's root timestamp, preserves unresolved rows, checks termination outcomes and classifies each identity from one answer. The held stop includes its root. The CHANGELOG names both allowances. The Windows error handling and incomplete-table changes are present. Rejecting F29-1 was correct because `enumerate_processes_checked` rejects an empty table.

Two broader claims remain untrue. A held stop can forget a timestamp it obtained before terminating the root (finding #1). The checked engine's `left_of` still queries overlapping entries twice (finding #2).

**2. Can a stop still go wrong?** Yes. Suppose the Windows table lacks the root's timestamp. The first held lookup succeeds, the second fails, and an older foreign child of the previous PID holder falls inside the 100 ms allowance. The sweep can terminate it despite C3 already knowing the root's exact start. This combination should be very rare, but it violates the release's principal safety invariant. An initially unreadable descendant can also cause unnecessary refusal after PID reuse (finding #3). I found no new ordinary indefinite wait.

**3. Are the release texts accurate?** The fallback wording is improved, but the Windows guarantee remains premature. A held stop can also omit unchecked PIDs from its diagnostic (finding #4). I found no further contradiction in the README, routing, arena and documentation sections examined.

I read all five supplied patch paths and selected surrounding code, earlier briefs, findings and replies. I did not reread the entire earlier release diff, every document or every test. No builds or tests were run. GitHub required reauthentication, and approval for the fallback CI query failed.

## Requested checks

RC1 — Repository root, workspace-write, one Windows unit fixture, 30 minutes. Inject successive held-root answers of `Some(1000.010)` and `None` against a timestamp-less root row and foreign child born at `999.950`, with spawn at `1000.000`. Require zero termination attempts against that child (finding #1).

RC2 — Repository root, workspace-write, two `left_of` fixtures, 20 minutes. Count identity queries for overlapping PID 112 and simulate an unreadable initial query followed by a distinct replacement timestamp. Require one query and no surviving entry for the replacement (findings #2–3).

---

### Findings

- **F32-1** [blocker] `crates/c3/src/bounded.rs:805`, `crates/c3/src/bounded.rs:815`, `crates/c3/src/bounded.rs:860`, `crates/c3/src/bounded.rs:942`, `crates/c3/src/bounded.rs:173`, `crates/c3/src/engines/subprocess.rs:1258`, `crates/c3/src/engines/subprocess.rs:1281`, `crates/c3/src/liveness/proc.rs:1045`, `CHANGELOG.md:75` - A Windows held-tree stop can terminate a foreign process after discarding an exact root creation time already obtained during the same stop. The checked engine has the same independent root lookups across enumeration and termination. Trigger: Root PID 100 was spawned at 1000.000 and created at 1000.010. An unrelated surviving process 104 names PID 100 as its former parent and was created at 999.950. The initial table lacks the root creation time, as can happen with a fallback snapshot or an exited root. The first started_held lookup succeeds, the second fails transiently, and 104 remains readable. This requires rapid historical PID reuse and inconsistent root queries, so it should be very rare on a real machine. Evidence: read-code: stop_held_tree saves the first listed_start answer for root termination and final reporting, but stop_descendants recomputes it independently from the original table and another started_held call.; read-code: The checked engine likewise obtains a held start for the pre-kill lineage and does not pass that start into stop_descendants. OpenProcess and GetProcessTimes failures can independently return None.; read-code: Without a root timestamp in the table or the second lookup, the sweep uses the spawn allowance and has no exact tie exclusion. It attempts termination of a selected child whose own identity still matches.; inferred: 999.950 is later than the fallback floor of 999.900 but earlier than the known root creation time of 1000.010. The child passes the second traversal despite failing the first one. Verify: Run RC1 with an injected root lookup and termination recorder, and repeat through the checked engine's enumeration-to-sweep handoff. Remedy: Carry the resolved root identity through enumeration, termination and reporting. Allow subsequent reads to fill an absent timestamp, but never downgrade an established timestamp or discard an established foreign-root result.
- **F32-2** [minor] `crates/c3/src/engines/subprocess.rs:1176`, `crates/c3/src/engines/subprocess.rs:1179`, `crates/c3/src/engines/subprocess.rs:2380`, `crates/c3/src/engines/subprocess.rs:2389` - The checked engine still queries the same process twice in one final look when the pre-kill enumeration and sweep overlap. The claimed single-query rule therefore does not hold for every stop. Trigger: A normal checked kill enumerates a live descendant and the sweep also takes that descendant. The existing test fixture already puts PID 112 with creation time 1012 in both collections. Evidence: read-code: left_of calls now for every non-gone enumerated descendant and then passes now to bounded::look. Left::once deduplicates classifications after the queries.; read-code: The test includes identical identities in both inputs but returns a stable lookup result and does not count calls. Verify: Add a per-PID counter to the existing left_of fixture and assert that PID 112 is read once per invocation. Remedy: Cache each PID's current identity response for the duration of a look and compare all recorded identities against that response. Keep distinct recorded creation times separate.
- **F32-3** [minor] `crates/c3/src/engines/subprocess.rs:1148`, `crates/c3/src/engines/subprocess.rs:1177`, `crates/c3/src/engines/subprocess.rs:1315`, `crates/c3/src/liveness/proc.rs:91` - A checked kill can remain unnecessarily unconfirmed after a descendant with a known table creation time exits and its PID is reused by an unrelated process with a different creation time. Trigger: The initial process table supplies a descendant's creation time, but the live query during descendant_tree returns unreadable. The descendant later exits and a different process obtains its PID before final polling. This is uncommon but possible under Windows PID churn. Evidence: read-code: An unreadable live query replaces the known table creation time with an empty string in descendants. That entry remains independently classified even when the sweep knows the original timestamp.; read-code: identity_in returns Unknown for any present process when the recorded start is empty. The sweep's exact identity check correctly returns Gone for the replacement, but adding Gone does not remove the earlier unread classification. Verify: Run RC2 with descendants containing the empty start for PID 112, a sweep entry created at 1012, and a current creation time of 2012. The current implementation retains PID 112 as unread. Remedy: Preserve the table's exact creation time separately from the initial query's readability and use it in final confirmation whenever available. Retain the conservative empty-start behavior only for genuinely unknown identities.
- **F32-4** [minor] `crates/c3/src/bounded.rs:889`, `crates/c3/src/bounded.rs:894`, `crates/c3/src/panel/run.rs:2606`, `CHANGELOG.md:81` - The held-stop diagnostic can omit known unchecked PIDs despite the release text promising that a process which cannot be checked is named. Trigger: A held stop exhausts its sweep with an unreadable descendant, or finishes with both a confirmed live survivor and an unreadable or uncertain process. Evidence: read-code: Stopped::incomplete returns a generic unfinished-sweep explanation first, then an alive-only explanation, and only otherwise lists unreadable or uncertain PIDs.; read-code: The panel prints the single returned explanation. The release description promises identification of a process that could not be checked. Verify: Construct a Stopped value with finished true, alive [101] and unread [104], then repeat with finished false. Assert that both diagnostics name 104. Remedy: Accumulate all applicable diagnostic reasons and PID lists before returning the explanation, preserving the existing unconfirmed result.

### Prior findings

_(none)_

## Verdict: HOLD

A Windows stop can discard an already established root creation time and consequently terminate an unrelated process belonging to a previous PID holder.

### Blockers

- **F32-1** `crates/c3/src/bounded.rs:805`, `crates/c3/src/bounded.rs:815`, `crates/c3/src/bounded.rs:860`, `crates/c3/src/bounded.rs:942`, `crates/c3/src/bounded.rs:173`, `crates/c3/src/engines/subprocess.rs:1258`, `crates/c3/src/engines/subprocess.rs:1281`, `crates/c3/src/liveness/proc.rs:1045`, `CHANGELOG.md:75` - A Windows held-tree stop can terminate a foreign process after discarding an exact root creation time already obtained during the same stop. The checked engine has the same independent root lookups across enumeration and termination. Verify: Run RC1 with an injected root lookup and termination recorder, and repeat through the checked engine's enumeration-to-sweep handoff. Remedy: Carry the resolved root identity through enumeration, termination and reporting. Allow subsequent reads to fill an absent timestamp, but never downgrade an established timestamp or discard an established foreign-root result.

### Unproven scenarios

- The latest commit's Windows and Linux CI results could not be independently retrieved. The GitHub connection required reauthentication, the public query failed during TLS initialization, and the fallback approval request failed.
- The inconsistent Windows root-query sequence and rapid PID reuse were established by code inspection and were not reproduced against a live kernel or injected fixture.
- The new and existing Rust tests, formatting checks and Clippy were not executed in this read-only consultation.
- The earlier release changes to routing, arena judgment transfer, recovery and command behavior received selected cross-checks and prior-review coverage, without an independent full reread of the 0.2.22-to-0.2.23 diff.
- The acknowledged clock-change, unobserved-helper, same-timestamp PID reuse, Unix signaling and inherited-pipe limitations remain outside this acceptance assessment.

### First-run checklist (observable)

- [ ] Verify that the build identifies itself as C3 0.2.23 and CI shows successful Windows command tests and both Linux configurations for the exact release commit, with the new regression fixtures actually executed.
- [ ] Observe the Windows root-identity regression fixture recording no termination attempt against the older or tied foreign child, including when a later root query fails. Confirm the genuine younger child is selected.
- [ ] On a real timeout or kick, capture the root and helper PIDs and creation times before stopping. Verify the recovery record precedes termination, all intended processes disappear, unrelated controls remain alive and the next consultation starts normally.
- [ ] Exercise an unreadable or spared helper and a denied process-table read. Require an explicit unconfirmed result, the applicable PID or enumeration error, durable recovery evidence and refusal while a known survivor remains.
- [ ] Observe an ordinary held stop returning promptly after the root and descendants exit. Verify a failed termination is reported with all surviving and uncertain PIDs and that a distinct replacement PID does not keep the task blocked.
- [ ] Verify the checked-stop fixture records one live query per PID per look and no survivor when the original process has been replaced by one with a different creation time.
- [ ] Check a seeded panel replay and an older record for matching seats, then verify an arena judgment with evidence is stored once at the canonical finding and appears in the expected local case.
