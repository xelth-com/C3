# `c3 consult` — per-engine contracts

The engine section of the `consult` skill's `reference.md`, moved here unchanged: how each `--engine` is driven, wired, isolated and parsed.

## Engines (`--engine`)

Omitted, the engine comes from the roster entry, else `codex`. `--engine-exe <path>` names
a non-codex launcher (env `CODEX_CONSULT_AGY_EXE` / `CODEX_CONSULT_MUSE_EXE` / `CODEX_CONSULT_VIBE_EXE` / `CODEX_CONSULT_MCODE_EXE` / `CODEX_CONSULT_ZCODE_EXE` / `CODEX_CONSULT_MIMO_EXE`).

- **`codex`** (default) — `codex exec` against the ChatGPT plan or any `[model_providers.<name>]`
  table (z.ai GLM, Xiaomi MiMo, any Responses-API provider).
- **`agy`** — Gemini through Google's Antigravity CLI. `--provider` is a free label (e.g.
  `gemini`), `--model` the full id with its tier (`gemini-3.8-flash-high`); no effort is sent,
  default mode `new`; `fork`, `--sandbox workspace-write`, `--codex-config` and
  `--schema-transport output-schema` are refused. Files `handoffs/<NN>-agy-<slug>.*`.
  `--denial-retry 0|1` (default 1): one more turn when a tool was auto-denied and the turn
  produced nothing.
- **`claude`** — Claude Code headless with the read tools only (Read, Grep, Glob). Since 0.3.1 every turn runs in
  a throwaway worktree of HEAD (before: only `diff-review` and `acceptance`), so uncommitted changes are not
  there: commit first, or hand them over with `--diff HEAD`. A thread that ran in the live checkout is not continued.
  `codex`, `muse` and `grok` read the live checkout; the reply file names the tree for every engine.
- **`muse`** — Meta's Muse Code CLI (Muse Code subscription). Three models, in priority order:
  `muse-spark-1.3-contributor` is the default - coding work and keeping a line of thought,
  everyday reviews where a second opinion is all that is needed; `muse-spark-1.3` only when the
  contributor model is down or refused; `muse-wonder-1.0` ONLY for hard reviews and consilia
  (a weighty roster seat, or an explicit `--provider meta --model muse-wonder-1.0`) - the Muse
  allowance is shared, and the contributor's turns must survive. Effort
  goes as the reasoning effort, default mode `new`, files `handoffs/<NN>-muse-<slug>.*`,
  `--max-model-steps <n>` caps its model steps. Refused while `META_API_KEY`/`MODEL_API_KEY`
  is set (would bill per token) and while no oauth sign-in is established — the user signs in
  themselves (`muse login`); never read `~/.config/muse/auth.json`.
