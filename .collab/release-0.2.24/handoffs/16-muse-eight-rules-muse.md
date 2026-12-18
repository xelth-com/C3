# Handoff 16 - Meta Muse (muse): eight-rules-muse

Date: 2026-12-18 14:51 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: a17e52f5-9137-429f-bf9f-b32c215de12b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-3c7f89fc5e3641629e8fa154d77d1223.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28968-b54d-7c40-8647-72897fd36165` (source: events).
Brief: `.collab/release-0.2.24/handoffs/14-claude-eight-rules.md` (sha256 306f94f8e0b7). Reviewed: d002b2c, base d002b2c765a7a6c4b619138038c527e9fe9de4d4, tree sha256 51f826b4f4b3, 0 changed files.
Bridge outcome: usable reply. Wall time: 177.8 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena-votes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Prior blockers F15-1/F15-2/F15-4 remain and two new major gaps (unverified-key signing, legacy state loss) break R1/R3. Findings: 0 blocker, 2 major, 0 minor, 0 note (F16-1..F16-2, tracked in `findings.json`). Structured reply: `handoffs/16-muse-eight-rules-muse.reply.json`.
Raw event stream: `handoffs/16-muse-eight-rules-muse.events.jsonl`.
Verbatim reply follows.

---

1. R1 fails on the unread path: `forget_in_at` only asides on a known voter mismatch, so a state that does not parse falls through to `Ok(k)` and can sign. R2 still refuses deletion on hub mismatch (exit stays non-zero), so the README promise is false. R3 reads whole but drops legacy files without a sum. R4 growth looks sound in `grown`/`take`/`known_from`. R5 still clears every owed task in a successful plan even from a stale read, and `after_decision` read errors never owe; the sender/flush gap in F15-1 is untouched. R6 was fixed only for the refused-intake return and for cleanup/resume; lock-busy, marker, salt and no-id returns plus the flush path still send before retry. R7 question now names votes in both branches. R8 counts sent/open instead of claiming ids from unread files.

2. Yes. Legacy `arena-votes.json` without `sum` no longer reads and is set aside with its votes lost. The 200ms to 5s PLAN_WAIT change can hold `findings`/`arena` up to 5s with no user-facing note. Stale-plan owed clearing can hold back or release the wrong task votes.

3. Yes. README says `forget-me` settles key/records hub mismatch, but the code returns `NotDeleted` until the key file is hand-edited. README/CHANGELOG never mention the 5s plan wait. The post-`Unfinished` retry can still print no vote was sent after the hub deleted cases.

Verdict HOLD: F15-1, F15-2, F15-4 block acceptance; the two new findings above add upgrade and signing gaps.

## Requested checks
RC1 (read-only): corrupt `arena-votes.json` (write `{`), keep `arena.key`, call `forget_in` with a FakeHub; observation settling R1-unread: whether any request body is posted. Budget 30 min.
RC2 (workspace-write): place a pre-sum v1 `arena-votes.json` with one due vote, run `peek`/`load`; observation settling upgrade loss: reads vs set-aside. Budget 30 min.

---

### Findings

- **F16-1** [major] `crates/c3/src/telemetry/votes/mod.rs:813` - R1 is bypassed when the vote records do not read: an unread state yields no voter, the present key is accepted as own, and a signed forget can go out with an unverified key. Trigger: Damaged or truncated arena-votes.json (no sum, bad JSON) beside a present arena.key, then c3 forget-me. Evidence: read-code: Key branch peeks voter and only asides on Some non-empty mismatch; None (peek Err) falls to Ok(k).; read-code: forget_without_key distinguishes unread (voter UNREAD) only when peek succeeds; a file that fails parse gives None and is treated as own-key path above. Verify: Corrupt the state file, keep the key, run forget_in against a FakeHub and check whether any request body is signed. Remedy: Treat unknown voter (peek Err) as not-own: refuse to sign and route to KeyLost/not_begun until the records read or are set aside.
- **F16-2** [major] `crates/c3/src/telemetry/votes/state.rs:982` - Upgrading discards pre-sum state files: v1 files written before sealing carry no sum, fail parse, are moved aside, and their due votes are lost rather than sent or deleted. Trigger: Existing arena-votes.json from 0.2.23 (no sum member) opened by the new binary, then a flush or forget. Evidence: read-code: parse requires a sum member and exact VERSION; missing sum returns 'carries no sum'.; read-code: load moves an unread file aside and continues from a fresh floor state, so old cases never send.; read-code: save now always seals; no migration path recomputes a sum for old files. Verify: Write an old-format state with a due vote, run peek/load, and confirm whether it reads or is set aside. Remedy: Migrate legacyl files: accept a well-formed v1 object without a sum once (verify shape, then seal on save) instead of asiding it.

### Prior findings

- F15-1 - still-open - settle_votes now covers forget cleanup/resume paths but no flush/spool path; NotBegun still leaves no mark so a later flush can send.
- F15-2 - still-open - plan_in still owed_settled on every success including stale reads; after_decision read-task error still returns without owe.
- F15-3 - still-open - README still says forget-me settles hub mismatch while forget_in_at returns NotDeleted until the key line is fixed.
- F15-4 - still-open - Only the hub.error early return gained votes_part; FLUSH/SPOOL/marker/salt/no-id returns still record nothing.
- F15-5 - still-open - Voter-only comparison still cannot distinguish a foreign key from a swapped older copy; code path unchanged in kind.
- F15-6 - still-open - PLAN_WAIT is 5s and the timing test only bounds PLAN_WAIT+1s; no README/CHANGELOG note for the wait.
- F15-7 - still-open - Unfinished retry via the empty-voter Deleted branch can still say no vote was sent after the hub deleted cases.

## Verdict: HOLD

Prior blockers F15-1/F15-2/F15-4 remain and two new major gaps (unverified-key signing, legacy state loss) break R1/R3.

### Blockers

_(none)_

### Unproven scenarios

- Whether spool flush checks votes forget marks before sending (no spool source re-read in this pass).
- Exact retry text after Unfinished on current build (not executed, read-only).

### First-run checklist (observable)

_(none)_
