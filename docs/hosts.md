# Coordinator Hosts (`claude-code` and `antigravity`)

C3 supports coordinating consultations, panels, and `c3 work` runs from multiple host applications — **Claude Code** (`claude-code`) and **Antigravity** (`antigravity`), as well as Codex CLI (`codex`) or a plain shell (`unknown`).

## Host detection

`c3_core::host::coordinator_host_from` resolves the coordinator host in this order:

1. `C3_HOST` environment variable, when set to one of `claude-code`, `antigravity`, `codex`, or `unknown`.
2. Claude Code markers (`CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` non-empty, or `AI_AGENT` starting with `claude-code`) → `claude-code`.
3. Antigravity markers (`ANTIGRAVITY_AGENT` or `ANTIGRAVITY_CONVERSATION_ID` non-empty) → `antigravity`.
4. `CODEX_SESSION_ID` non-empty → `codex`.
5. Otherwise → `unknown`.

Every consultation ledger entry records `coordinator.host`, `host_by` (`markers` or `none`), and `source`.

## Environment scrubbing and child safety

Reviewer and worker children (`codex`, `agy`, `muse`, `claude`, `grok`, `kimi`, `c3 work`, and launcher probes) must never inherit the coordinator's session identity, messaging sockets, or language-server credentials:

- `HOST_MARKER_NAMES` removes exact Claude Code / Codex / `AI_AGENT` marker variables.
- `HOST_MARKER_PREFIXES` removes `CODEX_SANDBOX`, `ZCODE_`, and `ANTIGRAVITY_` (so `ANTIGRAVITY_LS_ADDRESS`, `ANTIGRAVITY_CSRF_TOKEN`, `ANTIGRAVITY_AGENT`, `ANTIGRAVITY_CONVERSATION_ID`, etc. never leak into children).
- Operator settings and account selectors such as `AGY_ACCOUNT`, `CLAUDE_PLUGIN_ROOT`, and `CLAUDE_CODE_USE_BEDROCK` are **kept**.
- Scrubbed variable **names** (never values) are recorded in the ledger's `child_env_scrubbed` field.
- Every child process launched by C3 gets `C3_CHILD=1`.

### `c3 mcp` inside a C3 child

An `agy` CLI reviewer loads the user's global Antigravity plugins, including C3's own MCP server (`c3 mcp`). When `C3_CHILD` is active (`in_c3_child()`):

- `tools/list` exposes only the read-only inspection tools (`c3_providers`, `c3_status`, `c3_router_explain`, `c3_router_replay`, `c3_findings_list`, `c3_findings_stats`, `c3_scoreboard`, `c3_telemetry_status`, `c3_index_stats`, `c3_index_query`).
- `tools/call` on any other tool returns an MCP error: `refused inside a C3 child (C3_CHILD is set)`.

## Hook format (`c3 hook`)

- **Claude Code / default (`c3 hook`, `--host auto`, `--host claude-code`)**:
  Invoked via `plugin/hooks/hooks.json` → `c3-hook.ps1` / `c3-hook.sh`. Prints plain-text lines to stdout (`codex-consult: ...`, `c3: ...`, `CI: ...`, plus R30 compaction re-hydration when `--source compact`), capped at 400 characters per line.
- **Antigravity (`c3 hook --host antigravity`)**:
  Invoked via `plugin/hooks.json`. Because Antigravity starts the hook with `cwd` set to the plugin directory, `c3 hook --host antigravity`:
  1. Prints `{}` and exits `0` immediately when `in_c3_child()` is true.
  2. Reads stdin JSON (up to 1 MiB, skipping if stdin is a TTY, treating empty stdin as `{}`).
  3. Extracts `cwd`, else `workspacePaths[0]`, else keeps the current directory, and `set_current_dir`s there before resolving the repo root and `.collab`.
  4. Computes the startup hook lines and appends the Antigravity waiting rule.
  5. Prints a single JSON line: `{"injectSteps":[{"systemMessage":{"systemMessage":"<lines joined by \\n>"}}]}` (or `c3: hook check failed - <reason>` in the same shape on error), always exiting `0`.

## Waiting means and detach notices

- **Claude Code (`claude-code`, `codex`, `unknown`)**:
  - Uses `ScheduleWakeup` (`delaySeconds: 1800`) to keep prompt cache warm while background work runs, plus `Monitor` / `--wait` or `--status`.
  - `c3 consult --detach` prints the R30 `compact now (wave boundary): /compact ...` hint and `WAITING_NOTICE` to stderr; `c3 work --detach` prints `WAITING_NOTICE` to stderr.
- **Antigravity (`antigravity`)**:
  - Uses Antigravity's native background command notification: run `c3 consult` / `c3 work` directly (**without `--detach`**) as a background `run_command` with `NotificationTimeoutSeconds`, then end the turn and wait for wake-up; do not poll in a loop or set cache-warming timers.
  - On Windows, Antigravity's `run_command` executes inside a kill-on-close Job object that forbids breakaway (`JobBreakaway::Denied`), so a `--detach` background child started in one `run_command` is terminated as soon as that `run_command` exits. Only use `--detach` when chained with `--wait` in the same `run_command`, on Unix, or via `c3_panel` MCP.
  - `c3 consult --detach` omits the R30 `/compact` line (the agent cannot run `/compact`) and prints the Antigravity `waiting_notice` to stderr.

## Dual-host `plugin/` layout

The `plugin/` directory packages both hosts from one tree with shared skills and templates:

```
plugin/
├── .claude-plugin/plugin.json       # Claude Code plugin manifest
├── hooks/
│   ├── hooks.json                   # Claude Code SessionStart hook config
│   ├── c3-hook.ps1                  # Windows wrapper calling `c3 hook`
│   └── c3-hook.sh                   # POSIX wrapper calling `c3 hook`
├── .antigravity-plugin/plugin.json  # Antigravity plugin manifest
├── hooks.json                       # Antigravity SessionStart (`c3 hook --host antigravity`)
├── mcp_config.json                  # Antigravity MCP server (`c3 mcp`)
├── rules/AGENTS.md                  # Antigravity host waiting & workflow rule
├── skills/                          # Shared host-neutral skills (consult, coordinate, setup-providers, c3-scout, c3-fetch)
└── templates/                       # Shared brief and role templates
```

## Installing for each host

Ensure the `c3` binary is built and on `PATH` (e.g. `cargo install --path crates/c3-cli --force`).

### Claude Code

From a Claude Code session or terminal:

```text
claude plugin marketplace add <path to C3 checkout>
claude plugin install c3@c3
```

### Antigravity

Register the `plugin/` subdirectory of your C3 checkout in `~/.gemini/config/plugins.json` (on macOS/Linux use `~/C3`; on Windows use a forward-slash absolute path such as `C:/Users/<user>/C3`, since `~/` is not expanded on Windows):

```json
{
  "entries": [
    {
      "path": "C:/Users/<user>/C3",
      "include_only": ["plugin"]
    }
  ]
}
```
