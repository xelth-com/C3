# Handoff 04 - Muse host wave: second diff review (post-fix)

Date: 2026-12-07. Base commit: `f5c7b68` (main, v0.2.6). Review `main..HEAD` plus uncommitted fixes (HEAD `91f80fd` + working tree).

## Question

Adversarial diff review of the Muse (`muse`) coordinator-host support after the first review round: are the F02 fixes correct and complete, and is anything else wrong or missing? Safe to merge?

## Delta since the last review

Follows: `handoffs/02-...` (Gemini diff review, verdict HOLD, rated useful=yes). Its four findings were all verified real and fixed:

- **F02-1 (major)** `MUSE_WAITING_NOTICE` falsely promised automatic delivery of `--detach` runs. Fixed: notice and `docs/hosts.md` now prefer a non-detached background shell command (Muse delivers those automatically) and track `--detach` via `--wait`/`--status`.
- **F02-2 (major)** Unconditional Job-breakaway safety claim. Live test from a Muse shell: `job breakaway = denied`, yet the detached run survived the starting shell command and was collected via `--wait` (it dies only with the session Job). Bridge now prints a visible breakaway-denied note in `c3 consult --detach` and `c3 work --detach` (spawn functions return the denied flag); docs corrected.
- **F02-3 (minor)** `coordinate`/`setup-providers` skills omitted Muse. Fixed: opening host list, *In Muse* waiting and worker sections, restart list.
- **F02-4 (note)** `run.json child_env_scrubbed` empty for codex/muse workers. Fixed: `worker_child_env` returns `host_marker_names()` for Codex|Muse.

First-round change (already at HEAD): `C3_HOST=muse` + `MUSE_SESSION_ID` detection in `crates/c3-core/src/host.rs`; exact scrub names `MUSE_SESSION_ID`/`MUSE_THREAD_ID`/`MUSE_TOOL_USE_ID` (`MUSE_RELEASE_INFO`, provider keys kept); `waiting_notice("muse")`; R30 `/compact` hint omitted on muse; tests in host.rs/hook/mod.rs/`compat_wave5.rs`; `docs/hosts.md`, `CHANGELOG.md`.

## CURRENT invariants claimed

- Reviewer/worker children never inherit the three Muse session names; `child_env_scrubbed` records names only, now also in `c3 work` records.
- Every C3 child gets `C3_CHILD=1`; a muse reviewer loading global `c3 mcp` sees only the 10 read-only tools.
- Claude Code / Antigravity / Codex behaviour unchanged. Verified after fixes: `cargo fmt --all -- --check`, clippy `-D warnings`, `cargo test -p c3` (976 passed), `compat_wave5` (9 passed), `c3-cli --test work` (32 passed).
- No version bump, no `.c3/` manifest edits, no `cargo install` (parallel host waves).

## Open findings

From `c3 findings --task host-muse --list`: F02-1..F02-4 all `verified`.

## Questions

- **Q1.** Are the F02-1/F02-2 remedies accurate for Muse on Windows (background shell delivery vs detach, Job lifetime)?
- **Q2.** Any remaining host-enumeration site or scrub leak for `muse`?
- **Q3.** Any regression risk from the spawn return-type change (`Result<bool, String>`) or the breakaway-denied stderr note (pinned output, other hosts)?

Answer by number. Keep it under 800 words.
