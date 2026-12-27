# Handoff 09 - Codex: council-openai

Date: 2026-12-16 20:07 local. Author: Codex (model gpt-6.2-sol, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.2-sol (provider from roster, model from roster; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 97cba09a-6ebf-48e2-aef5-9af474d5336b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: framing). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.2-sol -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-788b97b10957458e8dd47c11429f75cd.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread; no thread of lineage openai :: gpt-6.2-sol in this task's ledger; other lineage(s): meta :: muse-spark-1.3-contributor [muse], openai :: gpt-6.3-astra, zai :: GLM-5.3-Flash [zcode], grok :: grok-4.7 [grok], minimax :: MiniMax-M3.1-Flash [mcode]). Result thread: `01a2803d-d47a-7722-94ee-9cc6c595e8d3` (source: events).
Brief: `.collab/arena/handoffs/07-claude-framing-votes.md` (sha256 e31dd68cdd02). Reviewed: b70e9d4, base b70e9d465e2061606e7467bd63804d0f2d060741, tree sha256 f7fdd61039de, 0 changed files.
Bridge outcome: usable reply. Wall time: 201.3 s. Tokens: in 353051 (cached 304990), out 8065, reasoning 1621.
Quota (rollout): 5h 5% until 01:01; wk 61% until Dec 19; this run 353051 input tokens (304990 cached) in 10 calls, max 48034 per call of 475000; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Warnings: required reviewers #2, #3 share lab openai - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #4, #5 share lab zhipu - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #15, #16, #36 share lab minimax - each is seated because it is required (a panel otherwise seats one entry per lab).
Timeout: 1800 s (the default of purpose framing); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - Launch with clearly labeled community comparisons, bounded anonymous influence, and explicit rules for privacy, revisions, and the evidence needed to publish a rank. Findings: 0 blocker, 9 major, 0 minor, 0 note (F09-1..F09-9, tracked in `findings.json`). Structured reply: `handoffs/09-codex-council-openai.reply.json`.
Raw event stream: `handoffs/09-codex-council-openai.events.jsonl`.
Verbatim reply follows.

---

The draft combines two products. Community reports cover everyday work. A separately labeled benchmark could use operator-run panels and independent adjudication to support reproducible claims about bug finding. A small blinded audit of community cases is a middle option where participants can share evidence. Choose based on expected GitHub participation, how easily contributors can share evidence, and adjudication budget.

## 1. Forgery

In All, three keys can publish a model and push it up. Twenty invented wins each give them 2.4 combined weight against 0.5 from three honest keys with one opposing win each. GitHub merges keys per account, but three controlled accounts can repeat the sequence. Even one legitimate account can submit only favorable cases. My one cheap control is to cap **all unconfirmed keys together** at one voter-equivalent per pair. Show unconfirmed-only comparisons as provisional. GitHub confirmation establishes account control. Skip key age. A prepared submitter waits seven days and an honest newcomer incurs the same delay.

## 2. Privacy

Keep the separate ID. The payload omits names, paths, and code, but a rare panel, judge, purpose, and day can identify a known review. Shared IP or receipt timing, if retained, can join it to usefulness marks. GitHub confirmation also associates an account with the key. Drop judge and purpose unless a published analysis needs them, batch independently, minimize intake logs, and describe reports as pseudonymous. If one deletion succeeds and the other times out, retain the credentials needed to retry and show which deletion remains pending.

## 3. Statistics

A per-voter pair cap is reasonable. Specify how it preserves Stage 1 weights. With equal spreading, one shared-only draw gets the same total weight as one decisive case from another voter. Scale the original weights together to cap their sum. Start with head-to-head shares, voter and case counts, and intervals resampling voter identities and whole cases. Count confirmed accounts as clusters. If three voters compare only A–B and three others only C–D, an anchored fit still orders A against C. Add Bradley–Terry within well-connected groups once coverage supports it, with purpose slices where sample sizes permit.

## 4. Author as judge

Label the results **findings credited by the case judge, usually the code author**. If the author refutes a real flaw, the finder can lose to a reviewer who missed it. If the author leaves it unresolved, the finder gets no credit. Over-confirmation can favor reviewers who raise more claims. The actual direction and size need a blinded comparison against independent judgments.

## 5. First release

Ship both switch positions with head-to-head results, support counts, and provisional labels. Defer the global Elo leaderboard and admin influence dashboard. Keep revision and deletion handling. If a judge withdraws the sole counted finding and the client sends only counted cases, the old win stays visible. Send a signed withdrawal that supersedes the last revision.

## 6. Usefulness and panel seats

Choose **(b)** now. Keep attempts, failure breakdown, usable share, minutes, and findings per consultation, ordered by name. Label findings as claims. Usefulness captures coordinator satisfaction. With 86% positive marks and a 0.84 score–volume correlation, the lower bound rewards accumulated favorable marks. GLM-5.3’s 18 misses and one catch illustrate the mismatch in the local sample. Keep the operational facts after the arena launches.

For **(c)**, derive review outcomes from existing adjudication. Credit a reply for naming a confirmed blocker or major, count refuted serious claims separately, and report adjudication coverage. Leave unresolved or inapplicable reviews unscored. Until comparable arena cases accumulate, seat eligible reviewers by remaining budget with neutral quality weights, required seats, lab diversity, and random exploration. Otherwise favorable marks buy more seats and more opportunities for favorable marks.

## Requested checks

- **RC1** — From the repository root, independently re-adjudicate 20 sampled author-judged findings using existing evidence, with original rulings and model identities masked. Read-only, 90 minutes. Record whether flips systematically transfer credit between finders and reviewers who missed the claim (finding #7).

---

### Findings

- **F09-1** [major] `.collab/arena/design-stage2.md:18`, `.collab/arena/design-stage2.md:26`, `.collab/arena/design-stage2.md:30` - Fresh unconfirmed keys can satisfy the publication threshold and outweigh honest sparse participation. Trigger: Three keys report twenty fabricated wins each for a known model, while three honest keys report one opposing win each. Evidence: ran-command: The draft uses installation-generated keys, recognizes that cases may be fabricated, caps each voter independently, and shows models at three voters.; ran-command: Three voters with 20 duels contribute 2.4 combined weight. Three voters with one duel contribute 0.5 combined weight. Verify: Evaluate the release aggregator on the six-identity fixture and inspect publication eligibility and pair weight. Remedy: Cap combined unconfirmed weight per pair at one voter-equivalent and mark comparisons supported exclusively by unconfirmed submissions as provisional.
- **F09-2** [major] `.collab/arena/design-stage2.md:21`, `.collab/arena/design-stage2.md:36` - GitHub confirmation deduplicates keys by account while leaving fabricated outcomes and selective reporting eligible. Trigger: One confirmed account reports only favorable cases, or several controlled accounts submit matching fabricated results. Evidence: ran-command: The signature binds a submission to a key, and GitHub binds keys to an account. The proposed flow has no independent observation of the case or the unreported cases. Verify: Walk the eligibility rules with three confirmed account fixtures containing plausible but invented outcomes and inspect whether those outcomes count. Remedy: Label the view as account-confirmed community reports and reserve claims of independently verified performance for an independently run or audited sample.
- **F09-3** [major] `.collab/arena/design-stage2.md:10`, `.collab/arena/design-stage2.md:19`, `.collab/arena/design-stage2.md:37`, `crates/c3/src/telemetry/event.rs:226`, `crates/c3/src/telemetry/event.rs:245` - Separate voter IDs prevent a direct ID join while leaving the arena stream susceptible to correlation with usefulness telemetry or a known review. Trigger: An installation sends usefulness marks and a vote for a distinctive panel on the same day. An intake operator can compare shared attributes or retained request metadata. A GitHub confirmation creates an additional account association. Evidence: ran-command: The vote includes model classes, purpose, judge and a stable voter identity. Confirmation stores an account-derived value beside the key.; read-code: Usefulness events contain instance identity, model, purpose, judge and a client timestamp. Verify: Compare two synthetic streams with a rare shared panel and inspect which event and ingress fields retained by the planned deployment permit the join. Remedy: Keep separate identities, minimize overlapping fields and request metadata, batch arena submissions separately, and disclose residual linkability.
- **F09-4** [major] `.collab/arena/design-stage2.md:23`, `.collab/arena/design-stage2.md:46`, `README.md:600` - Dual deletion needs a recoverable partial-success state because arena votes and usefulness telemetry have separate identities and deletion credentials. Trigger: An honest user requests deletion. One intake operation succeeds, the other times out, and exact retry credentials are lost or the command reports completion. Evidence: ran-command: The draft adds a signed deletion and acknowledges two deletions without specifying partial success.; ran-command: The existing deletion flow uses a separate public reference and persists pending work after an unconfirmed delete. Verify: Inject a timeout into either deletion after the other succeeds and verify that a retry finishes the pending deletion before reporting completion. Remedy: Persist independent deletion status and credentials until each intake acknowledges deletion, and block pending data from being uploaded again.
- **F09-5** [major] `.collab/arena/design-stage2.md:27`, `crates/c3-core/src/arena.rs:388` - The pair weighting rule leaves open whether Stage 1's quarter-weight shared-only draw retains its lower weight. Trigger: Two voters each report one case on the same pair. One case is decisive and the other is a shared-only draw. Equal spreading gives each voter the same total weight. Evidence: read-code: A decisive duel has weight 1 and a shared-only draw has weight 0.25.; ran-command: The draft defines total weight using the number of duels and leaves the interaction with raw duel weights unspecified. Verify: Compare the weighted inputs for one decisive case and one shared-only draw, reported by separate voters for the same pair. Remedy: Specify a common scaling factor for each voter's raw duel weights on a pair, such as dividing each raw weight by the greater of one and their sum.
- **F09-6** [major] `.collab/arena/design-stage2.md:29`, `.collab/arena/design-stage2.md:30`, `crates/c3-core/src/arena.rs:422` - A pooled leaderboard can order models from disconnected comparison groups even when each model has three voter identities. Trigger: Three voters compare only A with B and three others compare only C with D. The fixed anchor yields a single numerical order despite no observed path between groups. Evidence: read-code: The reusable fit adds a fixed virtual opponent and starts each model with half a virtual win.; ran-command: With three voters per pair, 20 duels per voter, and winner shares of 1.0 and 0.75, the fit produced A 1688 and C 1576 despite no connecting comparison. Verify: Feed disconnected and single-bridge fixtures to the proposed renderer and check whether it presents cross-group rank as supported. Remedy: Publish direct pair shares and support first. If a fit is added, expose connectivity, gate cross-group comparisons, and resample complete case blocks within voter identities.
- **F09-7** [major] `.collab/arena/handoffs/07-claude-framing-votes.md:23`, `.collab/arena/design.md:66`, `.collab/arena/design.md:74`, `crates/c3-core/src/arena.rs:208` - Author judgments can reverse or suppress credit for reviewers who find flaws in the author's own code. Trigger: One reviewer alone identifies a real major flaw. The author refutes it with recorded evidence or leaves it unresolved. The reviewer loses the unit to a silent peer in the first case and gets no credit in the second. Evidence: ran-command: The brief says the judge usually wrote the code under review.; read-code: Recorded adjudication determines proof and refutation, which feed opposite sides of the duel. Verify: Blindly re-adjudicate sampled author-judged findings and compare which reviewers receive credit under each ruling. Remedy: Disclose the judge's usual role and use an independent blinded sample to estimate how much the adjudication changes results.
- **F09-8** [major] `.collab/arena/design-stage2.md:8`, `.collab/arena/design-stage2.md:26`, `.collab/arena/design.md:25`, `.collab/arena/design.md:71` - The transmission protocol leaves the last published outcome stale when a previously counted case loses all its scoring units. Trigger: A user uploads a one-finding win and later withdraws that judgment. The case now has no duel, so a sender that emits only counted cases sends nothing and the old revision still contributes. Evidence: ran-command: The draft specifies retransmission when more is settled and retention of the latest revision. It leaves withdrawal of a previously counted case unspecified.; ran-command: Stage 1 supports taking back a judgment and excludes cases with no decided scoring units from the rating. Verify: Upload a counted fixture, retract its only judgment, and replay the old revision after the withdrawal to check that its weight stays zero. Remedy: Define signed, higher-revision withdrawals and retain the revision watermark so an old payload cannot restore the duel.
- **F09-9** [major] `.collab/arena/handoffs/07-claude-framing-votes.md:26`, `plugin/skills/consult/SKILL.md:219`, `crates/c3/src/panel/routing.rs:373`, `crates/c3/src/panel/plan.rs:1192` - Subjective usefulness marks can reward reassuring reviews in public and reinforce their representation in locally routed panels. Trigger: A frequently seated reviewer repeatedly gets favorable marks for plausible replies that miss real defects. Its public lower bound can improve as marks accumulate and its local mark history can increase its odds of being seated again. Evidence: ran-command: The brief supplies the public scoring method, 86% useful marks, a 0.84 rank correlation with volume, and GLM-5.3's local miss and catch counts.; read-code: The local router derives a score from usefulness marks and multiplies that score by the plan's budget multiplier. The public lower-bound formula and local routing formula are distinct. Verify: Replay local seat selection with the same eligible roster, budgets and seeds using the current mark-derived score and neutral quality, then compare how seat frequencies track audited findings. Remedy: Remove the public usefulness score and rank, retain factual aggregates, and use neutral quality weights with budget and exploration until adjudicated performance is sufficiently supported.

### Prior findings

_(none)_

## Verdict: ADVISE

Launch with clearly labeled community comparisons, bounded anonymous influence, and explicit rules for privacy, revisions, and the evidence needed to publish a rank.

### Blockers

_(none)_

### Unproven scenarios

- Stage 2 is a draft, so production intake validation, logging, deletion and GitHub key grouping were unavailable for inspection.
- The expected confirmed-voter coverage, effort required to obtain additional GitHub accounts, and stability under correlated submissions are unknown.
- The prevalence and direction of author-judge bias and its variation by purpose need independent adjudication.
- The brief supplied the public usefulness snapshot and local GLM-5.3 outcomes. I did not independently reproduce those measurements.

### First-run checklist (observable)

_(none)_
