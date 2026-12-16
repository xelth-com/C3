# Handoff 05 - Meta Muse (muse): diff-review-meta

Date: 2026-12-16 00:56 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: ca3b894a-f547-4765-a189-652c0115cea8.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-87fc35885f9e4756bfc2a12855d991ce.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27c1f-1df2-79a2-ba93-5dbe9076e3dd` (source: events).
Brief: `.collab/own-changes/handoffs/01-claude-diff-review.md` (sha256 2e61b5b1a160). Reviewed: e1e1821, base e1e1821090d32b0238b7343e7d5ebee79a75f89c, tree sha256 36f33fab2ce5, 0 changed files.
Bridge outcome: usable reply. Wall time: 274.3 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\own-changes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Three major availability/correctness gaps (crash-divergence deadlock, confirm-to-apply TOCTOU, marker poisoning) need fixes before acceptance; the core ledger-decides design is otherwise sound. Findings: 0 blocker, 3 major, 1 minor, 2 note (F05-1..F05-6, tracked in `findings.json`). Structured reply: `handoffs/05-muse-diff-review-meta.reply.json`.
Raw event stream: `handoffs/05-muse-diff-review-meta.events.jsonl`.
Verbatim reply follows.

---

## Q1 — A way around an invariant

No full bypass of the ledger-decides rule was found: wrong codes change nothing (`own_changes.rs:331-336`), concurrent same-code confirms serialize and the loser is refused by the `changed_meanwhile` guard (`:405-415`), and an edited `run.json` alone is refused (`:325-330`, `isolate.rs:5154`). The real hole is a TOCTOU gap (finding #2): confirm snapshots and checks run without the repository lock (`:505-531`), and apply decides on the stored lists (`isolate.rs:5152-5157`). An edit landing after the after-snapshot, to a file the worker never touched, is invisible to the per-file preflight (`isolate.rs:5390-5421`) and the old code stays valid. Invariant 2/5 break in that window.

## Q2 — Crash in confirm / settle

No-check confirm is retry-safe (idempotent re-record). Check-settle success is retry-safe. But a crash between the ledger write and the `run.json` mirror in the hits branch (`:443-461`) bricks confirmation forever: the ledger list is longer, every retry refuses with “differs,” and nothing re-syncs the mirror (finding #1). Discardability after that divergence is unverified — see RC1.

## Q3 — A failed check ending as done

Not found for genuinely failed checks: `never_confirmable` refuses `check_failed` without the stopped-by-tamper flag (`:92-98`), and the flag requires the last check to have passed (`mod.rs:6080`). Only `done` or stopped-while-passing rows can be flipped to `done` (`:480-490`), which matches the design. Residual risk is the narrow `changed_meanwhile` omission (finding #5).

## Q4 — Does the refusal say exactly what the code confirms

Mostly yes: every path is listed, worker-overlapped files are marked, the full command plus code is printed, and the `.git/config` warning is present (`:156-174`). Two gaps: on a ledger/run.json divergence only the ledger list is shown, never `run.json`’s (finding #4), so “differs” can’t be adjudicated; and the refusal can’t show file contents, so same-path different-content cases rest on the operator re-reading the files.

## Q5 — Test cases that matter and are missing

No test covers: the ledger/run.json crash divergence and its irrecoverability; the mid-confirm TOCTOU edit to a worker-untouched file; a transient snapshot error during confirm’s check permanently poisoning the union (finding #3); the “differs” display gap; concurrent double-confirm with a check (guard behavior); or stale `check_cmd`/`verified_files` mid-check (finding #5). Unit tests pin the code, the union, and the never-confirmable set well; the missing coverage is all in crash and concurrency windows.

## Requested checks

- RC1 (read-only): read `discard_run`’s head in `crates/c3/src/work/isolate.rs` and state whether discard requires `mirror_agrees`; settles whether finding #1’s run is at least discardable. Budget: 15 min.
- RC2 (workspace-write): kill a confirm between its ledger write and mirror write, retry with the new code, and observe whether “differs” is permanent (finding #1). Budget: 30 min.
- RC3 (workspace-write): write a new worker-untouched file mid-confirm-check and observe whether apply succeeds on the old code (finding #2). Budget: 30 min.

---

### Findings

- **F05-1** [major] `crates/c3/src/work/isolate/own_changes.rs:443`, `crates/c3/src/work/isolate/own_changes.rs:325` - A crash between the ledger write and the run.json mirror in the confirm check-settle path (and the same two-write shape in update_trusted_run_verification callers) permanently bricks confirmation: the ledger list grows, run.json keeps the old list, and every later confirm refuses with 'differs' with no code path that re-syncs the mirror. Trigger: Kill the process between the ledger write and the run.json write in settle's hits branch, then retry --apply --own-changes with any code. Evidence: read-code: settle merges ran.hits into row.tampered_paths via edit_row, then mirrors into run.json; a crash between them leaves the lists diverged.; read-code: confirm entry refuses whenever mirror_agrees is false, before any repair; nothing else re-mirrors the grown list. Verify: Kill between the two writes (or hand-edit run.json one path short of the ledger), then confirm the retry always refuses with 'differs' and no retry path repairs it. Remedy: Make the ledger-plus-mirror update atomic (single failure point), or let confirm entry re-mirror a ledger-newer list into run.json (display sync, no confirmation recorded) before the code check so a retry can proceed.
- **F05-2** [major] `crates/c3/src/work/isolate.rs:5152`, `crates/c3/src/work/isolate/own_changes.rs:370` - A live-checkout edit landing after confirm's after-snapshot (including the unlock gap between settle and the apply preflight) is never added to tampered_paths, yet the already-recorded code stays valid; the apply preflight only conflicts on files the worker changed, so an edit to a worker-untouched file slips through unconfirmed. Trigger: Two commands at once, or a timed edit: while --apply --own-changes runs its check, write a new worker-untouched file in the live checkout. Evidence: read-code: confirm runs the check and both snapshots without the repository lock, then releases the lock again before the apply section, which decides purely on stored lists.; read-code: apply blocks on tamper_blocks/mirror_agrees over stored lists, with no fresh live snapshot before deciding.; read-code: preflight compares live-vs-start only for each worker-changed path, so unverified-file edits are invisible there. Verify: Add the new path mid-confirm and show the apply still succeeds with the old code and the path never joins tampered_paths. Remedy: Take one final live snapshot under the apply lock after confirm and merge it into the list before the tamper_blocks decision, killing the stale code when it grows.
- **F05-3** [major] `crates/c3/src/work/isolate/own_changes.rs:370` - A transient snapshot failure (or unattributed/incomplete marker) during confirm's own check is merged into the permanent union list, which never shrinks, so one flaky snapshot during confirmation permanently makes the run never-confirmable. Trigger: A snapshot error (or unattributed change) occurring only while confirm's check runs, on a run whose original list was clean. Evidence: read-code: run_check_once maps an after-snapshot error to a '<snapshot-error:...>' hit.; read-code: settle unconditionally merges hits into the persistent union list.; read-code: any such marker makes never_confirmable return Some forever. Verify: Force the after-snapshot to fail once during confirm, then show the ledger keeps the marker and all later codes refuse as never-confirmable. Remedy: Do not persist confirm-time snapshot-error markers into the union, or allow a later clean snapshot pair to clear markers that confirm-time observation introduced.
- **F05-4** [minor] `crates/c3/src/work/isolate/own_changes.rs:125` - The 'differs' refusal prints only the ledger list, never run.json's list, so the operator cannot see what differs and cannot decide which side is right. Trigger: Hand-edit run.json tampered_paths to differ by one path, then run --apply and read the refusal. Evidence: read-code: tampered_refusal prefers row.tampered_paths whenever non-empty and the differs message adds no rec list. Verify: Produce a diverged pair and check the refusal text contains both lists. Remedy: When the lists differ, print both the ledger list and the run.json list side by side in the refusal.
- **F05-5** [note] `crates/c3/src/work/isolate/own_changes.rs:405` - settle's changed-meanwhile guard omits check_cmd, scope and verified_files, so a ledger edit to those between admission and settle is silently accepted with a stale check result. Trigger: A concurrent ledger mutation to check_cmd or verified_files landing while confirm's check runs. Evidence: read-code: changed_meanwhile compares generation, paths, outcome, check state, own_changes and worktree_path only. Verify: Mutate check_cmd mid-check and show settle still records success against the new command. Remedy: Compare check_cmd, scope and verified_files too before accepting the check result.
- **F05-6** [note] `crates/c3/src/work/isolate/own_changes.rs:36` - The 12-hex (48-bit) code is short enough to brute-force for a chosen list, and it binds run id plus generation plus paths but not task or collab identity, so an identical trio elsewhere shares the code. Trigger: Same run id, generation and path list under a different task or collab dir; or offline brute force of 2^48. Evidence: read-code: code_for hashes a fixed prefix plus run id, generation and sorted paths, truncated to 12 hex chars. Verify: Compute code_for for two tasks with identical ids/generations/lists and show equality. Remedy: Bind task and collab identity into the hash and print a longer code.

### Prior findings

_(none)_

## Verdict: HOLD

Three major availability/correctness gaps (crash-divergence deadlock, confirm-to-apply TOCTOU, marker poisoning) need fixes before acceptance; the core ledger-decides design is otherwise sound.

### Blockers

_(none)_

### Unproven scenarios

- Whether discard_run succeeds once ledger and run.json have diverged (finding #1 says confirmation is bricked; discardability was not verified because discard_run's entry checks were only partly read).
- Whether an outcome of done paired with check_passed Some(false) is reachable in the ledger, which would let confirm retry a genuinely failed check (Q3 caveat; the flag logic looks sound but the state combination was not proven unreachable).
- Whether the quota alarm path (as distinct from resume/kick claim paths) refuses a confirmed run; only the resume/kick refusal was read in code and tests.

### First-run checklist (observable)

_(none)_
