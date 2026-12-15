# Handoff 35 - Gemini (agy): acceptance-r14-gemini

Date: 2026-12-15 17:13 local. Author: Gemini (agy) (model gemini-4-neon-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-neon-high [agy] (provider from roster, model from roster; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (usable reply 45 min ago).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: a5ff9042-2997-4a80-aae3-1340f1485fd0.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-neon-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-92a39109f986423ea3acacbbb78a82e4` of revision ed331012e678c5171a3a2551275e9ca82432f91b (--rev ed331012e678c5171a3a2551275e9ca82432f91b; removed after the run).
Parent thread: (none - new thread). Result thread: `ec6c2584-2670-4b13-a18e-53a8e24facac` (source: events).
Brief: `.collab/workers-waves-1-3/handoffs/34-claude-workers-waves-1-3-remediation-r13.md` (sha256 0a405d00b22b). Reviewed: ed33101, base ed331012e678c5171a3a2551275e9ca82432f91b, tree sha256 9adc3dba9956, 0 changed files. Live HEAD at launch: ed331012e678c5171a3a2551275e9ca82432f91b.
Bridge outcome: usable reply. Wall time: 433.7 s. Tokens: in 228556 (cached 2013649), out 52765, reasoning 44484.
Engine turns: 1.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s. Range: `448ee14..ed33101` - the range changes 15 files, 5810 lines (5622 insertions, 188 deletions).
Verdict: HOLD - contain::extend_in_place opens the first-stream (basis == None) file without append(true), so a concurrent in-place write to events.jsonl can be overwritten from offset 0 and silently destroyed with Ok(()). Findings: 1 blocker, 0 major, 1 minor, 1 note (F35-1..F35-3, tracked in `findings.json`). Structured reply: `handoffs/35-agy-acceptance-r14-gemini.reply.json`.
Raw event stream: `handoffs/35-agy-acceptance-r14-gemini.events.jsonl`.
Verbatim reply follows.

---

## 1. F33-1

**Fixed.** In `crates/c3/src/work/isolate/reconcile.rs:295-299`, `why_absence_is_unproven` now treats `active_child_pid` as proof of worker absence only when `row.active_child_pid.is_some() && row.outcome == "running" && row.pending_claim.is_none()`.

Keeping the prior turn's `active_child_pid` in the row across `claiming` and `launching` is sound:
- Every transition that can spawn a new worker moves to `claiming` -> `launching` (with `pending_claim = Some(...)`) before spawn, and only returns to `(outcome == "running", pending_claim == None)` when `commit_trusted_resume_claim_locked` (`isolate.rs:1459-1462`) overwrites `active_child_pid` with the new worker's PID, or when `rollback_trusted_resume_claim_locked` (`isolate.rs:1493-1499`) rolls back an unstarted claim—in which case the prior turn's PID really is the last launched worker.
- Already-persisted ambiguous rows (`launching`, or legacy pre-v5 `claiming` which `read_trusted_ledger` at `isolate.rs:901-910` also rewrites to `launching`) fail the check and require `--confirm-no-worker` on Unix.
- No other code path takes a dead prior `active_child_pid` as proof for a newer launch: `launch_is_uncertain` (`reconcile.rs:17-28`), `busy_reason` (`reconcile.rs:82-98`), `discard_run` (`isolate.rs:6416-6427`), `record_trusted_resume_claim_locked` (`isolate.rs:1127-1138`), `resume_env_with_prompt` (`work/mod.rs:3557`), and `ensure_no_conflicting_live_runs_for_mutation` (`isolate.rs:147-160`) all gate on `outcome == "launching"` / `launch_is_uncertain` independently of `active_child_pid`.

## 2. F33-2 (`contain::extend_in_place`)

**Not completely fixed — blocker (finding #1).**

- **Can `extend_in_place` destroy or cut bytes another program saved as `events.jsonl`?** **Yes, on the first stream (`basis == None`).** At `crates/c3/src/contain.rs:1649`, the `None` branch calls `create_new_file_nofollow_in`, which opens with `opts.write(true).create_new(true).follow(FollowSymlinks::No)` (`contain.rs:293`)—**without `append(true)`**. Its file offset stays at `0`. If another program writes `E` into the newly created `events.jsonl` in place between line 1649 and `write_hook(&mut f, more)` at line 1671 (right at `work-events-in-place`), `write_hook` writes from offset `0` and overwrites `E[..min(E.len(), more.len())]`. Whenever `more.len() >= E.len()` (the normal case for an event stream vs. a short edit), `E` is completely obliterated, the file holds exact `more` under the same `FileId`, and line 1675 (`open_read_and_id_in`) matches `now == id && bytes == whole` and returns **`Ok(())`**.
  - **Concrete state / bar:** First attempt of a `c3 work` run on a filesystem without atomic no-replace rename (e.g. WSL `/mnt/c` DrvFs, or under `NO_NOREPLACE_HOOK`) concurrent with another program in the checkout saving to `events.jsonl` after creation; the other program's bytes are destroyed (and silently when `more.len() >= E.len()`), violating Handoff 34's bar. `tests_r13.rs:104-129` missed this because `02-r` (`basis == None`) only hooked `work-events-publish`, not `work-events-in-place`.
  - In the `basis == Some(...)` branch (`contain.rs:1650-1667`), `opts.append(true)` is set, `Kind::File` and `nlink == 1` are checked, and nothing truncates or replaces the file, so competing bytes are preserved (with `more` appended after them, as documented).
- **Can it report success for a file that is not `basis + more`?** No at the verification read: `f` stays open across `open_read_and_id_in` (pinning `id`), which checks `Kind::File`, `now == id`, and `bytes == [basis, more].concat()` (`events.rs:192-216` strictly extends `basis`). In the `basis == None` bug above, however, it reports `Ok(())` *after destroying* a shorter competing write because the overwritten file equals `more`.

## 3. `verify_published_held` in `contain.rs`

`verify_published_held` (`contain.rs:708-727`) retries `verify_published_in` only when the first look returns `ErrorKind::NotFound`, after calling `drop(staged)`.

- It **never** accepts wrong bytes, a symlink/non-regular file, or wrong permission bits: the second `verify_published_in` still enforces `open_read_and_id_in` (`Kind::File`, no follow), `id == staged_id`, `bytes == p.bytes`, and `expected_mode` (`contain.rs:748-774`).
- **Caveat (finding #3, note):** Dropping `staged` at line 720 unpins `staged_id`. On Unix filesystems with immediate inode reuse, if an external process unlinked `p.leaf` before the first look and then created a new regular file at `p.leaf` that recycled `(dev, ino) == staged_id` with identical `p.bytes` and `expected_mode`, the second look would accept that distinct file. The doc comments at `contain.rs:707` and `731` should be narrowed to reflect this.

## 4. Other defects introduced

- **Finding #2 (minor follow-up):** `publish_exchange_strict` (`contain.rs:1149`, `1218`) still calls `verify_published_in` directly while holding `staged` open rather than `verify_published_held`. Dormant on DrvFs today (which returns `Unsupported` for `RENAME_NOREPLACE`/`RENAME_EXCHANGE`), but inconsistent with `publish_with`.

## Verdict: HOLD

One small fix is required before merge: open the `basis == None` branch of `contain::extend_in_place` with `append(true)` (alongside `create_new(true)` and `FollowSymlinks::No`) and add the missing `basis == None` `work-events-in-place` write-race tests in `tests_r13.rs`.

**Reading scope:** Read Handoff 34, the full filtered patch (`448ee14..ed33101`), Handoff 33, `contain.rs` (publication/exchange/in-place/race helpers), `work/isolate/events.rs`, `work/isolate/reconcile.rs`, `work/isolate/tests_r13.rs`, and the relevant claim/launch/discard paths in `work/isolate.rs`, `work/mod.rs`, and `work/detach.rs`. Did not run builds/tests or re-review unchanged modules and recorded follow-ups (`F32-1..5`, `F33-3..8`).

## Requested checks

- **RC1** — Repository root, workspace-write, 5 minutes. In `crates/c3/src/work/isolate/tests_r13.rs::f33_2_without_an_exchange_nothing_is_replaced`, add two `basis == None` cases with `hook("write", "work-events-in-place", &rec)` (attempt bytes shorter and longer than `edit`), and run `cargo test -p c3 work::isolate::tests_r13::f33_2`. Confirm failure before adding `append(true)` to `extend_in_place`'s `None` branch (overwriting `edit` / returning `Ok`) and pass after (finding #1).
- **RC2** — Repository root (WSL with `TMPDIR` on `/mnt/c`), workspace-write, 10 minutes. After fixing finding #1, rerun `cargo test -p c3 work::isolate::tests_r13` and `cargo test -p c3-cli --test work` on `/mnt/c` to confirm `O_CREAT | O_EXCL | O_APPEND` behaves cleanly on DrvFs (finding #1).

---

### Findings

- **F35-1** [blocker] `crates/c3/src/contain.rs:1649`, `crates/c3/src/contain.rs:293`, `crates/c3/src/contain.rs:1671`, `crates/c3/src/contain.rs:1675`, `crates/c3/src/work/isolate/tests_r13.rs:105` - In contain::extend_in_place, the basis == None branch creates the new file via create_new_file_nofollow_in without append(true), so its handle writes from offset 0 instead of EOF. If another program writes bytes E into events.jsonl in place between exclusive creation and write_hook, C3 overwrites and destroys E[..min(E.len(), more.len())]; whenever more.len() >= E.len(), E is completely obliterated and the post-write FileId + content check sees exact bytes == more and returns Ok(()). Trigger: First attempt (basis == None) of a c3 work run on a filesystem lacking atomic no-replace rename (such as WSL /mnt/c DrvFs, or under NO_NOREPLACE_HOOK). After extend_in_place exclusively creates empty events.jsonl and before write_hook executes, another program writes to events.jsonl in place. Evidence: read-code: create_new_file_nofollow_in configures opts.write(true).create_new(true).follow(FollowSymlinks::No) without opts.append(true).; read-code: extend_in_place uses create_new_file_nofollow_in for basis == None (unlike basis == Some, which sets opts.append(true) at line 1654), then writes via write_hook(&mut f, more) and accepts Ok(()) when open_read_and_id_in sees now == id && bytes == whole.; read-code: f33_2_without_an_exchange_nothing_is_replaced hooks write at work-events-in-place only for the basis == Some(1) case (04-r); for the first stream (02-r, basis == None) it hooks only work-events-publish, before extend_in_place runs. Verify: In tests_r13.rs::f33_2_without_an_exchange_nothing_is_replaced, add two basis == None cases hooking write at work-events-in-place (one with attempt_events shorter than edit and one with attempt_events longer than edit); observe the current code overwrites edit (and returns Ok(()) on the longer stream) and that opening with append(true) makes both return Err("...was changed while...") with edit preserved at the front of events.jsonl. Remedy: Open the basis == None branch of extend_in_place with append(true).create_new(true).follow(FollowSymlinks::No) (e.g. a create_new_append_nofollow_in helper keeping the Kind::File and file_nlink == 1 checks) so write_hook always appends after any competing write, and add basis == None work-events-in-place write-race tests (both more.len() < edit.len() and more.len() >= edit.len()).
- **F35-2** [minor] `crates/c3/src/contain.rs:1149`, `crates/c3/src/contain.rs:1218`, `crates/c3/src/contain.rs:708` - Follow-up. publish_exchange_strict still calls verify_published_in directly while holding staged open in both publish_create_noreplace and Exchange::Swapped, instead of using verify_published_held as publish_with now does. On any filesystem that supports RENAME_NOREPLACE or RENAME_EXCHANGE while hiding renamed-open files until closed, publish_exchange_strict would fail with NotFound ('was gone again') and in Exchange::Swapped keep an unnecessary displaced copy. Trigger: Calling publish_exchange or publish_exchange_strict on a filesystem (or under HELD_IS_HIDDEN_HOOK) where rename_noreplace_in or exchange succeeds while the renamed open file is hidden from lookup until closed. Evidence: read-code: publish_with delegates post-rename verification to verify_published_held, which drops staged and retries once on NotFound.; read-code: publish_create_noreplace and Exchange::Swapped call verify_published_in directly while staged remains open in the outer Option<File>.; read-code: Exchange::Swapped calls verify_published_in while staged is still held and preserves the displaced file on error. Verify: Add a unit test exercising publish_exchange_strict (MustNotExist and Exchange::Swapped) with HELD_IS_HIDDEN_HOOK set and verify both succeed once wired through verify_published_held. Remedy: Use verify_published_held (taking staged out of Option<File>) in publish_create_noreplace and Exchange::Swapped inside publish_exchange_strict.
- **F35-3** [note] `crates/c3/src/contain.rs:720`, `crates/c3/src/contain.rs:723`, `crates/c3/src/contain.rs:731` - Follow-up/note. verify_published_held drops staged before its second verify_published_in call, so staged_id is no longer pinned against inode reuse on Unix if another process unlinked p.leaf before the first look. A newly created regular file that recycles (dev, ino) == staged_id AND contains byte-for-byte identical p.bytes and matching expected_mode would pass the second look (though wrong bytes, links, or mismatched permissions are still rejected). The doc comments at lines 707 and 731 overstate inode pinning for the second look. Trigger: On Unix, an external process unlinks p.leaf before the first verify_published_in call, waits for drop(staged) to free the unlinked inode, and creates a new file at p.leaf that receives the same (dev, ino) with identical p.bytes and expected_mode. Evidence: read-code: verify_published_held calls drop(staged) at line 720 and retries verify_published_in at line 723 on ErrorKind::NotFound.; read-code: verify_published_in checks regular file (open_read_and_id_in), id == staged_id, bytes == p.bytes, and expected_mode, while its doc comment says the caller keeps staged open so its id cannot have been reused. Verify: Inspect crates/c3/src/contain.rs:704-775 and confirm the doc comments match the implemented post-close guarantee. Remedy: Clarify the doc comments on verify_published_held and verify_published_in to state that the second look after closing staged no longer pins staged_id against post-unlink inode reuse and relies on matching FileId, exact bytes, and expected mode.

### Prior findings

- F32-1 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F32-2 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F32-3 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F32-4 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F32-5 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F33-3 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F33-4 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F33-5 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F33-6 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F33-7 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).
- F33-8 - still-open - Unchanged in 448ee14..ed33101 (recorded follow-up).

## Verdict: HOLD

contain::extend_in_place opens the first-stream (basis == None) file without append(true), so a concurrent in-place write to events.jsonl can be overwritten from offset 0 and silently destroyed with Ok(()).

### Blockers

- **F35-1** `crates/c3/src/contain.rs:1649`, `crates/c3/src/contain.rs:293`, `crates/c3/src/contain.rs:1671`, `crates/c3/src/contain.rs:1675`, `crates/c3/src/work/isolate/tests_r13.rs:105` - In contain::extend_in_place, the basis == None branch creates the new file via create_new_file_nofollow_in without append(true), so its handle writes from offset 0 instead of EOF. If another program writes bytes E into events.jsonl in place between exclusive creation and write_hook, C3 overwrites and destroys E[..min(E.len(), more.len())]; whenever more.len() >= E.len(), E is completely obliterated and the post-write FileId + content check sees exact bytes == more and returns Ok(()). Verify: In tests_r13.rs::f33_2_without_an_exchange_nothing_is_replaced, add two basis == None cases hooking write at work-events-in-place (one with attempt_events shorter than edit and one with attempt_events longer than edit); observe the current code overwrites edit (and returns Ok(()) on the longer stream) and that opening with append(true) makes both return Err("...was changed while...") with edit preserved at the front of events.jsonl. Remedy: Open the basis == None branch of extend_in_place with append(true).create_new(true).follow(FollowSymlinks::No) (e.g. a create_new_append_nofollow_in helper keeping the Kind::File and file_nlink == 1 checks) so write_hook always appends after any competing write, and add basis == None work-events-in-place write-race tests (both more.len() < edit.len() and more.len() >= edit.len()).

### Unproven scenarios

- Read-only review: no Cargo build, unit tests, or CLI integration tests were executed.
- Actual DrvFs (WSL /mnt/c) behavior of O_CREAT|O_EXCL|O_APPEND in extend_in_place was reasoned from POSIX/9p/Windows semantics rather than measured on /mnt/c.
- macOS behavior and work_isolate on DrvFs remain unexecuted (as also noted in Handoff 34).
- Unchanged code outside the delta and the previously recorded follow-ups (F32-1..5, F33-3..8) were not re-audited.

### First-run checklist (observable)

- [ ] Run an isolated self-fix that interrupts in launching (after spawn, before commit) on Unix with a markerless surviving worker and prior dead active_child_pid; observe unconfirmed --reconcile refuse with --confirm-no-worker, --discard refuse, and the worktree stay intact until confirmed.
- [ ] Run a first-attempt c3 work publication on a filesystem lacking RENAME_NOREPLACE (e.g. WSL /mnt/c or NO_NOREPLACE_HOOK) with a competing in-place write to events.jsonl after creation; observe the competing bytes remain intact at the start of events.jsonl and c3 work fail with artifact_error rather than overwriting them or returning Ok.
- [ ] Run a multi-attempt c3 work run (initial + resume/self-fix) on WSL /mnt/c DrvFs; observe run.json, events.jsonl, report.md, diff.txt, and ledger publications succeed without 'was gone again' errors and with no leftover temporary files.
- [ ] Run ordinary --reconcile on a running row without pending_claim whose recorded active_child_pid is dead; observe Reconciled::Closed without requiring --confirm-no-worker.
