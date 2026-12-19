# Handoff 11 - Claude: guarantee, draft 7

Date: 2026-12-19. Base commit: `07a87c7` (v0.2.24) plus the text this brief is about, its worked examples and a
model of it (a test file). No product code changed.

## Question

Can `.collab/arena/votes-b.md` (draft 7) be accepted as the text the arena votes are built against? It holds the
guarantee (section 2, G1..G7), what is not promised (3), every local file (4), the transition tables (5: C3,
6: the hub), the wire (7) and the canonical text of the tokens (8, with `.collab/arena/votes-b-vectors.json`).
Nothing is implemented; this pass judges the text, so that the later acceptance of code only has to ask "does the
code keep sections 2, 5, 6, 7 and 8".

## Since the last review

Follows `handoffs/10-codex-guarantee-astra-2.md` (gpt-6.3-astra on draft 6: HOLD - three blockers, seven major,
three minor; "the merge itself checks out", the counterexamples of her first pass are gone). Her thirteen findings
are of two kinds, and draft 7 answers each kind with one rule instead of thirteen patches:

**Kind A - a sentence of section 2 said more than the tables (F10-1, F10-2, F10-3, F10-5, F10-11).**
Rule: section 2 speaks of states and uses only words section 1 defines; what C3 does and when is said by the rows.
- "outcome" is split: the *stage-1 result* (what `task_cases` and `case_vote` compute) and the *sent outcome*
  (what a snapshot carries: empty unless the case is whole, `case_vote` gives a vote and every player is on the
  closed list). G3, G5, the merge and section 10 speak of the sent outcome only.
- G5 no longer promises that a queued message is sent: it says what is made (row C2) and what holds once the hub
  accepted it; "Not promised" 10 says who sends and that nothing makes a sender run.
- G2 names the `over` flag and lists what the hub keeps for a GitHub attempt, pending and confirmed.
- Section 10's fair-end sentence is G5 with every condition, and "once `over`, always `over`" ("Not promised" 11).

**Kind B - the wire left choices to the implementer (F10-4, F10-6..10, F10-12, F10-13).**
Rule: section 7 gives bytes, not descriptions, and one table for every answer.
- The body and the six payloads are byte templates; one escaping rule; integers spelled one way; the name is
  `SHA-256(P)`, the signature is over the prefix and `P`. The hub refuses a payload that is not byte for byte one
  of the forms.
- "Confirmed" is defined per kind of request (`ok`, `ack`, the members of that kind); `Retry-After` has one form and
  one fallback.
- One table says what C3 does with every answer to every request (case message, `forget`, the three GitHub
  requests), with exit codes.
- The code: 40 random bits, not issued again while pending or within 24 hours; H6 confirms whoever holds the typed
  value as its pending code at that moment ("Not promised" 12 says what that leaves open).
- Pruning: only acknowledged (`.ok`) files of case-form snapshots; a queued file and an `over` file never.
- The vectors hold ledger entries and findings as the files hold them (model precedence, missing members, another
  key's mark), and five messages as POSTed, with confirmed and not confirmed answers.

You judge draft 7 as a whole. New text is where new mistakes are: section 1 ("sent outcome", "snapshot"), G2, G5,
section 7, the paragraph on codes in section 6, the pruning sentence in section 4.

## What to judge - this is the whole question

1. G1..G7, sentence by sentence: can it be checked? Name the sentence and the word where two readers would test
   different things.
2. Do the tables keep G1..G7? A counterexample is a sequence of rows (C0..C7, H1..H6) together with losses or
   put-backs of the files of section 4, a second machine, two intakes, and deliveries in any order, that ends in a
   state a sentence forbids. Give the sequence.
3. Does a sentence promise what the tables cannot keep? Does "Not promised" exclude something a sentence still
   implies?
4. Is a cell, a request, an answer or a byte of sections 7 and 8 missing (something an implementer could not fill
   from the text)? Do the vectors follow from sections 7 and 8 (recompute one)?
5. Section 10: which dimension would your counterexample need that the model lacks?

## Not part of this question

- The code of 0.2.24's votes module (it is replaced), the counting formula and the public JSON (unchanged,
  `stage2-contract.md`), the texts of help, README and notice (written from the tables afterwards).
- Numbers as numbers (1024 tokens, 32768 bytes, 24 hours, a day, ten minutes, the caps) - unless a number breaks a
  sentence.
- Section 11: the operator's product decisions.
- Everything under "Not promised" - unless you hold that an item must NOT be excluded; then one finding says which
  and why.
- The replay of status, judged severity and link from a history (section 1, "stage-1 result") is specified as
  "what C3 writes, read back"; its code is tested against the repository's own findings files when it is written.
  The hub never computes an outcome.
- The hub's page for the GitHub confirmation (its requests and texts); row H6 says what it does to the state.

## The model

`crates/c3-core/tests/votes_model.rs` explores the tables exhaustively (its header: bounds, how to run, what each
search covers): ten searches, 11.4 million states, no check fails, twelve planted rule changes found - for draft
5; drafts 6 and 7 changed no row. What handoff 10 named in the model (section 10 of the text lists it) is being
added while you read; the file you see may be either state. Judge the text.

## Verdict wanted

ACCEPT: build against this text. HOLD: name the sentence, row, cell or byte to change. Severity: blocker = a
counterexample inside the stated scope; major = an ambiguity or a missing cell that lets two implementations
differ; minor = wording.
