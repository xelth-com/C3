# Handoff 02 - HTTP: ember-light-review

Date: 2026-12-10 02:15 local. Author: HTTP (model meta/muse-ember-1.1:free, effort high), http-cli (version unknown).
Reviewer: openrouter :: meta/muse-ember-1.1:free [http] (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 7400f3fdc38a; harness http-cli (version unknown)).
Preflight: ok: checked at launch (http engine).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - no entry for -Provider openrouter (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: engine:http, any model; not confirmed by the provider). Consultation id: d1c2b76f-de0d-4976-ba9f-65c2f998e33b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `` (reviewer pack sent as the request body).
Parent thread: (none - new thread). Result thread: (unknown) (source: unknown).
Brief: `.collab/ember-trial/handoffs/01-claude-ember-light-review.md` (sha256 146fb5da50fc). Reviewed: efd0e04, base efd0e04ac83cdf08d87d871851e046ac180443c2, tree sha256 ecc13f7fa9b3, 0 changed files.
Bridge outcome: usable reply. Wall time: 46.5 s. Tokens: in 13186 (cached 0), out 9281, reasoning 8324.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The pagination, validation, request-construction and atomic-write paths preserve all four stated invariants, and no concrete panic or misleading production-path test was identified. Findings: none. Structured reply (prompt-only transport): `handoffs/02-http-ember-light-review.reply.json`.
Raw event stream: `handoffs/02-http-ember-light-review.events.jsonl`.
Verbatim reply follows.

---

## Verdict: ACCEPT

No concrete defect breaking the stated invariants was found in `crates/c3/src/maintain/ranking.rs`.

1. **Atomic replacement / no partial table:** Failed requests, parsing failures, inconsistent pagination, insufficient latest-date rows and serialisation failures return before replacement (`crates/c3/src/maintain/ranking.rs:114`, `crates/c3/src/maintain/ranking.rs:127`, `crates/c3/src/maintain/ranking.rs:132`, `crates/c3/src/maintain/ranking.rs:283`, `crates/c3/src/maintain/ranking.rs:317`). A successful table is written to `arena.json.tmp` and renamed into place, with temporary-file cleanup on write or rename failure (`crates/c3/src/maintain/ranking.rs:323`).
2. **Pagination completion:** The first page latches `num_rows_total`; later differing totals fail (`crates/c3/src/maintain/ranking.rs:131`). Every page must contain exactly the rows remaining up to `PAGE_ROWS`, rejecting empty, short and overlong pages (`crates/c3/src/maintain/ranking.rs:151`). Pages containing more than 100 rows are also rejected during parsing (`crates/c3/src/maintain/ranking.rs:208`). Completion is based on reaching the latched total, not merely on a page with no kept `overall` rows (`crates/c3/src/maintain/ranking.rs:168`).
3. **Cleaning, ratings and row bound:** Kept rows require category `overall`, a cleaned non-empty model name, a finite in-range rating and a valid publish date (`crates/c3/src/maintain/ranking.rs:225`). Name and organisation cleaning enforces character limits and rejects control characters (`crates/c3/src/maintain/ranking.rs:255`, `crates/c3/src/maintain/ranking.rs:262`, `crates/c3/src/maintain/ranking.rs:268`). The 40-page/100-row bounds and first-page total check bound the written table, and de-duplication can only reduce it (`crates/c3/src/maintain/ranking.rs:113`, `crates/c3/src/maintain/ranking.rs:134`, `crates/c3/src/maintain/ranking.rs:288`).
4. **No request credentials or user data:** The request is constructed only from the fixed rows URL, offset and page length, and is passed without explicit headers (`crates/c3/src/maintain/ranking.rs:120`). The multi-page test verifies zero recorded headers and the expected public-GET policy (`crates/c3/src/maintain/ranking.rs:461`).

The inconsistent-pagination and whole-page termination tests cover the principal failure modes in invariant 2 (`crates/c3/src/maintain/ranking.rs:621`, `crates/c3/src/maintain/ranking.rs:714`), and the hostile-row test covers the cleaning and rating checks (`crates/c3/src/maintain/ranking.rs:757`).

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

The pagination, validation, request-construction and atomic-write paths preserve all four stated invariants, and no concrete panic or misleading production-path test was identified.

### Blockers

_(none)_

### Unproven scenarios

- Behaviour inside the external HTTP and reader implementations is not shown in the focus file.
- Durability under power loss and concurrent refreshes sharing the fixed temporary filename are not exercised by the tests shown.

### First-run checklist (observable)

_(none)_
