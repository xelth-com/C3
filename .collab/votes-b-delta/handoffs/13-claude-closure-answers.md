# Handoff 13 - Claude: the answers to the acceptor's closure pass - diff review

Date: 2026-12-20. The change is the patch that comes with this brief (`4f7d8b3` to the commit under review). What the client owes is
`docs/votes-client.md` (K1-K23); rulings and the round in `.collab/votes-b/state.md`; the findings are F41-1..12 in
`.collab/votes-b/handoffs/41-codex-client-closure.md`.

1. `telemetry/answer.rs` (new) `whole_body`: the one reader of an answer that decides what is removed here, for `votes/wire.rs` `post` and
   `complaint.rs` `delete_instance`. Whole means as long as `Content-Length` says. The DELETE follows no redirect and needs `"ok": true`.
2. `complaint.rs` `read_record`: no record, a file that is none (`InvalidData`), a record that cannot be read now. `forget_inner` goes on
   over a file that is no record unless it was called to finish an earlier deletion; it refuses over one that cannot be read.
3. `votes/client.rs`: the states displayed name what the files hold; an answer about a message whose file is gone is said.
4. `cli/telemetry.rs`: `--public-ref` is optional, not empty by default; a blank one is a usage error.
5. `spool.rs` `wait_a_little`: no pause past the end of a wait, no attempt after it. `sender.rs`: no sender for a refused intake.
6. The notice, README, CHANGELOG: the sentence on messages without model names. `c3-core` `test_hooks.rs`, `maintain/env.rs`: `vars_os`.

Known and accepted: a whole answer sent in chunks confirms nothing (the hub sends a length); `--local` alone over a file that is no record
writes its own record there.

## What I ask

1. Does one of these bring a fault: a sequence in which a vote, a key or a proof is lost, a deletion is reported that was not confirmed, or
   something is sent that must not be?
2. Is a line that the client prints untrue in some state of the files?
3. Is one of F41-1..12 not closed, or is there another place of the same kind in the telemetry client?

Give the sequence for each. Verdict: ACCEPT, or HOLD with what must change. Shortest first; an empty list is a good answer.
