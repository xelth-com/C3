# Handoff 40 - Claude: the votes client (C3) - acceptance of the client's behaviour, closure pass

Date: 2026-12-20. New thread. Your decision pass is `.collab/votes-b/handoffs/39-codex-client-acceptance.md`: HOLD, 16 C (F39-1..16) and
a note (F39-17). All were true; all are answered. This is the one closure pass on this object. The contract
`.collab/arena/votes-b.md` is frozen; the client owes K1-K23 of `docs/votes-client.md`; rulings H1-H4 and R1-R42 are in
`.collab/votes-b/state.md` (R40 to R42 are new). The change is the patch that comes with this brief (`e115899`,
the commit of your first pass, to the commit under review; sources and documents).

## What is asked

1. For each of F39-1..F39-17: closed, or still open - with the path that still shows it.
2. Did an answer bring a C of its own: a sequence in which the changed code breaks a sentence of K1-K23, or a changed sentence says what
   the code does not keep?

A finding outside the changed code that your first pass could have made is welcome as a note. It holds only if it is a sequence in which
the client signs with a key it may not use, sends something other than the three forms, sends from a run that is not allowed, or reports
a deletion that did not happen.

## The answers, the behaviour first

| Finding | Answer | Shown by |
|---|---|---|
| F39-1 | An answer cut off or longer than 64 KiB keeps its status and loses its body (R40) | `an_answer_that_did_not_come_whole_has_no_body`; the binary: `an_answer_that_runs_on_confirms_nothing` (your RC1) |
| F39-2 | A stored reference that is none counts as none, the one of a pending deletion too; only a typed one is refused (R41) | the binary: `forget_me_deletes_the_votes_first`, case `me-bad-ref` (your RC2); `a_malformed_stored_reference_stops_nothing` |
| F39-3 | A key file longer than 1 MiB cannot be read (R40, R12); a message file that long is no message and goes (K5) | `a_key_file_that_is_too_long_holds_no_key` (your RC3), `a_message_file_that_is_too_long_goes` |
| F39-4 | A switch that is no text is off; an intake that is no text sends nothing, `C3_TELEMETRY_HUB` too | `a_switch_that_is_no_text_is_off`, on Windows and Unix (your RC3) |
| F39-5 | A message is looked for and queued in one hold of `arena.key.lock`; its file changes after an answer in one | `a_queued_message_changes_under_the_lock_alone`, for 200, 429 and 400 (your RC4) |
| F39-6 | One end time for the whole sender, its waits for the lock included; a deletion asks for its time right before it goes out | `a_wait_for_the_lock_counts_against_the_bound`, lock held 1.2 s and 4 s against a bound of 3 s (your RC5) |
| F39-7 | The yes is handed on with the deletion it was given for (`finish_forget`); another one, or none, removes nothing | `finishing_an_earlier_deletion_never_starts_another` |
| F39-8 | The help of `--local` says that the arena votes are deleted at the hub all the same | `cli/telemetry.rs` |
| F39-9..11 | The notice and README name the setting that sends elsewhere, refuted findings, lesser claims, and what a case that does not count or is too large sends | `the_notice_names_the_votes_once` and the texts |
| F39-12..15 | `--sent`, `--status`, `--forget`: the words say what is here and name the commands that act, and what a run already sending may still do | `what_is_shown_is_true_in_every_state`, `both_key_files_there_and_the_active_ones_messages_wait` |
| F39-16 | Whether the intake deleted events and complaints is said to be unknown | `tests/telemetry.rs` |
| F39-17 | `FileRead` shows a length instead of its bytes | `c3-votes-client/src/rows.rs` |

The tests of F39-1, 2 (the pending one), 3, 4, 5, 6 and 12 were run against the old behaviour and failed there.

Also new in the patch: Google's `gemini-helium-*` is in the closed lists of names (their digest is pinned anew, the counting's is the
same; R42) and takes Hydrogen's rung on the ladder in `panel/plan.rs`; the version is 0.2.25.

## Read since your pass

Task `votes-b-delta`, each verdict and reason in its `findings.json`: DeepSeek-Flash read the commit of your pass (seven small findings, six
answered). MiniMax-M4 read the answers: HOLD, six findings, three answered, one refuted by the HTTP library's source, two left with their
reason. GLM-5.4 and Muse contributor read them again: both ACCEPT, nine small findings, all answered. Muse and Mistral 5 Flash read those
answers: both ACCEPT, four findings on words and a count, answered (nobody has read these last answers); the cap of `c3_work`'s wait is debt outside this object.

## What has been run

- Locally, Windows, on the commit under review: 92 unit tests of votes and telemetry, `tests/telemetry` 41, `arena_votes` 12,
  `notspooled_parity` 21, `telemetry_parity` 14, clippy with `-D warnings`. CI: green on all four jobs, Windows and Ubuntu, for cd83279 (run
  50638419907), which holds all answers but those to the last two readings; 96c02fe green on the three Ubuntu jobs, Windows running.
- The live turn your first brief describes was made with fdb007e. It is repeated with the final candidate before the tag.

`C3_TELEMETRY_HUB` is C3's own override for tests and stands in no text for users. A message whose answer could not be noted is sent again;
the hub keeps one copy. Known rubs R13, R15, R23, R38, R39, F35-4, F35-6, F36-1 and F36-2 stand as your first brief (38) names them.

## Verdict wanted

ACCEPT or HOLD of the client's behaviour, with the count of C; then the notes.
