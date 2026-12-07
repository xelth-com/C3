# Coordinator Hosts (`claude-code`, `antigravity`, and `kimi-code`)

C3 supports coordinating consultations, panels, and `c3 work` runs from **Claude Code** (`claude-code`), **Antigravity** (`antigravity`), and **Kimi Code** (`kimi-code`), as well as Codex CLI (`codex`) or a plain shell (`unknown`).

## Host detection

`c3_core::host::coordinator_host_from` resolves the coordinator host in this order:

1. `C3_HOST`, when set to one of `claude-code`, `antigravity`, `kimi-code`, `codex`, or `unknown`.
2. Claude Code markers (`CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` non-empty, or `AI_AGENT` starting with `claude-code`) → `claude-code`.
3. Antigravity markers (`ANTIGRAVITY_AGENT` or `ANTIGRAVITY_CONVERSATION_ID` non-empty) → `antigravity`.
4. Kimi Code markers (`KIMI_CODE_SESSION_ID` or `KIMI_CODE_WORKSPACE_ID` non-empty) → `kimi-code`.
5. `CODEX_SESSION_ID` non-empty → `codex`.
6. Otherwise → `unknown`.

Kimi documents the two `KIMI_CODE_*` markers on every Bash execution. They are session/workspace identity, unlike operator settings such as `KIMI_CODE_HOME`. If a host wrapper does not expose the documented markers, set `C3_HOST=kimi-code` explicitly; an empty marker never counts as a hint.

Every consultation ledger entry records `coordinator.host`, `host_by` (`markers` or `none`), and `source`.

## Environment scrubbing and child safety

Reviewer and worker children (`codex`, `agy`, `muse`, `claude`, `grok`, `kimi`, `c3 work`, and launcher probes) must never inherit the coordinator's session identity, messaging sockets, or language-server credentials:

- `HOST_MARKER_NAMES` removes exact Claude Code / Codex / `AI_AGENT` markers plus `KIMI_CODE_SESSION_ID` and `KIMI_CODE_WORKSPACE_ID`.
- `HOST_MARKER_PREFIXES` removes `CODEX_SANDBOX`, `ZCODE_`, and `ANTIGRAVITY_` (so `ANTIGRAVITY_LS_ADDRESS`, `ANTIGRAVITY_CSRF_TOKEN`, `ANTIGRAVITY_AGENT`, `ANTIGRAVITY_CONVERSATION_ID`, etc. never leak into children).
- There is deliberately no `KIMI_` prefix scrub. `KIMI_API_KEY`, `KIMI_CODE_HOME`, `KIMI_PLUGIN_ROOT`, `KIMI_CODE_TRUST_WORKSPACE`, and `KIMI_VERSION` are **kept**, as are `AGY_ACCOUNT`, `CLAUDE_PLUGIN_ROOT`, and `CLAUDE_CODE_USE_BEDROCK`.
- Scrubbed variable **names** (never values) are recorded in the ledger's `child_env_scrubbed` field.
- Every child process launched by C3 gets `C3_CHILD=1`.

### Kimi reviewer isolation

C3 also uses `kimi -p` as a reviewer engine. A Kimi reviewer receives `C3_CHILD=1`, has the two coordinator markers removed, and runs only in a throwaway linked worktree. Its prompt requires read-only work, and C3 fails the run if that worktree changes. The reviewer prompt, rather than the coordinator plugin rule, governs the child session.

### `c3 mcp` inside a C3 child

A reviewer CLI can load the user's global plugins, including C3's own MCP server (`c3 mcp`). When `C3_CHILD` is active (`in_c3_child()`):

- `tools/list` exposes only the read-only inspection tools (`c3_providers`, `c3_status`, `c3_router_explain`, `c3_router_replay`, `c3_findings_list`, `c3_findings_stats`, `c3_scoreboard`, `c3_telemetry_status`, `c3_index_stats`, `c3_index_query`).
- `tools/call` on any other tool returns an MCP error: `refused inside a C3 child (C3_CHILD is set)`.

## Hook format (`c3 hook`)

