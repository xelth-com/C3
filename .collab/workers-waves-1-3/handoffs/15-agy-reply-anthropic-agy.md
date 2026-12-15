# Handoff 15 - Gemini (agy): reply-anthropic-agy

Date: 2026-12-14 06:06 local. Author: Gemini (agy) (model claude-opus-5-5-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: anthropic-agy :: claude-opus-5-5-high [agy] (provider from roster, model from roster; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (20 models).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: 3752bcbb-99b8-4a14-ad74-73ca8d6c2082.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `agy -p= --input-format stream-json --output-format stream-json --model claude-opus-5-5-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-71e8f55f563042228c4853a49e7a197d` of HEAD 128aa8b4154b7357ad00cafed854f7692d7bb780 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `1ce23860-eae2-45cc-b0dc-45e9896aed18` (source: events).
Brief: `.collab/workers-waves-1-3/handoffs/13-antigravity-workers-waves-1-3-remediation-r4.md` (sha256 e45b5eaefc11). Reviewed: 128aa8b, base 128aa8b4154b7357ad00cafed854f7692d7bb780, tree sha256 85c5c33df4ec, 0 changed files.
Bridge outcome: usable reply. Wall time: 437.9 s. Tokens: in 310278 (cached 2313757), out 35362, reasoning 0.
Engine turns: 1.
Warnings: agy's tool log names a writing tool (run_command), but its throwaway worktree is unchanged - reply kept.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s. Range: `0feb20f..128aa8b` - the range changes 12 files, 10660 lines (9887 insertions, 773 deletions).
Verdict: HOLD - Most of F12-1..F12-18 is addressed in the code, but one error path in the new prepared phase leaves a transaction that `--apply`, `--revert` and `--discard` all refuse, and the coordinator resume cap can be reset by editing `run.json`, so the result cannot be accepted yet. Findings: 1 blocker, 1 major, 4 minor, 3 note (F15-1..F15-9, tracked in `findings.json`). Structured reply: `handoffs/15-agy-reply-anthropic-agy.reply.json`.
Raw event stream: `handoffs/15-agy-reply-anthropic-agy.events.jsonl`.
Verbatim reply follows.

---

## Answers to the brief

The brief (`13-...-remediation-r4.md`) has **no numbered questions**. It is a fix summary plus test results. I answer the consultation itself: can `0feb20f..128aa8b` be accepted against F12-1..F12-18?

**Verdict: HOLD.** Most fixes are real and are covered by new tests:
- every run is registered in the ledger, and resume refuses unregistered runs (F12-1);
- each resume mode only accepts its own coordinator outcome (F12-2);
- the alarm re-authorizes before every attempt, and returns `tampered` (F12-3);
- `finalize_attempt_error` handles attempt errors in one place (F12-4);
- `open_child_root` replaces reopening by path (F12-5/6);
- hashes come from one read in apply, revert and compute (F12-7);
- the plan/journal transition table checks task, generation and base_head identity (F12-8/10);
- restore enforces mode and refuses a missing target (F12-11);
- delete staging uses an exclusive `create_dir` reservation (F12-12/13);
- special permission bits are refused (F12-14);
- sibling exemption requires an active applied plan (F12-15);
- ledger versions are checked and the empty-`collab_id` wildcards are gone (F12-16).

Two defects block acceptance:

1. **Blocker: a prepared transaction can get stuck for good.** `apply_run` does three steps in order:
   - saves the plan as `prepared` (isolate.rs:3073);
   - writes the journal in state `applying` (3074);
   - saves the plan again as `applying`, with a bare `?` and no cleanup (3086).

   If that last save fails, or the process crashes between 3074 and 3086, the pair is (`prepared`, `applying`). The validator accepts this pair, but no command recovers from it:
   - `--revert` only cancels `prepared` when there is no journal, and `is_recovery` ignores `prepared`, so it says "cannot revert";
   - `--apply` says "interrupted ... run --revert";
   - `--discard` refuses because the journal is `applying`.

   No live file has been touched at that point, so this should be a clean cancel. Today the only way out is hand-editing the private ledger.

2. **Major: the resume cap can be reset from `run.json`.** `claim_resume` computes `n` from `run.json` `quota.resumes` (mod.rs:1828-1853). `record_trusted_resume_claim` then **overwrites** the ledger's `attempt` and `resumes` with `n`, without checking that it is `row.resumes + 1` and without re-checking the cap or outcome under the lock. If something resets `quota.resumes` in `run.json`, the coordinator counter drops with it, so the cap check in `resume_env_with_prompt` never trips. The cap check is also skipped completely when `trusted.max_resumes == 0`, for example on v2 rows that predate this field.

Smaller issues (see the findings):
- resume, alarm and `--kick` still reopen the run by path after selecting it by handle (`rec_root.path()`), and `.kick` is written with `std::fs::write`;
- the overlay hash in `create_worker_worktree` still uses the path-based `store_blob`, separate from the handle read;
- the lock order is reversed: `claim_resume` takes admission then repo, while apply/revert/discard take repo then admission. Both locks time out at 10 s, so this causes spurious failures under contention, not a deadlock;
- a revert of a run already in (`rolled_back`, `rolled_back`) returns success without doing anything;
- after upgrade, existing ledgers without `version`, v2 rows with an empty `collab_id`, and older live runs not in the ledger now fail closed;
- `hash_bytes_for_path` writes all of stdin before reading stderr, and starts one git process per file.

The brief's test numbers (1616 passed) are the author's claim. I did not reproduce them.

**Process disclosure:** by mistake I called `run_command` twice with a harmless `echo` (no repository access, no changes). Everything else was read-only file reading.

**What I did not read:**
- `isolate.rs` outside the diff hunks, except the discard lines 3840-3880, lines 3020-3100 and the lock/ledger code at 560-700;
- the internals of `contain.rs` (`exchange`, `settle_displaced`, `place_displaced`);
- the bodies of `register_trusted_run`, `detect_live_tamper`, `store_blob` and `eff_max_resumes`;
- the test helpers in `work_isolate.rs`.

## Requested checks

- **RC1** (finding #1): in the repo root (workspace-write, temporary test only), copy the `tr4_prep` setup in `r4_rc2`. Also write `.apply-backup/journal.json` (version 2, state `applying`, entries matching the plan, correct task/generation/base_head) while the ledger `tx_plan.phase` is `prepared`. Then run `c3 work --task tr4_prep --revert`, then `--apply`, then `--discard --discard-reason <valid>`. **Settles it:** if all three exit non-zero and `.apply-backup` remains, the deadlock is confirmed. Budget: 15 min.
- **RC2** (finding #2): workspace-write test. Start an isolated run whose launcher always hits quota, with `--max-resumes 1`. Run `--resume` once (quota again). Set `quota.resumes=0` and `exhausted=false` in `run.json`, then run `--resume` again. **Settles it:** if the launcher runs a second time and the ledger row shows `resumes==1`, the cap is bypassable. Budget: 15 min.
- **RC3** (finding #3): read-only, `rg -n "fn eff_max_resumes|max_resumes: 0|max_resumes == 0" crates/c3/src/work/mod.rs`. **Settles it:** shows whether 0 means "no resumes" or "unlimited". Budget: 2 min.
- **RC4** (finding #5): read-only, `rg -n "fn store_blob" -A 25 crates/c3/src/work/record.rs`. **Settles it:** shows whether it hashes by path. Budget: 2 min.
- **RC5**: workspace-write, rerun the brief's exact `cargo fmt`, `clippy` and `test` commands on both Windows and Linux. **Settles it:** whether the counts match 1616/0, and whether the `#[cfg(unix)]` mode and exchange tests ran. Budget: 40 min, not beside an LTO build.

---

### Findings

- **F15-1** [blocker] `crates/c3/src/work/isolate.rs:3086`, `crates/c3/src/work/isolate.rs:3074`, `crates/c3/src/work/isolate.rs:3861` - If the second `set_trusted_tx_plan` (prepared to applying) fails, or the process crashes after the journal is written but before that call, the plan is left as `prepared` and the journal as `applying`. `validate_journal_against_plan` accepts this pair, but no command recovers from it. `revert_run` only cancels `prepared` when there is no journal, and `is_recovery` only covers applying/reverting, so it returns "cannot revert". `apply_run` returns "interrupted ... run --revert". `discard_run` refuses because the journal is `applying`. No live file has been touched in this window, so a safe cancel exists but is not implemented. Trigger: The ledger write fails at isolate.rs:3086 (lock busy for more than 10 s, disk or permission error), or the process is killed between the journal write and the phase update. Evidence: read-code: The plan is saved as prepared, then the journal is written with cleanup on failure, then `set_trusted_tx_plan(...applying)?` runs with no cleanup.; read-code: Cancel only happens when phase is prepared AND there is no journal. `is_recovery` matches applying|reverting only. `eligible_applied` requires phase applied. Otherwise it returns Err("cannot revert").; read-code: discard_run refuses a journal in state applying|applied|reverting.; read-code: The pair ("prepared","applying") is explicitly accepted. Verify: Run RC1: put the ledger in tx_plan.phase=prepared with a matching v2 journal in state applying, then run --revert, --apply and --discard; all three exit non-zero. Remedy: Handle (prepared, journal=applying) as a cancel in revert_run, apply_run and discard_run: check that the live state matches pre_live for every entry, then remove the journal and backups, then clear tx_plan. Or treat `prepared` as `is_recovery`. Also run the same cleanup when the call at line 3086 fails. Add a regression test.
- **F15-2** [major] `crates/c3/src/work/mod.rs:1828`, `crates/c3/src/work/mod.rs:1843`, `crates/c3/src/work/isolate.rs:1192` - The coordinator resume counter is not owned by the coordinator. `claim_resume` computes `n = run.json quota.resumes + 1`, and `record_trusted_resume_claim` overwrites the ledger's `attempt` and `resumes` with `n`. It does not check that `n == row.resumes + 1`, and it does not re-check `resumes < max_resumes` or the allowed outcome while holding the repo lock. Resetting `quota.resumes` (and `exhausted`) in `run.json` therefore resets the ledger counter, and the cap check (`trusted.resumes >= trusted.max_resumes`) never trips. F12-2's cap is bypassable. Trigger: A worker or any other writer to `.collab/<task>/work/<id>/run.json` sets `quota.resumes` to 0 between resumes. Evidence: read-code: `resumes` comes from rec.quota (run.json); n = resumes + 1 is passed as both new_attempt and new_resumes.; read-code: Checks tampered, lifecycle and tx_plan only, then assigns row.attempt, row.resumes and row.outcome directly.; read-code: The cap check reads trusted.resumes, which is the value derived from run.json. Verify: Run RC2, then read the ledger row: it shows resumes==1 after more than one real resume. Remedy: Inside `record_trusted_resume_claim`, under the repo lock, require `row.resumes == expected` and set `row.resumes += 1`. Re-check the mode outcome and `row.max_resumes` there too. Compute `n` from the ledger, not from run.json.
- **F15-3** [minor] `crates/c3/src/work/mod.rs:2640` - The coordinator cap is skipped when `trusted.max_resumes == 0`: the check is gated on `trusted.max_resumes > 0`, and `ResumeEnv.max_resumes` then falls back to `eff_max_resumes_rec(o, rec)`, which comes from options and the mutable record. v2 ledger rows registered before this change get serde default 0, so those runs have no coordinator cap. Trigger: A v2 ledger row written before LEDGER_VERSION 3, or a run whose effective max_resumes is 0. Evidence: read-code: `trusted.max_resumes > 0 &&` gates the refusal; with 0 it uses eff_max_resumes_rec.; assumed: I did not read whether 0 means 'no resumes' or 'default'. Verify: RC3: rg -n "fn eff_max_resumes" crates/c3/src/work/mod.rs and read its 0 handling. Remedy: Treat 0 or a missing value as an explicit policy (either refuse, or a fixed default stored at registration). When migrating v2 rows, fill in max_resumes from the trusted config instead of trusting run.json.
- **F15-4** [minor] `crates/c3/src/work/mod.rs:3267`, `crates/c3/src/work/mod.rs:1803`, `crates/c3/src/work/mod.rs:3037` - For resume, alarm and kick, handle-based containment (F12-6) only covers selection. `pick_run` returns a verified `Root`, but `do_resume_foreground`, `resume_once`, `claim_resume` (`admission_lock(work_root)`, `read_record(rec_dir)`, `write_record`) and `do_kick` (`std::fs::write(rec_root.path().join(".kick"))`) then reopen by pathname. Swapping the run directory for a link after selection, or making `.kick` a link, is followed. Trigger: The run dir or `.kick` is replaced with a symlink or junction between pick_run and the resume or kick operations. Evidence: read-code: `rec_root.path()` is passed on; claim_resume uses path-based admission_lock, read_record and write_record; kick uses std::fs::write. Verify: Make `.kick` inside a waiting_quota run dir a symlink to an outside file, run `c3 work --kick`, and check whether the outside file becomes '1'. Remedy: Pass the `Root` through resume and claim, and use `admission_lock_in`, `read_record_for_root` and `write_record_in`. Write `.kick` with contain::publish through the handle.
- **F15-5** [minor] `crates/c3/src/work/isolate.rs:1689` - F12-7's single-read hashing is not applied to the overlay. `create_worker_worktree` reads the bytes through the handle, but takes the overlay hash from path-based `store_blob` (a second read). A concurrent edit makes overlay_hashes and overlay_fps describe different versions. This fails closed (a spurious conflict or changed-file report) but is inconsistent with the stated fix. Trigger: The dirty live file changes between read_bytes_and_mode_under_root and store_blob during overlay. Evidence: read-code: `h = store_blob(repo_root, &rel).or_else(|| hash_bytes_for_path(...))`, and fp comes from the earlier handle read.; inferred: store_blob is assumed to run `git hash-object -w <path>` (body not read). Verify: RC4: read store_blob in record.rs to confirm it hashes by path. Remedy: Store the blob from the captured bytes (`git hash-object -w --stdin --path=<rel>`) and use that hash.
- **F15-6** [minor] `crates/c3/src/work/mod.rs:1844`, `crates/c3/src/work/isolate.rs:1202` - Lock order is reversed between two paths. `claim_resume` holds the task admission lock and then takes `repo_mutation_lock` (inside `record_trusted_resume_claim`). `apply_run`, `revert_run` and `discard_run` take repo then admission. Both locks give up after 10 s, so contention produces spurious 'lock stayed busy' failures rather than a deadlock. Trigger: A resume claim runs at the same time as an apply, revert or discard on the same task. Evidence: read-code: Both locks use a 10 s try_lock loop; the acquisition orders are opposite. Verify: Hold the admission lock in a test while an --apply holds the repo lock; observe one side fail after 10 s. Remedy: Use one global order (repo, then admission) everywhere, or update the ledger after releasing the admission lock using a compare-and-swap.
- **F15-7** [note] `crates/c3/src/work/isolate.rs` - `revert_run` on a run whose plan and journal are both `rolled_back` returns Ok, and the CLI prints 'reverted isolated work run ...' without doing anything. Re-apply still refuses, and discard is the only way forward. Trigger: `c3 work --revert --id <run>` after an apply that rolled back cleanly. Evidence: read-code: The rolled_back branch returns Ok(rec), and the caller prints 'reverted'. Verify: Force an apply rollback, then run --revert --id; check the exit code and message. Remedy: Return a clear 'already rolled back; use --discard' error, or a distinct message.
- **F15-8** [note] `crates/c3/src/work/isolate.rs:1163`, `crates/c3/src/work/mod.rs:3006` - Upgrade compatibility changes: - object ledgers with no `version` (0) or version 1 now hard-fail every work command; - v2 rows with an empty `collab_id` no longer match, so their runs cannot be resumed, applied or reverted; - live runs started before this change have no ledger row and cannot be resumed. This is acceptable for an unreleased branch but needs an operations note. Trigger: Upgrading on a machine with an existing work-ledger or older parked runs. Evidence: read-code: Version < 2 is an error; the empty-collab_id wildcard was removed. Verify: Run --status, --resume and --revert against a copy of a pre-upgrade ledger. Remedy: Document the change in OPERATIONS. Optionally add a one-shot migration that binds empty collab_id rows when the repo identity is unambiguous.
- **F15-9** [note] `crates/c3/src/work/record.rs` - `hash_bytes_for_path` writes all of stdin before reading stdout and stderr. A clean filter that writes a lot to stderr before reading all of its input could deadlock on the pipe. It also starts one git process per path, which slows down large applies while the repo lock is held. Trigger: Repositories with chatty clean/smudge filters, or many changed files. Evidence: read-code: Calls stdin.write_all(bytes) and only then wait_with_output. Verify: Hash a 1 MB file with a clean filter that writes 128 KB to stderr before reading. Remedy: Write stdin from a separate thread, or use `git cat-file --batch`-style batching.

### Prior findings

_(none)_

## Verdict: HOLD

Most of F12-1..F12-18 is addressed in the code, but one error path in the new prepared phase leaves a transaction that `--apply`, `--revert` and `--discard` all refuse, and the coordinator resume cap can be reset by editing `run.json`, so the result cannot be accepted yet.

### Blockers

- **F15-1** `crates/c3/src/work/isolate.rs:3086`, `crates/c3/src/work/isolate.rs:3074`, `crates/c3/src/work/isolate.rs:3861` - If the second `set_trusted_tx_plan` (prepared to applying) fails, or the process crashes after the journal is written but before that call, the plan is left as `prepared` and the journal as `applying`. `validate_journal_against_plan` accepts this pair, but no command recovers from it. `revert_run` only cancels `prepared` when there is no journal, and `is_recovery` only covers applying/reverting, so it returns "cannot revert". `apply_run` returns "interrupted ... run --revert". `discard_run` refuses because the journal is `applying`. No live file has been touched in this window, so a safe cancel exists but is not implemented. Verify: Run RC1: put the ledger in tx_plan.phase=prepared with a matching v2 journal in state applying, then run --revert, --apply and --discard; all three exit non-zero. Remedy: Handle (prepared, journal=applying) as a cancel in revert_run, apply_run and discard_run: check that the live state matches pre_live for every entry, then remove the journal and backups, then clear tx_plan. Or treat `prepared` as `is_recovery`. Also run the same cleanup when the call at line 3086 fails. Add a regression test.

### Unproven scenarios

- The brief's reported test results (1616 passed, clippy clean) were not reproduced; I ran no tests.
- The Unix-only paths were not run by me: mode-only restore, the 0o7000 refusal and real exchange support (the contain.rs test skips when exchange is unsupported).
- Windows junction handling in scan_run_dirs_in, and on Windows open_child_root followed by remove_dir once handles are dropped.
- Whether a writer to `.collab` (an isolated worker) is flagged as tampering when it edits run.json; this decides how practical finding #2 is.
- The meaning of max_resumes == 0 in eff_max_resumes.
- Crash recovery from the new .fwd.d/.aprb.d/.rev.d/.revrb.d staging directories after a real process kill (the tests only cover hand-built ledgers).
- Behaviour of the detached alarm under real provider quota timing, beyond the test's kick-driven run.

### First-run checklist (observable)

- [ ] `--apply` stderr and output contain no 'interrupted or existing transaction (plan='prepared'' message, and after success the ledger row shows tx_plan.phase == "applied" and lifecycle == "applied".
- [ ] After `--apply` and after `--revert`, no `.c3-del-*.fwd.d`, `.aprb.d`, `.rev.d` or `.revrb.d` directory is left beside any deleted or created path in the live checkout.
- [ ] For a live (non-isolated) run, the private work-ledger `<CODEX_HOME>/c3/work-ledger/<key>.json` has a row with isolated=false, a non-empty collab_id, version 3 and max_resumes > 0.
- [ ] On a quota run, the ledger row's resumes goes 0 → 1 → 2 on successive `--resume` calls, the output line shows 'resume n/N' with the same N each time, and once the cap is spent the stderr reads 'spent its coordinator resume cap'.
- [ ] On an alarm run that tampers, stderr shows 'live-tree tampering detected ... stopping alarm' or the resume returns tampered, `--wait` exits non-zero, and no further launcher invocation happens.
- [ ] An artifact_error on resume leaves `.events-resume-<n>.jsonl` in place, and both run.json and the ledger show outcome artifact_error with apply_eligible=false.
- [ ] `c3 work --status` or `--apply` on a task with an unreadable or linked run dir fails with 'refusing linked work run directory', and the targeted external file is unchanged.
