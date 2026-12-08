# Handoff 02 - Meta Muse (muse): diff-review-meta

Date: 2026-12-08 12:42 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.4.25-R9361.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.4.25-R9361.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: f166c6a7-a97e-4e1b-ad60-5d8707965485.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f61891d4139a43988eb9a1c3caf62632.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a25573-e070-7592-bdfe-88f33b86bec4` (source: events).
Brief: `.collab/engines-mcode-zcode-diff/handoffs/01-claude-diff-review.md` (sha256 306ae60d6e7b). Reviewed: 0ecd0f1 + uncommitted, base 0ecd0f16b0fca6318af509361910259fe20c0992, tree sha256 ffcbab98897d, 1 changed files.
Bridge outcome: usable reply. Wall time: 132.1 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `3675f88..ce45631` - the range changes 43 files, 4392 lines (4354 insertions, 38 deletions).
Verdict: HOLD - No read-only bypass proven, but the secret-bearing temp file lacks a Windows ACL and the hook filter can drop real content; fix those before accepting the release as-is. Findings: 0 blocker, 1 major, 1 minor, 1 note (F02-1..F02-3, tracked in `findings.json`). Structured reply: `handoffs/02-muse-diff-review-meta.reply.json`.
Raw event stream: `handoffs/02-muse-diff-review-meta.events.jsonl`.
Verbatim reply follows.

---

## Q1 Read-only
Both engines run every turn with cwd = the run throwaway worktree and refuse otherwise (`is_throwaway_worktree` guard in `mcode.rs:196`, `zcode.rs:268`; `McodeEngine`/`ZcodeEngine` set `cwd: &self.cwd`). Flags: mcode per-turn `--config` locks `tools: [read, grep, glob]`, `builtinTools: []`, askUser/memory/skills/mavis/delegation/webSearch off (`render_mcode_ro_yaml:56`) plus `--cwd`; zcode `--mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill` plus `--cwd`. If a CLI ignores its flag, what remains is the throwaway worktree plus the orchestrator `tree_check` second guard (same pattern as kimi, which has no flag at all). No shell tool is offered by either config; residual risk is a CLI that both ignores its flag and escapes cwd (e.g. `../` writes) up to tree_check.

## Q2 Credentials
mcode writes no key value: `${MINIMAX_API_KEY}` symbolic interpolation only (`mcode.rs:56-64`); key travels in process env. zcode writes the raw `ZAI_API_KEY` into the temp provider JSON (`apiKey`, `zcode.rs:118-130`) at `%TEMP%/c3-zcode-prov-*.json`, mode `0o600` on Unix only, removed by `Drop` on success/failure/timeout/kill paths (guard outlives the early killed-return). Not seen in argv, events path, stderr error helpers (one-line skips), or ledger scrub names. Finding #1 is the Windows ACL gap; also confirm handoff/ledger redaction of the echoed config path contents (not read here).

## Q3 extra_env vs scrub
`run_turn` scrubs host markers/test vars then applies `extra_env` except `C3_CHILD` (`subprocess.rs:627-633`); `scrub_host_markers` always sets `C3_CHILD=1` (`engines/mod.rs:53-62`). zcode passes only two `ZCODE_*_CONFIG_FILE` paths (temp file + optional builtin path). Roster model/effort shape file *content*, not env names; `ZAI_API_KEY` value never becomes an env var. `ZCODE_` is itself a host prefix (`host.rs:152-160`), so the mechanism deliberately re-adds that prefix with a benign path value. Edge: `resolve_zcode_builtin_config` re-exports a host-derived `ZCODE_BUILTIN_...` path from the parent env (read before scrub) — a path, not a session id, but technically host-derived.

## Q4 Quota
`minimax-remains` GETs `https://api.minimax.io/v1/token_plan/remains` with `Bearer`, `redirects(0)`, 10 s timeout; `remaining%` maps to `used=(100-rem)/100`, per-window `start/end` epoch-ms periods, cache 300 s, reset-past windows dropped (`budget/mod.rs:961-1110`). 401/429/5xx/malformed give no window (finding #3). `is_zai` now matches native `zcode` plus `api.z.ai` endpoints; `is_minimax` matches `mcode` plus `api.minimax.io` — one lab sharing one plan, as claimed. The `zai [zcode]` row at 5h 100% `available` and roster-selected is *not* a defect of this commit: only `TOKENS_LIMIT` yields a `5h` window, reserve hold applies to long (>=24 h) windows only, and the 5h window is exempt — same rule that holds `wk 98%` but not `5h 100%`. A full 5h window penalizes routing weight but stays selectable; making it unavailable needs a policy change, not a fix release.