- **Claude Code / default (`c3 hook`, `--host auto`, `--host claude-code`)**: invoked via `plugin/hooks/hooks.json` → `c3-hook.ps1` / `c3-hook.sh`. Prints plain-text lines to stdout (`codex-consult: ...`, `c3: ...`, `CI: ...`, plus R30 compaction rehydration when `--source compact`), capped at 400 characters per line. Kimi markers never change this default output mode.
- **Antigravity (`c3 hook --host antigravity`)**: invoked via `plugin/hooks.json`. It reads bounded stdin JSON, switches to `cwd` or `workspacePaths[0]`, computes the startup lines, appends the Antigravity waiting rule, and prints one `{"injectSteps":[{"systemMessage":{"systemMessage":"<lines joined by \\n>"}}]}` line.
- **Kimi Code (`c3 hook --host kimi-code`)**: declared inline in `plugin/.kimi-plugin/plugin.json`. It reads bounded stdin JSON, switches to the payload's `cwd`, computes the startup lines, appends the Kimi waiting rule, and prints one `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"<lines joined by \\n>"}}` line. Kimi hook input uses snake_case fields and supplies `cwd`, `session_id`, and `client_type`.

The manifest fields, root-relative `./` paths, inline MCP/hooks, hook event/command fields, and 20-second timeout follow Kimi's official [plugin](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/plugins.html) and [hook](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html) documentation. The integration test checks the emitted payload against that documented contract; installing the managed plugin remains a separate host-level check.

Both JSON hosts read at most 1 MiB, skip stdin when it is a TTY, treat empty input as `{}`, and return from an open pipe after a bounded timeout. They print `{}` immediately when `C3_CHILD` is set. Invalid input produces `c3: hook check failed - <reason>` in the same host-specific JSON shape. Hook failures still exit `0`.

## Waiting means and detach notices

- **Claude Code (`claude-code`, `codex`, `unknown`)** uses `ScheduleWakeup` (`delaySeconds: 1800`) to keep the prompt cache warm, plus `Monitor` / `--wait` or `--status`. A detached launch prints the R30 `/compact` hint and the standard waiting notice.
- **Antigravity (`antigravity`)** runs `c3 consult` / `c3 work` directly (**without `--detach`**) as a background `run_command` with `NotificationTimeoutSeconds`. On Windows its kill-on-close Job object forbids breakaway and kills `--detach` children when the command returns; use `--detach` only with a chained `--wait`, on Unix, or through `c3_panel` MCP. The R30 `/compact` hint is omitted because Antigravity cannot run it.
- **Kimi Code (`kimi-code`)** starts reviews with `c3 consult --detach`, which returns the detach id and status command. Use `--status` for a one-off non-blocking check. For a completion signal, run bounded `c3 consult --task <task> --wait --id <id> --wait-timeout-sec <seconds>` as a background Bash task and rely on Kimi's automatic completion notification. Do not poll in a loop or schedule cache-warming timers. Kimi supports `/compact`, so the wave-boundary hint remains, but SessionStart has only `startup` and `resume` sources: after compaction, re-read the coordinator skill and resume from the recorded detach id/status command rather than expecting hook rehydration.

## Three-host `plugin/` layout

The `plugin/` directory packages all three hosts from one tree with shared skills and templates:

```text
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
├── .kimi-plugin/
│   ├── plugin.json                  # Kimi skills, MCP, SessionStart hook, system prompt
│   └── KIMI.md                      # Kimi coordinator and waiting rules
├── skills/                          # Shared host-neutral skills
└── templates/                       # Shared brief and role templates
```

Kimi's manifest declares `mcpServers` and `hooks` inline; it does not consume Antigravity's `mcp_config.json` or `hooks.json`.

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

### Kimi Code

At the Kimi Code prompt, install the `plugin/` directory and then reload or start a new session:

```text
/plugins install <path to C3 checkout>/plugin
/reload
```

Kimi copies local installations to `$KIMI_CODE_HOME/plugins/managed/c3/` and runs that managed copy. Reinstall after changing the source plugin. Installation is per-user and applies to all projects. The manifest loads the shared skills and `.kimi-plugin/KIMI.md`, starts `c3 mcp`, and registers `c3 hook --host kimi-code` for SessionStart.
