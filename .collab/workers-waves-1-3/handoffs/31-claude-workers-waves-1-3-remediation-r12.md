# Workers Waves 1a–3 — Round-12 Remediation Handoff (for Round-13 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Review range:** `83121d7..448ee14` (`448ee147e9a35ac47d6307bf00acb24948f01f5f`); the source change is about 1,100 added lines, half of them tests
- **Prior review:** Round 12: Gemini Neon `ACCEPT` (`F29-1..F29-3`), Astra `HOLD` (`F30-1..F30-9`, two blockers). Both agreed to the `F27-6` boundary.
- **Implementer:** Claude Opus 5.5. Nothing was pushed.

## What this feature is for

The workers let models of other labs do the coding when a frontier subscription is at its limit. The measure is frontier tokens saved, not completeness. So the bar for the merge into `main` is: no state a user can get into by ordinary use, an interruption, or another program in the checkout destroys or loses work, applies unverified work, or starts two workers on one run. Everything else is welcome as a follow-up.

## Result: all 12 findings `verified`

`U` = `crates/c3/src/work/isolate/tests_r12.rs`, `T` = `crates/c3-cli/tests/work_isolate.rs`, `W` = `crates/c3/src/work`.

| Finding | Severity | Fix | Tests |
|---|---|---|---|
| `F30-1` | blocker | `W/isolate.rs::delete_live_staged`: the identity of the prepared directory is kept over the rename; the reopened stage has to be that directory and pass `require_private` before its marker is read or the live file is moved | `U::f30_1_*` (`RC1`): a permissive and a private replacement, both with the matching marker |
| `F30-2` | blocker | `W/isolate/reconcile.rs::why_absence_is_unproven`: outside Windows only a worker the ledger names makes its absence certain. Working directory, environment and command line still find a worker, and then refuse even a confirmed closing | `T::r11_an_unrecognizable_worker_*` (`RC2`): a surviving worker in the worktree, and one outside it; `f27_2_*`, `f25_9_*` |
| `F30-3` | major | `W/mod.rs::ResumeEnv::enter_launching`, one function for resume and self-fix: lock, launching mark, lock released, then the runtime check as the last step | `T::r11_a_private_home_exchanged_*`, second race point `work-resume-launching` |
| `F30-4` | major | A new run is registered with the digest `<absent>`; an empty list means a row of an earlier version, and its history is not continued, present or not | `U::f30_4_*`, `T::r12_a_run_without_any_digest_*` |
| `F30-5` | minor | The history is checked before each self-fix claim | `T::r12_no_self_fix_is_started_*` |
| `F30-6` | minor | A row with `public_sync_pending` is not evicted, unless the run was discarded | `U::f30_6_*` |
| `F30-7` | major | `W/isolate/events.rs::publish_history`: no-replace for the first stream, then a checked exchange with the verified bytes as basis; a displaced version is kept and named. The first `.stderr` never replaces a file | `U::f30_7_*`, `T::r12_a_foreign_stderr_file_*` |
| `F30-8` | major | Copying worker output returns its failure. `--reconcile` (live run) and `--discard` then change nothing; a failed attempt sets `captures_owed`, which every removal respects until `--reconcile` has copied the output | `U::f30_8_*`, `U::f29_1_*` |
| `F30-9` | minor | Documentation corrected in four places, also at `contain.rs::remove_duplicate_link_if_id_matches_in` | none |
| `F29-1` | minor | `--discard` copies worker output only after every refusal | `U::f29_1_*` |
| `F29-2` | minor | A worker that did not start leaves no `events.jsonl`, `.stderr` or empty capture files | `T::r12_a_worker_that_does_not_start_*` |
| `F29-3` | note | `--status`/`--wait` refuse `--arena` and `--recommend` | `T::r11_status_and_wait_*` (18 combinations) |

## Behaviour that changed for an operator

- On Linux and macOS an interrupted launch whose worker the ledger does not name always needs `--reconcile --confirm-no-worker`, even when the command line named the run: a process can overwrite its own. The window is the time between the spawn and the ledger entry of the child.
- `--discard` can now refuse because worker output could not be copied into the record.

## Known limits

- A file system without an atomic exchange (a Windows drive in WSL) gets a plain rename of `events.jsonl` right after the comparison; an edit in that step is lost. Documented.
- The separate stderr of a resumed or self-fix attempt is not kept once the attempt was recorded. For a live run it goes just before the last write of `run.json`. Documented instead of changed (the second half of `F30-8`).
- The self-fix turn shares `enter_launching` with the resume and has no end-to-end test of an exchange. On Windows the open handle prevents the exchange; the tests assert that.
- Interruptions are set up as the state they leave, not by killing C3. The foreign-uid check has no test. macOS was neither compiled nor run.

## Post-Final-Edit Verification

WSL first, then Windows, one after the other. The hash over `crates/`, `docs/`, `Cargo.toml`, `Cargo.lock` is the same before the first run, after the last one and after the commit.

- **WSL (`rustc 1.95.0`):** `cargo check --workspace --all-targets` 0 warnings; `contain::tests` 21, `work::isolate::tests` 45, `work::record::tests` 13, `work::tests` 19, CLI `work` 32, `work_isolate` 57: **187 passed, 0 failed**. The whole `c3 --lib`: 1,209 passed, 0 failed.
- **Windows (`CARGO_INCREMENTAL=0`, `-j 2`, one test thread):** `fmt --check` and `clippy -D warnings` clean; `c3-core` 335, `c3 --lib` 1,216, `--bin c3` 2, CLI integration 153 (`branches` 18, `child_guard` 14, `finish` 28, `mcp_integration` 5, `work` 32, `work_isolate` 56): **1,706 passed, 0 failed**.
