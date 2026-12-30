# release 0.4.0 - closure pass

**Purpose:** the second and last look before the release. You held it with 21 findings (`.collab/accept-040/findings.txt`, handed over
as an artifact). All 21 were true. The patch named in this prompt holds ONLY the answers (from 812ec03, the version you read, plus one
line in a test). Verdict ACCEPT or HOLD.

## The rule behind each group

1. **1 to 5:** what a run owns (files, reservation, worktree) is given up only through `consult/release.rs`: `Released / Nothing /
   Kept(why)`. Nothing is touched while a process of the run lives or cannot be judged. `Kept` = the record stays, the exit is 1, the
   next start, prune or cancel tries again.
2. **6, 7:** cleaning a JSON document changes text values only, never fields, ids or counts. What still matches is named and the file
   counts as not clean. Only an engine's event record may be withheld.
3. **8, 9:** where git does not look, a tracked path is compared by what is on disk (`work/isolate/unseen.rs`).
4. **10:** `run.json` is written only by the generation it belongs to.
5. **11:** the background runs the announced reviewer or nothing.
6. **12 to 15:** the report of `c3 finish` names what the commit holds. A commit hook may add files; they are named and pass the same
   gates, else the commit is taken back. `--staged-only` refuses an index that changed under it.
7. **16:** a file this process did not write is read through one bounded reader; what it refuses is named and never written over.
8. **17 to 20:** the limit covers the output too; one predicate for "used up"; durations are compared, not whole units.
9. **21:** ignore rules are judged on the real path only.

## Read since then

| Group | Read by | Result, and what came after |
|---|---|---|
| 1 to 5, 11, 21 | Gemini Neon | HOLD, 9. All fixed; the fixes read by Gemini Carbon: ACCEPT, 3 minor (below) |
| 6, 7, 12 to 15 | GLM | ACCEPT, 2 minor, fixed in 4d660b6 (read by Carbon) |
| 8 to 10 | Grok | HOLD, 1: a check that hides a file itself. Fixed in 2c3e73a (read by Carbon) |
| 16 to 20 | Kimi | HOLD, 4 leftovers of 16. Fixed in f771821, **not re-read** |

**Your first closure pass** (c45054a) was cut by the quota before it gave a verdict. Its notes named six suspicions; all but one were true:
- a mode change unnamed by `finish` when the last executable loses its bit: fbfc78f
- a JSON Lines record that is no engine event replaced by a marker; a post-commit hook's further commit: 1e46e25
- `--apply` with a mode-only edit and no check: a3e28ce
- the ignored result of `git worktree prune`, a locked registration: 87d3e71
- exit 0 with a kept worktree: this is a finished consultation with a good reply. The exit stays 0 with a WARNING line, and the CHANGELOG says so; `--cancel` exits 1.
These four commits are **not re-read**: begin with them.

Tests: the whole suite on Linux arm64 at c45054a: 2821 passed, 0 failed, 13 ignored; on the present head it runs beside you. GitHub CI at
c45054a: Linux green; Windows without a failed test, but the last step met its time limit (raised since). The release binary of c45054a did
a live reviewer, worker, cancel, finish and dashboard; repeated before the tag.

## What to decide

For each of your 21: closed or not. Report only what is not closed, and what the answers themselves broke in an ordinary run.
Severity: blocker or major only for a concrete sequence a user will meet that loses or leaks data, removes something still in use,
commits something unnamed, or reports a false success. The rest is minor: it is noted or fixed after the release and is no reason to HOLD.

## Known limits - no findings

- Texts of `--status` after a partial cancel: they may still say "not released" when the panel's end or the next start has released it; a
  `--cancel --member` after the panel's end works on the whole run. Noted for the next version.
- `--scan-secrets` does not look at `work/`. A document with a match in a field name keeps that name and is reported.
- Over 10,000 paths git was told not to look at: every check is `unproven`.
- Some commands other than the dashboard still open a pipe in the place of a cache; a damaged maintenance state stops maintenance until
  the file is moved away.
- A commit taken back after a hook loses a merge's state; submodules are not looked into.

No builds, no tests: they ran. Per finding: file and line, a concrete sequence, the smallest fix.
