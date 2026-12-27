# Handoff 36 - Meta Muse (muse): client-edge-meta

Date: 2026-12-20 13:08 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (usable reply 26 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 1c7bdbbc-a13d-4cbd-a8d4-c201a6147c45.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f6776885171045fca594c5fc41d74080.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2934f-5b9a-7d91-a1f1-9e7a5c2973d3` (source: events).
Brief: `.collab/votes-b/handoffs/34-claude-client-edge-reading.md` (sha256 8658148e2933). Reviewed: 3bdacdb, base 3bdacdb400919f535ebc2f6fdd7449333b5ce5b0, tree sha256 3b03c3c200c0, 0 changed files.
Bridge outcome: usable reply. Wall time: 740 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: the brief names the git range `39fea64..HEAD`, but the muse reviewer has no shell to run git: pass -Diff 39fea64..HEAD so the change reaches it as a patch file; muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b-read\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every decision goes through c3_votes_client on freshly read values, the lock never crosses a request, consent gates and the 10 s bound hold, and the user-facing words match the code; only two benign microsecond races remain. Findings: 0 blocker, 0 major, 0 minor, 2 note (F36-1..F36-2, tracked in `findings.json`). Structured reply: `handoffs/36-muse-client-edge-meta.reply.json`.
Raw event stream: `handoffs/36-muse-client-edge-meta.events.jsonl`.
Verbatim reply follows.

---

# H34: the votes client's edge — diff review

I read the brief, `docs/votes-client.md` (K1–K23), `.collab/votes-b/state.md` (R11–R39, H1–H4), the whole edge (`telemetry/votes/{files,wire,names,client,mod}.rs`) and every hook slice, plus the `rows`/`c4_after`/`stops` functions the edge calls. No shell, so no `git diff`; I reviewed the files at HEAD instead.

## 1. A decision in the edge

None found. `c0(true, true, …)` is honest (allowed already checked, try-lock held); `c2_write(…, true, …)` passes snapshot=true only after `Snapshot::Message` matched; `RequestKind::Case` covers forms 1–2 (`over` included); every C5 re-reads (`sender` → `read_keys`, C4 → loop-top read, `retire`/`drop` re-read under their own lock); a `file_now` error propagates as `Err` so no file step runs; a listing failure substitutes an empty listing **plus** a line and removes/sends nothing; `stops(410)=Stop` so nothing is sent after a 410 (C7 first). Class: —.

## 2. Order and crashes

The lock is held across one read or one read-plus-change (`make`/`retire`/`drop`/`read_keys`) and never across a request on any path I traced. Writes are tmp+rename; `drop` removes folder then file; every crash window converges via retry (C4 re-reads, C2 re-queues, confirm-then-`NoChange` reads again). No lost key, no retired key used, no half-written message survives (a torn file decodes as no message and is removed or retried). Two microsecond races below are notes. `--forget` exits 0 only from a locked read showing no key file.

## 3. Moments and consent

All gates hold: `allowed` is read before the notice is shown; dry runs return before `run_live` (no `make`); members and `--detach` backgrounds take `.and(starter/panel)` plus the starter's `--telemetry`; child/plugin/worktree contexts deny via `context()`; findings refuses `--telemetry` except with ratings; `end()` runs after output with no task lock held (findings drops its guard explicitly); `flush_now` and the detached sender move events only; the only vote senders are the three `end()` call sites, the only deleters the two `forget` call sites. Cleanup (`run_local_cleanup`) removes enumerated event files only — key files and `arena-msg/` are untouched.

## 4. Cost to the user

The sender is bounded (10 s total, 8 s per request, stops at no-answer/`503`/`429`/`410`; at most ~100 ms overshoot where C5 skips the `LEFT_MIN` check). It returns lines only, so the exit code never changes, and the run's own output prints first (`--json` goes to stderr). A silent hub delays a run by at most the bound.

## 5. Words

Notice, `--sent`, `--forget` help, `forget-me` questions, `--status`, README and the plugin reference all say what the code does (32-hex mark, due within a day, R24 backups line, "works with telemetry off"). No sentence quoted against the code.

## Not read

`votes/tests.rs`/`test_hub.rs` (instruments), the raw diff, `cases`/`canon` (accepted object), spool internals beyond `flush_now`.

## Requested checks

- RC1: `cargo test -p c3 votes` at HEAD on Linux, working dir repo root, needs workspace-write (target/, scratch homes); settles that the edge tests pass after the last small edits; budget ~10 min.
- RC2: `cargo test -p c3-cli --test arena_votes` on Linux, same dir and permission; settles lock/owner-only behaviour the owner never ran by hand; budget ~10 min.

---

### Findings

- **F36-1** [note] `crates/c3/src/telemetry/votes/client.rs:629` - C4 can exit 0 while a key file exists if a second process runs make() between C4's final locked read (None) and its return. The window is microseconds and the key is newly created, not left over, so K16's letter is met at the read but not at process exit. Trigger: Two processes: one in forget()'s last round read showing None, another calling make() before the first returns. Evidence: read-code: EndZero arm sets done=true from one read_keys() with no re-check after the lock is released.; inferred: make() takes the same lock after C4 released it and can create arena.key in the gap. Verify: Code-inspect or run two concurrent forget/make loops and check for exit 0 with arena.key present. Remedy: Document as accepted TOCTOU, or re-check key absence just before returning done (narrows but cannot close the race).
- **F36-2** [note] `crates/c3/src/telemetry/votes/files.rs:258`, `crates/c3/src/telemetry/votes/client.rs:336` - A concurrent sender can delete C2's half-written tmp message file (it decodes as no message, so C0 lists it for removal), turning a healthy queue into a spurious 'could not be queued' line; the message is re-queued on the next run, so nothing is lost. Trigger: C2's put() tmp file visible in the voter folder during the microseconds between write_new and rename while another process's sender computes removals. Evidence: read-code: put() writes a dot-tmp file inside the live folder, then renames; no reservation hides it from listing().; read-code: Listed::NoMessage files of the own folder enter plan.remove_files, which sender() deletes. Verify: Plant a slow put() (paused Disk between write_new and rename) and run a sender mid-window; expect a removed tmp plus C2's unqueued line, then success next run. Remedy: Write tmp files with a suffix the listing skips, or ignore dotfiles in files_of(); keep NoMessage removal for the rest.

### Prior findings

_(none)_

## Verdict: ACCEPT

Every decision goes through c3_votes_client on freshly read values, the lock never crosses a request, consent gates and the 10 s bound hold, and the user-facing words match the code; only two benign microsecond races remain.

### Blockers

_(none)_

### Unproven scenarios

- Owner-only modes, the 2 s file-lock wait and unreadable folders on Linux (never run by hand; consultation tests are Windows-only).
- Real-hub timing of the 10 s sender bound and C4's multi-round total (only loopback/injected posts were reviewed).
- The two microsecond races above under a real second process (single-process vectors cannot hit them).

### First-run checklist (observable)

_(none)_
