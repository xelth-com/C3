# Handoff 04 - HTTP: ember-light-review-2

Date: 2026-12-10 02:17 local. Author: HTTP (model meta/muse-ember-1.1:free, effort high), http-cli (version unknown).
Reviewer: openrouter :: meta/muse-ember-1.1:free [http] (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 7400f3fdc38a; harness http-cli (version unknown)).
Preflight: ok: checked at launch (http engine).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - no entry for -Provider openrouter (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: engine:http, any model; not confirmed by the provider). Consultation id: 70c3e4d6-1ad4-4c11-a5ee-7fd8eccd5733.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `` (reviewer pack sent as the request body).
Parent thread: (none - new thread; no thread of lineage openrouter :: meta/muse-ember-1.1:free in this task's ledger). Result thread: (unknown) (source: unknown).
Brief: `.collab/ember-trial/handoffs/03-claude-ember-light-review-2.md` (sha256 0d6fbc81ee6a). Reviewed: efd0e04, base efd0e04ac83cdf08d87d871851e046ac180443c2, tree sha256 ecc13f7fa9b3, 0 changed files.
Bridge outcome: usable reply. Wall time: 35.3 s. Tokens: in 13211 (cached 0), out 6905, reasoning 5494.
Engine turns: 1.
Warnings: reply normalised: duplicate key schema_version with identical values removed; evidence: object wrapped in an array; evidence: object wrapped in an array; the reviewer's own text: handoffs/04-http-ember-light-review-2.original.json.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Two major defects break stated invariants 2 and 3 (asymmetric total-mismatch check and control characters not rejected), each contradicting its own test. Findings: 0 blocker, 2 major, 0 minor, 0 note (F04-1..F04-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/04-http-ember-light-review-2.reply.json`.
Raw event stream: `handoffs/04-http-ember-light-review-2.events.jsonl`.
Verbatim reply follows.

---

# Light review: ranking-table download (C3 0.2.19)

Verdict: **HOLD** — two invariant-breaking defects in `.collab/ember-trial/artifacts/ranking.rs`.

## Findings

**F1 (major) — A later page reporting a *smaller* total does not fail.** Invariant 2 requires any page announcing a different total to fail (`.collab/ember-trial/artifacts/ranking.rs:17-20`, `:151-153`). The latch at `.collab/ember-trial/artifacts/ranking.rs:142` only fails when `t < p.total`; a decreased total falls through to `Some(t) => t` at `:149` and is accepted. E.g. page 1 total 200, page 2 total 100 with 100 rows: `want` is computed from the latched 200, passes, and the download finishes and writes. This contradicts the test at `:672-688`, which expects `Failed` for both directions. Fix: fail on `t != p.total`.

**F2 (major) — `clean_text` does not reject control characters.** The doc at `.collab/ember-trial/artifacts/ranking.rs:266-267` and invariant 3 require names/organisations free of control characters (ANSI escape explicitly included), but `:269` only rejects `'\0'`. Interior ESC (`Evil\u{1b}[2J model`, `:761`), newline (`bad\nline`, `:762`) and BEL in an organisation (`a\u{7}b`, `:774`, expected to become `""` per `:791-792`) all pass and are written to `arena.json`, and the hostile-row test's no-control assertion at `:796` cannot hold. Fix: reject when any character `is_control()` (which includes NUL).

No other in-file defect found against invariants 1–4: the loop otherwise ends only at the latched total with exact per-page row counts (`:153-165`, `:171-173`), ratings are finite/range-checked (`:231`, `:276-278`), row count is capped via the first-page total check (`:134-140`) and dedup/filter/`MIN_ROWS` in `finish` (`:287-299`), and the write is tmp-then-rename with the old file untouched on failure paths (`:320-332`). In-file, the request URL carries only dataset/offset/length parameters (`:39`, `:120`).

---

### Findings

- **F04-1** [major] `.collab/ember-trial/artifacts/ranking.rs:142` - A later page announcing a smaller num_rows_total than page 1 is silently accepted instead of failing the download, breaking invariant 2. Trigger: Page 1 reports total 200 (100 rows returned); page 2 reports total 100 with 100 rows. The guard `Some(t) if t < p.total` is false (200 < 100 is false), falls through to `Some(t) => t`, want=100 passes, offset reaches the latched 200, and finish() writes the table. Evidence: read-code: Only an increased total fails; a decreased or otherwise different total is accepted and paging continues against the latched first-page total. The companion test case at lines 671-679 expects Failed for 'a total of 200, then 100' and would not pass against this code.
- **F04-2** [major] `.collab/ember-trial/artifacts/ranking.rs:269` - clean_text rejects only NUL, not control characters generally, so ANSI escapes, newlines and BEL survive into kept names and organisations and are written to arena.json, breaking invariant 3. Trigger: A kept overall row with model_name containing an interior ESC (\u{1b}[2J) or newline, or organization containing BEL (\u{7}); clean_name/clean_org return Some(trimmed) because the only rejected character is '\0'. Evidence: read-code: clean_text checks `raw.chars().any(|c| c == '\0')` despite its doc at lines 266-267 requiring no control character, ANSI escape included. The hostile-row fixtures at lines 761-762 and 773-776 expect such rows dropped (and the org reduced to "") and assert no control characters at lines 793-796; the current predicate lets them through.

### Prior findings

_(none)_

## Verdict: HOLD

Two major defects break stated invariants 2 and 3 (asymmetric total-mismatch check and control characters not rejected), each contradicting its own test.

### Blockers

_(none)_

### Unproven scenarios

- Enforcement inside web::keyless_get_capped and Env::http_get (status handling, PAGE_CAP byte cap, redirects, absence of cookie/Authorization headers on the wire) is not shown in this file; only the call site at ranking.rs:121 and the FakeHttp header-count assertion in tests are visible.
- Reader-side behaviour of crate::router::arena::load_from (whether it independently re-rejects control characters or over-cap rows) is not in evidence; the writer-side invariant violations above stand regardless.
- Concurrent refresh() invocations sharing the fixed arena.json.tmp name (ranking.rs:324) and crash/power-loss durability beyond tmp-then-rename were not assessed against any stated concurrency requirement.

### First-run checklist (observable)

_(none)_
