# Handoff 23 - Meta Muse (muse): four-mechanisms-muse

Date: 2026-12-18 17:28 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 37 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 488589de-31f8-469d-adc9-51e183da7ba7.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-e613a4cdccc5463b8f6f89eb70fc15e6.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a289f7-ec1e-72b0-b916-114497a077d1` (source: events).
Brief: `.collab/release-0.2.24/handoffs/21-claude-four-mechanisms.md` (sha256 5659a8ea490c). Reviewed: 095e630 + uncommitted, base 095e630f97e331cbae1a1119ff4998c17a061c57, tree sha256 add1f50d56a6, 3 changed files.
WARNING: working tree changed during the review (fingerprint before/after differ).
Bridge outcome: usable reply. Wall time: 227.6 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\arena-votes\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them; the working tree changed during the run (1 file: crates/c3/src/telemetry/votes/walk_tests.rs) - muse ran write-disabled, the change is not the reviewer's.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - F22-1 salt-less bind window and F22-2 2s plan-after-request window still falsify the changed same-id and no-vote-started sentences. Findings: none. Structured reply: `handoffs/23-muse-four-mechanisms-muse.reply.json`.
Raw event stream: `handoffs/23-muse-four-mechanisms-muse.events.jsonl`.
Verbatim reply follows.

---

1. K1: single critical section holds (sender-then-state order, one read under locks, recheck before each POST). Gap: plan_call checks deletion_blocks only before the 2s wait and never rechecks arena-forget-owed after the lock (see F22-2). Otherwise no outside-lock act, no held-lock leak, no inversion. K2: seen-subset rule, joined union and grown join are correct; migration from empty seen works; later-event-of-other-kind test holds. No path takes a read missing a known event. K3: kept-whole + make-before-own-plan + pick-makes-first holds; corrupt/unhashable kept file fail-closes. Gaps: lock-free keep after timeout can land after a sender listed the dir (F22-4); owed_made ignores unlink failure. K4: derived id holds except salt-less window between bind/confirm-github and first apply (F22-1): copy put back then gets new salt and new ids.

2. No ordinary-course breakage found: one-worktree plan/send/deletion flows bind, make due votes, and end; unread marking only fires after a decision with missing case; corrupt kept file correctly blocks. Only wrong line in ordinary-plus-edge course is F22-3: first-ever kept plan with no records is unnamed by --sent.

3. Changed sentences untrue: (a) README + CHANGELOG same-case-always-same-id incl. copies put back — false in F22-1 window and by design after deletion. (b) README/CHANGELOG from-then-on-no-vote-is-made-or-started — false during F22-2 2s window; NotBegun line itself admits an in-flight request may end. Unchanged old-rule sentence (CHANGELOG older-decision parenthetical, plan.rs doc) also still contradicts K2 but is out of scope for Q3.

Verdict HOLD for F22-1/F22-2 (and F22-4 window).

Not fully read: stage2-contract.md, state.rs load/save/seal, send.rs verdict, full tests.rs helpers, cli/arena link flow beyond bind.

## Requested checks
RC1 (F22-1): in tmp telemetry home run keyed-equivalent bind+save, copy arena-votes.json aside, plan d1, restore copy, plan d1 again; observe two case ids. Needs workspace-write. Budget 30 min.
RC2 (F22-2): hold arena-votes.lock 0.5s in thread, start plan_call of revision in main, write arena-forget-owed while it waits, release lock; observe state changed despite request. Needs workspace-write. Budget 30 min.
RC3 (F22-3): one file in arena-plan-owed/, no arena-votes.json, run print_sent path; observe no kept-plan line. Needs read-only plus tmp dir. Budget 15 min.

---

### Findings

_(none)_

### Prior findings

- F22-1 - still-open - bind/link_and_wait save voter/hub with no salt; salt first made in apply. Copy-put-back window still gives second id. README/CHANGELOG same-id claim still overstates.
- F22-2 - still-open - plan_call checks deletion_blocks once before STATE_WAIT and never rechecks forget_owed after lock; only s.forget checked. 2s save-after-request window remains.
- F22-3 - still-open - print_sent returns on Ok(None) before owed_calls lines; kept plan with no records still unnamed. c3 arena/telemetry paths do name it.
- F22-4 - still-open - keep written lock-free after wait-timeout; sender past owed_calls can miss it. owed_made still ignores remove failure. Window needs >2s outside holder.
- F22-5 - still-open - Last step plans union copy and asserts units None, same as prior assert; cannot tell taken from refused. Only Mark::joined unit test covers positive branch.
- F22-6 - still-open - CHANGELOG parenthetical and plan.rs module doc still describe time-based older rule, contradicted by Mark::older_than seen-subset rule.

## Verdict: HOLD

F22-1 salt-less bind window and F22-2 2s plan-after-request window still falsify the changed same-id and no-vote-started sentences.

### Blockers

_(none)_

### Unproven scenarios

- Whether state::load set-aside path can make forget_begun known=None diverge from on-disk unreadable files under the held locks (load body not fully read).
- Whether two kept Calls with identical at nanos ordering by path hash can invert same-case outcome order (no arrival-order tiebreak observed).

### First-run checklist (observable)

_(none)_
