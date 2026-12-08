# Handoff 01 - mcode: diff-review of feat/host-mcode

Date: 2026-12-08. Base: `01b9fb0f616851227b7d40c2334023ece2b7439d` (main, v0.2.14). Head: `50d1272c37aed70e4912197be50bdcd318384bef` (feat/host-mcode).

## Question

Is the change that adds MiniMax Code CLI (`mcode`) as C3's 10th coordinator host correct, complete and safe to merge - host detection, env scrub, hook output, detach/waiting behaviour, plugin wiring and tests?

## Delta since the last review

First review of this task (the host list had 9 entries: claude-code, antigravity, kimi-code, codex, qwen-code, muse, zcode, grok, vibe).

- `crates/c3-core/src/host.rs`: 13 exact marker names (`__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE`, `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT`, `__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE`, `__MAVIS_MCODE_TOOLS_CONFIG_DIR`, `__MAVIS_MCODE_TOOLS_REGION`, `__MAVIS_MCODE_TOOLS_EXTRA_HEADERS`, `__MAVIS_RUNTIME_MANAGED`, `MCODE_AUTH_PROVIDER`, `MCODE_AUTH_BROKER_ENDPOINT`, `MCODE_AUTH_BROKER_CAPABILITY_FILE`, `MCODE_CONFIG_DIR`, `MCODE_REGION`, `MCODE_EXTRA_HEADERS`); a `mcode` arm in the `C3_HOST` mapping; detection on `__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE` or `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT` (after vibe, before claude-code); no `MCODE_`/`MAVIS_` prefix scrub. Unit tests extended (detection order, markers_and_kept, `mcode_session_names_are_scrubbed_as_read_live`).
- `crates/c3/src/hook/mod.rs`: `HookHost::Mcode` (`c3 hook --host mcode`), `MCODE_WAITING_RULE` (350 chars) and a platform-split `MCODE_WAITING_NOTICE`, an arm in `waiting_notice`, `run_mcode` (plain text on stdout, cwd input, a `source` line, empty output inside a C3 child, always exit 0); asserts in `waiting_notice_varies_by_host`.
- `crates/c3/src/consult/detach.rs`: `mcode` joins the hosts that skip the R30 `/compact` hint.
- `plugin/.minimax-plugin/plugin.json` + `plugin/.minimax-plugin/c3.mcp.json` (stdio `c3 mcp`, deliberately no `env.C3_HOST`) and `plugin/hooks/mcode.json` (user/project `hooks.json` shape, `SessionStart`, `c3 hook --host mcode`, timeout 10). Shared `plugin/skills/*` referenced, not duplicated; `plugin/rules/` untouched.
- Tests: `crates/c3-cli/tests/hook_mcode.rs` (new, 3 tests) and two new `compat_wave5.rs` checks.
- Docs (`docs/hosts.md`, `CHANGELOG.md`) are deliberately NOT in this commit; they follow after this review.

## CURRENT invariants claimed

- A reviewer/worker child never inherits the coordinator's MiniMax Code session identity, but keeps `MINIMAX_API_KEY`, `MINIMAX_DATA_DIR`, `MAVIS_DATA_DIR`, `MAVIS_REGION`, `MAVIS_BUILD_ENV`, `MCODE_PROVIDER_API_KEY`, `MCODE_API_BASE_URL`, `MCODE_AUTH_BASE_URL`, `MCODE_CLIENT_ID`, `MCODE_SCOPE`; the ledger records names only.
- `__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE` or `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT` (non-empty) identifies an mcode coordinator; `C3_HOST=mcode` overrides.
- `mcode` injects the same `__MAVIS_MCODE_TOOLS_*` names into stdio MCP servers (measured), so `c3.mcp.json` needs no `env.C3_HOST`; a `mcode exec` child starts without any of them.
- On Windows (measured live from an mcode 0.8.5 shell): `c3 consult --detach` spawns with `job breakaway = yes`, the background child outlives the command and is read back with `--status`; mcode's own background tasks notify and resume the session.
- `c3 hook --host mcode` prints plain text (mcode's SessionStart hook adds stdout as context); inside `C3_CHILD=1` it prints nothing and exits 0.

## Changed files

8 files, +986/-11: crates/c3-core/src/host.rs; crates/c3/src/hook/mod.rs, crates/c3/src/consult/detach.rs; crates/c3-cli/tests/compat_wave5.rs, crates/c3-cli/tests/hook_mcode.rs (new); plugin/.minimax-plugin/{plugin.json,c3.mcp.json} (new); plugin/hooks/mcode.json (new).

## Open findings

From `c3 findings --task mcode-host-diff --list`: (none open) - first review of this task.

## Evidence

- Live mcode 0.8.5 on Windows: five `__MAVIS_MCODE_TOOLS_*` names in the tool shell and in a project `.mcp.json` stdio MCP child (plus `__MAVIS_RUNTIME_MANAGED`), none persisted in User/Machine env; a `mcode exec` run with every name removed works; `C3_DEBUG=1 c3 consult --detach` -> `job breakaway = yes`.
- Hook strings (`SessionStart`, `hook_event_name`, `matcher`, `commandWindows`, `PreCompact`) are absent from the installed CLI bundle, so live hook firing is NOT observable in this build; the shipped `plugin/hooks/mcode.json` follows the documented user/project `hooks.json` shape.
- `cargo fmt --all -- --check`, `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -- -D warnings`, `cargo test -p c3-core -p c3`, and `cargo test -p c3-cli --test hook_antigravity --test hook_vibe --test hook_zcode --test compat_wave5 --test mcp_integration --test hook_mcode` - all green.

## Questions

- **Q1.** Are the 13 exact marker names complete for an mcode session, and is the no-`MCODE_`/`MAVIS_`-prefix decision correct (operator config and keys must survive)?
- **Q2.** Is the plain-text hook output right for mcode's SessionStart, and is the empty-output `C3_CHILD` guard correct?
- **Q3.** Is the waiting notice accurate about `--detach` survival and the automatic wake, and is skipping the R30 `/compact` hint correct?
- **Q4.** Is omitting `env.C3_HOST` from `c3.mcp.json` right, and is the `plugin/hooks/mcode.json` shape the right way to ship hooks?
- **Q5.** Any test or doc gap a merge would regret?

Answer by number. Keep it under 400 words.
