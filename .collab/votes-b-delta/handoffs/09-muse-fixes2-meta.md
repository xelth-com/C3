# Handoff 09 - Meta Muse (muse): fixes2-meta

Date: 2026-12-20 15:49 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (usable reply 3 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 51528d88-b993-45e3-ab21-71a87da4f6c4.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-a13b82431d6e46d6956549fc5547af78.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): minimax :: MiniMax-M4 [mcode], minimax-claude :: DeepSeek-Flash [claude]; 1 unverified rollout candidate(s) are never parents). Result thread: `01a293e2-fcfd-76e2-93a1-2f36fa91117d` (source: events).
Brief: `.collab/votes-b-delta/handoffs/07-claude-acceptance-fixes-2.md` (sha256 6fed0301afe9). Reviewed: cd83279, base cd8327915fa3410c86f5927e90b9b6d648d77564, tree sha256 8899cdd8318a, 0 changed files.
Bridge outcome: usable reply. Wall time: 692 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b-read\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All F39 findings are closed and the answers add no behavioural fault; the one untrue display line is minor. Findings: 0 blocker, 0 major, 1 minor, 0 note (F09-1, tracked in `findings.json`). Structured reply: `handoffs/09-muse-fixes2-meta.reply.json`.
Raw event stream: `handoffs/09-muse-fixes2-meta.events.jsonl`.
Verbatim reply follows.

---

## 1. Do the answers break K1–K23 or add a fault?

No. The overflow body is cleared while the status stands, so nothing confirms without a whole body (R40); key files over 1 MiB become Unreadable/NoKey; a non-text switch is off and a non-text intake is refused with an empty base, so `make` fails and `usable` is None; lookup plus queue and answer plus file change each hold `arena.key.lock` once, never across a request, and the file ops take no lock, so there is no re-entry; `sender_lock` is a try-lock taken before any key lock, so no deadlock; `wait_until(None)` runs on every return of `sender()` and `Home` is per run, so no end time persists; lock failures keep files queued and say the message may be sent again (the hub dedupes, as accepted); `finish_forget` matches instance and `since` under the locks, so a new instance is never removed.

## 2. Is an F39 finding still open?

No. F39-1 (wire overflow and short body), F39-2 (stored ref none in `run_forget_me`, `newest_ref` and `pending_ref`), F39-3 (long key), F39-4 (switch and hub non-text), F39-5 (atomic queue and answer), F39-6 (absolute deadline, `left()` before the post), F39-7 (`finish_forget` identity), F39-8 (`--local` help), F39-9–11 (notice and README recipient, refuted/lower, empty/over), F39-12 (both keys), F39-13/14 (retiring wording, in-flight warning), F39-15 (trigger names), F39-16 (unknown remote) and F39-17 (redacted Debug) all match the patched code and their tests.

## 3. Is a printed sentence untrue?

One minor case in finding #1. Everything else I checked is true: CHANGELOG on 10 s of sending, `findings` with a decision, helium ladder and lists, MCP 7000/7200 s, `ultra`/`persistent` only via `--native-effort`, and the notice/README intake and payload sentences.

## Not read

ureq 2.12.1 source (not vendored); full `rows.json`/`ledger2.json` vectors and model searches; `read_task` beyond snapshot level; historical findings before F39.

---

### Findings

- **F09-1** [minor] `crates/c3/src/telemetry/votes/client.rs:810` - When the configured intake is refused (empty base), `c3 arena --sent` shows a correct refused header but its per-message line still says the key names another intake. Trigger: A valid active key with a queued message, then set CODEX_CONSULT_TELEMETRY_URL (or C3_TELEMETRY_HUB) to an invalid or non-text value and run `c3 arena --sent`. Evidence: read-code: key_words branches on intake.is_empty() and says the intake is refused; read-code: per-message Active-unusable branch always says its key names another intake; read-code: a refused intake returns empty base with an error, never the default; read-code: usable() is None when the run intake does not match, including empty. Verify: With a queued message, set the intake URL to an invalid value and compare the --sent header (refused) with the per-message line. Remedy: Branch the per-message Active-unusable line on intake.is_empty() like key_words, e.g. queued, and not sent now: the intake C3 is set to is refused.

### Prior findings

_(none)_

## Verdict: ACCEPT

All F39 findings are closed and the answers add no behavioural fault; the one untrue display line is minor.

### Blockers

_(none)_

### Unproven scenarios

- Truncated chunked hub answer without a terminating chunk (fix relies on a ureq read error; only the short content-length case is tested).
- Retiring key file longer than 1 MiB (only the active name is tested; both use the same reader).
- finish_forget when a different cleanup-due deletion stands (only the no-pending case is tested).

### First-run checklist (observable)

_(none)_
