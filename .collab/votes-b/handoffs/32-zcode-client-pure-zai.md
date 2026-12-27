# Handoff 32 - GLM (zcode): client-pure-zai

Date: 2026-12-20 11:51 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 803a333a-139e-42c6-b787-4f35a073ab25.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-d8f446901ffa42e38f0a5ed537ca3e98.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-62150fa335364b0ba20123563ccec128` of HEAD 5a8d8c99e337a2cdc594c8148002869f66d1c97e (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_75895908-77ca-4046-a6d4-589000c38362` (source: events).
Brief: `.collab/votes-b/handoffs/31-claude-client-pure-reading.md` (sha256 b0d438a22bd3). Reviewed: 5a8d8c9, base 5a8d8c99e337a2cdc594c8148002869f66d1c97e, tree sha256 78b554508bb9, 0 changed files.
Bridge outcome: usable reply. Wall time: 2046.3 s. Tokens: in 7692566 (cached 7424128), out 103653, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The pure functions agree with the frozen text and rulings R11-R37 on every input I could trace; what remains are two minor sentence-level mismatches between the page and the code (K11 against R38, K5/K9/K13 against the rows). Findings: 0 blocker, 0 major, 2 minor, 2 note (F32-1..F32-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/32-zcode-client-pure-zai.reply.json`.
Raw event stream: `handoffs/32-zcode-client-pure-zai.events.jsonl`.
Verbatim reply follows.

---

## Verdict

**ACCEPT** - no counterexample in the pure functions and no new D; two minor places where the page and the code disagree (findings #1, #2) and two notes (#3, #4).

## 1. Counterexample - none found

Read: `words.rs`, `canon.rs`, `cases.rs`, `rows.rs` (all but the test modules) and stage 1's `ReplyRecord`, `case_groups`, `used_finding_indexes`, `task_cases`, `case_vote`, `Finding::replay` / `replayed` / `with_unrecorded_link` and the mutators.

- **Not whole:** `sent_outcome` answers the empty outcome before it asks `case_vote` (`cases.rs:597`); whole is judged over every eligible reply of the group.
- **Not mine, contested and decided:** `snapshot` asks the three in order (`cases.rs:641`).
- **Key not usable, or after `retire`:** `c0` sends only under an active, usable key; a retiring read gives `c5` alone, a not-usable key nothing (`rows.rs:683`). `c1e` marks only when the active key is the remembered one.
- **An answer that loses a message:** a new due time goes only into a queued file without `.ok`; a gone file is `Keep`; `410` goes to C7 whatever became of the file (`rows.rs:836`). The signature is not checked locally (`rows.rs:548`).
- **C4 zero with a key file left:** `EndZero` only from `KeyView::None` - both names absent, under the lock (`rows.rs:175`, `:894`).
- **Two machines:** every token input is a function of the bytes (`str::trim`, the integer's decimal, the length-prefixed `F`); `Tables` equals `reviewer_class` on an empty published set, line by line.

## 2. Stage 1

No count changes for records this build writes. The order (`n`, `consult_id`) matters only where the first reply of a model counts (`arena.rs:543`) - two replies with one `n`. Each mutator (`findings.rs:189-346`) appends the event `replay` reads, so status and judged severity reproduce. The wider evidence (cut links) moves `decided` and `marks`, not units.

One class does not reproduce its members: the pre-0.2.24 stored `same_as` without an event (R38). There table and snapshot part ways - finding #1.

## 3. The page

- **#1 (M, minor)** K11 says "for the snapshot and the local table alike". The table follows a stored link no event names (`c3/src/arena.rs:253`), the snapshot does not (`cases.rs:478`). R38's "older than any mark" describes today's records, not the function.
- **#2 (M, minor)** K5 removes "every folder of another voter" without R27's qualifier; no K-sentence says C2 removes the queued half of a pair (E10); K13 omits R28.
- **#3 (U, note)** A failed end-read costs the mark for good; the page says "no mark", not that the loss is permanent.
- **#4 (note)** K21's "never printed, logged" has no falsifier among its instruments; the shape list lacks `Snapshot::Refused`; `lib.rs` cites R1-R24 and K1-K24.
- **Ruling I would class D: R15.** Section 1's `allowed` has three conditions; R15 is a fourth in effect. It only withholds, but a reply of such a run leaves its case not whole for good. Keep it and word it as a condition. R13 and R23 only reduce what leaves.

## Not read

No shell here: no `git diff`, no test run; agreement at HEAD is taken from `state.md`. Not read: the tests' bodies and the vectors' JSON (READMEs only), the contract's sections 6 and 9-11, the generator, the `crates/c3` edge modules.

## Requested checks

- **RC1** (finding #1), repository root, workspace-write, 3 min: `cargo test -p c3-core --lib a_link_no_event_names_counts_for_the_local_table_only`. Settled if it passes: with the patch the table counts a stored link no event names, against `ledger2`'s `r21` vectors for `read_task`.
- **RC2**, repository root, read-only, 1 min: `git show --stat --oneline 5a8d8c9 -- crates/c3-core`. Settled if only `arena.rs` and `findings.rs` changed; another file is one I did not read.
- **RC3**, repository root, workspace-write, 5 min: `cargo test -p c3-votes-client --all-features`. Settled if green at HEAD.

---

### Findings

- **F32-1** [minor] `docs/votes-client.md:53`, `crates/c3/src/arena.rs:253`, `crates/c3-core/src/findings.rs:454`, `crates/c3-votes-client/src/cases.rs:478`, `.collab/votes-b/state.md:321` - K11 says stage 1 replays status, judged severity and link from the history 'for the snapshot and the local table alike', the history winning over stored members. The local table's loader gives every finding its stored link as a last event when no event names a link (R38, Finding::with_unrecorded_link), while cases::read_task builds its typed findings from the raw JSON without it. On such a record the table follows the link (canonical_of reaches the linked finding and its status counts) and the sent outcome does not (the finding is its own canonical). R38's reason - such a case is older than any mark, so it is never sent - is a property of the records measured, not of the function: a new finding linked by an event to one of those old findings makes the old one evidence of a case all of whose replies can be marked, and then the table's count and the vote sent differ. Class M. Trigger: findings.json with F01-1 (judged major) and F02-1 (unjudged) where F02-1 stores same_as "F01-1" and has no link event; two replies of two models, one naming F02-1. Table: F02-1's player has a proven unit. Snapshot: no unit, F02-1 waits. For a case that is sent: a third, marked reply whose own finding carries a link event naming F02-1. Evidence: read-code: K11: 'Stage 1 - for the snapshot and the local table alike - ... replays status, judged severity and link from the history as R21 says (it wins over stored members)'.; read-code: The local table's loader maps every finding through Finding::with_unrecorded_link before task_cases - 'links that builds before 0.2.24 stored without an event (ruling R38; this table only)'.; read-code: with_unrecorded_link pushes a last history event that carries the stored same_as when no event names a link; its doc says 'the votes read the history alone'.; read-code: read_task builds the typed findings from the raw JSON (serde_json::from_value::<FindingsFile>) and hands them, unpatched, to used_finding_indexes and task_cases.; read-code: canonical_of walks the finding's same_as (after replay); a player's proven and refuted sets are those of the canonical finding, so following the link or not changes the units.; inferred: The 76 findings and 15 groups measured are all older than any mark; nothing in the functions keeps a later, marked reply from reaching one of them through a link event. Verify: In a c3-core unit test: the two findings and two replies above; call task_cases plainly and again after .map(Finding::with_unrecorded_link). The claim holds if the two case_vote results differ in units, and if cases::read_task on the same JSON gives the plain one. Remedy: K11 names R38: the local table also counts a stored link that no event names, the votes read the history alone, so on such a record the table and the sent outcome differ. Or drop the loader's patch and let the old links stay uncounted in the table too, as the frozen text's 'the history wins' says.
- **F32-2** [minor] `docs/votes-client.md:29`, `docs/votes-client.md:44`, `docs/votes-client.md:61`, `docs/votes-client.md:33`, `crates/c3-votes-client/src/rows.rs:683`, `crates/c3-votes-client/src/rows.rs:413`, `crates/c3-votes-client/src/rows.rs:738` - Three K-sentences do not match the rows. (a) K5 says 'A sender removes' the files that do not read and 'every folder of another voter than the active key's', with no R27 qualifier; c0 removes nothing when the read is a retiring key or an active key that is not usable. (b) No K-sentence says that C2 removes the queued <name> of a pair: K5 gives the pair to 'A sender' alone and K6 says C2 removes only .ok files, never a queued file (of pruning), while c2_write answers RemoveQueued when both are there - the frozen text's E10 ('whichever sender or C2 finds the pair'). (c) K13 names the stops after no-answer, 503 and 429, not the stop after a 410 (R28; stops). Class M. Trigger: (a) State retiring and a folder of another voter under arena-msg/: K5 as worded predicts removal; c0 gives an empty plan with c5 set. (b) C2 with a snapshot, <name> and <name>.ok both there: the code removes the queued file; K9 predicts no change. (c) A 410 answered to the first due message: the code sends no further case message in that run; K13 does not say so. Evidence: read-code: K5: 'A sender removes a file that does not read so ... every folder of another voter than the active key's; a queued <name> beside <name>.ok.' Sources: section 4, E10, R33 - R27 is not cited.; read-code: c0: KeyView::Retiring(k) sets only c5; an Active view that is not usable returns the empty plan; the removals of folders and files happen only under None, or Active and usable.; read-code: R27: with a retiring key, or an active key that is not usable, the sender removes nothing.; read-code: K6: C2's pruning removes .ok files only, 'never a queued file'. K9: writes <name> 'unless <name> or <name>.ok is there' - no word on the pair.; read-code: c2_write answers C2Write::RemoveQueued for (queued, ok) = (true, true) under a usable key with a snapshot.; read-code: (E10) When both <name> and <name>.ok are there, the .ok stands: whichever sender or C2 finds the pair removes the queued one, unsent.; read-code: stops answers Stop for a 410 (R28); K13 lists only no-answer, 503 and 429. Verify: Read the c0 vectors of crates/c3-votes-client/vectors/rows.json whose view is Retiring: remove_folders is empty; and the c2_write vectors with queued and ok both true: RemoveQueued. Remedy: K5: 'A sender whose read is none, or active and usable, removes ... (R27)'. K9: add 'both <name> and <name>.ok there: the .ok stands and C2 removes the queued one, unsent (E10)'. K13: add 'and after a 410 (R28)'.
- **F32-3** [note] `docs/votes-client.md:26`, `docs/votes-client.md:40` - A consultation whose end-read fails (the lock not got, a key file that holds no key or cannot be read) gets no mark, and - a mark is written once and a reply is never changed - never gets one: every case that reply belongs to is not whole for good, an empty outcome at the hub. The page says 'no mark' and that C2 'says so once'; it does not say that this loss is permanent, and K8's 'else ... no mark' reads like a delay. Class U: the consequence one layer down is not spelled out. The frozen text (E1) says the same, so this is not a counterexample. Trigger: Two c3 consult runs ending within the lock's wait of each other, or arena.key held by another program on Windows at a consultation's end. Evidence: read-code: c1e gives Mark only for (Some(r), Active(k)) with r == k; a Failed or NoKey end-read gives NoMark.; read-code: K4 lists 'no mark' among the results of a failed step; K8: 'A mark is never changed'.; read-code: (E1): a failed read - 'a consultation gets no mark, a sender does nothing, and C2 makes no snapshot and says so once - the next read of the task makes them'. Only the snapshot is remade.; inferred: whole needs every reply marked; an unmarked reply makes the outcome of every case it belongs to the empty one. Verify: With the edge built: hold arena.key.lock from another process while a consultation ends, release it, run c3 arena; the reply stays unmarked and its case shows not whole after a later consultation joins it. Remedy: One sentence on the page (K4 or 'Found here'): a consultation whose end-read failed is unmarked for good; its cases never count with players.
- **F32-4** [note] `docs/votes-client.md:92`, `docs/votes-client.md:111`, `crates/c3-votes-client/src/cases.rs:445`, `crates/c3-votes-client/src/lib.rs:4` - Page and crate documents are stale or unfalsifiable in three small places. (a) K21's 'the seed is never printed, logged or in a Debug' - its falsifiers (captured bodies, a Debug unit test) cannot see a printed or logged seed. (b) The shape list names 'snapshot -> NotMine | NotContested | NotDecided | Message(CaseMessage)'; the code has a fifth result, Snapshot::Refused (a rules number of 0 or no token - unreachable while RULES is 1 and a mine case has a reply token). (c) lib.rs cites 'R1-R24' and 'K1-K24'; the page has K1-K23 and the rulings run to R38. Trigger: None (documents). Evidence: read-code: K21: 'the seed is never printed, logged or in a Debug' with the falsifier '[I: every captured body decodes as one of the forms; unit on Debug]'.; read-code: The shape list of cases: 'snapshot -> NotMine | NotContested | NotDecided | Message(CaseMessage)'.; read-code: Snapshot has the variant Refused(PayloadError), returned for the errors that are not the limit ones.; read-code: The crate doc cites 'R1-R24' and 'the obligations K1-K24'. Verify: grep -n "K1-K24\|R1-R24" crates/c3-votes-client/src/lib.rs from the repository root shows the two stale ranges. Remedy: K21's falsifier: the run's output and the telemetry log are searched for the seed's and mac's hex. Add Refused to the shape list or say why it cannot occur. Update the crate doc.

### Prior findings

_(none)_

## Verdict: ACCEPT

The pure functions agree with the frozen text and rulings R11-R37 on every input I could trace; what remains are two minor sentence-level mismatches between the page and the code (K11 against R38, K5/K9/K13 against the rows).

### Blockers

_(none)_

### Unproven scenarios

- Not run: the client's tests and vectors (no shell in this consultation). That code and vectors agree at HEAD is taken from .collab/votes-b/state.md, not observed.
- No git diff: stage 1 was read as it stands, not as a change. A change in this commit outside arena.rs and findings.rs (the ledger writer, LocalIdentity, unify_names) would not have been seen - RC2.
- Writers before 0.2.24 other than the unrecorded link - a stored status or a judged severity without its event - and how a join of two copies orders two histories: whether the joined stored members equal the replay of the joined history. R38's measurement covers one machine.
- Whether serde_json reaches c3-votes-client without arbitrary_precision: reasoned equal for R20's spellings (3.0, 1e2, -0 and 2^64 read empty either way), not checked.
- The edge is not built: that read_task gets the file's JSON and never the table's patched findings (a patched event would be digested into a token no file holds); that the mark is a top-level arena member of the entry (canon reads entry.get("arena")); that retire and drop act on a read taken under the lock at that moment.
- No model search has run on rows (the ClientRows adapter is not written): the rows rest on rows.json, answers.json and the unit tests alone.

### First-run checklist (observable)

_(none)_
