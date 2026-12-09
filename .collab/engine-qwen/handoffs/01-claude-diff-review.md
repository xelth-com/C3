# Diff review: the `qwen` reviewer engine, internal part and first draft

**Purpose:** diff-review, adversarial. **Change:** `v0.2.17..7a64cb6` (one commit, 43 files, +5282/-108).
**Not a release candidate:** unreleased, and no live reply exists yet (the plan's allowance is spent).

## What the change is

A new engine `qwen` runs Alibaba's Qwen Code CLI as a READ-ONLY reviewer, on the pattern of the
`mimo` engine of 0.2.17. Read `CHANGELOG.md` section `[Unreleased]` first - it states every claim.

- Core: `crates/c3-core/src/qwen.rs` (plan presets, billing guard, the visitor `read_user_settings`
  over the user's Qwen settings file, login checks), `crates/c3-core/src/{engine,roster,lineage}.rs`.
- Engine: `crates/c3/src/engines/qwen.rs` (home, forced environment, the settings layers C3 writes,
  `InitGuard`, stream parsing, failure classes, version probe).
- Shared: `crates/c3/src/engines/subprocess.rs` (`run_turn_guarded`, `read_guard_lines`,
  `TurnStop::Guard`), `crates/c3/src/state_dir.rs` (`private_or_created`, moved from `mimo.rs`).
- Wiring: `crates/c3/src/consult/orchestrate/mod.rs`, `crates/c3/src/providers.rs`.
- Tests: `crates/c3-cli/tests/qwen_engine.rs`, `fixtures/fake-qwen.ps1`, unit tests in both `qwen.rs`.

## Invariants the code must keep (find where it does not)

1. **No key value is ever held or written by C3.** Login mode: the CLI reads the user's settings file
   itself; C3's visitor may keep only `$version`, `security.auth.selectedType` and per provider entry
   `id`, `envKey`, the HOST of `baseUrl`. Endpoint mode: the key's value goes from C3's environment
   into the child's environment only - not argv, not a file, not the ledger, a log or an error text.
2. **The request goes only where the roster entry or the user's own plan entry says.** Nothing in the
   reviewed repository, in a home-directory file or in an inherited variable may change the endpoint,
   the key variable or the model. Look for a way around the billing guard (host spelling, port,
   userinfo, a trailing dot, case, `$` expansion, two entries with one id).
3. **Read-only is checked on every turn.** `InitGuard` must stop the turn unless the init event shows
   only the four reading tools, no MCP server, the requested model and plan mode. Look for a path
   that fails OPEN: an init line that does not parse, a second init event, an event before init, a
   line longer than the carry cap, lines written between the last poll and the exit, a guard that is
   never called, a kill that is not confirmed, a resumed turn.
4. **The home is C3's own and never adopted**; a planted settings file, `.env`, `.qwen`, `.agents`,
   `QWEN.md`, `AGENTS.md` in it stops every start; the user's own file is never written.
5. **mimo is unchanged** by the two moved functions and by the shared auth branch.

## Questions

- Which of the five invariants can be broken, with the file and line and a concrete input?
- What does a test claim that it does not actually check (the fake CLI is a model, not the CLI)?
- What is named "MEASURED" in comments but could only have been assumed?

## Not covered - do not report as findings

No live reply, resume or write attempt (plan allowance spent); effort levels; two processes in one
home; the reset time in the quota text; docs outside the CHANGELOG. They are listed as known limits.

## Reply

The JSON reply format of the consultation. Findings with file:line, a concrete failing input, and a
severity (blocker / major / minor). A verdict: HOLD if an invariant can be broken, else ACCEPT-DRAFT.