## Q5 Stream parsing
Session: first non-empty id, whitespace rejected; resume mismatch fails with candidate kept. Tool count: mcode dedupes ids, anon ticks counted (`mcode.rs:466-587`); zcode counts distinct `toolCallId` or anon `started` (`zcode.rs:549-650`). Zero-tool guard fires on primary review purposes only. Exit mapping: mcode 6=timeout/7=capability else message class; zcode non-zero/stale `resultType`/error text. Salvage keeps post-last-tool text on kill. Hook filter over-drops (finding #2).

## Q6 Registration
`EngineKind::Mcode/Zcode` capabilities, `engine_token`, file prefixes and `plan_*` argv covered in `c3-core/engine.rs`; budget predicates and providers rows added per brief. I did not exhaust every `match engine` in orchestrate/telemetry/work files (no shell/diff), so an unhandled wildcard arm remains unproven — see RC1.

## Q7 Tests
Unit fixtures cover ok/tools/usage/malformed/resume/salvage/temp-drop/BOM and argv wrapping; CLI suites use fake launchers. Not exercised: CLI ignoring its read-only flag, Windows temp ACL, kill-path file removal under real kill, hook+content lines, 401/429 quota mapping, cross-plan budget sharing, full-5h routing/selection.

## Requested checks
RC1 (read-only, budget 10 min): `grep -rn 'EngineKind::' crates/c3/src/consult crates/c3/src/telemetry crates/c3/src/maintain crates/c3/src/work | grep -i 'mcode\|zcode\|_ =>'`, confirm no wildcard gives them codex behavior. RC2 (read-only, 10 min): Windows `icacls` on live `c3-zcode-prov-*.json` before Drop. RC3 (read-only, 10 min): feed hook+content fixture through `read_zcode_events`.

---

### Findings

- **F02-1** [major] `crates/c3/src/engines/zcode.rs:152` - The ephemeral Z.ai provider config writes the raw ZAI_API_KEY value to a temp file, with a restrictive mode set only on Unix; on Windows the file inherits the temp directory ACL until Drop. Trigger: ZAI_API_KEY set in the coordinator environment and a zcode review turn runs on Windows with another local user able to read %TEMP%. Evidence: read-code: build_zcode_personal_config_json embeds zai_api_key as config.access.apiKey; TempZcodeProviderConfig::create writes it to temp_dir and chmods 0o600 only under #[cfg(unix)]. Drop removes the file on every return path (killed branches return while the guard is still live). Verify: Run one zcode turn on Windows with ZAI_API_KEY set, inspect the temp file ACL before Drop with icacls, and confirm only the owner can read it. Remedy: Set a Windows owner-only ACL (or DPAPI/encrypted write) on the temp provider file, or pass the key by descriptor instead of a readable file; add a test asserting non-admin readability fails on Windows.
- **F02-2** [minor] `crates/c3/src/engines/zcode.rs:593` - The zcode stream reader and salvage skip every session.updated record carrying hookEventName, even if that record also carries assistant content, so a hook-annotated answer chunk is silently dropped from reply, tool-guard and salvage text. Trigger: zcode emits session.updated with both hookEventName and a content/response field on a turn that otherwise succeeds. Evidence: read-code: read_zcode_events only appends content when hookEventName is absent; zcode_salvage and zcode_turn_salvage apply the same skip. A hook stderr/events line is therefore indistinguishable from a content line that happens to carry the marker. Verify: Feed a synthetic stream with a hookEventName line carrying content through read_zcode_events and confirm the content is kept or the drop is documented. Remedy: Filter on hook record type rather than presence of the marker (e.g. skip only when there is no content field, or match the documented hook payload shape), and add a fixture with a hookEventName+content line.
- **F02-3** [note] `crates/c3/src/budget/mod.rs:1002` - Quota failures are silent: minimax/zai/kimi GET helpers return None on 401/429/5xx/redirect/malformed JSON, leaving no window, so a revoked key or throttled quota endpoint reads as no data and falls through to snapshot rather than an auth/quota failure. Trigger: MINIMAX_API_KEY revoked (401) or quota endpoint 429/5xx during providers/router draw. Evidence: read-code: minimax_get/zai_get/kimi_get use redirects(0) with Bearer header and map every non-2xx to None; parse_minimax returns empty on base_resp.status_code != 0 or unparseable body; plan_windows then tries the next source. Verify: Point the minimax endpoint at a 401 stub and confirm providers names auth failure rather than silently showing a snapshot. Remedy: Distinguish auth (401/403) from no-data: surface an auth-failed window or health note instead of silent fallthrough, keeping the key out of the message.

### Prior findings

_(none)_

## Verdict: HOLD

No read-only bypass proven, but the secret-bearing temp file lacks a Windows ACL and the hook filter can drop real content; fix those before accepting the release as-is.

### Blockers

_(none)_

### Unproven scenarios

- Every match on EngineKind outside c3-core/engine.rs handles Mcode/Zcode explicitly (orchestrate secondary/tree/render, consult args, telemetry classes, maintain engine, work mod) - diff-wide grep not run in this read-only session.
- Ledger, handoff and events files never carry the Z.ai key or the temp provider file contents - redaction paths not read.
- Throwaway worktree lifecycle (creation, staging, removal on success/failure/timeout/kill) and tree_check enforcement for mcode/zcode turns - worktree.rs and orchestration not fully read.
- providers availability verdicts for mcode/zcode (signed-in vs 401 vs quota-full mapping) - providers.rs rows not fully read.

### First-run checklist (observable)

_(none)_
