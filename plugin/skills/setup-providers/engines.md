# Per-engine wiring for setup-providers

Sections 4b-4e of the `setup-providers` skill, moved here unchanged so `SKILL.md` stays small, 4f (the `mimo` engine) and 4g (the `qwen` engine).
Read the one section you are wiring; `SKILL.md` keeps the invariants, sections 1-4 and the final verify.

## 4b. Add an OpenRouter reviewer (the `http` engine)

The `http` engine sends one OpenAI-compatible `chat/completions` request built from a
reviewer pack — no CLI, no subscription, no tools. It is the path for someone who will not
juggle subscriptions and consults rarely: an API concentrator (OpenRouter by default) or
any endpoint that speaks the same wire shape.

**The key is never yours to touch.** The user sets the environment variable themselves
(e.g. `OPENROUTER_API_KEY`); you never ask for it, print it, echo it, log it, read it
back, or write it to any file. You only ever confirm it is *set* through `c3 providers`.

The plugin's roster validator knows only `codex`/`agy`/`muse`/`claude`/`grok`/`kimi` and refuses the whole
file on any other engine, so an `http` reviewer does **not** go in `reviewers[]`. It goes under
the top-level `ext.c3.reviewers` array, which the plugin validates as an object and
ignores — C3 reads and validates it and appends the reviewer after the plugin's entries:

```json
{
  "roster_version": 1,
  "reviewers": [
    { "provider": "openai", "model": "<the ChatGPT-plan model>", "panel": "weighty" }
  ],
  "ext": { "c3": { "reviewers": [
    {
      "provider": "openrouter",
      "model": "openai/gpt-5",
      "engine": "http",
      "lab": "openai",
      "weight": 1,
      "base_url": "https://openrouter.ai/api/v1",
      "key_env": "OPENROUTER_API_KEY",
      "json_object": true,
      "headers": { "HTTP-Referer": "https://xelth.com", "X-Title": "c3" },
      "purposes": ["diff-review"],
      "roles": ["security"]
    }
  ] } }
}
```

