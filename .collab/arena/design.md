# Arena, stage 1: the local record and the local rating

Decided by the operator on 2026-12-16 (ROADMAP "Public arena page"); this file says how it is built. Stage 1
is local only: what the judge records, which cases count, the rating. Nothing is sent. Stage 2 (signed
outcome events), stage 3 (hub and page) and stage 4 (GitHub votes) come later and read the same cases.

## The rules (agreed, not up for change)
1. The unit is one proven blocker or major problem in one case (same prompt, same tree).
2. Who named it beats everyone in the case who did not, whatever the verdicts were.
3. Named by both: a draw at a quarter of the weight.
4. A refuted blocker/major claim loses to everyone who did not name it at all. Who named it as minor or note
   neither made the claim nor kept clear of it: no part in that unit (amended 2026-12-16).
5. Only an entry of the findings list counts as named, whatever severity its author gave it. Prose does not.
6. A severity counts only once the judge has confirmed it by a check; he may settle it lower, then it is no unit.
7. Any number of models can take part in one case (two, three, four, ...): they all get the same prompt together,
   and the result is counted one against one for every possible pair of them (operator, 2026-12-16). At most one duel
   per pair and case, split by share (3 against 1 = 75:25).
8. A model is not scored in the runs it judges or coordinates. Everyone starts equal.
9. Clean sheet: records made before this version never count. A case counts only when at least one of its
   findings was created by a consultation that writes `by_model`; older cases are no cases at all (amended
   2026-12-16).

## 1. What the judge records
One problem has one verdict, kept at its canonical finding (amended 2026-12-16 after the diff review).
- `c3 findings --task T --id F --severity blocker|major|minor|note --evidence "<what was run>"` (alone or
  together with `--status`). Evidence is required. `--severity none --note "<why>"` takes it back.
- Stored on the finding as an optional typed member `judged: { severity, evidence, when, by_model,
  base_commit, tree_sha256 }` (the latest one), and one `history[]` event with the unchanged status, the typed
  member `severity` (`blocker`..`note`, `none` when taken back; absent on every other event) and the note
  `severity judged: major` for readers (append-only, like every other change). The event is known by its
  `severity` member, never by its note.
- A rejection takes the judged severity off (`judged` goes, the history keeps the judgment). A reopened
  finding waits for the judge again. `--severity` on a finding that is rejected after the command's own
  `--status` is refused before anything is written: reopen it first.
- `--severity` is refused in `C3_PLUGIN_COMPAT` mode (the MCP tool too): nothing new is written there.
- `by_model`: the coordinator's model as C3 resolves it for a consultation record (`coordinator.model`),
  empty when unknown. Every `history[]` event C3 writes from now on carries it (unknown members are already
  preserved by older versions: `HistoryEvent.extra`), the creation event of a finding too: the key's presence
  (empty or not) marks a finding made by this version. In `C3_PLUGIN_COMPAT` mode nothing is written.
- A finding that is `--same-as` another one is judged there: refuse with the canonical id in the message.
- `--same-as` on a finding that carries `judged`: when the canonical finding has none and is not rejected,
  the judgment moves there in the same write (same severity, evidence and `by_model`; the event's note names
  the duplicate; the duplicate gets a `none` event); when the canonical finding has its own, that one stands
  and the duplicate's is dropped; when the canonical finding is rejected, the link is refused and nothing is
  written (settle that first). The output says what happened.
- After `--status verified`, `rejected` or `wontfix` on a claimed blocker/major whose canonical finding has no
  judged severity, one hint line: what is missing for the arena and the command. `rejected` needs only
  evidence. A rejection written on a linked finding, or a rejected finding linked to one that is not
  refuted, gets the same line naming the canonical finding: a rejection counts only there.

## 2. Which cases count
A case: the consultations of one task with the same `purpose`, `brief_sha256`, `tree_sha256`, `base_commit` and
`diff.sha256`, each with a structured reply (a findings list, empty or not, and a verdict) and neither brief nor
tree changed during the review. Players: distinct models (the same model through two plans is one player; its
first reply counts). Left out: the model of `coordinator.model` and of `by_model` of any finding used in the case,
compared by family as the coordinator-lab rule does (`ladder_rung`); when the coordinator's model is unknown,
every model of the coordinator's lab. Fewer than two players: no case.

Clean sheet: a case counts only when at least one finding of its players (the replies that became players)
was created by a consultation that writes `by_model` (the first `history[]` event, written by `codex-consult`,
has the key). Otherwise it is an older case: not counted, not among the cases that say nothing, its claims not
in the waiting list; only their number is shown. Players without any finding: no case and no older case.

