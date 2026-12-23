# idle-compact - acceptance of `main..HEAD`

**Purpose:** acceptance before a release (0.2.27). Verdict ACCEPT or HOLD. You are the acceptor; the two earlier readings
were diff reviews by another model, and an executing verifier of the author's side ran the code.

## The object

`.collab/idle-compact/rulings.md` at HEAD: rulings I1-I10, the list "Not promised", the rule for the code base. Read it
first; the object is that behaviour. In one sentence: C3 makes sure Claude Code's USER settings file
(`<CLAUDE_CONFIG_DIR or ~/.claude>/settings.json`) holds `env.CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` (C3's value
"100000"), writing only when the key is absent, by a text insertion that leaves every other byte alone and is checked
by parse-and-compare, through a temporary file and the platform's replace - at a session start (`c3 hook`, every host)
and in `c3 doctor --fix`.

The file belongs to the person and to another program, and it can hold tokens. That is the weight of this change.

## Where

- `crates/c3/src/setup/idle_compact.rs` (new): `Threshold` and the switch parser, the pure `plan` with `verified()`
  as the only way to an insert, `obstacle()` (link, read-only, leftovers - asked by `compute()` and again before the
  replace), `inspect` / `fix` / `hook_line`.
- `crates/c3/src/contain.rs` (SHARED - the roster repair, the agent-file repair, the work board publish through it):
  `create_temp` (Unix: 0600 from the open when a final mode is named), `stage_temp`, `copy_access_list`,
  `publish_exchange_guarded` (Windows: the system's replace-file call with a guard asked before every try),
  `exchange` (a Windows-only test hook for the half-done replace).
- Callers with the real environment, the only two: `crates/c3/src/cli/hook.rs`, `crates/c3/src/cli/doctor.rs`. The
  call in the hook: `crates/c3/src/hook/mod.rs` (search `idle_compact`).
- Tests: the two modules' own; `crates/c3-cli/tests/init_doctor.rs` end to end; sixteen test files and
  `tests/shim/codex-consult-hook.ps1` changed only so that no test reaches the real home.
- Texts: `CHANGELOG.md`, `README.md`, `docs/hosts.md`.

## What was read and run before you

- Diff review 1 (Muse, `02-muse-diff-review.md`): ACCEPT. F02-1 the read-only check was not repeated before the
  rename - fixed; F02-2 the no-file path had no net - fixed (`verified()`, `Threshold`); F02-3 rejected (the shared
  test folder is never created).
- An executing verifier: 60 000 generated settings texts (cross-checked with a second JSON parser), hostile hand-made
  inputs, IO experiments in temp dirs. No wrong write, no wrong "present", no ordinary file refused. It found that on
  Windows temp-plus-rename replaced the file's access list by the folder's and dropped attributes and streams - fixed
  by the replace-file path; that the last comparison could sit a second before the rename - fixed; an empty
  `CLAUDE_CONFIG_DIR` - settled in I1.
- Diff review 2 (Muse, `06-muse-delta-review.md`): ACCEPT. F06-1 the leftover question was not asked again before the
  replace - fixed; F06-2/3/4 the rulings said more than the code - narrowed; F06-5 the half-done replace had no test -
  one added through a test hook.
- Two other reviewers did not answer (quota 429, credit 402).

## What to decide

1. Does the behaviour hold the rulings - above all I3 (an existing key is never changed), I5 (nothing else changes;
   the net stands on every path to a write), I4 and I6 (when nothing is written; the file stays the person's file),
   I8 (never in a child or a reviewer's worktree)?
2. `contain.rs` is shared. Did any OTHER caller's behaviour change? Is the guarded exchange sound: the guard before
   every try, no wait between the last check and the call, the access list on the staged file, the error paths?
3. Is there any way left to a write that loses the file's access list on Windows, or to a create over a gap that
   holds the person's earlier settings?
4. Can a test, a helper or a script in this repository still reach the developer's real settings?
5. Do the rulings and the texts say only what the code does?

## Known limits - not findings

Everything under "Not promised" in the rulings. And:
- That Claude Code honours the value was not observed (it needs an hour of idling at 100-200 thousand tokens).
- A move-back after a half-done replace that actually runs (succeeding or failing) is untested; the test simulates
  the state through a hook. What a crash leaves on disk is derived from the code, not tried.
- A true file symlink on Windows could not be made on the author's account: that refusal is tested on Unix only.
- The author's machine is Windows; the Unix branches were first built by CI.
- Harnesses outside this repository.

## Tests

Author, Windows: `idle_compact` + `contain::` 48 passed; other users of `contain.rs`, doctor, hook 191 passed (at
d49c98e); `init_doctor` integration binary 24 passed (at d49c98e); fmt clean.
CI: c4aae21 and 8a137ca green on all four jobs. e828d7c (run 51321412531): the three Linux jobs green (the Unix
branches and the Unix-only tests build and pass); the Windows job FAILED with two tests, both at their own
precondition: `the_file_keeps_its_access_list_attributes_streams_and_creation_time` and
`a_guarded_exchange_stages_under_the_access_list_of_the_file`. On the runner the temp folder hands no entries down, so
the list the tests gave the file equalled the default and their "my setup is distinctive" assertion stopped them. The
commit after e828d7c changes ONLY these tests (a shared test module `access_lists` in `contain.rs`: SIDs instead of
names, a measured baseline, the inherited marker kept); the author reproduced the runner's failure in a folder without
inheritable entries and the tests pass there. The CI run on that commit had not finished when this was written - it
is not a basis for your verdict, and the tag waits for it.

## Reply

ACCEPT or HOLD, then findings: severity (blocker / major / minor / note), file and line, the input or state that shows
it, what you ran or read. List what you could not check, and what a first live run should look at.