- **`grok`** — xAI's Grok Build CLI on the SuperGrok subscription, read-only (tool allowlist
  `read_file,list_dir,grep`, MCP gateways and write/shell tools removed, `--permission-mode dontAsk`,
  no web search). Models `grok-4.7` (default), `grok-4.7-build-fast`, `grok-4.6`, `grok-4.5`;
  effort goes as `--reasoning-effort`; the thread id is read from grok's `end` event and resumed
  with `--resume`; files `handoffs/<NN>-grok-<slug>.*`. The tree check only WARNS. `XAI_API_KEY` /
  `GROK_CODE_XAI_API_KEY` are stripped from the child (they would bill the API per token) unless
  `C3_GROK_ALLOW_API_KEY=1`; `c3 providers` names the billing route. Also a worker, in a worktree of its own (`c3 work --isolate`).
  **Read scope:** the read-only tools are NOT confined to the repository - grok can read any path
  its user account can, e.g. a sibling worktree (`../<repo>-wt-<branch>`) or `~/.cargo/registry`
  (observed live, 2026-11-15). That is by design: no restriction is applied, a review may follow a
  dependency or a branch checked out next door. Do not brief grok with anything outside the
  repository you would not show it, and do not take "it read only the repository" for granted.
  The reply schema travels in the prompt (`prompt-only`, the default since 0.2.4;
  `--schema-transport native` passes `--json-schema` for one run): with the native flag Grok's
  opening remark came out as a schema-shaped placeholder answer that ended the turn before any file
  was read.
  On EVERY non-raw purpose a primary grok turn that answers with zero tool calls read no file, so
  rather than failing at once the bridge INSISTS: it asks again in a NEW grok conversation (the
  whole original prompt with one insisting line in front; kimi resumes the same thread), up
  to `CODEX_CONSULT_READ_INSIST` times (default 2; `0` disables = fail at once). A re-ask that reads
  (tool calls > 0) makes its reply the primary reply (usable); if every re-ask still reads nothing
  the guard failure stands (class `capability`, no provider outage) with ` after N re-asks`. The
  handoff header records `Read insist: <n> turn(s), tool calls 0 -> <k>` and the ledger entry gets
  `read_insist: {attempts, final_tool_calls, new_conversation}`. A re-ask that read and then died
  (no final answer, non-zero exit, timeout) ends the run under its own failure, named
  `read-insist attempt N after a zero-tool primary; K tool calls`, with its stream as the events
  file and its salvaged text as the reply. The failure wording and re-ask text depend on the
  purpose: the four review purposes (`acceptance`, `core-contract`, `diff-review`, `checkpoint`) say
  "a <purpose> review must read the code" and the re-ask names `git diff`; every other purpose says
  "it cannot have read the brief" and the re-ask says to open the brief. The review prompt also
  carries one mandatory-tool-reading sentence (grok/kimi); every other non-raw grok prompt carries a
  "Reading duty" paragraph (open the brief, then the files it names). The brief is ALWAYS referenced
  by path for a non-raw grok turn, never inlined - inlined, grok answered from the brief alone and
  invented code and line citations (live test, grok-4.7); by reference it opens the brief and reads
  (5+ tool calls). `raw` grok consultations keep the inline and are exempt on non-review purposes.
