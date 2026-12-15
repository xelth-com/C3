# Workers Waves 1a–3 — Round-11 Remediation Handoff (for Round-12 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Review range:** `c774ba1..83121d7` (`83121d7c5b016e272ababac0a16dcfd4baa27e03`)
- **Prior review:** Round 11 (`n=16`, `openai :: gpt-6.3-astra`, findings `F27-1..F27-14`), rated `useful: yes`
- **Implementer:** Claude Opus 5.5. No acceptance consultation was run for this handoff; nothing was pushed.

## Result

- **13 findings `verified`:** `F27-1..F27-5`, `F27-7..F27-14`.
- **1 major `wontfix`:** `F27-6`, a documented boundary (below). **It needs the reviewer's explicit agreement.**

New files: `crates/c3/src/work/isolate/{backup,events,tests_r11}.rs`.
New operator flag: `c3 work --task <t> --reconcile --id <id> --confirm-no-worker` (CLI only, refused in worker/reviewer children, not offered through MCP).

## `F27-6`: what can still be lost

An earlier version could be interrupted with a second link of a file in a delete stage. The clean-up of that link is the only place concerned; this version makes no such link. On POSIX the content is lost when **both** happen:

1. another process removes the restored file between the last look at it and the `unlinkat`, and
2. C3 is killed, or the machine stops, before the bytes are written back from the open handle.

No second copy is made beforehand. Windows holds the restored file open against removal. Handoff 26 counted this under `F25-3` as `verified`; that claimed too much. It is now stated at `contain.rs::remove_duplicate_link_if_id_matches_in`, at `recreate_from_open` and in `docs/work-mode.md`.

## Behaviour that changed for an operator

- **`--apply` and `--revert` refuse on a file system without permission bits** (a Windows drive mounted into WSL without `metadata`, FAT): a directory made `0700` there reads as open to everybody (`F27-4`).
- **An unrecorded empty runtime directory stays.** A coordinator killed between making such a directory and recording it leaves one; the run cannot get that storage and its clean-up stays owed until a person moves the directory away. The message names it (`F27-7`).
- **`events.jsonl` appears when an attempt ends** and no longer grows while a worker runs (`F27-10`).
- **A run an earlier build of this branch left with an `events.jsonl` and no digest cannot be resumed**; it ends as `artifact_error` (`F27-11`).
- **`--status` / `--wait` together with another mode are refused**, not only with `--reconcile` (`F27-14`).

## Findings

`f27_*` tests without a path are in `crates/c3/src/work/isolate/tests_r11.rs`, `f25_*` in `tests_r10.rs`, `r10_*` and `r11_*` in `crates/c3-cli/tests/work_isolate.rs`.

| Finding | Severity | Status | Files / symbols | Fix | Tests |
|---|---|---|---|---|---|
| `F27-1` | blocker | `verified` | `isolate.rs`: `IsolatedWorktree.admin`, `VerifiedWorktree`, `clear_worker_keep`, `remove_verified_worktree`; `mod.rs`: `Prelaunch::abort` | Git's admin directory stays open beside the worktree; the keep marker is removed through that handle after its identity was compared. `.git` is not read again | `f25_5_*`, extended by a redirected admin directory with a keep sentinel (`RC1`) |
| `F27-2` | blocker | `verified` | `reconcile.rs`: `why_absence_is_unproven`, `reconcile_run` | A search that could not have found the worker closes nothing; `--confirm-no-worker` replaces only that proof. A coordinator named only by the public record does not count | `f27_2_*` (2), `r11_an_unrecognizable_worker_is_not_taken_for_a_dead_one` (`RC2`) |
| `F27-3` | blocker | `verified` | `isolate.rs`: `discard_run`; `reconcile.rs`: `live_coordinator` | The ledger's live coordinator is asked right after the locks, before both branches; the sleeper of a parked run counts too | `f27_3_*`, `r11_a_discard_believes_the_ledger_about_a_live_alarm` |
| `F27-4` | blocker | `verified` | `isolate/backup.rs` | Owner and `0700` are checked on the open handle of `.apply-backup` and `pre` at every open; a permissive one is refused and left as it is. Same check for the delete stage and its retire directory | `f27_4_*`, `r11_an_apply_refuses_a_backup_directory_others_may_enter` (Unix, `RC3`) |
| `F27-5` | blocker | `verified` | `contain.rs`: `verify_published_in`, `Gone`, `publish_consumable_marker` | A missing destination is an error; only the `.kick` marker opts out. An exchange keeps the displaced version | `contain::tests::f27_5_*`: plain, creation, exchange, marker (`RC4`) |
| `F27-6` | major | `wontfix` | `contain.rs`: doc comments; `docs/work-mode.md` | Documented boundary, see above | none |
| `F27-7` | major | `verified` | `runtime.rs`: `create_exclusive`, `remove_recorded_runtime` | Nothing unrecorded is removed or adopted, empty or not; the debt stays | `f25_7_a_directory_that_was_there_before_is_never_adopted` |
| `F27-8` | major | `verified` | `mod.rs`: `verify_runtime_before_spawn`; `runtime.rs`: `verify_private_run_runtime_roots` | Last step of the pre-spawn callback on all three paths: held handle = directory at the path = directory in the ledger; `mimo::private_home_ready` again; staged prompt | `f27_8_*`, `r11_a_private_home_exchanged_before_the_spawn_starts_no_worker` |
| `F27-9` | major | `verified` | `mod.rs`: `pick_discardable` | The id is matched over records and ledger rows first, eligibility is decided afterwards | `r11_a_discard_prefix_that_fits_two_runs_is_refused` |
| `F27-10` | major | `verified` | `attempt.rs`: `Capture`, `keep_public_copy`; `runtime.rs`: `open_capture_root`, `keep_leftover_captures` | stdout/stderr go to `run-rt/<run>/attempts`; everything is judged by those bytes; the record gets copies | `r11_the_public_event_stream_is_not_what_a_run_is_judged_by`, `r10_an_attempt_is_judged_by_its_own_output_files_only`, `f27_10_*` (`RC5`) |
| `F27-11` | major | `verified` | `isolate/events.rs`; `TrustedRunRecord.events_digests` | SHA-256 of the stream in the ledger, checked before a resume starts a worker and before each append; mismatch is `artifact_error` | `f27_11_*` (2), `r11_an_edited_history_is_never_continued` (`RC5`) |
| `F27-12` | major | `verified` | `isolate.rs`: `validate_journal_against_plan` | All entries as planned, or all cleared where the state allows it | `f27_12_*`: every mixture over three entries (`RC4`) |
| `F27-13` | minor | `verified` | `reconcile.rs`: `sync_public_died`; `TrustedRunRecord.public_sync_pending` | The flag is written with the `died` row and cleared after `run.json`; the same command finishes it | `f27_13_*` |
| `F27-14` | minor | `verified` | `mod.rs`: `run` | Modes are counted before any dispatch | `r11_status_and_wait_refuse_a_mode_beside_them` (14 combinations) |

