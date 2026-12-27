# c3 coordinator plugins

This directory packages the `c3` binary as a thin coordinator layer for Claude Code,
Antigravity, Kimi Code, Codex CLI, Qwen Code, Muse, Z Code, Grok CLI, Mistral Vibe, and MiniMax Code. The hosts share the same skills (`consult`, `coordinate`,
`setup-providers`, `c3-scout`, and `c3-fetch`) and brief/role templates; each host has its own
manifest, SessionStart wiring, and coordinator rules. The layout mirrors the
[`codex-consult`](https://github.com/xelth-com/claude-codex-consult) plugin.
This README is written for the AI coding agent that installs, wires and uses a plugin;
humans can follow the same steps.

The plugin itself carries no reviewer logic: every command it documents shells out to the
`c3` binary. See the [C3 repository](https://github.com/xelth-com/C3) for what `c3` is,
`docs/DESIGN.md` for the design, and `docs/port/cli-surface.md` for the full flag mapping
from the PowerShell plugin to `c3`'s subcommands.

## For the agent installing this

- **What it is:** a dependency-free Rust binary (`c3`) that runs `codex exec` for a
  review (or a routed panel, or a reviewer on another lab's CLI or an OpenRouter/API model
  through the `agy`/`muse`/`claude`/`grok`/`kimi`/`vibe`/`mcode`/`zcode`/`mimo`/`http` engines),
  records the consultation as files (brief, verbatim reply, JSON ledger),
  and manages reviewer identity, availability, structured findings, usefulness ratings,
  packs, a code index and panel routing — plus the thin host layers (SessionStart hooks,
  coordinator rules, shared skills, and MCP where the host uses it).
- **Prerequisites.** Check each with the command; do not assume:
  - [ ] the `c3` binary on PATH, or `C3_EXE` set to its path: `c3 --version`
  - [ ] git: `git --version` → `git version …`
  - [ ] Codex CLI on PATH: `codex --version` → `codex-cli 0.148` or newer
  - [ ] a reviewer: `codex login status` → `Logged in using ChatGPT`, **or** a
        `[model_providers.<name>]` table whose `env_key` variable the USER has set.
        Never create, print or paste an API key.
- **Install for Claude Code:** at the Claude Code prompt,
  `/plugin marketplace add <path to this repository>`, then `/plugin install c3@<name>`.
  From another session or terminal, run `claude plugin marketplace add <path to the C3 checkout>`,
  then `claude plugin install c3@c3` (the marketplace is named `c3` in
  `.claude-plugin/marketplace.json`; user scope). After a published update:
  `claude plugin update c3@c3`.
- **Install for Antigravity:** register this `plugin/` directory in
  `~/.gemini/config/plugins.json`; the exact entry is in `docs/hosts.md`.
- **Install for Kimi Code:** at the Kimi Code prompt, run
  `/plugins install <path to this repository>/plugin`, then `/reload` or `/new`. Kimi copies the
  directory to `$KIMI_CODE_HOME/plugins/managed/c3/`; reinstall after editing this source tree.
- **Install for Codex CLI.** Run `codex plugin marketplace add <path to the C3 checkout>`,
  then `codex plugin add c3@c3`. In a new session, review and trust the C3 SessionStart
  command in `/hooks`. For MCP registration, follow the [Codex host guide](../docs/hosts.md#codex-cli).
- **Install for Z Code:** in the app, **Plugin Marketplace → Add → Add Plugin Marketplace**, and
  paste a small directory holding only `.claude-plugin/marketplace.json` (this repository's) and a
  copy of `plugin/` - Z Code copies the whole directory into its storage, so never a built
  checkout; then **Personal → c3 → c3 → Install**. See the section "Z Code" below.
- **Install for Grok CLI:** `grok plugin marketplace add <path to the C3 checkout>`, then
  `grok plugin install c3@c3 --trust`. The manifest is `plugin/.grok-plugin/plugin.json` (shared
  skills, `hooks/grok.json`, `mcp_config.json`). If a build ignores that hooks path, copy
  `plugin/hooks/grok.json` to `~/.grok/hooks/c3.json` and run `grok mcp add c3 -- c3 mcp`.
  Details are in `docs/hosts.md`.
- **Install for Mistral Vibe:** Vibe's native plugins live in `~/.vibe/plugins/<name>/` (user
  scope) with `plugin.json`, `skills/`, `mcp.json` and `ai.mistral.vibe/hooks.toml` at the
  plugin root. From the C3 checkout, assemble `~/.vibe/plugins/c3`: copy
  `plugin/.vibe-plugin/plugin.json`, `plugin/.vibe-plugin/mcp.json`,
  `plugin/.vibe-plugin/hooks.toml` (to `ai.mistral.vibe/hooks.toml`) and the shared
  `plugin/skills/` (to `skills/`). The `c3:*` skills load, the `c3` MCP server starts, and the
  `session_start` hook runs `c3 hook --host vibe`. Without the plugin: copy the five
  `plugin/skills/*` directories into `~/.vibe/skills/`, run
  `vibe mcp add c3 --transport stdio --command c3 --arg mcp`, and add the `session_start` hook
  to `~/.vibe/hooks.toml`. Details are in `docs/hosts.md`.
- **Install for MiniMax Code:** assemble `~/.minimax/plugins/c3` from the checkout: copy
  `plugin/.minimax-plugin/plugin.json` (to `.minimax-plugin/plugin.json`), `plugin/c3.mcp.json` and
  the shared `plugin/skills/` (to `skills/`) - MiniMax Code resolves `mcpServers` and `skills`
  inside the package root, the directory that holds `.minimax-plugin/`. The SessionStart hook is
  not a plugin field: copy `plugin/hooks/mcode.json` to the project's `.minimax/hooks.json` (or
  merge it into `~/.minimax/hooks.json`). Details are in `docs/hosts.md`.
- **Install the binary:**
  - from source: `cargo install --path crates/c3-cli --force` (from a checkout of the C3
    repository; the default is the light bundle; add `--features index-surreal` for the embedded
    SurrealDB code index, needed only for the `http`/browser packs) puts `c3` on `PATH` via cargo's own bin directory; or
  - a release download, once published, placed anywhere on `PATH`, or pointed at with
    `C3_EXE=<path>`.
- **Verify:** `c3 providers` → at least one row `available`; then a `--dry-run`
  consultation → first line `DRY RUN - nothing was executed and no file was written.` and
  a line `preflight   : available (…)`. Exact commands: the `setup-providers` skill,
  sections 1 and 5.
- **First consultation:** invoke the `consult` skill with a task id and a question, or
  run the command under that skill's "Run one command" section directly.
- **More reviewers** (z.ai GLM, Xiaomi MiMo, any Responses-API provider): follow the
  `setup-providers` skill.

## How `c3 hook` and the skills relate to the PowerShell plugin

Both plugins can be installed side by side in the same Claude Code install, and even
point at the **same repository**: C3's `.collab` files (`sessions.json`, `findings.json`,
the `handoffs/` directory) are byte-compatible with the PowerShell plugin's — either one
can append to a task's ledger and the other reads it as its own history. They do not need
to be wired to the same provider or roster at once, but if both are enabled, only one
`SessionStart` hook line matters at a time in the agent's context (whichever plugin's hook
Claude Code runs); the underlying files stay shared regardless.

