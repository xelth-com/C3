# Handoff 17 - Claude (claude): delta-review-5-alibaba-claude

Date: 2026-12-09 12:15 local. Author: Claude (claude) (model qwen4-max, effort high), claude-cli 2.1.340.
Reviewer: alibaba-claude :: qwen4-max [claude] (provider from roster, model from roster; engine claude (C:\users\dmytro\.local\bin\claude.exe), endpoint https://token-plan.ap-southeast-1.maas.aliyuncs.com/apps/anthropic (token from env ALIBABA_API_KEY); provider fingerprint 062ad8f461b5; harness claude-cli 2.1.340).
Preflight: ok: env ALIBABA_API_KEY set.
Effort: high sent (requested high, mapping claude-v1, by caps-v1: engine:claude, any model; not confirmed by the provider). Consultation id: e55f169c-05ac-43dd-af1c-a417fd17ac07.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `claude -p --output-format stream-json --verbose --restricted --strict-mcp-config --disable-slash-commands --tools Read,Grep,Glob --permission-mode dontAsk --model qwen4-max --effort high --json-schema "{"$schema":"http://json-schema.org/draft-07/schema#","title":"codex-consult reply v1","type":"object","additionalProperties":false,"required":["schema_version","verdict","verdict_reason","reply_markdown","findings","prior_findings","unproven","first_run_checklist"],"properties":{"schema_version":{"type":"string","enum":["1"]},"verdict":{"type":"string","enum":["ACCEPT","HOLD","REJECT","ADVISE"]},"verdict_reason":{"type":"string"},"reply_markdown":{"type":"string"},"findings":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["severity","locations","claim","trigger","evidence","verification","remedy","supersedes"],"properties":{"severity":{"type":"string","enum":["blocker","major","minor","note"]},"locations":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["path","line"],"properties":{"path":{"type":"string"},"line":{"type":["integer","null"]}}}},"claim":{"type":"string"},"trigger":{"type":"string"},"evidence":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["kind","reference","observation"],"properties":{"kind":{"type":"string","enum":["read-code","ran-command","inferred","assumed"]},"reference":{"type":"string"},"observation":{"type":"string"}}}},"verification":{"type":"string"},"remedy":{"type":"string"},"supersedes":{"type":"array","items":{"type":"string"}}}}},"prior_findings":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["id","status","note"],"properties":{"id":{"type":"string"},"status":{"type":"string","enum":["fixed","still-open","not-checked","unknown-id"]},"note":{"type":"string"}}}},"unproven":{"type":"array","items":{"type":"string"}},"first_run_checklist":{"type":"array","items":{"type":"string"}}}}" --session-id b8b0df06-b9cc-4a6d-b3ff-df649b65fba0` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-795ec9cb206e48b8aa3c19f46151df1c` of HEAD d8c088141db11bc6ee1f525951d6a341e5062015 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `b8b0df06-b9cc-4a6d-b3ff-df649b65fba0` (source: events).
Brief: `.collab/release-0.2.17/handoffs/15-claude-delta-review-5.md` (sha256 99b8523a4fa5). Reviewed: d8c0881, base d8c088141db11bc6ee1f525951d6a341e5062015, tree sha256 cc8c1cd4f40b, 0 changed files.
Bridge outcome: usable reply. Wall time: 241.3 s. Tokens: in 718183 (cached 644795), out 19006, reasoning 0.
Engine turns: 1 (claude -p, auth endpoint; model qwen4-max; init tools Glob, Grep, Read, StructuredOutput; permission denials 0).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The never-adopt rule closes F11-1 soundly (create-private-in-one-step or use-an-already-private folder, with the ownership argument holding on both platforms), created_or_private_by_now accepts only folders that already satisfy the same private invariant, and the remaining exposures (shared Codex home path, same-account races, administrators) are documented Known limits rather than release blockers. Findings: 0 blocker, 0 major, 0 minor, 1 note (F17-1, tracked in `findings.json`). Structured reply: `handoffs/17-claudecode-delta-review-5-alibaba-claude.reply.json`.
Raw event stream: `handoffs/17-claudecode-delta-review-5-alibaba-claude.events.jsonl`.
Verbatim reply follows.

---

## Verdict: ACCEPT

Read: the full patch (715 lines), `private_or_created`/`created_or_private_by_now` (mimo.rs:619-658), `create_private_dir`/`is_private_dir` and both `private` modules (state_dir.rs:2587-3096), `mimo_version` (445), `private_home_ready`/`planted_layer_refusal` (785-823), `remove_sign_in_link`/`clear_leftover_sign_in` (891-943), `prepare_login_home`/`mimo_sign_in_refusal` (1032-1124), `mimo_login_providers`/`mimo_login_sign_in` (1229-1348), `open_home_lock` (1479), `turn_from_export`/`export_replaces_stream`/`prompt_key` (2360-2496), `sign_in_entry_types` (c3-core/mimo.rs:196-303), maintain `installed_version_of` (engine.rs:107). Not read: the turn spawn body (`run_detailed`), `discover_in`, the consult orchestration, the full test suites beyond the patch's hunks.

### Q1 - Is F11-1 closed?
Yes, under the stated premise. `mimo_home` and `private_data_dir` are the only paths to the home/`data`, and both go through `private_or_created` (no `ensure_private_dir` caller remains in mimo.rs). A non-private folder - empty or not, any owner, a link, a file - is refused with nothing changed (`Ok(false)` branch); absence goes to `create_private_dir`, whose CREATE step is atomic-private: Unix `mkdir(0700)` (umask can only clear bits) then `chmod 0700`; Windows `CreateDirectoryW` with the user named as owner and a protected one-entry DACL, `ERROR_ALREADY_EXISTS` on anything present, then an `is_private_dir` read-back. C3 never relaxes-then-restricts an existing folder, so the F11-1 plant window is gone. The residual rule rests on "another account cannot give a folder to this user as owner": true on Unix (chown needs root/CAP_CHOWN) and Windows (setting another user's SID needs SeRestore/SeTakeOwnership, whose holders open anything anyway - the documented administrator limit). Under a Codex home only its user can write, another account cannot plant, swap or redirect any ancestor either. I found no remaining cross-account path; the shared-home case is F14-1 (Q3).

### Q2 - Is `created_or_private_by_now` sound?
Yes. It accepts the loser-of-the-race folder only when `is_private_dir` is true - the identical invariant the `Ok(true)` branch accepts, with no permission change performed. A folder private at that moment was made private by this account (or an administrator) before C3 touched it; nothing was adopted, so F11-1 is not reopened. Non-private arrivals, links and files are `Err(None)` → refusal. The test exercises the states sequentially, not a true two-process race (RC1).

### Q3 - F14-1 as a Known limit: acceptable?
Acceptable, not blocking. It needs a non-default shared/CI `CODEX_HOME` writable by another account; the default `~/.codex` is user-only. In that deployment another account can junction `<codex home>/c3` (unchecked) and later swap the path after the folder check, publishing the sign-in hard link into a readable place - real, but the same check-then-use family already documented for same-account swaps, with explicit guidance ("keep the Codex home writable by its user only") and a planned handle-relative fix. Consistent with the release's threat model.

### Q4 - Anything else blocking?
No. One note filed: `created_or_private_by_now` classifies the creation failure by substring-matching `PRIVATE_DIR_EXISTS` in the error text (finding #1) - fail-closed but fragile and misworded if an operator-controlled path contains that literal. Everything else in the diff (shown_name last-`@` strip, neutral `clear_leftover_sign_in` wording, doc/test updates) is correct and matches the CHANGELOG.

### Prior findings
21 of 22 fixed (verified in code, most before this diff: in-process sign-in refusal, locked version probe, maintain via the engine probe, duplicate-key refusal, export prompt/stop-at-next-user/final_text guards, planted-layer refusal). **F05-5 still-open** by design: `open_home_lock` remains check-then-open, documented as a Known limit pending handle-relative operations.

### Unproven
Cross-account ownership-assignment impossibility argued from platform semantics, not tested here; the concurrent-creation race not reproduced live; mimo 0.1.18 behaviors taken from the project's recorded measurements; the elevated owner assertion relies on the reported CI run; the full local gate on d8c0881 was still running per the brief.

## Requested checks
- **RC1** (Q2/F14-2): in a scratch dir, run two `c3 providers --engine mimo` processes simultaneously against one fresh `CODEX_HOME` (same account); expect both to succeed, the home private, and no "appeared while C3 was creating it" refusal. Working dir: scratch; workspace-write; ~1 min.
- **RC2** (Q1 premise): as a second non-admin account, attempt to create a folder owned by the first user's SID (Windows `SetFileSecurityW` OWNER; Unix `chown`) in a scratch directory; expect access-denied without restore privilege. Working dir: scratch; workspace-write; ~2 min.
- **RC3** (finding #1): `cargo test -p c3 --lib state_dir::private_tests::create_private_dir_creates_and_never_adopts` plus the two new mimo tests on a non-elevated Windows account; expect green outside the CI runner. Working dir: repo root; workspace-write (target/); ~3 min.

---

### Findings

- **F17-1** [note] `crates/c3/src/engines/mimo.rs:650`, `crates/c3/src/state_dir.rs:2598`, `crates/c3/src/state_dir.rs:2612` - created_or_private_by_now decides that something got to the name first by substring-matching the PRIVATE_DIR_EXISTS literal in create_private_dir's error String. The parent-creation error ('cannot create {parent}: {e}') embeds the operator-controlled parent path; a CODEX_HOME whose text contains that literal makes a parent-creation failure classify as AlreadyExists, so the refusal says 'appeared while C3 was creating it' although nothing appeared. Fail-closed (is_private_dir on the absent dir errs -> Err(None) -> refusal), but the coupling is fragile and the wording misattributes the cause. Trigger: CODEX_HOME (or any ancestor path) literally contains 'it exists already; refusing to use what C3 did not create' and the parent creation fails (e.g. <codex home>/c3 is a file). Evidence: read-code: Err(e) if e.contains(crate::state_dir::PRIVATE_DIR_EXISTS) => is_private_dir(dir) ... _ => Err(None); no typed distinction between AlreadyExists and other creation failures.; read-code: create_private_dir formats both the parent create_dir_all error (with the parent path in the text) and the AlreadyExists error (with the constant) into plain Strings. Verify: Unit: call created_or_private_by_now on a path whose parent is a file and whose parent's display contains the PRIVATE_DIR_EXISTS literal; observe the caller's 'appeared while C3 was creating it' refusal instead of the parent-creation error. Remedy: Return a typed error from create_private_dir (e.g. preserve io::ErrorKind::AlreadyExists or a small enum) and match on that in created_or_private_by_now instead of the message substring.

### Prior findings

- F02-1 - fixed - private_data_dir -> private_or_created refuses any link/non-private data before removal or linking (mimo.rs:772, 891-894); residual same-account check-then-use swap is the documented Known limit.
- F02-2 - fixed - turn_from_export requires the selected user row's non-synthetic text to equal the prompt and breaks at the next user message (mimo.rs:2420, 2435); same-prompt resume inside the 2s slack remains a documented Known limit.
- F03-1 - fixed - is_private_dir returns false for any reparse point at data (state_dir.rs:2642-2644), so link_sign_in/remove_sign_in_link refuse before touching it.
- F03-2 - fixed - mimo_version takes try_lock_home_now and starts nothing while a turn holds the home (mimo.rs:454-456, MIMO_HOME_BUSY).
- F03-3 - fixed - turn_from_export returns None without assistant text (mimo.rs:2478); export_replaces_stream never drops a stream answer for an export with empty final_text (2490-2495).
- F05-1 - fixed - mimo_wellknown_refusal is gone; mimo_sign_in_refusal reads entry types in-process before any link or process (mimo.rs:1037, 1058).
- F05-2 - fixed - mimo home/data are never adopted; ensure_private_dir (zcode-prov) sets owner+DACL in one call for ProcessDefault, refuses on failure and reads the owner back (state_dir.rs:2992-3014). Path-based SetFileSecurityW TOCTOU for zcode remains in the same-account/administrator documented family.
- F05-3 - fixed - Prompt comparison is mandatory even for empty text (mimo.rs:2420); prompt_key whitespace/quote normalization is the measured CLI form; same-prompt-in-slack documented.
- F05-4 - fixed - planted_layer_refusal refuses anything at .mimocode/managed/programdata and a non-real config on every private_home_ready (mimo.rs:794-823); C3 never creates those names.
- F05-5 - still-open - open_home_lock is still symlink_metadata-then-open by path (mimo.rs:1479-1495); explicitly a Known limit pending handle-relative operations.
- F06-1 - fixed - mimo_login_providers locks, checks the home, clears leftovers, then prepare_login_home runs the in-process type check before the listing link (mimo.rs:1243-1250); no process runs beside a wellknown sign-in.
- F06-2 - fixed - Never-adopt removes the mimo adoption surface; redirect-target layers are refused every start; a private home's content is the documented same-account limit (test a_private_folder_is_used_with_what_it_holds).
- F06-3 - fixed - export_replaces_stream returns false when the stream has an answer and the export's final_text is empty, completed or not (mimo.rs:2490-2494).
- F06-4 - fixed - A user row without non-synthetic text is rejected (said.trim().is_empty() -> None, mimo.rs:2420); F09-5 measurement recorded in the doc comment.
- F08-1 - fixed - mimo_version is the one isolated probe (lock, home checks, leftover removal, engine env, reading-child guard); maintain calls it via Env::mimo_version (maintain/engine.rs:107-113).
- F08-2 - fixed - sign_in_entry_types refuses repeated top-level names and repeated fields via BTreeSet checks (c3-core/src/mimo.rs:221-226, 266-271).
- F09-1 - fixed - installed_version_of routes mimo to env.mimo_version -> engines::mimo::mimo_version; no run_clean of the launcher (maintain/engine.rs:102-114, env.rs:135-136).
- F09-2 - fixed - mimo_version calls clear_leftover_sign_in before starting the process (mimo.rs:458); a leftover that cannot be removed starts nothing.
- F09-4 - fixed - Contract wording now states refusals show entry names and type values (truncated), never credential fields, URL names without userinfo; shown_name strips to the last @ (F11-2). Names/types are shown by design, no key/token materialised.
- F11-1 - fixed - This diff: private_or_created + create_private_dir never adopt; non-private folders refused empty or not, nothing changed; tests an_existing_folder_that_is_not_private_is_refused_empty_or_not and create_private_dir_creates_and_never_adopts.
- F11-2 - fixed - This diff: shown_name drops everything up to the LAST @ wherever /,?,# stand (mimo.rs:1130-1140 region); over-stripping a path @ accepted and tested.
- F12-1 - fixed - This diff: clear_leftover_sign_in words the refusal neutrally ('a sign-in entry at <path>'), inner cause names MIMOCODE_HOME (mimo.rs:925-933).
- F14-2 - fixed - This diff: created_or_private_by_now uses a folder private by now, refuses everything else; test a_folder_another_c3_process_just_created_is_used.

## Verdict: ACCEPT

The never-adopt rule closes F11-1 soundly (create-private-in-one-step or use-an-already-private folder, with the ownership argument holding on both platforms), created_or_private_by_now accepts only folders that already satisfy the same private invariant, and the remaining exposures (shared Codex home path, same-account races, administrators) are documented Known limits rather than release blockers.

### Blockers

- **F02-1** (prior, fixed) `crates/c3/src/engines/mimo.rs:610` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in.

### Unproven scenarios

- The premise that another account cannot make a folder owned by this user (Windows SeRestorePrivilege / Unix chown semantics) is argued from platform rules, not empirically tested in this consultation (RC2).
- The true two-process concurrent-creation race is not reproduced; the new test calls created_or_private_by_now sequentially on pre-made states (RC1).
- mimo 0.1.18 behaviors (wellknown merge in every process, export row shape, config-layer loading) are taken from the project's recorded measurements, not re-run here.
- The elevated CreateDirectoryW user-owner assertion relies on the reported CI run (1972 passed), not re-run in this worktree (RC3 covers non-elevated).
- The full local gate on d8c0881 was still running per the brief (23 of 41 steps); its completion was not observed.
- The turn spawn body (run_detailed), discover_in and consult orchestration were not re-read; their ordering is taken from the cited functions and earlier rounds.

### First-run checklist (observable)

_(none)_
