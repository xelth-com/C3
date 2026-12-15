# Handoff 03 - MiniMax (mcode): diff-review-minimax

Date: 2026-12-09 22:28 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.5.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.5).
Preflight: ok: signed in (usable reply 5 min ago).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: ca4cbaa8-75dd-4bd5-b91f-3be194c626e2.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-ccfd5159864c4656b92ab4a9c8fd73c7` of HEAD 6c3a4d4590b7707753169ba6365b2564b06edc05 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_7b7fe91cd3d5417ca2013f80ee5cc5d9` (source: events).
Brief: `.collab/release-0.2.19/handoffs/01-claude-diff-review.md` (sha256 7d70dad62985). Reviewed: 6c3a4d4, base 6c3a4d4590b7707753169ba6365b2564b06edc05, tree sha256 9069e9676d4a, 0 changed files.
Bridge outcome: usable reply. Wall time: 448.1 s. Tokens: in 112867 (cached 2294656), out 28246, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The routing itself is coherent and the invariants hold on the paths I read, but `c3 providers` and `c3 router explain` can now state a pick/rank the real selection contradicts, and the ranking-table reader validates less than the downloader it is paired with. Findings: 0 blocker, 2 major, 4 minor, 2 note (F03-1..F03-8, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-mcode-diff-review-minimax.reply.json`.
Raw event stream: `handoffs/03-mcode-diff-review-minimax.events.jsonl`.
Verbatim reply follows.

---

## Verdict: HOLD

Read the patch hunk by hunk (roster marks, acceptor draw, stand-in rule, arena reader/matcher, the weekly download, health, telemetry, replay, the CLI tests). No shell was available, so nothing was run.

### Invariants
- **I1** holds on the consult path: `arena::load` runs only when an active acceptor exists (`orchestrate/mod.rs:1913`), `walk_gate` keeps the 0.2.18 gate order, and `tier_owed_by`/`room` reduce to the old weighty tier for `seats == 1`. It does **not** hold for `c3 maintain`'s report, which reads and prints the table for every roster (finding #4).
- **I2** holds: the rule is last in `walk_gate`, `apply_stand_in_rule` runs before the light stand-in, `--panel-all` only appends text, and `--require` (`positions`) switches it off. `primary_outage` and the panel agree because preflight is judged before the policy gates in both.
- **I3** holds (`on_request` first in `walk_gate`; the panel's `request` kind keeps an entry out of `eligible_idx`).
- **I4** holds: pins seat first, the coordinator lab is applied before `prepare`.
- **I5** holds for the download (40 pages, 2 MB, clean names, rating bounds, latest date, >= 20 rows, atomic write, keyless GET). The **reader** validates less (finding #3).
- **I6** holds for different models in every case I traced; the variant fallback contradicts the module's own "nothing fuzzier" claim (finding #6).
- **I7** holds: one level, google class only, base must be published.
- **I8** holds: the regex is anchored at `reset(s) at MM-DD`, so a full `YYYY-MM-DD` date cannot be read as yearless; past, impossible and > 62-day dates fall through.
- **I9** holds, and the new test has a control run proving the fake would otherwise start.
- **I10** holds when the tier seated someone; otherwise the record omits the tier (finding #5).

### Also judged
- **Weight arithmetic** is safe: `top` is finite whenever anything matched, the clamp bounds the factor to 0.10..1.0, a non-finite or non-positive budget becomes 1.0, and an empty candidate set returns `None`.
- **Explain / providers** can contradict the real selection (findings #1, #2).
- **Tests**: the draw tests only ever run with "no ranking table", and the eight-seed test never requires both acceptors to appear (finding #8).

### Not read
The Arena fixture, the tail of `ranking.rs` tests, `panel/run.rs` `acceptor_tests`, the skills/README text, `replay.rs` beyond the tier wiring, and `maintain/mod.rs` outside `run_models`/`run_report`.

## Requested checks
- **RC1** (finding #1) — in a scratch repo with a roster whose first available entry is not an acceptor and whose second is, run `c3 providers` and then `c3 consult --purpose acceptance --dry-run`; workspace-write, 2 min. Settled if providers names the non-acceptor while the consult picks the acceptor.
- **RC2** (finding #2) — mark a codex acceptor with no `model` and a config `model = "gpt-6.2-astra"`, place a current `arena.json`, run `c3 router explain --purpose acceptance` and a seeded dry run; workspace-write, 5 min. Settled if explain prints `no row` while the draw line names a rank.
- **RC3** (finding #3) — write `arena.json` with a `publish_date` holding an ANSI escape and `fetched_at` in 2099, run `c3 maintain` and `c3 router explain --purpose acceptance`; workspace-write, 2 min. Settled if the escape reaches the terminal or the 2099 table is accepted as fresh.

---

### Findings

- **F03-1** [major] `crates/c3/src/providers.rs:1804`, `crates/c3/src/consult/orchestrate/mod.rs:1934` - `c3 providers` still prints the plain walk's pick as "would select", while a real bare-default consult on a standing purpose of a roster with acceptors draws among the acceptors only, so the two can name different reviewers. Trigger: A roster whose first available entry is not an acceptor and whose second entry is an acceptor; `c3 providers` says "would select #1" while `c3 consult --purpose acceptance` picks #2. Evidence: read-code: The displayed pick comes from the walk, which has no acceptor tier.; read-code: When `acceptors` is true the bare default calls route_acceptor_default and never consults the walk unless no acceptor is available. Verify: Build a two-entry roster (non-acceptor first, acceptor second, both available) and compare `c3 providers` with `c3 consult --purpose acceptance --dry-run`. Remedy: Make the providers "would select" line use the acceptor draw on a standing purpose when the roster marks an acceptor, or print that the standing purposes draw among acceptors.
- **F03-2** [major] `crates/c3/src/cli/router.rs:579`, `crates/c3/src/panel/run.rs:240` - `c3 router explain` matches each acceptor's board row with the roster's declared `model`, while the draw and the panel use the resolved identity model, so an acceptor whose roster entry names no model is shown as `no row` (median rank) although the real draw matches the config model's row. Trigger: A codex acceptor with no `model` in the roster and a codex config `model = "gpt-6.2-astra"`, with a current arena.json. Evidence: read-code: explain uses the declared model.; read-code: the draw uses the resolved identity model.; read-code: With an empty model argument the identity takes the config's top-level model, so declared and resolved models differ. Verify: Run `c3 router explain --purpose acceptance` and a seeded `c3 consult --purpose acceptance --dry-run` on such a roster and compare the row/rank printed. Remedy: Resolve the identity in `acceptor_lines` (as `seat_marks` already does) or state this difference in the printed header.
- **F03-3** [minor] `crates/c3/src/router/arena.rs` - The ranking-table reader validates far less than the downloader: `parse_table` accepts arbitrary `source`, `table`, `category`, `license`, `publish_date` and row `name` strings (no control-character or length check) and prints them, accepts a `fetched_at` in the future as fresh, and reads the file without a size cap. Trigger: A hand-placed or foreign `<codex home>/c3/maintain/arena.json` with `publish_date` containing ANSI escapes and `fetched_at` in 2099; `c3 maintain` and `c3 router explain` print the escape and the 35-day staleness rule never fires. Evidence: read-code: Only `name` non-empty and `rating` finite are checked; the metadata strings are trimmed and printed verbatim, and `age_days > MAX_AGE_DAYS` has no lower bound.; read-code: The download path does apply the 120-character and control-character rules, so the guarantees hold only for files C3 wrote itself. Verify: Write such a file and run `c3 maintain` plus `c3 router explain --purpose acceptance`; check for the escape in the output and for the table being accepted. Remedy: Apply the download's `clean_name` rules (and a length cap) to the metadata fields and row names at read time, reject a `fetched_at` later than `now`, and cap the file read.
- **F03-4** [minor] `crates/c3/src/maintain/mod.rs` - `c3 maintain`'s report reads `arena.json` and prints a `ranking table:` line for every roster, including one that marks no acceptor, so a roster without the new marks gets a new printed line and a table read. Trigger: `c3 maintain` on a 0.2.18-style roster. Evidence: read-code: The `println!` of `arena::status_line(&arena::load(Utc::now()))` is unconditional, while `run_models` gates the fetch on `roster.active_entries().any(|e| e.acceptor)`.; read-code: The test only asserts the no-acceptor case for `maintain --models`, not for the report. Verify: Run `c3 maintain` with a roster without acceptors and observe the extra line. Remedy: Gate the report line on the roster marking an active acceptor, or accept and document it.
- **F03-5** [minor] `crates/c3/src/panel/plan.rs:1411` - `ext.c3.seating` (and with it `tier_kind` / `tier_weights`) is written only when `lab_rule && (labs_shared || tier_seated)`, so a panel in which the acceptor tier was in force but seated nobody and no two candidates share a lab records no seating and `c3 router replay` falls back to the plugin draw for a run that used the tiered lab draw. Trigger: A standing-purpose panel whose only acceptors share a lab with pinned entries, with all other candidates in distinct labs. Evidence: read-code: The tier block is inside `if lab_rule && (labs_shared || tier_seated)`.; read-code: With `seating` absent the replay uses `invoke_panel_draw` instead of the tiered lab draw. Verify: Record such a panel and run `c3 router replay` on it. Remedy: Record the seating block whenever the acceptor tier was in force, not only when it seated or labs collided.
- **F03-6** [minor] `crates/c3/src/router/arena.rs` - When several board rows share a key and none carries the model's effort variant, `match_row` takes the highest-rated row, so a roster model at one reasoning level is paired with the row of another level (`claude-sonnet-5-5-low` matches the `xHigh` row), which the module doc rules out with "nothing fuzzier: a wrong match is worse than none". Trigger: A roster acceptor `claude-sonnet-5-5-low` with a board that has `(xHigh)` but no `(Low)` row. Evidence: read-code: The fallback to the highest rating is deliberate and asserted by a test. Verify: Call `match_row` with that model against the shipped fixture and inspect the returned row name. Remedy: Return `None` (median factor) when an effort suffix is present and no variant matches, or document the fallback in the module doc.
- **F03-7** [note] `crates/c3/src/providers.rs` - `acceptor_candidates` turns `WalkGate::IdError` into an ordinary skip, so with `--skip-preflight` an acceptor whose identity does not resolve is passed over and another acceptor is drawn, while the plain walk still ends the run with that error. Trigger: `--skip-preflight` on a standing purpose with one acceptor whose identity does not resolve and another that does. Evidence: read-code: The two paths treat the same gate differently. Verify: Run a seeded dry run with `--skip-preflight` on such a roster and compare with the same roster without acceptors. Remedy: Either propagate the identity error as the walk does or state that the acceptor draw tolerates it.
- **F03-8** [note] `crates/c3-cli/tests/acceptor_routing.rs` - The acceptor-draw coverage is weak: the eight-seed test only asserts the pick is one of two acceptors (a constant-weight or always-first bug passes), every draw test runs with no ranking table so the weighting is never exercised end to end, and no test seats or excludes a stand-in that is also an acceptor. Trigger: A regression in `acceptor_weights` or in the interaction of the stand-in rule with the acceptor tier. Evidence: read-code: The integration tests assert "no ranking table - equal ranks"; the unit tests in arena.rs cover `acceptor_weights` only directly. Verify: Run the CLI draw test against a home with a current arena.json and check that a lower-ranked acceptor can lose. Remedy: Add a draw test with a table whose rows give the two acceptors different factors, and one with an acceptor that stands in for an available primary.

### Prior findings

_(none)_

## Verdict: HOLD

The routing itself is coherent and the invariants hold on the paths I read, but `c3 providers` and `c3 router explain` can now state a pick/rank the real selection contradicts, and the ranking-table reader validates less than the downloader it is paired with.

### Blockers

_(none)_

### Unproven scenarios

- Nothing was executed: no test, no build, no CLI run (no shell in this consultation).
- The Arena fixture was not read, so I could not search it for key collisions that the prefix-strip pass in match_row might pair; I6 is judged only from the matcher code and its asserted cases.
- The `panel/run.rs` acceptor_tests module and the tail of the `ranking.rs` tests were not read, so the unit coverage of the draw and of the download bounds is judged from the integration tests and the source only.
- The skills and README text changes were not read.
- `c3 router replay` was not traced beyond the tier wiring, so the fallback divergence in finding #5 is inferred from the two branches, not observed.

### First-run checklist (observable)

_(none)_
