# Handoff 25 - GLM (zcode): rules-code-zai

Date: 2026-12-21 01:15 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 44 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 771a3b29-53e3-4c15-a712-7b5b92785278.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-b475d385fcaf4d569c829b16a93376b3.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-13bda3289cf64049baa958227b4115c8` of HEAD d504a0f53d3719a3cb0056509eee556b91209359 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_1a2718c9-7827-4c8f-8520-6202e11e2274` (source: events).
Brief: `.collab/votes-b-delta/handoffs/24-claude-rules-code.md` (sha256 21daf3a3f4f9). Reviewed: d504a0f, base d504a0f53d3719a3cb0056509eee556b91209359, tree sha256 30d54b38ebd3, 0 changed files.
Bridge outcome: usable reply. Wall time: 1309.9 s. Tokens: in 9803239 (cached 9504960), out 84046, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every act traced is decided in its hold on a four-valued read and every answer keeps its clause; one R46 sentence on the operator's new path and the operator's cell being open to a typed reference only are minor. Findings: 0 blocker, 0 major, 2 minor, 5 note (F25-1..F25-7, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/25-zcode-rules-code-zai.reply.json`.
Raw event stream: `handoffs/25-zcode-rules-code-zai.events.jsonl`.
Verbatim reply follows.

---

**ACCEPT.** Every act I traced is decided in its hold, on a read taken there; a file is judged by four slots; every answer keeps its clause. No act, file or exit code is wrong. One sentence on the operator's new path breaks R46 (#1, minor), and the operator's cell is open to a typed reference only (#2, minor).

## 1. Does the code keep R43-R47?

- **R43 - kept.** C0's key read, listing, removals and due payloads are one hold of `arena.key.lock`, released before the first request (`client.rs:351-414`); C2 reads the key in its hold and writes only while it is still the usable one (`client.rs:276-303`); each file step is decided on `file_now`, read in the lock taken after the request (`client.rs:470-494`); `make`, `retire` and `drop_key` decide under their own lock; time left is read after each blocking step; the deletion carries `Approved` and reads the record again under both locks (`complaint.rs:884-940`).
- **R44 - kept.** `Slot`; the pair by name in `c0`, `c2_write` and `on_answer`; `prune` leaves an `.ok` while `<name>` is listed in any state; the record is three-valued at every decision site I read.
- **R45 - kept.** One `Record` per answer, made before any branch, C7's words appended, no merge, no tail cut (`client.rs:444-510`).
- **R46 - one path.** #1: a `cleaning` local-only record after a cleanup that stopped past the spool; `c3 forget-me --public-ref R` takes the operator's branch (`complaint.rs:1103-1120`); the intake answers 503; line 1157 says the salt, the spool and the references are kept. The spool is gone, and nothing was read for that sentence.
- **R47.** #1 and #2 are reached through `forget-me`; #6 lies outside the count.

## 2. New instances of the five classes

Brought: #1 (words beyond what was read). Left: #6 (an unreadable record taken for a pending one, in `c3 complain`'s words). I found none in the other three classes.

## 3. Judgement calls

1. Full 64-hex name: accept. R45 names the message, and no rule caps the line.
2. Exit 1 for a vanished record: accept. It is R43's nonzero, with C4's part standing and said.
3. Refused before a confirmed record: accept. R43; the words say what stands and what the next run does.
4. Typed reference: accept for a typed one. A stored one never reaches the operator's path (#2).
5. Skip beside a message `.ok`: accept. The name is the payload's hash, so nothing is owed; the sender removes the file (K5).
6. The question's words: accept. Nothing is received yet; they state the scope of the request and err only towards warning. 'Nothing is asked of the intake' would be exact.

## Not read

The new vectors of `rows.json`, the model's adapter past its header, the council's answers 03-07, the earlier patches of this task. No command was run.

## Requested checks

- **RC1** Repository root, workspace-write: `cargo test -p c3 --lib telemetry::votes`. Observation: every r43-r46 test passes. Budget 10 min.
- **RC2** Root, workspace-write: `cargo test -p c3 --test telemetry --test arena_votes`. Observation: pass. Budget 10 min.
- **RC3** Root, workspace-write: `cargo test -p c3-votes-client -p c3-votes`. Observation: pass. Budget 15 min.
- **RC4** Root, workspace-write, finding #1: in the third block of `r43_what_forget_me_approved_travels_across_c4`, remove `spool.ndjson` and `refs.ndjson` after the `cleaning` record is written. Observation: the line of `complaint.rs:1157` still says the spool and the references are kept. Budget 15 min.
- **RC5** Root, workspace-write, finding #2: a home with a salt and a `refs.ndjson` holding a public_ref, then a `cleaning` record with an empty public_ref; call `telemetry::approve(&dir, None, false)`. Observation: `Finish`, not `Remote` with the stored reference. Budget 10 min.

---

### Findings

- **F25-1** [minor] `crates/c3/src/telemetry/complaint.rs:1157`, `crates/c3/src/telemetry/complaint.rs:1103` - On the operator's path an unconfirmed DELETE makes the run say 'NOTHING of them was deleted here: the salt (instance X), the spool and the references are kept'. That is a sentence about the files' present state that no read under the locks supports, and it is false when the interrupted cleanup had already removed the spool or the references (R46: such a sentence comes from a read under the lock taken for it, or is not said). The path is new: before the patch this sentence was reached only where nothing had touched the local files. Trigger: c3 telemetry --forget --local --yes removes spool.ndjson, then fails or is killed on a later target (a not-spooled file, the last flush record), leaving a cleaning record with an empty public_ref. Then c3 forget-me --public-ref R (or c3 telemetry --forget --public-ref R); the intake answers 503. Evidence: read-code: A CLEANING record with an empty public_ref of the approved instance returns (txn, true): cleanup_after is true whatever was asked.; read-code: The Err arm of delete_instance, with cleanup_after, names the salt, the spool and the references as kept, unconditionally, after only write_transaction.; read-code: run_local_cleanup removes spool.ndjson first and stops at the first failing target, the record kept.; inferred: A cleaning record therefore does not imply that the spool or refs.ndjson are there.; read-code: Both tests of the operator's path leave the spool and the references in place; none reads this sentence. Verify: RC4. Remedy: In that arm say what this run did and what it read: 'this run removed nothing here', and name the salt only from salt_identity_in(dir) read under the locks (or drop the list of kept files). Add RC4 as a test.
- **F25-2** [minor] `crates/c3/src/telemetry/complaint.rs:704`, `crates/c3/src/cli/telemetry.rs:158` - The operator's cell is open to a typed reference only. With a stored reference and a cleaning local-only record of the same instance, approve answers Finish: the question offers the cleanup alone and does not mention the intake, and the yes removes the salt and refs.ndjson, so the deletion at the intake can no longer be asked from this machine - the outcome F02-10 named. The same state met after the question (F47-1) sends the DELETE first. Trigger: A delivered complaint (a stored reference). c3 telemetry --forget --local --yes is interrupted. c3 forget-me is run with no --public-ref. Evidence: read-code: A cleanup-due record gives Remote only when typed is Some and the record's public_ref is empty; otherwise Finish.; read-code: The resume question names the votes and the local files; it says nothing of the intake or of the stored reference.; read-code: Finish runs the cleanup, which removes refs.ndjson and the salt.; read-code: The operator's branch exists only under Approved::Remote. Verify: RC5. Remedy: When the record is a local-only cleanup and no reference is typed, take stored_reference(dir) when there is one, so that the question is the remote one and the operator's path is taken; or make the Finish question say that nothing is asked of the intake and that the stored reference goes with the files.
- **F25-3** [note] `crates/c3/src/telemetry/complaint.rs:943` - The forgetting marker is written before the approved operation is checked against the record under the locks. A run refused right after holds the marker for a moment, and a producer that meets it while its owner lives drops its event. R43 lists the record, the salt, the spool and the references, so this is not a break; the order could be the other way round. Trigger: Finish approved, the record gone by the locks (or any refusal after line 943) while a producer runs. Evidence: read-code: _marker is written when local is set or the record is cleanup due.; read-code: Every refusal (984-992, 1032, 1077, 1121) comes after it.; read-code: A producer that meets the marker while its owner lives drops its event at once. Verify: In a test, run a producer at the moment a forget with Approved::Finish meets no record; observe whether the producer's event is dropped. Remedy: Match on approved first and take the marker on the paths that remove.
- **F25-4** [note] `crates/c3/src/telemetry/votes/client.rs:352`, `crates/c3/src/telemetry/votes/files.rs:28` - R43 (a) puts the whole listing, every file read, inside the hold of arena.key.lock. That hold now lasts as long as the listing (brief 38's rub: 0.9 s per 1000 files, 8 s per 5000), while another process waits at most LOCK_WAIT, 2 s, for the same lock. Past about 2000 files a concurrent run's make, key read or C2 step fails with 'another c3 holds arena.key.lock for longer than 2.0 s' - a failed step by K4: no mark, no snapshot - where before the patch the listing ran outside any hold. Not a break of R43, which asks for the one hold; a cost the patch brings that no test measures. Trigger: A voter's folder with thousands of message files; a sender listing it while another c3 starts or ends. Evidence: read-code: Before: read_keys() and listing() outside any hold. Now: local_phase takes home.lock() first and lists under it (client.rs:352-355).; read-code: files_of reads every file's bytes.; read-code: LOCK_WAIT is 2 s; the wait for the lock is capped there.; read-code: 1000 files cost 0.9 s, 5000 cost 8 s. Verify: Put 3000 message files under arena-msg/<voter>/; start one c3 arena and, half a second later, a second; read the second's line for the lock's name. Remedy: None is owed by R43-R47; name it among the known rubs of the page.
- **F25-5** [note] `crates/c3/src/telemetry/complaint.rs:669`, `crates/c3/src/cli/telemetry.rs:199` - A record whose bytes are no record now refuses every deletion, as R44 says. Nothing repairs or removes it, and deletion_state counts it as pending, so nothing is spooled or sent until a hand removes the file; the lines end 'run the command again once it can be read', which such a file never is. Before the patch --local --yes went past it. Trigger: forget-pending.json cut or edited; then any flush, c3 forget-me or c3 telemetry --forget. Evidence: read-code: A file that is no record is InvalidData.; read-code: Every error is worded 'cannot be read'.; read-code: 'run the command again once it can be read'.; read-code: An error counts as Pending: nothing is spooled or sent.; read-code: The test now expects exit 1 and the file left as it is. Verify: In a scratch home write '{' into forget-pending.json; run c3 telemetry --flush and c3 forget-me --local --yes; read the lines and the exit codes. Remedy: When the bytes were read and are no record (InvalidData), say so and that the file must be removed or repaired by hand, nothing else being written over it; keep 'try again' for a sharing error.
- **F25-6** [note] `crates/c3/src/telemetry/complaint.rs:191` - c3 complain, with a record that cannot be read, says 'a deletion of this instance is pending at the intake ... - its record cannot be read': the unreadable record is taken for a pending deletion in words. An instance of the second class the patch leaves; the refusal itself is right, and it lies outside R47's count. Trigger: forget-pending.json unreadable; c3 complain. Evidence: read-code: Every read error becomes Pending.; read-code: The Pending arm's words assert a deletion pending at the intake; retry_words adds that the record cannot be read. Verify: Write bytes that are no record into forget-pending.json of a scratch home and run c3 complain 'x' --yes against a loopback intake; read the line. Remedy: A third arm of DeletionState for a record that cannot be read, with its own words.
- **F25-7** [note] `docs/votes-client.md:46` - K9 on the page still says C2 writes 'unless <name> or <name>.ok is there'. By R44 the code writes over a queued file that is no message and beside an .ok that is none. The page did not get the erratum (the vectors' README did), so the sentence a reader checks the code against is narrower than the code. Trigger: Any reading of K9 against c2_write. Evidence: read-code: K9 as quoted; the patch does not touch the page.; read-code: c2_write gives Write for (Absent | NoMessage, Absent | NoMessage).; read-code: A queued file that is no message is replaced; writing beside an .ok that is none is asserted. Verify: Read K9 beside rows::c2_write. Remedy: Amend K9 with R44's words, or name R44 beside it.

### Prior findings

_(none)_

## Verdict: ACCEPT

Every act traced is decided in its hold on a four-valued read and every answer keeps its clause; one R46 sentence on the operator's new path and the operator's cell being open to a typed reference only are minor.

### Blockers

_(none)_

### Unproven scenarios

- No test or binary was run: that each instance of brief 48 fails on b57d70b and passes on d504a0f is the patch's claim (RC1-RC3).
- Sequences through the four slots between C0's hold, the request and the answer's hold were read, not run; the model's adapter checks single steps and its generator is not independent (state.md says so).
- A second process acting between read and act at each hold boundary is covered by three tests; other interleavings, such as a key made while C2 waits for its lock, were read only.
- The Windows sharing denial of DenyRead and the lock files' behaviour on a real file system were not observed.
- The new vectors of rows.json were not compared with the rows by hand.
- Finding #4's timing (the listing's length against LOCK_WAIT) is computed from the rub's numbers, not measured.
- The cost of one arena.key.lock take per answer on a slow or contended disk was not measured.

### First-run checklist (observable)

_(none)_
