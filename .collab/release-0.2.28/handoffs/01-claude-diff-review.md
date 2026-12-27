# release 0.2.28 - diff review of the working tree against `4ed42ef`

**Purpose:** diff review before a release. Verdict ACCEPT or HOLD. Look for defects a user would meet: wrong behaviour,
a text that says something the code does not do, a test that proves nothing. Style is not the subject.

The change is in the patch named in this prompt (new files included).

## What it is meant to do

- A. A way in for ideas and faults. The one coordinator line of a session start (`c3 hook`) ends with a hint to
  `c3 suggest` while the telemetry is on, and only then. `c3 suggest` = `c3 complain` (hidden aliases `feedback`, `report`,
  `idea`); `--kind`, `--file`; a text over 8 KiB is refused, not cut. Nothing goes without a yes (terminal prompt or
  `--yes`). Refused inside a reviewer or worker child, as before. After a panic the last line names the command.
- B. `coordinate/SKILL.md` is below 20,000 characters; `hosts.md` beside it holds what was moved out. Nothing of the
  rules may have been lost on the way.
- C. `crates/c3/src/work/arena.rs`, `push_kind`: a run that ended without a result (`died`, `timeout`, `exhausted`,
  `artifact_error`, a spent or discarded `quota`) is neither judged nor rework, unless what it left behind was judged:
  a failed check, a revert, a tampered tree, a discard as `bad_code` / `check_failed` / `out_of_scope`.
  `--record` is the new name of `c3 work --arena`; the old one still works. JSON gets a new field `no_answer`.
- D. `c3_work` and `c3_status` over MCP: a wait is at most 7000 s (the server ends a call after 7200 s).
- E. `c3 arena | head`: a command that only reads ends with 0 when its reader has gone (`set_panic_hook` in
  `crates/c3-cli/src/main.rs`). Every other command panics as before, so that its guards run.
- F. `unicode::garbles_a_line` is the one test for characters that garble a line showing a name.

## Questions

1. C: is there a state in which a worker's bad work now escapes the record, or a harmless one is still counted as rework?
   Read how `status`, `apply_state`, `check`, `tampered` and `quota.exhausted` are really written (`crates/c3/src/work/`).
2. E: can the quiet exit with 0 hide a real failure of a command that somebody relies on, or skip a clean-up?
3. A: can any path send something without a yes, or show other bytes than it sends? Is the hint ever printed where it
   must not be (a child, telemetry off)?
4. B: compare the old `SKILL.md` (`git show 4ed42ef:plugin/skills/coordinate/SKILL.md`) with the new one plus `hosts.md`.
5. Do `CHANGELOG.md`, `README.md`, `docs/work-mode.md` and the two skills say only what the code does?

## Known limits - no findings

- That Claude Code cuts a skill to 20,000 characters is another project's report, not checked by us; the text says so.
- The kind is a word in the text, not a field: the hub's schema is another repository.
- The author's machine is an arm64 Linux board; Windows is built and tested by CI.
