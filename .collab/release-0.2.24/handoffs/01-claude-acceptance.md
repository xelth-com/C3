# Acceptance of release 0.2.24

**Range:** `v0.2.23..HEAD` of this repository; the patch handed to you holds the code and the texts and leaves out the review records under `.collab/`. C3 is a Rust tool with
which one AI coding session asks other models for reviews (`c3 consult`) and lets them do work in isolated worktrees (`c3 work`).

**Three changes. The first is nearly all of it; please spend your time there.**

**1. The arena, stage 2: signed votes leave the machine** (`crates/c3/src/telemetry/votes/`, `crates/c3-core/src/arena.rs`, `telemetry/complaint.rs`, `cli/arena.rs`,
`cli/telemetry.rs`; contract `.collab/arena/stage2-contract.md`). When the coordinator judges findings, the case (several models on the same question) becomes a message: model names,
numbers of problems, nothing else. It is signed with the installation's key and sent by the background sender. Invariants:
- Only what the contract names is sent: no text, path, project, time or finding. Nothing before the notice that names the votes was shown; nothing with telemetry off; a run with
  `--telemetry off` never enters a vote; a model outside the closed lists holds the whole case back, also what was due of it.
- A vote never comes from older or partial records than the last one planned (`plan.rs::behind`); one case has one id; a revision is neither lost nor sent twice with two meanings.
- `c3 forget-me`: the key is removed only after the hub confirmed; what was deleted is not voted again before a newer decision; a deletion not confirmed, or a lost key, is said and
  never called done; it ends after a finite number of tries.
- A failure of the votes never fails or delays `c3 findings`, a consultation or the other telemetry events.

**2. Foreign lines in an engine's event stream no longer lose the reply** (`engines/stream.rs` and nine engines). A line that does not start with `{` is skipped, counted and named in a
warning; a broken record of the engine itself still fails the turn. With `C3_PLUGIN_COMPAT=1` the old rule stays.

**3. `mcode` gets `MCODE_DISABLE_EVAL_CAPTURE=1`** as reviewer and as worker, unless the user set a value.

**Known and accepted, not findings:** votes without a GitHub account can be mass-produced (the hub shows them apart and publishes places from ten confirmed voters; the bound is still
open); a case no plan ever saw, with a decision time ahead of the clock, can be voted after a deletion; of two folders that each lack a reply of the other the first one leads; the judge
can be wrong; the hub is not in this repository; macOS is not supported.

**Verified:** fmt, clippy `-D warnings`, CI on Linux (two feature sets) and Windows; the votes read by Grok (twice, HOLD, every finding answered with a test), GLM-5.4 and Muse
(`.collab/arena`, `findings.json`); one live run against the real hub code with a throwaway database: plan, send, confirm, unlink, forget; this panel itself runs from the candidate.

**Please answer:**
1. Can anything leave the machine that the contract does not name, or against the notice or the switch?
2. Is there a sequence of decisions, worktrees, failed requests or deletions in which a vote is wrong, lost, doubled, or stays although the deletion was called done?
3. Can a change of the stream reading lose or alter a reply that 0.2.23 read correctly?
4. Is anything in README, CHANGELOG or `plugin/skills/` untrue about these changes?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 700 words.
