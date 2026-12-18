# Diff review: the answers to the HOLD on release 0.2.24, second reader

**Range:** `d513cd6..HEAD`. You see it fresh; nothing of the earlier threads is needed. C3 is a Rust tool with which one AI coding session asks other models
for reviews. Release 0.2.24 adds **arena votes**: when the coordinator judges the reviewers' findings, a group of replies to one question becomes a small
signed message for a hub (model names, numbers of problems, nothing else). An acceptance review found 16 problems
(`.collab/release-0.2.24/handoffs/02-codex-acceptance.md`), a first reader of the answers four more (`04-grok-answers-grok.md`); all are answered here.

**The rules as they are now. Please try to break each one in the code.**
1. **Consent is recorded.** Every new ledger entry says `"telemetry": "on"` or `"off"` (not in a `C3_PLUGIN_COMPAT=1` run); only a reply that says `on`
   enters a vote (`votes/read.rs`, `consult/orchestrate/mod.rs`).
2. **Key, hub and records belong together** (`votes/mod.rs`: `not_ours`, `held_back`, `bind`; `votes/key.rs`; `votes/state.rs`: `voter`, `UNREAD`, `load`). The
   key file names its one hub; the records name their voter. A key or records that are gone, do not read or are another's, or another hub than the key's:
   nothing is sent, nothing is made anew (no key, no second id of a case), `c3 arena` says why, and only `c3 forget-me` settles it - at the key's hub.
3. **What is known is compared per finding** (`c3-core/src/arena.rs`: `Mark`, `marks_of`, `decided_of`; `votes/plan.rs`: `behind`, `take`). A read is taken only
   when it holds every known reply and its folder is as far with every known finding (newest time of its history, then the number of events). A read that is
   taken says what the case is. The time of a case (the floor after a deletion) is the coordinator's newest decision. A `--same-as` link is an event.
4. **A deletion is recorded first, then done** (`forget_in`, `forget_without_key`, `telemetry/complaint.rs::forget_with`, `settle_votes`). From the mark on nothing is
   planned or sent; key and records go only after the hub confirmed; exit code 3 while votes stay at the hub.
5. **The notice counts as shown only after it was printed and flushed** (`telemetry/mod.rs::show_first_run_notice_in`).

Smaller: a 200 counts only when it names the revision sent; the votes have a sender lock of their own, a plan waits at most 200 ms and holds no task lock;
`stream_lines()` counts a CRLF as one line end in eight engines; README, CHANGELOG, contract and `engines.md` follow.

**Known and accepted, not findings:** if the hub itself moves to another address, every installation's votes stop until `c3 forget-me` (a migration is
then our job); a crash between writing a new key and its records needs one `c3 forget-me`; a group that never had a duel leaves no trace, so an older copy of
its records can make a vote that the next read of the full records takes back; two histories of one finding with the same newest time and the same number of
events cannot be told apart, the last read counts; a request that timed out here may still reach the hub; votes without a GitHub account can be
mass-produced; the judge can be wrong; the hub is another repository.

**Verified:** a test for every finding; 1381 + 328 library tests, the command tests of the arena, fmt, clippy `-D warnings`.

**Please answer:**
1. Is there a sequence of decisions, links, worktrees, failed requests, lost or damaged files or deletions in which a vote is wrong, lost, doubled, or stays at the
   hub although the deletion was called done?
2. Is there a state of key, hub and records that rule 2 does not cover, or one from which `c3 forget-me` does not lead out?
3. Does any sentence in README, CHANGELOG or the contract say something the code does not do?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 600 words.
