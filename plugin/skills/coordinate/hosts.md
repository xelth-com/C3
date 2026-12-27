# Hosts: waiting, compaction, and what C3 removes from a child

The details behind `SKILL.md`, one paragraph per host. Read your own.

## Codex CLI

Start a long consultation or worker with `--detach` and keep the task and detach id. Run the printed `--wait` command with `--wait-timeout-sec <seconds>` below the shell command's timeout. Collect the result in the current turn. A later shell call can reconnect with `--status --id <id>`. The operator can use `/compact` interactively.

Use the CLI's `c3 consult --detach` for long reviews. In a live Gemini review, the Codex MCP client timed out after 300 seconds while C3 continued and later recorded the verdict. If an MCP call times out, check the task's `sessions.json` and reply under `handoffs/` before retrying.

## Other hosts

- **In Antigravity:** the plugin rule (`rules/AGENTS.md`) and the session-start line give the waiting means; workers are `c3 work` or the host's subagents.
- **In Kimi Code:** start `c3 consult --detach` in Bash and let it return. For a completion signal, run `c3 consult --task <task> --wait --id <id> --wait-timeout-sec <seconds>` with Bash `run_in_background=true` (bounded below the task timeout); Kimi notifies when the background task completes. `--status` is for one-off checks only, never a polling loop or cache-warming timer. `/compact` is available.
- **In Qwen Code:** run the consultation, panel or `c3 work` as a background task (`run_shell_command` with `is_background: true`); a `<task-notification>` wakes you when it exits — that is the real signal. Before ending the turn, arm a fallback `loop_wakeup` (`delaySeconds` 1800, a `/loop` prompt naming what to check); at the wake do one small read (`c3 consult --task <task> --status`) and re-arm only while work runs. Do not poll in a tight loop. A `--detach` child survives the command's exit (verified live on Windows; its own process group on Unix) but sends no task-notification: arm the `loop_wakeup` and read `--status` at each wake. Compaction is `/compress`; the R30 hint names it and the hook re-hydrates on the `compact` source.
- **In Muse:** there is no SessionStart hook; `AGENTS.md` and this skill give the waiting means. Run `c3 consult` / `c3 work` without `--detach` as a background shell command — Muse delivers its completion, then end the turn. A `--detach` run survives the command that starts it (it ends with the Muse session's Job; the bridge prints a note), but nothing delivers it — track it with `c3 consult --task <task> --wait --id <id>` in a background command or check `--status`. No `ScheduleWakeup`, no `/compact`, no polling loop.
- **In Z Code:** run `c3 consult` (or `c3 work`) with the Bash tool's `run_in_background` and end the turn; Z Code calls you back when the command exits. A detached run is collected the same way: `c3 consult --task <task> --wait --id <id>` as a background command, or `--status` for a one-off look. A `--detach` child outlives its command and ends with the Z Code app. No `ScheduleWakeup`, no timer, no polling loop. Compaction is `/compact`, and the SessionStart hook fires on its `compact` source too.
- **In Grok CLI:** background command (`block_until_ms` 0), not `--detach`; no polling
- **In Vibe:** background shell command (`background = true`), not `--detach`; a `--detach` child outlives its command but is not delivered - `--status` or `--wait` as a background command; no polling
- **In MiniMax Code:** background shell task (`run_in_background`), not `--detach`; a `--detach` child outlives its command but wakes nobody - `--status` or `--wait` as a background task; no polling
- **In Antigravity, Kimi Code (`.kimi-plugin/KIMI.md`), Qwen Code (`QWEN.md`), Z Code (`AGENTS.md`, the only instruction file it reads)
  and Vibe** the session-start line gives the waiting means too. Workers are `c3 work` or the host's own subagents
  everywhere; the tiers of `SKILL.md` exist in Claude Code (in Z Code when they are defined for its Agent tool).

## Claude Code

- *Long suites and the memory reaper.* Claude Code stops background shells under memory pressure, so a `FAILED` line - or a log that just ends - in a partial background log can be that kill, not the code: run a long suite in the foreground, one test binary at a time, or start Claude Code with `CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1`.
- *Keep the prompt cache warm.* After the cache's lifetime the next request re-writes the whole context, so a large context must not go cold by oversight. A `Monitor` or a background wait is the primary signal; `ScheduleWakeup` is the heartbeat - 30 minutes (1800 s), armed at the first delegation or wait of the session and kept while work goes on. Every wake: small reads only (a state file's tail, `c3 consult --task <task> --status`); one line when nothing finished. Anything finished or needing action is activity: act, and the idle count restarts.
- *Idle:* idle wake 1 - one line in the state file ("idle since <time>"); idle wake 2 - write the handover on disk, stop the wakeups, and tell the operator in one line the cheap ways back: a fresh session from the state file; `/compact` is the operator's to run.
- *Compaction* only at a wave boundary (the report is read, the state is on disk) and only while the cache is warm. The agent has no means to compact itself: while work runs, keep the context warm however long the wait; when idle, hand over as above.
- *(R30) The bridge marks the boundary and re-hydrates where the host supports it.* Right after a detached launch (`c3 consult --detach`, `--panel --detach`, the MCP `c3_panel` tool) the bridge prints one `compact now (wave boundary): /compact keep the task ..., the detach id ... and the coordinator record; then \`c3 consult --task ... --status --id ...\` on wake` line to stderr — the one safe point to compact, with the background already spawned. Run that `/compact` keeping exactly the task, the detach id and the coordinator record. In Claude Code the next SessionStart hook fires on the `compact` source and prints the recovered coordinator identity and detached runs. Z Code does the same through its own SessionStart context. Kimi Code prints the hint but has no `compact` source: after compaction, re-read this skill and resume with the recorded status command.

