# Handoff 12 - Meta Muse (muse): council-meta

Date: 2026-12-16 20:03 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: d3bb1797-499d-4f7c-90c3-004b85e4b9e3.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: framing). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-296334875bd546d5ad29b0210d0f4363.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): zai :: GLM-5.3-Flash [zcode], grok :: grok-4.7 [grok], minimax :: MiniMax-M3.1-Flash [mcode]). Result thread: `01a2803b-1ee7-7931-99b1-b5816623e3b8` (source: events).
Brief: `.collab/arena/handoffs/07-claude-framing-votes.md` (sha256 e31dd68cdd02). Reviewed: b70e9d4, base b70e9d465e2061606e7467bd63804d0f2d060741, tree sha256 f7fdd61039de, 0 changed files.
Bridge outcome: usable reply. Wall time: 142 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: required reviewers #2, #3 share lab openai - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #4, #5 share lab zhipu - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #15, #16, #36 share lab minimax - each is seated because it is required (a panel otherwise seats one entry per lab); muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 1800 s (the default of purpose framing); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - Framing review only; draft needs Sybil, privacy, statistical and judge-bias changes before building. Findings: 1 blocker, 5 major, 1 minor, 0 note (F12-1..F12-7, tracked in `findings.json`). Structured reply: `handoffs/12-muse-council-meta.reply.json`.
Raw event stream: `handoffs/12-muse-council-meta.events.jsonl`.
Verbatim reply follows.

---

## Framing: what the brief skips

The brief frames this as forgery plus formula. The bigger risks are selection (who runs C3, which cases get sent), author-judge leniency, and Goodhart once scores seat panels. Unlisted options: a public append-only vote log, making the GitHub fit the canonical ranking with all-votes shown as raw counts only, commit-then-reveal of case ids, and independent spot-audits of a sample of cases.

To choose between options I would need: who the adversary is (prankster vs lab gaming rankings), hub IP/timestamp retention, and whether the page can show uncertainty honestly.

## 1. Forgery

All-votes: cheapest is Sybil — three keygens pass the 3-voter bar — plus fabricated events (open source, no attestation, draft admits this) and selective sending of only wins. GitHub view: same attacks but each Sybil needs an account; free accounts keep it cheap, just slower, and one-account-one-voter merging is the only real cost. The ONE cheapest effective measure: stop fitting a ranking on anonymous votes — publish them as raw counts and make the GitHub fit the ranked table. A 7-day key age is not worth much alone; a script waits once and forges forever.

## 2. Privacy

Yes, linkage remains. Purpose plus judge class plus day plus the per-player number vector fingerprints a shop, and hub IP/time joins the two id streams even though ids differ. The separate voter id buys weak protection at the price of double deletion; keep it only with jittered sends, no IP retention, and coarser purpose/judge — and say so on the page.

## 3. Statistics

Not sound as one flat fit. Spreading w over n duels pretends correlated duels are independent, and capping each voter-pair at ~1 discards evidence breadth while rewarding narrow testing. Use instead one pseudo-duel per voter per pair (mean score, weight w) inside a voter-random-effect or robust BT; keep resampling voters-then-cases.

## 4. Judge bias

Yes. The judge usually defends its own code but sits out scoring, so a refutation transfers credit from finders to models that missed the bug. The page must say: judges authored the code under review and are unscored here; rulings favour agreement with the author. Report judge–finder agreement as a health metric.

## 5. Leave out of v1

Cut the admin influence list, rev re-sends (send once), the 90-day window tuning, and fine ranges; ship intake, storage, deletion, one GitHub fit plus raw all-votes counts, the switch, and `arena --sent`. Add the rest only if the table is attacked.

## 6. Usefulness table

It says almost nothing: near-constant (86% useful), 0.84 correlation with volume, GLM counterexample, and a self-reinforcing seat-by-score loop. Do (b) now — facts only, drop score and order — then (d): remove it once the arena has numbers. Never (a). No zero-work repair exists; any fix needs an independent marker. Until then seat panels by stratified rotation weighted by remaining budget, not by score.

## Requested checks

