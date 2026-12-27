# Diff review: the answers to handoffs 15 and 16 (release 0.2.24)

**Range:** `d002b2c..HEAD` (the patch handed to you). C3 is a Rust tool with which one AI coding session asks other models for reviews. 0.2.24 adds
**arena votes**: a group of judged replies to one question becomes a small signed message for a hub; sent with a key (`arena.key`), remembered in
`arena-votes.json`, deleted by `c3 forget-me`. Contract: `.collab/arena/stage2-contract.md`. Code: `crates/c3/src/telemetry/votes/mod.rs`,
`crates/c3/src/telemetry/complaint.rs` (`forget_with`).

Two reviews of `39f94f7..d002b2c` ended HOLD: `handoffs/15-zcode-eight-rules-glm.md` (F15-1..7) and `handoffs/16-muse-eight-rules-muse.md` (F16-1, F16-2). The answers:
- **F15-1, F15-4** - the request to delete the votes is recorded first, in a file that needs no lock (`arena-forget-owed`, `FORGET_OWED`): `forget_in_at`
  writes it before the body (`forget_begun`) and removes it unless the outcome is `NotBegun`; `deletion_blocks` and `pick` refuse while it is there, so no
  plan, flush or sender lets a vote go. `forget_with` calls the votes' part ONCE, first, right after the yes and before every lock of the events
  (`settle_votes` is gone); when the request cannot be written (`NotBegun(_, false)`) the forget stops there. The later early returns say "nothing else".
- **F15-2** - an owed plan is an entry per task and time (`owe_task`, `owed_entries`; the name is the hash of both, so an entry never changes); a plan
  settles only entries of tasks it read whose time is not newer than its own read (`owed_settled`). A decision on a task that gives no records to read
  owes it and starts no sender (`plan_decision`). The plan waits 2 s again (F15-6).
- **F15-3** - README and contract: a key whose second line names another hub than the records is put right by hand first.
- **F15-5, F15-7** - two texts (the reason of a foreign key; the retry after an unfinished deletion).
- **F16-1** - not the remedy asked for: beside records that do not read the key is the only witness of what was sent and still deletes it (refusing
  would leave a damaged installation's votes at the hub for good); the closing line no longer calls that "this installation's votes" and says that the
  unread records could not be checked against the key.
- **F16-2** - rejected: arena votes are new in 0.2.24, no released version wrote a state file without a sum.

**Known and accepted, not findings:** a marker that cannot be removed after a settled deletion keeps the votes back until the next `c3 forget-me` (the
status lines name it); an owed entry is settled only by a later plan of that task from a read as new, or by a deletion; an owed entry that is being
written at the very moment the sender looks is seen one look later; the hub is another repository.

**Please answer:**
1. Is each of F15-1..7 and F16-1 closed, or only moved? Is there still a path of `c3 forget-me` (any flag, a resumed one, a refused address, a busy
   lock, a file that cannot be written) after whose yes a vote can be planned or sent before the deletion is settled or repeated?
2. Did the new order break something: a deletion of the events that no longer happens, a forget that can never end, a vote held back for ever
   although nothing is owed, a line that says "nothing" where something was done?
3. Is a changed sentence of README, CHANGELOG or the contract untrue?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 400 words.
