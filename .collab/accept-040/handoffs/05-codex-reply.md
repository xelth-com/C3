# Handoff 05 - Codex: reply

Date: 2026-12-30 19:02 local. Author: Codex (model gpt-6.3-astra, effort max), Codex CLI 0.180.0.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.180.0).
Preflight: ok: Logged in using ChatGPT.
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 2 of 42 for -Provider openai (nothing applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 5ad09ba7-4476-49f3-b8c1-27d97967be00.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="max" -c model_provider="openai" -o /tmp/codex-consult-last-b85066fe11744484a83926460b4a56a1.md --output-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json -` (prompt on stdin).
Tree: the reviewer ran in the live checkout `/home/radxa/C3-hosts/031-review` at 9f4100b0f3e9785d7a2d6df9a5d5f94c35da62a0.
Parent thread: (none - new thread). Result thread: `01a2c81a-1cef-7022-a750-573b575470c8` (source: events).
Brief: `.collab/accept-040/last.md` (sha256 d4142020801b). Reviewed: 9f4100b, base 9f4100b0f3e9785d7a2d6df9a5d5f94c35da62a0, tree sha256 16256ba21d93, 0 changed files.
Bridge outcome: usable reply. Wall time: 263.6 s. Tokens: in 1532323 (cached 1460650), out 10254, reasoning 4805.
Quota (rollout): 5h 7% until 23:58; wk 28% until Jan 6; this run 1532323 input tokens (1460650 cached) in 36 calls, max 71568 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget off.
Warnings: 25 tracked file(s) hold a key-shaped value a reviewer can read and send to its vendor: .collab/parity-0.6.1-2026-10-08/handoffs/93-codex-codex-0.2.3-acceptance-3.events.jsonl, .collab/release-0.2.28/.consult.detached-30dc2ed4.log, .collab/release-0.2.28/handoffs/13-zcode-closure-2.md, .collab/release-0.2.28/handoffs/13-zcode-closure-2.reply.json, .collab/release-0.2.5/.consult.detached-f67bd985.log, .collab/release-0.2.5/handoffs/46-grok-reply-grok.md, .collab/release-0.2.5/handoffs/46-grok-reply-grok.original.md, .collab/release-0.2.5/handoffs/46-grok-reply-grok.reply.json, .collab/review-2026-10-30/.consult.detached-97f4f646.log, .collab/review-2026-10-30/handoffs/03-claudecode-refactor-review-panel-zai-claude.md and 15 more; 25 tracked file(s) over 1 MB were not checked for keys: .collab/arena/sessions.json, .collab/c3-work/work/01-ZAI-claude-glm-5.3/events.jsonl, .collab/consilium-2026-10-14/handoffs/04-claudecode-panel-a-measure-mimo-claude.events.jsonl, .collab/consilium-2026-10-14/handoffs/11-claudecode-panel-a-measure-zai-claude.events.jsonl, .collab/consilium-2026-10-14/handoffs/24-claudecode-panel-b-watch-browser-zai-claude.events.jsonl, .collab/consilium-2026-10-14/handoffs/28-codex-panel-b-ZAI-2.events.jsonl, .collab/consilium-2026-10-14/sessions.json, .collab/consilium-2026-10-22/handoffs/06-claudecode-reply-zai-claude.events.jsonl, .collab/consilium-2026-10-22/handoffs/13-claudecode-reply-zai-claude.events.jsonl, .collab/consilium-2026-10-29-test-workers/handoffs/02-claudecode-cross-model-tests-zai-claude.events.jsonl and 15 more; secret-shaped values were taken out of the run's files - `05-codex-reply.events.jsonl`: openai-key (1 line); ACCEPT with 6 unchecked prior blocker(s) (F01-1, F01-3, F01-6, F01-7, F01-8, F01-10)..
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - F04-1 is closed for the reported cancellation scenario, and the reviewed changes introduce no blocker or major defect in ordinary use. Findings: 0 blocker, 0 major, 3 minor, 0 note (F05-1..F05-3, tracked in `findings.json`). Structured reply: `handoffs/05-codex-reply.reply.json`.
Raw event stream: `handoffs/05-codex-reply.events.jsonl`.
Verbatim reply follows.

---

## Acceptance decision

**ACCEPT.** The previous major is closed. I found no release blocker in these nine changed paths. Three narrower issues remain worth addressing after release.

## Answers by number

1. **Fixed.** An existing C3 temporary file under the other temporary directory makes cleanup incomplete. `settle` returns `Kept`, preserving the reservation. The new cancellation regression expects exit 1, the original `TMPDIR` hint, and successful cleanup on retry.
2. **Fixed for ordinary C3 runs.** Temporary removal now precedes the recovery disposition. An error contributes to `left_over`, produces a warning and retains the record while preserving a usable reply's exit 0. Finding #3 covers an unusual path representation case.
3. **Still open, deferred.** The repair launching record is still written before its temporary paths are registered.
4. **Fixed for Codex.** Successful continuation and repair select the corresponding last-message file. Publication failure exempts that file from immediate and recorded cleanup. Finding #1 concerns other engines.
5. **Still open, deferred.** The quota-cache implementation is unchanged.
6. **Fixed.** `Change::line` produces status and path only. JSON exposes transition explanations separately in `passages`. The regression checks both the recreated file and an ordinary subsequent finish.
7. **Still open, deferred.** The panel aggregation implementation is unchanged.
8. **Fixed by documentation.** The changelog acknowledges that an unreadable record can stop reconciliation or discard before ledger closure.

## Worker regression

The correction is appropriate. `write_own_record` uses the held run directory when available, propagates lookup errors, and opens by pathname only when no directory is held. Publication still goes through the generation-aware writer.

## Remaining limits

The non-Codex publication diagnostic, earlier removal of the raw-mode recovery file, and lossy temporary-path representation are narrow failure cases. None warrants holding this release under the brief's ordinary-use criterion.

I verified that the supplied patch and the Git range have identical SHA-256 digests. I read all nine changed paths, the named findings document and relevant function ranges. I did not reread unrelated implementations from earlier rounds, the complete release history, or the full test suite. No builds or tests were run, as requested. The first-run observations below remain necessary.

---

### Findings

- **F05-1** [minor] `crates/c3/src/consult/orchestrate/secondary.rs:379`, `crates/c3/src/consult/orchestrate/secondary.rs:901`, `crates/c3/src/consult/orchestrate/secondary.rs:1128`, `crates/c3/src/consult/orchestrate/mod.rs:7199`, `crates/c3/src/consult/orchestrate/mod.rs:7205` - A successful non-Codex continuation or format repair can produce an 'original kept at' diagnostic naming a temporary last-message file that the engine was never asked to create. Trigger: A non-Codex engine returns a successful secondary reply through its event stream, then publication of the handoff .reply.json fails. Evidence: read-code: Only the Codex request receives output_last_message. Other engines receive None and their turn files comprise events and stderr.; read-code: Both successful secondary paths assign reply_file unconditionally.; read-code: Publication failure reports and exempts the selected path without confirming that it contains the reply. Verify: Use a non-Codex secondary-turn fixture with a successful structured reply and a directory blocking .reply.json publication. Check that the reported retained path exists and contains the selected reply. Remedy: Record a last-message source only for engines that actually produce it. Otherwise preserve the selected reply in a verified fallback file or accurately identify the retained event stream.
- **F05-2** [minor] `crates/c3/src/consult/orchestrate/mod.rs:7189`, `crates/c3/src/consult/orchestrate/mod.rs:7237`, `crates/c3/src/consult/orchestrate/mod.rs:7731`, `crates/c3/src/consult/orchestrate/mod.rs:7915`, `crates/c3/src/consult/orchestrate/mod.rs:7924` - Moving temporary cleanup ahead of the write lock removes the raw-mode last-message file before the Markdown handoff is committed, eliminating a previously available recovery copy if the commit is blocked. Trigger: A Codex --raw consultation produces a usable last message, then another writer holds the task write lock until the commit times out. Evidence: read-code: Raw mode skips .reply.json publication, while normal settlement removes the temporary last message immediately.; read-code: The Markdown handoff awaits the commit. The timeout returns before that commit and describes an empty reply_json_record as nothing to keep.; read-code: Previously this early return preceded the final temporary-file removal block. Verify: Run a raw-mode fixture with a distinctive last message and force the write-lock timeout. Inspect the retained record, last-message file, handoff and event stream for an independently recoverable copy. Remedy: Keep the selected raw-mode last message until a durable handoff exists, or save a recoverable fallback before removal and name it on commit failure.
- **F05-3** [minor] `crates/c3/src/consult/release.rs:69`, `crates/c3/src/consult/release.rs:98`, `crates/c3/src/consult/release.rs:124`, `crates/c3/src/consult/orchestrate/mod.rs:7237` - Normal temporary cleanup now relies on lossy UTF-8 path serialization. On Unix a temporary directory containing non-UTF-8 bytes can leave an existing output behind while settlement reports success. Trigger: A run creates a C3 temporary output under an OS-native TMPDIR containing an invalid UTF-8 byte, and the corresponding replacement-character pathname does not exist. Evidence: read-code: name_temp_files serializes each PathBuf with to_string_lossy.; read-code: Removal reconstructs a path from the serialized string and treats NotFound as successful cleanup.; read-code: The ordinary C3 path now cleans through the serialized record where the previous finalizer used the original PathBuf values.; inferred: The reconstructed name can differ from the actual output path, making an existing file appear absent. Verify: In a Unix release-helper fixture, create an output under a temporary directory with a non-UTF-8 byte in its name, register it, invoke end_temp_files and inspect the original OS-native path. Remedy: Use the original PathBuf values during normal settlement and retain a lossless representation for recovery, or explicitly refuse unrepresentable temporary roots before launching.

### Prior findings

- F01-1 - not-checked - Detached pruning and its liveness checks were outside this brief.
- F01-2 - fixed - The inspected finalizer passes survivor evidence to at_the_end, which returns before tree removal and handoff cleaning.
- F01-3 - not-checked - Member cancellation and panel reservation cleanup were outside scope.
- F01-4 - not-checked - The inspected settlement retains removal errors, but the complete worktree removal and cancellation paths were not rechecked.
- F01-5 - not-checked - Panel preparation and parent recovery were outside scope.
- F01-6 - not-checked - Structured JSON key cleaning was outside scope.
- F01-7 - not-checked - Serialized contextual redaction was outside scope.
- F01-8 - not-checked - Isolated hidden-content detection was outside scope.
- F01-9 - not-checked - Isolated executable-bit detection was outside scope.
- F01-10 - not-checked - The writer retains generation checks. Reconciliation and pending synchronization callers were not revisited.
- F01-11 - not-checked - Detached roster selection was outside scope.
- F01-12 - fixed - The inspected finish path reads committed changes back, checks hook additions and reports the resulting paths.
- F01-13 - fixed - run_finish checks the caller's index tree after configured checks and again before the staged scan.
- F01-14 - not-checked - The JSON output includes left_out_hidden, but hidden-file discovery was not rechecked.
- F01-15 - not-checked - The migration implementation determining gitignore_added was outside scope.
- F01-16 - not-checked - Dashboard collection and bounded cache reads were outside scope.
- F01-17 - not-checked - Provider probe timeout handling was outside scope.
- F01-18 - not-checked - Balance hold calculations were outside scope.
- F01-19 - not-checked - Reset comparisons were outside scope.
- F01-20 - not-checked - The shipped consultation skill was outside scope.
- F01-21 - not-checked - Patch scope matching was outside scope.
- F03-1 - not-checked - Scalar JSON Lines cleaning was outside scope.
- F03-2 - not-checked - Case-insensitive ignore matching was outside scope.
- F03-3 - fixed - The inspected writer propagates unreadable-record errors. Only confirmed absence permits creation without existing bytes.
- F03-4 - not-checked - The writer requests strict exchange and reports retained displaced records. The exchange implementation and race fixture were not rechecked.
- F03-5 - fixed - The C3 finalizer records secondary outputs and skips temporary removal when survivor evidence exists.
- F03-6 - fixed - Change::sum reports recreation as M with a separate transition note, and the regression checks the resulting status.
- F03-7 - not-checked - Quota-cache persistence was outside scope.
- F03-8 - fixed - The inspected finalizer carries receipt.cleanup_warning into the summary. Detached panel aggregation remains separately tracked by F04-7.
- F04-1 - fixed - An existing named output in another temporary directory makes settlement incomplete, retains the record and provides the original directory hint.
- F04-2 - fixed - Ordinary C3 temporary removal failures now contribute warnings and retain the recovery record before the commit disposition is chosen.
- F04-3 - still-open - Explicitly deferred. The repair launching record still precedes temporary-path registration.
- F04-4 - fixed - Successful Codex continuation and repair now identify and exempt the selected original. Finding #1 covers a separate non-Codex case.
- F04-5 - still-open - Explicitly deferred in the brief. No quota-cache changes appear in the reviewed range.
- F04-6 - fixed - Machine-readable status entries contain paths without explanatory suffixes. Transition notes are separate.
- F04-7 - still-open - Explicitly deferred. Member summaries still follow the separate panel reporting path, which this patch does not change.
- F04-8 - fixed - The changelog now accurately allows an unreadable record to prevent ledger closure.

## Verdict: ACCEPT

F04-1 is closed for the reported cancellation scenario, and the reviewed changes introduce no blocker or major defect in ordinary use.

**WARNING: ACCEPT with 6 unchecked prior blocker(s) (F01-1, F01-3, F01-6, F01-7, F01-8, F01-10).**

### Blockers

- **F01-1** (prior, not-checked) `crates/c3/src/consult/detach.rs:2224` - Detached pruning can remove a throwaway worktree while its reviewer process is still alive.
- **F01-2** (prior, fixed) `crates/c3/src/consult/orchestrate/mod.rs:6585` - The normal finalization path can rewrite a surviving turn's files and dispose of its worktree even when C3 has retained evidence that processes of that turn are still running.
- **F01-3** (prior, not-checked) `crates/c3/src/panel/run.rs:1486` - --cancel --member can return 0 after the panel has failed to clean the member's files or release its reservation.
- **F01-6** (prior, not-checked) `crates/c3/src/pack/clean.rs:352` - Cleaning can rename structural JSON fields and collapse distinct keys into one, silently losing findings or making existing consultations disappear from the typed ledger.
- **F01-7** (prior, not-checked) `crates/c3/src/pack/clean.rs:163` - A match visible only in serialized JSON can cause an entire structured reply to be replaced with a withheld event, destroying unrelated reply content and recovery information.
- **F01-8** (prior, not-checked) `crates/c3/src/work/isolate.rs:4677` - A content edit under an already-set assume-unchanged or skip-worktree flag can pass an isolated check without being reported or carried over by apply.
- **F01-10** (prior, not-checked) `crates/c3/src/work/isolate/reconcile.rs:336` - Reconciliation can overwrite another generation's public run.json with a died status even after recognizing that it belongs to another run.
- **F01-12** (prior, fixed) `crates/c3/src/finish/mod.rs:469` - A repository pre-commit hook can add a file after C3 has scanned and listed the index. The resulting commit includes the file while C3's report omits it.

### Unproven scenarios

- The added regression tests were inspected but not executed, as required by the brief.
- Actual cancellation and retry across distinct temporary environments, including Windows temporary-directory selection and file-sharing behavior.
- Successful recovery after temporary deletion failures and after interruption during the new settlement sequence.
- Non-Codex secondary publication failure, raw-mode write-lock failure and non-UTF-8 temporary directories.
- Held-directory publication during an actual directory replacement and behavior on filesystems without atomic exchange.
- Deferred F04-3, F04-5 and F04-7, and all earlier findings marked not-checked, remain outside this acceptance evidence.

### First-run checklist (observable)

- [ ] For a normal consultation, see a usable reply, readable handoff, matching sessions.json entry and no unexplained pending record or temporary outputs.
- [ ] For cross-directory cancellation, observe exit 1, the original TMPDIR hint, the retained reservation and surviving original output. Retry from the original environment and require exit 0 with both removed.
- [ ] For a usable reply with a temporary deletion failure, observe a WARNING naming the file and a retained recovery record despite exit 0. After access is restored, the next run must remove both.
- [ ] For a failed Codex continuation or repair publication, observe a nonzero result and a retained original whose path and contents match the successful secondary reply.
- [ ] For finish --json with a hook recreating generated.txt, observe M generated.txt in staged_files, A generated.txt in hook_changed and a separate passages entry. An ordinary following finish must omit passages.
- [ ] For a worker whose public directory name changes during execution, verify that the held directory receives the final run.json with the expected generation and that the replacement directory remains unchanged.
