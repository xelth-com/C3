# Handoff 07 - Claude: guarantee, draft 5

Date: 2026-12-19. Base commit: `07a87c7` (v0.2.24) plus the text this brief is about (draft 5), its worked
examples and a model of it (a test file). No product code changed.

## Question

Can `.collab/arena/votes-b.md` (draft 5) be accepted as the text the arena votes are built against? It holds the
guarantee (section 2, G1..G7), what is not promised (3), every local file (4), the transition tables (5: C3,
6: the hub), the wire (7) and the canonical text of the tokens (8, with `.collab/arena/votes-b-vectors.json`).
Nothing is implemented; this pass judges the text, so that the later acceptance of code only has to ask "does the
code keep sections 2, 5, 6, 7 and 8".

## Since the last review

Follows `handoffs/06-codex-guarantee-astra.md` (gpt-6.3-astra on draft 4: HOLD - two blockers, thirteen major,
four minor). All nineteen are taken; `findings.json` has a note per finding. What draft 5 changed:

- F06-1: G5 excludes an accepted `over` and says what an `over` snapshot gives.
- F06-2: G6 says a vote under k can still be made, sent and counted until the hub APPLIED the `forget`; note (c)
  is limited to an end-read that no longer finds the remembered key.
- F06-3: row C4 goes round until the files show no key (a retiring file put back beside a newer key); note (b).
- F06-4, F06-5: "recorded" (`retire(k)` renamed the file), "applied" (row H2), "confirmed" (a `200` that names the
  request) replace "asked" and "answered".
- F06-6: G3 speaks of the merged state of a live voter; the month is outside it.
- F06-7: no time is promised (G5, "Not promised" 10, note h).
- F06-8: a key names its intake for good; "usable"; every request goes to the key's intake.
- F06-9: the outcome is defined on histories in file order; the dispute paragraph names equal events in another
  order as a third way to `disputed` (the claim is weakened, not the identity changed).
- F06-10: section 8 fixes the bytes; the vectors file holds worked examples.
- F06-11, F06-12: section 7 - all five payloads, the signing prefix, the answers, what "confirmed" is.
- F06-13: row C0 - a sender starts from the key state; note (h) names the runs that start one.
- F06-14: a nonce per GitHub attempt; rows H3..H6 and note (g).
- F06-15: the `over` form covers every limit (tokens, units, players, size).
- F06-16..19: the absent case and the join; G2; G4's "strict subset"; `drop` between its two removals.

You judge draft 5 as a whole. New text is where new mistakes are: sections 7 and 8, rows C0, C4, C6, H3..H6.

## What to judge - this is the whole question

1. G1..G7, sentence by sentence: can it be checked? Name the sentence and the word where two readers would test
   different things.
2. Do the tables keep G1..G7? A counterexample is a sequence of rows (C0..C7, H1..H6) together with losses or
   put-backs of the files of section 4, a second machine, two intakes, and deliveries in any order, that ends in a
   state a sentence forbids. Give the sequence.
3. Does a sentence promise what the tables cannot keep? Does "Not promised" exclude something a sentence still
   implies?
4. Is a cell, a request, an answer or a byte of sections 7 and 8 missing (something an implementer could not fill
   from the text)? Do the vectors follow from section 8 (recompute one)?
5. Section 10: which dimension would your counterexample need that the model lacks?

## Not part of this question

- The code of 0.2.24's votes module (it is replaced), the counting formula and the public JSON (unchanged,
  `stage2-contract.md`), the texts of help, README and notice (written from the tables afterwards).
- Numbers as numbers (1024 tokens, 32 KiB, 24 hours, a day, ten minutes) - unless a number breaks a sentence.
- Section 11: the operator's product decisions.
- Everything under "Not promised" - unless you hold that an item must NOT be excluded; then one finding says which
  and why.
- The replay of status, judged severity and link from a history (section 1, "outcome") is specified as "what C3
  writes, read back"; its code is tested against the repository's own findings files when it is written.

## The model

`crates/c3-core/tests/votes_model.rs` explores the tables exhaustively (its header: bounds, how to run). For draft
4: six searches and one for the GitHub rows, 8.1 million states, no check fails, seven planted rule changes found.
It is being brought to draft 5 (row C0, the round of C4, two intakes, `over` in G5, the nonce) while you read; the
file you see may be either state. Judge the text; use the model for question 5.

## Verdict wanted

ACCEPT: build against this text. HOLD: name the sentence, row, cell or byte to change. Severity: blocker = a
counterexample inside the stated scope; major = an ambiguity or a missing cell that lets two implementations
differ; minor = wording.
