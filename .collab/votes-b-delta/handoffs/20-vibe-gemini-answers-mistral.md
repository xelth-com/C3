# Handoff 20 - Mistral Vibe (vibe): gemini-answers-mistral

Date: 2026-12-20 19:54 local. Author: Mistral Vibe (vibe) (model mistral-5-flash, effort max), vibe 3.2.3.
Reviewer: mistral :: mistral-5-flash [vibe] (provider from roster, model from roster; engine vibe (C:\users\dmytro\.local\bin\vibe.exe); provider fingerprint db3eb348e7b4; harness vibe 3.2.3).
Preflight: ok: signed in (~/.vibe/auth_mechanism.json) - Mistral Vibe plan.
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 68e3bc5b-366b-4873-90e7-758e41c27c84.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `vibe --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-c6b7d62245ec427ba55e4b3372a83432.txt --output streaming --approval-policy ask --enabled-tools read_file --model mistral-5-flash --thinking max` (prompt from a file: --prompt-file).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-a1cc7eb23b1341329f76740c45a4f0b3` of HEAD 8813f6f9528b289fd86788882784ff1383389427 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `72df4473-b9c3-a49c-9605-7d45da1967d9` (source: events).
Brief: `.collab/votes-b-delta/handoffs/18-claude-gemini-answers.md` (sha256 6cfa4a74d5fb). Reviewed: 8813f6f, base 8813f6f9528b289fd86788882784ff1383389427, tree sha256 4880db6e6053, 0 changed files.
Bridge outcome: usable reply. Wall time: 624.3 s. Tokens: in 3393410 (cached 3200512), out 73604, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - All eight asked findings are answered (F17-8 only in part), but the 400 per-event drop in spool.rs still removes queued events on an answer read with into_string rather than whole_body, keeping the F41-1 kind alive and falsifying the claim that every removal-deciding answer is now read whole. Findings: 0 blocker, 1 major, 2 minor, 2 note (F20-1..F20-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/20-vibe-gemini-answers-mistral.reply.json`.
Raw event stream: `handoffs/20-vibe-gemini-answers-mistral.events.jsonl`.
Verbatim reply follows.

---

**Verdict: HOLD** — the eight answers land (F17-8 only in part), but one F41-1-kind fault is still alive in the event sender and falsifies the round's claim that every removal-deciding answer is read whole.

## 1. F44-1..3, F17-1..8

- **F44-1 closed** — `crates/c3/src/telemetry/votes/client.rs:455` (`_ if reaction.key.is_some() => {}` keeps a 410 out of `kept`) and `:487` (`kept` attached only when `waits || refused > 0`); new test `a_410_is_no_reason_of_an_earlier_refusal`.
- **F44-2 closed** — `crates/c3/src/telemetry/answer.rs:15-18`: one `Content-Length`, ASCII digits only; `wire.rs` tests add `+11` and duplicate lengths.
- **F44-3 closed** — `crates/c3/src/cli/telemetry.rs:205`: the `--public-ref` suggestion is gone; `arena_votes.rs` asserts its absence.
- **F17-1 closed for delivery** — `crates/c3/src/telemetry/spool.rs:1019-1024` (2xx via `whole_body`); test `a_cut_answer_delivers_no_event_and_no_complaint`. The kind stays open elsewhere (finding 1).
- **F17-2 closed** — same change as F44-1.
- **F17-3 closed** — `client.rs:458` (`missing` now requires `noted`); test `a_leftover_that_cannot_be_removed_is_still_here`.
- **F17-4 closed** — `crates/c3/src/telemetry/complaint.rs:172-176` (`whole_body` + `from_slice`).
- **F17-5 closed** — `client.rs:805` ('a key here'), `:852` ('which keys are here cannot be told now').
- **F17-6 closed** — `complaint.rs:655` (empty-filter dropped): a blank ref becomes `Some("")`, refused by `is_public_ref` before any lock or write; test `a_blank_reference_is_none_of_the_stored_ones`.
- **F17-7 closed** — same as F44-2.
- **F17-8 partly open** — `complaint.rs:859` ('no salt {} names one') is true for a Missing/Blank salt, but when the record itself was read and names none (`complaint.rs:804-805`) the salt is never consulted, so the clause can still be untrue (finding 2).

## 2. Something of its own

