# Diff review: the arena, stage 1 (a local rating of the reviewers)

Read-only adversarial review of `git diff feat/tree-kill..HEAD` (branch `feat/arena`). Find what is
wrong; every finding: file:line, the concrete records that show it, severity. No finding is a fine answer. At most
700 words, verdict ACCEPT or HOLD; HOLD only for a wrong rating, lost or damaged records, or a broken command.

## What it is for
The operator wants to know which model finds the real problems. Only clean comparisons count: several models got the
same prompt on the same tree, and the judge (the coordinator's model) proved or refuted what they said.

## The rules, decided by the operator (do not review the rules, review the code against them)
`.collab/arena/design.md` has them in full. In short:
1. Only entries of a reply's findings list count as named. A severity counts only once the judge confirmed it
   (`c3 findings --severity ... --evidence ...`, kept as `judged`).
2. A unit is one proven blocker/major problem per case. Who named it (at any severity) beats who did not. Both: a
   draw at a quarter of the weight. A blocker/major claim that was rejected with evidence loses to those who did not
   name it; who named it as minor/note takes no part.
3. Any number of models can share a case; every pair of them is counted, at most one duel per pair and case. The judge's and the coordinator's model (by family) is not scored there.
   One model on two plans is one player. All start at 1500.
4. A clean sheet: only cases with a finding created by a consultation that writes `by_model` count.

## Where
- `crates/c3-core/src/arena.rs`: cases, duels, Bradley-Terry fit, seeded ranges. Pure.
- `crates/c3/src/arena.rs`, `cli/arena.rs`: reads `.collab/`, identity of models, output.
- `crates/c3/src/findings_tool/mod.rs`, `crates/c3-core/src/findings.rs`: `--severity`, `by_model`, `judged`.
- `crates/c3/src/mcp/mod.rs`, `consult/orchestrate/ledger.rs`, `panel/plan.rs`, `host.rs`: small changes.

## Look hardest at
- Records written by an older C3 or by the PowerShell plugin: read, changed and written back without loss? Can an
  older C3 still read a `findings.json` written by this one?
- A pair or a unit counted twice, or for the wrong side: `same_as` chains, a finding reopened after a rejection,
  a model that answered twice, the judge being also a player.
- The fit: can it diverge, give NaN, or depend on the order of files?
- A way to raise a rating without finding anything.
- `--severity` beside `--status`, `--same-as`, `--id` lists; refused half-way with something already written?

## Known limits (do not report)
- The judge can be wrong or partial; signed records and a public board come in later stages.
- A judge who does not link duplicates with `--same-as` turns a shared problem into one unit for each side.
