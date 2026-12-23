# idle-compact: C3 sets Claude Code's idle-compaction threshold

The operator's words (2026-12-23, relayed by another session of his): "CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS давай от
100.000 потому что у нас обычно ведущий фейбл жалко терять больше" and "напиши это в C3 чтобы он менял это свойство".

Claude Code (2.1.290 or later) compacts a conversation on the one-hour cache that sat idle for about 54 minutes, just
before the prompt cache expires, when its context holds at least a threshold of tokens: 200 000 by default,
`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` sets it, and Claude Code itself raises a value below 100 000 to 100 000. (Read
2026-12-23 from Claude Code's pages: the environment-variable reference, the prompt-caching page, the changelog entry
on idle compaction, the settings page for the `env` block and the order of the settings files.) With an expensive
coordinator model a context of 100-200 thousand tokens that goes cold is re-read at full price; the lower threshold
lets Claude Code compact it while the cache is warm.

The object is the behaviour below. Each ruling is one decision; a fix round changes code or narrows a ruling, it adds none.

## Rulings

- **I1 - one file.** C3 reads and writes only Claude Code's USER settings file: `<config dir>/settings.json`, where the
  config dir is `CLAUDE_CONFIG_DIR` when that is set, else `.claude` in the home directory. A `CLAUDE_CONFIG_DIR` that
  is set and is not an absolute path: C3 does not know the folder, writes nothing and says so. Never a project's
  `.claude/settings.json`, never `settings.local.json`, never managed settings, never `~/.claude.json`.
- **I2 - one key.** The wanted state is that the top-level object `env` holds the key
  `CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`. C3's value is the string `"100000"`, or the number given by the switch (I7),
  written as a string of decimal digits.
- **I3 - only when absent.** C3 writes when the key is absent: into the existing `env` object, or with a new `env`
  object when the file has none. A key that is present is never changed - whatever its value and type. A person's value
  wins; C3 does not tell its own earlier value from a person's and never updates one.
- **I4 - when C3 does not write.** The config dir does not exist (Claude Code is not set up here): nothing happens, no
  file and no folder are created. The config dir exists and the file does not: C3 creates the file with the one object.
  The file is not JSON, its top level is not an object, or `env` is present and not an object: nothing is written and
  the reason is said (I9). The file is a symbolic link or is read-only: nothing is written and the reason is said. A
  read or write error: nothing is half-written (I6) and the reason is said.
- **I5 - nothing else changes.** The edit is an insertion into the file's text: every other byte stays (key order,
  spacing, comments are not an issue - the file is JSON - line endings, a byte-order mark, a missing final newline).
  The inserted lines follow the file's own indentation and line ending. Before anything is written C3 parses the new
  text and compares it with the old one as JSON values: it must equal the old value plus exactly this one key (and the
  `env` object when that was absent). When it does not, nothing is written and the reason is said.
- **I6 - written whole or not at all.** The new text goes to a temporary file in the same folder and replaces the
  settings file by a rename. Immediately before the rename C3 reads the settings file again; when its bytes are no
  longer the ones the edit was computed from, nothing is written this time.
- **I7 - the switch.** `C3_IDLE_COMPACT_MIN_TOKENS`: unset or empty - 100000; a decimal number from 100 000 to
  10 000 000 - that number; `off` (any case) or `0` - C3 does not write. Any other value, a number outside the range
  included: C3 does not write and says the value is not usable (below 100 000 Claude Code would raise it anyway).
  The line of `c3 doctor` about this key is information: a missing key, or a file C3 will not edit, is never a
  finding and the exit code does not depend on it.
- **I8 - when.** (a) `c3 doctor` reports the state in one line; `c3 doctor --fix` writes when I3 allows. (b) By
  itself at a session start, in the `c3 hook` command that already repairs C3's own setup - for every host, because
  the file is Claude Code's own and I4 keeps C3 out where Claude Code is not set up. Never in a child process
  (`C3_CHILD`) and never in a reviewer's worktree, so a reviewer or a worker never edits the person's settings.
- **I9 - what is said.** When C3 wrote: one line - in the session-start text, or in the output of `c3 doctor --fix` -
  naming the key, the value, the file and the switch that keeps C3 out. When the key is present: the session start
  says nothing, `c3 doctor` shows its value. When C3 could not or would not write: the session start says nothing,
  `c3 doctor` says why in one line.
- **I10 - what C3 only reports.** `c3 doctor` adds a remark when the same settings file holds `idleCompaction: false`:
  the threshold has no effect then. C3 does not change that key, and reads no other switch.

## Not promised (limits)

- That Claude Code honours the value: not observed yet (it needs an hour of idling with a context between 100 and 200
  thousand tokens in a session started after the write). The key's name, the default and the floor are from Claude
  Code's pages. A Claude Code older than 2.1.290 does not know the key; whether a running session picks a new value
  up before its next start is not stated there.
- A value in a managed, project or project-local settings file, or in the shell's environment, that wins over the
  user file (the user file is the lowest level). Other switches that turn compaction off (`autoCompactEnabled`).
- A threshold that follows the coordinator's model. One value for the machine.
- Other hosts. This is a Claude Code setting.
- Two C3 processes starting in the same instant: both may compute the edit; I6 lets one write and the other skip or
  find the key present.
- A change another program saves between C3's last comparison and the rename (an instant) is replaced by C3's text.
  A settings file with several hard links: the rename detaches the other names.

## Rule for the code base (not behaviour)

The write takes its environment as a parameter. The only calls that pass the real environment are the commands
`c3 hook` and `c3 doctor`; no unit test can reach the real home through a library function, and every test or harness
that starts the built binary with `hook` or `doctor` points `CLAUDE_CONFIG_DIR` at a scratch folder.
