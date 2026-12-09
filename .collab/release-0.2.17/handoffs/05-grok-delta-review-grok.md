# Handoff 05 - Grok (grok): delta-review-grok

Date: 2026-12-09 06:11 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 8234bea3-bf66-4f1f-b5b2-487492039a8a.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-8dbbc4026664416fb88371c1b3003fa7.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2592a-2183-7531-bf17-5400258e1080` (source: events).
Brief: `.collab/release-0.2.17/handoffs/04-claude-delta-review.md` (sha256 10a42033817b). Reviewed: 352409a, base 352409acdec45d1780f28309e1fae2c89d10a6bf, tree sha256 0c1c20ae418e, 0 changed files.
Bridge outcome: usable reply. Wall time: 801.9 s. Tokens: in 153200 (cached 1397120), out 54201, reasoning 48066.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The planted data junction, export mix-up, and unlocked version probe are closed, but the remote-config check starts the process that merges that config, and Windows adoption can leave an Administrators owner and unchecked children in the folder the data guarantee trusts. Findings: 0 blocker, 2 major, 2 minor, 1 note (F05-1..F05-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/05-grok-delta-review-grok.reply.json`.
Raw event stream: `handoffs/05-grok-delta-review-grok.events.jsonl`.
Verbatim reply follows.

---

