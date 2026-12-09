# Handoff 15 - Claude: fifth delta review of 0.2.17 (after handoffs 11, 12 and 14)

Date: 2026-12-09. Base: `e49050b` (what handoff 11 - Grok, HOLD on F11-1 - and handoff 12
reviewed). Head: `d8c0881` (branch `feat/mimo-native`, pushed). The patch of
`e49050b..d8c0881` is attached: two commits - `9c87857` (the answer to F11-1, F11-2,
F12-1; Qwen reviewed it alone in handoff 14 while Grok was out on its usage limit: ACCEPT,
findings F14-1 minor and F14-2 note) and `d8c0881` (the answer to handoff 14). New thread:
read this brief and the patch.

## What changed since `e49050b`

1. **Grok F11-1 (major), Qwen RC2 - the mimo home and its `data` are never adopted.**
   Instead of making the failed post-check sticky (your remedy: revert the privacy change),
   adoption is removed. `private_or_created` (`crates/c3/src/engines/mimo.rs`, l.619;
   it replaces `ensure_private_unplanted`):
   - `is_private_dir` true: the folder is used as it is;
   - anything else at the name (a folder others can open or of another owner - EMPTY OR NOT -,
     a link, a file): refused, nothing changed or removed;
   - nothing there: `state_dir::create_private_dir` (`crates/c3/src/state_dir.rs`, l.2607) -
     only the CREATE step (unix `DirBuilder.mode(0o700)`, Windows `CreateDirectoryW` with
     the owner-only descriptor: the user as owner, a protected one-entry DACL), an error on
     anything that exists (`PRIVATE_DIR_EXISTS`), read back with `is_private_dir`.
   C3 never turns a folder others could open into a private one, so "private, with
   something planted while it was open" cannot be produced through C3. The rule rests on: a
   folder is private (the user as owner, nobody else allowed) only when this account or an
   administrator made it so - another account cannot give a folder to this user as owner.
   `nothing_planted_during_adoption` is gone; `ensure_private_dir` keeps its behaviour for
   its other callers (each `make_dir` calls the shared create step, then adopts on
   "exists"). Your RC1 state is a test on purpose: a PRIVATE home holding
   `config/mimocode.json` is accepted (`a_private_folder_is_used_with_what_it_holds`) - only
   this account could have put it there, the documented same-account limit.
2. **Qwen F14-2 (note), in `d8c0881`.** Losing the creation to something that got there
   first: `created_or_private_by_now` (l.647) uses the folder when it is private by then
   (another C3 process of this account created it at the same moment - the same rule as
   above), and refuses everything else as before. Test
   `a_folder_another_c3_process_just_created_is_used`.
3. **Grok F11-2 (minor).** `shown_name` drops everything between `scheme://` and the LAST
   `@`, wherever a `/`, `?` or `#` stands; a path with an `@` is over-stripped on purpose.
4. **Qwen F12-1 (note).** `clear_leftover_sign_in` is worded neutrally.
5. **Qwen F14-1 (minor) - NOT fixed, named as a Known limit (CHANGELOG 0.2.17).** "Never
   adopted" is about the folder, not the path to it: `<codex home>/c3` is an ordinary
   folder and neither it nor the Codex home is checked for a link, so a Codex home that
   another account can write lets that account redirect or swap the path. It needs a
   non-default shared Codex home; a link check on the ancestors would only narrow a
   check-then-use race, so it goes with the handle-relative operations (tech-debt file).

## Verification

c3 library 1103 on Windows (the engine's 31 unit tests re-run after the last change),
`mimo_engine` 20, `zcode_engine` 3, `maintain` 56, `child_guard` 14, clippy and fmt clean.
On `9c87857`: CI green in all three jobs (windows, elevated runner: 56 targets, 1971
passed; the owner assertion of `create_private_dir` passed there) and 39 of 41 local gate
steps green before the follow-up commit replaced it. CI on the branch (run 48282804166, `d8c0881`) is green in all three jobs (windows, elevated runner: 56 test targets, 1972 passed, 0 failed, 1 ignored). The local full gate is running on `d8c0881` while you read (23 of 41 steps done, all green).

Known limits unchanged otherwise: same-account path swaps (F05-5 family), the same-prompt
resume inside the slack, a home made private by an unreleased branch build, Windows-only
folder names, facts of mimo 0.1.18.

## Questions

- **Q1.** Is F11-1 closed? Is there any way left for a folder another account prepared to
  become C3's mimo home or its `data` under a Codex home only its user can write?
- **Q2.** `created_or_private_by_now`: is accepting a folder that is private by then sound,
  or does it reopen what the removal of adoption closed?
- **Q3.** Is naming F14-1 as a Known limit acceptable for this release, or does it block?
- **Q4.** Anything else that blocks the release.

Answer with a verdict (ACCEPT or HOLD), findings with evidence (`file:line`), the state of
your earlier findings, and what you could not prove. Limits: one pass, no sub-agents, read
the patch and the cited functions rather than the whole repository.
