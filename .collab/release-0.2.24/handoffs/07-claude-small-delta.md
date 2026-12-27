# Diff review: a small delta of release 0.2.24

**Range:** `5b3379c..HEAD`, about 150 lines in `crates/c3/src/telemetry/votes/` (`key.rs`, `mod.rs`, `tests.rs`), one predicate in `crates/c3-core/src/arena.rs`, two
sentences in README and the contract. You see it fresh. C3 is a Rust tool with which one AI coding session asks other models for reviews; release 0.2.24 adds
**arena votes**: a signed message for a hub (model names, numbers of problems) when the coordinator judged the reviewers' findings.

**The rule this delta completes** (`votes/mod.rs::not_ours`): the key file (`arena.key`: the seed, then the address of its one hub) and the records
(`arena-votes.json`: they name their voter) belong together. Where they part - a key or records gone, damaged or another's, another hub - nothing is sent and
nothing is made anew, `c3 arena` says why, and `c3 forget-me` (`forget_in`) leads out of every such state.

**What changed:**
1. A key file that reads but holds no key (`KeyState::Damaged`) is a lost key: `forget_in` moves the file aside (`arena.key.no-key-<time>`), sets the records aside
   and says what stays at the hub (`forget_without_key`), after which votes start anew. A key that cannot be read at all (`Unreadable`, an I/O error) keeps
   the deletion pending and says how to get out.
2. `decided_of` counts the events written by `coordinator` (before: everything not written by `codex-consult`; the product writes no third name).
3. README and contract name the case in which the deletion's mark cannot be written.

**Known and accepted:** no released version ever wrote an `arena.key`, so there is no older format to read; the hub is another repository.

**Please answer:** 1. Is there a state of key file, records and hub from which `c3 forget-me` does not lead out, or in which it calls a deletion done that is not?
2. Can the move of a damaged key lose a key that was still good? 3. Is a sentence of the texts untrue?

Verdict ACCEPT or HOLD, with the place in the code and the concrete input for anything major. At most 300 words.
