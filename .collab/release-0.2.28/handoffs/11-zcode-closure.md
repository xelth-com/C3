# Handoff 11 - GLM (zcode): closure

Date: 2026-12-27 05:16 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 42 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 39 for -Provider zai (nothing applied).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: eea27fa5-12f7-47fb-8aa6-51c3c0a2aea0.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-a2aff6349b97471c9489b305b9d46d2c.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-541aec9d7b9b45b69cf6f65c32a3612c` of revision 03e5b8b9a05a4ff80db4451e4e705fd987852bc8 (--rev HEAD; removed after the run).
Parent thread: (none - new thread). Result thread: `sess_ce527bc1-580a-4aef-b2f7-0e253944556f` (source: events).
Brief: `.collab/release-0.2.28/handoffs/10-claude-closure.md` (sha256 b4f447e1707e). Reviewed: 03e5b8b, base 03e5b8b9a05a4ff80db4451e4e705fd987852bc8, tree sha256 c97c3dc32e1b, 0 changed files. Live HEAD at launch: 03e5b8b9a05a4ff80db4451e4e705fd987852bc8.
WARNING: the main working tree changed during the review (fingerprint before/after differ); the reviewer read its throwaway worktree, not the live tree.
Bridge outcome: usable reply. Wall time: 872.5 s. Tokens: in 2066270 (cached 1941440), out 58141, reasoning 0.
Engine turns: 1.
Warnings: the main working tree changed during the run (2 files: CHANGELOG.md, crates/c3/src/pack/redact.rs) - the reviewer ran in a throwaway worktree, the change is not the reviewer's.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The blocker F09-1 is closed, but the delta's own new test cannot pass (no rule of redact matches its key string) and the promised key refusal misses sk-proj- and sk-ant- keys, so the suite cannot be green on this commit. Findings: 1 blocker, 0 major, 0 minor, 2 note (F11-1..F11-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/11-zcode-closure.reply.json`.
Raw event stream: `handoffs/11-zcode-closure.events.jsonl`.
Verbatim reply follows.

---

## Verdict: HOLD

The blocker F09-1 is closed. The delta brings one new blocker: its new key-refusal test cannot pass, and the refusal it stands for misses the usual hyphenated key formats.

### 1. Is the blocker (F09-1) closed?

Yes. `push_kind` (`crates/c3/src/work/arena.rs:212-234`) names the two states that delivered (`done`, `check_failed`) instead of the states that failed; any other state counts against the worker only with a reason about the work (`bad_code`, `check_failed`, `out_of_scope`, `tampered`). A `waiting_quota` run put away as `superseded` gives judged 0, rework 0, no-answer 1 - read on the code and asserted (`arena.rs:1250-1252`). A record rebuilt from the ledger keeps `quota` (`work/isolate.rs:6406`) and, discarded, counts as no-answer. I ran nothing.

### 2. What the delta brings

