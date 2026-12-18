# Handoff 04 - Meta Muse (muse): council-meta

Date: 2026-12-18 20:21 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (usable reply 48 min ago).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 131882d4-1489-4134-a0d8-01f0d5cbb4f7.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: decision). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-4f76fd17edef482c972cf2ffe3ac35bb.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28a97-bc12-7560-a851-8d441355f4e5` (source: events).
Brief: `.collab/votes-determinism/handoffs/01-claude-why-no-convergence.md` (sha256 5a41df7bcd64). Reviewed: ad576a0, base ad576a0b4211c0f85d992f8133ae18e17be9a269, tree sha256 80a1fd00c290, 0 changed files.
Bridge outcome: usable reply. Wall time: 112.7 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena-votes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 1800 s (the default of purpose decision); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - Redesign B is the only path to a decidable guarantee, with C as the immediate safety stop. Findings: none. Structured reply: `handoffs/04-muse-council-meta.reply.json`.
Raw event stream: `handoffs/04-muse-council-meta.events.jsonl`.
Verbatim reply follows.

---

# Arena votes determinism — answers

## Q1. Why no convergence

All three causes compound, so the coordinator's diagnosis is right but incomplete. The design is the engine: authoritative mutable state spread over `arena-votes.json`, key file, `arena-forget-owed`, `arena-plan-owed/`, two locks, plus random ids and revision counters means every crash point, restore, swap, or second process is a distinct state — the space is unbounded by construction. The process then guarantees non-convergence: case-by-case patches, then rules R1–R8, then mechanisms K1–K4, each validated by unit tests that encode the author's own sequences plus two cheaper reviewers who share that distribution, so the strong reviewer is the only explorer of the real space and always finds a fresh dozen. The acceptance question ("ANY sequence…") makes it official: with no threat model and no out-of-scope list there is no last answer. Missing piece: no convergence criterion was ever written — what a pass must *not* look at — so each HOLD rationally expands scope.

## Q2. Rank: B first, C now, A last

**1st — B (hub-authoritative, stateless client). Deciding factor:** it collapses the state space from histories to a monotonic order — hub keeps per (voter, case) the message with the largest `seen`, accepts only superset `seen`, and the client is a pure function plus immutable outbox files. Retries, reorders, restores, and second processes become duplicates, not new states. **2nd — C (ship 0.2.24 dark). Deciding factor:** it buys the rewrite without release pressure; nothing sent means no wrong vote and no undeletable data. **Last — A (harden once more). Deciding factor:** it keeps the protocol but keeps the multi-file crash machine. Failure mode: pass 5 finds the next dozen *inside* the new boundary (frozen-between-two-instructions cases, worktree divergence, exotic restores).

Where B breaks — concrete sequences: (a) two homes, one copied key seed: both derive the same case id and send different `seen` sets; first stands until one home holds both — safe for correctness, but one copy can pin a stale outcome indefinitely. (b) Hub race across replicas: today's single async lock works; two writers without a compare-and-swap on (voter, case) can both pass the superset check and last-writer-wins. (c) Privacy of `seen`: dozens of opaque HMAC ids leak finding/event counts and cross-case equality — a fingerprint beyond "model names and counts". (d) Tombstone after `forget`: keeping the voter-id hash forever contradicts "deletes everything" and is itself linkable; it needs expiry or a blocklist design. (e) Rule changes between C3 versions: same `seen`, different outcome encoding — hub must key on `(rules, seen)` or old clients poison new semantics. (f) Duel-less group / unlisted-model wait: content-free heartbeats spam the hub; staying silent biases the ranking toward easy duels and leaves stale rows with no timeout.

## Q3. Proposed guarantee (for the contract)

Every stored vote equals the pure function of some task-records snapshot actually read on this installation, and the hub stores per (voter, case) only the message with the greatest `seen` set, ties broken by content hash. After `c3 forget-me` exits 0, no vote of this voter remains at the hub and no retained outbox, restored file, or in-flight retry can recreate one except votes from decisions made after a new key epoch. Retries, duplicates, reordered delivery, and concurrent senders never create a second case id for one case and never resurrect a withdrawn case. *Assumptions:* only C3 writes its telemetry home; the OS gives atomic rename and whole-file read-or-absent; the hub's per-key compare-and-swap is linearizable; the key seed is never copied across homes. *Out of scope:* foreign writes to the home (detected where checksummed, otherwise excluded), homes restored from before a `forget`, copied key seeds, and hub replicas without a single compare-and-swap.

## Q4. Verification before code and reviewer

Small-scope exhaustive model checking of client + hub together, before any implementation change and before any reviewer pass. State: hub rows per (voter, case) + tombstones, key file/epoch, outbox file set, one or two records copies with divergent `seen` sets. Steps: read records → write outbox file; deliver/drop/duplicate/reorder one message; crash between any two client instructions; restore/swap/put-back any file; `forget` interleaved with an in-flight send; second process repeating any step. Property: exactly the Q3 guarantee, checked exhaustively to 2 cases × 3 events × 2 processes; property tests against a one-page reference model (superset-wins + tombstone) come after, as regression, not discovery.

## Q5. First process change

Freeze the guarantee and the out-of-scope list in the contract *before* code, and make the acceptance question "does the code keep exactly this" — split reviewers into discover (model checker + one adversary, pre-code) and confirm (acceptance checks only the written guarantee). No further mechanism work starts until the model is green.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ADVISE

Redesign B is the only path to a decidable guarantee, with C as the immediate safety stop.

### Blockers

_(none)_

### Unproven scenarios

- Whether hub replicas share one linearizable compare-and-swap for (voter, case) superset checks
- Whether retaining a voter-id tombstone hash after forget-me satisfies the deletion promise
- Exact information leaked by counts and equality of opaque seen-ids across cases

### First-run checklist (observable)

_(none)_
