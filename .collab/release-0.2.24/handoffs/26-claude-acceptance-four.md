# Acceptance of release 0.2.24, fourth pass

**Range:** `d513cd6..HEAD` (the patch handed to you; the review records under `.collab/` are left out). This brief stands alone: C3 is a Rust tool with
which one AI coding session asks other models for reviews; 0.2.24 adds **arena votes** - when the coordinator judged the reviewers' findings, a group of
replies to one question becomes a small signed message for a hub (model names, numbers of problems, nothing else), sent with a key (`arena.key`: a seed
line, then its hub), remembered in `arena-votes.json`, deleted by `c3 forget-me`. Contract: `.collab/arena/stage2-contract.md` (section "C3"). Code:
`crates/c3/src/telemetry/votes/{mod,state,plan,key,read}.rs`, `crates/c3-core/src/arena.rs` (`Mark`), `crates/c3/src/telemetry/complaint.rs`
(`forget_with`), `crates/c3/src/cli/telemetry.rs`.

The third pass (`.collab/release-0.2.24/handoffs/20-codex-acceptance-three.md`) ended HOLD with F20-1..11; all eleven hold. They were ever rarer
cases of four kinds, so four mechanisms were REPLACED instead of patched (the rules R1..R8 of the earlier passes stand, as amended here):
- **K1** (F20-1, F20-2, F20-4) The deletion of the votes is one critical section (`forget_begun`): the votes' sender lock (10 s), then the records'
  lock, both held to the end - through the hub's request and the removal here. The key and the records are read ONCE under them and everything is
  decided on that read; records that cannot be read stop it. A second `c3 forget-me` waits for the first. The sender looks at the request
  (`arena-forget-owed`) again immediately before each HTTP request (`send_due_in`), a plan again under the records' lock (`plan_call`).
- **K2** (F20-8) A read is taken only when it has seen every history event already known of each finding: `Mark.seen` (an id per event,
  `event_id`), `older_than` = the other saw an event this one did not, `joined` = union. No time is compared.
- **K3** (F20-5, F20-6, F20-7) A plan that could not be made is kept WHOLE (`Call`, `keep`: a file in `arena-plan-owed/` named by the hash of its
  content, written under a `.tmp-` name and renamed) and made by whoever next holds the records' lock, before its own plan and before any vote
  (`plan_call`, `pick`). A kept plan that does not read holds every vote back (`owed_calls`). After a decision, a case of that task which the read
  does not hold is held back (`CaseState.unread`) until a read of it is taken. The owed-by-time machinery of R5 is gone.
- **K4** (F20-9) A case's id is derived: 16 hex of SHA-256 over the records' salt (`State.salt`) and the case's digest. No state is given or saved
  without a salt (`state::load`); a deletion makes a new one.
- **R6 amended:** the request to delete the votes (`arena-forget-owed`) goes only when the deletion is settled (`Nothing`, `Deleted`, `KeyLost`) - no
  longer when its mark is in the records. Found by the walk test below: records put back from a copy made before an unconfirmed deletion had no mark
  and sent their due vote.
- Small: every question of `c3 forget-me` names the votes and their hub (F20-3, `forget_me_question`); a reference that is no public_ref is refused
  before any question (F20-11); the line for records left at the hub says "where it reads" (F20-10).

**A walk test** (`votes/walk_tests.rs`) now does what the three passes did by thought: random sequences of decisions in two copies of a task's
records, plans (also kept ones), sends, deletions against a hub that fails in three ways (503, no answer, an answer lost after it acted) and damage
(truncated records, records put back from a copy, the key removed or swapped, a kept plan broken). After every step: nothing panics; no request
signed with another key than the records name; one case id per digest and key; no case sent between a deletion not settled and the next settled
one; after `Deleted` the hub holds nothing of that key. Once, at the end of a walk without damage or an open deletion: the hub says what both
copies merged say. It leaves out: waiting cases and
links, more than one task, two processes at once, the hub's 4xx refusals.

**Known and accepted, not findings:** of two copies of a task's records that each hold a decision the other lacks, the one read first stands until
one copy holds both; two events of one finding equal in time, status, model, severity, link and note count as one; a kept plan that does not read
holds every vote back until its file is removed by hand or `c3 forget-me` ran; a process killed between a failed plan and the writing of its kept
file loses that plan, and a holder of the records' lock that listed the kept plans before a timed-out plan wrote its file does not make it (it
needs a holder for over 2 s that is not the deletion; handoff 22, F22-4); a request already on its way when a deletion is asked for ends, and the
deletion waits up to 10 s for it; a telemetry home put back WHOLE (key and records) from a copy made before a deletion is that earlier installation
again; a request file that cannot be removed after a confirmed deletion keeps the votes back until the next `c3 forget-me`; if the hub itself moves
to another address every installation's votes stop until `c3 forget-me`; a crash between writing a new key and its records needs one
`c3 forget-me`; a request that timed out here may still reach the hub; a key file whose seed reads and whose hub line is lost counts as a lost key;
with the records gone only the key names the hub; the sum guards against damage, not against a deliberate edit; votes without a GitHub account can
be mass-produced; the judge can be wrong; the hub is another repository; macOS is not supported; no released version wrote the vote records.

**Verified:** six tests ran red on `fe08d5d` (F20-5..10); tests for K1, K2, F20-3, F22-1, F22-2 written with the change; the walk's reproduction ran
red on `095e630`; 900 walks of 40 steps clean on this tree; 1419 + 329 library tests, the telemetry and arena command tests, fmt, clippy
`-D warnings`. No test: the sender's look before a request, the refusal of a bad reference, `c3 arena --sent` without records. Two cheap reviews of
the mechanisms (handoffs 22 GLM: ACCEPT, 23 Muse) and one of the last delta (handoff 27, Muse: ACCEPT; GLM's run of it, handoff 25, died without an answer). This pass runs from the candidate itself.

**Please answer:**
1. Is each of F20-1..11 really closed, or only moved?
2. Do K1..K4 and the amended R6 hold on every path: is there a sequence of decisions, links, worktrees, two processes, failed writes, lost, damaged,
   swapped or restored files, or deletions in which a vote is wrong, doubled, sent although held back or after a deletion was asked for, held back
   for good in an ordinary course, or stays at the hub although `c3 forget-me` ended with exit 0?
3. Is anything in README, CHANGELOG, the contract or `plugin/skills/` untrue about this?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 700 words.