For Claude Code, `hooks/hooks.json` registers a SessionStart hook that runs
`hooks/c3-hook.ps1` (Windows PowerShell 5.1/7) or `hooks/c3-hook.sh` (macOS/Linux). Each wrapper
locates the `c3` binary (the `C3_EXE` override, then `<plugin root>/bin/`, then PATH), runs
`c3 hook`, and prints its lines. A missing binary prints a warning and still exits 0.
`hooks/claude-confirm.json`, named by the Claude Code manifest only, registers a PreToolUse hook: a shell command
that sends a text to C3's makers (`c3 suggest --yes`, its other names too) makes Claude Code ask you first. Its `if`
keeps it from starting for other commands; it does not need the binary. No other host has such a question: there the
code that `c3 suggest` prints is all (`docs/hosts.md`).
Antigravity's `hooks.json` runs `c3 hook --host antigravity`. Kimi's manifest declares
`c3 hook --host kimi-code` inline, and its hook returns SessionStart `additionalContext`. Z Code's
manifest declares `hooks/zcode.json`, a process hook running `c3 hook --host zcode`, which answers
with the same kind of JSON line. The Codex manifest (`.codex-plugin/plugin.json`) selects
`hooks/codex.json`, which runs `c3 hook --host codex` on SessionStart. The
shared skills remain available as `c3:<skill>`. In reviewer children, C3's reviewer prompt and
read-only isolation govern; the coordinator system prompt explicitly defers to that reviewer
prompt. See `docs/hosts.md` for the JSON contracts.

