# release 0.3.0 - closure of one finding

**Purpose:** verdict ACCEPT or HOLD. The closure pass read `872d2a0` and closed all findings of the third pass but one, with one blocker and one note
(below). The answer is the patch named in this prompt (`872d2a0` to the commit checked out here). The object is that finding and what this patch changed -
not the release again.

## The ruling

A qwen turn that the LIVE init guard refused is a refused turn, whatever a later reading of its cleaned stream says:

- `publish_scrubbed` is told the live decision; the record of a split stream then keeps the withholding line only.
- `turn_result` marks a guard-stopped turn `withheld`, so neither the main turn's partial, nor the timeout continuation's, nor a read-insist re-ask's is
  built from its events (the three places that read the record again all ask that flag). A stream without a split value stays in its event file, cleaned,
  for a person to look at.
- The note: the test's workers wait for a file the test makes, and the test waits for both runs to end before its folder goes.

## Questions

1. Is the blocker closed? If not: the code place and a trigger an ordinary user or a fault can reach.
2. Did this patch bring a defect that makes a promise false, loses or leaks data, or breaks an ordinary run?

A new wish, a hardening beyond the ruling or an older defect is a note for the tech-debt file. No builds, no tests.

## What ran

- Linux arm64: clippy `-D warnings`, the c3 library tests, `work`, `work_isolate`, the directory tests with the new wait test: passed at the first commit of
  this patch. Of the qwen end-to-end tests one failed: the new one, at its last assertion, which found the word `read_file` in the handoff's argv line; the
  records it had checked before were as ruled. The second commit corrects that assertion (`Tool calls (2)`) and bounds the wait of the other test's
  workers; that rerun and CI (Linux, Windows) go on beside you.
- Read before you: Gemini 4 Neon ACCEPT and GLM-5.4 ACCEPT on the first commit (notes only: fixed or in the tech-debt file).

## The finding

F11-1 (blocker): the live guard splits on `\n` only and refuses a stream whose records are separated by lone `\r`; the cleaner separates them, rewrites them
with newlines, and its own guard reading accepts them. The reduced record then kept the init event and the tool calls although the live guard refused the
turn, and a refused timeout continuation could contribute them to the partial handoff. Places: `qwen.rs` `publish_scrubbed`, `CleanStream::record`,
`turn_result`; `subprocess.rs` `guard_pass`; `secondary.rs` (the continuation's `continue_withheld`, the partial builder).

F11-2 (note): `a_wait_says_when_a_later_runs_record_is_gone` could remove its folder while its detached workers still ran.
