# Handoff 16 - MiniMax (mcode): council-minimax

Date: 2026-12-16 20:06 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (env MINIMAX_API_KEY set).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: c686f22c-9318-4295-a999-05ce78aa9d6a.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: framing). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-7e99164487b440b7b0af534b69b86562` of HEAD b70e9d465e2061606e7467bd63804d0f2d060741 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage minimax :: MiniMax-M4 in this task's ledger; other lineage(s): zai :: GLM-5.3-Flash [zcode], grok :: grok-4.7 [grok], minimax :: MiniMax-M3.1-Flash [mcode]). Result thread: `mvs_474fdf99370f46869fa74bb2e3860a4b` (source: events).
Brief: `.collab/arena/handoffs/07-claude-framing-votes.md` (sha256 e31dd68cdd02). Reviewed: b70e9d4, base b70e9d465e2061606e7467bd63804d0f2d060741, tree sha256 f7fdd61039de, 0 changed files.
Bridge outcome: usable reply. Wall time: 236.5 s. Tokens: in 40525 (cached 310528), out 17454, reasoning 0.
Engine turns: 1.
Warnings: required reviewers #2, #3 share lab openai - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #4, #5 share lab zhipu - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #15, #16, #36 share lab minimax - each is seated because it is required (a panel otherwise seats one entry per lab).
Timeout: 1800 s (the default of purpose framing); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - The draft under review is absent from this worktree, and the framing's goal ("nobody can forge the values") has to be restated before any of the six answers can be acted on. Findings: 1 blocker, 7 major, 1 minor, 1 note (F16-1..F16-10, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/16-mcode-council-minimax.reply.json`.
Raw event stream: `handoffs/16-mcode-council-minimax.events.jsonl`.
Verbatim reply follows.

---

# Framing first

**The draft is not in this tree.** `.collab/arena/design-stage2.md` is absent at HEAD b70e9d465e20; `arena_case` occurs once in the repository, in the brief itself. I answer from the brief's summary, so payload claims are conditional (finding #1).

**The goal cannot be met as stated.** With an open-source client nothing separates a real installation from a forged one: the only asymmetric key here verifies downloads inbound (`crates/c3/src/router/sign.rs:1-26`); nothing signs what an installation sends. A vote key or key age proves key possession only. Reachable instead: bounded influence per voter and a recomputable table. Say so on the page.

**Not listed in the brief:** publish anonymised duel records so the page is recomputable; reuse the LMArena table already downloaded (`crates/c3/src/router/arena.rs`) as an external check; cap and rate-limit at the hub, at no client cost.

**To choose I need:** the exact `arena_case` payload, who computes `w`, whether one installation may hold several voter ids, and whether votes ride the telemetry switch.

## 1. Forgery

All votes: the cheap attack is generating instance ids (free, 64 hex) and posting cases where one model names everything; a self-asserted key age does not stop it. GitHub view: one real account confirming many voter keys. **One measure:** a hub-side cap on total weight per voter and per IP — no client work, stops both. Key age is worth having only if anchored to GitHub account age.

## 2. Privacy

`instance_id = sha256(salt + machine name)` is stable and rides consultation and rating events alike (`telemetry/mod.rs:292-294`, `event.rs:40`, `event.rs:229`); `consult_ref` joins a consultation to its mark (`event.rs:93-95`). An `arena_case` carrying either links the votes to that installation's usefulness marks. Send no tree, brief or diff hash — a hash of a public tree names the project. A separate voter id pays only if fresh, random, stored apart, never sent with `instance_id`.

## 3. Statistics

`w = n/(n+5)` is backwards: weight per vote rises with the voter's own count, so a heavy honest user is discounted and one-vote Sybils are not. Cap total mass per voter. One BT fit over all pairs treats a four-model case's six duels as independent (`design.md:17`, `design.md:78-87`); the case bootstrap survives, the point estimate over-weights large panels. Weight each case once.

## 4. Judge bias

Yes, and in a nameable direction: the coordinator's model sits out, but its lab's other models play (`design.md:55-57`), while the same coordinator confirms severities and refutes rival claims (`design.md:68-70`) — and a refuted claim loses to everyone who did not name it. The pull is toward the coordinator's lab. Show found-alone and refuted beside the rating.

