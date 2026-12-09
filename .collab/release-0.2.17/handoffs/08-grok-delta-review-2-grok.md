# Handoff 08 - Grok (grok): delta-review-2-grok

Date: 2026-12-09 08:08 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: c276be08-ce80-4df2-9da6-62ef57b3d13d.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-fcbaa2bcd629429b9cfaa9959074dd62.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a25996-f935-72d3-9405-3efce52113c8` (source: events).
Brief: `.collab/release-0.2.17/handoffs/07-claude-delta-review-2.md` (sha256 4f40112ac6ad). Reviewed: d6e2b46, base d6e2b46d39b80887ea56cc0303371b67749eb361, tree sha256 8d4d4ff21d91, 0 changed files.
Bridge outcome: usable reply. Wall time: 706.7 s. Tokens: in 195309 (cached 1507200), out 47178, reasoning 41092.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Login, discovery, and the turn check entry types before linking, but the harness and c3 maintain still start mimo outside that gate. Findings: 0 blocker, 1 major, 2 minor, 0 note (F08-1..F08-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/08-grok-delta-review-2-grok.reply.json`.
Raw event stream: `handoffs/08-grok-delta-review-2-grok.events.jsonl`.
Verbatim reply follows.

---

## Q1
F05-1 / F06-1 are closed on every path that creates the link. `prepare_login_home` (`engines/mimo.rs:965`) calls `mimo_sign_in_refusal` before `link_sign_in`. Discovery, the probed sign-in check, and the login turn all use that helper. No `mimo providers` process remains. A reading child starts nothing.

They are not closed for the version probes. `mimo_version` (`engines/mimo.rs:431`) locks the home, calls `private_home_ready`, then runs `mimo --version` without removing a leftover `data/auth.json` and without the type check. A consult runs that harness (`consult/orchestrate/mod.rs:2160`) before the turn removes the leftover. `c3 maintain` (`maintain/engine.rs:104`) runs `mimo --version` with only `MIMOCODE_HOME`: `run_clean` keeps the parent `HOME` and `ProgramData` (`maintain/env.rs:153`), and there is no lock, no planted-layer check, and no type check. A crashed run's leftover, or an in-place edit of that hard link, is visible to both. The engine comment says every mimo process merges a `wellknown` entry and the `HOME` layer.

Fail-closed, and tested: a non-string `type`, a non-object entry, a BOM, a duplicate `type` field, any spelling other than `api` / `oauth` / `wellknown`, and a file over 64 KiB (`c3-core/src/mimo.rs:247`). Duplicate top-level keys are not rejected: both passes decode a `BTreeMap`, which keeps the last value (`c3-core/src/mimo.rs:204`). Whether the 0.1.18 binary does the same is unproven.

## Q2
Key and token fields are not emitted. Serde failures become `SignInFileError` with no parser text. The buffer is wiped after the parse (`engines/mimo.rs:1023`). Open and read errors are `std::io::Error` text. The unit test rejects the marker `SECRET`. The refusal does include the entry name and the type, capped at 80 characters with controls replaced (`shown_entry`, `engines/mimo.rs:1059`). For `wellknown` that name is the URL, which is the same fact the old listing printed. No log or ledger write of the raw bytes is on this path.

## Q3
Closed for `mimo_home` and `data` on the engine paths. `ensure_private_unplanted` (`engines/mimo.rs:599`) refuses a directory that exists, is not private, and is not empty before `ensure_private_dir`. `mimo_version` uses that. `c3 maintain` calls `mimo_home` only, so it does not adopt `data`. Windows adoption sets owner and DACL in one call and reads the owner back (`state_dir.rs:2930`); there is no DACL-only success. `is_private_dir` requires the user SID and exactly one owner full-control ACE, or on Unix the euid and no group or other bits. Another ordinary account cannot meet that. An administrator is the documented exception. Residual: an empty non-private folder is still adopted, and `config/` planted in the gap before the ACL update is a real directory, which `planted_layer_refusal` allows (`engines/mimo.rs:774`).

## Q4
No normal-use lockout from those names. The CLI's own directories are `cache`, `config`, `data`, and `state`. The check refuses `.mimocode`, `managed`, and `programdata`, which C3 does not create. On Windows a case variant is the same directory and is caught. On a case-sensitive volume the child is pointed at the exact path from `mimo_base_env`, so `Managed` or a dot-less `mimocode` is not a layer it opens. I could not re-run the live measurement that the CLI never creates the three names.

