# Handoff 33 - Meta Muse (muse): client-pure-meta

Date: 2026-12-20 11:22 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 4a0d7545-3eb4-4ca8-8d69-3ce81c9f834b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-8b58b1390e95428c94f116de6ef3ea97.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a292f4-3f0f-7d21-9846-311905c7e8c3` (source: events).
Brief: `.collab/votes-b/handoffs/31-claude-client-pure-reading.md` (sha256 b0d438a22bd3). Reviewed: 5a8d8c9, base 5a8d8c99e337a2cdc594c8148002869f66d1c97e, tree sha256 78b554508bb9, 0 changed files.
Bridge outcome: usable reply. Wall time: 311.8 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b-read\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - K11 as written is falsified by the ruled R38 local-table exception; the votes side itself shows no counterexample. Findings: 0 blocker, 1 major, 1 minor, 0 note (F33-1..F33-2, tracked in `findings.json`). Structured reply: `handoffs/33-muse-client-pure-meta.reply.json`.
Raw event stream: `handoffs/33-muse-client-pure-meta.events.jsonl`.
Verbatim reply follows.

---

## 1. Counterexamples (pure functions)

No counterexample found in the pure functions for records C3 itself writes. I checked each class the brief names. `snapshot` returns `NotMine`/`NotContested`/`NotDecided` in that order and only then `Message`/`Refused`, so a snapshot for a case that is not mine, contested or decided cannot yield a message. `sent_outcome` returns empty unless whole, `case_vote` gives a vote, every player has a listed name and no two wire names coincide. `usable` accepts only `Active` with a matching intake, and `c1`/`c1e`/`c2`/`c0` all act on one such read; `retire`/`drop` compare the full `KeyRef`. `on_answer` keeps a `410` going to C7 whatever became of the file, never loses a queued file except the ruled leftover-queued case, and never touches the run exit from the sender. `c4` ends zero only on `None`, so zero with a key file left is impossible in the pure function.

Two readings giving different tokens on two machines: not found for C3-written records. Canonical texts use fixed `F`/`B` framing, R20 readings and HMAC over exact bytes; `content_digest` and ordering are the shared stage-1 functions. Hand-written records with negative/float `n` or numeric `consult_id` read differently in stage 1 versus section 8, but R25 explicitly lets each keep its own reading.

## 2. Stage 1 (order, replay, counts)

Order (`n`, `consult_id`) and the one R21 replay are the shared `c3-core` functions, used by both the table and `cases`. For records C3 itself writes I found no count change the text does not ask for: every mutator (`set_status`, `judge_severity`, `take_back`, `take_over`, `hand_over`, `link`) appends the event the replay reads, including rejection clearing the judged severity, so replay reproduces the stored members. The only divergence is the ruled R38 loader, which applies to pre-0.2.24 records only and to the local table only.

## 3. The page and the rulings

K11 says the snapshot and the local table alike replay history alone with history winning. That sentence is false as written: finding 1 shows the local table injecting a stored link R38 keeps from the votes. K10 says the snapshot is a pure function of (records, key, rules number), but `read_task` also takes the build tables and the stage-1 identity, which change the sent outcome (finding 2). On D rulings I agree with the marked set (R13 consent/in-process/bounded, R15, R16, R18, R23 scope, R24 retention, R12 deletion naming); I would add none: R14/R26/R27/R34/R37 touch timing, cleanup or spelling only.

## Requested checks

- RC1: `cargo test -p c3-votes-client` in workspace root (read-only permission plus target-dir writes; budget ~5 min): settles findings 1-2 against `ledger2.json`/`rows.json`.
- RC2: run the `ClientRows` explorer comparison of `rows` in `crates/c3-votes/tests` per the page (workspace-write for target dir; budget ~10 min): settles whether any `rows` transition the model disagrees with.
- RC3: grep the edge for `with_unrecorded_link` call sites and confirm it is local-table-only (read-only; budget small): settles that finding 1 touches no vote path.

---

### Findings

- **F33-1** [major] `docs/votes-client.md:53`, `crates/c3-core/src/findings.rs:454` - K11 says stage 1 replays history alone alike for snapshot and local table, but the local table injects a stored link the votes ignore. Trigger: A finding with stored same_as F02-1 whose history contains no same_as event at all (pre-0.2.24 record, per R38). Evidence: read-code: K11 says snapshot and local table alike replay status/judged/link from history, history winning over stored members.; read-code: When no event names a link, the loader appends the stored link as a synthetic last event for the local table only; votes read history alone.; read-code: Replay alone gives same_as None on such a history, so votes and table compute different links/counts. Verify: Add one vector with such a finding and assert votes replay None while the table loader gives Some; or run RC1. Remedy: Narrow K11 with the R38 exception (local table only, older records only).
- **F33-2** [minor] `docs/votes-client.md:49`, `crates/c3-votes-client/src/cases.rs:462` - K10 calls the snapshot a pure function of (records, key, rules number), but read_task takes two further inputs that change the sent outcome. Trigger: Same records, key and rules number with two Tables: model listed versus unlisted (e.g. glm-5.4 present vs absent, empty published set). Evidence: read-code: K10 says snapshot is a pure function of (records, key, rules number), no other input.; read-code: read_task takes names (Tables) and identity besides records/key/rules; sent_outcome depends on names via Name and on stage-1 vote via identity.; inferred: Unlisted model gives Empty NoName while listed gives players, so identical triple yields different snapshots. Verify: Run RC1 with the two tables over one ledger2 case and compare snapshots. Remedy: Amend K10 to list the build tables and stage-1 identity as inputs (both pinned to the rules number per R19).

### Prior findings

_(none)_

## Verdict: HOLD

K11 as written is falsified by the ruled R38 local-table exception; the votes side itself shows no counterexample.

### Blockers

_(none)_

### Unproven scenarios

- Edge in crates/c3 (files, wire, hooks) not read; vectors and generator not read; frozen sections 7-8 below line ~330 not fully read; keeps_status and Identity impls not verified by execution.

### First-run checklist (observable)

_(none)_
