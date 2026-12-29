# Handoff 02 - Gemini (agy): reply

Date: 2026-12-29 22:40 local. Author: Gemini (agy) (model gemini-4-neon-xhigh, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-neon-xhigh [agy] (provider from -Provider, model from -Model; engine agy (/home/radxa/.local/bin/agy); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (23 models).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 1 of 41 for -Provider gemini (engine applied).
Effort: nothing sent (requested max, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: ae8d3c5e-11ed-45cf-b492-55556b3a7470.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-neon-xhigh --json-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-fedffb9d47ef4a2dbc942e08174cb803` of HEAD 4e50be396e3258987bd090f3c2de2fde847c3dc2 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `2b6a363c-43c2-4af8-afda-f7b70f99e13f` (source: events).
Brief: `.collab/answers5-030-neon/handoffs/01-claude-closure.md` (sha256 0f2db12c2322). Reviewed: 4e50be3, base 4e50be396e3258987bd090f3c2de2fde847c3dc2, tree sha256 a9e07b098b2c, 0 changed files.
Bridge outcome: usable reply. Wall time: 351.7 s. Tokens: in 341339 (cached 2981524), out 47370, reasoning 40881.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The patch closes blocker F11-1 across both split-stream publishing and all guard-refused salvage paths, resolves test cleanup note F11-2, and introduces no functional or data-safety defect. Findings: 0 blocker, 0 major, 0 minor, 1 note (F02-1, tracked in `findings.json`). Structured reply: `handoffs/02-agy-reply.reply.json`.
Raw event stream: `handoffs/02-agy-reply.events.jsonl`.
Verbatim reply follows.

---

## 1. Is the blocker (F11-1) closed?

Yes. Both halves of the live-guard vs. cleaner discrepancy are closed across every qwen turn path:

- **Split-stream record reduction (`crates/c3/src/engines/qwen.rs:867-877`, `1074-1105`, `2605-2606`):** `QwenEngine::run_detailed` passes `refused = result.stop == TurnStop::Guard` into `publish_scrubbed`, and `CleanStream::record` now gates emitting the init event, cleaned assistant text, and tool-use names on `!refused && read.guard.is_none()`. Every live-guard refusal in `crates/c3/src/engines/subprocess.rs:951-965` and `1072-1086` sets `TurnStop::Guard`, so a refused split stream keeps only the single `{"type":"c3","subtype":"withheld",...}` line even when `clean_stream` + `read_qwen_events` accept the lone-`\r`-rewritten (or >1 MiB) records.
- **No re-read/salvage of guard-refused turns (`crates/c3/src/engines/qwen.rs:2678-2679`):** `turn_result` sets `t.withheld = true` on `TurnStop::Guard`, and all three re-read sites honor it:
  1. Main turn (`crates/c3/src/consult/orchestrate/mod.rs:6187`, via `qwen_detail` in `crates/c3/src/consult/orchestrate/engine.rs:603`): skips reading `events.jsonl` (`main_events_text = ""`; `StopKind::Guard` also skips continuation and partial building).
  2. Timeout continuation (`crates/c3/src/consult/orchestrate/secondary.rs:598`, `757`, `2126-2127`): propagates `r.turn.withheld` into `sec.continue_withheld` and feeds `""` to `turn_salvage`, so `.partial.md` salvages nothing from Turn 2 even when a non-split or login-mode lone-`\r` stream stays on disk.
  3. Read-insist re-ask (`crates/c3/src/consult/orchestrate/secondary.rs:1497`, `1837`): sets `salvage = ""` when `det.withheld` is true.
  (Format repair at `crates/c3/src/consult/orchestrate/secondary.rs:955` does not re-read `repair.events.jsonl` for salvage.)
- **Non-split streams kept for inspection:** When `CleanStream.withheld` is `None`, `record` still returns cleaned `self.text` for human inspection while `t.withheld = true` keeps C3 from salvaging it.

## 2. Did this patch introduce any defect?

No defect was found that breaks a promise, loses or leaks data, or breaks an ordinary run:

- Accepted turns (`result.stop != TurnStop::Guard`) pass `refused = false` and leave `t.withheld` untouched, preserving split-stream salvage and ordinary behavior.
- Guard-refused turns where `publish_scrubbed` also fails (`unplaced` or I/O error) or `UserFileGuard::changed` fires still flow through `withhold(run, &why)` (`crates/c3/src/engines/qwen.rs:2816`), preserving `StopKind::Guard`, `partial: None`, `conversation: None`, and `turn.withheld = true` without key leakage.
- `a_wait_says_when_a_later_runs_record_is_gone` (`crates/c3-cli/tests/run_dirs_swap.rs:577-639`) replaces fixed sleeps with a `go` gate file and waits for both `01-` and `moved-away` (`02-`, which writes `run.json` through its held `rec_root_handle` fd at `crates/c3/src/work/mod.rs:2149`) to reach a non-`running`, non-null status before `Env::drop` removes the folder. One test-only hygiene note is recorded in finding #1 (leaked background worker if the test panics before writing `go`).

## Reading scope

Read the brief, the full patch, `qwen.rs` (excluding unrelated unit tests in lines 3100-3649), `subprocess.rs` (`run_turn_guarded`/`guard_pass`/`run_turn_inner`), `stream.rs`, `orchestrate/{secondary,engine,render,ledger,tree,kill}.rs`, `orchestrate/mod.rs` (context, live run, finish, salvage), `work/{mod,detach,record,engines,attempt}.rs`, `fake-qwen.ps1`, and the changed tests and setup helpers in `qwen_engine.rs` and `run_dirs_swap.rs`. Did not read `crates/c3-core/`, `work/isolate/` internals, `compaction_count`, or unrelated tests.

---

### Findings

- **F02-1** [note] `crates/c3-cli/tests/run_dirs_swap.rs:584`, `crates/c3-cli/tests/run_dirs_swap.rs:623` - In a_wait_says_when_a_later_runs_record_is_gone, the detached fake-claude.sh workers wait unboundedly on the go file, which is only created after std::thread::scope returns; a test panic before line 623 leaves the detached worker(s) running until the default 3600 s c3 work timeout. Trigger: Any assertion or unwrap panic inside a_wait_says_when_a_later_runs_record_is_gone between start("a/**") (line 608) and std::fs::write(&go, "") (line 623). Evidence: read-code: fake-claude.sh loops `while [ ! -e '<go>' ]; do sleep 0.2; done` with no iteration cap, and `std::fs::write(&go, "")` runs inline at line 623 with no Drop guard.; read-code: spawn_background places the detached background in its own process group (`process_group(0)`) with a default 3600 s timeout, so it outlives a panicking test thread/process. Verify: Inspect crates/c3-cli/tests/run_dirs_swap.rs:581-623 or inject an early panic after start("a/**") and check with `ps` whether fake-claude.sh remains alive after the test fails. Remedy: Create a small Drop guard for `go` before starting the workers so `go` is written even on panic (and/or pass a bounded `--timeout-sec` in `start`).

### Prior findings

_(none)_

## Verdict: ACCEPT

The patch closes blocker F11-1 across both split-stream publishing and all guard-refused salvage paths, resolves test cleanup note F11-2, and introduces no functional or data-safety defect.

### Blockers

_(none)_

### Unproven scenarios

- No builds, clippy checks, or tests were executed during this read-only consultation; runtime verification relies on the parallel Linux arm64 test run.
- qwen_a_refused_continuation_leaves_nothing_to_salvage only tests a split-key lone-CR continuation whose continue.events.jsonl is already reduced by CleanStream::record to one withholding line; it does not independently prove that turn_result's t.withheld = true suppresses salvage on a non-split or login-mode guard-refused continuation or read-insist re-ask where the cleaned/raw lone-CR stream remains on disk.
- a_wait_says_when_a_later_runs_record_is_gone relies on the 5 s sleep before renaming 02-'s directory being enough for the detached background to open rec_root_handle; under severe CPU contention where background() has not yet opened the directory before rename, moved-away/run.json would stay 'running' until the 60 s wait times out.

### First-run checklist (observable)

_(none)_
