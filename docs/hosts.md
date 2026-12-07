# Coordinator hosts

Claude Code (`claude-code`), Antigravity (`antigravity`), Kimi Code (`kimi-code`), and Codex CLI (`codex`) can coordinate consultations, panels, and workers. A plain shell defaults to `unknown`.

## Host detection

`c3_core::host::coordinator_host_from` resolves the coordinator host in this order:

1. `C3_HOST`, when set to one of `claude-code`, `antigravity`, `kimi-code`, `codex`, or `unknown`.
2. Claude Code markers (`CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` non-empty, or `AI_AGENT` starting with `claude-code`) → `claude-code`.
3. Antigravity markers (`ANTIGRAVITY_AGENT` or `ANTIGRAVITY_CONVERSATION_ID` non-empty) → `antigravity`.
4. Kimi Code markers (`KIMI_CODE_SESSION_ID` or `KIMI_CODE_WORKSPACE_ID` non-empty) → `kimi-code`.
5. `CODEX_SESSION_ID` or `CODEX_TOOL_CALL_ID` non-empty → `codex`.
6. Otherwise → `unknown`.

Kimi documents the two `KIMI_CODE_*` markers on every Bash execution. They are session/workspace identity, unlike operator settings such as `KIMI_CODE_HOME`. If a host wrapper does not expose the documented markers, set `C3_HOST=kimi-code` explicitly; an empty marker never counts as a hint.

Every consultation ledger entry records `coordinator.host`, `host_by` (`markers` or `none`), and `source`.

## Environment scrubbing and child safety

Reviewer and worker children (`codex`, `agy`, `muse`, `claude`, `grok`, `kimi`, `c3 work`, and launcher probes) must never inherit the coordinator's session identity, messaging sockets, or language-server credentials:

- `HOST_MARKER_NAMES` removes exact Claude Code / Codex / `AI_AGENT` markers plus `KIMI_CODE_SESSION_ID` and `KIMI_CODE_WORKSPACE_ID`.
- `HOST_MARKER_PREFIXES` removes `CODEX_SANDBOX`, `CODEX_MANAGED_BY_`, `BROWSER_USE_ACCESS_`, `ZCODE_`, and `ANTIGRAVITY_` (so `ANTIGRAVITY_LS_ADDRESS`, `ANTIGRAVITY_CSRF_TOKEN`, `ANTIGRAVITY_AGENT`, `ANTIGRAVITY_CONVERSATION_ID`, etc. never leak into children).
- There is deliberately no `KIMI_` prefix scrub. `KIMI_API_KEY`, `KIMI_CODE_HOME`, `KIMI_PLUGIN_ROOT`, `KIMI_CODE_TRUST_WORKSPACE`, and `KIMI_VERSION` are **kept**, as are `AGY_ACCOUNT`, `CLAUDE_PLUGIN_ROOT`, and `CLAUDE_CODE_USE_BEDROCK`.
- Scrubbed variable **names** (never values) are recorded in the ledger's `child_env_scrubbed` field.
- Every child process launched by C3 gets `C3_CHILD=1`.

### Kimi reviewer isolation

C3 also uses `kimi -p` as a reviewer engine. A Kimi reviewer receives `C3_CHILD=1`, has the two coordinator markers removed, and runs only in a throwaway linked worktree. Its prompt requires read-only work, and C3 fails the run if that worktree changes. The reviewer prompt, rather than the coordinator plugin rule, governs the child session.

### `c3 mcp` inside a C3 child

An Antigravity reviewer can load C3 from a global plugin. A Codex reviewer can load a globally registered stdio MCP server even with plugins disabled. The Codex installation instructions below forward the child marker to that server. When `C3_CHILD` is active (`in_c3_child()`):

- `tools/list` exposes only the read-only inspection tools (`c3_providers`, `c3_status`, `c3_router_explain`, `c3_router_replay`, `c3_findings_list`, `c3_findings_stats`, `c3_scoreboard`, `c3_telemetry_status`, `c3_index_stats`, `c3_index_query`).
- `tools/call` on any other tool returns an MCP error: `refused inside a C3 child (C3_CHILD is set)`.

## Hook format (`c3 hook`)

- **Claude Code / default (`c3 hook`, `--host auto`, `--host claude-code`)**: invoked via `plugin/hooks/hooks.json` → `c3-hook.ps1` / `c3-hook.sh`. Prints plain-text lines to stdout (`codex-consult: ...`, `c3: ...`, `CI: ...`, plus R30 compaction rehydration when `--source compact`), capped at 400 characters per line. Kimi markers never change this default output mode.
- **Antigravity (`c3 hook --host antigravity`)**: invoked via `plugin/hooks.json`. It reads bounded stdin JSON, switches to `cwd` or `workspacePaths[0]`, computes the startup lines, appends the Antigravity waiting rule, and prints one `{"injectSteps":[{"systemMessage":{"systemMessage":"<lines joined by \\n>"}}]}` line.
- **Kimi Code (`c3 hook --host kimi-code`)**: declared inline in `plugin/.kimi-plugin/plugin.json`. It reads bounded stdin JSON, switches to the payload's `cwd`, computes the startup lines, appends the Kimi waiting rule, and prints one `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"<lines joined by \\n>"}}` line. Kimi hook input uses snake_case fields and supplies `cwd`, `session_id`, and `client_type`.
- **Codex CLI (`c3 hook --host codex`)** reads the native SessionStart event from stdin. It resolves the workspace from `cwd`, uses the event's `source` for compact recovery and emits one JSON line with `hookSpecificOutput.hookEventName = SessionStart` and the hook lines in `additionalContext`.

