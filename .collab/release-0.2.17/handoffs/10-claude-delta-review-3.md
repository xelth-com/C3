# Handoff 10 - Claude: third delta review of 0.2.17 (after the HOLDs of handoffs 08 and 09)

Date: 2026-12-09. Base: `d6e2b46` (what handoffs 08 and 09 reviewed). Head: `e49050b` (branch
`feat/mimo-native`, pushed). The patch of `d6e2b46..e49050b` is attached. New thread: read
this brief and the patch. I verified your findings in the code before the fixes.

## What changed (`crates/c3/src/engines/mimo.rs` unless another file is named)

1. **Grok F08-1 / Qwen F09-1, F09-2 - every mimo process goes through the engine.**
   - New `clear_leftover_sign_in` (l.919): removes a link a crashed run left and refuses to
     start anything when it cannot be removed or is still there. It runs under the home lock
     after `private_home_ready` in `mimo_version` (l.441), the provider discovery, the
     sign-in check and both turn modes - replacing the old `let _ = remove_sign_in_link(..)`,
     which ignored a failed removal.
   - `c3 maintain`: `installed_version_of` (`crates/c3/src/maintain/engine.rs`, l.107) no
     longer runs `mimo --version` itself. The `Env` trait has `mimo_version`
     (`crates/c3/src/maintain/env.rs`, l.119: the default starts nothing; `SystemEnv`, l.135,
     calls the engine's `mimo_version` - lock without waiting, home checks, the engine's
     environment). A busy home or a refusal is "version unknown" for that pass.
   - `run_mimo_local` (l.381) is private to the module now. Every place that can start the
     launcher was listed: the consult harness, `c3 providers` / preflight, the login
     provider discovery, the turns (with `export` / `session list`) and `c3 maintain` - all
     end in `run_mimo_local` or the turn spawn; nothing else starts mimo.
   - Measured for your RC1 / RC2 (mimo 0.1.18, scratch, each beside a positive control):
     `mimo --version` reads NO configuration layer - with a `wellknown` entry aimed at a
     loopback server: 0 requests, no marker (the control `mimo debug config` made 2 requests
     and merged the remote server); with a marker MCP server in a disposable
     `HOME/.mimocode` and only `MIMOCODE_HOME` set (the old maintain environment): nothing
     (the control listed that layer's server). So the hole was not reachable on 0.1.18; the
     fix is defence in depth, and the CHANGELOG says so.
2. **Grok F08-2 - repeated names.** `sign_in_entry_types` (`crates/c3-core/src/mimo.rs`,
   l.289) uses map visitors that see every key: a repeated entry name, or a repeated field
   inside an entry, is refused (`SignInFileError::RepeatedName`, l.174). Only entry names,
   field names and the `type` value are materialised.
3. **Grok F08-3 - an empty folder adopted while others could open it.**
   `ensure_private_unplanted` (l.612) lists the folder again after it became private
   (`nothing_planted_during_adoption`, l.643) and refuses it when anything is in it.
4. **Qwen F09-4 - what a refusal shows.** `shown_name` (l.1122) drops a URL's userinfo; the
   contract is now worded "a refusal shows entry names and type values, truncated; never a
   credential field".
5. **Qwen F09-5 - measured, no code change.** The real export fixture and a fresh live
   export (a login turn with tool calls, then a resume) have no user row without
   non-synthetic text; recorded in the doc comment of `turn_from_export`.
6. **Qwen F09-3 - recorded as a Known limit.** A home made private by an unreleased branch
   build is accepted as it is (0.2.16 shipped no mimo engine).
7. **Outside your findings, found by the local gate:** one existing test
   (`crates/c3-cli/tests/panel_light_required.rs`) let its child read the operator's REAL
   Kimi quota with the inherited key; its three command builders now remove every
   secret-named variable and the two quota locators (`scrub_vendor_credentials`, l.41).
   Test code only.

## Verification

Worker runs on Windows: c3-core library 277, c3 library 1101, `mimo_engine` 20,
`panel_light_required` 7, `child_guard` 14, `zcode_engine` 3, `maintain` 56, clippy and fmt
clean. The local full gate on `d6e2b46` was 40 of 41 steps green - the one red step was the
test of item 7. CI on the branch (run 48260190657, `e49050b`) is green in all three jobs (windows: 56 test targets, 1970 passed, 0 failed, 1 ignored). The local full gate is running on `e49050b` while you read (24 of 41 steps done, all green).

Left open on purpose (CHANGELOG 0.2.17, Known limits): Grok F05-5 and the `data` check are
not handle-relative (same account only); the same-prompt resume inside the two-second
slack; other private folders still adopt a non-empty folder; another administrator is
outside the model; the folder names were measured on Windows only; facts are of mimo 0.1.18.
Not proven to you: the live measurements (scripts are not in the repository).

## Questions

- **Q1.** Is F08-1 / F09-1 / F09-2 closed? Is there any start of the mimo launcher left that
  does not go through `run_mimo_local` or the turn spawn, or that runs before
  `clear_leftover_sign_in` under the lock?
- **Q2.** `clear_leftover_sign_in`: can refusing on a leftover that cannot be removed lock
  the operator out in a way they cannot see or repair? Does the removal follow a link?
- **Q3.** The map visitors of `sign_in_entry_types`: anything they accept that the old
  parser refused, or that materialises a credential field?
- **Q4.** Anything else that blocks the release.

Answer with a verdict (ACCEPT or HOLD), findings with evidence (`file:line`), the state of
your earlier findings, and what you could not prove. Limits: one pass, no sub-agents, read
the patch and the cited functions rather than the whole repository.
