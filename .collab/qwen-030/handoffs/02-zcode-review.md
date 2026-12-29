# Handoff 02 - GLM (zcode): review

Date: 2026-12-27 19:38 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 41 for -Provider zai (nothing applied).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: c7c6c809-ea76-4589-80f4-185e1bc702b0.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-7403080d226349a89d72a31f7f876498.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-f52a4a8a78b845b486ab3d5911482d9d` of HEAD dc75bdd3aba27dc85d59ed8f0a2ae6a1d98f51ba (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_b637976b-5a78-48a0-b49f-e1be650c9e3e` (source: events).
Brief: `.collab/qwen-030/handoffs/01-claude-diff-review.md` (sha256 e87980f16416). Reviewed: dc75bdd, base dc75bdd3aba27dc85d59ed8f0a2ae6a1d98f51ba, tree sha256 5ca66efdd2eb, 0 changed files.
Bridge outcome: usable reply. Wall time: 1000 s. Tokens: in 6171192 (cached 5914304), out 67265, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The guard, the scrub and the shared-code changes hold as the changelog says; what remains are two narrow timing windows and an on-disk window, all minor and fixable without a design change. Findings: 0 blocker, 0 major, 3 minor, 1 note (F02-1..F02-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-review.reply.json`.
Raw event stream: `handoffs/02-zcode-review.events.jsonl`.
Verbatim reply follows.

---

## Verdict: ACCEPT - no blocker, no regression; three minor findings, one note.

Read the whole patch path by path, and the real files for line numbers and for `subprocess.rs`, `stream.rs`, `claude.rs`, `panel/run.rs`, `secondary.rs`. No shell here: nothing was built or run.

### 1. A reviewer turn that writes, runs or reaches the network
Nothing in C3's code. The guard is fail-closed (`crates/c3/src/engines/qwen.rs:987`): a non-object line or any `assistant`/`user`/`stream_event` before `init` stops the tree; every later init is re-checked; a stream ending in `result` without `init` fails in `qwen_turn_outcome` (`:1648`); a guard stop keeps no partial and no continuation at any of the four call sites. `--resume` gets only a thread the ledger walk resolved. What the guard cannot see is the CLI itself (unproven, below).

### 2. A key reaching a record, argv or a log
argv carries the key's NAME only; the allow list passes that one variable and drops every other `QWEN_*`/`OPENAI_*` and Alibaba key name; the runner keeps no stream text outside the scrubbed fields; `c3 providers` prints a URL validated without credentials. Gap on disk: finding 3.

### 3. A regression of another engine
None. The guard runs only when a caller passes one; the marker list adds names only qwen sets; the two `state_dir` functions moved verbatim; `is_build_env` is the old list re-spelled; mimo's direct-endpoint messages are byte-identical; `vendor_of_engine` matches a name exactly, so the `alibaba` row change touches qwen events only.

### 4. Hang, usable without an answer, lost answer
An empty reply, a missing `result`, another session than asked for and a refused stream all fail; a resumed turn's usage is its own requests'. Findings 1 and 2.

### 5. Claims the code does not keep
Promises 1-5 hold; no sentence under Known limits is false. Finding 4 understates one.

### Findings
1. minor, `qwen.rs:1937` and `:735`: the home lock is waited for up to the whole turn timeout before the spawn - silent, no pid, kick file unread - and the turn then gets its full timeout again. Trigger: two qwen consults from two C3 processes.
2. minor, `qwen.rs:1924` to `:2002`: in login mode the user's settings file is validated before the lock and the version probe but marked only after; a sign-in changed in that window runs unchecked and unnoticed.
3. minor, `qwen.rs:2045-2057`: in endpoint mode the child writes straight into the handoffs events and stderr files; the scrub runs only when the turn ends, so a C3 killed before it leaves an echoed key on disk.
4. note, `CHANGELOG.md:14` and `:25` against `qwen.rs:57`: the user's file is a whole settings layer - every variable of its `env` that C3 does not fix reaches the CLI's process - which the Known limits do not say.

### Not proven by this reading
- The real CLI behind the guard: the exclusion list's completeness, a tool registered after `init` (the endpoint mode has no version gate), the settings and `.env` exclusion on any version but 0.29.5 and 0.31.0.
- A symlink inside the worktree to a file outside, and `grep_search` on an absolute path outside: whether contents come back.
- Whether the 18 integration cases ran on this Linux host (they need `pwsh`) or skipped.
- An echoed key in another encoding (base64, lower-cased) is not scrubbed.

### Not read
The rest of the adapter's unit tests, most of `tests/qwen_engine.rs` and `work_isolate.rs`, `.c3/`.

## Requested checks
- RC1, repo root, workspace-write, one build + 5 min: `cargo test -p c3-cli --test qwen_engine -- --nocapture 2>&1 | grep -c 'skipped: the fake qwen needs pwsh'`; `0` means the cases ran here.
- RC2, workspace-write, one turn: in a scratch worktree `ln -s /etc/hostname leak`, run the shipped argv on 0.31.0 with the prompt `read_file leak`; the content coming back settles the symlink question.
- RC3, same setup, prompt `grep_search pattern root path /etc`; matching lines coming back settle the outside-grep question.
- RC4 (finding 1), workspace-write, 3 min: two detached qwen consults, `FAKE_QWEN_HANG=1 --timeout-sec 60`; touch the second's kick file after 5 s; when it ends and its `wall_seconds` settle the wait.
- RC5 (finding 3), workspace-write, 3 min: a fake knob that echoes the key then sleeps; `kill -9` the detached consult after 3 s; `grep -rl dummy-qwen-test-value .collab/*/handoffs/` - a hit confirms it.

---

### Findings

- **F02-1** [minor] `crates/c3/src/engines/qwen.rs:1937`, `crates/c3/src/engines/qwen.rs:735` - The qwen home lock is waited for up to the turn's whole timeout before the child spawns: the wait prints nothing, on_running has not fired, the kick file is not read (the kick check lives in the poll loop), and the turn then gets its full timeout again - a second qwen consult from another C3 process can sit silent for up to twice its wall-clock and honours a kick only after the first turn ends. Trigger: Two `c3 consult --engine qwen` processes on one account (two coordinators, or a detached panel beside a direct run); the first holds the home lock for its whole turn. Evidence: read-code: lock_home(&home, timeout.max(1 s)): the wait bound is the turn's own timeout_sec; read-code: lock_home loops on try_lock with a growing sleep; it reads neither the kick file nor any other deadline; read-code: the kick, stall and timeout checks live in the poll loop, which starts only after the spawn at qwen.rs:2045; read-code: qwen members of one panel share the scheduling group engine:qwen, so the wait arises across processes only. Verify: Workspace-write, 3 min: start two detached qwen consults with the fake (FAKE_QWEN_HANG=1, --timeout-sec 60); touch the second's kick file after 5 s; observe that it ends only when the first turn ends, and that its wall_seconds is about the wait plus its own turn. Remedy: Bound the wait by a short fixed budget (for example min(timeout, 60 s)) and refuse as home busy after it - one panel is already serialized by its scheduling group - or poll the kick file inside lock_home; count the wait against the turn's timeout.
- **F02-2** [minor] `crates/c3/src/engines/qwen.rs:1924`, `crates/c3/src/engines/qwen.rs:2002` - In login mode the user's settings file is validated (route_problem to login_problem: sign-in type, model entry, billing host) before the home lock and the version probe, but marked by UserFileGuard::take - the mark compared after the turn - only after them: a change of the sign-in inside that window (the user re-running /auth to a per-token key, OAuth or another host) runs the turn unchecked and is not noticed afterwards. Trigger: Login mode; the user's qwen settings file is rewritten between launch_problem and UserFileGuard::take (a window of the lock wait plus the qwen --version probe). Evidence: read-code: launch_problem calls route_problem, which reads and validates the user's settings, before the lock; read-code: qwen_version_in starts a child (the probe) between the validation and the mark; read-code: UserFileGuard::take marks the file only after the probe; changed() compares against that later mark; inferred: a file rewritten between the validation and the mark is neither re-validated nor noticed. Verify: Workspace-write, 3 min: wrap the fake so that a --version call rewrites the fabricated user's settings file to a per-token host and selectedType openai; run a login-mode consult whose roster entry did not accept api_billing; the turn running and passing confirms it. Remedy: Take the FileMark before route_problem, or re-read and re-validate the file right after UserFileGuard::take under the lock, so a change between check and mark fails the turn.
- **F02-3** [minor] `crates/c3/src/engines/qwen.rs:2045`, `crates/c3/src/engines/qwen.rs:2050`, `crates/c3/src/consult/orchestrate/mod.rs:2894` - In endpoint mode the child's stdout and stderr are the turn's files under the collaboration root from the first byte; KeyScrub::scrub_file rewrites them only after run_turn_guarded returns. A CLI text that carries the key sits in handoffs/<NN>-qwen-<slug>.events.jsonl for the whole turn, and for good when C3 dies before the scrub (SIGKILL, power loss, a watchdog); nothing scrubs a stale file at the next start. Trigger: Endpoint mode, a CLI that echoes the key (the suite's echo-key case models it), C3 killed before the scrub at qwen.rs:2050. Evidence: read-code: the spawn uses events_path/stderr_path of the turn's files; scrub_file runs only after the runner returns; read-code: that events path is handoffs/<stem>.events.jsonl under the collaboration root; read-code: no other call scrubs these files; an unfinished turn's files are left as they are; inferred: a C3 killed before the scrub leaves whatever the child wrote. Verify: Workspace-write, 3 min: a fake knob that echoes the key then sleeps; kill -9 the detached consult in endpoint mode after 3 s; grep the handoffs events and stderr files for the dummy key - a hit confirms it. Remedy: Let the child write its raw streams into the private qwen home (0700) and copy the scrubbed text into the handoffs file after the turn, as the worker's Capture does; or scrub the stale events and stderr files of an unfinished qwen turn at the next start.
- **F02-4** [note] `CHANGELOG.md:14`, `CHANGELOG.md:25`, `crates/c3/src/engines/qwen.rs:57` - The CHANGELOG presents the user's settings file as the lowest layer for the sign-in and the model entries, and its Known limits say only the user's proxy setting and the entry's request options still apply; the code hands the CLI the whole file, and the module doc says every variable of its env that C3 does not fix (QWEN_FIXED_ENV) is set in the CLI's process. Trigger: Login mode with a user's settings file whose env holds more than the key. Evidence: read-code: nothing of ~/.qwen is loaded as configuration except the settings file for the sign-in and the model entries; read-code: only the proxy setting and the request options are named as still applying; read-code: module doc: any variable of its env that C3 does not set still applies; read-code: QWEN_CODE_SYSTEM_DEFAULTS_PATH is the user's file itself in login mode. Verify: Put a harmless extra variable (NODE_OPTIONS=--trace-warnings) in the fabricated user's env, run a login-mode turn and read /proc/<pid>/environ of the CLI child: the variable present confirms it. Remedy: Say it in the Known limits (and any other variable of its env that C3 does not set).

### Prior findings

_(none)_

## Verdict: ACCEPT

The guard, the scrub and the shared-code changes hold as the changelog says; what remains are two narrow timing windows and an on-disk window, all minor and fixable without a design change.

### Blockers

_(none)_

### Unproven scenarios

- The real CLI behind the guard: the completeness of QWEN_EXCLUDED_TOOLS, a tool registered after the init event (the guard sees init only; the endpoint mode has no version gate), and the settings and .env exclusion on any version but 0.29.5 and 0.31.0.
- A symlink inside the worktree that points to a file outside it, and grep_search with an absolute path outside the worktree: whether file contents come back.
- Whether the 18 qwen integration cases ran on this Linux host (they need pwsh on PATH) or skipped with a stderr note.
- An echoed key in another encoding (base64, lower-cased, split across JSON escapes) is not scrubbed; only the raw, trimmed and JSON-escaped forms are.
- The cross-process lock wait (finding 1) and the login-mode window (finding 2) were read from the code, not run.
- c3 work in login mode: the worker's shell can reach the user's settings file by absolute path; the docs say the shell is not sandboxed but do not name this case.

### First-run checklist (observable)

_(none)_
