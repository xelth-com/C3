# release 0.3.0 - closure of your acceptance

**Purpose:** acceptance, closure pass. Verdict ACCEPT or HOLD. You read `2effa45` and said HOLD with 5 blockers, 8 majors, 3 minors
(`.collab/release-0.3.0/findings.json`, F02-1 to F02-16). The answers are the patch named in this prompt (`2effa45` to the commit checked out
here). The object is these 16 findings and what the answers changed - not the release again.

## The rulings (decided; judge the code against them)

| Finding | Ruling |
|---|---|
| F02-1 key in decoded text | One exact-value scrubber for all DECODED text that leaves the engine or a worker's capture; a published stream line is rewritten when its strings hold the value; when only the joined text holds it, the stream is withheld. |
| F02-2 key in the worker's patch | The same scrubber for what C3 derives from the changes; such a run is marked and `--apply` refuses it. |
| F02-3 second binding | One binding per process; a second acquisition reuses it, creates nothing, and refuses another identity. |
| F02-4 worker label | Exact label and model first; an exact match that is off refuses; a resume checks the route again. |
| F02-5, F02-6 salvage | A withheld turn is not brought back by salvage, partial, retry or substitution; the salvage reads through the handles. |
| F02-7, F02-8 off by endpoint | The effective endpoint is compared, also for an off qwen login entry whose settings name the host. An unreadable host stays exempt, as documented. |
| F02-9, F02-10 init | Before init only an explicit failure; the continuation trusts only the expected id on the accepted init. |
| F02-11 home | Absolute before use; a home inside the reviewed project is refused. |
| F02-12 mark | The ledger's mark of the same generation wins. |
| F02-13 worker's model | The init model is compared; a mismatch fails the run and names both. |
| F02-14 link as destination | Refused at the publish; a link planted between check and rename is replaced, never followed (documented). |
| F02-15 bytes | The promise is narrowed: an empty list or object that stood there before is dropped. |
| F02-16 printed command | Names `--collab-dir`. |

## Read before you

| Reader | Verdict | Answered in the last commit |
|---|---|---|
| GLM-5.4 | ACCEPT, 1 minor, 3 notes | the wait of `--status` lets its directories go on Windows only, and stops when another directory is there afterwards; a qwen worker asked for under a label that is on, for a model whose sign-in leads to an endpoint that is off, is refused, on a resume too |
| Gemini 4 Carbon | HOLD, 1 blocker, 1 major | a stream whose records a lone carriage return separates is cleaned record by record; a key in the name of a file inside a new untracked directory is found, marked and taken out of the path lists |

Open, in the tech-debt file: the printed `c3 suggest` command does not escape a quote inside a path.

## What to decide

1. Per finding: closed, or not, with file and line. Not closed only with a concrete sequence that still works.
2. Did an answer bring a new defect that makes a promise false, loses or leaks data, or breaks an ordinary run?

A new wish, a hardening beyond the ruling or a defect older than 0.3.0 is a note: it goes into the tech-debt file. No builds, no tests.

## What ran

- Linux arm64 at this commit: fmt, clippy `-D warnings`, the c3 library (1575) and the end-to-end tests of the touched parts; the whole suite one commit before:
  2577 passed, the one known board failure (`branches::descriptions_are_exact...`, git 2.39.5).
- Live with the release binary of the commit before: a zcode turn, a qwen reviewer turn, an isolated qwen worker run (done, one file, patch correct).
- CI: the merged state before the last branch (`eae248d`) was green on Linux and Windows; the run of this commit goes on beside you.