## 5. Leave out

GitHub votes and the switch, key age, the separate voter id, per-case drill-down. Ship capped all-votes, the range, `provisional`.

## 6. The old table

The score described is not in this repository; the local one is `w = (yes + 0.5·partly + 2p)/(n + 4p)` scaled to `[0.25, 2]` (`scoreboard/routing.rs:259-265`). At 86 % useful and 3 % no, a lower posterior bound is driven by n — hence 0.84 with mark count: it measures how often a model was seated. GLM-5.3 (18 passes, 1 catch) is the counter-example. Do (b) now, (d) once the arena has numbers; (c) needs ground truth the mark lacks. Until then seat by budget and rotation — the acceptor draw already omits the usefulness score (`panel/run.rs:3053-3057`).

## Requested checks

- **RC1** (repo root, read-only, 2 min): `git log --all --oneline -- .collab/arena/design-stage2.md` — a hit settles finding #1; none means the draft was never committed.
- **RC2** (repo root, read-only, 1 h): join `.collab/*/findings.json` ratings to `sessions.json` by `consult_id`; print the share of `yes` marks whose consultation produced a finding judged blocker or major — near 86 % means the mark carries no signal (Q6).
- **RC3** (hub repo, workspace-write, 2 h): replay 10 000 synthetic instance ids, one vote each, through the intake and the weighting rule — a table shift beyond the bootstrap range confirms finding #3.

---

### Findings

