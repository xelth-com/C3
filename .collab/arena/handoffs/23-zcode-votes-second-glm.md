# Handoff 23 - GLM (zcode): votes-second-glm

Date: 2026-12-17 16:27 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 287af456-390a-4bec-9b1f-b5e41595c716.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-fe47bcda29b24e76b90b0247e63326d5.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-108675d3e7744ac2ba813d2a5150aea4` of HEAD 7e8300750cbbfcba3948797cb773f2a17ba5bfc1 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_12c45ef4-476d-43a5-9238-8e58a89ce8d9` (source: events).
Brief: `.collab/arena/handoffs/21-claude-votes-delta.md` (sha256 cbbdee100d0b). Reviewed: 7e83007, base 7e8300750cbbfcba3948797cb773f2a17ba5bfc1, tree sha256 cb9938b314e8, 0 changed files.
Bridge outcome: usable reply. Wall time: 1665.7 s. Tokens: in 7361652 (cached 7043392), out 98911, reasoning 0.
Engine turns: 1.
Warnings: ACCEPT with 1 unchecked prior blocker(s) (F12-1)..
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The payload, the gates, the send path and the forget transaction match the contract and the five answers hold; I found one minor gap (a partial copy of a task in a second worktree can withdraw a voted case) and four notes, none of which must block acceptance. Findings: 0 blocker, 0 major, 1 minor, 4 note (F23-1..F23-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/23-zcode-votes-second-glm.reply.json`.
Raw event stream: `handoffs/23-zcode-votes-second-glm.events.jsonl`.
Verbatim reply follows.

---

## Verdict

ACCEPT. Nothing leaves the machine at the wrong moment, the send path and the forget transaction match the contract, and the five answers hold. One minor gap (finding #1) and four notes.

## 1. What leaves the machine

Nothing at the wrong moment, as the code shows. The payload is only `v,kind,case,rev,rules,units,players` (`votes/state.rs:73`); each `m` is the closed-list or published token, else the whole case waits (`votes/read.rs:39`, `:131`). Telemetry off: `after_decision`, `after_arena` and `send_due` return before any record (`votes/mod.rs:134`, `:183`, `:480`). A run with `--telemetry off`, or with the switch off, writes `"telemetry":"off"` into its entry (`orchestrate/mod.rs:6844`) and the reply is dropped before the cases are made (`votes/read.rs:78`). Sending needs the notice marker at level 2 (`votes/mod.rs:512`), a hub without error, no redirect (`votes/send.rs:117`), a loopback literal in test mode. A case that waits is left out of the due votes (`votes/state.rs:183`). Votes are recorded before the notice is shown; that is local only, as the contract says.

## 2. Wrong, lost or doubled votes

`pick` counts the attempt and saves before the POST (`votes/mod.rs:334`), so a crash at any point resends and the hub answers `duplicate`. Plans and sends are serialized by the state lock, two senders by `flush.lock`; a 409 goes out as the next revision in the same run. One hole: finding #1, a partial copy of the task in a second worktree.

## 3. Deletion

`forget_in` writes the mark, asks the hub without the lock, then records, key, mark (`votes/mod.rs:550-652`). A crash after each step is finished by the next `c3 forget-me`, also once the key is gone. `--local` keeps the key unless the hub confirmed (`complaint.rs:757-811`); without a reference the votes are deleted alone (`cli/telemetry.rs:180`). A later plan cannot revive what was forgotten (`plan.rs:135`). Notes: #2, #3, #4, #5.

## 4. The user's command

A vote failure is logged and swallowed (`votes/mod.rs:138-152`); the state lock is waited for at most 2 s; the sender is detached. The votes get what is left of the flush's 60 s after the events, one request of at most 8 s, and the run stops at the first failure. `c3 arena --json` plans silently. A plan that fails is not retried until another decision on that task or `c3 arena`. Nothing fails, hangs or waits because of the votes.

## 5. The five answers

(1), (2), (3) and (5) hold. Two things they opened: finding #3 (answer 4), and the equal-time side of (1): a counted read with the same decision time ends a wait (`plan.rs:163`), so two views of one case still disagree.

## Prior findings

F08..F17 belong to the design (the brief says so). I marked fixed only what I read in this range: F08-2, F08-7, F09-3, F09-4, F09-8, F10-1, F10-3, F10-8, F10-9, F10-10, F13-5, F13-7, F13-8, F16-6, F17-4. F10-2 and F12-4 stay open and accepted. The rest are not checked.

## Not read

`c3-cli/tests/arena_votes.rs` 1-196 and 335-362; `votes/tests.rs` 388-540; the test hunks of `classes.rs`; `case_duels`, `published_ids`, `notspooled::list_files`, `forget_at`; the hub. Nothing was run.

## Requested checks

- RC1 (finding #1), working directory the live checkout, workspace-write, 15 min: in `crates/c3/src/telemetry/votes/tests.rs` plan `Counted` at T1, `make_due`, `send_due_in` (SENT); plan `NotCounted` at T2 > T1 and expect `Step::Withdrawn` rev 2; plan `Counted` at T1 and expect no step.
- RC2 (finding #3), same file, workspace-write, 10 min: a state with one case decided `now + 1 day`; `forget_in` with a hub answering `deleted.cases 1`; `plan_in` a new case decided now; expect no case.

---

### Findings

- **F23-1** [minor] `crates/c3/src/telemetry/votes/plan.rs:204`, `crates/c3/src/telemetry/votes/plan.rs:217`, `crates/c3/src/telemetry/votes/plan.rs:149`, `crates/c3-core/src/arena.rs:412` - A task folder that holds only part of a case's replies (a second worktree or clone with its own .collab, the same task name and the same content digest) reads that case as NotCounted (one player) or Waits with a newer decided, because a lone reply's own time counts. The shared state then withdraws the case the full copy voted, or holds its due vote back, and the full copy cannot undo it: a counted read is applied only when its time is newer than the stored one. Trigger: Worktree A: replies R1 and R2 judged at T1, the vote sent. Worktree B (fresh .collab, same commit, brief and --task): one more reviewer R3 at T2 > T1; the user judges its finding there, or runs c3 arena in B. The next flush sends a withdrawal of A's case, which stays withdrawn until A gets a decision newer than T2. Evidence: read-code: Kind::NotCounted with a decided newer than the stored one sets the outcome to withdrawn and calls revise, whatever produced the read; nothing tells a lone reply in another folder from a duel that is really gone.; read-code: A group with fewer than two players goes to not_counted with decided_of(group), and decided_of includes each reply's own when.; read-code: A counted read is applied only when its decided is newer than the stored one (or through back when the stored one is not newer), so the full copy's older time restores nothing; the Waits branch at :144-161 holds the due vote the same way.; read-code: The test covers an older counted read during a wait, not a newer NotCounted read from a smaller task folder. Verify: Unit test: plan Counted at T1, make_due, send_due_in (SENT); plan NotCounted at T2 > T1 and expect Step::Withdrawn rev 2; plan Counted at T1 and expect no step. Remedy: Record in CaseState how many ledger entries (or which reply numbers) the task had when the case was voted; a NotCounted or Waits read from a task with fewer is a partial copy: leave the case as it is and say so under c3 arena.
- **F23-2** [note] `crates/c3/src/telemetry/complaint.rs:823`, `crates/c3/src/telemetry/complaint.rs:830` - With a public reference the deletion of events and complaints now depends on the arena endpoint: any failure of POST /T/v2/arena (a 404 before the hub serves stage 2, a 5xx, a proxy's 403) returns before the events' DELETE is sent, although that deletion needs only the reference. Trigger: c3 forget-me --public-ref <ref> (or a stored reference) while /T/v2/arena answers 404: exit 3, nothing else was asked. Evidence: read-code: votes_part runs before PendingDeletion is written; NotDeleted sets exit 3 and returns before the events' transaction.; read-code: The --local path goes on with the cleanup and only raises the exit code. Verify: In the complaint.rs tests: forget_at with a public reference, a hub whose /v2/arena answers 404 and whose events' DELETE answers 200; count the requests to the events path (expect 0 today). Remedy: After the votes' mark is recorded, run the events' transaction regardless; print both results; exit non-zero when the votes' part is unfinished, as --local already does.
- **F23-3** [note] `crates/c3/src/telemetry/votes/mod.rs:656`, `crates/c3/src/telemetry/votes/mod.rs:659`, `crates/c3/src/telemetry/votes/plan.rs:135` - emptied raises the floor to the newest decided stored in the records. A decision stamped ahead of the true time (a clock that was corrected later, a ledger synced from a machine with a fast clock) puts the floor in the future: after the forget nothing decided before that stamp is ever voted, new cases included, and only c3 arena --sent says so. Trigger: A case decided while the clock was a day ahead; c3 forget-me after the clock is fixed; new cases decided during the next day are skipped without a line. Evidence: read-code: emptied sets the floor to at + 1 ms and then to any stored decided that is newer.; read-code: An unknown digest whose decided is not newer than the floor is skipped with no step and no line. Verify: Unit test: a state with one case decided now + 1 day; forget_in with a hub answering deleted.cases 1; plan_in a new case decided now; expect no case. Remedy: Keep the floor at the forget instant; store the digests (with their decided) of forgotten cases stamped later than the instant and skip exactly those until a newer decision.
- **F23-4** [note] `crates/c3/src/telemetry/votes/mod.rs:589`, `crates/c3/src/telemetry/votes/mod.rs:629` - forget_in takes any 200 with ok and an integer deleted.cases as a confirmation, also 0 while the records show sent revisions, then empties the records and removes the key. When the votes went to another intake (CODEX_CONSULT_TELEMETRY_URL changed since) or the hub lost them, they stay there for good, the key is gone, and the line says deleted (0 case(s)). Trigger: Votes sent to intake X; the URL now names intake Y; c3 forget-me --yes answers 0 with ok. Evidence: read-code: The count is parsed and never compared with the cases the records show as sent.; read-code: The records are emptied and saved, then the key is removed. Verify: Unit test: send one vote to a loopback hub; call forget_in with a second hub answering {ok:true,deleted:{cases:0}}; expect Deleted, the key gone, the first hub's case still stored. Remedy: When the records show more tried cases than the hub's count, do not report a plain deletion: say that this hub holds none of the N cases the records show, and set the records aside as KeyLost does instead of emptying them; the key may still go.
- **F23-5** [note] `crates/c3/src/telemetry/votes/mod.rs:705`, `crates/c3/src/telemetry/votes/mod.rs:711`, `crates/c3/src/telemetry/votes/state.rs:262` - Both places that move the only state file aside do so before the state that carries the floor is on disk: forget_without_key renames and then saves, load renames and leaves the save to the caller. A crash in between leaves no state and no floor, so every still-counted case is planned again as a new case with a new id: under a new key and voter after a lost key, under the same voter after an unreadable state. Trigger: Kill c3 forget-me between the rename and the save on the KeyLost path, or during the plan that follows an unreadable state. Evidence: read-code: The state is renamed to arena-votes.left-at-hub-<stamp>.json and only then fresh, which carries the floor, is saved.; read-code: load renames a state that does not parse and returns the floor in memory; plan_in saves it only after planning.; inferred: With no state file load returns a state without floor, so every counted case read becomes a new case with a new id. Verify: On the KeyLost path make the save fail after the rename (a read-only directory), then plan a counted case that was sent before: expect a second case id for it. Remedy: Write the floor first: copy the old file to the aside name, then save the fresh state over the old one (the worst case leaves the old file and the copy); the same order in load.

### Prior findings

- F08-1 - not-checked - Design (a signature proves no review); accepted in the brief; hub side.
- F08-2 - fixed - Seen in this range: the payload carries no purpose, judge or day (votes/state.rs:73).
- F08-3 - not-checked - Hub counting rule; not read.
- F08-4 - not-checked - Hub counting; not read.
- F08-5 - not-checked - Hub grouping; not read.
- F08-6 - not-checked - Hub bootstrap; not read.
- F08-7 - fixed - A read case without a duel becomes a higher withdrawal revision (plan.rs:199-224); see finding #1 for a partial copy.
- F08-8 - not-checked - Design (the author as judge).
- F09-1 - not-checked - Hub fit; accepted in the brief.
- F09-2 - not-checked - Hub confirmation; accepted in the brief.
- F09-3 - fixed - No purpose, judge or day in the payload; co-arrival is accepted.
- F09-4 - fixed - The mark blocks plans and sends; c3 forget-me repeats it; the key stays until the hub confirms.
- F09-5 - not-checked - Hub counting.
- F09-6 - not-checked - Hub grouping.
- F09-7 - not-checked - Design (author judgments).
- F09-8 - fixed - Same path as F08-7: a withdrawal revision is sent.
- F10-1 - fixed - The signature covers the payload bytes, which carry case and rev (votes/key.rs:77); a changed outcome makes a new revision.
- F10-2 - still-open - Accepted in the brief: flush_now sends the votes right after the events.
- F10-3 - fixed - The key is removed only after the hub confirmed (votes/mod.rs:621-629); --local keeps it.
- F10-4 - not-checked - Hub weighting.
- F10-5 - not-checked - Hub fit and display.
- F10-6 - not-checked - Hub rules; accepted in the brief.
- F10-7 - not-checked - Hub voter rule.
- F10-8 - fixed - The payload has no judge.
- F10-9 - fixed - The payload has no purpose.
- F10-10 - fixed - A model outside the lists makes the whole case wait (votes/read.rs:39, :131).
- F10-13 - not-checked - Hub counting; page text.
- F12-1 - not-checked - Accepted in the brief; hub.
- F12-2 - not-checked - Client withholding; design.
- F12-3 - not-checked - No key age in this range; hub rules not read.
- F12-4 - still-open - Accepted: the votes leave in the sender right after the events.
- F12-5 - not-checked - Hub weighting.
- F12-6 - not-checked - Hub counting; page text.
- F13-1 - not-checked - Hub fit; accepted.
- F13-2 - not-checked - Hub confirmation; accepted.
- F13-3 - not-checked - Hub fit and display.
- F13-4 - not-checked - Hub counting.
- F13-5 - fixed - No purpose, judge or day in the payload; co-arrival is accepted.
- F13-7 - fixed - Key and state live in the telemetry home; the digest is skipped in --json.
- F13-8 - fixed - No key age anywhere in this range.
- F14-2 - not-checked - Hub voter rules; accepted.
- F14-4 - not-checked - Hub fit.
- F14-5 - not-checked - Hub counting; page text.
- F15-3 - not-checked - Hub weighting.
- F15-4 - not-checked - Hub counting.
- F15-6 - not-checked - Hub rules; accepted.
- F16-2 - not-checked - Accepted in the brief: a key is self-asserted.
- F16-3 - not-checked - Hub weighting.
- F16-4 - not-checked - Hub fit.
- F16-6 - fixed - NOTICE names the votes and VOTES_NOTICE is shown once (telemetry/mod.rs:57).
- F16-7 - not-checked - Hub counting; page text.
- F17-2 - not-checked - case_duels weighting not read; hub fit.
- F17-3 - not-checked - Hub counting; page text.
- F17-4 - fixed - Same as F16-6; forget sends the signed forget first.
- F17-7 - not-checked - Hub grouping (the contract says separate groups).

## Verdict: ACCEPT

The payload, the gates, the send path and the forget transaction match the contract and the five answers hold; I found one minor gap (a partial copy of a task in a second worktree can withdraw a voted case) and four notes, none of which must block acceptance.

**WARNING: ACCEPT with 1 unchecked prior blocker(s) (F12-1).**

### Blockers

- **F12-1** (prior, not-checked) `.collab/arena/design-stage2.md:29` - All-votes table is Sybil-trivial: 3 fresh keys outvote the 3-voter publication threshold; signatures only bind a key to its own claims.

### Unproven scenarios

- The hub's code was not read: whether it ever answers 409 to a revision above its own (the sender would then re-send up to 64 times per flush and add a revision each time, votes/mod.rs:430-473), and whether withdrawn rows count in deleted.cases.
- Nothing was run: every finding comes from the control flow, not from a fixture.
- Not read: c3-cli/tests/arena_votes.rs 1-196 and 335-362, votes/tests.rs 388-540, the test hunks of classes.rs, case_duels, published_ids, notspooled::list_files, forget_at.
- A forget with a reference holds the spool lock through the votes' POST too (up to 8 s more); whether a producer's wait for that lock can exceed its bound was not measured.

### First-run checklist (observable)

_(none)_
