# Coordinator hosts

Claude Code (`claude-code`), Antigravity (`antigravity`), Kimi Code (`kimi-code`), Codex CLI (`codex`), Qwen Code (`qwen-code`), and Muse Code (`muse`) can coordinate consultations, panels, and `c3 work` runs. A plain shell defaults to `unknown`.

## Host detection

`c3_core::host::coordinator_host_from` resolves the coordinator host in this order:

1. `C3_HOST`, when set to one of `claude-code`, `antigravity`, `kimi-code`, `codex`, `qwen-code`, `muse`, or `unknown`.
2. Claude Code markers (`CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` non-empty, or `AI_AGENT` starting with `claude-code`) → `claude-code`.
3. Antigravity markers (`ANTIGRAVITY_AGENT` or `ANTIGRAVITY_CONVERSATION_ID` non-empty) → `antigravity`.
4. Kimi Code markers (`KIMI_CODE_SESSION_ID` or `KIMI_CODE_WORKSPACE_ID` non-empty) → `kimi-code`.
5. `CODEX_SESSION_ID` or `CODEX_TOOL_CALL_ID` non-empty → `codex`.
6. Qwen Code markers (`QWEN_CODE_SESSION_ID` or `QWEN_CODE` non-empty) → `qwen-code`.
7. `MUSE_SESSION_ID` non-empty → `muse`.
8. Otherwise → `unknown`.

Kimi documents the two `KIMI_CODE_*` markers on every Bash execution. They are session/workspace identity, unlike operator settings such as `KIMI_CODE_HOME`. If a host wrapper does not expose the documented markers, set `C3_HOST=kimi-code` explicitly; an empty marker never counts as a hint.

Kimi documents the two `KIMI_CODE_*` markers on every Bash execution. They are session/workspace identity, unlike operator settings such as `KIMI_CODE_HOME`. If a host wrapper does not expose the documented markers, set `C3_HOST=kimi-code` explicitly; an empty marker never counts as a hint.

Every consultation ledger entry records `coordinator.host`, `host_by` (`markers` or `none`), and `source`.

## Environment scrubbing and child safety

Reviewer and worker children (`codex`, `agy`, `muse`, `claude`, `grok`, `kimi`, `c3 work`, and launcher probes) must never inherit the coordinator's session identity, messaging sockets, or language-server credentials:

- `HOST_MARKER_NAMES` removes exact Claude Code / Codex / `AI_AGENT` markers plus `KIMI_CODE_SESSION_ID`, `KIMI_CODE_WORKSPACE_ID`, the bare `QWEN_CODE` flag, and the Muse session identity names `MUSE_SESSION_ID`, `MUSE_THREAD_ID`, and `MUSE_TOOL_USE_ID` (audited live in a Muse session on Windows; names only, never values).
- `HOST_MARKER_PREFIXES` removes `CODEX_SANDBOX`, `CODEX_MANAGED_BY_`, `BROWSER_USE_ACCESS_`, `ZCODE_`, `ANTIGRAVITY_`, and `QWEN_CODE_` (so `ANTIGRAVITY_LS_ADDRESS`, `ANTIGRAVITY_CSRF_TOKEN`, `ANTIGRAVITY_AGENT`, `ANTIGRAVITY_CONVERSATION_ID`, `QWEN_CODE_SESSION_ID`, `QWEN_CODE_AGENT_ID`, `QWEN_CODE_PROMPT_ID`, `QWEN_CODE_LAUNCHER_PID`, `QWEN_CODE_PROJECT_DIR`, `QWEN_CODE_MODEL_IDENTITY`, managed-npm pins, etc. never leak into children).
- There is deliberately no `KIMI_` or `MUSE_` prefix scrub. `KIMI_API_KEY`, `KIMI_CODE_HOME`, `KIMI_PLUGIN_ROOT`, `KIMI_CODE_TRUST_WORKSPACE`, `KIMI_VERSION`, `MUSE_RELEASE_INFO`, `META_API_KEY` / `MODEL_API_KEY`, and `~/.config/muse/auth.json` are **kept**, as are `AGY_ACCOUNT`, `CLAUDE_PLUGIN_ROOT`, `CLAUDE_CODE_USE_BEDROCK`, and API keys (`ALIBABA_API_KEY`, `ZAI_API_KEY`, …).
- Scrubbed variable **names** (never values) are recorded in the ledger's `child_env_scrubbed` field.
- Every child process launched by C3 gets `C3_CHILD=1`.

### Kimi reviewer isolation

