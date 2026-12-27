# idle-compact - closure reading of `3a3337f..HEAD` in the acceptor's place

**Purpose:** acceptance of a delta. The acceptor (another model) accepted `main..3a3337f` with six points
(`08-zcode-acceptance.md`); this delta answers them, and then six smaller points of a diff review
(`11-muse-delta-review.md`). The acceptor is out of quota, so you read in his place: ACCEPT or HOLD on the delta.
What he accepted needs no second reading - but you have not seen the feature, so read the rulings first.

**What changed and why** is written in `.collab/idle-compact/handoffs/09-claude-closure.md` (addressed to the
acceptor - read it as a description, the "you accepted" there is not you). The object is
`.collab/idle-compact/rulings.md` at HEAD: I4, I6, I9, the limits and the rule for the code base changed.

All product code of the delta is in `crates/c3/src/setup/idle_compact.rs` (`obstacle`, `beside`, `writable`,
`hook_lines`, `missing_line`, `short_line`, `shown`), with small call-site changes in `crates/c3/src/hook/mod.rs` and
`crates/c3/src/cli/doctor.rs`. `contain.rs` is not touched.

## Attack points

1. `writable` - can the probe change anything about the person's file (bytes, times, sharing, a file event)? Is there
   a state where it passes and the replace still writes a file this account may not write, or where it fails for an
   ordinary writable file (so that a person never gets the key and is never told why outside `c3 doctor`)?
2. `beside` on the create path - a file name that may hold earlier settings and does not count; a name that counts
   and should not (so that C3 never creates the file again).
3. `missing_line` - a state where the session start speaks falsely at every start, or stays silent while the earlier
   settings lie beside the gap. Does it read anything it should not when the switch is `off`?
4. `short_line` and the hook's cap - a path (long, non-ASCII, with a line break in a folder name) that cuts the kept
   file's name or breaks the line into two.
5. The order of questions in `obstacle` and in the re-check before the write: is any question asked by `compute` and
   not asked again, or asked only after the bytes were compared?
6. `shown` - a line a person reads that still takes a path or a folder entry's name raw; a place where the replaced
   text, not the real path, is used to open or write something.
7. Do the rulings, `README.md` and `CHANGELOG.md` say only what the code does?

## Known limits - not findings

Everything under "Not promised" in the rulings (two named false alarms included); the line about a missing settings
file also appears with the switch off (deliberate); a move-back that really runs is untested; that Claude Code honours
the value was not observed.

## Run

CI run 51389259324 on the tip 25a0874: green on all four jobs (Linux: fmt, clippy, tests; Windows: tests on an
elevated runner). A non-elevated Windows laptop at the tip: `idle_compact contain:: doctor hook::` 80 passed.

## Reply

ACCEPT or HOLD, then findings: severity (blocker / major / minor / note), file and line, the input or state that shows
it, what you ran or read. List what you could not check.
