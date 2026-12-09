# Handoff 13 - Claude: fourth delta review of 0.2.17 (after handoffs 11 and 12)

Date: 2026-12-09. Base: `e49050b` (what handoffs 11 and 12 reviewed: Grok HOLD on F11-1,
Qwen ACCEPT). Head: `9c87857` (branch `feat/mimo-native`, pushed). The patch of
`e49050b..9c87857` is attached. New thread: read this brief and the patch. I verified
F11-1, F11-2 and F12-1 in the code before the fixes.

## What changed

1. **Grok F11-1 (major), Qwen RC2 - the mimo home and its `data` are never adopted.**
   The decision: instead of making the post-check failure sticky (Grok's remedy: revert the
   privacy change), adoption is removed. `private_or_created`
   (`crates/c3/src/engines/mimo.rs`, l.619; it replaces `ensure_private_unplanted`):
   - `is_private_dir` true: the folder is used as it is;
   - anything else at the name (a folder others can open or of another owner - EMPTY OR NOT -,
     a link, a file): refused, nothing changed or removed;
   - nothing there: `state_dir::create_private_dir` (`crates/c3/src/state_dir.rs`, l.2607),
     which is only the CREATE step - unix `DirBuilder.mode(0o700)`, Windows
     `CreateDirectoryW` with the owner-only descriptor (the user as owner, a protected
     one-entry DACL) - and fails on an existing entry (`PRIVATE_DIR_EXISTS`, l.2598) instead
     of adopting it; the new folder is read back with `is_private_dir`.
   So C3 never turns a folder others could open into a private one, and the state "private,
   with something planted while it was open" cannot be produced through C3. The reasoning
   the rule rests on: a folder is private (the user as owner, nobody else allowed) only when
   this account or an administrator made it so - another account cannot give a folder to
   this user as owner. `nothing_planted_during_adoption` and the `adopting_open` branch are
   gone. `ensure_private_dir` (other private folders) keeps its behaviour; each platform's
   `make_dir` now calls the shared create step first and adopts only on "exists".
   Your RC1 state is a test on purpose: a PRIVATE home holding `config/mimocode.json` is
   accepted (`a_private_folder_is_used_with_what_it_holds`, l.4136) - only this account could
   have put it there, which is the documented same-account limit.
2. **Grok F11-2 (minor).** `shown_name` (l.1116) drops everything between `scheme://` and
   the LAST `@`, wherever a `/`, `?` or `#` stands; `https://user:SECRET/x@host` shows
   `https://host`. A path with an `@` is over-stripped - accepted for a refused entry.
3. **Qwen F12-1 (note).** `clear_leftover_sign_in` (l.909) says "a sign-in entry at <path>
   cannot be removed (<why>); no mimo process is started beside it".
4. Docs: CHANGELOG 0.2.17 states the rule in place of the F08-3 bullet; README and the two
   `engines.md` follow.

## Verification

Worker runs on Windows: c3 library 1102, `mimo_engine` 20, `zcode_engine` 3, `maintain` 56,
`child_guard` 14, clippy and fmt clean. On the base `e49050b`: CI green in all three jobs
and the local full Windows gate green (41 of 41 steps). CI on the branch (run 48272301632, `9c87857`) is green in all three jobs (windows, elevated runner: 56 test targets, 1971 passed, 0 failed, 1 ignored; the new owner assertion `create_private_dir_creates_and_never_adopts` passed there). The local full gate is running on `9c87857` while you read (23 of 41 steps done, all green).

Not proven: the "appeared while C3 was creating it" refusal is reached only by a race (the
error of `create_private_dir` on an existing folder is tested directly); the new owner
assertion ran locally only before this CI run (the Windows runner is elevated). Known
limits unchanged (CHANGELOG): same-account path swaps, the same-prompt resume inside the
slack, a home made private by an unreleased branch build, Windows-only folder names, facts
of mimo 0.1.18.

## Questions

- **Q1.** Is F11-1 closed? Is there any way left for a folder another account prepared to
  become C3's mimo home or its `data` - through `private_or_created`, through the shared
  create step, or through another caller of `ensure_private_dir` on those two paths?
- **Q2.** Does the change to `state_dir` (`create_dir` shared by `make_dir`) alter what
  `ensure_private_dir` does for its other callers?
- **Q3.** Anything else that blocks the release.

Answer with a verdict (ACCEPT or HOLD), findings with evidence (`file:line`), the state of
your earlier findings, and what you could not prove. Limits: one pass, no sub-agents, read
the patch and the cited functions rather than the whole repository.
