# Handoff 04 - Meta Muse (muse): guarantee-muse

Date: 2026-12-19 03:39 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort xhigh), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: xhigh sent (requested xhigh, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 4f7acefd-42ef-480d-a25a-f081f55ed80c.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: core-contract). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-c26c24ce9c19464ca6236d04cb010352.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort xhigh --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): zai :: GLM-5.4 [zcode]). Result thread: `01a28c26-5c12-7811-b70a-602af2e0c995` (source: events).
Brief: `.collab/votes-b/handoffs/03-claude-guarantee-2.md` (sha256 f371a83fc65b). Reviewed: eb959e8, base eb959e8490eb645d1aee517151ffde42d31fdcb8, tree sha256 03a9535c4a95, 0 changed files.
WARNING: working tree changed during the review (fingerprint before/after differ).
Bridge outcome: usable reply. Wall time: 287.4 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them; the working tree changed during the run (1 file: crates/c3-core/tests/votes_model.rs) - muse ran write-disabled, the change is not the reviewer's.
Timeout: 2400 s (the default of purpose core-contract); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - No hub-state counterexample was found inside the stated scope, but major ambiguities and missing cells let two implementations differ, so the text should not be accepted unchanged. Findings: 0 blocker, 4 major, 2 minor, 0 note (F04-1..F04-6, tracked in `findings.json`). Structured reply: `handoffs/04-muse-guarantee-muse.reply.json`.
Raw event stream: `handoffs/04-muse-guarantee-muse.events.jsonl`.
Verbatim reply follows.

---

## 1. G1..G7 — can each sentence be checked?

- **G1:** no. The word **“allowed”** is ambiguous: “the key — if there is one — was made for the intake” (s.1) leaves open whether a no-key run with a mismatched intake is allowed and may `make`. Two readers test key creation differently. **“makes”** (snapshot) vs C2’s file-exists guard also differs: compute vs queue.
- **G2:** no. The word **“other”** in “no text, path, name, time or other id” is untestable: tokens and case ids derive from exactly those values. “Stores … no address” vs s.3/6 (hub sees address, stores month) splits store-vs-see; **“month”** (whose?) is untestable.
- **G3:** mostly yes, except **“accepted”** (stored vs 200-answered vs attempted POST) and **“among them”** (does V/U include `over` messages, which carry no token set?). Two readers build different (U,V).
- **G4:** no. The word **“cover”** and **“that outcome”** (that message vs that outcome value) differ: one reader forbids only the old message, the other forbids the outcome value ever returning.
- **G5:** no. **“makes”**, **“after a decision”** (undefined trigger), **“accepted”**, **“was never sent”** (sent vs accepted; refused-then-stored counts?), **“outcome of these records”** (which outcome when empty/`over`?), and **“until the hub answers”** (any status vs 200) each split tests.
- **G6:** partly. **“keeps”** (modulo loss?), **“before”** (wall-clock ask vs file-state retire), and **“counts under another key”** (hub count vs snapshot suppression) differ.
- **G7:** partly. The word **“change”** differs: any extra message legitimately changes the set-function result; readers disagree whether that counts as “change”.

## 2. Do the tables keep G1..G7?

