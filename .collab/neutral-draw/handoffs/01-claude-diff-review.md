# Diff review: the usefulness marks no longer decide who reviews

Read-only adversarial review of the change on branch `feat/neutral-draw` (the patch named in the prompt; the tree you
stand in is its head). At most 500 words, verdict ACCEPT or HOLD. HOLD only for: a reviewer seated or shut out against
the rules below, a record that replays wrongly, damage to the plugin-compat run, or a wrong arena weight.

## What was asked (operator, 2026-12-16)
1. Reviewers are no longer drawn by the usefulness marks. Everybody weighs the same, changed only by what is left of
   the plan, until the arena has enough cases. What stays: one seat per lab, the upper tier, the exploration, the
   reserves, on-request entries, the coordinator's lab rule, the acceptors' own draw.
2. In the arena a case weighs one game per player: with k models each duel weighs 1/(k-1) of its own weight.

## What was done
- `RouterContext.neutral` (`crates/c3/src/router/mod.rs`): `load_context()` sets it unless `C3_PLUGIN_COMPAT=1`;
  `router::score` then returns the neutral score for every lineage, reads no marks and no collected ratings.
- `panel/plan.rs`: no "no ratings" fallback to the roster order in that mode; the floor of the first seats
  (`weight >= 1.125`) is 0, or every plan a little ahead of its calendar would be shut out.
- The record says `ext.c3.weighs = "budget"`; `router/replay.rs` takes the floor from it. A record without the key
  replays under the old rule.
- No consultation fetches `priors.json` by itself any more (`consult/orchestrate/mod.rs`), except in the compat run.
- `c3-core/src/arena.rs`, `case_duels`: the weight times 1/(k-1); `c3/src/arena.rs` tells a draw by its counts now.

## Look hardest at
- Every place that still reads a score, a basis, a rating count or `fallback` and now behaves differently: the bare
  default, `c3 router explain`, `lab_seat_marks`, the reserve order for a re-seat, role assignment (`panel/roles.rs`),
  the warnings.
- The draw inside a lab (weights cubed) and the weighty tier with equal scores; budget multipliers 0.25 to 2.
- Old records (with and without `seating`, `lab_model`, `draw`) against the changed replay.
- Texts (README, skills, notices, CHANGELOG) that claim something the code does not do.

## Known and intended (do not report)
- Strong and small models of one lab on one plan now have the same chance. The arena's result is meant to change that.
- `c3 router explain` still prints the score, basis and rating columns; the compat run uses them.
- `c3 findings --rate`, `c3 scoreboard` and the telemetry events are unchanged. The marks are only a note now.
- An older C3 reports a difference when it replays a new record.
