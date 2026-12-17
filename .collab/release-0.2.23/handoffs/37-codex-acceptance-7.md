# Handoff 37 - Codex: acceptance-7

Date: 2026-12-17 09:04 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 01a6f1c5-b695-4b9a-9031-cde6aa17bfcb.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-8c9f499a4166406cb0e4323affe20411.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a28302-00f8-7482-bbc7-415d4c78befc` (source: events).
Brief: `.collab/release-0.2.23/handoffs/36-claude-acceptance-7.md` (sha256 97cfb7ecd28b). Reviewed: e69af00, base e69af000487fbee041731acd62a06b12a5353d94, tree sha256 1135fb53b862, 0 changed files.
Bridge outcome: usable reply. Wall time: 415.1 s. Tokens: in 1495888 (cached 1400663), out 7922, reasoning 2059.
Quota (rollout): 5h 25% until 10:07; wk 10% until Dec 23; this run 1495888 input tokens (1400663 cached) in 29 calls, max 95141 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The four previous defects are addressed, and I found no remaining release blocker beyond the explicitly accepted limits, although three nonblocking identity and reporting issues remain. Findings: 0 blocker, 0 major, 3 minor, 0 note (F37-1..F37-3, tracked in `findings.json`). Structured reply: `handoffs/37-codex-acceptance-7.reply.json`.
Raw event stream: `handoffs/37-codex-acceptance-7.events.jsonl`.
Verbatim reply follows.

---

## Verdict — ACCEPT

**1. Are the answers correct?** Yes for the four F32 regression cases. The held and checked stops share their resolved root identity. Windows skips descendants of an unknown root. `look` caches one answer per PID per invocation, `Found` preserves known table timestamps, and `Stopped::incomplete` accumulates diagnostics.

The broader claim that an established start is always retained has two exceptions outside those fixtures. The engine discards the launch-time observation when constructing its stop, and the recovery writer can substitute a replacement process's identity. See findings #1 and #2.

Rejecting F34-2 is reasonable. A survivor-only result carries the survivors separately, and the main outcome names them. `kill_check_warning` itself returns `None` in that case.

**2. Can a stop still go wrong?** I found no new sequence that terminates an unrelated process or hangs an ordinary stop beyond the accepted limits. Finding #1 can unnecessarily leave a genuine Windows helper running. Finding #2 can unnecessarily block recovery. Both require unusual timing or failed reads. Neither justifies holding this release.

**3. Are the release texts accurate?** The revised CHANGELOG correctly removes the Windows termination allowance and describes the conservative treatment of uncertain descendants. I found no material contradiction in the README, DESIGN, Linux port or other release sections examined. The pre-kill record can nevertheless describe a readable timestamp as unreadable (finding #3).

I verified the supplied patch hash, read every patch hunk and checked that only collaboration records changed after `0150496`. I sampled the earlier routing and arena implementation and reviewed the previous acceptance evidence. I did not reread the entire earlier release, all historical documentation or CI logs, or execute tests.

## Requested checks

RC1 — Repository root, workspace-write, one Windows fixture, 30 minutes. Supply a valid launch timestamp followed by missing table and held timestamps. Require the genuine younger helper to be stopped and the older control untouched (finding #1).

RC2 — Repository root, workspace-write, one recovery fixture, 30 minutes. Substitute a different creation time between enumeration and `pre_kill_record`. Require the replacement to be absent from the survivor record and recovery to proceed (finding #2).

---

### Findings

- **F37-1** [minor] `crates/c3/src/engines/subprocess.rs:774`, `crates/c3/src/engines/subprocess.rs:825`, `crates/c3/src/engines/subprocess.rs:1264`, `crates/c3/src/consult/orchestrate/mod.rs:4739`, `crates/c3/src/bounded.rs:927` - A checked engine stop or registration-failure stop can discard an exact root creation time already obtained at launch and unnecessarily leave genuine Windows descendants running. Trigger: The on_running callback receives a valid creation timestamp. At stop time the table lacks the root timestamp and started_held fails. A genuine younger child remains visible. This combination should be rare on a normal Windows installation, but the root identity was established before the failed reads. Evidence: read-code: The launch timestamp is passed to the registration callback. The checked stop receives only the wall-clock launch boundary and obtains the root identity afresh.; read-code: Registration saves child_start_time before attempting the write, but its failure path passes only child_pid and launch into kill_tree_by_pid.; read-code: HeldRoot uses the current table or held lookup. Without either timestamp the Windows traversal takes no descendants. Verify: Run RC1 with an exact launch timestamp and unavailable stop-time timestamp sources, recording the attempted descendant terminations. Remedy: Retain the successfully parsed launch identity alongside the held child and pass it into both stop paths. Use the existing lookup when the launch identity is absent, and handle contradictory observations conservatively.
- **F37-2** [minor] `crates/c3/src/engines/subprocess.rs:1171`, `crates/c3/src/consult/orchestrate/kill.rs:342`, `crates/c3/src/consult/orchestrate/kill.rs:354`, `crates/c3/src/consult/orchestrate/mod.rs:5377`, `crates/c3/src/liveness/pending.rs:686` - The pre-kill recovery writer discards enumerated creation times and can record an unrelated replacement as a known survivor, unnecessarily refusing a subsequent consultation. Trigger: A readable descendant exits and its PID is reused between the checked enumeration and survivor_entries. The bridge then exits before replacing the pre-kill record with its final result. This requires a narrow reuse window and interrupted cleanup, so it should be very rare. Evidence: read-code: The checked enumeration supplies PID and observed start strings to the Before callback.; read-code: The callback reduces readable entries to bare PIDs and calls survivor_entries with that list.; read-code: survivor_entries takes the timestamp and name from a fresh process_info query without comparing them to the enumeration.; read-code: Recovery recognizes the process matching that freshly recorded timestamp and name as alive. Verify: Run RC2 with different enumeration and recording timestamps for one PID, then assess the resulting pre-kill record while the replacement remains alive. Remedy: Carry the enumerated identity into the recovery writer. Exclude a demonstrably different holder and preserve the original identity or uncertainty when the fresh read fails.
- **F37-3** [minor] `crates/c3/src/engines/subprocess.rs:1175`, `crates/c3/src/engines/subprocess.rs:1179`, `crates/c3/src/consult/orchestrate/kill.rs:345`, `crates/c3/src/consult/orchestrate/kill.rs:361` - The pre-kill recovery record incorrectly attributes every doubtful descendant to an unreadable start time, including processes whose timestamps are known but whose ancestry is uncertain. Trigger: A Windows child shares its parent's creation timestamp, or has a readable timestamp below a root whose own timestamp is unavailable. The Before callback records the child as unverified. If interrupted before the post-kill write, recovery retains the misleading explanation. Evidence: read-code: Found retains optional creation times in unknown but serializes every such entry into listed with an empty string.; read-code: An empty start string becomes an unverified entry whose explanation says the PID's start time was unreadable.; read-code: The new fixture explicitly expects a known child timestamp in unknown and an empty string for that child in listed. Verify: Pass the existing unknown-root fixture through pre_kill_record and inspect the persisted reason for the child whose creation time is available. Remedy: Represent uncertain ancestry separately from an unreadable start in the pre-kill event, or use a truthful generic uncertainty explanation when the event cannot distinguish them.

### Prior findings

_(none)_

## Verdict: ACCEPT

The four previous defects are addressed, and I found no remaining release blocker beyond the explicitly accepted limits, although three nonblocking identity and reporting issues remain.

### Blockers

_(none)_

### Unproven scenarios

- The reported 1,301 Windows tests, mutation checks and CI run 49999572739 were not independently rerun or inspected. The commit comparison confirms the subsequent changes were records only.
- Real Windows PID reuse during a fallback snapshot, an interrupted recovery write, and transient failure of a root lookup after successful registration were not exercised.
- The complete earlier release implementation, historical documentation and all previous review transcripts were not reread. Routing, replay, arena and severity handling received targeted checks.
- The explicitly accepted clock changes, indistinguishable PID/timestamp reuse, invisible intermediate helpers, Linux signal race and inherited MCP output pipes remain outside the guarantees.

### First-run checklist (observable)

- [ ] Before a real timeout or kick, capture the root, helper and unrelated control PIDs with creation times. Observe the recovery record naming the run before termination, disappearance of the intended tree, survival of the controls and a successful subsequent consultation.
- [ ] On Windows, observe the unknown-root and equal-timestamp fixtures leaving doubtful processes untouched and naming their PIDs in an unconfirmed result. Observe the known-root fixture excluding PID 104 and selecting PID 108.
- [ ] Observe one identity query per PID per final look in the overlap fixture and an empty survivor result for PID 112 with a different creation time.
- [ ] Exercise an unreadable helper, a denied table read and a mixed survivor/unchecked stop. Verify the applicable PID lists and enumeration error, durable recovery evidence, bounded return and refusal while a known survivor remains.
- [ ] On the ordinary Windows and Linux stop paths, observe bounded completion, no unexpected outstanding recovery record and no unexplained unconfirmed warning.
- [ ] For the wider release, inspect a new routing record for budget weighting and the applicable lab draw marker, replay both old and new records successfully, and confirm a judged canonical finding appears once in local arena output with the expected case counts.