No hub-state counterexample inside the stated scope was found. Nearest attempts fail: (a) duplicate/delayed delivery collapses to set union under H-merge, so G3 holds; (b) old-key put-back after `drop` re-enters as `retiring` and is re-forgotten via C7/C5, and old marks never satisfy `whole` under the new key, so note (c) holds; (c) the retiring-then-read sequence below violates the *sentence* G5, not the hub state — it belongs under Q3 (finding #1): `active(k)` → C4 `retire(k)` → allowed run reads mine/contested/decided case → C2 `retiring` says “nothing”, but G5 says it “makes the snapshot”. Whether this is a violation turns on the ambiguous word “allowed”.

## 3. Sentences promising more than tables keep

Yes: G5 promises snapshots during `retiring`, where C2/C3 deliberately send nothing (finding #1). G4’s second sentence read literally (“no later message makes that outcome count again”) forbids a same-valued outcome returning with full coverage, which G3/G5 require (finding #2). G6 “keeps the key until answered” has no unless-lost qualifier, while s.4 sends loss to “Not promised” 2 (wording fix).

## 4. Missing cells / requests

Implementer cannot fill: C6’s branch (`link` vs `unlink`), where the pending code lives (not in s.4 files), and what event counts as “a decision” for C2 (finding #4); the “–” cells C3/`none`, C5/non-`retiring`, H6/`unknown` leave behavior undefined — e.g. a due file found with no key, or a browser confirmation for an unknown voter (finding #5); G3 never defines (S,N) of an `over` message for U/V.

## 5. Dimensions s.8 lacks for a counterexample

The model has one task, two rules numbers, two processes, two key generations, joins but no rewrites, and no hub-backup or cap behaviour. A counterexample needing any of these has no room: a renamed folder (two cases, same replies counting twice); hub put-back or two hub writers without G6 one-at-a-time; new-case / new-voter caps (403/429); `over` (>1024 tokens; three events can never trigger it); link/confirm/unlink races with `forget`; a third key generation (put-back after two rotations).

Read: the brief and `.collab/arena/votes-b.md` draft 2 fully. Did not read: code, `stage2-contract.md`, council replies, prior findings, git diff (no code changed; shell disabled).

## Requested checks

- `RC1` (finding #4): in repo root, `grep -rn "decision" .collab/arena/votes-b.md crates/c3-core/src/arena.rs | head -n 40`; read-only; settles what event should trigger C2; budget 15 min.
- `RC2` (findings #1–#2): model-check H-merge against G3/G4 on 2–3 messages with growing U/V and one `over`, plus a retiring-state read; workspace-write (temp model only); settles equivalence and the G5 exception wording; budget 2 h.
- `RC3` (Q5): extend the s.8 model with one renamed task and one hub-backup step, replay note-(c) put-back; workspace-write; settles whether the counterexample needs those dimensions; budget 2 h.

---

### Findings

- **F04-1** [major] `.collab/arena/votes-b.md:73`, `.collab/arena/votes-b.md:147` - G5 promises a snapshot on every allowed read, but C2 forbids any snapshot while retiring, so a retiring-state read both must and must not produce a message. Trigger: An allowed run (telemetry on, notice shown) reads a mine/contested/decided task after C4 retired the key but before C5 completes. Evidence: read-code: G5 has no retiring/deletion exception; it says an allowed read makes the snapshot of every mine/contested/decided case.; read-code: C2 retiring column is 'nothing'; C3 retiring sends no case message.; read-code: 'allowed' does not exclude the retiring state, and C1 has a retiring column for allowed runs. Verify: Re-read G5 with 'except while retiring' inserted and check C1/C1e/C2/C3 retiring rows agree; or define 'allowed' to exclude retiring and check C6/C5 still consistent. Remedy: Add the deletion exception to G5 ('except while retiring(k); G6 governs') or define 'allowed' as requiring active-or-none, and state what a retiring read shows.
- **F04-2** [major] `.collab/arena/votes-b.md:69`, `.collab/arena/votes-b.md:180` - G4's 'no later message makes that outcome count again' read literally contradicts G3/G5 liveness, which require a new full-coverage message with the records' outcome to count. Trigger: Outcome o sent with S1, records grow to U superset S1, then a message with S=U and outcome o arrives. Evidence: read-code: Second sentence bars the outcome value from ever counting again after non-covering evidence.; read-code: G3 counts iff some accepted message exactly covers final (U,V) with one outcome.; inferred: Merge resets C when U/V grow and counts the new covering message, so same-valued o returning is either required (G3) or disputed-blocked, not uniformly barred. Verify: Run the two-message then full-coverage third-message case through the merge rules and compare 'counts' against each reading of G4. Remedy: Reword G4 to bar the old message ('that message never covers a larger U/V'), not the outcome value; state the dispute rule is what blocks resurrection.
- **F04-3** [major] `.collab/arena/votes-b.md:18`, `.collab/arena/votes-b.md:55` - 'allowed ... if there is one' leaves no-key runs with a mismatched intake undefined, so two builds differ on make/mark. Trigger: No key file exists and the run's configured intake differs from a previous (lost) key's intake, or intake changes between start and end. Evidence: read-code: Condition on key-to-intake binding applies only 'if there is one'; no-key case is vacuous.; read-code: C1 none makes a key and C1e keys the mark off THEN-state, so the vacuous reading decides creation and marking. Verify: Ask which intake check a no-key run performs and whether C1 none applies when intake is unset/changed. Remedy: State the no-key rule explicitly (e.g. no-key run is allowed iff notice shown and telemetry on; made key binds the current intake) and define which intake comparison C1e uses.
- **F04-4** [major] `.collab/arena/votes-b.md:147`, `.collab/arena/votes-b.md:151`, `.collab/arena/votes-b.md:116` - C2's 'after a decision', C6's link-vs-unlink branch, and pending-code storage are undefined, so an implementer cannot fill them from the text. Trigger: Any implementation of the read path (what triggers C2) or the GitHub link flow (when to send link vs unlink, where the code lives). Evidence: read-code: C2 trigger lists 'after a decision' with no definition in section 1.; read-code: C6 says 'link -> the code -> link_status; or unlink' with no branch condition.; read-code: Section 4 file list has no pending code, link state, or due-time clock source. Verify: Search the text for 'decision' and 'code' definitions and confirm no storage/branch rule exists. Remedy: Define the C2 trigger events, the C6 branch condition, and where the pending code lives (or declare it hub-only with no local state).
- **F04-5** [minor] `.collab/arena/votes-b.md:148`, `.collab/arena/votes-b.md:178` - The '-' cells (C3/none, C5/non-retiring, H6/unknown) leave races and browser confirmations without specified behaviour. Trigger: A due message file observed while key state is none, or a browser confirmation arriving for an unknown voter. Evidence: read-code: C3 none is '-'; section 4 says a foreign folder is removed by 'whichever run sees it' but no row assigns that removal.; read-code: H6 unknown is '-'; H2/H3 define unknown handling but H6 does not. Verify: Inspect the '-' cells and confirm no note assigns them; check whether removal/confirmation is meant to be a no-op. Remedy: Replace each '-' with 'nothing' plus the actor (e.g. sender removes foreign folder; H6 unknown answers 'no such code') or mark it impossible with why.
- **F04-6** [minor] `.collab/arena/votes-b.md:59`, `.collab/arena/votes-b.md:88` - G2's 'no ... other id' and G7's 'cannot change what the hub counts' are worded so two readers test different things. Trigger: A test asserting message privacy (tokens encode finding/consult/time) or asserting hub-count stability after duplicate/extra delivery. Evidence: read-code: Tokens are HMACs over finding id, consult id, time, author and mark flag, so plaintext-vs-derivable readings of 'holds' differ.; read-code: G7's 'change' does not distinguish legitimate set-function movement (union growth) from forbidden non-determinism. Verify: Write the privacy test both ways (no plaintext field vs no derivable information) and the G7 test with an extra covering message; confirm opposite pass/fail. Remedy: Say 'no plaintext text/path/name/time/id other than case id, rules number, tokens and outcome counts' and 'duplicates/delays change delivery but the count stays the set-function of accepted messages'.

### Prior findings

_(none)_

## Verdict: ADVISE

No hub-state counterexample was found inside the stated scope, but major ambiguities and missing cells let two implementations differ, so the text should not be accepted unchanged.

### Blockers

_(none)_

### Unproven scenarios

- Hub one-at-a-time atomicity under two hub writers or a hub backup (Not promised 3) was not tested against G3/G6.
- Behaviour at >1024 tokens (over latch) and under new-case/new-voter caps (403/429) was not exercised; the model sketch uses three events.
- Renamed task folders (same replies under two names) and history rewrite/reset were not covered; the model only grows and joins one task.
- Link/confirm/unlink races with forget (H3-H6 vs C6) were not traced end to end.

### First-run checklist (observable)

_(none)_
