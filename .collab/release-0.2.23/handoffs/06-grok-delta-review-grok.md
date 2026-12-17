# Handoff 06 - Grok (grok): delta-review-grok

Date: 2026-12-17 00:45 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 90f26e8d-c6a5-4bed-8a46-5b50a8e4a115.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-2cc65073649e4353883b20d7c42acd46.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage grok :: grok-4.7 in this task's ledger; other lineage(s): zai :: GLM-5.4 [zcode], openai :: gpt-6.3-astra). Result thread: `01a28130-db42-7192-90b8-ae906c587e06` (source: events).
Brief: `.collab/release-0.2.23/handoffs/04-claude-delta-review.md` (sha256 1a93d4105728). Reviewed: 87cb31c, base 87cb31cc950f6300cf5656c279096f0308f29224, tree sha256 e2a3cbfe5316, 0 changed files.
Bridge outcome: usable reply. Wall time: 957 s. Tokens: in 140398 (cached 2152960), out 59656, reasoning 54270.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - On Windows a process stamped at or before listed_at can still be killed after the taken parent was last seen, and a start-less child of a reused pid is omitted so the stop can read as confirmed. Findings: 0 blocker, 2 major, 2 minor, 0 note (F06-1..F06-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-grok-delta-review-grok.reply.json`.
Raw event stream: `handoffs/06-grok-delta-review-grok.events.jsonl`.
Verbatim reply follows.

---

### 1
Yes. On Windows, after a taken process is seen on a round after the first and then exits with no held handle, `listed_at` is `Utc::now()` just before that read. `tree_to_reap` kills children with `created <= listed_at` and only `created > listed_at` is reported. Creation times can be stamped about 16 ms early — `start_of_listed` therefore requires a 50 ms margin — but this comparison does not. A process that actually started after the confirming read (the parent was still listed, then the pid was reused and that owner has already gone, so a Windows child still names the pid and there is no `next_start`) is terminated when its stamp is at or before `listed_at`.

A second sequence is outside the accepted misses (parent already gone before the first look; Linux reparent while stopping; clock set back). A child with no start time that still names that pid after a new holder has it is neither killed nor reported, so the stop can say confirmed while it runs.

### 2
No hang. The panel member stop and the claude sign-in check wait at most 10 s, and the sweep stops at its round cap. Ending not confirmed is expected, and needed, when an unheld process has children that started after `listed_at`: the pid may have been someone else's between reads. The closing retain correctly drops a doubtful pid that has left the table. A start-less child of a reused pid never enters `unknown`, so a report this rule describes is lost and the stop can look confirmed.

### 3
No. The canonical set after the link is computed on a copy, and a rejected new canonical of a judged finding returns before any write. A judgment that loses canonical status, including when one link of a stored cycle is cut, is moved, or dropped when the canonical finding already has its own. A change that does not set `same_as` skips that block. The moved judgment is taken off the source and stored on one finding.

### 4
Yes. CHANGELOG says a process that names a parent which ended before C3 could hold it makes the stop not confirmed; that is false for a start-less child of a reused pid. README says `c3 arena` compares every two models that answered the same brief on the same tree; a case also requires the same purpose, base commit and diff. DESIGN says every reviewer weighs the same except the plan remainder; an acceptor on a standing purpose weighs leaderboard rank times the plan multiplier. The ten-second bound, the plugin-compat host lab, and the Linux limit match the code.

Not read: the remaining test bodies, Linux `/proc` enumeration, and arena scoring past the case key.

---

### Findings

- **F06-1** [major] `crates/c3/src/bounded.rs:172`, `crates/c3/src/bounded.rs:403`, `crates/c3/src/bounded.rs:409`, `crates/c3/src/liveness/proc.rs:46` - On Windows, after a taken process is seen on a round after the first and exits without a held handle, sweep_rounds kills a child whose stamped start is at or before listed_at even when that child actually started after the last read that still showed the parent. If the pid was reused and the new owner has already exited, there is no next_start, so the holder exclusion does not save it. Trigger: stale_parents is true; process P is listed on a round greater than 0 so listed_at is Utc::now() just before that read; P is not held and is absent on the next read; no process currently holds P's pid; child C has ppid P, a start at or after P's start, and a stamp at or before listed_at (a creation time up to about 16 ms earlier than the real start, or exactly listed_at). Evidence: read-code: When held is None, left_at is Some, and stale_parents is true, reaped_at becomes listed_at (or the process start if listed_at was never set) and only children with created > own_until are pushed to doubtful.; read-code: tree_to_reap takes a child when created <= reaped_at and, if a new holder is visible, created < that holder's start. Equality with listed_at is taken. A missing holder skips the next_start test.; read-code: The same change rejects a fallback start time that is not at least 50 ms older than the list because the kernel may stamp a start at its last clock tick, about 16 ms. sweep_rounds does not apply that margin to listed_at.; inferred: listed_at is a precise Utc::now() captured immediately before the read that still listed the parent, so a stamp a few milliseconds early can fall on or before it even though the parent was alive at that read. Verify: Add a sweep_rounds case with stale_parents true: round 1 lists P, round 2 does not and has no holder, and child C has ppid P and created equal to that round-1 before-time minus 1 ms. Assert C is absent from terminated and present in unknown. The current comparison puts C in terminated. Remedy: Kill only a child whose start is older than listed_at by the same 50 ms margin start_of_listed uses; treat created >= listed_at - 50 ms as doubtful and do not terminate it. Keep the existing next_start exclusion.
- **F06-2** [major] `crates/c3/src/bounded.rs:409`, `crates/c3/src/bounded.rs:431`, `crates/c3/src/bounded.rs:217`, `crates/c3/src/liveness/proc.rs:1297`, `crates/c3/src/engines/subprocess.rs:1337`, `CHANGELOG.md:78` - On Windows, a still-running process with no readable start time that names a taken pid is neither killed nor reported once that pid has a new holder, so the sweep can finish with unknown empty and the stop reads as confirmed. CHANGELOG says this namesake makes the stop not confirmed. Trigger: A taken process exits without a held handle; the next table lists a different process under the same pid; another live row has that ppid and created None (toolhelp start_of_listed rejected a young or unreadable GetProcessTimes value, or the primary table had no creation time). Evidence: read-code: doubtful is filled only from rows whose created is Some and lies strictly after own_until and before the new holder's start. A row with created None is skipped.; read-code: A taken pid with reaped_at set is left out of parents when any row still has that pid, including the new holder. unreadable_below then does not walk children of that pid.; read-code: Even from a parent that is in the set, a child with a start time is not copied as unreadable; only a missing start time is. A start-less child of a pid excluded from parents is copied nowhere.; read-code: The fallback table passes every GetProcessTimes value through start_of_listed, so a process younger than about 50 ms, or one whose start cannot be read, is stored with created None.; read-code: confirmed stays true when stopped.unknown is empty, the sweep finished, and the table was read. A child that never entered unknown does not clear it. Verify: Drive sweep_rounds with stale_parents true: round 0 lists P as a child of the root; round 1 replaces P with a holder of a different start and adds child C with ppid P and created None. Assert C is in unknown. Today the doubtful filter and the parents filter both skip C. Remedy: If a taken pid is listed but is not the taken process, add every row with that ppid and no start time to unknown and do not terminate it, including the rows below it. Then the stop cannot finish confirmed.
- **F06-3** [minor] `README.md:1063`, `crates/c3-core/src/arena.rs:115` - The new README arena paragraph says c3 arena compares every two models that answered the same brief on the same tree. Pairing also requires the same purpose, base commit and diff, so two such models are not compared when those differ. Trigger: Two structured replies share brief_sha256 and tree_sha256 but differ in purpose, base_commit or diff_sha256. Evidence: read-code: The new section says c3 arena compares every two models that answered the same brief on the same tree.; read-code: case_key is the tuple of purpose, brief_sha256, tree_sha256, base_commit and diff_sha256. Replies are eligible only when structured, with a verdict, and with brief and tree unchanged during the review. Verify: Build two ledger replies with the same brief_sha256 and tree_sha256 and different base_commit values, run c3 arena --cases, and observe they are not one case. Remedy: Say a case is the same purpose, brief, tree, base commit and diff, and that only structured replies whose brief and tree did not change take part.
- **F06-4** [minor] `docs/DESIGN.md:23`, `crates/c3/src/panel/plan.rs:1222` - DESIGN now says that until the arena has enough cases every reviewer weighs the same, changed only by the plan remainder. On a standing purpose an acceptor is drawn by leaderboard rank times the plan multiplier, not by the plan remainder alone. Trigger: A standing purpose, at least one eligible roster entry with acceptor set, and a fresh arena.json ranking table. Evidence: read-code: The edited sentence says every reviewer weighs the same, changed only by what is left of its plan, since 0.2.23.; read-code: When lab_rule and the purpose is standing, eligible acceptors become the upper tier and acceptor_weights combines arena_rating with budget_mult. The ordinary neutral score is not what seats them.; read-code: The usefulness marks are ignored outside plugin compat, and the comment defers the local findings arena. That does not remove the acceptor leaderboard tier. Verify: With a two-acceptor roster, a standing purpose and a ranking file, run the panel draw and compare seat weights with the ranking removed. They change when the table is present. Remedy: Say ordinary seats weigh only the plan remainder, and that acceptor seats on a standing purpose also weigh the leaderboard rank when a fresh table is present.

### Prior findings

_(none)_

## Verdict: HOLD

On Windows a process stamped at or before listed_at can still be killed after the taken parent was last seen, and a start-less child of a reused pid is omitted so the stop can read as confirmed.

### Blockers

_(none)_

### Unproven scenarios

- The 16 ms creation-time backdate was not measured on this machine; it is the margin the new start_of_listed comment states.
- No sweep was executed. The kill and the confirmed-stop claims follow from the branch conditions above.
- Whether NtQuerySystemInformation fails often enough for the toolhelp table to be the table a real stop reads was not measured. A primary-table row with a missing creation time hits the same confirmed-stop hole.

### First-run checklist (observable)

_(none)_