- **F16-1** [blocker] `.collab/arena/design-stage2.md`, `.collab/arena/handoffs/07-claude-framing-votes.md:3` - The draft the brief asks to improve does not exist in this worktree at HEAD b70e9d465e20, so no question about its payload, its event shape or its weighting code can be answered from evidence. Trigger: Any reviewer asked to review design-stage2.md from this repository. Evidence: read-code: The directory holds design.md, findings.json, sessions.json and handoffs/ only; no design-stage2.md.; ran-command: Exactly one occurrence, in .collab/arena/handoffs/07-claude-framing-votes.md; no code or draft mentions the event.; read-code: The brief itself names the file as 'the draft in question'. Verify: In the live checkout run `git log --all --oneline -- .collab/arena/design-stage2.md` and `git status --short .collab/arena` to see whether the draft exists uncommitted or in another branch. Remedy: Commit the draft (or paste its text into the brief) before the next consultation round; until then treat every answer about the payload as conditional.
- **F16-2** [major] `crates/c3/src/router/sign.rs:1`, `crates/c3/src/telemetry/mod.rs:44` - No part of the client can prove that an event came from a genuine installation: the only asymmetric key in the tree verifies hub-signed downloads inbound, nothing signs what an installation sends, so a client vote key or a key age is self-asserted and forgeable. Trigger: An attacker builds a modified binary or posts events directly to the intake endpoint https://xelth.com/T. Evidence: read-code: ed25519 is used only to verify priors.json.sig against pinned maintainer keys; no private key material ever exists client-side.; ran-command: No matches: the outbound event path has no signature, key or proof-of-installation code.; read-code: The hub base URL is a plain constant; the client can also be pointed elsewhere, and the payload is a typed allowlist with no authenticity field. Verify: Inspect the hub intake for any check that an event came from a real installation (proof of work, attestation, key registration); absent one, the claim stands. Remedy: Restate the page's promise as 'self-reported, capped per voter, recomputable' and publish the anonymised duel records; keep a key age only if it is anchored to something the hub can check independently, such as a GitHub account's creation date.
- **F16-3** [major] `.collab/arena/handoffs/07-claude-framing-votes.md:21` - The weighting w = n/(n+5) increases a voter's per-vote weight with that voter's own vote count, which discounts heavy honest users and leaves one-vote Sybil voters at their cheapest. Trigger: An attacker creates many voter identities that each cast a single vote for the same model pair. Evidence: inferred: The brief states the rule; stage 1 already limits a pair to one duel per case, so n must be a per-voter count and w rises from 1/6 at n=1 toward 1 as n grows.; read-code: 'At most one duel per pair and case' - the only existing bound on how often a voter can move a pair. Verify: Simulate the rule for a 50-vote honest voter against 50 one-vote voters on one pair and compare total weight; the Sybil side should carry about eight times the mass. Remedy: Cap total mass per voter (for example one unit of weight per voter per pair, or a fixed budget per voter), and cap per IP at the hub, instead of scaling per-vote weight by n.
- **F16-4** [major] `.collab/arena/design.md:17`, `.collab/arena/design.md:78`, `.collab/arena/design.md:84` - One Bradley-Terry fit over every pairwise duel treats the k(k-1)/2 duels of one k-model case as independent observations, so cases with large panels dominate the point estimate even though they share one outcome. Trigger: Any case with three or more players, which the rules explicitly allow. Evidence: read-code: 'Any number of models can take part in one case ... counted one against one for every possible pair'.; read-code: The duel is defined per pair and the rating is one MM fit to convergence; only the range resamples cases, so the uncertainty is case-aware but the estimate is not. Verify: Refit the same records with each case's duels down-weighted to one case-level observation and compare the order of the table. Remedy: Weight each case once (or fit a case-level likelihood) and keep the case-level bootstrap for the range; state on the page that a four-model case is one observation, not six.
- **F16-5** [major] `crates/c3/src/telemetry/mod.rs:292`, `crates/c3/src/telemetry/event.rs:40`, `crates/c3/src/telemetry/event.rs:229`, `crates/c3/src/telemetry/event.rs:93` - The installation id is a stable sha256(salt + machine name) carried by both consultation and rating events, and consult_ref joins a consultation to its usefulness mark, so an arena_case event that carries either field links the votes to the same installation's usefulness marks. Trigger: The stage-2 event reuses instance_id or consult_ref, or is sent in the same envelope as a consultation event. Evidence: read-code: 'The stable, anonymous installation id: sha256(salt + machine name) where the salt is 32 random bytes written once.'; read-code: Both Event and RatingEvent carry pub instance_id: String.; read-code: consult_ref is 'the random id that links this consultation to its rating events' and is set on both event types. Verify: Build one arena_case and one rating event from the same ledger entry in a test and check whether any id field is shared. Remedy: Give arena votes a fresh random voter id stored apart from the telemetry salt, never send instance_id or consult_ref with it, and send no tree, brief or diff hash (a hash of a public tree identifies the project).
- **F16-6** [major] `crates/c3/src/telemetry/mod.rs:48`, `crates/c3/src/telemetry/mod.rs:52` - The published first-run notice promises 'one anonymous event per consultation' and names what is sent; an always-on arena vote is a second event type and a new data class that the notice, and the stated scope of `c3 forget-me`, do not cover. Trigger: Shipping stage 2 with votes on by default, as decided. Evidence: read-code: The NOTICE constant lists the payload, the off switch and the erasure command; it speaks of one event per consultation only.; read-code: forget erases 'everything this installation ever sent' through the recorded references; a new event type needs its references recorded the same way or it survives erasure. Verify: Read README 'Telemetry' and the complaint module's forget path for whether a second event type is spooled, referenced and erased. Remedy: Extend the notice, the README and the forget-me path to name the arena vote before the first vote is sent; otherwise the published contract is false at first run.
- **F16-7** [major] `.collab/arena/design.md:55`, `.collab/arena/design.md:68` - The judge is usually the model that wrote the code, its lab's other models still play, and the same coordinator both confirms severities and refutes rival claims; a refuted claim loses to everyone who did not name it, so one coordinator's rejections can move a rival's rating with no independent check. Trigger: A coordinator of lab L refutes a blocker claimed by a model of another lab in a case where an L model also plays. Evidence: read-code: Only the coordinator's own model and the by_model of findings used in the case are left out, compared by family; other models of the same lab remain players.; read-code: A refuted claim counts against its claimant against every player who did not name it, and the refutation is the coordinator's own act with evidence. Verify: Over this repository's .collab records, count refutations by coordinator lab against claimant lab and compare with the base rate of refutations. Remedy: Name the direction on the page, show found-alone and refuted beside the rating, and consider requiring a second judge for a refutation that costs a claimant a duel.
- **F16-8** [major] `crates/c3/src/scoreboard/routing.rs:259`, `crates/c3/src/scoreboard/routing.rs:293` - The usefulness score the brief describes (5th percentile of a Dirichlet posterior) does not exist in this repository; the local routing score is a shrunk mean w = (yes + 0.5*partly + 2p)/(n + 4p) scaled into [0.25, 2], so the page's number cannot be reproduced or checked from this tree and differs from the one that seats panels. Trigger: Anyone trying to reproduce the page's score, or to reconcile it with the weight that seats a panel. Evidence: read-code: routing_rate is the shrunk mean scaled to [0.25, 2] with p = 0.5; routing_score falls back to the all-purpose rate and then to the neutral 1.125 below three marks.; ran-command: No scoring code matches; the only hits are prose in the handoffs. Verify: Locate the hub's scoring code for the page and compare its formula with routing.rs; publish both if they differ. Remedy: Publish the exact formula and its source next to the table, and state which number seats panels.
- **F16-9** [note] `.collab/arena/handoffs/07-claude-framing-votes.md:29` - With 86 % useful and 3 % no, a lower posterior bound is driven almost entirely by the number of marks, which explains the 0.84 rank correlation with mark count: the score measures how often a model was seated, not how well it reviewed. Trigger: Reading the table as a quality ranking while one model is seated far more often than another (budget, availability, roster position). Evidence: inferred: 992 useful, 121 partial, 38 no over 39 rows, with a 0.84 rank correlation between score and mark count, and GLM-5.3 near the top while passing 18 real problems in the operator's own cases.; read-code: The local score likewise falls back to neutral below three marks, so a rarely seated model cannot separate from the prior at all. Verify: Recompute the score with each model's marks subsampled to the smallest n in the table and check whether the order survives. Remedy: Report marks count beside the score, and do not order the public table by it.
- **F16-10** [minor] `crates/c3/src/router/arena.rs:1`, `crates/c3/src/work/arena.rs`, `crates/c3/src/cli/arena.rs`, `crates/c3-core/src/arena.rs` - The name 'arena' already means the downloaded LMArena ranking table and the `c3 work --arena` mode in this codebase; a public arena page and an event called arena_case will be confused with them in help texts, in `c3 router explain` attribution and on the page. Trigger: A user reads the router's attribution line or the page and meets two different 'arena' tables. Evidence: read-code: 'The ranking table of the acceptor draw: the Arena coding (webdev) board' read from <codex home>/c3/maintain/arena.json, with its own attribution string.; read-code: Six files already carry the name, including the stage-1 rating module. Verify: Grep the help texts and the site copy for both meanings and check that a user can tell which table a number comes from. Remedy: Name the new board and its event distinctly (for example 'audit board' and audit_case) and keep the existing arena naming for the downloaded ranking.

