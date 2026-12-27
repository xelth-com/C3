# Handoff 09 - MiniMax (mcode): delta-review-2-minimax

Date: 2026-12-17 01:25 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (env MINIMAX_API_KEY set).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: a12da47b-e8e5-4960-acc9-63fb55c2b3c3.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-d6c04bb609294a5bad11d36bd69e9b33` of HEAD 477bd2f836cf7c5dd40acd06483708497756352b (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage minimax :: MiniMax-M4 in this task's ledger; other lineage(s): grok :: grok-4.7 [grok], meta :: muse-spark-1.3-contributor [muse], zai :: GLM-5.4 [zcode], openai :: gpt-6.3-astra). Result thread: `mvs_b2f0faf1ae074c489a75b49fbda6791e` (source: events).
Brief: `.collab/release-0.2.23/handoffs/07-claude-delta-review-2.md` (sha256 6c8fbbef8cb4). Reviewed: 477bd2f, base 477bd2f836cf7c5dd40acd06483708497756352b, tree sha256 d8581eff2af9, 0 changed files.
Bridge outcome: usable reply. Wall time: 697.8 s. Tokens: in 69033 (cached 1142528), out 44691, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The stale-parent rule only ever reports (never terminates), the roots stay pid-pinned, and every wait is bounded; I found no blocker or major, only minor and note items. Findings: 0 blocker, 0 major, 3 minor, 3 note (F09-1..F09-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/09-mcode-delta-review-2-minimax.reply.json`.
Raw event stream: `handoffs/09-mcode-delta-review-2-minimax.events.jsonl`.
Verbatim reply follows.

---

## 1. A foreign process terminated / one of ours running while "confirmed"

Not in the sweep. The stale branch (`crates/c3/src/bounded.rs:399-411`) drops the parent from `all` and sends everything naming it to `doubtful` -> `unreadable_below` -> `unknown`; the start-time bounds (`c >= k.created`, `c < next_start`) only narrow what is reported. Roots stay safe because their pids are pinned: `stop()` drains `running` into a local that outlives the sweep, `wait_registered` moves exited children into `g.exited` (bounded.rs:893), and `kill_tree_checked` kills the root without reaping before `stop_descendants` (subprocess.rs:1239-1244).