The Kimi manifest fields, root-relative `./` paths, inline MCP/hooks, hook event/command fields, and 20-second timeout follow Kimi's official [plugin](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/plugins.html) and [hook](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html) documentation. The integration test checks the emitted payload against that documented contract; installing the managed plugin remains a separate host-level check.

All three JSON hooks read at most 1 MiB, skip stdin when it is a TTY, treat empty input as `{}`, and return from an open pipe after a one-second timeout. They print `{}` immediately when `C3_CHILD` is set. Invalid input produces `c3: hook check failed - <reason>` in the same host-specific JSON shape. Hook failures still exit `0`.

## Waiting means and detach notices

- **Claude Code (`claude-code`, `unknown`)** uses `ScheduleWakeup` (`delaySeconds: 1800`) to keep the prompt cache warm, plus `Monitor` / `--wait` or `--status`. A detached launch prints the R30 `/compact` hint and the standard waiting notice.
- **Antigravity (`antigravity`)** runs `c3 consult` / `c3 work` directly (**without `--detach`**) as a background `run_command` with `NotificationTimeoutSeconds`. On Windows its kill-on-close Job object forbids breakaway and kills `--detach` children when the command returns; use `--detach` only with a chained `--wait`, on Unix, or through `c3_panel` MCP. The R30 `/compact` hint is omitted because Antigravity cannot run it.
- **Kimi Code (`kimi-code`)** starts reviews with `c3 consult --detach`, which returns the detach id and status command. Use `--status` for a one-off non-blocking check. For a completion signal, run bounded `c3 consult --task <task> --wait --id <id> --wait-timeout-sec <seconds>` as a background Bash task and rely on Kimi's automatic completion notification. Do not poll in a loop or schedule cache-warming timers. Kimi supports `/compact`, so the wave-boundary hint remains, but SessionStart has only `startup` and `resume` sources: after compaction, re-read the coordinator skill and resume from the recorded detach id/status command rather than expecting hook rehydration.
- **Codex CLI (`codex`)**. Run `c3 consult --detach` or `c3 work --detach`, keep the task and id, and run the printed `--wait` command. Collect the result from the shell session. Use `--status --id <id>` to reconnect.
  - On this Windows machine, Codex CLI 0.169.0 in a full-access shell reported `job breakaway = yes` with `C3_DEBUG=1`. A delayed fixture completed after the launching shell call returned. A second shell call observed a usable result and exit 0. This verifies survival in the tested profile. Windows also accepts the breakaway flag outside a Job. For another sandbox or job policy, test survival across two calls before depending on it.
  - The interactive CLI offers the operator `/compact`. C3 omits the agent-directed R30 hint on detach. A native SessionStart with source `compact` still restores coordinator context. [Codex CLI commands](https://developers.openai.com/codex/cli/slash-commands)

## Shared `plugin/` layout

The `plugin/` directory packages all four hosts from one tree with shared skills and templates:

```text
plugin/
├── .claude-plugin/plugin.json       # Claude Code plugin manifest
├── .codex-plugin/plugin.json        # Codex skills and explicit native hook config
├── hooks/
│   ├── codex.json                   # Codex CLI SessionStart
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

### Codex CLI

Verified with `codex-cli 0.169.0` on Windows. Use the root of the checkout as the marketplace. The marketplace entry selects `./plugin`. Codex installs the five skills from the same `plugin/skills/` tree used by the other hosts. The explicit hooks path in `plugin/.codex-plugin/plugin.json` selects `hooks/codex.json`. [Plugin packaging](https://developers.openai.com/plugins/build/plugins)

```powershell
codex plugin marketplace add 'C:/path/to/C3'
codex plugin add c3@c3
```

Open a new Codex session. In `/hooks`, review and trust the C3 SessionStart command to enable automatic execution. It runs `c3 hook --host codex` from PATH. The CLI's legacy turn-completion notification is separate. [Hook events and trust](https://developers.openai.com/codex/hooks)

Merge the stdio server entry from `plugin/templates/codex-config.toml` into `~/.codex/config.toml`. Preserve existing settings and add any environment names that MCP-launched reviews need, such as `AGY_ACCOUNT` or the roster's credential variable. The CLI filters inherited variables for MCP. Explicitly forwarding `C3_CHILD` is necessary for reviewer sessions to inherit the restriction. `C3_HOST` identifies the server's coordinator when launched outside a Codex shell tool.

```toml
[mcp_servers.c3]
command = "c3"
args = ["mcp"]
env_vars = ["C3_CHILD"]

[mcp_servers.c3.env]
C3_HOST = "codex"
```

Check registration with `codex mcp get c3`. In a fresh native app-server session, the coordinator exposed 20 C3 tools. Starting the same session with `C3_CHILD=1` and C3's reviewer flags exposed the ten inspection tools listed above. The bare command registration omitted the marker and exposed all 20 in the same control experiment.

Codex loads global `~/.codex/AGENTS.md` before the repository's `AGENTS.md`. More specific project instructions apply down to the working directory. We checked the assembled prompt with `codex debug prompt-input` both as a coordinator and with `-c features.plugins=false -c skills.include_instructions=false`. Both instruction files remained present. The reviewer flags remove the plugin and skill instructions. C3's reviewer prompt adds `REVIEWER_NOT_COORDINATOR`, and the repository's reviewer role is read-only. [Codex instruction discovery](https://developers.openai.com/codex/guides/agents-md)

A names-only Windows audit found `CODEX_SESSION_ID`, `CODEX_THREAD_ID` and `CODEX_TOOL_CALL_ID` in the standalone CLI. The desktop shell also supplied the app-tools pipe, browser executor/pipe/identity and workspace verification markers. C3 removes those names at the reviewer and worker boundary. `CODEX_HOME`, provider credentials and tool configuration paths retain their existing handling.
