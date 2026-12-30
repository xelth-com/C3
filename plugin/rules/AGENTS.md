---
trigger: always_on
paths:
  - "/qwen-code-skips-this-antigravity-rule"
---
# C3 in Antigravity

C3 (`c3` on PATH, MCP server `c3`) is this machine's reviewer bridge and task toolkit. If C3 started you as a reviewer or worker (your prompt says so), this rule does not apply - follow your prompt.

- Consultations and panels: follow the `consult` skill; coordinator-wide rules are the `coordinate` skill. Run `c3 providers --short` before planning reviewers.
- Waiting: run consultations, panels, and `c3 work` directly (without `--detach`) as a background `run_command` with `NotificationTimeoutSeconds`, then end the turn; you are woken when it exits. On Windows, Antigravity's `run_command` Job object kills `--detach` children when the command returns (if using `--detach` on Unix or via `c3_panel` MCP, wait with `--wait` as a background `run_command`). Do not poll in a loop and do not set cache-warming timers. Use `--status` for a one-off look.
- Live-member rule: while an `agy` or `muse` reviewer runs, write nothing in the working tree or the collab directory and run no git command.
- Workers: a roster model through `c3 work` (near-free: `--provider meta`; ordinary coding: the GLM/DeepSeek endpoint workers; complex: `openai :: gpt-6.2-sol`), or the host's own subagents. Brief once, precisely; verify the report yourself.
- Finishing: commit only through `c3 finish` (or the `c3_finish_task` tool); name every new file with `--add <path>`, an untracked file nobody named is left out and listed; a blocked task is `c3 fail`. Never push unless the operator asks.
- Terminal sandbox: if `c3` or `agy` fails with "Access is denied" under `~/.gemini/antigravity-cli`, the terminal sandbox blocked it - report it to the operator; do not work around it.
