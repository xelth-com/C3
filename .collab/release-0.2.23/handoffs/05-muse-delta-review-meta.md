# Handoff 05 - Meta Muse (muse): delta-review-meta

Date: 2026-12-17 00:33 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 0d387c9f-cf33-4f1d-89e8-4c6c9f0358a3.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-b24ec9a157fd40ecbf168af1021008ac.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): zai :: GLM-5.4 [zcode], openai :: gpt-6.3-astra). Result thread: `01a28130-d7f2-7633-a6ec-64845667315e` (source: events).
Brief: `.collab/release-0.2.23/handoffs/04-claude-delta-review.md` (sha256 1a93d4105728). Reviewed: 87cb31c, base 87cb31cc950f6300cf5656c279096f0308f29224, tree sha256 e2a3cbfe5316, 0 changed files.
Bridge outcome: usable reply. Wall time: 244.9 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\release-0.2.23\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - One major fail-safe regression: round-0-listed parents use start time instead of last-listed time, sparing genuine children. Findings: 0 blocker, 1 major, 0 minor, 0 note (F05-1, tracked in `findings.json`). Structured reply: `handoffs/05-muse-delta-review-meta.reply.json`.
Raw event stream: `handoffs/05-muse-delta-review-meta.events.jsonl`.
Verbatim reply follows.

---

1. Foreign kill? No case found beyond the accepted limits. The doubtful path, the next_start guard in tree_to_reap, and the toolhelp older-than-list gate all refuse rather than kill on reuse; the held-pid kill is safe while the caller holds the child. Deeper reuse windows I traced are closed because an untaken doubtful parent's subtree is reported, not taken.

2. Spurious not-confirmed / left running? Yes — finding #1. A parent seen only in round 0 has no listed_at timestamp, so own_until falls back to its start time and every genuine pre-existing child looks doubtful: it is spared, left running, and the stop reports not-confirmed. Fail-safe, but it loses a process the old rule reported and killed, and needlessly poisons ordinary stops. I did not find a hang or a dropped report beyond this.

3. apply_change verdicts? No loss, duplication, misplacement, or ordinary-change refusal found. Hand-over is computed pre-write and refused before mutation; multi-source moves re-check the canonical judgment sequentially; refutations stay put with a notice; the cut-at-canonical case is a no-op. Edge review covered cycle cuts, rejected targets, and severity-on-duplicate refusal.

4. Docs true? Yes for what I read: CHANGELOG/README/linux-port/reference match the code (no taskkill /T, fallback-table gating, Linux accepted gap, plugin-compat host rule, arena wording). One wording softness: the deadline-stop line conflates table-unread with kept-turning-up, but incomplete() states the disjunction honestly.

Verdict HOLD for the round-0 timestamp gap. Requested checks: none — the failing shape is described in finding #1 and needs a code fix, not a read-only command.

---

### Findings

- **F05-1** [major] `crates/c3/src/bounded.rs:395`, `crates/c3/src/bounded.rs:403` - Ordinary Windows stop can leave our own child running and report not-confirmed: a parent listed only in round 0 gets own_until = its start time, so a genuine child started before that first read is classed doubtful, never terminated, and reported unknown. Trigger: Windows stop where a parent and its already-running child are both listed in the pre-kill read, and the parent ends by itself before the next sweep round. Evidence: read-code: sweep_rounds sets listed_at = before.or(listed_at); before is None in round 0, so anything listed in round 0 keeps listed_at None; reaped_at fallback is listed_at.unwrap_or(created).; read-code: Doubtful filter is c > own_until, and tree_to_reap keeps only children with created <= reaped_at, so every child (which always starts after its parent) is excluded once the parent disappears when own_until fell back to created.; read-code: The doc promise is only children started while the pid was certainly its own (listed_at); round-0 code cannot know that time and silently substitutes the parent start. Verify: Run the new round-0-listed regression test plus the existing sweep tests with --cfg windows logic forced stale_parents=true. Remedy: Stamp the time of the first table read and thread it into sweep_rounds (or treat listed-in-round-0 as listed_at = first-read time) so own_until is the last listing time, not the parent start; add a test where parent and pre-existing child are both listed in round 0 and the parent is gone in round 1, asserting the child is terminated.

### Prior findings

_(none)_

## Verdict: HOLD

One major fail-safe regression: round-0-listed parents use start time instead of last-listed time, sparing genuine children.

### Blockers

_(none)_

### Unproven scenarios

- Full toolhelp_table and terminate_started bodies past the lines read; relied on the patch plus the windows under test for the reuse argument.
- Linux reparent-vs-reuse interplay under kill -9 groups beyond the documented F03-1 gap.
- apply_change behaviour on corrupt same_as chains (missing targets, self-links) outside the tests read.

### First-run checklist (observable)

_(none)_
