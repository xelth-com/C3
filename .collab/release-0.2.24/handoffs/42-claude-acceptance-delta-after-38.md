# Acceptance, delta pass: the answer to handoff 38 (release 0.2.24, arena votes switched off)

**Range:** `d682002..HEAD` (the patch handed to you). This brief stands alone. C3 is a Rust tool with which one AI coding session asks other
models for reviews and runs workers. Release 0.2.24 ships with its arena votes switched off. Its acceptance went: handoff 33 (HOLD, five
defects in the changes that run), their answers, handoff 38 (HOLD: "the original regressions are addressed", one major left, three minor, one
note). This delta answers handoff 38. Two cheap reviews read it first: handoff 40 (Muse: ACCEPT, no finding) and 41 (GLM: ACCEPT, three
minor - one fixed, two worded below). The question is finite and is at the end.

**F38-1 (major), fixed.** An `error` record of a Vibe stream whose `message` was `null` or blank was passed over, so a worker with a committed
answer before it ended `done`. Rule now (`engines/vibe.rs`, the `"error"` arm of `parse_vibe_stream`, helper `error_text`): a record of type
`error` is an error whatever its fields hold - the first of `message`, `error`, `content` that says something (a string that is not blank, a
structured value that is not empty, as its JSON); a record that says nothing sets the general text "the vibe stream holds an error
record" after the pass, so it never hides the cause a later record names (F41-1: a usage limit named after it still makes the attempt
`quota`). Never nothing. The same reader serves a Vibe reviewer's turn, which fails on it too.

**The guarantee for a Vibe worker, whole:** `classify_attempt` gives `done` only when (1) the process exited 0 and was not stopped, (2) the
stream holds no record whose `type` is exactly `error`, and no record of a type other than `effect` and `message` with a non-blank string
member `error` (F41-3: this is what the code reads - a top-level `error` on a message or effect record is not looked at; no recorded Vibe
record has one, a failed call nests it under `state.error`), (3) no line that starts with `{` (after a BOM or
colour codes) fails to parse as an object - strictly, the last one too, (4) `VibeEvents::answer` is not blank: the committed assistant text of
the main session after the last completed read, all of it when the turn made no call. Nothing else is promised.

**Known and accepted, not findings** (all in the tech debt):
- Vibe's STREAM has no end record: an undamaged stream that stops with exit 0 while a call is still in flight, or after a write with a
  narration before it, is not told from a finished one. Vibe's `export.json` (written through `--output-dir`) does carry an outcome
  (`finished`, `turn_limit`) and the reviewer path reads it; the worker path does not read it, so a worker that Vibe stopped at `--max-turns`
  and that exited 0 with an answer is `done`, as in 0.2.23 (whether Vibe exits 0 there is not known) - F41-2, the twin of F38-2. The worker's
  verdict should rest on the export's `finished`; that is the next step, not this release. One real worker was run from this candidate
  (`c3 work --isolate`, mistral-large-4, exit 0): narration, `file_read` completed, a message, `file_write` completed, the final message -
  `done`, the file written, the report taken from the two messages after the read.
- F38-2: a Grok worker whose stream ends with a stop reason other than `end_turn` is `done` at exit 0, as in 0.2.23 (whether Grok exits 0 there
  is not known; the recorded case exits 1).
- F38-3, F38-4: the live reader decodes each poll's bytes on their own (a BOM split between two polls is lost) and frames by LF only (the final
  reader also takes a lone CR). Either makes the stall timer miss one tool opening; neither changes a verdict or a reply.
- F38-5: `terminal_outcome` has a third argument. The workspace's crates are not published and promise no stable Rust API.
- A structured `error` MEMBER on a record of another type (not a string) is not taken for an error, as before.
- The inside of the arena votes machinery: it does not run.

**Verified:** `f38_1_an_error_record_is_an_error_whatever_it_holds` (null, blank, empty, structured, absent fields; the first error stays) and
`f38_1_a_vibe_worker_with_an_error_record_is_not_done` (the recorded finished turn `vibe_ok` plus each such record, exit 0: `died`) - both red
on the old reading (left `done`, right `died`); the pair "says nothing, then names a usage limit" gives `quota`. `cargo test -p c3 --lib`: 1429 passed. Clippy `-D warnings`, fmt. CI of d682002: see the
coordinator's note in the prompt.

**Please answer:**
1. Is F38-1 closed? Is there an error record of a Vibe stream that the reader still passes over?
2. Does the guarantee above hold as written: is there a stream with which `classify_attempt(WorkerEngine::Vibe, ..)` gives `done` while one of
   its four conditions is broken?
3. Does the changed error reading fail a healthy Vibe turn (reviewer or worker)?

Verdict ACCEPT or HOLD for release 0.2.24 as a whole (this delta on top of what handoffs 33 and 38 covered). A blocker or major needs the
place in the code, the concrete stream and what goes wrong. At most 300 words.
