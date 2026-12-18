# Acceptance of release 0.2.24 - with the arena votes switched off

**Range:** `v0.2.23..HEAD` (the patch handed to you; the review records under `.collab/` are left out). This brief stands alone. C3 is a Rust tool
with which one AI coding session asks other models for reviews.

**What this release is now.** Its main work, the arena votes (`crates/c3/src/telemetry/votes/`), was refused in four acceptance passes
(handoffs 02, 13, 20, 28) and a council (`.collab/votes-determinism/handoffs/`, your answer is 02) advised to replace the design. The operator
decided: **0.2.24 ships with the votes switched off**; they return redesigned in a later release. So the question of this pass is finite: the
switch, and the other changes of 0.2.24 that do run.

**The guarantee to check (this is the whole promise about votes):** in the released binary nothing of the arena votes runs - no file whose name
starts with `arena` is created in the telemetry home, no key is made, no request goes to the hub's arena endpoints (case, forget, GitHub
link/poll/unlink), no sender is started for votes, and no line a user sees says that a vote is, was or will be sent or deleted by this release;
`c3 forget-me` and the telemetry notice ask and say what 0.2.23 did.

**How:** `votes::switched_on()` returns `cfg!(test)` (on only in the unit tests of the `c3` crate). Every way into the module from outside asks
it as its first statement: `after_decision` (`findings_tool/mod.rs`), `after_arena` (`arena.rs`), `sender_due`, `send_due`, `send_due_with`,
`send_due_in` (`spool::flush_now`), `plan_in`, `plan_call`, `forget_in`, `forget_alone`, `to_forget`, `forget_pending` (`cli/telemetry.rs`,
`telemetry/complaint.rs`), `print_sent`, `confirm_github`, `link_and_wait`, `forget_github`, `unlink_in` (`cli/arena.rs`: the three flags are
hidden and print one line), `status_line`, `status_lines`; the notice in `telemetry/mod.rs` (`show_first_run_notice_in`: the 0.2.23 text, marker
level 1; `votes_notice_shown_in` false).

**What else 0.2.24 changes and does run** (all in the patch): a link between findings is a history event of its own
(`c3-core/src/findings.rs`, `findings_tool/mod.rs`); every ledger entry says `"telemetry": "on"|"off"` (`consult/orchestrate/`); the arena
prefers the model the claude engine's stream named (`c3-core/src/arena.rs`, which also holds the cases, digests and marks the local table and
the switched-off votes share); `MCODE_DISABLE_EVAL_CAPTURE=1` for every `mcode` C3 starts (`engines/mcode.rs`); the notice counts as shown only
when printed (`telemetry/mod.rs`); line numbers with CRLF and the skipping of a vendor CLI's own log lines (`engines/stream.rs` and the engines);
`mistral-medium`/`devstral-medium` keep their names (`c3-core/src/host.rs`, `telemetry/classes.rs`).

**Out of scope:** the inside of the votes machinery (state, plans, deletion, marks as far as only votes use them). It does not run. A finding
there counts only if it shows a way to run it, or to make one of its files, with the switch off.

**Known and accepted, not findings:** files of an UNRELEASED build of this branch (`arena.key`, `arena-votes.json`, ...) are neither named nor
removed - no released version ever made one (no tag holds the votes code) and the deployed hub has no arena endpoint (POST and GET
`/T/v2/arena`: 404), so nothing of theirs is at the hub (handoffs 30 F30-1, 31 F31-1); the unit tests of the `c3` crate run the machinery
with the switch on, three integration tests of the votes are ignored; the ledger member `"telemetry"` is written and nothing sends on its
account in this release; macOS is not supported.

**Verified:** `votes_are_switched_off` (`crates/c3-cli/tests/arena_votes.rs`) through the real binary: a decision, `c3 arena`, the three
flags, `--help`, a flush, the status, `c3 forget-me` without a reference, with a stored reference answered no, and `--local --yes`: no entry
of the telemetry home starts with `arena`, the loopback hub saw no arena request and no request to the intake's delete, no line speaks of
votes but the "not switched on" ones, the notice is the 0.2.23 text with marker 1. It was red before the switch and with a flipped `hide` or
a changed word of the question. 1419 library tests, the telemetry and arena command tests, fmt, clippy `-D warnings`; CI of the commit before
the last test edit: Linux green. Two cheap reviews of the switch: handoff 30 (GLM: ACCEPT), 31 (Muse: HOLD on the unreleased-build files only).

**Please answer:**
1. Does the guarantee above hold: is there a path in the released binary (a CLI command, an MCP tool, the detached sender, the spool's
   flush, `c3 work`, a hook, `c3 maintain`, `c3 doctor`) on which, with the switch off, it is broken? Look for a way into `votes::` that the
   list misses and for code outside the module that does such a thing itself.
2. Does `c3 forget-me` (with a reference, without, `--local`, a cleanup that is due) ask, say or do anything 0.2.23 did not?
3. Do the changes that run hold - is one of them wrong in a way a user would meet?
4. Is anything in README, CHANGELOG or `plugin/skills/` untrue about this release?

Verdict ACCEPT or HOLD. A blocker or major needs the place in the code, the concrete command or input and what goes wrong. At most 600 words.
