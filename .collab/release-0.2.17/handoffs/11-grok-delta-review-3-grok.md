# Handoff 11 - Grok (grok): delta-review-3-grok

Date: 2026-12-09 10:04 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 85cca6cc-c157-43b2-97dc-7502e1be8697.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-2e8c47ec6e8f4acba931af5373da5a5a.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a25a01-becc-70c1-9504-d3099264e16b` (source: events).
Brief: `.collab/release-0.2.17/handoffs/10-claude-delta-review-3.md` (sha256 a850439dcc43). Reviewed: e49050b, base e49050bee5b5f27bf805b190ddfc9afa34b579f7, tree sha256 2200eb0ae51d, 0 changed files.
Bridge outcome: usable reply. Wall time: 663.5 s. Tokens: in 239921 (cached 2396544), out 48939, reasoning 42842.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Leftover sign-in removal and duplicate-key refusal close F08-1, F08-2, F09-1 and F09-2, but a folder that fails the new post-adoption listing is already private, so the next call accepts a planted config layer. Findings: 0 blocker, 1 major, 1 minor, 0 note (F11-1..F11-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/11-grok-delta-review-3-grok.reply.json`.
Raw event stream: `handoffs/11-grok-delta-review-3-grok.events.jsonl`.
Verbatim reply follows.

---

### Q1

Yes. F08-1, F09-1 and F09-2 are closed. `run_mimo_local` is private. Each launcher start is under the home lock and after `clear_leftover_sign_in`.

- `mimo_version` (`engines/mimo.rs:454`) serves the consult harness (`get_mimo_harness`), the endpoint probe, and `c3 maintain` (`installed_version_of` → `SystemEnv::mimo_version`).
- `discover_in` (`mimo models`) serves the provider listing and the login turn.
- The turn's `run_turn` in `run_detailed`, and `export` / `session list` through `run_local`, use that same hold.

`do_update` has no mimo arm, and mimo is not updatable. A reading child returns before the lock. A grep of `run_mimo_local`, `mimo_version` and the engine's `Command::new` found no other start. Test fixtures were not all opened.

### Q2

The refusal is visible and repairable on a turn (`capability`) and on the sign-in check (`missing`). Both include the path and the reason: a directory is left in place, or the OS error is quoted. The operator removes that entry. The harness and `c3 maintain` collapse the same error to "version unknown", so those two surfaces omit the reason. The next turn still prints it.

`remove_sign_in_link` uses `symlink_metadata` and then `remove_file`. A file symlink is removed as its own directory entry; the target stays. A real directory is left in place. A junction swapped onto `data` after `private_data_dir` is still followed. That remains the documented non-handle-relative limit (F02-1).

### Q3

