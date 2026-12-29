# Handoff 02 - GLM (zcode): reply

Date: 2026-12-29 17:48 local. Author: GLM (zcode) (model glm-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: glm-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 41 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: a5909d98-908f-413b-93dc-c1a402d06bbd.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-4bdb78be2c254b96befeac01de0853c9.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-082c6b479e1e4128bf240fc9ae2b02b6` of HEAD bffa8a662992041c6e2d88707bb75429881103ec (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_0a8a91f8-4e6e-45e9-b4e0-97c4428a49fc` (source: events).
Brief: `.collab/answers4-030-b/handoffs/01-claude-diff-review.md` (sha256 fc278c31dab2). Reviewed: bffa8a6, base bffa8a662992041c6e2d88707bb75429881103ec, tree sha256 768cd62484b4, 0 changed files.
Bridge outcome: usable reply. Wall time: 904.6 s. Tokens: in 2676697 (cached 2562240), out 63016, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All four fixed findings (1, 2, 5, 6) are closed by the code as ruled, the answers bring no defect that breaks a promise, loses or leaks data, or breaks an ordinary run, and no released version could have written the state findings 3 and 4 need. Findings: 0 blocker, 0 major, 0 minor, 4 note (F02-1..F02-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-reply.reply.json`.
Raw event stream: `handoffs/02-zcode-reply.events.jsonl`.
Verbatim reply follows.

---

## Verdict: ACCEPT

Read: the brief, the whole patch, `KeyScrub` and `record` (`qwen.rs:597-899`), `publish_scrubbed` with its caller and `withhold` (`1068-1138`, `2589-2637`), `read_qwen_events` and the reply choice (`1736-1904`, `2203-2221`), `qwen_turn_salvage`, the scrubber tests (`3719-3900`), `detach.rs:400-563`, `record.rs` (`is_pending`, `run_dirs`), `run_fs::create` and `write`, the CHANGELOG headings, the tags and a tree at 0.2.28.

### 1. Closed as ruled: yes, all four

- **1** closed. `clean_parts` (`qwen.rs:795-821`) puts the marker in the part where the value starts and cuts only the straddled remainder from the next parts: no text changes its part, and the move of the whole join into the last part is gone. A value the join holds only behind split escapes gives `Split::Unplaced`; `clean_stream` raises `unplaced` (`:762`), `publish_scrubbed` fails before a destination is opened (`:1098`), and the caller blanks the stream and `withhold`s the turn (`:2603-2632`). `answer.max(other)` keeps the worse verdict. The old trigger ends as a withheld turn, never as an answer.
- **2** closed. `write` (`:1084-1088`) records a destination in `made` right after `create` succeeds and before `write_all`; any later `Err` in the loop fails `done`, and every file in `made` is removed (`:1121-1125`). A refused open returns before the push, so that destination is left alone. `:3744-3755` proves the refused-open half.
- **5** closed. `record` (`:876-897`) no longer asks for text: with an accepted init and no guard it emits the synthetic `tool_use` parts and drops empty text parts, and with nothing else returns the init and the line; a guard refusal or a missing init returns the line only. `:3790-3795` proves two tools and no text.
- **6** closed. Every poll adds each pending run of the current selection to `waiting` (`detach.rs:503-513`), and the disappearance check runs first on the next poll (`:497`): a later run whose record goes away ends with exit 1. A timeout with a later run still pending still ends with 2 (`exit_of`).

### 2. New defects: none that break a promise, data or an ordinary run

A stream without the value returns at `Split::None`; login mode has no scrub; `--wait` waited for later pending runs before - only the disappearance check grew. Four notes (findings 1-4), none a condition of acceptance.

### 3. Findings 3 and 4: the ruling is not wrong for a released version

The newest tag is `v0.2.28`; there is no `v0.3.0` tag. A tree at version 0.2.28 (the `agy-window` worktree, branched from the `Release 0.2.28` commit) has no `crates/c3/src/engines/qwen.rs` and neither `unredacted` nor `key_in_changes` under `crates/`; the CHANGELOG lists the engine only under 0.3.0 Added. No release could write the state both findings need. Only a run of development build `06107e5` could; mimo endpoint workers, which releases do have, never wrote either marker. That is outside the question.

### Not read

`consult/orchestrate/mod.rs`, `isolate/runtime.rs`, `reconcile.rs`, `consult/secondary.rs`, the 0.2.28 CHANGELOG text beyond its headings, commit `06107e5` itself. Nothing was run.

## Requested checks

- RC1 (finding 2), repo root, workspace-write, 15 min: a throwaway test calls `publish_scrubbed` with a 4 KiB event stream from a child under `prlimit --fs=512` (or `sh -c 'ulimit -f 1; ...'`). `Err` and no `to.events` afterwards settles that a partial write is removed.
- RC2 (question 3), repo root, read-only, 1 min: `git tag --contains 06107e5` and `git grep -l -e unredacted -e key_in_changes v0.2.28 -- crates`. Both print nothing: the claim holds from history, not only from the tags and the 0.2.28 tree.
- RC3 (finding 1), repo root, workspace-write, 10 min: `for i in 1 2 3 4 5; do cargo test -p c3-cli --test run_dirs_swap a_wait_says_when_a_later_runs_record_is_gone -- --nocapture; done`. With the assertion of the remedy, every run shows `waiting for 1 work run`: the new path was taken.
- RC4 (finding 3), repo root, read-only, 10 min: search `consult/orchestrate/secondary.rs` and `mod.rs` for a read of the secondary events file after a turn with `withheld` set. None: a stale record is never used.

---

### Findings

- **F02-1** [note] `crates/c3-cli/tests/run_dirs_swap.rs:613`, `crates/c3-cli/tests/run_dirs_swap.rs:577` - The regression for finding 6 proves the new path only when run B's record appears after the waiter's first selection; otherwise B is in the initial `waiting`, which the old code checks the same way, and the test passes without exercising the fix. B's record lives about 3 s against a 2 s poll, and B goes on running for about 20 s after the test ends. Trigger: A board where the waiter's first poll comes after B's record exists (slow start), or a poll gap over 3 s. Evidence: read-code: B is started 500 ms after the waiter and its directory is renamed away 3000 ms later; nothing ties B's record to a poll the waiter has already made, and the output is not checked for the count of the first selection.; read-code: The initial `waiting` holds every run selected before the first poll, and a missing one of those ends with exit 1 exactly as before the patch. Verify: Add the assertion of the remedy and run the test ten times under load: a slow start fails it instead of passing silently. Remedy: Assert that the waiter's first line says `waiting for 1 work run` (the initial set was run A alone), and stop run B at the end of the test.
- **F02-2** [note] `crates/c3/src/engines/qwen.rs:1085`, `crates/c3/src/engines/qwen.rs:3745` - No test exercises the trigger of finding 2 of the third pass, a write that fails after the destination was opened; the only failure test refuses the open. The fix is right by reading, but the removal of a partially written file is unproven. Trigger: ENOSPC or a file-size limit after a prefix of the event record was written. Evidence: read-code: `to.events` is made a directory so `create` is refused; no case opens the destination and fails afterwards. Verify: RC1. Remedy: A test that runs the publish from a child under a file-size limit (`ulimit -f 1`) and asserts `Err` and that the destination is gone.
- **F02-3** [note] `crates/c3/src/engines/qwen.rs:1098`, `crates/c3/src/engines/qwen.rs:3799` - An unplaced turn fails before `to.events` is opened, so whatever lay there under the same `TurnFiles` stays; `secondary` is one `TurnFiles` for format repair, timeout continuation and read-insist. The turn's own text is not used (the caller blanks the stream) and the older content was scrubbed, so this is not a leak; but the new test asserts only `is_err()` and leaves the previous record in place unchecked. Trigger: A withheld secondary turn after a secondary turn that published under the same engine. Evidence: read-code: The `Err` returns before `write`, so `made` stays empty and nothing is removed.; read-code: `secondary` is shared by several secondary turn kinds.; inferred: `to.events` still holds the `quiet` record written at :3792 after the unplaced publish fails; nothing asserts otherwise. Verify: RC4. Remedy: Hardening beyond the ruling: on any `Err` also remove the turn's destinations that this call did not make, and assert in the test that neither destination exists afterwards.
- **F02-4** [note] `crates/c3/src/engines/qwen.rs:810` - `clean_parts` applies the hits of one form last-first on parts that earlier replacements have already changed. For a periodic value long enough to overlap itself, the offsets of an earlier hit can fall inside a multibyte character and `replace_range` panics. The loop is unchanged by this patch, a real key is not periodic, and the cost is a failed turn, not a leak. Trigger: A periodic value (for example `ab` repeated twenty times) straddling two text parts, followed by multibyte text. Evidence: inferred: `hits` are offsets into the join taken before the loop; `rev()` keeps earlier offsets valid only for hits that do not overlap, and the marker's length differs from the form's. Verify: A unit test with `KeyScrub::new` on that periodic value and the two parts, under `catch_unwind`. Remedy: Replace one hit at a time on the current join (recompute `match_indices` after each replacement), or replace non-overlapping hits only.

### Prior findings

_(none)_

## Verdict: ACCEPT

All four fixed findings (1, 2, 5, 6) are closed by the code as ruled, the answers bring no defect that breaks a promise, loses or leaks data, or breaks an ordinary run, and no released version could have written the state findings 3 and 4 need.

### Blockers

_(none)_

### Unproven scenarios

- No test fails a write after the destination was opened (the trigger of finding 2 of the third pass); only the refused open is tested (RC1).
- The `--wait` regression takes the new path only if run B's record appears after the waiter's first poll (RC3).
- The unplaced publish is asserted as `is_err()` only; the state of the destinations afterwards is not asserted (RC4).
- History: the tags, a 0.2.28 tree and the reflogs were read; commit `06107e5` and its contents were not (RC2).
- The panic with a periodic value in `clean_parts` (finding 4) was reasoned, not run.

### First-run checklist (observable)

_(none)_
