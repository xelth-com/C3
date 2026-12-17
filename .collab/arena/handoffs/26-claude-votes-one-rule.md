# Diff review of a delta: one rule for two states of a case

Range: `bb59f7c..HEAD` (release candidate 0.2.24). You read; you change nothing. Contract: `.collab/arena/stage2-contract.md`, section "C3". Background: the local arena's results
become signed votes (`crates/c3/src/telemetry/votes/`). One project can have several worktrees, each with its own `.collab/` records of the same case; the state in the telemetry home is
one for all of them. Handoff 25 (Grok, HOLD, F25-1..3) showed that the comparison of two states of a case stood in several places and left traces of reads it did not take.

**What changed.**
- `plan.rs`: `behind()` is the only comparison. A read is taken when it holds every reply known of the case (by consultation id, `read.rs::reply_id`) and its newest decision is not older.
  It is asked against the case and against its wait, before anything is written; a read that is behind changes nothing. What is taken moves time, replies and task (`take()`).
- With the same newest decision only a fuller read, or a counted one over a withdrawal, gives a revision. A withdrawal needs a newer decision; without one a wait stays as well.
- `mod.rs::emptied`: after a deletion the newest time of every case, waiting or forgotten entry that lies ahead of the clock is kept; `to_forget` also sees waiting cases.
- `ForgetMark::fewer_said`: a hub with fewer cases than it took is said once, whatever failed before; asked again, the deletion ends.

**Invariants to check.** (1) A vote sent never comes from older or partial records than the last one planned. (2) What waits is not sent, also not a revision that was due. (3) What was deleted
is not voted again before a newer decision. (4) The arena key is removed only after the hub confirmed a deletion and a short count was said once. (5) Nothing stays blocked for ever that a
user could reach in ordinary work.

**Known limits, accepted:** a case no plan ever saw, with a decision time ahead of the clock, can be voted after a deletion; two folders that each lack a reply of the other: the first one
leads until a folder holds all of them. Do not run builds. Do not go through older findings.

Report only what you can show at a line, with the input that triggers it. If nothing is wrong, say ACCEPT.
