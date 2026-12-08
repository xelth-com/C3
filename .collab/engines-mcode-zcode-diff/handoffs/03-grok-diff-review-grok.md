# Handoff 03 - Grok (grok): diff-review-grok

Date: 2026-12-08 12:48 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: efbc95de-0412-44ce-bd36-d29520818550.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-0131d1b4e6554676bae808d481269f9f.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a25573-e5d1-7751-9e6f-abe6db380116` (source: events).
Brief: `.collab/engines-mcode-zcode-diff/handoffs/01-claude-diff-review.md` (sha256 306ae60d6e7b). Reviewed: 0ecd0f1 + uncommitted, base 0ecd0f16b0fca6318af509361910259fe20c0992, tree sha256 ffcbab98897d, 1 changed files.
Bridge outcome: usable reply. Wall time: 529.6 s. Tokens: in 160125 (cached 2622336), out 37757, reasoning 29775.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `3675f88..ce45631` - the range changes 43 files, 4392 lines (4354 insertions, 38 deletions).
Verdict: HOLD - Worktree isolation is real, but a 100% z.ai window stays the default seat and the Z.ai key is written to a temp file a killed process does not delete. Findings: 0 blocker, 3 major, 1 minor, 1 note (F03-1..F03-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/03-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

**Q1.** Every turn kind calls `run_detailed` and refuses to start unless `cwd` is a throwaway worktree (`mcode.rs` 196, `zcode.rs` 268). mcode's allowlist is the `--config` YAML only (`tools: [read, grep, glob]`, builtins and skills off) plus `--no-ptc`. Argv also sends `--permission smart` (`engine.rs` 1598), which names no denylist. zcode's lock is argv `--mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill`, so any tool not named still runs. If the CLI ignores the lock, a worktree write fails the run. A shell write in the live checkout is only a warning (`tree.rs` 145); the reply stays usable. Finding #3.

**Q2.** mcode writes the text `${MINIMAX_API_KEY}`, and the key value is absent from argv. zcode writes the `ZAI_API_KEY` value into `apiKey` in `%TEMP%\c3-zcode-prov-<uuid>.json` (`zcode.rs` 127). The child receives the path only. `Drop` deletes the file when the function returns, including a child timeout. Killing `c3` skips `Drop`, so the file outlives the run. Unix applies mode `0600` after the write; Windows sets no DACL. stderr is stored with no redaction. Finding #2.

**Q3.** `extra_env` is applied after the host-marker scrub and may set any name except `C3_CHILD` (`subprocess.rs` 629). zcode points `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE` at the new file and may copy `ZCODE_BUILTIN_PROVIDER_CONFIG_FILE` from the parent. `ZCODE_SESSION_ID` and `ZCODE_PROJECT_DIR` stay removed; the CLI test checks the session id. Model and effort are JSON strings, not env names. Roster text cannot add a marker. Finding #5.

**Q4.** The remains call is HTTPS, no redirects, key only in the bearer header. 401, 429, 5xx, bad JSON, and a nonzero `base_resp.status_code` produce no windows and drop a stale cache, so the seat is unpenalized. Remaining percent is inverted (98 left becomes 2% used). Resets are epoch milliseconds in UTC, shown in local time. Cache is 300s. `is_zai` matches every `zcode` engine (`budget/mod.rs` 390); `percentage` is the used share. At 100% the verdict stays `available`: the multiplier floors at 0.25, a 5-hour window skips the reserve, and the 98% block is only the codex health path (`providers.rs` 2255 leaves the verdict alone). That is the live default. A window at or above 98% with the reset still ahead should be unavailable until then. Findings #1 and #4. A set `MINIMAX_API_KEY` marks mcode signed in with no probe, so the claude 401 leaves mcode up.

**Q5.** The session id is `sessionId`, then the id on `exec.completed` or `result`. Tool calls are distinct ids, not `toolCallCount` (0 in the tools fixture after a real Grep). The zero-tool guard runs only on a successful primary review turn. The answer is the result text, else text after the last tool. Quota and auth come from `provider_failure_class` on that text; mcode also maps exits 6 and 7, zcode does not. A kill keeps the salvage and a candidate session. Content is dropped only when `hookEventName` is set, and tools are counted first. Fixture lines have no hook field. A hook line that is also the only copy of the answer is unproven.

**Q6.** No wrong wildcard. `plan`, the primary runner, and both secondary runners name `mcode` and `zcode` before `_`. The prompt-via default is stdin, which mcode uses. Maintenance's default is record-only, not a codex update.

**Q7.** The Windows fakes cover the flags, the symbolic mcode config, deletion of the zcode file after a clean return, session scrub, resume, read-insist, and a failing worktree write. They never start the real CLIs, never kill the parent, never write the live tree, and never send 401/429, a full window, or a hook event.

The shell was off, so this is the working tree rather than `git diff 3675f88..ce45631`. `worktree.rs` and most other files in the 43-path range were not read line by line.

## Requested checks

RC1. Directory `C:\Users\Dmytro\C3`, permission workspace-write. Run a zcode consult on a fake that sleeps, kill that `c3`, and read `%TEMP%\c3-zcode-prov-*.json`. Finding #2 holds if `apiKey` is still the `ZAI_API_KEY` value. Budget 3 minutes.

RC2. Same file while the process lives, permission read-only. Run `icacls` on it. Finding #2 holds if anyone other than the user, Administrators, and SYSTEM can read it. Budget 1 minute.

---

### Findings

- **F03-1** [major] `crates/c3/src/budget/mod.rs:101`, `crates/c3/src/budget/mod.rs:390`, `crates/c3/src/providers.rs:2255` - A native zcode seat whose z.ai 5-hour window is 100% used stays available and can be the roster default. is_zai matches every zcode engine, the quota cell shows used share, and budget_multiplier only floors at 0.25. The 98% block used for openai is not applied to these budget windows, and a 5-hour window is exempt from reserve hold. Trigger: c3 providers with a fresh z.ai TOKENS_LIMIT percentage of 100 and reset still ahead, roster default zai :: GLM-5.4 [zcode]. Evidence: read-code: is_zai is engine == zcode or host api.z.ai. zai_window sets used_ratio to percentage/100.; read-code: The multiplier is clamped to ROUTING_BUDGET_MIN 0.25. reserve_hold applies only to long windows (period >= 24h).; read-code: The QUOTA cell is filled from plan_windows and the comment says the verdict stays available. QUOTA_BLOCK_PERCENT 98 is the codex health path, and budget has no call to window_blocks.; inferred: The brief's live providers row is available with 5h 100% and would select zai [zcode], which matches this code. Verify: With the live roster, run c3 providers and confirm the zai [zcode] verdict stays available while QUOTA reads 5h 100%. Remedy: When any non-stale budget window has used_ratio >= 0.98 and resets_at still ahead, mark that seat unavailable until the reset, including the 5-hour window.
- **F03-2** [major] `crates/c3/src/engines/zcode.rs:127`, `crates/c3/src/engines/zcode.rs:177` - When ZAI_API_KEY is set, its value is written into apiKey in a temp JSON file. Drop removes it only if run_detailed returns. A killed c3 process leaves c3-zcode-prov-*.json in the user temp directory. On Windows the file never gets an owner-only DACL; on Unix mode 0600 is applied after the bytes are already in the directory. stderr is copied into the failure message with no redaction. Trigger: A zcode turn with ZAI_API_KEY set, then the c3 process is killed, or any local process reads the temp file during the turn. Evidence: read-code: build_zcode_personal_config_json puts the key in config.access.apiKey. The path is passed via extra_env. Drop only calls remove_file. chmod 0600 is cfg(unix) and runs after write_text_atomic.; read-code: The suite asserts the file is gone after a successful return. It does not kill the parent or check the DACL.; inferred: Drop does not run when the process is killed, so the file outlives that run. Verify: RC1 and RC2. Remedy: Create the file with an owner-only ACL before writing the key, record the path for c3 doctor to delete after a crash, and strip apiKey values from stderr before the ledger.
- **F03-3** [major] `crates/c3-core/src/engine.rs:1598`, `crates/c3/src/consult/orchestrate/tree.rs:145` - If the CLI ignores the tool lock, a shell can still change the live checkout and the run stays usable. mcode's allowlist is only in the side YAML; argv sends --permission smart and does not deny a shell. zcode's argv denylist omits any tool name other than Write, Edit, Bash, TodoWrite, and Skill. Live-tree changes of a worktree reviewer are warnings only. Trigger: The real CLI does not honor --config or --disallowed-tools, and a tool writes a path outside the throwaway worktree. Evidence: read-code: plan_mcode appends --permission smart and --no-ptc. plan_zcode passes one --disallowed-tools list.; read-code: mcode and zcode are not write-disabled, so a worktree change fails. with_live_tree_warnings adds live-tree changes as warnings and does not fail a clean worktree.; read-code: The rogue-write tests write a file in the fake's cwd (the worktree) and expect failure. They do not write the live checkout. Verify: Point a fake at the live repo and write one file there during a consult; the run should be warned and still exit 0. Remedy: Treat a live-checkout change during an mcode or zcode turn as a failed read-only check, and put an explicit tool allowlist on the mcode argv if the CLI accepts one.
- **F03-4** [minor] `crates/c3/src/budget/mod.rs:991`, `crates/c3/src/providers.rs:3716` - A failed minimax or z.ai quota fetch (401, 429, 5xx) returns no windows and discards a stale cache, so a previously full window stops penalizing the seat. mcode sign-in treats a nonempty MINIMAX_API_KEY as success and never calls the API, so a key the claude route already rejected as 401 still leaves minimax [mcode] signed in. Trigger: token_plan/remains or the z.ai quota URL returns non-200, or MINIMAX_API_KEY is set and invalid. Evidence: read-code: On a stale cache the code fetches; minimax_get returns None unless status < 300; that branch returns an empty Vec.; read-code: get_mcode_sign_in returns ok when MINIMAX_API_KEY is nonempty, before any file or network check. Verify: Point the remains URL at a stub that returns 401 and confirm c3 providers still shows the mcode row available with an empty quota penalty. Remedy: On a failed fetch, keep the last cached body. Surface 401 as an auth mark and 429 as quota, and do not treat a bare env var as a validated sign-in when a recent 401 exists for that key.
- **F03-5** [note] `crates/c3/src/engines/zcode.rs:307`, `crates/c3/src/engines/subprocess.rs:629` - extra_env can put a host-marker name back. The current zcode caller restores ZCODE_BUILTIN_PROVIDER_CONFIG_FILE from the parent environment. It does not restore ZCODE_SESSION_ID, ZCODE_PROJECT_DIR, or the host's personal config path. The spawn guard blocks only C3_CHILD. Trigger: The parent process has ZCODE_BUILTIN_PROVIDER_CONFIG_FILE set, which a live Z Code session exports. Evidence: read-code: After scrub_host_markers, every extra_env pair is applied except a name equal to C3_CHILD.; read-code: The builtin path is taken from the parent env when set. is_host_marker is true for ZCODE_BUILTIN_PROVIDER_CONFIG_FILE. The personal path is a new temp file.; read-code: The test asserts ZCODE_SESSION_ID is absent and the personal-config name is present. It does not set the builtin variable. Verify: Export ZCODE_BUILTIN_PROVIDER_CONFIG_FILE and ZCODE_SESSION_ID, run the fake zcode consult, and confirm the child env list contains the builtin name and omits the session id. Remedy: Allow extra_env to set only ZCODE_PERSONAL_PROVIDER_CONFIG_FILE and ZCODE_BUILTIN_PROVIDER_CONFIG_FILE, and prefer the launcher-relative builtin file over the parent value.

### Prior findings

_(none)_

## Verdict: HOLD

Worktree isolation is real, but a 100% z.ai window stays the default seat and the Z.ai key is written to a temp file a killed process does not delete.

### Blockers

_(none)_

### Unproven scenarios

- The real mcode 0.8.5 and zcode 0.18.3 binaries honor --config, --no-ptc, --permission smart, and --disallowed-tools. Only fakes were in the tests.
- A killed c3 process actually leaves the key file, and the Windows DACL of that file. Both are inferred from Drop and the missing chmod.
- A live zcode stdout line carries hookEventName on an assistant message.
- The live MiniMax remains body uses remaining percent and epoch milliseconds. The unit test assumes that; no live body was read.
- Whether the working tree contains commits after ce45631. The shell was disabled, so the range was not diffed.

### First-run checklist (observable)

_(none)_