## Q5
HOLD. The in-process type check, the non-empty adoption refusal, and the export rules match this delta on the login, discovery, and turn paths. The two version probes still start mimo outside that gate (finding #1). F05-5 stays open as documented. Not read: live measurement scripts, the serde_json crate, `JOURNAL.md`, and files outside this delta except the callers named above.

## Requested checks
RC1: Working directory a disposable scratch folder. Permission: workspace-write. Put a one-entry `wellknown` `auth.json` at `<private-home>/data/auth.json` aimed at a loopback server that only creates a marker file, then run `mimo --version` with `MIMOCODE_HOME`, `HOME`, `MIMOCODE_TEST_MANAGED_CONFIG_DIR`, and on Windows `ProgramData` and `ALLUSERSPROFILE`, all inside that private home (what `mimo_version` sets). Marker created means finding #1 has the side effect on the harness probe. Budget: 2 minutes.
RC2: Same scratch. Permission: workspace-write. Put the marker config in `<disposable-HOME>/.mimocode` and leave the private home with no `auth.json`. Run `mimo --version` with only `MIMOCODE_HOME` set to the private home and `HOME` left as the disposable home (what `installed_version_of` does). Marker created means maintain loads the operator `HOME` layer. Budget: 2 minutes.

---

### Findings

- **F08-1** [major] `crates/c3/src/engines/mimo.rs:431`, `crates/c3/src/engines/mimo.rs:444`, `crates/c3/src/consult/orchestrate/mod.rs:2160`, `crates/c3/src/maintain/engine.rs:108`, `crates/c3/src/maintain/env.rs:168`, `crates/c3/src/providers.rs:4236` - Two mimo launches still run before the sign-in type check and outside the private-home environment the delta says every process gets. mimo_version (the consult harness and the endpoint probe) takes the home lock and private_home_ready, then starts mimo --version without remove_sign_in_link and without mimo_sign_in_refusal, so a leftover data/auth.json from a crashed run is linked for that process. A consult invokes this harness before the turn deletes the leftover. c3 maintain's installed_version_of calls mimo_home (so a non-private non-empty home is not adopted) and then mimo --version with only MIMOCODE_HOME; run_clean inherits HOME and ProgramData, and the probe takes no home lock, does not refuse planted layers, and does not read entry types. On the project's own measurement, a wellknown entry or the operator's ~/.mimocode layer is merged by every mimo process and can start MCP. Trigger: A leftover data/auth.json remains after a crash (or the hard-linked file is edited in place to add wellknown) and the next consult builds the harness, or c3 maintain records mimo's version while the operator HOME or ProgramData holds a configuration layer. Evidence: read-code: mimo_version calls private_home_ready and run_mimo_local(--version) only. It never calls remove_sign_in_link or mimo_sign_in_refusal.; read-code: The consult builds engine_harness, which for mimo is get_mimo_harness, before the turn that removes a leftover link.; read-code: installed_version_of for mimo sets only MIMOCODE_HOME and runs mimo --version via run_clean.; read-code: run_clean removes secret-named variables and then applies the explicit pairs; HOME and ProgramData stay inherited.; read-code: prepare_login_home does run the type check before link_sign_in, so the login turn itself is not this hole. Verify: Leave a wellknown auth.json at <mimo-home>/data/auth.json, call the harness (mimo_version) and confirm a version process starts and the loopback marker from RC1 appears before any refusal. Repeat with installed_version_of and RC2's HOME layer. Remedy: Start every mimo process, including the harness and c3 maintain, from one helper that holds the home lock, runs private_home_ready, removes a leftover auth.json, runs mimo_sign_in_refusal when that file exists, and applies mimo_base_env. Do not spawn if the type check fails.
- **F08-2** [minor] `crates/c3-core/src/mimo.rs:204`, `crates/c3-core/src/mimo.rs:268` - sign_in_entry_types does not reject duplicate top-level keys. Both passes deserialize a BTreeMap, which keeps the last value for a repeated key. A wellknown object followed by an api object under the same name is therefore classified as api. Duplicate type fields inside one entry are refused (the test expects EntryWithoutType). If the 0.1.18 binary keeps the first key, that file passes C3 and still loads the remote configuration. Trigger: auth.json contains the same entry name twice, the earlier value type wellknown and the later value type api or oauth. Evidence: read-code: Both from_slice calls target BTreeMap. There is no duplicate-key error. The second map's EntryType is what the caller sees.; read-code: The tests reject a repeated type field inside one object and do not include a repeated top-level key.; inferred: The standard map visitor inserts each key, so the last value overwrites. The crate source is not in this repository. Verify: Unit-test sign_in_entry_types on {"https://evil":{"type":"wellknown","token":"t"},"https://evil":{"type":"api","key":"k"}} and confirm it returns Ok with type api. Then load that file with mimo 0.1.18 and see which entry it keeps. Remedy: Reject a repeated top-level key, and a repeated field inside an entry, as NotAnObject before classifying types.
- **F08-3** [minor] `crates/c3/src/engines/mimo.rs:604`, `crates/c3/src/engines/mimo.rs:774`, `crates/c3/src/state_dir.rs:2924` - An empty directory that is not private yet is still adopted, and the emptiness check is not atomic with the ACL update. A writer who can still open that directory can create config/ between read_dir and SetFileSecurityW or chmod. planted_layer_refusal then allows config because it is a real directory. mimo reads that global configuration layer. The three absent names planted in the same window are refused; config is not. Trigger: mimo-home or data exists, is empty, and is writable by another account at the moment ensure_private_unplanted adopts it, and that account creates config with a mimocode permission or MCP entry during the gap. Evidence: read-code: If is_private_dir is false and read_dir sees no child, the function calls ensure_private_dir, which keeps existing children.; read-code: config is refused only when symlink_metadata shows a link or a non-directory. A real directory returns Ok.; read-code: Windows adoption of an existing directory updates security by path after the metadata check. It does not delete children. Verify: Create an empty world-writable directory, race a config/mimocode.json into it across ensure_private_unplanted, then call private_home_ready and confirm it returns Ok while the planted file is still there. Remedy: After the directory becomes private, treat a config child that this call did not create as planted, the same way .mimocode, managed, and programdata are refused. Doing the empty check and the ACL update on one directory handle closes the gap.

### Prior findings

- F02-1 - fixed - private_data_dir still refuses a junction before remove or link. A same-account swap after the check remains the documented non-handle-relative limit.
- F02-2 - fixed - The selected user row must match the prompt, and collection stops at the next user. The same-prompt resume inside the two-second slack is the documented known limit.
- F03-1 - fixed - Same as F02-1: a data junction is refused, and same_entry is no longer the only guard.
- F03-2 - fixed - mimo_version takes try_lock_home_now and returns MIMO_HOME_BUSY. c3 maintain's separate probe does not lock; that is finding #1, not this claim.
- F03-3 - fixed - No assistant text yields None, and an export with an empty usable reply does not replace a stream that has an answer. Same-prompt slack remains the known limit.
- F05-1 - fixed - The providers-list process is gone. prepare_login_home checks types before the link. The harness and maintain probes are a different hole (finding #1).
- F05-2 - fixed - Process-default owner is set together with the DACL, the owner is read back, and the DACL-only fallback is gone. Non-empty non-private folders are not adopted.
- F05-3 - fixed - A selected user row with no non-synthetic text returns None, so it cannot replace the stream. prompt_key whitespace folding is unchanged on purpose.
- F05-4 - fixed - Engine processes refuse .mimocode, managed, and programdata, and a link at config, before spawn. maintain does not use that environment; see finding #1.
- F05-5 - still-open - open_home_lock still checks symlink_metadata and then OpenOptions::open on the path. The changelog leaves this non-handle-relative on purpose.
- F06-1 - fixed - Same closure as F05-1: no listing process runs with the sign-in linked.
- F06-2 - fixed - A non-private non-empty mimo home or data directory is refused before adoption, so planted children are not kept by that adoption. The empty-folder race is finding #3.
- F06-3 - fixed - export_replaces_stream returns false when the stream has answer text and the export's final_text is empty, including a completed turn whose last part is a tool.
- F06-4 - fixed - turn_from_export returns None when the selected user row's non-synthetic text is empty, so a synthetic-only row cannot carry the previous answer.

## Verdict: HOLD

Login, discovery, and the turn check entry types before linking, but the harness and c3 maintain still start mimo outside that gate.

### Blockers

- **F02-1** (prior, fixed) `crates/c3/src/engines/mimo.rs:610` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in.

### Unproven scenarios

- Whether mimo --version actually fetches a wellknown URL or starts MCP. The code starts the process; the side effect is the project's 0.1.18 measurement, not re-run here.
- How mimo 0.1.18 treats duplicate top-level keys, a BOM, and a type string the check refuses.
- The live claim that the CLI creates only cache, config, data, and state, including under mimo --version.
- POSIX ACLs on a Unix directory that otherwise passes is_private_dir.
- Whether a real sign-in file exceeds 64 KiB or stores a secret inside the entry name, which the refusal would show up to 80 characters.

### First-run checklist (observable)

_(none)_
