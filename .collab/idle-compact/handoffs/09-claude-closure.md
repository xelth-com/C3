# idle-compact - closure pass: `3a3337f..HEAD`, the answer to your six points

**Purpose:** you accepted `main..3a3337f` (reply `08-zcode-acceptance.md`: ACCEPT, F08-1..F08-6). This pass closes the
round: read what answers those points. Verdict ACCEPT or HOLD on this delta. What you accepted needs no second reading.

## The object

`.collab/idle-compact/rulings.md` at HEAD. Sentences that changed since your reading:
- **I4** - no file is created while a file in the folder may hold earlier settings (a leftover, or a kept
  `settings.json.displaced-<time>`); a file that "cannot be opened for writing by the account C3 runs under" is left
  alone like a read-only one.
- **I6** - a kept edit is told "in a line of its own that names the kept file".
- **I9** - that second line; and THE ONE WIDENING of this round: the session start speaks in one state where it was
  silent - the settings file is missing and a file of C3's write beside it may hold the earlier settings.
- **Not promised** - the two-process bullet names two false alarms; strict JSON; a folder that is not on NTFS.
- **Rule for the code base** - narrowed to what the shim does (F08-6).
Everything except the I9 widening either narrows when C3 writes or makes an existing sentence hold.

## What changed, per finding

All code is in `crates/c3/src/setup/idle_compact.rs`; `contain.rs` is NOT touched by this delta.
- **F08-1** - `Written::line` no longer carries the notice. `hook_lines` (765) returns the lines; `short_line` (799)
  puts the kept file's full path first and falls back to its name ("beside settings.json, in the same folder") when
  the hook's 400-character cap cannot hold the path. `c3 doctor --fix` prints the line on its own
  (`cli/doctor.rs`); the hook's call is in `hook/mod.rs` (search `idle_compact`). Test
  `a_file_to_look_at_is_named_whatever_the_length_of_the_path` runs the real `capped_line` with paths of 60 to 1000
  characters.
- **F08-5** - `beside` (496), asked in `obstacle` (440), so by `compute` and by the re-check before the write: on the
  create path a kept copy is an obstacle. Tests `no_file_is_created_beside_a_kept_hand_edit` (there from the start,
  and appearing during the write), `a_kept_hand_edit_stops_nothing` (settings file present: unchanged behaviour).
- **F08-2** - `missing_line` (776), asked after the write attempt, so the start that caused the state says it. It
  names ONE file (a `.displaced` leftover before a kept edit); `c3 doctor` names all. Test
  `settings_left_aside_by_a_half_done_replacement_stop_the_next_write`, and the silent cases asserted beside it.
- **F08-3** - `writable` (562), asked last in `obstacle`, only on the way to a write and again before the replace.
  Windows: the file is opened for writing, sharing everything, truncating nothing, and closed. Unix: `faccessat`
  with the effective ids, the file is not opened. Tests `a_file_whose_access_list_denies_writing_is_left_alone`
  (Windows: a deny entry for (WD,AD) by SID; the test first measures that its own open for writing fails),
  `a_file_another_program_holds_is_left_alone` (Windows), `a_file_whose_mode_denies_its_owner_writing_is_left_alone`
  (Unix: mode 0464).
- **F08-4** - no code. Named as a limit: a false alarm in the last instant, both may skip, a later start writes.
- **F08-6** - no code. The rule is narrowed.
- From your "unproven" list: strict JSON and a non-NTFS folder are now named limits.

## Since the diff review

Another model read this delta before you (`11-muse-delta-review.md`: ACCEPT, six points F11-1..F11-6). Answered:
- F11-1, code - a line break or another control character in a path split the line a person must act on. `shown`
  (787) replaces every control character by `?` in every path and folder entry's name that `idle_compact.rs` prints
  (the path C3 works with is untouched). Tests `a_control_character_in_a_path_splits_no_line` (through the hook's
  real `Printed::lines`, which is `pub(crate)` now, behaviour unchanged) and, Unix only,
  `a_folder_with_a_line_break_in_its_name_gives_one_line`.
- F11-5, comment - the comment on `writable` no longer promises "no time changes": modified and created times stay,
  the last-access time is the system's.
- F11-2, words - a file another program holds at that moment is refused by the probe at once, without I6's tries.
  Kept on purpose (fail closed, the next session start writes); I4 says it now.
- F11-6, words - the Unix limit about the last instant names a changed mode beside changed bytes.
- F11-3, F11-4 - not changed: the names are C3's own, written by C3 in this case; the window is an instant.

## What to decide

1. Do the four code changes do what the changed sentences say, and nothing more?
2. Did one of them open a new way to a write, or a new silence where a person must act? In particular:
   the probe (can it change anything about the file; is there a state where it passes and the replace still writes a
   file this account may not write); the question on the create path (a name that should count and does not); the
   line about a missing settings file (a state where it speaks falsely for long, or stays silent while the earlier
   settings lie beside the gap).
3. Do `README.md` and `CHANGELOG.md` say only what the code does?

## Known limits - not findings

Everything under "Not promised" in the rulings, the two named false alarms included. And:
- The line about a missing settings file also appears when the switch keeps C3 from writing. Deliberate: it is about
  the person's settings, not about the key.
- A move-back after a half-done replace that actually runs is still untested (the state is reached through a hook).
- That Claude Code honours the value was not observed.

## Compiled and run

- CI run 51366685532 on f38fd5e (fix round 5): all four jobs green - Linux: fmt, clippy, tests; Windows: tests on an
  elevated runner. The round-5 tests named above ran there.
- The author's laptop (Windows, NOT elevated), at HEAD: `idle_compact contain:: doctor hook::` 80 passed. At e5cc0da:
  `idle_compact contain::` in a temp folder that hands no entries down 51 passed; the `init_doctor` end-to-end binary
  24 passed.
- Two commits follow f38fd5e. e5cc0da: two TEST lines - `a_file_whose_access_list_denies_writing_is_left_alone` could
  not unlock its own file on a non-elevated account (`icacls /deny` also takes the denied rights out of the account's
  own entry). HEAD: the answer to the diff review, above. The Unix-only test of HEAD was first built by CI, and CI on
  HEAD had not finished when this was written - not a basis for your verdict; the tag waits for it.

## Reply

ACCEPT or HOLD, then findings: severity (blocker / major / minor / note), file and line, the input or state that shows
it, what you ran or read. List what you could not check.
