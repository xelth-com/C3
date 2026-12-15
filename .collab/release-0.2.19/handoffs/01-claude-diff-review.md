# Diff review: C3 0.2.19 - acceptors, stand-in routes, ranking-weighted acceptor draw

Purpose: diff-review (adversarial read before acceptance). Range: `f386849..6c3a4d4` (one commit,
34 files, +5525/-317). Read the diff and the code around it; write no files.

## What changed

1. **Roster marks** under an entry's `ext.c3` (plain keys for an http reviewer under
   `ext.c3.reviewers`): `acceptor` (bool), `stands_in_for` (matcher to exactly one other,
   non-stand-in entry), `arena` (board row name). `crates/c3-core/src/roster.rs`, `roster_ext.rs`.
2. **Acceptor draw.** On the standing purposes (`acceptance`, `core-contract`), when the roster has
   an active acceptor: the bare default draws one available acceptor, weight = rank factor x plan
   budget multiplier (`panel/run.rs` `route_acceptor_default`, wiring in
   `consult/orchestrate/mod.rs`); a panel seats acceptors first, one per lab (`panel/plan.rs`,
   `panel/routing.rs` `*_tiered`). No acceptor available: the old walk's pick stands in and the run
   says "not an acceptor". `--mode resume|fork` keeps the task's previous reviewer.
3. **Stand-in rule** (`providers.rs` `apply_stand_in_rule`, `primary_outage`, `walk_gate`): an
   entry with `stands_in_for` is skipped while its primary is available and released when the
   primary is out (quota / plan / refused preflight); never released by a policy skip of the
   primary (reserve, on request, tier, coordinator's lab, inactive); never when it is itself
   `on_request`; naming it runs it.
4. **Ranking table.** Reader and matching `router/arena.rs`; weekly download
   `maintain/ranking.rs` (Hugging Face datasets server, dataset lmarena-ai/leaderboard-dataset,
   CC BY 4.0), only while the roster marks an active acceptor; switch `C3_MODEL_RANKING=off`.
5. **Fixes:** endpoint flags of a direct `--engine` run judged before the roster walk
   (`orchestrate/mod.rs` `direct_mimo_endpoint`, `http_only_flags`); Gemini 4 ids named in telemetry
   (`telemetry/classes.rs`); a yearless quota reset date is read (`c3-core/src/health.rs`
   `month_day_utc_reset`).
6. Skills under `plugin/skills/` rewritten engine-neutral (text only).

## Invariants - try to break each one

- **I1.** A roster WITHOUT the new marks behaves byte for byte as 0.2.18: same pick, same printed
  lines, no network request, no table read.
- **I2.** A stand-in never runs automatically while its primary is available, and a policy skip of
  the primary never releases it. `--panel-all` does not seat a twin beside its running primary.
- **I3.** An `on_request` entry is never seated automatically - not as an acceptor, not as a
  stand-in.
- **I4.** The coordinator-lab rule and `--require` pins keep their precedence in the acceptor tier.
- **I5.** The downloaded table is untrusted data: bounded pages and sizes, every row validated, a
  bad answer never replaces a good file, nothing from it is executed or used as a path; a name from
  it is only compared and printed. The request carries nothing about the user (no token, no
  cookie, no project data).
- **I6.** A wrong match between a roster model and a board row is worse than none: the matching
  must not pair a model with a different model's row (e.g. a Flash with a Pro, 5.3 with 5.4).
- **I7.** Telemetry never sends a model name that is not in a closed list or published for its
  vendor class; the suffix rule applies to the google class only.
- **I8.** The yearless-date parser never turns an unparsable or implausible text into a long
  outage (past moment, more than 62 days ahead, no UTC/GMT -> today's behaviour).
- **I9.** A refused `--base-url` on a direct `--engine` run starts no process; the refusal text
  never echoes the URL.
- **I10.** The draw is reproducible from `--panel-seed`, and `c3 router replay` reproduces a
  recorded panel that used the acceptor tier.

## Also judge

- Tests that cannot fail (asserting what any implementation would satisfy).
- Weight arithmetic: factor `10^((rating - top)/400)` clamped 0.10..1.0, median for a missing row,
  budget multiplier used directly; division by zero / NaN / empty candidate sets.
- Whether `c3 providers` / `c3 router explain` can now say something the real selection contradicts
  (beyond the two differences the explain output itself states).

## Reply

Verdict ACCEPT / HOLD, then findings ordered by severity, each with file:line, the invariant it
breaks, and a concrete input that shows it. Say plainly what you did not read. Under 900 words.
