# Handoff 35 - GLM (zcode): delta-after-33-glm

Date: 2026-12-18 23:03 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 51 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: b95a179c-0eae-45d0-9b95-31bb8d218ce7.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-dd7c44fbecb24663ba4e2b6a47d69534.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-0b58b5d110bf45ff9c3a9c4bb7821ca7` of HEAD a05236637de70701f2210757ae4b1babd1a02554 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_16e1bea3-36ee-44fd-957f-8a0c9d6a54b1` (source: events).
Brief: `.collab/release-0.2.24/handoffs/34-claude-delta-after-33.md` (sha256 aab5e972704a). Reviewed: a052366, base a05236637de70701f2210757ae4b1babd1a02554, tree sha256 f055c900f3b3, 0 changed files.
Bridge outcome: usable reply. Wall time: 990.2 s. Tokens: in 5187609 (cached 4987008), out 57197, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - F33-2 to F33-5 are closed and nothing else changed for a user of 0.2.23, but F33-1 is closed only for the recorded stream: a Vibe worker that broke off after interim committed text still ends done on exit 0. Findings: 0 blocker, 1 major, 0 minor, 1 note (F35-1..F35-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/35-zcode-delta-after-33-glm.reply.json`.
Raw event stream: `handoffs/35-zcode-delta-after-33-glm.events.jsonl`.
Verbatim reply follows.

---

## Verdict: HOLD

**1. The five.** F33-2 closed: `telemetry/mod.rs:242` decides on `marker.exists()`; the marker follows a printed, flushed notice. F33-3 closed: off, the untrimmed reference reaches the question (`cli/telemetry.rs:232`) and `complaint.rs:611-639` trims and refuses it. F33-4 closed: the variable is set only in the mcode engine's spawn (`engines/mcode.rs:247`); the `--version` probes never get it. F33-5 closed: the one live hand-off (`subprocess.rs:1104`) uses `live_line`; the Claude worker and Muse summaries use `stream_line`; the plugin spelling is unchanged.

F33-1: closed for the recorded stream, not its class (**finding #1, major**). A Vibe worker is `done` on *any* committed assistant text (`work/engines.rs:1154`; `text` spans the whole stream, `vibe.rs:749-753`). `vibe_trailing_effect.events.jsonl` cut after line 3 or 4, exit 0, no torn line: still `done`, `report.md` saying 'I will read the file first.' The consult path refuses that stream (`vibe.rs:1049`).

The other eight engines need their end record for `done`; none ends `done` on exit 0 without it. Only Vibe's verdict reads `malformed`, so the strict read turns no healthy worker into `died`; stopped and non-zero attempts read as before.

**2. Real Vibe fixtures.** No failure. All four end with a committed main-session assistant message after the last completed read (`vibe_ok` line 3, `vibe_tools` line 4, `vibe_readonly` line 9, `vibe_trailing_effect` line 5). Only `vibe_ok` is asserted through `classify_attempt`.

**3. Anything else for a user of 0.2.23?** No regression. Visible: a prefixed record now counts in the Claude worker and Muse summaries; a Vibe attempt with no committed text ends `died` with 'no terminal event' instead of 'reported success but exited N'. The strict-read sentence of the CHANGELOG names no engine (finding #2, note).

## Requested checks

- **RC1** (finding #1), repo root, workspace-write: beside `vibe_attempt` in `crates/c3/src/work/mod.rs`, test the first 3 and the first 4 lines of `vibe_trailing_effect.events.jsonl` (newline-terminated, `false, Some(0)`), asserting `done`; `cargo test -p c3 --lib <test>`. Passing as the code stands confirms it; after the remedy expect `died` for both, `done` for the four whole fixtures. One run.
- **RC2**, repo root, workspace-write: `cargo test -p c3-cli --test work_isolate --test vibe_engine --test arena_votes`; all green settles the fake-engine suites not run locally. One build.

Not read: `telemetry/votes/`, `complaint.rs` outside `forget_with`, the notice constants, Linux.

---

### Findings

- **F35-1** [major] `crates/c3/src/work/engines.rs:1154`, `crates/c3/src/engines/vibe.rs:749`, `crates/c3/src/work/mod.rs:5956`, `CHANGELOG.md:63` - F33-1 is closed only for the recorded stream. A Vibe worker whose stream ends after an interim committed assistant message and a tool call that never finished, or finished as the last record (no torn last line), still ends `done` on exit 0: the Vibe arm of `terminal_outcome` takes any non-blank `VibeEvents.text` as the finished turn, and `text` collects every kept main-session message wherever it stands, while the split after the last tool call gates only `final_text`. The run's `report.md` then carries the interim sentence, and a self-fix turn of that shape counts as passing. The same `Success` skips the quota branch, so a Vibe worker stopped by a usage limit after narration is `died`, never `quota` (that part already so in 0.2.23). The consult path refuses this stream. Trigger: `classify_attempt(WorkerEngine::Vibe, events, empty stderr, timed_out = false, exit_code = Some(0))` with events = the first 3 lines, or the first 4, of `crates/c3/src/engines/fixtures/vibe_trailing_effect.events.jsonl`. In the field: narration, a tool call, then a disconnect that ends the process with code 0 without tearing a line. Evidence: read-code: The Vibe arm returns Success when error and malformed are empty and ev.text is not blank; final_text and the effects are not consulted.; read-code: r.text gets every kept main-session message wherever it stands; the split after the last completed read (split_at) gates only final_text.; read-code: A committed interim message ('I will read the file first. ') precedes effect-1 running and its completed update: lines 1-3 and 1-4 are complete, untorn streams.; read-code: The consult path fails a stream with effects and no final_text: 'made tool calls but produced no answer after the last one'.; read-code: The report falls back to ev.text; Success with exit 0 is 'done'; a self-fix turn judged done counts as passing; a quota wording becomes 'quota' only when the outcome is not Success.; inferred: Nothing was executed; by these paths the two cut fixtures classify as done. Verify: RC1: a unit test beside vibe_attempt in crates/c3/src/work/mod.rs feeding those two cut fixtures with false, Some(0); it answers done as the code stands. Remedy: In the Vibe arm of terminal_outcome (work/engines.rs:1150), when cut_allowed is false require what vibe_turn_verdict requires at vibe.rs:1049: no effects, or committed text after the last tool call, an effect left running ending the answer too; otherwise Terminal::None. Add the two cut fixtures as tests and assert the four whole fixtures done through classify_attempt.
- **F35-2** [note] `CHANGELOG.md:62`, `crates/c3/src/work/engines.rs:1098` - The CHANGELOG and the doc comment say an attempt that exited 0 is read strictly, for workers in general. Only Vibe's verdict consults the torn line: the Muse, Zcode, Mcode, Mimo, Kimi, Grok and Agy arms decide on error and end-record fields and never read malformed, so for them cut_allowed = false changes nothing and a torn last line after a complete end record still ends done. The behaviour is accepted in the brief; the published words overstate it. Trigger: A non-Vibe worker, exit 0, a complete end record followed by a torn last line. Evidence: read-code: No arm but Vibe reads ev.malformed.; read-code: A Damaged line sets only malformed; allow_partial_last decides nothing else.; read-code: 'one that exited 0 is read strictly', no engine named. Verify: A unit assertion that terminal_outcome of a non-Vibe engine over a stream ending in a torn line after its end record is Success with cut_allowed = false. Remedy: Name Vibe in both sentences (for Vibe the torn line now fails the attempt; the other engines need their end record), or let the other arms read malformed when cut_allowed is false.

### Prior findings

_(none)_

## Verdict: HOLD

F33-2 to F33-5 are closed and nothing else changed for a user of 0.2.23, but F33-1 is closed only for the recorded stream: a Vibe worker that broke off after interim committed text still ends done on exit 0.

### Blockers

_(none)_

### Unproven scenarios

- No test was run (no shell): the counts the brief lists (1426 lib, 39 telemetry, 2 passed + 3 ignored, 1) are not reproduced.
- Real Vibe worker streams beyond the four fixtures: sub-agent sessions, a final message with another outcome or generationStatus, content kinds other than text.
- Whether a real break-off at exit 0 leaves a torn last line; streams with interim text are caught only when it does.
- work_isolate, vibe_engine, the other c3-cli fake-engine tests and Linux, which the brief says were not run locally.

### First-run checklist (observable)

_(none)_
