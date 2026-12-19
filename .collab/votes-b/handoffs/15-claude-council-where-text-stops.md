# Handoff 15 - Claude: council - where does the text stop and the code begin?

Date: 2026-12-19. Purpose: decision. Nothing is implemented; the question is about the method, not about a line.

## What happened

The arena votes failed four acceptance passes as code (16, 13, 11, 15 valid findings, no convergence). The operator's
answer: a written guarantee and transition tables, accepted BEFORE code; acceptance of code then only compares.
After two passes without falling counts: a council, not another round of patches. That is now.

The text is `.collab/arena/votes-b.md` (draft 8, 460 lines: guarantee G1..G7, "Not promised", local files, tables
C0..C7 and H1..H6, the wire, the canonical bytes; vectors beside it). A model explores the tables exhaustively
(`crates/c3-core/tests/votes_model.rs`: eleven searches, 13.4 million states, fourteen planted rule changes found).

The acceptor (gpt-6.3-astra) read the text three times; two cheaper readers in between (handoffs 02, 04, 08, 12):

| Pass | Draft | Blocker / major / minor | What the findings were about |
|---|---|---|---|
| 1 (handoff 06) | 4 | 2 / 13 / 4 | counterexamples in the state machine; no wire format at all |
| 2 (handoff 10) | 6 | 3 / 7 / 3 | sentences of the guarantee that said more than the tables; choices the wire left open |
| 3 (handoff 14) | 8 | 0 / 11 / 1 | see below |

Pass 3 in her words: "I found no new counterexample to G1-G7 using the abstract rows with atomic key-state reads and
successful file writes"; the merge is sound; all vectors recompute. Her eleven majors (F14-1..11, all valid in my
reading) are one layer further down: whether the two key files are read at one instant; which identity function is
behind "different models" and "on the closed list"; two replies with the same `n` after copies were joined; what
happens when a file write or rename fails, or both names of a message exist; the hub's clean-up of a code that ran
out; duplicate member names in a JSON answer; which characters are white space; what a later listing can know of a
refusal; a hub without the account secret. Three of the eleven sit in sentences the previous round had added.
Her proposed rule: "define every predicate by its input and comparison, and every persistent operation by its
atomic observation, success, failure and retry postconditions."

What worked: the rule "section 2 speaks of states and of defined words only" - pass 3 has no finding of that kind.
What did not: each answer in prose opens the next layer of detail, and each round of new prose brings about three
findings of its own.

## The question

Which path ENDS with an accepted contract, and then with code that an acceptance pass only has to compare with it?

- **A. A fourth round of the text under her rule.** Every predicate and every persistent operation is written out
  in prose. The text grows towards the size of the code it describes.
- **B. Freeze the abstract contract; put the layer below it into one executable module.** Sections 1-6 are accepted
  as they are, with two assumptions said out loud (a key-state read is one instant; a file operation happened or
  did not, and its failure is a named result). Everything below - the predicates (contested, whole, sent outcome,
  the closed-list lookup), the canonical bytes and tokens, encoding, decoding and validating the six payloads and
  the answers, the merge, the three key-file operations with their results - becomes one small pure Rust crate that
  BOTH the hub and C3 use: one implementation, so "two implementations differ" has nothing to differ. Its tests are
  the vectors and traces written out by the model; the model calls the crate's merge instead of its own copy.
  Sections 7 and 8 shrink to the properties the crate must have and a pointer. The acceptor's next pass is on that
  crate: code and tests, a finite object.
- **C. As B, but hub and client each write their own code** against a much larger suite of vectors.
- **D. Something else** - say what, and why it ends.

Please also answer:
1. Under B, what must stay prose because code cannot say it (G2's privacy statement, "Not promised", product
   decisions)? What must NOT move into the crate?
2. Which of F14-1..12 are defects of the abstract contract that the text must fix whatever path is taken? My
   reading: F14-1 (a state read is one instant, under the lock), F14-4 (a tie of `n` needs a fixed order, or the
   sentence "equal tokens give equal results" its exception), F14-7 and F14-11 (two missing hub rules), F14-12
   (wording). The rest belong to the layer below.
3. A stopping rule for the next acceptance: what would you count as "the same kind again", and after how many
   passes does the method itself have to change once more?
4. The hub lives in another repository. Shared crate by git dependency on a tag, or a vendored copy checked by a
   hash in CI - or does sharing code between a client and its server weaken the check (one bug on both sides)?

## Constraints

- C3 is Rust only; the hub is a Rust server in another repository. Cheaper models write the code; the acceptor's
  quota is limited (a pass on the text costs her about nine minutes, a pass on a large diff much more).
- The operator's order stands: guarantee and model first, then the hub, then the client; acceptance only confirms.
- Out of scope here: the counting formula, the public JSON, the texts of help and README, section 11.

## Verdict wanted

One of A, B, C, D with its stopping rule, in a few sentences; findings only for defects of the plan you choose
(what would make it fail). If you are the acceptor: say plainly what you would accept as the abstract contract
today, and what you would need to see in the module.
