# Handoff 01 - Grok (grok): reply

Date: 2026-12-30 10:37 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.122.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from roster; engine grok (/home/radxa/.local/bin/grok); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.122).
Preflight: ok: signed in (usable reply 51 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 12 of 42 for -Provider grok (engine, model applied).
Effort: high sent (requested max, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: b9142ea7-57cf-4e13-8396-4d4aa0083e10.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file /tmp/codex-consult-prompt-f5d64c9fed864e2aa4e54bb807f01a07.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2c640-7456-7bf0-b85b-faee13b9d816` (source: events).
Brief: `.collab/rev040-a1-workers/brief.md` (sha256 6eefcddf0c1d). Reviewed: 7a1bc7b, base 7a1bc7bd153256e4f8a8cee4c02c11b3e0bb26e8, tree sha256 cde345f98455, 0 changed files.
Bridge outcome: usable reply. Wall time: 1006.7 s. Tokens: in 202009 (cached 7009792), out 86268, reasoning 80526.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A check that hides a clean tracked file only after its assertion succeeds still reports done, and apply then drops that edit and removes the worktree. Findings: 0 blocker, 1 major, 0 minor, 0 note (F01-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-grok-reply.reply.json`.
Raw event stream: `handoffs/01-grok-reply.events.jsonl`.
Verbatim reply follows.

---

## 1
None. All three are closed for the triggers in findings.txt.

8. The snapshot is `UnseenState::read` after the pre-worker check. A path already marked `assume-unchanged` or `skip-worktree` stores existence, kind, content and mode. A later change under that flag is `unproven`, and the run is `check_failed`.

9. Unix keeps the full mode (`& 0o7777`) against the baseline's usual mode. 0755 changed to 0655 is reported as `mode 0655 on disk`. The old any-execute test is gone.

10. `write_own_record` and `write_own_record_in` refuse a `run.json` whose task, id, or nonempty generation is another run's, and the contained write checks again immediately before the rename. `--reconcile`, `--discard`, `--kick`, `--mark`, and finish survival leave that file in place. `retire_row_runtime` does not delete private storage while `captures_owed` is set.

## 2
The accept decision still misses a tracked path the check has just caused git to ignore.

`unproven` runs before the check command (`mod.rs` around the new line 6253). `same(None, None)` is true for a path that was not hidden and had the usual mode, so its bytes were never stored (`unseen.rs` line 45). `after_check` (line 211) then copies the post-check fingerprint into the baseline when the pre-check state matched. The refresh after the check rebuilds `files_changed` from git status (`mod.rs` around the new line 6709) and that list is what `update_trusted_run_verification` stores as `verified_files`.

Trigger: `--isolate --check 'grep -q hidden app.txt && git update-index --assume-unchanged app.txt'` on a clean tracked `app.txt`. The pre-worker grep fails, so the flag is not set and the snapshot has no fingerprint. The worker writes `hidden` into `app.txt` and edits `other.txt`. The post-worker check matches, sets the flag, and passes. `app.txt` is absent from `verified_files`. The run is `done` and apply-eligible. `--apply` lands `other.txt` and `finish_applied_run` removes the worktree, so the `app.txt` edit is gone.

## 3
`after_check` is the new part. On v0.3.0 the in-memory baseline stayed the pre-worker snapshot, so a later check still reported a flag that appeared during the previous check. With `--max-self-fix 1` (the README example): the first post-worker check sets the flag and then fails; the retry now compares against the adopted fingerprint, can pass, and the same apply deletes the worktree. A single passing check that hides the file only after the assertion succeeds already dropped it on v0.3.0, because unproven was already taken before the command.

A hidden file over 64MB, unreadable, or a non-empty directory is always `unproven` even when unchanged. The changelog states that, so it is not a separate fault.

Not read as a whole: `apply_run`'s diff builder, `backup.rs`, `events.rs`, and the non-work crates. The checkout is the base tree; new line numbers are from the patch. Tests were not run.

## Requested checks
RC1. Working directory: repository root. Permission: workspace-write. Budget: one Unix `c3 work` integration run. Procedure: isolated run whose check is `grep -q hidden app.txt && git update-index --assume-unchanged app.txt`, worker writes `hidden` into a clean tracked `app.txt` and creates `other.txt`. Observation that settles finding #1: `run.json` status `done` and `files_changed` lacks `app.txt` (the hole). Status `check_failed` with `unproven` and `app.txt` named, or `app.txt` still in `verified_files`, would refute it. Repeat with `--max-self-fix 1` and a check that sets the flag and then fails once.

---

### Findings

- **F01-1** [major] `crates/c3/src/work/isolate/unseen.rs:45`, `crates/c3/src/work/isolate/unseen.rs:211`, `crates/c3/src/work/mod.rs:6253`, `crates/c3/src/work/mod.rs:6709`, `crates/c3/src/work/isolate.rs:1706`, `crates/c3/src/work/isolate.rs:5994` - A check that sets assume-unchanged or skip-worktree only after its assertion succeeds reports the run done and drops the worker's edit of that previously clean tracked file. unproven is sampled before the command, the path has no disk fingerprint yet, after_check adopts the post-check bytes as the baseline, and the post-check git-status refresh removes the path from verified_files. Apply then omits it and finish_applied_run removes the worktree. With --max-self-fix, a first check that hides the file and fails no longer fails the retry as unproven, which v0.3.0 still did because the baseline stayed the pre-worker snapshot. Trigger: c3 work --isolate --check 'grep -q hidden app.txt && git update-index --assume-unchanged app.txt' on clean tracked app.txt. The pre-worker grep fails before update-index. The worker writes hidden into app.txt and edits other.txt. The post-worker check passes and sets the flag. Optional: --max-self-fix 1 and the same check fails after setting the flag, then a retry passes. Evidence: read-code: same(None, None) is true. after_check copies left's fingerprint into the baseline when the pre-check entry matched, including a path that was absent before the check and hidden after it.; read-code: unproven() runs, then the check command, then note_unseen. The self-fix retry calls unproven on the updated baseline. passed stays true when that string is empty.; read-code: After the check, rec.files_changed is stored as verified_files. outcome done with a passing check sets apply_eligible. finish_applied_run removes the worktree.; read-code: compute_isolated_changed candidates are git status plus overlay keys. A file that was clean at start is not an overlay key, and assume-unchanged content is not in git status, so the post-check refresh drops it.; inferred: The old code also sampled unproven before the command and passed None for unseen into note_worktree_of_check, so the retry still compared with the original snapshot and would name a newly appeared flag. Verify: Run the trigger in RC1 and inspect run.json status, files_changed, and the ledger verified_files before apply. Remedy: Do not adopt a path that was unhidden in the pre-check snapshot and is hidden after the command. Recompute unproven after the command for those paths, using a content fingerprint taken before the command (the worker-end fingerprint already on the record is enough). Leave the baseline unchanged for that path so a retry still reports it.

### Prior findings

_(none)_

## Verdict: HOLD

A check that hides a clean tracked file only after its assertion succeeds still reports done, and apply then drops that edit and removes the worktree.

### Blockers

_(none)_

### Unproven scenarios

- The trigger was not executed.
- Apply's blob writer was not re-read; the loss follows from verified_files being the post-check git-status list and from assume-unchanged hiding the path from git diff either way.
- A file already present in overlay_hashes would stay a candidate after the flag is set; the loss is for a path that was clean when the worktree was made.

### First-run checklist (observable)

_(none)_
