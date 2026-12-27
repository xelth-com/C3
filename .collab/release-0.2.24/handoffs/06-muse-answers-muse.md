# Handoff 06 - Meta Muse (muse): answers-muse

Date: 2026-12-18 01:27 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: f90c411c-77e2-4fba-81fe-a30b44ebb3a8.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-e346b081b62f4d769bce9f3ec4d6716c.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): grok :: grok-4.7 [grok], openai :: gpt-6.3-astra). Result thread: `01a28685-0f9c-7703-8220-df6a1048588e` (source: events).
Brief: `.collab/release-0.2.24/handoffs/05-claude-answers-two.md` (sha256 73bc750916f1). Reviewed: 5b3379c, base 5b3379ca4a2e2878d33444dd45ccf1adc580deab, tree sha256 b585a3b2823b, 0 changed files.
Bridge outcome: usable reply. Wall time: 425.3 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena-votes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Legacy single-line keys upgrade into a permanently blocked state that forget-me never clears. Findings: 1 blocker, 1 major, 1 minor, 0 note (F06-1..F06-3, tracked in `findings.json`). Structured reply: `handoffs/06-muse-answers-muse.reply.json`.
Raw event stream: `handoffs/06-muse-answers-muse.events.jsonl`.
Verbatim reply follows.

---

## 1. Wrong, lost, doubled, or stuck votes

Rule 1 holds for the cases I read: only telemetry on enters a vote, older entries without the member are now excluded, and the plugin-compat run writes no member. Rule 3's marks/behind/take logic is monotonic in the paths I checked, and pick counts the attempt before posting so a timed-out post retried as the same revision becomes duplicate, not a double.

Two breaks remain. The upgrade break is finding #1: a legacy one-line key becomes Unreadable and neither sends nor forget-me ever clear it, so votes stay at the hub while the CLI reports exit 3 forever. The time base break is finding #2: decided_of admits any non-codex-consult author, so a foreign newer event can advance Case.decided and the deletion floor, voting the wrong time or shielding cases from the floor.

I did not find a same-revision double-send: Later keeps the revision due and Stale renumbers above the hub. I did not fully read the flush ordering or the contract vectors.

## 2. Key, hub, records coverage and forget-me exit

Most of rule 2 is covered: gone/unreadable/foreign key or records, hub mismatch, and UNREAD state each map to held_back with c3 arena saying why, and pick/bind refuse before making a second key. Finding #1 is the hole: an Unreadable key with an empty voter (exactly the upgraded installation) has no forget-me path out, against the every-state-leads-out claim. The NotBegun lock/save-failure path also intentionally keeps sending, which is honest in code but outside the only forget-me settles it sentence.

## 3. Docs versus code

The main README and CHANGELOG sentences I checked match the code: revision on changed outcome with full knowledge, withdrawal naming nobody, 200-must-name-rev, 200 ms plan wait with no task lock, CRLF as one line, and forget-with-local still deleting votes at the hub. The one gap is finding #3: the docs omit the NotBegun still-sends exception.

## Requested checks

RC1 (read-only): create a temp telemetry dir with a one-line seed-only arena.key and an old voter-less arena-votes.json, then run the equivalent of plan, send_due_in, and two forget_in calls; pass if forget stays NotDeleted and the key is never replaced. Budget: one small script.

---

### Findings

- **F06-1** [blocker] `crates/c3/src/telemetry/votes/key.rs`, `crates/c3/src/telemetry/votes/mod.rs` - Upgrading with a pre-0.2.24 single-line arena.key leaves the installation permanently blocked: the key now reads as Unreadable, every send is refused, and every forget-me returns NotDeleted/NotBegun without removing the key, so no sequence of forget-me leads out. Trigger: Have arena.key with only the seed line from before this version (plus its arena-votes.json), then run c3 arena or c3 forget-me. Evidence: read-code: read_key now requires two lines (64 hex digits plus hub); a one-line file falls to Unreadable, and the added test asserts a hub-less key is no key.; read-code: not_ours maps any Unreadable key to Some(blocked) even when voter is empty, and forget_in maps Unreadable to not_deleted (records the mark, never deletes the key); old states default voter to empty so the same arm is hit.; inferred: Old format wrote seed plus newline only, and old states have no voter field, so an existing voter upgrades exactly into the Unreadable-plus-empty-voter state. Verify: Create that legacy key plus an old state, run c3 arena --cases and c3 forget-me twice, and confirm sends stay blocked with exit 3 and the key never replaced. Remedy: Migrate a legacy one-line key (treat as Missing when state voter is empty, or append the current hub and bind) or make forget_in delete/replace an Unreadable key when nothing was ever sent with it.
- **F06-2** [major] `crates/c3-core/src/arena.rs` - decided_of counts every history event not written by codex-consult as a coordinator decision, so any other author with a newer timestamp moves Case.decided and the post-deletion floor. Trigger: A finding carrying a non-coordinator history event newer than the last coordinator judgment, followed by a read, a vote, or a deletion floor. Evidence: read-code: decided_of filters history with by != codex-consult only, then takes the newest event plus judged.when; the comment claims coordinator-only but the predicate admits any other by value. Verify: Build a used finding with a newer foreign-by event and assert Case.decided/floor follows it. Remedy: Filter to by == coordinator (plus judged), matching the documented coordinator newest decision.
- **F06-3** [minor] `README.md`, `crates/c3/src/telemetry/votes/mod.rs` - README/contract say no vote is made or sent once the deletion is recorded, but the new NotBegun path explicitly keeps sending when the mark could not be recorded; the exception is only in the CLI line, not the rule statement. Trigger: forget_in fails to take the state lock or save the mark, then a due vote becomes due. Evidence: read-code: ForgetVotes::NotBegun line says nothing was asked and votes may still be sent; plan/send only stop on forget.is_some, which NotBegun never sets. Verify: Hold the state lock externally, run forget_in, and confirm the result is NotBegun while sender_due stays true. Remedy: Add one sentence to README/contract that a deletion that did not begin (lock or disk error) sends on until repeated.

### Prior findings

_(none)_

## Verdict: HOLD

Legacy single-line keys upgrade into a permanently blocked state that forget-me never clears.

### Blockers

- **F06-1** `crates/c3/src/telemetry/votes/key.rs`, `crates/c3/src/telemetry/votes/mod.rs` - Upgrading with a pre-0.2.24 single-line arena.key leaves the installation permanently blocked: the key now reads as Unreadable, every send is refused, and every forget-me returns NotDeleted/NotBegun without removing the key, so no sequence of forget-me leads out. Verify: Create that legacy key plus an old state, run c3 arena --cases and c3 forget-me twice, and confirm sends stay blocked with exit 3 and the key never replaced. Remedy: Migrate a legacy one-line key (treat as Missing when state voter is empty, or append the current hub and bind) or make forget_in delete/replace an Unreadable key when nothing was ever sent with it.

### Unproven scenarios

- Whether the background flush always runs after the events in every command path.
- Whether any writer other than coordinator/codex-consult can appear in Finding.history in production.

### First-run checklist (observable)

_(none)_
