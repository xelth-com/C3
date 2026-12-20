# Handoff 42 - Claude: the votes client (C3) - acceptance of the client's behaviour, the answers to the closure pass

Date: 2026-12-20. New thread. The object is the client's behaviour as brief 38 (`.collab/votes-b/handoffs/38-claude-client-acceptance.md`)
defines it: the running `c3` keeps K1-K23 of `docs/votes-client.md`. The contract `.collab/arena/votes-b.md` is frozen; rulings H1-H4 and
R1-R42 are in `.collab/votes-b/state.md`. The known rubs of brief 38 stand as they are named there.

Astra's closure pass is `.collab/votes-b/handoffs/41-codex-client-closure.md`: HOLD, 11 C (F41-1..11) and a note (F41-12). All were true,
all are answered, by kind. The change is the patch that comes with this brief.

## What is asked

1. F41-1..F41-12: closed, or still open - with the path that still shows it.
2. Did an answer bring a C of its own: a sequence in which the changed code breaks a sentence of K1-K23, or a changed sentence says what
   the code does not keep?
3. Is there, anywhere in the client, a sequence in which it signs with a key it may not use, sends something other than the three forms,
   sends from a run that is not allowed, loses a deletion the user asked for, or reports a deletion that did not happen?

A sentence that could be put better, and a state that only a hand-written file makes, are notes: they do not hold the client.

## The answers

| Findings | Answer | Shown by |
|---|---|---|
| F41-1, 3, 4 | One function, `telemetry/answer.rs` `whole_body`, reads the answers that confirm a deletion or a vote: as long as `Content-Length` says, at most 64 KiB, not sent in chunks. The instance's DELETE follows no redirect and needs `"ok": true`; `c3 complain` follows none either | `an_answer_that_did_not_come_whole_has_no_body`, `only_a_whole_yes_confirms_a_deletion`, `a_redirected_complaint_is_not_delivered`; the binary: `an_answer_that_is_not_whole_confirms_nothing` |
| F41-2, 11 | `read_record` tells no record, a file that is none, and one that cannot be read now apart; only the first counts as gone. The promise in `retry_words` and the claim about the intake are deleted. The same kind, found by looking for it: a stored reference that cannot be read counted as none, and `--local` removed it; `stored_reference` says it now | `a_record_that_cannot_be_read_is_not_a_finished_deletion`; the binary: `forget_me_deletes_the_votes_first`, case `me-unread` |
| F41-5 | `--public-ref` is optional instead of empty by default; a blank one is refused, by `c3 telemetry --forget` too | the binary: `forget_me_deletes_the_votes_first`, case `me-typed` |
| F41-6 | What the hub answered about a message whose file is gone is said, each different answer | `a_refusal_of_a_message_that_is_gone_is_said_and_not_put_off` |
| F41-7 | No pause past the end of a wait for a lock, and no attempt after it | `a_wait_for_a_lock_ends_when_it_should` |
| F41-8 | The notice and README give an example of a message without model names instead of a rule | the texts |
| F41-9 | `--sent` and `--status` name what the files hold; what another run will do is no longer said | `what_is_shown_is_true_in_every_state` |
| F41-10 | No detached sender starts for an intake that is refused | `no_sender_starts_for_a_refused_intake` |
| F41-12 | `vars_os`, in `maintain/env.rs` too | `test_hooks.rs` |

The tests of F41-1 to 7 failed on the old code.

## What has been run

- Readings of these answers (task `votes-b-delta`, brief 13): GLM-5.4 ACCEPT, Muse contributor and MiniMax-M4 HOLD; eight different findings,
  one refuted, the others answered. Nobody has read those last answers.
- Locally, Windows, on the commit under review: 108 unit tests of votes, telemetry and environment, `tests/telemetry` 44, `arena_votes` 12,
  `notspooled_parity` 21, `telemetry_parity` 14, clippy with `-D warnings`. CI on 2241c66 (run 50652720334), which holds all answers
  but the last: green on all four jobs, Windows and Ubuntu.
- A live turn with a binary of 4f7d8b3's code, real reviewers and the real hub: five votes sent, acknowledged and deleted. The hub's answers
  carry a `Content-Length` and are not chunked. The turn is repeated with the final candidate before the tag.

## Verdict wanted

ACCEPT or HOLD of the client's behaviour, with the count of C; then the notes.
