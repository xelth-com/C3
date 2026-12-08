# Handoff 01 - vibe: diff-review of feat/host-vibe

Date: 2026-12-08. Base commit: `ab790727d003a132f1551c769ad598e9ef30df7a` (main, v0.2.13). Head: `c19b44b5c0b097f7545009527bcd75ad6007ede7` (feat/host-vibe).

## Question

Is the change that adds Mistral Vibe CLI (`vibe`) as C3's 9th coordinator host correct, complete and safe to merge - host detection, env scrub, hook output, detach/waiting behaviour, plugin wiring, tests and docs?

## Delta since the last review

First review of this task (the host list had 8 entries: claude-code, antigravity, kimi-code, codex, qwen-code, muse, zcode, grok).

- `crates/c3-core/src/host.rs`: `VIBE_SESSION` marker -> `vibe` (after zcode/grok, before the other hosts), `C3_HOST=vibe`; exact-name scrub of `VIBE_SESSION`, `VIBE_APP_SERVER_BIN/CMD/CWD`, `VIBE_INVOCATION_BIN`, `VIBE_SETUP_ENTRYPOINT`; no `VIBE_` prefix scrub. Unit tests extended.
- `crates/c3/src/hook/mod.rs` + `cli/hook.rs`: `c3 hook --host vibe` prints one `{"hook_specific_output":{"additional_context":...}}` line ({} in a C3 child, always exit 0); Vibe waiting rule/notice consts; `waiting_notice("vibe")`.
- `crates/c3/src/consult/detach.rs`: `vibe` added to the hosts that skip the R30 `/compact` hint (Vibe's session_start sources are startup/resume/clear/fork only).
- `plugin/.vibe-plugin/`: native plugin parts (plugin.json with ai.mistral.vibe namespace `c3`, mcp.json stdio `c3 mcp`, hooks.toml session_start `c3 hook --host vibe`). Shared `plugin/skills/` referenced, not duplicated.
- Tests: `crates/c3-cli/tests/hook_vibe.rs` (new), vibe cases in `compat_wave5.rs`, `crates/c3/tests/scrub_markers.rs` kept-names.
- Docs: `docs/hosts.md` (detection order, scrub, hook format, waiting means, Vibe install section), `AGENTS.md`, `README.md`, `plugin/README.md`, `plugin/skills/coordinate/SKILL.md` (kept <= 24000 bytes), `CHANGELOG.md` [Unreleased].

## CURRENT invariants claimed

- A reviewer/worker child never inherits the coordinator's Vibe session markers, but keeps `VIBE_HOME`, every `VIBE_*` config override, `MISTRAL_API_KEY`, `LOG_LEVEL`/`LOG_MAX_BYTES`; the ledger records names only.
- `VIBE_SESSION` (set to 1 on every host command a Vibe session runs) identifies a vibe coordinator; `C3_HOST=vibe` overrides.
- On Windows (measured live from a vibe 3.2.1 shell): the shell's Job is kill-on-close and forbids breakaway (`job breakaway = denied`), but the Job is NOT closed when the command returns, so a `--detach` child survives across later shell commands and ends when the Job closes; it gets no automatic completion wake.
- `c3 hook --host vibe` output is exactly one JSON line carrying only `hook_specific_output.additional_context`; inside `C3_CHILD=1` it prints `{}` and exits 0; `c3 mcp` in such a child stays read-only.

## Changed files

16 files, +1021/-38: crates/c3-core/src/host.rs; crates/c3/src/hook/mod.rs, cli/hook.rs, consult/detach.rs; crates/c3/tests/scrub_markers.rs; crates/c3-cli/tests/compat_wave5.rs, hook_vibe.rs (new); plugin/.vibe-plugin/{plugin.json,mcp.json,hooks.toml} (new); docs/hosts.md; AGENTS.md; README.md; plugin/README.md; plugin/skills/coordinate/SKILL.md; CHANGELOG.md.

## Open findings

From `c3 findings --task vibe-host-diff --list`: (none open) - first review of this task.

## Evidence

- Empirical probe run from a live vibe 3.2.1 shell command on Windows: `in_job=yes kill_on_close=true breakaway_ok=false`, spawn `breakaway=denied`, child pid alive in 4 later separate shell commands; env marker names seen: `VIBE_SESSION`, `VIBE_APP_SERVER_BIN`.
- Vibe 3.2.1 sources: `VIBE_SESSION_ENV = {"VIBE_SESSION": "1"}` injected into every host shell command; launcher exports `VIBE_APP_SERVER_BIN/CMD/CWD`; session_start sources are startup/resume/clear/fork (no compact); a background process's end starts a turn in the idle session; a session_start hook reply is read for `hook_specific_output.additional_context` and `system_message` only.
- `cargo fmt --all -- --check`, `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -- -D warnings`, `cargo test -p c3-core -p c3 -j 2` (1383 passed), `cargo test -p c3-cli --test compat_wave5 -- --test-threads=1` (19 passed), `--test hook_vibe` (3 passed).

## Questions

- **Q1.** Are the exact marker names complete for a vibe session, and is the no-`VIBE_`-prefix decision correct (config overrides must survive)?
- **Q2.** Is the hook output shape right for Vibe's session_start (`additional_context` only), and is the `C3_CHILD` `{}` guard correct?
- **Q3.** Is the waiting notice accurate about --detach survival and the missing automatic wake on Windows, and is omitting the R30 /compact hint correct?
- **Q4.** Any test or doc gap a merge would regret?

Answer by number. Keep it under 400 words.
