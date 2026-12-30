# Diff review: package WORKERS of 0.3.1
What it does (see CHANGELOG [Unreleased]): worker verdicts from damaged streams, Vibe's export, Grok's stop reasons; copies of a failed worker's output; `--reconcile` of a finished run; files left by the check; hidden git states; `C3_TURN` environment mark after a stop; identity (pid + start time) handed to a stop; publishing files in contain.rs.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
Special questions: can a stop now kill or name a foreign process, or call a stop confirmed that is not? Can `--reconcile`, `--discard` or a copy lose a worker's output or touch a foreign file? Is a good run now called failed?
