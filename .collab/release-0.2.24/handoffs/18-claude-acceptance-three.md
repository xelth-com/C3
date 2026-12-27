# Acceptance of release 0.2.24, third pass

**Range:** `d513cd6..HEAD` (the patch handed to you; the review records under `.collab/` are left out). This brief stands alone: C3 is a Rust tool with
which one AI coding session asks other models for reviews; 0.2.24 adds **arena votes** - when the coordinator judged the reviewers' findings, a group of
replies to one question becomes a small signed message for a hub (model names, numbers of problems, nothing else), sent with a key (`arena.key`: a seed
line, then its hub), remembered in `arena-votes.json`, deleted by `c3 forget-me`. Contract: `.collab/arena/stage2-contract.md`. Code:
`crates/c3/src/telemetry/votes/{mod,state,plan,key,read}.rs`, `crates/c3/src/telemetry/complaint.rs` (`forget_with`).

The second pass (`.collab/release-0.2.24/handoffs/13-codex-acceptance-two.md`) ended HOLD with F13-1..13. Eleven were confirmed by a failing test each,
two are texts. They became eight rules (marked `(R1)`..`(R8)` in the code); two cheap reviews of them (GLM, Muse: handoffs 15, 16) found nine more
points, which sharpened R1, R5 and R6; a third (GLM, handoff 19) ended ACCEPT with one minor point and six notes, answered too:
- **R1** (F13-2, F16-1) A key is never used against records that name another voter: it is kept aside (`arena.key.not-the-votes-<time>`) and the deletion
  ends as one without a key (`forget_begun`, `key_aside`, `forget_without_key`). Beside records that name no voter or do not read, the key is the only
  witness of what was sent and deletes it; the closing line then says what it could not check.
- **R2** (F13-3, F15-3) The records name their hub too (`State.hub`, set in `bind`). Key and records that name different hubs send and delete nothing
  (`not_ours`, `forget_begun`) until the key's second line is put right by hand.
- **R3** (F13-5) The records read only whole: this version and a `sum` over their content (`state.rs`: `sealed`, `parse`). The file is new in 0.2.24;
  no released version wrote one without a sum.
- **R4** (F13-4) What is known of a case only grows (`plan.rs`: `grown`, `take`, `known_from`): a link that is cut drops no mark.
- **R5** (F13-8, F15-2, F15-6) A plan that could not be made owes its tasks one: an entry per task and newest decision read (`arena-plan-owed/`,
  `owe_task`), never changed, removed only by a plan of that task from a read as new (`owed_settled`) or by a deletion. Votes of an owed task are held
  back (`sendable`); no sender is started after a failed plan; a decision on a task that cannot be read or gives no records owes it, without a time
  (`after_decision`, `plan_decision`). A plan waits 2 s.
- **R6** (F13-1, F13-7, F13-9, F15-1, F15-4) The request to delete the votes is recorded first, in a file that needs no lock (`arena-forget-owed`),
  right after the yes and before every lock of the events (`forget_with` calls the votes' part once, first; `forget_in_at`). While it is there nothing is
  planned or sent (`deletion_blocks`, `pick`); it goes when the deletion is settled or its mark is in the records. If it cannot be written the forget
  stops there (exit 1, the line names the way out). A deletion whose last step failed is `Unfinished` (exit 3), never a success.
- **R7** (F13-6) The question of `--local` always names the votes and the hub.
- **R8** (F13-10, F13-11) The lost-key line counts the cases the hub took and, apart, those asked without an answer that settles it, and claims no ids
  in records that do not read (`left_at_hub`).
- Texts: F13-12 (the `-Local` line, the help of `--forget`), F13-13 (README, `plugin/skills/consult/reference.md`: a counted case can send no vote), F15-5, F15-7.

**Known and accepted, not findings:** if the hub itself moves to another address, every installation's votes stop until `c3 forget-me`; a crash between
writing a new key and its records needs one `c3 forget-me`; a group that never had a duel leaves no trace; two histories of one finding with the same
newest time and number of events cannot be told apart; a request that timed out here may still reach the hub; a key file whose seed reads and whose hub
line is lost counts as a lost key; with the records gone only the key names the hub; the sum guards against damage, not against a deliberate edit; an
owed entry is settled only by a later plan of that task or a deletion, so a task never read again keeps its due votes back; an owed entry without a time (the task could not be read when its decision was planned) is
settled by any later read of the task, also one taken just before that decision; a marker of a deletion that
cannot be removed keeps the votes back until the next `c3 forget-me` (the status lines name it); votes without a GitHub account can be mass-produced;
the judge can be wrong; the hub is another repository; macOS is not supported.

**Verified:** a test for every finding of handoff 13 that is not a text (all eleven ran red on `39f94f7`), tests for F15-1, F15-2, F15-4, F16-1, F19-5, F19-6;
1407 + 328 library tests, the telemetry and arena command tests, fmt, clippy `-D warnings`; this pass runs from the candidate itself.

**Please answer:**
1. Is each of F13-1..13 really closed, or only moved?
2. Do the eight rules hold on every path: is there a sequence of decisions, links, worktrees, two processes, failed writes, lost, damaged or swapped
   files, or deletions in which a vote is wrong, doubled, sent although held back or after a deletion was asked for, or stays at the hub although
   `c3 forget-me` ended with exit 0?
3. Is anything in README, CHANGELOG, the contract or `plugin/skills/` untrue about this?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 700 words.