Platforms: the `c3` binary builds and passes its test suites on Windows 11 and on Ubuntu
x86_64 (the Linux port, `docs/port/linux-port.md`); the plugin's own files are the same on
both, and the `.collab` files a Linux `c3` writes are byte-compatible with the Windows ones.
macOS is not supported yet: the binary builds there but cannot see processes (root README, "Platforms").

The `skills/consult/SKILL.md`, `skills/coordinate/SKILL.md` and
`skills/setup-providers/SKILL.md` files are the C3 versions of the PowerShell plugin's
`consult-codex`, `coordinate` and `setup-providers` skills: same rules, every command
rewritten to `c3 <subcommand> --kebab-case-flag` form. Today's `c3` binary implements the
full working surface — the routed panel, detach/status/wait/kick, the twelve
engines (`codex`, `agy`, `muse`, `claude`, `grok`, `kimi`, `vibe`, `mcode`, `zcode`, `mimo`, `qwen`, `http`),
ratings, the scoreboard, packs, the index and the router — so the skills document
those directly; `c3 <subcommand> --help` is the authoritative current flag list, and
`skills/consult/reference.md` holds the detailed flag/panel reference the short
skill points at, with the per-engine contracts in `skills/consult/engines.md` (and the per-engine wiring
sections of `setup-providers` in `skills/setup-providers/engines.md`). Native coordinator bundles are provided for Claude Code, Antigravity, Kimi
Code, Codex CLI, Qwen Code (`qwen-extension.json` + `hooks/qwen.json` + `QWEN.md`; install
with `qwen extensions link <checkout>/plugin`), Grok CLI, Mistral Vibe and MiniMax Code (their
install bullets are above); Muse installs the same shared skills directly
(`muse skills install`); Z Code installs through its own plugin marketplace (the section "Z Code"
below). A plain shell retains ledger host detection and the bridge's CLI
surface — see `docs/hosts.md` in the C3 repository.

## Z Code

The same `plugin/` directory is a Z Code plugin. Z Code probes `.zcode-plugin/plugin.json`
before `.claude-plugin/` and `.codex-plugin/` and reads the repository root's
`.claude-plugin/marketplace.json` as its own marketplace; the manifest names the shared
`skills/` (never a copy of it), `hooks/zcode.json` and Antigravity's `mcp_config.json`, and
the other hosts never read `.zcode-plugin/`. Like Kimi's manifest it carries no
version: Z Code takes the plugin's version from the marketplace entry.

- **Install:** Z Code copies a marketplace added from a directory into its plugin storage,
  `target/` and `.git` included - so never point it at a built checkout. Make a small directory
  that holds only this repository's `.claude-plugin/marketplace.json` and a copy of `plugin/`
  (`docs/hosts.md` has the three PowerShell lines). In the Z Code app:
  **Plugin Marketplace → Add → Add Plugin Marketplace** - paste that directory - then
  **Personal → c3 → c3 → Install**. The skills load as
  `c3:consult`, `c3:coordinate`, `c3:setup-providers`, `c3:c3-scout` and `c3:c3-fetch`, and the
  `c3` MCP server is registered with them. After a source change, copy `plugin/` again, refresh
  the marketplace and update the plugin; source edits are not hot-reloaded.
