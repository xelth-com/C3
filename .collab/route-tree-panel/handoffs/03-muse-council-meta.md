# Handoff 03 - Meta Muse (muse): council-meta

Date: 2026-12-27 17:34 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.5.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (/home/radxa/.local/bin/muse); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.5).
Preflight: ok: signed in (usable reply 26 min ago).
Effort: max sent (requested max, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: fb3ea6cb-3067-4997-afd0-5e6b79894f04.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: decision). Argv: `muse exec --json --prompt-file /tmp/codex-consult-prompt-a7e2f09f9701406b9aff0e4bebc5867a.txt --output-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2b858-d210-7490-a1df-241a01e622c9` (source: events).
Brief: `.collab/route-tree/handoffs/01-claude-council.md` (sha256 e347a8506e66). Reviewed: 71a945f, base 71a945f344780382b7c1ffe14130b628a7122cbf, tree sha256 c67a1a1f2cdf, 0 changed files.
Bridge outcome: usable reply. Wall time: 76.6 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: required reviewers #8, #40 share lab moonshot - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #13, #38 share lab mistral - each is seated because it is required (a panel otherwise seats one entry per lab); muse: warning: rules file at /home/radxa/C3/AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (the default of purpose decision); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - P2 tombstones plus P1 warnings and deferred P5/P6 meet the operator wish with least new surface. Findings: 0 blocker, 2 major, 2 minor, 0 note (F03-1..F03-4, tracked in `findings.json`). Structured reply: `handoffs/03-muse-council-meta.reply.json`.
Raw event stream: `handoffs/03-muse-council-meta.events.jsonl`.
Verbatim reply follows.

---

# Route-tree council: P1–P6

Ranked by value/risk for 0.3.0 (deciding factor → failure mode):

| Rank | Prop | Verdict | Deciding factor | Failure mode |
|---|---|---|---|---|
| 1 | P2 view+tombstones | KEEP | Tombstone (what/since/why) is the operator's core wish, positions stay stable | String→object schema break orphans hand-edited `inactive` |
| 2 | P1 names | KEEP | `doctor` warning fixes mislabel without breaking `#6`/matchers | Bare-lab label keeps hiding route if warning ignored |
| 3 | P4 native-first | CHANGE | Matches "native engines, else fallback" | Hiding usable fallbacks strands quota or breaks named use |
| 4 | P3 discovery | CHANGE | Report-only is safe; auto-add caused the fear | Stale/noisy suggestions rot trust |
| 5 | P6 A2A vocab | CHANGE | Pointer board already works; vocab is cheap | No `INPUT_REQUIRED` keeps reviewers guessing |
| 6 | P5 MCP | CHANGE | Dual-era + instructions, but 20 tools don't need a router | Echo-any-version breaks modern negotiation |

## Verdicts

