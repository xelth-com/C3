# Handoff 02 - GLM (zcode): reply

Date: 2026-12-29 14:21 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 41 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: ac07251b-ef2a-4be8-8418-5c4468cbbd1d.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-f93d3e599a38445a8a1168d2647bc41c.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-01602acc57f8493d97f811edb8eb8661` of HEAD 52228042668d068c2a7e63c21083692bd2ac878f (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_f4983781-fa74-41a6-b92f-4c9e230cc483` (source: events).
Brief: `.collab/answers-030/handoffs/01-claude-diff-review.md` (sha256 087f7389a608). Reviewed: 5222804, base 52228042668d068c2a7e63c21083692bd2ac878f, tree sha256 5df26ba21945, 0 changed files.
Bridge outcome: usable reply. Wall time: 1258.2 s. Tokens: in 8969263 (cached 8753408), out 68105, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All 16 findings are closed by their rulings on the code as it stands; the answers bring one minor regression in the status wait and three notes, none of which blocks acceptance. Findings: 0 blocker, 0 major, 1 minor, 3 note (F02-1..F02-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-reply.reply.json`.
Raw event stream: `handoffs/02-zcode-reply.events.jsonl`.
Verbatim reply follows.

---

## Verdict: ACCEPT

All 16 findings are closed by their rulings. One minor regression came with the answers; three notes go to the tech-debt file.

### 1. Per finding

| Finding | Status | Evidence |
|---|---|---|
| F02-1 | closed | `crates/c3/src/engines/qwen.rs:662-770` (`holds`, `clean`, `clean_stream`); `publish_scrubbed` (`:993-1021`) returns the stream the turn is read from, and a split value publishes one withheld line; worker capture `work/attempt.rs:124-145`. |
| F02-2 | closed | `work/mod.rs:3136-3302`: `report.md`, `diff.txt`, `patch.diff` go through the scrubber, `key_in_changes` lands in run.json and the ledger; `check.log` at `:5913`; `--apply` refuses (`isolate.rs:5229`). The scrubber cannot be missing on a later attempt: `engine_launch_guard` refuses an unset key before any attempt (`work/mod.rs:775-785`, called at `:1435` and `:3902`), and `refresh_artifacts` is test-only (`:3056`). |
| F02-3 | closed | `state_dir.rs:1797-1802` leads to `same_run_dirs` (`:1847-1884`): nothing is created and identity is compared through the held parent. Member: `member.rs:51` then `orchestrate/mod.rs:4470`; background: `detach.rs:1115` then `begin_run`. |
| F02-4 | closed | `work/mod.rs:299-321` (exact label and model first; an exact match that is off refuses), `resume_worker` at `:356-374`; the plan is bound at `:1678-1681`. |
| F02-5, F02-6 | closed | `withhold` (`qwen.rs:2708`) clears the partial and the session; `secondary.rs:1880` (no salvage), `:2112-2116` (continuation), `orchestrate/mod.rs:6240-6245` (`finish`); the qwen salvage reads through `run_fs` (`secondary.rs:1904-1908`). |
| F02-7, F02-8 | closed | `providers.rs:3999-4021` (`off_endpoint`; the endpoint, the Codex table and the qwen settings all give a bare host), `qwen_login_host` at `:4035`; `orchestrate/mod.rs:2331-2345`, before any probe. |
| F02-9, F02-10 | closed | `qwen.rs:1408-1430` (`early_failure` gate; a later init must name the same session), `:1481`; the init's own session decides (`:2003-2006`, `:2611-2617`). |
| F02-11 | closed | `state_dir.rs:2775` (`engine_home`); `qwen.rs:380`, `mimo.rs:605`, `work/mod.rs:1207`, `isolate.rs:802`. |
| F02-12 | closed | `isolate/mark.rs:65-71`: the ledger's mark of the same generation wins; the ledger is written first (`:152-160`). |
| F02-13 | closed | `qwen.rs:2216`, `work/mod.rs:2994-2999`; resume `:4323`, self-fix `:6236`. A self-fix on another model ends `check_failed` and names both. |
| F02-14 | closed | `c3-core/src/run_fs.rs:432-444`. |
| F02-15 | closed | `CHANGELOG.md:59-60`, `README.md:500-501`. |
| F02-16 | closed | `cli/telemetry.rs:298-301`; `c3 suggest` takes `--collab-dir` (`c3-cli/src/main.rs:57`). |

### 2. New defects

- **Minor (finding #1):** `--status --wait` lets go of its handles during every sleep on every platform (`consult/detach.rs:2058-2061`, `work/detach.rs:506-509`). A task directory exchanged in that window is taken as it is, and the death record `query` writes afterwards (`consult/detach.rs:2078-2085`) goes by path through a link. Before the answers the hold lasted the whole wait. Remedy: release only on Windows, or compare identity after the sleep and stop waiting.
- **Notes:** `cli/telemetry.rs:300` quotes `--collab-dir` without escaping a `"` (finding #2); `roster_tree.rs:933` still says the bytes come back without the narrowing (finding #3); beyond the ruling of F02-4, `--provider L1 --model m2` with m2 only on an off plan under another label still runs, and qwen login then uses the host of m2 (finding #4).

### Not read

`.c3/` manifests, `docs/`, test bodies outside the hunks, Windows-only paths. Nothing was built or run.

## Requested checks

- RC1 (all findings; workspace-write; 15 min): in the repository root run `cargo test -p c3-cli --test qwen_engine --test work_isolate --test run_dirs_swap --test roster --test work && cargo test -p c3 --lib`. Settling observation: every test passes, in particular the ten the patch adds.
- RC2 (finding #1; workspace-write in a scratch repository; 5 min): start `c3 consult --task t --status --wait` on a running detached run; during a 2 s sleep rename `.collab/t` away and plant a link `.collab/t` to a copy `elsewhere/`; kill the background. A death record in `elsewhere/` confirms the claim.
- RC3 (F02-13; workspace-write; 5 min): one `c3 work` on the real qwen CLI with `--provider` naming a login entry. `run.json` must not say `died` with a reason that names another model.

---

### Findings

- **F02-1** [minor] `crates/c3/src/consult/detach.rs:2059`, `crates/c3/src/work/detach.rs:507` - The wait loop of `--status --wait` releases its held task directories during every sleep on every platform. A task directory exchanged in that window is accepted as it is after the re-hold (a link: nothing held, by path; another directory: held), and the death record `query` writes after the wait follows it. Before this patch the hold lasted the whole wait. Trigger: Start `c3 consult --task t --status --wait` on a running detached run; while it sleeps, rename `.collab/t` away and plant a link `.collab/t -> elsewhere/`; let the run die. Evidence: read-code: drop(held); sleep; held = hold(), with a comment that names Windows only as the reason.; read-code: After the loop, ensure_reader_death_record writes a status record through run_fs for every run judged dead.; read-code: hold_task creates nothing and refuses nothing: a link at or below the task directory yields an empty Held, so later reads and writes go by path. Verify: RC2: run the status wait on a detached run, exchange the task directory for a link during a sleep, and look for the death record in the link's target. Remedy: Release the handles only under cfg!(windows), or after the sleep compare the identity of the re-held directory with the first one and stop waiting with one line when it changed.
- **F02-2** [note] `crates/c3/src/cli/telemetry.rs:300` - The printed resend command wraps `--collab-dir` in double quotes without escaping a quote or backslash in the value, and prints it for spellings equal to the default such as `./.collab`. Trigger: Run `c3 suggest` with `--collab-dir` whose value holds a double quote; the printed command does not parse in a shell. Evidence: read-code: format!(" --collab-dir \"{}\"", args.collab_dir) with a comparison against the literal .collab. Verify: Unit-test command_with_code with a value that holds a double quote. Remedy: Escape the value for the shell (single quotes with the usual escaping) and compare against the resolved default.
- **F02-3** [note] `crates/c3/src/roster_tree.rs:933` - The user-facing promise is narrowed in CHANGELOG and README, but the doc comment of `edit` still says that `on` after `off` gives the bytes back without the exception. Trigger: Reading the code doc. Evidence: read-code: The doc comment states the unqualified promise. Verify: Read the doc comment after the fix. Remedy: Repeat the exception of CHANGELOG.md:59-60 in the doc comment.
- **F02-4** [note] `crates/c3/src/work/mod.rs:305`, `crates/c3/src/work/mod.rs:319` - Beyond the ruling of F02-4: a `--model` override naming a model whose only entries are switched off under ANOTHER label is not an exact match, so it starts through the requested label's active entry; in qwen login mode the CLI then resolves that model's own host, the one that is off. Trigger: Roster: label L1 (qwen login, m1, plan p1, on) and label L2 (qwen login, m2, plan p2, off). Run `c3 work --provider L1 --model m2`. Evidence: read-code: named(e) requires the same label; with no exact match the first active entry of the label is returned.; inferred: In login mode the worker gets C3's settings layer naming the requested model; the CLI resolves the provider entry of that model, as the original finding's third bullet says. Verify: With such a roster, run the command above and read which host the CLI's init reports. Remedy: For a qwen login worker, refuse a requested model whose entries are all off under any label, or compare the model's settings host with off_endpoint as the reviewer path does.

### Prior findings

_(none)_

## Verdict: ACCEPT

All 16 findings are closed by their rulings on the code as it stands; the answers bring one minor regression in the status wait and three notes, none of which blocks acceptance.

### Blockers

_(none)_

### Unproven scenarios

- No build or test was run: the pass state of the tests the patch adds is the author's.
- That the real qwen CLI echoes the requested model id verbatim in the init event of a worker turn (F02-13 makes the run die otherwise) was shown live only for the reviewer's check.
- Windows behavior of same_run_dirs, of the reparse-point refusal in run_fs::rename and of the wait loops.
- The cross-label model override (finding #4) was not exercised.

### First-run checklist (observable)

_(none)_
