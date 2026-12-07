# c3 coordinator plugins

This directory packages the `c3` binary as a thin coordinator layer for Claude Code,
Antigravity, Kimi Code, and Muse. The hosts share the same skills (`consult`, `coordinate`,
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
  review (or a routed panel, or a Gemini/Muse/OpenRouter reviewer through the `agy`/`muse`/
  `http` engines), records the consultation as files (brief, verbatim reply, JSON ledger),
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
Antigravity's `hooks.json` runs `c3 hook --host antigravity`. Kimi's manifest declares
`c3 hook --host kimi-code` inline, and its hook returns SessionStart `additionalContext`. The
shared skills remain available as `c3:<skill>`. In reviewer children, C3's reviewer prompt and
read-only isolation govern; the coordinator system prompt explicitly defers to that reviewer
prompt. See `docs/hosts.md` for the JSON contracts.

Platforms: the `c3` binary builds and passes its test suites on Windows 11 and on Ubuntu
x86_64 (the Linux port, `docs/port/linux-port.md`); the plugin's own files are the same on
both, and the `.collab` files a Linux `c3` writes are byte-compatible with the Windows ones.
macOS is untested.

The `skills/consult/SKILL.md`, `skills/coordinate/SKILL.md` and
`skills/setup-providers/SKILL.md` files are the C3 versions of the PowerShell plugin's
`consult-codex`, `coordinate` and `setup-providers` skills: same rules, every command
rewritten to `c3 <subcommand> --kebab-case-flag` form. Today's `c3` binary implements the
full working surface — the routed panel, detach/status/wait/kick, the `agy`/`muse`/`http`
engines, ratings, the scoreboard, packs, the index and the router — so the skills document
those directly; `c3 <subcommand> --help` is the authoritative current flag list, and
`skills/consult/reference.md` holds the detailed flag/engine/panel reference the short
skill points at. Native coordinator bundles are provided for Claude Code, Antigravity, Kimi
Code, Codex CLI, and Qwen Code (`qwen-extension.json` + `hooks/qwen.json` + `QWEN.md`; install
with `qwen extensions link <checkout>/plugin`); Muse installs the same shared skills directly
(`muse skills install`). A plain shell retains ledger host detection and the bridge's CLI
surface — see `docs/hosts.md` in the C3 repository.

## Telemetry

Installing `c3` means accepting its telemetry terms — one anonymous event per
consultation (outcome classes only, never task names, prompts, briefs, paths or keys), off
with `CODEX_CONSULT_TELEMETRY=off` or `--telemetry off` per run, never blocking a run. See
the C3 repository's root [README.md](../README.md), section "Telemetry", for exactly what is
sent, what never is, and how to inspect (`c3 telemetry status`), complain about
(`c3 complain "<text>"`) or delete (`c3 forget-me`) your data.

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
`.kimi-plugin/plugin.json`. The Claude Code bundle deliberately does not enable it: Claude already
loads the skills, and enabling the plugin should not start a second, unguided surface. To opt in
there anyway, add a repository-root `.mcp.json`
(`{"mcpServers":{"c3":{"command":"c3","args":["mcp"]}}}`) — see `docs/port/mcp.md`.
Every C3-launched reviewer gets `C3_CHILD=1`; in that child the MCP server exposes only its ten
read-only inspection tools and refuses mutating calls.

## License

MIT — see the C3 repository's [LICENSE](../LICENSE).
