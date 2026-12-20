# Handoff 15 - Meta Muse (muse): closure-answers-meta

Date: 2026-12-20 18:03 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 2ce52251-edb7-48d7-a04f-0408b6714dea.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-097a04b0ef334a4395ba8ba3e03cf89d.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2945f-9582-7a62-a19e-cf11b429c1a1` (source: events).
Brief: `.collab/votes-b-delta/handoffs/13-claude-closure-answers.md` (sha256 75d8bc02b37b). Reviewed: 2241c66, base 2241c6613af92f5cc5b1bacf69cf5462e761227e, tree sha256 9df707b7e15f, 0 changed files.
Bridge outcome: usable reply. Wall time: 613.5 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b-read\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A chunked answer that also carries Content-Length still confirms, so keys can be dropped and deletions reported without confirmation. Findings: 1 blocker, 1 major, 1 minor, 1 note (F15-1..F15-4, tracked in `findings.json`). Structured reply: `handoffs/15-muse-closure-answers-meta.reply.json`.
Raw event stream: `handoffs/15-muse-closure-answers-meta.events.jsonl`.
Verbatim reply follows.

---

# Handoff 13 diff review

HOLD — one blocker reopens F41-1; wording fixes below it.

## 1. A fault: lost vote/key/proof, unconfirmed deletion reported, forbidden send?

Yes, one (finding #1). Intake answers 200 with `Transfer-Encoding: chunked` plus `Content-Length: 96`, chunk size `61`, the 96-byte yes, then close. `whole_body` sees CL 96, the chunk decoder yields 96 without error, lengths match, so it confirms. For forget/DELETE it drops the retiring key and reports deletion; for case POST it acks. A complete chunked body with matching CL confirms too, against “chunks confirm nothing”. No other Q1 fault found on the changed paths: DELETE needs 2xx plus `ok:true` with no redirect, an unreadable record blocks, a refused intake starts no sender, the lock wait is capped.

## 2. A printed line untrue in some file state?

Yes (finding #2). With active B and due B beside a new retiring A, `sent` says “the deletion of another key’s votes comes first” and the retiring header says “kept only to delete”. A sender that read Active B before A appeared keeps POSTing B after A appears (one key read, per-message lock), so B goes before the deletion finishes. Same-key variant: sender reads Active k, C4 retires k between two messages, the next case body signed with k goes while the display says only to delete. C4’s own line qualifies in-flight senders; `sent` does not. Minor: two gone messages refused 413 then 400 print “2 not confirmed (the hub answered 400)” (finding #3).

## 3. Is an F41-1..12 not closed, or same-kind elsewhere?

F41-1 not fully closed (see 1: both-headers variant). F41-9 not fully closed (see 2: “comes first”/“only to delete” still predict). F41-2, 3, 4, 5, 6, 7, 10, 11, 12 read as closed with new tests. F41-8 core closed (no-names no longer tied to not-counting); its example “with one reply C3 left no mark in” is ambiguous because a single unmarked reply yields NotMine and no message — note (finding #4). Same-kind: multi-missing status merge; `telemetry --forget` ignores a non-blank invalid ref on resume (only blank is rejected pre-lock), left as note since R41 names `forget-me`.

## Coverage

Read the patch fully plus `answer.rs`, `votes/wire.rs`, `spool.rs` locks, `sender.rs`, `complaint.rs` forget/DELETE/record paths, votes sender/C4/display, CLI forget, `hub()`/`switch()`, `cases.rs` mine/whole, and touched tests. Did not run code or tests, did not read ureq source, full files outside the cited ranges, hub/model/vectors, or history.

## Requested checks

RC1: add a raw-mock answer with `transfer-encoding: chunked` plus `content-length: 96`, chunk `61`, 96-byte yes then close (plus a whole-chunked variant), drive votes forget and `delete_instance` through it, and require nonzero exit, retiring key/salt kept, and no deleted line; working directory repository root; permission workspace-write; observation settling it is confirm-vs-status-only on both variants; budget 20 min (finding #1).

---

### Findings

- **F15-1** [blocker] `crates/c3/src/telemetry/answer.rs:11`, `crates/c3/src/telemetry/votes/wire.rs:116`, `crates/c3/src/telemetry/complaint.rs:562` - whole_body confirms a chunked answer whenever Content-Length is also present and equals the bytes the chunk decoder yielded, including a truncated chunk and a complete chunked body, violating R40 made exact and the accepted 'chunks confirm nothing'. Trigger: Intake answers 200 with Transfer-Encoding: chunked and Content-Length: 96, chunk header 61 (97), 96-byte {"ok":true} yes, then close (or complete chunks totaling 96); used for POST /v2/arena and DELETE /v2/instances. Evidence: read-code: whole_body checks only content-length presence, <=MAX, and length equality; it never looks at transfer-encoding.; read-code: chunked regression cases all omit content-length; no both-headers case exists.; inferred: Pinned ChunkDecoder returns Ok on truncated chunk (zero-byte read with remaining>0), so the 96-byte prefix arrives without a read error. Verify: Run RC1 both-headers mock and require the complete-response control to confirm while truncated and whole-chunked variants leave the queued message and retiring key intact. Remedy: Return None when transfer-encoding is present (or contains chunked) before the CL check; add truncated and whole both-headers regressions for case, forget, and DELETE.
- **F15-2** [major] `crates/c3/src/telemetry/votes/client.rs:791`, `crates/c3/src/telemetry/votes/client.rs:836` - Retiring display lines predict future sending ('kept only to delete', 'the deletion of another key's votes comes first') but an already-running sender with a pre-retirement read keeps sending case messages after retirement appears. Trigger: Active B with due B; sender reads Active B and sends first message; another process creates retiring A (or C4 retires same key k) between messages; display shows retiring lines while the first sender POSTs the next B/case body. Evidence: read-code: Sender reads keys once in send_until, clones k, then loops POSTs; per-message home.lock() allows retire to interleave between messages.; read-code: C4 NotConfirmed line explicitly qualifies in-flight ('one that is sending already still may') while sent lines do not. Verify: Code-inspect the single-read sender plus a two-Run interleave test: start Run1 on Active B, retire A, finish Run1, and record whether B POSTs after the retiring display. Remedy: Qualify like the C4 line, e.g. a run that reads this state sends no new vote with it while an in-flight sender may finish, and describe the other message as queued under retirement precedence without asserting order.
- **F15-3** [minor] `crates/c3/src/telemetry/votes/client.rs:457`, `crates/c3/src/telemetry/votes/client.rs:491` - With two gone messages refused differently, the missing line attributes one hub status to both. Trigger: Two due messages, both files removed mid-flight, hub answers 413 then 400; line says '2 not confirmed, and no longer queued here (the hub answered 400)'. Evidence: read-code: away = reply.words() overwrites per missing message, then one away is shown for the whole missing count. Verify: Extend the gone-refusal test to two messages with distinct statuses and inspect the missing line. Remedy: Collect distinct reply.words() values and join them, or omit the parenthetical status when mixed.
- **F15-4** [note] `crates/c3/src/telemetry/mod.rs:61` - Notice example 'a case with one reply C3 left no mark in' reads as exactly one unmarked reply, which yields NotMine (no message), not a fingerprints-without-names message; true only as a mixed-mark case. Trigger: Contested and decided case with a single unmarked reply by the current key. Evidence: read-code: mine is any-marked; snapshot returns NotMine when mine is false, empty outcome only when mine but not whole.; read-code: Notice claims some messages hold fingerprints without names, 'such as that of a case with one reply C3 left no mark in'. Verify: Compare the notice against snapshots for a single-unmarked case (expect none) and a mixed-mark case (expect empty outcome). Remedy: Restore 'a reply' or say 'with marked and unmarked replies'.

### Prior findings

_(none)_

## Verdict: HOLD

A chunked answer that also carries Content-Length still confirms, so keys can be dropped and deletions reported without confirmation.

### Blockers

- **F15-1** `crates/c3/src/telemetry/answer.rs:11`, `crates/c3/src/telemetry/votes/wire.rs:116`, `crates/c3/src/telemetry/complaint.rs:562` - whole_body confirms a chunked answer whenever Content-Length is also present and equals the bytes the chunk decoder yielded, including a truncated chunk and a complete chunked body, violating R40 made exact and the accepted 'chunks confirm nothing'. Verify: Run RC1 both-headers mock and require the complete-response control to confirm while truncated and whole-chunked variants leave the queued message and retiring key intact. Remedy: Return None when transfer-encoding is present (or contains chunked) before the CL check; add truncated and whole both-headers regressions for case, forget, and DELETE.

### Unproven scenarios

- ureq header() plus into_reader() behavior when Content-Length and Transfer-Encoding are both present (inferred from F41-1, not executed)
- in-flight sender versus retire interleave for the retiring display (code-read only, not executed)
- multi-missing mixed-status line (code-read only, not executed)

### First-run checklist (observable)

_(none)_