No changed code breaks a K1-K23 sentence (K13/K15/K19/K20 checked against the new `send_due` arms and wordings; `rows::on_answer` untouched). Two changed sentences are untrue: the new comment at `spool.rs:1018` ('a 2xx removes the events here…') — a 400 also removes an event, on a body still read with `into_string` (finding 1) — and the reworded salt sentence (finding 2). The CHANGELOG sentence, the `cli/telemetry.rs:205` message and the votes wordings are true as far as read.

## 3. Another place of either kind

(a) **Finding 1 (major)**: `spool.rs:1023` reads non-2xx `/v2/events` answers with `into_string().unwrap_or_default()`, and the 400 arm (`spool.rs:894-912`) drops event i when `event_refusal` (`spool.rs:1318`) matches `events[i]:` in that text. Any truncated 400 (chunked clean-close, or close-delimited cut short — ureq returns partial text with Ok) removes a queued event on an answer not read whole; this falsifies 'every answer that removes something here is read by `whole_body` now' (`.collab/votes-b/state.md`, last entry). All other response readers in scope are whole (`wire.rs` post, `complain_to`, `delete_instance`, 2xx `post_events`).

(b) **Finding 3 (minor)**: `mod.rs:401-410` `read_or_create_salt` takes an unreadable salt for absent — a new salt is written over it (or an ephemeral id returned) and the event is sent under it; the old instance id, which `forget-me` needs, can be destroyed. **Finding 4 (note)**: `--status` says 'instance id: (none yet)' (`cli/telemetry.rs:567`), 'last flush : never' and '0 event(s)' (`spool.rs:1224`) for files that exist but cannot be read. **Finding 5 (note)**: `newest_ref` (`complaint.rs:1056-1057`) collapses an unreadable `refs.ndjson` via `.ok()?` where `stored_reference` errors; no in-scope caller found. Verified careful: `read_record`/`deletion_state`/`stored_reference`, `salt_identity_in`, `files.rs`, `read_json`, backfill's `read_findings`, the notice marker (R32).

## Requested checks

- **RC1** (finding 1; repo root; workspace-write; 15 min): loopback test posting to `/v2/events` a 400 chunked answer cut after `{"error":"events[0]:` with two queued events; settle when both lines stay in `spool.ndjson` and `rejected` is empty (today event 0 is dropped).
- **RC2** (repo root; workspace-write; 20 min): `cargo test -p c3 --test telemetry`, `cargo test -p c3 telemetry::votes`, `cargo test -p c3-cli --test arena_votes` on 8813f6f; settle when all pass — nothing was run here.
- **RC3** (finding 2; repo root; workspace-write; 10 min): seed `forget-pending.json` with `instance_id:""`, phase `pending`, beside a valid salt, run `forget_at` with `Some("CC-7Q")`; settle when the line makes no claim about the salt.
- **RC4** (finding 3; repo root; workspace-write; 10 min): hold the salt open denying read but allowing write, run one consultation with telemetry on; settle when no new salt is written and no event goes out under a fresh instance id.
- **RC5** (finding 5; repo root; read-only; 5 min): `grep -rn "newest_ref" crates/ plugin/`; settle by every caller handling the unreadable case or none existing.

Not read: tails of `classes.rs`/`event.rs`, `votes/names.rs`, most of `votes/tests.rs`, ureq sources, anything outside the named scope; no command, build or test was run.

---

### Findings

