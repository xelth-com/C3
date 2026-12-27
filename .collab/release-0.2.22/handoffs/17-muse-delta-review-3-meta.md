# Handoff 17 - Meta Muse (muse): delta-review-3-meta

Date: 2026-12-16 13:42 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 2fdc0662-2e2b-475c-858d-a864515d27a7.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-a3211f5e6f39404590ac25eb863e5ca3.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): openai :: gpt-6.3-astra, gemini :: gemini-4-neon-high [agy], grok :: grok-4.7 [grok], zai :: GLM-5.4 [zcode], mistral :: mistral-large-4 [vibe]). Result thread: `01a27edb-69e1-7cc2-a1d8-296558e9bc51` (source: events).
Brief: `.collab/release-0.2.22/handoffs/16-claude-delta-3.md` (sha256 7a5a08a56097). Reviewed: e9a61a5, base e9a61a57aa85afa29663a7d82759bc669b3975f4, tree sha256 947bd725a25f, 0 changed files.
Bridge outcome: usable reply. Wall time: 306.7 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\coordinator-model\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - One major liveness regression remains: settle waits without any limit while holding the run busy. Findings: 0 blocker, 1 major, 0 minor, 0 note (F17-1, tracked in `findings.json`). Structured reply: `handoffs/17-muse-delta-review-3-meta.reply.json`.
Raw event stream: `handoffs/17-muse-delta-review-3-meta.events.jsonl`.
Verbatim reply follows.

---

## 1. Does any round-3 finding still fail?

No functional recurrence is visible in the read code. F15-1 derives the lock from the ledger each time, so the relative-CODEX_HOME split no longer probes another path. F15-2/F15-3 keep the reservation and treat admission-busy as retry instead of recording a refusal. F15-4 opens an existing lock read-only before locking. F14-1 only unlinks when the ledger still holds this reservation, and F14-2/F15-5 use the same derived-path message and docs.

The cost of the F15-2/F15-3 fix is liveness: the old 10-minute bound is gone, so a never-clearing lock becomes an endless wait (see finding).

## 2. Double check, lost result, or hang not listed as known?

No double execution was found: the settler keeps its exclusive lock, a second confirmation fails its 2s takeover, and a written ledger clears the reservation before release. A killed settler losing its in-memory result is already listed as known.

The new hang is not listed. The known list covers a stopped C3, an orphaned check process, manual lock deletion, and unreadable run.json, but not a live C3 waiting forever on a ledger it can never write or a lock that never frees. That C3 also keeps the run busy, so discard and overlapping workers refuse for as long as it waits.

## 3. New path to an unearned pass or apply?

None found. The verified-worktree comparison, same-run check, drift handling, and confirmation-code logic are untouched by the delta. The derived lock path and read-only takeover only change who is seen as busy, and discard now takes the lock before removing it, which is stricter than before.

## Requested checks

RC1 (workspace-write, ~15 min): hold the repo lock while a gated check ends, keep it held well past 10 minutes, and observe whether the confirming C3 exits or waits forever. Settles finding #1.

---

### Findings

- **F17-1** [major] `crates/c3/src/work/isolate/own_changes.rs:794` - settle() now retries forever while keeping the exclusive check lock, so a persistently unwritable ledger or a perpetually busy repo/admission lock hangs the confirming C3 forever and keeps the run busy for discard and other workers. Trigger: Run a confirmation whose check ends while the repo lock stays held, the admission lock stays busy, or the ledger stays unwritable beyond any bound. Evidence: read-code: Loop has no counter or timeout; every iteration sleeps 1s and only Written returns with hold.release(); NotNow loops. Progress line only every 60s.; read-code: settle_once maps repo-lock failure, ledger write failure, and ADMISSION_BUSY all to Settled::NotNow, which is the loop-again branch. Verify: Hold the repo or admission lock (or make the ledger unwritable) for much longer than the old 10-minute bound and observe whether the confirming C3 ever exits. Remedy: Bound the wait or make persistent NotNow fail closed: e.g. restore a timeout with explicit result-preservation, or convert a long-busy ledger into a cut-off reservation instead of holding the lock forever.

### Prior findings

_(none)_

## Verdict: HOLD

One major liveness regression remains: settle waits without any limit while holding the run busy.

### Blockers

_(none)_

### Unproven scenarios

- Whether repo_ledger_paths canonicalises a relative CODEX_HOME identically from different working directories; the F15-1 test suggests it does, but the path helper was not read.
- Whether an exclusive file lock can be acquired from a read-only handle on every supported filesystem; Windows behaviour was claimed green but not rechecked here.

### First-run checklist (observable)

_(none)_
