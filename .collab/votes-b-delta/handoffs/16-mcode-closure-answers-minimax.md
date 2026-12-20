# Handoff 16 - MiniMax (mcode): closure-answers-minimax

Date: 2026-12-20 18:05 local. Author: MiniMax (mcode) (model MiniMax-M4, effort max), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (usable reply 0 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 2e915b01-0082-4dd3-ab1b-a48de028bf3d.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort max --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-4fa463b7aadc48d0b0ea6f7b06681e26` of HEAD 2241c6613af92f5cc5b1bacf69cf5462e761227e (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_8af9c079fdf447b080f50e4b5a2321e1` (source: events).
Brief: `.collab/votes-b-delta/handoffs/13-claude-closure-answers.md` (sha256 75d8bc02b37b). Reviewed: 2241c66, base 2241c6613af92f5cc5b1bacf69cf5462e761227e, tree sha256 9df707b7e15f, 0 changed files.
Bridge outcome: usable reply. Wall time: 556.8 s. Tokens: in 78007 (cached 1585664), out 38261, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The patch closes F41-1..12 in substance, but the same redirect/unverified-answer class survives in the complaint POST (finding #1) and the new sender line can state that a vote is no longer queued while it still is (finding #2). Findings: 0 blocker, 1 major, 2 minor, 3 note (F16-1..F16-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/16-mcode-closure-answers-minimax.reply.json`.
Raw event stream: `handoffs/16-mcode-closure-answers-minimax.events.jsonl`.
Verbatim reply follows.

---

## 1. Faults (lost vote/key/proof, unconfirmed deletion reported, forbidden send)

I found none in the patch itself; the four answers hold under reading:

- `answer.rs` `whole_body` demands `Content-Length` and an exact byte count. On the votes side a dropped body can never confirm, because `confirmed()` needs status 200, `ok: true` and the matching `ack` (`c3-votes/src/answer.rs:279-304`).
- `delete_instance` now sets `redirects(0)` and requires 2xx plus `ok: true`; everything else keeps salt, spool, references and the record (exit 3).
- `read_record` separates absent / no record / unreadable; the resume path exits 1 and says the state is unknown instead of "finished meanwhile".
- `start_sender_to` refuses a refused intake, and all four callers (`findings_tool`, `panel/run`, `backfill`, `orchestrate`) reach it.

Residual of the same kind as F41-1: finding #3 — `whole_body` never looks at `transfer-encoding`.

## 2. Lines that can be untrue

- **finding #2** (sequence): a due message's folder cannot be stat'ed (sharing denial / permission). The sender posts, the hub answers e.g. 500. `file_now` returns `Err`, `at_hand` is `None`, `there` is false, so the run prints "1 not confirmed, and no longer queued here (the hub answered 500)" while the file is still queued — and the message drops out of "kept for a later run".
- **finding #4**: with a refused intake the backfill line now says "the next consultation's sender, or c3 telemetry --flush, delivers the spool", which no sender can do (`post_events` answers "the configured intake is refused").
- **finding #5**: the notice example "a case with one reply C3 left no mark in" is only true for a mixed-mark case; a case whose replies are all unmarked is `NotMine` and goes out as no message at all.
- **finding #6**: several gone messages with different answers show only the last one's words.

## 3. F41-1..12 and places of the same kind

All twelve are closed: F41-1 (length required, test `an_answer_that_is_not_whole_confirms_nothing`), F41-2/11 (`read_record`, `retry_words`, the "cannot be named" line), F41-3/4 (`redirects(0)`, 2xx + `ok: true`), F41-5 (`Option<String>`, blank refused in both CLIs, and `forget_inner` still validates a non-blank invalid ref before anything), F41-6 (`away` line), F41-7 (`wait_a_little`), F41-8/9 (wording scoped to the key and the current read), F41-10 (`start_sender_to`), F41-12 (`vars_os`; no production `env::vars()` remains).

Same kind elsewhere: **finding #1** — `complaint.rs:160` builds its agent without `redirects(0)` and stores the `public_ref` of any JSON answer. Sequence: `c3 complain` (payload confirmed by the user) → intake answers 307 with a `Location` → ureq replays the POST with that payload to the other address → the `public_ref` in that answer is stored by `store_ref` and later authorises the DELETE. The events POST (`spool.rs:989`), the arena POST (`wire.rs:86`) and the DELETE all disable redirects; this one does not.

## Requested checks

- **RC1** (finding #1) — repo root, workspace-write, 20 min: add a loopback test where `POST /v2/complaints` answers `307` with a `Location` to a second listener; require that the second listener receives no body and that no reference is stored.
- **RC2** (finding #3) — repo root, workspace-write, 15 min: in `wire.rs` tests send `content-length: N` together with `transfer-encoding: chunked` and a chunk one byte short; require `reply.body.is_empty()`.
- **RC3** (finding #2) — repo root, workspace-write, 15 min: deny read on a due message's folder while the sender runs; require the message to be counted as kept, not as "no longer queued here".
- **RC4** (unproven) — isolated home, network, 20 min: capture the raw headers of one real instance DELETE; require `Content-Length` and `"ok": true`, else `c3 forget-me` can never confirm.

---

### Findings

- **F16-1** [major] `crates/c3/src/telemetry/complaint.rs:160`, `crates/c3/src/telemetry/complaint.rs:165`, `crates/c3/src/telemetry/complaint.rs:173` - The complaint POST (`POST /v2/complaints`) builds its ureq agent without `redirects(0)` and stores the `public_ref` of whatever JSON answer comes back, so a redirect can carry the user-confirmed complaint payload to another address and a reference from that answer becomes this instance's stored proof of ownership. Trigger: `c3 complain` (or any complaint send) while the intake, or a proxy in front of it, answers 307/308 (replayed with the body) or 301/302/303 (answer taken from the redirect target). Evidence: read-code: `ureq::AgentBuilder::new().timeout(REQUEST_TIMEOUT).build()` has no `.redirects(0)`; the answer is taken with `into_json()` and any `public_ref` string is passed to `store_ref` with no status or `ok` check.; read-code: The POST runs only after the user confirmed the payload (`confirm(&pretty)`) and after the deletion checks, so the body is the confirmed complaint.; read-code: The events POST, the arena POST and the patched DELETE all set `.redirects(0)`; the complaint POST is the only telemetry request that does not.; inferred: The default agent follows up to 5 redirects and replays 307/308 with the request body; this was not read in the dependency source. Verify: RC1: a loopback intake that answers the complaint POST with 307 and a Location to a second listener; observe whether the second listener receives the complaint body and whether a reference is stored. Remedy: Add `.redirects(0)` to that agent and accept the reference only from a whole 2xx answer of the intended endpoint that says `ok: true` (use `crate::telemetry::answer::whole_body`); otherwise report the complaint as not delivered and store nothing.
- **F16-2** [minor] `crates/c3/src/telemetry/votes/client.rs:446`, `crates/c3/src/telemetry/votes/client.rs:455`, `crates/c3/src/telemetry/votes/client.rs:481`, `crates/c3/src/telemetry/votes/client.rs:489`, `crates/c3/src/telemetry/votes/files.rs:107` - The new sender line "N not confirmed, and no longer queued here" is also printed when the message file is still queued but its state could not be read, and such a message is then left out of the "kept for a later run" count. Trigger: A due message whose folder or file cannot be stat'ed for a reason other than NotFound (Windows sharing denial, permission denied), while the hub answers anything that is not a confirmation. Evidence: read-code: `at` comes from `home.file_now(...)`; `at_hand = at.as_ref().ok().copied()` is `None` for an `Err`, and `there = at_hand.is_none_or(|f| f.queued && !f.ok)` is then false.; read-code: `there()` returns `Err` for any `symlink_metadata` failure that is not NotFound, and `file_now` propagates it with `?`.; read-code: The `_ if !there && reaction.key.is_none()` arm counts the message as `missing` and stores `reply.words()`; `waiting = total - sent - refused - missing` and the new line is pushed for `missing > 0`. Verify: RC3: deny read on a due message's folder while the sender runs against a loopback hub that answers 500; observe the printed line and whether the message is still queued afterwards. Remedy: Distinguish "absent" from "could not be read": count as missing only when the file is known to be gone (or `.ok`), and otherwise keep it in `waiting` with a line that says its state could not be read.
- **F16-3** [minor] `crates/c3/src/telemetry/answer.rs:11`, `crates/c3/src/telemetry/answer.rs:12` - `whole_body` decides wholeness from the `content-length` header alone and never inspects `transfer-encoding`, so an answer that carries both headers is measured on a chunked stream — the framing F41-1 showed can end without an error inside an unfinished chunk — and is accepted when the decoded length equals the declared one. Trigger: An intake answer with `content-length: N` and `transfer-encoding: chunked` whose chunk declares more than N bytes and whose connection closes after N. Evidence: read-code: The function reads `resp.header("content-length")`, takes `ANSWER_MAX + 1` bytes and compares `body.len()` with the header; no `transfer-encoding` check exists.; inferred: A chunked response is read through the chunk decoder even when a content-length is present; F41-1 recorded that this decoder can return `Ok` at a premature EOF inside a chunk.; read-code: F41-1 documents exactly that decoder behaviour for the pinned dependency, which is the reason `whole_body` requires a length. Verify: RC2: in `crates/c3/src/telemetry/votes/wire.rs` tests send an answer with both headers, a chunk one byte short and `content-length` equal to the bytes sent; require `reply.body.is_empty()`. Remedy: Return `None` when the answer carries a `transfer-encoding` header (or compare the length only when the length framing is the one the client used).
- **F16-4** [note] `crates/c3/src/telemetry/backfill.rs:259` - With the F41-10 fix, a refused intake now makes `start_sender` fail, and the printed line still promises that the next consultation's sender or `c3 telemetry --flush` delivers the spool, which no sender can do while the intake stays refused. Trigger: `c3 telemetry --backfill-ratings` with telemetry on, an eligible rating and a non-text `CODEX_CONSULT_TELEMETRY_URL`. Evidence: read-code: The `Err(why)` arm prints "the sender did not start ({why}) - the next consultation's sender, or c3 telemetry --flush, delivers the spool."; read-code: `start_sender` now returns `Err(hub.error)` for a refused intake, and `post_events` answers "the configured intake is refused" for the same intake, so no later sender delivers either. Verify: Run the backfill with a non-text intake variable and read the printed line against the refused `post_events` answer. Remedy: When the refusal is the intake itself, say that nothing will be delivered until the intake setting is fixed.
- **F16-5** [note] `crates/c3/src/telemetry/mod.rs:61`, `README.md:603` - The notice example "such as that of a case with one reply C3 left no mark in" is true only for a mixed-mark case; a case whose replies are all unmarked produces no message at all, so the sentence stays ambiguous. Trigger: A case in which no reply carries the key's mark: `snapshot` returns `NotMine` and nothing is queued or sent. Evidence: read-code: `Snapshot::NotMine` is documented as "No reply carries the key's mark" and `snapshot` returns it before any message is made; only a case with at least one mark reaches the message form, where an unnamed player empties the outcome.; read-code: Both texts now say "Some messages hold the fingerprints and no model names, such as that of a case with one reply C3 left no mark in". Verify: Decode a mixed-mark case and an all-unmarked case with the same key and compare with the sentence. Remedy: Name the mixed case explicitly: an eligible case in which at least one reply carries no mark of this key goes out with its fingerprints and no model names; a case with no mark at all is not sent.
- **F16-6** [note] `crates/c3/src/telemetry/votes/client.rs:457` - `away` keeps only the last answer's words, so when several due messages are gone the single line can name one status for messages that received different answers. Trigger: Two or more due messages whose files disappear during the request, answered with different statuses (e.g. 413 and 500). Evidence: read-code: `away` is a single `String` overwritten by `reply.words()` on each missing message, and the printed line uses it once for the whole count. Verify: A sender test with two due messages removed in flight and answered 413 and 500; compare the line with both answers. Remedy: Collect the distinct words of the missing messages and print them all.

### Prior findings

_(none)_

## Verdict: HOLD

The patch closes F41-1..12 in substance, but the same redirect/unverified-answer class survives in the complaint POST (finding #1) and the new sender line can state that a vote is no longer queued while it still is (finding #2).

### Blockers

_(none)_

### Unproven scenarios

- Nothing was executed: every claim rests on reading the patched files in the worktree, not on running the binary, the unit tests or CI.
- The pinned ureq source was not read, so two behaviours are inferred: that a chunked answer is decoded even when a content-length is present, and that the default agent replays 307/308 with the body.
- Whether the live intake answers the instance DELETE with a `Content-Length` header and `"ok": true` was not checked; if it does not, the new confirmation rule can never confirm and `c3 forget-me` always exits 3 with the proof kept.
- The F41-12 class was searched with a pattern over `crates` only; the remaining `std::env::vars()` hits are in test harnesses (for example crates/c3-cli/tests/arena_votes.rs:292) and were not read in context.
- The hub, the plugin and the unchanged parts of the client outside the telemetry modules were not read.

### First-run checklist (observable)

_(none)_
