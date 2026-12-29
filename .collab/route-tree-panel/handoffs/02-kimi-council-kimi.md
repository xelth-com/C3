# Handoff 02 - Kimi (kimi): council-kimi

Date: 2026-12-27 17:35 local. Author: Kimi (kimi) (model kimi-code/k3.1-pro, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/k3.1-pro [kimi] (provider from roster, model from roster; engine kimi (/home/radxa/.local/bin/kimi); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (usable reply 5 min ago).
Effort: nothing sent (requested max, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: 743ea03b-1afc-4c71-8c6d-8ec953c72dae.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: decision). Argv: `kimi -p Your brief is the file /tmp/codex-consult-prompt-a58b1e9f8c3746ed9c78fcfab9c92fbe.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/k3.1-pro` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-45734c3b7f9244a1a1be921b65548ea3` of HEAD 71a945f344780382b7c1ffe14130b628a7122cbf (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `session_39b06642-66bd-44ab-8647-cf82722d4f86` (source: events).
Brief: `.collab/route-tree/handoffs/01-claude-council.md` (sha256 e347a8506e66). Reviewed: 71a945f, base 71a945f344780382b7c1ffe14130b628a7122cbf, tree sha256 c67a1a1f2cdf, 0 changed files.
Bridge outcome: usable reply. Wall time: 153.7 s. Tokens: not reported by kimi.
Engine turns: 1.
Warnings: required reviewers #8, #40 share lab moonshot - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #13, #38 share lab mistral - each is seated because it is required (a panel otherwise seats one entry per lab).
Timeout: 3600 s (the default of purpose decision); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - Keep the flat roster and local collaboration model, but change P2–P5 where the proposal currently misses compatibility, discovery, routing, or protocol requirements. Findings: 0 blocker, 7 major, 0 minor, 1 note (F02-1..F02-8, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-kimi-council-kimi.reply.json`.
Raw event stream: `handoffs/02-kimi-council-kimi.events.jsonl`.
Verbatim reply follows.

---

## Decisions

**P1 — KEEP.** Names should remain user-owned conventions: automatic renames threaten stable `#n` references and saved matchers, while a `doctor` warning exposes ambiguous labels. The failure mode is an unnoticed bare label; the validator currently checks engine consistency, not route disclosure (`crates/c3-core/src/roster.rs:1129`). Perform the operator's requested rename once as a roster-data migration, preserving positions.

**P2 — CHANGE.** Keep the flat store and projected tree, but retain `ext.c3.inactive` as a string array and add separately validated tombstone metadata, typed `--plan`/`--label` selectors, compare-and-swap publication, and one SessionStart line containing inactive/candidate counts plus a `c3 roster` pointer. The failure modes are an old build rejecting the whole roster, one command hiding both a same-named plan and label, concurrent edits disappearing, and a restarted model receiving no lifecycle signal.

**P3 — CHANGE.** Report first and require explicit `add`, but enumerate installed engines independently of roster entries, report unsupported sources explicitly, distinguish additions from disappeared subscriptions, and make `add` refuse incomplete route/auth/plan identity. The deciding counterexample is `maintain::models::collect`: it iterates `roster.active_entries()`, so a genuinely new plan with no entry supplies no source to probe (`crates/c3/src/maintain/models.rs:194`). Otherwise discovery can confuse a model id with a usable route or never see the new subscription.

**P4 — CHANGE.** Reuse explicit `ext.c3.stands_in_for` relationships and their existing named-request bypass; do not infer fallback policy from labels, plan sharing, or `on_request`. Plan sharing propagates quota outages, while `on_request` suppresses a fallback even after the native route fails (`crates/c3/src/providers.rs:770`, `:835`). The remaining failure mode is representational: one primary and no chains cannot express every multi-native-model policy, so keep 0.3.0 to explicit one-primary cases.

**P5 — CHANGE.** Dual-era support must include modern per-request `_meta`, required `resultType`, and list `ttlMs`/`cacheScope`, alongside the unchanged legacy handshake; short instructions and `c3_roster` are reasonable, with no router. The failure mode is `server/discover` succeeding and modern `tools/list` or `tools/call` then failing conformance (`crates/c3/src/mcp/mod.rs:190`).

**P6 — DROP for 0.3.0.** Keep the existing pointer board and exclude A2A transport, cards, and a database, but defer vocabulary-only work because it has no consuming behavior and can drift from the records. A reviewer-facing parked `INPUT_REQUIRED`/resume flow is a useful later feature; the current board is worker-only.

## A. Release boundary

IN 0.3.0: the one-time label migration, minimal P2 view/off/on/tombstones plus startup pointer, P3 discovery/add, and P4 through existing stand-ins. These directly cover naming, lifecycle, context economy, and native-first routing. P1's warning can follow; P5 and P6 belong after the Qwen engine and directory-handle write acceptance.

## B. Most feared failure and test

A lost roster update could silently erase a cancellation tombstone or newly added route. Race `roster off` against `roster add` and against a maintenance model swap from the same on-disk basis: exactly one writer may publish; the other must fail closed or re-read and reapply. After every race and an injected pre-publication crash, reload and assert no lost mutation, valid metadata, unchanged positions, and the correct active set.

## C. Quiet omissions

The requested label migration still needs execution. Discovery describes additions but not disappeared subscriptions or the coordinator action that turns either report into `add`/`off`. Finally, restart visibility and a reviewer's mid-run question/resume path are not supplied by an on-demand tree or the worker board.

---

### Findings

- **F02-1** [major] `.collab/route-tree/handoffs/01-claude-council.md:36`, `crates/c3-core/src/roster.rs:1277` - Writing date/reason objects directly into ext.c3.inactive would make the roster unusable by the current loader. Trigger: A new roster command replaces a string inactive entry with an object containing since/why, then an older or unextended parser loads it. Evidence: read-code: Every inactive array element must be a non-empty string; any other shape sets Roster.error. Verify: Load a roster produced by the proposed off command with the 0.2.28 parser and require successful validation with the intended entry inactive. Remedy: Keep ext.c3.inactive as the legacy string array and add a separately validated ext.c3.inactive_meta map keyed by the exact typed selector, containing since and why.
- **F02-2** [major] `.collab/route-tree/handoffs/01-claude-council.md:36`, `crates/c3/src/maintain/models.rs:1136` - Backup plus atomic replacement alone does not prevent concurrent roster commands from losing each other's changes. Trigger: roster off, roster add, and a maintenance swap read the same original roster and then publish independently computed documents. Evidence: read-code: The existing swap path explicitly compares the current file with its basis and uses atomic exchange because concurrent edits are possible.; inferred: Atomicity protects readers from partial documents but does not establish that the writer's basis is still current. Verify: Run two barrier-synchronized writers from one basis and verify that both cannot report success while the final file contains only one mutation. Remedy: Reuse the maintenance swap's basis comparison and atomic-exchange behavior, including displaced-edit preservation, or serialize all roster writers under one lock with a locked re-read.
- **F02-3** [major] `.collab/route-tree/handoffs/01-claude-council.md:36`, `crates/c3-core/src/roster.rs:216` - An untyped plan-or-label selector can deactivate more routes than the operator intended. Trigger: One entry has provider label zai and another entry has plan zai; roster off zai is issued for only one of them. Evidence: read-code: apply_inactive marks an entry when the same inactive string matches either its plan or its provider. Verify: Construct the collision and verify that off by plan leaves the label-only entry active while off by label leaves the other plan's entries active. Remedy: Require roster off --plan NAME or --label NAME and reject an ambiguous legacy positional selector; show affected positions before publication.
- **F02-4** [major] `.collab/route-tree/handoffs/01-claude-council.md:38`, `crates/c3/src/maintain/models.rs:194` - Roster-seeded model collection cannot discover a subscription whose engine or plan has no existing active roster entry. Trigger: A newly installed and signed-in engine has no roster entry, or all entries for a source are inactive. Evidence: read-code: collect obtains sources only while iterating roster.active_entries and queries grok/agy or endpoints through those entries. Verify: With an empty roster and a fake installed, signed-in engine, require discovery to report its declared models and source health without adding an entry. Remedy: Discover installed engines independently, join their declarations to roster coverage afterward, and represent unsupported, unauthenticated, and failed probes distinctly.
- **F02-5** [major] `.collab/route-tree/handoffs/01-claude-council.md:40`, `crates/c3/src/providers.rs:770`, `crates/c3-core/src/roster.rs:155` - Plan sharing and on_request do not implement native-first fallback; using them as the P4 foundation would leave fallbacks permanently suppressed or apply the wrong policy. Trigger: A native route is available while its fallback is on_request, then the native route suffers an outage. Evidence: read-code: on_request always skips the automatic walk.; read-code: stands_in_for releases an automatic fallback specifically when its primary is out.; read-code: plan describes shared quota and scheduling, not native/fallback identity. Verify: Dry-run native available, native quota-out, native auth-out, and explicit fallback naming; assert fallback seats only in the outage and named cases. Remedy: Implement P4 by populating and explaining ext.c3.stands_in_for relationships, limiting 0.3.0 to supported one-primary, acyclic cases.
- **F02-6** [major] `.collab/route-tree/handoffs/01-claude-council.md:42`, `crates/c3/src/mcp/mod.rs:190`, `.collab/route-tree/context/mcp-digest.md:33` - Adding only server/discover beside initialize would not produce a working dual-era MCP server. Trigger: A modern client discovers C3 successfully and then calls tools/list or tools/call using revision 2026-07-28. Evidence: read-code: Current responses implement initialize, ping, tools/list, and tools/call without modern resultType or list cache metadata.; read-code: The digest identifies per-request protocol metadata, resultType, ttlMs/cacheScope, and removal of initialize-state dependence as modern requirements. Verify: Run one legacy and one modern stdio client through discover/initialize, tools/list, and tools/call, validating every required response field and version-mismatch behavior. Remedy: Implement a complete era-specific response layer while preserving legacy behavior, or defer P5 rather than advertising modern discovery prematurely.
- **F02-7** [major] `.collab/route-tree/handoffs/01-claude-council.md:34`, `crates/c3/src/hook/mod.rs:1088`, `crates/c3/src/providers.rs:1936` - An on-demand roster tree alone gives a restarted model no indication that inactive routes or discovery candidates exist. Trigger: A new session starts after routes were deactivated and the coordinator does not already know to run c3 roster. Evidence: read-code: SessionStart requests only the providers short availability line.; read-code: Inactive entries are excluded from availability probing and counting. Verify: Start a fresh host session with two tombstones and one discovery candidate; require one bounded line containing both counts and the roster command without expanding route details. Remedy: Add inactive/candidate counts and a c3 roster pointer to the startup summary; keep full tombstones and tree expansion on demand.
- **F02-8** [note] `.collab/route-tree/handoffs/01-claude-council.md:44`, `crates/c3/src/work/board.rs:820`, `.collab/route-tree/context/a2a-digest.md:60` - P6's worker board does not provide the simple direct back-channel for reviewers contemplated by the operator and A2A analysis. Trigger: A running reviewer needs a fact before it can produce a sound final reply. Evidence: read-code: Directive harvesting accepts finished worker reports and appends their notes/questions to the work board.; read-code: The digest identifies reviewer/worker INPUT_REQUIRED with park, answer, and resume as the missing state. Verify: Exercise a reviewer that parks with a question, receives a coordinator answer on the same thread, and resumes without losing its original context. Remedy: Defer this behind 0.3.0, then add coordinator-mediated INPUT_REQUIRED/resume to consultations; keep the worker board and avoid peer transport.

### Prior findings

_(none)_

## Verdict: ADVISE

Keep the flat roster and local collaboration model, but change P2–P5 where the proposal currently misses compatibility, discovery, routing, or protocol requirements.

### Blockers

_(none)_

### Unproven scenarios

- No installed engine or live subscription was probed; discovery feasibility for engines without an existing roster source remains engine-specific.
- No legacy or modern MCP client was run; the protocol finding is based on the checked-in server and the supplied specification digest.

### First-run checklist (observable)

_(none)_
