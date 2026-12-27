# Diff review: the answers to the second acceptance pass (release 0.2.24)

**Range:** `39f94f7..HEAD` (the patch handed to you). C3 is a Rust tool with which one AI coding session asks other models for reviews. 0.2.24 adds
**arena votes**: when the coordinator judged the reviewers' findings, a group of replies to one question becomes a small signed message for a hub (model
names, numbers of problems). They are sent with a key (`arena.key`: a seed line, then the hub's address), remembered in `arena-votes.json`, and deleted by
`c3 forget-me`. Contract: `.collab/arena/stage2-contract.md`. Code: `crates/c3/src/telemetry/votes/{mod,state,plan,key}.rs`, `telemetry/complaint.rs`.

The second acceptance pass (`handoffs/13-codex-acceptance-two.md`) ended HOLD with F13-1..13. Eleven were confirmed by a failing test each
(`votes/tests.rs`, the section "release-0.2.24, handoff 13"); all are answered by eight rules, marked `(R1)`..`(R8)` in the code:
- **R1** (F13-2) Nothing is signed with a key that is not the records' own: it is kept aside (`arena.key.not-the-votes-<time>`), the deletion ends as one
  without a key (`forget_in_at`, `key_aside`, `forget_without_key`).
- **R2** (F13-3) The records name their hub too (`State.hub`, set in `bind`); key and records that name different hubs send and delete nothing (`not_ours`, `forget_in_at`).
- **R3** (F13-5) The records read only whole: this version and a `sum` over their content (`state.rs`: `sealed`, `parse`).
- **R4** (F13-4) What is known of a case only grows (`plan.rs`: `grown`, `take`, `known_from`): a link that is cut drops no mark.
- **R5** (F13-8) A plan that could not be made owes its tasks one (`arena-plan-owed/`, `owe`, `sendable`): their votes are held back, no sender is started; the plan waits 5 s.
- **R6** (F13-1, F13-7, F13-9) A deletion asked for is recorded on every path: before the return for a refused address, in a forget that finishes an earlier
  cleanup (`settle_votes`), and a mark that could not be taken off is `Unfinished`, not a success.
- **R7** (F13-6) The question of `--local` always names the votes and the hub.
- **R8** (F13-10, F13-11) The lost-key line counts the cases the hub took and, apart, those asked without an answer that settles it, and claims no ids in records that do not read (`left_at_hub`).
- F13-12, F13-13: texts (the `-Local` line, the help of `--forget`, README, `plugin/skills/consult/reference.md`).

**Known and accepted, not findings:** an owed plan is settled only by a later plan that reads that task, or by a deletion - a task that is never read again
keeps its due votes back; with the records gone, only the key names the hub; the sum guards against damage, not against a deliberate edit; a hub that
moves stops all votes until `c3 forget-me`; a request that timed out here may still reach the hub; votes without a GitHub account can be mass-produced;
the hub is another repository.

**Please answer:**
1. Does each of R1..R8 hold on every path, or is there a sequence (two processes, a failed write, a damaged or swapped file, an older copy of a task folder)
   in which a vote is wrong, doubled, sent although held back, or left at the hub while `c3 forget-me` ends with exit 0?
2. Did a rule break something that worked: votes that are now held back for ever, a deletion that can no longer end, records that no longer read after an
   ordinary save, a first vote that cannot bind?
3. Is a sentence in the changed lines of README, CHANGELOG, the contract or the command's own texts untrue?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 500 words.
