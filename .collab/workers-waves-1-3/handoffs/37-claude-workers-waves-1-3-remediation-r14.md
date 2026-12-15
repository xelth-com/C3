# Workers Waves 1a–3 — Round-14 Remediation Handoff (for Round-15 Acceptance)

- **Branch:** `feat/workers-wave1a`
- **Review range:** `ed33101..3085c1a` (`3085c1a0acf0ea8f3d2f2b1a29e50c51d9a3dd22`); the source change is 44 added lines in 3 files, 20 of them tests
- **Prior review:** Round 14 at `ed33101`: Gemini Neon `HOLD` (`F35-1..F35-3`), Astra `HOLD` (`F36-1..F36-3`). One blocker, the same for both, with the same remedy. Both confirmed `F33-1` as fixed.
- **Implementer:** Claude Opus 5.5. Nothing was pushed.

## The bar

As in Handoffs 31 and 34: no state a user can get into by ordinary use, an interruption, or another program in the checkout destroys or loses work, applies unverified work, or starts two workers on one run.

## What changed

| | Fix | Tests |
|---|---|---|
| `F35-1` = `F36-1` blocker | New `contain.rs::create_new_file_to_append_in`: an exclusive create without following links, whose handle writes to the end of the file; the regular-file and link-count checks are the ones of `create_new_file_nofollow_in`. `extend_in_place` uses it for the first stream. So do the two other places where C3 itself writes a new file others can reach: `work/attempt.rs::keep_public_copy` and `contain.rs::recreate_from_open`. The handle a worker gets for its output is unchanged: that file lies in private storage. | `tests_r13.rs::f33_2_*`: a competing write at `work-events-in-place` on the first stream, shorter and longer than the attempt; a write that stops half way on a new file. Without `append` it fails. |
| `F35-3` = `F36-3` | The comments of `verify_published_held` and `verify_published_in` say that the id is not held at the second look. | none |

## Not changed: follow-ups in the tech debt

`F35-2`, `F36-2`, and from Round 13 `F32-1..F32-5`, `F33-3..F33-8`.

## Known limits

- `keep_public_copy` and `recreate_from_open` have no test of a competing write of their own; they share the tested function.
- macOS was neither compiled nor run. `work_isolate` was not run on DrvFs.

## Post-Final-Edit Verification

The hash over `crates/`, `docs/`, `Cargo.toml`, `Cargo.lock` is the same before the first run, after the last one and at the commit.

- **WSL, `rustc 1.95.0`:** `cargo check --workspace --all-targets` 0 warnings; `contain::tests` 22, `work::isolate::tests` 47, `work::record::tests` 13, `work::tests` 19, CLI `work` 32, `work_isolate` 57: **190 passed, 0 failed**.
- **WSL, the pinned `rustc 1.97.0`, new in this round:** `cargo clippy --workspace --all-targets -- -D warnings` clean; all tests of `c3-core` and `c3` (`--lib` 1,212) and every `c3-cli` test binary pass. Two binaries first failed for reasons of the test setup and passed once it matched CI: `hook_scripts` (the shell script had Windows line ends in the mounted checkout; passed in a Linux clone) and `child_guard` (the target directory lay outside the repository, so `plugin/` was not found).
- **WSL on a Windows drive (DrvFs):** `tests_r13` and the CLI suite `work`, 32 of 32.
- **Windows (`CARGO_INCREMENTAL=0`, `-j 2`, one test thread):** `fmt --check` and `clippy -D warnings` clean; `c3-core` 335, `c3 --lib` 1,219, `--bin c3` 2, CLI integration 153: **1,709 passed, 0 failed**.