- `base_url` must be `https://` (parsed strictly: a host, no userinfo/query/fragment; plain
  http only to a loopback IP literal - `127.x.x.x` or `[::1]`, never the name `localhost` - under
  `CODEX_CONSULT_TEST_MODE=1`, a test harness's listener);
  `key_env` is the *name* of the variable the key is read from (a valid environment-variable
  name), never the key. **c3 sends a variable only to the host it belongs to:** a known key
  (`OPENROUTER_API_KEY`→openrouter.ai, `OPENAI_API_KEY`→api.openai.com, and the Anthropic /
  Gemini / Google / Mistral / DeepSeek / Groq / Together / xAI keys to their hosts) must go to
  that host or a subdomain; any other endpoint needs a variable the user created for c3 whose
  NAME encodes the one host it may be sent to: `C3_KEY_` + the host upper-cased, `.` written `_`
  and `-` written `__` (so `api.example.com` → `C3_KEY_API_EXAMPLE_COM`, `my-llm.internal.example`
  → `C3_KEY_MY__LLM_INTERNAL_EXAMPLE`). A custom key works only for that exact host (no subdomain
  rule; an IP literal cannot use one), and a refusal names the variable to create for the host in
  hand. Anything else is refused — e.g. `OPENAI_API_KEY` with an openrouter base_url, or a
  `C3_KEY_` variable pointed at a host its name does not encode. Header names/values carry no
  CR/LF, must be RFC 7230 tokens, and c3 refuses the ones it controls (`Authorization`, `Cookie`,
  `Host`, `Content-Type`, …) and any name that suggests a credential (`key`, `token`, `secret`,
  `auth`, `password`, `credential`, `session`) — the roster holds no secrets. Refusals report the
  JSON type found, never the value, so a key accidentally pasted into a field is never echoed. `json_object` (default
  `true`) sends `response_format: {"type":"json_object"}`. `pack_tokens` (0..=200000, default
  12000) sizes the pack's periphery for this reviewer; `--pack-budget <n>` overrides per run.
- **Billing guard.** A subscription-engine label (`codex`, `chatgpt`, `muse`, `agy`,
  `antigravity`) is refused outright. A lab label (`openai`, `gemini`, `google`, `meta`) is
  refused unless the entry says `"api_billing": "accepted"` — a user who really wants
  per-token billing at a lab that also sells them a subscription says so once, here. A
  concentrator label like `openrouter` is fine.

**Without a roster** (a one-off), run it directly — the defaults are OpenRouter's:

```
c3 consult --task <t> --brief <brief.md> --artifact <file-to-review> \
  --engine http --provider openrouter --model openai/gpt-5 --dry-run
```

`--base-url <https url>` and `--key-env <NAME>` override the defaults; the key itself is
never a flag. The `http` reviewer receives only the sanitized pack, so the run needs a
`--brief` and at least one `--artifact` (the files to review, shown in full).

## 4c. Claude through the `claude` engine (Claude Code headless)

The `claude` engine drives Claude Code headless (`claude -p`) as a reviewer - the Claude
subscription works only through Anthropic's own CLI signed in by the user; c3 never calls the
API itself for this engine. Full contract: the README, "The `claude` engine".

1. **Install** (ask the user): Claude Code - the native installer puts `claude.exe` into
   `%USERPROFILE%\.local\bin` (`~/.local/bin/claude` elsewhere), or `npm`. c3 finds it by
   itself (PATH names `claude.exe`, `claude.cmd`, `claude`, then that native location);
   otherwise `--engine-exe <path>` or `CODEX_CONSULT_CLAUDE_EXE`. Check: `claude --version`.
2. **Sign in - the USER does it:** `claude auth login` in their own terminal, or `/login` in
   an interactive Claude Code session. You never handle a login, a token or a credential.
3. **Auth - ask the user:** `subscription` (the default: the signed-in Claude subscription;
   every turn must prove that no API key was used), `api-key` (per-token billing: the USER
   sets `ANTHROPIC_API_KEY` as a user variable; you never create, print or paste it) or
   `endpoint` (a coding plan, step 6). An INHERITED `ANTHROPIC_BASE_URL`, Bedrock, Vertex or
   Foundry setup is out of scope and never reaches the reviewer.
4. **The model - the USER decides:** required, one of the engine's table: `opus`, `sonnet`,
   `haiku`, `fable`, `claude-fable-5-2`, `claude-fable-5-1`, `claude-fable-5`, `claude-opus-5-5`, `claude-opus-5`,
   `claude-opus-4-8`, `claude-opus-4-7`, `claude-opus-4-6`, `claude-sonnet-5-5`,
   `claude-sonnet-5`, `claude-sonnet-4-6`, `claude-haiku-5-5`, `claude-haiku-4-5` - each may
   end with `[1m]`; spelled exactly so (lower case: `OPUS` is refused). A new Claude model needs no c3 release: any id of the published shape `claude-(fable|opus|sonnet|haiku)-<digits>[-<digits>]` (case-sensitive, optional `[1m]`) is also accepted. An alias floats; c3 pins each thread to the id its first turn resolved.
5. **Roster entry:** `{ "provider": "anthropic", "engine": "claude", "model": "claude-opus-5-5",
   "auth": "subscription", "panel": "weighty" }` - `codex_config` is refused, `auth` is never
   `none`. The claude members of one panel run one at a time; `"parallel": {"anthropic": 2}`
   raises it.
6. **A coding plan's Anthropic-compatible endpoint (auth `endpoint`):** `{ "provider":
   "ZAI-claude", "engine": "claude", "model": "glm-5.3", "auth": "endpoint", "endpoint": {
   "base_url": "https://api.z.ai/api/anthropic", "env_key": "ZAI_API_KEY" }, "plan": "zai" }`.
   `endpoint` is required with this auth and refused with the others; `env_key` is the NAME
   of the variable the USER sets; `timeout_ms` is optional (default 3000000). The model is the
   provider's own id - an Anthropic id (`sonnet`, any `claude-*`) is refused, because only a
   model the subscription cannot serve proves that the endpoint was billed. Examples: z.ai
   `https://api.z.ai/api/anthropic` + `glm-5.3`; Xiaomi MiMo
   `https://token-plan-ams.xiaomimimo.com/anthropic` + `mimo-v2.6-pro`; Kimi Code
   `https://api.kimi.ai/coding/` + `k3` (or `k3.2-flash`). Entries that share a `plan` share its quota and run
   as one scheduling group across engines.
