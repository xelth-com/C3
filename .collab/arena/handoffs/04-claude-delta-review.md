# Delta review: the arena, stage 1, after the first review round

Read-only adversarial review of `git diff 84d8a68..HEAD -- crates plugin CHANGELOG.md` (branch `feat/arena`), in the
light of brief 01 and the two replies 02 and 03 in this folder. At most 500 words, verdict ACCEPT or HOLD; HOLD
only for a wrong rating, lost or damaged records, or a broken command. First say for each of F02-1..5 and F03-1..5
whether it is closed.

## The principle of the fixes: one problem has one verdict, kept at its canonical finding
- A rejection takes the judged severity off. A rejected finding cannot be judged; after a reopening it waits for
  the judge again (F03-1).
- A claim is refuted while the finding is rejected and any rejection since it last had another status carries
  evidence and `by_model` (F03-3).
- The judgment event is known by its typed member `severity`, not by its note (F02-5, F03-4).
- `--same-as` on a judged finding: the judgment moves to the canonical finding; it is dropped when that one has its
  own; the link is refused while the canonical one is rejected (F03-2).
- A rejection written on a duplicate stays allowed; a hint names the canonical finding (F02-1).
- The clean-sheet marker is looked for only in the findings of the replies that became players (F02-2). Every
  member of a stored `same_as` cycle resolves to its smallest id (F02-3).
- `--severity` is refused with `C3_PLUGIN_COMPAT=1` (F02-4, F03-5).
- The `--id` rules moved from `mode_status` into one pure function, `apply_change` (`findings_tool/mod.rs`).

## Look hardest at
- `apply_change` against the code it replaces: an order, a refusal or an output that changed for commands that have
  nothing to do with the arena (`--status`, `--same-as`, `--odc`, reopening).
- A sequence of commands that leaves two verdicts, none, or one at a finding nobody reads.

## Known limits (do not report), as in brief 01
- The judge can be wrong. A judge who does not link duplicates makes one unit for each side. The first reply of a
  model counts; its later replies on the same prompt do not.
