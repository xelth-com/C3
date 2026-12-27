# release 0.2.28 - closure of the acceptance round

**Purpose:** acceptance (closure). Verdict ACCEPT or HOLD. The patch in this prompt is the change since `168a26d`, the
candidate that two acceptors read: Fable (`08`, ACCEPT, four minor findings and four notes) and GLM-5.4 (`09`, HOLD, one
blocker). Judge whether the blocker is closed and whether this delta brings anything new. The rest was read.

## What changed

- **F09-1 (blocker), `waiting_quota`:** confirmed. `push_kind` (`crates/c3/src/work/arena.rs`) no longer lists the states
  that failed; it names the two that delivered (`done`, `check_failed`). A discard of any other state counts against the
  worker only with a reason about the work (`bad_code`, `check_failed`, `out_of_scope`, `tampered`). `quota` and
  `waiting_quota` are one case. A record rebuilt from the ledger keeps `quota` (`work/isolate.rs`, `discard_trusted_only`).
- **F08-3:** the judgment of a tampered run without a result does not lapse after 30 days; the escalation still does.
- **F08-1, F08-4, F09-2:** a reading command whose reader has gone ends with 141 (as a shell shows SIGPIPE), never with
  0, which for `--status` is an answer. `c3 doctor` without `--fix` is covered; the CHANGELOG names the forms.
- **F08-6:** the shown payload of `c3 suggest` prints invisible and direction characters as `\u` escapes (the same JSON
  value). **F08-5, a part:** a text that looks like it holds a key is refused (`pack::redact`). The other part - a code that
  binds the yes to the shown payload - is recorded as debt, on purpose: `--yes` is older than this release.
- **F09-4:** `--recommend` takes the runs without an answer from the same task kind as the judged ones; `no_answer` in JSON.
- **F08-7, F08-8, F09-3, F09-5, F09-6:** wording, and `garbles_a_line` in two more places.
- Not changed: F08-2 (the votes of `c3 arena | head` are made by the next command).

## Tests

Clippy and the whole suite run on this commit in CI (Linux, Windows) and on the board while you read; both must be green before the tag.
