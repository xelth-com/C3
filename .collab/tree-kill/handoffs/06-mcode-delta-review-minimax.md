# Handoff 06 - MiniMax (mcode): delta-review-minimax

Date: 2026-12-16 17:22 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (env MINIMAX_API_KEY set).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: 5bb726ea-1e5f-4b2d-9561-011af623c466.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-b8f9512ec1ad4379b93002beb83fb63d` of HEAD 2026313fa00fd1857302b51c0219b6d90cf806fc (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage minimax :: MiniMax-M4 in this task's ledger; other lineage(s): grok :: grok-4.7 [grok], meta :: muse-spark-1.3-contributor [muse]). Result thread: `mvs_39acee6cf255416f8c0fdab809def82f` (source: events).
Brief: `.collab/tree-kill/handoffs/04-claude-diff-review-2.md` (sha256 5767c5d566aa). Reviewed: 2026313, base 2026313fa00fd1857302b51c0219b6d90cf806fc, tree sha256 3dbce12d6cfd, 0 changed files.
Bridge outcome: usable reply. Wall time: 618.8 s. Tokens: in 65003 (cached 945580), out 40026, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The sweep's pid-reuse bounds are sound for processes the sweep itself took, but three gaps remain: callers that do not hold the pid can still terminate a foreign tree, and two sequences leave a survivor while KillCheck.confirmed is true. Findings: 0 blocker, 4 major, 1 minor, 0 note (F06-1..F06-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-mcode-delta-review-minimax.reply.json`.
Raw event stream: `handoffs/06-mcode-delta-review-minimax.events.jsonl`.
Verbatim reply follows.

---

**Verdict: HOLD.** The new bounds (`left_at`, `next_start`, held handles) are right for processes the sweep itself took. Three gaps remain.