- **`kimi`** — Moonshot's Kimi CLI (`kimi -p <pointer> --output-format stream-json`) on the Kimi
  Code plan (managed oauth). Models `kimi-code/k3` (default), `kimi-code/k3-256k`,
  `kimi-code/k3.1-pro`, `kimi-code/k3.1-pro-highspeed`, `kimi-code/k3.2-flash` (the newest, 1M context),
  `kimi-code/kimi-for-coding`, `kimi-code/kimi-for-coding-highspeed` (the ids kimi's `config.toml` declares). The
  full assembled prompt is written to a temp file; the argv carries only a short POINTER to it
  (`-p "Your brief is the file <abs>. Read it completely first …"`), which keeps a large review
  prompt off the Windows command line (refused over 30000 argv chars, class `capability`). The reply
  is the final assistant `content` line, the schema is PROMPT-ONLY (kimi has no schema flag), the
  effort travels as `KIMI_MODEL_THINKING_EFFORT` in the child's environment: one of the levels kimi's
  `config.toml` lists for the model (`support_efforts`), the highest for a reviewer; a model without
  them is sent none, and a `--native-effort` it does not list is left out with a warning. The session id (`session_<uuid>`) is
  read from the `session.resume_hint` line and resumed with `-S <id>`; files
  `handoffs/<NN>-kimi-<slug>.*`. **Write isolation:** kimi `-p` has NO tool-restriction flag
  (`--yolo`/`--auto`/`--plan` all refuse to combine with `--prompt`) and CAN write, so every kimi
  turn runs with its cwd set to a throwaway detached git worktree of HEAD (removed after the run; the
  handoff header's `Isolation:` line records the path and HEAD sha, and notes when the main tree was
  dirty at launch). The brief is copied into that worktree at its repo-relative path (an untracked
  brief of a new task too); a brief that is neither committed at HEAD nor copyable (a relative path
  that leaves the repository) refuses the seat BEFORE launch with `the kimi seat is not usable: the
  brief ...` - a preflight-class refusal, so a panel re-seats it from its reserve. When the live tree
  is dirty, the prompt itself names the uncommitted paths (at most 20, then `(+N more)`) the reviewer
  cannot see as they are. The strict tree check on the MAIN tree stays as the second guard: any
  working-tree or collab change there FAILS the run (stricter than grok/muse, which only warn). The
  same zero-tool-call review guard as grok applies on the reviewing purposes, including the
  read-insist re-ask (`CODEX_CONSULT_READ_INSIST`) before the guard fails. Also a worker, in a worktree
  of its own (`c3 work --isolate`).
- **`vibe`** — Mistral's Vibe CLI (`vibe --prompt-file <path> --output streaming --output-dir <dir>
  --approval-policy ask --enabled-tools read_file`; no `--trust`, no `--auto-approve`) on the Mistral Vibe Pro plan (`~/.vibe/auth_mechanism.json` or
  `MISTRAL_API_KEY`). Supports Mistral's own models (`mistral-large-4`) and Mistral-hosted
  third-party models (`deepseek-v4-1-flash-1017`, `zai-glm-5-3*`). Schema is `prompt-only`;
  effort uses `vibe-v1` (`low`/`high`, mapping `medium` and `xhigh` to `high` because hosted
  DeepSeek/GLM models reject `medium`; `max` becomes the top level Vibe's own catalog,
  `~/.vibe/model_catalog_cache.json`, names for the model, else `high`). Usage (`input_tokens`, `cached_input_tokens`,
  `output_tokens`) is read from `export.json`; session `sessionId` UUID is resumed with `--resume`
  (`--model`/`--thinking` are new-session-only flags in Vibe and omitted on resume); files
  `handoffs/<NN>-vibe-<slug>.*`. **Write isolation:** runs in a throwaway git worktree of HEAD,
  read-only by an allow-list: `read_file` is the only tool (no shell), the environment holds system
  variables, `MISTRAL_API_KEY` and `VIBE_HOME` only, MCP and web are off and reads stay in the worktree, so a
  range named in the brief needs `--diff`; no project plugin loads (no `--trust`). `tree_check` fails any
  worktree or `.collab` modification. Enforces the zero-tool review guard on reviewing purposes plus `read-insist`. Also a worker, in a worktree of its own (`c3 work --isolate`).
- **`mcode`** — MiniMax Code CLI (`mcode exec --model minimax/<id> --output-format stream-json --input -`)
  on MiniMax M Plan (`mcode login` or `MINIMAX_API_KEY`). Models `MiniMax-M4`, `MiniMax-M3.1-Flash`.
  Prompt rides on stdin; schema is `prompt-only` (raw `JSON.parse` on `--output-schema` rejects fenced
  markdown); effort uses `mcode-v1` (`low`/`medium`/`high`/`xhigh`/`max` -> `--effort`); session `mvs_*`
  resumes with `--session`; files `handoffs/<NN>-mcode-<slug>.*`. **Write isolation:** per-turn
  `--config` restricts tools to `[read, grep, glob]` with `--no-ptc` inside a throwaway git worktree
  (`tree_check` fails any worktree or `.collab` modification). Enforces the zero-tool review guard plus
  `read-insist`. Also a worker, in a worktree of its own (`c3 work --isolate`). The CLI's own upload of session steps to MiniMax
  is off in every reviewer and worker turn C3 starts (`MCODE_DISABLE_EVAL_CAPTURE=1`; a value you set yourself stays; the `--version` probes start no session and are left alone).
- **`zcode`** — ZCode GLM CLI (`zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --output-format stream-json -p <pointer>`)
  on Z.ai GLM Coding Plan (`ZAI_API_KEY` or `~/.zcode/v2/credentials.json`). Models `GLM-5.4`,
  `GLM-5.3-Flash`. Prompt rides in a temp file referenced via `-p`; schema is `prompt-only`; model and
  `reasoningLevel` (`zcode-v1`: `low`/`high`/`max`) travel via ephemeral `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE`
  (injected after host-marker scrubbing; owner-only file in `<codex home>/c3/zcode-prov`); session `sess_*` resumes with `--resume`; files
  `handoffs/<NN>-zcode-<slug>.*`. **Write isolation:** runs in a throwaway git worktree with write/shell
  tools disallowed (`tree_check` fails any worktree or `.collab` modification). Enforces the zero-tool
  review guard plus `read-insist`. Also a worker, in a worktree of its own (`c3 work --isolate`).
- **`mimo`** — Xiaomi MiMo Code CLI (`mimo --print-logs --log-level WARN run --format json
  --title c3-<consultation id> -m <provider>/<model> [--variant e] [-s <session>]`), the prompt on
  stdin, on the Xiaomi MiMo Token Plan. Two auth modes: `login` (the DEFAULT) is the CLI's own
  sign-in (`mimo providers login` - the USER signs in, c3 never handles a credential and the child
  gets NO key variable); a signed-in run uses a built-in Token Plan provider (`-m
  xiaomi-token-plan-<region>/mimo-v2.6-pro`; any model id of the shape
  `mimo-v<major>.<minor>[-<suffix>]` passes, an unknown one fails `Model not found`). The provider
  is the roster entry's `ext.c3.login_provider` (`xiaomi-token-plan-<region>`; another id only with
  `"api_billing": "accepted"`), else the ONE Token Plan provider `mimo models` lists (no model
  request, no account data; once per process; a dry run shows `xiaomi-token-plan-<region>`):
  several refuse before launch naming that key, none is an `auth` failure with the sign-in step.
  `endpoint`
  (explicit only: `"auth": "endpoint"` + `endpoint {base_url, env_key}`, or `--base-url` +
  `--key-env`) puts one provider `c3-mimo` in the inline `MIMOCODE_CONFIG_CONTENT` with
  `apiKey: "{env:<NAME>}"` - the key is named, never written. Models take no effort levels
  (`--variant` is accepted and silently ignored). The stream is `step_start`/`text`/`tool_use`/
  `step_finish`/`error` JSONL (exit 0 for in-run failures: the `error` event and the stderr log
  lines carry them); usage comes from `step_finish`'s `tokens`; the session id (`ses_*`) is bound
  to the throwaway worktree and resumed with `-s`; a resumed turn's stdout is often EMPTY - the
  outcome then comes from `mimo export <session>`. Files `handoffs/<NN>-mimo-<slug>.*`.
  **Write isolation:** every turn runs in a throwaway git worktree under a deny-by-default
  `MIMOCODE_PERMISSION` (read, glob, grep only - the write/edit/bash/web/task/skill/MCP tools are
  not even offered, and are denied by name too) and 16 `MIMOCODE_*` isolation switches (no project
  config, plugins, skills, Claude Code imports, checkpoints, provider env keys, git or cron);
  `HOME` and mimo's managed-config folder (Windows: also `ProgramData`, `ALLUSERSPROFILE`) point
  into c3's private home, so the CLI's `~/.mimocode` and `%ProgramData%\opencode` layers (read
  regardless of `MIMOCODE_HOME`, measured to widen the permission) never load; anything at
  `mimo-home/.mimocode`, `/managed` or `/programdata` (mimo never creates them) or a link at
  `mimo-home/config` stops every mimo start. The login route shares exactly
  one file of the user's home - the sign-in `auth.json`, reached through a file link in c3's private
  mimo home (`<codex home>/c3/mimo-home`) that exists only while a mimo process runs under the home
  lock (removed on every exit; a crashed run's leftover goes before any later mimo process - the
  harness and `c3 maintain` version probes included - or at the sign-in check;
  `export`/`session list` run without it); c3 reads only each entry's type in the sign-in file, to
  refuse a remote configuration; never a key or token - and nothing else of the user's home loads.
  A refusal shows entry names and type values, truncated; never a credential field.
  When the link cannot be made (a hard link joins two names on ONE volume) the
  login turn is refused before anything starts - move the codex home to the sign-in's volume, or
  use `"auth": "endpoint"`; c3 never runs a mimo turn in the user's own mimo home (its global
  config could widen the child - measured). A sign-in naming a remote configuration (`mimo
  providers login <url>`, type `wellknown`), an entry of a type other than `api`/`oauth` or a name
  twice in one object is refused before any link and any mimo process; a link or junction at c3's
  `mimo-home/data`, or an existing `mimo-home` or `data` that is not private (empty or not - c3
  never adopts them, it uses a private one or creates its own), stops the turn too. Two
  mimo processes on one home collide on its SQLite database, so mimo members are one
  scheduling group and a turn holds the home's lock. Enforces the zero-tool review guard plus
  `read-insist`. Also a worker, in a worktree of its own (`c3 work --isolate`).
- **`qwen`** — Alibaba Qwen Code CLI (`qwen -o stream-json --safe-mode --approval-mode plan --exclude-tools
  ... -m <model>`, `--session-id <uuid>` or `--resume <uuid>`), the prompt on stdin, on an Alibaba Token
  Plan or Coding Plan. The model is required (`qwen4-max`, `qwen3.8-flash`, another id the plan serves);
  schema `prompt-only`; effort `qwen-v1` (`low`/`medium`/`high`/`xhigh`/`max` in c3's settings layer; the
  CLI takes the nearest level the model has). Two auth modes: `login` (the DEFAULT) is the CLI's own
  sign-in (the USER runs `qwen` and `/auth`): the CLI reads the user's settings file as its lowest layer,
  c3 reads only its version, the sign-in type and each model entry's id, key variable NAME and host, and
  the child gets NO key variable. It runs on measured CLI versions only (0.29.x, 0.31.x) and on a
  settings file at `$version` 4; a turn during which that file changed fails. `endpoint` (explicit only:
  `"auth": "endpoint"` + `endpoint {base_url, env_key}`, or `--base-url` + `--key-env`) names the
  variable in c3's own provider entry and works with any CLI version. A host that is no plan host needs
  `"api_billing": "accepted"`. **Write isolation:** a throwaway git worktree, a private home
  (`<codex home>/c3/qwen-home`), no trusted folder, and only `read_file`, `grep_search`, `glob`,
  `list_directory` offered; c3 checks the turn's first event (tools, MCP servers, model, mode) and stops
  a turn that offers anything else. A `settings.json`, `.env`, `.qwen`, `.agents`, `QWEN.md` or
  `AGENTS.md` in that home (the CLI never makes them) stops every start. One turn at a time per home, so
  qwen members are one scheduling group. A `glob` may list file NAMES outside the worktree; reading there
  is declined. The CLI repeats a request after a 429 or 5xx by itself for some minutes (a killed turn says
  so). A used-up plan is class `quota` with its reset time; before that no allowance is shown. Files
  `handoffs/<NN>-qwen-<slug>.*`. Enforces the zero-tool review guard plus `read-insist`. Also a worker,
  in a worktree of its own (`c3 work --isolate`).
- **`http`** — an OpenAI-compatible `chat/completions` request built from a reviewer pack; no
  CLI, no subscription, no tools (OpenRouter by default). Wired via `setup-providers` section
  4b (`ext.c3.reviewers`). The key is read from an environment variable the user sets, bound to
  the one host it belongs to; a custom endpoint needs `C3_KEY_<HOST>`. See `setup-providers`.

**Live-member / read-only-by-evidence rule.** An `agy` or `muse` run FAILS (agy) or WARNS
(muse) if the working tree or the collab directory changed during it — do not edit the
repository or run another consultation here while one runs. `http` is write-disabled and only
warns. This binds workers too (see the `coordinate` skill). agy fails only on evidence from its
own tool log: a tool step that names a path, file, directory or command and is not a known
reader (`read_file`, `view_file`, ...), or one whose parameters were not logged. Its `finish` step
(the reply hand-over) and a tool given no path or command are not writes. When agy's reply is
complete and schema-valid, a change its log does not explain is a WARNING (`... - reply kept`):
the ledger entry and the scoreboard mark are written. `c3 providers` shows, per reviewer over 14
days, `usable / failed with a reply / failed without a reply` (`--json`: `reply_outcomes`), so a
reviewer whose "failures" kept a reply is visible before it is dropped from the roster.

A reviewer killed on its timeout gets ONE continuation turn on its own thread
(`--continue-sec`); its salvaged partial is `handoffs/<NN>-<engine>-<slug>.partial.md` and the
summary prints the exact `--mode resume` command. **A timed-out reviewer is resumed, not
re-asked from scratch.** Skip a *rating* when a timeout or plan limit killed it; resume instead.
