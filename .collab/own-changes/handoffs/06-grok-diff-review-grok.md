# Handoff 06 - Grok (grok): diff-review-grok

Date: 2026-12-16 01:07 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 1fbbbeb4-c39c-4101-8201-5f037b022533.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-cb15adb3b6d84b42a31ee5b9e6f40f62.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27c1f-14b2-7051-bd2c-806eeecba1af` (source: events).
Brief: `.collab/own-changes/handoffs/01-claude-diff-review.md` (sha256 2e61b5b1a160). Reviewed: e1e1821, base e1e1821090d32b0238b7343e7d5ebee79a75f89c, tree sha256 36f33fab2ce5, 0 changed files.
Bridge outcome: usable reply. Wall time: 923.8 s. Tokens: in 150760 (cached 1915264), out 61185, reasoning 55246.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The eight invariants hold on the paths that can be read, but resume_once does not compile and a crash in settle leaves a passed check that --apply cannot finish. Findings: 1 blocker, 1 major, 1 minor, 0 note (F06-1..F06-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/06-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

## 1
No sequence I can trace applies a tampered run unless the ledger code matches that run, generation and current path list. `tamper_blocks` (`own_changes.rs` 45-55) stays true until `own_changes` matches `code_for` of the row's paths. `apply_run` (`isolate.rs` 5152-5156) refuses when that is true or `mirror_agrees` fails. A wrong code returns in `refuse_unless_confirmable` (322-327) before any ledger or `run.json` write. A longer list fails the code. `never_confirmable` (59-88) rejects snapshot errors, an incomplete snapshot, an unattributed change, `.git/hooks`, an empty path list, and any outcome other than `done` or `check_failed` with `check_stopped_by_tamper`.

The check runs again only when `check_cmd` is set and `check_passed != Some(true)` (98-100), after the repo lock drops (`confirm` 513-520), between two snapshots (`run_check_once` 365-383), with no self-fix. `settle` locks again and returns if generation, paths, outcome, check state, confirmation or worktree path changed (405-416). Apply then still checks scope (5158), the check record (5165), worktree fingerprints and live-versus-start (5337-5437). Journal and backup code is untouched.

Resume, kick and the alarm test `tampered`, which is only set with `||=` (`isolate.rs` 1614; `mod.rs` 3610, 4535; claim at 1133). Confirmation does not clear it. MCP does not pass `own_changes`. A C3 child is refused for `c3 work`. After a CLI confirmation, MCP `apply` can apply with no flag, because the block is already lifted. That matches a later `--apply`. It does not match the new MCP sentence that a tampered run is applied only from the command line.

`resume_once` does not compile (finding #1), so invariant 8 is not a program yet. `do_kick` writes `.kick` for a live `waiting_quota` sleeper without reading `tampered` (`mod.rs` 4758). A tampered run is not parked (`run_prepared` returns at 2130; `alarm_loop` checks at 4535). Not a reachable bypass.

Design point 7 (arena) is outside these eight. Suppression trusts `run.json` only (finding #3).

## 2
A wrong code writes nothing. `--discard` still applies.

A crash in `record_confirmation` after the ledger write and before the mirror (341-350) leaves the path list unchanged, so a later `--apply` proceeds.

A crash in `settle` after the success `edit_row` (481-490) and before `mirror` (492) is not repaired. The ledger already says `done`, `check_passed: true` and confirmed. The retry skips the check, and `mirror` copies only tamper fields (242-246), not `status` or `check`. `apply_run` then refuses on status (5198) or the check record (5165). Discard gates through `isolate.rs` 6628 do not compare status with outcome, so the run is discardable and not appliable.

A crash after the live-hit `edit_row` (443-451) and before `mirror` makes the lists differ. `tampered_refusal` then prints no code (137-145). Same: discardable, not appliable, until `run.json` is hand-edited to the ledger list.

## 3
No. `run_check_cmd` uses `status.success()` (`mod.rs` 5518). `Ok(true)` needs `stop_reason == "tampered"` and `last_check_passed` (6073-6080). A failed command sets `last_check_passed` false before tamper forces `passed = false` (5666, 5936, 6005), so `never_confirmable` rejects it (86). `settle` writes `done` only when `ran.passed` and `hits` is empty (468-499). A failed confirmation check forces `check_failed` and clears the stopped flag (430-434, 468-471).

A check skipped because the tree was already dirty leaves worker status `done` with no `check_passed` (`mod.rs` 1913, 2017-2018). That check did not fail. Apply still requires `check_passed == Some(true)` when a command is set.

## 4
Yes for the list the code binds. `tampered_refusal` (114-173) prints every ledger path, marks paths also in `verified_files`, names `check_cmd` when a check will run, warns for `.git/config`, `.git/wt-admin/config` and `.git/info`, and prints the command with the 12 hex digits. `code_for` (27-40) is run id, generation and that sorted unique list. It does not include the worker-overlap mark. The refusal does not say that one added path kills the code. Paths are comma-joined, so a comma inside a path is ambiguous. `print_tampered` (`mod.rs` 2144) lists paths and points at `--apply`; it does not print the code.

## 5
Covered: wrong code, another run's code, hooks, snapshot markers, a legacy empty list, an edited `run.json`, a skipped check that fails, a live edit during that check, a pass on the new code, a worker-file conflict, `--resume` and `--kick` after the outcome is edited to `quota`, arena after apply and revert.

Not covered: finding #1, finding #2, a check that ran and was stopped (`Ok(true)`) rather than skipped, a confirmation check that edits a verified worktree file, the quota alarm process, two confirms at once. Race points `work-own-changes-before-check` and `work-own-changes-after-check` have no test.

Unread: the apply transaction after preflight, and `discard_run` past line 6628.

## Requested checks
RC1. Repository root: `cargo check -p c3 --offline` (workspace-write, about 3 minutes). `error[E0382]` at `crates/c3/src/work/mod.rs:4258` confirms finding #1.

---

### Findings

- **F06-1** [blocker] `crates/c3/src/work/mod.rs:4255`, `crates/c3/src/work/mod.rs:4258` - resume_once moves the Result of run_check_and_self_fix in the first if-let and uses that same value in the second if-let. Result<bool, String> is not Copy, so crates/c3 does not compile and no quota or timeout resume that reaches --check can run. Trigger: cargo check -p c3, or c3 work --resume on an isolated run whose --check is non-empty. Evidence: read-code: checked is bound to run_check_and_self_fix(...), consumed by if let Ok(stopped) = checked, then used again by if let Err(e) = checked.; read-code: The function returns Result<bool, String>. The first-attempt path matches that Result once. The resume path matches it twice.; inferred: String is not Copy, so the second match is E0382. Verify: In the repository root run cargo check -p c3 --offline and expect error[E0382] at crates/c3/src/work/mod.rs:4258. Remedy: Match the Result once, as run_prepared does at mod.rs 1990: Ok sets check_stopped, Err calls finalize_attempt_error.
- **F06-2** [major] `crates/c3/src/work/isolate/own_changes.rs:242`, `crates/c3/src/work/isolate/own_changes.rs:443`, `crates/c3/src/work/isolate/own_changes.rs:481`, `crates/c3/src/work/isolate/own_changes.rs:492`, `crates/c3/src/work/isolate.rs:5165`, `crates/c3/src/work/isolate.rs:5198` - If the process dies after settle's ledger write and before run.json is mirrored, a confirmation check that already passed cannot be applied. The retry skips the check and does not copy status or the check record. A crash after a live-hit path merge and before the mirror makes the lists differ and the refusal prints no new code. Trigger: Kill the process after write_trusted_ledger returns from settle's success edit_row (own_changes.rs 481-490) and before mirror (492). Or kill it after the hits edit_row (443-451) and before its mirror. Then run the same --apply --own-changes command. Evidence: read-code: Success edit_row sets outcome done, check_passed true and own_changes. mirror then sets run.json status and check. mirror itself copies only tampered, tampered_paths and own_changes before the closure.; read-code: A retry sees check_passed Some(true), so check_needed is false, and record_confirmation calls mirror with an empty closure.; read-code: apply_run refuses when run.json status is not done or the check record did not pass. When the path lists differ, tampered_refusal returns before it prints a code.; read-code: discard_run's verify_rec_matches_trusted does not compare status to outcome, and the following gates do not either, for an active run that is not yet applied. Verify: Under a debugger, stop after the success edit_row's write_trusted_ledger and skip the mirror. Run --apply --id <run> --own-changes <code> again. Expect a refusal that status is not done or the check did not pass, while the ledger row is already outcome done with check_passed true. Then --discard --discard-reason operator should still succeed. Remedy: On a retry, if the ledger already has outcome done, check_passed true and a matching confirmation, write that status and check record into run.json before the apply gates. If a live-hit merge was committed only to the ledger, still print the new code after showing both lists, or mirror the ledger list under the lock before refusing.
- **F06-3** [minor] `crates/c3/src/work/arena.rs:181`, `crates/c3/src/work/detach.rs:399` - Arena tamper suppression and the status exit code treat any run.json that has own_changes set and is applied or reverted as not tampered. They never check the ledger, the code, or that the stored paths still match. Trigger: Edit that run's run.json so own_changes is an object and apply_state is applied, while tampered stays true and the ledger has no confirmation. Evidence: read-code: confirmed_own is rec.own_changes.is_some() && (is_applied || is_reverted). raw_tampered is then forced false.; read-code: exit_of uses the same own_changes.is_some() && applied|reverted test against the public record.; read-code: OwnChanges fields default, so a JSON object {} deserializes as Some. Verify: On a tampered, unconfirmed run, set run.json own_changes to {} and apply_state to applied. Run c3 work --arena --json and expect tampered 0 for that provider. Remedy: Count a run as confirmed only when the ledger row's own_changes.code equals code_for of that row's current tampered_paths, and the run is applied or reverted.

### Prior findings

_(none)_

## Verdict: HOLD

The eight invariants hold on the paths that can be read, but resume_once does not compile and a crash in settle leaves a passed check that --apply cannot finish.

### Blockers

- **F06-1** `crates/c3/src/work/mod.rs:4255`, `crates/c3/src/work/mod.rs:4258` - resume_once moves the Result of run_check_and_self_fix in the first if-let and uses that same value in the second if-let. Result<bool, String> is not Copy, so crates/c3 does not compile and no quota or timeout resume that reaches --check can run. Verify: In the repository root run cargo check -p c3 --offline and expect error[E0382] at crates/c3/src/work/mod.rs:4258. Remedy: Match the Result once, as run_prepared does at mod.rs 1990: Ok sets check_stopped, Err calls finalize_attempt_error.

### Unproven scenarios

- The crate was not compiled and the tests were not executed.
- No crash was injected between the ledger write and the run.json write.
- A real quota-alarm sleeper was not run, only the tampered checks in alarm_loop, resume_env_with_prompt and record_trusted_resume_claim_locked.
- check_stopped_by_tamper was not followed through an actual run_check_and_self_fix execution; the Ok(true) condition was read.
- Two overlapping --apply --own-changes processes were not run.
- discard_run was not read past isolate.rs:6628.

### First-run checklist (observable)

_(none)_
