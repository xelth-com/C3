# Look at the fixes after the acceptance pass: limits and bounded reading
The patch holds the answers to the findings in .collab/rev040-a1-quota/findings.txt (from the release's acceptor). The author's rule for them: a file this process did not write is read through one bounded reader (c3-core run_fs.rs) and what it refuses is named; a time limit covers the output too; used_up() is 98 %; durations are compared, not whole units.
Judge: (1) every finding there: closed, partly, not closed - report only the partly and not closed ones; (2) another place that breaks the same rule; (3) what the fixes themselves broke in an ordinary run.
Severity: major only for a concrete sequence a user will meet that loses or leaks data, removes something still in use, or reports a false success.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
