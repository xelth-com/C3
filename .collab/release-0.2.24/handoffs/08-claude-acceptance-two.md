# Acceptance of release 0.2.24, second pass

**Range:** `d513cd6..HEAD` (the patch handed to you; the review records under `.collab/` are left out). The first pass (`.collab/release-0.2.24/handoffs/02-codex-acceptance.md`)
ended HOLD with F02-1..16; every one was checked and is answered. This brief stands alone: C3 is a Rust tool with which one AI coding session asks other
models for reviews; 0.2.24 adds **arena votes** - when the coordinator judged the reviewers' findings, a group of replies to one question becomes a small
signed message for a hub (model names, numbers of problems, nothing else). Contract: `.collab/arena/stage2-contract.md`.

**Sixteen findings became five rules; four cheap reviews of the answers (Grok, Muse, GLM twice: handoffs 04, 06, 09 and 12; the last two ended ACCEPT) found seventeen more points, which sharpened rules 2 and 4.**
1. **Consent is recorded** (F02-1). Every new ledger entry says `"telemetry": "on"` or `"off"` (not a `C3_PLUGIN_COMPAT=1` run); only `on` enters a vote
   (`votes/read.rs`). Nothing recorded before 0.2.24 votes.
2. **Key, hub and records belong together** (F02-2, F02-8, F04-1..3, F06-1, F09-2, F09-4, F12-2, F12-5; `votes/mod.rs`: `not_ours`, `held_back`, `bind`; `votes/key.rs`; `votes/state.rs`). The key
   file names its one hub, the records their voter. A key or records gone, damaged or another's, or another hub: nothing is sent, nothing is made anew,
   `c3 arena` says why, and `c3 forget-me` leads out - at the key's hub, or, without a key, by setting the records aside and saying what stays. A key
   file that holds no key is a lost key: it is kept aside (`arena.key.no-key-<time>`) and named in every outcome, also when its records are gone.
   A lost key's line names a file of ids only where one holds them, and says that a GitHub confirmation made with the key stays too.
3. **What is known is compared per finding** (F02-3, F02-4, F02-5; `c3-core/src/arena.rs`: `Mark`, `marks_of`, `decided_of`; `votes/plan.rs`: `behind`, `take`). A read is
   taken only when it holds every known reply and its folder is as far with every known finding. A read taken says what the case is. The time of a case is the
   coordinator's newest decision; a reply is none. A `--same-as` link is an event of its own.
4. **A deletion is recorded first, then done** (F02-6, F02-7, F02-14, F09-1, F09-3, F09-5, F12-1, F12-4; `forget_in`, `complaint.rs::forget_with`, `settle_votes`). The question of `--local` names the
   votes at the hub; a resumed cleanup settles a pending deletion of the votes; exit code 3 while votes stay. A deletion that is not finished says
   what leads out (`ForgetVotes::line`): a key file that cannot be read or moved, or a hub that is gone, ends when the key file is removed by hand;
   one the hub confirmed and that did not finish here (`Unfinished`) is finished by the next run; one that could not go on says what is recorded.
5. **The notice counts as shown only after it was printed and flushed** (F02-9).

Also: a 200 counts only with the revision sent (F02-11); the votes have a sender lock of their own, a plan waits 200 ms and holds no task lock (F02-12);
`stream_lines()` (F02-13); texts (F02-10, F02-15, F02-16: the contract now says that a withdrawal names no model and so goes out of a waiting case).

**Known and accepted, not findings:** if the hub itself moves to another address, every installation's votes stop until `c3 forget-me` (a migration is then
our job); a crash between writing a new key and its records needs one `c3 forget-me`; a group that never had a duel leaves no trace, so an older copy of its
records can make a vote that the next read of the full records takes back; two histories of one finding with the same newest time and number of events
cannot be told apart, the last read counts; a request that timed out here may still reach the hub; a key file whose seed reads and whose hub line is
lost counts as a lost key (where it voted cannot be known); votes without a GitHub account can be mass-produced;
the judge can be wrong; the hub is another repository; macOS is not supported.

**Verified:** a test for every finding (ten of the first pass and the five of handoff 09 were run red on the old code; the four of handoff 12 are red there by reading only); 1391 + 328 library tests, the arena's command tests, fmt, clippy
`-D warnings`, CI on Linux (two feature sets) and Windows; this pass runs from the candidate itself.

**Please answer:**
1. Is each of F02-1..16 really closed, or only moved?
2. Do the five rules hold: is there a sequence of decisions, links, worktrees, failed requests, lost or damaged files or deletions in which a vote is wrong, lost,
   doubled, sent against the switch or the notice, or stays at the hub although the deletion was called done?
3. Is anything in README, CHANGELOG, the contract or `plugin/skills/` untrue about this?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 700 words.
