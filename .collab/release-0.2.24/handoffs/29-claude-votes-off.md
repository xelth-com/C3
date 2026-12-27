# Diff review: 0.2.24 ships with the arena votes switched off

**Range:** `ad576a0..HEAD` (the patch handed to you). C3 is a Rust tool with which one AI coding session asks other models for reviews. The work of
0.2.24 was "arena votes": signed messages about reviewers' findings for a hub, with a key and records in the telemetry home
(`crates/c3/src/telemetry/votes/`). Four acceptance passes did not converge and a council (`.collab/votes-determinism/handoffs/`) advised to replace
the design. The operator decided: **0.2.24 ships with the votes switched off**; they return in a later release, redesigned.

What the patch does:
- `votes::switched_on()` (`crates/c3/src/telemetry/votes/mod.rs`) returns `cfg!(test)`: on only in the unit tests of the `c3` crate, off in the
  released binary and in every integration test.
- Every way into the module from outside asks it first: `after_decision`, `after_arena`, `sender_due`, `send_due*`, `plan_in`, `plan_call`,
  `forget_in`, `forget_alone`, `to_forget`, `forget_pending`, `print_sent`, `confirm_github`, `link_and_wait`, `forget_github`, `unlink_in`,
  `status_line`, `status_lines`; the telemetry notice (`telemetry/mod.rs`: the 0.2.23 text, marker level 1, `votes_notice_shown*` false);
  `c3 forget-me` and `--local` ask and say what 0.2.23 did (`cli/telemetry.rs`, `telemetry/complaint.rs`); the three `c3 arena` flags of the
  votes are hidden from the help and print one line.
- A test through the real binary (`crates/c3-cli/tests/arena_votes.rs`, `votes_are_switched_off`): a decision, `c3 arena`, `--sent`,
  `--confirm-github`, `--forget-github`, a flush, `c3 telemetry --status`, `c3 forget-me --local --yes`; then no entry of the telemetry home starts
  with `arena`, the loopback hub saw no arena request, no line speaks of votes but the "not switched on" ones, the notice has no votes sentence and
  its marker says 1. The three older tests of that file are ignored.
- README, CHANGELOG, `plugin/skills/consult/reference.md`: the votes are described as built and not switched on; README is the 0.2.23 text
  plus two notes. `.collab/arena/stage2-contract.md` says it is not in force.

**Not to review:** the inside of the votes machinery (its state, plans, deletion) - it does not run. A finding there counts only if it shows a way
to run it, or to make one of its files, with the switch off.

**Please answer:**
1. Is there any path in the released binary (CLI commands, the MCP server's tools, the detached sender, the spool's flush, `c3 work`, a hook) on
   which, with the switch off, a file of the votes is created in the telemetry home (`arena.key`, `arena-votes.json`, a lock, `arena-plan-owed`,
   `arena-forget-owed`), a request goes to the hub's arena endpoints, or a key is made? Look for a way into `votes::` that the list above misses
   (`grep -rn "votes::" crates/`), and for code outside the module that does such a thing itself.
2. Does any line a user can see (output, `--help`, the notice, README, CHANGELOG, the skill reference) still say or imply that a vote is, was or
   will be sent or deleted by this release? Does `c3 forget-me` say or ask anything that 0.2.23 did not?
3. Does the switch change anything else of 0.2.24 or 0.2.23 behaviour (the local `c3 arena` table, telemetry events, complaints, forget)?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete command and what goes wrong. At most 400 words.
