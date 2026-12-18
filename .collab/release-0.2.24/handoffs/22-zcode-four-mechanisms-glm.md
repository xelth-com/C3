# Handoff 22 - GLM (zcode): four-mechanisms-glm

Date: 2026-12-18 17:17 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: e283c82c-646b-4764-b626-3a5d82ddde76.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-fdefbb19ab7e45baa1bc76e6d5c22f0e.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-ca76018ac9134b52a9ba7a99903347e4` of HEAD 095e630f97e331cbae1a1119ff4998c17a061c57 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_00e33caa-5562-4f6d-9779-fd559614491e` (source: events).
Brief: `.collab/release-0.2.24/handoffs/21-claude-four-mechanisms.md` (sha256 5659a8ea490c). Reviewed: 095e630, base 095e630f97e331cbae1a1119ff4998c17a061c57, tree sha256 e0763982d6d9, 0 changed files.
WARNING: the main working tree changed during the review (fingerprint before/after differ); the reviewer read its throwaway worktree, not the live tree.
Bridge outcome: usable reply. Wall time: 1469.9 s. Tokens: in 5726990 (cached 5445248), out 88337, reasoning 0.
Engine turns: 1.
Warnings: the main working tree changed during the run (3 files: crates/c3/src/telemetry/votes/mod.rs, crates/c3/src/telemetry/votes/tests.rs, crates/c3/src/telemetry/votes/walk_tests.rs) - the reviewer ran in a throwaway worktree, the change is not the reviewer's.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - K1–K4 do what the brief says on every path I traced; what remains is one rare salt-less copy window and sentences that overstate, none on an ordinary path. Findings: 0 blocker, 0 major, 1 minor, 5 note (F22-1..F22-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/22-zcode-four-mechanisms-glm.reply.json`.
Raw event stream: `handoffs/22-zcode-four-mechanisms-glm.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** K1–K4 do what the brief says on every path I traced. What remains is one rare window and wording that overstates; nothing on an ordinary path.

### 1. K1–K4 on every path
- **K1** (`forget_begun`, `votes/mod.rs:947-1151`): sender lock, then the records' lock, both dropped on every return; no callee takes a lock or reads the key or the records again. Sender, `pick` and the GitHub link use the same order; the events' flush takes these locks after its own, the forget takes the events' locks after these. No inversion. A plan that meets the hub's request waits 2 s and is kept.
- **K2** (`plan.rs:134-166`, `arena.rs:237-256`): `behind` compares `seen` sets only; `grown` and `take` join. History is append-only outside tests (the backfill stamps rating marks only), so ids are stable. No read is taken without a known event, none refused while holding all.
- **K3** (`plan_call`, `pick`): kept calls are made first, saved, then removed, under the lock. Only `deletion_blocks` and a pending `forget` drop a call, both while nothing is sent and before the records are emptied. Edges in finding 4.
- **K4**: one salt per records, saved with the case it names; one window left (finding 1).

### 2. What could have broken
- **Held back for good, one worktree:** no. `unread` needs a case of the task missing from the read; `read_task` returns every group and nothing prunes the ledger. Diverged copies hold, as accepted.
- **First vote:** state, salt and key are made under the lock (`plan_call`, `bind`); unchanged.
- **Deletion that cannot end:** every wait is bounded (10 s, 5 s, 8 s); an unreadable records file stops it, as before.
- **`c3 arena` lines:** `counts` uses `due_votes`, which leaves `unread` out, and the held-back line gives that number. One gap (finding 3).

### 3. Sentences
No changed sentence misstates a mechanism. Three overstate (findings 1, 2, 6): 'always has the same id'; 'no vote is made or planned from then on' (a plan in flight can save within 2 s, a request on its way still ends); the unchanged 'made or sent' and 'is older'.

### Findings
1 (minor): a state saved by `--confirm-github` holds no salt, so a restored copy gives a voted case a second id. 2-6 (notes): `plan_call` skips the under-lock check of `arena-forget-owed`; `--sent` without records skips the kept-plan lines; the kept file is written after the lock and a failed removal is ignored; K2's last assertion passes taken or refused; stale 'older' wording.

### Not read
`tests.rs` 1-2280, `send.rs`, the body of `key.rs`, `c3-cli` tests, the hub. Nothing was run.

### Requested checks
- **RC1** (findings 4, 5) - repository root, workspace-write for `target/`: `cargo clippy -p c3 --all-targets -- -D warnings && cargo test -p c3 votes`. No warning and every test passing settles that the code is as read. Budget: one build, 20 min.
- **RC2** (finding 1) - `crates/c3/src/telemetry/votes/tests.rs`, workspace-write: `let d = temp("saltless"); keyed(&d, BASE); let copy = fs::read(state::state_path(&d)).unwrap();`, plan `d1` as `Counted(outcome(&[1]))`, keep its id, write `copy` back, plan again. Different ids settle it. Budget: 10 min plus the build.

---

### Findings

- **F22-1** [minor] `crates/c3/src/telemetry/votes/mod.rs:199`, `crates/c3/src/telemetry/votes/mod.rs:1600`, `README.md:606`, `CHANGELOG.md:24` - K4 derives a case id from State.salt, but the salt is made only in `apply` (the first plan). `c3 arena --confirm-github` saves a bound state (voter, hub, key) with no salt. A copy of arena-votes.json taken then and put back later gets a new salt at its next plan, so a case voted before the copy was put back - a case the copy does not hold - is created under a second id of the same voter: the F20-9 situation. README and CHANGELOG say 'the same case always has the same id (also in records put back from a copy)', which is untrue for that window (and, by design, after a deletion). Trigger: `c3 arena --confirm-github`; copy arena-votes.json; a plan sends case X; the copy is written back; `c3 arena` plans X again. Evidence: read-code: `apply` is the only place s.salt is set (`if s.salt.is_empty() { s.salt = key::random_hex16(); }`); `case_id` is sha256(salt, digest)[..16].; read-code: `link_and_wait`'s `bound`: `bind` sets voter and hub, makes the key, `state::save(dir, &s)` - no salt is made before the save.; read-code: `salt` defaults to empty and is skipped when empty.; read-code: 'the same case always has the same id (also in records put back from a copy)'. Verify: Run RC2: `keyed()` (which is `bind` + save) leaves a state with no salt; after a plan sent d1 under one salt, putting that copy back and planning d1 again must give the same id - it gives another. Remedy: Make the salt wherever a state is first saved bound: in `bind`, before the caller's save, `if s.salt.is_empty() { s.salt = key::random_hex16(); }`. Keep the sentence, or add 'within records that keep their salt'.
- **F22-2** [note] `crates/c3/src/telemetry/votes/mod.rs:339`, `crates/c3/src/telemetry/votes/mod.rs:348`, `README.md:649`, `CHANGELOG.md:52`, `.collab/arena/stage2-contract.md:100`, `.collab/arena/stage2-contract.md:111` - `plan_call` checks `deletion_blocks` once, before it waits for the records' lock, and never looks at arena-forget-owed again (unlike `pick`). A plan that passed the check can therefore still save a revision up to 2 s after the request was recorded: README 'from then on no vote is made or started' and the contract's 'nothing is planned' overstate. CHANGELOG 52 (an unchanged context line of the patch) and the contract's line 111 still say 'no vote is made or sent', which the patch's own new NotBegun line contradicts (a request on its way ends). Harmless: the sender never starts such a vote, and K1's single read under the locks takes it into the deletion. Trigger: `c3 findings --status` waits up to 2 s for the records' lock while `c3 forget-me` writes arena-forget-owed; the plan then gets the lock. Evidence: read-code: `deletion_blocks` at the top; then lock, load, owed_calls, apply, save - no `forget_owed` check.; read-code: `pick` re-checks `forget_owed(dir)` under the lock.; read-code: The four sentences as quoted in the claim. Verify: A test that holds arena-votes.lock, starts `plan_in` of a revision in a thread, writes arena-forget-owed while it waits, then frees the lock: the state changes although the request is recorded. Remedy: In `plan_call`, after the lock is taken, return the `deletion_blocks` refusal again (as `pick` does); align the four sentences to 'no vote is started; one on its way ends'.
- **F22-3** [note] `crates/c3/src/telemetry/votes/mod.rs:1375`, `crates/c3/src/telemetry/votes/mod.rs:1410`, `.collab/arena/stage2-contract.md:98` - `c3 arena --sent` prints 'no arena vote is recorded' and returns when there is no arena-votes.json, before it reaches the lines that name kept plans. With a kept plan and no records it names neither the plan nor arena-plan-owed/, although the contract says 'the lines name it'. `c3 arena` and `c3 telemetry --status` do name it. Trigger: A first-ever plan fails on the records' lock (kept), then `c3 arena --sent` runs before any state is written. Evidence: read-code: `forget_owed_line` is printed, then `state::peek` -> `Ok(None)` prints the 'no arena vote is recorded' line and returns 0.; read-code: The kept-plan lines come after that match. Verify: In a telemetry home with one file in arena-plan-owed/ and no arena-votes.json, `c3 arena --sent` prints no line that names the kept plan or the directory. Remedy: Move the kept-plan lines of `print_sent` above the `state::peek` match.
- **F22-4** [note] `crates/c3/src/telemetry/votes/mod.rs:348`, `crates/c3/src/telemetry/votes/mod.rs:219`, `crates/c3/src/telemetry/votes/mod.rs:617`, `crates/c3/src/telemetry/votes/mod.rs:298` - A plan that could not get the records' lock writes its kept file only after it gave up waiting, without the lock. A holder that listed arena-plan-owed/ before the file lands (the sender in `pick`, between `owed_calls` and its choice of a vote) does not make it and can still send the vote that plan was to change - 'no vote goes before it was made' does not hold for that holder. It needs a holder of the records' lock for more than 2 s that is not the deletion; C3's own holders are shorter, so the window is not reachable without an outside program. Also `owed_made` ignores a failed removal: the call is made again - idempotent for its read, but a `decided` call then marks as unread a case that was read in between (held until its next read). Trigger: An outside process holds arena-votes.lock for over 2 s and lets go while a plan of a withdrawal times out and a sender is inside `pick`. Evidence: read-code: `state::lock(dir, PLAN_WAIT).map_err(|why| owe(dir, call, why))?` - `keep` runs after the failed lock attempt.; read-code: `pick` lists `owed_calls`, saves, then goes on to choose a due vote.; read-code: `owed_made`: `let _ = fs::remove_file(p);`.; inferred: Only `forget_begun` holds the records' lock for seconds (and sends nothing); `link_and_wait`, plans and `pick` hold it for milliseconds. Verify: A test holds arena-votes.lock for 2.5 s from a second thread while `plan_in` of a withdrawal times out, with a sender already past `owed_calls` in `pick`: the sender posts the vote. Remedy: Not needed for acceptance. Optionally have `pick` list `owed_calls` again right before `post`, and log a removal that fails in `owed_made`.
- **F22-5** [note] `crates/c3/src/telemetry/votes/tests.rs:2644` - The last step of `a_later_status_in_a_copy_that_missed_a_withdrawal_brings_nothing_back` plans the copy that holds both events and asserts `units(&d) == None` - the same value as the assertion before it. That copy has no judged severity, so the case stays withdrawn whether the read was taken or refused. K2's positive branch at plan level (a joined copy is taken and its outcome revises the case) is proven only by the `Mark::joined` unit test. Trigger: Any change that makes `behind` refuse the union copy leaves the test green. Evidence: read-code: `both` is `taken_back` plus a wontfix event; `units` (tests.rs:1177-1181) is None for a withdrawn case; asserted None before and after. Verify: Make the union copy judge a severity at t3 as well and assert that the case counts again (a revision is made): the test as written cannot tell taken from refused. Remedy: Give the union copy an outcome different from the recorded one and assert on the case's votes or `known.marks`.
- **F22-6** [note] `CHANGELOG.md:34`, `crates/c3/src/telemetry/votes/plan.rs:8` - Two unchanged sentences still describe the old rule: CHANGELOG 34 '(another worktree: a reply is missing, or the decision on one finding is older)' and the module doc of plan.rs, 'of every finding a decision not older'. Under K2 a read is behind when its folder lacks an event that was seen, whatever the times. Trigger: Reading the CHANGELOG or the module doc against `Mark::older_than`. Evidence: read-code: `older_than` is `!other.seen.is_subset(&self.seen)`; no time is compared.; read-code: The two sentences as quoted. Verify: Read both sentences next to `Mark::older_than`. Remedy: 'has not seen an event that was seen' instead of 'older' in both.

### Prior findings

_(none)_

## Verdict: ACCEPT

K1–K4 do what the brief says on every path I traced; what remains is one rare salt-less copy window and sentences that overstate, none on an ordinary path.

### Blockers

_(none)_

### Unproven scenarios

- The patch compiles and `cargo test -p c3 votes` passes: nothing was run (RC1).
- The sender ending on arena-forget-owed under a real concurrent flush: only the lock side is tested; the check before `post` has no test (accepted in the brief).
- What the hub does with an id it already holds for a case created under a new salt (K4): the hub is another repository.
- The size of arena-votes.json and of kept plans for a large task now that every mark carries a `seen` set: not measured.
- That `fs::rename` replaces an existing kept file of the same name on Windows: assumed from std, not run.

### First-run checklist (observable)

_(none)_
