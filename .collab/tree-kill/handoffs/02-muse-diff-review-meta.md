# Handoff 02 - Meta Muse (muse): diff-review-meta

Date: 2026-12-16 16:35 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.0-R11039.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.0-R11039.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 74c4c965-481c-4822-900d-c56537d439b5.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-5c015100918f474a80c4d3ba117c991c.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27f7b-941d-74e2-94f4-f150bf359332` (source: events).
Brief: `.collab/tree-kill/handoffs/01-claude-diff-review.md` (sha256 43f039e45132). Reviewed: 58a731c, base 58a731c1f1b87abd1c3fe7615d9987df578d191e, tree sha256 eb5dfef712b2, 0 changed files.
Bridge outcome: usable reply. Wall time: 193.3 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\coordinator-model\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Blind root kill, missing root-identity check, and false-confirmed paths must be fixed before acceptance. Findings: 2 blocker, 3 major, 1 minor, 0 note (F02-1..F02-6, tracked in `findings.json`). Structured reply: `handoffs/02-muse-diff-review-meta.reply.json`.
Raw event stream: `handoffs/02-muse-diff-review-meta.events.jsonl`.
Verbatim reply follows.

---

## Verdict: HOLD — root kill and root-identity gaps break invariant 1, Linux equality and reaped_at gaps risk false confirmed

### 1. Only own tree is killed, never C3/ancestors
Not met. `stop_tree` kills the root by pid with no start check, and `stop_descendants` trusts any listed row for that pid without comparing it to `spawned_at`. A reused pid can therefore kill a foreign root and sweep its subtree. `own_line` helps only when the table lists C3.

### 2. Own tree is still stopped whole
At risk. Children forked while the stop runs can be cut off by the `reaped_at=now` stamp on a parent that is still alive, and `Utc::now()` callers narrow the fallback window to kill-time-minus-2s when the root is missing. Both leave orphans.

### 3. Confirmed only when nothing is left
At risk. Linux exact-equality `still_same` can filter a live pid from `live`, ending the sweep as `finished`; the `reaped_at` cutoff has the same false-finished shape. Spared-pid filtering has a similar hole.

### 4. No kill without a record
Kept in the checked path (`Lost` leaves the tree alive). `stop_tree`/`kill_tree_by_pid` has no record concept by design; its danger is finding 1, not recording.

### 5. Nothing waits without a limit
Caller waits are bounded (`READERS_WAIT`, sweep rounds, reap wait). The probe fix bounds the caller but leaks the blocked reader threads themselves.

### Look-hardest points
- Root start vs `spawned_at`: no comparison when listed exists; slack only applies when missing.
- Exited-but-held root: held case is safe, unheld callers are not.
- `reaped_at` from earlier rounds actively excludes later forks of live parents.
- `Utc::now()` callers violate the spawn-instant contract.
- Linux zombies/precision: exact equality replaces the old tick tolerance.
- Former whole-tree kills can now leave survivors while reporting confirmed via the two false-finished paths above.

## Requested checks
- RC1: read-only — grep all `kill_tree_by_pid` call sites, record which spawn instant each could pass and whether the pid is held. Budget: 30 min.
- RC2: read-only — Linux: compare two successive `process_start_iso` reads for one pid across ticks; observe whether exact equality holds. Budget: 30 min.
- RC3: read-only — fake-sweep where `terminate` is a no-op and a child appears after `reaped_at`; observe whether it is swept and whether `finished` is set. Budget: 30 min.

---

### Findings

- **F02-1** [blocker] `crates/c3/src/bounded.rs:365` - bounded::stop_tree kills the root with terminate_pid (pid only) before any start-time check, so a reused pid kills a foreign process. Trigger: Root exited and its pid was reused before stop_tree runs (unheld callers: detached kill, Reaper drop, registration-failure race). Evidence: read-code: stop_tree reads the table then calls terminate_pid(pid) unconditionally; terminate_pid only skips pid 0 and self.; read-code: terminate_pid is documented as best-effort pid kill with no identity check; checked variant is terminate_started. Verify: Inspect stop_tree and terminate_pid; test a reused-pid case where listed start differs from spawned_at. Remedy: Verify the root first (listed start vs spawned_at, still_same) and kill it with terminate_started; skip when identity is unknown.
- **F02-2** [blocker] `crates/c3/src/bounded.rs:382` - stop_descendants trusts any table row with the root pid as the root, never comparing listed start against spawned_at, so a pid reuser's whole subtree is taken as ours. Trigger: Root exited, pid reused by a foreign process whose start is before or after spawned_at; table lists the foreign start. Evidence: read-code: listed is taken from the pre-kill table and used as start with no spawned_at/slack comparison; start falls back to spawned_at-2s only when listed is missing.; read-code: tree_to_reap uses r.start when present, ignoring spawned_at entirely for a listed root. Verify: Unit test with listed start older/newer than spawned_at; confirm empty tree and unfinished kill. Remedy: Reject a listed root whose start is earlier than spawned_at minus slack or later than a small future tolerance (treat as gone: empty tree, not confirmed).
- **F02-3** [major] `crates/c3/src/bounded.rs:106`, `crates/c3/src/liveness/proc.rs` - On Linux still_same and terminate_started use exact DateTime equality, but start times quantize (~10ms/btime seconds), so a live descendant can read as not-same, be filtered from live, and the kill still reports confirmed. Trigger: Linux descendant whose two successive start reads differ by <10ms or cross a btime-second boundary during a sweep. Evidence: read-code: still_same is start_of(pid) == Some(created) with no tolerance; same_start_time's 10ms tolerance exists elsewhere but is unused here.; read-code: Unix terminate_started re-reads start and requires s == created exactly before kill.; read-code: sweep filters live by same() and sets finished when live is empty, so an equality miss looks like nothing left. Verify: Linux test that reads one pid twice across ticks and asserts still_same holds; kill test with jittered table times. Remedy: Reuse the established start-time comparison with tick tolerance for same/terminate decisions on non-Windows, or normalize both sides to the same quantization.
- **F02-4** [major] `crates/c3/src/bounded.rs:241` - Every terminated pid is re-registered with reaped_at=now, and tree_to_reap then excludes its children created after that instant, so children forked while a still-alive parent keeps running are never swept yet finished can be true. Trigger: Parent survives terminate (or forks during the 50ms pause) and spawns a child after its reaped_at stamp while the sweep continues. Evidence: read-code: sweep pushes StartedChild{start:Some(created), spawned_at:created, reaped_at:Some(now)} for each terminated pid regardless of kill success.; read-code: tree_to_reap requires child created <= reaped_at for reaped roots, cutting off later forks of a pid that is still ours. Verify: Fake-sweep test: terminate no-op, child appears after reaped_at; confirm it is taken and finished stays false. Remedy: Set reaped_at only after the pid is observed gone, or exempt pids where still_same holds from the created<=reaped_at cutoff.
- **F02-5** [major] `crates/c3/src/consult/orchestrate/mod.rs`, `crates/c3/src/bounded.rs` - Several kill_tree_by_pid callers pass Utc::now() at kill time as spawned_at, violating the just-before-spawn contract; when the root is missing from the table the fallback window now-2s misses real children. Trigger: Root already reaped or table misses it at kill time; children started long before kill-time-minus-2s are left as orphans with no confirmation signal (kill_tree_by_pid returns void). Evidence: read-code: Registration-failure path, detached-run test, isolate stop helper, and Reaper drop all call kill_tree_by_pid(pid, Utc::now()).; read-code: Missing root falls back to spawned_at minus SPAWN_SLACK_SECS, i.e. kill-time minus 2s, far later than the real spawn. Verify: Review each kill_tree_by_pid call site for the spawn instant it could pass; test missing-root case with old children. Remedy: Thread the real spawn instant through (turn start, probe spawn, test spawn) instead of now(); where unknown, fail closed with unfinished status rather than a narrowed window.
- **F02-6** [minor] `crates/c3/src/engines/claude_auth.rs` - Timed-out probe abandons unreadable reader threads without join; each held pipe leaks a blocked thread and fd even though the caller returns on time. Trigger: Probe times out while a grandchild holds stdout/stderr open; repeated sign-in checks accumulate blocked reader threads. Evidence: read-code: Readers::finish returns so_far when handles are unfinished and drops the JoinHandles without join or detach accounting.; read-code: Timeout path calls printed_so_far(readers) once and returns, leaving the held-pipe readers blocked. Verify: Count threads/fds across several held-pipe probe timeouts. Remedy: Detach with documented leak, close the pipe ends, or make reads cancellable/timeout so threads exit.

### Prior findings

_(none)_

## Verdict: HOLD

Blind root kill, missing root-identity check, and false-confirmed paths must be fixed before acceptance.

### Blockers

- **F02-1** `crates/c3/src/bounded.rs:365` - bounded::stop_tree kills the root with terminate_pid (pid only) before any start-time check, so a reused pid kills a foreign process. Verify: Inspect stop_tree and terminate_pid; test a reused-pid case where listed start differs from spawned_at. Remedy: Verify the root first (listed start vs spawned_at, still_same) and kill it with terminate_started; skip when identity is unknown.
- **F02-2** `crates/c3/src/bounded.rs:382` - stop_descendants trusts any table row with the root pid as the root, never comparing listed start against spawned_at, so a pid reuser's whole subtree is taken as ours. Verify: Unit test with listed start older/newer than spawned_at; confirm empty tree and unfinished kill. Remedy: Reject a listed root whose start is earlier than spawned_at minus slack or later than a small future tolerance (treat as gone: empty tree, not confirmed).

### Unproven scenarios

- Whether Unix process-group kills in ScanChildren::stop cover reaped children when the table is readable.
- Exact Windows FILETIME vs table-RFC3339 rounding for terminate_started equality.

### First-run checklist (observable)

_(none)_
