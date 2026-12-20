# Handoff 31 - Claude: the votes client - a reading of its obligations page and its pure crate

Date: 2026-12-20. Purpose: diff review, before the edge (files, HTTP, hooks) is built on it. New thread.

The contract `.collab/arena/votes-b.md` is FROZEN and the crate `crates/c3-votes` is accepted. The hub that keeps
the invariants is accepted and deployed. This is the other side: what `c3` itself does.

## The object and what merely serves it

- **Object:** the client's behaviour as `docs/votes-client.md` words it (K1..K23) and the pure decisions that carry
  it: `crates/c3-votes-client/src/{words,canon,cases,rows}.rs`, and in stage 1 `crates/c3-core/src/arena.rs`
  (`task_cases`, `case_groups`, `used_finding_indexes`, `ReplyRecord.consult_id`) and
  `crates/c3-core/src/findings.rs` (`Finding::replay`, `links_named`).
- **Instruments:** the vectors (`crates/c3-votes-client/vectors/`, written from the text by someone who did not read
  the code), the tests, the generator. A weakness there is a note.
- **Rulings:** what the text leaves open is ruled in `.collab/votes-b/state.md` - R1..R10 (the crate), R11..R37 (the
  client). Three rub against a row and are known: R13 (a sender stops at the first no-answer, `503` or `429`, and
  after 10 seconds, where C0 says "C3 for every due message" - to the hub that is a sender that died, "Not promised"
  10), R23 (no GitHub commands in this client, where row C6 says "refused, with the reason"), R15 (children,
  reviewer worktrees and the plugin's spelling never vote).

Not built yet, so not a finding: the edge in `crates/c3` (the old module there is switched off and will be
deleted), the user-facing sentences, `c3 arena --forget`.

## Asked

1. **Counterexample.** Records, a key state, a folder or an answer for which a pure function gives something the
   frozen text or a K-sentence forbids: a vote with players from a case that is not whole; a snapshot for a case
   that is not mine, contested and decided; a request signed by a key that is not usable, or after its `retire`;
   an answer that loses a message or leaves a retired key in use; C4 ending zero with a key file left; two readings
   of one record that give different tokens on two machines.
2. **Stage 1.** The local table of `c3 arena` now replays status, judged severity and link from the history and
   orders replies by (`n`, `consult_id`). For records C3 itself writes, does any count change that the text does
   not ask to change? Is there a record C3 writes whose history does NOT reproduce its stored members?
3. **The page.** A K-sentence that the code contradicts, that goes beyond the text and the rulings, or that nothing
   could falsify. A ruling you would class D (it touches consent, storage, deletion or fixed bytes and the text
   says otherwise) - say which and why.

For each finding: the place, the input, the two results, and its class - C (counterexample), D (a decision), M (code
against a vector or a sentence), U (unspecified one layer down). Style, names and missing edge code are not findings.
