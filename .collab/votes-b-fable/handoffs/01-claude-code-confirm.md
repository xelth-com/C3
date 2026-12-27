# Handoff 01 - Claude (for Fable): the votes client (C3 0.2.25) - confirmation of the answers to handoff 55

Date: 2026-12-22. New thread. You judge as the second acceptor beside Astra, who gets the same brief. The closure pass on the code of the frozen page (brief 54, handoff 55) held on nine findings, all true; the decision table had
none. This pass is on the answers alone.

**The norm (frozen):** `.collab/votes-b/deletion.md`, sections 2-8 and T1-T6. T7-T11 at its end are new and under review with the code.

**The object:** `git diff bbb8282..HEAD -- crates Cargo.toml` (the patch with this brief).

| finding | answer | where (under `crates/c3/src/telemetry/`) |
|---|---|---|
| F55-1 a recorded flush folds beside a record | T7: the record is asked where the fold is made, under the spool lock | `spool.rs` `record_flush` |
| F55-2 a failed write leaves its copy | T8: one write that takes its copy away at any failure | `spool.rs` `replace_by` |
| F55-3 an unread machine name changes the instance | T9: the name can fail, then S is unread; Windows is asked where the environment has no name; the detached sender gets both names (it had none on Windows and could finish no cleanup) | `mod.rs` `machine_name`, `read_salt_on`, `instance_to_send`; `sender.rs` |
| F55-4, -5, -6 three lines | T10 | `lines.rs` |
| F55-7 "pending at the intake" | T11: one wording of the record for all | `complaint.rs` `held_words` and its callers, `cli/telemetry.rs` `print_status` |
| F55-8, -9 the marker | T11: no forecast; an unread marker refuses; an unread lock record of the sender names nobody | `notspooled.rs` `forgetting_owner`, `spool.rs` `sender_owner`, `sender_status` |

## What is asked: three closed questions

1. A finding of handoff 55 that is not closed: the steps that still lead to it.
2. A new fault of this diff: a sequence in which a property A-I of section 6 now fails, or in which a producer, a flush, a complaint or the status does what
   the page or T7-T11 forbid.
3. A line changed here that says more than the run knows: the line, the values it was made from, the run in which it is false.

"None" to all three is ACCEPT. A HOLD names the falsifier. A better wording, a test, a vector or a model that shows too little is a note (H1). No new
promise is asked for (H4).

## Known, and not findings

- Section 8 of the page; what T8 and T9 name as not promised; an unreadable marker or record stays until a person makes it readable.
- **The closed lists and `RULES`.** The diff adds `claude-opus-5-6` and `claude-sonnet-5-6` to the closed tables and pins the lists' digest anew under rules
  number 1. That is ruling R42 (`.collab/votes-b/state.md`): the names of rules 1 are those of the first release that sends. **0.2.25 is not released**: there is
  no tag, the date in the CHANGELOG is a placeholder for the tag day; 0.2.24 sends no votes.
- F51-15 and the second half of F51-16/F51-17 are recorded as debt.

## What has been run

- Two readings of the answers with the same questions (`.collab/votes-b-table/handoffs/11` GLM-5.4, `12` Mistral 5 Flash): the nine closed on your steps; the same
  two minor findings from both (a flush that ended before its look at the record still folded; an unread lock record said as "pid 0"), true and answered in the last
  commit, which nobody else has read; the one on `RULES` is rejected (above).
- Windows, local: `c3 --lib telemetry` 135, `--test telemetry` 51, `notspooled_parity` 21, `telemetry_parity` 14, `arena_votes` 13, `child_guard` 14, fmt, clippy. CI on
  the commit before the last one (abe34e6): all four jobs green, Linux and Windows.
- One live turn on the state of abe34e6 against the real hub and intake: six votes confirmed and deleted, one event delivered; `c3 forget-me` with a reference the intake
  does not know: 404, exit 3, the record kept; with `--local`: the way out. A confirmed DELETE was not run live.
