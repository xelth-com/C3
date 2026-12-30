# Diff review: package PANEL of 0.4.0
What it does (CHANGELOG [Unreleased]): review patches keep tracked documents of .c3/.collab; the background keeps the reviewers its start drew; failed seats are refilled; exit codes 0/5; fork falls back to a new thread; a range in the brief is attached; `--cancel`; no default stop at 90 % of the window; a machine's sleep is no stall; MCP states are no errors; worktrees of dead runs are removed.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
Special questions: can --cancel or the clean-up end a foreign process or delete a foreign directory? Can a run hang for ever, start twice, or cost a turn twice? Can the panel say 0 when a required review is missing? Is the protected reserve of an entry still kept at the START?
