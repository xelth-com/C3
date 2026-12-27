# Diff review: a walk test, the defect it found, and the notes of handoff 22 (release 0.2.24)

**Range:** `095e630..HEAD` (the patch handed to you). C3 is a Rust tool with which one AI coding session asks other models for reviews. 0.2.24 adds
**arena votes**: signed messages for a hub, sent with a key (`arena.key`), remembered in `arena-votes.json`, deleted by `c3 forget-me`. Contract:
`.collab/arena/stage2-contract.md` (section "C3"). Product code of this delta: `crates/c3/src/telemetry/votes/{mod,state,plan}.rs` (about 60 lines).
`walk_tests.rs` is test code only: read it for what it claims, not line by line.

What changed:
1. **A walk test** (`walk_tests.rs`): random sequences of decisions in two copies of a task's records, plans (also kept ones), sends, deletions with
   a hub that fails in three ways, and damage (truncated records, records put back from a copy, key removed or swapped, a kept plan broken), with six
   invariants checked after every step. 30 walks run with the tests; 900 more were run by hand on this tree, clean.
2. **The defect it found** (seed 349): a deletion the hub did not confirm left only its mark in the records, because `forget_in_at` removed the
   request (`arena-forget-owed`) for every result but `NotBegun`. Records put back from a copy made before had no mark, and their due vote went to
   the hub. Now the request is removed only when the deletion is settled (`Nothing`, `Deleted`, `KeyLost`); after `NotDeleted` and `Unfinished` it
   stays and holds every plan and send back until a `c3 forget-me` ends.
3. **Handoff 22** (GLM: ACCEPT): F22-1 no state is given or saved without a salt (`state::load` salts what it gives, `emptied` makes a new one);
   F22-2 `plan_call` looks at the request again under the records' lock; F22-3 `c3 arena --sent` names kept plans before it looks for records;
   F22-5 the test tells a read taken from one refused; F22-6 and the sentences of F22-1/F22-2 in README, CHANGELOG, the contract. F22-4 stands as a
   known limit.

**Known and accepted, not findings:** a telemetry home put back WHOLE (key and records) from a copy made before a deletion is that earlier
installation again; a request file that cannot be removed after a confirmed deletion keeps the votes back until the next `c3 forget-me`; F22-4.

**Please answer:**
1. Can the request that now stays after `NotDeleted`/`Unfinished` block something for good that `c3 forget-me` cannot end, or make a line of
   `c3 arena`, `c3 arena --sent` or `c3 telemetry --status` wrong or contradictory?
2. Is there a path on which a state without a salt is still saved, or a salt changes while cases with ids exist?
3. Does the walk test claim an invariant it does not check, and is a changed sentence untrue?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 400 words.
