# Handoff 02 - Grok (grok): reply

Date: 2026-12-08 10:05 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 27 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 4982cb91-a0a0-4807-a794-8a18b41c5e8a.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-c7a3dc049c314e9cb5887d945791c1bf.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a254df-18cf-7c02-88e8-71e62617c507` (source: events).
Brief: `.collab/mcode-host-diff/handoffs/01-mcode-diff-review.md` (sha256 7ce4c9e461a6). Reviewed: 50d1272, base 50d1272c37aed70e4912197be50bdcd318384bef, tree sha256 fc09a3a1589d, 0 changed files.
WARNING: working tree changed during the review (fingerprint before/after differ).
Bridge outcome: usable reply. Wall time: 462 s. Tokens: in 212514 (cached 1522944), out 37435, reasoning 31911.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Warnings: the working tree changed during the run (2 files: CHANGELOG.md, docs/hosts.md) - grok ran write-disabled, the change is not the reviewer's; the collab directory changed during the run (3 files: .collab/mcode-host-diff/handoffs/03-claudecode-reply.events.jsonl, .collab/mcode-host-diff/handoffs/03-claudecode-reply.md, .collab/mcode-host-diff/handoffs/03-claudecode-reply.reply.json) - grok ran write-disabled, the change is not the reviewer's.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s. Range: `main..HEAD` - the range changes 8 files, 997 lines (986 insertions, 11 deletions).
Verdict: HOLD - Detection, scrub, plain-text hook output and the skipped compact hint match the stated contract, but the plugin manifest's skill paths and MCP file are not both visible from either directory the install creates. Findings: 0 blocker, 1 major, 2 minor, 1 note (F02-1..F02-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-grok-reply.reply.json`.
Raw event stream: `handoffs/02-grok-reply.events.jsonl`.
Verbatim reply follows.

---

## Q1
`HOST_MARKER_NAMES` holds the thirteen names from the brief. The test `mcode_session_names_are_scrubbed_as_read_live` treats them as a Windows `mcode 0.8.5` capture. Detection is only `__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE` or `__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT`, after vibe and before claude-code. Empty is not a hint. `C3_HOST=mcode` wins. No `MCODE_` or `MAVIS_` prefix is the right split: `scrub_host_markers` removes those thirteen and keeps `MINIMAX_API_KEY`, `MINIMAX_DATA_DIR`, `MAVIS_DATA_DIR`, `MAVIS_REGION`, `MAVIS_BUILD_ENV`, `MCODE_PROVIDER_API_KEY`, `MCODE_API_BASE_URL`, `MCODE_AUTH_BASE_URL`, `MCODE_CLIENT_ID` and `MCODE_SCOPE`. The ledger stores names only. Completeness is that capture. `docs/hosts.md` in this tree says every `MCODE_*` override is the operator's, which is false for the six scrubbed `MCODE_*` names (finding #3).

## Q2
Plain stdout and exit 0 match the contract this code implements. `run_mcode` reads at most 1 MiB, enters `cwd` in `hook_stdin_object`, adds the R30 line only when `source` is `compact`, and on bad input prints `c3: hook check failed` plus `MCODE_WAITING_RULE`, still exiting 0. With `C3_CHILD` set it prints nothing and returns before stdin, so a host that appends stdout does not take `{}` as context. `hook_mcode.rs` locks that. Live firing is unproven: the handoff says the 0.8.5 bundle has no hook implementation.

## Q3
The detach notice matches the spawn in `consult/detach.rs`: Windows tries `CREATE_BREAKAWAY_FROM_JOB` and retries without it only on access denied, and a denial still prints `breakaway_denied_note`. "Breakaway succeeds" matches the claimed 0.8.5 measurement. The non-Windows notice says "own process group", which the Unix spawn sets. Skipping the R30 `/compact` hint is right while a post-compact SessionStart is undocumented. `run_mcode` still prints the R30 line if `source` is `compact`. The notice's claim that a background shell task resumes the session is outside the measured list and untested (finding #4). `MCODE_WAITING_RULE`, the SessionStart text, never mentions compaction.

