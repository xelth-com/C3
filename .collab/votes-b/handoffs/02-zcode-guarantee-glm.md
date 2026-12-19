# Handoff 02 - GLM (zcode): guarantee-glm

Date: 2026-12-19 03:23 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: max sent (requested xhigh, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 96b23983-78d3-4381-a46d-e292692016d0.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: core-contract). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-7230ad1d6d454e59a885a89498b27f77.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-a2a9d99ec6f6455e8973871086528fb7` of HEAD c157c18bbbd2534dbb2142701d6b23e692d50218 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_42415ff4-35f8-4b07-99e0-346fddd74739` (source: events).
Brief: `.collab/votes-b/handoffs/01-claude-guarantee.md` (sha256 e592fd28466e). Reviewed: c157c18, base c157c18bbbd2534dbb2142701d6b23e692d50218, tree sha256 3e59405e696e, 0 changed files.
Bridge outcome: usable reply. Wall time: 1041.6 s. Tokens: in 1426656 (cached 1267648), out 70131, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose core-contract); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - ADVISE by the format of this consultation; on the brief's own scale it is HOLD: row C7 must compare the signing key with the key file before it renames, and the text must say whether tokens change with the rules number. Findings: 1 blocker, 1 major, 4 minor, 2 note (F02-1..F02-8, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-guarantee-glm.reply.json`.
Raw event stream: `handoffs/02-zcode-guarantee-glm.events.jsonl`.
Verbatim reply follows.

---

**Verdict on the brief's scale: HOLD** - row C7 must compare keys before it renames, and the text must say whether tokens change with the rules number. The hub's merge kept G3 and G4 in every sequence I walked, and the mark itself held against every attack I found.

## 1. G1..G7, sentence by sentence