### Prior findings

_(none)_

## Verdict: ADVISE

The draft under review is absent from this worktree, and the framing's goal ("nobody can forge the values") has to be restated before any of the six answers can be acted on.

### Blockers

- **F16-1** `.collab/arena/design-stage2.md`, `.collab/arena/handoffs/07-claude-framing-votes.md:3` - The draft the brief asks to improve does not exist in this worktree at HEAD b70e9d465e20, so no question about its payload, its event shape or its weighting code can be answered from evidence. Verify: In the live checkout run `git log --all --oneline -- .collab/arena/design-stage2.md` and `git status --short .collab/arena` to see whether the draft exists uncommitted or in another branch. Remedy: Commit the draft (or paste its text into the brief) before the next consultation round; until then treat every answer about the payload as conditional.

### Unproven scenarios

- The exact arena_case payload, the hub intake rules and the hub-side weighting code are not in this tree, so findings #3 and #5 are conditional on the draft's wording.
- No event was actually sent: the instance_id and consult_ref join is read from the client code, not observed at the hub.
- The page's Dirichlet score could not be located anywhere in this repository; its formula is taken from the brief.
- The 0.84 rank correlation and the GLM-5.3 record are the brief's own measurements and were not recomputed here.
- Whether the hub can observe a GitHub account's age, and whether one GitHub account may confirm several voter keys, is unknown.

### First-run checklist (observable)

_(none)_