## Q4
Omitting `env.C3_HOST` is right when the MCP child carries either detection marker, as the handoff says was measured. Scrub uses the names, not the host label. `plugin/hooks/mcode.json` is a separate user/project file: `SessionStart`, both commands `c3 hook --host mcode`, timeout 10, no matcher. It is not referenced from `plugin.json`. Whether `command` is a shell line, and whether 10 is seconds, is unproven on a firing host.

## Q5
`c3.mcp.json` lives only under `plugin/.minimax-plugin/`. `skills/consult/SKILL.md` lives only under `plugin/skills/`. The install copies them to those two different directories (finding #1). `plugin/skills/coordinate/SKILL.md`, named by the hook as `c3:coordinate`, still lists nine hosts and omits the mcode markers and wait rule (finding #2). Tests check JSON, plain stdout, ledger names, and that marker values stay out of the consult transcript. They never launch `mcode`. Unread: `CHANGELOG.md`, the consult skill, and `detach.rs` below the spawn flags. `git diff` was not run; the shell is disabled here. The brief puts `docs/hosts.md` outside the eight files, but the tree copy already has the mcode text and finding #3.

## Requested checks
RC1. Directory `C:\Users\Dmytro\C3-hosts\mcode`. Permission: workspace-write. Build the `docs/hosts.md` install in a temp dir (`plugin.json` and `c3.mcp.json` under `$dst/.minimax-plugin`, `plugin/skills` at `$dst/skills`) and load it with installed `mcode`. Both the five `c3:*` skills and the `c3` MCP server present means finding #1 is a two-base loader; either missing confirms it. Budget: one local load.
RC2. Directory: a live `mcode 0.8.5` session. Permission: read-only. Run one background shell task that exits immediately and record whether the session resumes with no further prompt. A resume supports finding #4; no resume means the notice overclaims. Budget: one task.

---

### Findings

- **F02-1** [major] `plugin/.minimax-plugin/plugin.json:15`, `plugin/.minimax-plugin/plugin.json:19`, `docs/hosts.md:363` - plugin.json lists mcpServers as the bare file c3.mcp.json and skills as skills/consult/SKILL.md (plus the four sibling SKILL.md paths). In the repo, c3.mcp.json exists only at plugin/.minimax-plugin/c3.mcp.json and the skill file exists only at plugin/skills/consult/SKILL.md. The documented install copies them the same way: MCP beside the manifest under $dst/.minimax-plugin, skills at $dst/skills. No single one of those directories contains both. A loader that joins both arrays onto one base fails to resolve either the skills or the MCP server. Trigger: Installing from docs/hosts.md, or pointing MiniMax Code at the repo plugin tree, when both manifest arrays are resolved from the same directory. Evidence: read-code: mcpServers is ["c3.mcp.json"]; skills are skills/consult/SKILL.md, skills/coordinate/SKILL.md, skills/setup-providers/SKILL.md, skills/c3-scout/SKILL.md, skills/c3-fetch/SKILL.md.; read-code: The install copies c3.mcp.json to $dst/.minimax-plugin/c3.mcp.json and plugin/skills to $dst/skills.; read-code: plugin/ contains skills/ and mcp_config.json, and does not contain c3.mcp.json. The file c3.mcp.json was readable only under plugin/.minimax-plugin/. Verify: Perform RC1. If both the five c3 skills and the c3 MCP server load, this finding is a two-base loader and can be closed by encoding those two bases in the plugin test. If either is missing, the manifest or the copy step is wrong. Remedy: Make every path in both arrays exist under the base the loader actually uses, and assert that join in the_plugin_wires_mcode_over_the_shared_skills_without_duplicating_them. If the loader uses two bases, name them in that test.
- **F02-2** [minor] `plugin/skills/coordinate/SKILL.md:11`, `plugin/skills/coordinate/SKILL.md:103`, `crates/c3/src/hook/mod.rs:701` - The mcode hook points the agent at the skill c3:coordinate, but plugin/skills/coordinate/SKILL.md still lists nine coordinator hosts (through Vibe and unknown). Its host enum and marker paragraph omit mcode, the thirteen scrubbed names, and the mcode wait rule. Trigger: An mcode SessionStart injects the c3:coordinate pointer and the model follows that skill. Evidence: read-code: MCODE_COORDINATE_SKILL is the string c3:coordinate, passed into the hook pointer.; read-code: The opening host list ends at Vibe or a plain shell. The coordinator.host enum is claude-code through vibe or unknown, and the marker sentence stops at the Vibe names. Verify: Open plugin/skills/coordinate/SKILL.md and search for mcode. The current file has no mcode wait section and the C3_HOST list ends at vibe|unknown. Remedy: Add an In MiniMax Code wait section (background shell task, --detach does not wake, compaction does not rehydrate) and add mcode to the host enum and the scrubbed-name list before this plugin is installed.
- **F02-3** [minor] `docs/hosts.md:13`, `crates/c3-core/src/host.rs:123` - The working-tree hosts page says there is no MCODE_ prefix and that every MCODE_* config override is the operator's. HOST_MARKER_NAMES still scrubs MCODE_AUTH_PROVIDER, MCODE_AUTH_BROKER_ENDPOINT, MCODE_AUTH_BROKER_CAPABILITY_FILE, MCODE_CONFIG_DIR, MCODE_REGION and MCODE_EXTRA_HEADERS. The code's kept set is the credential and endpoint names listed in Q1, not every MCODE_* name. Trigger: A follow-up doc commit lands docs/hosts.md as it stands, and a reader leaves those six names in a child environment. Evidence: read-code: The detection paragraph says the MCODE_* names are scrubbed and are not hints, then says every MCODE_* config override is the operator's.; read-code: The six MCODE_* names above are in HOST_MARKER_NAMES. The kept list is MINIMAX_API_KEY, MINIMAX_DATA_DIR, MAVIS_DATA_DIR, MAVIS_REGION, MAVIS_BUILD_ENV, MCODE_PROVIDER_API_KEY, MCODE_API_BASE_URL, MCODE_AUTH_BASE_URL, MCODE_CLIENT_ID, MCODE_SCOPE. Verify: Read docs/hosts.md line 13 beside HOST_MARKER_NAMES. The sentence that every MCODE_* override is the operator's is still there. Remedy: Replace that sentence with the kept names from the unit test before the hosts page is committed. The scrub list in code can stay.
- **F02-4** [note] `crates/c3/src/hook/mod.rs:133` - The Windows MCODE_WAITING_NOTICE states that MiniMax Code resumes the session when a background shell task ends. The handoff's measured evidence records job breakaway = yes and a later --status read, and does not record a completion notification. No test observes a wake. Trigger: The agent runs c3 consult or c3 work without --detach as a background shell task, ends the turn, and the host does not start another turn. Evidence: read-code: The Windows notice says MiniMax Code resumes this session when the task ends, and that a --detach child is not a background task so nothing wakes the agent.; read-code: The measured bullet lists the five tool-broker names, __MAVIS_RUNTIME_MANAGED, a mcode exec run with those names removed, and C3_DEBUG job breakaway = yes. It does not describe a background-task completion notification. The same handoff says live hook firing is not observable. Verify: Perform RC2. A resume supports the notice. No resume means the primary wait instruction is wrong and the notice must say to come back with --status. Remedy: Keep the sentence only after a live resume is observed. Until then, tell the agent to use --status or --wait as a background task for both detach and a shell task.

### Prior findings

_(none)_

## Verdict: HOLD

Detection, scrub, plain-text hook output and the skipped compact hint match the stated contract, but the plugin manifest's skill paths and MCP file are not both visible from either directory the install creates.

### Blockers

_(none)_

### Unproven scenarios

- Env names on anything other than the stated Windows mcode 0.8.5 capture (other OS, a later build, a bedrock-only session beyond MCODE_EXTRA_HEADERS).
- Whether MCODE_CONFIG_DIR is a session copy or the only path a reviewer needs when the kept key variables are unset.
- The child process environment block. Tests check ledger names and that values are absent from the consult transcript.
- Live SessionStart firing, the timeout unit, and whether command in plugin/hooks/mcode.json is a shell string.
- That a background shell task resumes the session (finding #4).
- Which directory MiniMax Code uses as the base for plugin.json skills versus mcpServers (finding #1).

### First-run checklist (observable)

_(none)_
