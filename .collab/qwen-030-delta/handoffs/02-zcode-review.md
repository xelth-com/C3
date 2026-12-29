# Handoff 02 - GLM (zcode): review

Date: 2026-12-27 21:21 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 30 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 41 for -Provider zai (nothing applied).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 799b9a57-c3dd-4a52-bfa2-c50d612f7d88.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-5511bd65967443798ad8a9e416176afb.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-195edede529040cd9213370d162e2b97` of HEAD 2492a77ce9d9fc2650939eb590a097ae0c4785ed (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_efcda522-4919-4dea-9bf9-3906a410996b` (source: events).
Brief: `.collab/qwen-030-delta/handoffs/01-claude-delta-review.md` (sha256 d996caa88d36). Reviewed: 2492a77, base 2492a77ce9d9fc2650939eb590a097ae0c4785ed, tree sha256 e300324b74df, 0 changed files.
Bridge outcome: usable reply. Wall time: 912.8 s. Tokens: in 4502553 (cached 4328704), out 69926, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The five blockers and majors are closed in code by tests that fail on the pre-image, no path out for the key's value was found in the delta, and what remains is minor: a late kick consumed before the second start and an inexact CHANGELOG parenthetical. Findings: 0 blocker, 0 major, 2 minor, 4 note (F02-1..F02-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-review.reply.json`.
Raw event stream: `handoffs/02-zcode-review.events.jsonl`.
Verbatim reply follows.

---

## 1. Blockers and majors

`.collab/qwen-030/findings.json` is not in this worktree: the five are read off the delta. 'Fails without' is by reading the pre-image in the patch; nothing was run.

| Defect | Closed at | Test | Fails without |
|---|---|---|---|
| Key's value on disk in the project before the scrub | `crates/c3/src/engines/qwen.rs:688-733`, `:2118-2119`, `:2162-2168` | `crates/c3-cli/tests/qwen_engine.rs:1294`, `:1347`; unit `qwen.rs:3233` | yes: the watcher finds it under `.collab`; a failed rewrite only warned |
| Billing guard read `baseUrl` leniently | `crates/c3-core/src/qwen.rs:552-555`, `:692-703` | `c3-core/src/qwen.rs:885` | yes: 4 of its 7 URLs passed as plan hosts |
| Relative `QWEN_HOME` or `HOME`: two files | `qwen.rs:420-436` | `qwen_engine.rs:1245`; unit `qwen.rs:3190` | yes: no 'relative path' text, a turn started |
| Settings file validated before it was marked | `qwen.rs:2015-2024`, `:2147-2152` | `qwen_engine.rs:1265` | yes: the turn ran |
| Lock waited up to the timeout, deaf to a kick | `qwen.rs:794-833`, `:2036-2053` | `qwen_engine.rs:1466`; unit `qwen.rs:3211` | yes: 300 s, no kick |

Also closed: version named before a run (`crates/c3/src/consult/orchestrate/mod.rs:2626-2634`, `qwen.rs:965-967`; `qwen_engine.rs:1426`); worker `--model` judged and a killed worker's output unpublished (`crates/c3/src/work/mod.rs:507`, `:720-721`, `work/attempt.rs:49-54`, `work/isolate/runtime.rs:374`; `work_isolate.rs:1122`); continuation only after a clean init (`qwen.rs:2235-2242`, `mod.rs:6305`; `qwen_engine.rs:1375`); killed re-ask recorded (`secondary.rs:1774`, `:1828-1844`; `:1403`); resume separator (`qwen.rs:1391-1399`). The doc at `qwen.rs:523` still names the old order (finding 6).

## 2. New parts

- **Private output.** Every reader takes the turn's files after `publish_scrubbed` (`qwen.rs:2164-2176`): reply, partial, guard text, stderr, error. The runner prints no child text (`subprocess.rs:1109`, `:1196`). A failed write withholds (`qwen.rs:2329`). The worker record gets `event_bytes()` and the scrubbed stderr only (`work/mod.rs:1826-1834`). C3 killed: `c3-turn-*` stays in the 0700 home, the named limit.
- **Continuation.** `Candidate` only with an init seen, the guard clean, the session the expected one (`qwen.rs:2235-2242`); `withhold` drops it. The other-session branch is untested (finding 4).
- **60 s wait.** `clamp(timeout, 1 s, 60 s)` (`qwen.rs:797-800`); a kick ends it as `Stopped { Kick }`. The wait and a first start come on top of the turn's timeout (finding 2).
- **Second start** (`qwen.rs:2156-2158`). Only on exit 1, no `init`, the CLI's no-input line: no request was made, so paid once; the tools are read-only. The worker never calls `run_detailed`: no second start; it ends `died: no terminal event` (`work/engines.rs:1288`). One gap: a kick taken late in the first start is consumed (`subprocess.rs:1187-1188`) and a whole new turn follows (finding 1).