C3 also uses `kimi -p` as a reviewer engine. A Kimi reviewer receives `C3_CHILD=1`, has the two coordinator markers removed, and runs only in a throwaway linked worktree. Its prompt requires read-only work, and C3 fails the run if that worktree changes. The reviewer prompt, rather than the coordinator plugin rule, governs the child session.

### `c3 mcp` inside a C3 child

An Antigravity reviewer can load C3 from a global plugin. A Codex reviewer can load a globally registered stdio MCP server even with plugins disabled (the Codex installation instructions below forward `C3_CHILD` to that server). Likewise, a Qwen Code child session would load the user's `c3` extension. The guard is host-agnostic — when `C3_CHILD` is active (`in_c3_child()`):

- `tools/list` exposes only the read-only inspection tools (`c3_providers`, `c3_status`, `c3_router_explain`, `c3_router_replay`, `c3_findings_list`, `c3_findings_stats`, `c3_scoreboard`, `c3_telemetry_status`, `c3_index_stats`, `c3_index_query`).
- `tools/call` on any other tool returns an MCP error: `refused inside a C3 child (C3_CHILD is set)`.

## Hook format (`c3 hook`)

- **Claude Code / default (`c3 hook`, `--host auto`, `--host claude-code`)**: invoked via `plugin/hooks/hooks.json` → `c3-hook.ps1` / `c3-hook.sh`. Prints plain-text lines to stdout (`codex-consult: ...`, `c3: ...`, `CI: ...`, plus R30 compaction rehydration when `--source compact`), capped at 400 characters per line. Kimi markers never change this default output mode.
- **Antigravity (`c3 hook --host antigravity`)**: invoked via `plugin/hooks.json`. It reads bounded stdin JSON, switches to `cwd` or `workspacePaths[0]`, computes the startup lines, appends the Antigravity waiting rule, and prints one `{"injectSteps":[{"systemMessage":{"systemMessage":"<lines joined by \\n>"}}]}` line.
- **Kimi Code (`c3 hook --host kimi-code`)**: declared inline in `plugin/.kimi-plugin/plugin.json`. It reads bounded stdin JSON, switches to the payload's `cwd`, computes the startup lines, appends the Kimi waiting rule, and prints one `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"<lines joined by \\n>"}}` line. Kimi hook input uses snake_case fields and supplies `cwd`, `session_id`, and `client_type`.
- **Codex CLI (`c3 hook --host codex`)** reads the native SessionStart event from stdin. It resolves the workspace from `cwd`, uses the event's `source` for compact recovery and emits one JSON line with `hookSpecificOutput.hookEventName = SessionStart` and the hook lines in `additionalContext`.
- **Qwen Code (`c3 hook --host qwen-code`)**: invoked via `plugin/hooks/qwen.json` (declared in `plugin/qwen-extension.json`; SessionStart stdout is injected as context). Inside `C3_CHILD`, it prints nothing and exits `0`. Otherwise it reads bounded stdin JSON (`session_id`, `cwd`, `hook_event_name`, `source`, `model`, `permission_mode`), enters `cwd`, computes the hook lines for `source` (`startup`/`resume`/`compact` — Qwen Code fires `SessionStart` with `source: "compact"` after `/compress`, so the R30 re-hydration line applies) using the `c3:coordinate` skill name, appends the Qwen waiting rule, and prints plain lines.

The Kimi manifest fields, root-relative `./` paths, inline MCP/hooks, hook event/command fields, and 20-second timeout follow Kimi's official [plugin](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/plugins.html) and [hook](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html) documentation. The integration test checks the emitted payload against that documented contract; installing the managed plugin remains a separate host-level check.

The JSON-reading hooks (`antigravity`, `kimi-code`, `codex`, `qwen-code`) read at most 1 MiB, skip stdin when it is a TTY, treat empty input as `{}`, and return from an open pipe after a one-second timeout. Inside `C3_CHILD`, the three JSON-output hooks (`antigravity`, `kimi-code`, `codex`) print `{}` immediately while `qwen-code` prints nothing. Invalid input produces `c3: hook check failed - <reason>` in the host's output shape (plus the waiting rule in `qwen-code`). Hook failures still exit `0`.

## Waiting means and detach notices

