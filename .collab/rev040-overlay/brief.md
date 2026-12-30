# Diff review: a session's own roster (0.4.0)
`c3 roster session only|also|role|show|clear`: whom this session uses, without touching the roster file (crates/c3/src/roster_session.rs, routing_roster(); hunks in providers, panel, consult, work, mcp, hook).
Read the attached patch and the surrounding code (the checkout holds it, merged with its sibling packages). C3 is a Rust CLI that runs reviewer and worker CLIs of many vendors.
Report only faults with a concrete trigger (state or input -> wrong result), severity by what a user loses. No style, no wishes, no missing-test remarks unless a stated guarantee is untested AND wrong.
Look above all for: a regression against v0.3.0; something said that is not true; work lost or run twice; a wait without a bound; a lock kept; a value read as good although it could not be read; Windows paths that differ.
Verdict ACCEPT when no fault of severity major or blocker is left.
Special questions: is there a path of routing (consult, panel, stand-ins, required members, work, recommend, resume, detached runs, MCP) that forgets the overlay, or one where it silently removes a REQUIRED reviewer? Can one session's overlay act in another session or project? Can it lift a protection (reserve, a switched-off entry, a role)? What happens to a run already in progress when the overlay changes, and with a damaged or half-written state file?
