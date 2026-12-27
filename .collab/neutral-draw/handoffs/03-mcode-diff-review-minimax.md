# Handoff 03 - MiniMax (mcode): diff-review-minimax

Date: 2026-12-16 22:09 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (env MINIMAX_API_KEY set).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: 4ae8e818-2e3d-4f1a-a0f3-4aab042ad30d.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-aefe2cdbd28c4cd9bf8aaeebd03a510f` of HEAD 3f979631877b500ae874faf01745b004762335a8 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_83d8416968444d708e3460eab60cdd67` (source: events).
Brief: `.collab/neutral-draw/handoffs/01-claude-diff-review.md` (sha256 79f560c1eedc). Reviewed: 3f97963, base 3f979631877b500ae874faf01745b004762335a8, tree sha256 259f667e9ab2, 0 changed files.
Bridge outcome: usable reply. Wall time: 512.5 s. Tokens: in 64607 (cached 1619712), out 28739, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - I found no reviewer seated or shut out against the rules, no record that replays wrongly, no damage to the plugin-compat run and no wrong arena weight; only notes and one minor text/behaviour mismatch remain. Findings: 0 blocker, 0 major, 1 minor, 3 note (F03-1..F03-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-mcode-diff-review-minimax.reply.json`.
Raw event stream: `handoffs/03-mcode-diff-review-minimax.events.jsonl`.
Verbatim reply follows.

---

# Diff review: `feat/neutral-draw`

**Verdict: ACCEPT.** Nothing I read seats or shuts out a reviewer against the rules, replays a record wrongly, damages the plugin-compat run, or mis-weights an arena duel. Four findings below (3 notes, 1 minor); none meets a HOLD condition.

**1. The marks no longer decide; only the budget does.** `RouterContext.neutral` (`crates/c3/src/router/mod.rs:62`) is set by `load_context()` (`:174`) whenever `weighs_marks()` is false; `router::score` then returns `RoutingScore::default()` — 1.125, basis `neutral`, 0 ratings (`panel/routing.rs:241`) — and reads no marks and no priors. Every production context comes from `load_context()` (`panel/run.rs:473`, `:2934`, `cli/router.rs:457`); no other constructor exists, so no run can weigh marks while calling itself neutral. The first-seat floor is 0.0 in neutral mode (`panel/plan.rs:1302`), and `effective_multiplier` still boosts only above 1.125 (`plan.rs:1109`), which every lineage now equals exactly — so no plan ahead of its calendar is shut out. One seat per lab, the upper tier, exploration, pins, the reserve draws and the coordinator's lab rule are untouched: the only changed comparison is `weight >= neutral` (`panel/routing.rs:507`, `:1183`, `:1195`). The acceptors' own draw still reads the arena ranking (`consult/orchestrate/mod.rs:1999`). The one silent behaviour change is role assignment (finding #3).

**2. Arena: 1/(k-1) per duel.** `case_duels` scales each duel's own weight by `1/(max(k,2)-1)` (`c3-core/src/arena.rs:411`); the only other weight threshold in the tree, `case_line`'s draw test, now keys on `counts.a + counts.b == 0` (`c3/src/arena.rs:431`), so a decided duel of weight 0.25 is no longer printed as a draw. The table (`standings`) and the per-case lines share that one weighting site, and the two-player CLI expectation (`weight == 1.0`) still holds.

**Compat run.** `weighs_marks()` is `c3_core::spelling::plugin()` — the same predicate as the lab-rule compat gate (`plan.rs:1134`). Under it the context, the 1.125 floor, the cached priors, the background fetch (`orchestrate/mod.rs:1363`) and the `routed by the ratings` text are unchanged.

**Replay.** `ext.c3.weighs = "budget"` is written for every neutral routed record (`plan.rs:1562`) and `recorded_floor` reads it at both replay draw sites (`router/replay.rs:157`, `:168`); a record without the key replays at 1.125. The reserve draws carry no floor in either version, so the re-seat order is unaffected.

**Not read:** no test executed; `router/simulate.rs` beyond two call sites; the re-seat promotion path in `panel/run.rs`; the plugin harness oracle texts; the remainder of `replay.rs`.

## Requested checks
- **RC1** — working directory: repository root; permission: workspace-write; budget: 20 min. `cargo test -p c3 --lib panel::plan && cargo test -p c3-cli --test panel_light_required --test child_guard --test arena`. Settles findings #1 and #2: the suite must pass, and `a_dry_run_panel_seats_one_entry_per_lab_and_the_upper_tier` must show `Routing: drawn by the budget left` with no `no ratings`.
- **RC2** — working directory: a repository whose `.collab` holds pre-0.2.23 routed records; permission: read-only; budget: 5 min. Run `c3 router replay` over those records and over one new neutral record. Expected: no difference reported for the old records (floor 1.125) and none for the new one (`ext.c3.weighs = budget`).
- **RC3** — working directory: repository root; permission: read-only; budget: 5 min. `C3_PLUGIN_COMPAT=1 c3 consult --task t --panel --dry-run`. Expected: `Routing: routed by the ratings`, scores still shown — the compat oracle text must be byte-identical to the plugin's.

---

### Findings

- **F03-1** [minor] `crates/c3/src/panel/roles.rs:337`, `crates/c3/src/panel/roles.rs:404`, `crates/c3/src/panel/run.rs:564` - Role assignment ranks members by the routing score, which is now 1.125 for every lineage, so the ranking collapses to seat (draw) order, and the greedy-fallback note still says the roles went by score rank although no score distinguishes anyone. Trigger: Any C3 panel that assigns roles and whose willing members conflict, in a non-compat run. Evidence: read-code: RoleMember.score is filled from p.score.score, the routed record's score.; read-code: Ranking is score descending, then seat order ascending; with equal scores only seat order remains.; read-code: The note reads 'the roles went by score rank, a willing member first where one was left'.; read-code: RoutingScore::default() is 1.125 with basis 'neutral', the value every lineage now gets. Verify: Run a role-assigning panel dry run with two members whose willingness conflicts and read the printed roles note and the order in which members are ranked. Remedy: Rank by weight (score x mult) or by seat order explicitly in neutral mode, and reword the note to name what actually ranked the members.
- **F03-2** [note] `crates/c3-core/src/arena.rs:411` - The 1/(k-1) divisor counts every player of the case, including players whose pair produces no duel at all, so a player's total weight falls below one game whenever some pair has no proven, shared or refuted content: a duel inside a five-model case weighs a quarter of the same duel inside a two-model case. Trigger: A case with k > 2 players in which only some pairs named a proven, shared or refuted claim. Evidence: read-code: share is computed from players.len() before the loop, and pairs for which duel() returns None are simply not pushed.; read-code: duel() returns None when A + B = 0 and S = 0, so such pairs contribute no weight. Verify: Build a three-player case where only one pair has a proven finding and print `c3 arena --json`; the single duel's weight will read 0.5 rather than 1.0. Remedy: If 'one game per player' is meant literally, divide by the number of pairs that actually produced a duel, or state in the changelog that a case's weight is its full k/2 only when every pair has content.
- **F03-3** [note] `crates/c3-core/src/arena.rs:438` - fit() still adds one virtual draw of weight 1 per player against the fixed player, while a player's real weight is now at most one game, so ratings are pulled toward 1500 far more strongly for members of large panels than before; the provisional thresholds are unchanged. Trigger: A model whose cases are mostly large panels (k >= 4) compared with a model whose cases are pairs. Evidence: read-code: The virtual draw is wins = 0.5 per player plus a pairs entry of weight 1; real duels now add at most 1/(k-1) each.; read-code: Duel.weight is 1 or 1/4 before the new 1/(k-1) share. Verify: Compute standings for one synthetic case with ten players before and after the patch; the rating spread from 1500 should shrink markedly. Remedy: Say so in the changelog, or scale the virtual draw with the player's real weight if the shrinkage is not wanted.
- **F03-4** [note] `docs/DESIGN.md:165`, `crates/c3/src/router/simulate.rs:463` - Two texts still describe the old policy: docs/DESIGN.md states that the routing policy is a smoothed score with a global prior from priors.json, and c3 router simulate still simulates the draw with the plugin's 1.125 floor, so neither describes C3's own draw any more. Trigger: A reader takes DESIGN.md or the simulator as the description of the current draw. Evidence: read-code: 'Policy v1: per (reviewer, purpose, topic tag) a smoothed score from the reward with a global prior from priors.json'.; read-code: The simulator passes ROUTING_NEUTRAL to invoke_panel_draw; the rest of that file was not read. Verify: Read the simulator's candidate construction and its help text, then compare with a neutral dry run. Remedy: Add one line to DESIGN.md saying C3's own draw weighs the budget alone, and either add a budget-only policy to the simulator or label its output as the plugin's policy.

### Prior findings

_(none)_

## Verdict: ACCEPT

I found no reviewer seated or shut out against the rules, no record that replays wrongly, no damage to the plugin-compat run and no wrong arena weight; only notes and one minor text/behaviour mismatch remain.

### Blockers

_(none)_

### Unproven scenarios

- No test was executed; the new unit test in panel/plan.rs and the changed CLI tests were read only.
- Whether the plugin harness (tests/shim, outside this tree) has oracle texts that depend on the old notice, the old COLLECTED_OFF string or the 'no ratings' fallback.
- The re-seat promotion path in panel/run.rs that consumes reserve positions was not read; the reserve draws themselves carry no floor.
- router/simulate.rs beyond its two invoke_panel_draw call sites, and the remainder of router/replay.rs (replay_record's comparison of the reserve list).
- Whether a bare-default consultation writes a replayable routing record at all; route_single_default returns only a line and an entry as read.

### First-run checklist (observable)

- [ ] A panel dry run in a repository without marks prints 'Routing: drawn by the budget left - size N' and never 'no ratings'; a plan a little ahead of its calendar is eligible for the first seats.
- [ ] The written record carries ext.c3.weighs = 'budget', and `c3 router replay` reports no difference for it.
- [ ] With C3_PLUGIN_COMPAT=1 the same dry run still prints 'Routing: routed by the ratings' with score, basis and ratings columns, and a consultation outside a child still refreshes priors.
- [ ] No consultation outside the compat run creates <codex home>/c3/priors/priors.meta.json.
- [ ] `c3 arena --json` shows a duel weight of 1/(k-1) for a case with k > 2 players, and `c3 arena --cases` does not print 'draw' for a decided duel of that weight.