For each finding of the case take its canonical finding (`same_as` to the end of the chain; every member of a
stored cycle resolves to the smallest id of the cycle).
- **Proven problem:** the canonical finding is judged blocker or major, and its status is not `rejected`
  (`wontfix` and `superseded` may still be proven: the problem was real).
- **Refuted claim:** the canonical finding is `rejected` now, any `rejected` event since it last had another status
  has evidence and `by_model` (clean sheet), and the player's own finding claimed blocker or major. A player whose own finding
  of it said minor or note named it lower: it takes no part in that unit.
- Anything else is open and counts for nobody. A case with nothing proven and nothing refuted says nothing.
- Only problems somebody named in this very case are looked at.

## 3. The duel
For a pair (a, b) in a case: `A` = proven problems only a named + refuted claims b made that a did not name at all;
`B` the mirror; `S` = proven problems both named. A claim both made and that was refuted counts for nobody; one the
other player named lower counts for nobody either.
- `A + B > 0`: one duel, weight 1, score of a = `(A + S/8) / (A + B + S/4)`.
- `A + B = 0`, `S > 0`: a draw, weight 1/4.
- A case weighs at most one game per player (less where a pair has nothing to compare), however many models read it: with k players every duel's weight is divided by
  k - 1 (operator, 2026-12-16). Without that a case with ten models would count like 45 cases with two.
- else none.

## 4. The rating
Bradley-Terry with fractional results, fitted by the usual MM iteration to convergence, plus one virtual draw of
weight 1 per player against a fixed player at 1500 (everyone starts equal, and a model that never lost stays finite).
Shown on the Elo scale (400 points = 10:1). Range: 90 % of 200 resamples of the CASES (seeded, so the same records
give the same numbers). `provisional` while a model has fewer than 10 cases or a range wider than 200 points.
Pure functions over plain structs, in `crates/c3-core/src/arena.rs`, so that the hub can use the same code later.

## 5. The command
`c3 arena [--task T] [--json]` over this repository's `.collab/`:
- the table: model, rating, range, cases, found alone, missed, shared, refuted, `provisional`;
- one line: cases counted, cases that say nothing, findings that wait for the judge (with the first few ids and
  the command); one more line, only when there are any: how many older cases were left out (`cases_older` in
  `--json`, absent when zero);
- `--cases`: one line per case: task, the reply numbers, who named what, the duels.
`c3 work --arena` (workers) is another thing and stays; both help texts name the other.

## 6. Texts
`plugin/skills/consult/SKILL.md` step 3 (verify and record: link the same problem with `--same-as`, then judge the
severity with evidence), `reference.md` (the flag, the command), the MCP tool for a finding's status (`severity`),
CHANGELOG `[Unreleased]`. README and the site stay as they are until stage 3.

## Test cases
- The model case: Neon ACCEPT with two notes, Astra HOLD with one blocker and two majors; judged blocker, major,
  major; nothing linked: Astra wins one duel 100:0.
- Both HOLD, one finding against three, the one shared: A = 2, B = 0, S = 1.
- A major the judge settles as minor: no unit. An unjudged blocker: waits, no unit. A refuted blocker: lost to the
  other player. A refuted claim both made: nothing.
- A refuted blocker one player claimed, another named as minor, a third did not name: the third beats the
  claimant; the one who named it lower neither wins nor loses against anyone there.
- The coordinator's own model in the panel: not a player. Coordinator unknown: its whole lab out.
- Old records (no `judged`, no `by_model`): zero cases.
- A case whose findings were all created without `by_model`: no case, not silent, nothing waits, counted as older
  (also after a judgment recorded today); one finding created with the key (empty) is enough to count it. A
  marker on a reply that plays no part (a later reply of a model) opens nothing.
- Rejected, then reopened: the judged severity is gone, the finding waits; judged again, it is proven. A second
  rejection without evidence keeps the first one with evidence. A note that starts with `severity judged:` is
  no judgment.
- Judged, then linked: the judgment moves to the canonical finding, or gives way to its own; a rejected canonical
  finding refuses the link. A rejection on a duplicate: the hint names the canonical finding.
- A stored two-cycle: both ends are one problem.
- `C3_PLUGIN_COMPAT`: `--severity` refused, the MCP tool too.
- One model on two plans: one player.
- The same input twice gives the same numbers; player order does not matter.
