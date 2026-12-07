# Handoff 01 - Muse host wave: diff review

Date: 2026-12-07. Base commit: `f5c7b68` (main, v0.2.6). Review `main..HEAD` (commit `91f80fd`).

## Question

Adversarial diff review: is the Muse (`muse`) coordinator-host support correct, complete and safe to merge? Hunt for bugs, missed host-enumeration sites, scrub leaks and wrong waiting behaviour.

## Delta since the last review

First review of this task. The change adds Muse as a first-class C3 coordinator host alongside Claude Code and Antigravity:

- `crates/c3-core/src/host.rs`: `C3_HOST=muse` accepted; `MUSE_SESSION_ID` non-empty detects `muse` (after codex); exact marker names `MUSE_SESSION_ID`/`MUSE_THREAD_ID`/`MUSE_TOOL_USE_ID` added to `HOST_MARKER_NAMES` (audited live in a Muse session on Windows; `MUSE_RELEASE_INFO`, `META_API_KEY`/`MODEL_API_KEY` deliberately kept, no whole `MUSE_` prefix scrub).
- `crates/c3/src/hook/mod.rs`: `MUSE_WAITING_NOTICE` + `waiting_notice("muse")` (end turn, result delivered automatically; no `ScheduleWakeup`, no `/compact`).
- `crates/c3/src/consult/detach.rs`: R30 `/compact` hint omitted when host is `muse` (as for antigravity).
- Tests: unit tests in host.rs/hook/mod.rs; integration tests `muse_markers_record_host_and_scrub_names_without_release_info` and `muse_detach_uses_muse_notice_and_skips_compact_hint` in `crates/c3-cli/tests/compat_wave5.rs` (plus `MUSE_*` ambient-env isolation in that harness).
- Docs: `docs/hosts.md` Muse section (skills via `muse skills install`, MCP via `muse mcp add c3 --user -- c3 mcp`, no SessionStart hook in Muse), `CHANGELOG.md` [Unreleased], `plugin/skills/coordinate/SKILL.md` host list.

## CURRENT invariants claimed

- Reviewer/worker children never inherit `MUSE_SESSION_ID`/`MUSE_THREAD_ID`/`MUSE_TOOL_USE_ID`; ledger `child_env_scrubbed` records names only.
- Every C3 child gets `C3_CHILD=1`; a muse reviewer loading global `c3 mcp` sees only the 10 read-only tools.
- Claude Code / Antigravity / Codex behaviour unchanged (all pre-existing tests pass: fmt, clippy -D warnings, `cargo test -p c3-core -p c3`, `hook_antigravity`, `compat_wave5`, `mcp_integration`).
- No version bump, no `.c3/` manifest edits, no `cargo install` (parallel host waves).

## Changed files

Base `f5c7b68`, HEAD `91f80fd`.

| File | Change |
|---|---|
| `crates/c3-core/src/host.rs` | muse detection + scrub names + tests |
| `crates/c3/src/hook/mod.rs` | `MUSE_WAITING_NOTICE`, `waiting_notice` match |
| `crates/c3/src/consult/detach.rs` | skip R30 hint on muse |
| `crates/c3-cli/tests/compat_wave5.rs` | muse integration tests |
| `docs/hosts.md`, `CHANGELOG.md`, `plugin/skills/coordinate/SKILL.md` | docs |

## Open findings

From `c3 findings --task host-muse --list`: none yet (first review).

## Questions

- **Q1.** Any host-enumeration site (detection, hook, detach, work, MCP, spelling, skills) that still lacks `muse` and misbehaves?
- **Q2.** Is exact-name scrubbing of the three Muse session names sufficient, or does a live Muse session leak identity another way?
- **Q3.** Is omitting `/compact` and `ScheduleWakeup` for muse right, and is the detach notice accurate for Muse on Windows (CREATE_BREAKAWAY_FROM_JOB)?

Answer by number. Keep it under 800 words.