- **P1 KEEP.** Convention + `doctor` warning is enough; C3 renaming would break stable matchers. Counterexample: `#6` and `provider :: model` in `roster.rs` resolve on exact labels.
- **P2 KEEP.** Flat file stays source; view + `off/on --why` with date/reason/backup gives the "soft managed" tree. Must accept old string items beside new tombstone objects (see finding #1).
- **P3 CHANGE: report-only, never auto-add, and diff against installed+signed-in only.** Counterexample: `providers.rs` already merges roster, launcher discovery and login status; `maintain/` deliberately seats successors but never adds subscriptions.
- **P4 CHANGE: hide fallbacks only from auto-seating, never from named use or `providers`.** Counterexample: `on_request` and `stands_in_for` already encode "seat only when named/primary out" — reuse that, don't invent a second hiding rule.
- **P5 CHANGE: dual-era `server/discover` + fixed version list + short instructions + pagination; DROP the `c3_roster` expander and any router.** 10–20 tools load fine standard per the digest; client-side search does the lazy work. Echoing any `protocolVersion` (today's code) must go.
- **P6 CHANGE: vocabulary + file `INPUT_REQUIRED` for reviewers/workers; DROP transport/card/DB as proposed.** Counterexample: `board.rs` caps (280 chars, 8 pointers, 12 rounds) already prove pointer-only works; reviewers just lack the parked-question state.

## A. In 0.3.0 vs after

**IN:** P1 (warning), P2 (view + `off/on` with compat), P4-narrow (auto-seat native first), P6-minimal (`INPUT_REQUIRED` parking). Small, directly the operator's words, testable beside Qwen/handles work.
**AFTER:** P3-add command (keep report in 0.3.0), P5 dual-era (no forced deadline per digest), any router/graph/A2A transport.

## B. Most feared failure in P2–P4 + test

Silent loss of availability: an `off`/hide writes a shape the validator rejects or a plan/label match that hides the wrong entries, so the bare default seats nobody or the wrong route. Test: golden roster with active/inactive, compat old+new `inactive` shapes, native-out vs native-in; assert `providers --short`, bare-walk selection and `#n` stability before/after `off/on` and restart.

## C. Left out

Auto-pull of new subscriptions (operator expects orchestrator to pull them in; P3 only reports), auto-deactivation on lost sign-in/quota (P2 is manual), and the "restart shows only that something was there" context rule — tombstones must stay out of prompts by default.

## Requested checks

- RC1: `c3 providers --short` on a roster with old string `inactive` vs new tombstone objects (dir: repo root, read-only, settles finding #1 compat; 10 min).
- RC2: probe each installed engine CLI's MCP revision and `server/discover` answer (dir: repo root, read-only, settles P5 urgency; 30 min).

---

### Findings

- **F03-1** [major] `crates/c3-core/src/roster.rs:1286` - P2 tombstone objects break the current ext.c3.inactive validator, which accepts only an array of non-empty strings. Trigger: Running `c3 roster off <item> --why` writing {item, since, why} objects, or hand-mixing old strings with new objects. Evidence: read-code: inactive must be an array; every item must be a non-empty string or the whole roster is refused.; read-code: apply_inactive matches entries by exact plan-or-provider string equality. Verify: Write a roster with one tombstone object in ext.c3.inactive and run the roster load / c3 providers; observe refusal or missed match. Remedy: Accept both shapes (string or {item,since,why}) in validate_roster, or version the key with a one-way migration in `roster off`.
- **F03-2** [major] `crates/c3/src/mcp/mod.rs:191` - MCP initialize echoes whatever protocolVersion the client asks and there is no server/discover, so modern-era negotiation cannot work correctly. Trigger: A 2026-07-28 client probing with server/discover first, or an initialize carrying a version the server does not implement. Evidence: read-code: initialize returns params.protocolVersion verbatim (default 2025-06-18), fixed capabilities tools-only, no instructions.; read-code: Dual-era stdio needs server/discover plus per-request _meta; modern client + legacy server fails. Verify: Send server/discover then initialize with an unknown protocolVersion over stdio and inspect replies/negotiation. Remedy: Implement server/discover with ttlMs/cacheScope, advertise only implemented versions, add short instructions; keep initialize for legacy.
- **F03-3** [minor] `crates/c3/src/providers.rs:199`, `crates/c3-core/src/roster.rs:112` - P4 hiding of fallback routes can collide with on_request and stands_in_for and hide a route the operator explicitly named. Trigger: A lab with a usable native route plus a fallback the operator names directly or that stands in for an out primary. Evidence: read-code: providers hides inactive labels from rows via active_entries/is_item_inactive.; read-code: on_request entries run only when named exactly; stands_in_for seats only while primary is out. Verify: Seat a native-first lab, then name its fallback explicitly and check it still runs and still appears in providers output. Remedy: Apply P4 only to automatic seating/draws; named selection, --require matchers and providers listing always resolve fallbacks.
- **F03-4** [minor] `crates/c3/src/work/board.rs:1` - Reviewers have no INPUT_REQUIRED parking channel, so a reviewer lacking a fact must guess or fail while workers have the board. Trigger: A consultation where a reviewer needs one missing fact mid-run. Evidence: read-code: Board is pointer-only, capped summaries/pointers/rounds, but exists only for c3 work collaboration.; read-code: INPUT_REQUIRED is explicitly the one missing state: reviewer/worker lacking a fact guesses or fails. Verify: Run a review brief with a deliberately withheld fact and observe whether the run guesses, fails, or parks with a question. Remedy: Add file-based INPUT_REQUIRED parking for reviewers in 0.3.0 (P6-minimal); defer transport/cards/DB.

### Prior findings

_(none)_

## Verdict: ADVISE

P2 tombstones plus P1 warnings and deferred P5/P6 meet the operator wish with least new surface.

### Blockers

_(none)_

### Unproven scenarios

_(none)_

### First-run checklist (observable)

_(none)_
