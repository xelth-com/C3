# C3

**One AI writes your code. C3 brings in the others.**

## For humans

C3 is a small program that your coding assistant uses to work with AI models from other labs, on the
subscriptions you already have. You talk to your assistant as before; it runs C3 for you. The name
stands for **C**laude **C**odex **C**onsult: it began with Claude asking Codex for a second opinion.

- **A second opinion.** Models from other labs read your code and say what they think, one alone or
  several as a panel. Reviewers only read; your assistant checks what they say and decides.
- **Workers that spare your main subscription.** When your best model is near its limit, an ordinary
  coding task goes to a cheaper one. It can work in a separate copy of the project; its work comes into
  your files when it is applied, and that can be undone. The copy is a folder of its own, not a locked
  room: commit what you want to keep before a worker starts.
- **An eye on the limits.** C3 reads how much of each plan is used and chooses accordingly.
- **Everything is a file.** Questions, answers and findings lie next to your code.
- **One page to look at.** `c3 dashboard` shows what each model used, which limits will last and what runs now.

It works from Claude Code, Codex, Antigravity, Kimi Code, Qwen Code, Muse, Z Code, Grok, Mistral Vibe
and MiniMax Code, on Windows and Linux. **To start,** tell your assistant: *"Install C3 from
github.com/xelth-com/C3 and set it up with me."*

**Good to know:** the labs you choose get to see the code they review. C3 sends anonymous usage counts and
in return uses what all installations together learned about each model; `CODEX_CONSULT_TELEMETRY=off`
stops both. More: <https://xelth.com/C3/>. MIT license.

---

## Not for humans

From here on this file is the reference for the AI agent that installs, runs or changes C3. It is
exact and long; read the section you need.

