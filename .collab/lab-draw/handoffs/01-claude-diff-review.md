# Diff review: the seat of a lab is drawn among its models

**Range:** `32483b7...HEAD` (one commit, branch `feat/lab-draw`, for the release after 0.2.22). The patch leaves out `.collab/`.

**Why (decided by the project's owner, not up for review):** a panel seats one roster entry per lab. Until now the lab's
best-weighted entry always took the seat, so a model that led early kept it for good and its siblings never earned a record.
Every choice among models is a draw now; the best one by our own statistics has a noticeably higher chance.

**Design**
- Which labs sit does not change: same pools, slots, rules and lab weights (a lab weighs what its best entry weighs).
- Then the entry is drawn: share = w^3 / sum(w^3), lifted to at least 0.05, normalised (`lab_chances`). The uniform is
  `SHA-256(seed || "lab-model" || "tier"|"open" || 0x00 || lab)`, so it does not depend on the slot.
- It applies to the routed draw (the ordinary seats by the entries' weights, the upper-tier and acceptor seats by the tier weights) and
  to the reserve order. Not to roster order, `--require`d entries, `--panel-all`, the bare default.
- New routed records carry `ext.c3.seating.lab_model: "draw"`; a record without it replays with the old rule.
- `c3 router explain` names the entries with their chances.
- Found on the way and fixed: DeepSeek on MiniMax's plan counted as MiniMax's (`member_lab` took the host's lab before the model id).

**Where:** `crates/c3/src/panel/routing.rs` (`lab_chances`, `lab_member`, `invoke_lab_draw_tiered`, `invoke_lab_draw_reserve`,
`lab_stands_tiered`), `crates/c3/src/panel/plan.rs` (`member_lab`, the record near `lab_model`, `lab_seat_marks`),
`crates/c3/src/router/replay.rs` (`recorded_lab_model`).

**Verified:** clippy `-D warnings`, the panel, router and providers tests, replay of all recorded panels of this repository identical
(Windows). CI has not run on it yet.

**Please answer**
1. Is there an input (roster, pins, tier, size, seed) with which the draw seats two entries of one lab, an ineligible or held entry,
   fewer seats than before, or other labs than before?
2. Is there a record, old or new, that `c3 router replay` now judges wrongly? Think of a panel whose labs collide only through a pin, of
   the acceptor tier, and of a record of a routed draw without `ext.c3.seating`.
3. Does what `c3 router explain` says ever disagree with what the panel then does?
4. `member_lab`: is there a sensible endpoint entry whose lab became wrong?

A finding needs the place, the concrete input and what goes wrong. Name which severity you would give it. Verdict ACCEPT or HOLD. At most
400 words.
