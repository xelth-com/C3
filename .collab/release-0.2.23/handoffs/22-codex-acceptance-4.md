# Handoff 22 - Codex: acceptance-4

Date: 2026-12-17 03:53 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 73185bda-ecff-4c69-b195-dd1ac570f1ac.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-3377d5b447c54bf287c4e910db2447f6.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a281e5-aa98-7333-bfac-08402a2e0367` (source: events).
Brief: `.collab/release-0.2.23/handoffs/21-claude-acceptance-4.md` (sha256 eb3472c275a0). Reviewed: 7b05159, base 7b051594bee56f855949951d5c98b7a9341b8098, tree sha256 0361033d3686, 0 changed files.
Bridge outcome: usable reply. Wall time: 349.6 s. Tokens: in 1268860 (cached 1189137), out 8272, reasoning 2273.
Quota (rollout): 5h 36% until 04:17; wk 6% until Dec 23; this run 1268860 input tokens (1189137 cached) in 26 calls, max 79648 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A Windows creation-time tie can still admit an unrelated process, and the new retirement logic can turn a failed identity read into a falsely confirmed stop. Findings: 1 blocker, 1 major, 1 minor, 0 note (F22-1..F22-3, tracked in `findings.json`). Structured reply: `handoffs/22-codex-acceptance-4.reply.json`.
Raw event stream: `handoffs/22-codex-acceptance-4.events.jsonl`.
Verbatim reply follows.

---

## Verdict — HOLD

**1. Are the answers correct?** The four original examples are addressed. The checked kill passes retired identities into round zero, `orphans_of` includes equality, `next_holder` remembers earlier replacement boundaries, and the wait descriptions match the implementations. F20-1 is corrected too. However, the retirement handoff also propagates an erroneous `<gone>` classification (finding #2). The additional duplicate check still treats an unknown identity as a match (finding #3).

**2. Can a stop still go wrong?** Yes. Finding #1 is the blocker. A foreign child can have the same timestamp as the new holder of its dead parent's PID. The original parent can be much older, so this falls outside the accepted identical-PID-and-start replacement case. It requires rapid PID reuse within one timestamp interval and should be rare. Finding #2 can leave a previously enumerated helper running after a transient read failure. I found no new ordinary indefinite wait or unnecessary refusal beyond the acknowledged limits.

**3. Are the release texts accurate?** The absolute Windows guarantee in CHANGELOG remains too strong. The revised wait, MCP output, and probe wording is accurate. I found no further contradiction in the README and documentation sections examined.

I verified the patch hash, read all three supplied patch paths, the named briefs, selected previous replies and ledger entries, and relevant surrounding code. I did not reread the entire earlier release, all routing, arena and recovery implementations, or every document. I ran no builds or tests and did not verify current CI.

## Requested checks

- **RC1** — Repository root, workspace-write, 15 minutes. Extend `a_recycled_parent_pid_makes_no_descendants` with finding #1 and run `cargo test -p c3 a_recycled_parent_pid_makes_no_descendants`. Require the foreign branch to remain outside the termination set.
- **RC2** — Repository root, workspace-write, 25 minutes. Inject the identity-read sequences in findings #2 and #3 into checked-kill fixtures and run `cargo test -p c3 checked_kill`. Require every surviving helper to be reported and confirmation withheld.

---

### Findings

- **F22-1** [blocker] `crates/c3/src/bounded.rs:173`, `crates/c3/src/bounded.rs:189`, `crates/c3/src/bounded.rs:472`, `crates/c3/src/liveness/proc.rs:1387`, `CHANGELOG.md:70` - The Windows traversal can terminate an unrelated child whose creation timestamp equals that of the new holder of its historical parent PID. The subsequent handle check verifies the child's identity but cannot establish its parentage. Trigger: Root 100 starts at 1000. An unrelated process 104, started at 900, launches 108 at timestamp 2000 and exits. Within that timestamp interval, the run launches its own child which receives PID 104 and timestamp 2000. The first snapshot contains (104,100,2000), (108,104,2000), and optionally (112,108,2001). Both 108 and 112 are admitted. This requires unusually fast PID reuse and is likely rare on a real machine. The two holders of PID 104 have different timestamps, so the accepted identical-holder limitation does not cover it. Evidence: read-code: The root walk rejects strictly older children and the recursive walk admits created >= parent_start. The ambiguous-child reporting path is bypassed for these newly admitted rows.; read-code: The table supplies the inherited parent PID and creation time. The termination handle checks the selected process's own creation time without establishing which process held its parent PID when it was born.; read-code: The recycled-parent regression rejects an older foreign child but has no foreign child tied with the new parent's creation time.; ran-command: The model admitted 100, 104, 108 and 112 and excluded the strictly older control. This was a predicate simulation, not a live PID-reuse experiment. Verify: Run RC1 with both a root-level and a nested stale-parent timestamp tie. Check the actual termination set and the doubtful-process report. Remedy: Require independent ownership evidence for ambiguous Windows parent-child timestamp ties, or conservatively retain the affected branch as doubtful. Preserve ordinary same-tick children where ownership is independently established. Qualify the CHANGELOG guarantee until the ambiguity is resolved.
- **F22-2** [major] `crates/c3/src/engines/subprocess.rs:1145`, `crates/c3/src/bounded.rs:104`, `crates/c3/src/bounded.rs:110`, `crates/c3/src/bounded.rs:482`, `crates/c3/src/bounded.rs:516`, `crates/c3/src/engines/subprocess.rs:1293`, `crates/c3/src/consult/orchestrate/kill.rs:344` - A second identity read that becomes unreadable is interpreted as positive evidence of departure. The new gone handoff can consequently retire a live descendant, omit it from recovery and allow a falsely confirmed stop. Trigger: On Linux the first table lists child 104 of root 100 with a readable start time. The first process_start_iso(104) succeeds, but the immediately following still_same read cannot read the start time, for example because reading /proc/stat transiently fails. The child remains alive. The root is killed and 104 is reparented before the next snapshot. The initial retirement suppresses its termination, the later traversal cannot rediscover it through the root, and the final check skips its <gone> entry. This is uncommon but possible under transient resource or read failures. The helper was already enumerated, unlike the accepted between-snapshot fork limitation. Evidence: read-code: A nonempty first read followed by a false still_same result produces <gone> and enters gone. The final confirmation loop skips that entry.; read-code: process_started parses another process_start_iso result. A Linux boot-time read failure produces an empty start string for an existing process, which parses to None.; read-code: still_same returns false for an unreadable start. The sweep skips entries initialized as ended. identity_of also converts an unsuccessful second comparison to Gone.; read-code: The pre-kill recovery record excludes <gone> descendants.; ran-command: A readable first timestamp and empty second result selected the gone branch. Verify: Run RC2 with a known live descendant, a successful initial identity read, an unreadable second read, and a later readable snapshot under a different parent. Require termination after successful verification or an explicit unverified survivor. Remedy: Classify a single identity observation using three outcomes. Preserve unreadable or unparsable observations as Unknown. Reserve permanent retirement for observed absence or a positively established different creation time. Apply the same distinction to the sweep identity helper.
- **F22-3** [minor] `crates/c3/src/engines/subprocess.rs:1263`, `crates/c3/src/engines/subprocess.rs:1296`, `crates/c3/src/liveness/proc.rs:86` - The revised duplicate check can still discard a doubtful replacement because it accepts PidIdentity::Unknown as evidence that the earlier entry represents the current process. Trigger: The original enumeration records PID 108 with start 1010. That process exits. The sweep reports a different, doubtful process 108 with start 2000. Its identity read during duplicate suppression is temporarily unreadable, so the old entry suppresses the new one. The final read succeeds and returns Gone for the old timestamp. The doubtful replacement remains alive without a report. This combination of reuse and a transient read failure should be very rare. Evidence: read-code: The duplicate predicate accepts every identity result except Gone and does not compare the earlier recorded timestamp with the sweep's created value.; read-code: An empty current or recorded start yields Unknown. A subsequent readable different timestamp yields Gone.; read-code: The final loop ignores Gone entries, and a suppressed doubtful identity is absent from that loop. Verify: Run RC2 with the two different recorded starts and an Unknown result during duplicate suppression followed by a readable replacement. Require PID 108 in the unverified report. Remedy: Compare recorded identity pairs directly when both timestamps are available. When equality cannot be established, retain the doubtful identity through final verification and deduplicate only the resulting report.

### Prior findings

_(none)_

## Verdict: HOLD

A Windows creation-time tie can still admit an unrelated process, and the new retirement logic can turn a failed identity read into a falsely confirmed stop.

### Blockers

- **F22-1** `crates/c3/src/bounded.rs:173`, `crates/c3/src/bounded.rs:189`, `crates/c3/src/bounded.rs:472`, `crates/c3/src/liveness/proc.rs:1387`, `CHANGELOG.md:70` - The Windows traversal can terminate an unrelated child whose creation timestamp equals that of the new holder of its historical parent PID. The subsequent handle check verifies the child's identity but cannot establish its parentage. Verify: Run RC1 with both a root-level and a nested stale-parent timestamp tie. Check the actual termination set and the doubtful-process report. Remedy: Require independent ownership evidence for ambiguous Windows parent-child timestamp ties, or conservatively retain the affected branch as doubtful. Preserve ordinary same-tick children where ownership is independently established. Qualify the CHANGELOG guarantee until the ambiguity is resolved.

### Unproven scenarios

- The frequency of Windows PID reuse within a shared creation timestamp on real release machines.
- The transient identity-read failure sequences and the resulting recovery records have not been exercised in a compiled fixture.
- The reported Windows and Linux test counts, mutation checks and final-commit CI status were not independently verified.
- The complete earlier routing, arena, recovery and documentation changes were not reread during this delta review.
- The accepted Linux reparenting window, Unix signal race, clock adjustments and inherited MCP output-pipe behavior remain outside the verified guarantees.

### First-run checklist (observable)

- [ ] The binary reports c3 0.2.23 and the release commit has passing Windows and Linux CI results.
- [ ] A controlled timeout records the root and known descendants before termination. The resulting '(process tree killed)' message agrees with an independent process listing showing every tracked identity gone and an unrelated sentinel still running.
- [ ] The timestamp-tie regression shows no termination attempt against the unrelated branch. A surviving ambiguous process is named in an unconfirmed-stop diagnostic.
- [ ] An injected unreadable identity or denied enumeration produces a visible 'kill not confirmed' explanation and a retained recovery record while the affected process remains alive.
- [ ] A normal timeout completes within the configured sweep and exit-wait bounds, and a subsequent clean run starts without a stale recovery refusal.
- [ ] A routed panel record shows ext.c3.weighs set to budget and the applicable seating.lab_model set to draw. Replay reproduces the selected seats, and arena JSON reports the expected local cases and older-case exclusions.