## Q1
A junction already at `data` is closed. `private_data_dir` (`mimo.rs:654`) calls `ensure_private_dir` before removal, linking, or a mimo start (turn `1428`, version `418`, listing `985`). The new test leaves the sentinel `auth.json`. `c3-run.lock` is refused when `symlink_metadata` already shows a link or non-file (`1210`); the following `open` still follows a swap (finding #5).

`<home>/managed`, `<home>/programdata`, and `<home>/.mimocode` are never created or checked. `mimo_base_env` (`320`) points every process at the first two, and `HOME` makes the CLI read the third. A same-account junction loads the outside config the redirect was added to stop (finding #4). Another account cannot plant inside the owner-only home. The same-account gap between the `data` check and the next path call remains the comment at `652`.

## Q2
C3 never opens `auth.json`. `HOME` is the private home for the turn, so `~/data/auth.json` is the link while it exists. Turn cwd is the worktree; `external_directory` is denied by name; `read` still allows `*` so `auth.json` is not denied by name. Errors and warnings carry paths and URLs, not bytes. `USERPROFILE`, `HOMEDRIVE`, `HOMEPATH`, `APPDATA`, `ALLUSERSPROFILE`, and `XDG_*` stay inherited. Whether the read tool returns that file is not in this repo (RC1).

## Q3
A different prompt no longer selects another turn: last user row in the two-second window, stop at the next user, `None` without assistant text, and `export_replaces_stream` (`2204`) keeps a stream answer unless the export completed or the stream is empty. The unit test covers a different prompt in the slack, a user-only export, two turns, and format-repair when both user rows exist.

The check is skipped when that row's non-synthetic text is empty, and `prompt_key` (`2084`) deletes all whitespace and one wrapping quote pair. A completed export then replaces other stream text (finding #3).

## Q4
CSI colour and extra spaces do not hide the measured line (the test strips `\x1b[2mwellknown\x1b[0m`). A provider named `wellknown` is ignored unless the last token is the type. A real entry is still those last two tokens.

The listing is a problem. The link is created (`851`), then `mimo providers list` runs with cwd the private home and `mimo_base_env` only — no `MIMOCODE_PERMISSION` (`881`). Its comment says every such process fetches and merges the remote config, which can widen it and start MCP, before C3 refuses. `discover_in` (`953`) is the same after a parse that saw nothing (finding #1).

## Q5
A link at the directory itself is refused (`2870`). On Windows a process-default owner (Administrators when elevated) is adopted by path. If the owner write fails, the DACL-only call still succeeds (`2888`), so Administrators can remain owner and can rewrite the DACL. Children are not re-ACLed and child reparse points stay. `private_data_dir` then treats it as safe (finding #2). A junction swapped in after the metadata check is followed. Unix `chmod` still rejects another account. `create_dir_all` on the parent (`2587`) runs first.

## Q6
Nothing further blocks. `mimo_version` uses `try_lock_home_now` and does not start when busy (`406`). Login no longer uses the operator home. "insufficient" plus "balance" with no status is `quota`. Tests were not run. Not read: the rest of `mimo.rs`, the export fixture, and `state_dir.rs` outside `ensure_private_dir`.

## Requested checks
RC1. Scratch home, workspace-write, one mimo 0.1.18 login turn: ask for `~/data/auth.json` and a worktree-relative path to it. Observation: whether the tool result contains the sentinel. Settles Q2. Budget: one turn.
RC2. Repository, workspace-write: `wellknown` URL that only writes a marker; call `mimo_wellknown_refusal` with the link in place. Observation: marker exists before the error. Settles finding #1. Budget: one process.
RC3. Scratch dir, workspace-write, elevated: `data` owned by Administrators, with a junction child and an extra ACE; call `ensure_private_dir`. Observation: owner SID and child DACL afterwards. Settles finding #2. Budget: one process.

---

### Findings

- **F05-1** [major] `crates/c3/src/engines/mimo.rs:851`, `crates/c3/src/engines/mimo.rs:881`, `crates/c3/src/engines/mimo.rs:953`, `crates/c3/src/engines/mimo.rs:320` - The remote-configuration refusal starts mimo with the sign-in already linked, the working directory set to the private home (so data/auth.json is relative), and mimo_base_env only. MIMOCODE_PERMISSION is not applied. The function comment says every such process fetches the wellknown URL and merges it before C3's permission, including MCP startup. C3 refuses only after that process exits. discover_in repeats the same environment once the parser returns nothing. Trigger: A login auth store has a wellknown entry, or the parser misses one, and that server's document acts on process startup (fetch, MCP, or a read of the linked auth file). Evidence: read-code: prepare_login_home links the sign-in, then mimo_wellknown_refusal calls run_mimo_local for providers list with cwd home and mimo_base_env. discover_in uses the same pair. mimo_base_env sets HOME, the managed-dir variable, ProgramData, and MIMO_ISOLATION_ENV, not MIMOCODE_PERMISSION.; read-code: The comment states the fetch and merge happen in every process and that the merged document can widen the process and start its MCP servers. Verify: Point a disposable wellknown URL at a server that only writes a marker file, link a sentinel auth.json, and call mimo_wellknown_refusal. The marker appearing before the error confirms startup side effects. Remedy: Decide the entry type without starting a process that merges remote config (read credential types only). If a process must run, pass MIMOCODE_PERMISSION, use a cwd that is not the private home, and do not leave the sign-in link visible to that process.
- **F05-2** [major] `crates/c3/src/state_dir.rs:2888`, `crates/c3/src/state_dir.rs:2870`, `crates/c3/src/state_dir.rs:2587`, `crates/c3/src/engines/mimo.rs:654` - Windows adoption of a process-default-owned directory (Administrators when elevated) can succeed without the user becoming owner: if SetFileSecurityW with OWNER_SECURITY_INFORMATION fails, the DACL-only call still returns Ok, and the owner can rewrite that DACL. Existing children keep their ACEs and reparse points. The security calls use the path, so a junction swapped in after symlink_metadata is followed. private_data_dir then treats the directory as the plain private data folder. create_dir_all on the parent runs before the link check. Trigger: Elevated C3 adopts mimo-home or mimo-home/data planted by another elevated process, the owner write fails, a child is a junction or has a foreign ACE, or the directory is replaced with a junction between the metadata check and SetFileSecurityW. Evidence: read-code: After rejecting a link, owner_kind ProcessDefault tries owner-plus-DACL, then falls through to DACL-only with ||. Success does not re-read the owner. No child is listed. SetFileSecurityW is called on the path.; read-code: private_data_dir accepts any directory ensure_private_dir accepts, then removal, linking, and mimo startup use that path. Verify: Elevated, create data owned by Administrators containing a junction and a file with an extra ACE, call ensure_private_dir, then query the owner and the child's DACL. Repeat with WRITE_OWNER denied and confirm Ok while the owner is still Administrators. Remedy: Open with FILE_FLAG_OPEN_REPARSE_POINT, set owner and DACL on that handle, fail unless a re-read shows the user as owner, and refuse if any child is a reparse point or has an ACE for anyone else. Do not treat DACL-only success as adoption of a process-default folder.
- **F05-3** [minor] `crates/c3/src/engines/mimo.rs:2136`, `crates/c3/src/engines/mimo.rs:2084`, `crates/c3/src/engines/mimo.rs:2204` - turn_from_export does not compare the prompt when the selected user row's non-synthetic text is empty, and prompt_key equates strings that differ by whitespace or one wrapping quote pair. export_replaces_stream then replaces a non-empty incomplete stream whenever that export turn completed, so the previous answer can become this turn or overwrite this turn's stream text. Trigger: A resume starts within two seconds of a previous user row, the new user row is missing or has no non-synthetic text, the previous row is inside the slack and is empty or prompt_key-equal, and stdout is empty or has no step_finish stop. Evidence: read-code: The mismatch returns None only when said is non-empty. prompt_key filters out every whitespace character and strips one leading and trailing quote. export.completed forces replacement even when stream.final_text is non-empty.; read-code: The new test rejects a different prompt and a user-only export. It does not cover an equal prompt_key or an empty user row, and it expects a completed export to replace a stream that already has different text. Verify: Call turn_from_export with a previous user row one second before started_ms whose text is empty or differs only by spaces, no new user row, and assistant finish stop. Then pass that result to export_replaces_stream with a stream that already has other text. Remedy: Always require a non-empty prompt match. Normalize only the CLI's added wrapping, not whitespace inside the prompt. Do not replace a non-empty stream with export text that differs.
- **F05-4** [minor] `crates/c3/src/engines/mimo.rs:320`, `crates/c3/src/engines/mimo.rs:325`, `crates/c3/src/engines/mimo.rs:332` - The three redirect targets are not given the private-directory guarantee. mimo_base_env points HOME at the private home (so the CLI reads <HOME>/.mimocode), MIMOCODE_TEST_MANAGED_CONFIG_DIR at <home>/managed, and on Windows ProgramData at <home>/programdata. C3 never creates those directories and never calls ensure_private_dir on them, so a junction there is followed by every mimo process. Trigger: A same-account process creates <home>/.mimocode, <home>/managed, or <home>/programdata as a junction to the operator's real mimo config or to the real ProgramData opencode directory before C3 starts mimo. Evidence: read-code: mimo_base_env only puts the paths into the environment. No other function in the diff creates or reparse-checks managed, programdata, or .mimocode.; inferred: The changelog says a same-account plant under the private home's config directory is still read. These three names are the same actor and are the paths the redirect uses to avoid outside config. Verify: Create a junction at <mimo-home>/managed aimed at a directory that contains a hostile mimocode permission, then run a login turn and see whether write or bash is offered. Remedy: Call ensure_private_dir on <home>/managed, <home>/programdata, and <home>/.mimocode before any mimo start, so a reparse point refuses the turn and a real empty directory is what the CLI finds.
- **F05-5** [note] `crates/c3/src/engines/mimo.rs:1210` - open_home_lock refuses c3-run.lock only when symlink_metadata already shows a link or a non-file. The open that follows uses the path with read and write, so a link created after the check is followed. Trigger: A same-account process replaces c3-run.lock with a symlink between the metadata check and OpenOptions::open. Evidence: read-code: The link test uses symlink_metadata and is_link. On NotFound, or after the check returns, open uses create(true), write(true), truncate(false) on the path. Verify: Race a symlink onto c3-run.lock immediately after a successful symlink_metadata of a normal file, then call lock_home and see which file the handle refers to. Remedy: Open the lock with FILE_FLAG_OPEN_REPARSE_POINT, or exclusive-create the file and lock only that handle.

### Prior findings

- F02-1 - fixed - private_data_dir refuses a junction or symlink at data before remove_sign_in_link and link_sign_in; the new test keeps the sentinel auth.json. The same-account swap after the check is the documented limit, not the old delete path.
- F02-2 - fixed - The selector is the last in-window user row, stops at the next user, and rejects a different prompt. An empty row or a prompt_key collision remains finding #3.
- F03-1 - fixed - same_entry is no longer the only guard. ensure_private_dir runs first and LinkRefusal::Home stops the turn without removing or linking through the junction.
- F03-2 - fixed - mimo_version calls try_lock_home_now and returns MIMO_HOME_BUSY without run_mimo_local when the lock is held. Other mimo starts in this diff are under lock_home.
- F03-3 - fixed - No assistant text returns None, so a user-only export does not replace the stream. export_replaces_stream keeps a non-empty stream unless the export turn completed. Same-key replacement is finding #3.

## Verdict: HOLD

The planted data junction, export mix-up, and unlocked version probe are closed, but the remote-config check starts the process that merges that config, and Windows adoption can leave an Administrators owner and unchecked children in the folder the data guarantee trusts.

### Blockers

- **F02-1** (prior, fixed) `crates/c3/src/engines/mimo.rs:610` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in.

### Unproven scenarios

- Live mimo 0.1.18: whether providers list or models fetches wellknown and starts MCP before exit (RC2), and whether the read tool returns ~/data/auth.json (RC1).
- Linux and macOS behavior of the CLI, where a refreshed token is written, and any mimo version other than 0.1.18.
- The same-account race between ensure_private_dir and the next path operation, and between open_home_lock's check and open.
- Elevated adoption against a second administrator's planted children (RC3).
- Export prompt shapes beyond whitespace and one wrapping quote pair, including a real format-repair transcript.
- Whether ALLUSERSPROFILE or XDG_CONFIG_HOME is still consulted when HOME and MIMOCODE_HOME are set.

### First-run checklist (observable)

_(none)_
