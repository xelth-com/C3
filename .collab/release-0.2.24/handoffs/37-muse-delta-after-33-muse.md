# Handoff 37 - Meta Muse (muse): delta-after-33-muse

Date: 2026-12-18 23:31 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: b8cb9697-66de-4024-9d82-14a08d5cd51a.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-e383235d350e445c88f57ed4ec731604.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28b44-9391-7f91-84f9-041e8e2a969c` (source: events).
Brief: `.collab/release-0.2.24/handoffs/36-claude-delta-after-33-second.md` (sha256 8bb791164db7). Reviewed: 1c65583, base 1c655832a369931d6dd851b5e9c0e2eb248f5c5c, tree sha256 8de1f115b0cd, 0 changed files.
Bridge outcome: usable reply. Wall time: 156.4 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena-votes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All five F33 answers close the reported defect on the cited evidence with no new blocker or major introduced. Findings: 0 blocker, 0 major, 1 minor, 1 note (F37-1..F37-2, tracked in `findings.json`). Structured reply: `handoffs/37-muse-delta-after-33-muse.reply.json`.
Raw event stream: `handoffs/37-muse-delta-after-33-muse.events.jsonl`.
Verbatim reply follows.

---

# Delta review after handoff 33 (second)

**Verdict: ACCEPT** — each fix matches its rule and its red-before test.

## 1. Is each of the five closed?

Yes. F33-1: `cut_allowed = timed_out || exit_code != Some(0)` in `work/mod.rs` plus `terminal_outcome(.., cut_allowed)` means the exact cut Vibe stream with exit 0 is `died`, and Vibe needs a non-blank `answer()`, not any record. No healthy finished worker turns `died`: the other engines still need their own end record, which a damaged line cannot fake, and log lines stay `Foreign`, not `Damaged`. F33-2: votes-off uses `marker.exists()`, so an unreadable marker shows the notice rather than suppressing it. F33-3: the early `is_public_ref` refusal runs only when votes are on; otherwise the reference reaches the question and the trimming forget. F33-4: texts now say reviewer and worker turns and exempt `--version` probes. F33-5: `live_line` strips like `stream_line`, and both summaries read through `stream_line`.

For F33-1 specifically: no exit-0 worker of any engine ends `done` without engine evidence now — Vibe needs the committed answer, the rest need their end record — and the strict exit-0 read does not fail a healthy stream, since healthy streams carry no damaged line.

## 2. Does the answer rule fail a real finished Vibe worker? Does sharing change the reviewer?

No. `vibe_ok`, `vibe_tools`, and the whole `vibe_trailing_effect` turn all end `done`; only the 4-line prefix (narration plus open/completed read, no text after) is `died`, which is the intended F35-1 distinction. Sharing `VibeEvents::answer` changes nothing observable for reviewers: `vibe_turn_verdict` previously inlined the identical `effects > 0 ? final_text : text` branch.

## 3. Anything else a 0.2.23 user would meet?

Only intended deltas: the notice may show twice when its marker cannot be written, `forget-me` asks before refusing a bad reference, Vibe workers need an answer where any record sufficed, and prefixed records now count. Nothing else in `cli/telemetry.rs`, `telemetry/complaint.rs`, or `telemetry/mod.rs` outside votes differs.

## Requested checks

- RC1 (finding #1): run `cargo test -p c3 --lib work::engines::tests` in repo root (read-only), and feed `terminal_outcome(Codex, "\u{feff}{\"type\":\"turn.completed\"}", false)`; prefixed success should read `Success` if the gap is closed.

---

### Findings

- **F37-1** [minor] `crates/c3/src/work/engines.rs:1119` - Codex terminal read still uses raw trim() plus starts_with('{'), so a BOM- or colour-prefixed turn.completed is skipped while the F33-5 readers strip it. Trigger: A Codex stream whose turn.completed record carries a leading BOM or ANSI CSI sequence, with exit 0. Evidence: read-code: Codex arm loops over line.trim() and continues on non-'{' lines instead of using stream_line/live_line.; read-code: stream_line strips BOM/CSI before classifying a record, so the final reader accepts what this loop skips. Verify: Evaluate terminal_outcome(WorkerEngine::Codex, prefixed turn.completed, false) and compare with summarize path. Remedy: Route the Codex arm through stream_line like summarize_muse/summarize_events do.
- **F37-2** [note] `crates/c3/src/engines/vibe.rs:1101` - vibe_salvage duplicates the answer() branch instead of calling VibeEvents::answer(), risking future divergence. Trigger: Any later change to the answer rule that updates answer() but not the salvage copy. Evidence: read-code: Both spell out 'if effects > 0 { final_text } else { text }' separately. Verify: Inspect vibe_salvage body against VibeEvents::answer. Remedy: Call events.answer() inside vibe_salvage.

### Prior findings

_(none)_

## Verdict: ACCEPT

All five F33 answers close the reported defect on the cited evidence with no new blocker or major introduced.

### Blockers

_(none)_

### Unproven scenarios

- Linux-only marker case (.codex-as-file red test) and non-telemetry c3-cli fake-engine tests were not re-run in this read-only review; CI coverage is taken from the brief.
- The accepted ambiguity of an undamaged exit-0 Vibe stream stopping mid-call (brief Known and accepted) remains unresolved by design.

### First-run checklist (observable)

_(none)_
