# Handoff 04 - Grok (grok): delta-review

Date: 2026-12-08 20:24 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 30 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 64ef6635-bc86-4aa0-86f8-a6c18ffaa0ac.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-1cbb88caf7504fd6a53d8723edb4b49f.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a25704-e93a-7470-a165-34beb8ee27c1` (source: events).
Brief: `.collab/release-0.2.16-guards/handoffs/03-claude-delta-review.md` (sha256 9d21cd881c15). Reviewed: 69759aa, base 69759aa844de323dcd06d0f537e5701e334c23a4, tree sha256 dbd45880b19f, 0 changed files.
WARNING: working tree changed during the review (fingerprint before/after differ).
Bridge outcome: usable reply. Wall time: 1609.2 s. Tokens: in 245319 (cached 2347520), out 40773, reasoning 33613.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Warnings: the working tree changed during the run (1 file: crates/c3/src/panel/plan.rs) - grok ran write-disabled, the change is not the reviewer's.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - F02-1, F02-2, F02-4 and F02-7 are closed for their old triggers, but a child can still rewrite findings.json through c3 telemetry --backfill-ratings, which the release invariant says no command may do. Findings: 0 blocker, 1 major, 2 minor, 0 note (F04-1..F04-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/04-grok-delta-review.reply.json`.
Raw event stream: `handoffs/04-grok-delta-review.events.jsonl`.
Verbatim reply follows.

---

**Q1.** F02-1, F02-2, F02-4 and F02-7 are closed for the triggers from the last review.

F02-1. `refuse_in_child` (`run_refusal`) covers `c3 findings` except `--list`/`--stats`, every `c3 snapshot`, `c3 update --apply`, `c3 init`, and `c3 index build`/`rebuild`/`embed`. `--list` plus a status move fails validation (`actions != 1`) before a write. Reviewer and worker are refused. A throwaway cwd is refused as well: `run_refusal` still applies the worktree test when the role is `maintenance`.

F02-2. `child_or_reviewer_worktree` (any role, or a throwaway cwd with the mark unset) replaces `in_c3_child` for `branches --set/--clear/--close/--default/--record-unknown`, `doctor --fix`, the six hook entries, `repo_models::hook_line`, `ci_check::hook_line`, four `state_dir` sites, and `maintain::hook_line`. `c3 mcp` keeps `in_c3_child` and adds `throwaway_worktree_of` in `child_context_from`.

F02-4. `is_throwaway_worktree` requires `is_throwaway_name` after ASCII lowercasing (prefix plus 32 hex digits) and a `.git` regular file. `c3-kimi-wt-notes` fails. `C3-KIMI-WT-` plus 32 hex matches.

F02-7. Priors refresh and the first-run notice run only when telemetry is on, the run is not a dry run, the flags are not `--status`/`--wait`/`--kick`/`--member`, and the helper is clear. That is the only call site of both.

