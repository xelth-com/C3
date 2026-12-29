# Handoff 02 - GLM (zcode): diff-review

Date: 2026-12-27 22:32 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 59 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 41 for -Provider zai (nothing applied).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 1b7d3307-8687-44c9-8ad6-a091838b7602.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-2d840c9acab94330b535ce0c4585465a.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-d792af104f7f468a8567318693c1a82e` of HEAD 2effa45781f4b5bd6e614fc779e09f563c02705f (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_76d62754-f696-4b6a-a545-1170578b039e` (source: events).
Brief: `.collab/closure-handles-030/handoffs/01-claude-closure.md` (sha256 d759130c3afe). Reviewed: 2effa45, base 2effa45781f4b5bd6e614fc779e09f563c02705f, tree sha256 e356270c269f, 0 changed files.
Bridge outcome: usable reply. Wall time: 694.6 s. Tokens: in 2510110 (cached 2353216), out 57669, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All six findings of the first and the second reading are closed in code or stated as a tested limit; the fixes brought one new minor (a by-path read in the qwen salvage) and a scan test that cannot see it, nothing that blocks. Findings: 0 blocker, 0 major, 2 minor, 3 note (F02-1..F02-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-diff-review.reply.json`.
Raw event stream: `handoffs/02-zcode-diff-review.events.jsonl`.
Verbatim reply follows.

---

## Closure of the earlier findings

Read at HEAD only (no shell in this consultation, so the diff itself was not run); lines are those of the checked-out tree.

1. **Panel member's first record write by path (major): closed.** `run_member` holds the task directory and `handoffs/` before `member_early_accept` and keeps the hold until `dispatch` returns (`crates/c3/src/consult/orchestrate/member.rs:46-60`); the rewrite goes `store.write_pending` > `write_text_atomic` > `run_fs` (`crates/c3-core/src/store.rs:598-634`). `run_live` holds again for a member (`consult/orchestrate/mod.rs:4450-4459`). `mo.task` is the slug text (`TaskSlug::new` only validates; `args.rs:328` refuses the rest), so both holds name the record's directory. A dry-run member has no record (`member.rs:43,47`).

2. **Claim handle open when a failed checkout is removed (minor): closed.** `drop(claim)` and `drop(temp)` precede `remove_worktree_dir` (`engines/worktree.rs:607-613`); the remaining `root` handle is released inside `contain::remove_root` before `remove_dir` (`contain.rs:2854-2857`), as on every other removal path.

3. **Commands that are not a run, and a linked `handoffs/` (minor): closed by holding what can be held; the rest is a stated limit.** `--kick`, `--status`/`--wait`, `c3 findings` and the work status hold the task directory and so refuse a linked file (`consult/kick.rs:72`, `consult/detach.rs:1936`, `findings_tool/mod.rs:656`, `work/mod.rs:4788`, `work/detach.rs:440`; `state_dir.rs:1871-1889`). In a task whose directory or `handoffs/` is itself a link nothing is held and the command still goes by path: unchanged, now said (`run_fs.rs:20-24`, CHANGELOG 89-94) and pinned by a test that asserts a write through the link lands elsewhere (`state_dir/tests.rs:1502-1507`).

4. **Git's repository variables in `checkout_in` (note): closed.** Eight variables removed, `GIT_DIR=.git` and `GIT_WORK_TREE=.` set (`engines/worktree.rs:413-429`). One is missing from the list (finding 4; [git(1)](https://git-scm.com/docs/git)).

5. **The guard's blind spots (note): partly.** `..` resolved by text and the non-run and collab-root limits are said (`run_fs.rs:20-24, 86-89`); two blind spots are not (finding 3).

6. **Second reviewer: closed.** Linked files below a held directory: CHANGELOG 85 and 93-94, test `run_fs.rs:709`. `..` by text: `run_fs.rs:86-89`.

## Did a fix bring something new?

No blocker and no major. New: a by-path read in a run's code (finding 1, minor) and a scan test that cannot see it (finding 2, minor); notes 3-5.

## Not read

The diff `5e877d3..281c424`; `panel/run.rs`; `work/` beyond the calls named above; `c3-core` beyond `store.rs` and `run_fs.rs`.

## Requested checks

RC1 (read-only, repo root, 1 min): `git diff 5e877d3 281c424 --stat -- crates CHANGELOG.md`. Settles whether the diff touched a file I did not open; each such path is read before this verdict is relied on for it (finding 2).

RC2 (workspace-write, repo root, one build plus 2 min): `cargo test --manifest-path crates/c3-core/Cargo.toml --lib run_fs::tests`. On Windows, `a_held_directory_refuses_the_exchange` passing settles the premise of finding 5 and the CHANGELOG's 'not run by a test yet'; on Linux it proves only the `unix` tests.

---

### Findings

- **F02-1** [minor] `crates/c3/src/consult/orchestrate/secondary.rs:1886` - The qwen branch of the re-ask salvage reads the engine's events file in `handoffs/` by path (`std::fs::read_to_string`); its five sibling branches use `run_fs::read_to_string`. A link at that file, or a `handoffs/` exchanged for a link while the run writes, is followed: the salvage text that goes into the dead-review reply can come from elsewhere, and 'a file below them that is a link refuses' (CHANGELOG 85) does not hold for this read. Trigger: A qwen run dies in a re-ask while `<task>/handoffs/<events file>`, or `handoffs/` itself, has been replaced by a link. Evidence: read-code: grok, vibe, mcode, zcode and mimo: run_fs::read_to_string(ctx.hpath(&suffix)); qwen at 1886: std::fs::read_to_string(ctx.hpath(&suffix)). The file's test module starts at 2230, so 1886 is run code. Verify: `grep -n 'std::fs::read' crates/c3/src/consult/orchestrate/secondary.rs` prints line 1886 today and nothing after the change. Remedy: Use `run_fs::read_to_string(ctx.hpath(&suffix))` at secondary.rs:1886, as the sibling branches do.
- **F02-2** [minor] `crates/c3/src/state_dir/tests.rs:1590`, `crates/c3/src/consult/orchestrate/mod.rs:3384`, `crates/c3/src/panel/routing.rs:81` - The source scan behind 'a test reads the sources and fails on a new by-path writer' (CHANGELOG 92) matches writers only: `fs::read`, `fs::read_to_string`, `fs::read_dir` and `fs::metadata` are not in its pattern, and it reads `c3/src` plus `c3-core/src/store.rs` only. By-path reads of files below a run's held directories exist in run code - the brief (orchestrate/mod.rs:2997, 3170, 3384), every task's `findings.json` in a panel run (panel/routing.rs:64-81), finding 1 - so CHANGELOG 85 is wider than the code for inputs, and a reader like finding 1 passes the test. Trigger: A link planted at one of these input paths during a run; or any new by-path reader of a run's file. Evidence: read-code: The writer regex names write, rename, copy, create_dir(_all), remove_*, hard_link, set_permissions, File::create|create_new|options|open, OpenOptions::new, DirBuilder::new, soft_link, symlink_*, open_ambient, `fs as`, tempfile; no read form.; read-code: Files under crates/c3/src and ../c3-core/src/store.rs are scanned.; read-code: std::fs::read_to_string(bp) reads the brief by path.; read-code: std::fs::read_dir(collab_root), then std::fs::read(&fpath) of each task's findings.json. Verify: Add `read_to_string` to the pattern's first alternation in a scratch copy and run the test: secondary.rs:1886, consult/orchestrate/mod.rs and panel/routing.rs are reported. Remedy: Route reads of a run's own directories through `run_fs` (finding 1, the routing record), add the read forms to the scan with an allow-list for operator-named inputs (the brief, artifacts), or else narrow CHANGELOG 85 to writes and the stores read back.
- **F02-3** [note] `crates/c3-core/src/run_fs.rs:127`, `crates/c3/src/state_dir.rs:1882` - Two blind spots of the guard are in neither the module doc nor the CHANGELOG: names are compared case-folded only on Windows (`same`), so on a case-insensitive macOS volume a path spelled with another case than at hold time is not recognised and goes by path; and `hold_task` registers one spelling of a directory where `hold_run_dirs` registers two. Trigger: A run's code spells the task directory with another case, or by a route other than the one `hold_task` received, while it is held. Evidence: read-code: `same(a, b)` is `a == b`, or under cfg!(windows) only a case-folded repo_relative; `starts_with` compares through `same`.; read-code: The documented limits name the non-run commands, the collab root and `..` by text; not case.; read-code: hold_run_dirs holds `at` and `name`; hold_task holds task_path.join(d) and task_path only. Verify: On macOS with a case-insensitive volume: hold `<collab>/T`, then ask `run_fs::dir_of(collab.join('t'))`; None shows the blind spot. Remedy: Say both in the 'out of scope' paragraph of the module doc, or fold case in `same` on case-insensitive volumes and hold both spellings in `hold_task`.
- **F02-4** [note] `crates/c3/src/engines/worktree.rs:415` - `checkout_cmd` removes eight repository variables but not `GIT_ATTR_SOURCE` (nor `GIT_REPLACE_REF_BASE`): a hook or wrapper that exports it decides which `.gitattributes` (eol, filters) the checkout applies in the reviewer's worktree. Trigger: C3 is started from an environment where `GIT_ATTR_SOURCE` is set and a throwaway worktree is created. Evidence: read-code: The removed names are GIT_INDEX_FILE, GIT_COMMON_DIR, GIT_OBJECT_DIRECTORY, GIT_ALTERNATE_OBJECT_DIRECTORIES, GIT_SHALLOW_FILE, GIT_GRAFT_FILE, GIT_NAMESPACE, GIT_PREFIX; GIT_DIR and GIT_WORK_TREE are set.; assumed: git(1) documents the option as equivalent to setting GIT_ATTR_SOURCE; that `git checkout` honours the variable was not verified here. Verify: In a scratch repository whose HEAD has `* -text` and another commit has `* text eol=crlf`: create a worktree with C3 under `GIT_ATTR_SOURCE=<other commit>` and run `git ls-files --eol` in it; converted line endings settle it. Remedy: Add `GIT_ATTR_SOURCE` to the removed names (it is not the user's configuration), or say in the comment why it stays.
- **F02-5** [note] `crates/c3/src/consult/detach.rs:1936`, `crates/c3/src/findings_tool/mod.rs:656`, `crates/c3/src/work/mod.rs:4788` - Commands that are not a run now hold the task directory (and `handoffs/` or `work/`) for as long as they run. On Windows, where CHANGELOG 84 says a held handle refuses the exchange, a mover, compaction or `c3 doctor --fix` that renames or removes that task directory meanwhile fails with a sharing violation - a failure these commands could not cause before. Trigger: `--status` or `--wait` (which can wait long), `c3 findings` or a work status, while a mover or `c3 doctor --fix` handles the same task on Windows. Evidence: read-code: A Held is kept for the whole command; every open error in hold_task yields Held::default() without a message.; inferred: 'on Windows the held handle refuses the exchange', and a #[cfg(windows)] test for it; nothing was run on Windows here. Verify: On Windows: start `c3 consult -Status -Wait` on a running task and, while it waits, let the archiving step of `c3 doctor --fix` rename that task; a sharing violation in the mover's output confirms it. Remedy: Accept and say it in the CHANGELOG if movers retry; otherwise let a command that goes on to wait drop its hold before waiting.

### Prior findings

_(none)_

## Verdict: ACCEPT

All six findings of the first and the second reading are closed in code or stated as a tested limit; the fixes brought one new minor (a by-path read in the qwen salvage) and a scan test that cannot see it, nothing that blocks.

### Blockers

_(none)_

### Unproven scenarios

- The diff 5e877d3..281c424 was not read (no shell): closure is judged from the code at HEAD 2effa457; a hunk in a file I did not open (panel/run.rs, most of work/) may change it.
- No build or test was run, as the brief asks; the tests cited were read, not executed.
- Windows behaviour of held handles: the exchange refusal, the removal of the failed checkout after drop(claim), and the interference of finding 5 - the Windows test exists but the CHANGELOG says it was not run yet.
- That a real panel member process's rewrite lands in the checked directory after handoffs/ is swapped: the run_fs tests hold a directory directly, no test drives run_member through a swap.
- That git checkout honours GIT_ATTR_SOURCE (finding 4).

### First-run checklist (observable)

_(none)_
