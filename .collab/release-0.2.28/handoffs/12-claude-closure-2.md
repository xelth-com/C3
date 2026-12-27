# release 0.2.28 - second closure

**Purpose:** acceptance (closure). Verdict ACCEPT or HOLD. The patch in this prompt is the change since `03e5b8b`, which you
read last (`11`, HOLD, one blocker). Judge whether the blocker is closed and whether this small delta brings anything new.

- **F11-1 (blocker):** the redactor knows `sk-proj-`, `sk-svcacct-`, `sk-admin-` and `sk-ant-` keys (`crates/c3/src/pack/redact.rs`),
  with a word boundary so that `task-proj-...` stays; tests for all four and for words that only look alike. The same rules
  serve the reviewers' packs, the stored events and the commit gate.
- **F11-2:** the CHANGELOG and `docs/work-mode.md` name a `quota` that is put away, and `exhausted`.
- **F11-3:** without an id, `--resume` and `--kick` no longer pick a run that was put away (`pick_run`).

Run on this tree on the board: clippy `-D warnings` clean; 2412 tests passed, one failed, the known one of the board's git
(`branches`, passed in CI on `168a26d` on Linux and Windows). CI of this commit runs beside you.
