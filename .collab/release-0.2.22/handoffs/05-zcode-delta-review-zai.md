# Handoff 05 - GLM (zcode): delta-review-zai

Date: 2026-12-16 12:15 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: e78504e2-0726-466d-bd37-e2db78e4b63f.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f715472726424bf198dccf5f0a4660e8.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-5a0667f4ebeb46baafe3e75487086b9f` of HEAD fe803b760877a071ad4547544775f30f3486e9a7 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage zai :: GLM-5.4 in this task's ledger; other lineage(s): openai :: gpt-6.3-astra, gemini :: gemini-4-neon-high [agy]). Result thread: `sess_77c4adb2-1d02-4505-9b6d-7b80a26edfad` (source: events).
Brief: `.collab/release-0.2.22/handoffs/04-claude-delta-1.md` (sha256 26ba25211fc8). Reviewed: fe803b7, base fe803b760877a071ad4547544775f30f3486e9a7, tree sha256 2d2aa6e5c1bb, 0 changed files.
Bridge outcome: usable reply. Wall time: 1589.2 s. Tokens: in 5195791 (cached 4708288), out 79669, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All 12 fixed findings hold in the code as far as reading shows; what remains are two low-probability ways the new reservation outlives its holder and four notes, none of which lets an unearned pass or apply through. Findings: 0 blocker, 0 major, 2 minor, 4 note (F05-1..F05-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/05-zcode-delta-review-zai.reply.json`.
Raw event stream: `handoffs/05-zcode-delta-review-zai.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** Nothing was run; this is reading only. Read: the brief, the whole patch, `own_changes.rs` whole, the 13 findings and the code the delta leans on (tamper detection, tree comparison, pid liveness, `compute_isolated_changed`, `run_check_cmd`, `discard_run`, the `apply_run` gate, `fingerprint_git_admin`). Not read: end-of-run paths of `work/mod.rs`, `work_isolate.rs` outside the diff.

### 1. The fixed findings

- **F02-1, F03-1** hold: the worktree is compared with the ledger before and after the check; else the check is not run or not kept.
- **F02-2** holds: the plain `--apply` prints the finishing command.
- **F02-3, F03-4** hold: `mirror` completes the record from the ledger.
- **F03-2** holds for the ledger; `run.json` can stay behind for good after a crash before the mirror of a **failed** check (#5).
- **F03-3** holds; what is left is #1.
- **F03-5** holds: `note_changes` is the only writer of the ledger's list.
- **F02-4, F03-8, F03-9** hold. **F03-7** holds for the Claude journal only (#4).

### 2. The reservation

Two lock-outs are not listed. (#1) A dead holder whose pid now belongs to a process whose start time reads empty stays `is_running()`: confirmation and `--discard` both refuse, with no override. (#2) In a linked worktree the digest holds `wt-admin/index`, so an index refresh or a background fetch between kill and retry gives `<interrupted-check>` with no edit. Twice: only the orphan of a killed C3, and a result that was not kept - both listed.

### 3. An unearned pass or apply

None found. `live_digest` covers everything `detect_live_tamper` compares, so a takeover happens only over an unchanged checkout; hits, drift and a refused state each keep a pass out of the ledger.

### 4. The mirror

One value: `ended`, the time of the confirmation (#3). The older F06-2 record (`exit_code: Some(0)`, `log_path` of `check.log`) is now reached also when `check.log` was never written. #6 is a text untrue in one case.

## Requested checks

- **RC1** (#1; repository root; workspace-write; 10 min) in `tests_own.rs`: copy `a_running_check_of_a_confirmation_holds_the_run` with the test process's pid, another `owner_start` and hook `CODEX_CONSULT_TEST_START_UNREADABLE=<pid>`; `cargo test -p c3 --lib`. Settled if `discard_run` refuses with `runs its check`.
- **RC2** (#2; repository root; workspace-write; 20 min) in `work_isolate.rs`: a linked-worktree `IsoEnv.repo`; the unchanged branch of `own_changes_an_interrupted_check_is_taken_up_only_over_an_unchanged_checkout` with `touch app.txt` and `git status` between kill and retry (`cargo test -p c3-cli --test work_isolate`). Settled if the retry says `was interrupted`.
- **RC3** (#4; repository root; workspace-write; 5 min) in `host.rs`: assert `last_model_in_transcript_tail` gives `None` for a MODEL line without `model` after one naming `haiku-5` (`cargo test -p c3-core --lib`). Settled if it gives `Some(haiku-5)`.
- **RC4** (#5; repository root; workspace-write; 15 min) end the process at race point `work-own-changes-settled` in the `town_log_fail` branch of `own_changes_an_unwritable_check_log_loses_nothing`, then `c3 work --task town_log_fail --id <id> --status` and `--apply`. Settled if `--status` shows the old status and `--apply` says `its --check failed`.

---

### Findings

- **F05-1** [minor] `crates/c3/src/work/isolate/own_changes.rs:49`, `crates/c3/src/work/isolate/own_changes.rs:611`, `crates/c3/src/work/isolate/reconcile.rs:53`, `crates/c3/src/liveness/proc.rs:157`, `crates/c3/src/liveness/proc.rs:1391`, `crates/c3/src/liveness/proc.rs:1576` - A reservation left by a dead holder reads as running for as long as its pid belongs to a process whose start time cannot be read. `--apply --own-changes` refuses with 'its check runs already' and `--discard` refuses with 'runs its check for --own-changes'; nothing clears it and no flag overrides it, so the run can neither be confirmed nor discarded through C3 - a lock-out the brief does not list. Trigger: C3 is killed during a confirmation's check; before the retry its pid is reused by a process that denies the start-time query (access denied on Windows: a protected or another session's process), by a process of another user where /proc hides pids (hidepid on Linux), or by any process on a host without /proc, where the start time is always empty. Evidence: read-code: OwnCheck::is_running is is_owner_alive(owner_pid, owner_start) and nothing else.; read-code: pid_alive returns false for a differing start time only when both the recorded and the live start time are non-empty; an empty one on either side ends in true.; read-code: Windows: OpenProcess failing with ERROR_ACCESS_DENIED gives Some(empty), by design never 'gone'. Linux: a pid /proc cannot show gives Some(empty); without /proc every start time is empty.; read-code: A holder that reads as running refuses the second confirmation.; read-code: discard_run refuses through live_coordinator while own_check reads as running; own_check is written in only two places (reserve_check, settle) and nothing else clears it. Verify: RC1: a reservation that names a live pid with a start time that is deliberately made unreadable still refuses discard_run. Remedy: In OwnCheck::is_running use pid_identity: Unknown counts as running only when the image name of the pid is c3's own executable (process_info gives the name). Or let --discard through a reservation whose identity is Unknown.
- **F05-2** [minor] `crates/c3/src/work/isolate/own_changes.rs:65`, `crates/c3/src/work/isolate/own_changes.rs:617`, `crates/c3/src/work/isolate.rs:440` - The takeover test is stricter than 'the checkout is as it was before the check'. In a checkout that is a linked worktree the digest contains wt-admin/index, so a stat-cache refresh of the index ends in <interrupted-check>; in every checkout a background git fetch does the same through refs and packed-refs. Neither is an edit, and the run can then never be confirmed. Trigger: The coordinator works in a linked worktree; C3 is killed during the check; an IDE runs git status on a stat-dirty file, or autofetch runs, before the retry. The same change during the worker's run is only a listed path that can be confirmed. Evidence: read-code: When --git-dir differs from the common dir (a linked worktree), fingerprint_git_admin adds wt-admin/HEAD, wt-admin/config and wt-admin/index.; read-code: live_digest hashes base_commit, content_sha256 and every git_admin and live_modes entry.; read-code: A dead holder whose digest differs gets <interrupted-check>, which never_confirmable refuses for good.; assumed: git status rewrites the index's stat cache when stat information is stale, and git fetch writes under refs and packed-refs; neither was produced here.; assumed: The test changes only other.txt between kill and retry; IsoEnv's repository looks like a plain one, and nothing touches the index. Verify: RC2: a linked-worktree checkout and an index refresh alone between the kill and the retry. Remedy: Leave wt-admin/index out of the takeover digest (it carries no content), or name the index refresh and a fetch among the known cases in the brief and docs/work-mode.md.
- **F05-3** [note] `crates/c3/src/work/isolate/own_changes.rs:375`, `crates/c3/src/work/isolate/own_changes.rs:387` - The mirror writes two things the ledger does not hold. `ended`: when run.json never heard of the end, it is set to the time of the confirmation. And the F06-2 record: a passed CheckRecord with exit_code Some(0), duration_ms 0 and log_path check.log, which is now reached also when check.log was never written, so the path names a missing or older log. Trigger: Ledger final, run.json still running or died, and a confirmation completes it. Or: settle wrote the ledger, check.log could not be written or C3 died before it, and the finishing command takes the F06-2 block. Evidence: read-code: When the record is pending or died and differs from the ledger's outcome, ended is filled with iso_now at the time of the mirror.; read-code: TrustedRunRecord has started and no end time.; read-code: The F06-2 block writes the passed CheckRecord with exit_code Some(0), duration_ms 0 and log_path check.log whenever run.json does not know the passed check.; read-code: settle goes on without check.log when it cannot be written; a crash after edit_row leaves it unwritten too.; read-code: passed is status.success(), so exit code 0 is implied by the ledger. Verify: In a_run_json_that_never_heard_of_the_end_is_completed_from_the_ledger, assert rec.ended and compare it with the time of the call. Remedy: Record the end time in the ledger when the run ends and mirror it; when check.log was not written, write an empty log_path in the F06-2 block too.
- **F05-4** [note] `crates/c3-core/src/host.rs:545` - F03-7 is fixed for the Claude journal only. In the Antigravity transcript a latest line with source MODEL and no string model still yields an earlier turn's id. Trigger: The last MODEL line of the tail has no model field or a non-string one, after a MODEL line that names another model. Evidence: read-code: The transcript closure returns None for a MODEL line whose model is absent or not a string.; read-code: last_model_in_tail goes on to the previous line when pick returns None; only a Some(model) that is invalid ends the search.; assumed: That a MODEL line without a string model occurs was not checked. Verify: RC3. Remedy: As the Claude closure does: return Some(model) for every MODEL line with unwrap_or_default, so an empty id ends the search without a model.
- **F05-5** [note] `crates/c3/src/work/isolate/own_changes.rs:484`, `crates/c3/src/work/isolate/own_changes.rs:740`, `crates/c3/src/work/isolate.rs:5165` - After C3 dies between settle's ledger write and the mirror of a check that FAILED, run.json keeps the earlier state for good (done with the check skipped, or check_failed with stop_reason tampered): every later --own-changes refuses in refuse_unless_confirmable before any mirror, and the plain --apply only returns the refusal. --status and the arena then read a state the ledger does not hold. Trigger: A confirmation's check fails, and C3 is killed after edit_row and before the mirror in settle, or run.json cannot be written then. Evidence: read-code: failed writes outcome check_failed and check_passed false to the ledger in one edit_row.; read-code: run.json is mirrored only after that write.; read-code: Every later --own-changes refuses on never_confirmable before a mirror.; read-code: The plain --apply only returns the refusal. Verify: RC4. Remedy: When the only reason to refuse is a final ledger outcome that run.json is behind, mirror first and refuse after.
- **F05-6** [note] `crates/c3/src/work/isolate/own_changes.rs:262`, `crates/c3/src/work/isolate/own_changes.rs:490` - tampered_refusal prints 'C3 ended before it had written that down everywhere' whenever !tamper_blocks(row), also when ledger and run.json are complete and only the code given is wrong: refuse_unless_confirmable appends that text to 'is not the code'. Trigger: A confirmed run whose --apply was refused for another reason; the coordinator repeats the command with a mistyped code. Evidence: read-code: The text is returned whenever !tamper_blocks(row), without looking at confirmation_unfinished.; read-code: A wrong code appends tampered_refusal to the refusal. Verify: At the end of the 04-r block of a_crash_between_ledger_and_run_json_is_made_good_by_the_next_confirmation, call apply_run with code 000000000000; the error carries the text for a run that is fully written. Remedy: Use that text only when confirmation_unfinished(row, rec); otherwise print the ordinary command.

### Prior findings

_(none)_

## Verdict: ACCEPT

All 12 fixed findings hold in the code as far as reading shows; what remains are two low-probability ways the new reservation outlives its holder and four notes, none of which lets an unearned pass or apply through.

### Blockers

_(none)_

### Unproven scenarios

- No command was run: the test counts (66, 258, 35) and the CI result are the brief's word.
- Finding #2 rests on reading fingerprint_git_admin and on git's index refresh and fetch behaviour; no linked-worktree checkout was observed.
- Finding #1's access-denied and hidden-pid readings are read from liveness/proc.rs, not produced on a machine.
- Rows of a version before verified_fingerprints existed, if any are still unapplied, would fail holds_verified_output on every path; whether such rows can exist was not checked.
- Hosts without /proc (macOS) were examined only through the blank start time.

### First-run checklist (observable)

_(none)_
