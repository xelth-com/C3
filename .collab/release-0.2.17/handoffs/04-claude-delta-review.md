# Handoff 04 - Claude: delta review of 0.2.17 after the two HOLDs (the `mimo` engine)

Date: 2026-12-09. Base: `3282e41` (what handoffs 02 and 03 reviewed). Head: `352409a` (branch
`feat/mimo-native`) = `abb4f1a` (the fixes) + a merge of `main` `46f81b9` + two fixes the
branch's CI forced (item 8). The patch of `3282e41..352409a` is attached. New thread: read
this brief and the patch, not the old thread. Line numbers are of `abb4f1a` and may be a few
lines off at the head.

## What changed (`crates/c3/src/engines/mimo.rs` unless another file is named)

1. **Kimi F02-1 / Grok F03-1, the reparse point at `<mimo-home>/data`.** `private_data_dir`
   (l.654) gives `data` the home's own guarantee (`state_dir::ensure_private_dir`) before a
   leftover is removed, a link is made or any mimo process starts. `LinkRefusal::Home` (l.665)
   stops the turn and the sign-in check; nothing is removed or linked through the path. The
   lock file is refused when it is a link (`open_home_lock`, l.1210).
2. **Kimi F02-2 / Grok F03-3, export recovery.** `turn_from_export` (l.2100): the LAST user
   message since the start, which must carry this prompt (`prompt_key`: whitespace and quotes
   ignored); assistant messages up to the next user message; none without reply text.
   `export_replaces_stream` (l.2204): only a completed export turn, or one with text when the
   stream has none.
3. **Grok F03-2.** `mimo_version` (l.406) takes the home lock with zero wait
   (`try_lock_home_now`, l.1230); busy means nothing starts and the version is unknown.
4. **402 wording.** `insufficient_balance` (`crates/c3-core/src/health.rs`, l.55).
5. **DESIGN CHANGE: the fallback is gone.** Both of you could not prove what the operator's
   global configuration does there. Measured live (mimo 0.1.18, scratch homes, the engine's
   exact environment): the CLI merges every configuration layer it reads before C3's
   permission, keeps the layers' key order, rules are last-match-wins, an agent defined in a
   layer adds its rules after C3's, and the layer's MCP servers start. With a `"*"` key in
   the layer the model wrote a file and ran a command. So a link that cannot be made now
   refuses the login turn (`link_refused` l.678, `prepare_login_home` l.841); no turn runs in
   the operator's mimo home.
6. **Configuration layers in the private-home mode** (same measurement). Not read: the
   reviewed repository's project configuration (the switches hold). Read before the change:
   `<HOME or USERPROFILE>/.mimocode/`, the managed folder under `ProgramData`, a sign-in's
   remote configuration. Now: `mimo_base_env` (l.320) points `HOME`, the managed-folder
   variable (`MIMO_MANAGED_CONFIG_VAR`, l.149) and on Windows `ProgramData` into the private
   home for EVERY mimo process C3 starts; `mimo_wellknown_refusal` (l.881, parser l.859)
   refuses a sign-in that names a remote configuration, and a listing that fails;
   `MIMO_PERMISSION` (l.120) also denies 19 tools by name.
7. **The merge of `main`** brings `crates/c3/src/state_dir.rs` (Windows `mod private`):
   `owner_kind`, and adoption of an existing folder - when its owner is the process's default
   owner (an elevated administrator's plain folders belong to the Administrators group) the
   folder becomes the user's own together with the protected one-entry DACL; any other owner
   is refused. This came after the 0.2.16 acceptance, forced by CI, and no reviewer has read
   it. The mimo `data` guarantee stands on it.
8. **Two fixes forced by the branch's first CI run.** `session_by_title` matched the working
   folder as text; the Windows runner names one folder by an 8.3 short path and by its long
   form, so a new turn with an empty stream "left no session record". `same_dir` now compares
   canonical forms when both resolve, else lexically as before. And one unit test named
   absolute paths the Windows way (test code only).

## CURRENT invariants claimed

- A mimo reviewer turn is read-only whatever any configuration file outside C3's private mimo
  home contains, the reviewed repository's included.
- The sign-in link exists only in `<private home>/data`, a real owner-only folder checked every
  time, only while a mimo process runs under the home lock; removal never follows a link and
  never touches the operator's file.
- No mimo process starts in the home while another holds it, the version probe included.
- The export never replaces an answer the stream already had and never reads another turn.

## Verification

Worker runs (Windows, one cargo at a time): c3 library 1097, c3-core 276, `mimo_engine` 18,
`child_guard` 14, `claude_engine` 20, `compat_wave5` 21, clippy and fmt clean.
CI on the branch (run 48226476278, `352409a`) is green in all three jobs: ubuntu default
features, ubuntu `index-surreal`, windows default features (56 test targets, 1963 passed,
0 failed, 1 ignored; `mimo_engine` 18 of 18 on the runner). The local full Windows gate did
not finish: the machine stopped it for lack of memory at 22 of about 70 steps, all green -
not a test failure; it runs again before the tag.

Not proven: the live measurements are the coordinator's claim (scripts are not in the
repository; you cannot run the mimo CLI). Linux and macOS never ran live. The check of `data`
and the path operations after it are not one handle-relative step (same account only). Where a
token refreshed during a turn lands. The facts are of mimo 0.1.18; no version check.

## Questions (most important first)

- **Q1.** Are F02-1 / F03-1 closed? Name any path left where C3 removes, links or starts a
  process through something another party controls: `data`, `c3-run.lock`, and the three
  folders the redirects point at (`managed`, `programdata`, `.mimocode` under the private
  home - C3 never creates them).
- **Q2.** Do the redirects open anything new? `HOME` is now the folder that holds the sign-in
  link during a turn: can the model's read tool reach `data/auth.json` through `~` or a
  relative path, and does anything print that path's content into the reply or the ledger?
- **Q3.** Export recovery: a way to take another turn's text or to drop a correct answer
  (the format-repair turn, two turns inside the slack, `prompt_key` collisions)?
- **Q4.** The remote-configuration refusal: can an entry evade `parse_wellknown_entries`
  (colour codes, spacing, a provider NAMED `wellknown`)? The listing itself runs with the
  link in place - is that a problem?
- **Q5.** `state_dir.rs` adoption: can taking ownership be turned against the user (a folder
  planted by another administrator, existing children with their own entries, a link)?
- **Q6.** Anything else that blocks the release.

Answer with a verdict (ACCEPT or HOLD), findings with evidence (`file:line`), and a list of
what you could not prove. Limits: one pass, no sub-agents, read the patch and the cited
functions rather than the whole repository.
