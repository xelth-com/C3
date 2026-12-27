# Handoff 01 - Claude: reviewers think at their highest effort by default

Date: 2026-12-20. Purpose: diff review of one commit: c7cb77e (`git show c7cb77e`); if you cannot run git, read the files named here.

## The rule it must keep

The operator: a model used for brainstorming or as a reviewer runs at its highest effort everywhere; nothing is saved there. So:

1. Every purpose but `chore` asks for `max`; `--effort` still overrides it (`crates/c3/src/consult/prompt.rs`, `args.rs`).
2. Each reviewer is sent the highest level its engine AND its model take, never a level they refuse: a refused level costs the
   whole consultation (`crates/c3/src/consult/effort.rs`: the table, and for `max` the vendor's own model list of Codex and Vibe).
3. `ultra` and `persistent` (Codex) are never chosen: they start sub-agents or keep working on their own.
4. A missing, unreadable or strange list changes nothing: the table's value is sent, and no run fails because of it.
5. The default time limits fit the longer thinking (3600 s; 2400 s for a checkpoint and without a purpose; 600 s for a chore).

Facts measured on 2026-12-20: muse takes none|minimal|low|medium|high|xhigh|max|ultra and refuses other words; mcode takes
low|medium|high|xhigh|max for MiniMax-M4; `claude --effort` takes low..max; Mistral Large 4 refuses `max`, Mistral 5 lists it; grok lists
low|medium|high.

## Asked

- An input (engine, model, list content, option) for which a reviewer is sent a level it refuses, or less than its highest one.
- A path that still sends an old default: a panel member, a detached run, a resumed or forked thread, the denial retry, the MCP
  tool, the http engine, a continuation after a timeout. (The format-repair turn uses the lowest level on purpose.)
- A place where the longer limits break something that assumed the old ones: budgets of a detached run, the stall watch, the MCP
  call's own bound of 3600 s (`crates/c3/src/mcp/mod.rs`, `CONSULT_TIMEOUT`), the `--wait` default.
- A sentence in `plugin/skills/consult/reference.md`, `engines.md` or `CHANGELOG.md` that the code does not keep.

For each finding: place, input, what happens, what should happen. Style is not a finding.