- **Blocker (finding #1).** The new unit test (`crates/c3/src/cli/telemetry.rs:690-696`) feeds `OPENAI_API_KEY=sk-proj-a1B2...` and expects a refusal. No rule of `pack::redact` matches it: the OpenAI rule is `sk-[a-zA-Z0-9]{32,}` and stops at the hyphen after `proj`; the assignment rule needs quotes; the entropy rule needs `const` or `let`. So `unwrap_err()` panics on `Ok` and the suite is red on `03e5b8b`. The sentence `A text that holds something like a key is refused` (`CHANGELOG.md:22`) is wider than the scanner: an unquoted `sk-proj-...` or `sk-ant-...` key goes through.
- **Notes.** Finding #2: `exhausted` and a put-away `waiting_quota` run count as no-answer but are named in neither the CHANGELOG nor `docs/work-mode.md`. Finding #3: a ledger-only record comes back with status `quota`, which `--resume` and `--kick` select by, and is stopped only at the ledger claim.
- **Read and found sound.** 141 for a cut reading command (`crates/c3-cli/src/main.rs:166-192`): `--status` through the child gate; `--record`/`--arena`, `--recommend`, `--board-read` through `only_prints_records`; `c3 doctor` without `--fix`. The test's 141 can come from the hook only. `plain_to_the_eye` and its test (the surrogate pair checked by hand). `garbles_a_line` in `shown_entry` and `one_line_capped`; the other `is_control()` uses are validators, not display. `hosts.md` is appended by `--explain coordinate`. The wording fixes.

### 3. Earlier findings

Fixed, each read in the code, none run: F05-1, F05-2, F05-4, F05-5, F05-6, F06-1, F06-2, F06-3, F06-4, F06-5, F08-1, F08-3, F08-4, F08-6, F08-7, F08-8, F09-1, F09-3, F09-5, F09-6.

Still open:
- **F09-4**, narrower. Under `--task-kind` the kind's `no_answer` is used only when the kind has three judged runs or a tampered one (`arena.rs:521-534`); the reason that names no-answer runs is printed only with no judged run (`arena.rs:671`), so it still shows the model's overall count. No test covers it.
- **F09-2**, by choice. `c3 work --wait` and `c3 consult --wait` still end with 101 and a panic text; `the status and list forms` in the CHANGELOG still reads over them.
- **F06-6**, by design. A worker that breaks off three times with unread work stays at no judged run; `workers.md:23-25` tells the operator to read what it left.

### Not read

`c3-cli/tests/suggest.rs` in full, most of `work/mod.rs` and of the arena tests, the 08 and 09 replies, `.c3/` (absent from the worktree, so the F08-5 debt entry is unchecked).

### First-run checklist

1. CI on `03e5b8b`, Linux and Windows: `a_text_is_taken_whole_or_refused` (red until finding #1 is fixed) and `a_reader_that_has_gone_is_no_error` (141, empty stderr, for `arena`, `work --record`, `doctor`).
2. In a repository with records, `c3 work --record | head -n 1; echo ${PIPESTATUS[0]}` prints 141 and no stderr line; the same for `c3 arena`, `c3 doctor`, `c3 work --task <t> --status`. Without a pipe `--status` still answers 0, 1 or 2.
3. A run parked on a quota and put away as `superseded`: `c3 work --record --json` counts it under `no_answer`, not under `evaluated_runs`; `c3 work --recommend --json` carries `no_answer` on every candidate.
4. `printf 'y\n' | c3 suggest 'text'` (no `--yes`): the payload, `Not sent.`, the `--yes` hint, exit 0, and no POST at the intake.
5. `c3 suggest` of a text holding U+202E, stdin not a terminal, no `--yes`: the shown text holds `\u202e` and nothing raw; then a text with an `sk-ant-` key is refused (after finding #1).

## Requested checks

- **RC1** (workspace-write; the repository root): `cargo test -p c3 --lib a_text_is_taken_whole_or_refused`. A panic on `unwrap_err` settles finding #1. Budget: one build, 5 min.
- **RC2** (read-only; a repository with records): `for c in arena 'work --record' doctor; do c3 $c | head -n 1 >/dev/null; echo ${PIPESTATUS[0]}; done`. 141 three times and nothing on stderr. Budget: 1 min.
- **RC3** (workspace-write; a loopback intake): `c3 suggest --yes "x sk-ant-api03-$(printf 'a1B2%.0s' $(seq 1 12))"`. A POST that arrives confirms the second part of finding #1. Budget: 3 min.
- **RC4** (workspace-write; 10 min): a ledger row with outcome `waiting_quota` and no run.json, `c3 work --task <t> --discard --id <id> --discard-reason superseded`, then `c3 work --task <t> --kick` without `--id`: whether the discarded record is selected and which refusal comes (finding #3).
- **RC5** (workspace-write; 5 min): two no-answer runs of one worker, kinds `bugfix` and `feature`; compare the reason of `c3 work --recommend --task-kind feature --json` with `c3 work --record --task-kind feature --json` (F09-4: 2 against 1).

---

### Findings

- **F11-1** [blocker] `crates/c3/src/cli/telemetry.rs:691`, `crates/c3/src/cli/telemetry.rs:77`, `crates/c3/src/pack/redact.rs:189`, `CHANGELOG.md:22` - The new unit test cannot pass: no rule of pack::redact matches its key string `OPENAI_API_KEY=sk-proj-a1B2...` (unquoted), so complaint_text returns Ok and unwrap_err() panics - the suite is red on 03e5b8b. The same gap means the advertised refusal does not hold for the usual hyphenated key formats (sk-proj-..., sk-ant-api03-...) outside quotes: the OpenAI rule is `sk-[a-zA-Z0-9]{32,}` and stops at the hyphen after proj or ant. Trigger: `cargo test -p c3 --lib a_text_is_taken_whole_or_refused` (fails). `c3 suggest --yes "it failed with sk-ant-api03-<40+ characters>"` shows no refusal and sends. Evidence: read-code: the new lines build `it failed with OPENAI_API_KEY=sk-proj-` + a1B2 x12 (no quotes) and call complaint_text(...).unwrap_err(), expecting a refusal; read-code: all rules read: openai-key is `sk-[a-zA-Z0-9]{32,}` (no hyphen in the class, so `proj` is 4 characters then a hyphen); the assignment rule requires a quoted value; the entropy rule requires const/let/var/set/export/define/fn/static and a quoted value; no other rule fits the string; read-code: the refusal fires only when redact(&text).1 > 0; inferred: complaint_text returns Ok (non-empty, under 8 KiB), unwrap_err() panics; and an unquoted sk-proj- or sk-ant- key passes to the prompt and, with --yes, to the hub; read-code: no end-to-end test of the key refusal there; the unit test is its only cover. Verify: RC1: `cargo test -p c3 --lib a_text_is_taken_whole_or_refused` - a panic `called Result::unwrap_err() on an Ok value` confirms it. RC3 settles the second part. Remedy: Widen the service rule behind the openrouter one, anchored so task-/risk-/desk- do not match (e.g. `\bsk-[A-Za-z0-9]{2,12}-[A-Za-z0-9_-]{16,}`), with redact tests for sk-proj- and sk-ant-; or change the test to a key the scanner knows and narrow the CHANGELOG sentence. Name the kind in the refusal.
- **F11-2** [note] `crates/c3/src/work/arena.rs:217`, `CHANGELOG.md:31`, `docs/work-mode.md:363` - The code counts `exhausted` runs and a put-away `waiting_quota` run as no-answer; neither the CHANGELOG nor docs/work-mode.md names them, so the text is narrower than the code. Trigger: Read CHANGELOG.md:31-35 and docs/work-mode.md:363 beside arena.rs:216-222. Evidence: read-code: the arms are `died | timeout | exhausted | artifact_error` and `quota | waiting_quota`; read-code: names `died`, `timeout`, `artifact_error`, or `quota` past its resumes or discarded only; read-code: names `died`, `timeout`, `artifact_error` and a spent `quota` only. Verify: `grep -n 'exhausted\|waiting_quota' docs/work-mode.md CHANGELOG.md` returns nothing for the 0.2.28 text. Remedy: Add `exhausted` and a put-away `waiting_quota` run to both sentences.
- **F11-3** [note] `crates/c3/src/work/isolate.rs:6406`, `crates/c3/src/work/mod.rs:4908`, `crates/c3/src/work/isolate.rs:1149` - A ledger-only run whose ledger outcome is quota or waiting_quota is now written back with status `quota` (before: `refused`). pick_run selects --resume and --kick targets by status alone, so the discarded record is selected and stopped only at the ledger claim (lifecycle != active) - a later and less clear refusal than before. Nothing is launched, as far as the code shows. Trigger: A ledger row with outcome `waiting_quota` and no run.json, discarded with `c3 work --task <t> --discard --id <id>`; then `c3 work --task <t> --kick` (or `--resume`) without `--id` while another run is parked. Evidence: read-code: the new arm maps quota and waiting_quota to `quota`; the record is written with apply_state discarded; read-code: --resume wants [quota, timeout], --kick wants [waiting_quota, quota]; pick_run filters on the status only, not on apply_state; read-code: record_trusted_resume_claim_locked refuses a row whose lifecycle is not active; inferred: the selection happens and the launch is refused; not run. Verify: RC4. Remedy: Let pick_run skip records whose apply_state is discarded, or keep the synthesized status and put the ledger outcome into the record's error only.

### Prior findings

- F05-1 - fixed - `--record` is the long name of `--arena` (cli/work.rs:136) and `only_prints_records` (work.rs:203-207) covers it; the hook exits 141 (main.rs:191-192).
- F05-2 - fixed - confirm needs --yes or a terminal on stdin (cli/telemetry.rs:214).
- F05-4 - fixed - CHANGELOG.md:23-24: 'while the telemetry is on'.
- F05-5 - fixed - discard_trusted_only maps quota and waiting_quota to `quota` (isolate.rs:6406); discarded, it counts as no-answer (arena.rs:218-220, 245-247).
- F05-6 - fixed - Heard::answer filters by garbles_a_line (telemetry/lines.rs:31).
- F06-1 - fixed - Same as F05-1; --recommend and --board-read are in only_prints_records too.
- F06-2 - fixed - docs/work-mode.md:363 and CHANGELOG.md:33-35 name the applied case.
- F06-3 - fixed - explain.rs:133-136 appends hosts.md to the printed skill.
- F06-4 - fixed - The reason names no-answer runs (arena.rs:671-675) and the JSON carries no_answer (arena.rs:496-498).
- F06-5 - fixed - The test asserts 141 (c3-cli/tests/arena.rs:454); with SIGPIPE ignored by the runtime and no unix_sigpipe attribute in main.rs, only the hook gives it.
- F06-6 - still-open - By design and unchanged in this delta: the post-worker check still runs only for `done`; workers.md:23-25 now tells the operator to read what a broken-off run left and to discard as bad_code when it is bad. A worker that breaks off three times with unread work stays at no judged run.
- F08-1 - fixed - READER_GONE is 141 (main.rs:166, 192); --status forms are in only_reads.
- F08-3 - fixed - work_was_judged_bad uses tampered_by_worker without the 30-day window (arena.rs:226); the test covers 31 days (arena.rs:1236-1237). The escalation counter stays windowed.
- F08-4 - fixed - c3 doctor without --fix is in only_reads (main.rs:175); DoctorArgs has no other writing flag. Residual: `c3 router priors status` is still Refused in a child (router.rs:26-28) and still ends 101.
- F08-6 - fixed - The shown payload goes through plain_to_the_eye (complaint.rs:106, 177-190), with a test.
- F08-7 - fixed - Wording fixed (consult/SKILL.md:270-271). The prompt on a pseudo-terminal stays by design; the session-start hint (hook/mod.rs:1039) still spells `c3 suggest "<text>"` without --yes.
- F08-8 - fixed - shown_entry (mimo.rs:1150) and one_line_capped (maintain/mod.rs:607) use garbles_a_line; the remaining is_control() uses are validators, not display.
- F09-1 - fixed - has_result names done and check_failed only (arena.rs:212-234); waiting_quota put away as superseded gives (0, 0, 1), asserted (arena.rs:1250-1252). A ledger-only quota record keeps `quota` (isolate.rs:6406).
- F09-2 - still-open - By choice: `c3 work --wait` and `c3 consult --wait` are Refused in a child, so not in only_reads, and still end 101 with a panic text. The CHANGELOG now names forms, but 'the status and list forms' still reads over them.
- F09-3 - fixed - Same as F08-8.
- F09-4 - still-open - Narrower, not closed: under --task-kind the kind's numbers are used only when the kind has 3 judged runs or a tampered one (arena.rs:521-534, MIN_EVALUATED_FOR_ESCALATION); the reason naming no-answer runs is printed only with 0 judged runs (arena.rs:671), so it still shows the model's overall count. No test covers --task-kind with the reason. RC5.
- F09-5 - fixed - CHANGELOG.md:25-27 and coordinate/SKILL.md:23-24: 'in Claude Code ... as its vendor says; other hosts and providers differ'.
- F09-6 - fixed - consult/SKILL.md:270-271: 'Without --yes and without a terminal'.

## Verdict: HOLD

The blocker F09-1 is closed, but the delta's own new test cannot pass (no rule of redact matches its key string) and the promised key refusal misses sk-proj- and sk-ant- keys, so the suite cannot be green on this commit.

### Blockers

- **F11-1** `crates/c3/src/cli/telemetry.rs:691`, `crates/c3/src/cli/telemetry.rs:77`, `crates/c3/src/pack/redact.rs:189`, `CHANGELOG.md:22` - The new unit test cannot pass: no rule of pack::redact matches its key string `OPENAI_API_KEY=sk-proj-a1B2...` (unquoted), so complaint_text returns Ok and unwrap_err() panics - the suite is red on 03e5b8b. The same gap means the advertised refusal does not hold for the usual hyphenated key formats (sk-proj-..., sk-ant-api03-...) outside quotes: the OpenAI rule is `sk-[a-zA-Z0-9]{32,}` and stops at the hyphen after proj or ant. Verify: RC1: `cargo test -p c3 --lib a_text_is_taken_whole_or_refused` - a panic `called Result::unwrap_err() on an Ok value` confirms it. RC3 settles the second part. Remedy: Widen the service rule behind the openrouter one, anchored so task-/risk-/desk- do not match (e.g. `\bsk-[A-Za-z0-9]{2,12}-[A-Za-z0-9_-]{16,}`), with redact tests for sk-proj- and sk-ant-; or change the test to a key the scanner knows and narrow the CHANGELOG sentence. Name the kind in the refusal.
- **F09-1** (prior, fixed) `crates/c3/src/work/arena.rs:212` - `push_kind`'s no-result arm names only the literal status `quota`. A run parked on its usage limit is recorded as `waiting_quota`, and `--discard` leaves that status untouched (it sets `apply_state` and `arena.discard_reason` only), so `--discard-reason superseded` on a parked run whose alarm died makes `discard_blames_the_work` true: the run is counted as judged and as rework in `c3 work --record`, and three such discards let `--recommend` pass over the worker. That is the count 0.2.28 says no longer happens (no regression against 0.2.27, which counted every such run). Secondary, same family: a ledger-only record (run.json missing or unfinished) whose ledger outcome is `quota` or `waiting_quota` is still synthesized as `refused`, so its discard counts as neither judged nor no-answer, though the CHANGELOG says a spent quota is shown as no-answer.

### Unproven scenarios

- The CI result of 03e5b8b: finding #1 is inferred from the regexes of redact, not from a run.
- That `c3 doctor` prints nothing to stderr before its first stdout line in the pipe test's environment (the test asserts an empty stderr).
- The Windows side of the 141 path (ERROR_NO_DATA and ERROR_BROKEN_PIPE are matched by reader_is_gone; not run).
- That --resume and --kick on a ledger-only record synthesized as `quota` stop at the ledger claim and launch nothing (finding #3; not run).
- The end-to-end `c3 suggest` tests (c3-cli/tests/suggest.rs) after plain_to_the_eye; the file was only grepped.
- That a text with an sk-proj- or sk-ant- key reaches `c3 suggest` unquoted in practice (assumed).

### First-run checklist (observable)

- [ ] CI on 03e5b8b, Linux and Windows: a_text_is_taken_whole_or_refused (red until finding #1 is fixed) and a_reader_that_has_gone_is_no_error (141 and an empty stderr for arena, work --record and doctor).
- [ ] In a repository with records: `c3 work --record | head -n 1; echo ${PIPESTATUS[0]}` prints 141 with no stderr line; the same for `c3 arena`, `c3 doctor` and `c3 work --task <t> --status`. Without a pipe `--status` still answers 0, 1 or 2.
- [ ] A run parked on a quota and put away as superseded: `c3 work --record --json` counts it under no_answer and not under evaluated_runs; `c3 work --recommend --json` carries no_answer on every candidate.
- [ ] `printf 'y\n' | c3 suggest 'text'` without --yes: the payload, `Not sent.`, the --yes hint, exit 0, and no POST at the intake.
- [ ] `c3 suggest` of a text holding U+202E, stdin not a terminal, no --yes: the shown text holds backslash-u202e and nothing raw; after finding #1 is fixed, a text with an sk-ant- key is refused with exit 2.
