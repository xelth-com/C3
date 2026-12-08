# Handoff 01 - Claude: diff-review B of 0.2.16 - Vibe read-only, live quota, coordinator-lab rule

Date: 2026-12-08. Base: `0ecd0f1` (v0.2.15). Head: `661944b` (branch `feat/engine-mimo`, not pushed).

## Question

Same release, the other three parts. Is the `vibe` reviewer now read-only in fact, do live quota
windows decide availability correctly, and is the new coordinator-lab rule sound - or does one of
them refuse, seat or hide the wrong reviewer?

## Delta since the last review

First review of this task. Read these in full:

- `crates/c3/src/engines/vibe.rs` and the vibe parts of `crates/c3-core/src/engine.rs`
  (`VIBE_ENABLED_TOOLS`, argv) and `crates/c3/src/engines/subprocess.rs` (the child environment:
  an allow-list, then C3's own `VIBE_*` values) - argv is now
  `--prompt-file <p> --output streaming --approval-policy ask --enabled-tools read_file`, no
  `--trust`, no `--auto-approve`; MCP, connectors, sub-agents and background processes off.
- `crates/c3/src/budget/mod.rs` (+ `budget/tests.rs`) and `crates/c3/src/providers.rs` - a fresh
  vendor-read window at 98 % or more with its reset ahead = `unavailable`; a failed read keeps
  the last reading with its age and a failure class and is not retried for 120 s; a rejected
  `MINIMAX_API_KEY` is "not signed in"; an epoch-0 reset keeps the percentage and never blocks.
- `crates/c3/src/panel/plan.rs`, `panel/run.rs`, `consult/orchestrate/mod.rs`,
  `cli/router.rs` - the coordinator's lab (model in `CODEX_CONSULT_COORDINATOR`, else its
  provider, else the detected host) is skipped in panel draws, the routed bare default and the
  standing-partner walk unless `--require`, `--provider` or `--model` names it; when only that
  lab is available the old choice stands and one line says so; off under `C3_PLUGIN_COMPAT`.
- Tests: `crates/c3-cli/tests/vibe_engine.rs`, `claude_engine.rs`, `panel_light_required.rs`,
  `reviewer_protection.rs`; fixture `crates/c3/src/engines/fixtures/vibe_readonly.events.jsonl`.

## CURRENT invariants claimed

- A `vibe` reviewer can read files inside its worktree and nothing else: no write, no shell, no
  network tool, no MCP server, no sub-agent, and no value of the operator's environment can widen
  that.
- A reviewer whose plan window is spent is not seated and not the default pick; a reviewer whose
  window could not be read is never blocked by that alone.
- No reviewer is dropped silently: every skip by the coordinator-lab rule is printed with its
  reason and the flag that seats it.

## Known and out of scope

Vibe trusts a folder whose parent is trusted; Vibe has no search tool without the shell. Recorded
as open; do not re-report them.

## Questions

- **Q1.** Vibe: is anything left that lets the reviewer write, run a command or reach the network
  - an inherited `VIBE_*` variable that overrides C3's value (order of application), a user-level
  `~/.vibe` config or hook, `run_typescript`, a tool name that `--enabled-tools` does not cover?
  Is the environment allow-list enough for the CLI to start on Windows and Linux?
- **Q2.** Vibe stream parser: can it take a non-final or a tool message as the answer, count a
  denied or cancelled call as a read (the zero-read guard depends on the count), or lose the
  answer after a late tool update?
- **Q3.** Quota: when exactly is a window "fresh"; can a kept stale reading block a reviewer for
  longer than its window; clock skew and time zones in "reset ahead"; why a block does not spread
  to the endpoint group and whether that is right for every plan; the 120 s failure cache across
  processes; where the rejected-key state lives and whether a rotated key clears it.
- **Q4.** Coordinator-lab rule: is the lab resolved correctly for each of the ten hosts and for a
  coordinator named by a label only; on a Codex host the standing partner for acceptance and
  core-contract is the coordinator's own lab - what happens, is it said, is it right; can the
  skip push a panel under its minimum size without a line; interplay with the roster's own
  `require`, `on_request`, a held reserve and `--panel-all`.
- **Q5.** Test mode now reads cached quota only. Can a production run end up in that mode and
  seat a spent reviewer without a word?
- **Q6.** Tests: what matters most that they do not exercise.

Answer by number. Findings with `file:line`, a failure scenario and the smallest fix. Under 900 words.
