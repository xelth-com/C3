# Handoff 06 - MiniMax (mcode): fixes-minimax

Date: 2026-12-20 15:15 local. Author: MiniMax (mcode) (model MiniMax-M4, effort max), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (usable reply 0 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 3521dcae-bc39-4fc5-8e99-1847824d9f4f.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort max --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-1432a6555f6d441b9de97a1c57a0f6f5` of HEAD 7e415b3c13b38a13c916d93a5388d2730353c8ac (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage minimax :: MiniMax-M4 in this task's ledger; other lineage(s): minimax-claude :: DeepSeek-Flash [claude]). Result thread: `mvs_9886fcf66ec3404fad5016446c0f21cb` (source: events).
Brief: `.collab/votes-b-delta/handoffs/04-claude-acceptance-fixes.md` (sha256 c3c7f9d6d219). Reviewed: 7e415b3, base 7e415b3c13b38a13c916d93a5388d2730353c8ac, tree sha256 0d7937dabf7e, 0 changed files.
Bridge outcome: usable reply. Wall time: 946.8 s. Tokens: in 97042 (cached 4242060), out 73923, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The "cut off" half of R40 probably stays open and its new test probably fails (finding #1, settled by RC1), and a malformed stored pending reference still stops `c3 telemetry --forget` (finding #3). Findings: 0 blocker, 1 major, 2 minor, 3 note (F06-1..F06-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-mcode-fixes-minimax.reply.json`.
Raw event stream: `handoffs/06-mcode-fixes-minimax.events.jsonl`.
Verbatim reply follows.

---

# Handoff 04 — the seven fixes (e115899..HEAD)

**Verdict: HOLD.** RC1 decides it; finding #3 is a small leftover.

## 1. What breaks, what is not covered

- **#1 (major) `votes/wire.rs:113-122`.** A body that ends before its declared `content-length` is not "cut off" for ureq 2.12.1 (`Cargo.lock:5222`): the reader reports the short end as `Ok(0)`, `read.is_err()` stays false, the beginning is kept, and a `200` that starts with a whole confirmation is `Confirmed`. Sequence: hub sends `200`, `content-length: N`, the whole JSON, then dies → C3 renames the message `.ok` and counts it sent. The new test's second case (18 declared, 11 sent) should fail with "11 bytes". The "> 64 KiB" half is closed.
- **#2 (minor) `votes/client.rs:421-446`.** The lock after the answer is a new way to lose the record: if another c3 holds `arena.key.lock` past min(2 s, time left), a confirmed message stays queued and a later run posts it again, while the line still says "1 sent".
- **#6 (note) `votes/client.rs:207,277`.** The step decides on the key view read before the lock, so a snapshot made just after another process retired the key is queued under the retiring key. It is never sent and goes when the key is dropped: no vote leaves.
- Not found: deadlock, lock across a request, lock kept, panic, end time left set, deletion reported without confirmation. `wait_until(None)` runs on every return of `sender()`; `file_now`/`queue`/`acknowledge`/`set_due`/`unqueue`/`prune` take no lock (`files.rs:476-534`), so a hold cannot re-enter; the order is always `arena-send.lock` → `arena.key.lock`; every post is outside a hold.

## 2. Not closed

- **#1** — the "cut off" half.
- **#3 (minor) `complaint.rs:631-635,648-653`.** A malformed `public_ref` in `forget-pending.json` is still a reference for `c3 telemetry --forget` (`cli/telemetry.rs:400-406`): exit 1, nothing removed, `--local` included. R41: a stored one stops nothing. `c3 forget-me` and `newest_ref` are fixed.
- Closed: 2 for `c3 forget-me`; 3 (`read_file` → `Unreadable` → `NoKey`); 4 (`switch_of` off; `hub()` refused, empty base, no key made); 5 (lookup+queue and answer+file change each in one hold); 6 (one `end`, `left()` asked right before the post, waits bounded by it); 7 (`finish_forget` compares instance and `since` under the locks).

## 3. Sentences

- **#4 (note)** CHANGELOG "spends at most 10 s on it": the end time is set in `sender()` only, so `after_records` can add 2 s (`read_keys`) and 2 s (first `step`) before the 10 s start.
- **#5 (note)** the notice, "or to the intake CODEX_CONSULT_TELEMETRY_URL names": `hub()` gives `C3_TELEMETRY_HUB` precedence.
- True as read: `c3 findings` with a decision (`findings_tool/mod.rs:1648-1658`); 7200 s for consult, panel, status-wait (`mcp/mod.rs:40,513,591,616`); `ultra`/`persistent` never chosen (`consult/effort.rs:20`); the `--local` help; the README `over` and "no model names" sentences (`payload.rs:380-397`, `cases.rs:548-556`).

## Requested checks

- **RC1** `cargo test -p c3 --lib telemetry::votes::wire::tests::an_answer_that_did_not_come_whole_has_no_body`, repository root, workspace-write (builds into `target/`), ≤ 10 min. Fails with "11 bytes" → finding #1 holds; passes → ureq errors on a short body and #1 is void.
- **RC2** `cargo test -p c3 --lib telemetry::votes::`, repository root, workspace-write, ≤ 5 min. `a_wait_for_the_lock_counts_against_the_bound`, `a_queued_message_changes_under_the_lock_alone`, `the_key_lock_is_not_held_across_a_request` green → fixes 5 and 6 hold, the bound test is not flaky.

Not read: ureq's source (not in the repository), `read_task` beyond the snapshot.

---

### Findings

- **F06-1** [major] `crates/c3/src/telemetry/votes/wire.rs:120`, `crates/c3/src/telemetry/votes/wire.rs:258` - A hub answer whose body ends before its declared content-length is not treated as cut off: the partial body is kept, so a 200 whose beginning is a whole confirmation is classified Confirmed and the message is renamed .ok; the new test's second case (18 declared, 11 sent) then fails on `reply.body.is_empty()`. Trigger: A 200 answer whose JSON body arrives whole but whose declared content-length is not reached before the connection closes (hub or proxy dies after the JSON). Evidence: read-code: the body is cleared only when `read.is_err()` or `body.len() > ANSWER_MAX`; nothing compares the bytes read with the declared length; read-code: ureq 2.12.1, from crates.io; not vendored in the repository; read-code: the test server writes the whole answer and closes; the second case declares content-length good.len()+7 and sends only `good` (11 bytes); inferred: a content-length body is wrapped in a limit reader that returns Ok(0) at the limit and passes EOF through, so `read_to_end` returns Ok for a short body and `read.is_err()` is false. Verify: `cargo test -p c3 --lib telemetry::votes::wire::tests::an_answer_that_did_not_come_whole_has_no_body`: a failure with "11 bytes" confirms the claim; a pass means ureq errors on a short body and this finding is void. Remedy: Read the declared content-length before `into_reader()` and clear the body when the bytes read differ from it (and when a chunked body has no terminating chunk), in addition to the error and size checks.
- **F06-2** [minor] `crates/c3/src/telemetry/votes/client.rs:421`, `crates/c3/src/telemetry/votes/client.rs:442` - When the key lock cannot be had after an answer, the answer is not recorded: a confirmed message stays queued and a later run posts it again, while the line still counts it as sent. Before the change no lock was needed there, so lock contention is a new trigger of a duplicate. Trigger: Another c3 holds `arena.key.lock` for longer than min(2 s, the sender's remaining time) at the moment an answer arrives (a hanging disk or a suspended process). Evidence: read-code: the post precedes `self.home.lock()`; on Err the `done` step is skipped, a line is printed, and `sent += 1` still runs for a Confirmed answer; read-code: `lock()` gives up after min(LOCK_WAIT, time to the sender's end) and returns Err; read-code: a queued file is in `plan.send` again on the next run unless its `.ok` is there. Verify: In a unit test, hold `arena.key.lock` from another thread while the post answers 200 and call `Run::sender()`: the queued file must still be there and the line must contain "a message file could not be changed after its answer". Remedy: Say in that line that the message will be sent again by a later run (a distinct wording from an I/O failure), or keep the answer in a small journal and apply it at the next run.
- **F06-3** [minor] `crates/c3/src/telemetry/complaint.rs:631`, `crates/c3/src/telemetry/complaint.rs:648`, `crates/c3/src/cli/telemetry.rs:400` - A `public_ref` stored in `forget-pending.json` that is malformed still counts as a reference for `c3 telemetry --forget`: the command refuses with exit 1 and removes nothing, `--local` included. R41 says a stored one is no reference and stops nothing; the fix covers `c3 forget-me` and `newest_ref` only. Trigger: `c3 telemetry --forget --local` without `--public-ref` while `forget-pending.json` holds a non-empty `public_ref` that is not a public_ref (e.g. "no/ref"). Evidence: read-code: `pending_ref` filters on `!p.public_ref.is_empty()`; read-code: a reference that is not `is_public_ref` ends the command with exit 1 before any lock or removal; read-code: `c3 telemetry --forget` passes `public_ref: None` when none is typed, so the stored pending one is used. Verify: Write a `forget-pending.json` with `public_ref` "no/ref" and phase pending into a temporary telemetry dir and call `telemetry::forget(&ForgetRequest { public_ref: None, local: true, yes: true }, ..)`: exit 1 and nothing removed today, exit 0 and local files gone under R41. Remedy: Filter `pending_ref` with `is_public_ref` in `forget_inner`, as `run_forget_me` does.
- **F06-4** [note] `CHANGELOG.md:17`, `crates/c3/src/telemetry/votes/client.rs:328` - "spends at most 10 s on it" is not exact: the end time is set in `sender()` only, so `after_records` can add up to 2 s for `read_keys` and 2 s for the first step's lock before the sender's 10 s start. Trigger: Another c3 holds `arena.key.lock` during the snapshot step of a `c3 arena`, `c3 findings` or `c3 consult` run. Evidence: read-code: `wait_until(Some(end))` is set in `sender()`, after `after_records`; read-code: without `until`, each `lock()` waits the full 2 s LOCK_WAIT. Verify: Hold `arena.key.lock` from another thread for 1.9 s during `after_records` and measure the run's wall time with a 10 s bound: about 12 s. Remedy: Set the end time once in `Run::end` before `after_records` and pass it to `wait_until`, or write "the sender spends at most 10 s".
- **F06-5** [note] `crates/c3/src/telemetry/mod.rs:53`, `crates/c3/src/telemetry/mod.rs:58`, `crates/c3/src/telemetry/mod.rs:487` - The notice says the data goes to https://xelth.com/T/ "or to the intake CODEX_CONSULT_TELEMETRY_URL names", but `hub()` gives `C3_TELEMETRY_HUB` precedence, so with that override set the notice names an intake nothing goes to. Trigger: `C3_TELEMETRY_HUB` set to a non-empty value while the telemetry notice is shown. Evidence: read-code: `C3_TELEMETRY_HUB` is returned before `CODEX_CONSULT_TELEMETRY_URL` is read; read-code: both notice texts name only `CODEX_CONSULT_TELEMETRY_URL`. Verify: Show the notice with `C3_TELEMETRY_HUB=http://127.0.0.1:9/T` and `CODEX_CONSULT_TELEMETRY_URL` unset: it still names the default and the URL variable while `hub().base` is the override. Remedy: Name `C3_TELEMETRY_HUB` as well, or write "or to the intake C3 is configured for".
- **F06-6** [note] `crates/c3/src/telemetry/votes/client.rs:207`, `crates/c3/src/telemetry/votes/client.rs:277` - The snapshot step decides with the key view read before the lock, so a snapshot made after another process retired the key is queued under the retiring key; the hold makes the file check atomic, not the key check. Such a message is never sent by a run that starts now and is removed when the key is dropped, so no vote leaves. Trigger: Another process retires the key (410 → C7, or `c3 arena --forget`) between `after_records`' `read_keys` and the step's lock. Evidence: read-code: `read.view` is taken once before the loop and passed to `rows::c2_write` inside the hold; read-code: `c2_write` returns Write from the view, not from a fresh read under the lock; read-code: `sent()` shows such a message as "queued, and sent by no run that starts now". Verify: In a unit test, retire the key from another thread between `read_keys` and the step (e.g. a post hook or a second `Home`) and call `after_records`: a message file appears under the retiring key's voter. Remedy: Read the key view again under the lock in `step` (`home.look(true)`) and pass that to `c2_write`.

### Prior findings

_(none)_

## Verdict: HOLD

The "cut off" half of R40 probably stays open and its new test probably fails (finding #1, settled by RC1), and a malformed stored pending reference still stops `c3 telemetry --forget` (finding #3).

### Blockers

_(none)_

### Unproven scenarios

- ureq 2.12.1's behaviour on a body shorter than its content-length (source not in the repository; inferred) — RC1 settles it.
- No test has a second process interleave between `file_now` and the file change; the new test only checks that the lock is held during the writes.
- `locked_out` (no second wait in one snapshot run) and the lock failure after a confirmed answer (finding #2) are untested.
- `hub()` with a non-text `C3_TELEMETRY_HUB` or `CODEX_CONSULT_TELEMETRY_URL` has no test; only `switch_of` has one.
- `finish_forget` is tested only for the case where nothing stands there any more, not for the cleanup itself nor for a busy flush lock.
- `read_task` was read only at the snapshot and payload level, so the README sentence about a reply without a mark is checked by construction, not end to end.

### First-run checklist (observable)

- [ ] `cargo test -p c3 --lib telemetry::votes::wire::tests::an_answer_that_did_not_come_whole_has_no_body` is green (otherwise finding #1 holds).
- [ ] `cargo test -p c3 --lib telemetry::votes::tests::a_wait_for_the_lock_counts_against_the_bound`, `a_queued_message_changes_under_the_lock_alone` and `the_key_lock_is_not_held_across_a_request` are green.
- [ ] `cargo test -p c3 --test telemetry finishing_an_earlier_deletion_never_starts_another` and `cargo test -p c3-cli --test arena_votes forget_me_deletes_the_votes_first` are green.
- [ ] On the first real run with telemetry on, `c3 arena` prints neither "could not be queued" nor "a message file could not be changed after its answer".
