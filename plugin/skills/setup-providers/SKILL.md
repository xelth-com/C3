---
name: setup-providers
description: Wire reviewers for `c3` on a machine - any engine (a vendor CLI the user signs into) or an API endpoint with a key the user sets - write the reviewer roster, and verify with `c3 providers` and a dry run. Use when a provider is missing or unavailable, on a new machine, or when the user asks to add a reviewer.
argument-hint: "[provider name, e.g. ZAI or mimo]"
allowed-tools: Bash(c3:*), Bash(codex:*), Read, Write, Edit, Glob, Grep, WebFetch
disable-model-invocation: false
---

# Set up reviewers for c3

This skill wires the reviewers `c3` can ask. An engine is a vendor CLI the USER signs into; the
`http` engine is one API request with a key the user sets. No engine is required: wire the ones the
user has, and run `c3 providers` first - it lists what is already usable. `c3` runs these engines — `codex` (`codex exec`, the default), `agy`
(Gemini through Google's Antigravity CLI), `muse` (Meta's Muse Code CLI), `claude` (Claude Code
headless, section 4c), `grok` (xAI's Grok Build CLI as a read-only reviewer, section 4d), `kimi` (Moonshot's Kimi CLI as a
read-only reviewer, section 4e), `vibe` (Mistral's Vibe CLI), `mcode` (MiniMax Code CLI), `zcode` (Z Code, GLM), `mimo` (Xiaomi MiMo Code CLI, section 4f), `qwen` (Alibaba Qwen Code CLI, section 4g) and `http` (an OpenAI-compatible API request, section 4b).
The `vibe`, `mcode`, `zcode`, `mimo` and `qwen` engines need no provider table: the user signs into the CLI, and the engine details are in the `consult` skill's `engines.md`.
The subscription engines never make an HTTP call
themselves; the `http` engine sends one request and reads its key from the environment.
Sections 4b-4e are in `engines.md` next to this file.
`<codex home>` is `$CODEX_HOME` when set, else `~/.codex`.

**Notes on specific providers:**

- **`agy` (Gemini) and `muse` (Meta Muse)** are optional CLIs the USER signs into themselves
  (`agy` via Google's Antigravity, `muse` via `muse login`). You never sign in, never set
  `META_API_KEY`/`MODEL_API_KEY` (a muse run is refused while either is set), and never read
  `~/.config/muse/auth.json`. `c3 providers` shows a roster row for each; the reviewer details
  are in the `consult` skill's `engines.md`.
- **BytePlus ModelArk, Kimi Code, Alibaba Cloud Model Studio** — ordinary
  `[model_providers.<name>]` tables (same shape as z.ai/MiMo below); nothing about `c3`'s
  provider walk treats them differently, but verify with `c3 providers --provider <name>`
  before relying on one.

## Invariants (never break these)

1. **Keys never go into files, output or chat.** You do not create, print, echo, log,
   commit or paste an API key, and you do not read one back from the environment. The
   user sets it; you only check that it is set, through `c3 providers`.
2. **One thread = one provider and model.** Never fork or resume a thread under another
   provider or model; `c3 consult` refuses it, and you do not work around it.
3. **Preflight is fail-closed.** A refusal (`provider X is not usable: …`,
   `availability could not be established`) is information, not an obstacle. Never
   pass `--skip-preflight` to get past a real refusal.
4. **The roster never replaces an available primary.** It orders the reviewers the user
   is willing to use; a fallback reviewer's reply is never presented as the primary's.
5. **Never invent** a base URL, a model name, a region or a peak schedule. Take them from
   the provider's official page or from the user.
6. **Ask before** installing software, editing `config.toml`, downloading a catalog, or
   running a first live consultation (it spends quota).

## 1. The codex engine (only if the user wants it)

Codex is one engine among several; skip this section when the user does not use it. Verify the CLI and the login:

```
codex --version                 # expect: codex-cli 0.148 or newer
codex login status              # expect: Logged in using ChatGPT
```

Missing CLI: ask the user to install it (https://github.com/openai/codex). Not logged in:
ask the user to run `codex login` in their own terminal. The built-in `openai` provider
needs no table. Then check the config's top level without printing the file (it may hold
a token):

```
$cfg = Join-Path $(if ($env:CODEX_HOME) { $env:CODEX_HOME } else { "$HOME/.codex" }) 'config.toml'
Select-String -Path $cfg -Pattern '^\s*(model|model_provider|profile|model_catalog_json)\s*=', '^\s*\['
```

Want: a top-level `model = "…"` (without it, a run with no `--model` and no roster entry
has an unresolved identity and can only start new threads); no top-level `profile` (it
disables `fork`/`resume` for every run); no top-level `model_catalog_json` (it replaces
Codex's own catalog and degrades unrelated models). Ask the user before changing any of
them.

## 2. Add a provider table

Read the provider's official Codex page (WebFetch is fine) and take `base_url` and
`wire_api` from it:

- z.ai GLM Coding Plan: https://docs.z.ai/devpack/tool/codex (page shows
  `base_url = "https://api.z.ai/api/v1"`, `wire_api = "responses"`)
- Xiaomi MiMo Token Plan: https://mimo.mi.com/docs/en-US/tokenplan/integration/codex-configuration
  (page shows `https://token-plan-cn.xiaomimimo.com/v1`; the user's plan console names
  their region, e.g. `token-plan-ams`; pay-as-you-go `https://api.xiaomimimo.com/v1`)

Both pages put the key into the file as `experimental_bearer_token`. Replace that line with
`env_key`. Shape, appended to `<codex home>/config.toml` after the user agrees:

```toml
[model_providers.ZAI]
name = "Z.ai GLM Coding Plan"
base_url = "https://api.z.ai/api/v1"
env_key = "ZAI_API_KEY"
wire_api = "responses"
```

Conventions:
- The table name is the provider name everywhere (`--provider ZAI`, roster
  `"provider": "ZAI"`, `CODEX_CONSULT_PEAK_ZAI`); case-sensitive, short, ASCII. The env
  variable is `<NAME>_API_KEY` unless the user already uses another name.
- Plain single-line values only: no arrays, inline tables, multi-line strings, dotted keys
  or sub-tables inside the table (the bridge's scanner then marks the table unusable).
- Always write `wire_api = "responses"` explicitly. Changing `base_url` or `wire_api` later
  starts a new lineage (older threads can no longer be forked); `name`, comments and a
  rotated key never do.
- Only in the user-level `<codex home>/config.toml`: the bridge reads no other Codex
  config, so a table anywhere else is invisible to its identity and preflight.

Then tell the user to set the key themselves and restart your host session (any of the ten
coordinator hosts; a running session does not see a variable set after it started):

- Windows: `setx ZAI_API_KEY "<key>"` in their own terminal
- macOS/Linux: `export ZAI_API_KEY="<key>"` in `~/.bashrc`, `~/.zshrc` or `~/.profile`

Never ask them to paste the key into the chat.

Models: use one the bridge's caps-v1 table declares for the host (z.ai: `glm-5.3`,
`glm-5.3-flash`, `glm-5.3-flashx`, `glm-5.2`, `glm-5.1`, `glm-5`, `glm-5-turbo`,
`glm-4.7`, `glm-4.6`, `glm-4.5`, `glm-4.5-air`; MiMo: `mimo-v2.6-pro`, `mimo-v2.6-flash`,
`mimo-v2.6-pro-ultraspeed`, `mimo-v2.5-pro`, `mimo-v2.5`). Any other model, or any host
not in caps-v1, needs `--native-effort <value>` on every run, which a roster entry cannot
supply.

## 3. Per-run model catalogs (MiMo-style)

Codex has no built-in catalog for MiMo models. With the user's consent, save the catalog
file the MiMo Codex page links to as `<codex home>/model-catalogs.json`, and pass it PER
RUN, never in `config.toml`: a global `model_catalog_json` replaces Codex's own catalog
and was observed to degrade the default `openai` model on an unrelated run ("Model
metadata not found, fallback"). Per run means the roster entry's
`"codex_config": ["model_catalog_json=~/.codex/model-catalogs.json"]`, or
`--codex-config model_catalog_json=~/.codex/model-catalogs.json` on one `c3 consult`
command (the bridge expands `~/`; Codex on Windows does not). The same rule applies to
any provider whose page suggests a global catalog (z.ai's suggests `~/.codex/models.json`;
the z.ai route works without one).

## 4. Write the roster

`<codex home>/codex-consult-roster.json`. Order decides only on a roster without acceptor marks (the first available entry answers the standing purposes) and for the tie rules that use file order:

```json
{
  "roster_version": 1,
  "reviewers": [
    { "provider": "openai", "model": "<the ChatGPT-plan model>", "panel": "weighty" },
    { "provider": "ZAI", "model": "glm-5.3" },
    {
      "provider": "mimo",
      "model": "mimo-v2.6-pro",
      "codex_config": ["model_catalog_json=~/.codex/model-catalogs.json"]
    }
  ]
}
```

- Allowed keys only: `roster_version` (must be `1`), `reviewers[]` with `provider`
  (required), `model`, `codex_config` (array of `key=value` strings), `auth`, `panel`,
  `engine` (`codex`, `agy`, `muse`, `claude`, `grok`, `kimi`, `vibe`, `mcode`, `zcode`, `mimo` or `qwen`; an `http` reviewer goes under `ext.c3.reviewers`,
  section 4b), the optional top-level `require`, `parallel` and `ext`. An unknown key, an
  unknown engine, a duplicate `(provider, model)`, or invalid JSON refuses EVERY run that
  reads the roster.
- Routing marks under an entry's `ext.c3` (for an `http` reviewer under `ext.c3.reviewers` they are
  plain keys): `acceptor` (boolean: strong enough to accept a result; when any entry has it, a bare
  acceptance / core-contract consultation draws one acceptor), `stands_in_for` (a reviewer matcher,
  `provider` or `provider :: model`, that must resolve to exactly one OTHER entry which is not itself a
  stand-in - no chains; the entry is used only while that primary is out of quota, or when named) and
  `arena` (the row name on the ranking board, at most 80 characters, when automatic matching cannot
  find the model). A value of the wrong type refuses the roster, naming the key and the type found.
- `"panel": "weighty"` marks the expensive reviewer so it only joins the weighty purposes
  (`framing`, `decision`, `core-contract`, `acceptance`, `stuck`) unless `--panel-all` is
  passed; it has no effect on a single-reviewer `c3 consult` run.
- `codex_config` must not set `model`, `model_provider`, `model_reasoning_effort`,
  `profile` or `model_providers.*` (refused).
- Another file: the user sets `CODEX_CONSULT_ROSTER=<path>` (it must exist).
  `CODEX_CONSULT_ROSTER=none` disables the roster.
- `c3 roster` shows the roster as a tree: per lab the native route and its fallbacks, what is off, and
  what is missing (signed-in engines and listed models without an entry, plans whose
  last recorded words were "no access" or "no balance", which is not yet a cancellation). It changes nothing: add an entry here, or switch a plan off, after the user agreed.
- Mark a plan or provider **inactive** to retire it without deleting it: `c3 roster off --plan <p> |
  --label <l> --why "<text>"` (`c3 roster on ...` brings it back; an entry that `stands_in_for` an
  inactive one takes its place). It writes the top-level
  `"ext": {"c3": {"inactive": ["byteplus", ...]}}`, which lists plan slugs or provider labels (each
  matches an entry by its `plan` OR its `provider`). A matched entry stays fully preconfigured —
  its roster entries, the `~/.codex/config.toml` provider table and the env key are untouched —
  but is invisible: it keeps its roster position (so `#n` of the others stays valid) and is never
  selected, scheduled, probed or listed (panels, `c3 work`, the router scoreboard, coordinator
  identity, availability, the SessionStart count). `c3 providers` hides its rows and the
  codex-config provider row an item names, with a footer `inactive (hidden): <items> - see
  ext.c3.inactive in <roster path>`. A direct request for an inactive reviewer (`--require`,
  `--provider`, a matcher) fails with `reviewer '<x>' is inactive (ext.c3.inactive in the
  roster)`. A `parallel` key that names an inactive plan/label stays valid. The plugin validates
  `ext` as an object only, so the file still loads there unchanged.

## 4b. Add an OpenRouter reviewer (the `http` engine)

Wires an OpenAI-compatible API reviewer (OpenRouter by default; no CLI, no subscription) as an `http` reviewer under
`ext.c3.reviewers`. Read `engines.md`, section 4b, before wiring it.

## 4c. Claude through the `claude` engine (Claude Code headless)

Wires Claude Code headless (`claude -p`) as a reviewer on the user's own Claude sign-in. Read `engines.md`, section 4c,
before wiring it.

## 4d. Grok through the `grok` engine (xAI Grok Build CLI)

Wires xAI's Grok Build CLI as a read-only reviewer on the user's SuperGrok plan. Read `engines.md`, section 4d, before
wiring it.

## 4e. Kimi through the `kimi` engine (Moonshot Kimi CLI)

Wires Moonshot's Kimi CLI as a read-only reviewer on the user's Kimi Code plan. Read `engines.md`, section 4e, before
wiring it.

## 5. Verify

```
c3 providers
```

Expect exit `0`, a first line `codex config: <path>`, then `endpoint health: <repo>\.collab
(<k> task ledgers, <m> consultations)`, one row per provider, and for each wired one
`available` with `ok: Logged in using ChatGPT` or `ok: env <NAME> set`, e.g.
`available  ZAI  2  custom  https://api.z.ai/api/v1  ok: env ZAI_API_KEY set  zai (11
declared models)  -`, then (with a roster) `roster: <path> -> would select <provider> ::
<model>` and `availability: all <n> reviewers available`. For the one-line view, run
`c3 providers --short`. Other verdicts — the roster walk's own: `unavailable (missing:
env <NAME> not set)` (not set, or host session not restarted), `unavailable (usage limit
until <iso>)`, `unknown (<reason>)` (login check failed, or the config cannot be
scanned). Exit `1` means an unusable roster, or a `CODEX_CONSULT_ROSTER` file that does
not exist; the message names it. Per provider: `c3 providers --provider <name>` (exit `0`
available, `2` unavailable, `3` unknown, `1` no such provider).

Then a dry run inside a git repository, once per reviewer:

```
c3 consult --task setup-check --prompt "Reply with one sentence." --dry-run --provider ZAI --model glm-5.3
```

Expect exit `0`, `DRY RUN - nothing was executed and no file was written.`,
`preflight   : available (ok: env ZAI_API_KEY set)`,
`effort      : max sent (requested max, mapping zai-v1, …)`, and a `transport   :`
line (`output-schema` for openai and z.ai, `prompt-only` for MiMo). Only with the user's
consent, run one live `--purpose chore` consultation to confirm the route end to end
(expect `usable reply - <provider> :: <model>, …`).

## 6. Optional

- **Peak windows:** the user sets `CODEX_CONSULT_PEAK_<PROVIDER>="Mon-Fri 14:00-18:00 +08:00"`
  (days, start-end, fixed offset; schedule from the plan's own page) and optionally
  `CODEX_CONSULT_PEAK_<PROVIDER>_EXCEPT="<first day>..<last day>"`. A run at peak warns;
  `--off-peak-only` refuses at peak and when no schedule is set.
- **`--schema-transport output-schema|prompt-only`:** a one-run override of caps-v1's
  declared transport, only when you know the declared one is wrong for that endpoint.
- **`"auth": "none"`** in a roster entry: only for a table with neither `env_key` nor a
  bearer token (e.g. a local endpoint); it has no effect on a table that names an
  `env_key`. Such a host is not in caps-v1, so it also needs `--native-effort`.

## 7. Record it

In the project's `state.md` (or its notes file): the providers wired and their models, the
roster path, order and panel weights, the env variable NAMES (never values), any peak
variables, the `c3 providers` verdict per provider with the date, and what is still
unavailable and why (and what the user was asked to do about it).
