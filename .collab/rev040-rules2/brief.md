# Diff review: counting rules 2 of the arena votes, 0.4.0
The votes' closed name lists grew (docs/arena-names.json, crates/c3/src/telemetry/votes/names.rs, classes.rs); RULES is 2; the hub (another repository) counts rules 1 and 2 in one table and is deployed before this release. The frozen guarantee is docs/votes-client.md and what it names.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
Special questions: can a vote be counted twice, lost, or sent without the consent the guarantee asks? Does an existing queue of rules 1 messages survive the upgrade? Does a name collide with another model's?
