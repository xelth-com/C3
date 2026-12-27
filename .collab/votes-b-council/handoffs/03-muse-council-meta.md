# Handoff 03 - Meta Muse (muse): council-meta

Date: 2026-12-20 22:27 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (usable reply 3 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: e736a8a1-72da-438c-aeb6-2e2587eb6e68.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: decision). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-0cb10ef98461497f91a2cc42c8cb21d4.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a29557-624f-7253-b303-d5c7758e6977` (source: events).
Brief: `.collab/votes-b-council/handoffs/01-claude-council.md` (sha256 3c96d747463b). Reviewed: e599059, base e599059617cc0e0c0f4eb43e1c7b7cce7a559ccb, tree sha256 168d4ff820f7, 0 changed files.
Bridge outcome: usable reply. Wall time: 158.9 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b-read\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - P-A1 plus strengthened B/C/E and narrowed D close all five classes, while P-A2 breaches the frozen lock rule. Findings: 0 blocker, 4 major, 0 minor, 0 note (F03-1..F03-4, tracked in `findings.json`). Structured reply: `handoffs/03-muse-council-meta.reply.json`.
Raw event stream: `handoffs/03-muse-council-meta.events.jsonl`.
Verbatim reply follows.

---

## 1. Are A-E the right classes?

Yes with one correction: F47-2 is C only, not A. Its loss happens at `crates/c3/src/telemetry/votes/client.rs:456` (`reaction.key` guard skips all counting) plus `crates/c3-votes-client/src/rows.rs:968` (`c7` returns `Nothing` for a gone key): the 410 is dropped whatever removed the key, so concurrency only triggers it. F47-7 stays in A+D (stale retiring read in `client.rs:615`, false "stays" words at `client.rs:752`). No open sixth class across 39/41/47: the wire-wholeness kind (F41-1/3/4, chunked length) already closed into one choke point, `telemetry/answer.rs:whole_body` — the pattern to repeat.

## 2. What closes each class?

- A: P-A1. Decide under the mutation lock from locked reads; carry approval as (operation, identity, txn `since`) and revalidate — `complaint.rs:755` (`asked_for`) must require op match, not any cleanup-due txn. Cost: largest, all forget paths plus tests.
- B: P-B extended into pure `rows`: `Listed::Unreadable` exists (`rows.rs:614`) but `c0` ignores it (`rows.rs:706`) and `messages_of` drops it (`files.rs:445`). Cost: small-medium plus `rows.json` vectors.
- C: P-C: append one record per answer before any branch; render the list, never counters (`client.rs:401`). Cost: rewrite `send_due` plus `tests.rs:770,1408`.
- D: P-D. Cost: trivial, about five strings.
- E: P-E strengthened: `prune` (`rows.rs:445`) takes the pair view (queued names plus `Listed`), not just decoded `.ok`. Cost: small.

## 3. P-A1 or P-A2, and why?

P-A1. P-A2 holds `arena.key.lock` across POSTs, forbidden by `.collab/arena/votes-b.md:190` ("never across a request") and K3/R13 (2 s lock wait, try-lock, 10 s sender bound). A forget would queue behind a sender queued behind the network, turning every slow intake into lock failures and risking deadlock with the flush/spool locks (`complaint.rs:700`). A1 fails safe (nonzero, retry); A2 fails by hang and contract breach. The prompt at `cli/telemetry.rs:187` necessarily precedes any lock, so A2 does not even remove check-then-act.

## 4. Debt vs code under H1-H4? Is H4 narrowing the answer to D?

Nothing is debt. F47-8 (`complaint.rs:812`, remote-only forget doing local cleanup) is behaviour through the object's interface, so H4 keeps it in scope; H1 excludes only instruments. For D, H4 narrowing is the full fix for pure-D cases — F47-6 missing-salt (`complaint.rs:856`) and F47-9 retry-after-410 (`client.rs:484`) become "this run did X / does not know Y". F47-7 needs A1 plus D: no wording fixes a stale read.

## 5. Evidence a class is closed?

- A: interleaving harness on the existing cleanup gate: pause between every pre-lock read and locked act, run a rival op, assert the approved op completed or nonzero with proof kept. Lint: act functions take a `LockedView` token.
- B: fault matrix over Absent/Unreadable/Bytes at each read; assert an unreadable `.ok` withholds send (`rows.rs:706`) and an unreadable record blocks forget (`complaint.rs:715`).
- C: N answers times M file states; assert output names all N statuses; mutation-test by deleting any line.
- D: lint for hub/intake-existence verbs outside confirmed-response scope; interleavings assert words match files.
- E: explorer over queued/ok/unreadable times subset relations; assert no POST of a paired name and the ack kept.

## Order

E+B together (pure `rows`, unblock C), then C, then D words, then A last as the largest change touching every forget path.

## Ranking

1. P-E: decides E10 survival; fails only on unreadable companions (fixed via B). 2. P-B: decides no-send/no-delete on doubt; fails if any read stays two-valued. 3. P-C: decides K15 auditability; fails if any branch skips the record. 4. P-D: decides truthfulness; fails where stale state needs code (F47-7). 5. P-A1: decides atomicity; fails by abort rate. 6. P-A2: rejected; fails by hang and deadlock.

---

### Findings

- **F03-1** [major] `.collab/arena/votes-b.md:190`, `docs/votes-client.md:22` - P-A2 (one lock per mutating command held across network calls) contradicts the frozen contract section 4 which requires the key lock for file operations alone and never across a request, plus K3/R13 bounds (2 s lock wait, try-lock sender, 10 s sender bound). Trigger: Any sender facing a slow intake while a forget waits for the same lock: the forget stalls behind the network instead of failing fast. Evidence: read-code: Key-file operations each run under arena.key.lock, held for file operations alone and never across a request.; read-code: Forget already layers flush-lock (10 s) and spool-lock (5 s); adding a network-spanning key lock creates a new wait chain with no ordering rule. Verify: Check the frozen text lock sentence and R13 bounds against a P-A2 design doc; confirm any network-spanning hold violates them. Remedy: Adopt P-A1: decide under the mutation lock from locked reads, carry approval as a value, revalidate, abort nonzero on mismatch.
- **F03-2** [major] `crates/c3-votes-client/src/rows.rs:706`, `crates/c3-votes-client/src/rows.rs:719` - c0 builds the acknowledged set only from successfully decoded .ok files, so an enumerated-but-unreadable .ok does not withhold its queued companion, which is then scheduled to send in violation of E10. Trigger: Restore a valid queued+ok pair, deny read sharing on the .ok, run an allowed sender without recomputing that case in C2. Evidence: read-code: acknowledged collects only Listed::Message with ok:true; Unreadable arms match to {} while the queued Message arm sends when due. Verify: Add a rows.json vector with an Unreadable .ok beside a due queued file and assert the plan sends nothing for that name. Remedy: Implement P-B in pure rows: track unreadable filenames per folder and withhold any queued name whose .ok stem is present-but-unreadable from both send and remove sets.
- **F03-3** [major] `crates/c3/src/telemetry/votes/client.rs:456`, `crates/c3/src/telemetry/votes/client.rs:490` - send_due reporting is lossy by construction: the reaction.key guard skips all counting, the gone flag suppresses the kept branch, and counters plus name_once collapse distinct hub answers, so F47-2/F47-3 recur for any new suppression path. Trigger: A 410 after a concurrently removed key (empty C7::Nothing), or a failed due-rewrite refusal followed by a 410 in the same batch. Evidence: read-code: Gone produces KeyStep::C7 and bypasses counters; C7::Nothing yields no line; kept is rendered only when waiting>0 && !gone; refused always uses retry wording. Verify: Extend sender tests with the disappearing-key 410 and failed-rewrite-then-410 cases and assert each hub status appears in output. Remedy: Implement P-C: push one record per answer (name, status, words, file action, C7 action) before any branch and render every record; never gate reporting on gone or counts.
- **F03-4** [major] `crates/c3-votes-client/src/rows.rs:445`, `crates/c3/src/telemetry/votes/files.rs:540` - prune cannot apply E10 first because its input is only decoded .ok messages: messages_of drops queued files that fail to decode and all unreadable files, so a paired acknowledgement looks prunable. Trigger: Restore a queued copy beside its .ok, add a decision yielding a strict-superset snapshot B, run C2 then send: the .ok of A is pruned and A is resent. Evidence: read-code: prune filters on f.ok and strict token subset with no knowledge of queued companions.; read-code: Home::prune builds PruneEntry only from messages_of (decodable files), then removes whatever rows::prune names. Verify: Add a prune vector where the subset .ok has a queued companion (readable and unreadable variants) and assert it is excluded. Remedy: Pass the folder listing (filenames plus Listed) into prune and exclude any .ok whose queued stem exists or is unreadable; keep queue-removal distinct from pruning.

### Prior findings

_(none)_

## Verdict: ADVISE

P-A1 plus strengthened B/C/E and narrowed D close all five classes, while P-A2 breaches the frozen lock rule.

### Blockers

_(none)_

### Unproven scenarios

_(none)_

### First-run checklist (observable)

_(none)_