- RC1 (finding #2): from repo root, dry-run `c3 arena --sent` spec review in docs — read-only, 15 min — observation settling it: whether a withheld/unfavourable case leaves a detectable gap at the hub.
- RC2 (finding #4): read hub retention draft/config — read-only, 15 min — settles whether IP/day joins voter id to usefulness marks.
- RC3 (finding #5): simulate BT with one 100-duel voter vs twenty 1-duel voters — workspace-write, 1 h — settles rating/width distortion under w=n/(n+5).

---

### Findings

- **F12-1** [blocker] `.collab/arena/design-stage2.md:29` - All-votes table is Sybil-trivial: 3 fresh keys outvote the 3-voter publication threshold; signatures only bind a key to its own claims. Trigger: Attacker generates N keypairs (one command each) and sends fabricated arena_case events favouring one model. Evidence: read-code: Draft sets show-threshold at 3 voters, per-key Ed25519 self-generated locally, and admits signature gives no proof the program is unmodified or the case took place. Verify: Inspect hub intake spec: confirm no proof-of-case beyond self-signature is required before counting. Remedy: Do not fit/show BT on unauthenticated votes; show them as raw counts only, or cap total anonymous weight far below the GitHub fit. Make the GitHub fit the default ranking.
- **F12-2** [major] `.collab/arena/design-stage2.md:7` - Selective reporting moves the table without any forgery: a modified or scripted client sends only cases its favoured model wins. Trigger: Honest-but-partisan operator, or patched client, drops cases where model X loses and sends only its wins. Evidence: read-code: Only counted cases are sent; telemetry off-switch and local send-state exist; no commit-then-reveal or completeness proof is specified.; inferred: Open source plus 'nothing built' means any client can withhold unfavourable cases; rate limits bound volume, not selection. Verify: Check client design (b): confirm user can delete or withhold a sent case without hub detecting a gap. Remedy: Publish append-only per-voter log (voter, case, rev, outcome hash) so suppression/clustering is visible; consider commit of case ids before judging.
- **F12-3** [minor] `.collab/arena/design-stage2.md:49` - A 7-day key age does not stop a cheap forger; it only delays a scriptable attack by a week. Trigger: Attacker creates keys now, waits 7 days, then votes. Evidence: read-code: Draft floats counting keys only from 7 days on, beside a voluntary GitHub view.; inferred: Key creation is free and unattended; waiting is automatable and one week is short against a persistent table. Verify: Confirm there is no per-installation scarcity behind a key (no hardware/instance binding). Remedy: Do not rely on age alone; combine public log, per-voter caps already present, and GitHub-canonical ranking.
- **F12-4** [major] `.collab/arena/design-stage2.md:8` - arena_case still fingerprints work and is linkable to usefulness marks via timing and network identity despite separate voter ids. Trigger: User with rare purpose/judge/day pattern; hub joins vote and usefulness streams by day plus source IP. Evidence: read-code: Event carries purpose class, judge class, day, problems count and per-player number vectors; voter id is decoupled from instance_id but both streams reach the same hub. Verify: Review hub retention policy: confirm IP/timestamp logging would let an operator join the two ids. Remedy: Drop purpose/judge or coarsen them, add random send delay, strip IP retention; document residual linkability; keep separate id only with that disclosure.
- **F12-5** [major] `.collab/arena/design-stage2.md:27` - Per-pair cap w=n/(n+5) spread over duels plus one flat Bradley-Terry fit discards information and understates correlated-voter uncertainty. Trigger: One prolific voter tests pair A-B 100x; another tests it once; both end near weight 1. Evidence: read-code: Rule spreads capped weight over n duels of the pair and fits one BT over all weighted duels; ranges resample voters then cases.; read-code: Stage 1 duels from one case already share S/8 terms and quarter-weight draws across pairs, so duels are correlated by construction. Verify: Simulate: one voter with 100 identical duels vs 20 single-duel voters and compare fitted ratings and widths. Remedy: Collapse each voter-pair to one pseudo-duel (mean score, weight w) or fit a voter-random-effect / robust BT; keep the two-level resample.
- **F12-6** [major] `.collab/arena/design.md:55` - Author-judge bias has a signed direction the page must name: the judge ruled on code it (usually) wrote yet is unscored in that case, so refutation helps models that missed its bugs. Trigger: Author-judge refutes a real flaw in its own code; finder loses a duel it should have won. Evidence: read-code: Stage 1 excludes judge/coordinator models from scoring in that case; proven/refuted turns entirely on the judge's evidence check.; read-code: Brief states the judge is usually the code author and proves or refutes claims. Verify: Sample judged cases: measure confirm-rate when judge lab equals code-author lab vs otherwise. Remedy: Label on page: judges authored the reviewed code and sit out scoring; rulings favour models agreeing with the author. Track judge-finder agreement rate as a health metric.
- **F12-7** [major] `.collab/arena/handoffs/07-claude-framing-votes.md:29` - Usefulness score is circular and near-constant: 86% useful, rank correlation 0.84 with mark count, and it steers panel seating that generates future marks. Trigger: Coordinator (a model) marks its own consultations; high-volume models accumulate marks and get seated more. Evidence: read-code: Brief reports 992/121/38 over 39 rows, 0.84 score-vs-count correlation, GLM-5.3 top-half despite 1 catch in 18 passes, and score-times-budget seating. Verify: Recompute ranks with score shuffled vs count-only ordering; confirm seating feedback loop in panel-selection code. Remedy: Drop score and order now (keep facts); remove the panel entirely once the arena has numbers; seat panels by stratified/budget-weighted rotation until then.

### Prior findings

_(none)_

## Verdict: ADVISE

Framing review only; draft needs Sybil, privacy, statistical and judge-bias changes before building.

### Blockers

- **F12-1** `.collab/arena/design-stage2.md:29` - All-votes table is Sybil-trivial: 3 fresh keys outvote the 3-voter publication threshold; signatures only bind a key to its own claims. Verify: Inspect hub intake spec: confirm no proof-of-case beyond self-signature is required before counting. Remedy: Do not fit/show BT on unauthenticated votes; show them as raw counts only, or cap total anonymous weight far below the GitHub fit. Make the GitHub fit the default ranking.

### Unproven scenarios

- Whether free-GitHub-account Sybil cost deters real attackers depends on account-creation friction not observable read-only.
- Whether author-judges confirm at higher rates than independent judges needs sampled case data.

### First-run checklist (observable)

_(none)_