- **F20-1** [major] `crates/c3/src/telemetry/spool.rs:1023`, `crates/c3/src/telemetry/spool.rs:894`, `crates/c3/src/telemetry/spool.rs:1318`, `crates/c3/src/telemetry/spool.rs:1018` - post_events reads only 2xx /v2/events answers with whole_body; a non-2xx body is read with resp.into_string().unwrap_or_default() (spool.rs:1023), and send_batches' 400 arm (spool.rs:894-912) permanently drops event i from spool.ndjson when event_refusal (spool.rs:1318) matches 'events[i]:' in PostAnswer.error, which is that possibly-partial text (error is the raw body when the JSON does not parse, spool.rs:286-325). An answer that did not come whole therefore decides what is removed; the new comment at spool.rs:1018 ('a 2xx removes the events here, so one that did not come whole says nothing') is untrue, and the handoff's claim that every removal-deciding answer is now read by whole_body is false. Trigger: POST /v2/events answers 400 with a body cut after '{"error":"events[0]:' — chunked with a clean close inside a chunk, or close-delimited and cut short; ureq returns the partial text without error (the F41-1 trace), the regex matches, and event 0 is removed from the spool (up to REJECT_ROUNDS=3 per flush). Evidence: read-code: 2xx answers go through whole_body; the else branch reads resp.into_string().unwrap_or_default(); read-code: status == 400: event_refusal(&a.error) matched, events.remove(i+k), remove.push(line); remove_lines later rewrites spool.ndjson without that line; read-code: event_refusal is a regex 'events\[(\d+)\]\s*:\s*([^\r\n]*)' over a.error; PostAnswer::answer sets error to the raw body text when the body does not parse as a JSON object; inferred: ureq's ChunkDecoder returns EOF without error on a clean close inside a chunk, and into_string returns partial text with Ok on a cut close-delimited body; ureq sources were not re-read in this consultation; read-code: 'Every answer that removes something here, or stores a reference, is read by whole_body now' — contradicted by the 400 arm. Verify: RC1: loopback test answering 400 chunked, cut after '{"error":"events[0]:', with two queued events; assert both lines remain in spool.ndjson and report.rejected is empty (today event 0 is dropped). Remedy: Read every /v2/events answer body with whole_body (None treated as an empty body), or gate the per-event drop on the body having come whole; reword the spool.rs:1018 comment.
- **F20-2** [minor] `crates/c3/src/telemetry/complaint.rs:859`, `crates/c3/src/telemetry/complaint.rs:804` - F17-8 is only partly closed: the reworded 'and no salt {} names one' (complaint.rs:859) is printed whenever instance_id is empty and forget-pending.json exists, but when current = Some(record) the instance_id comes from the record (complaint.rs:804-805) and salt_identity_in is never called, so with a record that names none beside a salt that does name an instance the sentence is untrue — F17-8's second trigger (a hand-written record with an empty instance_id beside an existing salt) is still open. Trigger: forget-pending.json hand-written with instance_id '' and phase 'pending' (not cleanup_due) beside a valid salt; run c3 forget-me --public-ref CC-7Q --yes, or forget_at with Some("CC-7Q"). Evidence: read-code: let instance_id = match current.as_ref() { Some(p) => p.instance_id.clone(), None => match salt_identity_in(dir) {...} } — the salt is read only when there is no record; read-code: the instance_id.is_empty() branch prints the salt clause whenever FORGET_PENDING exists, without reading the salt in the Some(record) case; read-code: the original finding named both triggers: a Blank salt beside a non-record, and a valid pending record with an empty instance_id beside an existing salt. Verify: RC3: seed forget-pending.json with instance_id '' and phase 'pending' beside a valid salt, run forget_at with Some("CC-7Q"), and inspect the printed line. Remedy: In the instance_id.is_empty() branch, call salt_identity_in(dir) before speaking of the salt (say 'no readable salt names one' only when it was read and names none), or drop the salt clause when current is Some.
- **F20-3** [minor] `crates/c3/src/telemetry/mod.rs:403`, `crates/c3/src/telemetry/mod.rs:409` - read_or_create_salt (mod.rs:401-410) treats a salt that exists but cannot be read as absent: the failed read_to_string falls through, a new salt is generated and written over the path, and the event built with instance_id() is spooled and sent — something is sent because an unreadable file was taken for one that is not there (kind b). If the write succeeds, the previous instance id is destroyed and forget-me can no longer name the instance whose data sits at the intake; if the write also fails, each event goes out under an ephemeral, unstored id. Trigger: The salt file is present but read-denied (Windows share mode denying read while allowing write, or a transient denial), telemetry is on, and one consultation runs. Evidence: read-code: 'if let Ok(existing) = std::fs::read_to_string(&path)' — any Err falls through to minting a new salt and 'let _ = std::fs::write(&path, &salt)', both errors of the write ignored; read-code: salt_identity_in distinguishes Unreadable and its doc says such a salt 'may still name the deleted instance' (F19-2) — the producer path does not make that distinction; read-code: record_consultation builds the event with instance_id() and enqueues it via enqueue_built; inferred: the producer checks deletion_state (forget-pending.json) and the forgetting marker, not the salt, before build() runs under the lock. Verify: RC4: hold the salt open with a share mode denying read but allowing write (Windows), run one consultation with telemetry on, and observe whether a new salt is written and an event sent under a fresh instance id. Remedy: On a read error that is not NotFound, do not mint a salt: skip the event (or return the error) and never overwrite an existing path; treat the unreadable salt as unknown, as salt_identity_in does.
- **F20-4** [note] `crates/c3/src/cli/telemetry.rs:567`, `crates/c3/src/telemetry/spool.rs:1224`, `crates/c3/src/cli/telemetry.rs:540` - c3 telemetry --status takes files that exist but cannot be read for absent ones and says so (kind b, said-consequence only): an unreadable salt prints 'instance id: (none yet - the first event creates the salt)' because instance_id_if_exists_in maps Unreadable to None; an unreadable last-flush.json prints 'last flush : never' (read with .ok()); an unreadable spool.ndjson prints '0 event(s)' because counts() reads with unwrap_or_default (spool.rs:1224; pending() likewise). Trigger: Make salt, last-flush.json or spool.ndjson unreadable (e.g. a directory of that name, or an ACL denial) and run c3 telemetry --status. Evidence: read-code: let last = std::fs::read_to_string(&paths.last).ok().and_then(...); match telemetry::instance_id_if_exists() { None => println!('instance id: (none yet - the first event creates the salt)') }; read-code: pub fn counts() reads fs::read_to_string(self.path()).unwrap_or_default() — an unreadable spool counts as empty; read-code: instance_id_if_exists_in documents the Unreadable → None collapse and refers callers that must distinguish to salt_identity_in; print_status does not. Verify: Seed a directory named salt (reads fail) and run c3 telemetry --status; observe the 'none yet' line; likewise for spool.ndjson and last-flush.json. Remedy: Distinguish NotFound from other errors in these display reads and say 'cannot be read' instead of 'none'/ 'never' / '0'.
- **F20-5** [note] `crates/c3/src/telemetry/complaint.rs:1056` - newest_ref reads refs.ndjson with fs::read(...).ok()? — an unreadable file (not NotFound) collapses to None, 'no reference', where stored_reference (complaint.rs:1043-1053) returns Err for the same condition; any caller that treats None as 'none stored' would say or decide on a guess (kind b). No caller inside crates/c3/src/telemetry, cli/telemetry.rs or cli/arena.rs was found in this read-only pass. Trigger: refs.ndjson exists but cannot be read, and any caller of newest_ref runs. Evidence: read-code: pub fn newest_ref: newest_in(&String::from_utf8_lossy(&fs::read(refs_path(dir)).ok()?)) — every read error collapses to None; read-code: stored_reference returns Err(named("refs.ndjson", e)) for a non-NotFound read error — the careful counterpart exists in the same file; assumed: no in-scope caller of newest_ref found; callers outside the reviewed scope were not enumerated (no search tool available). Verify: RC5: grep -rn 'newest_ref' crates/ plugin/ and inspect each caller for whether None is treated as 'no reference stored'. Remedy: Make newest_ref return io::Result<Option<String>> like stored_reference, or delete it if it has no caller.

### Prior findings

_(none)_

## Verdict: HOLD

All eight asked findings are answered (F17-8 only in part), but the 400 per-event drop in spool.rs still removes queued events on an answer read with into_string rather than whole_body, keeping the F41-1 kind alive and falsifying the claim that every removal-deciding answer is now read whole.

### Blockers

_(none)_

### Unproven scenarios

- No command, build or test was run (read-only consultation); the new tests' compilation and passage are unverified, and the helpers they use (failing/Op/When in votes/tests.rs, enqueue_one in crates/c3/tests/telemetry.rs) are inferred present because the patch does not define them.
- ureq 2.x sources were not re-read; finding 1 relies on the F41-1 trace documented in earlier handoffs (ChunkDecoder EOF-ok on a clean close inside a chunk, into_string returning partial text with Ok).
- The tails of classes.rs (1938 lines) and event.rs (453 lines) and votes/names.rs were not read; no HTTP or telemetry-file access was seen in their heads.
- Callers of newest_ref outside the reviewed scope were not enumerated (no search tool).
- The production hub's answer framing is unverified; the stricter whole_body now also fails closed on RFC-legal duplicate identical Content-Length headers — an availability risk if a proxy emits them, not a safety one.
- Live hub turns, Windows sharing-denial behavior and lock contention were not exercised.

### First-run checklist (observable)

_(none)_
