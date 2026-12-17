# Handoff 17 - Codex: acceptance-3

Date: 2026-12-17 02:50 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: d62473a7-9f38-455c-b88c-7801d5c93c65.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-9fe0a9ffff9f48daa73acdc3a518639f.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a281ac-4a12-7fe1-a37b-35a421f03918` (source: events).
Brief: `.collab/release-0.2.23/handoffs/16-claude-acceptance-3.md` (sha256 56bebae37ef4). Reviewed: 7246074, base 724607437252af4c6f99e3cbe219b34fdbd657bf, tree sha256 55e4a3306acf, 0 changed files.
Bridge outcome: usable reply. Wall time: 330.4 s. Tokens: in 953674 (cached 885617), out 7747, reasoning 2044.
Quota (rollout): 5h 28% until 04:17; wk 4% until Dec 23; this run 953674 input tokens (885617 cached) in 24 calls, max 67988 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A Windows stop can still terminate a foreign process after recording that the original descendant ended, and two orphan-classification cases remain incorrect. Findings: 1 blocker, 1 major, 2 minor, 0 note (F17-1..F17-4, tracked in `findings.json`). Structured reply: `handoffs/17-codex-acceptance-3.reply.json`.
Raw event stream: `handoffs/17-codex-acceptance-3.events.jsonl`.
Verbatim reply follows.

---

## Verdict — HOLD

**1. Are the answers correct?** F11-1 is fixed within `sweep_rounds`, but the engine discards an earlier observation that the descendant ended. Finding #1 is a blocker. F11-2 correctly uses one Linux stat record. F11-3 covers the tested timestamp orders, but misses equality and forgets evidence about previous PID holders (findings #2 and #3). F11-4 and F11-5 are addressed. The two F12-1 process waits are bounded, and F12-2's compatibility exception is documented.

**2. Can a stop still go wrong?** Yes. The engine can record `<gone>` before the sweep, then terminate a replacement with an identical PID and creation timestamp. This differs from an undetected replacement because C3 already observed the original process's departure. An orphan born in the replacement's clock tick can also escape a confirmed stop. Conversely, an established foreign child can become doubtful when its parent exits. I found no new ordinary indefinite wait beyond the accepted pipe-reader limitation.

**3. Are the release texts accurate?** The absolute Windows guarantee remains premature. The CHANGELOG's unbounded-wait headline also overstates the MCP correction. README, the Linux port note and the compatibility explanations otherwise agree with the reviewed behavior.

I read all eight supplied patch paths, the named acceptance briefs, selected ledger and review records, and targeted surrounding implementation. The patch hash matches. I did not reread the entire original release, every handoff, the complete arena and routing implementation, or all recovery paths. I ran no builds or tests and did not verify current CI.

## Requested checks

- **RC1** — Repository root, workspace-write, 20 minutes. Add a deterministic checked-kill fixture for finding #1 and run `cargo test -p c3 checked_kill`. Require zero termination attempts against the replacement.
- **RC2** — Repository root, workspace-write, 15 minutes. Extend `nothing_started_under_a_pid_that_was_free_is_terminated` with findings #2 and #3 and run `cargo test -p c3 nothing_started_under_a_pid_that_was_free_is_terminated`. Require the tied helper to remain doubtful and the proven foreign child to remain excluded.

---

### Findings

- **F17-1** [blocker] `crates/c3/src/engines/subprocess.rs:1144`, `crates/c3/src/engines/subprocess.rs:1223`, `crates/c3/src/engines/subprocess.rs:1244`, `crates/c3/src/bounded.rs:443`, `crates/c3/src/bounded.rs:486`, `crates/c3/src/liveness/proc.rs:1387`, `CHANGELOG.md:70` - The checked engine kill discards a positive observation that a descendant ended before the sweep. The original snapshot can consequently authorize termination of a foreign replacement with the same PID and creation timestamp. Trigger: The Windows snapshot contains child 101 of root 100, created at 1001. Child 101 exits before descendant_tree checks it, which returns <gone>. Before the first sweep identity check, a foreign child of 7 receives PID 101 and the same creation timestamp. The replacement remains alive. The original snapshot still identifies 101 as a child of 100. Evidence: read-code: descendant_tree records <gone> for a departed descendant. kill_tree_checked retains that result for reporting but passes the original table to stop_descendants without its retirement evidence.; read-code: The first sweep reconstructs the descendant from the original table with ended false. An Alive identity result proceeds to termination.; read-code: The Windows termination handle checks the creation timestamp. A replacement with an identical timestamp passes.; read-code: The pre-kill recovery record excludes descendants already marked <gone>.; inferred: The replacement can be terminated despite a prior positive observation of departure, independently of the repaired subsequent-round behavior. Verify: Use RC1 with an injected identity sequence of Gone during descendant_tree and Alive for the replacement during the first sweep. Assert the replacement is never passed to terminate. Remedy: Carry positively retired identities from the pre-kill inspection into the sweep. Prevent their re-admission and use the doubtful-parent rules for subsequently discovered children. Preserve independently established descendants from the original snapshot. Qualify the CHANGELOG guarantee until covered.
- **F17-2** [major] `crates/c3/src/bounded.rs:206`, `crates/c3/src/bounded.rs:214`, `crates/c3/src/bounded.rs:429`, `crates/c3/src/bounded.rs:464`, `crates/c3/src/bounded.rs:1558` - The orphan filter treats a child stamped at exactly the replacement holder's start time as definitively belonging to that replacement. A genuine surviving helper can therefore disappear from the stop report. Trigger: An unheld descendant 102 started at 1001. After the snapshot it starts helper 103 at timestamp 2000 and exits. A foreign process receives PID 102 within that same clock tick and also has timestamp 2000. The next table contains (102,7,2000) and (103,102,2000). The replacement remains listed. The same ambiguity applies to a previously unreadable parent. Evidence: read-code: orphans_of requires c < n for a different holder. Equality is excluded even when the previous parent's timestamp differs from the new holder's.; read-code: The implementation explicitly accounts for creation times stamped with the last kernel clock tick.; read-code: The regression tests cover timestamps immediately before and after the replacement and before the tree, but omit equality.; ran-command: For holder start 2000, the reproduced predicate returned the child at 1999 and excluded it at both 2000 and 2001. Verify: Add the equal-timestamp helper to RC2 and require it in unknown with no termination attempt. Remedy: Treat equality at the replacement boundary as ambiguous. Retain the helper and its plausible descendants for reporting unless independent evidence establishes their ownership.
- **F17-3** [minor] `crates/c3/src/bounded.rs:207`, `crates/c3/src/bounded.rs:429`, `crates/c3/src/bounded.rs:455`, `crates/c3/src/bounded.rs:514` - The sweep forgets a replacement holder's observed creation boundary after that holder exits. A child already shown to belong to the replacement can subsequently make an otherwise complete stop unconfirmed. Trigger: Round zero takes 102 at 1001 and observes it Gone. Round one lists replacement (102,7,2000) and its child (103,102,2001). Another live tree member keeps the sweep running. Round two and subsequent reads list only 103 because the replacement has exited. Windows retains the historical parent PID. Evidence: read-code: Each call to orphans_of derives the upper creation boundary exclusively from the current table. Taken retains the original creation time and ended flag, but no observed replacement boundary.; read-code: A newly doubtful child enters unknown and remains there while its row persists.; ran-command: For child start 2001, the predicate excluded the child while holder 2000 was listed and included it after the holder disappeared. Verify: Use RC2 with the three snapshots in the trigger, keeping another tree member alive through round one. Require 103 to remain absent from unknown. Remedy: Remember the earliest established replacement boundary for each retired identity throughout the sweep, including previously unchecked identities. Apply it on subsequent reads even after the replacement leaves.
- **F17-4** [minor] `CHANGELOG.md:85`, `crates/c3/src/mcp/mod.rs:1361`, `crates/c3/src/mcp/mod.rs:1371` - The CHANGELOG headline promises bounded stops generally, although the MCP timeout path still waits indefinitely for its output readers under the explicitly accepted inherited-pipe condition. Trigger: An MCP command times out while a descendant retains an inherited stdout or stderr writer after the command root exits. Evidence: read-code: The root wait is bounded to ten seconds, followed by two unconditional thread joins.; read-code: The headline states that stops no longer wait without a limit and names the MCP command in the accompanying explanation. Verify: Compare the release wording with the timeout path and an MCP fixture whose descendant holds an output writer open beyond ten seconds. Remedy: Narrow the headline to waits for process exit and state that inherited MCP output pipes can still delay completion. The accepted reader-join implementation can remain deferred.

### Prior findings

_(none)_

## Verdict: HOLD

A Windows stop can still terminate a foreign process after recording that the original descendant ended, and two orphan-classification cases remain incorrect.

### Blockers

- **F17-1** `crates/c3/src/engines/subprocess.rs:1144`, `crates/c3/src/engines/subprocess.rs:1223`, `crates/c3/src/engines/subprocess.rs:1244`, `crates/c3/src/bounded.rs:443`, `crates/c3/src/bounded.rs:486`, `crates/c3/src/liveness/proc.rs:1387`, `CHANGELOG.md:70` - The checked engine kill discards a positive observation that a descendant ended before the sweep. The original snapshot can consequently authorize termination of a foreign replacement with the same PID and creation timestamp. Verify: Use RC1 with an injected identity sequence of Gone during descendant_tree and Alive for the replacement during the first sweep. Assert the replacement is never passed to terminate. Remedy: Carry positively retired identities from the pre-kill inspection into the sweep. Prevent their re-admission and use the doubtful-parent rules for subsequently discovered children. Preserve independently established descendants from the original snapshot. Qualify the CHANGELOG guarantee until covered.

### Unproven scenarios

- The deterministic checked-kill and orphan-boundary fixtures requested above have not been executed.
- Actual Windows PID reuse within a creation-time tick was not reproduced on a live host.
- The current commit's Windows and Linux CI results, builds and test suites were not independently verified.
- The live Linux process-table test and process-group cleanup were reviewed statically only.
- The complete original release diff, all earlier consultation records, arena arithmetic, routing replay and recovery paths were not independently reread.
- The accepted Linux reparenting window, Unix signal race and inherited MCP pipe-reader behavior remain outside the verified guarantees.

### First-run checklist (observable)

- [ ] CI identifies commit 724607437252af4c6f99e3cbe219b34fdbd657bf and reports successful Windows and Linux jobs, including the new process regression tests.
- [ ] A controlled Windows timeout records the pre-kill tree before termination. The replacement in RC1 remains alive, its PID never appears among termination attempts, and an independent unrelated sentinel remains alive.
- [ ] The equal-timestamp surviving helper appears by PID in an unconfirmed stop. The later foreign child in RC2 produces no unverified PID after its parent exits.
- [ ] An ordinary timeout and a scan deadline leave no surviving registered tree members, no unverified PIDs and no spurious refusal of the next run. A Linux process-group fixture confirms the remaining group member exits after its leader disappears.
- [ ] Timeout logs distinguish process-exit confirmation from failure to inspect the table or exhausted sweep rounds. A forced non-exiting root returns from its process wait within the documented bound.
- [ ] A compatibility-mode link of an evidenced rejected finding prints the new canonical ID and explains where the rejection counts. The normal mode emits one corresponding notice.
- [ ] A native routed panel records budget weighting and the lab-model draw, replay reproduces its selection, and a compatibility run retains the legacy weighting behavior.