Found on the way and fixed with `F27-11`: the directives for the collaboration board were harvested from the public `report.md`; they now come from the checked stream.

## Post-Final-Edit Verification

WSL first, then Windows, one after the other. A hash over `crates/`, `docs/`, `Cargo.toml` and `Cargo.lock` taken before the first run, after the last one and after the commit is the same.

### WSL Ubuntu Linux (`rustc 1.95.0`, `-j 2 -- --test-threads=1`)

- `cargo check --workspace --all-targets -j 2`: pass, 0 warnings
- `contain::tests` **21**, `work::isolate::tests` **39**, `work::record::tests` **13**, `work::tests` **19**: all passed, 0 failed
- `c3-cli` `work` **32**, `work_isolate` **53**: all passed, 0 failed
- **Required list: 177 passed, 0 failed.** In addition the whole `cargo test -p c3 --lib`: **1,203 passed, 0 failed**

### Windows (`CARGO_INCREMENTAL=0`, `-j 2 -- --test-threads=1`)

- `cargo fmt --check`: pass; `cargo clippy --workspace --all-targets -j 2 -- -D warnings`: pass, 0 warnings
- `cargo test -p c3-core`: **335 passed, 0 failed** (291 + 8 + 27 + 9)
- `cargo test -p c3 --lib`: **1,210 passed, 0 failed**
- `cargo test -p c3-cli --bin c3`: **2 passed, 0 failed**
- CLI integration: **149 passed, 0 failed** (`branches` 18, `child_guard` 14, `finish` 28, `mcp_integration` 5, `work` 32, `work_isolate` 52)
- `cargo build -p c3-cli --bin c3 -j 2`: pass
- **Windows total: 1,696 passed, 0 failed** (Round 10: 1,679)

The first Windows run of `work_isolate` was cut off by my own 500 s time limit without a result; the count is from the complete repeat (429 s) on the same sources.

## For the reviewer to look at

1. **Changed older tests.** Two Round-10 tests described behaviour these findings reject: an empty pre-existing runtime directory is no longer "made anew" (`f25_7_a_directory_…`), and attempt files lie in private storage (`r10_an_attempt_keeps_the_unknown_files_…`, `r10_an_attempt_is_judged_…`). The last one lost its case for the *first* launch: the private path contains the run's generation and cannot be known to a fixture beforehand. `work::attempt::tests` covers the reading. Fixtures that build `.apply-backup` or a delete stage by hand now make it `0700`.
2. **`F27-2`:** a legacy row is a real row with the newer fields removed; the earlier binary was not run. On Linux a negative search still closes the run without a confirmation, because the working directories of this user's processes are readable there.
3. **`F27-4`:** a directory that belongs to *another user* is refused by the same function, but no test covers it (it needs a second uid). Windows checks nothing here and the docs say so.
4. **`F27-8`:** the self-fix turn uses the same function as the resumed one and has no end-to-end test. On Windows the open handle prevents the exchange, which the tests assert instead.
5. **`F27-11`, `F27-13`:** the interruption between two writes is set up as the state it leaves (or injected as an unreadable `run.json`), not produced by killing C3.
6. **Same user.** A process of the same user can still write into `run-rt/` and into the ledger. The docs state this.

## Known and not changed

- `patch.diff` is still read from the public record for the test-weakening and no-progress checks of the self-fix loop. Whether a run can be applied does not depend on it.
- In a run in the live checkout, the separate stderr file of a *resumed* attempt is gone if the very last write of `run.json` fails: the private storage is retired with the ledger update before it. Its event stream is in `events.jsonl` by then.
- The Apple paths (`target_vendor = "apple"`) were neither compiled nor run; there is no macOS host here.
- `CHANGELOG.md` has no entry: none of this branch's earlier commits wrote one.
