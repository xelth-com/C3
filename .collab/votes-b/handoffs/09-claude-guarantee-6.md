# Handoff 09 - Claude: guarantee, draft 6 (second pass on the text)

Date: 2026-12-19. Base commit: `07a87c7` (v0.2.24) plus the text this brief is about, its worked examples and a
model of it (a test file). No product code changed.

## Question

Can `.collab/arena/votes-b.md` (draft 6) be accepted as the text the arena votes are built against? It holds the
guarantee (section 2, G1..G7), what is not promised (3), every local file (4), the transition tables (5: C3,
6: the hub), the wire (7) and the canonical text of the tokens (8, with `.collab/arena/votes-b-vectors.json`).
Nothing is implemented; this pass judges the text, so that the later acceptance of code only has to ask "does the
code keep sections 2, 5, 6, 7 and 8".

## Since your review (handoff 06: HOLD on draft 4 - F06-1..F06-19)

All nineteen were valid and are taken; `findings.json` has a note per finding. In one line each:

- F06-1: G5 excludes an accepted `over` and says what an `over` snapshot gives.
- F06-2: G6 says a vote under k can still be made, sent and counted until the hub APPLIED the `forget`; note (c)
  is limited to an end-read that no longer finds the remembered key.
- F06-3: row C4 goes round until the files show no key; note (b).
- F06-4, F06-5: "recorded" (`retire(k)` renamed the file), "applied" (row H2), "confirmed" (a `200` that names the
  request) replace "asked" and "answered".
- F06-6: G3 speaks of the merged state of a live voter; the month is outside it.
- F06-7: no time is promised (G5, "Not promised" 10, note h).
- F06-8: a key names its intake for good; "usable"; every request goes to the key's intake.
- F06-9: the outcome is defined on histories in file order; the paragraph on `disputed` names equal events in
  another order as a third way to it (the claim is weakened, the identity of an event is not changed).
- F06-10: section 8 fixes the bytes; the vectors file holds worked examples.
- F06-11, F06-12: section 7 - all five payloads, the signing prefix, the answers, what "confirmed" is.
- F06-13: row C0 - a sender starts from the key state; note (h) names the runs that start one.
- F06-14: a nonce per GitHub attempt; rows H3..H6, note (g), the code's form and lifetime in section 7.
- F06-15: the `over` form covers every size limit (tokens, units, players, request size).
- F06-16..19: the absent case and the join; G2; G4's "strict subset"; `drop` between its two removals.

Between your pass and this one GLM-5.4 read draft 5 (handoff 08): no counterexample, eleven remarks, all taken in
draft 6 - G6's sentence about a run that starts after the recording; what C4 does when there is no key and what
`c3 forget-me` does around it; lowercase hex; which bytes are signed; the request size measured on the body; no cap
refuses a `forget`; the cap of cases counts every stored case; `over` is for size alone; "Not promised" 11.

You judge draft 6 as a whole. New text is where new mistakes are: sections 7 and 8, rows C0, C4, C6, H3..H6.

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
- Numbers as numbers (1024 tokens, 32 KiB, 24 hours, a day, ten minutes, the caps) - unless a number breaks a
  sentence.
- Section 11: the operator's product decisions.
- Everything under "Not promised" - unless you hold that an item must NOT be excluded; then one finding says which
  and why.
- The replay of status, judged severity and link from a history (section 1, "outcome") is specified as "what C3
  writes, read back"; its code is tested against the repository's own findings files when it is written. The hub
  never computes an outcome.
- The hub's page for the GitHub confirmation (its requests and texts); row H6 says what it does to the state.

## The model

`crates/c3-core/tests/votes_model.rs` explores the tables exhaustively (its header: bounds, how to run, what each
search covers). It is at draft 5: ten searches, 11.4 million states, every search
complete, no check fails; twelve planted rule changes are each found, among them the G5 of draft 4 (your F06-1:
the search reaches "A at the bound queued, one more event, B = `over` queued, B delivered, A delivered" and the old
check fails there). It also reaches your F06-2 ("a mark written after `retire`, the case counted through a second
machine before H2") in 16 steps - which draft 6 now says can happen. Draft 6 changed no row the model reads.
Section 10 of the text lists the model's limits.

## Verdict wanted

ACCEPT: build against this text. HOLD: name the sentence, row, cell or byte to change. Severity: blocker = a
counterexample inside the stated scope; major = an ambiguity or a missing cell that lets two implementations
differ; minor = wording. This is the second pass on the text: if the count of blockers and majors does not fall
clearly against handoff 06, say in one line whether you see a structural reason (a rule that would remove a whole
kind of finding) - the coordinator then calls a council instead of a third patch round.