7. **Check:** `c3 providers` shows the claude row `engine claude` with `ok: signed in
   (claude.ai subscription)` (an endpoint row: `ok: env ZAI_API_KEY set` - no `claude auth
   status`, no live request; only `claude --version`, which must run). Then a dry run: `c3 consult --task setup-check --prompt ping
   --dry-run --engine claude --model sonnet` - its `preflight :`, `child env :` and `command :`
   lines; an endpoint entry adds an `endpoint    :` line.
8. **Read-only:** the reviewer has Read, Grep and Glob only; c3 FAILS a claude run when the
   working tree or the collab directory changed during it. Tell the user not to edit the
   repository while a claude consultation runs.

## 4d. Grok through the `grok` engine (xAI Grok Build CLI)

The `grok` engine drives xAI's Grok Build CLI (`grok`) as a READ-ONLY reviewer on the user's
SuperGrok subscription. As a worker (`c3 work`) it needs
`"roles": ["worker"]` on its entry and `--isolate`.

1. **Install** (ask the user): Grok Build CLI - it puts `grok.exe` into `%USERPROFILE%\.grok\bin`
   (`~/.grok/bin/grok` elsewhere). c3 finds it by itself (PATH names `grok.exe`, `grok.cmd`,
   `grok`, then that location); otherwise `--engine-exe <path>` or `CODEX_CONSULT_GROK_EXE`.
   Check: `grok --version`.
2. **Sign in - the USER does it:** `grok login` in their own terminal (the grok.com OAuth that a
   SuperGrok subscription uses). You never handle a login, a token or a credential. c3 checks the
   sign-in as a LOCAL file (`~/.grok/auth.json` exists - never its contents).
3. **The model - the USER decides:** required, one of `grok-4.7` (default), `grok-4.7-build-fast`,
   `grok-4.6`, `grok-4.5`.
4. **Roster entry:** `{ "provider": "grok", "engine": "grok", "model": "grok-4.7", "plan":
   "supergrok", "panel": "weighty" }` - `auth` does not apply (the grok CLI keeps its own sign-in);
   `codex_config` does not apply. The grok members of one panel run one at a time (one
   subscription, one scheduling group); `"parallel": {"grok": 2}` would raise it but SHOULD NOT -
   see conduct below.
5. **Billing guard (automatic):** grok bills the subscription through the oauth sign-in. If
   `XAI_API_KEY` or `GROK_CODE_XAI_API_KEY` is set, the xAI API would be billed per token instead,
   so c3 STRIPS those variables from the grok child unless the operator opts in with
   `C3_GROK_ALLOW_API_KEY=1`. You never set or read these variables. `c3 providers` reports the
   route: `subscription (grok.com oauth)` or `API key (XAI_API_KEY)`.
6. **Check:** `c3 providers` shows the grok row `engine grok` with `ok: signed in
   (~/.grok/auth.json) - subscription (grok.com oauth)`. Then a dry run: `c3 consult --task
   setup-check --prompt ping --dry-run --engine grok --model grok-4.7` - its `preflight :` and
   `command :` lines.
7. **Read-only:** the reviewer has `read_file`, `list_dir`, `grep` only (`--disallowed-tools`
   removes the write, shell and MCP-gateway tools; `--permission-mode dontAsk` denies the rest).
   c3's tree check WARNS, it does not fail, when the tree changed during a run.
8. **Conduct:** Grok Build advertises headless/CI use (x.ai/build), but its Acceptable Use Policy
   bans "unauthorized" automated access. Run it ONLY on the user's own signed-in SuperGrok
   subscription, at parallel 1, and never spoof identity or evade rate limits.

