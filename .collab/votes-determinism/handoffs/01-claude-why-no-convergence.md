# Handoff 01 - Claude: four acceptance passes, no convergence - what are we doing wrong?

Date: 2026-12-18. Base commit: `f1beb42` (branch `release/0.2.24`). This brief stands alone.

## Question

A feature of about 4 100 lines has been refused four times by the same strong reviewer, each time with a new dozen of valid findings. The operator
asks: **what are we doing wrong, and how do we make this deterministic** - a design whose correctness can be decided, and an acceptance that can end?
We are about to choose between hardening further and replacing the design; both cost days if chosen wrongly.

## The feature

C3 is a Rust CLI with which one AI coding session asks other models for reviews. Release 0.2.24 adds **arena votes**: when the coordinator has judged
the reviewers' findings of one question, that group becomes a small signed message for a hub we run (model names and counts of problems, nothing
else), so the hub can rank models by same-question outcomes. A vote changes when a judgment changes; `c3 forget-me` deletes everything at the hub.
The voter is a local key (`arena.key`), pseudonymous; telemetry is on by default with an off switch. One telemetry home per user serves many
repositories and several worktrees of one repository (copies of the same task records that can differ). Contract:
`.collab/arena/stage2-contract.md`. Code: `crates/c3/src/telemetry/votes/` (`mod.rs` 1762 lines, `state.rs`, `plan.rs`, `key.rs`, `read.rs`, `send.rs`;
tests 2 775 lines, a random-walk test 1 093 lines).

## How it works today (the design under question)

The CLIENT enforces the invariants with mutable local state: `arena-votes.json` (per case: a stored id, the newest outcome, "what is known of the
case" as sets of seen history events, numbered revisions with attempts and answers, random due times within 24 h), the key file, a lock-free file
that records a deletion asked for, a directory of plans that could not be made, a sender lock and a records lock. The hub is simple: per voter and
case it keeps the highest revision; `409 stale` tells the client the number it holds; `forget` deletes the voter and its cases.

## What happened

- Acceptance passes by one reviewer (GPT-6.3 Astra), all HOLD, all findings valid on inspection: pass 1: 16, pass 2: 13, pass 3: 11, pass 4: 15
  (`.collab/release-0.2.24/handoffs/02-*`, `13-*`, `20-*`, `28-*`; the fourth is the one to read).
- Between passes we first patched case by case, then named rules (R1-R8), then replaced mechanisms (K1-K4): about 4 700 lines changed between the
  first and the fourth pass. Cheaper reviewers (two per round) accepted each round. Unit tests were green every time.
- A random-walk test written before pass 4 (random plans, sends, deletions, failing hub, damaged / put-back / swapped files; six invariants) found
  one real defect by itself that no reviewer had seen.
- Pass 4 by kind: about six ordinary-path defects (e.g. on Windows `--task T` and `--task t` give one case two ids; a deletion with only a kept
  plan leaves no trace; bytes that are not UTF-8 loop); three need records put back from a copy or a swapped key; four need a process frozen
  between two instructions while another runs; two are about worktree copies that went different ways.
- The question put to the acceptor each time: "is there ANY sequence of decisions, links, worktrees, two processes, failed writes, lost, damaged,
  swapped or restored files, or deletions in which a vote is wrong, doubled, sent after a deletion was asked for, or stays at the hub although
  `c3 forget-me` ended with exit 0?"

## The coordinator's own diagnosis (challenge it)

1. The invariants live in a multi-file, multi-process state machine on the client; every pair of steps is a new state under a crash, a restore or
   a second process, and the files can be changed from outside. The space has no end, so the question above has no last answer.
2. The design was never shown to anyone before it was code; the tests encode the author's own list of sequences.
3. The acceptance question is unbounded: no written guarantee and no threat model say what is OUT of scope.

## Alternatives weighed

A. **Keep the design, harden once more, bound the promise.** Six more rules (a counter that makes put-back records unreadable; a hub that is
   ahead holds the case; the deletion's request removed inside its critical section; ...), a contract section that says what is guaranteed and under
   which assumptions (only C3 changes the files; a foreign change is detected where it can be, else out of scope), and an acceptance question
   limited to that. Cost: 1 round (hours). Risk: pass 5 finds the next dozen inside the boundary.
B. **Move the invariants to the hub; make the client a pure function plus idempotent messages.** The hub is ours, its stage 2 is not deployed, and
   no released client ever sent a vote - the protocol is free to change.
   1. Case id = HMAC(key seed, content digest of the case). Nothing stored.
   2. A vote message is a pure function of the task records as read: the outcome plus `seen`, the sorted opaque ids (HMAC(seed, event id)) of
      every reply and history event the case rests on. No revision number.
   3. The hub keeps, per voter and case, the message whose `seen` is largest: it accepts a message only if its `seen` is a superset of the stored
      one (equal and same outcome: duplicate), else answers `behind` and the client drops it. Two copies that each saw what the other did not: the
      first stands until one copy holds both. Order of arrival, retries, old files and second processes stop mattering.
   4. Local state: the key file, and an outbox of immutable message files named by their content hash, each with its due time; the sender posts a
      due file and removes it on any final answer. A plan is "write the file for what the records say now" - no lock, no stored knowledge.
   5. Deletion: signed `forget`; the hub deletes the cases and keeps a tombstone of that voter id (it refuses the key for good). Locally one atomic
      rename replaces the key file by a new key that carries the time from which cases count again; while the hub has not confirmed, a line in the
      key file says so and nothing is written or sent. A restored home, a sender in flight or an old outbox file cannot bring a vote back.
   Cost: a hub change and a rewrite of the client module (most of today's 4 100 lines go); messages carry up to some dozens of 16-hex ids; the hub
   keeps one hash after a forget; a group without a duel must either send a content-free message or stay a stated limit.
C. **Ship 0.2.24 without sending votes** (code in, switched off), decide A or B without release pressure.

Current preference: B, with C if B takes more than two days. Not sure B is free of an equivalent trap.

## Questions

- **Q1.** What is the real cause that the findings do not converge: the design, the process, the acceptance question, or something we do not see?
  Is the diagnosis above wrong or incomplete?
- **Q2.** A, B or something else? If B: where does it break - name the concrete sequence (two homes with one key, hub-side race, privacy of
  `seen`, the tombstone, rule changes between C3 versions, the group without a duel, a case that waits for an unlisted model). If you have a
  simpler deterministic design, give it as numbered rules like B.
- **Q3.** Write the guarantee as you would put it into the contract: at most six sentences of what is promised, and the assumptions under which it
  is promised (what is explicitly out of scope). The acceptance question will be "does the code keep exactly this".
- **Q4.** Which verification should come BEFORE code and before a reviewer so that an acceptance pass confirms rather than discovers: exhaustive
  small-scope model checking of client + hub, property tests against a reference model, something else? Say what you would model and what its
  state and steps are.
- **Q5.** One thing in how this work was run (briefs, rounds, who reviews what, when) that you would change first.

Answer by number, in prose with concrete rules; under 700 words. No verdict needed - findings are welcome only as examples for Q2.