## What C3 removes from a child, and the coordinator record

- The coordinator's session identity never reaches a reviewer child. `c3` scrubs the host
  markers (`CODEX_SESSION_ID`, the `CLAUDE_CODE_*` session ids, the messaging socket and token,
  `CLAUDE_PID`, `CLAUDE_EFFORT`, `KIMI_CODE_SESSION_ID`, `KIMI_CODE_WORKSPACE_ID`,
  `CLAUDE_PROJECT_DIR`, `CLAUDE_SESSION_ID` (Z Code's Claude Code spellings), every `CODEX_SANDBOX*`, every `ZCODE_*`, every `ANTIGRAVITY_*`, the bare `QWEN_CODE`
  flag, every `QWEN_CODE_*`, the Muse session ids `MUSE_SESSION_ID` / `MUSE_THREAD_ID` /
  `MUSE_TOOL_USE_ID`, `GROK_SESSION_ID` / `GROK_AGENT`, the Vibe names `VIBE_SESSION` /
  `VIBE_APP_SERVER_BIN` / `VIBE_INVOCATION_BIN`, and the MiniMax Code names
  `__MAVIS_MCODE_TOOLS_*` / `__MAVIS_RUNTIME_MANAGED` / `MCODE_AUTH_*` / `MCODE_CONFIG_DIR` /
  `MCODE_REGION` / `MCODE_EXTRA_HEADERS`) from every reviewer CLI, worker CLI and launcher probe. The ledger records
  the removed NAMES in `child_env_scrubbed`, never a value. The operator's own settings,
  `AGY_ACCOUNT`, the plugin roots and provider keys (`ALIBABA_API_KEY`,
  `ZAI_API_KEY`, ...) are kept - for Z Code the rest of the Z.ai
  configuration too (`ZAI_BUSINESS_BASE_URL`, `ZAI_OAUTH_*`); Kimi's and Muse's
  scrubs are exact-name only (`KIMI_CODE_HOME`, `KIMI_PLUGIN_ROOT`, `KIMI_CODE_TRUST_WORKSPACE`,
  `KIMI_VERSION`, and `MUSE_RELEASE_INFO` survive).
- The coordinator's identity is recorded once per run in the ledger `coordinator`
  `{provider, model, engine, host, source}`. `host` is `claude-code`, `antigravity`, `kimi-code`,
  `codex`, `qwen-code`, `muse`, `zcode`, `grok`, `vibe`, `mcode`, or `unknown` (override with
  `C3_HOST=claude-code|antigravity|kimi-code|codex|qwen-code|muse|zcode|grok|vibe|mcode|unknown`). A live Z Code
  session is recognised first, whatever other markers it inherited. Set `CODEX_CONSULT_COORDINATOR` to `<provider> :: <model>`
  (optionally ` [<engine>]`), a roster position `#<n>` or a provider label to name the
  coordinator's own model; a reviewer the bridge seats that IS your model gets a warning (never a
  refusal), an unparseable value is refused. The value also decides your lab: the draws skip reviewers of
  that lab unless `--require`, `--provider` or `--model` names one (unset: in
  Claude Code and Antigravity the lab of the model the session's journal or transcript names, else the host's
  own lab; on a weighty purpose a senior family of that lab may sit). Keep the operator's value
  when it is set — do not guess your own.
