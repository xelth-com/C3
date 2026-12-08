# Handoff 02 - Grok (grok): diff-review

Date: 2026-12-08 17:17 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.100.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.100).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 30 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 3d6c0ad1-c092-4a9e-935f-22665ef401c1.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-ed17806ba95d4ba7bb31945666a74c18.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2566b-eed3-7ac2-8199-4e1e6025b690` (source: events).
Brief: `.collab/release-0.2.16-guards/handoffs/01-claude-diff-review.md` (sha256 6b7d4a5dda6e). Reviewed: 661944b, base 661944b0044dd630e4ef73e62c2dccda5146fdf9, tree sha256 717d8f4c215d, 0 changed files.
Bridge outcome: usable reply. Wall time: 413.9 s. Tokens: in 157277 (cached 2993792), out 51139, reasoning 42149.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Consult, work, finish, and MCP are guarded, but a child can still write findings or snapshots, and a throwaway worktree with the mark dropped can still start maintenance. Findings: 0 blocker, 3 major, 2 minor, 2 note (F02-1..F02-7, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-grok-diff-review.reply.json`.
Raw event stream: `handoffs/02-grok-diff-review.events.jsonl`.
Verbatim reply follows.

---

## Q1

Guarded starts call `run_refusal`. Consult panel, detach, kick, wait, and `--mode resume` refuse because `reads_only` (`cli/consult.rs:367`) is only `--status` or `--dry-run` without `--wait`, `--prune`, `--kick`, `--member`, `--detach`, `--detach-id`, or a panel spec. `--explain` prints a skill. Work allows `--status` without `--wait` (`cli/work.rs:98`); `--kick` is then ignored (`work/mod.rs:1232`). Maintain `--run`, `--smoke`, and `--models` refuse unless `--dry-run`. MCP with the mark or a throwaway cwd lists ten read-only tools, rejects `c3_status` wait, and sets `no_network` on `c3_providers`.

Still open: finding #1 (`findings --id/--rate`, `snapshot` when `.c3` exists, `update --apply`, `init`, `index` build) and finding #2 (`branches`, `doctor --fix`, `hook` spawning maintenance). `consult --status` also starts a priors fetch when telemetry is on (`orchestrate/mod.rs:1281`, finding #7).

## Q2

