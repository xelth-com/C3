# Diff review: the native qwen engine, brought up to 0.2.28 and shown live (branch feat/qwen-native, dc75bdd against main 71a945f)

Read-only. The object is the behaviour of the `qwen` reviewer engine and worker engine. Look at `git diff main...HEAD` without `.collab/`.

What it promises (CHANGELOG, [Unreleased]):
1. A qwen reviewer can only read inside its throwaway worktree: safe mode, plan mode, four read tools, and a guard that stops the turn
   unless the CLI's `init` event shows exactly that, the requested model and no MCP server.
2. Nothing of the reviewed repository or of the user's `~/.qwen` is loaded as configuration, except, in login mode, the user's settings
   file as the lowest layer for the sign-in and the model entries.
3. The key: login mode - C3 never reads it; endpoint mode - named, only in the child's environment, scrubbed from the turn's files.
4. An endpoint that is no plan host is refused unless the roster entry accepts API billing.
5. As a worker (`c3 work`) it needs `--isolate` or `--unrestricted`, has a private home, and resumes after a usage limit.
The other engines behave as in 0.2.28: shared code changed in `engines/subprocess.rs`, `engines/mimo.rs`, `state_dir.rs`,
`consult/orchestrate/*`, `work/engines.rs`, `work/mod.rs`, `providers.rs`, `maintain/*`.

Known limits are listed in the CHANGELOG under "Known limits"; do not report them again unless a sentence there is false.

Please look for, in this order: a way a reviewer turn can write, run or reach the network that the guard lets through; a key reaching a
record, argv or a log; a regression of another engine through the shared code; a turn that hangs, is reported usable without an answer,
or loses its answer; a claim in CHANGELOG, README or docs that the code does not keep. For each finding: file and line, the input or
state, what goes wrong. Report no style.
