# Handoff 31 - Meta Muse (muse): votes-off-muse

Date: 2026-12-18 21:57 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 88cdcd9d-e112-4f12-8bfd-5629d1ef0c16.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f771949008cc4062abc46ee3b8f7e947.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28aee-e87d-70f1-a6a2-16d53801f4b0` (source: events).
Brief: `.collab/release-0.2.24/handoffs/29-claude-votes-off.md` (sha256 a69e642ee2c8). Reviewed: 8ac18da, base 8ac18dabc1b7756f2d5a9658fbb2bb80c34dcab1, tree sha256 641501b152a2, 0 changed files.
WARNING: working tree changed during the review (fingerprint before/after differ).
Bridge outcome: usable reply. Wall time: 150 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena-votes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them; the working tree changed during the run (3 files: crates/c3-cli/tests/arena_votes.rs, crates/c3/src/cli/arena.rs, crates/c3/src/cli/telemetry.rs) - muse ran write-disabled, the change is not the reviewer's.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Pre-existing vote state is orphaned when the switch is off: it is hidden, kept on disk, and its hub side cannot be deleted. Findings: 0 blocker, 1 major, 0 minor, 0 note (F31-1, tracked in `findings.json`). Structured reply: `handoffs/31-muse-votes-off-muse.reply.json`.
Raw event stream: `handoffs/31-muse-votes-off-muse.events.jsonl`.
Verbatim reply follows.

---

## 1. Is there a path that creates vote files, sends votes, or makes a key with the switch off?

No path found. `switched_on()` is `cfg!(test)`, so the released binary takes every off-branch: `plan_in`, `plan_call`, `after_decision`, `after_arena`, `sender_due`, `send_due`/`send_due_in`/`send_due_with`, `forget_in`, `forget_alone`, `to_forget`, `forget_pending`, `print_sent`, `confirm_github`, `link_and_wait`, `forget_github`, `unlink_in`, `status_line`, `status_lines` all return early, and the notice, `forget-me`, `--local`, and `--status` branches do the same. Callers (`arena.rs` → `after_arena`, findings tool → `after_decision`, `spool.rs:flush_now` → `send_due`, `complaint.rs:votes_part` → `forget_in` returning `Nothing` with no line) are therefore neutralised, and no code outside `votes/` observed here creates `arena.key`/`arena-votes.json`/locks/`arena-plan-owed`/`arena-forget-owed` itself.

The gap is legacy state: with the switch off `to_forget`/`forget_pending` return `false`, `status_lines` returns the fixed “not switched on” line, and `forget_github`/`unlink_in` only print it — see finding #1.

## 2. Does any user-visible text still promise/imply a vote is, was, or will be sent or deleted?

No new misleading text found in the hunks read. README, CHANGELOG, skill reference, `--sent`/`--confirm-github`/`--forget-github`, `--status`, notice, `forget-me`/`--local` all say “not switched on; nothing is recorded or sent” or the 0.2.23 wording. The votes-on wording at `cli/telemetry.rs:226` and the complaint votes branch are unreachable in the release binary. The remaining docs concern is prior F30-3 (`.collab/votes-determinism/` is not in the repo).

## 3. Does the switch change anything else of 0.2.23/0.2.24 behaviour?

Only the intended removals: `c3 arena` loses its votes line (`after_arena` → `None`), `--status` loses the key/votes lines, the notice stays at marker `1` without the votes paragraph, and forget proceeds through `votes_part` as a no-op. Local arena table, events, complaints, and the forget flow otherwise read as 0.2.23. The `#[ignore]`d older vote tests plus the new `votes_are_switched_off` real-binary test match the intent; the off-branch unit coverage gap is prior F30-2.

## Requested checks

- RC1 (finding #1, legacy key+records): in a scratch `TELEMETRY_HOME` with an `arena.key` and `arena-votes.json` present, run `c3 telemetry --status`, `c3 arena --sent`, `c3 arena --forget-github`, `c3 forget-me --local --yes`, then list `arena*` files. Workspace-write. Observation settling it: status hides them, files remain, hub deletion is refused. Budget: one scratch dir, minutes.

---

### Findings

- **F31-1** [major] `crates/c3/src/telemetry/votes/mod.rs:1368`, `crates/c3/src/telemetry/votes/mod.rs:1386`, `crates/c3/src/telemetry/votes/mod.rs:1526`, `crates/c3/src/telemetry/votes/mod.rs:1770` - With the switch off, vote state left by a pre-release build is orphaned: it is hidden from --status, kept on disk by --local forget, and its hub side (votes/GitHub confirmation) cannot be deleted. Trigger: Telemetry home already holds arena.key/arena-votes.json (or a hub-side vote/confirmation) from a pre-0.2.24 build; run c3 telemetry --status, c3 arena --sent/--forget-github, c3 forget-me --local --yes in the released binary. Evidence: read-code: to_forget, forget_pending, status_lines, print_sent, confirm_github, forget_github, unlink_in each return early when switched_on() is false (fixed 'not switched on' line or empty/Nothing).; read-code: forget_in returns Nothing when off, whose line() is (None,false), so a forget records/prints nothing for votes and proceeds.; read-code: New test only asserts the fresh-home case (no arena files created); it never seeds legacy arena files nor asserts their removal/reporting. Verify: Seed a scratch telemetry home with legacy arena.key/arena-votes.json, run the RC1 command set, and check status output, remaining arena* files, and hub deletion behaviour. Remedy: Either explicitly report legacy arena files in --status and remove them on --local forget (without touching the hub), or keep a narrow hub-delete path (forget_github/forget-me) available when legacy state exists even while planning/sending stay off. Supersedes: F30-1.

### Prior findings

- F30-1 - still-open - Superseded by finding #1 with narrowed off-branch evidence; legacy files hidden, kept, and hub state undeletable.
- F30-2 - still-open - cfg!(test) still forces unit tests onto votes-on branches; new coverage is integration-only and does not assert --help hiding or the off-branch question text.
- F30-3 - still-open - 0.2.24 entry still cites .collab/votes-determinism/, which is not in the repo; reader cannot follow the council reasoning.

## Verdict: HOLD

Pre-existing vote state is orphaned when the switch is off: it is hidden, kept on disk, and its hub side cannot be deleted.

### Blockers

_(none)_

### Unproven scenarios

- .collab/arena/stage2-contract.md 'not in force' wording (path excluded from the handed patch).
- Exhaustive proof that no non-votes code writes arena* files or posts to arena endpoints; only targeted greps/reads done.
- MCP tools, hooks, c3 work, and detached-sender paths beyond flush_now/send_due.
- Behaviour on a machine that already holds legacy arena state (needs a runnable check, RC1).

### First-run checklist (observable)

_(none)_
