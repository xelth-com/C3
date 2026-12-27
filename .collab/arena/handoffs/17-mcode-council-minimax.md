# Handoff 17 - MiniMax (mcode): council-minimax

Date: 2026-12-16 20:11 local. Author: MiniMax (mcode) (model MiniMax-M3.1-Flash, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M3.1-Flash [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (usable reply 4 min ago).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: 1461ed3f-1c8d-4f3a-bb50-e6cc669770d9.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: framing). Argv: `mcode exec --model minimax/MiniMax-M3.1-Flash --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-87439b48e2464bad824a4b6c449080ee` of HEAD b70e9d465e2061606e7467bd63804d0f2d060741 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_66c73747ada147f885fdcee006e36800` (source: events).
Brief: `.collab/arena/handoffs/07-claude-framing-votes.md` (sha256 e31dd68cdd02). Reviewed: b70e9d4, base b70e9d465e2061606e7467bd63804d0f2d060741, tree sha256 f7fdd61039de, 0 changed files.
Bridge outcome: usable reply. Wall time: 287.8 s. Tokens: in 68734 (cached 601600), out 25898, reasoning 0.
Engine turns: 1.
Warnings: required reviewers #2, #3 share lab openai - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #4, #5 share lab zhipu - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #15, #16, #36 share lab minimax - each is seated because it is required (a panel otherwise seats one entry per lab).
Timeout: 1800 s (the default of purpose framing); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - Framing review: the goal as stated is unreachable, the draft itself is absent from this tree, and the draft's event, weighting and publication rules need Sybil, selection, privacy, statistics and judge-bias corrections before anything is built. Findings: 1 blocker, 5 major, 2 minor, 0 note (F17-1..F17-8, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/17-mcode-council-minimax.reply.json`.
Raw event stream: `handoffs/17-mcode-council-minimax.events.jsonl`.
Verbatim reply follows.

---

## Framing: what the brief skips

**The stated goal cannot be met.** With an open-source client nothing separates a real installation from a forged one; the only asymmetric key in the tree verifies downloads inbound (`crates/c3/src/router/sign.rs`). A vote key or its age proves key possession only. The publishable promise is narrower: reported performance on cases that survived the author's own check, recomputable from a public per-case log.

**The cheapest attack is selection, not forgery.** One installation sending only the cases its favourite model won moves the table with zero crypto work; rate limits bound volume, not selection.

**The seat is the data-collection mechanism.** Seats decide which pairs are ever compared, so seating should buy coverage, not a score.

Not listed: an append-only public per-case log; case ids committed before judging, so suppression leaves a gap; hub-side caps; the GitHub-confirmed fit as the only ranked table, all-votes as raw counts; an independent benchmark with judges who did not write the code; the LMArena board already downloaded (`crates/c3/src/router/arena.rs`) as an external check.

To choose between them I need the adversary (prankster or labs competing for seats), whether the hub may log IPs, how many installations will exist, and whether the page may show raw counts.

## 1. Forgery

All votes: run C3 locally, craft a case where X names every problem and Y names none, sign it with three fresh keys, post three events, and the table shows X above Y. GitHub view: the same, but each key needs a confirmed account, so Sybil cost is accounts, not crypto; if keys merge per account, one honest account still holds one vote-equivalent and can report only wins.

One measure: **bounded, visible influence** - every voter and confirmed account capped at one vote-equivalent per pair, plus an append-only public per-case log so a selective reporter's gaps show. The cap costs the client nothing; the log is what makes the cap sufficient. Key age pays only if anchored to something the hub can check (GitHub account creation date); a self-asserted seven-day age is only a script's waiting time.

## 2. Privacy

Yes. `instance_id = sha256(salt + machine name)` (`crates/c3/src/telemetry/mod.rs:292`) rides consultation and rating events, and `consult_ref` joins a consultation to its mark (`crates/c3/src/telemetry/event.rs:97`); a vote carrying either links the votes to that installation's usefulness marks. Work leaks through purpose class, topic, model set, day and counts; a tree or brief hash names the project outright.

The separate voter id pays only if fresh, random, stored apart from the telemetry salt, never sent beside those ids, erasable alone. The published notice promises one anonymous event per consultation and everything this installation ever sent (`crates/c3/src/telemetry/mod.rs:48-52`); a second always-on event type breaks that contract at first run (finding #4). Drop judge and purpose from the vote.

## 3. Statistics

Not sound as one flat fit. `w = n/(n+5)` is fine as a per-voter-pair cap if it saturates summed base weight (decisive 1, draw 1/4), not duel counts; but a ten-model case hands one voter 45 duels against one, so influence is not equal across voters. The fit also treats a case's k(k-1)/2 duels as independent while the range resamples cases (`crates/c3-core/src/arena.rs:408,442,578`): the estimate is case-blind. Use one pseudo-duel per voter-pair (mean score, saturated weight), scale each case to one observation, fit BT within connected components, bootstrap voters then cases, keep sparse rows provisional.

## 4. Judge bias

Yes, with a direction. The judge (usually the author) confirms and refutes; a refuted claim loses to everyone who did not name it (`.collab/arena/design.md:66-70`, `crates/c3-core/src/arena.rs:372`), so the author's rejection transfers credit to models that missed the bug, while the author's lab's other models stay players (`design.md:55-57`). Name on the page: judges wrote the code they adjudicate and sit out scoring; rulings favour agreement with the author; refutations move credit to models that missed the bug; unjudged findings stay invisible. Publish found-alone, refuted, and the share still waiting.

## 5. Leave out of v1

Ranked tables for both views until coverage exists, key age, the per-case drill-down UI (ship the log export instead), re-send machinery beyond one withdrawal event, precise ranges, influence dashboards, and the name arena (it already means the downloaded LMArena board). Keep intake, one case-level log, the switch, deletion, provisional labels, raw counters.

## 6. The old table

(b) now, (d) later, never (a); (c) needs an independent marker, so no zero-work repair exists. At 86 per cent useful the mark barely discriminates, and a 5th-percentile Dirichlet score is mostly a function of n, which is exactly the 0.84 correlation with mark count: it measures how often a model was seated, not how well it reviewed. GLM-5.3 (one catch in eighteen passes, near the top) is the counterexample. The page's number is also not the number that seats panels: routing uses a shrunk mean scaled to [0.25,2] (`crates/c3/src/scoreboard/routing.rs:259`, `crates/c3/src/panel/plan.rs:1192`). Keep facts with denominators; keep marks private.

Until then: seat by budget, eligibility, lab diversity and exploration, with the usefulness multiplier neutralised, rotating to cover under-measured models.

## Requested checks

- RC1 (finding #1) repo root, read-only, 2 min: `git log --all --oneline -- .collab/arena/design-stage2.md; git status --short .collab/arena` - whether the draft exists uncommitted.
- RC2 (Q6) repo root, read-only, 1 h: join `.collab/*/findings.json` severities to `sessions.json` by consult_ref; share of useful marks whose consultation yielded a blocker or major - whether the mark carries signal.
- RC3 (finding #2) repo root, workspace-write, 1 h: fit one 4-player case against four 2-player cases through `c3-core` arena::fit - size of the case-blindness.
- RC4 (finding #4) repo root, read-only, 30 min: read the forget path in `crates/c3/src/telemetry/complaint.rs` - whether a new event type's references are erased.
- RC5 (Q6) live checkout, read-only, 5 min: `c3 arena --json` - today's cases and duels.

---

### Findings

- **F17-1** [blocker] `.collab/arena/design-stage2.md`, `.collab/arena/handoffs/07-claude-framing-votes.md:3` - The draft the brief asks to improve is absent from this worktree at HEAD b70e9d465e20, so every payload-level answer (event shape, key/age rule, where w is computed, hub intake rules) is conditional on quotations in other handoffs rather than on the draft itself. Trigger: Any reviewer asked to review .collab/arena/design-stage2.md from this repository. Evidence: read-code: The directory holds design.md, findings.json, sessions.json and handoffs/ only; there is no design-stage2.md.; read-code: The term occurs only in the brief and in the two other council replies that quote the draft; it appears in no code, event schema or draft file in this tree.; inferred: Those replies cite design-stage2.md with line numbers (show-threshold at 3 voters, per-key Ed25519, 7-day key age), which can only come from a copy that is not in this worktree. Verify: In the live checkout run `git log --all --oneline -- .collab/arena/design-stage2.md` and `git status --short .collab/arena` to see whether the draft exists uncommitted or on another branch. Remedy: Commit the draft (or paste its text into the brief) before the next council round; until then label every payload-level conclusion as conditional on the quoted lines.
- **F17-2** [major] `crates/c3-core/src/arena.rs:408`, `crates/c3-core/src/arena.rs:442`, `crates/c3-core/src/arena.rs:578` - The stage-1 rating treats a case's k(k-1)/2 duels as independent observations in the point estimate while only the range resamples cases, so a four-model case weighs six times a two-model case in the fit even though it is one case. Trigger: Any case with three or more players, which the rules explicitly allow. Evidence: read-code: case_duels emits one duel for every pair of players.; read-code: fit accumulates every duel's weight into the wins vector and into a per-pair weight map, with no case-level factor.; read-code: the bootstrap resamples whole cases, so the uncertainty is case-aware while the point estimate is not. Verify: Fit one case with four players against four cases with two players using the same outcome and compare the resulting ratings via a test in c3-core. Remedy: Scale each case's pair weights by 1/(k-1) (or fit a case-level likelihood) so one case is one observation, and state that on the page.
- **F17-3** [major] `.collab/arena/design.md:55`, `.collab/arena/design.md:66`, `.collab/arena/design.md:68`, `crates/c3-core/src/arena.rs:372` - Because a refuted claim counts against its claimant against every player who did not name it, and the coordinator's own model is excluded only by family while the coordinator's lab's other models remain players, the judge's rulings move other models' ratings toward its own lab, and the page does not name this direction. Trigger: A coordinator of lab L refutes a blocker claimed by another lab's model in a case where an L model also plays. Evidence: read-code: the coordinator's model and the by_model of findings are left out compared by family; other models of the same lab remain players.; read-code: proven and refuted units are defined by the judge's confirmation and evidenced rejection.; read-code: refuted_against counts a refuted claim against its claimant against every other player who did not name it. Verify: Over this repository's .collab records, count refutations by coordinator lab against claimant lab and compare with the base rate of refutations. Remedy: Name the direction on the page, publish found-alone and refuted beside the rating, and require a second judge for a refutation that flips a duel.
- **F17-4** [major] `crates/c3/src/telemetry/mod.rs:48`, `crates/c3/src/telemetry/event.rs:37`, `crates/c3/src/telemetry/event.rs:226` - The published first-run notice and the forget-me promise cover one anonymous event per consultation and everything this installation ever sent; an always-on arena vote is a second event type and a new data class, so shipping it makes the published contract false at first run and the erase path may not cover the new references. Trigger: Stage 2 ships with votes on by default, as decided. Evidence: read-code: NOTICE says one anonymous event per consultation goes to the hub and that c3 forget-me erases everything this installation ever sent.; read-code: two separate typed event shapes with separate allowlists exist (consultation, rating); a third type has no place in the notice. Verify: Read the forget path in crates/c3/src/telemetry/complaint.rs to see whether a new event type's references are recorded and erased with the same transaction. Remedy: Extend NOTICE, the README telemetry section and the forget path to name the arena vote before the first vote is sent.
- **F17-5** [major] `crates/c3/src/scoreboard/routing.rs:259`, `crates/c3/src/panel/plan.rs:1192` - The usefulness score described in the brief (5th percentile of a Dirichlet posterior) does not exist in this repository and is not the number that seats panels; the routing score is a shrunk mean scaled into [0.25,2], so a public score and order would be neither reproducible nor the steering quantity. Trigger: A reader tries to reproduce the page's score, or an operator reconciles it with who gets seated. Evidence: read-code: routing_rate = (yes + 0.5*partly + 2p)/(count + 4p) with p = 0.5, scaled into [0.25,2].; read-code: the ordinary draw weight is score.score * mult, so the routing score steers seats.; read-code: no scoring code matches; the only hits are prose in the handoff files. Verify: Locate the hub's scoring code for the published page and compare its formula with routing.rs; publish both formulas. Remedy: Publish the exact formula and its source next to the table, say which number seats panels, and keep the marks as a private coordinator diagnostic.
- **F17-6** [major] `crates/c3/src/telemetry/mod.rs:292`, `crates/c3/src/telemetry/event.rs:40`, `crates/c3/src/telemetry/event.rs:97` - The installation id is a stable sha256(salt + machine name) carried by the consultation and rating events, and consult_ref joins a consultation to its mark, so an arena_case event carrying either of them links the votes to that installation's usefulness marks. Trigger: The stage-2 vote reuses instance_id or consult_ref, or is sent in the same envelope as a consultation event. Evidence: read-code: the stable, anonymous installation id: sha256(salt + machine name), salt written once.; read-code: both Event and RatingEvent carry pub instance_id: String.; read-code: consult_ref, the id that links a consultation to its rating events, is present on both event types. Verify: Build one arena vote event and one rating event from the same ledger entry in a test and check whether any id field is shared. Remedy: Give votes a fresh random voter id stored apart from the telemetry salt, never send instance_id or consult_ref with it, and send no tree, brief or diff hash.
- **F17-7** [minor] `crates/c3-core/src/arena.rs:425` - The single fixed opponent at 1500 gives a numeric order across groups that never met each other, so the table implies comparisons that no observed duel supports. Trigger: Voters compare A with B and other voters compare C with D; all four appear in one ordered table. Evidence: read-code: fit anchors every player against one fixed virtual player at START=1500 and returns one rating per player, with no connectivity condition. Verify: Fit two disconnected synthetic pairs and inspect whether the presentation assigns one common ordinal rank across them. Remedy: Compute connected components from real duels and restrict ordering to a component, showing direct support per row.
- **F17-8** [minor] `crates/c3/src/router/arena.rs:1`, `crates/c3/src/work/arena.rs`, `crates/c3-core/src/arena.rs:1` - The name arena already denotes the downloaded LMArena coding board and the c3 work --arena mode, so a public arena page and an event named arena_case will collide with it in help texts and attribution lines. Trigger: A user reads the router attribution line and then the new public page. Evidence: read-code: the module reads arena.json, the Arena coding (webdev) board, and carries its own attribution string.; read-code: six files already carry the name for the stage-1 rating and the work mode. Verify: Grep the help texts and site copy for both meanings and check that a user can tell which table a number comes from. Remedy: Give the new board and its event a distinct name and keep the existing naming for the downloaded ranking.

### Prior findings

_(none)_

## Verdict: ADVISE

Framing review: the goal as stated is unreachable, the draft itself is absent from this tree, and the draft's event, weighting and publication rules need Sybil, selection, privacy, statistics and judge-bias corrections before anything is built.

### Blockers

- **F17-1** `.collab/arena/design-stage2.md`, `.collab/arena/handoffs/07-claude-framing-votes.md:3` - The draft the brief asks to improve is absent from this worktree at HEAD b70e9d465e20, so every payload-level answer (event shape, key/age rule, where w is computed, hub intake rules) is conditional on quotations in other handoffs rather than on the draft itself. Verify: In the live checkout run `git log --all --oneline -- .collab/arena/design-stage2.md` and `git status --short .collab/arena` to see whether the draft exists uncommitted or on another branch. Remedy: Commit the draft (or paste its text into the brief) before the next council round; until then label every payload-level conclusion as conditional on the quoted lines.

### Unproven scenarios

- The exact arena_case payload, the hub intake rules and where w is computed are not in this tree, so every payload-level statement is conditional on the draft's quoted lines.
- The usefulness measurements (992 useful, 121 partial, 38 no, 0.84 rank correlation, GLM-5.3 passing 18 problems and catching one) are the brief's own numbers and were not recomputed here.
- The judge's confirm and refute rates per lab, and whether author-judges confirm more readily than independent judges, were not measured on a sample of judged cases.
- Whether the hub may observe a GitHub account's creation date, and the real cost of GitHub account creation, are outside this repository.
- Whether the operator prefers representative everyday workloads or independently reproducible results is unknown, and it decides which of the two products (self-reported table vs independent benchmark) the page should be.

### First-run checklist (observable)

_(none)_
