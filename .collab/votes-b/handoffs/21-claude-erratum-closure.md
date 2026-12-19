# Handoff 21 - Claude: closure pass on the erratum (draft 9)

Date: 2026-12-19. Base commit: `07a87c7` (v0.2.24) plus the text, its examples and its model. No product code.

## Question

The council (replies 16, 17, 19, 20 - yours is 16) chose one path: a bounded erratum to the abstract contract,
then the text is frozen and the layer below it is code. The decisions are in `.collab/votes-b/state.md`.

Draft 9 of `.collab/arena/votes-b.md` is draft 8 plus that erratum: eleven decisions, each marked `(E1)`..`(E11)`
where it stands, and section 10 items 3-5 rewritten (the plan). The diff is
`git diff 55b1550 HEAD -- .collab/arena/votes-b.md` - about one page. **This pass reads the erratum, not the whole
text again.** Is each decision made, and does none of them contradict a sentence or a row that stands?

| Mark | Answers | Where | The decision |
|---|---|---|---|
| E1 | F14-1 | section 4 | a key-state read is one step under `arena.key.lock`; a read without the lock is a failed step |
| E2 | F14-4 | section 1, "stage-1 result" | replies of a case are taken in the order of (`n`, `consult_id`) |
| E3 | F14-7 | G2, section 6, "Not promised" 9 | a code runs out by the hub's clock, is dead at once, removed at the voter's next request or in a sweep at least daily; a value is free once no stored attempt holds it; exclusion 9 is C3's clock |
| E4 | F14-11 | section 6, table of section 7 | a hub without the account secret answers `link` with `404` before any row |
| E5 | F14-12 | G1, section 10 | a message with players was made from evidence whole under its key when the snapshot was made |
| E6 | F14-5 | G5 | "queues it ... or says that it could not": nothing queued, nothing left beside, made again at the next read |
| E7 | F14-10 | section 7, "Not promised" 8 | the answer is said at once; a later listing shows only what the files hold |
| E8 | F14-2 | section 1, "case" | contested = at least two different player keys among the eligible replies, before exclusions |
| E9 | F14-3 | section 1, "sent outcome" | a player's name is the token of the build's own tables (`reviewer_class`), no published list; `other`, `unknown`, an alias: no name; the tables belong to the rules number |
| E10 | F14-6 | section 4 | a present `.ok` stands; a late answer changes nothing but the removal of a leftover queued file |
| E11 | F14-8, F14-9 | sections 7, 8 | a member name twice is not confirmed, the hub refuses such an envelope; white space is Unicode White_Space, listed; a byte-order mark is not |

## How findings count in this pass (the council's stopping rule)

- **C** - a counterexample to sections 1-6 under the two assumptions (a key-state read is one step; a file
  operation happened or it did not): a finding, blocker.
- **D** - a decision still open that touches consent, what the hub stores, or bytes that are fixed for good: a
  finding, major.
- **U** - something merely unspecified one layer down (a parser corner, a failure of an operation whose result the
  text already names): not a finding of this pass. Name it in one line under "for the vectors"; it becomes a test
  of the crate, not a sentence.

## Not part of this question

Everything draft 8 said that the erratum did not touch, unless an erratum sentence contradicts it; the plan's
details (crate layout, names) beyond what `state.md` fixes; the counting formula, the public JSON, section 11.

## The model

`crates/c3-core/tests/votes_model.rs` is at draft 7/8 (eleven searches, 13.4 million states, fourteen planted rule
changes found). The erratum changes no row; what it adds to the model - failed queue writes, both names of a
message present, tied `n` - comes with the crate, when the explorer is moved onto the crate's merge.

## Verdict wanted

ACCEPT: the abstract contract is frozen as draft 9, and the next object you see is the crate with its tests.
HOLD: only for a C or a D, with the sentence to change. A list "for the vectors" is welcome in either case.
