# Handoff 02 - Meta Muse (muse): diff-review-meta

Date: 2026-12-16 03:07 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: b57e0be7-9384-4b26-8394-ab7b5fa9b63e.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-bf2aff0b95eb4499989e127d3ed9961d.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27c96-f8e0-7910-8a3f-14a57c285883` (source: events).
Brief: `.collab/coordinator-model/handoffs/01-claude-diff-review.md` (sha256 8af9bf4440ba). Reviewed: 9e190ba, base 9e190ba930162f0e5a0cbaff458f11832de3c32f, tree sha256 c9bfb9295a93, 0 changed files.
Bridge outcome: usable reply. Wall time: 255.8 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\coordinator-model\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Rule and journal logic are sound, but named paths (continuation, acceptor, panel-all) lack tests and two stale-identity windows remain. Findings: 0 blocker, 0 major, 1 minor, 2 note (F02-1..F02-3, tracked in `findings.json`). Structured reply: `handoffs/02-muse-diff-review-meta.reply.json`.
Raw event stream: `handoffs/02-muse-diff-review-meta.events.jsonl`.
Verbatim reply follows.

---

1. Own/junior seat: no unintended path found. Panel draw, --panel-all (same filtered members), routed bare default, acceptor draw incl. continuation (walk_gate_at with lab+purpose; Lab blocks continuation), roster walk (walk_full_ctx/keeps_out with purpose) and router explain/providers all share keeps_out with the call's purpose. Only documented seats remain: explicit --require/--provider/--model, the only-that-lab fallback ("seated anyway"), and C3_PLUGIN_COMPAT=1 off. 2. Wrong model / stop: failures fail closed to the host lab and never refuse; parse, I/O, missing/duplicate file, unclean id, relative dir, invalid id, cut first line and >1MiB tail all yield unknown. Wrong-model windows remain: sub-agent runs read the main thread (documented), MCP + /clear within 5 min still fresh (finding #1), future mtime counts as fresh. Sidechain, <synthetic>, user and non-JSON lines are correctly skipped; reverse scan picks the latest turn. 3. Own-model warning: correct in both directions traced (native Claude vs Antigravity and back, cross-label codex id). No over-warn found; unknown model stays silent as it must. One conflation edge (finding #3). 4. Privacy: only the model id is kept. Path scan lists projects/ one level for <id>.jsonl, reads at most 1 MiB read-only, keeps the picked id string; origin text names the journal/transcript, never content. 5. Untested paths: continuation of the previous reviewer, the acceptor draw with a senior present, --panel-all, other weighty purposes (framing/decision/stuck/core-contract end to end) and future-mtime have no dedicated test; unit cover is keeps_out only. These are listed under unproven and should get tests. ## Requested checks RC1: run a scratch acceptance consult with prefer-position pointing at a kept-out Opus entry (workspace-write, ~10 min); senior Fable must replace it with a "not continued" note. RC2: run an acceptor draw under an Opus coordinator with Fable+Opus acceptors (workspace-write, ~10 min); only Fable may pass. RC3: run --panel-all on acceptance vs diff-review under Opus (read-only, ~10 min); Fable present only on acceptance.

---

### Findings

- **F02-1** [minor] `crates/c3-core/src/host.rs` - A stale journal within the 5-minute freshness window can name the previous session's model: after /clear a `c3 mcp` server keeps the old session id, and a consult within 5 minutes of the old write still counts as fresh and seats by the old model's ladder. Trigger: MCP server started before /clear; user runs c3 within 5 minutes of the old journal write. Evidence: read-code: claude_code_session_model_from returns None only when elapsed > JOURNAL_FRESH (300s); otherwise it reads the tail and returns the model.; read-code: hosts.md Limits states the mcp server keeps the session id after /clear and relies on the five-minute rule. Verify: Set a scratch journal mtime to 4 minutes ago with model Opus, run the dry-run consult, and check whether Opus (stale) is recorded instead of unknown. Remedy: Also treat as unknown when the tail's last main-thread turn predates the current session start, or shorten/fail-closed the window for mcp-spawned runs; at minimum assert the race in a test.
- **F02-2** [note] `crates/c3-core/src/host.rs` - A sub-agent that runs c3 is attributed the main thread's model, so the own-model warning and the senior rule reason about the wrong identity (e.g. a Haiku sub-agent records Opus). Trigger: Haiku (or other) sub-agent executes c3 inside a session whose main thread runs Opus. Evidence: read-code: Journal lines count when type=assistant and isSidechain is not true; sidechain turns are skipped, so only the main thread decides.; read-code: hosts.md documents that a sub-agent running c3 reads the main thread's model, not its own. Verify: Write a journal whose only fresh Opus turn is main-thread plus a fresh sidechain Haiku turn, run c3 from the sidechain context, and inspect which model the coordinator line names. Remedy: Keep the documented limit, but name it in the dry-run/coordinator line when the consult runs inside a sidechain (or record model as unknown there) so the warning cannot point at the wrong model.
- **F02-3** [note] `crates/c3-core/src/host.rs` - Effort-word stripping in same_model can conflate a genuinely distinct model whose name ends in -low/-medium/-high/-xhigh/-max with its base, warning (or matching) where it should stay silent. Trigger: Reviewer runs <base>-max (or -high) as a distinct release while the coordinator runs <base>. Evidence: read-code: key() strips one trailing -low/-medium/-high/-xhigh/-max after case-folding and [1m] removal, before Claude model_match or exact comparison. Verify: Call same_model with such a pair and check whether it returns true despite naming different releases. Remedy: Restrict effort-stripping to known families/ladders, or require the base to remain a known model before equating.

### Prior findings

_(none)_

## Verdict: HOLD

Rule and journal logic are sound, but named paths (continuation, acceptor, panel-all) lack tests and two stale-identity windows remain.

### Blockers

_(none)_

### Unproven scenarios

- Continuation (prefer_position) with a senior/junior of the lab present — traced in code, no integration test read.
- Acceptor draw end to end under a named coordinator model — traced in code, no dedicated test read.
- --panel-all with the senior rule — same code path as panel, but no --panel-all run read.
- Weighty purposes beyond acceptance (framing, decision, core-contract, stuck) end to end — only acceptance/diff-review runs read.
- Future-mtime journal treated as fresh; symlink inside projects/ followed by is_file — not covered by tests read.

### First-run checklist (observable)

_(none)_
