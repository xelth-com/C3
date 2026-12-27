# Delta review: the five findings of handoff 33, release 0.2.24 with the arena votes switched off

**Range:** `d30779b..HEAD` (the patch handed to you). This brief stands alone. C3 is a Rust tool with which one AI coding session asks other
models for reviews and runs workers. Release 0.2.24 ships with its arena votes switched off (`votes::switched_on()` is `cfg!(test)`); the
acceptance pass of that release (handoff `33-codex-acceptance-votes-off.md`) confirmed the switch and found five defects in the changes that do
run. This delta answers them. The question is finite: are these five closed, and did the answers break anything.

| Finding | Rule now | Where |
|---|---|---|
| F33-1 blocker: a Vibe worker with a cut record, a log line after it and exit 0 ended `done` | The tolerance for a cut last record belongs to an attempt that was stopped or exited non-zero; an attempt that exited 0 is read strictly (as the consult path does). A Vibe worker, whose stream has no end record, succeeds only when the main session committed assistant text | `work/mod.rs` `classify_attempt` (`cut_allowed = timed_out \|\| exit_code != Some(0)`), `work/engines.rs` `terminal_outcome(.., cut_allowed)` |
| F33-2 major: the first-run notice was not shown when the marker could not be looked up | With the votes off the decision is the one of 0.2.23: `marker.exists()`, anything else shows the notice; the text is written and flushed before the marker | `telemetry/mod.rs` `show_first_run_notice_in` |
| F33-3 major: `c3 forget-me` checked the reference before the question | With the votes off the early check does not run: the reference goes to the question and to the forget, which trims and checks it, as in 0.2.23 | `cli/telemetry.rs` about line 232 |
| F33-4 minor: the texts promised the eval-capture default for every `mcode` process | The texts say reviewer and worker turns; the `--version` probes start no session | `CHANGELOG.md`, `plugin/skills/consult/engines.md` |
| F33-5 minor: the live reader did not strip what the final reader strips | One function (`stream::live_line`) at the one place the live reader hands a line to a tracker; the Claude worker's summary and the Muse summary read records through `stream_line` too | `engines/stream.rs`, `engines/subprocess.rs` about line 1104, `work/record.rs` `summarize_events`, `work/engines.rs` `summarize_muse` |

**So that there is no second round of the same kind,** every hunk of `v0.2.23..HEAD` in `cli/telemetry.rs`, `telemetry/complaint.rs` and
`telemetry/mod.rs` outside `telemetry/votes/` was sorted. Behind `switched_on()` (does not run): the questions and lines of forget-me that name
votes, `votes_part` and its endings in `complaint.rs`, the votes line of the notice, `VOTES_NOTICE`, the notice level. Runs and is intended:
(1) the notice counts as shown only once printed and flushed, and a failed print no longer panics (`telemetry/mod.rs`); (2)
`c3 telemetry --status` prints one new line, "arena votes: not switched on in this release (nothing is recorded or sent)". Ran and was not
intended: the two of F33-2 and F33-3, now gated. Nothing else differs from 0.2.23 there.

**Known and accepted, not findings:**
- `last_event_time` (`work/record.rs:523`, `consult/detach.rs:1330`) parses the last physical line raw, so the shown time of the last event is
  empty when a log line or a prefixed record ends the stream. It was so in 0.2.23; it changes a displayed time only. In the tech debt.
- An attempt that exited 0 with a damaged stream ends `died` with the general reason "the engine reported an error result".
- With exit 0 only Vibe's verdict looks at `malformed`; the other engines need their own end record, which a damaged line cannot fake.
- The trim of the reference in the votes-on branch of forget-me has no test (that branch does not run).
- Files of an unreleased build of this branch are neither named nor removed (no tag holds the votes code, the hub has no arena endpoint).
- The inside of the votes machinery is out of scope: it does not run.

**Verified:** each fix has a test that was red before it - `f33_1_a_cut_vibe_stream_that_exited_0_died` (the exact stream of F33-1),
`f33_1_a_vibe_worker_is_done_only_on_a_committed_answer`, `the_notice_shows_when_its_marker_cannot_be_looked_up` (through the binary; the
case that can be built on Windows is a home whose name the system refuses, the `.codex`-as-a-file case runs on every platform and is the red
one on Linux), the two inputs of F33-3 inside `votes_are_switched_off`, `f33_5_a_prefixed_tool_call_opens_and_closes_live` (through
`read_stream_growth`), two summary tests. Runs on this tree: `cargo test -p c3 --lib` 1426 passed; `-p c3 --test telemetry` 39;
`-p c3-cli --test arena_votes --test arena` 2 passed + 3 ignored, 1 passed; the two `work_isolate` tests that run a fake Vibe worker (their
fake records got the real `"type":"message"`) pass; clippy `-D warnings` and fmt clean. Not run locally: the other c3-cli tests with fake
engines and Linux (CI runs them).

**Please answer:**
1. Is each of the five closed? For F33-1: is there still a stream with which a worker of any engine ends `done` (exit 0) without the engine's
   own evidence of a finished turn? Does the strict read with exit 0 turn a healthy finished worker into `died` for any engine?
2. Does the requirement of committed text fail a real finished Vibe worker (look at the fixtures of real streams in `engines/vibe.rs`)?
3. Did a fix change anything else a user of 0.2.23 would meet?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete input and what goes wrong. At most 400 words.
