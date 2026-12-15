# Acceptance of 0.2.21, second pass: your findings F06-1 .. F06-9

Read `git diff e9dfb3a..HEAD -- crates README.md CHANGELOG.md docs plugin` (the range is given with
`--range`). Nothing else is asked.

| Finding | What was done |
| --- | --- |
| F06-1 major | The promise is corrected in the README (human part and "Isolation"), CHANGELOG, `docs/work-mode.md`, `SKILL.md`, `workers.md` and in the advice text: a separate folder, detection after the write, nothing restored, commit first. The tamper test asserts that the direct write stays after refusal and discard (your RC1). |
| F06-2 | `arena.rs` `push_kind`: for an operator discard of a tampered run the check's own exit code decides (your RC2, as a unit test). |
| F06-3 | `isolate.rs` `discard_trusted_only`: the rebuilt record keeps the ledger's terminal outcome, tampering, check result and task kind (your RC3). |
| F06-4 | `git apply` of `patch.diff` is no longer recommended; the kept worktree is the source. |
| F06-5 | CHANGELOG wording. |
| F06-6 | `print_tampered` for the first finish and for a resumed one; asserted in the log of the resumed alarm run. |
| F06-7 | Not fixed, tech debt: the lab rule already keeps that reviewer out of the draws; the warning for one seated by name is missing. |
| F06-8, F06-9 | Skill and README wording. |

Checks on Windows after the last edit: clippy `-D warnings` clean, c3 `work` 100, c3-cli `work` 32,
`hook_codex`, `delegation_rule`, `help_text` pass; `work_isolate` 56 of 56 (after it only one line of a
unit test changed). CI of `e9dfb3a`: both Linux jobs green, Windows running. CI of this revision runs
beside this review; the tag waits for it.

Say for each finding whether it is fixed, whether the fixes broke something, then ACCEPT or HOLD.