| You want to | Read |
| --- | --- |
| install C3 and wire it into a host | [Install](#install), [plugin/README.md](plugin/README.md), [docs/hosts.md](docs/hosts.md) |
| ask for a review or run a panel | [Reviews and panels](#reviews-and-panels) |
| know what a reviewer engine does and needs | [Engines](#engines) and the sections after it |
| give a coding task to another model | [Worker runs](#worker-runs-c3-work), [docs/work-mode.md](docs/work-mode.md) |
| understand who is seated and why someone is out | [Quota windows and the reading budget](#quota-windows-and-the-reading-budget) |
| show the user spend, limits and running work on one page | `c3 dashboard`, [docs/dashboard.md](docs/dashboard.md) |
| see what leaves the machine | [Telemetry](#telemetry-on-by-default-off-with-one-line) |
| keep C3, the CLIs and the model ids current | [Updating C3](#updating-c3), [Keeping the reviewer CLIs current](#keeping-the-reviewer-clis-current) |
| know what C3 writes into a repository | [The project folder `.c3/`](#the-project-folder-c3), [Branches and worktrees](#branches-and-worktrees) |
| build or change C3 | [Build](#build), [docs/DESIGN.md](docs/DESIGN.md), [CHANGELOG.md](CHANGELOG.md) |

### What C3 is

One Rust binary, `c3`, plus thin host plugins that hold skills and hooks and no logic of their own.

- The **coordinator** is the session that runs C3: it writes the briefs, judges the replies, decides.
- A **reviewer** is a model from the **roster** (`<codex home>/codex-consult-roster.json`) that answers a brief
  read-only. A **panel** is several reviewers on one brief, at most one per lab.
- A **worker** is a roster model that writes code for a brief (`c3 work`).
- The **record** lies in `.collab/<task>/`: the brief, the reply verbatim, the ledger
  `sessions.json`, the **findings** with ids and statuses, and the worker runs. C3's own project
  files lie in `.c3/`.

C3 never creates, prints, stores or commits a key: every vendor CLI keeps its own sign-in, and a key
for an endpoint is read from the environment variable the roster names.

### Where C3 comes from

C3 is the further development of
[`claude-codex-consult`](https://github.com/xelth-com/claude-codex-consult), a PowerShell plugin with
which Claude Code consulted Codex and, later, other reviewers. C3 took over its way of working (a
brief, a verbatim reply, a ledger, findings with ids) and replaced the scripts by one typed binary.
It can read the task history the plugin left in `.collab/`. Since then it has gone its own way:

- ten coordinator hosts instead of one, and an MCP server (`c3 mcp`) for those that use MCP;
- reviewers through the labs' own CLIs, and any OpenAI-compatible API through packs (`http`);
- workers that write code, isolated, with apply and revert, a check gate and a board;
- a draw of the reviewers by what is left of each plan;
- weekly updates of the vendor CLIs and model ids, with a smoke test and a rollback;
- project state, hand-off snapshots, branch records, and an optional code index.

New work happens here. Names that still begin with `CODEX_CONSULT_` come from the plugin and stay
valid. The records of the port are in `docs/port/`; they are history, not a description of today's C3.

### Install

```sh
cargo install --git https://github.com/xelth-com/C3 --locked c3-cli   # or --path crates/c3-cli
c3 --version
c3 providers          # who can review right now, and what is left of each plan
```

There are no prebuilt binaries: a Rust toolchain is needed. Put `c3` on `PATH` or name it in `C3_EXE`.
Then add the host plugin from a checkout; for Claude Code:

```sh
claude plugin marketplace add <path to the C3 checkout>
claude plugin install c3@c3
```

The other nine hosts have their own steps in [plugin/README.md](plugin/README.md) and
[docs/hosts.md](docs/hosts.md). The Claude Code plugin does not enable the `c3 mcp` server, because
its skills already cover the surface; add it with a `.mcp.json` in the repository if you want it
(`docs/port/mcp.md`). Reviewers are wired with the skill `setup-providers`: the USER signs in to each
vendor CLI or sets the key variable; an agent never handles a credential.

### Reviews and panels

```sh
c3 consult --task <slug> --brief <file> --purpose diff-review --diff <range>        # one routed reviewer
c3 consult --task <slug> --brief <file> --purpose decision --panel --detach         # a panel, in the background
c3 consult --task <slug> --status | --wait                                          # 0 done, 1 failed, 2 running, 5 a required one missing
c3 consult --task <slug> --cancel --id <id> [--member <NN>]                         # end a detached run, or one member
c3 findings --task <slug>                                                           # what they found
c3 findings --task <slug> --rate <n> --useful yes|partly|no                         # rate each reply once read
```

- **Purposes:** `framing`, `decision`, `checkpoint`, `diff-review`, `core-contract`, `acceptance`,
  `stuck`, `chore`. The purpose sets the panel size (decision 3, acceptance 4, stuck everybody; else
  `--panel-size`) and what the reviewer is told to look for.
- **Who is asked:** without `--provider` the seat is drawn from the roster, with better chances for a
  plan that has more budget left; `--require "<provider> :: <model>"` seats one by name. `--dry-run` prints the
  decision and the command and starts nothing.
- **What they see:** a throwaway worktree of HEAD without your uncommitted changes; `codex`, `muse` and
  `grok` the live checkout; an `http` reviewer a redacted pack instead of tools. The reply file says which.
  `--rev` reviews a given commit in a throwaway worktree, `--diff` writes the patch, redacted, beside
  the brief and tells the reviewer to read it (an `http` reviewer gets it in its pack).
- **Keys:** tracked files that hold a key are named before the reviewer starts, and secret-shaped values
  are taken out of the run's files at its end (also the values of your key variables, pieces of them from
  16 characters on, and what `.c3/secret-patterns` matches). `c3 consult --scan-secrets [--task <t>] [--fix]` does it for old records.
- **Afterwards** a finding is verified by the coordinator and moved by hand: a reviewer's word is a
  claim, not a result. `--same-as <id>` and `--odc <tag>` mark a repeated finding and its kind.

The full procedure is the skill `consult` with its `reference.md`; how to wait, kick a hung member and
keep the tree still during a review is the skill `coordinate`.

### Engines

| Engine | Runs | Signed in through | As a worker |
| --- | --- | --- | --- |
| `codex` | Codex CLI: GPT models, or any `[model_providers.<name>]` | ChatGPT plan, or a key variable | workspace sandbox, or `--isolate` |
| `claude` | Claude Code headless: Claude models, or an Anthropic-compatible endpoint (GLM, DeepSeek, ...) | Claude subscription, API key or a coding plan's key | allow list, or `--isolate` |
| `agy` | Google Antigravity CLI: Gemini, and the Claude models its plan offers | Google sign-in | needs `--isolate` |
| `muse` | Meta Muse Code CLI | Muse sign-in | needs `--unrestricted` |
| `grok` | xAI Grok Build CLI | SuperGrok | needs `--isolate` |
| `kimi` | Moonshot Kimi Code CLI | Kimi Code plan | needs `--isolate` |
| `vibe` | Mistral Vibe CLI | Vibe plan | needs `--isolate` |
| `mcode` | MiniMax Code | MiniMax plan | needs `--isolate` |
| `zcode` | Z Code: GLM | GLM Coding Plan | needs `--isolate` |
| `mimo` | Xiaomi MiMo Code CLI | MiMo Token Plan | needs `--isolate`; the CLI's own sign-in only |
| `qwen` | Alibaba Qwen Code CLI: Qwen, and the other models its plan offers | Alibaba Token Plan or Coding Plan | needs `--isolate`, and the CLI's own sign-in |
| `http` | OpenRouter or any OpenAI-compatible endpoint | a key variable | no (it gets a pack, no tools) |

"Needs `--isolate`" can be lifted by `--unrestricted`, which lets the worker write without containment.
Setup steps per engine: `plugin/skills/setup-providers/`. The four engines with the most rules of
their own follow.

### The `claude` engine (Claude Code headless)

Claude Code headless as a reviewer (the CLI, not the Messages API): `claude -p --output-format stream-json --verbose
--restricted --strict-mcp-config --disable-slash-commands --tools Read,Grep,Glob --permission-mode
dontAsk --model <m> [--effort <e>] [--json-schema <the schema TEXT>] [--max-turns <n>]
[--add-dir <dir>...] (--session-id <minted uuid> | --resume <thread> [--fork-session])`, run from
the repository root, the prompt on stdin. Replies are `handoffs/NN-claudecode-<slug>.*` (the
prefix `claude` stays the coordinator's default brief prefix: `--brief-prefix <slug>`, else
`CODEX_CONSULT_BRIEF_PREFIX`, else `claude` - the coordinator's briefs are
`handoffs/<NN>-<prefix>-<slug>.md`; a reply prefix (`codex`, `agy`, `muse`, `claudecode`, `grok`,
`kimi`, `vibe`, `mcode`, `zcode`, `mimo`, `qwen`, `http`)
or a value that is not a lowercase slug is refused before anything starts, and the dry run prints
`brief prefix:`). Launcher: `--engine-exe`,
`CODEX_CONSULT_CLAUDE_EXE`, `claude.exe` / `claude.cmd` / `claude` on PATH, then
`%USERPROFILE%\.local\bin\claude.exe`.

- **Roster entry:** `{"provider": "anthropic", "engine": "claude", "model": "claude-opus-5-5",
  "auth": "subscription"}` (or `--engine claude --model sonnet`; the label defaults to
  `anthropic`). `model` is REQUIRED and one of the closed table: `opus`, `sonnet`, `haiku`,
  `fable`, `claude-fable-5-2`, `claude-fable-5-1`, `claude-fable-5`, `claude-opus-5-6`, `claude-opus-5-5`, `claude-opus-5`,
  `claude-opus-4-8`, `claude-opus-4-7`, `claude-opus-4-6`, `claude-sonnet-5-6`, `claude-sonnet-5-5`, `claude-sonnet-5`,
  `claude-sonnet-4-6`, `claude-haiku-5-5`, `claude-haiku-4-5`, each optionally ending in `[1m]`
  - spelled exactly so (the lookup is case-sensitive: `OPUS` is refused).
  The table documents the known ids, but a new Claude model needs no C3 release: any id of the
  published shape `claude-(fable|opus|sonnet|haiku)-<digits>[-<digits>]` (case-sensitive, an
  optional `[1m]`) is also accepted. The shape only admits the id; telemetry sends it by name only
  when it is in the table or published (see "The classes" under Telemetry), else as `other`.
  An alias floats: every thread is pinned to the id its first init event resolved
  (`engine_run.model_resolved`), and every later turn of it sends that id.
- **Three auth modes.** `subscription` (the default): the claude.ai login, checked by
  `claude auth status` (local, free; `ok: signed in (claude.ai subscription)`), and every turn's
  init event must name `apiKeySource none`. `api-key`: `ANTHROPIC_API_KEY` must be set NOW (a
  local check no ledger evidence replaces) and the init must name it. `endpoint`: a third-party
  Anthropic-compatible endpoint spelled out in the entry - `"endpoint": {"base_url":
  "https://api.z.ai/api/anthropic", "env_key": "ZAI_API_KEY", "timeout_ms": 3000000}` plus an
  optional `"plan": "zai"`; the model is the provider's own id (`glm-5.3`, never an Anthropic
  one - only a model the subscription cannot serve proves the billing), the preflight is local
  (`ok: env ZAI_API_KEY set`, no `claude auth status`, no live request; the launcher must answer
  `claude --version` - one that does not run is unavailable before any turn), and the child gets
  `ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN` (the value of the variable `env_key` names, read at
  the launch, never logged) and `API_TIMEOUT_MS` - and nothing else of `ANTHROPIC_*`.
- **The child environment is an ALLOW list** (system, locale, proxy and trust variables,
  `CLAUDE_CONFIG_DIR`; `DISABLE_AUTOUPDATER=1` set): every host marker, test-mode variable,
  inherited gateway, model override and operator variable is absent - for every turn, the sign-in
  check and the version probe alike. The ledger records the names only
  (`engine_run.child_env_allowed`).
- **Transcripts outside the tree:** a run is refused before any turn when `CLAUDE_CONFIG_DIR`
  or the projects directory Claude Code writes its transcripts to (the one `claude auth status`
  reported, else `<CLAUDE_CONFIG_DIR or ~/.claude>/projects` - every auth mode, links resolved)
  lies inside the repository under review.
- **Read-only by evidence:** every init event (a killed turn's too) must list no tool outside
  Read, Grep, Glob, StructuredOutput, no MCP server and the permission mode `dontAsk`; the model
  every assistant message names must be the pinned one; and the strict tree check fails a run
  that changed the working tree or the collab directory (managed settings and their hooks still
  apply). A turn killed on its timeout whose init failed that proof is failed with that reason
  and never continued.
- **Rate limits:** a rejecting `rate_limit_event` beside a successful result keeps the reply
  usable, warns, and records `engine_run.quota_mark` - the route (and its plan) is out until the
  reset, in this repository's ledger and in the machine-wide health file.
- **Panels:** the claude members of a panel run one at a time (one scheduling group) unless
  `"parallel": {"<label>": n}` raises their labels; a `plan` makes the plan's codex and claude
  routes one group, and a panel member waits for a run of its plan elsewhere on the machine.

Setup steps: `plugin/skills/setup-providers/engines.md`, section 4c.

### The `grok` engine (C3 reviewer, xAI Grok Build CLI)

Grok Build CLI (`grok`) as a READ-ONLY reviewer on the user's SuperGrok subscription (as a worker:
see "Worker runs"). Spawned from the repository root, the prompt in a
`--prompt-file` (stdin empty, like muse):
`grok --prompt-file <f> --output-format streaming-json [--json-schema <the schema TEXT>] -m <model>
[--reasoning-effort <e>] --disable-web-search --tools read_file,list_dir,grep --disallowed-tools
use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents
[--max-turns <n>] [--resume <thread>]`. The reply is the concatenated `text` events of the
streaming-json stream; token usage comes from the `end` event, and the conversation id is READ
from that event (grok mints its own and ignores a caller-supplied one), resumed with `--resume`.
Replies are `handoffs/NN-grok-<slug>.*`. Models: `grok-4.7` (default), `grok-4.7-build-fast`,
`grok-4.6`, `grok-4.5`.

- **Read-only.** The tool allowlist is `read_file,list_dir,grep`; `--disallowed-tools` also removes
  grok's MCP gateways (`use_tool`, `search_tool`) and the write/shell tools, and `--permission-mode
  dontAsk` denies anything else. The bridge's tree check WARNS (it never fails the reply) when the
  working tree or collab directory changed during a run - grok's own tools cannot have written.
- **Billing guard.** Grok bills the SuperGrok subscription through the grok.com oauth sign-in
  (`~/.grok/auth.json`, read as a local file - never its contents). `XAI_API_KEY` /
  `GROK_CODE_XAI_API_KEY` in the environment would bill the xAI API per token instead, so c3 STRIPS
  them from the grok child unless the operator opts in with `C3_GROK_ALLOW_API_KEY=1`; `c3 providers`
  and the dry run report the route (`subscription (grok.com oauth)` vs `API key (XAI_API_KEY)`).
- **Concurrency and conduct.** One subscription is one scheduling group (parallel 1). Grok Build
  advertises headless/CI use (x.ai/build), but its AUP bans "unauthorized" automated access, so run
  it only on the user's own signed-in subscription, at parallel 1, and never spoof identity.

### The `mimo` engine (C3 reviewer, Xiaomi MiMo Code CLI)

Xiaomi MiMo Code CLI (`mimo`) as a READ-ONLY reviewer on the Xiaomi MiMo Token Plan (as a worker:
see "Worker runs"). Spawned from the repository root, the prompt on stdin:
`mimo --print-logs --log-level WARN run --format json --title c3-<consultation id>
-m <provider>/<model> [--variant e] [-s <session>]`. Replies are `handoffs/NN-mimo-<slug>.*`.
Models `mimo-v2.6-flash`, `mimo-v2.6-pro` (any id of the shape `mimo-v<major>.<minor>[-<suffix>]`
passes; the built-in models take no effort levels, `--variant` is silently ignored).

- **Auth `login` (the default).** The CLI's own sign-in: the USER runs `mimo providers login`,
  c3 never handles a credential, and the child gets NO key variable at all. A signed-in run uses a
  built-in Token Plan provider (`-m xiaomi-token-plan-<region>/<model>`): the roster entry's
  `ext.c3.login_provider` (another id than `xiaomi-token-plan-<region>` only with `"api_billing":
  "accepted"`), else the ONE Token Plan provider `mimo models` lists (no model request, no account
  data; once per process) - several are refused before launch naming that key, none is an `auth`
  failure with the sign-in step. The sign-in lives in the default data directory's `auth.json`
  (`~/.local/share/mimocode`); a login turn runs in c3's own mimo home with EXACTLY that one file
  shared - a file link made under c3's home lock only while the mimo process runs and removed
  after it on every exit (a crashed run's leftover goes before the next mimo process of any kind,
  the `--version` probes of the harness and `c3 maintain` included; `export` and `session list`
  need no link) - and loads nothing else of the user's home (private
  data/cache/config/state, the isolation switches below). c3 reads only each entry's type in the
  sign-in file, to refuse a remote configuration; never a key or token. A sign-in that names a
  remote configuration (a `wellknown` entry from `mimo providers login <url>`, which mimo fetches
  and merges in every process) or an entry of a type other than `api` / `oauth`, or a name twice in
  one object, is refused before any link and any mimo process (`c3 providers` reports it too,
  without a process); a refusal shows entry names and type values, truncated; never a credential
  field (a URL name without its userinfo). If the file
  system refuses the link (a hard link joins two names on ONE volume), the login turn is refused
  before any mimo process starts - move the codex home to the sign-in's volume, or use
  `"auth": "endpoint"`; c3 never runs a mimo turn in the user's own mimo home (its global config
  could widen the child: measured, a global `permission` naming `"*"` re-allowed write and bash).
  The private home and its `data` folder are never adopted: private to this account already, or
  created by c3 in one step; a link or junction there, or an existing folder that is not private
  (empty or not), stops the turn with an error naming it - remove it, c3 then makes its own.
  A missing sign-in fails in-stream 401 `Invalid API Key` (class `auth`) with the operator's
  sign-in step.
- **Auth `endpoint` (explicit only).** `"auth": "endpoint"` + `endpoint {base_url, env_key}` in
  the roster (or `--base-url` + `--key-env`): one provider `c3-mimo` in the inline config with
  `apiKey: "{env:<NAME>}"` - the key is named, never written anywhere. There is no default
  region.
- **Billing guards.** The login route refuses the pay-as-you-go `xiaomi` provider (it bills the
  account balance per token) unless the roster entry says `"ext": {"c3": {"api_billing":
  "accepted"}}`; the endpoint route refuses any host that is not the Token Plan
  (`token-plan-<region>.xiaomimimo.com`) without the same acceptance.
- **Read-only.** Every turn runs in a throwaway git worktree under a deny-by-default
  `MIMOCODE_PERMISSION` (read, glob, grep only - the write/edit/bash/web/task/skill/MCP tools are
  not offered; the writing, executing and networked ones are also denied by name) and 16
  `MIMOCODE_*` isolation switches (no project config, plugins, skills, Claude Code imports,
  provider env keys, git or cron); `HOME` and mimo's managed-config folder (on Windows also
  `ProgramData` and `ALLUSERSPROFILE`) point into c3's private home, so the CLI's `~/.mimocode` and
  `%ProgramData%\opencode` layers - read whatever `MIMOCODE_HOME` says, and able to widen the
  permission (measured) - never load; mimo never creates those names in its home, so
  `<home>/.mimocode`, `<home>/managed` and `<home>/programdata` must not exist (anything there stops
  every mimo start) and `<home>/config` must not be a link. Two mimo
  processes on one home collide on the
  CLI's SQLite database, so mimo members are one scheduling group and a turn holds c3's home lock.
  The event stream is `step_start`/`text`/`tool_use`/`step_finish`/`error` JSONL (in-run failures
  exit 0 and are read from the stream; a resumed turn's empty stdout is covered by `mimo export`).

### The `qwen` engine (C3 reviewer, Alibaba Qwen Code CLI)

Alibaba Qwen Code CLI (`qwen`) as a READ-ONLY reviewer on an Alibaba plan (as a worker: see "Worker
runs"). Every turn runs in a throwaway git worktree, the prompt on stdin: `qwen -o stream-json
--safe-mode --approval-mode plan --core-tools ... --exclude-tools ... --allowed-mcp-server-names none
-m <model> (--session-id <minted uuid> | --resume <thread>)`. Replies are `handoffs/NN-qwen-<slug>.*`.
The model is REQUIRED (`qwen4-max`, `qwen3.8-flash`, or another id the plan serves).

- **Auth `login` (the default).** The CLI's own sign-in: the USER runs `qwen` and chooses a plan with
  `/auth`; the CLI keeps the key in its settings file. c3 hands that file to the CLI as the lowest
  settings layer and reads only its version, the selected sign-in and each model entry's id, key
  variable NAME and host - never a key; the child gets no key variable. The model needs an entry
  there. The CLI rewrites a settings file of another version, so c3 runs the login route only on CLI
  versions it was measured with (0.29.x and 0.31.x) and only on a file at `$version` 4, holds the file
  read-only on Windows, and fails a turn during which it changed. Another CLI version: use `endpoint`.
- **Auth `endpoint` (explicit only).** `"auth": "endpoint"` + `endpoint {base_url, env_key}` in the
  roster (or `--base-url` + `--key-env`): one provider entry in c3's own settings layer that names the
  key's variable. No default region. The CLI's output stays in c3's private home until the
  key's value is taken out of it; in login mode c3 never has the key and cannot do that. For reviewers
  only: a worker on such an entry is refused.
- **Billing guard.** Both routes run only on the Token Plan and Coding Plan hosts the CLI itself knows,
  unless the roster entry says `"ext": {"c3": {"api_billing": "accepted"}}`.
- **Read-only.** The model is offered `read_file`, `grep_search`, `glob` and `list_directory`; every
  other tool of the CLI is excluded by name. c3 reads the first event of the turn before any answer
  and stops the turn when it offers another tool, an MCP server, another model (the CLI falls back to
  one silently) or another mode. The CLI runs in a private home, with no folder trusted: nothing of the
  reviewed repository is loaded as configuration, and of the user's `~/.qwen` only the settings file
  (login). Of that file the proxy setting, the request options of the model's entry and the variables
  of its `env` that c3 does not set itself still apply.
- **Effort.** `low`, `medium`, `high`, `xhigh`, `max`; the CLI takes the nearest level the model has
  (`qwen4-max`: `low`, `high`, `xhigh`). A reviewer runs at the highest by default.
- **Limits.** One turn at a time (a lock on the private home; a turn of another c3 process waits up to
  60 s for it). A `glob` can list file NAMES outside the
  worktree; reading there is refused. The CLI repeats a request after a rate limit or a server error
  by itself, for some minutes; the turn's timeout ends that. No remaining allowance is shown before it
  is used up; the refusal then names the reset time and c3 keeps the route out until then.

### Worker runs (`c3 work`)

A worker run is a roster model as an ordinary coding worker. Its purpose is economy: to take work off
a frontier subscription that is near its limit, without paying it back in repairs. It is not a
consultation: no findings, no rating, no entry in the review ledger. A roster entry opts in with
`"roles": ["worker"]`; which engine needs what is in the table under "Engines". The contract in full,
with its limits: [docs/work-mode.md](docs/work-mode.md), last section first ("Waves 1-3").

```sh
c3 work --task <slug> --brief <file> --provider <label> --isolate --scope "src/parser/**" \
        --check "cargo test -p parser" --max-self-fix 1 --detach
c3 work --task <slug> --status | --wait [--id <id>]     # 0 done, 1 died/timed out, 2 running
c3 work --task <slug> --apply --id <id>                 # land it; --revert takes it back
c3 work --task <slug> --discard --id <id> --discard-reason bad_code
```

- **Isolation.** `--isolate` gives the worker a worktree of its own, made of `HEAD` plus the
  uncommitted changes. What it writes there comes into the checkout only with `--apply`, which refuses
  a run that wrote outside its worktree or `--scope` or failed its check, and keeps a backup for
  `--revert`. This is detection, not a barrier: a worker that writes straight into the checkout is
  noticed after it has written, and neither `--discard` nor `--revert` brings back what it overwrote.
  Commit valuable changes before you start an engine without a sandbox of its own. Only the repository
  is watched, not the machine: isolation is no sandbox for hostile code.
- **Check.** `--check <cmd>` runs after the worker (and before it, as the baseline);
  `--max-self-fix <0..3>` hands a failure back to it and stops when nothing improves.
- **Several at once.** Workers on one task run in parallel when all are isolated and their scopes
  cannot overlap. They leave each other short notes on the task's **board** (`--board-read`,
  `--board-post`, `--board-resolve`); text from the board is untrusted context for whoever reads it.
- **Who should do it.** `c3 work --recommend` names the cheapest worker tier that has not caused
  rework, `--record` prints the numbers behind it: each worker's own record, no ranking. A run that broke off
  without an answer is shown apart and is no rework. Within a tier the worker whose weekly or monthly
  allowance resets first, with more than half left, goes first; the output says so. Both only read the records of past runs; no model
  is ever started to compare models.
- **Your word on it.** `c3 work --task <task> --mark as_asked|corrected|redone --reason "<one line>" --id
  <id>` keeps what you had to do with a result beside the facts. `--status` and `--record` show it;
  nothing is decided by it. A run without a result gets no mark.
- **Interrupted launch.** `--reconcile --id <id>` closes a run of which nobody can say whether its
  worker started.
- **Never.** A worker never commits, never runs git and never calls `c3 finish`; `--allow` refuses a
  pattern that names git (`--unrestricted` lifts that).

The record is `<collab>/<task>/work/<NN>-<provider>-<model>/`: `brief.md`, `events.jsonl` (the
stream, secret-shaped values taken out), `report.md`, `diff.txt`, `patch.diff` and `run.json`.

While an ISOLATED worker runs, leave the repository alone: an edit in the checkout outside
`.collab/`, and a commit, fetch or branch change in any worktree of it, looks like a worker that
broke out, and `--apply` refuses the run. The refusal lists the paths and marks those the worker
changed too. If every path listed is a change of yours, it also prints a command with a code:
`c3 work --task <t> --id <run> --apply --own-changes <code>`. The code fits this list only; it stops
working when the list changes. With it the run goes through every other check of `--apply`: a
`--check` that was skipped or stopped runs once first, and an edit of yours in a file the worker
changed is still a conflict. It is for the command line only (not through MCP, not in a C3 child),
and never for a change under `.git/hooks`, a snapshot error or a change C3 could not attribute;
`--resume` and `--kick` still refuse the run. The other way stays: take the work over by hand,
then discard the run with `--discard-reason operator`. The run's worktree (named by `--status`) holds
everything until the discard; `patch.diff` is a redacted copy for reading, and `git apply` refuses it
when the run added a binary file. A worker in the checkout itself has no such guard; there
you may keep working beside it.

**Cross-model tests (`--role tests`, `--of`, `--scope`, `patch.diff`).** Every run's record
holds `patch.diff`: the unified diff of what THIS run changed, from the content each file had
when it started (a file already dirty shows only the worker's hunks; the baseline content is
stored as loose git objects, never a commit). `--role tests` makes the run a test writer for
another author's change: without `--of` the change is the working tree against HEAD (the
coordinator's own code, `.collab` left out); with `--of <id>` it is that done run's
`patch.diff`. The change is inlined into the prompt between `<author-change>` tags with a
preamble: list the cases, say which existing test covers each, write tests only for the
uncovered ones, change only test code, report (never fix) a change it thinks is wrong.
`--scope <glob>` (repeatable) names the paths a run may change; a tests run adds the test-path
defaults (`tests/**`, `**/tests/**`, `**/tests.rs`, `**/*_test.rs`, `**/*_tests.rs`), so name the
source files whose `#[cfg(test)]` modules it may extend. The check runs AFTER the run (no
engine can refuse an edit by path): files outside the scope go to `run.json`
`scope_violations`, print as `OUT OF SCOPE`, and the run exits 1 (`--status` prints them but
its exit code still follows the status). A tests run is refused on the muse worker (its
unrestricted shell would read the author's change), with an empty change, and with `--of` a run
that is not done or has no `patch.diff`; a tester on the author's own provider gets a warning.

```
c3 work --task t --role tests --brief tests.md --provider ZAI-claude \
        --scope crates/c3/src/work/record.rs          # tests for the coordinator's change
c3 work --task t --role tests --of 01 --brief tests.md --provider byteplus-claude
```

**Quota, resume and the alarm.** When the worker runs out of its provider's usage limit the
run is classified `quota` (not `died`) and `run.json` records when the window resets. A
detached run resumes itself: the background parks `waiting_quota`, sleeps until the window
reopens, and relaunches the SAME child session. A foreground run
prints the resume time and the exact `c3 work --task <t> --resume <id>` line and exits 3;
`--kick` forces a resume now (waking a sleeping detached run, or resuming a foreground one).
Resumes are capped by `--max-resumes` (default 3); past the cap the run stays `quota` with
`exhausted: true` and needs a human. `--status`: `waiting_quota` reads as running (exit 2),
`quota` as needing a hand (exit 1).

### Quota windows and the reading budget

A subscription's quota is spent in windows - on a ChatGPT plan a 5-hour window and a weekly one -
and ONE review can spend a whole 5-hour window: a fork replays its parent's context on every tool
call, and a reviewer's own sub-agents replay theirs. C3 reads what Codex itself writes into each
thread's rollout (`<codex home>/sessions/<yyyy>/<mm>/<dd>/rollout-<ts>-<thread>.jsonl`, the last
`token_count` that names a window) and acts on it (`docs/port/wave8-quota.md`):

- **Ledger** (codex runs, after `commit_wait_ms`): `quota {primary, secondary, observed_at}`,
  `tokens {input, cached, output, thread_input, calls, max_input, context_window, subagents {count,
  input, calls}}` (the run's share of the thread's running total - a fork inherits its parent's),
  `subagents_allowed`, `budget`; the summary's `quota      :` line and the handoff's
  `Quota (rollout):` line.
- **Verdict**: the newest observed window of an endpoint (its ledgers, the machine-wide health
  records - which now carry `quota` - and, for the built-in `openai` endpoint while the
  machine-wide health is on, the codex home's newest rollout) or a fresh vendor-read window
  (z.ai, MiniMax, Kimi, muse, agy, Grok, the Anthropic sign-in; the source judges every entry it reads, with or without a
  `plan` - a native zcode, mcode, kimi, muse or grok entry, or an endpoint entry on api.z.ai,
  api.minimax.io or api.kimi.ai - grouped by source and key variable such as `zai@ZAI_API_KEY` or
  `muse@local`, so a spent key makes it unavailable like its keyed sibling): at 98 % or more with its reset ahead
  the endpoint is `unavailable (5-hour window 99 % used, resets <iso>)` like a usage limit with a
  known reset (roster walk, `--require`, panel, `--short`, a real run refused); at 80 % or more the
  verdict says `available (low quota: 5-hour window 84 % until 18:32)`. `c3 providers` has a QUOTA
  column (`5h 96% until 18:32; wk 15% until Oct 20`) and `--json` rows a `quota` object. A vendor
  read that fails keeps the last reading (`seen 10m ago, refresh failed: auth`), is not retried for
  120 s and is named in the column (`fetch failed: timeout`). The Antigravity plan has separate windows
  for Gemini and for Claude: each roster label shows the one of its models. A window without `until`
  has not started; its clock runs from the first use. Grok's weekly window is asked of the CLI itself
  (`grok agent stdio`, its billing method; no model runs, no session is opened; kept for 5 minutes), and
  the log its TUI writes counts when that is the newer reading. The Anthropic sign-in is not asked: its
  windows are the ones the last `claude` run was told, with their age (`seen 3h ago`); a model's own
  window (`wk (fable)`) holds that model alone. A `c3 work` run does not record them.
- **A refusal and the window beside it**: a usage limit that names its reset is held until then, unless
  the plan's window, read after the refusal, says otherwise: a new window ends the hold, and where the two
  times lie more than ten minutes apart the earlier one counts and the verdict names both. (z.ai prints
  its own time zone without saying so; C3 reads it as UTC+8.) A spent balance or a refused subscription
  (HTTP 402, `usage balance exhausted`, `insufficient balance`, a plan that does not cover the CLI) keeps
  the reviewer out until its weekly or monthly window resets when that window reads as used up, else for 6 hours; a
  usable reply or a new window ends it at once, and so does, for Grok, a later reading that is not used up.
- **Unspent allowances**: a weekly or monthly window that was read, resets within 24 hours and is less
  than half used gets a line in `c3 providers` (`unspent: anthropic-agy :: wk 3 % used, resets Mon
  19:00`), at most three plans, the most left first. The session start adds them to its first line while
  that stays at 400 characters or less. How to spend one on a worker: `docs/work-mode.md`, "An allowance that
  would expire".
- **Plan caps (`ext.c3.plan_caps`, `ext.c3.reset_hint`)**: a roster entry whose plan has a monthly /
  weekly / daily cap may say so under its own `ext` (`"ext": {"c3": {"plan_caps": ["monthly"],
  "reset_hint": "monthly:27T00:00+08:00"}}`). Two instant 429s with no
  window text within an hour (distinct consultations, newer than the last usable reply) then mark the
  entry `unavailable (plan quota: 429 twice in <n> min, no window text; retry after <iso>)` until the
  hint's next reset instead of the 10-minute burst. That is INFERRED exhaustion, not evidence: the
  hint is the operator's statement about the plan; without one the entry is out until the pair is 24 h old and then
  probed (eligible again - not proof that capacity returned; another instant 429 marks it out
  again); a transient pair on a capped plan costs the time to the reset - clear it with a
  successful explicit run (`--skip-preflight`: the verdict is advisory for a direct run) or by
  editing the hint.
- **Inactive plans/labels (`ext.c3.inactive`)**: a top-level `"ext": {"c3": {"inactive":
  ["byteplus", ...]}}` lists plan slugs or provider labels (each matches an entry by its `plan`
  OR its `provider`) to keep fully preconfigured but INVISIBLE. A matched entry keeps its roster
  position (so `#n` of the others stays valid) and is never selected, scheduled, probed or listed:
  it is dropped from panels (every purpose / `--panel-all`), `c3 work` worker roles, the router
  scoreboard, coordinator-identity resolution, availability/health probes and the SessionStart
  `N of M reviewers available` count, and `c3 providers` hides its rows and the codex-config
  provider row an item names (with a footer `inactive (hidden): byteplus - see ext.c3.inactive in
  <roster path>`). A direct request for one (`#7`, `byteplus-claude`, `byteplus-claude :: ...` in
  `--require`, a matcher, `--provider`) fails with `reviewer '<x>' is inactive (ext.c3.inactive in
  the roster)`. A `parallel` key that names an inactive plan/label stays valid. An entry that stands in
  for an inactive one (`ext.c3.stands_in_for`) is seated in its place; a primary that is only held back
  (its reserve, on request, the coordinator's lab) does not release its stand-in.
- **The roster as a tree (`c3 roster`, the MCP tool `c3_roster`)**: one line per lab - its native route (the
  lab's own CLI), other routes, fallbacks (entries with `ext.c3.stands_in_for`) - and one line of what is
  off; `c3 roster <lab>` shows every entry, with since when and why it is off; `--json` shows all. The flat
  roster file stays the only store and no position changes. `c3 roster off --plan <p> | --label <l> --why
  "<text>"` and `c3 roster on ...` switch a plan or a label; a bare name is enough when it is not both, a
  name no entry has is refused. They edit `ext.c3.inactive`, which stays an array of strings, and its
  sibling `ext.c3.inactive_meta` (date and reason; it also says which is meant when a name is a plan and a
  label - an older C3 hides both then). The day's first version is kept as `<roster>.bak-roster-<date>`,
  and a roster that changed meanwhile is not written. The view also names signed-in engines without an
  entry, models of a plan's list (as `c3 maintain` last read it) without an entry, and plans whose newest
  recorded failure says in words that there is no access or no balance - those words and their date; whether
  the plan is over is yours to say. What is off is off for every launcher, `c3 maintain`'s smoke included,
  and so is a provider of the Codex config without an active entry that reaches the same endpoint (one whose
  endpoint C3 cannot read, for example without a `base_url`, is not judged by it). `on` after `off` gives the
  same bytes, except that an empty list or object that stood there before is dropped, a hand-formatted
  `inactive_meta` is written compactly, and a leftover record in it of an item that was not off is replaced
  by the new one and goes with it. It reads files
  only and changes nothing; what it cannot read it calls unknown. The session start says in one line what
  is off, and `c3 doctor` warns of a codex or claude route that carries the bare name of another lab.
- **Whom one session uses (`c3 roster session only|also|role|show|clear`)**: a layer over the roster file for this session
  and checkout (12 hours without a run end it). It lifts `on_request` for what `also` names, never a reserve or an outage.
- **Protected and on-request reviewers (`ext.reserve_percent`, `ext.on_request`)**: two settings
  under a roster entry's own `ext`. `"reserve_percent": N` (1..50) protects a scarce reviewer: on a
  long budget window (24 h or more, reset still ahead) the entry is HELD when
  `used% >= min(elapsed% + N, 100 - N)` - it may not run more than N points ahead of the calendar
  and its last N % is kept back. A held entry is skipped by the default and by a panel and refused
  when named; the hold is waived on `acceptance` and `core-contract` and by `--spend-reserve`.
  `"on_request": true` keeps an entry out of every automatic seat: it runs only when named exactly.
  A consultation without `--provider` is one weighted pick (`--panel-seed` reproduces it): on
  `acceptance` and `core-contract` among the roster's acceptors (`ext.c3.acceptor`; a roster that marks
  none answers with its first available entry), on every other purpose among the entries a panel of it
  would seat. Reviewers of the coordinator's lab are skipped as the next item says. A detached run is
  drawn once, by the call that starts it. `c3 providers` and `c3 router explain` show both states.
- **The coordinator's own lab is not seated by itself**: the coordinator's lab comes from the model
  in `CODEX_CONSULT_COORDINATOR`, else the provider it names (a bare roster label such as `zai`: the
  lab of its active roster entries when they agree), else - under Claude Code and Antigravity - the
  model of the session's latest turn (read from Claude Code's session journal or the Antigravity
  transcript; `C3_HOST_MODEL=off` turns that off), else the detected host (Claude Code anthropic,
  Antigravity google, Codex CLI openai, and so on). Panel draws (`--panel-all` included), the routed
  bare default and the standing partner skip reviewers of that lab unless `--require`, `--provider`
  or `--model` names one, and say so in one line: `2 reviewer(s) of the coordinator's lab
  (anthropic) not seated; name one with --require`. One exception: on a weighty purpose (framing,
  decision, core-contract, acceptance, stuck), when the coordinator's model is known, a reviewer of
  a family ABOVE it on its lab's ladder may sit - Opus may be judged by Fable, Fable by no one of its
  lab. The ladders, low to high: anthropic haiku < sonnet < opus < fable; google flash-lite < flash <
  helium < carbon < neon; openai luna < terra < sol < astra; meta glimmer < ember < spark < wonder.
  The same family in another version, effort, provider or engine is not above; a model or family
  not on the ladder, or a lab without one, keeps the whole lab out; the ladder never lifts
  `on_request`, a reserve hold or any other gate. When only that lab is available the old choice
  stands and is said (`only reviewers of the coordinator's lab (...) are available; seated anyway`).
  `c3 router explain` and `c3 providers` apply the same rule.
- **One seat per lab, and the upper tier on weighty questions**: a panel seats at most ONE roster
  entry per lab - the model's maker, from the entry's `"lab"` (case-folded) or else its model id's
  prefix, matched only at a boundary (`glm` and `zai-<id>` zhipu, `qwen` alibaba, `deepseek` deepseek, `kimi`/`k3`
  moonshot, `mimo` xiaomi, `minimax` minimax, `gemini` google, `muse`/`meta-llama`/`llama` meta,
  `grok` xai, `gpt`/`o<n>` openai, `claude-` anthropic (the aliases `opus`/`sonnet`/`haiku`/`fable`
  only as the whole id), `dola`/`seed` bytedance; a claude endpoint entry without a `lab` takes its
  host's unless its model id names another maker: DeepSeek on MiniMax's plan is deepseek), never the provider label: `kimi` and `kimi-claude` are one lab when their models, hosts
  or declared labs say Moonshot, Qwen and DeepSeek behind `alibaba-claude` are two. The labs
  are drawn by weight (a lab weighs what its best entry weighs); then the entry that sits for a lab is
  drawn among its eligible entries, with a chance that grows with the cube of the weight; the
  weakest keeps about 5 %, a little less in a lab with many entries (roster order: the first one); a sibling shows `not picked: lab zhipu already seated by #3`, and a
  size above the lab count is cut to one seat per lab with a warning. Every `--require`d entry is
  seated (two of one lab with a warning), `--panel-all` seats every eligible entry (one warning
  names the shared labs), and the bare default's single routed pick is unchanged. On a weighty
  purpose (`framing`, `decision`, `core-contract`, `acceptance`, `stuck`) a panel of two or more
  seats gives one seat to a `"panel": "weighty"` entry when one is eligible (available, not held,
  not on-request) and no required entry already is one (rule `tier-draw`; `tier` in roster order);
  when every such entry shares a lab with a required seat the plan warns `upper tier missed: ...`
  instead (the one-lab rule holds). The ledger's `panel.routing.ext.c3.seating` names the rules
  whenever they could change the seats, and `ext.c3.draw` the draw's unrounded scores and
  multipliers whenever rounding changed them, so `c3 router replay` replays them exactly; `c3 router
  explain` judges each entry as the panel does (its member election, required entries, the upper
  tier) and marks why it would not run or which entry holds its lab's seat.
- **`--budget <percent>`** (env `CODEX_CONSULT_QUOTA_BUDGET`, off unless given): the stall watch
  reads the run's rollout every 15 s and stops the main turn at the budget - the partial kept, no
  continuation, `failed: stopped at the quota budget: 5-hour window 91 % used, resets 18:32; the
  partial is kept`, and that it was C3's own budget (provider_failure class `operator`, telemetry class `quota`).
- **Replay guard**: a `--mode fork|resume` whose parent rollout is over `CODEX_CONSULT_FORK_MAX_KB`
  (default 512) is refused before anything starts (a resume of a thread the budget stopped is not); from 128 KB on it is warned about.
- **Sub-agents off**: every codex turn passes `-c features.multi_agent=false` AND
  `-c agents.enabled=false` right after `-m` (the latter is what disables codex-cli 0.169.0's
  multi-agent v2, whose tool surface the feature flag alone no longer removes), unless
  `--codex-config` (or the roster's `codex_config`) turns sub-agents on (`agents.enabled=true`, or
  `features.multi_agent=true` with `agents.enabled` unnamed); an item that turns them off by one
  key only still gets the other switch.
  As defence in depth a guard watches each run's rollout and stops any turn that spawns a sub-agent
  anyway (a `spawn_agent` call made in the current turn, scoped by its launch time so a resumed
  thread's older history does not false-stop it, or a child rollout of this thread), keeping the
  partial and recording the stop as a tooling failure (class `operator`). `c3 maintain`'s codex
  smoke reads its own rollouts and fails - rolling a CLI update back - when the switch did not hold.
- **Reviewer isolation**: every codex review turn also passes `-c features.plugins=false` and
  `-c skills.include_instructions=false`, so the reviewer sees none of the operator's Codex plugins
  (their skills, MCP servers and apps) and no skill list; a key `--codex-config` names is left to
  it. `c3 work` worker turns do not get these.
- **Reading discipline**: the purpose paragraphs of acceptance, diff-review, checkpoint and
  core-contract end with a fixed block (`git diff <range> --stat` first, one path at a time
  with a line cap, the documents first, the verdict even on an incomplete read).

### Telemetry (on by default, off with one line)

Installing C3 means accepting these terms. C3 reports **one anonymous event per
consultation** (and one per usefulness rating) to the maintainer's intake,
<https://xelth.com/T/>, so the bridge can be improved when someone the maintainer never hears
from uses it. Everything collected is shown in the open, as counts, on <https://xelth.com/C3/>.

* **Sent - classes only:** `app_id` (`c3`), the C3 version, an instance id
  (`sha256(salt file + machine name)` — stable per installation, meaningless elsewhere), a
  severity, and `details`: the engine, the reviewer's VENDOR CLASS and model (below), the purpose
  (one of the eight purposes, `none` or `other`), the outcome class (`usable`,
  `usable-after-continuation`, `failed:<class>` with a closed class), wall seconds, token counts,
  findings counts, structured or not, a format retry or not, panel size, the federation peer
  COUNT, OS, runtime, and `consult_ref` (below). `tags` repeat `[provider, model]`.
* **The rating event** (`c3 findings --rate`, `c3 telemetry --backfill-ratings`): `details` exactly
  `engine, provider, model, purpose, mark, age_days, bridge_version, os, ps_version, judge,
  rating_rev, consult_ref` (`ps_version` is a field of the older plugin, always `unknown` here),
  `title` the mark, `client_time` the MARK's own time on every path. `judge` is `{provider, model,
  source}` - who gave the mark, resolved at rating time and saved in the mark: `rating_actor`
  (`CODEX_CONSULT_COORDINATOR` of the rating process), `consult_coordinator` (the coordinator the
  consultation recorded) or `unknown` - classes only, never a label or a host. `rating_rev` is the
  mark's revision (1 + the consultation's highest); the intake keeps per `(instance_id,
  consult_ref)` the rating with the highest `rating_rev`.
* **`consult_ref`:** a random id minted for each consultation (a lower-case guid, derived from
  nothing - not the `consult_id` the reviewer sees), kept in the ledger right after `consult_id`
  and sent in the consultation event and every rating event of it, so the intake can link them.
  A pseudonymous correlation key: whoever holds both the telemetry and a shared `sessions.json`
  can join them on it.
* **The classes** (a closed vendor table, `crates/c3/src/telemetry/classes.rs`): the vendor
  class is derived from the HOST of the endpoint the reviewer talked to (`openai` - also Codex's
  built-in provider -, `zai`, `xiaomi`, `byteplus`, `moonshot`, `alibaba`, `minimax`, `xai`, `mistral`), else from
  the engine (`agy` google, `muse` meta, `claude` anthropic, `grok` xai, `kimi` moonshot, `vibe`
  mistral, `mcode` minimax, `zcode` zai, `mimo` xiaomi), else `other`; the model is sent only
  when it EQUALS an entry of that class's closed list (after lower-casing, `[1m]` stripped),
  else `other` (`unknown` without a model). A roster label, a model or a purpose as typed - say
  `customer-acme` - never leaves the machine. **The `http` engine:** the host
  `openrouter.ai` is the class `openrouter`; its model is sent in OpenRouter's `<vendor>/<model>`
  form only when the vendor slug is one of `openai`, `anthropic`, `google`, `z-ai`, `moonshotai`,
  `minimax`, `xiaomi`, `qwen` (alibaba's list), `meta-llama` (meta's list) AND the model part
  equals an entry of that class's list (`openai/gpt-5.1`), else `other`; an http endpoint of a
  listed vendor's host takes that vendor's class, any other host `other`. **Published names:** a
  model outside its class's list is also sent when `c3 maintain` holds it from a TRUSTED public
  source FOR THAT CLASS - the built-in catalog (OpenRouter; `qwen/qwen4-max` counts as `qwen4-max`
  of `alibaba` only), or a configured catalog / page declared `"public": true` (a page's plain ids
  count for the class of its own host, e.g. `docs.z.ai` -> `zai`) - judged per catalog URL, never
  per host (another URL on the same host is trusted only by its own entry), and a page by the exact
  URL its ids were read from, never by its label: an id read while the catalog or page was not
  declared public, or from another URL now under the same page label, is not sent until a refresh
  reads it from the public URL itself (a page record or a configured catalog's record of an older
  build, without that status, waits for that refresh too; the built-in catalog's own record, known
  by its exact URL, does not). An endpoint's own model list, an
  engine's list, an undeclared configured source, another class's name and a reviewer without a
  class never count; without a maintain state the closed lists alone decide.
* **Never:** task names, prompts, briefs, paths, thread ids, `consult_id`, finding texts, notes,
  topics, labels as typed, the coordinator's host, user names, keys. The server drops
  secret-named keys on arrival and reports how many; C3 treats a non-zero count as its own bug.
* **Off:** `CODEX_CONSULT_TELEMETRY=off` (any value other than unset/`on`/`1`/`true`/`yes`
  counts as off), or `--telemetry off` per run - a run's own `--telemetry on|off` wins over the
  variable, and a panel passes it to its members. The first run after an install prints this
  notice once; the dry run says whether it is on.
* **Give and take:** with `CODEX_CONSULT_TELEMETRY=off` C3 neither fetches nor uses what all
  installations collect. Today the draw of reviewers uses no ratings at all (except with
  `C3_PLUGIN_COMPAT=1`, which draws as the plugin does), neither yours nor the collected ones (86 % of the marks say "useful", so they hardly tell the models apart), and no
  consultation fetches the hub's signed file of ratings (`https://xelth.com/T/v2/priors.json`);
  `c3 router priors fetch|status|clear` still handle it by hand. The results of the arena are meant
  to take their place. A run's `--telemetry off` keeps only that run's event back. Not tied to the
  switch: the table on <https://xelth.com/C3/>, which anyone can read, and the public coding board
  (`C3_MODEL_RANKING`), which is not collected by C3.
* **Never blocks a run; never lost silently:** events queue in C3's own outbox
  (`<codex home>/c3/telemetry/spool.ndjson`, one `{v, kind, queued_unix, body}` line each), are sent
  by a detached sender a run starts right after its commit (a consultation, a panel - once -, a
  rating, a backfill; the run never waits for it, and it gets an allow-listed environment only: no
  key, no host marker) in batches of at most 100 (one flush ends after 60 s, one request after 8 s),
  retried by the next sender and dropped 7 days after they were queued. The sender follows the
  intake's answers: a 429 whose `Retry-After` is at most 60 s is waited for
  once (else the batch stays queued), a 400 naming `events[i]` drops that event and resends the
  rest (at most three per flush), a 413 halves the batch and drops an event too large alone -
  each refused event is one line of the last flush's `rejected` - and a 403, another refusal or no
  answer stops the flush with the outbox kept. Appends and the sender are synchronised by a lock,
  and the sender removes only the lines it delivered or dropped - an event queued while it sends
  stays queued. The sender lock's owner record (`flush.owner.json`) lets `--status` and a refused
  sender say "sender busy since <t>", and after 30 minutes "sender stuck since <t> (pid <n>)". An event that cannot be
  spooled is said and counted (`c3 telemetry --status`); a rating's event is retried and else
  left for `c3 telemetry --backfill-ratings`.
* **Arena votes:** when several reviewers answered one brief and you decided on their findings (the arena,
  below), C3 makes a signed message of that case, due at a random moment within a day. Each `c3 consult`,
  `c3 findings` with a decision and `c3 arena` sends what is due to the hub at its end; the background sender
  of the events sends none. A message holds model names and numbers - which reviewers' findings proved true,
  which were refuted, who reported such a problem as a lesser one, and how many replies, findings and
  recorded steps (a finding made, a decision on it) the case has - and fingerprints of the case's records
  that only this machine's key can make: no text, no path, no name of a project or a person, no time. Some
  messages hold the fingerprints and no model names, such as that of a case in which C3 left its mark in
  some of the replies and not in all; a case that is too large goes out as its own fingerprint and that it
  was too large. The votes are pseudonymous, not anonymous: each is signed with a
  key made on this machine (`<codex home>/c3/telemetry/arena.key`), so the hub can tell that they come from
  the same installation, but nothing in them says whose it is. To know its own votes again C3 writes a
  32-digit mark (`"arena"`) into a consultation's ledger entry in `sessions.json`, which you may commit:
  without the key it says nothing. The votes follow the switch above and have none of their own; none is
  made before the notice that names them was shown. `c3 arena --sent` shows the messages in the telemetry
  home word for word. `c3 arena --forget` deletes at the hub what the key there signed, then the key and
  its messages; what a lost key sent stays at the hub, and the hub's nightly backups keep what was deleted
  for up to 14 days. `c3 arena --confirm-github` lets the votes count for a GitHub account: it prints a code
  that you type on the hub's page, signed in there with GitHub, and waits up to ten minutes for it. The hub
  then keeps a keyed hash of the account's id with your key, not the account's name. `c3 arena
  --forget-github` removes that link and leaves the votes, `c3 arena --forget` removes both. C3 sends these
  requests only when you type one of the commands, and only with telemetry on. The two GitHub commands are for
  the person at the keyboard: an AI assistant does not run them and does not ask for the code.
* **Ideas, faults, complaints:** `c3 suggest "<text>"` (also `c3 complain`; `--kind idea|fault|complaint`, `--file
  <path>`) prints the exact payload (your text plus the last ledger entry's summary - classes only), asks before
  sending, and prints a public reference. Without a terminal it asks nobody: it prints a code of that payload, and only
  the same command with `--yes <code>` sends it. In Claude Code the plugin also makes Claude Code ask you before such a
  command runs; on the other hosts there is only the code, which an assistant could type without asking you. A text over 8 KiB is refused, not cut. The reference looks
  like `T-7KQ4-M2XZ` to quote on the forum section <https://xelth.com/F/p/c3> or in a mail.
* **Delete my data:** `c3 forget-me` first deletes the arena votes as `c3 arena --forget` does (the key proves
  them, no reference is needed). Then it (or `c3 telemetry --forget --public-ref <ref> [--local]`, which
  leaves the votes alone, or `DELETE https://xelth.com/T/v2/instances/<instance_id>?public_ref=<ref>`)
  asks the intake to remove every event and complaint of this instance id - proved by a complaint's public
  reference: that of a recorded deletion, the one you typed, the last one stored, in that order until one is
  confirmed - and removes the local salt, outbox and references only AFTER the intake confirmed it. It shows
  what it will do and asks first; if anything of that changed by the time the files are locked, it removes
  nothing. A DELETE the intake does not confirm removes nothing locally: the deletion stays recorded
  (`forget-pending.json`), and no event or complaint is queued or sent until `c3 forget-me` retried it.
  `c3 forget-me --local` asks the intake first, too, when C3 has a reference, and removes the local files also
  when the intake answers that it has no such complaint; without a reference it removes the local files alone.
  The arena votes it deletes at the hub all the same. The hub's nightly backups keep what was deleted there for
  up to 14 days.
* **`c3 telemetry`:** `--status` (the switch and its source, the intake, the outbox, the events
  not spooled since the last flush, the sender lock's owner, a pending deletion, the last flush,
  the instance id, the arena votes queued and acknowledged),
  `--flush`, `--forget`, `--backfill-ratings [--dry-run]`. The intake is
  `CODEX_CONSULT_TELEMETRY_URL` when set (https only; plain http only to a loopback host in test
  mode), else `https://xelth.com/T`.

Client rules and a 30-line Rust reference client:
[xelth.com/docs/t-hub](https://github.com/xelth-com/xelth.com/tree/main/docs/t-hub).

### Updating C3

C3 checks whether a newer release of itself exists and tells you — it never updates on its own.
The source of truth is the git **tags** of this repository, read once a day through the
unauthenticated GitHub tags API (`https://api.github.com/repos/xelth-com/C3/tags`); the newest
release is the highest `v<major>.<minor>.<patch>` tag, compared with the running binary's version.

- **The offer.** The SessionStart hook prints one extra line when a newer release is on record:
  `c3: update available v<latest> (installed <installed>) - review:
  https://github.com/xelth-com/C3/blob/v<latest>/CHANGELOG.md ; apply: c3 update --apply`. It
  refreshes the cached answer at most once every 24 h, within a 3 s budget, and is silent on any
  failure — a broken or offline check never delays or breaks a session.
- **The check.** `c3 update` (or `c3 update --check`) forces a check now and prints the installed
  and latest versions, whether an update exists, the changelog URL, the install kind it detected,
  and the exact commands `--apply` *would* run — then changes nothing. It exits `0` when up to
  date, `3` when an update exists (so a script can branch) and `1` on a fetch failure.
- **Applying.** `c3 update --apply` installs, stopping at the first failure, and every step is bound
  to the COMMIT the GitHub API named for the release (`latest_sha`), never to a tag name: (a)
  `cargo install --git https://github.com/xelth-com/C3.git --rev <latest_sha> --locked c3-cli`
  (plus `--features index-surreal` when the running binary was built with the indexed bundle); (b)
  if a **clean** source checkout on a branch is known (config `source_checkout`, env
  `C3_SOURCE_CHECKOUT`, or the git work tree around `CLAUDE_PLUGIN_ROOT`), the release tag is
  fetched from the canonical `https://github.com/xelth-com/C3.git` (never the checkout's `origin`)
  into a temporary ref, its peeled commit is compared to `latest_sha` (a mismatch skips the sync
  with "release tag does not match the GitHub API commit"), the checkout's identity (path, branch,
  HEAD, cleanliness) is re-checked right before the merge, and only then `git merge --ff-only
  <latest_sha>` runs - a dirty tree, a detached HEAD, a changed branch or HEAD, or a
  non-fast-forward is printed and skipped, never failing (a); (c) `claude plugin update c3@c3` when
  `claude` is on PATH, else it prints that command to run by hand. It refuses when you are already
  up to date or the check failed, and never touches a dirty checkout.
- **The off switch (default ON).** Set `C3_UPDATE_CHECK=off`, or `"update_check": false` in
  `<codex home>/c3/config.json`, to silence the automatic hook check. `c3 update` run by hand still
  checks. Nothing here is ever written outside `<codex home>/c3/`, no redirect is ever followed, and
  nothing but the plain GET is ever sent.
- **Throttle and stale-offer policy.** The cache records the last successful check (`checked_at`)
  separately from the last attempt (`attempted_at`). The automatic hook does not attempt a refresh
  within 24 h of a success or within 1 h of a failed attempt, and it offers only from a success
  younger than 7 days — an older answer is dropped silently, since the release it names may no
  longer exist. A forced `c3 update` whose refresh fails still prints the cached data, annotated
  `(checked <time>, refresh failed: <reason>)`.
- **Unsigned-release limitation.** `cargo install --git --rev` fetches the source at the API's commit
  over HTTPS from GitHub and builds it locally; the checkout sync verifies that the tag's commit
  equals that sha, but there is **no release signature** to verify yet. The trust you are extending
  is to GitHub's transport and to the `xelth-com/C3` repository, exactly as for a manual
  `cargo install --git`. Signed releases are future work.

### Keeping the reviewer CLIs current

Unlike its own release, C3 does update the reviewer CLIs by itself: `c3 maintain`. Once a week the
SessionStart hook starts a detached pass (the hook never waits for it) and the next session prints
its one-line report.

- **Per engine.** The installed and the latest version are read; when an update exists, the
  INSTALLED version is smoke-tested first, then the update is installed pinned to the checked
  version, `--version` is re-read, the smoke runs again, and a failed smoke rolls the update back.
  The smoke is two real turns through `c3 consult` in a throwaway repository; the second must
  return a random token from a file. codex updates through npm, grok through `grok update`, kimi
  through the vendor installer; a newer agy is
  named and not installed (its updater takes no version, so there is no way back); muse and claude update themselves and are only
  recorded. An engine with a live run or process is skipped and retried the next day. A smoke of a
  roster seat runs through exactly that entry (a one-entry roster), never whatever its provider
  label would resolve to, and is not run when that entry was edited in any field since it was
  chosen. An interrupted update whose new version keeps failing its smoke, with no
  working rollback, is not left frozen: a newer vendor release is tried, the original previous
  version kept as the rollback target.
- **Models.** The ids come from the engines' own lists (`grok models`, `agy models`, and the
  model catalog Vibe keeps in its folder, ids and aliases), from each
  Anthropic-compatible endpoint's `/v1/models` (sent with that endpoint's key; a list is shared
  only by entries with the same endpoint, key variable and plan), and from public catalogs. A
  seated id is replaced only by a successor with the same prefix and suffix and a higher version —
  a higher major included (`qwen3.8-max` -> `qwen4-max`, `glm-5.3` -> `glm-6`; an id without a
  minor counts as `.0`) — and only after the smoke passed on that entry's own plan; the roster is
  backed up first (`.bak-maintain-<date>`) and only that entry's `model` is edited (located by
  parsing, the result checked to differ in nothing else). The roster is re-read and compared with
  the snapshot the smoke was judged on before it is written, and the swap is abandoned when it
  differs (passes are serialised by the pass lock); the new roster then takes the old one's place by
  an atomic exchange, so an edit saved after that comparison is not lost: it is kept next to the
  roster as `<roster>.displaced-<UTC time>` and named in the pass's report (`ATTENTION: a hand edit
  of the roster ... is kept at ...`; on a system without an atomic exchange the roster is not written
  at all and the report says so). A protected or on-request roster entry is
  never smoked or edited: its successor is only announced. So is a successor of a higher major that
  the public catalog lists at more than twice the seated id's list price (prompt or completion):
  "list price N times higher - seat it by hand" - a list price is a signal of what the model costs
  elsewhere, not the plan's own price. A roster id that the catalog spells without a leading token
  naming its maker or its plan's vendor (`kimi-k3.1-pro` on the roster, `moonshotai/k3.1-pro` in
  the catalog) is matched once more without that token, and its successor is written in the plan's
  spelling (`kimi-k3.2-pro`).
- **Public catalogs.** Once a week (inside the pass) or on request (`--models`), C3 reads
  `https://openrouter.ai/api/v1/models` with a plain GET that carries **no key** (https only; never
  an IP address or `localhost`, never a name that resolves to - or an answer that comes from - an
  address that is not global unicast (loopback, private, CGNAT, link-local, documentation,
  benchmarking, reserved, multicast, broadcast; an IPv4-mapped address judged as its IPv4); never
  through a proxy the environment names; at most 3 redirects, each to the same host and port and
  without credentials; one 15 s deadline over all of it - name lookup, connect and the body read
  included, the connect getting only what the lookup left; the read stopped at 4 MB; at most 5000
  ids). Ids are
  `<vendor>/<model>`; a `:variant` (`:free`, `:batch`) is skipped and every id must have the strict
  model-id shape. A catalog id is only a candidate: for any active, unprotected entry — also one
  whose endpoint gives no list, like Alibaba, Xiaomi MiMo or BytePlus — the model part
  (`qwen4-max`) is smoked on the entry's own plan; a failing one is reported ("seen in the catalog,
  not served by this plan") and tried again on a later pass, one smoke per entry and pass. Dates
  decide first: a catalog id needs a date after the seated id's (or, when the catalog does not list
  the seated id, within 180 days); a date more than ten minutes in the future is no evidence (more
  than a day ahead, the id is refused); one dated not after the seated id by ANY public source is
  refused - and once a source dated it older, it stays refused in later passes while its seated
  model is in the roster (at most 500 such records are kept, but the cap never evicts one whose
  seated id is still an active roster model: it applies to the other records, oldest first, and
  when the protected records alone exceed it they are all kept).
  An id of the entry's own list needs no date, but is refused the same way when a public source
  dates both ids. The pass
  also announces "new in the family": a catalog id not seen before with the prefix of a seated id,
  a version not lower and another suffix (seated `gemini-3.8-flash-high`, catalog
  `gemini-4-hydrogen`) — at most 5 per entry, and on a catalog's first collection only ids created
  within the last 30 days. The SessionStart line stays short; `c3 maintain` prints the full list.
  `"model_catalogs": ["<https url>" or {"url": "<https url>", "public": true}, ...]` in the C3
  config replaces the default catalog list; `"model_pages": [{"name": "<label>", "url": "<https
  url>", "pattern": "<regex with one capture group>"[, "public": true]}]` adds vendor pages whose
  every capture is a candidate id. Every source feeds successor candidates, but only the built-in
  catalog and a source declared `"public": true` make its ids published names telemetry may send
  (bound to their vendor - see "The classes" under Telemetry; a Claude id such a source spells with
  dots, `anthropic/claude-opus-4.5`, counts in the claude engine's dash form `claude-opus-4-5` as
  well); an endpoint's own list never does.
  A catalog is identified by its full URL (scheme, host, port, path, query): every configured URL
  is fetched and recorded on its own, and trust is per URL, never per host. A page is shown by its
  label, but its ids are recorded with the URL they were read from and whether that URL was declared
  public then - its trust follows that URL, not the label. A catalog's ids are recorded the same way:
  a catalog declared public only after it was read is published from the next refresh on.
- **By hand.** `c3 maintain` prints the report; `c3 maintain --run [--engine <name>] [--dry-run]
  [--force]` runs a pass now; `c3 maintain --models [--dry-run]` runs only the model step (no CLI is
  checked or updated, the weekly schedule does not move; with `--dry-run` nothing is smoked or
  edited); `c3 maintain --smoke [--engine <name>] [--dry-run]` runs only the smoke.
- **Switches (default ON).** `C3_MAINTAIN=off`, or `"maintain": false` in
  `<codex home>/c3/config.json`, turns the automatic pass off. `C3_MAINTAIN_DAYS` (7) sets the
  interval; `C3_MAINTAIN_MIN_AGE_DAYS` (3) holds a version released more recently than that when
  its date is known; `C3_MAINTAIN_SKIP=kimi,grok` names engines never touched;
  `C3_MAINTAIN_MODELS` is `swap` (default), `announce` or `off` (`off` fetches nothing, an
  explicit `--models` included - it says so and stops); `C3_MODEL_WEB=off`, or `"model_web": false`, turns
  the public catalogs and pages off;
  `C3_MAINTAIN_SMOKE_<ENGINE>=provider::model` names the smoke reviewer of an engine. State lives
  in `<codex home>/c3/maintain/`.

#### The ranking table (acceptor draws)

When the roster marks entries `"acceptor": true`, the bare default and a panel on a standing purpose
(`acceptance`, `core-contract`) draw among the acceptors with `weight = rank factor x budget
multiplier`. The rank factor comes from the Arena coding (webdev) board, and that weight is the only
thing the table is used for: it never seats, holds or refuses a reviewer.

- **The download.** For a roster that marks an active acceptor (nothing is requested otherwise),
  inside the weekly pass or with `c3 maintain --models`, C3 reads the board's
  `overall` rows from the Hugging Face datasets server
  (`https://datasets-server.huggingface.co/rows?dataset=lmarena-ai/leaderboard-dataset&config=webdev&split=latest`,
  100 rows per page) with the same keyless GET as the public catalogs: no cookie, no token, no
  Authorization, the generic `c3/<version>` User-Agent. The answer is untrusted: at most 40 pages
  of at most 2 MB each, a row only with a clean name (at most 120 characters, no control
  characters) and a rating between 300 and 4000, only the latest publish date, and at least 20 such
  rows; anything else leaves the previous table as it was. A dry run fetches nothing.
- **The file.** `<codex home>/c3/maintain/arena.json`, written atomically, and read by the same
  rules as the download's answer: a row with an unclean name or org or a rating out of bounds is
  left out; a file over 8 MiB, with more than 4000 rows, an unclean metadata string or a
  `fetched_at` more than a day ahead is no table. A table older than 35 days, or no table, means
  equal ranks for every acceptor (the draw line says why). For a roster that marks an active
  acceptor `c3 maintain` prints which table is in use (`ranking table: Arena coding board of
  <date>, fetched <date>, <n> rows`), and `c3 router explain --purpose acceptance` prints each
  acceptor's rank, matched row, budget multiplier and weight.
- **The switch (default ON).** `C3_MODEL_RANKING=off` turns the download off and the table is not
  read either: every acceptor ranks equal (`switched off`). `C3_MAINTAIN_MODELS=off` and
  `C3_MODEL_WEB=off` / `"model_web": false` stop the download as they stop the catalogs.

Ranking data: Arena leaderboard dataset (lmarena-ai/leaderboard-dataset on Hugging Face) by Arena,
licensed CC BY 4.0.

### The project folder `.c3/`

Each repository C3 works in has one folder of C3's own: a lowercase `.c3/` at the repository root,
git-ignored as a whole. It holds the manifests (`CONTEXT.md`, `ARCHITECTURE.md`, `ROADMAP.md`,
`TECH_DEBT.md`, `JOURNAL.md`, `OPERATIONS.md`, `ENVIRONMENT.md`, `RUNTIME_STATE.md`,
`DEPLOY_CHECKLIST.md`) and `profiles.json`; `last-report.md`, the report of the last `c3 finish` /
`c3 fail`; `scouts/`; the hand-off `snapshots/` and `lastsnapshot/`; and C3's cache (`anchor`,
`snapshot_seq`, `index/`, `explains/`) - one per repository.

- **Created when needed.** Every command that writes into the folder (`c3 init`, `c3 finish`,
  `c3 fail`, `c3 manifest` and their MCP tools, `c3 scout`, `c3 fetch`, `c3 snapshot`, `c3 index
  build`, `c3 explain` without `--out`) creates it when it is missing, writes each missing manifest
  with a `[STUB: ...]` marker (`c3 doctor` lists them) and adds `.c3/` to `.gitignore` when no line
  ignores it. The SessionStart hook never does, nor does a reviewer or worker C3 started
  (`C3_CHILD`): there a missing folder is a refusal. `c3 doctor` without `--fix` only reports
  "no `.c3/` folder - `c3 init` creates it".
- **An older `.eck/` folder moves once.** When `.c3` does not exist and `.eck/` is a real directory,
  the first writing command (or `c3 doctor --fix`) moves it to `.c3/`. One mover at a time: the
  move is made under a lock file in the repository's git directory, and a command that finds the
  lock held waits a few seconds and then looks again - if the folder has moved meanwhile it uses
  `.c3/`. Inside `.eck/` the old tool's files C3 never reads (`anchor`, `update_seq`,
  `telemetry_queue.json`) first go to `legacy/` and `lastsnapshot/AnswerToSA.md` becomes
  `last-report.md`; the rename of the folder is the last step, so an interrupted move never leaves
  the old tool's `anchor` at the top of `.c3/`. A finished `.c3/` carries a marker file (`layout`),
  written last by its creation or by the move; a `.c3/` without it - one an earlier build left - is
  unfinished: no snapshot anchor is read from it, and the next writing command sends the old tool's
  files at its top, a lone `anchor` included, to `legacy/` and then writes the marker (C3's own cache
  `anchor` is moved in only after that). `.c3/` is added to `.gitignore` (the `.eck/` line stays). A
  move lock whose owner is alive is never taken over; one whose owner is gone is. When the
  move cannot be made now (a run may be live under `.eck/`, the lock is held, a leftover cannot be
  relocated, the rename fails), the command says why and uses `.eck/` for that run
  (`c3 doctor --fix` reports "not moved"); a legacy folder that is gone is never created again. A
  `.eck` that is a symlink or junction is never moved through; when both folders exist nothing is
  merged, C3 uses
  `.c3/` and `c3 doctor` says so. A cache an earlier C3 kept under `<collab>/.c3/` moves into
  `.c3/` entry by entry (an existing entry wins). Until the move, the read-only commands
  (`c3 doctor`, the manifest digest of `c3 explain`) read `.eck/`. Switch (default ON):
  `C3_STATE_MIGRATE=off`, or `"state_migrate": false` in `<codex home>/c3/config.json` - then C3
  does not move `.eck/` and creates and uses `.c3/` for its own files; a collab directory you place
  under `.eck/` is still used as given. Beside a real `.eck/` every C3 command creates `.c3/` only
  under the move lock, whatever the switch, so a process with the switch off never splits a move
  another process makes (while that lock is held the command uses `.eck/` for that run and says so).
- **`.c3` must be a real directory.** C3 never writes, reads or moves through a link: a `.c3` that
  is a symlink, junction or other reparse point is refused by every writing command (nothing is
  written, nothing is created beside it) and reported by `c3 doctor`; a consultation, panel or work
  run whose collab directory lies in a linked `.c3` or `.eck` - or reaches the folder through
  another link, or whose task directory or `handoffs/` (`work/`) in the folder is a link - is
  refused at its start and creates nothing, and the read-only commands read
  neither; a `legacy/`, `lastsnapshot/` or collab directory reached through a link stops that step
  of the move and is reported (by name - remove the link and the move goes on), never followed.
  What C3 writes and moves inside the folder goes through directory handles, so a directory
  swapped for a link meanwhile cannot redirect it.
- **A collab directory inside the folder follows the move.** With `--collab-dir .eck/collab` (or the
  MCP `collab_dir`) on a repository whose folder already moved, the records are read and written at
  `.c3/collab` (one line on stderr says so; a collab path never creates a new `.eck/`). A path is
  normalised before it is looked at: `sub/../.eck/collab`, `./.eck/collab` and the absolute form are
  `.eck/collab`. With `.c3/collab` on a repository that still has `.eck/`, a real consultation or
  work start moves the folder first; every other command (`c3 pack`, `c3 explain`, `c3 index`,
  `c3 providers`, `c3 findings`, `c3 consult --status` / `--dry-run`, `c3 work --status`, `c3 doctor`
  without `--fix`, ...) reads the records at `.eck/collab` and moves nothing. The move is never made
  while a run may be live under `.eck/` - a directory or record that cannot be read counts as a live
  run - and a consultation or work run that starts under `.eck/` creates its records under the same
  lock, so it cannot slip in between the check and the rename. The SessionStart hook never moves.
- **No snapshot by default.** `c3 finish` / `c3 fail` write the report, the journal entry and (finish)
  the commit. `--snapshot` (MCP: `"snapshot": true`) adds the hand-off snapshot for a web reviewer
  that has no bridge; `c3 snapshot --state` writes one on its own.
- **Untracked files are not taken along.** `c3 finish` commits the changes of tracked files and what is
  already staged. Every other untracked file stays out and is named (20, then a count) with the way to
  include it: `--add <path>` for one file or folder (repeatable; MCP: `"add": [paths]`),
  `--include-untracked` for all of them (MCP: `"include_untracked": true`). `--staged-only` (MCP:
  `"staged_only": true`) commits exactly the index; a pre-finish check that changes the index ends it. A commit hook of
  the repository may still add files: finish names them, puts them through the same gates and takes the commit back when
  one refuses; commits a hook makes on top of it are looked at too, but stand. A changed tracked file git was told not to look at (`assume-unchanged`, `skip-worktree`) is named, not taken. The one exception: in a repository without a
  `.gitignore` finish makes one (it keeps C3's own files out of git), commits it and names it. Ignored files and the run files C3 never commits
  (event streams, locks) are not listed.
- **Pre-finish checks.** A repository's own checks go in `.c3/config.json`, e.g.
  `{"finish_checks": ["cargo fmt --all -- --check"]}`: an array of command lines. `c3 finish` runs
  them BEFORE it writes or stages anything - in order, in the repository root, through the shell
  (`sh -c`, Windows `cmd /D /S /C`), each under a 120 s deadline that stops it with everything it
  started, each with `C3_CHILD=1`. The first one that fails ends it: `c3 finish` prints its name,
  its exit code and the last 20 lines of its output, and nothing is written, staged or committed.
  `--skip-checks` (MCP: `"skip_checks": true`) finishes without them and says so in its output and
  in the journal entry. No file
  or no key: no checks. A file that does not parse refuses the finish (fix it, or `--skip-checks`).
  The file is per repository and only read - C3 never creates it.
- **The secret gate reads values, not words.** Before it commits, `c3 finish` scans the lines the
  commit adds with the pack redactor and refuses a secret-shaped value (naming the file and the
  kind, never the value; a file's name counts like its content, and is printed redacted); `--allow-secret <path>` (MCP: `"allow_secret": [paths]`) lets a reviewed
  file through, never the commit message. A keyword assignment (`password`, `secret`, `token`,
  `api_key`, ...) with a quoted value of 8 or more characters is a secret, a plain word too; the
  one exception is the bare keyword `auth` followed by one single word of letters (`auth =
  "endpoint"`), which names a mode. A passphrase or a key under `auth` is still refused.
- **Kept out of what leaves the machine.** Reviewer packs, snapshots, `c3 fetch` and `--diff`
  patches leave out a `.c3/` or `.eck/` directory at any depth (compared case-insensitively on
  Windows and macOS). The
  project's "never put in AI context" list is `.c3ignore` (gitignore syntax, per directory); a
  directory without one still has its `.eckignore` read.
- **What a one-revision `--diff` sends.** `c3 consult --diff <rev>` (one revision, diffed against
  the working tree) puts the tracked changes into the patch and leaves untracked files out. Before
  the reviewer starts the run says how many untracked files were left out and names up to ten (a
  name with a control or format character is counted, not shown) - on stderr, in the handoff's
  warnings and in the ledger's `diff` record (`untracked_left_out`, `untracked_left_out_count`).
  `--diff-untracked` (MCP: `diff_untracked`) puts the content of every untracked, not ignored file
  into the patch as well; the redactor only replaces values that look like secrets, and the run
  names those files the same way (`untracked`, `untracked_count`). `--diff-tracked-only` is still
  accepted and names the default.
- **A patch file is never replaced.** The `--diff` patch is written into the task's handoffs as
  `<stem>.<sha256>.patch`, named by the full sha256 of its bytes. A file already at that name with
  the same bytes is reused; one with other bytes (or a link, a directory) is never overwritten and
  the run fails instead. The patch is published by a hard link, which fails on an existing name; on
  a file system without hard links it is published under a name of its own,
  `<stem>.<sha256>.<32 hex>.patch`, by a rename onto that fresh name. The prompt and the ledger's
  `diff.patch` name the file the run wrote; a patch an older build wrote under the short name
  (`<stem>.<8 hex>.patch`) is another file and is left alone.
- **Old rule text.** `c3 doctor` reports a C3-written rules file that still has an old template
  sentence naming `.eck/`, and `c3 doctor --fix` replaces exactly that line with the current one;
  a sentence the user rewrote is reported and left alone.
- **Old skill copies and three warnings.** `c3 doctor` names `.agents/skills/eck-*`, the old copies of
  the plugin's `c3-scout` / `c3-fetch`; `--fix` removes those that are still as C3 or eckSnapshot
  shipped them. It also warns, without failing, when Muse's skill lock does not hold the installed C3
  skill files, when the Z Code marketplace copy in the home (`C3-zcode-market`) names another version
  than the plugin beside it, and when a task's `state.md` waits on the operator's word without saying
  the question. `--fix` lets Muse install those skills again and writes that version.

### Keeping a repository's model settings current

A project's own agent files can pin an old model and so quietly run a worker on a stale one. C3
both reports this (`c3 doctor`) and repairs it in place.

- **What is refreshed.** A `.claude/agents/*.md` whose frontmatter `model:` pins a concrete Claude
  id (`claude-opus-4-8`) is rewritten to the floating alias (`opus`) so the worker follows the
  newest model; a pin that names no known family is reported but left for a human. The
  repository-root `AGENTS.md` (eckSnapshot wrote a model into it; Codex, Muse and Z Code read the file) follows the roster: when
  one of the active roster entries is the successor of its `model:` (same family and suffix, a
  higher version), its line is rewritten to that id (keeping the original casing, `GLM-5.3` ->
  `GLM-5.4`, `Qwen3.8-Max` -> `Qwen4-Max`), never to an id the maintain state's catalog dates as
  not newer (`grok-4.20` is older than `grok-4.7`) — and because `c3 maintain` only seats a
  successor after its smoke passed, `AGENTS.md` never runs ahead of a tested id. Each edit changes
  one line and nothing else, and is **left uncommitted** for `c3 finish`.
- **When.** `c3 doctor --fix` applies the repairs and then reports what is left; the SessionStart
  hook applies them automatically and prints one line only when it changed something. No git
  command is run and nothing is written outside the repository (an agents directory or a file that
  is a link or another reparse point is skipped; a `.git` that is no repository, and `GIT_DIR` set
  in the environment, mean no repair). A file is replaced after it is read again: a file that
  changed since the repair read it is left as it is, and the replacement is an atomic exchange, so an
  edit saved after that re-read is not lost - it is kept next to the file as
  `<file>.displaced-<UTC time>`, the hook line ends with `ATTENTION: a hand edit of <file> ...`, and
  `c3 doctor` names every such file until it is removed (on a system without an atomic exchange the
  file is not written at all and the line says so). The hook does not do this inside a session C3 itself started:
  every reviewer, worker and launcher probe, and every child of `c3 update`, gets `C3_CHILD=1` and a
  `C3_CHILD_ROLE` (`reviewer`, `worker` or `maintenance`), so a read-only reviewer on the `claude`
  engine cannot change the tree it reviews and a worker's patch holds only its own change. The CLI
  holds the same line, deny by default: in a reviewer or worker child, and anywhere inside a
  throwaway reviewer worktree, C3 runs only the reading forms it also offers a child over MCP
  (`providers`, `consult --status`, `findings --list`, `index query`, ...) and a few local status
  reads (`budget show`, `branches` without an edit, ...); every other command refuses with one line
  and exit 1 before it starts. A host hook decides after entering the event's working directory. The
  hook, `c3 doctor --fix` and `c3 branches --set` / `--clear` / `--close` / `--default` keep their
  hands off for a child of any role, and for a working directory inside a throwaway reviewer
  worktree (recognised by C3's full name, `c3-kimi-wt-` plus 32 hex digits, and a `.git` file) even
  when the mark was dropped. The mark is an environment variable: a child with a shell (a `c3 work`
  worker, a codex reviewer in workspace-write) can unset `C3_CHILD` or claim
  `C3_CHILD_ROLE=maintenance`, and the worktree rule ends when it changes directory to the main
  checkout. The guard stops accidental recursion and read-only reviewers; it is not a sandbox.
- **Switch (default ON).** `C3_REPO_MODELS=off`, or `"repo_models": false` in
  `<codex home>/c3/config.json`, turns the automatic hook refresh off (`c3 doctor --fix` is always
  explicit).

### Claude Code's idle compaction

Claude Code can compact a conversation that sat idle just before its prompt cache expires, when the
context holds at least 200 000 tokens. C3 lowers that threshold: when the `env` object of Claude Code's
user settings (`settings.json` in `CLAUDE_CONFIG_DIR` or `~/.claude`) has no
`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`, C3 adds it with the value `"100000"`. A value that is there is
never changed, and nothing else in the file is.

- **When.** By itself at a session start of every host (`c3 hook`), with one line when it wrote, and on
  `c3 doctor --fix`; never inside a child C3 started. `c3 doctor` shows the state, or why C3 does not
  write (a link, a read-only file or one that cannot be opened for writing, a leftover of an
  interrupted write of C3 in the folder, a `CLAUDE_CONFIG_DIR` that is not absolute): information, not a
  finding.
- **An edit saved during C3's write** is kept beside the file on Windows (`settings.json.displaced-<time>`),
  and a second line names it. While `settings.json` is missing and such a file, or the `.displaced`
  leftover of an interrupted write, lies in its folder, C3 creates no new file and every session start
  names it in one line.
- **Switch (default ON).** `C3_IDLE_COMPACT_MIN_TOKENS=<100000 to 10000000>` names another value; `off`
  (or `0`) keeps C3 out.

### Branches and worktrees

Branches integrated by cherry-pick look unmerged forever, and a branch's state usually lives only in
one session's memory. C3 keeps the state in the repository and checks it.

- **The record.** One line stored as the branch description (`git config branch.<name>.description`),
  shared by every worktree and gone with `git branch -d`:
  `c3: <state> | <owner> | <YYYY-MM-DD> | <text>`. Three states: `work` (in work; the owner names the
  session or person), `waits` (finished, waits for the operator; the text is the question put to
  him), `parked` (a WIP put aside; the text is the condition for merging it). A description whose
  first line is not such a full record (a note starting with `c3: hello` included) is somebody's own
  note: it is kept byte for byte, and the branch counts as unrecorded; so is a line whose date field
  is not a real `YYYY-MM-DD`. A description C3 cannot read exactly is never written over; the
  description is read again immediately before the write, and the write is skipped when it changed
  since C3 read it (a writer landing between that re-read and git's own write is not seen).
- **The default branch** is found independently of the checkout: `c3.defaultBranch` in the local git
  config (`c3 branches --default <name>`; it wins), then `origin/HEAD`, `init.defaultBranch`, `main`,
  `master` - each only when that local branch exists. Otherwise it is reported unknown (a `c3
  doctor` finding) and no branch counts as merged.
- **`c3 branches`** lists every local branch but the default one, and every worktree other than the
  default branch's: the recorded state, `merged` by ancestry or — when not — whether its patches are
  already on the default branch (`git cherry`: patch equivalence, the cherry-pick case; a later
  revert is not seen), commits ahead, the last commit date and the worktree path. The patch check
  costs two git processes per unmerged branch and runs for the first 50 (those without a recorded
  state first); the rest are listed "patches not checked". A branch is **unknown** when it is
  neither merged nor recorded. It also
  shows the start folder (the primary worktree): its branch, how far it is behind the default
  branch's upstream as the local refs know it (no fetch) and its uncommitted-change count. `--json`
  gives the same data. `c3 branches --set <branch> --state work|waits|parked --note "<text>"
  [--owner <name>]` records a state (the owner defaults to `CODEX_CONSULT_COORDINATOR`; `waits` and
  `parked` need a note); `c3 branches --clear <branch>` removes it; `c3 branches --record-unknown
  --state <state> --note "<text>"` records that state on every unknown branch at once (one line per
  branch; for a project whose first listing shows every old branch as unknown). All of them refuse
  inside a session C3 itself started (`C3_CHILD`). Nothing is ever merged.
- **`c3 branches --close <branch>`** does what a session does by hand after a merge, and only then:
  the branch must be merged into the default branch by ancestry (or have every patch there, `git
  cherry`) and `git branch -d` itself must accept it (merged into its upstream, else into the
  current checkout's HEAD - checked first, so nothing is half done); its worktree, when it has one,
  must be clean, not locked, not the start folder nor the checkout C3 runs in, and free of links
  that lead outside it. Then `git worktree remove` WITHOUT `--force` and `git branch -d`. Anything
  else is refused with the reason; nothing is ever forced. Refused inside a C3 child.
- **The checks.** `c3 doctor` reports unknown branches and unrecorded worktrees as leftovers (exit 1)
  and warns, without changing the exit code, when the start folder is off the default branch or
  dirty. The SessionStart hook prints one line only when there is something to say (cheap: ancestry
  only, no `git cherry`; read-only; silent inside a C3 child and outside a git repository).
  `c3 finish` names unknown branches and worktrees after its commit and never refuses because of them.
- **Switch (default ON).** `C3_BRANCH_CHECK=off`, or `"branch_check": false` in
  `<codex home>/c3/config.json`, turns the hook line off (`c3 branches` and `c3 doctor` are explicit).
- **A red CI run is named.** `c3 finish` (after its commit) and the SessionStart hook ask `gh run list
  --branch <default>` for the latest completed run (a pull request's run does not count) and print
  `CI: the latest completed run on main failed (run <id>) - gh run view <id>` when it failed - no
  run title or other text from GitHub; never a refusal, every git and gh process under one 10 s
  (hook: 3 s) deadline, silent without `gh`, a login, a GitHub remote (the remote URL's host is
  `github.com`, `www.github.com` or `ssh.github.com`) or a default branch. The branch is the one the
  clone names (`c3.defaultBranch`, else `origin/HEAD`); when the clone names none, `gh repo view`
  is asked once for GitHub's default and the answer is kept for a day - a local `main` is never
  taken for it. The hook asks once a day per repository: the session that creates the day's claim
  file asks, another one starting at the same moment prints nothing. Switch (default ON):
  `C3_CI_CHECK=off`, or `"ci_check": false` in `<codex home>/c3/config.json`.
- **Old rule text is completed.** `c3 init` never rewrites `.claude/rules/02-delegation.md`; `c3 doctor`
  reports a C3-written copy that lacks the "BRANCHES AND WORKTREES" section and `c3 doctor --fix`
  appends exactly that section. C3 recognises its own copy by the template's title line alone;
  `--fix` only ever appends the section and changes no existing byte, and a file without that line
  is only reported.
- **C3's own throwaway worktree.** Before the `kimi` engine removes the worktree its reviewer ran in,
  every symlink and junction inside it is unlinked without being followed, and the rest is removed
  through directory handles, so the removal can never empty a checkout a link points into. A
  removal that meets an entry it cannot remove (a locked file) removes everything else, names up to
  ten entries left and keeps the worktree's `.git` file, so the worktree stays listed for
  `c3 doctor --fix`, which finishes it once the obstacle is gone. Such a worktree (directly in the
  system temp directory, named exactly `c3-kimi-wt-<32 hex digits>`) is never a finding while its
  run lives: the run records its process in the worktree's git admin directory, and a worktree whose
  record cannot be written is not used. Once that process is gone, or the worktree's folder is gone
  (git calls it prunable), it is a "stale c3 worktree" in `c3 branches` and `c3 doctor`, and `c3
  doctor --fix` removes it the same link-safe way. A throwaway path that is itself a link, one
  without an owner record (whatever its age), one whose owner cannot be checked (its start time
  cannot be read) and one whose run left a reviewer process that is still alive are reported and left
  alone. Every read path runs git with `GIT_OPTIONAL_LOCKS=0`,
  so no check ever rewrites or locks the index.

### Build

```sh
cargo build --release          # target/release/c3
./target/release/c3 --version
./target/release/c3 providers --short   # the reviewer availability line
cargo test && cargo clippy --all-targets -- -D warnings
```

#### Light bundle or indexed bundle

- **Light bundle (the default).** `cargo install --path crates/c3-cli` builds without
  SurrealDB, in minutes; `c3 index` reports `none`. Every consultation works: the reviewers
  that run through a vendor CLI read the repository themselves.
- **Indexed bundle.** `cargo install --path crates/c3-cli --features index-surreal` adds the
  embedded SurrealDB code index (~26 min more to build, ~180 MiB store per project). Build it
  for the `http` engine's reviewer packs, whose periphery then comes from the index.
- **Invariant:** the index is never required for a consultation. CI builds the default on Linux and
  Windows and the indexed bundle on Linux.

#### Platforms

C3 is developed on Windows 11; the same tree builds, lints and tests on Ubuntu x86_64, and
`.github/workflows/ci.yml` runs fmt, clippy and the test suites on `ubuntu-latest` and
`windows-latest` (the `index-surreal` build only on Ubuntu). macOS is not supported yet: C3 builds
there, but it cannot see processes, so a hung reviewer's children are not confirmed as ended and an
interrupted isolated worker cannot be settled (one trial on 2026-12-15, macOS 15 on Intel: 1844 tests
passed, 28 failed, all for this reason). What differs on Linux: process liveness and the tree kill come from `/proc` and `kill` instead of the Win32 APIs
(both go by parent and start time, `taskkill /T` is not used), the file locks are `flock` advisory locks instead of share modes, and a detached run
is a child in its own process group; the files written are the same bytes. For a sandbox whose
egress proxy carries the credential and re-terminates TLS, the `http` engine honours `HTTPS_PROXY`,
`C3_HTTP_AUTH_PROXY=<host,...>` (no `Authorization` header, no key read) and
`C3_HTTP_CA_BUNDLE=<pem>` (extra trust anchors) - see `docs/port/linux-port.md`.

The workspace has five crates: `crates/c3-core` (contracts and file formats), `crates/c3-votes` and
`crates/c3-votes-client` (the arena votes as pure functions: what the hub checks, what the client
decides), `crates/c3` (the runtime modules) and `crates/c3-cli` (the binary).

#### The arena

A local rating of the reviewers by the problems the judge proved. After checking a finding, record its
severity and what you ran: `c3 findings --task <task> --id F02-1 --severity blocker|major|minor|note
--evidence "<what was run>"`; a false claim is `--status rejected --note "<why>" --evidence "<what was
run>"`. `c3 arena` then compares every two models that answered the same question: the same purpose, brief,
tree, base commit and diff (`--cases` lists the cases, `--json` for a program). It does not decide who
reviews. With telemetry on, the cases you decided also go to the hub as signed messages: see "Arena votes" under
Telemetry.

#### Known limits

- **Claude endpoint preflight:** the `claude --version` probe proves the launcher runs, not that it
  takes a `-p` turn; a launcher that answers `--version` but rejects the turn fails its first turn,
  and one whose `--version` needs the token is reported unavailable; `docs/port/wave4-claude.md`.
- **Claude transcript guard:** the derived location reads the child's `CLAUDE_CONFIG_DIR`, else
  `USERPROFILE` (Windows) or `HOME` (elsewhere) - Claude Code's `os.homedir()` sources - and
  refuses when neither is set; a wrapper launcher that sets `CLAUDE_CONFIG_DIR` inside itself is
  not seen before the spawn (the strict tree check fails such a run after its turn).
- **No kill without a record:** a reviewer tree is killed only when the record naming it is on
  disk - the recovery record, its fallback or `<codex home>/c3/pending-kill/<task>-<run id>.json`;
  all three failing, the tree is left alive and the task refused while it runs. A helper left by an
  EXTERNAL death of its recorded ancestors (not by C3), below an unrecorded intermediate and with a
  command line unrelated to codex, is not detectable -
  `docs/port/wave7-acceptance-fixes.md`, "7b".
- **A helper whose parent has gone:** a stop follows parents and start times. A helper whose own parent had
  ended by itself before C3 looked is not found, and on Linux neither is one whose parent started it and
  ended, by itself or stopped by C3, between two of C3's looks; the stop then reads as confirmed although
  that helper still runs. Linux has a second trace: every engine child carries `C3_TURN=<uuid>` in its
  environment, and what still carries it after a stop is named with its pid, left running, and keeps the stop
  from reading as confirmed. A helper that cleared its environment, and any on Windows and macOS, is not found so.

### License

MIT — see [LICENSE](LICENSE).
