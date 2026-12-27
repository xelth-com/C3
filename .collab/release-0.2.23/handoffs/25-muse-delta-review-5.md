# Handoff 25 - Meta Muse (muse): delta-review-5

Date: 2026-12-17 05:06 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 932fd0be-1457-4615-8360-7a46ee746f51.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-7f65ff60b93c4908beb382be9573e9b7.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2822b-2b0e-7840-b455-d038d5264775` (source: events).
Brief: `.collab/release-0.2.23/handoffs/23-claude-delta-review-5.md` (sha256 04f935acf440). Reviewed: a700078, base a7000786dd1afa4dafa4cc6a7a3d7d1975dbd95a, tree sha256 f9d22771d1f0, 0 changed files.
Bridge outcome: usable reply. Wall time: 180.4 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\release-0.2.23\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Prior blockers F24-1 (Linux TOCTOU kill) and F24-2 (Unix group kill when table unread) remain, making two CHANGELOG sentences untrue. Findings: none. Structured reply: `handoffs/25-muse-delta-review-5.reply.json`.
Raw event stream: `handoffs/25-muse-delta-review-5.events.jsonl`.
Verbatim reply follows.

---

## 1. Are the claimed fixes true? Any wrong kill or false confirmed?

Yes, the three code changes are present as described: `TIES_IN_DOUBT` excludes same-start children on Windows only and `born_with` reports them (`bounded.rs:120,185-199,253-258,496-502`); `identity_at` treats only no-process or other-start as gone and sweep re-asks Unknown (`bounded.rs:111-118,554-569`); `left_of` re-asks every entry by its own start and dedups the report (`subprocess.rs:485-528`).

No new wrong-kill path is introduced, but two old ones remain: on Linux `terminate_started` still does read-then-`kill -9` by pid with no hold (`proc.rs:1695-1703`), so pid reuse between read and kill can hit a foreign process; and deadline `stop` still signals the child's process group before testing the first table read (`bounded.rs:614-629`), so an unreadable table still stops same-group descendants. Both are the listed F24-1/F24-2.

## 2. Hang or needless not-confirmed?

No hang: the sweep is bounded by `SWEEP_ROUNDS` (5) and the final wait by `REAP_WAIT` (5s) (`bounded.rs:36,41,664-668`). Not-confirmed cases (unreadable start, `born_with` ties, orphans) are fail-closed by design and reported in `StopReport::lines`.

## 3. Is any CHANGELOG Fixed sentence untrue?

Yes, two: “checked once more through the handle that ends it” is untrue on Linux where there is no handle (F24-1); “where the process table cannot be read, only the run's own process is stopped” is untrue on Unix where the group is still signalled (F24-2). The tick, retry, tie, and five-look sentences match the code.

Verdict: HOLD for F24-1/F24-2.

## Requested checks
RC1: On Linux, run a registered child that forks a same-group grandchild with forced `enumerate_processes_checked` failure; observe whether the grandchild dies (settles F24-2). Needs workspace-write, budget 30 min.
RC2: On Linux, trace `terminate_started` pid reuse window between `process_started` read and `kill -9` (settles F24-1). Needs read-only plus strace, budget 30 min.

---

### Findings

_(none)_

### Prior findings

- F24-1 - still-open - Linux terminate_started still re-reads then kills by pid with no hold; CHANGELOG 'through the handle' remains untrue on Linux.
- F24-2 - still-open - ScanChildren::stop still kill_group + child.kill before checking first table read; Unix group kill reaches descendants when table unread, contradicting 'only the run's own process'.

## Verdict: HOLD

Prior blockers F24-1 (Linux TOCTOU kill) and F24-2 (Unix group kill when table unread) remain, making two CHANGELOG sentences untrue.

### Blockers

_(none)_

### Unproven scenarios

_(none)_

### First-run checklist (observable)

_(none)_
