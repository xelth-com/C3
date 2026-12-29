# Handoff 02 - Kimi (kimi): diff-review

Date: 2026-12-27 22:22 local. Author: Kimi (kimi) (model kimi-code/k3.2-flash, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/k3.2-flash [kimi] (provider from -Provider, model from -Model; engine kimi (/home/radxa/.local/bin/kimi); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (~/.kimi-code/credentials) - Kimi Code plan (managed oauth).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 40 of 41 for -Provider kimi (nothing applied).
Effort: nothing sent (requested max, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: 5c4fe92d-bb71-4c02-83b3-02bb59d9f6fa.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file /tmp/codex-consult-prompt-f9c8ac40032542f2b20d90b8affa4ff0.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/k3.2-flash` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-4084ed0f74664b4b8929c3651ccd4666` of HEAD 2effa45781f4b5bd6e614fc779e09f563c02705f (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `session_a94c0def-7396-41e8-95ec-7f5f9b66c528` (source: events).
Brief: `.collab/closure-mark-030/handoffs/01-claude-closure.md` (sha256 5dc97b637141). Reviewed: 2effa45, base 2effa45781f4b5bd6e614fc779e09f563c02705f, tree sha256 e356270c269f, 0 changed files.
Bridge outcome: usable reply. Wall time: 63.7 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All four earlier findings are closed in the checked-out code with matching tests, and the fixes introduce no new defects. Findings: none. Structured reply (prompt-only transport): `handoffs/02-kimi-diff-review.reply.json`.
Raw event stream: `handoffs/02-kimi-diff-review.events.jsonl`.
Verbatim reply follows.

---

Read at HEAD (containing `a88b61f`). Per the consultation's read-only rule I ran no shell commands, so I could not execute `git diff 879672d a88b61f`; I read the resulting code, call sites, docs and tests directly. Builds and tests were not run, as requested.

1. **Major — `--mark` took the directory from the id inside `run.json`: CLOSED.**
   - `run_mark` (`crates/c3/src/work/mod.rs:5149-5157`) resolves `--id` with `pick_run_matching`, then takes `run_id` from the matched directory's file name (`rec_root.path().file_name()`), not from `rec.id`.
   - `mark_run` (`crates/c3/src/work/isolate/mark.rs:100-104`) opens that exact child directory (`work_root.open_child_root(Path::new(run_id), false)`) and reads it via `read_record_for_root`, which rejects a `run.json` whose `task` or `id` differs from the directory (`crates/c3/src/work/record.rs:406-413`). It also refuses a generation mismatch with the ledger row (`mark.rs:118-122`) and writes back through that contained root (`mark.rs:159`).
   - Covered by the forged-`run.json` test in `crates/c3-cli/tests/work_isolate.rs:9923-9941`: marking `03-zai` (whose `run.json` names `01-zai`) fails with "claims identity" and leaves both files untouched.

2. **Minor — a mark that only the ledger has was not shown: CLOSED.**
   - `LedgerMarks::read` and `fill` (`crates/c3/src/work/isolate/mark.rs:40-73`) load `(task, run_id) -> (generation, mark)` for this collaboration identity from the trusted ledger and fill `rec.coordinator_mark` when `run.json` lacks one and the generation matches (or `run.json` has an empty generation).
   - `--status` / `--wait` apply it to every run with a record before both JSON and text rendering (`crates/c3/src/work/detach.rs:509-514`, rendered at `detach.rs:627` and serialized at `detach.rs:734`).
   - `--record` reads `LedgerMarks` and passes it to `aggregate_with_marks` (`crates/c3/src/work/mod.rs:5416-5417`), which fills each scanned record by its task and directory names (`crates/c3/src/work/arena.rs:343-348, 375`). `--recommend` still uses `aggregate_arena` with empty marks (`arena.rs:338`) and does not read marks.
   - Covered by `a_mark_only_the_ledger_has_is_read_from_there` (`mark.rs:234-274`), checking status fill, generation mismatch, and `--record` counts.

3. **Minor — daily windows counted as weekly in `spare_windows`: CLOSED.**
   - `spare_windows` now requires `w.period_secs >= WEEKLY_SECS` where `WEEKLY_SECS = 6.0 * 86_400.0` (`crates/c3/src/budget/mod.rs:289-307`), excluding daily and 5-hour windows for both `unspent_window` and `expiring_window`. Six days leaves tolerance for rounded period lengths while excluding 24h.
   - Both `unspent_window`'s docs/tests (`crates/c3/src/budget/tests.rs:1804-1809`, also `!is(daily)` for `unspent_window`) and `docs/work-mode.md:367, 371` agree that only weekly/monthly windows qualify, so sharing the filter is consistent. Test asserts `expiring_window` is `None` for a daily window.

4. **Note — `--recommend` gave "expires soonest" when it was not the reason: CLOSED.**
   - `goes_before` (`crates/c3/src/work/arena.rs:699-717`) checks roster order before `chosen` for another active, same-tier worker with a worker engine and role that is neither OUT nor escalated (using the same `effective_stats_for_candidate` inputs as selection). The reason suffix is appended only when `goes_before` holds (`arena.rs:806-811`).
   - Because selection iterates the sorted candidates and stops at the first healthy one of a tier, any qualifying earlier roster entry that survives sorting after `chosen` does so only because of the allowance ordering; if an earlier healthy entry had an equal or better allowance it would have been chosen instead. The logic is sound, including the `out_providers` and rework-escalation cases.
   - Tests cover all-negative cases (first in roster, predecessors OUT or unhealthy) and positive cases (`crates/c3/src/work/arena.rs:1320-1337`), plus JSON `allowance` remaining present.

**Did a fix bring something new?** None found. `unspent_window` sharing `spare_windows` already matched its own tests and docs; `LedgerMarks` prefers an existing `run.json` mark by design (explicitly tested at `mark.rs:261-262`); fallback selection after escalations keeps a non-allowance reason (`arena.rs:862-863`).

Not read: full `git diff` range (shell commands disallowed); unrelated parts of `mod.rs` and `arena.rs`.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

All four earlier findings are closed in the checked-out code with matching tests, and the fixes introduce no new defects.

### Blockers

_(none)_

### Unproven scenarios

- Behavior of `LedgerMarks` and `run_mark` verified by code reading only; unit and integration tests were not executed (brief forbids builds/tests).
- Exact hunk scope of `879672d..a88b61f` not inspected via git because shell commands were disallowed in this consultation.

### First-run checklist (observable)

_(none)_