The visitors are stricter than the old `BTreeMap`. A repeated entry name (the old map kept the last value) and a repeated field are `RepeatedName`. A repeated `type` was already refused, as `EntryWithoutType`. Credential values go through `IgnoredAny` and are absent from the returned vector. The vector holds entry names, field names and the type string. `shown_name` strips userinfo when `@` is in the authority before `/`, `?` or `#`. A name such as `https://user:SECRET/x@host` is shown in full (finding #2).

### Q4

Finding #1 blocks acceptance. `ensure_private_unplanted` calls `ensure_private_dir` before the new listing can fail. The folder is then private, and the next call skips the emptiness check. A `config` directory planted in that window is a real directory, which `planted_layer_refusal` allows, so mimo reads it as its global layer.

Left as recorded known limits: the same-prompt resume inside two seconds (`prompt_key` also folds whitespace and one wrapping quote pair; F05-3), non-handle-relative `data` and `c3-run.lock` (F02-1, F03-1, F05-5), other private folders still adopting a non-empty directory, another administrator, names measured on Windows only, and facts of mimo 0.1.18. The live measurements were not run.

## Requested checks

RC1. Working directory `crates/c3`. Permission: workspace-write. Budget: one unit test, under one minute. Create an empty directory, call `ensure_private_dir` so it is private, write `config/mimocode.json`, then call `ensure_private_unplanted`. Finding #1 is confirmed if that call returns `Ok` and the file is still there: that is the filesystem state a failed post-check leaves. Call `planted_layer_refusal` on the same directory and confirm it returns `Ok` as well.

---

### Findings

- **F11-1** [major] `crates/c3/src/engines/mimo.rs:618`, `crates/c3/src/engines/mimo.rs:632`, `crates/c3/src/engines/mimo.rs:634`, `crates/c3/src/engines/mimo.rs:810` - ensure_private_unplanted re-lists an empty not-yet-private folder only on the call that adopts it. ensure_private_dir has already made the folder private before nothing_planted_during_adoption can return an error, and every later call sees is_private_dir and skips the emptiness check. A config directory planted in that window is a real directory, which planted_layer_refusal allows, so mimo loads it as its global configuration. The unit test calls nothing_planted_during_adoption directly after a successful adoption and never calls ensure_private_unplanted again on a private folder that still holds the plant. Trigger: mimo-home or data exists, is empty, and is not private yet. Another writer creates config/mimocode.json between the emptiness check and the post-check. The first call returns the F08-3 error. The next consult, version probe or turn calls ensure_private_unplanted again while the file is still there. Evidence: read-code: The non-empty refusal runs only when is_private_dir is false. ensure_private_dir is called before nothing_planted_during_adoption, and the post-check runs only when adopting_open was set on this call.; read-code: planted_layer_refusal returns Ok when config exists, is not a link, and is a directory.; read-code: what_appears_during_an_adoption_is_refused plants config after a successful ensure_private_unplanted and asserts nothing_planted_during_adoption, not a second ensure_private_unplanted. The comment says the race is not reproduced.; read-code: ensure_private_dir's success is what is_private_dir later reports: owner-only mode or a user-owned protected DACL. Verify: RC1: after ensure_private_dir on an empty directory, write config/mimocode.json and call ensure_private_unplanted again. Ok with the file still present confirms the next call accepts the post-check failure state; planted_layer_refusal on that directory also returning Ok confirms the layer is allowed. Remedy: On post-check failure, revert the privacy change so is_private_dir is false (restore a mode or DACL the private check rejects). Later calls then hit the existing non-private non-empty refusal until the folder is empty. Leave the planted files in place. Supersedes: F08-3.
- **F11-2** [minor] `crates/c3/src/engines/mimo.rs:1122`, `crates/c3/src/engines/mimo.rs:1126` - shown_name drops a URL's userinfo only when @ occurs in the authority before the first /, ? or #. A slash, question mark or hash earlier in the userinfo makes the function show the original name, truncated to 80 characters, so a secret in that userinfo appears in the refusal, the providers row and the ledger. Type values go through shown_entry and are shown on purpose. Trigger: auth.json has an entry name such as https://user:SECRET/x@host, and the entry is wellknown or an unknown type, so mimo_sign_in_refusal formats the name. Evidence: read-code: The authority is split at the first /, ? or #. If that slice has no @, shown_entry is called on the original name.; read-code: Wellknown refusals and unknown-type refusals both print shown_name of the entry name. The unknown-type path also prints shown_entry of the type value. Verify: Call mimo_sign_in_refusal on a file whose only entry name is https://user:SECRET/x@host with type wellknown, and confirm the error contains SECRET. Remedy: Strip userinfo up to the last @ after the scheme, including when a delimiter appears first, and add that string beside the existing alice:SECRET-PW test.

### Prior findings

- F02-1 - still-open - private_data_dir checks data, then remove_file and the hard link use the path. Changelog known limit; not handle-relative.
- F02-2 - fixed - turn_from_export takes the last user in the window (rposition), stops at the next user, and returns None when that user text is empty (line 2412). The same-prompt slack remains the known limit.
- F03-1 - still-open - link_sign_in still checks data and then hard_link or symlink by path. same_entry does not stop a junction at data.
- F03-2 - fixed - mimo_version calls try_lock_home_now and starts nothing while a turn holds the home (line 450).
- F03-3 - fixed - No assistant text returns None (line 2470). export_replaces_stream returns false when the stream has final_text and the export does not (line 2484). The same-prompt slack remains the known limit.
- F05-1 - fixed - prepare_login_home calls mimo_sign_in_refusal before link_sign_in. discover_in and the turn spawn run after that.
- F05-2 - still-open - ProcessDefault now sets owner and DACL in one SetFileSecurityW and reads the owner back (state_dir.rs:2930-2950). The call still takes a path, and create_dir_all on the parent still runs first (line 2588).
- F05-3 - still-open - Empty user text now returns None. prompt_key still drops all whitespace and one wrapping quote pair (line 2352), and a completed export that has final_text still replaces a stream (line 2487).
- F05-4 - fixed - planted_layer_refusal rejects any existing entry at .mimocode, managed or programdata before a start (line 791).
- F05-5 - still-open - open_home_lock checks symlink_metadata, then OpenOptions::open uses the path (lines 1473-1486). Changelog known limit.
- F06-1 - fixed - mimo models runs only after prepare_login_home, which refuses a wellknown entry before the link exists.
- F06-2 - fixed - A not-yet-private non-empty mimo-home or data is refused before ensure_private_dir (line 622). An already-private folder is the documented branch-build limit.
- F06-3 - fixed - export_replaces_stream returns false when the stream final_text is non-empty and the export final_text is empty (line 2484).
- F06-4 - fixed - A user row with no non-synthetic text returns None (line 2412), so it cannot replace the stream.
- F08-1 - fixed - Version, maintain, listing and turns go through the locked engine path after clear_leftover_sign_in.
- F08-2 - fixed - sign_in_entry_types refuses a repeated entry name or field via the map visitors (mimo.rs in c3-core, lines 223 and 274).
- F08-3 - still-open - The post-check runs once. The folder is already private when it fails, and the next call accepts it. Replaced by finding #1.
- F09-1 - fixed - installed_version_of calls Env::mimo_version; SystemEnv delegates to the engine. mimo is no longer started with run_clean.
- F09-2 - fixed - mimo_version calls clear_leftover_sign_in before run_mimo_local (line 454).
- F09-4 - fixed - The contract now shows truncated entry names and type values. A normal URL loses its userinfo. A non-RFC userinfo still shows; that is finding #2.

## Verdict: HOLD

Leftover sign-in removal and duplicate-key refusal close F08-1, F08-2, F09-1 and F09-2, but a folder that fails the new post-adoption listing is already private, so the next call accepts a planted config layer.

### Blockers

- **F02-1** (prior, still-open) `crates/c3/src/engines/mimo.rs:610` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in.

### Unproven scenarios

- The changelog's live mimo 0.1.18 measurements (a version probe reads no configuration layer; real exports have no user row without non-synthetic text) are not in the repository and were not run.
- The plant during SetFileSecurity or chmod was not executed. The next call was read from control flow only.
- remove_file on a Windows directory junction at auth.json was not executed.
- IgnoredAny's short-lived allocations were not traced inside serde_json.
- Unread beyond the cited functions: the unix half of state_dir::private, subprocess after the env is applied, maintain update arms other than the mimo version path, and the measurement scripts.

### First-run checklist (observable)

_(none)_
