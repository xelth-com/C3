# Diff Review: Z Code as a Fourth Coordinator Host (working tree on `6eff675`)

- **Branch / Base commit:** `feat/host-zcode`, base `6eff675` (`main`, v0.2.7 with the Kimi Code host) + uncommitted changes; the patch is `01-grok-zcode-diff-review.<sha>.patch` beside this brief (`git diff HEAD` with the untracked files).
- **Context:** C3 coordinated from Claude Code (`claude-code`), Antigravity (`antigravity`), Kimi Code (`kimi-code`), Codex CLI (`codex`) or a plain shell (`unknown`). This change adds **Z Code** (`zcode`) as a first-class host, built on top of the Kimi Code wave.
- **Local checks already run on this tree:** `cargo fmt --all -- --check` (exit 0); `cargo clippy -p c3 -p c3-core -p c3-cli --all-targets -- -D warnings` (exit 0, no warnings); `cargo test -p c3-core host` (15 passed); `cargo test -p c3 --lib hook` (18 passed); `cargo test -p c3 --test scrub_markers` (1 passed); `cargo test -p c3-cli --test hook_zcode --test compat_wave5 -- --test-threads=1` (5 + 11 passed); `agy plugin validate plugin --json` (exit 0, 0 errors); `claude plugin validate plugin` (exit 0).

## What changed

1. **Detection (`crates/c3-core/src/host.rs`).**
   - New `COORDINATOR_HOSTS` (`claude-code`, `antigravity`, `kimi-code`, `codex`, `zcode`, `unknown`): the values `C3_HOST` accepts, matched as written.
   - `coordinator_host_from`: `C3_HOST` -> **Z Code markers** (`ZCODE_SESSION_ID` or `ZCODE_PROJECT_DIR` non-empty -> `zcode`) -> Claude Code -> Antigravity -> Kimi Code -> Codex -> `unknown`. The Z Code markers come first because only Z Code sets them while the other hosts' markers can be inherited by a session started inside those hosts.
   - `HOST_MARKER_NAMES` += `CLAUDE_PROJECT_DIR`, `CLAUDE_SESSION_ID`: Z Code gives every command, hook and MCP server it starts the same session id and workspace root under the `CLAUDE_` spelling. `CLAUDE_PLUGIN_ROOT` / `CLAUDE_PLUGIN_DATA` and the Z.ai provider's `ZAI_*` settings stay (the operator's).
2. **Hook (`crates/c3/src/hook/mod.rs`, `crates/c3/src/cli/hook.rs`).**
   - `c3 hook --host zcode` (`HookHost::Zcode`): `{}` at once inside a C3 child; else reads the SessionStart event from stdin (bounded, as the Kimi and Antigravity hooks do), enters its `cwd`, computes the startup lines - the R30 re-hydration line when the event's `source` is `compact`; `--source` is the fallback only - appends `ZCODE_WAITING_RULE`, and prints one `hookSpecificOutput` JSON line (the failure in the same shape, always exit 0).
   - Main's `kimi_json_line` became the shared `session_context_json_line`; `json_hook_message` takes the pointer line and the `source` instead of an explain command and a skill name (`collect_lines_with_pointer`); `pointer_line_with(explain, skill, default_command)` and `zcode_pointer_line` / `zcode_default_explain_command` (a double-quoted path: both of Z Code's shells read it, where the PowerShell call operator is a syntax error).
   - `waiting_notice("zcode")` -> `ZCODE_WAITING_NOTICE`. The default `c3 hook` and `--host antigravity` / `--host kimi-code` keep their output under any marker.
3. **Waiting texts.** `ZCODE_WAITING_RULE` / `ZCODE_WAITING_NOTICE`: the native wait is the background command (`run_in_background`); a `--detach` child outlives its command and ends with the Z Code app. Measured live on Windows before this review: the tool shell runs in Z Code's app-level kill-on-close Job object, breakaway refused (`job breakaway = denied`), the Job is not closed per command; a detached run started in one command finished `done, exit 0` across later commands. Z Code has `/compact`, so the R30 hint stays (`consult/detach.rs`: a comment now says so).
4. **Plugin.** `plugin/.zcode-plugin/plugin.json` (name, description, `skills: ./skills`, `hooks: ./hooks/zcode.json`, `mcpServers: ./mcp_config.json`; no version, like Kimi's - Z Code falls back to the marketplace entry's) and `plugin/hooks/zcode.json` (one `process` hook: `c3 hook --host zcode`, matcher `startup|resume|clear|compact`, `timeoutMs` 20000). Nothing duplicated; no Z Code file in `plugin/rules/`.
5. **Tests.** `crates/c3-cli/tests/hook_zcode.rs` (new): the hook end to end, `c3 mcp` read-only under Z Code markers, the plugin wiring, the marker/ledger/scrub and `--detach` behaviour. `compat_wave5.rs`: two Z Code tests beside Kimi's, and the harness clears `ZCODE_*`. `scrub_markers.rs`: the live-read `ZCODE_*` names seeded, `ZAI_API_KEY` kept. `wave6_live_diffs.rs` and `wave9_consilium.rs`: their harnesses clear `ZCODE_*` too (they assert `host unknown` and the default waiting notice).
6. **Docs.** `docs/hosts.md`, `plugin/README.md`, `AGENTS.md` (Z Code in the Coordinator list), `README.md`, `plugin/skills/coordinate/SKILL.md` (the Z Code waiting means next to Kimi's and Antigravity's), `plugin/skills/setup-providers/SKILL.md` (a host list), `CHANGELOG.md` (`## [Unreleased]`).

