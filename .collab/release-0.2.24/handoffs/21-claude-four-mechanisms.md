# Diff review: four mechanisms replaced after the third acceptance pass (release 0.2.24)

**Range:** `fe08d5d..HEAD` (the patch handed to you). C3 is a Rust tool with which one AI coding session asks other models for reviews. 0.2.24 adds
**arena votes**: a group of judged replies to one question becomes a small signed message for a hub; sent with a key (`arena.key`), remembered in
`arena-votes.json`, deleted by `c3 forget-me`. Contract: `.collab/arena/stage2-contract.md` (section "C3"). Code: `crates/c3/src/telemetry/votes/{mod,plan,state}.rs`,
`crates/c3-core/src/arena.rs` (`Mark`), `crates/c3/src/cli/telemetry.rs`.

The third acceptance pass (`handoffs/20-codex-acceptance-three.md`) ended HOLD with F20-1..11; all hold. Instead of eleven patches four mechanisms were replaced:
- **K1** (F20-1, F20-2, F20-4) The deletion of the votes is one critical section (`forget_begun`): the votes' sender lock first, then the records' lock,
  both held to the end - through the hub's request and the removal. The key and the records are read ONCE under them; a records file that cannot be
  read stops it. The sender looks at the request (`arena-forget-owed`) again immediately before each HTTP request (`send_due_in`).
- **K2** (F20-8) A read is taken only when it has seen every history event already known of each finding: `Mark.seen` (an id per event, `event_id`),
  `older_than` = the other saw an event this one did not, `joined` = union; `grown` joins. No time is compared any more.
- **K3** (F20-5, F20-6, F20-7) A plan that could not be made is kept WHOLE (`Call`, `keep`: a file in `arena-plan-owed/` named by the hash of its
  content, written under a `.tmp-` name and renamed) and made by whoever next holds the records' lock, before its own plan and before any vote
  (`plan_call`, `pick`). A kept plan that does not read holds every vote back (`owed_calls`). After a decision, a case of that task which the read
  does not hold is held back (`CaseState.unread`) until a read of it is taken. The owed-by-time machinery is gone.
- **K4** (F20-9) A case's id is derived: 16 hex of SHA-256 over the records' salt (`State.salt`) and the case's digest.
- Small: the question with a reference always names the votes (F20-3, `forget_me_question`); a reference that is no public_ref is refused before
  any question (F20-11); the status line for records left at the hub says "where it reads" (F20-10).

**Known and accepted, not findings:** of two copies of a task's records that each hold a decision the other lacks, the one read first stands until
one copy holds both; two events of one finding with the same time, status, model, severity, link and note count as one; a kept plan that does not
read holds every vote back until its file is removed by hand; a process killed between a failed plan and the writing of its kept file loses that
plan; a request already on its way when a deletion is asked for ends, and the deletion waits up to 10 s for it; the sender's check before a
request has no test; no released version wrote the vote records, so no older format is read; the hub is another repository.

**Please answer:**
1. Does each of K1..K4 do what it says on every path? Look for: a path of the deletion that still acts on something read outside the locks, or leaves
   a lock held, or can deadlock with the sender or a plan; a read that is taken although it lacks a known event, or never taken although it holds
   all of them; a kept plan that is lost, made twice with a different result, or never made; a case whose id can differ between two plans.
2. Did the replacement break something that worked: a vote that is now held back for good in an ordinary course (one worktree, no failure), a first
   vote that cannot bind, a deletion that cannot end, a `c3 arena` line that is wrong?
3. Is a changed sentence of README, CHANGELOG or the contract untrue?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 500 words.
