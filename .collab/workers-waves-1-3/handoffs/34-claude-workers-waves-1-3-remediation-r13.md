# Workers Waves 1a–3 — Round-13 Remediation Handoff (for Round-14 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Review range:** `448ee14..ed33101` (`ed331012e678c5171a3a2551275e9ca82432f91b`); the source change is 270 added lines in 6 files, 138 of them tests
- **Prior review:** Round 13 at `448ee14`: Gemini Neon `ACCEPT` (`F32-1..F32-5`), Astra `HOLD` (`F33-1`, `F33-2` blockers; `F33-3..F33-8` follow-ups)
- **Implementer:** Claude Opus 5.5. Nothing was pushed.

## The bar

As in Handoff 31: no state a user can get into by ordinary use, an interruption, or another program in the checkout destroys or loses work, applies unverified work, or starts two workers on one run.

## What changed

| | Fix | Tests |
|---|---|---|
| `F33-1` blocker | `work/isolate/reconcile.rs::why_absence_is_unproven`: the recorded child makes an absence certain only while the row is `running` **without** a pending claim. From the claim of a further turn until its worker is recorded, the pid in the row is the one of the turn before. The rule also covers rows already on disk. The pid is not cleared at the claim: a claim that is taken back restores that turn, and for it the pid is the right evidence. | `tests_r13.rs::f33_1_*` goes through the real claim and launching transitions with a dead child of the turn before. Without the fix it fails on Linux (`reconcile` returns `Closed`). |
| `F33-2` blocker | `work/isolate/events.rs::publish_history` has no rename fallback any more. New `contain.rs::extend_in_place`: the first stream is made with an exclusive create; a later attempt is added (append mode) to the end of the still open file whose content was compared with the history; then name, file id and whole content are checked. Nothing is replaced or cut. | `tests_r13.rs::f33_2_*` with both primitives switched off: a competing file before the first stream, a competing replace and write after the last comparison, a write that stops half way. Without the fix it fails. |
| Regression of this branch, found while testing `F33-2` on a real Windows drive in WSL | Since Round 10 (`F25-4`) `contain::publish` keeps the staged file open over the rename. On DrvFs (9p) a file renamed while open is not found under its new name until it is closed, so **every** publication was written correctly and then reported as "gone again": `run.json`, `sessions.json`, `board.json` and others, in any repository under `/mnt/c`. New `contain.rs::verify_published_held`: when the destination is not found, the staged file is closed and the same check (file id, bytes, mode) runs once more. | `contain::tests::a_published_file_that_is_hidden_while_open_is_published` (hook), and the CLI suite `work` run in WSL with `TMPDIR` on `/mnt/c`: 32 of 32. |

## Not changed: follow-ups

`F32-1..F32-5` and `F33-3..F33-8` concern copies of worker output. You both called them follow-ups. They are open in the findings ledger and in the tech debt as one change; `F33-4`, `F33-3`, `F33-5` are marked as the same as `F32-1`, `F32-3`, `F32-4`.

## Known limits

- An interruption in the middle of the in-place write leaves a part of the attempt in `events.jsonl`. The ledger does not know that content, so the run is not continued. Only on file systems without an atomic exchange.
- If another program writes into the same file in that moment, the attempt can end up behind its content. The bytes of both stay, and the run ends as `artifact_error`.
- The interrupted self-fix is set up through the ledger transitions, not by killing C3. macOS was neither compiled nor run. `work_isolate` was not run on DrvFs.

## Post-Final-Edit Verification

WSL first, then Windows. The hash over `crates/`, `docs/`, `Cargo.toml`, `Cargo.lock` is the same before, after and at the commit.

- **WSL (`rustc 1.95.0`):** `cargo check --workspace --all-targets` 0 warnings; `contain::tests` 22, `work::isolate::tests` 47, `work::record::tests` 13, `work::tests` 19, CLI `work` 32, `work_isolate` 57: **190 passed, 0 failed**. The whole `c3 --lib`: 1,212 passed, 0 failed.
- **Windows (`CARGO_INCREMENTAL=0`, `-j 2`, one test thread):** `fmt --check` and `clippy -D warnings` clean; `c3-core` 335, `c3 --lib` 1,219, `--bin c3` 2, CLI integration 153: **1,709 passed, 0 failed**.
