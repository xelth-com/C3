# Closure review 0.4.0: dashboard
The patch holds the fixes made after the findings in .collab/rev040-close-dashboard/findings*.txt. Later change by the coordinator: `/` alone serves the page without data and without a key, so that a reload works (the tab keeps the key in sessionStorage).
Judge: (1) every finding there: closed, partly or not closed - report only the partly and not closed ones as findings; (2) what the fixes themselves broke or left open of the same kind.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
