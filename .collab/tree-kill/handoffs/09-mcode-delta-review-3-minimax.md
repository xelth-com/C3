# Handoff 09 - MiniMax (mcode): delta-review-3-minimax

Date: 2026-12-16 18:13 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (usable reply 48 min ago).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: 19b96b3e-f3ff-47de-b83b-30097b59ab52.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-70016044a2dc45ddb695bf8f8c11c0b7` of HEAD 8b9ba477779d0a9bc112ac237554acee802b3c72 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_addb340af95844378931ce8ad2fd59de` (source: events).
Brief: `.collab/tree-kill/handoffs/07-claude-diff-review-3.md` (sha256 232904217c24). Reviewed: 8b9ba47, base 8b9ba477779d0a9bc112ac237554acee802b3c72, tree sha256 c9c245a306e3, 0 changed files.
Bridge outcome: usable reply. Wall time: 718.9 s. Tokens: in 160405 (cached 1693596), out 43798, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A tree process that appears after the first table read and whose start time the handle denies is neither terminated nor reported, so the kill can still be confirmed while it runs. Findings: 0 blocker, 1 major, 3 minor, 1 note (F09-1..F09-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/09-mcode-delta-review-3-minimax.reply.json`.
Raw event stream: `handoffs/09-mcode-delta-review-3-minimax.events.jsonl`.
Verbatim reply follows.

---

## Prior findings

| id | status |
|---|---|
| F05-1 | closed for an ordinary root (bounded.rs:312-316 counts it alive); open for a root whose table row has no start time, since `at` must be `Some` |
| F05-2 | closed: `launch` reaches `on_running` (subprocess.rs:779) and the registration failure stops by it; 100 ms residual, finding #5 |
| F05-3 | closed (bounded.rs:142, `MIN_UTC`) |
| F05-4 | closed (bounded.rs:463, exact start) |
| F06-1 | closed (bounded.rs:449-451) |
| F06-2 | known limit |
| F06-3 | half closed: every round collects, but only rows whose **table** start is missing; findings #1 and #2 |
| F06-4 | closed for the root; finding #3 |
| F06-5 | closed (subprocess.rs:1305) |

## Findings

1. **major - a later-round row is neither killed nor reported** (bounded.rs:301, 317; subprocess.rs:1253, 1294). `unknown` comes only from `unreadable_below`, which needs `p.created.is_none()`; `terminate` and `out.terminated` sit inside the `same` filter. A helper that turns up in round 1 or later, whose start the table gives but `process_start_iso` denies (proc.rs:1503), is taken, never terminated, never in `unknown`, never in `descendants` (first table only). The sweep can set `finished` and the kill can say confirmed while it runs. The same holds for a pid in `kill_spared_pids`. Test (b) in recovery_wave3a.rs covers only the first table.
2. **minor - `ScanChildren::stop` throws `sweep.unknown` away** (bounded.rs:420). `StopReport` has no field for it, so `finished: true` can be returned with an unverifiable row alive; `within_stopping` logs survivors only.
3. **minor - `stop_seen_tree` on Linux keeps walking a pid it no longer owns** (bounded.rs:461-470, 137). The exact-start check runs once; the root then has `reaped_at: None`, so the holder logic never applies to it. If the seen process is not the caller's child (kill_record_durable `Reapers`, wave9_consilium) and its pid is recycled inside the five rounds, the new holder's children are terminated.
4. **minor - `stop_held_tree` reports nothing** (bounded.rs:444). Where the table cannot be read, the root is stopped and everything below it is left, silently, in the panel, the probe and the registration failure, whose record says the engine was stopped.
5. **note - F05-2 residual** (bounded.rs:137, 485). With an unknown root start the floor is `spawned_at - 100 ms` on Windows, so a stale-ppid orphan of the pid's previous owner started in that window is still terminated.

## Look hardest at

- **Foreign process terminated:** only #3 and #5; the production paths hold the pid.
- **Hang or "not confirmed" for an ordinary tree:** a Linux zombie lands in `unknown` and is cleared only because `pid_identity` reads a zombie as gone (proc.rs:1700); no test covers that. A real unreadable row makes the kill refuse, by design. `ScanChildren::stop` says `finished` either way (#2).
- **Zombies in the "root still runs" test:** a zombie root has `created: None`, so it is not counted alive, which is right; the test drives synthetic rows only.

## Not read

`bounded.rs` outside the sweep and stop functions, `within_stopping`, the panel scheduler, `work_isolate.rs` past the R10 script, the kill-record test bodies. Nothing was executed.

## Requested checks

- **RC1** (finding #1) - repo root, workspace-write, 20 min: add a `run_tables` sweep whose round 2 adds a row with a readable `created` under a taken pid while `same` returns false for it; `cargo test -p c3 --lib bounded::`. Settled when the pid is in `unknown` or terminated, and `finished` is false.
- **RC2** (findings #1, #2) - repo root, workspace-write, 20 min: `cargo test -p c3 --test recovery_wave3a` on Linux with a helper forked after `table_before_kill()` and `CODEX_CONSULT_TEST_START_UNREADABLE` on it. Settled when the kill is not confirmed.
- **RC3** (finding #3) - repo root, read-only, 1 min: `grep -rn "kill_tree_of(" crates --include=*.rs`. Settled when every caller that does not hold a `Child` is listed.
- **RC4** (finding #4) - repo root, read-only, 1 min: `grep -rn "stop_held_tree\|kill_tree_by_pid" crates --include=*.rs`. Settled when each caller's use of the return value is shown.

---

### Findings

- **F09-1** [major] `crates/c3/src/bounded.rs:301`, `crates/c3/src/bounded.rs:317`, `crates/c3/src/engines/subprocess.rs:1253`, `crates/c3/src/engines/subprocess.rs:1294` - A process of the tree that turns up after the first table read, whose start time the table gives but process_start_iso does not (Windows OpenProcess access denied, or a pid in kill_spared_pids), is taken by the sweep, never terminated, never put in unknown, never in stopped.terminated and never in descendants; the sweep can report finished and kill_tree_checked can return confirmed: true while it runs. Trigger: A helper forked in sweep round 1 or later whose OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION) is denied (same_user elevation, runas), or the test hook CODEX_CONSULT_TEST_START_UNREADABLE on a pid that appears after table_before_kill(). Evidence: read-code: new comes from tree_to_reap (readable created only); unknown is filled only from unreadable_below; terminate and out.terminated are inside the filter same(k.pid, k.created), so a taken pid whose same() fails is recorded nowhere.; read-code: below = p.created.is_none() || !parents.contains(&parent): a row with a readable table start under a tree pid is never reported.; read-code: process_start_iso returns Some("") on ERROR_ACCESS_DENIED, so process_started is None and still_same is false while the process runs; the NtQuery table still gives its creation time.; read-code: Only stopped.unknown is added to descendants; survivors are polled from descendants (first table) and stopped.terminated, so a later-round taken pid is invisible.; read-code: The unverified-descendant test hooks a pid that is already in the first table; no test covers a later round. Verify: RC1 and RC2. Remedy: In sweep_rounds, a taken pid for which same() fails while the table still lists it with that created must go to out.unknown (or be re-read by pid), and finished must stay false while such a pid is listed; include spared pids the same way.
- **F09-2** [minor] `crates/c3/src/bounded.rs:420`, `crates/c3/src/bounded.rs:301` - ScanChildren::stop discards sweep.unknown, so StopReport can say finished: true, survivors: [] while a row that may belong to the tree and cannot be verified is alive; the deadline caller only logs survivors. Trigger: A descendant whose start time cannot be read (Linux unreadable /proc/<pid>/stat, Windows Toolhelp fallback) below a taken pid during a deadline stop. Evidence: read-code: sweep_rounds returns Sweep { unknown, .. } but stop() builds StopReport { survivors, table_read, finished } and never reads sweep.unknown.; read-code: StopReport has no field for unverifiable rows; finished is documented as 'a sweep round after the kills found no live descendant'.; read-code: within_stopping uses only report.survivors. Verify: Add a StopReport.unknown field and a unit test in bounded.rs that drives a sweep with an unreadable row and asserts the report names it. Remedy: Carry sweep.unknown into StopReport and let within_stopping print it next to the survivors.
- **F09-3** [minor] `crates/c3/src/bounded.rs:461`, `crates/c3/src/bounded.rs:466`, `crates/c3/src/bounded.rs:137` - On Linux stop_seen_tree checks the exact start time once; afterwards the root keeps reaped_at: None, so tree_to_reap keeps taking every row that names the pid and started at or after the seen start. If the seen process dies and its pid is recycled during the sweep rounds, the new holder's children are terminated. Trigger: A caller that does not hold the process (kill_record_durable Reapers, wave9_consilium) whose process exits right after the first table read and whose pid is given out again within the five rounds (about 250 ms). Evidence: read-code: The exact-match test is done against `first` only; on Linux terminate_started returns None by type, so the sweep always runs.; read-code: holder and next_start are computed only when r.reaped_at.is_some(); the root built by stop_descendants always has reaped_at: None.; read-code: On Unix HeldProcess is an empty enum and terminate_started always returns None, so nothing keeps the pid. Verify: RC3, then a pid-reuse stress on Linux: spawn and reap processes until a recorded pid is recycled between the first read and the last round, and observe whether a foreign child is terminated. Remedy: Give the root the same left_at/holder treatment as taken processes (stop walking once a row with another start time holds the pid), or make stop_seen_tree re-check the pid's start in every round.
- **F09-4** [minor] `crates/c3/src/bounded.rs:444`, `crates/c3/src/engines/subprocess.rs:1389`, `crates/c3/src/panel/run.rs:2604`, `crates/c3/src/consult/orchestrate/mod.rs:4738` - stop_held_tree returns nothing, so where the process table cannot be read in any round the root is stopped and everything below it is left running with no signal, in the panel member kill, the claude_auth probe and the registration-failure path, whose record says the engine process was stopped. Trigger: A restricted host (or the CODEX_CONSULT_TEST_KILL_DENIED hook) during a registration failure or a panel guard kill. Evidence: read-code: The function returns (); stop_descendants' Stopped (unknown, finished, foreign_root) is dropped.; read-code: The callback calls kill_tree_by_pid(child_pid, launch) and then writes the record that says the engine was stopped; nothing reports an unconfirmed stop.; read-code: kill_tree ignores the outcome and only calls child.kill()/wait(). Verify: RC4. Remedy: Return the Stopped from stop_held_tree and let the registration path record 'not confirmed' instead of 'stopped' when the table could not be read.
- **F09-5** [note] `crates/c3/src/bounded.rs:137`, `crates/c3/src/bounded.rs:485` - When the held root's start time is unknown (row absent or without a start time), the floor for its children is spawned_at minus SPAWN_SLACK_MS, 100 ms on Windows, so an orphan of the pid's previous owner that still names the pid and started in that window is terminated. Trigger: Registration failure or panel kill on Windows where the child has already exited (row gone) and the pid's previous owner left an orphan less than 100 ms before the spawn. Evidence: read-code: start = r.start.unwrap_or(r.spawned_at - SPAWN_SLACK_MS); the pid is held, so next_start is never applied to the root.; read-code: listed_start returns Ok(None) for an absent row and for a row without a start time, both of which lead to the floor path. Verify: Unit test tree_to_reap with a root whose start is None, spawned_at = now, and a row whose ppid is that pid and whose created is 50 ms before spawned_at; assert it is not returned on Windows. Remedy: For a root without a start time, use spawned_at itself as the floor on Windows (the caller holds the pid), or require the child rows to be descendants of the pre-spawn instant with no slack.

### Prior findings

_(none)_

## Verdict: HOLD

A tree process that appears after the first table read and whose start time the handle denies is neither terminated nor reported, so the kill can still be confirmed while it runs.

### Blockers

_(none)_

### Unproven scenarios

- Nothing was executed: no test, clippy or live kill was run; every claim rests on reading the patch and the current files.
- Whether NtQuerySystemInformation keeps listing a terminated Windows process whose handle is open, which decides what the root-alive check and the listed/left_at logic see.
- Whether a real Windows tree has rows with created: None under a tree pid, which would make an ordinary kill 'not confirmed'.
- Linux pid recycling inside the five sweep rounds (finding #3) was not observed.
- work_isolate.rs was read only up to the R10 script and its placeholder; the assertions of that test were not read.

### First-run checklist (observable)

_(none)_
