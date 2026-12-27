# Handoff 58 - Claude: the votes client (C3 0.2.25) - confirmation of the answers to handoff 57

Date: 2026-12-22. New thread. Your confirmation pass on e75c189 (brief 56, handoff 57) called your nine reproductions closed and held on five more, all true.
Fable accepted the same state with five notes (`.collab/votes-b-fable/handoffs/02`). This pass is on the answers alone.

**The norm:** `.collab/votes-b/deletion.md`; T8-T11 at its end were made exact with this change and are under review with it.

**The object:** `git diff e75c189..HEAD -- crates` (the patch with this brief; about 80 lines of code and tests).

| finding | answer | where (under `crates/c3/src/`) |
|---|---|---|
| F57-1 a marker whose look-up fails counts as absent | it is read directly; only "not found" is absent, every other answer refuses | `telemetry/notspooled.rs` `forgetting_owner` |
| F57-2 a machine name that is no text counts as not set | an error, so S is unread; no detached sender starts without the name | `telemetry/mod.rs` `named`, `machine_name`; `telemetry/sender.rs` `start_sender_to` |
| F57-3 the copy of a cut write of the last flush's record outlives a cleanup | the cleanup takes it, in both places that record can lie | `telemetry/complaint.rs` `queued_files` |
| F57-4 a complaint says a deletion began | it says when it read; the same claim beside the salt is dropped (F02-4) | `telemetry/complaint.rs` `refuse_during_deletion`, `complain_to` |
| F57-5 "this run did not retire the key" after a rename that took effect | `this run could not confirm that the key that signed it is retired ({e})`; forget-4 in the same words | `telemetry/lines.rs` |
| F02-1, -2, -3 (Fable's notes) | T9 and the CHANGELOG say it; the status reads the last flush's record once | `cli/telemetry.rs` `print_status` |

## What is asked: three closed questions

1. A finding of handoff 57 that is not closed: the steps that still lead to it.
2. A new fault of this diff: a sequence in which a property A-I of section 6 now fails, or in which a producer, a flush, a complaint or the status does what
   the page or T7-T11 forbid.
3. A line changed here that says more than the run knows: the line, the values it was made from, the run in which it is false.

"None" to all three is ACCEPT. A HOLD names the falsifier. A better wording, a test, a vector or a model that shows too little is a note (H1). No new promise is
asked for (H4).

## Known, and not findings

- Section 8 of the page; what T8 and T9 name as not promised; an unreadable marker or record stays until a person makes it readable.
- `{act} failed ({e})` and `could not be removed ({e})` repeat what the system answered to a step; they say nothing of the file's state after it.
- 0.2.25 is **not released** (no tag; the CHANGELOG date is a placeholder), so ruling R42 lets the closed lists grow under rules number 1.
- F51-15 and the second half of F51-16/F51-17 are recorded as debt.

## What has been run

Windows, local, on this state: `c3 --lib telemetry` 135, `--test telemetry` 51, `notspooled_parity` 21, `telemetry_parity` 14, `arena_votes` 13, `child_guard` 14, fmt,
clippy. New in the tests: a marker whose look-up fails, a name that is no text, a copy of the last flush's record, a rename after a `410` that takes effect and
reports an error. The live turn (real hub and intake) was on abe34e6. A confirmed DELETE was not run live.
