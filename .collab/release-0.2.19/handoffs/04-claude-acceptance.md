# Acceptance: 0.2.19, acceptors, stand-in routes, a ranking-weighted acceptor draw

**Purpose:** acceptance before the tag `v0.2.19`. **Range:** `f386849..e914b12` (two commits:
`6c3a4d4` the feature, `e914b12` the diff-review fixes). **Reply:** under 900 words; verdict ACCEPT
or HOLD; findings with file and line.

## What is being accepted

The operator wants any strong model to accept a result, not only the roster's first entry, with
the chance of being drawn following a public coding ranking, refreshed weekly.

1. **Roster marks** under an entry's `ext.c3`: `acceptor` (bool), `stands_in_for` (matcher to
   exactly one other, non-stand-in entry), `arena` (board row name).
   `crates/c3-core/src/roster.rs`, `roster_ext.rs`.
2. **Acceptor draw** on `acceptance` / `core-contract` when the roster marks an active acceptor:
   the bare default draws one available acceptor, weight = rank factor x plan budget multiplier
   (`crates/c3/src/panel/run.rs` `route_acceptor_default`, wiring in `consult/orchestrate/mod.rs`);
   a panel seats acceptors first, one per lab (`panel/plan.rs`, `panel/routing.rs`). None
   available: the old walk picks and says "not an acceptor".
3. **Stand-in rule** (`providers.rs` `walk_gate`, `primary_outage`, `apply_stand_in_rule`): skipped
   while its primary is available, released only when the primary is out (quota, plan, refused
   preflight), never by a policy skip; never when itself `on_request`; naming it runs it.
4. **Ranking table**: reader and matcher `router/arena.rs`; weekly download `maintain/ranking.rs`
   (Hugging Face datasets server, lmarena-ai/leaderboard-dataset, CC BY 4.0) only while the roster
   marks an active acceptor; `C3_MODEL_RANKING=off` stops download and reading.
5. **Fixes**: endpoint flags of a direct `--engine` run judged before the roster walk; Gemini 4 ids
   in telemetry; a yearless quota reset date (`c3-core/src/health.rs` `month_day_utc_reset`).

## What two reviewers already said (handoffs 02 and 03 of this task)

Mistral ACCEPT, MiniMax HOLD on `6c3a4d4`, no blocker. Closed in `e914b12`: `c3 maintain` prints
the ranking line and reads the file only for a marked roster; `c3 providers`' "would select" line
says that the standing purposes draw an acceptor first; the reader applies the download's rules
(clean names, ratings 300..4000, 8 MiB file cap, 4000 rows, clean metadata, no future
`fetched_at`); `router explain` matches rows on the resolved model; the panel record keeps the
acceptor tier whenever it was in force; two e2e draw tests. Recorded without a change: the e2e
suite is Windows-only (unit tests cover Linux); an acceptor whose identity does not resolve under
`--skip-preflight` is skipped like any unusable acceptor (the walk fallback fails as before).

## Decide

1. **I1.** Does a roster WITHOUT the marks behave exactly as 0.2.18 (same pick, same printed lines,
   no table read, no request) on consult, panel, `c3 providers`, `c3 router explain`, `c3 maintain`?
2. **I2/I3.** Can a stand-in run automatically while its primary is available, or an `on_request`
   entry be seated automatically, on any path (bare default, panel, `--panel-all`, acceptor draw)?
3. **I5/I6.** Can the downloaded or hand-placed table reach a terminal, a path or a decision
   unchecked, or pair a roster model with a different model's row?
4. Does the CHANGELOG section 0.2.19 claim more than the code and the tests show?

## Not in scope

Which entries the operator marks (his roster); the qwen engine; F03-9 of task `engine-qwen`.

## Rules

Read-only. No network requests.
