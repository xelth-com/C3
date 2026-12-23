# idle-compact - diff review of `main..HEAD` (c4aae21)

**Purpose:** an adversarial read of one change before it is accepted. Verdict ACCEPT or HOLD.

## The object

Read `.collab/idle-compact/rulings.md` first: rulings I1-I10, the list "Not promised", and the rule for the code base.
The object is that behaviour, not the prose. In one sentence: C3 makes sure Claude Code's USER settings file
(`<CLAUDE_CONFIG_DIR or ~/.claude>/settings.json`) holds `env.CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` (C3's value
"100000"), writing only when the key is absent, by a text insertion that leaves every other byte alone and is checked
by parse-and-compare before an atomic rename; at a session start (`c3 hook`, every host) and in `c3 doctor --fix`.

It edits a file that belongs to the person and to another program. That is why it gets this read.

## Where

- `crates/c3/src/setup/idle_compact.rs` (new): switch parser, the pure `plan`, `inspect` / `fix` / `hook_line`.
- `crates/c3/src/hook/mod.rs` (the call, about line 435), `crates/c3/src/cli/hook.rs`, `crates/c3/src/cli/doctor.rs`
  (the only two places that pass the real environment), `crates/c3-core/src/host.rs` (one function made `pub`).
- Tests: the module's own, `crates/c3-cli/tests/init_doctor.rs` (end to end), and sixteen test files plus
  `tests/shim/codex-consult-hook.ps1` changed only so that no test reaches the real home.
- Texts: `CHANGELOG.md`, `README.md`, `docs/hosts.md`.

## What to try to break

1. **An existing key.** Is there any input - any JSON type, duplicated keys, unusual spacing, escapes in key names -
   where a key that is present gets changed, or a second one is added? (I3)
2. **The insertion.** Find a settings text for which the scanner inserts at a wrong place. Then: does the
   parse-and-compare net stand on EVERY path that leads to a write, and is what it compares really "old value plus
   exactly this key"? A wrong insertion that the net lets through is a blocker; one that the net stops is fine. (I5)
3. **Where it writes.** Any way to a write outside the user settings file, to a created folder, through a symbolic
   link, into a read-only file, with a `CLAUDE_CONFIG_DIR` that is not absolute? (I1, I4)
4. **Who writes.** Any way a C3 child, a reviewer in its worktree, or a host hook whose event names another working
   directory makes the write? Is the guard asked after the event's workspace is entered? (I8)
5. **Whole or not at all.** The temporary file, the re-read before the rename, what is left behind after a failure.
   (I6)
6. **The switch and the report.** The parser's edges (I7); that the `c3 doctor` line can never change the exit code;
   that the session start prints its line only when C3 wrote, and that no error there can fail the hook. (I9)
7. **Tests and the real home.** Is there a test, a helper or a script in this repository that can still start
   `c3 hook` or `c3 doctor` against the developer's real settings? Is there a library function that reads the real
   environment by itself? (rule for the code base)
8. **Texts.** Does a sentence in CHANGELOG, README or `docs/hosts.md` say more than the code does?

## Known limits - do not report these

Everything under "Not promised" in the rulings, and: that Claude Code honours the value was not observed (it needs an
hour of idling); the Unix-only test for links and file mode was not compiled on the author's Windows machine; clippy
and the whole suite run on CI (run 51309777571 on this commit), not locally; harnesses outside this repository.

## Tests run by the author (Windows)

`cargo test -p c3 --lib -- idle_compact doctor hook::` 45 passed; sixteen `c3-cli` test binaries 225 passed;
`cargo fmt --all -- --check` clean.

## Reply

Verdict, then findings: severity (blocker / major / minor / note), file and line, what input or state shows it, and
what you ran or read. Say what you could not check.