**Q1 — can a process that is not ours be terminated?**
Yes, where the pid is not held. `stop_tree` (`crates/c3/src/bounded.rs:398`) documents that the caller still holds the pid, but two callers only *saw* it: `Reapers::drop` (`crates/c3-cli/tests/kill_record_durable.rs:662`) and `wave9_consilium.rs:154` (finding #4). `process_started(pid) == Some(started)` is check-then-act; a pid given out again in between passes `listed_start` — the new owner started *after* `started`, so the `started - 100 ms` test cannot reject it — is terminated by `terminate_started`, and its children are swept. Inside the sweep the bounds hold for `taken` processes, but the **root's** `StartedChild` never gets a `left_at`, and `stop_tree` holds nothing when `listed_start` returns `None` (bounded.rs:404); that is safe today only because every production caller keeps a `Child`. Finding #1 is the quiet variant: a row whose start time cannot be read is indistinguishable from an absent row, so `stop_tree` terminates nothing at all, root included, while the registration-failure record says the process was stopped.

**Q2 — Windows, something of ours alive with `confirmed` true?**
Two sequences. (a) A middle parent that exits *before* the kill's first table read is never in `taken`, and the walk starts only from the root and from taken pids; its subtree keeps naming the dead ppid, is never reached, and appears in neither `descendants` nor `stopped`, so `check.confirmed` stays true (finding #2). Not a regression — `taskkill /T` walks from a live root too — but it is not in the known limits and the CHANGELOG's claim that a stop now finds what a process started in its last moment overstates it. (b) A row whose start time cannot be read is skipped by `tree_to_reap` in *every* round, and `descendant_tree`'s unknown extension covers only the first table and only rows whose parent is the root or a known pid (`subprocess.rs:1148`); such a process appearing after the first read, or below another unreadable row, is neither killed nor reported (finding #3).

**Q3 — is 100 ms too little?**
Not for the ordering it is meant for: `launch`/`spawned_at` are read before `spawn()` in every caller (`subprocess.rs:753`, `panel/run.rs:2281`, `claude_auth.rs`), and a child's creation stamp is never earlier than its parent's, so descendants stay above `spawned_at - 100 ms`; 2 s on Linux covers the whole-second `btime`. It is too *generous* where the pid is not held (finding #4), and irrelevant when the root is listed — `start` then comes from the table.

**Not read:** `bounded.rs`/`proc.rs` outside the hunks and the lines quoted, the Linux enumerate fallback, and no command was run (no shell in this consultation).

## Requested checks
- **RC1** (findings #1, #3) — repo root, workspace-write, ≤20 min: add unit tests to `crates/c3/src/bounded.rs` and `engines/subprocess.rs` — a `stop_tree` table whose root row has `created: None`, and a sweep whose round 2 lists a row with `created: None` — then `cargo test -p c3 --lib bounded:: subprocess::`. Settled when the root is (or is not) terminated and `confirmed` is false.
- **RC2** (finding #2) — repo root, workspace-write, ≤20 min: a `sweep_rounds` test whose first read lacks the middle parent while a grandchild names it; `cargo test -p c3 --lib bounded::`. Settled when the grandchild is (or is not) in `terminated`.
- **RC3** (finding #4) — repo root, read-only, 1 min: `grep -rn "kill_tree_by_pid\|stop_tree(" crates --include=*.rs`. Settled when every caller that passes a pid without holding a `Child` is listed.


---

### Findings

- **F06-1** [major] `crates/c3/src/bounded.rs:404`, `crates/c3/src/bounded.rs:417`, `crates/c3/src/consult/orchestrate/mod.rs:4743` - stop_tree never terminates the root when the process table lists it without a readable start time, because listed_start cannot tell such a row from an absent one; on the registration-failure path nothing else kills the root, so a process C3 started keeps running while the record says it was stopped. Trigger: A kill_tree_by_pid call (registration failure) where the root's row has created: None — Windows toolhelp fallback or access-denied start time, Linux unreadable /proc/<pid>/stat — or where the table cannot be read and process_started returns None. Evidence: read-code: listed_start computes at = row.created (None both for an absent row and for a row without a start time) and stop_tree calls terminate_started only when root is Some; the root's pid is in `seen`, so the sweep never takes it either.; read-code: the callback calls kill_tree_by_pid(child_pid, started) and writes the note that the engine process was stopped; no child.kill() follows on that path. Verify: Unit test: call listed_start/stop_tree with Ok(vec![ScanProc{pid, ppid, created: None, ..}]) and observe that the root is not terminated. Remedy: Give listed_start a third answer (Listed(at) / Absent / Unreadable) and, for Unreadable, terminate the root through the caller's handle or return an explicitly unconfirmed stop instead of silently doing nothing.
- **F06-2** [major] `crates/c3/src/bounded.rs:133`, `crates/c3/src/engines/subprocess.rs:1240`, `crates/c3/src/engines/subprocess.rs:1282` - A middle parent that exits before the kill's first table read hides its whole subtree: the walk starts only from the root and from processes the sweep took, so the orphan that still names the dead ppid is never reached, never listed in descendants or stopped, and the kill can report KillCheck.confirmed while it lives. Trigger: root -> short-lived shim -> helper, where the shim exits before table_before_kill() — the gh.cmd/ping case the removed comment in kill_tree_by_pid describes. Evidence: read-code: tree_to_reap expands only from roots and from rows it took in this table; a row whose ppid is absent from the table is unreachable.; read-code: stopped comes from the sweep and descendants from the first table; confirmed is false only for unknown, !finished, denied or alive — a survivor in neither list leaves confirmed true. Verify: Unit test in sweep_rounds: first read lists the root only, second read lists a row whose ppid is the gone middle parent; observe whether it is terminated and whether finished stays true. Remedy: Remember the ppid-closure of the first table (pids reachable by parent links) and, in later rounds, also take rows whose ppid is one of those pids and that started at or after the root; otherwise state the limit in the CHANGELOG and do not claim confirmed when the first table's closure was cut.
- **F06-3** [major] `crates/c3/src/bounded.rs:143`, `crates/c3/src/engines/subprocess.rs:1148`, `crates/c3/src/engines/subprocess.rs:1272` - A process whose start time cannot be read is invisible to both the kill and the confirmation after the first read: tree_to_reap skips every row with created: None in every round, and descendant_tree's unknown extension covers only the first table and only rows whose parent is the root or a known pid, so such a process can survive a confirmed kill. Trigger: A helper of the tree that appears after the first table read, or that sits below another unreadable row, on a host where its start time is denied (Windows OpenProcess access denied, Linux unreadable stat). Evidence: read-code: `let Some(created) = p.created else { continue };` skips unreadable rows in the roots loop and again in the frontier loop, so they are never taken, never in `taken`, never in sweep.terminated.; read-code: the unknown extension filters on the passed-in first table and on `p.ppid == root || known contains p.ppid`; rows of later rounds and rows below an unreadable row are not listed. Verify: Unit test: a two-round sweep whose second table adds a row with created: None under a taken pid; observe that it is neither terminated nor reported and that finished is true. Remedy: Carry unreadable rows through the sweep as `unknown` (report them, never kill them), and extend the unknown list in every round, not only from the first table; then treat any unknown row under a taken pid as unverified.
- **F06-4** [major] `crates/c3-cli/tests/kill_record_durable.rs:662`, `crates/c3-cli/tests/wave9_consilium.rs:154`, `crates/c3/src/bounded.rs:398` - Callers that do not hold the pid can terminate a foreign tree: process_started(pid) == Some(started) followed by kill_tree_by_pid is check-then-act, and a pid given out again in between passes listed_start (the new owner started after `started`), is terminated by terminate_started, and has its children swept. Trigger: The test reapers (Reapers::drop, wave9_consilium) on a busy CI runner: the recorded process exits and its pid is reused between the check and stop_tree's table read. Evidence: read-code: add() stores (pid, started) with no Child handle; drop() compares process_started(pid) with started and then calls kill_tree_by_pid(pid, started).; read-code: stop_tree documents that the caller still holds the pid or has just seen that process run; listed_start rejects only a start older than started - SPAWN_SLACK_MS, so a later foreign process is accepted as the root. Verify: Run the kill-record tests under a pid-reuse stress (spawn and reap processes until the recorded pid is recycled between the check and the kill) and observe whether a foreign tree is terminated; RC3 lists all such callers. Remedy: Make stop_tree verify the root's identity itself: terminate only when the table's start equals `started` when that is known, and refuse (nothing killed) when the listed start is later than `started`; or have the test helpers keep the Child handle and pass the real start.
- **F06-5** [minor] `crates/c3/src/engines/subprocess.rs:1294` - When stop_descendants refuses the root as another process's (listed_start Err) it returns (empty, false), and kill_tree_checked reports the generic reason about new processes or an unreadable table, so the record names neither the real cause nor that the descendants were not stopped. Trigger: A checked kill where the root's listed start is older than spawned_at - slack. Evidence: read-code: the early return of stop_descendants is folded into `!finished`, whose why string is the generic one. Verify: Unit test: stop_descendants with a root older than its spawn inside kill_tree_checked and inspect check.why. Remedy: Return a distinct reason from stop_descendants (root is another process's) and surface it in check.why.

### Prior findings

_(none)_

## Verdict: HOLD

The sweep's pid-reuse bounds are sound for processes the sweep itself took, but three gaps remain: callers that do not hold the pid can still terminate a foreign tree, and two sequences leave a survivor while KillCheck.confirmed is true.

### Blockers

_(none)_

### Unproven scenarios

- Nothing was executed: no shell in this consultation, so no test, clippy or live kill was run; all claims rest on reading the patch and the current files.
- The Windows handle semantics (pid not reused while HeldProcess is open) and the Linux pid-reuse timing were not observed live.
- The Linux enumerate fallback and the toolhelp reader were not read in full; the created: None triggers for finding #1 are inferred from the readers' comments and the two creation-time call sites.
- Whether a production caller can lose the pid between its check and stop_tree (finding #4) was verified only for the two test callers and the three production call sites named in the patch.

### First-run checklist (observable)

- [ ] A checked kill of a root whose middle parent already exited reports confirmed: false, or the orphan is listed as terminated/unverified.
- [ ] A kill on a host where the root's start time is unreadable either terminates the root or reports not confirmed — never a record that says it was stopped.
- [ ] No pid is terminated in a run where the recorded process exited and its pid was recycled before the stop (RC3 callers).
