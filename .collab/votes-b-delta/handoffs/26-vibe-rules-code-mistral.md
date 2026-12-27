# Handoff 26 - Mistral Vibe (vibe): rules-code-mistral

Date: 2026-12-21 01:03 local. Author: Mistral Vibe (vibe) (model mistral-5-flash, effort max), vibe 3.2.3.
Reviewer: mistral :: mistral-5-flash [vibe] (provider from roster, model from roster; engine vibe (C:\users\dmytro\.local\bin\vibe.exe); provider fingerprint db3eb348e7b4; harness vibe 3.2.3).
Preflight: ok: signed in (usable reply 50 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: d618d666-159c-4d8a-abcd-21d549594c94.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `vibe --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-1f007b7db4f342e6abfdd9d43a88a79a.txt --output streaming --approval-policy ask --enabled-tools read_file --model mistral-5-flash --thinking max` (prompt from a file: --prompt-file).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-c6b54ded8cc34ead95b8671df1728d23` of HEAD d504a0f53d3719a3cb0056509eee556b91209359 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `4dcdba51-f38b-4bc3-d0cc-4400bb2d470c` (source: events).
Brief: `.collab/votes-b-delta/handoffs/24-claude-rules-code.md` (sha256 21daf3a3f4f9). Reviewed: d504a0f, base d504a0f53d3719a3cb0056509eee556b91209359, tree sha256 30d54b38ebd3, 0 changed files.
Bridge outcome: usable reply. Wall time: 631.9 s. Tokens: in 4775062 (cached 4617216), out 77790, reasoning 0.
Engine turns: 2.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - R43-R45 are kept on every path I traced and the six judgement calls are sound, but R46 is not kept: three report lines in the very file the patch changed still assert what the hub holds with no answer received (finding 1), so the patch cannot be accepted against the frozen rules as they stand. Findings: 0 blocker, 1 major, 1 minor, 2 note (F26-1..F26-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/26-vibe-rules-code-mistral.reply.json`.
Format repair: succeeded in 48.2 s - the first reply was prose (not valid JSON: expected value at line 1 column 1); one repair turn resumed thread `4dcdba51-f38b-4bc3-d0cc-4400bb2d470c` and converted it. Drift: 2 note(s): finding id(s) named in the prose but absent from prior_findings/findings: F02-10; 38 of the 40 prose sentences (>= 60 chars) are not in reply_markdown (first: 'no build or test was run.\n\n## requested checks\n- rc1 (fin...'). The original prose follows the structured section and is kept as `handoffs/26-vibe-rules-code-mistral.original.md`.
Raw event stream: `handoffs/26-vibe-rules-code-mistral.events.jsonl`; further turns: `handoffs/26-vibe-rules-code-mistral.repair.events.jsonl`.
Verbatim reply follows.

---

**Verdict: HOLD.** R43, R44 and R45 are kept on every path I traced; R46 is not: three report lines in the very file the patch changed still assert what the hub holds with no answer received, while the patch removed the identical claim elsewhere under the same rule (finding 1).

**1. Does the code keep R43-R47?**
- R43, kept on the paths I traced. C0's local phase (key read, listing, removals, due payloads) is one hold of `arena.key.lock`, released before the first request (client.rs:350-414); C2 re-decides each file on `read_in(&held)` inside its hold with the `same`-key check, queue and prune in that hold (client.rs:276-300); the sender's file step is read and acted in one hold, and when the lock is not got no act runs (client.rs:483-505); `forget-me` carries `Approved` across C4 and `forget_locked` re-matches `(&current, since)` under the deletion locks, refusing with none of its own files changed; retire, drop and c7 re-read under their own locks.
- R44, kept in the pair logic. All 16 slot pairs of `c2_write` match the frozen text (rows.rs:416-423). `c0` resolves the pair by name with the unreadable-`.ok` veto and the no-message-`.ok` no-authority (rows.rs:718-740); `prune` never removes an `.ok` while `<name>` is listed in any state, and `files_of` lists unreadable files too (files.rs:457-476); `on_answer` acts on the queued file only while it is a message (rows.rs:903-907). The deletion record is three-valued on every forget path (`deletion_record`; `stored_reference` no longer swallows InvalidData; `approve`, `forget_inner`, `forget_locked` refuse on Err); the spool gate `deletion_state` fails closed. One path not kept: finding 2.
- R45, kept: one `Record` per answer before any branch, named by its 64-hex name, with the hub's words, the file step and C7's words; `name_once` is deleted; a 410 whose C7 does nothing keeps its clause; the `end()` dedup can only drop a line that holds no answer clause (plan.failed means no request was made).
- R46, not kept: finding 1 (client.rs:793, 803, 872).
- R47, scope respected (K1-K23 plus forget-me and telemetry --forget through the shared forget_inner).

**2. New instances of the five classes**
- Class 4, left: finding 1. The new R46 C4 test exercises the EndZero path without asserting this claim's absence.
- Class 2/5 edge, left: finding 2 — c0's no-key row removes every folder without reading any slot, so the pair veto is not applied there; no new vector or adapter cell pins it (they run only under a usable key).
- Classes 1 and 3: no new instance found — every answer gets a clause and every act I traced is re-decided in its hold.
- Minor: finding 3 (README rule rows cut mid-sentence), finding 4 (a doubly-failed sender line drops the listing-failure words).

**3. Judgement calls — all six accepted.**
- 64-hex name in the clause: accept; unambiguous, R45 met.
- Finish with the record gone ends exit 1: accept; R43's letter (refused operation, nothing changed, nonzero), deliberate and tested.
- Remote deletion meeting a confirmed record of the same instance is refused: accept; what is read does not allow exactly the approved operation, and retry_words says how to finish.
- Typed reference meeting a local-only cleanup takes the operator's path: accept; F02-10 verbatim.
- C2 skips a queued no-message beside a message `.ok`, the sender removes it (K5): accept; mandated by R44's unless-clause plus K5, verified in both `c2_write` and `c0`.
- The question keeps its words (the intake keeps...): accept; the question is the approval text describing the request, not a report line. The same claim in report lines is not acceptable — finding 1.

**Findings, gravest first:** 1 (major), 2 (note), 3 (minor), 4 (note).

**Not read:** forget_once's interior, spool.rs's flush body, backfill.rs, rows.json beyond the patch hunks, any caller of `pending_deletion_in` (no grep available). No build or test was run.

## Requested checks
- RC1 (finding 1), read-only, repository root: `grep -n "stays there\|stays at the hub" crates/c3/src/telemetry/votes/client.rs` — observe the lines at 793, 803, 872; budget 1 minute.
- RC2 (finding 1), workspace-write, repository root: `cargo test -p c3 --test telemetry r46_c4`, then in an isolated home with arena-msg messages and no key run `c3 arena --forget` and `c3 arena --sent` — observe whether the output still claims what the hub holds; budget 15 minutes.
- RC3 (unproven class-2 item), read-only, repository root: `grep -rn "pending_deletion_in" crates --include=*.rs` — observe whether any caller decides an act on its two-valued result; budget 5 minutes.
- RC4 (whole patch), workspace-write, repository root: `cargo test -p c3-votes-client -p c3-votes -p c3` — observe the new r43_*/r44_*/r45_*/r46_* tests run and pass at HEAD; budget 20 minutes.

---

### Findings

- **F26-1** [major] `crates/c3/src/telemetry/votes/client.rs:793`, `crates/c3/src/telemetry/votes/client.rs:803`, `crates/c3/src/telemetry/votes/client.rs:872` - R46 is not kept on three report lines that still assert, in the present tense, what the hub holds with no answer received: C4's EndZero line says 'what a lost key sent stays there' (client.rs:793), the C4 key-file-failure line says 'the votes then stay there' (client.rs:803), and key_words says 'what a lost key sent stays at the hub' (client.rs:872, shown by c3 arena --sent, c3 telemetry --status and key_trouble). The frozen R46 allows nothing about what the hub or the intake holds beyond the answer received; the patch itself removed the identical claim from the sender's line under R46 and pinned its absence in tests, but left these three. The claims can be false: an earlier confirmed deletion may already have removed the data at the hub. Trigger: Run c3 arena --forget or c3 forget-me with no key file and message files of a lost key present (EndZero path); or with a key file that holds no key (File path); or run c3 arena --sent / c3 telemetry --status with no key and messages present (key_words path). Evidence: read-code: Saw the EndZero say(...) containing 'what a lost key sent stays there' at line 793 and the C4Failure::File line containing 'the votes then stay there' at line 803.; read-code: Saw key_words' KeyView::None-if-messages arm: 'no key here, and a run that finds none sends none of them; what a lost key sent stays at the hub'.; read-code: The sender-line claim 'what it sent stays at the hub' was deleted and its absence asserted in tests under R46 — showing the intended reading that this claim class violates R46.; read-code: The c4-lost case drives the EndZero path and asserts '1 message file(s)' and the absence of 'later c3 consult', but never asserts the absence of 'stays there' — the test passes while the claim stands. Verify: In an isolated home with arena-msg/<voter>/ message files and no key file, run c3 arena --forget and c3 arena --sent and read the output for 'stays there' / 'stays at the hub'; after the remedy, re-run and observe the claims gone (RC1, RC2). Remedy: Narrow the three sentences to what the run did and read (e.g. EndZero: 'there is no key here, so this run asked the hub nothing and removed none of these files'), and extend r46_c4_says_what_it_received_did_and_read to assert the absence of 'stays there' and 'stays at the hub' on the c4-lost path.
- **F26-2** [note] `crates/c3-votes-client/src/rows.rs:702` - c0's KeyView::None row removes every listed folder without reading any file's slot, so R44's pair veto ('an .ok that cannot be read vetoes ... every removal or rewrite of either file') is not applied on the lost-key path: a folder holding a queued message beside an unreadable .ok is removed whole. The row is pre-existing and frozen in section 4, so this may be an accepted reading — but nothing pins it: the new pair vectors and the model adapter's c0_slots only exercise the pair rules under a usable key. Trigger: No key file, and arena-msg/<voter>/ holding <name> (a message) beside <name>.ok that cannot be read; an allowed run's sender plans and executes the removals. Evidence: read-code: The KeyView::None arm sets remove_folders to every listed folder with no slot read; the pair arms (ok_of, the unreadable veto) exist only inside the KeyView::Active-usable branch.; read-code: Every new pair vector and adapter cell runs under a usable active key; none covers the None row with a pair. Verify: Add a rows.json c0 vector with view None and a folder holding a message beside an unreadable .ok, and put the expected plan to the council: either the None row wins (folder removed) or R44's veto wins (pair withheld) — then pin it with a vector and an adapter cell. Remedy: Either carve the lost-key row out of R44's veto sentence in the rule text, or make c0 withhold a folder whose .ok is unreadable beside its queued copy; pin the decision with a vector.
- **F26-3** [minor] `crates/c3-votes-client/vectors/README.md:213`, `crates/c3-votes-client/vectors/README.md:214`, `crates/c3-votes-client/vectors/README.md:217` - The R44 rows of the vectors' rule index are truncated mid-sentence: 'R44' ends '...reads one of four slots from its content in the', 'R44 pair' ends '...every removal or rewrite of either', 'R44 prune' ends 'prune never removes an .ok while a' — the index does not carry the frozen rule text it cites. Trigger: A reader checks an R44 vector against the README's rule table and cannot read the rule the vector is judged by. Evidence: read-code: Saw the five R44 rows; three end mid-sentence with no ellipsis or pointer.; read-code: The full frozen text exists there ('...in the hold: absent, unreadable, no message, message', '...of either file', '...while a file named <name> is listed in any state'), so the README rows are cut, not paraphrased. Verify: Read the README table beside state.md's R44 paragraph and compare each row word by word. Remedy: Complete the three rows from the frozen text, or end them with an explicit ellipsis and a pointer to state.md.
- **F26-4** [note] `crates/c3/src/telemetry/votes/client.rs:425` - When the key read fails and the message listing also fails, send_until's plan.failed branch returns 'arena votes: nothing was sent: {key reason}' and discards local_phase's said, which holds 'the messages could not be listed ({e})' — the run's line does not say what it read. Pre-existing shape (the old code also returned before pushing the listing words), left by the patch. Trigger: arena.key.lock not got (or the key file unreadable) at the same time as arena-msg/ cannot be listed, in an allowed run's sender. Evidence: read-code: local_phase pushes 'the messages could not be listed ({e})' into said when listing() errs.; read-code: The plan.failed branch returns a line built only from failed_read(&read.view); said is dropped.; read-code: The old code also returned on plan.failed before pushing the unlisted words — the behavior is left, not brought. Verify: Inject both failures in a sender test (lock failure plus an unlistable arena-msg) and observe that the line names only the key reason. Remedy: Extend the returned line with local_phase's said before the failed-read reason.

### Prior findings

_(none)_

## Verdict: HOLD

R43-R45 are kept on every path I traced and the six judgement calls are sound, but R46 is not kept: three report lines in the very file the patch changed still assert what the hub holds with no answer received (finding 1), so the patch cannot be accepted against the frozen rules as they stand.

### Blockers

_(none)_

### Unproven scenarios

- No build or test was run; every statement rests on reading the patch and the HEAD source. The claim that each instance has a test that failed on b57d70b is secondhand.
- pending_deletion_in (crates/c3/src/telemetry/complaint.rs) still collapses an unreadable record to None and is still exported; I had no grep and could not enumerate its callers. spool.rs imports the fail-closed deletion_state and every forget path I read uses deletion_record/approve, but an unfound caller deciding an act on pending_deletion_in would be a class-2 instance (RC3).
- forget_once's interior (C5 request signing and the drop wiring), spool.rs's flush body and backfill.rs were not read line by line.
- The model adapter's R44 expectations are hand-written in the same patch as the code (state.md discloses this); the eleven planted spoils prove the adapter's sensitivity, not the independence of its expectations.
- Finding 2 rests on an ambiguous reading of R44's veto sentence against the frozen section-4 'none' row; I found no council statement resolving it.
- Windows-specific behavior (deny_reading via share_mode(0), lock semantics) was read, not executed.

### First-run checklist (observable)

- [ ] cargo test -p c3-votes-client -p c3-votes -p c3 runs green at HEAD, with the new r43_*, r44_*, r45_*, r46_* tests visibly executed (not filtered out).
- [ ] A live c3 arena run in an isolated home prints one line whose clauses are one per answer, each named by its 64-hex name, with no clause promising a later try.
- [ ] A live c3 arena --forget with no key and messages present prints no claim about what the hub holds (finding 1 remedied).
- [ ] A forget-me run across an injected concurrent local-only cleanup either does exactly the approved operation or ends nonzero with forget-pending.json, salt, spool.ndjson and refs.ndjson byte-identical.

---

## Original reply (prose, before format repair)

I have completed my reading: the brief, the frozen rules R43-R47 in state.md, handoffs 48 and 47, the entire patch (6424 lines), and the relevant HEAD source (rows.rs, files.rs, client.rs, complaint.rs, cli/telemetry.rs, spool.rs/sender.rs headers, vectors README). No build or test was run (no shell available). Here is my reply.

{
  "schema_version": "1",
  "verdict": "HOLD",
  "verdict_reason": "R43-R45 are kept on every path I traced and the six judgement calls are sound, but R46 is not kept: three report lines in the very file the patch changed still assert what the hub holds with no answer received (finding 1), so the patch cannot be accepted against the frozen rules as they stand.",
  "reply_markdown": "**Verdict: HOLD.** R43, R44 and R45 are kept on every path I traced; R46 is not: three report lines in the very file the patch changed still assert what the hub holds with no answer received, while the patch removed the identical claim elsewhere under the same rule (finding 1).\n\n**1. Does the code keep R43-R47?**\n- R43, kept on the paths I traced. C0's local phase (key read, listing, removals, due payloads) is one hold of `arena.key.lock`, released before the first request (client.rs:350-414); C2 re-decides each file on `read_in(&held)` inside its hold with the `same`-key check, queue and prune in that hold (client.rs:276-300); the sender's file step is read and acted in one hold, and when the lock is not got no act runs (client.rs:483-505); `forget-me` carries `Approved` across C4 and `forget_locked` re-matches `(&current, since)` under the deletion locks, refusing with none of its own files changed; retire, drop and c7 re-read under their own locks.\n- R44, kept in the pair logic. All 16 slot pairs of `c2_write` match the frozen text (rows.rs:416-423). `c0` resolves the pair by name with the unreadable-`.ok` veto and the no-message-`.ok` no-authority (rows.rs:718-740); `prune` never removes an `.ok` while `<name>` is listed in any state, and `files_of` lists unreadable files too (files.rs:457-476); `on_answer` acts on the queued file only while it is a message (rows.rs:903-907). The deletion record is three-valued on every forget path (`deletion_record`; `stored_reference` no longer swallows InvalidData; `approve`, `forget_inner`, `forget_locked` refuse on Err); the spool gate `deletion_state` fails closed. One path not kept: finding 2.\n- R45, kept: one `Record` per answer before any branch, named by its 64-hex name, with the hub's words, the file step and C7's words; `name_once` is deleted; a 410 whose C7 does nothing keeps its clause; the `end()` dedup can only drop a line that holds no answer clause (plan.failed means no request was made).\n- R46, not kept: finding 1 (client.rs:793, 803, 872).\n- R47, scope respected (K1-K23 plus forget-me and telemetry --forget through the shared forget_inner).\n\n**2. New instances of the five classes**\n- Class 4, left: finding 1. The new R46 C4 test exercises the EndZero path without asserting this claim's absence.\n- Class 2/5 edge, left: finding 2 — c0's no-key row removes every folder without reading any slot, so the pair veto is not applied there; no new vector or adapter cell pins it (they run only under a usable key).\n- Classes 1 and 3: no new instance found — every answer gets a clause and every act I traced is re-decided in its hold.\n- Minor: finding 3 (README rule rows cut mid-sentence), finding 4 (a doubly-failed sender line drops the listing-failure words).\n\n**3. Judgement calls — all six accepted.**\n- 64-hex name in the clause: accept; unambiguous, R45 met.\n- Finish with the record gone ends exit 1: accept; R43's letter (refused operation, nothing changed, nonzero), deliberate and tested.\n- Remote deletion meeting a confirmed record of the same instance is refused: accept; what is read does not allow exactly the approved operation, and retry_words says how to finish.\n- Typed reference meeting a local-only cleanup takes the operator's path: accept; F02-10 verbatim.\n- C2 skips a queued no-message beside a message `.ok`, the sender removes it (K5): accept; mandated by R44's unless-clause plus K5, verified in both `c2_write` and `c0`.\n- The question keeps its words (the intake keeps...): accept; the question is the approval text describing the request, not a report line. The same claim in report lines is not acceptable — finding 1.\n\n**Findings, gravest first:** 1 (major), 2 (note), 3 (minor), 4 (note).\n\n**Not read:** forget_once's interior, spool.rs's flush body, backfill.rs, rows.json beyond the patch hunks, any caller of `pending_deletion_in` (no grep available). No build or test was run.\n\n## Requested checks\n- RC1 (finding 1), read-only, repository root: `grep -n \"stays there\\|stays at the hub\" crates/c3/src/telemetry/votes/client.rs` — observe the lines at 793, 803, 872; budget 1 minute.\n- RC2 (finding 1), workspace-write, repository root: `cargo test -p c3 --test telemetry r46_c4`, then in an isolated home with arena-msg messages and no key run `c3 arena --forget` and `c3 arena --sent` — observe whether the output still claims what the hub holds; budget 15 minutes.\n- RC3 (unproven class-2 item), read-only, repository root: `grep -rn \"pending_deletion_in\" crates --include=*.rs` — observe whether any caller decides an act on its two-valued result; budget 5 minutes.\n- RC4 (whole patch), workspace-write, repository root: `cargo test -p c3-votes-client -p c3-votes -p c3` — observe the new r43_*/r44_*/r45_*/r46_* tests run and pass at HEAD; budget 20 minutes.",
  "findings": [
    {
      "severity": "major",
      "locations": [
        { "path": "crates/c3/src/telemetry/votes/client.rs", "line": 793 },
        { "path": "crates/c3/src/telemetry/votes/client.rs", "line": 803 },
        { "path": "crates/c3/src/telemetry/votes/client.rs", "line": 872 }
      ],
      "claim": "R46 is not kept on three report lines that still assert, in the present tense, what the hub holds with no answer received: C4's EndZero line says 'what a lost key sent stays there' (client.rs:793), the C4 key-file-failure line says 'the votes then stay there' (client.rs:803), and key_words says 'what a lost key sent stays at the hub' (client.rs:872, shown by c3 arena --sent, c3 telemetry --status and key_trouble). The frozen R46 allows nothing about what the hub or the intake holds beyond the answer received; the patch itself removed the identical claim from the sender's line under R46 and pinned its absence in tests, but left these three. The claims can be false: an earlier confirmed deletion may already have removed the data at the hub.",
      "trigger": "Run c3 arena --forget or c3 forget-me with no key file and message files of a lost key present (EndZero path); or with a key file that holds no key (File path); or run c3 arena --sent / c3 telemetry --status with no key and messages present (key_words path).",
      "evidence": [
        { "kind": "read-code", "reference": "crates/c3/src/telemetry/votes/client.rs:786-815", "observation": "Saw the EndZero say(...) containing 'what a lost key sent stays there' at line 793 and the C4Failure::File line containing 'the votes then stay there' at line 803." },
        { "kind": "read-code", "reference": "crates/c3/src/telemetry/votes/client.rs:870-872", "observation": "Saw key_words' KeyView::None-if-messages arm: 'no key here, and a run that finds none sends none of them; what a lost key sent stays at the hub'." },
        { "kind": "read-code", "reference": "patch hunks for client.rs (local_phase), tests.rs (r46_the_senders_words_are_of_what_it_received_and_did, without_a_key_the_messages_go_and_nothing_is_sent) and crates/c3-cli/tests/arena_votes.rs (a_key_file_that_holds_no_key_is_said)", "observation": "The sender-line claim 'what it sent stays at the hub' was deleted and its absence asserted in tests under R46 — showing the intended reading that this claim class violates R46." },
        { "kind": "read-code", "reference": "patch hunk for tests.rs, r46_c4_says_what_it_received_did_and_read", "observation": "The c4-lost case drives the EndZero path and asserts '1 message file(s)' and the absence of 'later c3 consult', but never asserts the absence of 'stays there' — the test passes while the claim stands." }
      ],
      "verification": "In an isolated home with arena-msg/<voter>/ message files and no key file, run c3 arena --forget and c3 arena --sent and read the output for 'stays there' / 'stays at the hub'; after the remedy, re-run and observe the claims gone (RC1, RC2).",
      "remedy": "Narrow the three sentences to what the run did and read (e.g. EndZero: 'there is no key here, so this run asked the hub nothing and removed none of these files'), and extend r46_c4_says_what_it_received_did_and_read to assert the absence of 'stays there' and 'stays at the hub' on the c4-lost path.",
      "supersedes": []
    },
    {
      "severity": "note",
      "locations": [
        { "path": "crates/c3-votes-client/src/rows.rs", "line": 702 }
      ],
      "claim": "c0's KeyView::None row removes every listed folder without reading any file's slot, so R44's pair veto ('an .ok that cannot be read vetoes ... every removal or rewrite of either file') is not applied on the lost-key path: a folder holding a queued message beside an unreadable .ok is removed whole. The row is pre-existing and frozen in section 4, so this may be an accepted reading — but nothing pins it: the new pair vectors and the model adapter's c0_slots only exercise the pair rules under a usable key.",
      "trigger": "No key file, and arena-msg/<voter>/ holding <name> (a message) beside <name>.ok that cannot be read; an allowed run's sender plans and executes the removals.",
      "evidence": [
        { "kind": "read-code", "reference": "crates/c3-votes-client/src/rows.rs:700-740", "observation": "The KeyView::None arm sets remove_folders to every listed folder with no slot read; the pair arms (ok_of, the unreadable veto) exist only inside the KeyView::Active-usable branch." },
        { "kind": "read-code", "reference": "patch hunks for vectors/rows.json (rows-c0-ok-unreadable-withholds uses view Active k1) and votes_model/client.rs (c0_slots gated on Cell::C0Usable)", "observation": "Every new pair vector and adapter cell runs under a usable active key; none covers the None row with a pair." }
      ],
      "verification": "Add a rows.json c0 vector with view None and a folder holding a message beside an unreadable .ok, and put the expected plan to the council: either the None row wins (folder removed) or R44's veto wins (pair withheld) — then pin it with a vector and an adapter cell.",
      "remedy": "Either carve the lost-key row out of R44's veto sentence in the rule text, or make c0 withhold a folder whose .ok is unreadable beside its queued copy; pin the decision with a vector.",
      "supersedes": []
    },
    {
      "severity": "minor",
      "locations": [
        { "path": "crates/c3-votes-client/vectors/README.md", "line": 213 },
        { "path": "crates/c3-votes-client/vectors/README.md", "line": 214 },
        { "path": "crates/c3-votes-client/vectors/README.md", "line": 217 }
      ],
      "claim": "The R44 rows of the vectors' rule index are truncated mid-sentence: 'R44' ends '...reads one of four slots from its content in the', 'R44 pair' ends '...every removal or rewrite of either', 'R44 prune' ends 'prune never removes an .ok while a' — the index does not carry the frozen rule text it cites.",
      "trigger": "A reader checks an R44 vector against the README's rule table and cannot read the rule the vector is judged by.",
      "evidence": [
        { "kind": "read-code", "reference": "crates/c3-votes-client/vectors/README.md:206-222", "observation": "Saw the five R44 rows; three end mid-sentence with no ellipsis or pointer." },
        { "kind": "read-code", "reference": ".collab/votes-b/state.md, the R44 paragraph", "observation": "The full frozen text exists there ('...in the hold: absent, unreadable, no message, message', '...of either file', '...while a file named <name> is listed in any state'), so the README rows are cut, not paraphrased." }
      ],
      "verification": "Read the README table beside state.md's R44 paragraph and compare each row word by word.",
      "remedy": "Complete the three rows from the frozen text, or end them with an explicit ellipsis and a pointer to state.md.",
      "supersedes": []
    },
    {
      "severity": "note",
      "locations": [
        { "path": "crates/c3/src/telemetry/votes/client.rs", "line": 425 }
      ],
      "claim": "When the key read fails and the message listing also fails, send_until's plan.failed branch returns 'arena votes: nothing was sent: {key reason}' and discards local_phase's said, which holds 'the messages could not be listed ({e})' — the run's line does not say what it read. Pre-existing shape (the old code also returned before pushing the listing words), left by the patch.",
      "trigger": "arena.key.lock not got (or the key file unreadable) at the same time as arena-msg/ cannot be listed, in an allowed run's sender.",
      "evidence": [
        { "kind": "read-code", "reference": "crates/c3/src/telemetry/votes/client.rs:350-365", "observation": "local_phase pushes 'the messages could not be listed ({e})' into said when listing() errs." },
        { "kind": "read-code", "reference": "crates/c3/src/telemetry/votes/client.rs:425-431", "observation": "The plan.failed branch returns a line built only from failed_read(&read.view); said is dropped." },
        { "kind": "read-code", "reference": "patch hunk for client.rs send_until (old code)", "observation": "The old code also returned on plan.failed before pushing the unlisted words — the behavior is left, not brought." }
      ],
      "verification": "Inject both failures in a sender test (lock failure plus an unlistable arena-msg) and observe that the line names only the key reason.",
      "remedy": "Extend the returned line with local_phase's said before the failed-read reason.",
      "supersedes": []
    }
  ],
  "prior_findings": [],
  "unproven": [
    "No build or test was run; every statement rests on reading the patch and the HEAD source. The claim that each instance has a test that failed on b57d70b is secondhand.",
    "pending_deletion_in (crates/c3/src/telemetry/complaint.rs) still collapses an unreadable record to None and is still exported; I had no grep and could not enumerate its callers. spool.rs imports the fail-closed deletion_state and every forget path I read uses deletion_record/approve, but an unfound caller deciding an act on pending_deletion_in would be a class-2 instance (RC3).",
    "forget_once's interior (C5 request signing and the drop wiring), spool.rs's flush body and backfill.rs were not read line by line.",
    "The model adapter's R44 expectations are hand-written in the same patch as the code (state.md discloses this); the eleven planted spoils prove the adapter's sensitivity, not the independence of its expectations.",
    "Finding 2 rests on an ambiguous reading of R44's veto sentence against the frozen section-4 'none' row; I found no council statement resolving it.",
    "Windows-specific behavior (deny_reading via share_mode(0), lock semantics) was read, not executed."
  ],
  "first_run_checklist": [
    "cargo test -p c3-votes-client -p c3-votes -p c3 runs green at HEAD, with the new r43_*, r44_*, r45_*, r46_* tests visibly executed (not filtered out).",
    "A live c3 arena run in an isolated home prints one line whose clauses are one per answer, each named by its 64-hex name, with no clause promising a later try.",
    "A live c3 arena --forget with no key and messages present prints no claim about what the hub holds (finding 1 remedied).",
    "A forget-me run across an injected concurrent local-only cleanup either does exactly the approved operation or ends nonzero with forget-pending.json, salt, spool.ndjson and refs.ndjson byte-identical."
  ]
}
