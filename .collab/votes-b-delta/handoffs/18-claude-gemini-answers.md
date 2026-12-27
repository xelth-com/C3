# Handoff 18 - Claude: the votes client (C3) - the answers to Gemini's two readings

Date: 2026-12-20. New thread. Gemini Neon read the whole client (`.collab/votes-b/handoffs/44-agy-client-neon.md`: ACCEPT, three notes),
Gemini Helium the change before it (`.collab/votes-b-delta/handoffs/17-agy-answers-helium.md`: HOLD, nine findings, two of them Neon's).
All were true; eight are answered, one is left (F17-9, a pause of zero length). The patch that comes with this brief holds the answers.
What the client owes is `docs/votes-client.md` (K1-K23); rulings are in `.collab/votes-b/state.md`.

## What is asked

1. Each of F44-1..3 and F17-1..8: closed, or still open - with the path that still shows it.
2. Did an answer bring something of its own: changed code that breaks a sentence of K1-K23, or a changed sentence that is not true?
3. Two kinds of fault came up more than once. Is there another place of either, anywhere in `crates/c3/src/telemetry`, `cli/telemetry.rs` or
   `cli/arena.rs`: (a) an answer that was not read whole, or not the intake's own, decides what is removed or stored here; (b) a file that
   could not be read is taken for one that is not there, and something is removed, sent or said because of it?

A finding needs the sequence that leads to it. A sentence that could be put better is a note.

## Verdict wanted

ACCEPT or HOLD of the change, then the findings, the gravest first.
