# Handoff 57 - Codex: code-confirm

Date: 2026-12-22 10:58 local. Author: Codex (model gpt-6.3-astra, effort max), Codex CLI 0.177.3.
Reviewer: openai :: gpt-6.3-astra (provider from -Provider, model from -Model; endpoint (default), wire_api: (default); provider fingerprint 56d97b6ece36; harness codex-cli 0.177.3).
Preflight: ok: Logged in using ChatGPT.
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 2 of 39 for -Provider openai (nothing applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: a2438694-d8ee-4caa-9b22-797f260c3e34.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `codex exec --sandbox read-only --color never --json -m gpt-6.3-astra -c features.multi_agent=false -c agents.enabled=false -c features.plugins=false -c skills.include_instructions=false -c model_reasoning_effort="max" -c model_provider="openai" -o C:\Users\Dmytro\AppData\Local\Temp\codex-consult-last-5950fd598ea441e89e3889dea0690787.md --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json -` (prompt on stdin).
Parent thread: (none - new thread). Result thread: `01a29d26-d169-7e10-b8ed-4848e9180a02` (source: events).
Brief: `.collab/votes-b/handoffs/56-claude-code-confirm.md` (sha256 63890aace4dd). Reviewed: e75c189, base e75c189e547f33d92b0adae88ddeefd426c135f4, tree sha256 3d5587801fbb, 0 changed files.
Bridge outcome: usable reply. Wall time: 637.1 s. Tokens: in 3223231 (cached 3090139), out 19350, reasoning 8629.
Quota (rollout): 5h 32% until 15:00; wk 97% until Dec 26; this run 3223231 input tokens (3090139 cached) in 44 calls, max 132963 per call of 258400; sub-agents 0; sub-agents off (features.multi_agent=false, agents.enabled=false); budget 90 % of the 5-hour window.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - An unreadable marker can still permit delivery, an undecodable machine name can permit deletion, and the new cleanup and reporting rules have concrete counterexamples. Findings: 2 blocker, 2 major, 1 minor, 0 note (F57-1..F57-5, tracked in `findings.json`). Structured reply: `handoffs/57-codex-code-confirm.reply.json`.
Raw event stream: `handoffs/57-codex-code-confirm.events.jsonl`.
Verbatim reply follows.

---

## 1. Findings from handoff 55

The nine original reproductions appear closed. I found remaining cases under three of their answers.

- **F55-9 / T11.** Leave a marker by killing a deletion before its first record write. Make the marker's metadata lookup fail with an I/O error. `forgetting_owner` returns the default absent state at `notspooled.rs:989`, before reaching the new unreadable branch. A flush can send the queued event. Finding #1.
- **F55-3 / T9.** On Unix, give `HOSTNAME` a non-UTF-8 value, leave `COMPUTERNAME` unset and make `/etc/hostname` readable. The environment lookup discards `NotUnicode`. A local-only deletion can approve the fallback identity and remove the files. Finding #2.
- **F55-5 / T10.** The original concurrent-retirement example is fixed. A rename that takes effect and reports an error still falsifies the replacement sentence. Finding #5.

The final T7 guard at `spool.rs:1046–1048` covers the early deadline and lock returns. The unreadable sender-owner record no longer produces PID 0. T8 handles an ordinary failed pending-record write.

## 2. New faults

**T8's next-cleanup promise fails for the last-flush copy.** With pending R, a recorded flush now includes the instance ID in its skipped result. Fail the report write after its bytes are written and deny removal of its temporary file. Restore the disk and complete a duty-bearing deletion. Both listings ignore `.last-flush.json.<uuid>.tmp`, so exit 0 can leave that instance ID behind. T8 excuses the initial failed removal from A but expressly promises the next cleanup. Finding #3.

I found no further A–I counterexample within the stated boundaries. R42 applies as given.

## 3. Changed lines that overstate the evidence

- `complaint.rs:183` appends “it began while the complaint waited for its confirmation” whenever `waited` is true, including `RecordSlot::Unread`. Start without R, run no deletion, and make the second record lookup fail. The complaint correctly refuses but invents a deletion. Finding #4.
- `lines.rs:657` says “this run did not retire the key that signed it”. With `410` and the repository's `Op::Rename, When::After` fault, this run moved the active key to retiring and received an error. `RetireOp::Failed` cannot establish that the rename had no effect. Finding #5.

I read all 22 supplied patch paths, the named rulings and relevant earlier findings, and selected surrounding code. The patch hash matches its filename and the checkout is `e75c189`. The scoped diff whitespace check passed. I did not read unrelated ledger history, the full unchanged implementation or the hub implementation. I did not build, run tests or contact either service.

## Requested checks

- **RC1** — Repository root, workspace-write, one fault-injected fixture, 10 minutes. Run `flush_recorded_with` with a fresh event, absent R and a valid crash-left marker. Make lookup of that marker alone return EIO. A POST callback or missing unreadable-marker refusal confirms finding #1.
- **RC2** — Linux repository root, workspace-write, one disposable populated `CODEX_HOME`, 5 minutes. With no R or references, run the reviewed binary using Bash `env -u COMPUTERNAME HOSTNAME=$'\xff' c3 telemetry --forget --local --yes`. Removal instead of an unread-name refusal confirms finding #2.
- **RC3** — Disposable checkout root, workspace-write, 5 minutes. In `a_copy_of_the_record_goes_with_the_cleanup` substitute a `.last-flush.json.0123.tmp` copy containing the instance ID and run `cargo test -p c3 --lib a_copy_of_the_record_goes_with_the_cleanup`. Exit 0 of the deletion followed by the surviving-copy assertion failure confirms finding #3.
- **RC4** — Repository root, workspace-write, one complaint barrier fixture, 10 minutes. Inject an I/O error only on the second R lookup without starting a deletion. The claimed onset alongside an empty intake log confirms finding #4.
- **RC5** — Disposable checkout root, workspace-write, 5 minutes. Change the fault in `a_failure_while_a_410_retires` to `When::After` and run `cargo test -p c3 --lib a_failure_while_a_410_retires`. The negative retirement clause passing its assertion followed by a retiring key confirms finding #5.

---

### Findings

- **F57-1** [blocker] `crates/c3/src/telemetry/notspooled.rs:989`, `crates/c3/src/telemetry/notspooled.rs:1039`, `crates/c3/src/telemetry/spool.rs:701`, `crates/c3/src/telemetry/complaint.rs:186` - The marker reader still treats a metadata lookup error as absence. An existing unreadable marker can permit a flush, producer or complaint to proceed, contrary to T11. Trigger: A local deletion dies after writing its marker and before writing R. A subsequent enabled flush has a fresh queued event, free locks and an I/O or access error on metadata lookup of the marker alone. Evidence: read-code: The default MarkerOwner is returned immediately when path.exists() is false. The new unreadable state is constructed only after this check.; read-code: Path::exists returns fs::metadata(self).is_ok(), collapsing metadata errors into false.; read-code: The resolver accepts an absent marker. With R absent the sender proceeds to the spool snapshot.; read-code: The marker is written before the first local-only cleaning record, making the marker-only crash state reachable. Verify: Run RC1 and observe whether the injected sender receives a body while the marker lookup is failing. Remedy: Remove the exists precheck. Read the marker directly, map only NotFound to absence, and preserve every other lookup or read error as an unreadable marker that refuses the operation.
- **F57-2** [blocker] `crates/c3/src/telemetry/mod.rs:449`, `crates/c3/src/telemetry/mod.rs:466`, `crates/c3/src/telemetry/mod.rs:375`, `crates/c3/src/telemetry/sender.rs:154` - A present machine-name environment variable that cannot be decoded is treated as unset. The fallback can produce Salt::Names and authorize cleanup when T9 requires Salt::Unread. Trigger: On Unix keep the environment unchanged throughout the run, with COMPUTERNAME absent, HOSTNAME containing non-UTF-8 bytes and /etc/hostname readable. Start with a nonblank salt, no record and no references, then request local-only deletion. Evidence: read-code: The set closure uses std::env::var(name).ok(), discarding both NotPresent and NotUnicode. The Unix branch subsequently accepts the hostname file.; read-code: A present value that cannot be converted into a String yields VarError::NotUnicode, distinct from NotPresent.; read-code: An Ok fallback name produces a named salt. Repeated matching reads allow the cleanup to remove the queued files and salt.; read-code: The detached sender environment also drops values whose conversion to String fails. Verify: Run RC2 against a scratch home and compare the salt and spool before and after the command. Remedy: Distinguish NotPresent from NotUnicode in machine_name and return an error for undecodable selected names. Preserve or explicitly reject that condition when constructing the detached sender environment.
- **F57-3** [major] `crates/c3/src/telemetry/complaint.rs:208`, `crates/c3/src/telemetry/complaint.rs:360`, `crates/c3/src/telemetry/complaint.rs:367`, `crates/c3/src/telemetry/spool.rs:1181`, `crates/c3/src/telemetry/spool.rs:1191`, `crates/c3/src/telemetry/spool.rs:1506`, `crates/c3/src/telemetry/notspooled.rs:553` - A failed last-flush write whose temporary file cannot immediately be removed leaves an instance-bearing copy that no subsequent cleanup recognizes. This contradicts T8's promise that the next cleanup takes the copy. Trigger: With a pending record naming X, run a recorded flush. Fail the last-flush write after writing its bytes and also fail temporary-file removal. Restore normal filesystem operation and complete a confirmed deletion with local duty. Evidence: read-code: The new held wording includes the instance ID and becomes the skipped result stored in the last-flush record.; read-code: Last-flush writes use replace_by via replace_atomic. A failed rollback can leave .last-flush.json.<uuid>.tmp.; read-code: Both cleanup listings recognize temporary copies of the spool and pending record only. The last-flush path is matched exactly.; read-code: T8 excludes failed rollback from A and says the next cleanup takes the remaining copy. Verify: Run RC3 and inspect the directory after the successful deletion for the last-flush temporary copy. Remedy: Recognize temporary copies of the actual last-flush filename in its directory during both cleanup listings, including the alternate layout. Test a failed rollback followed by successful cleanup.
- **F57-4** [minor] `crates/c3/src/telemetry/complaint.rs:122`, `crates/c3/src/telemetry/complaint.rs:176`, `crates/c3/src/telemetry/complaint.rs:183`, `crates/c3/src/telemetry/complaint.rs:253` - The changed complaint refusal attributes an unreadable second record lookup to a deletion that began during confirmation. A failed lookup provides no evidence that a deletion began. Trigger: A complaint first reads R as absent. No deletion runs. After confirmation, both locks succeed but the second lookup of forget-pending.json returns an I/O error. Evidence: read-code: The two checks pass false and true for waited, respectively.; read-code: Every held_words result receives the onset suffix when waited is true, including Fault::Unreadable. Non-NotFound I/O errors produce that fault even when existence was never established.; read-code: The earlier unreadable-record branch did not append the onset assertion. The shared replacement does. Verify: Run RC4 and capture the refusal alongside the known absence of any deletion actor. Remedy: Remove the onset assertion or say that the second check occurred after confirmation. Preserve the observed record wording and the refusal to send.
- **F57-5** [major] `crates/c3/src/telemetry/lines.rs:657`, `crates/c3/src/telemetry/votes/client.rs:529`, `crates/c3/src/telemetry/votes/files.rs:361`, `crates/c3/src/telemetry/votes/tests.rs:1715`, `crates/c3/src/telemetry/votes/tests.rs:1983` - The replacement C7 sentence can falsely deny that this run retired the signing key. An error reported after the rename took effect is rendered as proof that the run did not perform the rename. Trigger: Use the existing active-key and due-message 410 fixture with the repository's Op::Rename, When::After fault. The rename succeeds before the disk reports its planted error. Evidence: read-code: When::After executes the entire operation and then reports failure. The changed 410 fixture selects only When::Before.; read-code: The 410 reaction keeps an ordinary queued message and directs the signing key to C7, leaving the retirement rename as the first rename in this fixture.; read-code: Every rename error becomes RetireOp::Failed and immediately becomes Signer::NotRetired without establishing the resulting key state.; read-code: The renderer says this run did not retire the signing key. Verify: Run RC5 and compare the rendered clause with the actual retiring key after the fault. Remedy: Narrow T10 and its renderer to report that this run could not confirm retirement, or distinguish an uncertain rename outcome from a failure known to precede the rename. Cover When::After in the 410 test.

### Prior findings

_(none)_

## Verdict: HOLD

An unreadable marker can still permit delivery, an undecodable machine name can permit deletion, and the new cleanup and reporting rules have concrete counterexamples.

### Blockers

- **F57-1** `crates/c3/src/telemetry/notspooled.rs:989`, `crates/c3/src/telemetry/notspooled.rs:1039`, `crates/c3/src/telemetry/spool.rs:701`, `crates/c3/src/telemetry/complaint.rs:186` - The marker reader still treats a metadata lookup error as absence. An existing unreadable marker can permit a flush, producer or complaint to proceed, contrary to T11. Verify: Run RC1 and observe whether the injected sender receives a body while the marker lookup is failing. Remedy: Remove the exists precheck. Read the marker directly, map only NotFound to absence, and preserve every other lookup or read error as an unreadable marker that refuses the operation.
- **F57-2** `crates/c3/src/telemetry/mod.rs:449`, `crates/c3/src/telemetry/mod.rs:466`, `crates/c3/src/telemetry/mod.rs:375`, `crates/c3/src/telemetry/sender.rs:154` - A present machine-name environment variable that cannot be decoded is treated as unset. The fallback can produce Salt::Names and authorize cleanup when T9 requires Salt::Unread. Verify: Run RC2 against a scratch home and compare the salt and spool before and after the command. Remedy: Distinguish NotPresent from NotUnicode in machine_name and return an error for undecodable selected names. Preserve or explicitly reject that condition when constructing the detached sender environment.

### Unproven scenarios

- The Rust builds, tests, formatting and lint checks were not run in this read-only review. The reported earlier runs were not independently reproduced.
- The five fault sequences were traced statically. Their runtime observations remain uncollected, including whether the deployment filesystem can return an error after a completed rename.
- Windows machine-name fallback and detached sender identity were not exercised on the reviewed revision.
- A complete live confirmed DELETE with local duty and recovery after interruption remains unverified. The brief reports a live unknown-reference response on the earlier revision.
- The review covered all supplied patch hunks and selected surrounding code, not the entire unchanged client, the complete model, unrelated collaboration history or the hub implementation.

### First-run checklist (observable)

- [ ] Confirm the tested revision in build output and see the targeted deletion, recorded-flush, marker, machine-name and 410 tests actually execute with zero failures.
- [ ] With telemetry enabled and a fresh event, observe the matching intake request, a delivered count of one, zero unexpected drops and the expected remaining spool count.
- [ ] With a deletion record present, observe no event or complaint POST. For mismatched or unreadable salt, observe a stopped cleanup and unchanged queued files, including gone producers' not-spooled files, even on an early flush return.
- [ ] With an unreadable marker or undecodable selected machine name, observe an explicit refusal, no affected delivery or deletion, and the original files still present. An unreadable sender-owner record must never identify PID 0.
- [ ] For a confirmed duty-bearing deletion, observe the approved instance and reference in the DELETE, a complete confirming response, the matching confirmation and removal lines, and disappearance of the old spool, references, salt, record and temporary copies.
- [ ] For an unknown reference, observe the unconfirmed response and exit 3 with the record retained. The eligible local way out must report unconfirmed local removal and still exit 3.
- [ ] For a 410 with an uncertain retirement result, compare the emitted clause with the key files. For an unreadable complaint recheck, confirm the refusal reports only the observed read failure and the intake log contains no complaint POST.
