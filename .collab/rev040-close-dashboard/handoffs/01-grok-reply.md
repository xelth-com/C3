# Handoff 01 - Grok (grok): reply

Date: 2026-12-30 08:30 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.122.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from roster; engine grok (/home/radxa/.local/bin/grok); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.122).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 12 of 42 for -Provider grok (engine, model applied).
Effort: high sent (requested max, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: f2b7182a-8ab6-478d-9c23-fefd714957fe.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file /tmp/codex-consult-prompt-10aec8b118ef465abeee6467fd5f1897.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2c5d2-4987-77f1-bb95-b7eaf85bbf5b` (source: events).
Brief: `.collab/rev040-close-dashboard/brief.md` (sha256 b2c005106e9c). Reviewed: 5d497db, base 5d497dbc9e5ed58d86acf06633d60914bf422020, tree sha256 72863b22ef24, 0 changed files.
Bridge outcome: usable reply. Wall time: 631 s. Tokens: in 128031 (cached 2583296), out 52291, reasoning 46946.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Work runs from different repositories that share a task slug, run id and start second are collapsed into one row, and a FIFO machine-health file still stalls the only collection thread forever. Findings: 0 blocker, 2 major, 0 minor, 0 note (F01-1..F01-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-grok-reply.reply.json`.
Raw event stream: `handoffs/01-grok-reply.events.jsonl`.
Verbatim reply follows.

---

## 1. Previous findings

1. Closed. Each budget group is its own `PlanGroup` (`grouped` keeps a bare provider name off a real group key), and `plan_rows` keeps every window of that group. Claude families stay on distinct keys (`claude@login:<family>` from `budget_key`), so two `week` windows both remain. Display names that collide gain a numeric suffix.

2. Closed for a request that only knows the port. `/api/state` requires `X-C3-Key`; `/?k=` must match; `GET /` with an empty query returns the static page and no state. The host check still runs first. `--open` puts the key on the browser command line; `docs/dashboard.md` says other accounts may see that.

3. Partly closed. Ledgers, detached status files and `run.json` are skipped unless they are regular files of at most 64 MB, and a request waits at most 500 ms (20 s when nothing has been collected) on another thread. The collection thread itself has no deadline, and after that guard it still reads the machine health file with `std::fs::read` and, for a Grok roster entry, opens `unified.jsonl` with `File::open`. Finding #1.

4. Closed. `collab_places` resolves both `""` (`.collab`) and `.c3/collab`. `resolve_collab_root` maps `.c3/collab` onto `.eck/collab` when `.c3` is absent and `.eck` is present, so an unmoved repository is still found. The current directory is added when either place exists.

5. Closed. An unreadable roster or health file sets `health.out` to null and the page shows Not known. An empty array still means everybody is available. A bad maintenance record sets `maintain_known` false and the engines block does the same.

6. Partly closed. Detached consultations collapse by the full UUID in `DetachedRecord.id`, and a `done` copy outranks a stale `running` copy. Work runs collapse by task slug, record id and `started` only, with no repository identity. Finding #2.

## 2. What these fixes left open

Those two partials. The key check, the bare `/` reload (the key moves to `sessionStorage`, then the address bar is cleared), and one row per budget group did not show a further break of the same kind.

## Not read

Shell was unavailable, so the range was taken from the patch file. Unread: page markup outside the key, load and health script; `judgement` after the `done` branch; budget readers other than the Grok log tail and the snapshot file; the `Machine` test harness.

---

### Findings

- **F01-1** [major] `crates/c3/src/dashboard/collect.rs:307`, `crates/c3-core/src/health.rs:1645`, `crates/c3/src/budget/mod.rs:984`, `docs/dashboard.md:34` - The single collection thread still blocks with no deadline on the machine health file and, when a Grok entry is on the roster, on the Grok credits log. `health_records_known` rejects a non-regular or oversized health file, then `recorded_state` reads that same path with `std::fs::read`, which waits forever on a FIFO. Until that read returns, no state document is published, so every `/api/state` stays on the previous snapshot or answers 503 after 20 s. The doc says only regular files up to 64 MB are read. Trigger: `<codex home>/codex-consult-health.json` is a FIFO with no writer (or `CODEX_CONSULT_HEALTH` points at one). A second trigger: a Grok roster entry and `unified.jsonl` is a FIFO, because `File::open` runs before any `is_file` check. Evidence: read-code: `health_records_known` runs first and uses `read_bounded`; `recorded_state` is called immediately after, on the same collection thread, whether or not that check failed.; read-code: `read_machine_health` is `std::fs::read` with no regular-file or size check. `machine_health_consults` calls it from `recorded_state`.; read-code: `grok_log_windows_at` opens the log with `File::open` before looking at metadata. `entry_windows` reaches it for a Grok entry even when the dashboard sets `no_network`.; read-code: `Latest::get` bounds the waiter (500 ms or 20 s) and leaves `running` set until the collect thread finishes, so a stuck read pins every later refresh. Verify: Point `CODEX_CONSULT_HEALTH` at a FIFO with no writer and run `c3 dashboard --once --json` with a 15 s timeout. A bounded collector exits and names the health file; a hang confirms the stall. Remedy: Read the health file only through `read_bounded`, and skip that read inside `recorded_state` when it already failed. Stat the Grok log and refuse a non-regular file before `open`. Give the collection thread a deadline so a stuck read cannot leave `running` set.
- **F01-2** [major] `crates/c3/src/dashboard/collect.rs:637` - Work runs are deduped by `(task slug, run id, started)` across every project. Those ids are `<NN>-<provider>-<model>` and `started` is local time to the second, so two repositories that are not linked worktrees lose one run. A finished copy outranks a live one, so a completed run in one repository hides a running run in another. Trigger: Two project roots each have task `pay` and `work/01-claude-opus/run.json` with the same `started` value `YYYY-MM-DDTHH:MM:SS+00:00`. One status is `running` with a live pid, the other is `done`. The dashboard shows only the done row. Evidence: read-code: `one_of_each` keys work records by task, `r.id` and `r.started` only. Rank is `(Reverse(attempt), state)` with a non-pending record at 0 and a live pending record at 1, so the finished record replaces the live one.; read-code: `RunRecord.id` is the directory name `NN-provider-model`, not a global id.; read-code: `iso_now` formats `started` as `%Y-%m-%dT%H:%M:%S%:z`, so two starts in the same second share the string.; read-code: Linked worktrees already share a git common dir via `.git` `gitdir:` and `commondir`, which is the identity that distinguishes copies from another repository. Verify: Add a dashboard test with two unrelated roots, the same task slug, the same work id and the same `started` second, one `running` and one `done`. The state must list both; today `work_rows` returns one. Remedy: Key work records by the git common directory (the same directory linked worktrees share) plus task, id and `started`. Use the project root when there is no git dir.

### Prior findings

_(none)_

## Verdict: HOLD

Work runs from different repositories that share a task slug, run id and start second are collapsed into one row, and a FIFO machine-health file still stalls the only collection thread forever.

### Blockers

_(none)_

### Unproven scenarios

- A regular file on a hung network mount was not exercised; the collector has no read deadline, so that read would stall refresh the same way as a FIFO.
- Swapping a regular path for a FIFO between the metadata check and `open` was not timed.
- Windows canonical identity of collab paths was not executed.
- The browser reload path (sessionStorage, then `history.replaceState` to `/`) was read and not run.

### First-run checklist (observable)

_(none)_
