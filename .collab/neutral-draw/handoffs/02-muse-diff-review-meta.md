# Handoff 02 - Meta Muse (muse): diff-review-meta

Date: 2026-12-16 22:03 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 0af6db4c-e3f7-4212-9136-7e3cad519089.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-a8a58d5f7e5b4025aaaff8f962499c20.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a280a8-26c1-7eb2-bf9c-90612adcb988` (source: events).
Brief: `.collab/neutral-draw/handoffs/01-claude-diff-review.md` (sha256 79f560c1eedc). Reviewed: 3f97963, base 3f979631877b500ae874faf01745b004762335a8, tree sha256 259f667e9ab2, 0 changed files.
Bridge outcome: usable reply. Wall time: 187.3 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\neutral-draw\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Neutral draw, replay keying, compat preservation and arena 1/(k-1) weighting all match the brief with no HOLD-class defect found. Findings: none. Structured reply: `handoffs/02-muse-diff-review-meta.reply.json`.
Raw event stream: `handoffs/02-muse-diff-review-meta.events.jsonl`.
Verbatim reply follows.

---

## 1. Reviewers no longer drawn by usefulness marks

Yes. `router::score` returns a default score with no prior when `ctx.neutral` is set, and `load_context()` sets `neutral` unless `C3_PLUGIN_COMPAT=1`. `consult/orchestrate` only refreshes `priors.json` when `weighs_marks()` holds, so C3's own run fetches nothing. What stays is preserved: one seat per lab, the upper tier / acceptor tier, exploration (`ROUTING_EXPLORE`), reserves from the same seeded draw, on-request entries, the lab rule and the acceptors' draw are untouched by the patch. The neutral floor is `0.0` instead of `ROUTING_NEUTRAL (1.125)`, so budget-only weights (0.25–2x) are never shut out, and the `routed`→`roster` fallback on `no ratings` is skipped when `ctx.neutral`. New routed records carry `ext.c3.weighs="budget"` and replay with floor `0.0`; records without it replay with the old floor. Texts (README, CHANGELOG, skills, telemetry notice, `router priors status` / `explain` headers) were updated to match.

## 2. Arena case weighs one game per player

Yes. `case_duels` multiplies each duel's own weight (1 decided, 1/4 shared-only draw) by `1/(k-1)` with `k = players.len().max(2)`, so a full k-model case totals k/2 games. `k = 2` keeps weight 1; `k < 2` yields no duels so the clamped share is harmless. `case_line` now tests `counts.a + counts.b == 0` instead of `weight < 1.0`, so a decided duel in a k>2 case is no longer mislabelled a draw. The added unit test asserts each weight equals 1/3 in a 3-player case.

## Look-hardest sweep

No HOLD-class defect found: no reviewer is seated or shut out against the stated rules, replay floors are keyed correctly, the compat path (`C3_PLUGIN_COMPAT=1`) keeps marks/priors/fetch behaviour, and the arena divisor matches the brief. Reading was incomplete (no shell; relied on the patch plus targeted reads of `router/mod.rs`, `panel/plan.rs`, `router/replay.rs`, both `arena.rs` files). Not read in full: `panel/roles.rs`, warning call-sites, `lab_seat_marks`, reserve promotion beyond the patched lines, and the bare-default draw body.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

Neutral draw, replay keying, compat preservation and arena 1/(k-1) weighting all match the brief with no HOLD-class defect found.

### Blockers

_(none)_

### Unproven scenarios

- Reserve-order, role-assignment and warning paths outside the patched hunks were not read line-by-line; equal neutral scores could alter tie-breaks there in ways not visible in the diff.
- The bare-consultation draw body was not re-read beyond the updated comment; it is assumed to flow through the same neutral RouterContext.

### First-run checklist (observable)

_(none)_
