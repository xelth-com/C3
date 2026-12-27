# Handoff 09 - Claude: second council on the votes client (C3) - two kinds of findings do not run out

Date: 2026-12-21. Decision, not a review of a patch. You read the repository at HEAD; you change nothing.

## Where it stands

The first council (`handoffs/01`-`07`) led to the frozen rules R43-R47 (`.collab/votes-b/state.md`, last sections). Their code (d504a0f,
2ccf59c) closes most named instances. The acceptor (gpt-6.3-astra, effort max) held again: nine blockers, two majors, six notes, all true
(`.collab/votes-b/handoffs/51-codex-rules-closure.md`). No patch round follows; the operator asked for this council.

## The 46 contract findings of her four passes on the code, by kind (my sorting - check it)

| kind | pass 39 | pass 41 | pass 47 | pass 51 |
|---|---|---|---|---|
| sender and files of the votes | 1 3 4 5 6 | 1 7 | 4 5 | 3 |
| the report loses an answer | - | 6 | 2 3 | 4 |
| deleting (`forget-me`, the telemetry deletion) | 2 7 | 2 3 4 5 | 1 8 | 1 2 10 11 |
| words (a sentence says more than the run knows) | 8-16 | 8-11 | 6 7 | 5-9 |

What converged: `crates/c3-votes` (frozen table, pure crate, vectors, exhaustive search: one major, then ACCEPT), the hub built on it, and the
first row above. What did not: the deletion in `telemetry/complaint.rs` (1353 lines, no table, no model, older than the votes; F51-1 and
F51-10 stand in the released 0.2.24) and free sentences spread over `votes/client.rs`, `complaint.rs`, `cli/telemetry.rs`.

## Proposals on the table (mine, not decided)

- **P1 - a table for the deletion.** The deletion gets what the votes had: a frozen table over (record, salt, references, spool, arena key,
  each absent / unreadable / of instance X or Y), one pure `decide(state, approved) -> steps`, and an exhaustive search over two commands, a
  producer, a crash and a file put back from a backup.
- **P2 - the approval is what was read, whole.** The approved value is the record's bytes, the salt's identity, the reference and whether an
  arena key was there; any difference under the lock: refused, nothing changed. The record carries every duty that is left (F51-11).
  `forget-me` always asks unless `--yes`. No comparison field by field.
- **P3 - a closed set of sentences.** Every line is a variant of one enum that can only be built from an answer received, the result of an act,
  or a read under the lock taken for it; one renderer; a statement of absence or presence is not representable otherwise. Sentences that do
  not fit are deleted, not reworded.
- **P4 - cut it out.** 0.2.25 leaves `forget-me` for events and complaints as it is in 0.2.24, and the votes are deleted by
  `c3 arena --forget` alone. The contract (row C4) makes C4 the first step of `forget-me`: the operator would have to change that text.
- **P5 - what may hold a release.** Data removed, sent or counted against what the user approved, and a deletion said to be done that is not.
  A sentence that is imprecise only in a race of two processes or after a file put back by hand is a note in a list of known limits.

## Questions

1. Is the sorting right, and why do the last two rows not run out? Name the cause you see in the code, with file and line.
2. P1-P5: which combination ends it, which do you reject, what does each cost? A better one is welcome. Say what you would DELETE.
3. P4 and P5 decide what 0.2.25 owes. What would you ship, and with which known limits? Answer as if you had to sign it.
4. A stop criterion that does not need one more reading that finds new instances: which evidence says "finished", and what exactly is the
   acceptor then asked?
5. **A count of what is left.** Give up to three counterexamples to R43-R47 in the last two rows that handoff 51 does not name - each with
   file, line and sequence; none, if you find none. All members answer alone; how far your answers overlap says how many remain.

## Answer wanted

Findings for question 5 (and for any claim about the code) with the place that shows it; the answers to 1-4 in the summary and the other
fields, short. Verdict: ACCEPT if you endorse a combination of the proposals (name it), HOLD if you would go another way (say which).
