# Handoff 02 - GLM (zcode): reply

Date: 2026-12-29 15:31 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 57 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 41 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 10f31a3e-b66c-46f2-888f-ad0d560a2ab3.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-0958408b83cd4f938fa7ee2547cf47a9.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-62d3e0e2c8694461bc736d545d5549e5` of HEAD 46837a46618be139dedc5eb7f858c77d9fd7580b (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_6746d996-b783-46b2-9b8a-0599475290c8` (source: events).
Brief: `.collab/answers2-030/handoffs/01-claude-diff-review.md` (sha256 3911a1f60bb1). Reviewed: 46837a4, base 46837a46618be139dedc5eb7f858c77d9fd7580b, tree sha256 c896ec1a6f96, 0 changed files.
Bridge outcome: usable reply. Wall time: 743.3 s. Tokens: in 4959173 (cached 4814848), out 44524, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All ten findings are closed by the code as the rulings fixed them, and the answers bring no defect that breaks a safety promise, loses or leaks data, or breaks an ordinary run; one stale CHANGELOG sentence and two older-than-0.3.0 notes remain. Findings: 0 blocker, 0 major, 1 minor, 2 note (F02-1..F02-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-reply.reply.json`.
Raw event stream: `handoffs/02-zcode-reply.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** Every finding is closed as ruled; the answers add nothing that breaks a promise of safety, loses or leaks data, or breaks an ordinary run.

## 1. Per finding

| Finding | Status | Where |
|---|---|---|
| F04-1 | Closed | `each_text` names a list part by its `type` (`crates/c3/src/engines/qwen.rs:871-894`), so a group is exactly what the reader concatenates (`:1781-1788`). `publish_scrubbed` re-reads the cleaned stream with the engine's reader and withholds all when `text`, `result_text` or `error` still holds the value (`:1036-1041`). `clean_run` cleans every text of `QwenRun` at the exit (`:2719-2739`); `StopKind::Guard.reason` is cleaned before (`:2538`) and `Stall.open_tools` is never filled for qwen (`tool_flight: None`, `:2505`). |
| F04-2, 3, 4 | Closed by removal | `engine_launch_guard` refuses a qwen entry with `endpoint` (`crates/c3/src/work/mod.rs:780-791`): at the start, before a record exists (`:569`), and on a resume in `resume_env_with_prompt` (`:3835`), before prompt staging (`:3849`) and the runtime probe (`:3948`). `worker_runtime` has no endpoint branch (`qwen.rs:2277-2310`); `--recommend` leaves such entries out (`work/arena.rs:658-662`). No `KeyScrub`, `key_in_changes` or `.unredacted` reference is left under `work/`. |
| F04-5 | Closed | `pause_held` (`crates/c3/src/state_dir.rs:1945-1975`) keeps the handles on Unix and compares identity on Windows. Both waits end with exit 1 when a waited record is gone (`work/detach.rs:495-518`, `consult/detach.rs:2043-2076`). |
| F04-6 | Closed | `wrote` holds only destinations whose write returned `Ok` (`qwen.rs:1028-1066`); the login branch removes the CLI's files only when the child started (`:2553-2557`). A link at a destination makes the held write fail and stays (`run_fs.rs:343-353`; `handoffs` is held, `orchestrate/mod.rs:4473`, `member.rs:51`). |
| F04-7 | Closed | `CleanStream::record` writes the init event, the withheld line and the turn's cleaned text (`qwen.rs:847-866`, used at `:1043`); main and continuation salvage read exactly that file (`orchestrate/mod.rs:6243-6248`, `:7810`; `secondary.rs:1897-1908`). |
| F04-8 | Closed | `set_reviewed_project` runs in `run_normal` before the panel or `build_context` (`orchestrate/mod.rs:1437`) and first in `build_context` (`:1673`). `engine_home` falls back to it (`state_dir.rs:2827-2828`); both probes pass through it (`qwen.rs:1177` via `:381`, `mimo.rs:459` via `:606`). |
| F04-9 | Closed | `early_failure` (`qwen.rs:1517-1527`): `is_error: true`, or an `error…` subtype with no `is_error`, and no answer. The test lists `pending` and an untyped `is_error` as refused (`:3807-3818`). |
| F04-10 | Closed | Narrowed in `CHANGELOG.md:59-60`, `README.md:501-503`, `roster_tree.rs:931-936`; the words match the off and on behaviour. |

## 2. New defects

None blocking. Finding 1 is a stale sentence; findings 2 and 3 are older than 0.3.0 and belong in the tech-debt file.

## Not read
`resume_once` after its environment is built, the orchestrator's primary-timeout match, `c3 maintain`'s probes. Nothing was run: this was read-only.

## Requested checks
- **RC1** (finding 2 is unrelated; this settles an `unproven` item, 5 min, workspace-write in a scratch repo): with the real qwen CLI 0.31.0 signed in with a dummy key in its settings `env`, start `c3 work --isolate` on the login entry with the brief `run printenv | grep -c BAILIAN > out.txt`. If `out.txt` is `1`, the worker's shell inherits the key as a variable and `docs/work-mode.md` should say so next to `can read your Qwen settings file`.

---

### Findings

- **F02-1** [minor] `CHANGELOG.md:51`, `crates/c3/src/engines/qwen.rs:862` - The CHANGELOG still says a value split over several parts leaves 'one line instead of the stream' in the record; since the F04-7 answer the record holds the init event, that line, and the turn's cleaned text. Trigger: Read the 0.3.0 qwen entry beside a record of a withheld stream. Evidence: read-code: The sentence 'the record has one line instead of the stream' is unchanged by the patch.; read-code: CleanStream::record returns `{init}\n{line}{text}\n` when the init event exists and the read text is not empty. Verify: In the unit test at qwen.rs:3683-3692 (the split-value stream) count the lines of the written events file: it is three, not one. Remedy: Reword: the reply has the marker, and the record has the init event, one line that says so, and the turn's cleaned text instead of the stream.
- **F02-2** [note] `crates/c3/src/work/mod.rs:949`, `crates/c3/src/work/mod.rs:1191` - A mimo worker on an entry with `endpoint` still gets the key's variable and an endpoint config, and nothing scrubs what it writes: the class F04-2..4 removes for qwen stays open for mimo. Older than 0.3.0 (mimo is a worker since 0.2.24), so a tech-debt note. Trigger: `c3 work --isolate` on a mimo endpoint entry whose worker prints its key or writes it into a change. Evidence: read-code: key_env is taken from entry.endpoint and passed to mimo_child_env.; read-code: MIMOCODE_CONFIG_CONTENT carries ep.base_url and ep.env_key for the worker's home.; ran-command: Only engines/qwen.rs mentions KeyScrub.; read-code: mimo is a worker with `c3 work --isolate` since the 0.2.24 entry. Verify: Port the deleted test a_qwen_workers_change_that_holds_its_key_is_marked_and_not_applied to a mimo endpoint entry in a scratch copy and grep run.json and patch.diff for the value. Remedy: Tech-debt entry: give mimo the same refusal or a scrubber; until then state the limit in docs/work-mode.md.
- **F02-3** [note] `crates/c3/src/work/isolate.rs:591`, `crates/c3/src/work/record.rs:40` - A run.json or trusted-ledger row written by the unreleased endpoint-worker build still carries `key_in_changes: true`, which the new structs ignore: such a run's changes, which hold the key, become applicable again. Dev-only state; no released user has it. Trigger: `--apply` of such a run with this build. Evidence: read-code: Plain Deserialize derives; an unknown field is ignored.; ran-command: No match.; read-code: The key_in_changes refusal in apply_run and in eligible() is removed with the field. Verify: In a scratch repo, apply a run marked by the previous build: the command now proceeds where the previous build refused. Remedy: Tech-debt note; optionally refuse `--apply` for a record that still carries the field, or drop such dev runs before the release.

### Prior findings

_(none)_

## Verdict: ACCEPT

All ten findings are closed by the code as the rulings fixed them, and the answers bring no defect that breaks a safety promise, loses or leaks data, or breaks an ordinary run; one stale CHANGELOG sentence and two older-than-0.3.0 notes remain.

### Blockers

_(none)_

### Unproven scenarios

- Whether the real qwen CLI 0.31.0 applies the settings `env` object to its own process, so a worker's run_shell_command shell inherits the key as a variable: the fixture CLI does not, so `KEY_SET none` in a_qwen_worker_resumes_its_session_on_the_users_own_sign_in proves only that C3's environment has none (RC1). Within the documented limit either way.
- The Windows branch of pause_held (release and re-hold with identity comparison) cannot be run here.
- No build or test was run in this read-only consultation; the pass status of the touched tests is the coordinator's.
- A run_fs::write that fails after create leaves a truncated file of cleaned content for a withheld turn (wrote is not pushed); harmless, not observed.

### First-run checklist (observable)

_(none)_
