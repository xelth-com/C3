# Handoff 38 - Codex: acceptance-delta-votes-off

Date: 2026-12-18 23:55 local. Author: Codex (model gpt-6.3-astra, effort high), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 37 for -Provider openai (nothing applied).
Effort: high sent (requested high, mapping openai, by caps-v1: builtin:openai, any model; not confirmed by the provider). Consultation id: 9e9e4c91-f9ba-4204-9f74-90e83710ba14.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="high" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-f19dc161e3234572a781fcdc2bea9fe1.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a28b59-907d-7f22-8601-c81d33a3a987` (source: events).
Brief: `.collab/release-0.2.24/handoffs/36-claude-delta-after-33-second.md` (sha256 8bb791164db7). Reviewed: d682002, base d6820020df410538a9a65e1e8ae4b45d96a7cb71, tree sha256 e6e4ab8821f2, 0 changed files.
Bridge outcome: usable reply. Wall time: 285.6 s. Tokens: in 1174325 (cached 1096215), out 8264, reasoning 957.
Quota (rollout): 5h 81% until 00:22; wk 33% until Dec 23; this run 1174325 input tokens (1096215 cached) in 25 calls, max 78038 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The original regressions are addressed, but Vibe can still report done despite an explicit error record, violating the stated acceptance guarantee. Findings: 0 blocker, 1 major, 3 minor, 1 note (F38-1..F38-5, tracked in `findings.json`). Structured reply: `handoffs/38-codex-acceptance-delta-votes-off.reply.json`.
Raw event stream: `handoffs/38-codex-acceptance-delta-votes-off.events.jsonl`.
Verbatim reply follows.

---

## 1. Are the five findings closed?

- **F33-1 — partially.** The original cut stream and F35-1's completed-read-without-answer case now die. However, a committed answer followed by `{"type":"error","message":null,"error":"failed"}` still qualifies as `done` on exit 0. The parser loses the error. This inherited behavior contradicts the new guarantee and blocks acceptance (finding #1).
- **F33-2 — closed.** The old existence decision is restored, with printing and flushing before marking.
- **F33-3 — closed.** Confirmation precedes downstream trimming and validation again.
- **F33-4 — closed.** Both texts correctly distinguish turns from version probes.
- **F33-5 — substantially closed.** Complete prefixed lines now reach live trackers and both summaries. Two framing edge cases remain (findings #3–4).

Grok also has an inherited counterexample. Its recorded `max_turn_requests` stream would qualify as `done` if the process exited 0 (finding #2). The recorded test uses exit 1. I found no healthy recorded worker that the stricter read newly rejects.

## 2. Vibe compatibility

All four recorded streams, including `vibe_readonly`, contain eligible committed answers. The first four lines of `vibe_trailing_effect` correctly fail and five succeed. The accepted ambiguity around an unfinished call remains. Reviewer and salvage selection preserve their previous branches exactly. The new shared method changes neither result.

## 3. Other changes

The votes-off telemetry paths preserve 0.2.23 CLI behavior apart from the intended notice handling and status line. Rust callers of `terminal_outcome` face a signature change (finding #5).

I reviewed the supplied patch, matching Git hunks, relevant historical comparisons and fixture records. I did not run Rust tests, inspect live engine sessions, review dormant voting internals or read unrelated repository files.

## Requested checks

RC1 — Repository root, workspace-write, 10 minutes. Add the error record from finding #1 after `vibe_ok` in the existing worker regression test and run `cargo test -p c3 --lib f33_1`. Require `died`.

RC2 — Repository root, workspace-write, 10 minutes. Exercise the recorded Grok maximum-turns fixture through `classify_attempt` with exit 0. Require a non-success status.

---

### Findings

- **F38-1** [major] `crates/c3/src/engines/vibe.rs:724`, `crates/c3/src/work/engines.rs:1153`, `crates/c3/src/work/mod.rs:2874`, `crates/c3/src/work/mod.rs:2033` - An explicit Vibe error event can be discarded when its preferred message field is null or empty, allowing a worker with earlier committed text to qualify as done and potentially eligible for application. Trigger: Append {"type":"error","message":null,"error":"failed"} on a new line after vibe_ok.events.jsonl. Classify with empty stderr, timed_out false and exit_code Some(0). Evidence: read-code: The parser selects the first present JSON field before converting it to a string. A present null message prevents selection of the nonempty error field and becomes an empty string.; read-code: The worker accepts a nonblank answer when error and malformed are empty. A successful terminal with exit 0 becomes done.; ran-command: The error extraction predates this delta, but the new worker guarantee still depends on it.; read-code: An isolated done run with no check, tampering or scope violations can qualify for application. Verify: Run RC1 with the supplied JSON record and assert that the attempt cannot return done. Remedy: Treat an explicit error event as failure independently of its message. Extract the first usable nonblank error description and retain a generic error when no description is available. Cover null, blank and structured error payloads.
- **F38-2** [minor] `crates/c3/src/work/engines.rs:1209`, `crates/c3/src/engines/grok.rs:486`, `crates/c3/src/engines/grok.rs:716`, `crates/c3/src/engines/fixtures/grok_tools_maxturns.events.jsonl:82` - The inherited Grok worker verdict accepts an end event explicitly reporting maximum-turn exhaustion if the process exits 0. Trigger: Classify grok_tools_maxturns.events.jsonl with exit_code Some(0), timed_out false and empty stderr. Evidence: ran-command: The fixture contains max_turns_reached followed by end with stopReason max_turn_requests and no error event.; read-code: The worker checks has_end while the reviewer rejects stop reasons other than end_turn.; ran-command: The same worker condition existed in 0.2.23.; read-code: The existing maximum-turns regression exercises exit 1. An actual exit 0 for this condition remains unconfirmed. Verify: Run RC2 against the existing fixture. Remedy: Require an affirmative successful Grok stop reason for worker success and cover maximum-turn exhaustion with both exit codes.
- **F38-3** [minor] `crates/c3/src/engines/subprocess.rs:1089`, `crates/c3/src/engines/subprocess.rs:1104`, `crates/c3/src/engines/stream.rs:67` - A UTF-8 BOM divided between live polling reads is corrupted before prefix normalization, so the final reader can recognize a tool opening that the live tracker missed. Trigger: Write byte EF, poll read_stream_growth, then write BB BF followed by a valid mcode item.started record and newline. Leave the tool silent beyond stall_sec. Evidence: read-code: Each newly read byte chunk is decoded lossily before being appended to the unfinished line.; read-code: Prefix stripping recognizes the intact BOM and cannot recover replacement characters.; ran-command: The intact sequence begins with code point 65279. Separate decoding produces replacement code point 65533. Verify: Extend the live growth test to write a BOM in two polling intervals and require one open tool after the record completes. Remedy: Carry incomplete UTF-8 bytes between polls or retain the unfinished line as bytes until its delimiter arrives.
- **F38-4** [minor] `crates/c3/src/engines/subprocess.rs:1101`, `crates/c3/src/engines/stream.rs:85`, `crates/c3/src/engines/mcode.rs:494` - The live tracker still waits for LF where the final mcode reader accepts a lone CR as a record delimiter. Trigger: Emit a valid prefixed mcode item.started record terminated solely by CR, then remain silent longer than stall_sec but shorter than twice that interval. Evidence: read-code: Only LF drains a live record. Without an open tool the shorter stall threshold applies.; read-code: The final reader splits records at lone CR as well as LF and CRLF. Verify: Repeat the live opening and closing regression with CR-only delimiters and inspect the open-tool counts after each write. Remedy: Use consistent incremental CR, LF and CRLF framing in the live reader, including its oversized-line discard path.
- **F38-5** [note] `crates/c3/src/work/engines.rs:1101`, `crates/c3/src/work/mod.rs:20`, `crates/c3/src/lib.rs:51` - The delta changes a publicly reachable Rust function from two arguments to three, requiring downstream source changes. Trigger: Compile an existing external caller of c3::work::engines::terminal_outcome(engine, events_text) against this revision. Evidence: ran-command: The previous public function accepted two arguments and its module hierarchy was public.; read-code: The current signature requires cut_allowed as a third argument. Verify: Compile a minimal downstream caller using the 0.2.23 signature if library compatibility is supported. Remedy: Retain a two-argument wrapper and give the configurable implementation a separate name, or document the source change if this API is intentionally unstable.

### Prior findings

_(none)_

## Verdict: HOLD

The original regressions are addressed, but Vibe can still report done despite an explicit error record, violating the stated acceptance guarantee.

### Blockers

_(none)_

### Unproven scenarios

- The actual Vibe CLI emission frequency of null, empty or structured error payloads after committed text.
- Whether a real Grok maximum-turns termination can return exit 0.
- Live split-BOM and CR-only tool tracking under actual polling and stall timing.
- Real Vibe worker streams beyond the four recorded fixtures, including write-heavy turns and the accepted unfinished-call ambiguity.
- Fresh Rust test execution, Linux CI, successful padded-reference DELETE against a loopback intake, and downstream library compatibility were not independently exercised.

### First-run checklist (observable)

- [ ] Observe the votes-off status line and the original telemetry notice without arena wording. With an unusable real-home marker and writable CODEX_HOME, observe the notice on both consultations.
- [ ] Observe forget-me --public-ref bad/ref prompt before validation, cancellation with exit 0 and no deletion. With a padded stored reference and confirmation, verify the loopback intake receives the trimmed reference.
- [ ] Observe a complete Vibe worker produce done and the committed final report. Observe the cut stream, completed read without subsequent text and explicit error case produce non-success with apply_eligible false.
- [ ] Observe a normal Grok end_turn succeed and maximum-turn exhaustion remain unsuccessful, including a simulated exit 0.
- [ ] Observe prefixed mcode tool events open and close the live tracker, with no premature stall during silence between one and two stall intervals. Confirm Claude and Muse summaries include prefixed records.
- [ ] Observe reviewer and worker mcode launches receive the eval-capture default when unset and preserve an explicit override. Confirm version probes still return their versions.