## 3. A CHANGELOG sentence the code does not keep

`CHANGELOG.md:27`, '(the next turn removes it)': removal runs only in an endpoint turn that has a scrub (`qwen.rs:2110-2116`); login turns leave the file (finding 3). Same family, `:14`: a key under 8 characters gives no scrub, the CLI then writes straight into the project (finding 5).

Not read: both `findings.json`, Windows paths, the worker's spawn beyond its capture.

## Requested checks

- RC1 (finding 1): repo root, workspace-write, 5 min. The setup of `qwen_engine.rs:1510` with `FAKE_QWEN_NO_INPUT=1`, kick file written during the first start. Settles it: two turns in the fake's log and exit 0.
- RC2 (finding 3): repo root, workspace-write, 5 min. SIGKILL c3 2 s into the `FAKE_QWEN_ECHO_HANG` turn, one login consult, then `ls` the qwen home for `c3-turn-*`. Settles it: files still present.
- RC3 (finding 5): repo root, workspace-write, 3 min. Endpoint consult, 5-character key, `FAKE_QWEN_ECHO_HANG=1`. Settles it: the value under `.collab`.
- RC4 (unproven 3): scratch qwen home, workspace-write, live CLI and plan, 2 min. `qwen -o stream-json --session-id U` with stdin closed at once, then the same with a prompt. Settles it: an `init` naming `U` and an answer.

---

### Findings

