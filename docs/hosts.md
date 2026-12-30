# Coordinator hosts

Claude Code (`claude-code`), Antigravity (`antigravity`), Kimi Code (`kimi-code`), Codex CLI (`codex`), Qwen Code (`qwen-code`), Muse Code (`muse`), Z Code (`zcode`), Grok CLI (`grok`), Mistral Vibe CLI (`vibe`), and MiniMax Code (`mcode`) can coordinate consultations, panels, and `c3 work` runs. A plain shell defaults to `unknown`.

## Host detection

`c3_core::host::coordinator_host_from` resolves the coordinator host in this order:

1. `C3_HOST`, when set to one of `claude-code`, `antigravity`, `kimi-code`, `codex`, `qwen-code`, `muse`, `zcode`, `grok`, `vibe`, `mcode`, or `unknown` (matched in any case, with the spaces around it ignored; a value that names no host is ignored, and `C3_HOST` is scrubbed from reviewer and worker children).
2. Z Code markers (`ZCODE_SESSION_ID` or `ZCODE_PROJECT_DIR` non-empty) → `zcode`. They come before the other hosts' markers: only Z Code sets them, while `CLAUDECODE` and the `ANTIGRAVITY_*` / `KIMI_CODE_*` names can be inherited by a session started inside those hosts - there the innermost host is the coordinator. Two names, because a Z Code plugin's MCP server is given the workspace root but no session id. No other `ZCODE_*` name is a hint (a user may set one, such as `ZCODE_HTTP_PROXY`, outside any Z Code session).
3. Grok CLI marker (`GROK_SESSION_ID` non-empty) → `grok`. They come after Z Code and before every other host, so a Grok session that inherited Claude Code, Codex, Kimi, Qwen or Muse markers is still `grok`. A Grok session started inside Z Code is read as `zcode` unless `C3_HOST=grok`. `GROK_AGENT` is a user setting (Grok's docs: `export GROK_AGENT="my-custom-agent"`), so it is scrubbed but is no host hint; `GROK_WORKSPACE_ROOT`, `GROK_HOOK_EVENT` and `GROK_HOOK_NAME` are scrubbed but are not host hints either. `GROK_SANDBOX` alone is not a hint. An empty value never counts.
4. Vibe marker (`VIBE_SESSION` non-empty) → `vibe`. Vibe sets `VIBE_SESSION=1` on every host command a session runs (shell tools, background processes, `!` commands), so it comes after Z Code and Grok and before every other host: a Vibe session that inherited another host's markers is still `vibe`. The launcher's `VIBE_APP_SERVER_BIN` / `VIBE_APP_SERVER_CMD` / `VIBE_APP_SERVER_CWD` / `VIBE_INVOCATION_BIN` names are scrubbed but are not host hints, and there is no `VIBE_` prefix - `VIBE_HOME` and every `VIBE_*` config override are the operator's. An empty value never counts.
5. MiniMax Code markers (`__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE` or `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT` non-empty) → `mcode`. They come after Z Code, Grok and Vibe and before every other host, so a MiniMax Code session that inherited Claude Code, Codex, Kimi, Qwen or Muse markers is still `mcode`. The other `__MAVIS_MCODE_TOOLS_*` names, `__MAVIS_RUNTIME_MANAGED` and the `MCODE_*` names are scrubbed but are not host hints, and there is no `MCODE_` or single-underscore `MAVIS_` prefix (the double-underscore `__MAVIS_` prefix, MiniMax's internal session names, IS scrubbed): `MINIMAX_API_KEY`, `MINIMAX_DATA_DIR`, `MAVIS_DATA_DIR`, `MAVIS_REGION`, `MAVIS_BUILD_ENV`, `MCODE_PROVIDER_API_KEY`, `MCODE_API_BASE_URL`, `MCODE_AUTH_BASE_URL`, `MCODE_CLIENT_ID` and `MCODE_SCOPE` stay (the six scrubbed `MCODE_*` names are session identity, not config). An empty value never counts. The precedence cuts one way only: a MiniMax Code session started inside another host is `mcode`, but because MiniMax Code injects its markers into every process it starts, another host's coordinator session launched from an `mcode` session is read as `mcode` too - set `C3_HOST=<that host>` there (the same trade-off as Grok inside Z Code).
6. Claude Code markers (`CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` non-empty, or `AI_AGENT` starting with `claude-code`) → `claude-code`.
7. Antigravity markers (`ANTIGRAVITY_AGENT` or `ANTIGRAVITY_CONVERSATION_ID` non-empty) → `antigravity`.
8. Kimi Code markers (`KIMI_CODE_SESSION_ID` or `KIMI_CODE_WORKSPACE_ID` non-empty) → `kimi-code`.
9. `CODEX_SESSION_ID` or `CODEX_TOOL_CALL_ID` non-empty → `codex`.
10. Qwen Code markers (`QWEN_CODE_SESSION_ID` or `QWEN_CODE` non-empty) → `qwen-code`.
11. `MUSE_SESSION_ID` non-empty → `muse`.
12. Otherwise → `unknown`.

Kimi documents the two `KIMI_CODE_*` markers on every Bash execution. They are session/workspace identity, unlike operator settings such as `KIMI_CODE_HOME`. If a host wrapper does not expose the documented markers, set `C3_HOST=kimi-code` explicitly; an empty marker never counts as a hint.

Z Code gives every command and hook it starts the same session id and workspace root under two spellings: `ZCODE_SESSION_ID` / `ZCODE_PROJECT_DIR`, and `CLAUDE_CODE_SESSION_ID` / `CLAUDE_PROJECT_DIR` / `CLAUDE_SESSION_ID`; a plugin's MCP server gets the workspace root under both spellings and no session id. The `ZCODE_` pair names the host; the `CLAUDE_` spelling alone is no hint, because Claude Code itself exports those names. If a wrapper exposes none of them, set `C3_HOST=zcode`. The precedence cuts both ways: a Z Code started from another host's shell inherits that host's markers and is still read as `zcode` (the innermost host), while a Claude Code started from a Z Code shell inherits `ZCODE_*` and is read as `zcode` too - set `C3_HOST=claude-code` there. Either way the hook output is the same (a host's own hook names its `--host`, and the default `c3 hook` prints the same lines under any marker); what follows the host is the waiting notice on a detached run, the ledger's `coordinator.host`, and - when no coordinator model is named - the judge-class hint telemetry reads from `claude-code` alone. `zcode` is no hint of a lab: a Z Code session may run any provider, so name the model with `CODEX_CONSULT_COORDINATOR` where lab-aware seating matters.

Every consultation ledger entry records `coordinator.host`, `host_by` (`markers` or `none`), and `source`. The ledger uses `host_by = "markers"` for every recognized host, including one selected by `C3_HOST`. A Codex MCP server with the configured override therefore records the same provenance label as a Codex shell.

## Environment scrubbing and child safety

Reviewer and worker children (`codex`, `agy`, `muse`, `claude`, `grok`, `kimi`, `vibe`, `mcode`, `zcode`, `mimo`, `c3 work`, and launcher probes) must never inherit the coordinator's session identity, messaging sockets, or language-server credentials:

- `HOST_MARKER_NAMES` removes exact Claude Code / Codex / `AI_AGENT` markers (among them `CLAUDE_CODE_CHILD_NOTES_DIR` and `CLAUDE_CODE_STARTER_READS_FOLDER_SETTINGS`), the coordinator's own `C3_HOST` override, plus `KIMI_CODE_SESSION_ID`, `KIMI_CODE_WORKSPACE_ID`, the bare `QWEN_CODE` flag, and the Muse session identity names `MUSE_SESSION_ID`, `MUSE_THREAD_ID`, and `MUSE_TOOL_USE_ID` (audited live in a Muse session on Windows; names only, never values), the two names a Z Code session exports under the `CLAUDE_` spelling: `CLAUDE_PROJECT_DIR` and `CLAUDE_SESSION_ID` (without them a `claude` reviewer would take the coordinator's workspace for its own project directory), and the Grok CLI names `GROK_SESSION_ID`, `GROK_AGENT`, `GROK_WORKSPACE_ROOT`, `GROK_HOOK_EVENT`, and `GROK_HOOK_NAME` (audited live in a Grok CLI session on Windows; names only). There is no `GROK_` prefix: `GROK_HOME`, `GROK_PLUGIN_ROOT`, `GROK_PLUGIN_DATA`, `GROK_SANDBOX`, `GROK_AUTH_PATH`, `GROK_AGENT_DASHBOARD`, and `XAI_API_KEY` stay. No IPC environment variable was found; the leader socket is a file (`~/.grok/leader.sock`). The Mistral Vibe names `VIBE_SESSION`, `VIBE_APP_SERVER_BIN`, `VIBE_APP_SERVER_CMD`, `VIBE_APP_SERVER_CWD`, `VIBE_INVOCATION_BIN`, and `VIBE_SETUP_ENTRYPOINT` are likewise exact (audited live in a `vibe 3.2.1` session on Windows; names only). There is no `VIBE_` prefix: `VIBE_HOME`, `VIBE_TOKEN_STORE`, `VIBE_ACTIVE_MODEL`, every other `VIBE_*` config override, `MISTRAL_API_KEY`, `LOG_LEVEL`, and `LOG_MAX_BYTES` stay. The MiniMax Code names `__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE`, `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT`, `__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE`, `__MAVIS_MCODE_TOOLS_CONFIG_DIR`, `__MAVIS_MCODE_TOOLS_REGION`, `__MAVIS_MCODE_TOOLS_EXTRA_HEADERS`, `__MAVIS_RUNTIME_MANAGED`, `MCODE_AUTH_PROVIDER`, `MCODE_AUTH_BROKER_ENDPOINT`, `MCODE_AUTH_BROKER_CAPABILITY_FILE`, `MCODE_CONFIG_DIR`, `MCODE_REGION` and `MCODE_EXTRA_HEADERS` are likewise exact (audited live in an `mcode 0.8.5` session on Windows; names only). There is no `MCODE_` or single-underscore `MAVIS_` prefix (the `__MAVIS_` prefix below is swept): `MINIMAX_API_KEY`, `MINIMAX_DATA_DIR`, `MAVIS_DATA_DIR`, `MAVIS_REGION`, `MAVIS_BUILD_ENV`, `MCODE_PROVIDER_API_KEY`, `MCODE_API_BASE_URL`, `MCODE_AUTH_BASE_URL`, `MCODE_CLIENT_ID` and `MCODE_SCOPE` stay.
- `HOST_MARKER_PREFIXES` removes `CODEX_SANDBOX`, `CODEX_MANAGED_BY_`, `BROWSER_USE_ACCESS_`, `ZCODE_`, `ANTIGRAVITY_`, `QWEN_CODE_`, and `__MAVIS_` (MiniMax Code's internal session and credential family, so a name a later build adds is swept too) (so `ANTIGRAVITY_LS_ADDRESS`, `ANTIGRAVITY_CSRF_TOKEN`, `ANTIGRAVITY_AGENT`, `ANTIGRAVITY_CONVERSATION_ID`, `QWEN_CODE_SESSION_ID`, `QWEN_CODE_AGENT_ID`, `QWEN_CODE_PROMPT_ID`, `QWEN_CODE_LAUNCHER_PID`, `QWEN_CODE_PROJECT_DIR`, `QWEN_CODE_MODEL_IDENTITY`, managed-npm pins, etc. never leak into children). The whole `ZCODE_` prefix is swept too - `ZCODE_SESSION_ID`, `ZCODE_PROJECT_DIR`, Z Code's own plugin roots (`ZCODE_PLUGIN_ROOT`, `ZCODE_PLUGIN_DATA`) and every build or provider-config name a live Z Code session was read to export - except four names that are the operator's own Z Code settings and stay: `ZCODE_CREDENTIAL_SECRET`, `ZCODE_CREDENTIAL_SECRET_FILE`, `ZCODE_DATA_BASE_DIR` and `ZCODE_AGENT_CA_CERT`.
- There is deliberately no `KIMI_`, `MUSE_`, `MCODE_` or single-underscore `MAVIS_` prefix scrub. `KIMI_API_KEY`, `KIMI_CODE_HOME`, `KIMI_PLUGIN_ROOT`, `KIMI_CODE_TRUST_WORKSPACE`, `KIMI_VERSION`, `MUSE_RELEASE_INFO`, `META_API_KEY` / `MODEL_API_KEY`, and `~/.config/muse/auth.json` are **kept**, as are `AGY_ACCOUNT`, `CLAUDE_PLUGIN_ROOT`, `CLAUDE_CODE_USE_BEDROCK`, and API keys (`ALIBABA_API_KEY`, `ZAI_API_KEY`, …). So is the Z.ai provider's own configuration (`ZAI_API_KEY`, `ZAI_BUSINESS_BASE_URL`, `ZAI_OAUTH_*`): it is the operator's, not a session marker. The plugin roots Z Code spells the Claude Code way (`CLAUDE_PLUGIN_ROOT` / `CLAUDE_PLUGIN_DATA`) stay as on every host; only their `ZCODE_` twins are markers.
- Scrubbed variable **names** (never values) are recorded in the ledger's `child_env_scrubbed` field.
- Every child process launched by C3 gets `C3_CHILD=1` and `C3_CHILD_ROLE`: `reviewer`, `worker` (for `c3 work`) or `maintenance` (C3's own smoke and detached pass); a missing or unknown role reads as `reviewer`. An engine's `extra_env` can no longer put a host marker back or change the mark (the two Z Code config-file variables a `zcode` turn needs are the exception).

### Kimi reviewer isolation

C3 also uses `kimi -p` as a reviewer engine. A Kimi reviewer receives `C3_CHILD=1`, has the two coordinator markers removed, and runs only in a throwaway linked worktree. Its prompt requires read-only work, and C3 fails the run if that worktree changes. The reviewer prompt, rather than the coordinator plugin rule, governs the child session.

### `c3 mcp` inside a C3 child

An Antigravity reviewer can load C3 from a global plugin. A Codex reviewer can load a globally registered stdio MCP server even with plugins disabled (the Codex installation instructions below forward `C3_CHILD` to that server). Likewise, a Qwen Code child session would load the user's `c3` extension, and a Z Code child session the user's `c3` plugin. The guard is host-agnostic — when `C3_CHILD` is active (`in_c3_child()`) or the server's working directory lies inside a throwaway reviewer worktree (a host may start its MCP servers with an environment of its own, and Vibe passes a fixed one, so the mark never arrives):

- `tools/list` exposes only the read-only inspection tools (`c3_providers`, `c3_roster` as a view, `c3_status`, `c3_router_explain`, `c3_router_replay`, `c3_findings_list`, `c3_findings_stats`, `c3_scoreboard`, `c3_telemetry_status`, `c3_index_stats`, `c3_index_query`).
- `tools/call` on any other tool returns an MCP error: `refused inside a C3 child (C3_CHILD is set)`, or `refused inside a C3 child (the working directory is inside a throwaway reviewer worktree)` when the worktree decided.

The mark decides whatever host started the run: inside a C3 child that still carries a Z Code or Grok session's markers the server is as read-only. The CLI follows the same list, deny by default: in a reviewer or worker child (the mark, or a working directory inside a throwaway reviewer worktree) C3 runs only the reading forms it also offers a child over MCP (`providers`, `roster` without `off` / `on`, `consult --status`, `findings --list` / `--stats`, `scoreboard`, `router explain` / `replay`, `telemetry status`, `index query` / `stats`) and a few local status reads (`consult --explain` / `--dry-run`, `work --status`, `maintain`, `budget show`, `branches` without an edit, `index peers`, `arena`, `dashboard --once --json`); every other command refuses with one line and exit 1 before it starts. Those reading forms read the cached quota windows only and start no sign-in probe. A host hook that reads an event decides after entering the event's `cwd`. A hands-off rule holds for a C3 child of any role, and for a working directory inside a throwaway reviewer worktree even when the mark was dropped: the SessionStart hook prints nothing and starts no maintenance pass, `c3 doctor --fix` repairs nothing, `c3 branches --set` / `--clear` / `--close` / `--default` refuse, and no model or CI refresh and no state-folder move runs. `c3 consult --status` / `--wait` / `--kick` and any run inside a child start no priors refresh and print no first-run notice. A throwaway reviewer worktree is recognised only by C3's full name - `c3-kimi-wt-` plus exactly 32 hex digits, in any letter case - with a `.git` file (not a link). `c3 doctor` prints `[warn] CODEX_CONSULT_TEST_MODE is set: ...` when test mode is on (`--json` carries `"test_mode": true`).

The mark is an environment variable: a child that has a shell (a `c3 work` worker, a Codex reviewer in workspace-write) can unset `C3_CHILD` or claim `C3_CHILD_ROLE=maintenance`, and the worktree rule ends when it changes directory to the main checkout. The guard stops accidental recursion and read-only reviewers that follow their instructions; it is not a sandbox.

### Grok reviewer isolation

C3 also uses `grok` as a reviewer engine (`crates/c3/src/engines/grok.rs`). That child is started with `C3_CHILD=1`, the coordinator's Grok session names removed, and a read-only argv (`--permission-mode dontAsk`, no write tools, no subagents). The prompt carries `REVIEWER_NOT_COORDINATOR`. Grok still loads the repository's `AGENTS.md`; the reviewer prompt tells it to ignore coordinator instructions. A `c3 mcp` server loaded into that child lists the ten inspection tools and refuses a write call. The engine name `grok` and the coordinator host id `grok` are different roles of the same string.

## Hook format (`c3 hook`)

- **Claude Code / default (`c3 hook`, `--host auto`, `--host claude-code`)**: invoked via `plugin/hooks/hooks.json` → `c3-hook.ps1` / `c3-hook.sh`. Prints plain-text lines to stdout (`codex-consult: ...`, `c3: ...`, `CI: ...`, plus R30 compaction rehydration when `--source compact`), capped at 400 characters per line. Inside `C3_CHILD` it prints nothing and exits `0` (a reviewer or worker on the `claude` engine runs this hook too). Kimi and Z Code markers never change this default output mode: the host is named by `--host`, never guessed from the environment, so a Claude Code started from a Kimi or Z Code shell keeps its own lines.
- **Antigravity (`c3 hook --host antigravity`)**: invoked via `plugin/hooks.json`. It reads bounded stdin JSON, switches to `cwd` or `workspacePaths[0]`, computes the startup lines, appends the Antigravity waiting rule, and prints one `{"injectSteps":[{"systemMessage":{"systemMessage":"<lines joined by \\n>"}}]}` line.
- **Kimi Code (`c3 hook --host kimi-code`)**: declared inline in `plugin/.kimi-plugin/plugin.json`. It reads bounded stdin JSON, switches to the payload's `cwd`, computes the startup lines, appends the Kimi waiting rule, and prints one `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"<lines joined by \\n>"}}` line. Kimi hook input uses snake_case fields and supplies `cwd`, `session_id`, and `client_type`.
- **Codex CLI (`c3 hook --host codex`)** reads the native SessionStart event from stdin. It resolves the workspace from `cwd`, uses the event's `source` for compact recovery and emits one JSON line with `hookSpecificOutput.hookEventName = SessionStart` and the hook lines in `additionalContext`.
- **Qwen Code (`c3 hook --host qwen-code`)**: invoked via `plugin/hooks/qwen.json` (declared in `plugin/qwen-extension.json`; SessionStart stdout is injected as context). Inside `C3_CHILD`, it prints nothing and exits `0`. Otherwise it reads bounded stdin JSON (`session_id`, `cwd`, `hook_event_name`, `source`, `model`, `permission_mode`), enters `cwd`, computes the hook lines for `source` (`startup`/`resume`/`compact` — Qwen Code fires `SessionStart` with `source: "compact"` after `/compress`, so the R30 re-hydration line applies) using the `c3:coordinate` skill name, appends the Qwen waiting rule, and prints plain lines.
- **Z Code (`c3 hook --host zcode`)**: declared by `plugin/.zcode-plugin/plugin.json` through `plugin/hooks/zcode.json`, as a `process` hook - an argument vector with no shell, the same under Git Bash and under cmd.exe. Z Code validates a hook's stdout against a strict schema and takes the session's context from JSON only: plain text is dropped without an error, and a non-zero exit is a failed hook. `c3 hook --host zcode` reads bounded stdin JSON as the other JSON hosts do (Z Code names the workspace `cwd` and the source `startup`, `resume`, `clear` or `compact`), switches to that `cwd`, computes the startup lines - the R30 re-hydration line included when the event's `source` is `compact` (`--source` counts only when the event names no source Z Code knows) - with the pointer naming the `c3:coordinate` skill and a command both of Z Code's shells run, appends the Z Code waiting rule, and prints one `{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"<lines joined by \\n>"}}` line.
- **Grok CLI (`c3 hook --host grok`)**: declared by `plugin/.grok-plugin/plugin.json` through `plugin/hooks/grok.json`, as a `command` hook with an `args` array (no shell). SessionStart is observe-only and reads only a top-level `systemMessage`. The matcher is `new|load` (`new` covers a fresh session, including `/new` and `/clear`; `load` covers `--resume` / `--continue`). Claude's `startup|resume|clear|compact` never match. `c3 hook --host grok` reads bounded stdin JSON, enters `cwd` or else `workspaceRoot`, computes the startup lines with the `c3:coordinate` skill, appends the Grok waiting rule, and prints one `{"systemMessage":"<lines joined by \\n>"}` line. Sources `new` and `load` do not add the R30 line. `--source` is the fallback when the event names neither; a bare `--source compact` can still emit the shared compaction line inside `systemMessage`. Compaction itself fires only `PreCompact` / `PostCompact`, which drop `systemMessage`, so the shipped hook cannot rehydrate after `/compact`. Inside `C3_CHILD` it prints `{}` and exits 0. A failure still exits 0, and `systemMessage` contains `c3: hook check failed - ...` plus the waiting rule.
- **Mistral Vibe (`c3 hook --host vibe`)**: declared by a native Vibe plugin assembled from `plugin/.vibe-plugin/` (see *Installing for each host → Mistral Vibe*): `plugin.json` (namespace `c3`, so the shared skills load as `c3:coordinate` etc.), `mcp.json` (the stdio `c3 mcp` server, with `env.C3_HOST = "vibe"` - Vibe injects `VIBE_SESSION` only into host shell commands, not into MCP server processes, so the server names its coordinator host explicitly) and `ai.mistral.vibe/hooks.toml` (a `session_start` hook running `c3 hook --host vibe`). A Vibe `session_start` hook reads its reply's `hook_specific_output.additional_context` (and a top-level `system_message`), so `c3 hook --host vibe` reads bounded stdin JSON, enters the event's `cwd`, honours the sources Vibe names (`startup` / `resume` / `clear` / `fork` - none adds the R30 line; `--source` is the fallback), computes the startup lines with the `c3:coordinate` skill, appends the Vibe waiting rule, and prints one `{"hook_specific_output":{"additional_context":"<lines joined by \\n>"}}` line. Inside `C3_CHILD` it prints `{}` and exits 0. A failure still exits 0, and `additional_context` contains `c3: hook check failed - ...` plus the waiting rule. Vibe's `/compact` (and auto-compaction) never re-fires `session_start`, so the hook cannot rehydrate after it.

- **MiniMax Code (`c3 hook --host mcode`)**: shipped as `plugin/hooks/mcode.json` in the user/project `hooks.json` shape (a `SessionStart` entry whose `command` / `commandWindows` is `c3 hook --host mcode`, timeout 10); see *Installing for each host → MiniMax Code*. A MiniMax Code SessionStart hook adds the command's stdout to the session context as plain text, so `c3 hook --host mcode` reads bounded stdin JSON (`hook_event_name`, `session_id`, `cwd`, `source`), enters its `cwd`, honours the event's `source` (only `compact` adds the R30 re-hydration line; `--source` is the fallback), computes the startup lines with the `c3:coordinate` skill, appends the MiniMax Code waiting rule, and prints the plain lines. Inside `C3_CHILD` it prints nothing and exits 0. A failure still exits 0, and the output carries `c3: hook check failed - ...` plus the waiting rule. Live firing is not observable in the installed build (`mcode 0.8.5` on Windows: its bundle carries no hook implementation), so the file follows the documented shape and stays a host-level check.

The Kimi manifest fields, root-relative `./` paths, inline MCP/hooks, hook event/command fields, and 20-second timeout follow Kimi's official [plugin](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/plugins.html) and [hook](https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html) documentation. The integration test checks the emitted payload against that documented contract; installing the managed plugin remains a separate host-level check. The Z Code hook's fields follow Z Code's own hook schema, read from its session code: a `process` entry (`type`, `command`, `args`, `timeoutMs`, `statusMessage`) under a `|` matcher, in a `{"hooks":{"SessionStart":[...]}}` file.

The JSON-reading hooks (`antigravity`, `kimi-code`, `codex`, `zcode`, `qwen-code`, `grok`, `vibe`, `mcode`) read at most 1 MiB, skip stdin when it is a TTY, treat empty input as `{}`, and return from an open pipe after a one-second timeout. Inside `C3_CHILD`, the JSON-output hooks (`antigravity`, `kimi-code`, `codex`, `zcode`, `grok`, `vibe`) print `{}` immediately while `qwen-code`, `mcode` and the default Claude Code hook print nothing. Invalid input produces `c3: hook check failed - <reason>` in the host's output shape (plus the waiting rule in `qwen-code`, `grok`, `vibe` and `mcode`). Hook failures still exit `0`.

### The yes to `c3 suggest`

Without a terminal `c3 suggest` (`complain`, `feedback`, `report`, `idea`) sends only with `--yes <code>`, the code of exactly the payload that a run without `--yes` printed. That holds on every host. It proves that this payload was printed in the session, not that a person agreed.

- **Claude Code** has a second step. `plugin/hooks/claude-confirm.json` is a PreToolUse hook that answers `permissionDecision: "ask"` for such a command with `--yes`, so that Claude Code asks the person. The handler's `if` (`Bash(*c3*--yes*)`, `PowerShell(*c3*--yes*)`) keeps its process from starting for other commands; where Claude Code cannot take a command apart it runs the hook without the `if`, and the hook looks at the command itself. Tried live on Claude Code 2.1.357 with `--plugin-dir`: the SessionStart hook of `hooks/hooks.json` and this one both ran, a command that does not match did not start it, and in `claude -p`, where nobody can answer, the command was refused with the hook's sentence, with `--dangerously-skip-permissions` too. Not shown yet: a person answering the question in an interactive session, and the PowerShell form on Windows. A command that hides its name (a variable, a script file) is not recognised. A command that only quotes such a text (a commit message, a search) is asked about too, and refused in `claude -p`.
- **Every other host** (Antigravity, Kimi Code, Codex CLI, Qwen Code, Muse, Z Code, Grok CLI, Mistral Vibe, MiniMax Code, a plain script) has only the code.

The file is named by `plugin/.claude-plugin/plugin.json`, not written into `hooks/hooks.json`, because Z Code and Grok read that one by convention and Z Code knows no `if`: it would start the hook at every shell command.

### The Claude Code hook under Grok

Grok discovers a plugin's `hooks/hooks.json` by convention. That file is left exactly as Claude Code needs it. Its matcher is `startup|resume|compact`, which never matches a Grok SessionStart (`new` or `load`), so the conventional hook does not run. `plugin/hooks/grok.json` does the work when the Grok manifest's `hooks` path is honoured. If a Grok build still loads only `hooks/hooks.json`, copy `plugin/hooks/grok.json` to `~/.grok/hooks/c3.json` (user scope) and add the MCP server with `grok mcp add c3 -- c3 mcp`.

### The Claude Code hook under Z Code

Z Code reads a plugin's `hooks/hooks.json` by convention, whatever the manifest declares, so Claude Code's hook is started in Z Code as well. An install of this plugin through Z Code's own loader (CLI 0.18.3, from a local marketplace) lists exactly two SessionStart hooks, both runnable: Claude Code's `command` hook from `hooks/hooks.json` and the `process` hook from `hooks/zcode.json`; five skills, the `c3` MCP server, and no diagnostic.

That file is left exactly as Claude Code needs it (a POSIX `if` chain that calls the wrapper scripts): a cross-shell guard in front of it - `@rem ...; ...` - comments the whole line out under cmd.exe and is a command not found under a POSIX shell, which breaks Claude Code's own hook. Under Z Code the conventional hook is merely inert: Z Code reads context from JSON only, so the plain lines it prints are not injected, and where its shell cannot run the command Z Code records a recoverable `hook.run.failed` and the session goes on (read in a live session's log: `outcome: failed`, 209 ms, the session started normally). `plugin/hooks/zcode.json` does the work.

One consequence where Z Code's shell *does* run the conventional hook (a POSIX shell): two `c3 hook` processes start together at every session start. Both compute the same lines; the only things either may write are Claude Code's idle-compaction threshold, once, when the user settings lack it, and a due model-pin repair of the repository's `AGENTS.md` / `.claude/agents/*` (`repo_models`). That repair re-reads the file immediately before it replaces it. When a repair is due at such a session start, one hook makes it and the other finds the file changed, steps aside and says so in one line (`NOT refreshed ... it changed while it was being repaired`) - as with two sessions of any host started together. Only an exchange landing inside that last instant would leave a `<name>.displaced-<UTC time>` copy, which `c3 doctor` names.

## Waiting means and detach notices

On Windows the detach notices of Qwen Code, Grok CLI, Vibe and MiniMax Code state the measured Job outcome of the spawn - `job breakaway = yes` or `job breakaway = denied (measured when it started)` - instead of a fixed claim; the note printed where a detached run begins says the same when breakaway was denied.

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
- **Z Code (`zcode`)** has no `ScheduleWakeup`. Its native wait is the background command: run `c3 consult` / `c3 work` directly (**without `--detach`**) with the Bash tool's `run_in_background`, then end the turn - Z Code calls the model back when the command exits. Do not poll in a loop or set cache-warming timers; `--status` is for a one-off look.
  - `--detach` is usable. Measured on Windows: the tool shell runs inside Z Code's **app-level** Job object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, breakaway not allowed - `CREATE_BREAKAWAY_FROM_JOB` is refused, and `C3_DEBUG=1` shows `job breakaway = denied`), but that Job is not closed per command. A detached run started in one command kept running across the commands after it and finished `done, exit 0` (an 83 s review against a real provider); it ends with the Z Code app. Come back with the printed `--status` command, or run `--wait` as a background command. The bridge's own note about a Job that forbids breakaway is printed there as well. (The same no-breakaway rule as Antigravity and Muse, a different scope: Antigravity's Job is per `run_command`, Muse's is the session's, Z Code's is the app's.)
  - Z Code has `/compact` and SessionStart sources `startup`, `resume`, `clear` and `compact`, so `c3 consult --detach` prints the R30 `/compact` hint and the Z Code `waiting_notice` on stderr, and the `compact` hook rehydrates the coordinator.
- **Grok CLI (`grok`)** has no `ScheduleWakeup`. Its native wait is a background shell command (`block_until_ms` 0): run `c3 consult` / `c3 work` **without `--detach`** that way and end the turn; Grok delivers the completion. Do not poll.
  - `--detach` is usable but is not that notification. Measured on Windows from a Grok CLI tool shell (Grok CLI 1.0.100): the shell sits in its own Job (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, process count 1, breakaway not allowed). `CREATE_BREAKAWAY_FROM_JOB` is refused. The Job is not closed when the command returns: a child started with C3's flags (`CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`, retry without breakaway) was still alive in a later command. It ends when that Job handle closes. Come back with the printed `--status` command, or run `--wait` as a background shell command. The bridge also prints the breakaway-denied note.
  - `/compact` exists as the operator's slash command (and auto-compact). The agent has no compact tool, and SessionStart does not re-run after compaction (`PreCompact` / `PostCompact` drop `systemMessage`), so `c3 consult --detach` omits the R30 hint. Resume from the recorded detach id.

- **Mistral Vibe (`vibe`)** has no `ScheduleWakeup`. Its native wait is a background shell command: run `c3 consult` / `c3 work` **without `--detach`** with `background = true` (the managed shell tools) or via `process_start`, then end the turn - a background process's end starts a new turn in the idle session, so Vibe wakes the coordinator with the result. Do not poll.
  - `--detach` is usable but is not that notification. Measured on Windows from a Vibe 3.2.1 shell command: the shell sits in a Job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` that forbids breakaway (`CREATE_BREAKAWAY_FROM_JOB` refused, `C3_DEBUG=1` shows `job breakaway = denied`), but that Job is **not** closed when the command returns - a child started with C3's flags was still alive in later, separate shell commands (checked at +9 s, +21 s, +66 s and +89 s). It ends when the Job closes, i.e. with the Vibe app session (Antigravity's Job is per `run_command`, Muse's is the session's, Z Code's and Vibe's are app-level). A detached run is not a session background process, so no wake is delivered for it: come back with the printed `--status` command, or run `--wait` as a background shell command. The bridge also prints the breakaway-denied note.
  - `/compact` exists as the operator's slash command (and auto-compaction runs), but Vibe's `session_start` sources are only `startup` / `resume` / `clear` / `fork` - compaction never re-fires it, so `c3 consult --detach` omits the R30 hint. Resume from the recorded detach id.

- **MiniMax Code (`mcode`)** has no `ScheduleWakeup`. Its native wait is a background shell task: run `c3 consult` / `c3 work` **without `--detach`** with `run_in_background`, then end the turn - MiniMax Code notifies the session when the task ends and resumes it (observed live in an `mcode 0.8.5` session on Windows: a background shell task's completion resumed the session with no further prompt). Do not poll.
  - `--detach` is usable but is not that notification. Measured on Windows from an `mcode 0.8.5` shell: the spawn succeeds with `CREATE_BREAKAWAY_FROM_JOB` (`C3_DEBUG=1` shows `job breakaway = yes`), and the detached child outlived the command that started it and was read back with `--status`. A detached run is not a background task, so nothing wakes the session for it: come back with the printed `--status` command, or run `--wait` as a background task.
  - Compaction is not known to re-fire this hook (compaction fires `PreCompact` / `PostCompact`; no SessionStart after it is documented), so `c3 consult --detach` omits the R30 `/compact` hint - the hook still honours a `compact` source should a build ever send one. Resume from the recorded detach id.

## Coordinator instructions in Grok CLI

Grok loads project instructions from `AGENTS.md` (and `Agents.md`, `CLAUDE.md`, `Claude.md`, plus `.grok/rules/` and `.claude/rules/`). It discovers skills from `.grok/`, `.agents/`, `.claude/`, and `.cursor/` `skills/` and `commands/`, then from plugins. C3 does not copy `plugin/skills/` or `plugin/templates/`: `plugin/.grok-plugin/plugin.json` points at the shared `./skills`. The coordinate skill is `c3:coordinate`. A reviewer Grok still loads the repository `AGENTS.md`; `REVIEWER_NOT_COORDINATOR` and `C3_CHILD=1` keep that run from acting as the coordinator. No Grok file goes in `plugin/rules/` — Antigravity validates that directory and rejects an unknown file.

## Coordinator instructions in Z Code

Z Code loads one instruction file name, `AGENTS.md`: the workspace's (searched from the working directory up to the project root) and the user's `~/.zcode/AGENTS.md`. It reads neither `CLAUDE.md` nor a plugin's rules directory. C3's role rules reach a Z Code coordinator through the repository's `AGENTS.md` (the file every host reads), through the SessionStart hook's injected lines and through the `coordinate` skill. No Z Code document goes into `plugin/rules/` - Antigravity validates that whole directory and refuses a file it does not know. Reviewers stay isolated as on every host: a child C3 starts is scrubbed of the session's markers and told by `REVIEWER_NOT_COORDINATOR` to ignore any instruction about delegating, spawning workers or finishing tasks, and a `claude` engine reviewer runs with its allow-listed environment.

## Coordinator instructions in Mistral Vibe

Vibe loads `AGENTS.md` from the project root up through the trust chain (and `~/.vibe/AGENTS.md`), so the repository's root `AGENTS.md` carries the C3 coordinator rules. Skills come from `skill_paths`, a trusted project's `.vibe/skills/` and `.agents/skills/`, `~/.vibe/skills/`, `~/.agents/skills/`, and plugins - C3 does not copy `plugin/skills/` or `plugin/templates/` into the repository: install the assembled plugin below (its `c3` namespace loads the shared skills as `c3:consult`, `c3:coordinate`, `c3:setup-providers`, `c3:c3-scout`, `c3:c3-fetch`), or copy the five skill directories into `~/.vibe/skills/` by hand (the skills then load unprefixed). MCP servers come from `mcp.json` in a native plugin, from `[[mcp_servers]]` in `~/.vibe/config.toml`, or from `vibe mcp add c3 --transport stdio --command c3 --arg mcp`. Lifecycle hooks come from `hooks.toml` files (project `.vibe/hooks.toml` when the folder is trusted, then `~/.vibe/hooks.toml`) or from a native plugin's `ai.mistral.vibe/hooks.toml`; the shipped `plugin/.vibe-plugin/hooks.toml` is the `session_start` hook. A reviewer Vibe that C3 launches is a different role from this coordinator host (the `vibe` reviewer engine): it starts no MCP server at all (`VIBE_ENABLE_MCP=false`, no `--trust`), and a working directory inside a throwaway reviewer worktree is a second guard - `c3 mcp` there serves only the ten read-only tools even without `C3_CHILD` (Vibe hands MCP servers a fixed environment, so `C3_CHILD` never arrives there), the SessionStart hook prints nothing, `c3 doctor --fix` repairs nothing and `c3 branches` edits are refused.

## Coordinator instructions in MiniMax Code

MiniMax Code reads `AGENTS.md` from the workspace, so the repository's root `AGENTS.md` carries the C3 coordinator rules; a `mcode exec` child reads it too (measured). Plugins load from the user's `~/.minimax/plugins` (a local marketplace) and from the project's own configuration. C3 does not copy `plugin/skills/` or `plugin/templates/`: `plugin/.minimax-plugin/plugin.json` points at the shared `skills/` directories, which load as `c3:consult`, `c3:coordinate`, `c3:setup-providers`, `c3:c3-scout`, `c3:c3-fetch`. The MCP server comes from `plugin/c3.mcp.json` (stdio `c3 mcp`, deliberately without `env.C3_HOST` - MiniMax Code injects its `__MAVIS_MCODE_TOOLS_*` markers into stdio MCP servers as well, so the server names its coordinator from the environment). MiniMax Code resolves `mcpServers` and `skills` as relative paths inside the package - the directory that holds `.minimax-plugin/` - so the MCP file sits at the package root beside `skills/`, not inside `.minimax-plugin/`. Hooks come from `plugin/hooks/mcode.json` in the user/project `hooks.json` shape. A reviewer that C3 launches is a different role from this coordinator host: the session's markers are scrubbed, `C3_CHILD=1` keeps a `c3 mcp` server read-only (ten tools; a write call is refused), and the reviewer prompt carries `REVIEWER_NOT_COORDINATOR`. No MiniMax Code file goes into `plugin/rules/` - Antigravity validates that directory and refuses a file it does not know.

## Shared `plugin/` layout

The `plugin/` directory packages the bundled hosts from one tree with shared skills and templates (Muse installs the shared skills directly, without a manifest in this tree):

```text
plugin/
├── .claude-plugin/plugin.json       # Claude Code plugin manifest
├── .codex-plugin/plugin.json        # Codex skills and explicit native hook config
├── hooks/
│   ├── codex.json                   # Codex CLI SessionStart
│   ├── hooks.json                   # Claude Code SessionStart hook config (Z Code loads it too: inert there)
│   ├── claude-confirm.json          # Claude Code PreToolUse hook: asks before `c3 suggest --yes`
│   ├── c3-confirm.sh                # its check of the command, for the Bash tool
│   ├── qwen.json                    # Qwen Code SessionStart (`c3 hook --host qwen-code`)
│   ├── zcode.json                   # Z Code SessionStart (`c3 hook --host zcode`, a process hook)
│   ├── grok.json                    # Grok CLI SessionStart (`c3 hook --host grok`)
│   ├── mcode.json                   # MiniMax Code SessionStart (`c3 hook --host mcode`)
│   ├── c3-hook.ps1                  # Windows wrapper calling `c3 hook`
│   └── c3-hook.sh                   # POSIX wrapper calling `c3 hook`
├── .antigravity-plugin/plugin.json  # Antigravity plugin manifest
├── hooks.json                       # Antigravity SessionStart (`c3 hook --host antigravity`)
├── mcp_config.json                  # Antigravity and Z Code MCP server (`c3 mcp`)
├── rules/AGENTS.md                  # Antigravity host waiting & workflow rule (its `paths:` keeps Qwen Code out)
├── .kimi-plugin/
│   ├── plugin.json                  # Kimi skills, MCP, SessionStart hook, system prompt
│   └── KIMI.md                      # Kimi coordinator and waiting rules
├── .zcode-plugin/plugin.json        # Z Code manifest: the shared skills, hooks/zcode.json, mcp_config.json
├── .grok-plugin/plugin.json         # Grok CLI manifest: the shared skills, hooks/grok.json, mcp_config.json
├── .vibe-plugin/                    # Mistral Vibe native plugin parts (assembled into ~/.vibe/plugins/c3)
│   ├── plugin.json                  # Agent Plugins 1.0 manifest, ai.mistral.vibe namespace "c3" (no version)
│   ├── hooks.toml                   # session_start hook: c3 hook --host vibe (installed as ai.mistral.vibe/hooks.toml)
│   └── mcp.json                     # the stdio c3 MCP server (installed at the plugin root)
├── .minimax-plugin/plugin.json     # MiniMax Code manifest: name c3, mcpServers [c3.mcp.json], the shared skills
├── c3.mcp.json                     # MiniMax Code's stdio c3 MCP server, at the package root (no env.C3_HOST)
├── qwen-extension.json              # Qwen Code extension manifest (skills/, c3 MCP, QWEN.md, hooks/qwen.json)
├── QWEN.md                          # Qwen Code host waiting & workflow rule (extension context file)
├── skills/                          # Shared host-neutral skills (consult, coordinate, setup-providers, c3-scout, c3-fetch)
└── templates/                       # Shared brief and role templates
```

Kimi's manifest declares `mcpServers` and `hooks` inline; it does not consume Antigravity's `mcp_config.json` or `hooks.json`. Z Code's manifest names the same `./skills` (Z Code discovers `skills/` by itself only when the manifest names no other directory), `./hooks/zcode.json` and Antigravity's `./mcp_config.json`: nothing is duplicated for it, and the other hosts never read `.zcode-plugin/`. Like Kimi's, the Z Code manifest carries no version of its own, so a release has no additional version to bump. Grok's manifest is the same shape (`plugin/.grok-plugin/plugin.json`: `./skills`, `./hooks/grok.json`, `./mcp_config.json`, no version). Grok also discovers `hooks/hooks.json` and a plugin `.mcp.json` by convention; this tree does not add `plugin/.mcp.json` (Claude Code would load it too) and does not edit `hooks/hooks.json`. A plugin component path may not escape the plugin root, so the plugin root stays `plugin/` for every host. Qwen Code discovers the shared `skills/` directories as `c3:consult`, `c3:coordinate`, `c3:setup-providers`, `c3:c3-scout`, and `c3:c3-fetch`, reads `QWEN.md` as extension context, starts the `c3` MCP server from `qwen-extension.json`, and loads `hooks/qwen.json` (an explicit `hooks` path takes precedence over default `hooks/hooks.json` discovery). Vibe's native plugin format wants the components at the plugin root (`plugin.json`, `skills/`, `mcp.json`, `ai.mistral.vibe/hooks.toml`), so `plugin/.vibe-plugin/` ships the three root files and the installer copies the shared `skills/` next to them - nothing is duplicated in this tree. MiniMax Code's manifest (`plugin/.minimax-plugin/plugin.json`) names `c3.mcp.json` and the shared `skills/*` directories, and both resolve against the package root (the directory that holds `.minimax-plugin/`) - which is why `c3.mcp.json` sits at `plugin/`'s root beside `skills/`, and why no other host's manifest names it (`plugin/.mcp.json` is deliberately absent). Its hooks file ships separately as `plugin/hooks/mcode.json` in the user/project `hooks.json` shape - again nothing is duplicated, and `plugin/rules/` stays untouched.

`plugin/rules/` is read by two hosts, and neither lets a manifest move it: Antigravity takes `rules/AGENTS.md` as the plugin rule (flat folder, that exact name, always on), and Qwen Code scans `<extension>/rules/**/*.md` of the linked `plugin/` folder. Qwen Code 0.29.5 accepts only conditional extension rules: a rule without `paths:` is skipped with a warning on every start (``Extension rule c3:rules/AGENTS.md has no `paths:` and was skipped...``), and a rule with `paths:` is injected once a touched file's project-relative path matches one of them. So the Antigravity rule opens with a `---` block of `trigger: always_on` and `paths: ["/qwen-code-skips-this-antigravity-rule"]`: a project-relative path never starts with `/`, so Qwen Code registers the rule, never loads it and prints nothing; Antigravity ignores `paths` (it reads `trigger`, `globs` and `description`) and keeps the rule always on. A new file in `plugin/rules/` needs the same block, or Qwen Code warns again (`crates/c3-cli/tests/host_qwen.rs` checks every file there).

## Installing for each host

Ensure the `c3` binary is built and on `PATH` (e.g. `cargo install --path crates/c3-cli --force`).

### Claude Code

From a Claude Code session or terminal:

```text
claude plugin marketplace add <path to C3 checkout>
claude plugin install c3@c3
```

When `CODEX_CONSULT_COORDINATOR` is unset under `claude-code`, C3 reads at most the last 1 MiB of Claude Code's session journal, `<config dir>/projects/<folder>/<CLAUDE_CODE_SESSION_ID>.jsonl`, read-only, to learn the model of the latest main-thread assistant turn (`type: assistant`, `isSidechain` not `true`, `message.model`; a sub-agent's turn and Claude Code's `<synthetic>` entries are skipped; when the latest turn names no readable model, the model is not known, whatever an earlier turn says). The config dir is `CLAUDE_CONFIG_DIR` when set (a relative one is not followed: the model is not known then), `~/.claude` when it is unset or blank; the folder is found by listing `projects/` (the same id in two folders counts as unknown). Only the model id is kept. C3 records the coordinator as `<provider> :: <model> [claude]` with `source: "host-model"` - the provider label of the one active `claude` roster entry that runs that model, else `anthropic` - so that on a weighty purpose a reviewer of a senior family of the lab may sit (README, *The coordinator's own lab is not seated by itself*). Set `C3_HOST_MODEL=off` to disable journal reading, or set `CODEX_CONSULT_COORDINATOR` to override it explicitly. When the journal cannot be read, the host default stays (`anthropic`, the whole lab out). Limits: a sub-agent that runs `c3` reads the main thread's model, not its own; a `c3 mcp` server keeps the session id it was started with, so after `/clear` it would read the previous session's journal - a journal not written within the last five minutes therefore counts as unknown.

### Muse

Muse discovers coordinator instructions from `AGENTS.md` in the workspace (this repository's root `AGENTS.md` already carries the C3 coordinator rules) and loads skills and MCP servers from its own user configuration under `~/.config/muse/`. Wire C3 natively without duplicating `plugin/skills/` or `plugin/templates/`:

1. Install each shared C3 skill once (user scope): `muse skills install <C3 checkout>\plugin\skills\coordinate --scope user` — and likewise for `consult`, `setup-providers`, `c3-scout` and `c3-fetch`. After a refresh by copying the files, `c3 doctor --fix` runs that install with `--force` for the skills Muse's lock no longer matches.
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

The plugin rule is `plugin/rules/AGENTS.md`: always on while the plugin is enabled. Its leading `---` block (`trigger: always_on` and a `paths:` that no file matches) is for Qwen Code, which scans the same folder (see the layout notes above). Antigravity reads only a leading `description` or `summary` from an `AGENTS.md` block and does not strip it, so the model sees those few lines above the rule. `agy plugin validate <C3 checkout>/plugin` counts `rules 1` with or without the block.

When `CODEX_CONSULT_COORDINATOR` is unset under `antigravity`, C3 reads at most the last 1 MiB of `<ANTIGRAVITY_APP_DATA_DIR>/brain/<ANTIGRAVITY_CONVERSATION_ID>/.system_generated/logs/transcript.jsonl` read-only to learn the model of the latest `MODEL` turn, matches it to the roster's `agy` entry (or falls back to the model's lab), and records it with `source: "host-model"` so the coordinator-lab rule excludes that model's lab instead of defaulting to `google`. Set `C3_HOST_MODEL=off` to disable transcript reading, or set `CODEX_CONSULT_COORDINATOR` to override it explicitly. Limits: in Antigravity's plan/execute mode, the transcript reflects the latest turn's model rather than a single session-wide model, and a `c3 mcp` server started without `ANTIGRAVITY_CONVERSATION_ID` keeps the host default (`google`).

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

Merge the stdio server entry from `plugin/templates/codex-config.toml` into `~/.codex/config.toml`. Preserve existing settings and add any environment names that MCP-launched reviews need, such as `AGY_ACCOUNT` or the roster's credential variable. The CLI filters inherited variables for MCP. On Windows, forward `COMPUTERNAME` so status checks can identify a local detached process. Explicitly forwarding `C3_CHILD` is necessary for reviewer sessions to inherit the restriction. `C3_HOST` identifies the server's coordinator when launched outside a Codex shell tool.

```toml
[mcp_servers.c3]
command = "c3"
args = ["mcp"]
env_vars = ["C3_CHILD", "COMPUTERNAME"]

[mcp_servers.c3.env]
C3_HOST = "codex"
```

Check registration with `codex mcp get c3`. In a fresh native app-server session, the coordinator exposed 20 C3 tools. Starting the same session with `C3_CHILD=1` and C3's reviewer flags exposed the ten inspection tools listed above. The bare command registration omitted the marker and exposed all 20 in the same control experiment.

Codex loads global `~/.codex/AGENTS.md` before the repository's `AGENTS.md`. More specific project instructions apply down to the working directory. We checked the assembled prompt with `codex debug prompt-input` both as a coordinator and with `-c features.plugins=false -c skills.include_instructions=false`. Both instruction files remained present. The reviewer flags remove the plugin and skill instructions. C3's reviewer prompt adds `REVIEWER_NOT_COORDINATOR`, and the repository's reviewer role is read-only. [Codex instruction discovery](https://developers.openai.com/codex/guides/agents-md)

Codex-engine workers launched by `c3 work` keep their normal plugin and skill configuration. The work prompt restricts them to the assigned brief and files. C3 sets `C3_CHILD=1`, so the native hook returns an empty response and the configured MCP server exposes only inspection tools.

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
- Qwen Code also scans the extension's `rules/` folder, where `plugin/rules/AGENTS.md` is
  Antigravity's rule. Its `paths:` can never match a project file, so Qwen Code neither loads it
  nor prints the ``has no `paths:` and was skipped`` warning (0.29.5 skips extension rules
  without `paths:` with that warning on every start).

### Z Code

The plugin is installed in the Z Code app from a local marketplace. Z Code reads the same `.claude-plugin/marketplace.json` Claude Code does (the market root is the parent of `.claude-plugin`, and the entry's `./plugin` source resolves against it) - but a marketplace added from a directory is **copied whole** into Z Code's plugin storage, `target/` and `.git` included. Never add a checkout that has been built in: adding one such worktree started copying its `target/debug/` (and ran out of disk). Point Z Code at a small directory that holds only the manifest and the plugin:

```powershell
# from the root of the C3 checkout
$market = "$env:USERPROFILE\C3-zcode-market"
New-Item -ItemType Directory -Force "$market\.claude-plugin" | Out-Null
Copy-Item .claude-plugin\marketplace.json "$market\.claude-plugin\"
Copy-Item plugin "$market\plugin" -Recurse
```

1. Open **Plugin Marketplace → Add → Add Plugin Marketplace**, paste that directory, and add it.
2. Under **Personal → c3** (the marketplace's name) open the plugin `c3` and click **Install**. Installed plugins are managed under **Settings → Plugins**.

When only the plugin was copied and the marketplace file still names the old version, `plugins update` says `already up to date`: `c3 doctor` warns of that for this folder in your home (`~/C3-zcode-market`), and `--fix` writes the version of the copied plugin.

After a change to the plugin repeat the two `Copy-Item` lines, refresh the marketplace (its gear button → **Marketplace Sources**), click **Update** on the plugin, and start a new task: source edits are not hot-reloaded. With the `zcode` CLI the same two steps are `zcode plugins marketplace add <that directory>` and `zcode plugins install c3@c3`.

The plugin brings the five skills (as `c3:consult`, `c3:coordinate`, …), the `c3` MCP server and the SessionStart hook; the hook starts `c3` without a shell, so the binary must be on `PATH`. Verified through Z Code's own loader (CLI 0.18.3, an install from such a directory): `c3@c3 (0.2.10) [enabled]`, five skills, the MCP server `plugin:c3:c3`, the two SessionStart hooks, no diagnostic - and `zcode plugins update` says `already up to date (0.2.10)`. Z Code takes a plugin's version from its manifest, and from the marketplace entry when the manifest has none - which is why `.zcode-plugin/plugin.json` carries none: the one in `.claude-plugin/marketplace.json` serves, and a release has no additional version to bump.

Without the plugin, the user configuration `~/.zcode/cli/config.json` wires the same two pieces for every workspace:

```json
{
  "mcp": { "servers": { "c3": { "command": "c3", "args": ["mcp"] } } },
  "hooks": {
    "enabled": true,
    "events": {
      "SessionStart": [
        {
          "matcher": "startup|resume|clear|compact",
          "hooks": [
            { "type": "process", "command": "c3", "args": ["hook", "--host", "zcode"], "timeoutMs": 20000 }
          ]
        }
      ]
    }
  }
}
```

Configuration-file hooks run only with `hooks.enabled: true`. The skills then come from the plugin alone.

### Grok CLI

Grok reads a marketplace from `.grok-plugin/marketplace.json` or the `.claude-plugin/` equivalent, so the repository's existing marketplace entry applies. From a terminal:

```text
grok plugin marketplace add <path to the C3 checkout>
grok plugin install c3@c3 --trust
```

The `c3` binary must be on `PATH`. Confirm with `grok plugin validate <path to C3 checkout>/plugin` (no `--json`; that flag is not accepted) and, in a new trusted session, the `c3:coordinate` skill and a SessionStart `systemMessage`. The manifest carries no version of its own.

If a build loads only `hooks/hooks.json` and ignores the manifest's `hooks` path, that file's matcher never matches Grok's `new|load` sources. Copy `plugin/hooks/grok.json` to `~/.grok/hooks/c3.json`. If the manifest's `mcpServers` path is not applied, register the server in user scope: `grok mcp add c3 -- c3 mcp`. Do not print or paste `XAI_API_KEY`.

A Grok reviewer that C3 launches is a different role from this coordinator host. `C3_CHILD=1` keeps its `c3 mcp` server read-only (ten tools; a write call is refused) even when the child still sees Grok session markers before the scrub.

### Mistral Vibe

Vibe discovers native plugins from `~/.vibe/plugins/` (user scope, every project) and `.vibe/plugins/` (project scope, requires a trusted folder; the `vibe` reviewer engine runs without `--trust`, so it never loads a project-scope plugin); each subdirectory is one plugin root with `plugin.json`, `skills/`, `mcp.json` and `ai.mistral.vibe/hooks.toml` at its root. Assemble the C3 plugin once (from the C3 checkout; `c3` must be on `PATH`):

```powershell
$dst = "$env:USERPROFILE\.vibe\plugins\c3"
New-Item -ItemType Directory -Force $dst, "$dst\ai.mistral.vibe" | Out-Null
Copy-Item plugin\.vibe-plugin\plugin.json "$dst\plugin.json"
Copy-Item plugin\.vibe-plugin\mcp.json "$dst\mcp.json"
Copy-Item plugin\.vibe-plugin\hooks.toml "$dst\ai.mistral.vibe\hooks.toml"
Copy-Item plugin\skills "$dst\skills" -Recurse
```

For a project-scoped install use `.\.vibe\plugins\c3` in a trusted folder instead of `~/.vibe/plugins/c3`. Start a new session (or `/reload-plugins`): the `c3:*` skills load, the `c3` MCP server starts from `mcp.json`, and the `session_start` hook runs `c3 hook --host vibe`, whose `additional_context` is added to the session's next message. Verify with `/plugins` and `/hooks`.

Without a plugin, the same pieces wire from user config: copy the five `plugin/skills/*` directories into `~/.vibe/skills/`, run `vibe mcp add c3 --transport stdio --command c3 --arg mcp`, and add to `~/.vibe/hooks.toml`:

```toml
[[hooks]]
name = "c3-session-start"
type = "session_start"
command = "c3 hook --host vibe"
timeout = 20.0
```

A Vibe reviewer that C3 launches is the separate `vibe` reviewer engine: it starts no MCP server (`VIBE_ENABLE_MCP=false`) and never loads a project-scope plugin (it runs without `--trust`); `c3 mcp` still refuses write tools in a throwaway reviewer worktree even when `C3_CHILD` did not arrive (Vibe passes MCP servers a fixed environment), and the same worktree rule silences the hook and `c3 doctor --fix` and refuses `c3 branches` edits.

### MiniMax Code

MiniMax Code reads plugins from a local marketplace directory (`~/.minimax/plugins/<name>/`): each package root holds `.minimax-plugin/plugin.json` and, at the root beside it, the `*.mcp.json` files and `skills/` directories that manifest names. Assemble the C3 plugin once (from the C3 checkout; `c3` must be on `PATH`):

```powershell
$dst = "$env:USERPROFILE\.minimax\plugins\c3"
New-Item -ItemType Directory -Force "$dst\.minimax-plugin" | Out-Null
Copy-Item plugin\.minimax-plugin\plugin.json "$dst\.minimax-plugin\plugin.json"
Copy-Item plugin\c3.mcp.json "$dst\c3.mcp.json"
Copy-Item plugin\skills "$dst\skills" -Recurse
```

The hooks file is not a plugin field in this build: copy `plugin/hooks/mcode.json` to the project's `.minimax/hooks.json` (or merge its `hooks.SessionStart` entry into the user `~/.minimax/hooks.json`) and enable hooks in Settings. Start a new session: the `c3:*` skills load, the `c3` MCP server starts, and the SessionStart hook runs `c3 hook --host mcode`, whose stdout is added to the session context. Live hook firing was not observable in `mcode 0.8.5` on Windows (the installed bundle carries no hook implementation), so treat it as a host-level check after an update; the skills, the MCP server and `c3 hook --host mcode` work regardless. A MiniMax Code reviewer that C3 launches is the separate role: `C3_CHILD=1` keeps its `c3 mcp` server read-only (ten tools; a write call is refused) even when the child still sees the session's markers before the scrub.

## Running the test suites from a host

The integration tests that read the host start the real binary with every host's markers cleared before they set their own - through `c3_core::host::is_host_marker` where a test reads the host (`CLAUDE*`, `ANTIGRAVITY_*`, `ZCODE_*`, the Grok session and hook names, the Vibe `VIBE_SESSION` / `VIBE_APP_SERVER_*` / `VIBE_INVOCATION_BIN` names, the MiniMax Code `__MAVIS_*` family and `MCODE_*` names, and the Codex, Kimi Code, Qwen Code and Muse names) - so a suite reads the same from a plain shell and from inside any coordinator session, where the markers are simply present in the environment. `crates/c3/tests/scrub_markers.rs` pins the exact-name scrub as a literal list of 59 names (the `__MAVIS_` family is covered by witness names under the prefix).