## Decisions already taken - challenge them if they are wrong

- **`plugin/hooks/hooks.json` (Claude Code's hook) is untouched.** Z Code also loads a plugin's `hooks/hooks.json` by convention, so it is started there too; it is inert under Z Code (context is read from JSON only; on the coordinator's machine Z Code logs a recoverable `hook.run.failed` for such a command hook). A cross-shell guard in front of it (`@rem 2>/dev/null; ...`) was tried and REVERTED: it comments the whole line out under cmd.exe and is a command not found under a POSIX shell, breaking Claude Code's own hook.
- **The host is named by `--host`, never guessed by `c3 hook`.** Auto-detection inside the default hook would emit the Z Code JSON line through Claude Code's wrapper on some machines and fail on others, and double the context where both hooks run.
- **Detection order: Z Code before Claude Code.** A Claude Code started from a Z Code shell inherits `ZCODE_*` and is read as `zcode`; the docs say to set `C3_HOST=claude-code` there.

## Invariants to verify and attack

1. **No regression for Claude Code, Antigravity, Kimi Code or Codex.** Their detection, scrub, hook output, waiting notices and plugin files are unchanged (`plugin/hooks/hooks.json`, `plugin/hooks.json`, `plugin/mcp_config.json`, `plugin/rules/AGENTS.md`, `.claude-plugin/`, `.antigravity-plugin/`, `.kimi-plugin/`).
2. **No host leakage.** A reviewer or worker child started from a Z Code session inherits none of `ZCODE_*`, `CLAUDE_PROJECT_DIR`, `CLAUDE_SESSION_ID`, `CLAUDE_CODE_SESSION_ID`; `ZAI_API_KEY` and the plugin roots reach it; the ledger records names only.
3. **Hook safety.** `c3 hook --host zcode` never hangs (TTY, empty, oversized or never-closing stdin), never exits non-zero, prints exactly one JSON line of Z Code's schema, and prints `{}` inside a C3 child.
4. **Shared-helper refactor.** `run_antigravity` and `run_kimi` produce the same output as before the refactor (`json_hook_message`, `collect_lines_with_pointer`, `pointer_line_with`).
5. **Plugin wiring.** Every path in `plugin/.zcode-plugin/plugin.json` and `plugin/hooks/zcode.json` is inside the plugin root and exists; the hook entry has no key Z Code's schema refuses.
6. **Harness changes** do not weaken what the existing tests assert.

Please inspect the patch and the working tree, verify every claim against the actual code, and report bugs, edge cases, and missing guards. You may run read-only commands.

## Evidence

- `crates/c3-core/src/host.rs` - `HOST_MARKER_NAMES`, `COORDINATOR_HOSTS`, `coordinator_host_from`, and the tests `host_detection_order`, `markers_and_kept`, `zcode_session_names_are_scrubbed_as_read_live`.
- `crates/c3/src/hook/mod.rs` - `run_zcode`, `hook_source`, `json_hook_message`, `pointer_line_with`, and the tests `zcode_*`.
- `crates/c3-cli/tests/hook_zcode.rs`, `crates/c3-cli/tests/compat_wave5.rs`, `crates/c3/tests/scrub_markers.rs`.
- `docs/hosts.md` - the Z Code contract: detection, scrubbing, hook format, the Claude Code hook under Z Code, waiting, plugin layout, install steps.

## Small critical executables

`plugin/hooks/zcode.json`:

```
{
  "hooks": {
    "SessionStart": [
      {
        "matcher": "startup|resume|clear|compact",
        "hooks": [
          {
            "type": "process",
            "command": "c3",
            "args": ["hook", "--host", "zcode"],
            "timeoutMs": 20000,
            "statusMessage": "c3: checking whether the reviewer bridge is usable"
          }
        ]
      }
    ]
  }
}
```

`plugin/.zcode-plugin/plugin.json`:

```
{
  "name": "c3",
  "description": "C3 reviewer bridge and coordinator toolkit for Z Code: consult read-only reviewers from other labs, run routed panels and workers, and track findings. Needs the c3 binary on PATH.",
  "skills": "./skills",
  "hooks": "./hooks/zcode.json",
  "mcpServers": "./mcp_config.json"
}
```

## Questions

- **Q1.** Detection: is there a case where reading the Z Code markers first mislabels a session in a way `C3_HOST` cannot repair, or where `ZCODE_PROJECT_DIR` alone is wrong?
- **Q2.** `run_zcode`: the event's `source` wins over `--source`. Any input that makes the hook exit non-zero, print a second line, or wait?
- **Q3.** Scrub: is any name a Z Code session exports still missing from the scrub, or any operator setting swept by mistake?
- **Q4.** Plugin: anything in the two Z Code files that Z Code's loaders would reject or misload (paths, keys, the conventional `hooks/hooks.json` being loaded as well)?
- **Q5.** Docs and CHANGELOG: any claim that contradicts the code?

Answer by number. Classify findings as blocker / major / minor / note, each with `file:line`.
