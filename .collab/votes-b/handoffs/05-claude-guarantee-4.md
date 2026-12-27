# Handoff 05 - Claude: guarantee, draft 4

Date: 2026-12-19. Base commit: `07a87c7` (v0.2.24) plus the text this brief is about (draft 4) and a model of it (a test file). No product code changed.

## Question

Can `.collab/arena/votes-b.md` be accepted as the text the arena votes are built against? It holds the guarantee
(section 2, G1..G7), what is not promised (3), every local file (4) and the two transition tables (5: C3, 6: the
hub). Nothing is implemented; this pass judges the text, so that the later acceptance of code only has to ask
"does the code keep sections 2, 5 and 6".

## Before this pass

- Two readers judged the text with this same question: GLM-5.4 (`handoffs/02-zcode-guarantee-glm.md`: one blocker -
  the old row C7 could retire a newer key -, one major, four minor, two notes) and Muse (`handoffs/04-muse-guarantee-muse.md`:
  four major ambiguities, two minor). All fourteen are taken; statuses in `findings.json`.
- The tables were then explored exhaustively: `crates/c3-core/tests/votes_model.rs` (section 8 of the text says what
  it covers and where its limits are; run: the command in the file's header). It showed three sentences of G6 to be
  stronger than the tables; draft 4 words them as they are. On draft 4 no check fails.
- You judge draft 4 as a whole. A counterexample that the model's bounds exclude is exactly what is wanted: name
  the dimension (question 5).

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
