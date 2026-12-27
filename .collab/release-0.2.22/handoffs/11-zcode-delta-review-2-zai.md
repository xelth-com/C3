# Handoff 11 - GLM (zcode): delta-review-2-zai

Date: 2026-12-16 13:04 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 53 min ago).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 6a859c51-2816-42d6-a5fb-13a5b648f66f.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-1add86ec52e9407f9bbb9b3f302e42e1.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-ffdd2b30c28241fea737bd4340dcd304` of HEAD 4913106fbda5af326785813e6f055c454b7cfab4 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_e0f1fc42-f121-4cb2-a24c-140d2c084e38` (source: events).
Brief: `.collab/release-0.2.22/handoffs/10-claude-delta-2.md` (sha256 fca2d6cca4ca). Reviewed: 4913106, base 4913106fbda5af326785813e6f055c454b7cfab4, tree sha256 a3804e110c5b, 0 changed files.
Bridge outcome: usable reply. Wall time: 1260 s. Tokens: in 2181482 (cached 1970944), out 74269, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The four findings marked fixed hold for their triggers, and the lock is taken, released and removed only by its holder under the repository lock; what I found are three narrow cases that refuse rather than allow (findings 1-3), none a blocker or major. Findings: 0 blocker, 0 major, 2 minor, 1 note (F11-1..F11-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/11-zcode-delta-review-2-zai.reply.json`.
Raw event stream: `handoffs/11-zcode-delta-review-2-zai.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** No blocker or major. I ran nothing; everything below is from reading.

**Read:** the whole patch; `own_changes.rs` whole; what `confirm` and `discard_run` call in `isolate.rs`, `reconcile.rs`, `record.rs`, `mod.rs`, `runtime.rs`; F08-1 to F09-4; the design's last section; the own-changes tests. **Not read:** `verify_rec_matches_trusted`, `compute_isolated_changed`, the rest of `discard_run`, `apply_run`, `run_check_cmd`, `fingerprint_git_admin`, `publish_under_root`.

## 1. Findings of round 2 marked fixed
- **F08-1, F09-1** hold: settle no longer runs the conflict gate and a running check makes the run busy (`reconcile.rs:91`). What remains is the other way round, a dropped pass (finding #2).
- **F08-2, F09-4** hold: no pid is judged. The lock has a case of its own that cannot be told (finding #1).
- **F08-3** holds: the reservation comes first, a second confirmation is refused at admission, and one that comes after a drifting check fails in `prepare_check`.
- **F09-2** holds: only the holder snapshots and `arm_check` compares with the digest left behind. Residual: C3 dying between `arm_check` and the start of the check, then any change of the checkout, gives `<interrupted-check>` though no check ran (milliseconds; it refuses, it does not allow).

## 2. Twice, lost, locked out
- **Twice at once:** only if somebody deletes a held lock file by hand (the holder keeps the old file, a second confirmation locks a new one). C3 never does.
- **Lost, then run again:** three cases outside the known list, all refusing rather than allowing (finding #2).
- **Locked out for good:** one case outside the known list (finding #1).

## 3. A pass or an apply not earned
None found beyond F09-3 and the accepted make-and-take-back. `Confirmed` needs a passed check, no drift, an unchanged row, no refusal (under the repository lock) and no hit. A pass beside an unreadable `run.json` is never recorded.

## 4. The lock file
- **Leftover:** harmless: empty, held by nobody, the same path reused and removed by the next holder. Left when `CheckHold` is dropped without `release`: settle without the repository lock (`own_changes.rs:786`), `give_back` without it (`:1036`), a reservation the ledger refused (`:682`).
- **Deleted at the wrong moment:** not found. The holder releases under the repository lock; `discard_run` removes the file only after `live_coordinator` found nobody holding it, under the same lock (`isolate.rs:6508-6522`). Hardening: finding #3.
- **Inherited by the check's process:** I expect not (std files are not inheritable on Windows, close-on-exec on Unix), but nothing proves it. If it were, an orphaned check would keep the run busy until it ends (RC3).

## Requested checks
- **RC1** (finding #1), repository root, workspace-write, 5 min: in `tests_own.rs`, from `a_running_check_of_a_confirmation_holds_the_run`, make the lock file read-only (Unix: not as root) and assert `is_running()`. `true` confirms; `false` after the remedy.
- **RC2** (finding #2), repository root, workspace-write, 3 min: `own_changes_a_failed_check_is_kept_without_a_readable_run_json` with a passing check: restore `run.json`, confirm again, read `runs_of_check`. `before + 1`: the pass was kept. `before + 2`: the check ran again.
- **RC3** (inherited handle), repository root, workspace-write, 5 min, Windows: a check that starts a detached sleeper (`start /b ping -n 120 127.0.0.1`) and waits for the gate; kill C3, open the gate, and run `--discard` once the check's own process is gone. `runs its check` while only the sleeper lives: the handle is inherited.
- **RC4** (finding #2), repository root, workspace-write, 3 min: hold `<CODEX_HOME>/c3/work-ledger/<key>.lock` for 70 s from another process while a gated check runs, then open the gate. Expected: `repository mutation lock stayed busy`, `<key>.<generation>.check.lock` left, the row armed, the next confirmation running the check again.
- **RC5**, read-only: the Linux CI result of this commit for `tests_own` and the `own_changes` tests.

---

### Findings

- **F11-1** [minor] `crates/c3/src/work/isolate/own_changes.rs:65`, `crates/c3/src/work/isolate/own_changes.rs:70`, `crates/c3/src/work/isolate/reconcile.rs:53`, `crates/c3/src/work/isolate/isolate.rs:6514` - OwnCheck::is_running opens the lock file for reading AND writing and counts every error other than NotFound as held. A leftover lock file that the asking C3 cannot open for writing keeps the run busy for good: confirmations, --discard (refused by live_coordinator before the line that would remove the file) and every worker of the task that is not provably apart. Nothing in C3 removes the file then and no message names it; the discard refusal tells the operator to stop a pid that is dead or unrelated. This is a run locked out for good in a case the brief does not list as known. Trigger: C3 is killed during a confirmation check, so the lock file stays. A later C3 runs under an account that may read the file but not write it (another uid sharing CODEX_HOME or the git-common-dir fallback), or on Windows the file carries the read-only attribute. Evidence: read-code: is_running opens self.lock with read(true).write(true); the arm Ok(file) => file.try_lock_shared().is_err() and the arm Err(e) => e.kind() != NotFound both say held, so a failed open counts as a running check.; read-code: live_coordinator and busy_reason both take is_running() for the truth; busy_with names only owner_pid and started, not the lock path.; read-code: confirm is refused through busy_reason; discard_run is refused while live_coordinator says the check runs, which is before remove_file(&c.lock); a worker of the task is refused unless apart. Only a holder's release or that remove_file line deletes the file.; inferred: No command of C3 ends that busy state; it lasts until the file is removed by hand. Verify: Unit test next to a_running_check_of_a_confirmation_holds_the_run: create the lock file, make it read-only (Unix: run as non-root), assert is_running() is true, then call discard_run on that row and read the refusal. Remedy: In is_running open the file for reading only (a shared LockFileEx or flock needs read access alone). Let busy_with and the words of live_coordinator name the lock path, and when the open fails say that nobody may hold it and that the file can be removed after a look.
- **F11-2** [minor] `crates/c3/src/work/isolate/own_changes.rs:803`, `crates/c3/src/work/isolate/own_changes.rs:862`, `crates/c3/src/work/isolate/own_changes.rs:786`, `crates/c3/src/work/isolate/own_changes.rs:506` - In three cases outside the known list the verdict of a check does not reach the ledger and the check runs again. (a) A check that PASSED is not kept when the run cannot be opened at settle (run.json unreadable, the task's admission lock busy for 10 s, a record that diverged): the fallback calls write_result with refused set, so the pass stays Open, the reservation is cleared, check.log is not written, and the next confirmation runs the check again. (b) When the repository lock stays busy through the six tries (60 s) or the ledger cannot be written, any verdict is lost, hold is dropped with the lock file left and the armed reservation still in the ledger. (c) From (b): the next confirmation runs the check again, a failed one too; if the checkout changed meanwhile it records <interrupted-check> although the check had completed. All three refuse rather than allow, but the module text says such a result loses nothing. Trigger: (a) run.json unreadable or the admission lock held for more than 10 s exactly when a passing check ends. (b) Another operation holding <work-ledger>/<key>.lock for more than 60 s after the check, or the ledger unwritable at settle. Evidence: read-code: When with_run_open fails before its closure and nothing was written, settle calls record(Some(&why)) and returns that error; hold is released only if written.; read-code: With refused set, a passed check never reaches Confirmed: own_check is set to None, check_passed stays as it was, end stays Open. tell_result is not called on that path, so check.log is not written.; read-code: The admission lock and the repository lock each give up after 10 s; settle tries the repository lock six times without a pause and then returns Err through ?, which drops hold without release.; read-code: The new test covers a failed check beside an unreadable run.json only; no test lets a check pass there.; inferred: With the armed reservation left, the next confirmation takes it over: unchanged checkout, the check runs again; changed checkout, <interrupted-check>. Verify: Variant of own_changes_a_failed_check_is_kept_without_a_readable_run_json with a passing check: after the first command restore run.json, confirm again and compare runs_of_check with its value before. Remedy: Either list these cases under known and accepted, or: (a) when the row is unchanged with no drift and no hit, record check_passed = Some(true) on the ledger alone and leave own_changes to the next confirmation; (b) keep the verdict for a later settle instead of dropping it.
- **F11-3** [note] `crates/c3/src/work/isolate/isolate.rs:6520`, `crates/c3/src/work/isolate/own_changes.rs:89` - discard_run removes whatever path is stored in own_check.lock without checking that it is the ledger's own <key>.<generation>.check.lock. Under the trust model (the ledger is the coordinator's own) that is fine; it is a new delete-by-path on --discard for anything that can edit the ledger, whose fallback place lies inside the git common dir. Trigger: A ledger row whose own_check.lock names another file. Evidence: read-code: remove_file(&c.lock) uses the stored string as it is.; read-code: CheckHold::take builds the name from the ledger path and the generation, so the expected path can be rebuilt from the row.; assumed: The ledger is taken as the coordinator's own; nothing else keeps the stored path honest. Verify: In a unit test, set own_check.lock of a row to a scratch file outside the ledger directory that nobody holds, run discard_run and check whether the scratch file survives. Remedy: In discard_run build the path from repo_ledger_paths and trusted.generation and remove only that; ignore the stored string there.

### Prior findings

_(none)_

## Verdict: ACCEPT

The four findings marked fixed hold for their triggers, and the lock is taken, released and removed only by its holder under the repository lock; what I found are three narrow cases that refuse rather than allow (findings 1-3), none a blocker or major.

### Blockers

_(none)_

### Unproven scenarios

- Whether the check's process inherits the lock handle on Windows (RC3); nothing was run here.
- Lock behaviour on Linux and macOS: verified on Windows only by the coordinator, and the CI of this commit is not read (RC5).
- A passed check beside an unreadable run.json or a busy admission lock at settle (finding #2, case a): inferred from the code, not run (RC2).
- Settle while the repository lock stays busy for 60 s or the ledger cannot be written (finding #2, case b): inferred, not run (RC4).
- A leftover lock file that cannot be opened for writing (finding #1): read from the code, not reproduced (RC1).

### First-run checklist (observable)

- [ ] After the first real confirmation on each platform: <work-ledger>/<key>.<generation>.check.lock is gone and the row has no own_check.
- [ ] A refusal while the check runs says its check runs for --own-changes (pid ...) and that pid is the live C3.
- [ ] After a failed check: the ledger row says check_failed, check.log exists, and the next confirmation refuses with its --check failed.
- [ ] After C3 was killed during the check: the next confirmation is admitted once the orphaned check ended; a refusal then points at an inherited lock handle (RC3).
