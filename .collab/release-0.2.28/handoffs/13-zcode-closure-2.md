# Handoff 13 - GLM (zcode): closure-2

Date: 2026-12-27 05:34 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 21 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 39 for -Provider zai (nothing applied).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 26de44ad-3a49-4205-b6e3-b1b857910e03.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-1e82fa63958c4ef09c0791837b154eac.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-ebe0eac883244eed86dbf99cc122aafd` of revision cd14efea956c41ffdb1353ba0ca9290e8ecd659b (--rev HEAD; removed after the run).
Parent thread: (none - new thread). Result thread: `sess_7d44dda3-f56b-4fd4-b41d-b99f09a40298` (source: events).
Brief: `.collab/release-0.2.28/handoffs/12-claude-closure-2.md` (sha256 19ca5353a654). Reviewed: cd14efe, base cd14efea956c41ffdb1353ba0ca9290e8ecd659b, tree sha256 117d9e1f0c35, 0 changed files. Live HEAD at launch: cd14efea956c41ffdb1353ba0ca9290e8ecd659b.
Bridge outcome: usable reply. Wall time: 617.3 s. Tokens: in 1517840 (cached 1418624), out 45797, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The redactor now matches the four advertised key forms behind a word boundary and leaves the look-alikes, the test that was red has a matching rule, and F11-2 and F11-3 hold in code and text; the delta brings only an unformatted line, a missing test and two loose words, none blocking. Findings: 0 blocker, 0 major, 3 minor, 3 note (F13-1..F13-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/13-zcode-closure-2.reply.json`.
Raw event stream: `handoffs/13-zcode-closure-2.events.jsonl`.
Verbatim reply follows.

---

## Closure 2 (release 0.2.28): acceptance

