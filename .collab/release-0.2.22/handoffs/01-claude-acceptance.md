# Acceptance of release 0.2.22

**Range:** `v0.2.21...HEAD` of this repository; the patch handed to you holds the code and the texts and leaves out the review
records under `.collab/`. C3 is a Rust tool with which one AI coding session asks other models for reviews (`c3 consult`)
and lets them do work in isolated worktrees (`c3 work`).

**Two changes carry risk. Please judge these two; the rest is text.**

**1. `c3 work --apply --id <run> --own-changes <code>`** - design: `.collab/own-changes/design.md`; code:
`crates/c3/src/work/isolate/own_changes.rs`, its gate in `crates/c3/src/work/isolate.rs` (`apply_run`), tests `tests_own.rs`
and `own_changes_*` in `crates/c3-cli/tests/work_isolate.rs`.
A run is marked `tampered` when the live checkout changed while its worker ran; `--apply` then refuses. The coordinator
can now say "these changes are mine" with a code bound to run, generation and the exact list of paths. Invariants:
- The trusted ledger outside the repository decides; `run.json` is a mirror and may only be behind it, never ahead.
- Never confirmable: `.git/hooks`, snapshot errors, unattributed changes, an empty list, a run whose check failed.
- A check that was skipped or stopped runs once before the apply, under live snapshots; a new change kills the code.
- Everything else of `--apply` still applies; `--resume` and `--kick` still refuse; not offered through MCP or to a C3 child.

**2. A senior model of the coordinator's own lab may take a seat** - design: `.collab/coordinator-model/design.md`; code:
`crates/c3/src/panel/plan.rs` (`CoordinatorLab::keeps_out`, `LAB_LADDERS`), `crates/c3-core/src/host.rs` (journal reader,
`same_model`), `resolve_coordinator` in `crates/c3/src/consult/orchestrate/mod.rs`.
Invariants:
- On framing, decision, core-contract, acceptance and stuck only a family ABOVE the coordinator's on the fixed ladder may
  be seated automatically; the own model and every junior stay out; anything unknown keeps the whole lab out.
- The ladder never overrides `on_request`, a reserve or another gate.
- From Claude Code's private session journal only the model id is kept; a failure to read it never stops a run.

**Known and accepted, not findings:** a wrong model within five minutes after `/clear` through the MCP server; a sub-agent
is recorded as the main thread's model; a snapshot error during the confirmation's check makes a run unconfirmable for good;
isolation detects writes outside the worktree, it does not prevent them; macOS is not supported.

**Verified:** fmt, clippy `-D warnings`, CI of this commit on Linux (two feature sets) and Windows; one live worker turn
(DeepSeek Flash) with an edit of mine meanwhile: refused, wrong code refused, right code applied, my edit intact; one live
dry run under Claude Code: the model was found and the same-lab junior stayed out. Two diff reviews per change, findings
worked in (`.collab/own-changes/findings.json`, `.collab/coordinator-model/findings.json`).

**Please answer:**
1. Can a worker that broke out of its worktree get its change confirmed without the coordinator seeing the path?
2. Can a run be applied although its check did not pass on the tree that is applied, or be lost for good by a crash?
3. Can the coordinator's own or a junior model get an automatic seat?
4. Is anything in README, CHANGELOG, `docs/work-mode.md` or `docs/hosts.md` untrue about these two changes?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 700
words.