- **F02-1** [minor] `crates/c3/src/engines/qwen.rs:2156`, `crates/c3/src/engines/subprocess.rs:1187` - A kick that lands during the first start of a turn whose prompt the CLI missed is taken as late (acknowledged, the kick file removed), and the second start then runs a whole new turn with the full timeout that no kick file stops: the operator's stop is lost. Trigger: A reviewer turn (either mode) on a loaded machine: the CLI exits 1 with 'No input provided via stdin' while the run's kick file is written during that first start (about 0.5-2 s). Evidence: read-code: after a child's own exit an existing kick file sets kick_late, and confirm_kick(.., 'late') writes the ack and removes the file; read-code: the second start is decided on exit_code, guard.seen_init and stderr only; result.kick_late and the kick path are not looked at, and the first result is replaced; inferred: the second run_turn_guarded finds no kick file and returns the outcome the run keeps. Verify: With the setup of qwen_engine.rs:1510 (FAKE_QWEN_NO_INPUT=1), write the run's kick file while the first start runs: the fake's log shows two turns and c3 exits 0. Remedy: Start again only when !result.kick_late and the kick path does not exist; otherwise keep the first result.
- **F02-2** [note] `crates/c3/src/engines/qwen.rs:2158`, `crates/c3/src/engines/qwen.rs:2036` - One run_detailed can last home_wait (up to 60 s) plus two full turn timeouts: the wait for the home and the first start are not taken from the turn's time, and the recorded wall_seconds is that of the second start alone. Trigger: A missed prompt on a turn of --timeout-sec T, with or without another C3 process holding the qwen home. Evidence: read-code: the same SpawnRequest, carrying the whole timeout, is run twice; read-code: lock_home waits before the turn's clock starts; nothing is subtracted; read-code: wall_seconds is measured per run_turn_guarded call. Verify: Hold c3-run.lock for 5 s from another process, run the fake with FAKE_QWEN_NO_INPUT=1 and FAKE_QWEN_DELAY_MS=5000 under --timeout-sec 6: the turn succeeds after about 10 s. Remedy: Hand the second start the time left after the first start and the lock wait, or say so in the CHANGELOG beside 'once more'.
- **F02-3** [minor] `CHANGELOG.md:27`, `crates/c3/src/engines/qwen.rs:2110` - '(the next turn removes it)' is kept only by the next endpoint turn whose key gives a scrub: raw_turn_files runs only when KeyScrub::from_env is Some, so a login turn leaves a leftover c3-turn-*.out, possibly with the key's value, in the home. Trigger: C3 is killed during an endpoint turn; the next turns run in login mode. Evidence: read-code: raw_turn_files is called only in the Some branch of KeyScrub::from_env(key_env); read-code: the removal of c3-turn-* is the first act of raw_turn_files; read-code: the sentence says the next turn removes the leftover. Verify: Kill c3 during the FAKE_QWEN_ECHO_HANG turn, run one login-mode consult, then list c3-turn-* in the qwen home: the file is still there. Remedy: Move the removal of c3-turn-* out of raw_turn_files and run it on every turn under the home lock (before qwen_home_ready), or write 'the next endpoint turn'.
- **F02-4** [note] `CHANGELOG.md:14`, `crates/c3/src/engines/qwen.rs:2119` - 'The CLI's output stays in C3's private home until the value is taken out of it' is not kept for an endpoint key under KeyScrub::MIN_CHARS (8) or not UTF-8: KeyScrub::from_env is None, so streams = files and the CLI writes straight into the project's files, unscrubbed. Trigger: --key-env names a variable whose value has fewer than 8 characters. Evidence: read-code: from_env returns None for a short or non-UTF-8 value; MIN_CHARS is referenced nowhere else, so nothing refuses such a key; read-code: with scrub None the child's events_path and stderr_path are the turn's own files. Verify: An endpoint consult with a 5-character key and FAKE_QWEN_ECHO_HANG=1: the value appears under .collab while the turn hangs. Remedy: Refuse an endpoint key shorter than MIN_CHARS in launch_problem, or use the private files whenever key_env is not empty.
- **F02-5** [note] `crates/c3/src/engines/qwen.rs:2237`, `crates/c3-cli/tests/qwen_engine.rs:1375` - The condition events.session == expect_thread of the continuation candidate has no test: the delta's test covers a clean init (continued) and no init (not continued) only, although the fixture FAKE_QWEN_OTHER_SESSION exists for it. Trigger: A killed turn whose init event names another session id than the one C3 passed. Evidence: read-code: three conditions gate the candidate; read-code: two cases: FAKE_QWEN_HANG and FAKE_QWEN_DELAY_MS=60000; read-code: the fixture makes the init name another session id. Verify: Add a case with FAKE_QWEN_HANG=1 and FAKE_QWEN_OTHER_SESSION=1 to that test: no turn has a resume. Remedy: Add the case.
- **F02-6** [note] `crates/c3/src/engines/qwen.rs:523` - The doc of UserFileGuard still says layer 1 (the version and $version checks) is 'checked before this guard is made', while run_detailed now takes the guard first and validates after it, the order the delta introduced. Trigger: Reading the doc against run_detailed. Evidence: read-code: the bullet names the old order; read-code: UserFileGuard::take runs before launch_problem. Verify: Read the two places side by side. Remedy: Reword the bullet: the file is marked first, then validated, then marked again before the spawn.

### Prior findings

_(none)_

## Verdict: ACCEPT

The five blockers and majors are closed in code by tests that fail on the pre-image, no path out for the key's value was found in the delta, and what remains is minor: a late kick consumed before the second start and an inexact CHANGELOG parenthetical.

### Blockers

_(none)_

### Unproven scenarios

- .collab/qwen-030/findings.json and .collab/qwen-030b/findings.json are not in this worktree: which five findings were Gemini's blockers and majors is inferred from the delta's comments and tests.
- No test was run (no shell): 'fails without the fix' is by reading the pre-image in the patch.
- The real CLI started twice with the same --session-id after a missed prompt: the fake keeps no session store, so the recovery of qwen_a_missed_prompt_is_given_once_more is not shown for qwen 0.31.0.
- A kick written during the first (missed-prompt) start: finding 1 is by reading; no test covers it.
- A killed turn whose init names another session id than the expected one: the branch at qwen.rs:2237 is untested.
- Windows: the hold of the settings file, and the killed-worker test (cfg(unix)) - not runnable here.
- Not read: the worker's spawn path beyond Capture, read_qwen_worker, the body of run_timeout_continuation.

### First-run checklist (observable)

_(none)_
