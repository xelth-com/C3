# Handoff 11 - Codex: reply

Date: 2026-12-29 22:23 local. Author: Codex (model gpt-6.3-astra, effort max), Codex CLI 0.180.0.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.180.0).
Preflight: ok: Logged in using ChatGPT.
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 2 of 41 for -Provider openai (nothing applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 39babde5-f253-4627-b173-ef3d8b22b972.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="max" -c model_provider="openai" -o /tmp/codex-consult-last-2b224587e81544ed96fbbeb65a297e97.md --output-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a2c3a9-0575-7af3-b011-620ade8dad0b` (source: events).
Brief: `.collab/release-0.3.0/handoffs/09-claude-closure.md` (sha256 dae2fc9e1136). Reviewed: 872d2a0, base 872d2a0bfcaabbd7817c759cc18ba930ad871399, tree sha256 ae48b202dca0, 0 changed files.
Bridge outcome: usable reply. Wall time: 437.4 s. Tokens: in 3899666 (cached 3752720), out 17073, reasoning 6706.
Quota (rollout): 5h 18% until 03:16; wk 31% until Jan 5; this run 3899666 input tokens (3752720 cached) in 50 calls, max 146799 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Ruling 5 remains incomplete because a stream refused by the live guard can acquire an init event and tool calls in its reduced public record. Findings: 1 blocker, 0 major, 0 minor, 1 note (F11-1..F11-2, tracked in `findings.json`). Structured reply: `handoffs/11-codex-reply.reply.json`.
Raw event stream: `handoffs/11-codex-reply.events.jsonl`.
Verbatim reply follows.

---

**HOLD — one acceptance blocker, finding #1.**

## 1. Are the four fixes closed as ruled?

| Third-pass finding | Assessment |
|---|---|
| 1 | Closed. `Split::Unplaced` survives both cleaning passes and prevents publication. The withholding path clears the reply, partial and continuation candidate. No draft is moved across a tool call. |
| 2 | Closed for the reported write failure. `publish_scrubbed` registers the destination immediately after `create` succeeds, before `write_all`. An unsuccessful open never registers it. |
| 5 | The original accepted-stream case is fixed. The ruling's refusal condition remains incomplete. The live guard and the reader of the cleaned stream can disagree, and `record` sees only the latter decision. |
| 6 | Closed. Every later pending ID enters `waiting` before the next sleep. Its disappearance invokes `refuse` with exit 1. |

## 2. Did the answers introduce a defect?

Yes. Use the new tool-only fixture with lone carriage returns separating its records. The live guard receives several JSON objects together and refuses the unreadable init. The cleaner separates those objects and rewrites them with newlines. Its second guard pass accepts them. The changed condition at `qwen.rs:876` consequently preserves the init and tool calls even though the live guard refused the turn.

The consultation still fails. Its public record contradicts ruling 5, and a refused timeout continuation can contribute those tool calls to the partial handoff. Pass the original guard decision into publication and preserve only the withholding line whenever either guard refused a split stream.

The new wait test also has a nonblocking cleanup issue described in finding #2.

## 3. Are the rulings on 3 and 4 wrong for released users?

No released producer of either state was found. All 28 local release tags through `v0.2.28` lack the Qwen worker and both legacy state markers in the worker implementation. The markers exist in `06107e5`, and the current launch and resume paths refuse endpoint workers. Qwen's earlier coordinator-host support is unrelated.

The two development-state scenarios remain technically possible with retained development records. I agree with excluding them from this release decision. I did not independently verify the board inventory.

## Review scope

I read all four supplied patch sections and compared them with `git diff 1738d08` at `872d2a0`. I traced the affected paths and checked the earlier findings against targeted source ranges. I ran no builds or tests and made no edits. I did not read unrelated release code, CI logs, private board state or the journal. `.c3/TECH_DEBT.md` was absent from this checkout.

## Requested checks

- **RC1** — Repository root, workspace-write, one fake-Qwen integration case, 15 minutes. Emit the tool-only split-value fixture with lone carriage returns, including as a timeout continuation. Run the case through `cargo test -p c3-cli --test qwen_engine`. Require a recorded guard refusal, exactly one withholding line in the refused stream, and no salvaged tools from that turn. Repeat with ordinary newlines and require the accepted init and both tools.
- **RC2** — Repository root, workspace-write, one publication fault fixture, 15 minutes. Inject a write error after a successful prefix write in `publish_scrubbed`. Require the opened destination to disappear, a separately refused destination to remain unchanged, and no reply or continuation from the failed turn.

---

### Findings

- **F11-1** [blocker] `crates/c3/src/engines/qwen.rs:728`, `crates/c3/src/engines/qwen.rs:752`, `crates/c3/src/engines/qwen.rs:876`, `crates/c3/src/engines/qwen.rs:1103`, `crates/c3/src/engines/qwen.rs:1480`, `crates/c3/src/engines/qwen.rs:2603`, `crates/c3/src/engines/qwen.rs:2663`, `crates/c3/src/engines/subprocess.rs:731`, `crates/c3/src/engines/subprocess.rs:763`, `crates/c3/src/engines/subprocess.rs:1179`, `crates/c3/src/consult/orchestrate/secondary.rs:751`, `crates/c3/src/consult/orchestrate/secondary.rs:816`, `crates/c3/src/consult/orchestrate/secondary.rs:2112`, `crates/c3/src/consult/orchestrate/secondary.rs:2136` - The new tool-only reduced record can retain an init and tool calls from a turn that the live guard refused. A refused continuation can then contribute those calls to the partial handoff. This violates the explicit marker-only ruling for refused split streams, although the consultation itself fails. Trigger: Use the new quiet endpoint fixture with a valid init, two tool calls, two results containing successive fragments of a synthetic value, and no assistant text. Separate the records with lone carriage returns and let the process exit. The live guard refuses the combined line, whereas publication normalizes the records and accepts them on rereading. Evidence: read-code: The live guard splits on newline only. At process end it judges the remaining carry as a single line and records a refusal as TurnStop::Guard.; read-code: A line containing multiple JSON objects fails whole-object parsing. An unreadable line containing the init marker is refused.; read-code: The cleaner treats lone carriage returns as separators and serializes parsed records with newlines after a split. The changed record condition requires only an init and an absent guard error from this normalized stream.; read-code: Publication receives no live guard decision. The guard stop is processed afterward and does not set the publication-withheld flag.; read-code: The continuation's publication-withheld flag controls rereading. A guard failure leaves the primary timeout unresolved, and the partial builder rereads every continuation that ran unless that flag is set.; inferred: The former nonblank-text condition returned the marker alone for this tool-only case. Removing that condition exposes the discrepancy between the two guard decisions. Verify: Run RC1 and compare the live refusal with the retained record and the continuation section of partial.md. Remedy: Pass the live guard decision to publish_scrubbed and select the marker-only representation for a split stream refused by either pass. Prevent secondary salvage from rereading guard-refused turns. Cover both accepted and refused tool-only streams in the regression fixture.
- **F11-2** [note] `crates/c3-cli/tests/run_dirs_swap.rs:185`, `crates/c3-cli/tests/run_dirs_swap.rs:607`, `crates/c3-cli/tests/run_dirs_swap.rs:615`, `crates/c3-cli/tests/run_dirs_swap.rs:622`, `crates/c3/src/work/detach.rs:284` - The new later-run regression can finish and remove its temporary repository while its two detached worker processes are still running. Trigger: On a normally responsive Unix machine, the waiter observes the removal around eight seconds after starting. The fake workers sleep for 12 and 20 seconds, and the test joins only the waiter. Evidence: read-code: The test launches two detached workers, moves the second record after fixed delays, joins the waiter and drops an environment whose destructor removes its directory.; read-code: The Unix launcher starts a separate process group and returns after spawning the background process.; inferred: A successful assertion can precede both workers finishing, leaving them to complete against a removed fixture. Verify: Observe the fixture's background process lifetimes immediately after the individual test reports success. Remedy: Use controlled pending records or a release barrier for the fake workers, then wait for their termination before dropping the fixture.

### Prior findings

- F02-1 - fixed - Qwen cleans decoded values and the joined assistant selection, checks the parsed output and cleans the final run. Endpoint workers are refused.
- F02-2 - fixed - The current worker launch guard refuses Qwen endpoint entries before a worker can generate a patch.
- F02-3 - fixed - run_dirs detects previously held handles and same_run_dirs checks directory identity without recreating a missing directory.
- F02-4 - fixed - select_worker refuses a model named exclusively by inactive entries. resume_worker checks the trusted plan and engine, and both paths check the sign-in host.
- F02-5 - fixed - The read-insist failure branch checks det.withheld before attempting salvage. Publication failure clears the turn's reply and continuation state.
- F02-6 - fixed - The Qwen re-ask uses the engine partial first and reads fallback events through run_fs.
- F02-7 - fixed - Context construction checks the effective direct endpoint against off_endpoint before probing.
- F02-8 - fixed - off_endpoint resolves readable Qwen login hosts. Maintenance smoke uses off_in_roster.
- F02-9 - fixed - The init guard rejects a successful result before init, and the final reader uses the same predicate.
- F02-10 - fixed - Killed-turn continuation requires the session named by the checked init and equality with the expected session.
- F02-11 - fixed - engine_home constructs an absolute path and checks it against the reviewed project before private-home creation.
- F02-12 - fixed - LedgerMarks::fill replaces the public mark for a matching generation. Status and arena aggregation use it.
- F02-13 - fixed - Qwen worker classification checks worker_model_problem before crediting a successful result.
- F02-14 - fixed - The held-directory rename path checks the destination for a link before atomic replacement.
- F02-15 - still-open - The original byte-for-byte behavior still has exceptions for empty containers and formatted metadata. README and CHANGELOG now expressly document them. This is outside the closure patch.
- F02-16 - fixed - command_with_code includes a nondefault collaboration directory in the printed resend command.
- F04-1 - fixed - answer_texts follows the reader's assistant text selection independently of intervening non-text parts.
- F04-2 - fixed - Current Qwen endpoint launches and resumes are refused. The retained development-state variant is tracked separately by F08-4.
- F04-3 - fixed - The current worker interface no longer starts the endpoint worker required by this trigger.
- F04-4 - fixed - The current worker interface refuses the endpoint route required by the live-checkout diagnostic trigger.
- F04-5 - fixed - pause_held retains Unix handles and checks reacquired Windows directory identities. The waiter also detects missing remembered IDs.
- F04-6 - fixed - Publication registers a destination only after successful creation. A refused event-file open never enters the cleanup list.
- F04-7 - fixed - A successfully cleaned split stream retains text and tool boundaries for structured partial reconstruction. Unplaced matches deliberately withhold the entire turn.
- F04-8 - fixed - Consultation and panel setup establish the reviewed project before probes. Both engine-home implementations use that project boundary.
- F04-9 - fixed - early_failure requires affirmative failure evidence and no answer. An unmarked pending subtype no longer qualifies.
- F04-10 - still-open - The off/on cycle still replaces and removes a leftover active-item metadata record. README and CHANGELOG now explicitly describe this exception. It is outside this patch.
- F08-1 - fixed - An unplaceable escaped match clears the affected parts and sets Split::Unplaced, which prevents publication and use of the turn.
- F08-2 - fixed - The created destination enters made before write_all. A returned write error reaches cleanup even after a partial write.
- F08-3 - still-open - Legacy capture copying remains unchanged for retained development state. No released worker produced .unredacted captures, so the ruling excludes this scenario from release acceptance.
- F08-4 - still-open - The legacy restriction remains unrecognized for retained development state. No released worker wrote key_in_changes, so this is not a released upgrade blocker.
- F08-5 - fixed - The original accepted tool-only stream now retains its init and tool names. Finding #1 concerns the separate newly introduced behavior when the live guard refused the stream.
- F08-6 - fixed - The waiter remembers each later pending ID and checks it for disappearance on subsequent polls before deciding whether to return success.

## Verdict: HOLD

Ruling 5 remains incomplete because a stream refused by the live guard can acquire an init event and tool calls in its reduced public record.

### Blockers

- **F11-1** `crates/c3/src/engines/qwen.rs:728`, `crates/c3/src/engines/qwen.rs:752`, `crates/c3/src/engines/qwen.rs:876`, `crates/c3/src/engines/qwen.rs:1103`, `crates/c3/src/engines/qwen.rs:1480`, `crates/c3/src/engines/qwen.rs:2603`, `crates/c3/src/engines/qwen.rs:2663`, `crates/c3/src/engines/subprocess.rs:731`, `crates/c3/src/engines/subprocess.rs:763`, `crates/c3/src/engines/subprocess.rs:1179`, `crates/c3/src/consult/orchestrate/secondary.rs:751`, `crates/c3/src/consult/orchestrate/secondary.rs:816`, `crates/c3/src/consult/orchestrate/secondary.rs:2112`, `crates/c3/src/consult/orchestrate/secondary.rs:2136` - The new tool-only reduced record can retain an init and tool calls from a turn that the live guard refused. A refused continuation can then contribute those calls to the partial handoff. This violates the explicit marker-only ruling for refused split streams, although the consultation itself fails. Verify: Run RC1 and compare the live refusal with the retained record and the continuation section of partial.md. Remedy: Pass the live guard decision to publish_scrubbed and select the marker-only representation for a split stream refused by either pass. Prevent secondary salvage from rereading guard-refused turns. Cover both accepted and refused tool-only streams in the regression fixture.
- **F02-1** (prior, fixed) `crates/c3/src/engines/qwen.rs:622` - Qwen's endpoint scrubber runs before decoding and joining event text. The decoded reply, provider error or worker report can contain the endpoint value again.
- **F02-2** (prior, fixed) `crates/c3/src/work/mod.rs:1824` - The C3-generated worker patch can publish the endpoint key's value even when stdout and stderr were scrubbed successfully.
- **F02-3** (prior, fixed) `crates/c3/src/consult/orchestrate/member.rs:51` - A panel member or detached background process can supersede its own original directory handles and write later records into a replacement directory.
- **F02-4** (prior, fixed) `crates/c3/src/work/mod.rs:262` - A shared worker label allows an explicitly requested or resumed model belonging to a switched-off plan to run through the first active sibling entry.
- **F02-5** (prior, fixed) `crates/c3/src/engines/qwen.rs:758` - Orchestration can reconstruct and publish an answer after the Qwen engine has explicitly withheld it because output publication failed.
- **F04-1** (prior, fixed) `crates/c3/src/engines/qwen.rs:742` - The stream scrubber joins every string at a matching JSON field path, while the answer reader joins only content parts whose type is text. The reader can reconstruct the endpoint value from a stream the scrubber considered clean.
- **F04-2** (prior, fixed) `crates/c3/src/engines/qwen.rs:2275` - A resumed endpoint worker can republish a previously redacted value and clear its trusted apply prohibition after the endpoint variable changes. The retained worktree spans attempts, but the scrubber covers only the current attempt.
- **F04-3** (prior, fixed) `crates/c3/src/work/mod.rs:1962` - Artifact inspection errors can publish an endpoint value embedded in a changed path. These errors leave the refresh function before its path-cleaning pass and are copied verbatim to run.json and stderr.
- **F04-4** (prior, fixed) `crates/c3/src/work/mod.rs:1964` - The live-checkout change diagnostics bypass the new endpoint scrubber. A matching filename can reach the trusted ledger, public record and terminal through tampered_paths.
- **F08-1** (prior, fixed) `crates/c3/src/engines/qwen.rs:743` - Cleaning an escaped value split across assistant parts can move all pre-tool text into a post-tool part. The engine can consequently accept a draft as the final answer or salvage it as text written after the last tool call.
- **F08-2** (prior, fixed) `crates/c3/src/engines/qwen.rs:1072` - A publication failure after the events destination has been created can leave a partial event stream in the public handoff directory despite the turn being withheld. The new cleanup tracks only destinations whose entire write succeeded.
- **F08-3** (prior, still-open) `crates/c3/src/work/attempt.rs:39` - The new recovery path publishes private `.unredacted` worker captures left by the earlier 0.3.0 endpoint implementation. Removing endpoint launches does not remove previously interrupted runs from storage.

### Unproven scenarios

- The live-guard and cleaned-reader disagreement was established by code tracing. Its exact end-to-end handoff was not executed.
- A real partial write followed by a storage error and the behavior of a subsequent cleanup failure were not exercised.
- The later-run regression was read without execution. Scheduler delays, detached process teardown and Windows behavior were not observed.
- The board's retained development-state inventory and the final commit's CI results were not independently checked.
- The review covered the complete supplied patch and targeted historical findings, without a new full-release audit.

### First-run checklist (observable)

- [ ] For a successful ordinary Qwen consultation, observe the requested model, plan-mode init, expected session, permitted tools, a successful terminal event and a usable reply from the intended turn.
- [ ] For an accepted tool-only timeout with a cleanable split, observe one init, one withholding marker, both tool names and Tool calls (2) in the partial handoff, with no invented answer.
- [ ] For a live guard refusal, observe the named capability failure and a marker-only reduced event file. A refused continuation must contribute no tool calls or text to the partial handoff.
- [ ] For an unplaceable escaped split or failed publication, observe the withholding warning, no surviving event prefix, no answer from that turn, no continuation candidate and no cleanup-failure warning.
- [ ] For an unfiltered work wait, observe the initially selected run and any later pending run reach terminal records before accepting exit 0. Removing an observed pending record must produce exit 1 naming that run.
- [ ] Verify by boolean checks that the synthetic endpoint value is absent from public records and terminal output, and that a Qwen endpoint worker is refused before launch.
