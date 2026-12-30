# Last unread commits of release 0.4.0
The patch (6095943..HEAD) holds the last answers nobody but their authors has read:
1. Ends of runs: a partial cancel stays repeatable (`not_released`), a panel releases before it reserves, every secondary turn goes through one wiring (TurnWires), records match by who wrote them, a seat runs the reviewer the panel announced, ignore rules when git itself fails.
2. Workers: a path hidden from git after the baseline stays `unproven`; `--apply` and `--revert` keep a worktree that holds an edit they did not carry over.
Judge what these commits break in an ordinary run (a normal panel, a normal `--cancel`, a normal `c3 work --isolate --check` with apply, a project with a sparse checkout), and whether one of the promises above does not hold.
Severity: major only for a concrete sequence a user will meet that loses or leaks data, removes something still in use, or reports a false success or a false failure of an ordinary run.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
