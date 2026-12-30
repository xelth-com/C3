# Handoff 01 - Kimi (kimi): reply

Date: 2026-12-30 07:03 local. Author: Kimi (kimi) (model kimi-code/k3.1-pro, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/k3.1-pro [kimi] (provider from -Provider, model from -Model; engine kimi (/home/radxa/.local/bin/kimi); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (usable reply 45 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 8 of 42 for -Provider kimi (engine applied).
Effort: nothing sent (requested max, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: 2a3af0db-f30b-4ff4-9b1f-e00111ffca89.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file /tmp/codex-consult-prompt-82f36e2c2ab14088a075da8a7dfa564e.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/k3.1-pro` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-568760d2209f41429079ef9e9a3cec54` of HEAD d4aa15be28a8e982751ed623a2f4182236c16b9b (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `session_8e9e8433-9798-4009-82b8-30671e3ab8a1` (source: events).
Brief: `.collab/rev040-security/brief.md` (sha256 97eafd60a99b). Reviewed: d4aa15b, base d4aa15be28a8e982751ed623a2f4182236c16b9b, tree sha256 e8d1daa31360, 0 changed files.
Bridge outcome: usable reply. Wall time: 685.1 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: REJECT - The secret cleaner can follow a symlinked task or handoffs directory and overwrite files outside the repository, and several major secrecy and cleanup gaps remain. Findings: 1 blocker, 5 major, 1 minor, 0 note (F01-1..F01-7, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-kimi-reply.reply.json`.
Raw event stream: `handoffs/01-kimi-reply.events.jsonl`.
Verbatim reply follows.

---

## 1. Cleaning, replies, live runs, and links

Finding #1 is a blocker: `--scan-secrets --fix` follows intermediate symlinks and can replace an external file. Finding #2 is a check-then-act race: a run that becomes live after `has_live_run` can have its stream renamed underneath its writer, losing subsequent events; concurrent replacement can similarly overwrite newer reply data. I found no separate ledger-write defect.

## 2. Secret disclosure paths

Yes. Finding #3: an exact environment key split across plain lines or different JSON fields survives. Finding #4: pathnames bypass the redactor and staged-content gate, so a key in a filename can reach output and a commit. Findings #5 and #6: preflight inspects the live working tree rather than an isolated reviewer’s HEAD/`--rev` tree, and silently omits its large-file warning when no smaller file produced a hit.

## 3. `c3 finish` staging

For ordinary deletes, renames, and partly staged files, `git add -u` stages current tracked content, while `--staged-only` preserves the index and reports remaining tracked changes. I found no concrete non-concurrent omission in those paths. Finding #4 covers secret-bearing pathnames. Finding #7 is a lesser contract violation: default staging explicitly adds a newly created `.gitignore` without the caller naming it.

## 4. Visibility of uncommitted changes

The reviewer is informed: `isolation_prompt_line` names changed tracked paths, counts paths absent from HEAD, and states that the worktree contains committed HEAD; the handoff records the tree. The exception is the misleading preflight result in finding #5.

## Requested checks

- **RC1 — finding #1:** In a scratch repository, make `.collab/t/handoffs` a symlink to a scratch external directory containing a regular file with a known test key; run `c3 consult --scan-secrets --task t --fix` from the repository. Workspace-write; observe whether the external file is replaced/redacted. Budget: 2 minutes.
- **RC2 — finding #2:** With a paused fake reviewer holding a pending record inactive, start `--scan-secrets --fix`, activate the writer after its liveness check, then append a sentinel event. Workspace-write; observe whether the sentinel disappears from the named stream. Budget: 5 minutes.
- **RC3 — findings #5 and #6:** Commit a key-bearing file, remove or clean it only in the live tree, and run an isolated Claude `--dry-run`; separately scan with only an over-1-MiB key-bearing tracked file. Read-only except scratch setup; observe the missing warnings. Budget: 3 minutes.
- **RC4 — findings #3 and #4:** Add integration cases splitting a known 32-character key across two plain lines/different JSON fields and using it as an untracked filename; run the cleaner and `c3 finish`. Workspace-write; observe surviving key text and the committed pathname. Budget: 5 minutes.

---

### Findings

- **F01-1** [blocker] `crates/c3/src/consult/scrub.rs:143`, `crates/c3/src/consult/scrub.rs:161`, `crates/c3/src/pack/clean.rs:457`, `crates/c3/src/pack/clean.rs:409`, `crates/c3-core/src/run_fs.rs:309` - Secret fixing follows symlinks in intermediate path components and can overwrite regular files outside the task and repository. Trigger: A hostile checkout contains `.collab/t/handoffs` (or the task entry itself) as a symlink to an external directory with a regular file containing a secret-shaped string; the user runs `c3 consult --scan-secrets --task t --fix`. Evidence: read-code: Task discovery uses following `is_dir()` calls and then passes the unresolved path to `scan_handoffs`.; read-code: Directory traversal uses `std::fs::read_dir`; only the final entry is checked with `symlink_metadata`, after which `clean_file` reads and renames through the unresolved path.; read-code: Without an already-held ancestor, the safe wrappers fall back to ordinary filesystem open/rename operations; this scan establishes no held task root. Verify: Run RC1 and inspect both the external file’s contents and identity before and after the command. Remedy: Open the collaboration/task root with the repository’s contained-directory API, reject symlinked task and handoffs components, and perform enumeration, temporary-file creation, reading, and rename relative to held directory handles.
- **F01-2** [major] `crates/c3/src/consult/scrub.rs:172`, `crates/c3/src/consult/scrub.rs:212`, `crates/c3/src/pack/clean.rs:411`, `crates/c3/src/pack/clean.rs:433` - The live-run guard does not protect cleaning from a run starting or a file changing after the guard, so cleaning can lose live stream or reply updates. Trigger: A reviewer starts immediately after `has_live_run` returns false, or another process replaces/appends a handoff after `clean_file` reads it but before the temporary file is renamed onto it. Evidence: read-code: Liveness is inspected once without taking the task’s admission lock or holding protection through cleaning.; read-code: The file is read, reopened for permissions, and later replaced by name without comparing identity or modification state; an existing writer remains attached to the old inode. Verify: Run RC2 with synchronization around the liveness check and rename, then verify that every appended sentinel remains in the final stream. Remedy: Serialize fixing with task admission and recheck liveness under the same lock; refuse replacement when file identity/version changes, and never rename a stream that has an active writer.
- **F01-3** [major] `crates/c3/src/pack/clean.rs:16`, `crates/c3/src/pack/clean.rs:329` - An exact known key printed in fragments survives in run files unless the fragments happen to share one recognized JSON field and record type. Trigger: Split a 32-character roster/environment key into two 16-character pieces on separate plain lines, or place the pieces in `command` and `aggregated_output` fields; neither piece independently matches a secret rule. Evidence: read-code: The implementation explicitly excludes keys split across different fields, and `clean_joined` groups text by field name rather than across fields; plain cleaning retains line breaks between fragments.; read-code: The end-to-end split-key coverage uses fragments in the same `aggregated_output` field, so it does not cover these triggers. Verify: Run RC4 and search every task file for both original fragments after end-of-run cleaning and `--scan-secrets --fix`. Remedy: For installed exact keys, redact sufficiently long distinctive fragments as well as the whole value, or add safe cross-field/plain-line fragment handling; document any remaining fragmentation limit in the user-facing guarantee.
- **F01-4** [major] `crates/c3/src/finish/secret_gate.rs:72`, `crates/c3/src/finish/mod.rs:94`, `crates/c3/src/cli/finish.rs:144`, `crates/c3/src/cli/finish.rs:170` - Secret-shaped pathnames are neither redacted in finish output nor rejected by the commit gate, allowing an exact key to reach logs, JSON, and git history. Trigger: An untracked filename contains a known environment key and clean file contents; default finish lists it raw as left out, while `--include-untracked` or `--add` commits that pathname. Evidence: read-code: The gate scans added file content or blobs and key-container extensions, never the staged pathname itself.; read-code: Text and JSON output interpolate raw staged and left-out paths without calling the installed redactor. Verify: Run RC4 with a harmless test key in the filename and inspect stdout, `--json`, and `git show --name-only`. Remedy: Scan staged pathnames with the same secret rules and refuse secret-bearing names; redact path strings at every text/JSON presentation boundary while retaining raw paths internally for git operations.
- **F01-5** [major] `crates/c3/src/consult/orchestrate/mod.rs:1630`, `crates/c3/src/panel/run.rs:60`, `crates/c3/src/consult/scrub.rs:123`, `crates/c3/src/pack/clean.rs:575` - Preflight secret warnings inspect the live working tree even when the reviewer will read committed HEAD or another `--rev`, causing both missed warnings and false warnings. Trigger: A key-bearing file is committed, then its live working-tree copy is cleaned or deleted before a Claude/other isolated review; the throwaway worktree still contains the committed key but preflight sees no key. Evidence: read-code: Both callers pass the main repository root to `before_start`; isolation only controls the separate outbound-link check.; read-code: `key_files` lists the main index and reads each `root.join(rel)` working-tree file, with no revision or worktree input. Verify: Run RC3 and confirm that the isolated reviewer receives the committed key while no preflight key warning appears. Remedy: Scan the actual review tree after worktree checkout, or read blobs from the exact selected revision; retain live-tree scanning only for live-checkout reviewers.
- **F01-6** [major] `crates/c3/src/pack/clean.rs:532`, `crates/c3/src/pack/clean.rs:600` - A large tracked file skipped by preflight produces no warning unless a different small file already produced a key hit. Trigger: The only key-bearing tracked file is larger than 1 MiB; it is skipped, `large` becomes positive, `files` stays empty, and `warning()` returns `None`. Evidence: read-code: The large-file warning is conditioned on `!self.files.is_empty() && self.large > 0`, although large files are skipped independently. Verify: Run RC3’s large-file case and assert that the warning names the unchecked-file count even when `files` is empty. Remedy: Emit the large-file warning whenever `large > 0`; include unreadable-file failures in the same unchecked warning.
- **F01-7** [minor] `crates/c3/src/finish/mod.rs:442`, `CHANGELOG.md:51`, `README.md:978` - Default finish can commit an untracked `.gitignore` that the caller never named, contrary to the unconditional new staging contract. Trigger: Run default `c3 finish` in a repository with no `.gitignore`; state setup creates one and the tracked-staging branch appends it to the `--add` list automatically. Evidence: read-code: When `ensured.gitignore_added && !had_gitignore`, `.gitignore` is explicitly staged outside the caller’s `add` list.; read-code: The user-facing text says unnamed untracked files stay out and does not state this exception. Verify: In a scratch repository without `.gitignore`, make one tracked edit, run default finish, and inspect the commit’s paths. Remedy: Leave the generated `.gitignore` untracked unless named or `--include-untracked` is supplied, or explicitly document and report the tool-generated exception before committing.

### Prior findings

_(none)_

## Verdict: REJECT

The secret cleaner can follow a symlinked task or handoffs directory and overwrite files outside the repository, and several major secrecy and cleanup gaps remain.

### Blockers

- **F01-1** `crates/c3/src/consult/scrub.rs:143`, `crates/c3/src/consult/scrub.rs:161`, `crates/c3/src/pack/clean.rs:457`, `crates/c3/src/pack/clean.rs:409`, `crates/c3-core/src/run_fs.rs:309` - Secret fixing follows symlinks in intermediate path components and can overwrite regular files outside the task and repository. Verify: Run RC1 and inspect both the external file’s contents and identity before and after the command. Remedy: Open the collaboration/task root with the repository’s contained-directory API, reject symlinked task and handoffs components, and perform enumeration, temporary-file creation, reading, and rename relative to held directory handles.

### Unproven scenarios

- No build or runtime command was executed because this consultation prohibited shell commands; all triggers are derived from the cited code.
- Windows junction and reparse-point behavior was not exercised; finding #1 is established for the ordinary symlink path.
- Concurrent index mutation between the finish secret scan/list and `git commit` was not investigated.

### First-run checklist (observable)

_(none)_
