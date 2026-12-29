# Handoff 13 - Codex: reply

Date: 2026-12-29 23:02 local. Author: Codex (model gpt-6.3-astra, effort max), Codex CLI 0.180.0.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.180.0).
Preflight: ok: Logged in using ChatGPT.
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 2 of 41 for -Provider openai (nothing applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: fd715220-4671-4ac5-95a5-cdce43eefd16.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="max" -c model_provider="openai" -o /tmp/codex-consult-last-25a7ece562fc4cd69b1e26f261cbd315.md --output-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a2c3cd-eebe-77e3-b6a3-5f97347f305a` (source: events).
Brief: `.collab/release-0.3.0/handoffs/12-claude-closure.md` (sha256 3bae789f3810). Reviewed: c4f04e6, base c4f04e69fcdf4fcdae2efcc841afbad671ca74d7, tree sha256 683ba4e1f1db, 0 changed files.
Bridge outcome: usable reply. Wall time: 387.7 s. Tokens: in 2921082 (cached 2790697), out 15601, reasoning 6543.
Quota (rollout): 5h 34% until 03:16; wk 34% until Jan 5; this run 2921082 input tokens (2790697 cached) in 40 calls, max 130268 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The patch closes the reported F11-1 failure across publication and salvage, and I found no new release-blocking regression within the closure brief. Findings: 0 blocker, 0 major, 0 minor, 2 note (F13-1..F13-2, tracked in `findings.json`). Structured reply: `handoffs/13-codex-reply.reply.json`.
Raw event stream: `handoffs/13-codex-reply.events.jsonl`.
Verbatim reply follows.

---

**ACCEPT** for `872d2a0..c4f04e6`. No remaining blocker within this closure pass.

## 1. Is the blocker closed?

**Yes, F11-1 is closed for the reported failure.** The subprocess runner records a refusal as `TurnStop::Guard`, including when the final guard pass discovers it after process exit. `qwen.rs:2605` passes that decision into publication. At `qwen.rs:877`, retaining the init and tool calls now requires both live acceptance and a clean reread. A refused split stream therefore retains only its withholding marker.

The second protection is independent. `turn_result` sets `withheld` at `qwen.rs:2679` and returns no partial or conversation. The main turn, timeout continuation and failed read-insist paths honor that flag at `orchestrate/mod.rs:6241` and `orchestrate/secondary.rs:2112,1880`. An unsplit stream remains available for human inspection.

The LF control still preserves the two tool calls. The corrected assertion checks their rendered count, avoiding the tool name that also appears in the handoff's command line.

## 2. Did this patch introduce a consequential defect?

**I found none.** The new worker fixture removes the original fixed-sleep race by releasing both fake workers together and waiting for their terminal records, including the renamed directory.

Two nonblocking notes remain. Finding #1 concerns an older missed-prompt retry that can replace a guard result before this patch's publication logic runs. Finding #2 narrows F11-2 to the interval between a detached coordinator publishing its terminal record and finishing its own cleanup. Neither changes my acceptance decision under the brief's ruling.

The earlier roster exceptions and unsupported development-build state remain recorded in `prior_findings`. Their previously decided scope is unchanged.

## Evidence and limits

The supplied patch and `git diff 872d2a0` have identical SHA-256 digests. I read all four changed paths and the relevant guard, publication, salvage, worker lifecycle and earlier disposition ranges. `git diff 872d2a0 --check` passed.

I performed no builds or tests. The brief reports the first commit's assertion failure and says the corrected rerun and CI are underway. I have not independently observed their results. I did not reread the entire release, complete historical consultations or the journal. The private tech-debt document was unavailable in this checkout.

## Requested checks

- **RC1** — Repository root, read-only access to the ongoing `c4f04e6` test logs, five minutes. Inspect the Linux and Windows results for `qwen_a_refused_continuation_leaves_nothing_to_salvage`. Require a pass with PowerShell available and no skip, covering both LF and CR cases.
- **RC2** — Repository root, read-only access to the ongoing Unix test log, five minutes. Inspect `a_wait_says_when_a_later_runs_record_is_gone`. Require a pass without a worker-end timeout or cleanup error.

---

### Findings

- **F13-1** [note] `crates/c3/src/engines/qwen.rs:1028`, `crates/c3/src/engines/qwen.rs:2595`, `crates/c3/src/engines/qwen.rs:2605`, `crates/c3/src/engines/subprocess.rs:992`, `crates/c3/src/engines/subprocess.rs:1179` - The existing missed-prompt retry can discard a live guard refusal before the new publication and withholding checks receive it. This predates the closure patch. Trigger: A CLI emits an unreadable startup line before an accepted init, reports the no-input diagnostic on stderr and exits with code 1 before the polling guard kills it. The final guard pass refuses the line, but the retry predicate still accepts the result. Evidence: read-code: A refusal discovered after natural exit changes the stop to Guard while retaining the child's exit code.; read-code: The retry predicate checks exit code, accepted init, stderr and kick state. It does not check the stop reason. A retry replaces result before the live refusal flag is computed.; ran-command: The retry call originated in the earlier commit 1deeb21 and is unchanged by the reviewed patch. Verify: Extend the missed-prompt unit fixture with exit code 1, the no-input diagnostic, no accepted init and TurnStop::Guard. Require missed_prompt to return false and the original refusal to survive. Remedy: Require TurnStop::Exited in missed_prompt before permitting a retry, and retain a regression case for a guard refusal discovered after exit.
- **F13-2** [note] `crates/c3-cli/tests/run_dirs_swap.rs:185`, `crates/c3-cli/tests/run_dirs_swap.rs:624`, `crates/c3-cli/tests/run_dirs_swap.rs:631`, `crates/c3/src/work/mod.rs:2215`, `crates/c3/src/work/mod.rs:2247`, `crates/c3/src/work/isolate/runtime.rs:286` - The revised fixture waits for both fake worker CLIs to finish, but the detached C3 coordinator processes can still be performing repository-dependent cleanup when the temporary repository is removed. Trigger: Both final run.json records become visible and the test observes them while a detached coordinator is delayed before acquiring the repository lock for remove_captures. Evidence: read-code: The fixture releases the workers, waits for non-null statuses other than running and then allows Env::drop to remove the directory.; read-code: Publishing the terminal record precedes remove_captures and printing the run summary.; read-code: Capture cleanup reacquires the repository mutation lock and reads the trusted ledger.; inferred: A terminal record proves the fake child has finished in this fixture, but leaves a smaller scheduling window in which its coordinator still needs the repository. Verify: Pause a detached coordinator immediately after terminal record publication and before remove_captures, then observe whether the fixture removes its directory while that coordinator remains paused. Remedy: If complete process quiescence is required, retain the two coordinator identities and wait for their exit with a bounded deadline before removing the fixture. Supersedes: F11-2.

### Prior findings

- F02-1 - fixed - Decoded values, joined assistant text and final run outputs are cleaned. Current Qwen workers refuse endpoint credentials.
- F02-2 - fixed - The worker launch guard refuses Qwen endpoint entries before a patch can be generated.
- F02-3 - fixed - A second run_dirs acquisition uses same_run_dirs to verify existing identities without recreating missing directories.
- F02-4 - fixed - Worker selection rejects models named exclusively by inactive entries. Resume checks the trusted plan and both routes check the sign-in host.
- F02-5 - fixed - Failed read-insist salvage checks det.withheld before reading any events. Publication failure clears the turn's reply and continuation state.
- F02-6 - fixed - Read-insist salvage prefers the engine partial and uses run_fs for fallback event reads.
- F02-7 - fixed - Consultation setup checks the effective direct endpoint against off_endpoint before probing.
- F02-8 - fixed - off_endpoint resolves readable Qwen login hosts, and maintenance smoke filters Codex targets through off_in_roster.
- F02-9 - fixed - Successful results before init fail the guard. The final parser uses the same guard.
- F02-10 - fixed - Timeout continuation requires a valid expected session named by the accepted init itself.
- F02-11 - fixed - engine_home constructs an absolute path and checks the reviewed project boundary before creating the private home.
- F02-12 - fixed - LedgerMarks::fill replaces a stale same-generation mark. Status and arena aggregation use it.
- F02-13 - fixed - classify_attempt checks worker_model_problem before crediting Qwen success, including resumed attempts.
- F02-14 - fixed - The held-directory rename path refuses an existing linked destination before replacement.
- F02-15 - still-open - Empty containers can still disappear and formatted metadata can be compacted. README and CHANGELOG explicitly narrow the promise. This is outside the present closure.
- F02-16 - fixed - command_with_code includes a nondefault collaboration directory in the resend command.
- F04-1 - fixed - answer_texts follows the assistant reader's text-only selection independently of intervening non-text parts.
- F04-2 - fixed - Current endpoint worker launches and resumes are refused. F08-4 separately covers retained development-build state.
- F04-3 - fixed - The current worker guard prevents the endpoint-key-bearing worker required by this trigger.
- F04-4 - fixed - The current worker guard prevents the endpoint route required by the live-checkout diagnostic trigger.
- F04-5 - fixed - pause_held retains Unix handles and compares reacquired Windows identities. The waiter checks remembered run IDs for disappearance.
- F04-6 - fixed - A refused destination is never registered in the publication cleanup list.
- F04-7 - fixed - Successfully cleaned reduced records retain the text and tool boundaries required for partial reconstruction. Unplaceable matches intentionally withhold the turn.
- F04-8 - fixed - Consultation setup establishes the reviewed project before version probes. engine_home consults that boundary even when the probe supplies no explicit project.
- F04-9 - fixed - early_failure requires affirmative failure evidence and no answer. An unmarked pending subtype fails the guard.
- F04-10 - still-open - An existing metadata entry for an active label is still replaced and removed. README and CHANGELOG expressly document this exception.
- F08-1 - fixed - Cleaning preserves part positions. An escaped match that cannot be placed clears its parts and prevents publication and use of the turn.
- F08-2 - fixed - An opened destination enters made before write_all, so a returned partial-write error reaches cleanup.
- F08-3 - still-open - Legacy capture copying remains unchanged. The earlier ruling excludes state produced only by the unreleased endpoint-worker build from release acceptance.
- F08-4 - still-open - The legacy key_in_changes restriction remains unrecognized. Its producer was an unreleased development build, as recorded in the previous closure ruling.
- F08-5 - fixed - An accepted tool-only reduced stream retains its init and tool names. The new live-refusal condition preserves this behavior.
- F08-6 - fixed - The waiter remembers later pending IDs and checks their continued presence before deciding whether to finish.
- F11-1 - fixed - Publication now receives the live Guard decision and emits only the marker for the reported refused split stream. Guard-stopped turns also set withheld across all three salvage paths.
- F11-2 - fixed - The original sleeping fake-worker race is removed by a bounded release barrier and polling both terminal records. Finding #2 describes the narrower remaining coordinator-cleanup window.

## Verdict: ACCEPT

The patch closes the reported F11-1 failure across publication and salvage, and I found no new release-blocking regression within the closure brief.

### Blockers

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
- **F11-1** (prior, fixed) `crates/c3/src/engines/qwen.rs:728` - The new tool-only reduced record can retain an init and tool calls from a turn that the live guard refused. A refused continuation can then contribute those calls to the partial handoff. This violates the explicit marker-only ruling for refused split streams, although the consultation itself fails.

### Unproven scenarios

- The corrected c4f04e6 end-to-end rerun and Linux/Windows CI results were not independently observed.
- No builds, tests, real Qwen invocations or injected filesystem failures were executed during this read-only consultation.
- The split-stream integration fixture does not independently exercise an unsplit live-refused continuation whose retained events would otherwise be salvageable.
- The scheduling window between terminal record publication and detached coordinator exit was inferred from code and was not measured.
- The missed-prompt and guard-refusal combination was established by control-flow inspection and was not reproduced.
- Earlier findings were checked through targeted implementation ranges and recorded dispositions. The complete historical reviews, entire release tree and private journal were not reread. The private tech-debt document was unavailable.

### First-run checklist (observable)

- [ ] Confirm the tested revision is c4f04e6 and the Qwen integration test actually executes with PowerShell available. Reject a green result accompanied by the fixture's missing-pwsh skip message.
- [ ] For the LF control, observe two launcher turns, a timed-out primary, a continuation without an accepted answer, a withholding marker alongside the accepted init and two retained tool calls, and Tool calls (2) in the continuation's partial section.
- [ ] For the lone-CR case, observe a nonzero consultation result, an init-guard capability failure, exactly one withholding record in continue.events.jsonl, and zero salvaged continuation tool calls. The primary's partial review text must remain.
- [ ] Confirm by boolean comparison that the synthetic endpoint value is absent from captured terminal output, handoffs, ledger and retained engine records.
- [ ] For a refused primary or read-insist turn, observe the guard failure without a recovered answer, automatic continuation or reply copied from that refused turn.
- [ ] For the Unix worker regression, observe the wait beginning with one run, exit 1 naming the missing 02- run, and terminal records for both the original and moved directories before fixture removal.
- [ ] For a real successful consultation, verify the expected model and session in an accepted init, a usable terminal answer, the expected review activity and a consistent ledger and handoff before trusting exit code zero.