## 4e. Kimi through the `kimi` engine (Moonshot Kimi CLI)

The `kimi` engine drives Moonshot's Kimi CLI (`kimi`) as a READ-ONLY reviewer on the user's Kimi
Code plan (managed oauth). As a worker (`c3 work`) it needs
`"roles": ["worker"]` on its entry and `--isolate`. This replaces
routing Kimi through the `claude` engine against an Anthropic-compatible endpoint.

1. **Install** (ask the user): the Kimi Code CLI - it puts `kimi.exe` into
   `%USERPROFILE%\.kimi-code\bin` (`~/.kimi-code/bin/kimi` elsewhere). c3 finds it by itself (PATH
   names `kimi.exe`, `kimi.cmd`, `kimi`, then that location); otherwise `--engine-exe <path>` or
   `CODEX_CONSULT_KIMI_EXE`. Check: `kimi --version`.
2. **Sign in - the USER does it:** `kimi login` in their own terminal (the device-code flow that the
   Kimi Code plan uses). You never handle a login, a token or a credential. There is no per-token
   API-key billing route to guard.
3. **The model - the USER decides:** required, one of the ids kimi's `config.toml` declares, e.g.
   `kimi-code/k3` (default), `kimi-code/k3-256k`, `kimi-code/k3.1-pro`, `kimi-code/k3.1-pro-highspeed`,
   `kimi-code/k3.2-flash` (the newest; 1M context; a natural flash seat), `kimi-code/kimi-for-coding`,
   `kimi-code/kimi-for-coding-highspeed`. All but the last declare the efforts low, high and max; C3 reads them there and sends a reviewer the highest.
   A model the kimi config does not list fails with `... is not configured in config.toml` (marked
   model-unsupported).
4. **Roster entry:** `{ "provider": "kimi", "engine": "kimi", "model": "kimi-code/k3", "plan":
   "kimi-code" }` - `auth`/`endpoint`/`codex_config` do not apply (the kimi CLI keeps its own
   sign-in). The kimi members of one panel run one at a time (one plan, one scheduling group).
5. **Prompt & schema (pointer):** the full assembled prompt is written to a temp file; the argv
   carries only a short POINTER to its absolute path (`-p "Your brief is the file <abs>. Read it
   completely first …"`), which keeps a large review prompt off the Windows command line (a composed
   pointer over 30000 chars is refused, class `capability`). The reply schema is PROMPT-ONLY (kimi
   `-p` has no `--json-schema` flag), so it is described in that file and the model answers with the
   JSON object as its final `content` line. Effort is the model's own `default_effort` - there is no
   CLI flag to override it.
6. **Write isolation (IMPORTANT):** kimi `-p` has NO tool-restriction flag - `--yolo`, `--auto` and
   `--plan` all REFUSE to combine with `--prompt`, and in `-p` mode kimi auto-approves and executes
   tool calls INCLUDING writes. So c3 runs EVERY kimi turn with its cwd set to a **throwaway detached
   git worktree** of HEAD (`git worktree add --detach <temp> HEAD`, removed after the run); the
   reviewer can only ever touch that disposable checkout. read-only is also REQUESTED in the prompt
   (`Read, Grep, Glob` only), and the strict tree check on the MAIN tree stays as the second guard:
   any change there FAILS the run. The handoff header's `Isolation:` line records the worktree path
   and HEAD sha (and notes when the main tree was dirty at launch - then the reviewer saw the
   committed HEAD only).
7. **Check:** a dry run: `c3 consult --task setup-check --prompt ping --dry-run --engine kimi
   --model kimi-code/k3` - its `preflight :` and `command :` lines. `/usage` / quota reads from
   `https://api.kimi.ai/coding/v1/usages` (the budget-routing module consumes it).

## 4f. MiMo through the `mimo` engine (Xiaomi MiMo Code CLI)

