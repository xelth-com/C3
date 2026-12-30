# release 0.4.0 - the answers to your eight

**Purpose:** the last, narrow look before the release. Your closure pass left 8 findings (`.collab/accept-040/findings2.txt`, an artifact).
All 8 were true and are answered. The patch holds ONLY these answers (f9376ba..HEAD). Read the patch and what it touches; do not go
through the rest of the release again: your quota is half spent and you have read it twice.

| Finding | Answer |
|---|---|
| 1 scalar JSON Lines | aa0b06d: every valid JSON value is a document; only strings are cleaned, what else matches stays and is named |
| 2 core.ignoreCase | 1272526: read through the checked git helper; unreadable = undecided, the document stays out |
| 3 unreadable run.json | 4bef898: only "not found" is absent, anything else refuses the write; one check for all writers |
| 4 the window before the rename | 4bef898: a strict exchange against the bytes that were judged. Known limit: a file system without an atomic exchange |
| 5 temporary outputs | 9621394: named in the record before the turn; removed only when nothing may still run |
| 6 deleted and recreated | ce80081: one line per path, from the state before the first commit to the state after the last |
| 7 refused cache | 82b72fd: a refused regular cache is never written over |
| 8 the receipt's warning | 9621394: a warning line in the summary and in a detached run's status |

Each has a test that was seen failing without it.

**Decide:** is each of the 8 closed, and did an answer break an ordinary run? Verdict ACCEPT or HOLD. HOLD only for a blocker or major: a
concrete sequence a user will meet in ordinary use that loses or leaks data, removes something still in use, or reports a false success.
Anything else is minor; it goes into the next version's list. No builds, no tests: they run beside you.
