# Diff review: package QUOTA of 0.3.1
What it does (see CHANGELOG [Unreleased]): Grok's weekly window over `grok agent stdio`; a spent balance (402) holds a seat until the window's reset or 24 h; z.ai times are UTC+8; Anthropic windows from a run's own events, per model family; effort levels per model; Vibe's catalogue and agy's manifest in `c3 maintain`.
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
Special questions: can a stale or wrong reading keep a healthy reviewer out, or seat one that is out? Can the ACP child of Grok hang C3 or stay behind? Is a hold ever cleared too early?