**Verdict: ACCEPT.** The blocker is closed by reading, F11-2 and F11-3 hold in code and in text, and the delta adds no defect of its own. It brings one unformatted line, a filter without a test and two loose words (findings #1 to #5, none blocking); #6 is an older limit, written down.

### 1. F11-1 (blocker): closed

- `crates/c3/src/pack/redact.rs:187-203`: `anthropic-key` is `\bsk-ant-[a-zA-Z0-9_-]{20,}`, placed before `openai-key` = `\bsk-(proj|svcacct|admin)-[a-zA-Z0-9_-]{20,}` or the old `sk-[a-zA-Z0-9]{32,}`. The whole match is replaced, and the random part may hold `-` and `_`, as today's keys do.
- The word boundary carries the look-alike test. In `the-task-proj-...` the `s` follows a letter, so nothing starts there; `sk-projection-...` has no hyphen after `proj`; `sk-ant-hill` is too short. I traced the thirteen rules and the entropy pass over that test line: none fires, so the count 0 holds.
- The test that was red (`crates/c3/src/cli/telemetry.rs:691-696`): `sk-proj-` and 48 characters now match `openai-key`, `complaint_text` refuses, `unwrap_err()` holds.
- The same `scan` serves the packs, the commit gate (`crates/c3/src/finish/secret_gate.rs:45`), `run.json`, `report.md` and `diff.txt` (`crates/c3/src/work/mod.rs:3135`). Not `events.jsonl` (finding #3).
- Not run here (no shell): RC1, RC2.

### 2. F11-2: closed, one word missing

`docs/work-mode.md:363` names a `quota` put away, also while it waited, and `exhausted`. `crates/c3/src/work/arena.rs:216-222` counts exactly `died`, `timeout`, `exhausted`, `artifact_error`, and `quota` or `waiting_quota` when discarded or spent. `CHANGELOG.md:31-32` names spent and put away, not `exhausted` (finding #4).

### 3. F11-3: closed for the path the brief names, without a test

`crates/c3/src/work/mod.rs:4912` skips a record with `apply_state == "discarded"` whenever `quota` is wanted: `--resume` (`quota`, `timeout`) and `--kick` (`waiting_quota`, `quota`). `--tests --of` (`done`) is untouched. Both discard paths write that state after the ledger (`crates/c3/src/work/isolate.rs:6388-6441`, `6692-6707`), and the fallback `is_dead_parked_alarm` needs lifecycle `active` (`mod.rs:2442`), so a put-away run is not picked there either. With `--id` the old path stays (finding #5). No test covers the filter (finding #2).

### What the delta brings

- **#1 minor**: `redact.rs:354` is one line of about 148 characters; there is no `rustfmt.toml`, so `cargo fmt --check` should fail on it.
- **#2 minor**: the `pick_run` filter has no test.
- **#3 minor**: `CHANGELOG.md:51` says "a stored event"; `events.jsonl` is kept verbatim by design.
- **#4, #5 note**: `exhausted` is missing in the CHANGELOG; `--kick --id` on a put-away run that still reads `waiting_quota` prints "its sleeper will resume now".
- **#6 note**: the refusal of `c3 suggest` knows only the listed key shapes; a bare key of a provider outside them is sent. Older than this delta.

### Earlier findings

I checked all 24 earlier ids in the code at this revision; each is fixed as claimed: consent needs a terminal, a cut-off reader ends with 141 and never 0, `hosts.md` is printed by `--explain coordinate`, `no_answer` is per task kind in JSON and in the reason, the garble test sits in one function, the tamper judgment lost its 30-day window, a discarded `waiting_quota` run counts as no-answer, and the docs name applied work and call the cache figures the vendor's. F09-2 is fixed by naming the reading commands in the CHANGELOG: `c3 work --wait` and `c3 hook` still end with 101 and are no longer claimed.

### Not read, not run

No command was run. I read the four patch paths and the lines the findings name. Not read: `resume_once` beyond its refusal text, `launch_is_uncertain`, and the c3-cli tests beyond the three I cite.

## Requested checks

- **RC1** (read-only; repository root; 1 min): `cargo fmt --all -- --check`. Exit 0, or a diff naming `crates/c3/src/pack/redact.rs:354` (finding #1).
- **RC2** (workspace-write for `target/`; repository root; 10 min): `cargo test -p c3 --lib openai_key a_text_is_taken_whole_or_refused`. Both `ok`; no `called Result::unwrap_err() on an Ok value`.
- **RC3** (workspace-write; a scratch repository, the hub pointed at a loopback listener; 5 min): `c3 suggest --yes "it failed with sk-ant-api03-aB3-dE6_aB3-dE6_aB3-dE6_aB3"`. Refusal with `looks like a key`, exit 2, no POST on the listener.
- **RC4** (workspace-write; a scratch repository with a run parked on a quota; 15 min): `c3 work --task t --discard --id <id> --discard-reason superseded`, then `c3 work --task t --resume` and `c3 work --task t --kick` without an id, then `--kick --id <id>`. The two without an id refuse with `no work run in state`; with the id: `its sleeper will resume now` (finding #5).

---

### Findings

- **F13-1** [minor] `crates/c3/src/pack/redact.rs:354` - The new look-alike assertion is one line of about 148 characters. The tree has no rustfmt.toml, so rustfmt's width is the default 100 and it rewrites this line; `cargo fmt --check`, the first step of the build checklist, should fail on it. Trigger: `cargo fmt --all -- --check` on this revision. Evidence: read-code: One `assert_eq!(redact("..."), 0)` line of about 148 characters holding a string literal of 111 characters.; read-code: No file: rustfmt runs with its default max_width of 100.; assumed: Not run: this consultation has no shell. Verify: Run `cargo fmt --all -- --check` in the repository root: exit 0, or a diff that names crates/c3/src/pack/redact.rs:354. Remedy: Run `cargo fmt` (or wrap the assertion as rustfmt does) before the release commit.
- **F13-2** [minor] `crates/c3/src/work/mod.rs:4912` - The new `pick_run` filter (a put-away run is not picked for `--resume` or `--kick` without an id) has no test. A later change to `want` or to the filter can bring F11-3 back without a red test. Trigger: Any refactor of pick_run, pick_resumable or the want lists of --resume and --kick. Evidence: read-code: The filter is new in this patch; no test in the module calls pick_run or pick_resumable.; read-code: A search of the tests for `--discard` within 900 characters of `--resume` or `--kick` finds only an uncertain-launch case and a `--status` beside a mode; no test discards a parked run and then resumes or kicks without an id. Verify: RC4: discard a parked run, then run `c3 work --task <t> --resume` and `--kick` without an id and read the refusal. Remedy: Add an integration test next to the r10/r11 cases: start a run that parks, `--discard --id`, then `--resume` and `--kick` without an id both refuse with `no work run in state` and start nothing.
- **F13-3** [minor] `CHANGELOG.md:51`, `crates/c3/src/work/mod.rs:3133` - The new CHANGELOG bullet says such a key 'passed into a reviewer's pack, a stored event or a commit'. A work run's `events.jsonl` - the stored events of the work-mode docs - is kept verbatim and never sees the redactor, by design (F89-5); the telemetry module has no redact call either. The rules serve packs, the commit gate, run.json, report.md and diff.txt. Trigger: A worker's raw stream holding an sk-proj- key: it is stored as it is in events.jsonl, before and after this change. Evidence: read-code: `sanitize` passes run.json, report.md and diff.txt through the redactor; the comment says `events.jsonl` does NOT - it is the child's raw stream, retained verbatim.; read-code: No match.; read-code: The commit gate scans with crate::pack::redact::scan. Verify: Put a line with `sk-proj-` and 24 mixed characters into a worker's output and read the run's events.jsonl: the key is there unchanged. Remedy: Name the places in the CHANGELOG (a reviewer's pack, the commit gate, a stored run.json, report.md or diff.txt) or leave 'a stored event' out.
- **F13-4** [note] `CHANGELOG.md:31` - The CHANGELOG entry for 0.2.28 names a quota that is spent or put away but not `exhausted`, which the code counts as no-answer and docs/work-mode.md:363 now names (old records). The brief says both texts name it. Trigger: Read CHANGELOG.md:31-35 beside docs/work-mode.md:363 and arena.rs:217. Evidence: read-code: `died`, `timeout`, `artifact_error` and a `quota` that is spent or put away; `exhausted` is in no line of the 0.2.28 entry.; read-code: `exhausted` is counted as no-answer. Verify: `grep -n exhausted CHANGELOG.md`: no hit above line 60. Remedy: Add `exhausted` (old records) to the list at CHANGELOG.md:31.
- **F13-5** [note] `crates/c3/src/work/mod.rs:4762`, `crates/c3/src/work/mod.rs:4892` - With an `--id`, `pick_run` returns before the new filter, and `--discard` leaves the status untouched, so `c3 work --task <t> --kick --id <id>` on a put-away run that still reads `waiting_quota` writes `.kick`, prints 'its sleeper will resume now' and exits 0, although nothing will resume (the ledger is `discarded`). The refusal at the claim is reached only for status `quota`. Older than this delta and outside F11-3's 'without an id'. Trigger: `c3 work --task <t> --kick --id <id>` after `--discard` of a parked run. Evidence: read-code: With an id the record is returned before the status and discard filters.; read-code: `sleeper_gone` needs `is_dead_parked_alarm`; for status `waiting_quota` the kick file is written and 'its sleeper will resume now' printed.; read-code: `is_dead_parked_alarm` requires lifecycle `active`.; read-code: The discard sets apply_state and the reason, writes the record, and leaves the status. Verify: RC4, last step. Remedy: In `do_kick` (and `do_resume_foreground`), refuse a record whose apply_state is `discarded`: 'the run was put away; start a new one'.
- **F13-6** [note] `CHANGELOG.md:22`, `crates/c3/src/cli/telemetry.rs:77`, `crates/c3/src/pack/redact.rs:166` - `c3 suggest` refuses a text only when one of the listed shapes matches (OpenAI old and new, OpenRouter, Anthropic, Google, AWS, GitHub, Slack, npm, JWT, bearer, a quoted value under a key word). A bare key of a provider outside that list is shown and sent. CHANGELOG.md:50 limits the redactor bullet to OpenAI and Anthropic, but line 22 says 'A text that holds something like a key is refused' without a limit. Older than this delta. Trigger: `c3 suggest --yes "it failed with <a key of a provider whose shape has no rule>"`. Evidence: read-code: The thirteen rules; none for a key without one of the listed prefixes.; read-code: The one check of the text is redact(&text).1 > 0.; assumed: Not checked against their documentation. Verify: RC3 with a dummy key in the shape of the roster's main provider: see whether the refusal comes. Remedy: Add the shapes of the providers in the roster, or limit the sentence at CHANGELOG.md:22 as line 50 is limited.

### Prior findings

- F05-1 - fixed - `only_prints_records()` (cli/work.rs:203) feeds `only_reads` (c3-cli/src/main.rs:170-176); the CHANGELOG names the forms.
- F05-2 - fixed - Consent needs a terminal on stdin (cli/telemetry.rs:214); a piped y is none.
- F05-4 - fixed - CHANGELOG.md:23-24: the last line names the command 'while the telemetry is on'.
- F05-5 - fixed - isolate.rs:6406 maps a ledger quota or waiting_quota to status `quota`; arena.rs:218 counts a discarded one as no-answer.
- F05-6 - fixed - telemetry/lines.rs:31 filters with `garbles_a_line`.
- F06-1 - fixed - Same as F05-1.
- F06-2 - fixed - docs/work-mode.md:363 and CHANGELOG.md:35 name work that was applied as judged.
- F06-3 - fixed - consult/explain.rs:131-133 appends hosts.md; CHANGELOG.md:39 says so.
- F06-4 - fixed - `CandidateScore.no_answer` (arena.rs:631) and the reason 'N ended without an answer' (arena.rs:671-675).
- F06-5 - fixed - c3-cli/tests/arena.rs:450-455 closes the read end before the start and asserts 141, which only the hook gives.
- F06-6 - fixed - coordinate/workers.md:23-25 says to look at what the run left and to discard as bad_code when the work is bad.
- F08-1 - fixed - `READER_GONE` is 141, never 0 (c3-cli/src/main.rs:166); CHANGELOG.md:49 says 141.
- F08-3 - fixed - `work_was_judged_bad` uses the unwindowed `tampered_by_worker` (arena.rs:196-198, 226).
- F08-4 - fixed - `c3 doctor` without `--fix` is in `only_reads` (main.rs:175); the CHANGELOG names the reading commands.
- F08-6 - fixed - The shown payload goes through `plain_to_the_eye` (telemetry/complaint.rs:106, 177-190).
- F08-7 - fixed - consult/SKILL.md:270-271: 'Without --yes and without a terminal'.
- F08-8 - fixed - engines/mimo.rs:1150 and maintain/mod.rs:607 use `garbles_a_line`.
- F09-1 - fixed - arena.rs:218: `quota` or `waiting_quota` counts as no-answer when discarded or spent; a ledger-only quota is written back as `quota` (isolate.rs:6406).
- F09-2 - fixed - The CHANGELOG names the reading commands instead of every command that only reads; `c3 work --wait` and `c3 hook` still end with 101 and are no longer claimed.
- F09-3 - fixed - Same as F08-8.
- F09-4 - fixed - `effective_stats_for_candidate` returns `no_answer` from the same source as the kind's other numbers (arena.rs:514-537); JSON carries it.
- F09-5 - fixed - coordinate/SKILL.md:25-26: 'the vendor's figures; other hosts and providers differ'.
- F09-6 - fixed - Same as F08-7.
- F11-1 - fixed - By reading: redact.rs:187-203 matches the four forms behind a word boundary; the telemetry test's `sk-proj-` key now matches, so `unwrap_err()` holds. RC2 runs it.
- F11-2 - fixed - docs/work-mode.md:363 names a put-away quota and `exhausted`; CHANGELOG.md:31-32 names 'put away' only (finding #4).
- F11-3 - fixed - mod.rs:4912 skips a discarded record when `quota` is wanted; the fallback needs lifecycle `active` (mod.rs:2442). No test covers it (finding #2).

## Verdict: ACCEPT

The redactor now matches the four advertised key forms behind a word boundary and leaves the look-alikes, the test that was red has a matching rule, and F11-2 and F11-3 hold in code and text; the delta brings only an unformatted line, a missing test and two loose words, none blocking.

### Blockers

- **F09-1** (prior, fixed) `crates/c3/src/work/arena.rs:212` - `push_kind`'s no-result arm names only the literal status `quota`. A run parked on its usage limit is recorded as `waiting_quota`, and `--discard` leaves that status untouched (it sets `apply_state` and `arena.discard_reason` only), so `--discard-reason superseded` on a parked run whose alarm died makes `discard_blames_the_work` true: the run is counted as judged and as rework in `c3 work --record`, and three such discards let `--recommend` pass over the worker. That is the count 0.2.28 says no longer happens (no regression against 0.2.27, which counted every such run). Secondary, same family: a ledger-only record (run.json missing or unfinished) whose ledger outcome is `quota` or `waiting_quota` is still synthesized as `refused`, so its discard counts as neither judged nor no-answer, though the CHANGELOG says a spent quota is shown as no-answer.
- **F11-1** (prior, fixed) `crates/c3/src/cli/telemetry.rs:691` - The new unit test cannot pass: no rule of pack::redact matches its key string `OPENAI_API_KEY=sk-proj-a1B2...` (unquoted), so complaint_text returns Ok and unwrap_err() panics - the suite is red on 03e5b8b. The same gap means the advertised refusal does not hold for the usual hyphenated key formats (sk-proj-..., sk-ant-api03-...) outside quotes: the OpenAI rule is `sk-[a-zA-Z0-9]{32,}` and stops at the hyphen after proj or ant.

### Unproven scenarios

- No command was run in this consultation: the tests `openai_key` and `a_text_is_taken_whole_or_refused` are read as passing, not seen passing.
- rustfmt on crates/c3/src/pack/redact.rs:354 (finding #1).
- A real sk-proj- or sk-ant- key through a reviewer's pack and the commit gate end to end: only the rules and the call sites were read.
- `--resume` and `--kick` after a discard end to end: only pick_run, its fallback and do_kick were read.
- The window between the ledger update and the run.json write of `--discard` (isolate.rs:6704-6707): a C3 killed in between leaves status `quota` with no `discarded` state, which `--resume` without an id then selects as before the delta; a second `--discard` repairs it. Not exercised.
- The test run the brief reports (2412 passed, one known failure) was not repeated.

### First-run checklist (observable)

- [ ] `cargo fmt --all -- --check` exits 0 (redact.rs:354 is the line in question).
- [ ] `cargo test -p c3 --lib openai_key a_text_is_taken_whole_or_refused`: both `ok`, no `unwrap_err() on an Ok value` in the output.
- [ ] `c3 suggest --yes "it failed with sk-ant-api03-<24 mixed characters>"` against a loopback hub: stderr says `looks like a key`, exit 2, no POST arrives.
- [ ] The same with `sk-proj-`, `sk-svcacct-` and `sk-admin-`: four refusals, no request on the listener.
- [ ] A parked run, then `--discard --id`: `c3 work --task <t> --resume` and `--kick` without an id print `no work run in state` and start no process; `c3 work --record` lists the run under no-answer, not judged or rework.
- [ ] The release's full test output: only the known `branches` failure of the board's git.
