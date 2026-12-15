# Handoff 06 - MiniMax (mcode): acceptance-minimax

Date: 2026-12-09 23:59 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.5.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.5).
Preflight: ok: signed in (usable reply 17 min ago).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: 47722ba1-9993-4ea9-878f-e7b08beada5b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-acaeda1fe5584839a2450be39f2d2eba` of HEAD e914b1229460e2b9403b1c3d074e0d810c666301 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_f13b396e81844e2db84ad0c4ebef1134` (source: events).
Brief: `.collab/release-0.2.19/handoffs/04-claude-acceptance.md` (sha256 7d2ad93c72ed). Reviewed: e914b12, base e914b1229460e2b9403b1c3d074e0d810c666301, tree sha256 23d04d572026, 0 changed files.
Bridge outcome: usable reply. Wall time: 511.5 s. Tokens: in 126606 (cached 4000684), out 27780, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every earlier blocker-class finding is closed in the code and covered by a test, the four invariants hold on the paths I read, and the residual issues are minor or note-level. Findings: 0 blocker, 0 major, 3 minor, 1 note (F06-1..F06-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-mcode-acceptance-minimax.reply.json`.
Raw event stream: `handoffs/06-mcode-acceptance-minimax.events.jsonl`.
Verbatim reply follows.

---

# 0.2.19 acceptance review (`f386849..e914b12`)

**Verdict: ACCEPT.** No blocker. Four minor/note findings below. This was a read-only review: no command was run, so the first-run checklist is the gate before an exit code 0 is believed.

## 1. I1 — a roster without the marks

Every new path sits behind an acceptor or stand-in guard, and I checked each one.

- **Consult:** `acceptors = standing && roster.active_entries().any(|e| e.acceptor)`; only then is the table loaded and `route_acceptor_default` called (`consult/orchestrate/mod.rs`, patch 1863-1907). The walk was refactored into `walk_gate` with the gates in the same order and the same reasons (`providers.rs:755`).
- **Panel:** the acceptor tier needs an eligible acceptor (`panel/plan.rs`, `acceptor_idx`); `arena_rating` is filled only when a member is an acceptor (`panel/run.rs:3355`). `invoke_lab_draw_tiered` with `UpperTier::weighty` reproduces the old single tier pick (one loop turn, unchanged weights and exploration).
- **`c3 providers` / `router explain`:** `routing_marks` and `acceptor_draw_note` return `""` for an unmarked roster; the table is read only for a standing purpose with an acceptor (`cli/router.rs:1669`). The `not_checked` retain cannot drop a mark for an unmarked roster.
- **`c3 maintain`:** both the download and the report line are guarded (`maintain/mod.rs:2011`, `:2013-2016`) — F02-1/F03-4 closed, with a test.

Residual: a stored note from an earlier marked pass still prints (finding #4).

## 2. I2/I3 — stand-ins and on-request

No path seats a stand-in beside a running primary. `walk_gate` ends with the stand-in rule; `panel_members` applies `apply_stand_in_rule` before the light stand-in; the acceptor candidates run through `walk_gate`. Release needs the primary refused or unavailable (`primary_outage`, `providers.rs:840`); reserve, on-request, gates, the coordinator's lab and inactive never release. `--panel-all` keeps the hold with its own wording. On-request is judged first in `walk_gate`, and `apply_stand_in_rule` leaves kind `request` untouched, so an on-request stand-in is never released. Naming it runs it: `panel_members_of` skips the rule for named positions, and `prepare` re-admits kind `standin` for required entries.

## 3. I5/I6 — the table

`parse_table` now applies the download's rules (format 1, clean metadata, `fetched_at` at most a day ahead and at most 35 days old, 4000 rows, 8 MiB, rows with a clean name/org and a rating in 300..4000), and reasons never quote the file. The download writes a fixed path atomically, caps pages and size, and keeps the old file on any failure. Matching: exact `ext.c3.arena`, else normalised keys; the only fuzziness is one lab word stripped from the front of either key. Same model at an unlisted effort takes its highest-rated variant — documented, not a cross-model match (F03-6 closed as designed).

## 4. CHANGELOG vs code and tests

The claims match what I read. Two small over-claims: "a panel on a standing purpose seats the acceptors first" holds only when the one-per-lab rule is on (not `--panel-all`, not plugin-compat), and "without an active acceptor it neither prints the line nor reads the file" ignores the stored note (finding #4).

## Findings

1. **minor** — the acceptor draw ignores `--panel-order roster`; the routed bare default honours it.
2. **minor** — `c3 providers` now probes a stand-in's primary (an extra preflight that may start an engine CLI).
3. **note** — an inactive primary never releases its stand-in.
4. **minor** — a stored ranking note still prints for a roster whose marks were removed.

## Requested checks

- **RC1** (workspace-write, ~15 min): `cargo test -p c3 -p c3-core` and `cargo test -p c3-cli --test acceptor_routing --test maintain` in the repository root; any failure blocks the tag.
- **RC2** (read-only, 2 min): on a marked roster, `c3 consult --purpose acceptance --panel-order roster --panel-seed s1 --dry-run` twice; if the pick is not the first available acceptor, finding #1 is confirmed.
- **RC3** (read-only, 2 min): with a stand-in at position 1 and its primary at position 2, run `c3 providers` with process logging; an extra engine CLI start for the primary confirms finding #2.
- **RC4** (read-only, 3 min): run `c3 maintain --models` on a marked roster, remove the marks, run `c3 maintain`; a `ranking table` note line confirms finding #4.
- **RC5** (read-only, 5 min, one network request): one real `c3 maintain --models` against the datasets server; check the written `arena.json` has format 1, at least 20 rows and one publish date.

---

### Findings

- **F06-1** [minor] `crates/c3/src/panel/run.rs:3063`, `crates/c3/src/panel/run.rs:2930` - route_acceptor_default always draws with the seeded weighted pick and never reads o.panel_order, while the routed bare default (route_single_default) passes --panel-order through to select_panel_routing_with; on a marked roster `c3 consult --purpose acceptance --panel-order roster` therefore still draws by weight instead of taking the first available acceptor, and neither the CHANGELOG nor the consult skill says so. Trigger: A roster with two or more available acceptors; `c3 consult --purpose acceptance --panel-order roster --panel-seed s1 --dry-run`. Evidence: read-code: The function builds Candidate values and calls routing::weighted_pick(&candidates, &seed, 1, 0.0); o.panel_order is never read in it.; read-code: route_single_default computes `order` from o.panel_order and passes it to select_panel_routing_with. Verify: Run the command in RC2 on a two-acceptor roster and compare the picked reviewer with the first available acceptor. Remedy: Either honour `roster` order in route_acceptor_default (first available acceptor) or state in the CHANGELOG, the README and the consult skill that the acceptor draw is always weighted and ignores --panel-order.
- **F06-2** [minor] `crates/c3/src/providers.rs:1872`, `crates/c3/src/providers.rs:840` - The `c3 providers` 'would select' walk now calls primary_outage(p, false) for every stand-in whose own verdict is available, which runs the primary's preflight (an engine CLI start such as `--version` / `mimo models`, or a vendor read) even when the walk would have stopped at that entry; a display command starts a process it did not start in 0.2.18. Trigger: A roster whose stand-in precedes its primary in roster order, both available; run `c3 providers`. Evidence: read-code: Inside `if verdict.state == "available"`, a stand-in entry calls self.primary_outage(p, false), which re-runs entry_launch_block, entry_identity, preflight and plan_verdict for the primary.; read-code: With skip_preflight false it calls self.preflight(...) and self.plan_verdict(...), the same calls the walk makes for an entry it is about to seat. Verify: RC3: with process logging, compare the engine CLI starts of `c3 providers` before and after the patch on such a roster. Remedy: Judge the primary from the recorded health and the launch block only on the display path (a `no_network` / recorded variant of primary_outage), or accept the extra probe and say so in the CHANGELOG.
- **F06-3** [note] `crates/c3/src/providers.rs:840` - primary_outage returns None for an inactive primary, so an operator who marks a primary `ext.c3.inactive` permanently holds its stand-in: the stand-in is never released automatically, although the primary can never run. This is documented in the CHANGELOG as intended policy, but it is the one case where 'the primary is out' is true and the stand-in still does not run. Trigger: A roster with stands_in_for whose primary is set inactive; a bare consult or panel on any purpose. Evidence: read-code: `if e.inactive { return None; }` comes before the launch-block and preflight judgement, so no outage is ever reported for an inactive primary.; read-code: The text lists `inactive` among the policy holds that do not release the stand-in. Verify: Mark a primary inactive in a two-entry roster and run `c3 consult --purpose acceptance --dry-run`; the stand-in is skipped with the stand-in reason. Remedy: Either treat an inactive primary as an outage for the stand-in rule, or warn in the roster documentation that a stand-in of an inactive entry never runs automatically.
- **F06-4** [minor] `crates/c3/src/maintain/mod.rs:2018` - The ranking note a marked pass stored in `model_notes` is printed by `c3 maintain` for every roster, so after the operator removes the acceptor marks the report of an unmarked roster still shows ` - ranking table: N rows of the Arena coding board of <date> written` (or `ranking table not updated (...)`) until the next pass overwrites the notes; the CHANGELOG's 'without an active acceptor it neither prints the line nor reads the file' is true only of the status line. Trigger: One `c3 maintain --models` on a marked roster, then the marks removed, then `c3 maintain`. Evidence: read-code: The status line is guarded by `roster.active_entries().any(|e| e.acceptor)`, but the following `for n in &s.model_notes` loop prints every stored note unconditionally.; read-code: The new test asserts exactly this: with the roster unmarked again the report has no ` ranking table: ` status line but still contains ` - ranking table: 25 rows of the Arena coding board of 2026-12-08 written`. Verify: RC4. Remedy: Filter stored notes that start with `ranking table` when the roster marks no active acceptor, or reword the CHANGELOG to say that only the status line is suppressed.

### Prior findings

- F02-1 - fixed - run_report prints the status line and reads arena.json only when `roster.active_entries().any(|e| e.acceptor)` (maintain/mod.rs:2011-2016); the maintain test asserts no line and no request for an unmarked roster.
- F02-2 - fixed - `acceptor_draw_note` appends '; acceptance and core-contract draw an acceptor first (c3 router explain --purpose acceptance)' to the would-select line, and only for a roster with an active acceptor (providers.rs:2659); unit and e2e tests cover both cases.
- F02-3 - fixed - parse_table/table_row now enforce clean names and orgs, ratings 300..4000, an 8 MiB cap, 4000 rows and clean metadata, so a hand-edited arena.json can no longer put a control character or an unbounded rating into `c3 router explain`.
- F03-1 - fixed - Same fix as F02-2: the would-select line now says the standing purposes draw an acceptor first, and the rows carry `[acceptor]` / `[stand-in for #n]`.
- F03-2 - fixed - seat_marks returns the resolved identity models and acceptor_lines matches rows on them, falling back to the declared model only when the identity does not resolve (cli/router.rs:289-294, 1725); e2e test 8 covers a codex entry without `model`.
- F03-3 - fixed - Metadata strings are cleaned, a `fetched_at` more than a day ahead is refused and the file size is capped in load_from; the staleness rule still applies.
- F03-4 - fixed - Same guard as F02-1, plus the maintain test that re-reads the report after the marks are removed.
- F03-5 - fixed - The record now keeps `ext.c3.seating` whenever the acceptor tier was in force (`lab_rule && (labs_shared || tier_seated || acceptor_tier)`), with `tier_kind` and `tier_weights`, and replay reads them; a plan test replays the tier-in-force-without-a-seat case.
- F03-6 - fixed - Accepted as designed: the module doc and the CHANGELOG now state that the same model at an effort the board does not list takes its highest-rated variant row, and that different models never match. Only the lab-word retry is fuzzy, and it can only join names that differ by a lab word.
- F03-8 - fixed - The weighting is now exercised: a unit test tallies 2000 draws of acceptor_weights + weighted_pick (80/20 and 20/80 shares), a unit test draws through route_acceptor_default with the shipped fixture, and e2e tests 6 and 7 cover a real arena.json and an acceptor that is also a stand-in. The e2e test still does not assert that the lower-ranked acceptor is ever picked, but the frequency test would fail for constant weights.

## Verdict: ACCEPT

Every earlier blocker-class finding is closed in the code and covered by a test, the four invariants hold on the paths I read, and the residual issues are minor or note-level.

### Blockers

_(none)_

### Unproven scenarios

- No test was executed in this consultation (read-only, no shell): the Windows-only e2e suite and all unit tests are unverified by me.
- Linux behaviour of the e2e suite (the acceptor/stand-in tests are `#![cfg(windows)]`).
- The real download against the live Hugging Face datasets server: pagination, `num_rows_total`, redirect policy and the actual row names of the current board.
- Matching of the operator's real roster models against the live board (only the shipped 2026-12-08 fixture is covered).
- `--skip-preflight` combined with acceptors and stand-ins (primary_outage returns None, so no stand-in is released).
- `--panel-all` and plugin-compat on a standing purpose, where the acceptor tier is not in force.
- The yearless quota reset and the Gemini 4 telemetry fix on a live provider.

### First-run checklist (observable)

- [ ] `c3 maintain --models` on the marked roster prints `c3 maintain: ranking table: <n> rows of the Arena coding board of <date> written`, and `<codex home>/c3/maintain/arena.json` exists with format 1, one publish date and at least 20 rows; with `C3_MODEL_RANKING=off` nothing is requested and no file appears.
- [ ] `c3 maintain` on the marked roster prints ` ranking table: Arena coding board of <date>, fetched <date>, <n> rows`; on a roster without the marks there is no ` ranking table: ` line and no arena.json read.
- [ ] A bare `c3 consult --purpose acceptance --dry-run` on a marked roster prints `roster: acceptor draw (acceptance purpose) picked <lineage> (weight <w> = rank <r> x budget <b>, <n> acceptors; Arena coding board of <date>)` and the reviewer line names an acceptor; with every acceptor out it prints `roster: no acceptor is available (<n> out or held); <lineage> stands in - not an acceptor`.
- [ ] With a stand-in whose primary is available, the walk and the panel say `stand-in for #<n>; it runs when #<n> is out (name it to run it now)` and the primary runs; after a usage limit on the primary the line becomes `stands in for #<n> (usage limit until <time>)`.
- [ ] `c3 router explain --purpose acceptance` prints one line per active acceptor with `rank <r> (row "<name>" <rating>)` or `no row`, the budget multiplier and the weight, plus the source line carrying the CC BY 4.0 attribution; `c3 router replay` on a recorded acceptor-tier panel reports no deviation.
- [ ] On a roster without the marks, `c3 providers` shows no `[acceptor]` / `[stand-in for #n]` marks and no acceptor note on the would-select line, and a consult prints neither an acceptor draw nor a ranking note.
- [ ] With no arena.json present, an exit code 0 must still carry `no ranking table - equal ranks (no arena.json under <codex home>/c3/maintain)` in the draw line - never an error and never a crash.
