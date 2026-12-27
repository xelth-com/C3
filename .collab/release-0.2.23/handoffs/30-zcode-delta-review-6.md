# Handoff 30 - GLM (zcode): delta-review-6

Date: 2026-12-17 06:05 local. Author: GLM (zcode) (model GLM-5.3-Flash, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.3-Flash [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 5 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 10ab3432-803f-467c-8154-62f289701477.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-8d90a455e12c4a1aa0577833fa3fef12.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-89a7f8d8b9f846f8996c5b9313531d22` of HEAD 792fc9d68ab31ee7c3880bc7c18e227175b097d2 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage zai :: GLM-5.3-Flash in this task's ledger; other lineage(s): grok :: grok-4.7 [grok], openai :: gpt-6.3-astra, meta :: muse-spark-1.3-contributor [muse], zai :: GLM-5.4 [zcode], minimax :: MiniMax-M4 [mcode]; 1 unverified rollout candidate(s) are never parents). Result thread: `sess_d2efe96a-6836-4ee0-9f26-e4082a0ff1f7` (source: events).
Brief: `.collab/release-0.2.23/handoffs/28-claude-delta-review-6.md` (sha256 6b492dfadb76). Reviewed: 792fc9d, base 792fc9d68ab31ee7c3880bc7c18e227175b097d2, tree sha256 08e68aff785c, 0 changed files.
Bridge outcome: usable reply. Wall time: 705.1 s. Tokens: in 2685835 (cached 2508608), out 47118, reasoning 0.
Engine turns: 2.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Round 9's change is correct and strictly conservative in every path I traced (no new false-confirm, no new foreign kill, no new latency in the success path); the only false-confirm residual is the pre-existing tracked F29-1, which is unchanged by this diff and should be implemented before the release ships. Findings: none. Structured reply (prompt-only transport): `handoffs/30-zcode-delta-review-6.reply.json`.
Format repair: succeeded in 84.7 s - the first reply was prose (not valid JSON: expected `,` or `}` at line 1 column 4316); one repair turn resumed thread `sess_d2efe96a-6836-4ee0-9f26-e4082a0ff1f7` and converted it. Drift: 2 note(s): finding id(s) named in the prose but absent from prior_findings/findings: F27-2; 5 of the 13 prose sentences (>= 60 chars) are not in reply_markdown (first: 'the updated fixtures in old tests (future timestamps) preser...'). The original prose follows the structured section and is kept as `handoffs/30-zcode-delta-review-6.original.md`.
Raw event stream: `handoffs/30-zcode-delta-review-6.events.jsonl`; further turns: `handoffs/30-zcode-delta-review-6.repair.events.jsonl`.
Verbatim reply follows.

---

# Round 9 diff review (f93ebc7...HEAD)

**1. A met process left running while the stop says "confirmed", or a foreign kill?** No new one in this diff. The rule holds by construction: `look` asks every entry of `Sweep.tree` and every `unknown` once, by its own start time (bounded.rs:396-421); only `identity_at` -> Gone takes an entry off; the attempt to end and failed reads never do (`ended` comes only from table/identity reads, bounded.rs:571, 650-667); `Left::once` keeps every pid on exactly one list (bounded.rs:384-389); `look_until` stops only when alive and unread are empty (bounded.rs:424-431), and `incomplete` reports alive, unread and unsure (bounded.rs:894-898). `stop_held_tree` now looks at the child itself (`met_root`, bounded.rs:869-879, 816-819). Kills are unchanged: only `tree_to_reap` selects them (start time plus parent link, ties excluded) with the identity re-check at kill time; the new F27-2 `told` rule only affects reporting, never a kill; `met_root`/`look` never terminate. The one residual remains still-open **F29-1** (prior, outside this diff): `Process32FirstW` failing makes `toolhelp_table` return Ok(empty) (proc.rs:1294, Ok(out) at 1336), so a deadline sweep meets nobody and confirms an empty stop while the root's children run. This round fixed the sibling cases - `Process32NextW` mid-table error now Err (proc.rs:1322-1329) and Linux readdir error now Err (proc.rs:1647-1651) - but not F29-1's first-entry path. Implement it before the release ships.

**2. Hang, seconds longer, needless not-confirmed?** No. A successful stop does one extra look and exits: terminated processes read as gone (Windows: exit FILETIME set -> `process_start_iso` None, proc.rs:1559-1565; Linux: zombie state Z -> None, proc.rs:1791), so the first look is empty; `_held` (bounded.rs:806) keeps the root listed in the table but cannot make `look` say alive. The new not-confirmed sources are genuinely uncertain states and the safe direction: OpenProcess failures other than 87 now unread (proc.rs:1546-1548), an unreadable table is now an error. The +3 s LEAVE_WAIT is paid only when something is genuinely left. Other new costs are bounded and conservative: a failed root-handle query is no longer "exited" (ECHILD only, Unix, subprocess.rs:1204, 1214 - worst case the pre-existing 3 s poll plus not-confirmed); `ScanChildren::stop`'s look shares the pre-existing REAP_WAIT (5 s) budget. Every wait is deadline-bounded; no hang.

**3. Any CHANGELOG sentence untrue?** None found: 100 ms / Linux two seconds matches `SPAWN_SLACK_MS` (bounded.rs:50, whose comment gives the same btime rationale); "five looks" matches `SWEEP_ROUNDS` (bounded.rs:41); the stay-on-the-list sentence matches `look`/`Left`/`met_root`; the clock-set sentence matches Linux `terminate_started`'s guard (proc.rs:1707-1715, a shifted btime makes every re-read mismatch and the kill is skipped - left running); ties and orphans are reported via `born_with` -> doubtful -> `unreadable_below` (bounded.rs:255-258, 274-279). The updated fixtures in old tests (future timestamps) preserve the old classifications under the new `told` rule - consistent, not evasive.

**Prior finding:** F29-1 still-open (see Q1).

**Not read:** `descendant_tree`, `left_alive`, `kill_spared_pids`, `own_line`, `process_started`, `same_start_time`, `start_of_listed`, panel/run.rs context, test helpers (`run_tables*`, `fake_rules`), and the rest of the CHANGELOG entry; nothing was executed (no shell in this consultation).

## Requested checks
- RC1: (workspace-write, ~30 min, Windows) add a temporary test hook that makes `nt_process_table` fail and `Process32FirstW` return 0 with a last error other than 18, call `enumerate_processes`, and assert `Err` - settles F29-1 (proc.rs:1294/1336).
- RC2: (read-only, ~10 min, Windows) `cargo test -p c3 --lib` - confirms the brief's claim of 1299 passing with the new rules in place.

---

### Findings

_(none)_

### Prior findings

- F29-1 - still-open - proc.rs:1294 and 1336: a failing Process32FirstW still yields Ok(empty); round 9 added the read-to-end error only for Process32NextW (1322-1329) and the Linux readdir loop (1647-1651), so the claim is unchanged in this diff.

## Verdict: ACCEPT

Round 9's change is correct and strictly conservative in every path I traced (no new false-confirm, no new foreign kill, no new latency in the success path); the only false-confirm residual is the pre-existing tracked F29-1, which is unchanged by this diff and should be implemented before the release ships.

### Blockers

_(none)_

### Unproven scenarios

- That OpenProcess for a nonexistent pid always fails with ERROR_INVALID_PARAMETER (87) on all supported Windows versions - any other constant error would move nonexistent pids from gone to unread (needless not-confirmed, safe direction), verified only against documented behavior.
- That /proc/stat btime shifts when the clock is stepped (kernel behavior), which the new CHANGELOG sentence and the Linux clock-set limit rest on.
- CI results for Linux and the command tests on this commit (not runnable here).
- Behavior under a real NtQuerySystemInformation failure followed by a Toolhelp first-entry error (F29-1's trigger) - never exercised.

### First-run checklist (observable)

_(none)_

---

## Original reply (prose, before format repair)

{"schema_version":"1","verdict":"ACCEPT","verdict_reason":"Round 9's change is correct and strictly conservative in every path I traced (no new false-confirm, no new foreign kill, no new latency in the success path); the only false-confirm residual is the pre-existing tracked F29-1, which is unchanged by this diff and should be implemented before the release ships.","reply_markdown":"# Round 9 diff review (f93ebc7...HEAD)\n\n**1. A met process left running while the stop says \"confirmed\", or a foreign kill?** No new one in this diff. The rule holds by construction: `look` asks every entry of `Sweep.tree` and every `unknown` once, by its own start time (bounded.rs:396-421); only `identity_at` -> Gone takes an entry off; the attempt to end and failed reads never do (`ended` comes only from table/identity reads, bounded.rs:571, 650-667); `Left::once` keeps every pid on exactly one list (bounded.rs:384-389); `look_until` stops only when alive and unread are empty (bounded.rs:424-431), and `incomplete` reports alive, unread and unsure (bounded.rs:894-898). `stop_held_tree` now looks at the child itself (`met_root`, bounded.rs:869-879, 816-819). Kills are unchanged: only `tree_to_reap` selects them (start time plus parent link, ties excluded) with the identity re-check at kill time; the new F27-2 `told` rule only affects reporting, never a kill; `met_root`/`look` never terminate. The one residual remains still-open **F29-1** (prior, outside this diff): `Process32FirstW` failing makes `toolhelp_table` return Ok(empty) (proc.rs:1294, Ok(out) at 1336), so a deadline sweep meets nobody and confirms an empty stop while the root's children run. This round fixed the sibling cases - `Process32NextW` mid-table error now Err (proc.rs:1322-1329) and Linux readdir error now Err (proc.rs:1647-1651) - but not F29-1's first-entry path. Implement it before the release ships.\n\n**2. Hang, seconds longer, needless not-confirmed?** No. A successful stop does one extra look and exits: terminated processes read as gone (Windows: exit FILETIME set -> `process_start_iso` None, proc.rs:1559-1565; Linux: zombie state Z -> None, proc.rs:1791), so the first look is empty; `_held` (bounded.rs:806) keeps the root listed in the table but cannot make `look` say alive. The new not-confirmed sources are genuinely uncertain states and the safe direction: OpenProcess failures other than 87 now unread (proc.rs:1546-1548), an unreadable table is now an error. The +3 s LEAVE_WAIT is paid only when something is genuinely left. Other new costs are bounded and conservative: a failed root-handle query is no longer \"exited\" (ECHILD only, Unix, subprocess.rs:1204, 1214 - worst case the pre-existing 3 s poll plus not-confirmed); `ScanChildren::stop`'s look shares the pre-existing REAP_WAIT (5 s) budget. Every wait is deadline-bounded; no hang.\n\n**3. Any CHANGELOG sentence untrue?** None found: 100 ms / Linux two seconds matches `SPAWN_SLACK_MS` (bounded.rs:50, whose comment gives the same btime rationale); \"five looks\" matches `SWEEP_ROUNDS` (bounded.rs:41); the stay-on-the-list sentence matches `look`/`Left`/`met_root`; the clock-set sentence matches Linux `terminate_started`'s guard (proc.rs:1707-1715, a shifted btime makes every re-read mismatch and the kill is skipped - left running); ties and orphans are reported via `born_with` -> doubtful -> `unreadable_below` (bounded.rs:255-258, 274-279). The updated fixtures in old tests (future timestamps) preserve the old classifications under the new `told` rule - consistent, not evasive.\n\n**Prior finding:** F29-1 still-open (see Q1).\n\n**Not read:** `descendant_tree`, `left_alive`, `kill_spared_pids`, `own_line`, `process_started`, `same_start_time`, `start_of_listed`, panel/run.rs context, test helpers (`run_tables*`, `fake_rules`), and the rest of the CHANGELOG entry; nothing was executed (no shell in this consultation).\n\n## Requested checks\n- RC1: (workspace-write, ~30 min, Windows) add a temporary test hook that makes `nt_process_table` fail and `Process32FirstW` return 0 with a last error other than 18, call `enumerate_processes`, and assert `Err` - settles F29-1 (proc.rs:1294/1336).\n- RC2: (read-only, ~10 min, Windows) `cargo test -p c3 --lib` - confirms the brief's claim of 1299 passing with the new rules in place."],"findings":[],"prior_findings":[{"id":"F29-1","status":"still-open","note":"proc.rs:1294 and 1336: a failing Process32FirstW still yields Ok(empty); round 9 added the read-to-end error only for Process32NextW (1322-1329) and the Linux readdir loop (1647-1651), so the claim is unchanged in this diff."}],"unproven":["That OpenProcess for a nonexistent pid always fails with ERROR_INVALID_PARAMETER (87) on all supported Windows versions - any other constant error would move nonexistent pids from gone to unread (needless not-confirmed, safe direction), verified only against documented behavior.","That /proc/stat btime shifts when the clock is stepped (kernel behavior), which the new CHANGELOG sentence and the Linux clock-set limit rest on.","CI results for Linux and the command tests on this commit (not runnable here).","Behavior under a real NtQuerySystemInformation failure followed by a Toolhelp first-entry error (F29-1's trigger) - never exercised."],"first_run_checklist":[]}
