# Brief: does the code keep exactly the frozen page?

The deletion of events and complaints and every line of the votes' client were rewritten from one frozen page. Read the code against it. You are one of two
readers; the acceptor comes after you.

**The norm (frozen, not under review):** `.collab/votes-b/deletion.md` with rulings T1-T3 at its end. For the votes' own files: `.collab/arena/votes-b.md` and
`docs/votes-client.md` (where one of its obligations words a line otherwise, the page stands).

**The object** (commit after 1e58174; `git diff 1e58174 -- crates/c3/src`):
- `crates/c3/src/telemetry/deletion.rs` - the view, the plan table (section 3), pure. The 4576 rows of `crates/c3/tests/deletion_table.json`, made by the model
  `.collab/votes-b/tools/deletion_model.py`, are compared with it in `deletion_tests.rs`.
- `crates/c3/src/telemetry/complaint.rs` - the reads of the record, the salt and the references, the two locks, the compared view, the DELETEs, the cleanup.
- `crates/c3/src/telemetry/lines.rs` - the closed set of lines (section 7), the only place where these are worded.
- `crates/c3/src/cli/telemetry.rs` (`run_forget_me`, `forget_me`, `run_forget`) - the order of section 4 and the exits.
- `crates/c3/src/telemetry/votes/client.rs`, `votes/files.rs` - the sender, C2, C4, and what they hand to the lines.
- `crates/c3/src/telemetry/spool.rs`, `notspooled.rs` - what a flush and an event do while a deletion record is there.

**Three closed questions. Nothing else is asked.**
1. **A state the table lacks, or the code decides otherwise.** Name the view (record, salt, references), the request, what the code does, what the page says.
2. **A sequence in which a property A-I of section 6 fails in the code** - steps in order, with the crash, the second process or the answer that is needed.
3. **A line that says more than it carries**: name the line, the values it holds, and the run in which it is false.

Every finding names `file:line` and its falsifier. An answer without one is a note.

**Known and not findings:** section 8 of the page ("Not promised": files edited, renamed or put back by hand; displays that read without the lock); a wish for
another wording that is not false; tests, fixtures, CI and the model as instruments (say so in one line if one of them hides a true finding of 1-3); a
reference typed in a wrong shape is refused before anything is read (section 2).

"None" to all three is `ACCEPT`. One page.