- **G1** - checkable. Word: *run* for the background sender (it should be said to inherit the starting run's 'allowed').
- **G2** - checkable. Word: *other id* - say 'besides the case id'.
- **G3** - keeps. Words: *accepted* (answered 200 - also incomplete, empty, over?) and *outcome* (the merge treats the empty one as an outcome).
- **G4** - keeps. Same word *accepted*.
- **G5** - word *reads*: which commands, and at which moment of the run. The sentence also lacks the `disputed` exception (finding #3).
- **G6** - words *starts* (a sender spawned by an earlier run) and *asked* (C4's rename or C5's send). 'May still queue or send one message' says too little about such a run: findings #1 and #4.
- **G7** - checkable, holds.

## 2. Do the tables keep G1..G7?

**Hub.** Two and three messages in both orders, a lower and a higher number, repeats, `over`, `disputed`: the state equals G3's function, and an outcome whose tokens U outgrew never returns.

**The mark.** Held: a reply marked under k1 is never whole under k2, and a k1-signed message always gets `410`.

**C3 table - one counterexample.** No loss, no put-back, one machine, two processes, two key generations:

1. State `active(k)`. Sender run S (allowed) reads k and holds a due message.
2. `c3 arena --forget`: C4 renames the key, C5 gets `200`, key removed - `none`.
3. `c3 arena --confirm-github` (or a consultation ends): C1 makes k2; C6 `link` is confirmed (or C2, C3: a message of k2 is accepted and counts).
4. S's POST is answered `410 retired`. C7, by note (e), reads `arena.key` = k2: rename to retiring, C5 - `forget` signed by k2, `200`.

End state: k2 is retired for good, its case and its account link are deleted, and no command asked for it. G5 is false for k2's accepted message; the replies marked k2 never count again (note c). Note (b) calls the refused message harmless - it is not once a new key exists.

## 3. A promise the tables cannot keep; 'Not promised'

- G5 through `disputed` (finding #3).
- **The rules number (finding #2).** A token is an HMAC of 'every member the outcome reads', and nothing says tokens stay equal when the number rises. If rules N+1 changes one token, U holds two domains, no message has 'exactly U', and every case the voter sent before is incomplete for good. A re-read does not help, and neither does `forget` (note c). G5's premise excludes it; 'Not promised' 4 does not name it.
- No item of 'Not promised' must be un-excluded. Two wordings misstate: C4's `none` column (finding #5) and item 4 for a renamed folder (finding #8).

## 4. Missing cells

C7's key comparison (#1); the sentence on tokens and the rules number (#2); the statuses behind 'refused for good' and 'anything else' (#7); C1 in a run that spans a deletion (#4).

## 5. Section 8

Finding #1 needs a process that **carries the key it read across a whole deletion and a new key generation**, with the hub's answer to its POST as a step of its own, and one check the list lacks: no `forget` is signed by a key C4 did not rename and that was not itself answered `retired` (#6). Finding #2 needs two rules numbers that give one record two different tokens.

**Not read:** the council replies 02..06, the four refused passes, `crates/c3/src/telemetry/votes/` (to be replaced), the hub's code. The sequences were walked by hand, not by a run.


---

### Findings

- **F02-1** [blocker] `.collab/arena/votes-b.md:137`, `.collab/arena/votes-b.md:144`, `.collab/arena/votes-b.md:139`, `.collab/arena/votes-b.md:78`, `.collab/arena/votes-b.md:69` - Row C7 renames whatever key file is in the telemetry home; it never checks that the file still holds the key that signed the refused request. A process that read key k before a deletion completed, and receives `410 retired` after a new key k2 exists, retires k2 and deletes its cases and account link, although no command of the user asked for that. G5's conclusion is then false for k2's accepted message, and every reply marked under k2 is lost for good (note c). Trigger: State active(k); an allowed sender run S reads k and holds a due message; the user runs `c3 arena --forget` (C4, C5 = 200, key removed); `c3 arena --confirm-github` or a consultation ends (C1 makes k2; C6 or C2/C3 get a link or a message of k2 accepted); then S's POST is answered `410 retired` and S applies C7. Evidence: read-code: C7, column active(k): 'rename to retiring, then C5' - no comparison between the signing key and the key in the file.; read-code: note (e): the state is read from the files only (arena.key.retiring, else arena.key, else none).; read-code: G6 and note (b) let a run that read the key before still send one message and call the refused case harmless.; read-code: H2 on a live voter deletes its cases and account and makes it retired; no row leaves retired.; inferred: ends with a forget signed by k2 that the user did not ask for; k2's accepted message is gone. Verify: In the section 8 model: let a process capture k at 'read key' and pause before POST; run C4, C5, C1 (k2), C6 link; then let it POST and apply C7. Observe that a forget signed by k2 leaves C3. Remedy: C7: rename only when the key file still holds the public key that signed the refused request; otherwise nothing is renamed, the message is dropped and its folder removed. C5: remove the file that holds k by name. Add to section 8: 'a forget is signed only by a key C4 renamed, or that was itself answered retired'.
- **F02-2** [major] `.collab/arena/votes-b.md:34`, `.collab/arena/votes-b.md:44`, `.collab/arena/votes-b.md:60` - The text does not say whether the canonical text - hence the tokens - may change with the rules number, while it binds the canonical text to 'every member the outcome reads' and lets a higher number change the way units are counted. If a higher rules number changes one token of a case, the hub's U holds tokens of two domains, no message can have exactly U, and every case the voter sent before the upgrade is incomplete for good: a re-read does not help and neither does a forget (note c: the old marks are never whole under a new key). Trigger: Cases sent under rules N; the voter upgrades to a build with rules N+1 whose outcome reads a member the old canonical text lacked. Evidence: read-code: A token is an HMAC over the case digest and the canonical text of what the outcome reads; no rules number is in the preimage.; read-code: The number covers the way units are counted and the list of models; a build that changes either has a higher number.; read-code: U is the union of all accepted tokens; the case counts only while a message has exactly U at the highest number.; inferred: U' = U ∪ S is a strict superset of every sent S, so the one(o) branch never fires again. Verify: In the model, let the rules-2 build derive a different token for one event of the same records; after every copy is read by rules 2 and every message delivered, read the hub's state of the case: incomplete, and still incomplete after a forget and a re-read. Remedy: One sentence in section 1: the canonical text is fixed by this page and equal records give equal tokens under every rules number; a later change that must read a member outside it is a new case kind with its own id, and that is named under 'Not promised'.
- **F02-3** [minor] `.collab/arena/votes-b.md:69`, `.collab/arena/votes-b.md:168`, `.collab/arena/votes-b.md:175` - G5 promises that the hub's state is the outcome of the records whenever their message is accepted and no token or higher number was sent before. An earlier accepted message with the same tokens and another outcome (two builds under one rules number, which section 6 names) leaves the case disputed for good with every premise of G5 true. Trigger: m1 = (S, N, o1) accepted; the records give m2 = (S, N, o2) with o1 and o2 different. Evidence: read-code: one(o) joined with one(p), o and p different, is disputed, and disputed absorbs what follows.; read-code: G5 lists two exceptions only: a token the records lack, a higher rules number. Verify: Send two messages with one token set and two outcomes, in either order; read the answer to the second: 200, state disputed. Remedy: Add to G5: 'and no accepted message with these tokens gave another outcome'.
- **F02-4** [minor] `.collab/arena/votes-b.md:79`, `.collab/arena/votes-b.md:130`, `.collab/arena/votes-b.md:18` - G6 says a run that read the key before the deletion may still queue or send one message. By C1 such a run also makes a NEW key and writes a mark when it ends after the deletion completed (state none): a vote signed by a key made after `c3 forget-me` reported success can leave for a consultation that was running during the deletion. Trigger: An allowed consultation is running; the user runs `c3 forget-me` (C4, C5 = 200); the consultation ends; C1 in state none makes k2 and marks the reply; C2 and C3 send. Evidence: read-code: C1, column none: make a key, then as active, write the mark.; read-code: 'allowed' is a property of the run and is read at its start. Verify: Start a consultation with telemetry on, run `c3 forget-me` while it runs, let it end: observe a new arena.key and a mark in its ledger entry. Remedy: C1 makes a key only when the run found none at its start; a run that found a key at its start and none at its end writes no mark and sends nothing (or name it under Not promised 5).
- **F02-5** [minor] `.collab/arena/votes-b.md:134`, `.collab/arena/votes-b.md:91` - C4's none column says 'there is no key and nothing to delete'. With a lost key that is false: the votes sent with it stay at the hub (Not promised 2). Trigger: `c3 arena --forget` after the key file was lost. Evidence: read-code: C4, column none: says there is no key and nothing to delete.; read-code: Not promised 2: the votes sent with a lost key stay at the hub and C3 cannot delete them. Verify: Remove arena.key by hand after a vote was sent, run `c3 arena --forget`, read the output. Remedy: Say: no key here; what a lost key sent stays at the hub (`c3 arena --sent` says so).
- **F02-6** [minor] `.collab/arena/votes-b.md:205`, `.collab/arena/votes-b.md:208` - The after-step checks of section 8 cannot see finding #1. 'The hub's state equals the function of G3 over the accepted set' says nothing once a forget emptied the set, and the fair-end check passes because the next key reads the same copy as not whole and sends an empty snapshot. Trigger: The trace of finding #1 inside the model. Evidence: read-code: The checks cover the G3 function, retired storage, covered outcomes, whole cases and the fair end; none says which key may sign a forget.; inferred: After the spurious forget the next key's snapshot of the same records is empty, which equals the hub's state. Verify: Add the assertion of the remedy and re-run the exploration: the trace of finding #1 must fail it. Remedy: Add: 'a forget is signed only by a key C4 renamed or itself answered retired; a voter that accepted a message is retired only by such a forget'.
- **F02-7** [note] `.collab/arena/votes-b.md:132`, `.collab/arena/votes-b.md:105`, `.collab/arena/stage2-contract.md:3` - 'Refused for good' and 'anything else' are not tied to answers in this text; the status list lived in contract v1, which is not in force. Two implementations retry differently. Trigger: A 400, 401 or 403 answer, or a 429, 502 or 503 answer, to a case message. Evidence: read-code: C3: refused for good - keep it, at most once a day; anything else - keep it.; read-code: Not promised 8 names two causes of a refusal for good, no statuses.; read-code: The contract that listed the statuses is marked not in force. Verify: Ask two implementers which statuses are 'for good' before any code is read. Remedy: Name the statuses in C3: 400, 401, 403 and 409 for good; 429, 502, 503 later, after Retry-After.
- **F02-8** [note] `.collab/arena/votes-b.md:25`, `.collab/arena/votes-b.md:95`, `crates/c3-core/src/arena.rs:186` - Not promised 4 says a renamed task folder leaves the case counting nothing or staying as last sent. The case digest includes the task's name, so under the renamed folder the same replies make a new case id under the same voter and count beside the old one. Trigger: A case that counts; the task folder is renamed; the task is read again. Evidence: read-code: content_digest hashes the task name with the case key.; read-code: The task's name is the directory entry's own spelling.; inferred: Two digests give two case ids C and two token sets for one content. Verify: Rename a task folder whose case counts, run `c3 arena`, compare the new case id in `c3 arena --sent` with the old one. Remedy: Say 'and may count twice under two names', or leave the folder's name out of the case digest.

### Prior findings

_(none)_

## Verdict: ADVISE

ADVISE by the format of this consultation; on the brief's own scale it is HOLD: row C7 must compare the signing key with the key file before it renames, and the text must say whether tokens change with the rules number.

### Blockers

- **F02-1** `.collab/arena/votes-b.md:137`, `.collab/arena/votes-b.md:144`, `.collab/arena/votes-b.md:139`, `.collab/arena/votes-b.md:78`, `.collab/arena/votes-b.md:69` - Row C7 renames whatever key file is in the telemetry home; it never checks that the file still holds the key that signed the refused request. A process that read key k before a deletion completed, and receives `410 retired` after a new key k2 exists, retires k2 and deletes its cases and account link, although no command of the user asked for that. G5's conclusion is then false for k2's accepted message, and every reply marked under k2 is lost for good (note c). Verify: In the section 8 model: let a process capture k at 'read key' and pause before POST; run C4, C5, C1 (k2), C6 link; then let it POST and apply C7. Observe that a forget signed by k2 leaves C3. Remedy: C7: rename only when the key file still holds the public key that signed the refused request; otherwise nothing is renamed, the message is dropped and its folder removed. C5: remove the file that holds k by name. Add to section 8: 'a forget is signed only by a key C4 renamed, or that was itself answered retired'.

### Unproven scenarios

- The merge and the sequences were checked by hand on at most three messages; nothing was run (no shell in this consultation).
- The council replies 02..06 and the 53 findings of the four passes were not read; the mapping in section 7 is unverified.
- Whether a rewrite of sessions.json keeps an unknown 'arena' member through the three-way merge and the JSON writer was not checked; the text does not require it.
- The hub's one-at-a-time step (xelth.com) is outside this repository.
- How long a sender process lives after its run - the window of finding #1 - was not read in the code to be replaced; the text itself allows the window (G6).

### First-run checklist (observable)

_(none)_