Clearing `C3_CHILD`, or setting `0`, `false`, `off`, `no`, or `C3_CHILD_ROLE=maintenance`, lets `run_refusal` allow guarded commands (`engines/mod.rs:166`) unless cwd is still inside a matching worktree. A `c3 work` worker and a codex `workspace-write` reviewer run in the real checkout, so the guard stops nothing (finding #3). Inside the worktree the path check still refuses those commands, including `maintenance`. It does not parse `.git`. The `gitdir:` line names the main git dir; changing to that worktree leaves the check.

## Q3

False positive, finding #4: `is_throwaway_worktree` (`engines/kimi.rs:100`) is a `c3-kimi-wt-` prefix plus a `.git` file, not 32 hex and not under temp. `c3-kimi-wt-notes`, or any file named `.git`, matches. False negative: the compare is case-sensitive, so `C3-KIMI-WT-…` on Windows misses; a renamed directory misses; a symlink counts only when `canonicalize` succeeds (`engines/mod.rs:143`). `\\?\` and junction cwd were not executed.

## Q4

The new file and directory get `0600`/`0700` or a protected owner-only DACL in the creating call (`state_dir.rs:2641`, `2847`). Umask can only clear bits. An owned directory is tightened before the key is written. The handle uses `bInheritHandle` 0 and is closed before spawn. The parent is `create_dir_all` with no link check (`state_dir.rs:2584`), so a junction can place the folder elsewhere (finding #6); the DACL should still deny other accounts a read, and that parent can replace the directory before Z Code opens it. The 24h sweep can delete a file a live turn still polls (finding #5). A key and no home refuses (`engines/zcode.rs:241`).

## Q5

None of the four is a host hint. `ZCODE_CREDENTIAL_SECRET` and `ZCODE_CREDENTIAL_SECRET_FILE` are the credential-store secret, so every child inherits account credential material. `ZCODE_DATA_BASE_DIR` can point at that store. `ZCODE_AGENT_CA_CERT` has no session id. Order with `GROK_AGENT` removed is still `C3_HOST`, Z Code (`ZCODE_SESSION_ID` or `ZCODE_PROJECT_DIR`), `GROK_SESSION_ID`, Vibe, mcode, then Claude Code and the older hosts (`host.rs:348`). Grok plus a Z Code marker is still `zcode` unless `C3_HOST=grok`; doctor warns when several markers are set. I cannot assert a missing current session name; the CLIs were not re-read.

## Q6

Tests do not run `findings`, `snapshot`, `update --apply`, `branches --set`, `doctor --fix`, or `hook` in a worktree with the mark cleared. They show `maintenance` is accepted (`child_guard.rs:236`), and they do not show a worker failing to set it. No non-hex prefix, case change, symlink, `\\?\`, loose ACL, parent junction, or 24h live file. Telemetry is forced off, so the priors write on `--status` is untested. MCP's ten-tool filter is unit-tested in `mcp/mod.rs` only.

Unread: the other files in the 80-path patch and `zcode.cjs`. No `git diff` was run. Cited sources are HEAD.

## Requested checks

RC1. With `C3_CHILD=1` and `C3_CHILD_ROLE=worker`, run `c3 findings --task t --id F01-1 --status rejected --note x` and `c3 snapshot` in a repo that already has `.c3/`. cwd: that repo. Permission: workspace-write. A findings or snapshot write confirms finding #1. Budget: 2 minutes.

RC2. Unset `C3_CHILD` in a `c3-kimi-wt-` plus 32 hex worktree; run `c3 branches --set other --state work --note n` and `c3 hook` with maintenance due. cwd: the worktree. Permission: workspace-write. A branch-description change, a model-pin write, or a `maintain --run` process confirms finding #2. Budget: 3 minutes.

RC3. From the main worktree named by that `.git` `gitdir:`, run `C3_CHILD=1 C3_CHILD_ROLE=maintenance c3 manifest --file ROADMAP.md --action replace_file --content x` where `.c3/ROADMAP.md` exists. cwd: main worktree. Permission: workspace-write. No refusal line confirms finding #3. Budget: 2 minutes.

RC4. Run `c3 consult --task t --prompt x` in linked worktrees named `c3-kimi-wt-notes` and `C3-KIMI-WT-` plus 32 hex. cwd: each. Permission: workspace-write. Refusal of the notes name, or no refusal of the upper-case name, confirms finding #4. Budget: 2 minutes.

---

### Findings

- **F02-1** [major] `crates/c3/src/cli/findings.rs:65`, `crates/c3/src/cli/snapshot.rs:52`, `crates/c3/src/state_dir.rs:401`, `crates/c3/src/cli/update.rs:25`, `crates/c3/src/cli/init.rs:33`, `crates/c3/src/cli/index.rs:207` - c3 findings --id/--status and --rate, c3 snapshot when .c3 already exists, c3 update --apply, c3 init, and c3 index build/rebuild never call run_refusal, so a reviewer or worker child with C3_CHILD set can still write project state or start an install. Trigger: C3_CHILD=1 and C3_CHILD_ROLE=worker (or reviewer), in a repo that already has .c3/ for snapshot, then c3 findings --id/--status or --rate, c3 snapshot, c3 update --apply, c3 init, or c3 index build. Evidence: read-code: run() calls findings_tool::run with no child check; findings_tool writes the findings file and ratings.; read-code: ensure() in a child returns the existing .c3 directory and only errors when that folder is missing, so snapshot can write into it.; read-code: run_apply is dispatched with no refuse_in_child; it cargo-installs and can fast-forward C3_SOURCE_CHECKOUT.; read-code: init::run is called with no child guard.; read-code: Build and Rebuild call build() with no child guard. Verify: With C3_CHILD=1 and an existing .c3/, run c3 findings --task t --id F01-1 --status rejected --note x and c3 snapshot; confirm the findings file and a new snapshot appear. Remedy: Call run_refusal at the start of findings mutations, snapshot, update --apply, init, and index build/rebuild, leaving the read-only forms (--list, --stats, update without --apply, index query/stats) alone.
- **F02-2** [major] `crates/c3/src/setup/branches.rs:1394`, `crates/c3/src/setup/branches.rs:1632`, `crates/c3/src/cli/doctor.rs:121`, `crates/c3/src/hook/mod.rs:283`, `crates/c3/src/maintain/mod.rs:2077`, `crates/c3/src/setup/repo_models.rs:963` - branches --set/--clear/--close/--default, doctor --fix, and c3 hook test only in_c3_child(), so inside a throwaway reviewer worktree with C3_CHILD unset they still write git config or repo files, and the hook can spawn c3 maintain --run as role maintenance with cwd outside the worktree, which run_refusal then allows. Trigger: cwd inside a directory named c3-kimi-wt- plus 32 hex with a .git file, C3_CHILD unset, then c3 branches --set, c3 doctor --fix, or c3 hook while a maintenance pass is due. Evidence: read-code: refuse_in_child returns only when in_c3_child() is true; set_state, clear_state, record_unknown, and close_branch use that check.; read-code: Every host path returns early only when in_c3_child() is true; otherwise collect_lines runs repo_models::hook_line and maintain::hook_line.; read-code: spawn_detached_pass starts maintain --run with cwd equal to the codex-home state dir, and detached_environment sets C3_CHILD_ROLE=maintenance.; read-code: run_refusal allows role maintenance when cwd is not a throwaway worktree.; inferred: A linked worktree shares the main repository config, so branches --set from the worktree writes that config. Verify: In a throwaway worktree with C3_CHILD unset, run c3 branches --set and c3 hook with a due pass; confirm branch.<name>.description changes or a maintain --run child appears. Remedy: Replace these in_c3_child() checks with run_refusal(), and do not spawn the detached maintenance pass when run_refusal() is set.
- **F02-3** [major] `crates/c3/src/engines/mod.rs:166`, `crates/c3/src/engines/kimi.rs:100` - A child with a shell defeats the environment guard by unsetting C3_CHILD or setting C3_CHILD_ROLE=maintenance. The worktree check does not apply to c3 work or to a codex workspace-write reviewer, because they run in the real checkout, and inside a throwaway worktree it ends as soon as the process cds to the main worktree named by the .git gitdir line. Trigger: From a c3 work worker or a workspace-write codex shell, run C3_CHILD_ROLE=maintenance c3 consult or c3 manifest. From a throwaway worktree, read .git, cd to the main worktree, and run the same. Evidence: read-code: Role maintenance with C3_CHILD set returns None from run_refusal_from unless throwaway_worktree_of(cwd) matches. Values 0, false, off, and no clear the mark.; read-code: is_throwaway_worktree checks only the directory name and that .git is a file. It does not read gitdir or treat the main checkout as inside the guard.; read-code: kimi always, --rev, and some claude purposes get a throwaway worktree; a normal codex workspace-write turn and c3 work do not. Verify: RC3: from the main worktree, C3_CHILD=1 C3_CHILD_ROLE=maintenance c3 manifest --file ROADMAP.md --action replace_file --content x must be refused and is not today. Remedy: Do not honor C3_CHILD_ROLE=maintenance unless the process was spawned by C3 with a check the shell cannot rewrite (for example a nonce file created outside the child sandbox). Treat the main worktree resolved from the throwaway .git gitdir as inside the same refusal.
- **F02-4** [minor] `crates/c3/src/engines/kimi.rs:103` - The worktree guard false-positives on any directory whose name starts with c3-kimi-wt- and whose .git entry is a file, and false-negatives on a case difference, because the prefix compare is case-sensitive and is not the 32-hex is_throwaway_name rule. Trigger: A linked worktree named c3-kimi-wt-notes, or the same C3 worktree renamed to C3-KIMI-WT- plus 32 hex on Windows, then any guarded c3 command. Evidence: read-code: Match is starts_with(THROWAWAY_WORKTREE_PREFIX) and symlink_metadata(.git).is_file(). No temp-directory test and no hex-length test.; read-code: is_throwaway_name requires the prefix plus exactly 32 lower-case hex digits, and the run guard does not call it.; read-code: The integration worktree is created under a scratch folder, not the temp root, and the test expects a refusal, confirming the guard is not limited to temp. Verify: RC4: c3 consult in c3-kimi-wt-notes must not refuse, and the upper-case name must refuse. Today the notes name refuses and the upper-case name does not. Remedy: Use is_throwaway_name with an ASCII case-insensitive prefix, and require the .git entry to be a regular gitdir file. Keep the ancestor walk and canonicalize.
- **F02-5** [minor] `crates/c3/src/engines/zcode.rs:200` - sweep_provider_leftovers deletes c3-zcode-prov-*.json older than 24 hours in the temp directory and the private folder, including a provider file a turn that is still running still expects Z Code to poll. Trigger: One zcode turn holds its provider file for more than 24 hours (or the clock jumps forward), and another process starts a zcode turn, which sweeps once. Evidence: read-code: PROVIDER_LEFTOVER_AGE is 24 hours. Files whose mtime is older are remove_file'd. The sweep runs at the start of every process's first TempZcodeProviderConfig::create, over temp and the private dir. Nothing skips a file another live turn still has. Verify: Set a c3-zcode-prov-*.json mtime to 25 hours ago, keep it open, and start another zcode provider create in a second process. The file is removed. Remedy: Skip files newer than the oldest live turn, or record the owning pid beside the file and delete only when that pid is dead. A turn longer than the age should touch the file or be excluded by an open-handle check.
- **F02-6** [note] `crates/c3/src/state_dir.rs:2584` - ensure_private_dir creates parent directories with create_dir_all and never rejects a symlink or junction in those parents, so zcode-prov can be created outside the codex home. The new directory and file still get an owner-only DACL or mode, which should stop another account reading the key; the owner of the redirected parent can replace the directory before Z Code opens the path. Trigger: CODEX_HOME/c3 is a junction or symlink to a directory another account can rename, then a zcode turn writes the provider file. Evidence: read-code: The parent is create_dir_all. Only the final directory is passed to private::make_dir, which rejects a link at that final path.; read-code: CreateFileW passes a protected owner-only DACL and bInheritHandle 0, so the file itself is not left inheritable and is not created world-readable.; assumed: Not executed. Intermediate reparse points are assumed to be followed, which is the usual CreateDirectoryW behavior. Verify: Point CODEX_HOME/c3 at a junction to a second account's writable directory, create a provider file, and check that the other account cannot read the file and can rename the private directory. Remedy: Open each path component without following links, the same way the worktree claim does, and refuse a reparse point anywhere under the codex home before creating zcode-prov.
- **F02-7** [note] `crates/c3/src/consult/orchestrate/mod.rs:1281` - c3 consult --status is allowed inside a child and still starts refresh_priors_in_background when telemetry is on, which is the default, writing the user priors cache under the codex home. Trigger: C3_CHILD=1, CODEX_CONSULT_TELEMETRY unset or on, c3 consult --task t --status. Evidence: read-code: real is telemetry enabled and not dry_run. Status is not dry_run, so the background priors refresh starts before run_inner returns to detach::query.; read-code: The CLI child-guard fixture sets CODEX_CONSULT_TELEMETRY=off, so this write is not what that test observes. Verify: With telemetry left on and C3_CHILD=1, run c3 consult --task t --status and see whether <codex home>/c3/priors is created or updated. Remedy: Skip refresh_priors_in_background when the invocation is only --status or when run_refusal() is set.

### Prior findings

_(none)_

## Verdict: HOLD

Consult, work, finish, and MCP are guarded, but a child can still write findings or snapshots, and a throwaway worktree with the mark dropped can still start maintenance.

### Blockers

_(none)_

### Unproven scenarios

- Windows \\?\ and junction current directories were not executed against throwaway_worktree_of.
- zcode.cjs was not read, so whether a live Z Code session exports any of the four spared ZCODE_ names is the comment in host.rs only.
- A consult --dry-run against an existing collab directory was not traced line by line for writes.
- CreateFileW DACL behavior when a parent path component is a junction was not executed.

### First-run checklist (observable)

_(none)_
