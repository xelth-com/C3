# Diff review: the answers to the HOLD on release 0.2.24

**Range:** `d513cd6..HEAD` (the commit after it). You see it fresh; nothing of the earlier threads is needed. C3 is a Rust tool with which one AI coding session
asks other models for reviews. Release 0.2.24 adds **arena votes**: when the coordinator judges the reviewers' findings, a group of replies to one
question becomes a small signed message for a hub (model names, numbers of problems, nothing else). An acceptance review found 16 problems
(`.collab/release-0.2.24/handoffs/02-codex-acceptance.md`, all valid); this change answers them with five rules instead of sixteen patches.

**The rules as they are now. Please try to break each one.**
1. **Consent is recorded.** Every new ledger entry says `"telemetry": "on"` or `"off"`; only a reply that says `on` enters a vote (`votes/read.rs`,
   `consult/orchestrate/mod.rs`). Older entries say nothing and never vote.
2. **The votes belong to one key and one hub** (`votes/mod.rs`: `not_ours`, `bind`; `votes/state.rs`: `voter`, `hub`). Bound at the first request of any
   kind. Key lost, another key, another hub: nothing is sent, no new key is made, the reason is said; only `c3 forget-me` ends it.
3. **What is known is compared per finding** (`c3-core/src/arena.rs`: `Mark`, `marks_of`, `decided_of`; `votes/plan.rs`: `behind`, `take`). A read is taken only
   when it holds every known reply and its folder is as far with every known finding (newest time of its history, then the number of events). A read that is
   taken says what the case is. The time of a case (for the floor after a deletion) is the coordinator's newest decision; a reply is none. A `--same-as` link
   writes an event of its own (`Finding::link`).
4. **A deletion is recorded first, then done** (`forget_in`, `forget_without_key`, `telemetry/complaint.rs::forget_with`, `settle_votes`). From the mark on nothing is
   planned or sent; key and records go only after the hub confirmed; a resumed local cleanup asks the hub again when the votes' deletion is pending; exit code
   3 while votes stay at the hub.
5. **The notice counts as shown only after it was printed and flushed** (`telemetry/mod.rs::show_first_run_notice_in`).

Smaller: a 200 counts only when it names the revision sent; the votes have a sender lock of their own and a plan waits at most 200 ms and holds no task lock;
`stream_lines()` counts a CRLF as one line end in eight engines; README, CHANGELOG, contract and `engines.md` follow.

**Known and accepted, not findings:** a state file that does not read, together with a changed hub address, loses the old hub's address (the unread file stays and
is named); a group that never had a duel leaves no trace, so an older copy of its records can make a vote that the next read of the full records takes back; two
histories of one finding with the same newest time and the same number of events cannot be told apart, the last read counts; votes without a GitHub account can
be mass-produced; the judge can be wrong; the hub is another repository.

**Verified:** every finding has a test that failed on the old code (ten run there, the other points are read); 1379 + 328 library tests, the command tests of the
arena, fmt, clippy `-D warnings`.

**Please answer:**
1. Is there a sequence of decisions, links, worktrees, failed requests, lost files or deletions in which a vote is wrong, lost, doubled, or stays at the hub although the
   deletion was called done?
2. Can two processes (a plan, the sender, a deletion, a GitHub confirmation) meet so that a lock blocks for long or a step is lost?
3. Does any sentence in README, CHANGELOG or the contract say something the code does not do?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 600 words.
