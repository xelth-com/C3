# Handoff 36 - Codex: acceptance-r14-openai

Date: 2026-12-15 17:09 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from roster, model from roster; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: dbb1b871-7d79-4ca3-b367-0d811b0b65b7.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-5c0a93c03d194d25ac1aaed09fa73527.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-84c8a10f044844c7b3ffe399aa55840d` of revision ed331012e678c5171a3a2551275e9ca82432f91b (--rev ed331012e678c5171a3a2551275e9ca82432f91b; removed after the run).
Parent thread: (none - new thread). Result thread: `01a27a73-f7bf-70d3-a3d3-7161410f784a` (source: events).
Brief: `.collab/workers-waves-1-3/handoffs/34-claude-workers-waves-1-3-remediation-r13.md` (sha256 0a405d00b22b). Reviewed: ed33101, base ed331012e678c5171a3a2551275e9ca82432f91b, tree sha256 9adc3dba9956, 0 changed files. Live HEAD at launch: ed331012e678c5171a3a2551275e9ca82432f91b.
Bridge outcome: usable reply. Wall time: 214.4 s. Tokens: in 592542 (cached 535345), out 6182, reasoning 826.
Quota (rollout): 5h 48% until 17:54; wk 50% until Dec 19; this run 592542 input tokens (535345 cached) in 17 calls, max 57149 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s. Range: `448ee14..ed33101` - the range changes 15 files, 5810 lines (5622 insertions, 188 deletions).
Verdict: HOLD - The first unsupported-rename publication can still silently overwrite another program's saved bytes after exclusive creation and before C3's first write. Findings: 1 blocker, 0 major, 2 minor, 0 note (F36-1..F36-3, tracked in `findings.json`). Structured reply: `handoffs/36-codex-acceptance-r14-openai.reply.json`.
Raw event stream: `handoffs/36-codex-acceptance-r14-openai.events.jsonl`.
Verbatim reply follows.

---

## Round-14 acceptance — HOLD

**One blocker remains.** Fix the first-stream write in `extend_in_place` before merging. The other two findings are follow-ups.

### 1. F33-1 — Fixed

Keeping the previous PID is correct. Claim rollback restores the previous outcome and attempt, for which that PID remains valid evidence. A successful launch commits the new PID, start time, `running` outcome and cleared claim together (`isolate.rs:1459–1463`).

The new predicate at `reconcile.rs:295–299` correctly limits conclusive PID evidence to `running` without a pending claim. Positive process matches still refuse reconciliation before that predicate runs. I checked the other recorded-child consumers, including admission, resume and discard. I found no other path that treats the predecessor's death as proof that a newer launch has ended. The new regression exercises the relevant persisted state.

### 2. F33-2 — Still open, through a different write operation

**Finding #1 is blocking.** The overwrite-capable rename is gone. However, the first-stream branch creates `events.jsonl` with `write(true).create_new(true)` and writes at offset zero. Exclusive creation protects the name only at creation.

On an unsupported no-replace filesystem, another checkout program can open the newly visible empty file and save `mine` before C3 writes its longer first event. C3 overwrites all four saved bytes. The file then contains exactly C3's expected stream, so verification succeeds and the ledger accepts it. This destroys independently saved work under Handoff 34's bar.

The existing first-stream test injects the competing write at `work-events-publish`, too early to expose this. Use `work-events-in-place` instead. Require append semantics on the exclusive-create handle too, or refuse the fallback safely.

For existing history, the append handle and byte comparison address the previous overwrite defect. The final readback still has a concurrent replacement window (finding #2).

### 3. `verify_published_held` — Qualified yes for bytes, no absolute identity guarantee

The retry is restricted to `NotFound` and repeats the file ID, byte and applicable mode checks. Different observed bytes fail. The consumable-marker exception remains intentional.

Closing the staged handle permits file ID reuse before the retry. A replacement with a recycled ID and identical bytes can pass (finding #3). The new test replaces the file while the staged handle is still open, so it cannot establish identity across that gap. I found no concrete loss of work from this identical-content case.

### 4. Other defects and scope

Findings #2 and #3 are follow-ups. No additional blocker found. I verified HEAD, the supplied patch SHA-256 and equality of all six patch sections against the range. I read the relevant handoff and prior-review sections and traced the affected code. I skipped excluded collaboration artifacts, unrelated historical review material and unchanged implementation outside those traces. No build, Cargo command or write was performed.

## Requested checks

- **RC1** — Repository root, workspace-write, 15 minutes. Extend `f33_2_without_an_exchange_nothing_is_replaced` with a fresh first attempt, both unsupported hooks and `work-events-in-place|write:<events-path>|mine`. Use a longer first event. Run `cargo test -p c3 --lib f33_2_`. Finding #1 is resolved only if the saved bytes survive and publication refuses the conflicting stream.
- **RC2** — Linux repository root, workspace-write, 15 minutes. Add a test barrier immediately after opening the final readback handle, replace the public name with a sentinel, then resume verification. Observe whether publication reports success despite the sentinel remaining at the name (finding #2).
- **RC3** — Linux repository root, workspace-write, 20 minutes. Add a barrier after `drop(staged)` on the hidden-file retry and exercise recreation with identical bytes and a recycled file ID on a filesystem that reuses IDs. Record both IDs and the result. A successful replacement confirms finding #3; failure to obtain reuse is inconclusive.

---

### Findings

- **F36-1** [blocker] `crates/c3/src/contain.rs:293`, `crates/c3/src/contain.rs:1649`, `crates/c3/src/contain.rs:1670`, `crates/c3/src/contain.rs:1671`, `crates/c3/src/contain.rs:1676`, `crates/c3/src/work/isolate/events.rs:169`, `crates/c3/src/work/isolate/tests_r13.rs:107`, `docs/work-mode.md:73` - The first-stream fallback can overwrite independently saved bytes and report success. Exclusive creation returns a non-append handle positioned at offset zero. A competing in-place save after creation can be completely erased by C3's first write, leaving exactly the expected bytes and passing verification. Trigger: A filesystem returns Unsupported for the first no-replace rename. After C3 creates the empty events.jsonl, another checkout program writes a shorter payload into that same file before C3 writes the first event. The competing payload is lost without a displaced copy or error. Evidence: read-code: Unsupported strict publication with successful cleanup enters extend_in_place with basis None for the first stream.; read-code: The None branch uses write(true).create_new(true) without append. Only the Some branch enables append. The in-place race point precedes write_hook, and success requires only matching final ID and bytes.; read-code: The normal write uses write_all at the handle's current position. The existing write race hook performs an independent std::fs::write to the named file.; read-code: The first-stream test writes before exclusive creation. Only a later attempt is tested at work-events-in-place.; inferred: A four-byte competing save followed by an eight-byte C3 write from offset zero leaves only C3's eight bytes, so the final equality check succeeds. Verify: Run RC1 with a first-attempt payload longer than the competing sentinel and check both the returned result and the exact surviving bytes. Remedy: Create the first stream with exclusive creation, no-follow and append semantics on the same handle, retaining regular-file and link-count validation. Refuse publication where those guarantees cannot be provided. Add the post-creation competing-write regression and cover partial writes in this branch. Supersedes: F33-2.
- **F36-2** [minor] `crates/c3/src/contain.rs:1675`, `crates/c3/src/contain.rs:1093`, `crates/c3/src/contain.rs:1095`, `crates/c3/src/contain.rs:723`, `crates/c3/src/work/isolate/events.rs:222` - Follow-up. The new publication checks can report success when the public name has already been replaced during readback. The comparison establishes the contents of the opened descriptor without revalidating the directory entry after reading. Trigger: On Unix, a checkout editor atomically replaces events.jsonl while C3 is reading a large final verification stream through the already-open descriptor. The old descriptor still returns the expected bytes and ID, while the named file contains the editor's replacement. Evidence: read-code: open_read_and_id_in opens the name once, obtains identity from that handle, reads to EOF and returns without checking the name again.; read-code: Both the new append verification and the new retry accept the descriptor's returned identity and bytes.; read-code: A successful publication advances the ledger to the expected digest without another public-name check.; inferred: A replacement during readback can preserve the competing file yet make publication report a success inconsistent with the public name. The next history digest check provides a subsequent refusal. Verify: Run RC2 and compare the reported publication result with the named file and trusted digest after releasing the readback barrier. Remedy: Revalidate the named file's identity after reading while retaining the readback handle. Document the observation boundary for concurrent changes and avoid promising that every concurrent edit necessarily produces artifact_error.
- **F36-3** [minor] `crates/c3/src/contain.rs:397`, `crates/c3/src/contain.rs:720`, `crates/c3/src/contain.rs:723`, `crates/c3/src/contain.rs:731`, `crates/c3/src/contain.rs:4298` - Follow-up. The retry after closing the staged file cannot guarantee that the observed file is the original staged object. A replacement with the same recycled device/inode pair, exact bytes and applicable mode passes the retry. Trigger: The first verification sees a missing destination after another program unlinks the staged object. Closing the staged handle releases its ID. Before the retry, a program creates a replacement with identical contents and mode on a filesystem that reuses that ID. Evidence: read-code: FileId contains only device and inode or their Windows equivalents. The retry runs after the staged handle is dropped.; read-code: The verifier documents an open-handle guarantee against ID reuse, but the retry no longer holds that handle. Byte and mode checks still apply.; read-code: The replacement test runs at held-renamed, before the staged handle closes, and cannot exercise reuse after close.; inferred: An identical-content recreation with a recycled ID is indistinguishable to this verifier. No destructive consequence was established. Verify: Run RC3 with recorded original and replacement identities and a synchronization point between close and retry. Remedy: Use an additional stable creation or generation identity where supported, or explicitly narrow the retry's documented guarantee to matching observable identity, bytes and mode. Correct the verifier comment and test the post-close interval.

### Prior findings

- F32-1 - not-checked - Recorded follow-up outside this delta review.
- F32-2 - not-checked - Recorded follow-up outside this delta review.
- F32-3 - not-checked - Recorded follow-up outside this delta review.
- F32-4 - not-checked - Recorded follow-up outside this delta review.
- F32-5 - not-checked - Recorded follow-up outside this delta review.
- F33-1 - fixed - The previous child is conclusive only for running without a pending claim. Rollback preserves the appropriate identity and launch commit replaces it.
- F33-2 - still-open - The overwrite-capable rename was removed, but the replacement first-stream implementation still destroys competing saved bytes. Finding #1 supersedes the original mechanism.
- F33-3 - not-checked - Recorded follow-up outside this delta review.
- F33-4 - not-checked - Recorded follow-up outside this delta review.
- F33-5 - not-checked - Recorded follow-up outside this delta review.
- F33-6 - not-checked - Recorded follow-up outside this delta review.
- F33-7 - not-checked - Recorded follow-up outside this delta review.
- F33-8 - not-checked - Recorded follow-up outside this delta review.

## Verdict: HOLD

The first unsupported-rename publication can still silently overwrite another program's saved bytes after exclusive creation and before C3's first write.

### Blockers

- **F36-1** `crates/c3/src/contain.rs:293`, `crates/c3/src/contain.rs:1649`, `crates/c3/src/contain.rs:1670`, `crates/c3/src/contain.rs:1671`, `crates/c3/src/contain.rs:1676`, `crates/c3/src/work/isolate/events.rs:169`, `crates/c3/src/work/isolate/tests_r13.rs:107`, `docs/work-mode.md:73` - The first-stream fallback can overwrite independently saved bytes and report success. Exclusive creation returns a non-append handle positioned at offset zero. A competing in-place save after creation can be completely erased by C3's first write, leaving exactly the expected bytes and passing verification. Verify: Run RC1 with a first-attempt payload longer than the competing sentinel and check both the returned result and the exact surviving bytes. Remedy: Create the first stream with exclusive creation, no-follow and append semantics on the same handle, retaining regular-file and link-count validation. Refuse publication where those guarantees cannot be provided. Add the post-creation competing-write regression and cover partial writes in this branch.

### Unproven scenarios

- The corrected first-stream race and partial-write behavior have not been executed. The blocker follows from the inspected handle options and operation ordering.
- A real interrupted self-fix with a surviving markerless Unix worker was not executed. The new test constructs the ledger state.
- Concurrent replacement during final readback and actual file ID reuse after close were not reproduced.
- Native Windows, WSL DrvFs and macOS behavior was not independently run. The handoff's test results were not independently verified.
- Excluded collaboration artifacts, unrelated historical review sections, unchanged code outside the affected traces and the previously recorded follow-ups were intentionally omitted.

### First-run checklist (observable)

- [ ] On a filesystem without no-replace support, observe a competing first-stream save after exclusive creation. The competing bytes must survive, publication must refuse the conflict, and the run must report artifact_error without becoming apply-eligible.
- [ ] For uncontested initial and resumed attempts, compare the exact public events.jsonl bytes with the expected history and attempt. Its SHA-256 must equal the sole final events_digests entry, with exactly one resume separator per resumed turn.
- [ ] Interrupt a Unix self-fix after spawn and before PID commit. Observe launching with a pending claim and the previous PID. Unconfirmed reconciliation and discard must refuse while the worktree remains intact. A positively identified surviving worker must block even confirmed reconciliation.
- [ ] On DrvFs, observe successful run.json and ledger publication with the expected generation and exact contents, without a spurious gone-again error. Removed or differently populated destinations must still fail verification.
- [ ] After a successful worker launch, observe running with the new child PID and start time, no pending claim, and no second worker admitted for the same run.
