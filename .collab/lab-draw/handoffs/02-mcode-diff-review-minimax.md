# Handoff 02 - MiniMax (mcode): diff-review-minimax

Date: 2026-12-16 15:11 local. Author: MiniMax (mcode) (model MiniMax-M3.1-Flash, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M3.1-Flash [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (env MINIMAX_API_KEY set).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: e4286668-68a2-4058-a60e-aa7d1e8317a6.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M3.1-Flash --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-ae87d031ab924b599d5354a9919b1465` of HEAD 3c2f1271664021f6d3c8129bde65d85345484262 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_f71ebbd4287a462092b611e1022661f0` (source: events).
Brief: `.collab/lab-draw/handoffs/01-claude-diff-review.md` (sha256 a7418d2fce70). Reviewed: 3c2f127, base 3c2f1271664021f6d3c8129bde65d85345484262, tree sha256 751ec9b23bfe, 0 changed files.
Bridge outcome: usable reply. Wall time: 492.7 s. Tokens: in 158544 (cached 2818700), out 77073, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The draw only replaces the entry inside a lab that already holds a seat - the labs, the seat count, the slots, the rules, the record's replay path and the explain marks all stay consistent with the old rule, and I found no input that seats two entries of one lab, an ineligible entry, fewer seats or other labs; only minor wording/coverage gaps remain. Findings: 0 blocker, 0 major, 3 minor, 1 note (F02-1..F02-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-mcode-diff-review-minimax.reply.json`.
Raw event stream: `handoffs/02-mcode-diff-review-minimax.events.jsonl`.
Verbatim reply follows.

---

**1. Can the draw seat two entries of one lab, an ineligible or held entry, fewer seats, or other labs? No.**

`invoke_lab_draw_tiered` (crates/c3/src/panel/routing.rs:1132) still picks the *lab* exactly as before - the tier seat via `pick_slot` over `tier_pool` (one entry per lab), the ordinary seats over `left = best_per_lab(open)` - and only the entry *inside* the lab is replaced by `lab_member` (routing.rs:725). The pools keep the invariants: the tier pool excludes labs that already hold a seat; the ordinary pool `open` is computed *after* the tier loop, so tier-seated labs are out of it; `left` holds one entry per lab and the whole lab is dropped after a pick; the drawn entry comes out of that pool, so it is unpinned, unseated and eligible. Hence one seat per lab, the same number of seats (`lab_seat_cap`/`k` untouched), the same labs, the same slots and rule strings. The reserve (`invoke_lab_draw_reserve`, routing.rs:1232) keeps one entry per lab too. I found no roster/pin/tier/size/seed that breaks this. Caveat, not a defect: the seat keeps the rule `lab-draw` although the drawn entry may weigh below `ROUTING_NEUTRAL` (a lab's eligibility as a "lab" seat is still counted by its best entry).

**2. Can `c3 router replay` now judge a record wrongly? I found none.**

- Old record (seating, no `lab_model`) -> `Best` (replay.rs:347); `Best` reproduces the pre-patch code exactly, because `left` holds one entry per lab, so `retain(|i| i != w)` == `retain(lab != lab)`.
- New record -> `lab_model: "draw"` is written for every routed record that carries a seating block (plan.rs:1563); the replay rebuilds the same pins, tier list and acceptor weights and the same seed, so `lab_member` picks the same entry.
- A routed record *without* `ext.c3.seating`: the replay uses `invoke_panel_draw`. That is right - the block is written iff `lab_rule && (labs_shared || tier_seated || acceptor_tier)` (plan.rs:1557) and `labs_shared` is computed over the eligible candidates, so such a record had no two eligible entries of one lab, and for distinct labs the lab draw degenerates to the plain draw (existing test `lab_draw_equals_the_plugin_draw_over_distinct_labs`).
- Labs colliding only through a pin: the pin is a seat, so the lab leaves `open`; the replay seats the pin and keeps the sibling out, as the panel does.
- Acceptor tier: the record carries `tier_kind`/`tier_weights`; the replay rebuilds `UpperTier{seats: usize::MAX, weights, explore: Some(0.0)}` - the panel's own tier.

Not proven here (no shell in this consultation): the replay of the repository's recorded panels, and the replay of a *new* acceptor-tier record whose tier seat was drawn among two acceptors of one lab (no test covers that combination).

**3. Can `c3 router explain` disagree with the panel? I could not make them disagree.**

`lab_stands_tiered` (routing.rs:1007) builds the chance lists over the same pools the draw uses - `open_draw` over `open_pool(pins)` with the entries' own weights, `tier_draw` over the tier pool with the tier weights - and the panel's `lab_member` consumes exactly those lists. One wording caveat: the ordinary list also contains the lab's upper-tier candidates (the open pool keeps tier positions), so a tier entry appears in the ordinary list with its *ordinary* weight. The panel may indeed seat it in an ordinary seat, so the number is right, but the sentence reads as if that entry had two chances.

**4. `member_lab`: a sensible endpoint entry whose lab became wrong? I found none.**

For every host `lab_of_host` knows (openai.com/chatgpt.com, z.ai/bigmodel.cn, xiaomimimo.com, kimi.ai/moonshot.ai, api.minimax.io/.cn) the sensible ids still resolve to the host's own lab (`MiniMax-M2`->minimax, `glm-5.3`->zhipu, `kimi-k2`->moonshot, `mimo-v2.6`->xiaomi, `gpt-5.1`->openai), and a `claude` id keeps the host's lab. Residual risk: a *gateway* on one of those hosts serving the host's own model under a foreign-looking id (e.g. `gpt-4o-mini` on api.minimax.io) now leaves the host's lab - it can no longer hold that lab's seat and opens one for the foreign maker; only `claude` ids are exempted.

**Verdict: ACCEPT** (3 minor, 1 note; none blocking).

## Requested checks

- **RC1** `cargo test -p c3 --lib` (repo root; workspace-write for `target/`; ~3 min): the new lab-draw tests, the panel/router tests and the replay tests must all pass.
- **RC2** `cargo clippy --all-targets -- -D warnings` (repo root; workspace-write; ~5 min): no warning from the new `LabModel`/`lab_chances` code.
- **RC3** `c3 router replay --collab-dir .collab` (repo root; read-only; ~1 min): every recorded panel must report "no difference" - this is what proves the pre-0.2.23 records still replay under `Best`.
- **RC4** add/execute a test that builds an acceptor-tier panel with two acceptors of one lab, records it (`lab_model: "draw"`, `tier_kind: "acceptor"`) and asserts `replay_record(&rec) == None` (repo root; workspace-write; ~2 min): closes finding #3.
- **RC5** a one-line check of the floor arithmetic, e.g. `lab_chances(&[2.0] + [0.1; 19])` printed from a scratch test (repo root; workspace-write; ~1 min): settles finding #1 (the minimum chance is far below the advertised 5 %).

---

### Findings

- **F02-1** [minor] `crates/c3/src/panel/routing.rs:703`, `README.md:474`, `plugin/skills/consult/reference.md:95` - `lab_chances` applies the 5 % floor to the *share* before normalising, so the final chance of a weak entry of a lab with many entries is far below 5 %; README.md and the plugin reference both advertise the chance as "never below about 5 %", which is then false. Trigger: A lab with many eligible entries, e.g. weights [2.0] + [0.1 x 19]: the 19 weak shares are floored to 0.05, the sum becomes 1.45 and each weak entry ends at about 3.4 %, displayed by `c3 router explain` as "3 %". Evidence: read-code: `floored = cubes.map(|c| (c / total).max(LAB_MODEL_FLOOR))` and then `floored.iter().map(|c| c / sum)` - the floor is on the pre-normalisation share, so the final chance can be below the floor.; read-code: `chances` prints `(c * 100.0).round() as i64` percent, so a 3.4 % chance is shown as "3 %".; read-code: both documents say the chance "is never below about 5 %"; CHANGELOG.md:18 states the accurate version ("never below 5 % before the chances are normalised"). Verify: Add a scratch unit test calling `lab_chances(&[2.0].repeat(1).chain(vec![0.1; 19]).collect::<Vec<_>>())` and print the minimum element; the observation that settles it is a value clearly below 0.05. Remedy: Either apply the floor after normalisation (clamp each chance to >= 0.05 and renormalise, or document the effective floor), or reword README.md:474 and plugin/skills/consult/reference.md:95 to "at least 5 % of the share before normalisation" as CHANGELOG.md:18 already does.
- **F02-2** [minor] `crates/c3/src/panel/plan.rs:1824`, `crates/c3/src/panel/routing.rs:1039` - `c3 router explain` lists a lab's upper-tier candidates inside the ordinary seat's chance list (the open pool keeps tier positions) and then adds a clause saying the tier draw may give the tier candidate the seat, so the same entry appears to have two chances; the percentages shown for it are its ordinary weight, not its tier weight. Trigger: A lab that has both an upper-tier entry and an open entry on a purpose with an upper tier, where the tier draw is not certain for that lab (more tier labs than tier seats): the mark reads "lab X: its seat is drawn among #1 60 %, #2 40 %; when the upper-tier draw falls to lab X, #2 takes it". Evidence: read-code: `open = open_pool(candidates, &pins, tier, false)` keeps tier positions (only_tier=false), so `open_draw` contains the tier candidate with its ordinary weight.; read-code: the arm `(Some(t), Some(_)) if multi_open` prints the ordinary list and then the tier clause for the same entry.; inferred: the panel indeed may seat a tier candidate in an ordinary seat (the ordinary pool holds tier positions), so the numbers are correct - only the wording is ambiguous. Verify: Run `cargo test -p c3 --lib panel::plan::tests::explain_marks_name_the_drawn_entries_of_a_lab` and read the mark printed for a lab holding both a tier and an open entry; the observation that settles it is the printed sentence naming the tier entry twice. Remedy: In the multi_open arm, mark the tier entries inside the ordinary list (e.g. "#2 (upper tier) 40 %") or say that the upper-tier entry is listed with its ordinary weight, so the reader does not count two chances.
- **F02-3** [minor] `crates/c3/src/panel/plan.rs:4006`, `crates/c3/src/panel/routing.rs:1841` - No test covers the record/replay of a panel whose *tier* seat was itself drawn among a lab's tier entries: the new replay test uses a panel without an upper tier, and the acceptor-tier test checks only the panel, not the record. Trigger: An acceptor-tier panel with two acceptors of one lab (or a weighty tier whose lab has two tier entries): the record carries `lab_model: "draw"` plus `tier_kind`/`tier_weights`, and `c3 router replay` must reproduce the drawn tier entry; today nothing asserts that. Evidence: read-code: the new test builds members without a `panel: weighty` member and purpose "framing" with size 2, so no upper tier is in force and only the ordinary seat is drawn.; read-code: the acceptor-tier test drives `invoke_lab_draw_tiered` directly and asserts the seats, but never builds a record or calls `replay_record`.; inferred: the replay rebuilds the acceptor tier from the recorded `tier_kind`/`tier_weights` and then runs `invoke_lab_draw_tiered` with `recorded_lab_model` - the path is only exercised by the untested combination. Verify: Write a test that builds such a panel, serialises the record (`crate::panel::run::routing_value`) and asserts `crate::router::replay::replay_record(&rec) == None` over many seeds; the observation that settles it is `None` (no difference) for every seed. Remedy: Add the test: an acceptor tier with two acceptors of one lab, the record written with `lab_model: "draw"`, replayed identically.
- **F02-4** [note] `crates/c3/src/panel/plan.rs:189`, `crates/c3-core/src/claude.rs:864` - `member_lab` now lets any model id that names a maker override the host's lab for every endpoint on a host `lab_of_host` knows; only a `claude` id is exempted, so an endpoint that is a gateway serving the host's own model under a foreign-looking id leaves the host's lab and can no longer hold that lab's seat. Trigger: An endpoint entry on api.minimax.io whose resolved model id is `gpt-4o-mini` (a gateway serving MiniMax's own model under a foreign name): the lab becomes `openai`, so the entry is no longer MiniMax's and opens the openai lab instead. Evidence: read-code: the host's lab is used only when `model_lab(model)` is empty or `"anthropic"`; every other maker wins.; read-code: `lab_of_host` knows openai.com/chatgpt.com, z.ai/bigmodel.cn, xiaomimimo.com, kimi.ai/moonshot.ai and api.minimax.io/.cn - for all of them the sensible ids (`MiniMax-M2`, `glm-5.3`, `kimi-k2`, `mimo-v2.6`, `gpt-5.1`) still resolve to the host's own lab, so no realistic entry breaks.; inferred: the same `member_lab` decides the coordinator-lab rule in the provider walk, so a re-labelled entry also changes which entries that rule keeps out. Verify: In the `member_lab` unit test of crates/c3/src/panel/plan.rs (the endpoint-lab case near line 3626), add a case for a gateway id such as `gpt-4o-mini` on api.minimax.io and read the resulting lab; the observation that settles it is the lab value (`openai` today). Remedy: Keep the host's lab when the model id's maker is not the plan's own maker but the entry is declared as that plan's model (e.g. honour a declared `lab`, or exempt ids that the host's own catalog lists), and say in the CHANGELOG that a gateway id re-labels the entry.

### Prior findings

_(none)_

## Verdict: ACCEPT

The draw only replaces the entry inside a lab that already holds a seat - the labs, the seat count, the slots, the rules, the record's replay path and the explain marks all stay consistent with the old rule, and I found no input that seats two entries of one lab, an ineligible entry, fewer seats or other labs; only minor wording/coverage gaps remain.

### Blockers

_(none)_

### Unproven scenarios

- I could not run anything: this consultation has no shell, so `cargo test`, `clippy` and `c3 router replay` were not executed; the claims about the old records replaying identically rest on reading the code, not on the brief's own verification.
- The replay of the repository's recorded panels (the brief's 'identical' claim) was not re-checked by me; I only proved by reading that `LabModel::Best` reproduces the pre-patch arithmetic.
- The explain's wording on the path where the upper-tier draw is NOT certain (more tier labs than tier seats) is untested; I derived that it matches the panel by reading the pools, but no test locks it.
- The reserve's promise that it 'names the entry the ordinary seat would have had' is argued by reading (the reserve's pool and the ordinary pool coincide for unseated labs); no test asserts the equality.
- Floating-point sensitivity of the replay: `lab_chances` cubes the weights, so a record whose precise weight block is absent (rounded weights) could in principle pick a different entry than the panel; I could not quantify the exposure.

### First-run checklist (observable)

- [ ] On the first real routed panel with two entries of one lab: the record's `ext.c3.seating.lab_model` is `"draw"`, and `c3 router replay` reports no difference.
- [ ] The panel seats exactly one entry of that lab, and the entry that sits is not always the best-weighted one over many seeds.
- [ ] `c3 router explain` prints the drawn chances for every entry of the lab and the same list as the panel's own draw uses.
- [ ] The panel's seat count and the set of labs are unchanged from the pre-patch rule for the same roster, size and seed family.
- [ ] No old record (one without `lab_model`) is reported as a difference by `c3 router replay`.
