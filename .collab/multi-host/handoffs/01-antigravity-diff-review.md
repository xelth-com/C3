# Diff Review: Antigravity as a Second Coordinator Host (`main..09ed0a4`)

- **Branch / Commit:** `feat/multi-host`, commit `09ed0a49` (`main..09ed0a4`, 27 files, +1261/-193)
- **Context:** C3 previously supported only Claude Code as coordinator host. This wave adds Antigravity as a second coordinator host (and removes the unused OpenCode setup from this repo).
- **Local checks already run:** `cargo fmt --all -- --check`, `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -- -D warnings`, `cargo test --workspace -j 2`, `cargo test -p c3-cli -j 2 -- --test-threads=1` all passed before commit (`agy` quota tests added after `c3-cli` sequential run, then full `cargo test --workspace -j 2` passed).

## What Changed
1. **Host detection & env scrub (`crates/c3-core/src/host.rs`):**
   - `coordinator_host_from`: `C3_HOST` (validates `claude-code|antigravity|codex|unknown`) -> Claude Code markers -> `ANTIGRAVITY_AGENT`/`ANTIGRAVITY_CONVERSATION_ID` -> `CODEX_SESSION_ID` -> `unknown`.
   - `HOST_MARKER_PREFIXES`: added `"ANTIGRAVITY_"` (while keeping `AGY_*` like `AGY_ACCOUNT`).
2. **Antigravity hook (`crates/c3/src/cli/hook.rs`, `crates/c3/src/hook/mod.rs`):**
   - Added `--host <auto|claude-code|antigravity>`. Default/`claude-code` keeps byte-identical stdout.
   - `antigravity`: prints `{}` immediately when `in_c3_child()`; reads up to 1 MiB from stdin (skips if TTY, `{}` if empty); `set_current_dir` to `cwd` else `workspacePaths[0]`; runs startup lines + appends `ANTIGRAVITY_WAITING_RULE`; emits one JSON `injectSteps` line (or error in same shape), always exit 0.
3. **Host-specific detach notices (`hook/mod.rs`, `consult/detach.rs`, `work/detach.rs`):**
   - `waiting_notice(host)` selects Antigravity background `run_command` notice vs Claude `ScheduleWakeup`.
   - `consult/detach.rs` skips R30 `/compact` hint when `host == "antigravity"`.
4. **Child-safe MCP (`crates/c3/src/mcp/mod.rs`):**
   - When `in_c3_child()` is true, `tools/list` exposes only 10 read-only tools and `tools/call` refuses all other tools with `"refused inside a C3 child (C3_CHILD is set)"`.
5. **Live `agy usage` quota source (`crates/c3/src/budget/mod.rs`, `tests.rs`):**
   - Runs `agy usage` inside `bounded::within(30s)` + `bounded::run_registered` with `scrub_host_markers`, caches 5 min under `.cache-agy-<plan>.json`.
   - Groups entries via `budget_key` (`agy-gemini` / `agy-claude-gpt`), parses 4-column TSV (`Five Hour Limit Remaining`, `Weekly Limit Remaining`), handles `1970-01-01T00:00:00Z` as unstarted (`0%` used, no `"until Jan 1"` in `providers_quota_cell`).
6. **Dual-host `plugin/` + docs (`plugin/.antigravity-plugin/`, `plugin/hooks.json`, `plugin/mcp_config.json`, `plugin/rules/AGENTS.md`, `plugin/skills/*`, `AGENTS.md`, `docs/hosts.md`).**

## Invariants to Verify & Attack
1. **No host leakage:** No reviewer/worker child inherits `ANTIGRAVITY_*`, while `AGY_ACCOUNT` survives.
2. **Hook safety:** `c3 hook --host antigravity` never hangs on empty/TTY/oversized stdin, never fails non-zero, and never leaks coordinator lines into a `C3_CHILD`. Default `c3 hook` output is unchanged.
3. **MCP child safety:** Because `agy` reviewers load global Antigravity plugins (including C3's MCP), `c3 mcp` inside `C3_CHILD` cannot mutate findings, finish/fail tasks, or launch consultations.
4. **Quota probe safety:** `agy_get()` is strictly bounded with tree kill (`bounded::within`), ignores malformed/past windows, and never panics or misformats epoch-0 unstarted windows.
5. **Dual-host plugin & Windows paths:** Any bug in `hooks.json`, `mcp_config.json`, `plugin/rules/AGENTS.md`, or edge cases in `extract_antigravity_cwd` / `read_stdin_capped` / `parse_agy` / `budget_key`.

Please inspect the diff (`main..09ed0a4`) and `.patch`, verify every claim against the actual code, and report any bugs, edge cases, or missing guards.
