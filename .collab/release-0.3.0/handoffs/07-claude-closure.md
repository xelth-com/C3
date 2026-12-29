# release 0.3.0 - closure of your second pass

**Purpose:** acceptance, closure pass. Verdict ACCEPT or HOLD. You read `06107e5` and said HOLD with ten findings (`.collab/release-0.3.0/findings.json`,
F04-1 to F04-10). The answers are the patch named in this prompt (`06107e5` to the commit checked out here). The object is these ten findings and what
the answers changed - not the release again.

## The rulings (decided; judge the code against them)

| Finding | Ruling |
|---|---|
| F04-1 a stream the reader joins differently | The scrubber groups texts as the reader does (a list part also by its `type`); after cleaning the turn is READ with the engine's own reader, and if its text still shows the value, nothing is published and the turn is withheld; every text that leaves the engine is cleaned once more at the exit (`clean_run`). |
| F04-2, F04-3, F04-4 a worker's key in retained changes, error texts, live-change names | The class is removed, not patched: a qwen WORKER has no endpoint mode any more. It runs on the CLI's own sign-in, where C3 holds no key and gives the child none; an entry with an endpoint is refused at start and on a resume. The reviewer keeps both modes. What a worker's shell can read of the user's own files is a documented limit, as with every engine without a sandbox. |
| F04-5 worker wait | One function for both waits (`state_dir::pause_held`): held all the time on Unix, compared by identity after the pause on Windows; a run whose record disappears ends the wait with exit 1. |
| F04-6 cleanup removes a foreign link | Only what this turn wrote successfully is removed. |
| F04-7 partial lost | The record of a withheld stream has the init event, the line that says so, and the turn's cleaned text; every salvage reads it from there. |
| F04-8 home inside the project | A consultation names the reviewed project before anything is probed; `engine_home` refuses it for the probes too (qwen and mimo). |
| F04-9 early result | Before init only `is_error: true`, or an `error...` subtype without `is_error`, with no answer; an event without subtype is refused. |
| F04-10 leftover `inactive_meta` | The promise is narrowed in CHANGELOG, README and the code comment. |

## What to decide

1. Per finding: closed, or not, with file and line. Not closed only with a concrete sequence that still works.
2. Did an answer bring a new defect that makes a promise false, loses or leaks data, or breaks an ordinary run?

A new wish, a hardening beyond the ruling or a defect older than 0.3.0 is a note: it goes into the tech-debt file. No builds, no tests.

## Read before you

GLM-5.4: ACCEPT (one stale sentence, corrected). Gemini 4 Carbon: HOLD - the scrubber still grouped some nested shapes unlike the reader, a detached panel
probed before it named its project, the record of a withheld stream lost the tool boundary. Answered in the last commit: the answer is joined with the
reader's own selection (`answer_texts`), every other text by its field after it. Kimi K3.1 Pro read that: no blocker and no major, one minor (an
`is_error` that is no Boolean, fixed in the last commit).

Known, in the tech-debt file: a `mimo` worker with an endpoint has the same class as F04-2 to F04-4 since 0.2.24 and promises nothing about it.

## What ran

- Linux arm64: fmt, clippy `-D warnings` and the whole suite one commit before (2578 passed, the one known board failure, git 2.39.5); at this commit the c3
  library (1574) and the qwen end-to-end tests (33).
- Live with the release binary one commit before: a qwen reviewer signed in, a qwen reviewer with a key at an endpoint (the key's value is in no file of the
  run's folders), an isolated qwen worker, a zcode turn.
- CI: Linux and Windows green for `06107e5`; the run of this commit goes on beside you.
