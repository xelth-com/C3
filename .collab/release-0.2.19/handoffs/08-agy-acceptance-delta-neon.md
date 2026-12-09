# Handoff 08 - Gemini (agy): acceptance-delta-neon

Date: 2026-12-10 00:31 local. Author: Gemini (agy) (model gemini-4-neon-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-neon-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (usable reply 34 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 1 of 33 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: 3ae2111b-cc34-4bcb-afeb-ee12b10d86e7.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-neon-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-597acad4c73c4c45824897af6bfd3aee` of HEAD 8a715bc98e05811ddc90d4e0e3796e3a006c47f2 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `02e7ab19-4d95-4865-9897-472d186bc86e` (source: events).
Brief: `.collab/release-0.2.19/handoffs/07-claude-acceptance-delta.md` (sha256 35217391fb2c). Reviewed: 8a715bc, base 8a715bc98e05811ddc90d4e0e3796e3a006c47f2, tree sha256 e71ff5017965, 0 changed files.
Bridge outcome: usable reply. Wall time: 296.6 s. Tokens: in 155345 (cached 1097416), out 32392, reasoning 25211.
Engine turns: 1.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - F05-1, F05-2, F06-1, and F06-4 are cleanly closed with unit/CLI tests and accurate CHANGELOG entries, with no blocking defects remaining for v0.2.19. Findings: 0 blocker, 0 major, 1 minor, 1 note (F08-1..F08-2, tracked in `findings.json`). Structured reply: `handoffs/08-agy-acceptance-delta-neon.reply.json`.
Raw event stream: `handoffs/08-agy-acceptance-delta-neon.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT**

### 1. Are F05-1 and F05-2 closed? Lab-agreement edge cases and roster models

Both **F05-1** and **F05-2** are closed by `e914b12..8a715bc` and its tests (along with **F06-1** and **F06-4**).

- **F05-1 (`crates/c3/src/maintain/ranking.rs:125-188, 514-586`):** `parse_page` returns `Page { kept, total, raw }` and rejects `rows.len() > PAGE_ROWS` (100); `refresh` stops on `offset >= t || p.raw == 0` rather than `kept.len() == 0`. `a_page_without_an_overall_row_does_not_end_the_download` proves an all-`coding` middle page no longer aborts pagination.
- **F05-2 (`crates/c3/src/router/arena.rs:59, 362-394, 449-466, 750-757`):** `agreed_lab_words` requires the board row's `org` to agree with one of the entry's labs (aliases `moonshot`/`kimi` and `zai`/`zhipu`) and strips only that lab's words; rows without an `org` or entries without a lab get exact keys only. Cross-lab pairing is eliminated.
- **Roster models verified against `crates/c3/tests/fixtures/arena_webdev_2026-12-08.json`:**
  - *Kimi K3.1 Pro* (`k3.1-pro`, `kimi-code/k3.1-pro`): `model_lab` yields `moonshot`, agreeing with `org: "moonshot"` via `("moonshot", "kimi")` -> `Kimi K3.1 Pro (Max)`.
  - *Gemini 4 Neon* (`gemini-4-neon-high`): direct match on stripped key `gemini4neon` -> `Gemini 4 Neon (xHigh)`.
  - *GLM-5.4* (`GLM-5.4` or `zai-glm-5-4`): direct match on `glm54`, or lab retry via `("zai", "zhipu")` -> `GLM-5.4 (Max)`.
  - *Qwen4-Max* (`qwen4-max`): direct match on `full` key `qwen4max` -> `Qwen4-Max (xHigh)`.
  - *MiMo-V2.6-Pro* (`mimo-v2.6-pro`): direct match on `full` key `mimov26pro` -> `MiMo-V2.6-Pro`.
- **Same-lab nuance (finding #2, note):** in the lab retry (`arena.rs:447-466`), `prefix_forms(&mk.full)` and `prefix_forms(&mk.stripped)` are pooled together with `effort = &mk.effort`, unlike the direct pass which prefers `mk.full` before `mk.stripped`. No pair on the 2026-12-08 board triggers this.

### 2. Does the pagination change open a new problem?

- **Endless loop / reading past `MAX_PAGES`:** No. The loop is bounded by `0..MAX_PAGES` (40), `TOTAL_BUDGET` (120 s), `t > MAX_PAGES * PAGE_ROWS` (4000), and `rows.len() <= PAGE_ROWS` (100).
- **Truncated table written as good (finding #1, minor):** Not newly opened by this delta, but preserved and now tested (`ranking.rs:129-142, 570-583`): if the server returns `rows: []` (`p.raw == 0`) while `offset < t`, or a short non-final page (`0 < p.raw < PAGE_ROWS`, skipped by `offset += PAGE_ROWS`), or grows `num_rows_total` after page 1, `refresh` calls `finish()` and overwrites a valid `arena.json` whenever earlier pages already yielded >= 20 `overall` rows. Normal HF responses are unaffected, so this is non-blocking for 0.2.19.

### 3. Does `CHANGELOG.md` 0.2.19 claim only what the code shows?

Yes. The updated entries (`CHANGELOG.md:15, 17-18`) match the implementation: `--panel-order roster` picks `found.passed[0]` without drawing (`panel/run.rs:3150-3166`), the lab-agreement and alias rules match `arena.rs:59, 362-466`, pagination rules match `ranking.rs:136-188` (with the minor tension noted in finding #1 regarding untrusted truncation), and unmarked `c3 maintain` omits stored `ranking table` notes (`maintain/mod.rs:2019-2026`).

**Scope not read/run:** Read-only review; tests and live HF download were not executed, and untouched pre-delta subsystems outside the cited files were not re-read.

## Requested checks

- **RC1** (F05-1, F05-2, F06-1, F06-4): Run `cargo test -p c3 maintain::ranking router::arena panel::run::acceptor_tests; cargo test -p c3-cli --test maintain --test acceptor_routing` in the repository root (read-only / workspace build). Settled when all new and updated tests pass with 0 failures (budget: <= 3 min).
- **RC2** (F05-1, live contract): Run `c3 maintain --models` against a temporary marked roster with default `C3_MODEL_RANKING` (workspace-write / network). Settled when output prints `ranking table: <N> rows of the Arena coding board of <YYYY-MM-DD> written` with `N >= 100` and `c3 router explain --purpose acceptance` resolves all marked acceptors (budget: <= 60 s).

---

### Findings

- **F08-1** [minor] `crates/c3/src/maintain/ranking.rs:129`, `crates/c3/src/maintain/ranking.rs:140` - ranking::refresh writes a truncated or torn Arena table as Refresh::Written (overwriting a valid prior arena.json) when a multi-page response yields an empty page before num_rows_total (p.raw == 0 with offset < t), a short non-final page (0 < p.raw < PAGE_ROWS skipped by offset += PAGE_ROWS), or a num_rows_total that increases after page 1, whenever earlier pages already contained at least MIN_ROWS (20) overall rows. Trigger: A multi-page HF datasets-server response where page 0 has >= 20 overall rows and num_rows_total > 100, followed by either an empty page (rows: []), a short non-final page (0 < rows.len() < 100), or a higher num_rows_total on page 2. Evidence: read-code: total is latched only on page 1 via total.get_or_insert(p.total); offset always increments by PAGE_ROWS regardless of p.raw; and if offset >= t || p.raw == 0 immediately returns finish(dir, now, kept) instead of failing on premature p.raw == 0.; read-code: The new test explicitly asserts Refresh::Written { rows: 25 } when page 0 returns 25 rows with num_rows_total: 300 and page 1 returns [] with num_rows_total: 300. Verify: Add unit test cases in crates/c3/src/maintain/ranking.rs with an existing arena.json on disk for (a) page 0 with 25 overall rows and total 300 followed by page 1 with rows: [], (b) page 0 with 50 rows and total 200, and (c) total changing from 100 to 200 across pages; verify Refresh::Failed and byte-identical old arena.json. Remedy: Verify p.total == t on subsequent pages, fail with Refresh::Failed if p.raw == 0 while offset_before < t (or if p.raw < (t - offset_before).min(PAGE_ROWS)), and update the short-page test and CHANGELOG wording so inconsistent or truncated pages leave the prior arena.json untouched.
- **F08-2** [note] `crates/c3/src/router/arena.rs:447` - In router::arena::match_row, the lab-retry pass pools prefix_forms(&mk.full) and prefix_forms(&mk.stripped) together and sets effort = &mk.effort unconditionally, whereas the direct pass checks mk.full before falling back to mk.stripped. If a same-lab model whose name genuinely ends in an effort word (e.g., -max) requires lab-prefix stripping and the board contains both <base>-Max and <base> (Max) under that same org, the effort variant of <base> can beat <base>-Max. Trigger: A roster model needing lab-prefix stripping whose real name ends in an effort suffix (e.g., zai-glm-5-max with lab zhipu) against a board containing both GLM-5-Max (org zai) and GLM-5 (Max) (org zai). Evidence: read-code: Direct pass (lines 441-446) runs direct(&mk.full) first and only tries direct(&mk.stripped) with effort = &mk.effort when full hits are empty; lab-retry pass (lines 447-466) combines both prefix_forms(&mk.full, &words) and prefix_forms(&mk.stripped, &words) into mine in one pass with effort = &mk.effort. Verify: Add a unit test in crates/c3/src/router/arena.rs with synthetic same-org rows GLM-5-Max (rating 1600) and GLM-5 (Max) (rating 1700), call match_row for zai-glm-5-max with lab zhipu, and verify GLM-5-Max is returned. Remedy: Mirror the direct pass in the lab retry: match prefix_forms(&mk.full, &words) first (leaving effort empty) and only fall back to prefix_forms(&mk.stripped, &words) with effort = &mk.effort when full-key lab-retry hits are empty.

### Prior findings

- F02-1 - fixed - run_report in crates/c3/src/maintain/mod.rs:2011-2018 now checks roster.active_entries().any(|e| e.acceptor) before calling arena::load or printing the status line.
- F02-2 - fixed - crates/c3/src/providers.rs:2882 appends acceptor_draw_note(&ctx.roster) to the `would select` line for marked rosters; verified by acceptor_routing.rs:293.
- F02-3 - fixed - crates/c3/src/router/arena.rs:161-272 enforces MAX_FILE_BYTES (8 MiB), MAX_ROWS (4000), clean_name, clean_org, clean_text on metadata, and rating_ok (300..=4000); tested by the_reader_applies_the_download_rules.
- F03-1 - fixed - Resolved together with F02-2 via acceptor_draw_note(&ctx.roster) in crates/c3/src/providers.rs:2882.
- F03-2 - fixed - crates/c3/src/cli/router.rs:580-597 now resolves models via ResolvedModels (falling back to e.model only if unresolved); tested by router_explain_matches_an_acceptor_row_on_its_resolved_model.
- F03-3 - fixed - crates/c3/src/router/arena.rs:161-253 validates metadata strings via clean_text, rejects fetched_at > 1 day in the future, and enforces MAX_FILE_BYTES; tested by the_reader_applies_the_download_rules.
- F03-4 - fixed - Resolved together with F02-1 and F06-4 in crates/c3/src/maintain/mod.rs:2011-2026.
- F03-5 - fixed - crates/c3/src/panel/plan.rs:1414 now records ext.c3.seating whenever lab_rule && (labs_shared || tier_seated || acceptor_tier).
- F03-6 - fixed - Spec/doc contradiction resolved: crates/c3/src/router/arena.rs:23-27, 405-407 and CHANGELOG.md:17 explicitly specify that an unlisted effort level of the same model takes its highest-rated variant row, pinned by test at lines 787-791.
- F03-8 - fixed - crates/c3-cli/tests/acceptor_routing.rs:438-507 adds the_ranking_table_weighs_the_acceptor_draw (with arena.json) and an_acceptor_standing_in_for_an_available_primary_is_never_drawn.
- F05-1 - fixed - crates/c3/src/maintain/ranking.rs:125-188 uses Page { kept, total, raw } and terminates on offset >= t || p.raw == 0 instead of kept.len() == 0, with 3-page test a_page_without_an_overall_row_does_not_end_the_download.
- F05-2 - fixed - crates/c3/src/router/arena.rs:362-394, 449-466 replaces lab_words with agreed_lab_words requiring org/lab agreement (aliases moonshot/kimi, zai/zhipu), rejecting empty org/labs from retry, with all negative and positive tests added.
- F06-1 - fixed - crates/c3/src/panel/run.rs:3150-3166 honors --panel-order roster by returning found.passed[0] with a no-draw line, covered by panel_order_roster_takes_the_first_available_acceptor and documented in CHANGELOG.md:15.
- F06-4 - fixed - crates/c3/src/maintain/mod.rs:2019-2026 filters out stored notes starting with `ranking table` when !acceptors, tested in crates/c3-cli/tests/maintain.rs:2464-2472 and documented in CHANGELOG.md:18.

## Verdict: ACCEPT

F05-1, F05-2, F06-1, and F06-4 are cleanly closed with unit/CLI tests and accurate CHANGELOG entries, with no blocking defects remaining for v0.2.19.

### Blockers

- **F05-1** (prior, fixed) `crates/c3/src/maintain/ranking.rs:131` - `ranking::refresh` stops paginating the Hugging Face datasets-server split as soon as any page yields zero filtered `overall` rows (`got == 0`), because `parse_page` returns the filtered `Vec<Kept>` rather than the raw JSON `rows` length. On a multi-page split where any 100-row page contains only non-`overall` categories (or dropped rows), the download terminates early—either failing with `no usable row` or silently writing a truncated or older-date `arena.json` (overwriting a good prior file whenever >= 20 `overall` rows appeared on earlier pages).

### Unproven scenarios

- Compilation and test execution of commit 8a715bc (cargo test was not run in this read-only consultation).
- Live Hugging Face datasets-server response pagination and schema for lmarena-ai/leaderboard-dataset (webdev/latest) against the current split.
- End-to-end matching of the operator's real marked roster against a freshly downloaded live arena.json.

### First-run checklist (observable)

- [ ] c3 maintain --models on an acceptor-marked roster prints `c3 maintain: ranking table: <N> rows of the Arena coding board of <YYYY-MM-DD> written` with N >= 100 (no `not updated` fallback), and `c3 maintain` prints `ranking table: Arena coding board of <YYYY-MM-DD>, fetched <YYYY-MM-DD>, <N> rows`.
- [ ] c3 router explain --purpose acceptance prints a matched board row (`row "..." <rating>`) and expected rank factor for each marked acceptor (Kimi K3.1 Pro, Gemini 4 Neon, GLM-5.4, Qwen4-Max, MiMo-V2.6-Pro) with no unexpected `no row` or cross-lab mismatch, followed by the `Arena leaderboard dataset (lmarena-ai/leaderboard-dataset, CC BY 4.0)` source line.
- [ ] c3 consult --purpose acceptance --panel-order roster --dry-run prints `roster: first available acceptor in roster order (acceptance purpose, --panel-order roster) picked ... (no draw)` and selects the first available acceptor in roster order.
- [ ] c3 consult --purpose acceptance --panel-seed s1 --dry-run prints `roster: acceptor draw (acceptance purpose) picked ... (weight ... = rank ... x budget ..., <k> acceptors; Arena coding board of <YYYY-MM-DD>)` rather than `equal ranks`.
- [ ] c3 maintain with an unmarked roster prints neither a `ranking table:` status line nor any `- ranking table...` note carried over from an earlier marked pass.
