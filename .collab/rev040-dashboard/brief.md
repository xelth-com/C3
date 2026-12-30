# Diff review: `c3 dashboard` of 0.4.0
A read-only page served by the binary on 127.0.0.1 (crates/c3/src/dashboard/, cli/dashboard.rs, docs/dashboard.md) and a machine-wide list of projects.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
Special questions: can another web page or another local user's page read the data or make it do anything (Host check, DNS rebinding, CSP, injection of task names)? Can a file's content, a credential or a reply text reach the JSON? Can a slow client or a huge ledger block it? Is a number or a forecast wrong or misleading?