The `mimo` engine drives Xiaomi's MiMo Code CLI (`mimo run`) as a READ-ONLY reviewer on the
user's Xiaomi MiMo Token Plan. As a worker (`c3 work`) it needs
`"roles": ["worker"]` on its entry and `--isolate`.

1. **Install** (ask the user): MiMo Code - the installer puts `mimo.exe` into
   `%USERPROFILE%\.mimocode\bin` (`~/.mimocode/bin/mimo` elsewhere; the install one-liner is
   `irm https://mimo.xiaomi.com/install.ps1 | iex` on Windows, `install.sh` on macOS/Linux;
   `mimo upgrade` keeps it current). c3 finds it by itself (PATH names `mimo.exe`, `mimo.cmd`,
   `mimo`, then that location); otherwise `--engine-exe <path>` or `CODEX_CONSULT_MIMO_EXE`.
   Check: `mimo --version` (0.1.18 measured).
2. **Sign in - the USER does it:** `mimo providers login -p xiaomi-token-plan-ams` in their own
   terminal (the browser OAuth of the Xiaomi MiMo Platform; a Token Plan cluster stores under its
   own provider id - `xiaomi-token-plan-cn` / `-ams` / `-sgp` - so the pay-as-you-go `xiaomi`
   credential and the Token Plan one can coexist). You never handle a login, a token or a
   credential, and never read `~/.local/share/mimocode/auth.json`. c3 checks the sign-in as a
   LOCAL file: it exists, and c3 reads only each entry's type in it, to refuse a remote
   configuration; never a key or token (a refusal shows entry names and type values, truncated;
   never a credential field). `c3 providers` names the signed-in Token Plan
   provider from `mimo models` (it lists `xiaomi-token-plan-<region>/<model>` only while the
   CLI sees that sign-in; no model request, no account data - never `mimo providers whoami`,
   which prints the user id).
3. **The model - the USER decides:** required, `mimo-v2.6-flash` or `mimo-v2.6-pro` on the
   Token Plan (any id of the shape `mimo-v<major>.<minor>[-<suffix>]` passes the guard; an
   unknown one fails `Model not found`, class `capability`). The built-in models take no effort
   levels - `--variant` is accepted and silently ignored.