Still missed: `c3 telemetry --backfill-ratings` rewrites `findings.json` and takes the task write lock (finding #1). `c3 budget set` writes a plan snapshot under the codex home (finding #2). A JSON hook that starts outside a throwaway worktree still prints, and runs `update::hook_line`, when the payload cwd is inside one (finding #3). `fetch`/`scout`/`pack`/`explain` were left out as instructed.

**Q2.** An ordinary session stays clear of the helper. It is true when `C3_CHILD` is on, or when the cwd or an ancestor is named exactly `c3-kimi-wt-` plus 32 hex and has a `.git` file. A mere prefix fails. A failed `canonicalize` leaves only the lexical walk, so the failure stays quiet. UNC and `\\?\` paths are judged by the last component.

The stricter test still accepts C3's own worktree. Creation uses the prefix plus `Uuid::simple()` and `git worktree add`. `kimi`, `vibe`, `zcode` and `mcode` gate launch on `is_throwaway_worktree` of that directory; lowercasing keeps the match. The `.git` file test is unchanged from `661944b`.

**Q3.** After the event cwd is entered, `maintain::hook_line` skips the pass only when the helper is true. An ordinary project name stays clear, so a real session still starts the pass. Claude Code never changes directory; its process cwd is the project. The early return can swallow the hook before that chdir when the process is already inside a throwaway directory and the payload names another folder (finding #3). A session whose process cwd is the project still starts the pass.

**Q4.** F02-3 as a documented limit is acceptable for 0.2.16. CHANGELOG Known limits, the README, `docs/hosts.md` and the `run_refusal` comment match the code: a shell can unset `C3_CHILD` or set `C3_CHILD_ROLE=maintenance`, and `run_refusal` then allows the run commands; leaving the worktree ends that rule. Role `maintenance` does not clear `child_or_reviewer_worktree`, so the hook, `doctor --fix` and `branches` stay hands off while the mark remains. The Known limits sentence is accurate.

F02-5 as wontfix is acceptable. Leftovers are swept after 24 hours. Purpose timeouts are 600 to 3600 seconds. `Drop` removes the live provider file.

F02-6 can ship deferred and stays open. `ensure_private_dir` still creates parents with `create_dir_all` and no link check (`state_dir.rs:2585`). The private directory itself is refused when it is a link, and the file is owner-only. That parent gap is absent from CHANGELOG Known limits.

## Requested checks

RC1. Directory: a repo whose `.collab/<task>/findings.json` has a rating with no `telemetry_sent`. Permission: workspace-write. Command: `C3_CHILD=1 C3_CHILD_ROLE=worker c3 telemetry --backfill-ratings --telemetry on`. Settles finding #1 if `telemetry_sent` is written. Budget: one command.

RC2. Directory: a normal checkout. Permission: workspace-write. Add a detached worktree named `c3-kimi-wt-` plus 32 hex, then from the main checkout run `c3 hook --host codex` with stdin JSON `cwd` set to that worktree and `C3_CHILD` unset. Settles finding #3 if stdout is not `{}` and contains the coordinate pointer. Budget: one command.


---

### Findings

- **F04-1** [major] `crates/c3/src/cli/telemetry.rs:245`, `crates/c3/src/telemetry/backfill.rs:216` - c3 telemetry --backfill-ratings takes the task write lock and rewrites findings.json (telemetry_sent) with no refuse_in_child or child_or_reviewer_worktree check, so a reviewer or worker child, or a process inside a throwaway reviewer worktree, still writes project state. Trigger: C3_CHILD=1 and C3_CHILD_ROLE=worker (or a cwd inside c3-kimi-wt- plus 32 hex with the mark unset), telemetry left on, a task rating with no telemetry_sent, then c3 telemetry --backfill-ratings. Evidence: read-code: run_telemetry calls telemetry::backfill::run for --backfill-ratings with no child or worktree check.; read-code: When a mark has no telemetry_sent and this is not a dry run, the tool takes the task write lock, spools the rating, sets telemetry_sent, and write_text_atomic's findings.json.; read-code: refuse_in_child is only run_refusal, and the backfill path never calls it. Verify: With C3_CHILD=1 and C3_CHILD_ROLE=worker, run c3 telemetry --backfill-ratings --telemetry on in a repo that has an unsent rating and confirm telemetry_sent is written. Remedy: Call refuse_in_child at the start of the writing telemetry forms (backfill, flush, forget) before any lock or write.
- **F04-2** [minor] `crates/c3/src/cli/budget.rs:43`, `crates/c3/src/budget/mod.rs:2025` - c3 budget set writes a plan snapshot under the codex home with no child or worktree check, so a reviewer or worker child can change the windows later consults read. Trigger: C3_CHILD=1 and C3_CHILD_ROLE=worker, then c3 budget set <plan> --used 10% --resets 2026-12-31. Evidence: read-code: run dispatches BudgetAction::Set to run_set, which calls write_snapshot with no guard.; read-code: write_snapshot create_dir_all's the snapshot directory and writes the JSON file under the codex home. Verify: With C3_CHILD=1, run c3 budget set on a scratch CODEX_HOME and confirm a new snapshot file appears. Remedy: Call refuse_in_child at the start of c3 budget set.
- **F04-3** [minor] `crates/c3/src/hook/mod.rs:589`, `crates/c3/src/hook/mod.rs:551`, `crates/c3/src/hook/mod.rs:736`, `crates/c3/src/update/mod.rs:398` - JSON, grok, vibe, qwen and mcode hooks decide to print nothing from the process cwd before set_current_dir of the event cwd. A process started outside a throwaway worktree, with the payload cwd inside one and C3_CHILD unset, still prints the coordinator lines and runs update::hook_line, which writes the update cache under the codex home. After the chdir, maintain, repo_models, branches and ci_check see the helper and stay quiet. The new test starts c3 hook already inside the worktree, so it never takes this path. Trigger: Process cwd is the main checkout, stdin JSON cwd is c3-kimi-wt- plus 32 hex, C3_CHILD unset, then c3 hook --host codex (or qwen-code, mcode, grok, vibe, zcode, antigravity, kimi-code). Evidence: read-code: run_json_hook returns on child_or_reviewer_worktree before read_hook_object; message_around_pointer set_current_dir's the event cwd only after that, then collect_lines.; read-code: run_qwen and run_mcode check the helper, then hook_stdin_object changes directory, then collect_lines.; read-code: collect_lines calls update::hook_line, which can write_cache, before maintain::hook_line. update::hook_line has no helper check. Verify: From a normal checkout, run c3 hook --host codex with C3_CHILD unset and stdin JSON whose cwd is a throwaway worktree; confirm stdout is not {} and contains the coordinate pointer. Remedy: Enter the event cwd first, then apply child_or_reviewer_worktree once, and add the same check at the start of update::hook_line.

### Prior findings

- F02-1 - fixed - findings (except --list/--stats), snapshot, update --apply, init, and index build/rebuild/embed call refuse_in_child before writing. List plus a status move errors in validation before a write.
- F02-2 - fixed - child_or_reviewer_worktree covers branches, doctor --fix, the hook entries, repo_models, ci_check, state_dir, and maintain::hook_line for every role and for a throwaway cwd with the mark unset. Payload-cwd ordering is a separate residual (finding #3).
- F02-3 - still-open - The mark is still an environment variable. run_refusal still exempts role maintenance. Documented in CHANGELOG Known limits, README, docs/hosts.md, and the run_refusal comment. child_or_reviewer_worktree does not exempt that role.
- F02-4 - fixed - is_throwaway_worktree now uses is_throwaway_name after ASCII lowercasing and requires a .git regular file, so a prefix-only name fails and an upper-case 32-hex name matches.
- F02-6 - still-open - ensure_private_dir still create_dir_all's parents with no link check. The private directory itself is refused when it is a link, and the file is owner-only. Not listed in CHANGELOG Known limits.
- F02-7 - fixed - orchestrate::run starts the priors refresh and the first-run notice only for a real run outside a child or throwaway worktree. --status/--wait/--kick/--member are excluded.

## Verdict: HOLD

F02-1, F02-2, F02-4 and F02-7 are closed for their old triggers, but a child can still rewrite findings.json through c3 telemetry --backfill-ratings, which the release invariant says no command may do.

### Blockers

_(none)_

### Unproven scenarios

- The reported gate (1897 passed, 0 failed, 1 ignored) was not re-run; the shell is disabled in this consultation.
- Live host process cwd versus the SessionStart payload cwd was not observed.
- detach::query was not read for writes on c3 consult --status beyond the priors gate.
- c3 index query and peers were not read for store writes past the dispatch comment.
- The F02-6 parent junction race was not executed.
- budget/, panel/, providers.rs, engines/vibe.rs (beyond the worktree launch check) and plugin/rules/AGENTS.md were left unread as the brief set them aside.

### First-run checklist (observable)

_(none)_
