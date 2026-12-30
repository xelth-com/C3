# C3 in Kimi Code

C3 (`c3` on PATH, MCP server `c3`) is the reviewer bridge and task toolkit. If C3 started you as a reviewer or worker (your prompt says so), this coordinator rule does not apply: follow that prompt.

- Consultations and panels: follow the `c3:consult` skill; coordinator-wide rules are the `c3:coordinate` skill. Run `c3 providers --short` before planning reviewers.
- Waiting: start reviews with `c3 consult --detach`, record the task, detach id and status command, then end your turn. Use `--status` for a one-off non-blocking check. For an automatic completion signal, run a bounded `c3 consult --task <task> --wait --id <id> --wait-timeout-sec <seconds>` as a background Bash task; Kimi Code notifies you when that task completes. Do not poll in a loop and do not schedule cache-warming timers.
- Compaction: `/compact` only at a wave boundary, after the detach record is on disk. Kimi Code has no compact-source SessionStart event, so do not rely on compact-specific hook rehydration. Resume from the recorded detach id and status command.
- Live-member rule: while an `agy` or `muse` reviewer runs, write nothing in the working tree or collab directory and run no git command.
- Workers: use `c3 work` or the host's subagents. Brief once, precisely; verify the report yourself.
- Finishing: a coordinator commits only through `c3 finish` (or the `c3_finish_task` tool); name every new file with `--add <path>`, an untracked file nobody named is left out and listed; a blocked task is `c3 fail`. Never push unless the operator asks. A worker never commits or calls finish/fail.
- Reviewer isolation: C3 launches `kimi -p` reviewers only in throwaway worktrees with `C3_CHILD=1` and session markers scrubbed. The reviewer prompt requires read-only work, and C3 fails a run whose worktree changes. Inside such a child, C3's MCP server exposes only read-only tools and refuses mutations.