- **Claude Code (`claude-code`, `unknown`)** uses `ScheduleWakeup` (`delaySeconds: 1800`) to keep the prompt cache warm, plus `Monitor` / `--wait` or `--status`. A detached launch prints the R30 `/compact` hint and the standard waiting notice.
- **Antigravity (`antigravity`)** runs `c3 consult` / `c3 work` directly (**without `--detach`**) as a background `run_command` with `NotificationTimeoutSeconds`. On Windows its kill-on-close Job object forbids breakaway (`JobBreakaway::Denied`) and kills `--detach` children when the command returns; use `--detach` only with a chained `--wait`, on Unix, or through `c3_panel` MCP. The R30 `/compact` hint is omitted because Antigravity cannot run it.
- **Kimi Code (`kimi-code`)** starts reviews with `c3 consult --detach`, which returns the detach id and status command. Use `--status` for a one-off non-blocking check. For a completion signal, run bounded `c3 consult --task <task> --wait --id <id> --wait-timeout-sec <seconds>` as a background Bash task and rely on Kimi's automatic completion notification. Do not poll in a loop or schedule cache-warming timers. Kimi supports `/compact`, so the wave-boundary hint remains, but SessionStart has only `startup` and `resume` sources: after compaction, re-read the coordinator skill and resume from the recorded detach id/status command rather than expecting hook rehydration.
- **Codex CLI (`codex`)**. Run `c3 consult --detach` or `c3 work --detach`, keep the task and id, and run the printed `--wait` command. Collect the result from the shell session. Use `--status --id <id>` to reconnect.
  - On this Windows machine, Codex CLI 0.169.0 in a full-access shell reported `job breakaway = yes` with `C3_DEBUG=1`. A delayed fixture completed after the launching shell call returned. A second shell call observed a usable result and exit 0. This verifies survival in the tested profile. Windows also accepts the breakaway flag outside a Job. For another sandbox or job policy, test survival across two calls before depending on it.
  - The interactive CLI offers the operator `/compact`. C3 omits the agent-directed R30 hint on detach. A native SessionStart with source `compact` still restores coordinator context. [Codex CLI commands](https://developers.openai.com/codex/cli/slash-commands)
- **Qwen Code (`qwen-code`)**:
  - Uses Qwen Code's background-task notification: run `c3 consult` / `c3 work` as a background task (`run_shell_command` with `is_background: true`, without `--detach`); a `<task-notification>` wakes the coordinator when it exits. Before ending the turn, arm a fallback `loop_wakeup` (the `/loop` skill; `delaySeconds` 1800, a prompt naming what to check) for the run that never reports; at the wake do one small read (`--status`) and re-arm only while work is still running. Do not poll in a tight loop.
  - A `--detach` background child **survives** the shell command's exit: on Windows the spawn's `CREATE_BREAKAWAY_FROM_JOB` succeeds (`job breakaway = yes`, verified live — the detached run kept running across later shell commands); on Unix the background runs in its own process group (`process_group(0)`, the counterpart of `CREATE_NEW_PROCESS_GROUP`). But a detached run is not a host background task, so no `<task-notification>` reports its exit: the wake means for `--detach` is the `loop_wakeup` reading `c3 consult --task <t> --status --id <id8>`. The detach notice names the platform's own survival evidence.
  - `c3 consult --detach` prints the R30 wave-boundary hint with `/compress` (Qwen Code's compaction command; it takes the same keep-instructions, and Qwen Code fires `SessionStart` with `source: "compact"` afterwards, so the hook's re-hydration line applies) and the Qwen `waiting_notice` to stderr.
- **Muse (`muse`)** has no SessionStart/lifecycle hook command, so there is no `c3 hook --host muse` mode; the coordinator rules reach Muse through `AGENTS.md` and the installed C3 skills (below). Prefer running `c3 consult` / `c3 work` **without `--detach`** as a background shell command: Muse delivers its completion to the session automatically, then end the turn. A `--detach` run is not delivered automatically — track it with `c3 consult --task <task> --wait --id <id>` in a background shell command or check `--status`. On Windows, a Muse shell runs inside a Job object that forbids breakaway (`job breakaway = denied`, verified live): a `--detach` background survives the shell command that starts it (also verified live), but stays in that Job and ends when the Job closes (for example when the Muse session ends); the bridge prints a visible note whenever breakaway is denied. `c3 consult --detach` omits the R30 `/compact` line (Muse has no `/compact` command) and prints the Muse `waiting_notice` to stderr; do not poll or set cache-warming timers.

## Shared `plugin/` layout

The `plugin/` directory packages the bundled hosts from one tree with shared skills and templates (Muse installs the shared skills directly, without a manifest in this tree):

```text
plugin/
├── .claude-plugin/plugin.json       # Claude Code plugin manifest
├── .codex-plugin/plugin.json        # Codex skills and explicit native hook config
├── hooks/
│   ├── codex.json                   # Codex CLI SessionStart
│   ├── hooks.json                   # Claude Code SessionStart hook config
│   ├── qwen.json                    # Qwen Code SessionStart (`c3 hook --host qwen-code`)
│   ├── c3-hook.ps1                  # Windows wrapper calling `c3 hook`
│   └── c3-hook.sh                   # POSIX wrapper calling `c3 hook`
├── .antigravity-plugin/plugin.json  # Antigravity plugin manifest
├── hooks.json                       # Antigravity SessionStart (`c3 hook --host antigravity`)
├── mcp_config.json                  # Antigravity MCP server (`c3 mcp`)
├── rules/AGENTS.md                  # Antigravity host waiting & workflow rule
├── .kimi-plugin/
│   ├── plugin.json                  # Kimi skills, MCP, SessionStart hook, system prompt
│   └── KIMI.md                      # Kimi coordinator and waiting rules
├── qwen-extension.json              # Qwen Code extension manifest (skills/, c3 MCP, QWEN.md, hooks/qwen.json)
├── QWEN.md                          # Qwen Code host waiting & workflow rule (extension context file)
├── skills/                          # Shared host-neutral skills (consult, coordinate, setup-providers, c3-scout, c3-fetch)
└── templates/                       # Shared brief and role templates
```

Kimi's manifest declares `mcpServers` and `hooks` inline; it does not consume Antigravity's `mcp_config.json` or `hooks.json`. Qwen Code discovers the shared `skills/` directories as `c3:consult`, `c3:coordinate`, `c3:setup-providers`, `c3:c3-scout`, and `c3:c3-fetch`, reads `QWEN.md` as extension context, starts the `c3` MCP server from `qwen-extension.json`, and loads `hooks/qwen.json` (an explicit `hooks` path takes precedence over default `hooks/hooks.json` discovery).

## Installing for each host

Ensure the `c3` binary is built and on `PATH` (e.g. `cargo install --path crates/c3-cli --force`).

### Claude Code

From a Claude Code session or terminal:

```text
claude plugin marketplace add <path to C3 checkout>
claude plugin install c3@c3
```

### Muse

Muse discovers coordinator instructions from `AGENTS.md` in the workspace (this repository's root `AGENTS.md` already carries the C3 coordinator rules) and loads skills and MCP servers from its own user configuration under `~/.config/muse/`. Wire C3 natively without duplicating `plugin/skills/` or `plugin/templates/`:

1. Install each shared C3 skill once (user scope): `muse skills install <C3 checkout>\plugin\skills\coordinate --scope user` — and likewise for `consult`, `setup-providers`, `c3-scout` and `c3-fetch`.
2. Register the MCP server (stdio): `muse mcp add c3 --user -- c3 mcp` (equivalently an `mcpServers.c3` entry in Muse settings). No hook configuration exists or is needed: Muse has no SessionStart hook.
3. Reviewer isolation: C3 also drives `muse` as a reviewer/worker engine (`crates/c3/src/engines/muse.rs`). Every such child is launched through the shared subprocess launcher with the Muse session markers scrubbed and `C3_CHILD=1` set, so a reviewer that loads the global `c3 mcp` server sees only the read-only tools and cannot act as a coordinator.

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

### Qwen Code

Link the `plugin/` subdirectory of your C3 checkout as a Qwen Code extension (from a terminal,
in any directory):

```text
qwen extensions link <path to C3 checkout>/plugin
```

Answer the consent prompt (it registers the `c3` MCP server and the SessionStart hook), then
restart Qwen Code. Verify with `qwen extensions list` (the extension is named `c3`) and, in a
new session, the `c3:*` skills and the `c3: WAITING RULE (Qwen Code host).` startup line. The
extension carries no binary: `c3` must be on PATH (`cargo install --path crates/c3-cli --force`
from the checkout). To unlink: `qwen extensions uninstall c3`.

Notes:
- The hook runs `c3 hook --host qwen-code`, which needs a `c3` build that knows the
  `qwen-code` host; an older binary makes the hook fail non-blockingly (the session still starts,
  the skills and MCP server still load).
- `C3_CHILD=1` keeps the `c3` MCP server read-only in any reviewer/worker child that inherits
  it, and `c3 hook --host qwen-code` prints nothing there.
- Qwen Code also reads the repository's own `AGENTS.md`; the extension's `QWEN.md` adds the
  host-specific waiting rule on top, in every project.
