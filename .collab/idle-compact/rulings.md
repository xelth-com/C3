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
  config dir is `CLAUDE_CONFIG_DIR` when that is set and not empty, else `.claude` in the home directory. A
  `CLAUDE_CONFIG_DIR` that is set and is not an absolute path: C3 does not know the folder, writes nothing and says so.
  Never a project's
  `.claude/settings.json`, never `settings.local.json`, never managed settings, never `~/.claude.json`.
- **I2 - one key.** The wanted state is that the top-level object `env` holds the key
  `CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`. C3's value is the string `"100000"`, or the number given by the switch (I7),
  written as a string of decimal digits.
- **I3 - only when absent.** C3 writes when the key is absent: into the existing `env` object, or with a new `env`
  object when the file has none. A key that is present is never changed - whatever its value and type. A person's value
  wins; C3 does not tell its own earlier value from a person's and never updates one.
- **I4 - when C3 does not write.** The config dir does not exist (Claude Code is not set up here): nothing happens, no
  file and no folder are created. The config dir exists and the file does not: C3 creates the file with the one object -
  unless a file in that folder may hold earlier settings (a leftover of an interrupted write, or an edit C3 kept as
  `settings.json.displaced-<time>`): then nothing is created.
  The file is not JSON, its top level is not an object, or `env` is present and not an object: nothing is written and
  the reason is said (I9). The file is a symbolic link, is read-only, or cannot be opened for writing by the
  account C3 runs under (its access list or mode forbids it, or on Windows another program holds it at that moment -
  then without a second try): nothing is written and the reason is said. A
  leftover of an interrupted write of C3 lies in the folder (`.settings.json.c3-...`): nothing is written and nothing
  is created, and `c3 doctor` names the leftover; C3 neither deletes nor restores it. A read or write error: nothing
  is half-written (I6) and the reason is said.
- **I5 - nothing else changes.** The edit is an insertion into the file's text: every other byte stays (key order,
  spacing, comments are not an issue - the file is JSON - line endings, a byte-order mark, a missing final newline).
  The inserted lines follow the file's own indentation and line ending. Before anything is written C3 parses the new
  text and compares it with the old one as JSON values: it must equal the old value plus exactly this one key (and the
  `env` object when that was absent). When it does not, nothing is written and the reason is said.
- **I6 - written whole or not at all, and the file stays the person's file.** The new text goes to a temporary file
  in the same folder. When a settings file exists, that temporary file is private from its first byte: on Windows it
  is staged under the settings file's own access list, on Unix with mode 0600 until the settings file's mode is set.
  C3 then asks I4's questions again and reads the settings file again: when its bytes are no longer the ones the edit
  was computed from, nothing is written this time. No wait lies between that comparison and the replace. The replace
  of an existing file: on Windows the system's replace-file call, which keeps the file's access list, attributes,
  named streams and creation time; on Unix a rename, with the file's mode kept. On Windows an edit another program
  saved in that last instant is not lost: it is kept beside the file as `settings.json.displaced-<time>` and C3
  says so in a line of its own that names the kept file (I9). A session start tries the replace at most twice (one wait of a quarter second), `c3 doctor
  --fix` up to eight times. A settings file C3 creates (I4) holds C3's one key and nothing else: its temporary file
  and the file itself get the folder's defaults (the inherited access list, the default mode), and on Windows it is
  moved into place without replacing, so a file that appeared meanwhile is not overwritten.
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
  naming the key, the value, the file and the switch that keeps C3 out; an edit kept beside the file (I6) is told in
  a second line of its own. When the key is present: the session start says nothing, `c3 doctor` shows its value.
  When C3 could not or would not write: `c3 doctor` says why in one line, and the session start says nothing - except
  in one state: the settings file is missing and a file of C3's write beside it may hold the earlier settings (a
  `.displaced` leftover or a kept edit). Then every session start names one such file in one line - whatever the
  switch (I7) says - until a person has put it right; `c3 doctor` names them all.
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
- Two C3 processes starting in the same instant: each may see the other's temporary file as a leftover and skip, or
  one writes and the other skips or finds the key present; on Unix both may also write, the same text. On Windows the
  second may, in the last instant, replace the first one's text by the same text and keep it as
  `settings.json.displaced-<time>`: a false alarm, nothing is lost. A session start that looks in the very instant
  another C3 process replaces the file can print I9's line about a missing settings file once: a false alarm too. The
  file never holds the key twice; when both skipped, a later session start writes it.
- On Unix a change another program makes between C3's last look and the rename (an instant) - new bytes, or a mode
  that now forbids writing - is replaced by C3's text. A settings file with several hard links: the replace detaches the other names. A settings file owned by
  another account than the one C3 runs under: not tried. A program that holds C3's temporary file open (a virus
  scanner) can delay the write, and with it a session start, by about a second.
- A crash or power loss inside the write: the settings file is whole (old or new) except inside the system's replace
  call on Windows, where for an instant the old file lies under the leftover's name; I4 then keeps C3 from creating a
  new file over the gap, and `c3 doctor` names the leftover. Derived from the code, not tried.
- A settings file that is not strict JSON (comments, a trailing comma): C3 writes nothing (I4). Whether Claude Code
  reads such a file was not checked.
- On Windows a config folder that is not on NTFS (a network share): the replace call was not tried there.

## Rule for the code base (not behaviour)

The write takes its environment as a parameter. The only calls that pass the real environment are the commands
`c3 hook` and `c3 doctor`; no unit test can reach the real home through a library function, and every test in this
repository that starts the built binary with `hook` or `doctor` points `CLAUDE_CONFIG_DIR` at a scratch folder. The
shim that fronts `c3` for harnesses outside the repository switches the write off unless its caller set the switch.
