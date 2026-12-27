# Handoff 54 - Claude: the votes client (C3 0.2.25) - the one closure pass on the code of the frozen page

Date: 2026-12-21. New thread. Your closure pass (handoff 51) held on nine blockers; the operator called the council, its decision D1-D5 is
`.collab/votes-b-council/handoffs/15-claude-council-2-decision.md` (D5, the boundary, is his). You read the page before the code (handoff 53, ADVISE, 14
findings); the one erratum took all of them and the page is frozen: **`.collab/votes-b/deletion.md`**, with six rulings T1-T6 at its end that came after
the freeze. This pass is on the code alone. The page is not under review, except for T1-T6.

## The object

`git diff 1e58174..HEAD -- crates/c3/src` (the patch with this brief), above all: `telemetry/deletion.rs` (view and plan, pure), `telemetry/lines.rs` (the
closed set of lines), `telemetry/complaint.rs` (reads, locks, the compared view, DELETEs, cleanup), `cli/telemetry.rs` (section 4), `telemetry/spool.rs` and
`notspooled.rs` (flush and producers beside a record), `telemetry/votes/client.rs` and `votes/files.rs` (sender, C2, C4). What the hub and
`crates/c3-votes` do is accepted and unchanged.

## What is asked: three closed questions

1. A state (record, salt, references, request) that the table lacks, or for which the code decides otherwise than the table.
2. A sequence in which one of the properties A-I of section 6 fails in the code.
3. A line that says more than it carries: the line, the values it was made from, the run in which it is false.

"None" to all three is ACCEPT. A HOLD names the falsifier: the state, the steps or the run. A better wording, a test, a vector or a model that shows too
little is a note (H1). No new promise is asked for (H4).

## Your findings of handoff 51, and what closes each

| | closed by |
|---|---|
| F51-1 cleanup of X removes Y's files | the salt is read again before the first removal (section 5, cleanup step 1); row 3 |
| F51-2 a key retired without the question | the question always, unless `--yes`; refused or nothing and no key: the command ends before C4 |
| F51-3 `.OK` beside `.ok` on Windows | not closed: a file renamed by hand is outside the operator's boundary (section 8) |
| F51-4 C5 without name and status | forget-3 is one variant for C4 and C5, it cannot be made without them |
| F51-5 "gone" after a drop that did nothing | forget-3 carries what the removal did |
| F51-6 displays read without a lock | they say so once; two reads of different moments are outside the boundary (section 8) |
| F51-7 "no reference is stored" from an old read | del-5 says what this run found |
| F51-8 "the salt names no instance" | the reason of row 6 speaks of no file |
| F51-9 unread shown as absent | the line carries both slots as read |
| F51-10 a replaced reference not seen | the whole view is compared, the references tried are the approved ones |
| F51-11 the duty only in memory | the record holds it (`duty`) and it is copied by every write |

## Known limits

- Section 8 of the page. A record that is pending and holds no valid reference stays after a local-only plan (row 9); no actor writes one.
- The rows of `crates/c3/tests/deletion_table.json` come from the model (`tools/deletion_model.py`), the code from another hand that did not see the model's
  source as its template; the code's own search is one run per case with a cut at every step, not sequences of two commands - those are in the model.
- Notes F51-15 (a linear search per queued file under the lock), F51-16 and F51-17 are recorded as debt, not changed.

## What has been run

- Two readings of the code with the same three questions (`.collab/votes-b-table/handoffs/08`, `09`): Muse ACCEPT without a finding; GLM-5.4
  HOLD on one minor and three notes, all true, no property A-I broken: answered by T4-T6, by the cleanup taking the copies a cut write of the record left, and by
  four lines about the forgetting marker that say only what it holds (the last commit; nobody has read these answers).
- Windows, local: the whole c3 library (1438 tests), `telemetry`, `arena_votes`, `child_guard`, `notspooled_parity`, `telemetry_parity`, fmt, clippy; CI (Linux and
  Windows, all four jobs) green on 547d246, the commit before those answers.
- One live turn of the candidate against the real hub and intake: five votes confirmed and deleted again; `c3 forget-me` with a reference the intake does not
  know: 404, exit 3, the record kept; the same with `--local`: the way out, exit 3, nothing left. A confirmed DELETE was not run live, only against the
  loopback intake of the tests.
