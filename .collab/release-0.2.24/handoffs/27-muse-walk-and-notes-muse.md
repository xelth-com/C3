# Handoff 27 - Meta Muse (muse): walk-and-notes-muse

Date: 2026-12-18 19:33 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: ad63c15a-f1b6-416f-95f4-b1415435fd69.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-9d6c1849934d4184bcb54cdc366e1490.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28a6a-763f-7811-ba61-944de1f17a1b` (source: events).
Brief: `.collab/release-0.2.24/handoffs/24-claude-walk-and-notes.md` (sha256 1611f9921b44). Reviewed: 25f97cf, base 25f97cf3b97ce4f78ba222047f57dcbe6d9cc8c2, tree sha256 e769f125b3e1, 0 changed files.
Bridge outcome: usable reply. Wall time: 202.5 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena-votes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No permanent block, no unsalted/rotated-salt path, and no false product sentence found; the one gap is header wording. Findings: 0 blocker, 0 major, 0 minor, 1 note (F27-1, tracked in `findings.json`). Structured reply: `handoffs/27-muse-walk-and-notes-muse.reply.json`.
Raw event stream: `handoffs/27-muse-walk-and-notes-muse.events.jsonl`.
Verbatim reply follows.

---

## 1. Stuck request or contradictory lines?

No. `forget_in_at` now removes `arena-forget-owed` only on `Nothing`, `Deleted`, or `KeyLost`; after `NotDeleted`, `Unfinished`, or recorded `NotBegun` both the file and (except lock/contention cases) the `forget` mark in the records stay, so plans, picks, and the sender all keep holding votes back via `deletion_blocks`, the re-check under the records lock, and the pick/send re-checks. Every such state names `c3 forget-me` as the repeat step, and the next run retries the hub request, which is idempotent. Persistent causes (wrong hub, voter mismatch, unusable key) keep blocking by design, and the documented way out — removing the key by hand so the next run ends as `KeyLost` — still clears the file. Local-only failures after hub confirmation (`Unfinished`) also retry and settle on the next run.

Lines stay consistent: `status_line` prefers the `forget`-mark wording when both signals are present, and `print_sent` / `telemetry --status` show the owed-file line plus the mark line, both saying nothing is planned or sent until `forget-me` is repeated. I saw no path where the kept request hides a vote as sent/due.

## 2. Unsalted save or salt rotation under live ids?

No path found. `state::load` now fills an empty salt on every returned state, and `emptied` mints a fresh salt while clearing live cases, so saving either result is salted. Product saves go through those two constructors; `peek` does not salt but is read-only in product paths. Salt rotation happens only together with emptying cases, so no live case keeps an old id under a new salt.

## 3. Unchecked invariant or untrue sentence?

One wording gap only: the module header says invariants are checked after every step, but invariant 6 (merged-copy convergence) is an end-of-walk check and is skipped after damage or an unsettled deletion. Invariants 1–5 are per-step. The changed user-facing sentences I checked — request stays until hub confirmation even over put-back records, in-flight request ends, same id while the records live, and owed plans named before records — match the code and the new tests.

Verdict: ACCEPT.

Not fully read: stage2 contract text, full `walk_tests.rs` step bodies, `held_back`/`not_ours` edge prose; `grep`/command checks were unavailable in this read-only session.

## Requested checks

RC1: Run `C3_WALK_SEEDS=200 C3_WALK_STEPS=40 cargo test -p c3 walk_tests` in workspace root (read-only permission except test temp dirs); settles whether the 30-walk suite result generalises. Budget: ~5 min.

---

### Findings

- **F27-1** [note] `crates/c3/src/telemetry/votes/walk_tests.rs` - Walk-test module header overstates checking cadence: it says invariants are checked after every step, but invariant 6 (end-state convergence) is only checked once at the end, and skipped when state is damaged or a deletion is open. Trigger: Reading the header as a literal claim about invariant 6. Evidence: read-code: Header says after every step the invariants are checked; converge() is a separate end-of-walk method with an early return when damaged or open, and invariants 2-5 are enforced inside post/take/step while 6 is only in converge. Verify: Re-read the header against run()/converge() control flow. Remedy: Reword header to say invariants 1-5 are checked after every step and invariant 6 is checked once at the end when no damage or open deletion remains.

### Prior findings

_(none)_

## Verdict: ACCEPT

No permanent block, no unsalted/rotated-salt path, and no false product sentence found; the one gap is header wording.

### Blockers

_(none)_

### Unproven scenarios

- Hub-refusal paths (400/401/403/413), `Waits` kinds, and link cuts are explicitly left out of the walk and remain unexercised by it.
- Behaviour when the owed-file removal after a confirmed deletion persistently fails was not executed; code ignores the remove error.

### First-run checklist (observable)

_(none)_
