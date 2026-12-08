# Diff Review: Mistral Vibe CLI Reviewer Engine (`main..HEAD` on `feat/engine-vibe`)

## Summary of Change (`963a411`)
Added **Mistral Vibe CLI (`engine: "vibe"`, lab `"mistral"`)** as C3's native read-only reviewer engine across `c3-core`, `c3`, `c3-cli`, and `plugin/skills/consult/`.

### Main Components
- **`crates/c3-core`** (`lineage.rs`, `effort.rs`, `engine.rs`, `host.rs`, `roster.rs`):
  - Registered `"vibe"` in `ENGINE_NAMES`, `ALL_ENGINE_NAMES`, `launcher_names` (`vibe.exe`/`vibe.cmd`/`vibe.bat`/`vibe`), `install_launchers` (`%USERPROFILE%\.local\bin\vibe.exe`), `engine_spec` (`worktree_isolated: true`, `has_usage: true`, `prompt_by_file: true`, `--resume`, `--max-turns`, `CODEX_CONSULT_VIBE_EXE`), and `resolve_reviewer_identity_auth` (`provider_config` carries `engine` + `launcher`).
  - Added `EngineKind::Vibe` and `SubprocessEngine::plan_vibe` (`--prompt-file <path> --output streaming --auto-approve --trust --disabled-tools write_file --disabled-tools edit --disabled-tools ask_user_question`, plus `--model`, `--thinking`, `--max-turns`, and `--resume <thread>` on resume).
  - Registered `"engine:vibe"` (`caps-v1`, prompt-only schema).
- **`crates/c3`**:
  - `engines/vibe.rs` + fixtures (`vibe_ok.events.jsonl`, `vibe_tools.events.jsonl`, `vibe_export.json`): runs `vibe` inside a throwaway git worktree (`super::kimi::is_throwaway_worktree`), creates a per-turn temp `--output-dir` dropped on every exit path, parses NDJSON `effect` tool calls + `vibe_tool_flight` (using `"vibe:"` fallback prefix) + final `message` assistant reply + `export.json` usage/session/error (accepting integer and finite float token counts), `vibe_salvage`, strict UUID session verification, and error mapping.
  - `consult/orchestrate/` (`mod.rs`, `engine.rs`, `secondary.rs`, `render.rs`, `tree.rs`), `consult/args.rs`: wired primary, secondary (repair / timeout continuation / read-insist), tree checks, `vibe_salvage`, and `vocabulary_map` (`"vibe-v1"` mapping `medium -> high`, because Vibe's Mistral-hosted `deepseek-v4-1-flash-1017` and `zai-glm-5-3*` reject `--thinking medium` with HTTP 400 while `mistral-large-4-0` caps at `high`).
  - `providers.rs`, `panel/plan.rs`, `telemetry/classes.rs`, `maintain/engine.rs`: sign-in check (`MISTRAL_API_KEY` or `~/.vibe/auth_mechanism.json`), `--version` harness probe, `mistral`/`devstral` lab prefixes, and `mistral` telemetry vendor.
- **Tests & Docs**: `crates/c3-cli/tests/vibe_engine.rs` + `fake-vibe.{cmd,ps1}`, `compat_wave5.rs`, `plugin/skills/consult/{SKILL.md,reference.md}`, `CHANGELOG.md`.

## Requested Verification Scope
1. Review `git diff main..HEAD` for correctness, security/sandbox invariants, error/resume/read-insist edge cases, and parity with `kimi`/`grok` adapters.
2. Note any bugs or regressions in `c3-core`, `c3`, or tests, and give a clear `APPROVE` / `HOLD` verdict with actionable findings if needed.
