# Diff review: every end of `c3 forget-me` (release 0.2.24, the answers to handoff 09)

**Range:** `d670da9..HEAD` (the patch handed to you). C3 is a Rust tool with which one AI coding session asks other models for reviews. 0.2.24 adds
**arena votes**: signed messages to a hub, sent with a key (`arena.key`: a seed line, then the hub's address) and remembered in `arena-votes.json`. The
key, the hub it names and the records belong together; when they part, nothing is sent and `c3 forget-me` must lead out. Code:
`crates/c3/src/telemetry/votes/mod.rs` (`forget_in`, `forget_in_at`, `forget_without_key`, `ForgetVotes::line`, `status_lines`), `votes/key.rs` (`read_key`).

**What GLM found (handoff 09, verdict ACCEPT, five small points) and what changed:**
- F09-2: a key file that holds no key, without records, ended silently with exit 0. Now it is a lost key: said, and a fresh state with a floor is
  written, so the next votes count from now. Every outcome of `forget_without_key` names the key file that was set aside; `c3 telemetry --status` lists it.
- F09-3: "votes may still be sent" was untrue in places. A key file that holds no key and cannot be set aside now waits like one that cannot be read: the
  deletion is recorded, `NotDeleted`. `NotBegun` says only that a vote which could be sent before still can be.
- F09-5 (and the rule): the line of every deletion that is not finished names the way out - remove the key file by hand, then `c3 forget-me` says what
  stays at the hub.
- F09-4: `read_key` reads a byte-order mark and capital hex digits. A seed whose hub line is lost stays a lost key on purpose.
- F09-1: tests for the arm of a key that cannot be read, and for each point above (`votes/tests.rs`, the five tests marked F09-1..5).

**Known and accepted, not findings:** a hub that moves stops all votes until `c3 forget-me`; a crash between writing a new key and its records needs
one `c3 forget-me`; a request that timed out here may still reach the hub; the hub is another repository.

**Please answer:**
1. Is there a state of key file, records and hub in which `c3 forget-me` says something untrue, says nothing, or never ends although the user does
   what the line names?
2. Can the new handling destroy or orphan something: the floor written for a key without records, the tolerant reading of the key, the rename?
3. Is a sentence in `ForgetVotes::line`, README, CHANGELOG or `.collab/arena/stage2-contract.md` untrue about this delta?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 400 words.
