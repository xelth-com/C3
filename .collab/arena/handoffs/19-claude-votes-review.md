# Diff review: an installation's arena results become signed votes (stage 2, C3's side)

Range: `main...feat/arena-votes` (734a182 and the commit after it). You read; you change nothing. Contract: `.collab/arena/stage2-contract.md` (section "C3" above all);
why: `.collab/arena/design-stage2.md`. The other side (the hub) is another repository and reviewed there.

**What it is.** `c3-core/src/arena.rs` builds cases from the ledgers and findings; new is the content digest of a case, the time of its newest decision, the groups that count no more,
and `case_vote`. `c3/src/telemetry/votes/`: `read.rs` (records -> outcomes), `plan.rs` (known state + outcomes -> revisions, withdrawals, waiting), `state.rs` (the file and
its lock), `key.rs` (the signing key), `send.rs` (one request, one decision), `mod.rs` (planning after a decision, sending inside the flush, forget, the GitHub
confirmation). Hooks: `findings_tool/mod.rs`, `arena.rs`, `telemetry/spool.rs` (`flush_now`), `telemetry/complaint.rs` (the deletion transaction), `telemetry/mod.rs` (the notice).

**Already shown.** fmt, clippy, 1349 + 328 unit tests, a command test against a loopback hub; live: two real cases of this repository planned, sent to the real hub code with a real
database, confirmed, unlinked, and deleted by `c3 forget-me`. Do not run builds.

**Look for, in this order**
1. Something leaves the machine that must not: a name outside the closed lists or the published set, a task, path, purpose or text; a vote while telemetry is off, for a run made
   with `--telemetry off`, before the notice was shown, to another host than the intake; the key in a message, a log or a file others can read.
2. A wrong vote: a case or its numbers differ from what `c3 arena` counts locally, an old state over a newer one (two worktrees of one project), a withdrawal of a case that was
   only not read, two ids for one case, a vote lost or sent twice after a crash at any point between planning, sending and recording the answer.
3. Forgetting: votes left on the hub although the program says they are deleted; the key gone while votes remain; a deletion that can never be finished; forgotten cases
   sent again.
4. The user's command harmed: `c3 findings` or `c3 arena` failing, hanging or slow because of the votes; a lock held while the network is asked; two processes at once.
5. The `model_key` change for `mistral-medium` / `devstral-medium` and the longer model lists: anything that relied on the old behaviour.

**Known and accepted**: nobody can prove that a review took place; the intake could connect a vote and an event that arrive together (it stores no address); due votes go out with the
next flush, there is no timer; the owner-only file mode is for Unix, on Windows the file inherits the profile's rights.

Report only what you can show at a line, with the input that triggers it. No style remarks. If nothing is wrong, say ACCEPT.