4. **Roster entry:** `{ "provider": "mimo", "engine": "mimo", "model": "mimo-v2.6-flash" }` -
   `auth` is `login` by default (the CLI's own sign-in) or `endpoint` with an `endpoint` block
   (below). The mimo members of one panel run one at a time (two mimo processes on one home
   collide on the CLI's SQLite database - one scheduling group plus c3's home lock).
5. **Billing guards (automatic).** `login` runs on the entry's
   `"ext": {"c3": {"login_provider": "xiaomi-token-plan-<region>"}}`, else on the ONE Token Plan
   provider `mimo models` lists (once per process; several are refused naming that key - set it;
   none is an `auth` failure with the sign-in step). The pay-as-you-go `xiaomi` provider bills
   the account balance per token: a `login_provider` off the Token Plan is REFUSED unless the
   entry also says `"api_billing": "accepted"` in `ext.c3`. A
   login child gets NO key variable at all (`XIAOMI_API_KEY`/`MIMO_API_KEY` would switch the CLI
   to per-token billing). `endpoint` (explicit only) takes the Token Plan host
   (`token-plan-<region>.xiaomimimo.com`) or the same acceptance:
   `{ "provider": "mimo-tp", "engine": "mimo", "model": "mimo-v2.6-pro", "auth": "endpoint",
   "endpoint": { "base_url": "https://token-plan-ams.xiaomimimo.com/v1", "env_key": "MIMO_API_KEY" } }`
   - `env_key` is the NAME of the variable the USER sets; the key is named, never written.
6. **Isolation (automatic).** Every turn runs in a throwaway git worktree with a deny-by-default
   permission (read, glob, grep only) and the isolation switches (no project config, plugins,
   skills, Claude Code imports, provider env keys, git or cron). A login turn runs in c3's own
   mimo home with EXACTLY the sign-in shared (the `auth.json` file link, made under c3's home lock
   only while a mimo process runs and removed after it; a crashed run's leftover goes before any
   later mimo process, the `--version` probes included) - nothing else of the user's home loads,
   and the user's session database is never touched. When the link cannot be
   made (the codex home on another volume than the sign-in) the login turn is REFUSED - move the
   codex home (`CODEX_HOME`) to the sign-in's volume, or use auth `endpoint` (step 5); c3 never
   runs a mimo turn in the user's own mimo home. A sign-in that names a remote configuration
   (`mimo providers login <url>`, an entry of type `wellknown`), an entry of a type other than
   `api`/`oauth` or a name twice in one object is refused before any link and any mimo process (c3
   reads only the entry types) -
   remove it with `mimo providers logout` or use auth `endpoint`. Anything at
   `mimo-home/.mimocode`, `/managed` or `/programdata`, a link at `mimo-home/config`, or a
   `mimo-home` / `mimo-home/data` that exists and is not private (empty or not; c3 never adopts
   them - remove it, c3 creates its own) stops the turn, naming it.
7. **Check:** `c3 providers` shows the mimo row `engine mimo` with `ok: signed in (Token Plan
   provider ...)`. Then a dry run: `c3 consult --task setup-check --prompt ping --dry-run --engine
   mimo --model mimo-v2.6-flash` - its `preflight :`, `child env :` and `command :` lines (`-m
   xiaomi-token-plan-<region>/mimo-v2.6-flash`: a dry run starts nothing, so the provider shows
   as its shape unless the entry names `login_provider`).
8. **Quota:** the CLI shows none - no command, status line or local file reports the plan's
   remaining allowance, so c3's QUOTA column stays `-`. A spent plan answers 402/429 from the
   endpoint (class `quota`).

## 4g. Qwen through the `qwen` engine (Alibaba Qwen Code CLI)

The `qwen` engine drives Alibaba's Qwen Code CLI as a READ-ONLY reviewer on the user's Token Plan or
Coding Plan. As a worker (`c3 work`) it needs `"roles": ["worker"]` on its entry and `--isolate`.

1. **Install** (ask the user): `npm install -g @qwen-code/qwen-code`. c3 finds `qwen` on PATH; otherwise
   `--engine-exe <path>` or `CODEX_CONSULT_QWEN_EXE`. Check: `qwen --version`.
2. **Sign in - the USER does it:** start `qwen` and choose the plan with `/auth`. The CLI writes the key
   and one entry per model into `~/.qwen/settings.json`. You never read that file or a key; c3 reads only
   its version, the sign-in type and each entry's id, key variable name and host. The login route runs on
   CLI versions c3 was measured with (0.29.x, 0.31.x); on another one use step 4. A settings file the CLI
   has not brought to its present version yet is refused: let the user start `qwen` once.
3. **Roster entry:** `{ "provider": "qwen", "engine": "qwen", "model": "qwen4-max", "plan": "alibaba" }`.
   The model has to be one the settings file defines. Give the same `plan` to every entry that uses this
   plan through another engine, so that they share its quota.
4. **With a key variable instead** (explicit only): `{ "provider": "qwen", "engine": "qwen", "model":
   "qwen4-max", "plan": "alibaba", "auth": "endpoint", "endpoint": { "base_url":
   "https://token-plan.<region>.maas.aliyuncs.com/compatible-mode/v1", "env_key": "<NAME>" } }` - the
   USER sets the variable; the region is his plan's, there is no default. For a reviewer only: `c3 work`
   refuses a qwen worker on such an entry.
5. **Billing guard (automatic).** A host that is not a Token Plan or Coding Plan host bills per token and
   is REFUSED unless the entry says `"ext": {"c3": {"api_billing": "accepted"}}`.
6. **Check:** `c3 providers` shows the row `engine qwen` with `ok: signed in: model qwen4-max on a plan
   provider` (or the variable by name), then a dry run: `c3 consult --task setup-check --prompt ping
   --dry-run --provider qwen`.
7. **Quota:** nothing shows the remaining allowance; a used-up plan names its reset time, and c3 keeps the
   route out until then.