- **Instructions:** Z Code reads `AGENTS.md` only (the workspace's and the user's
  `~/.zcode/AGENTS.md`) - neither `CLAUDE.md` nor this plugin's `rules/`. The repository's
  `AGENTS.md` names Z Code as a coordinator host.
- **The hook:** `hooks/zcode.json` starts `c3 hook --host zcode` as a `process` hook (an
  argument vector, no shell), so `c3` must be on PATH. Z Code takes a hook's context from JSON
  only and drops plain text; `c3 hook --host zcode` answers with one `hookSpecificOutput` line
  that carries the SessionStart lines and the Z Code waiting rule, after a `compact` source too.
- **The Claude Code hook under Z Code:** Z Code also starts `hooks/hooks.json`, which it reads by
  convention. That file stays exactly as Claude Code needs it; under Z Code it is inert - its
  plain lines are not injected, and Z Code may log a recoverable failed hook for it. The Z Code
  hook does the work.
- **Waiting:** run `c3 consult` / `c3 work` without `--detach` as a background command and end
  the turn; Z Code calls the model back when it exits. A `--detach` child outlives its command
  and ends with the Z Code app - come back with `--status`, or run `--wait` as a background
  command.

## Telemetry

Installing `c3` means accepting its telemetry terms — one anonymous event per
consultation (outcome classes only, never task names, prompts, briefs, paths or keys), off
with `CODEX_CONSULT_TELEMETRY=off` or `--telemetry off` per run, never blocking a run. See
the C3 repository's root [README.md](../README.md), section "Telemetry", for exactly what is
sent, what never is, and how to inspect (`c3 telemetry status`), tell us something
(`c3 suggest "<text>"`: an idea, a fault, a complaint) or delete (`c3 forget-me`) your data.

## Updating

C3 checks for a newer release of itself and offers it; it never updates on its own. The
SessionStart hook prints one extra line when the git tags of `xelth-com/C3` show a newer
`v<major>.<minor>.<patch>` than the installed binary (`c3: update available v<latest> ...`),
refreshed at most once a day within a 3 s budget and silent on any failure. `c3 update` reports
installed vs latest and the exact commands an apply would run (exit `3` when an update exists);
`c3 update --apply` runs them — `cargo install` from the tag, an optional fast-forward of a *clean*
source checkout, then `claude plugin update c3@c3`. Silence the automatic check with
`C3_UPDATE_CHECK=off` or `"update_check": false` in `<codex home>/c3/config.json`. See the C3
repository's root [README.md](../README.md), section "Updating C3", for the full behaviour and the
unsigned-tag limitation.

## The MCP server

`c3 mcp` runs a stdio MCP server that exposes C3's read-and-record tools (providers,
consult, findings, scoreboard, pack, explain, snapshot, index query) to any MCP client.
Antigravity declares it through `mcp_config.json`; Kimi declares the same server inline in
`.kimi-plugin/plugin.json`, and Z Code's manifest points at the same `mcp_config.json`. In Codex CLI, merge [the MCP template](templates/codex-config.toml)
into `~/.codex/config.toml`, keeping `C3_CHILD` in the server's `env_vars` list so the server
inherits the reviewer restriction. The Claude Code bundle deliberately does not enable it: Claude already
loads the skills, and enabling the plugin should not start a second, unguided surface. To opt in
there anyway, add a repository-root `.mcp.json`
(`{"mcpServers":{"c3":{"command":"c3","args":["mcp"]}}}`) — see `docs/port/mcp.md`.
Every C3-launched reviewer gets `C3_CHILD=1` and `C3_CHILD_ROLE` (`reviewer`; `worker` for `c3 work`); in that
child the MCP server exposes only its ten read-only inspection tools and refuses mutating calls, and
`c3 consult`, `c3 work`, `c3 finish`, `c3 fail` and `c3 manifest` refuse too. A server whose working directory
is inside a throwaway reviewer worktree behaves the same without the mark.

## License

MIT — see the C3 repository's [LICENSE](../LICENSE).
