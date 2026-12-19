# Handoff 03 - Claude: guarantee, draft 2

Date: 2026-12-19. Base commit: `07a87c7` (v0.2.24) plus the one text this brief is about (draft 2). No code changed.

## Question

Can `.collab/arena/votes-b.md` be accepted as the text the arena votes are built against? It holds the guarantee
(section 2, G1..G7), what is not promised (3), every local file (4) and the two transition tables (5: C3, 6: the
hub). Nothing is implemented; this pass judges the text, so that the later acceptance of code only has to ask
"does the code keep sections 2, 5 and 6".

## Since the first review

Follows `handoffs/02-zcode-guarantee-glm.md` (GLM-5.4: one blocker, one major, four minor, two notes - all eight
taken, statuses in `findings.json`). Draft 2 changed: row C7 acts only on the key that signed the refused request,
and the key files change only by `make`, `retire(k)`, `drop(k)` under one short lock (section 4); a key is made when
an allowed consultation STARTS and the mark is written only if that key is still active when it ends (C1, C1e);
tokens do not depend on the rules number (section 1); G5 names equal coverage with another outcome; the answers are
named (section 6); a renamed task folder may count twice ("Not promised" 4). You judge draft 2 as a whole, not the
delta.

## What to judge - this is the whole question

1. G1..G7, sentence by sentence: can it be checked? Name the sentence and the word where two readers would test
   different things.
2. Do the tables keep G1..G7? A counterexample is a sequence of rows (C1..C7, H1..H6) together with losses or
   put-backs of the files of section 4, a second machine, and deliveries in any order, that ends in a state a
   sentence forbids. Give the sequence.
3. Does a sentence promise what the tables cannot keep? Does "Not promised" exclude something a sentence still
   implies?
4. Is a cell or a request missing (something an implementer could not fill from the text)?
5. Section 8: which dimension would your counterexample need that the model lacks?

## Not part of this question

- The code of 0.2.24's votes module (it is replaced), the counting formula and the public JSON (unchanged,
  `stage2-contract.md`), the texts of help, README and notice (written from the tables afterwards).
- Numbers as numbers (1024 tokens, 32 KiB, 24 hours, once a day) - unless a number breaks a sentence.
- Section 9: the operator's product decisions.
- Everything under "Not promised" - unless you hold that an item must NOT be excluded; then one finding says which
  and why.

## Where the text comes from

- The council of 2026-12-18: `.collab/votes-determinism/handoffs/01-claude-why-no-convergence.md` and the replies
  `02`..`06` there. Where the five disagreed, this text takes: the union of evidence with "nothing counts until one
  message covers it" (reply 02, rule 3); a retired voter id kept for good (four of five); empty snapshots, but only
  for a case that is mine, contested and decided (narrower than 02's "from the first relevant read"; the argument is
  in section 1 under "case").
- New here, in no council reply: the **mark** in the ledger entry. It replaces the floor, the list of forgotten
  cases and the binding of queued messages to a key generation: a reply counts only under the key that marked it.
  Because of it row C7 lets a machine with an old key file end in a repeated `forget` and a new key, instead of
  refusing to make a key - note (c) under the C3 table says why no forgotten vote can come back that way. Please
  attack exactly this.
- The 53 vote findings of the four refused acceptance passes (`.collab/release-0.2.24/handoffs/02`, `13`, `20`,
  `28`), by kind: section 7.

## Facts of the code the text leans on

- A finding's history is appended to; a link and a judged severity are events of it
  (`crates/c3-core/src/findings.rs`, `HistoryEvent`).
- Cases are grouped by `c3_core::arena::task_cases` (`crates/c3-core/src/arena.rs:421`); `used_findings`
  (`arena.rs:272`) follows only the current link today - the text asks for every link an event ever named.
- A ledger entry has a `consult_id`; entries are in `.collab/<task>/sessions.json`, which people commit.
- The notice and its level: `crates/c3/src/telemetry/mod.rs` (`NOTICE_LEVEL`, `show_first_run_notice_in`).

## Verdict wanted

ACCEPT: build against this text. HOLD: name the sentence, row or cell to change. Severity: blocker = a
counterexample inside the stated scope; major = an ambiguity or a missing cell that lets two implementations
differ; minor = wording.