One widening: `stop_held_tree` (bounded.rs:600-603) — the `Err(())` arm (table says the pid's process started before the spawn) now calls `terminate_pid(pid)` with no identity check, where before it killed nothing. That is right only while the caller holds the pid. All three callers pass a live, unreaped `Child` (claude_auth.rs:224, panel/run.rs:2606, orchestrate/mod.rs:4739), so I could not build a foreign kill, but the invariant is a comment and `terminate_pid`'s contract says callers check identity first (finding #1).

Silent "confirmed while ours runs": only the accepted limits. A helper whose parent ended before C3 looked is still neither found nor reported on Windows — its parent is not in `taken`, so nothing is doubtful.

## 2. Ordinary stop: "not confirmed" or a hang

No hang: 5 x 50 ms + REAP_WAIT 5 s + WORKER_GRACE 1.5 s; `kill_tree_checked` 60 x 50 ms + 10 s + 3 s. An exited child with a kept handle is not read as alive (`process_start_iso` returns `None` once the exit FILETIME is set, proc.rs:1530-1536), and a terminated, held descendant is not re-taken (`seen` starts with every pid of `all`), so `finished` is still reached.

Three new sources of "not confirmed" in an ordinary run:

- a descendant that ends by itself between the read and its termination and has a child forked after that read — reported and left running (wanted);
- the fallback table: `start_of_listed` blanks every start time younger than the list read by 50 ms (proc.rs:41-47), which is exactly `SWEEP_PAUSE` — a helper forked right after a round's read is unreadable in the next read, reported, not terminated (finding #2);
- an unverified helper that ends and whose pid is reused: everything below the new holder becomes doubtful (bounded.rs:431-435) — noise about foreign pids, no kill (finding #3).

## 3. Kept handles

Exit code: unchanged — `try_wait` returns the status before the `Child` moves to `exited`. Pipes: `stdout`/`stderr` are `take()`n before registration (bounded.rs:848-849) and `stdin` is null, so a retained `Child` owns no pipe. Waits: `stop()` polls only the children it drained, and a terminated process reads as Gone, so the 5 s survivor loop does not stall. Lifetime: `exited` is never pruned — one handle and one pinned pid per registered child until the set drops; every set in the tree is per run (`within`, ci_check.rs:1420, hook/mod.rs:1176), so growth is bounded by one run's children (finding #4). Side effect: `reaped_at` stays `None` on Windows, so `stop()`'s reaped-group filter (bounded.rs:521) is empty there — a no-op on Windows anyway.

## 4. Sentences

None untrue. "Waits ten seconds now and says that it still runs" matches panel/run.rs:1258 and claude_auth.rs:808; the compat sentence matches `member_lab_in` (plan.rs:1226-1230); the plugin reference's `claude`-on-a-vendor's-endpoint rule matches `named == "anthropic" -> host_lab`. One imprecision: the CHANGELOG's "So is a process that names a parent which had ended by itself before C3 could hold it" is Windows-only in code (`stale_parents: cfg!(windows)`, bounded.rs:331); on Linux such a process is still terminated (finding #5).

Not read: the Linux `/proc` group net in full, `nt_process_table`, the findings-tool hunks beyond `apply_change`; nothing was run.

## Requested checks

- **RC1** (findings #2, #4) — repo root, workspace-write: add a temporary Windows test that runs a child which exits and is reaped through a `ScanChildren`, then calls `stop()` and prints the `StopReport`; expect `finished == true` and empty `survivors`/`unknown`. Budget: one test run, ~2 min.
- **RC2** (finding #2) — repo root, workspace-write: force `enumerate_processes` onto `toolhelp_table()` and stop a tree that forks every 20 ms; observe whether a helper forked <50 ms before a read is reported "could not be checked". Budget: ~5 min.
- **RC3** (finding #1) — repo root, read-only: run the orchestrate registration-failure path with `CODEX_CONSULT_TEST_REGISTER_FAIL=1` on Windows and confirm only the spawned pid is terminated. Budget: ~5 min.

---

### Findings

- **F09-1** [minor] `crates/c3/src/bounded.rs:600`, `crates/c3/src/liveness/proc.rs:152` - stop_held_tree's Err arm (table start time older than the spawn) now calls terminate_pid with no identity check, so a pid the caller does not really hold is terminated on a guess. Trigger: A caller passes a pid whose Child was already reaped (pid free), and the pid's present holder started before spawned_at; listed_start returns Err and terminate_pid kills it. Evidence: read-code: `Ok(None) | Err(()) => { terminate_pid(pid); None }` replaced the old `Err(()) => None` arm that killed nothing.; read-code: terminate_pid's doc still says 'Callers check its identity first ... a pid is never killed on a guess'.; read-code: All three callers hold a live, unreaped Child at the call, so I found no concrete foreign kill. Verify: Grep every caller of kill_tree_by_pid / stop_held_tree and check whether its Child can have been waited before the call (e.g. the orchestrate fail-closed path after the owning turn ended). Remedy: Pass the caller's Child (or a handle) into stop_held_tree and terminate through it in the Err arm, or keep the old behaviour for Err and only kill when a handle proves the pid.
- **F09-2** [minor] `crates/c3/src/liveness/proc.rs:46`, `crates/c3/src/bounded.rs:44` - On the fallback (Toolhelp) table every process started within 50 ms of the snapshot is listed without a start time, so it is never terminated and is reported; 50 ms is exactly SWEEP_PAUSE, so a helper forked just after a round's read is systematically unreadable in the next read. Trigger: nt_process_table() fails (enumerate_processes falls back) and a helper of the stopped tree starts less than 50 ms before a sweep round's read. Evidence: read-code: start_of_listed keeps a start time only when created < list_read_after - 50 ms; toolhelp_table applies it to every row.; read-code: SWEEP_PAUSE is 50 ms and live_table keeps such rows (created None, process_start_iso Some), so they land in unknown via unreadable_below. Verify: Run RC2: force the fallback table and stop a tree that forks every 20 ms; observe whether the stop reports 'could not be checked' for a young helper. Remedy: Read the creation time of young rows through a handle opened at snapshot time (or re-read them in the same round) instead of blanking them; keep the F02-2 guard only for rows whose pid cannot be tied to the snapshot.
- **F09-3** [note] `crates/c3/src/bounded.rs:431` - An unverified helper that ends and whose pid is then given to another process makes everything below the new holder doubtful, so an ordinary stop can report 'not confirmed' with pids of a foreign tree. Trigger: Windows: a process with an unreadable start time under the stopped tree ends by itself; another process takes its pid and has children. Evidence: read-code: doubtful is extended with every unknown pid that is no longer listed (or still the same unknown row), and unreadable_below reports all rows below a doubtful pid regardless of start time. Verify: Drive sweep_rounds with fake_rules(true) over tables where an unknown pid disappears and a foreign process with children holds it; check the reported unknown list. Remedy: Bound the doubtful rows below a vanished unknown pid by the pid's present holder start time (as the stale-parent branch does), so a foreign subtree is not reported.
- **F09-4** [note] `crates/c3/src/bounded.rs:89`, `crates/c3/src/bounded.rs:893`, `crates/c3/src/bounded.rs:521` - ScanChildrenInner.exited is never pruned, so every registered child that exits keeps one process handle and one pinned pid until the set is dropped; on Windows reaped_at is never set for such children, which makes stop()'s 'kill the group of a reaped child' filter permanently empty there. Trigger: A single ScanChildren that runs many registered children (a long ci_check or hook run). Evidence: read-code: exited is only pushed to; mark_reaped is now cfg(not(windows)) in wait_registered, and stop()'s filter over reaped_at.is_some() is therefore empty on Windows (kill_group is a no-op there anyway).; read-code: Every set in the tree is created per run, so growth is bounded by one run's children. Verify: Run RC1 and, in the same test, print g.exited.len() after a run of 200 registered children. Remedy: Prune exited handles once a stop has run (or cap the vec), and document that on Windows reaped_at stays None by design.
- **F09-5** [minor] `CHANGELOG.md` - The CHANGELOG sentence 'So is a process that names a parent which had ended by itself before C3 could hold it' reads as platform-independent, but the rule exists only on Windows. Trigger: A reader on Linux expects such a process to be reported; the code still terminates it there (stale_parents is false). Evidence: read-code: SweepRules::new sets stale_parents: cfg!(windows); the stale branch is skipped on Linux.; read-code: The added sentence has no 'on Windows' qualifier, unlike the known-limits sentences next to it. Verify: Re-read the 0.2.23 CHANGELOG paragraph against SweepRules::new. Remedy: Add 'on Windows' to that sentence (and to the README bullet if it is meant to describe the same rule).
- **F09-6** [note] `crates/c3/src/bounded.rs:449` - A taken process that became a stale parent is still re-terminated in every later round via same()/terminate, so the only guard against a reused pid is start-time equality, which the kernel stamps with its last clock tick (~16 ms). Trigger: Windows: a taken process starts and ends within one clock tick and another process gets its pid within the same tick. Evidence: read-code: The stale branch skips only the parent role; the terminate loop still calls same(k.pid, k.created) and terminate for every taken entry in every round.; read-code: terminate_started re-reads the creation time through the terminating handle, so a different start time protects the new holder. Verify: Drive sweep_rounds with a fake table in which a stale pid's new holder has exactly the same created value; check whether it is terminated. Remedy: Skip the terminate call for entries already marked stale (left_at set, no handle), since their children are reported instead.

### Prior findings

_(none)_

## Verdict: ACCEPT

The stale-parent rule only ever reports (never terminates), the roots stay pid-pinned, and every wait is bounded; I found no blocker or major, only minor and note items.

### Blockers

_(none)_

### Unproven scenarios

- No command was run: all claims rest on reading the patch and the current sources.
- Whether NtQuerySystemInformation lists a terminated process whose handle is still open (I assumed it does not; the Toolhelp fallback drops it through live_table).
- The Linux /proc process-group net in stop() was not read in full, so the Linux side of the stale-parent rule is judged from stale_parents: false and the existing docs.
- The findings-tool and MCP hunks were read only far enough to check the CHANGELOG sentences about them.
- Runtime behaviour of the fallback table on a real Windows host (RC2).

### First-run checklist (observable)

_(none)_
