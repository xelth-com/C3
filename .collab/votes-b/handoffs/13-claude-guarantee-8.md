# Handoff 13 - Claude: guarantee, draft 8 (third pass on the text)

Date: 2026-12-19. Base commit: `07a87c7` (v0.2.24) plus the text this brief is about, its worked examples and a
model of it (a test file). No product code changed.

## Question

Can `.collab/arena/votes-b.md` (draft 8) be accepted as the text the arena votes are built against? It holds the
guarantee (section 2, G1..G7), what is not promised (3), every local file (4), the transition tables (5: C3,
6: the hub), the wire (7) and the canonical text of the tokens (8, with `.collab/arena/votes-b-vectors.json`).
Nothing is implemented; this pass judges the text, so that the later acceptance of code only has to ask "does the
code keep sections 2, 5, 6, 7 and 8".

## Since your review (handoff 10: HOLD on draft 6 - F10-1..F10-13)

All thirteen were valid. They were of two kinds, and each kind is answered by one rule instead of thirteen patches:

**Kind A - a sentence of section 2 said more than the tables (F10-1, F10-2, F10-3, F10-5, F10-11).**
Rule: section 2 speaks of states and uses only words section 1 defines; what C3 does and when is said by the rows.
- "outcome" is split: the *stage-1 result* (what `task_cases` and `case_vote` compute) and the *sent outcome*
  (what a snapshot carries: the empty one unless the case is whole, `case_vote` gives a vote and every player is on
  the closed list). G3, G5, the merge and section 10 speak of the sent outcome only.
- G5 no longer promises that a queued message is sent: it says what is made (row C2) and what holds at every later
  moment once the hub accepted it; "Not promised" 10 says who sends and that nothing makes a sender run.
- G2 names the `over` flag and lists what the hub keeps for a GitHub attempt, pending and confirmed.
- Section 10's fair-end sentence is G5 with every condition, and "once `over`, always `over`" ("Not promised" 11).

**Kind B - the wire left choices to the implementer (F10-4, F10-6..10, F10-12, F10-13).**
Rule: section 7 gives bytes, not descriptions, and one table for every answer.
- The body and the six payloads are byte templates; one escaping rule; integers spelled one way; name =
  `SHA-256(P)`, signature over the prefix and `P`. The hub refuses a payload that is not byte for byte a form.
- "Confirmed" is defined per kind of request; `Retry-After` has one form and one fallback.
- One table says what C3 does with every answer to every request, with exit codes; a sender never changes the exit
  code of its run.
- The code (F10-6): H6 confirms whoever holds the typed value as its pending code at that moment; the hub issues
  no value it still holds as pending; "Not promised" 12 says what that leaves open. (A 24-hour rule of draft 7 is
  gone again: it made the hub keep what G2 did not list.)
- Pruning (F10-4): only acknowledged (`.ok`) files of case-form snapshots; a queued file and an `over` file never.
- The vectors hold ledger entries and findings as the files hold them (model precedence, missing members, another
  key's mark, a claim judged higher) and five messages as POSTed, with answers that are confirmed and that are not.

Between your pass and this one GLM-5.4 read draft 7 (handoff 12): no counterexample; thirteen remarks, eleven
taken in draft 8 - the bytes of the key file and of a message file and what an unreadable one is (section 4), how
two intake addresses compare, raw bytes against hex in the derivations (section 1), the claim's severity in a
finding token, G6's sentence on a retiring file put back, "the `C` of the merged state" in G5, exit codes of a
sender. One was refuted (a misread column), one option not taken (removing a queued `over` file).

You judge draft 8 as a whole. New text is where new mistakes are: section 1 ("key", "usable", "sent outcome"),
G2, G5, "The bytes" in section 4, section 7.

## What to judge - this is the whole question

1. G1..G7, sentence by sentence: can it be checked? Name the sentence and the word where two readers would test
   different things.
2. Do the tables keep G1..G7? A counterexample is a sequence of rows (C0..C7, H1..H6) together with losses or
   put-backs of the files of section 4, a second machine, two intakes, and deliveries in any order, that ends in a
   state a sentence forbids. Give the sequence.
3. Does a sentence promise what the tables cannot keep? Does "Not promised" exclude something a sentence still
   implies?
4. Is a cell, a request, an answer or a byte of sections 4, 7 and 8 missing (something an implementer could not
   fill from the text)? Do the vectors follow from the text (recompute one)?
5. Section 10: which dimension would your counterexample need that the model lacks?

## Not part of this question

- The code of 0.2.24's votes module (it is replaced), the counting formula and the public JSON (unchanged,
  `stage2-contract.md`), the texts of help, README and notice (written from the tables afterwards).
- Numbers as numbers (1024 tokens, 32768 bytes, 24 hours, a day, ten minutes, eight rounds, the caps) - unless a
  number breaks a sentence.
- Section 11: the operator's product decisions.
- Everything under "Not promised" - unless you hold that an item must NOT be excluded; then one finding says which
  and why.
- The replay of status, judged severity and link from a history (section 1, "stage-1 result") is specified as
  "what C3 writes, read back"; its code is tested against the repository's own findings files when it is written.
  The hub never computes an outcome.
- The hub's page for the GitHub confirmation (its requests and texts); row H6 says what it does to the state.

## The model

`crates/c3-core/tests/votes_model.rs` explores the tables exhaustively (its header: bounds, how to run, what each
search covers). It is at draft 7: eleven searches, 13.4 million states, every search complete, no check fails;
fourteen planted rule changes are each found. What you named in handoff 10 is in: the fair end is closed with every
condition of G5 for each rules number and nothing is skipped for an earlier `over`; a search where a size stops
binding while evidence grows (your F10-5 trace is reached, the fair-end sentence of draft 6 fails there); the sent
outcome of a case that is not whole (reached: its empty snapshot accepted alone, the hub reads `empty`); a sender
whose key is not usable sends nothing; code values are issued again (reached and allowed: a value issued again
confirms the voter that holds it then). Section 10 of the text lists the model's limits. Draft 8 changed no row.

## Verdict wanted

ACCEPT: build against this text. HOLD: name the sentence, row, cell or byte to change. Severity: blocker = a
counterexample inside the stated scope; major = an ambiguity or a missing cell that lets two implementations
differ; minor = wording. This is the third pass on the text. If you hold it again, say in one line whether the
remaining findings are of a kind a rule could remove (and which rule), or single spots.
