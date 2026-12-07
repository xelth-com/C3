# Handoff 02 - Gemini (agy): diff-review-gemini

Date: 2026-12-07 02:16 local. Author: Gemini (agy) (model gemini-4-hydrogen-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-hydrogen-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (20 models).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 8 of 19 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: 67eaa73c-58de-4cde-b386-3212fea8f588.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-hydrogen-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-485048e274584b2ba6675d2d61a81f25` of HEAD 91f80fd7fe508508bbb37ff413d96f22bcf02b19 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `1725758a-d06e-46c8-b10a-8af83a9b6a32` (source: events).
Brief: `.collab/host-muse/handoffs/01-claude-diff-review.md` (sha256 089e42725127). Reviewed: 91f80fd, base 91f80fd7fe508508bbb37ff413d96f22bcf02b19, tree sha256 660644fd8cd9, 0 changed files.
Bridge outcome: usable reply. Wall time: 508.9 s. Tokens: in 476378 (cached 6356413), out 35683, reasoning 22684.
Engine turns: 1.
Warnings: the brief names the git range `main..HEAD`, but the agy reviewer has no shell to run git: pass -Diff main..HEAD so the change reaches it as a patch file.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - MUSE_WAITING_NOTICE and docs/hosts.md falsely instruct Muse coordinators to expect automatic session delivery from --detach runs and unconditionally claim Windows Job breakaway safety without handling JobBreakaway::Denied, and plugin/skills/coordinate/SKILL.md omits Muse waiting guidance. Findings: 0 blocker, 2 major, 1 minor, 1 note (F02-1..F02-4, tracked in `findings.json`). Structured reply: `handoffs/02-agy-diff-review-gemini.reply.json`.
Raw event stream: `handoffs/02-agy-diff-review-gemini.events.jsonl`.
Verbatim reply follows.

---

**Verdict: HOLD.** Host detection, marker scrubbing, `C3_CHILD` MCP isolation, and omitting `/compact` and `ScheduleWakeup` are sound in code, but the Muse waiting notice and `docs/hosts.md` describe `--detach` completion delivery and Windows Job breakaway inaccurately, and `coordinate/SKILL.md` still lacks Muse waiting guidance.

### Q1. Host-enumeration sites
Code paths for detection, hook, detach, work, MCP, and brief-prefix spelling cover `muse`, with two gaps in skills and work-record auditing:
- **Detection (`crates/c3-core/src/host.rs:122-151`)**: `coordinator_host_from` accepts `C3_HOST=muse` and detects non-empty `MUSE_SESSION_ID` after `CODEX_SESSION_ID`.
- **Hook (`crates/c3/src/hook/mod.rs:47-63`)**: `HookHost` omits `muse` intentionally (Muse has no SessionStart hook; `c3 hook` defaults to plain lines). `waiting_notice("muse")` dispatches to `MUSE_WAITING_NOTICE`.
- **Detach & work (`crates/c3/src/consult/detach.rs:711-726`, `crates/c3/src/work/detach.rs:180-183`)**: Both consult/panel detach and `c3 work --detach` call `waiting_notice`, and `consult/detach.rs` omits the R30 `/compact` hint for `muse`. However, `c3 work` (`crates/c3/src/work/mod.rs:655-658,744`) records `child_env_scrubbed: []` for `muse`/`codex` workers even though `subprocess::run_turn` scrubs them (finding #4).
- **MCP & spelling (`crates/c3/src/mcp/mod.rs:97-108,450-527`, `crates/c3/src/consult/args.rs:572-597`)**: `c3 mcp` restricts children (`C3_CHILD=1`) to the 10 read-only tools; `c3_panel` inherits host env and calls `--detach`. `resolve_brief_prefix` keeps `"claude"` default and rejects `"muse"` as a reply prefix.
- **Skills (`plugin/skills/coordinate/SKILL.md:11-49,186-197`, `plugin/skills/setup-providers/SKILL.md:106`)**: `coordinate/SKILL.md` only added `muse` to line 74; the opening host list, `Wait without blocking`, and `Worker-tier contract` still name only Claude Code and Antigravity, and `setup-providers/SKILL.md` omits Muse when advising a session restart (finding #3).

### Q2. Exact-name scrubbing vs. identity leaks
For what is documented in the repository, exact-name scrubbing of `MUSE_SESSION_ID`, `MUSE_THREAD_ID`, and `MUSE_TOOL_USE_ID` in `HOST_MARKER_NAMES` (`crates/c3-core/src/host.rs:56-58`) is the right mechanism:
- `subprocess::run_turn` (`crates/c3/src/engines/subprocess.rs:624`) and launcher probes (`crates/c3/src/providers.rs:3286`) call `scrub_host_markers`, while `claude` children use an allow-list (`crates/c3-core/src/claude.rs:313-396`).
- Avoiding a whole `MUSE_` prefix preserves `MUSE_RELEASE_INFO`, `META_API_KEY`/`MODEL_API_KEY`, and `TBH_CREDENTIAL_BACKEND=file` (needed by `muse` reviewer/worker children to locate `~/.config/muse/auth.json`).
- Every child also receives `C3_CHILD=1`, keeping `c3 mcp` read-only (`crates/c3/src/mcp/mod.rs:97-112,282-302`).
- Remaining risk: `C3_HOST` is not scrubbed (pre-existing, only set if an operator overrides it), and live Muse environments outside the audited Windows build (other OSes or newer Muse CLI releases adding `MUSE_*`/`TBH_*` IPC variables) are unproven without a live check.

### Q3. Omitting `/compact` & `ScheduleWakeup`, and Windows detach accuracy
- **Omitting `/compact` and `ScheduleWakeup` is right**: Muse has neither Claude Code's `ScheduleWakeup` tool nor `/compact` (nor a SessionStart `compact` hook to re-hydrate `CODEX_CONSULT_COORDINATOR`).
- **`MUSE_WAITING_NOTICE` is inaccurate for `--detach` (finding #1)**: `c3 consult --detach`, `c3 work --detach`, and `c3_panel` (MCP `detach: true`) spawn handle-less background processes and **exit 0 immediately** (`crates/c3/src/consult/detach.rs:677-728`). C3 has no callback into Muse when the background finishes. Telling Muse to *"end your turn and wait for the delivery"* will leave the session permanently idle—automatic shell delivery only happens if Muse runs `c3 consult` / `c3 work` **without `--detach`** (or chains `--wait`) inside a Muse background shell task.
- **Windows `CREATE_BREAKAWAY_FROM_JOB` safety is overstated (finding #2)**: `create_process_no_inherit` (`crates/c3/src/consult/detach.rs:924-960`) falls back to `JobBreakaway::Denied` on `ERROR_ACCESS_DENIED`, leaving the child inside a kill-on-close Job, and only logs this via `telemetry::debug_log` (`C3_DEBUG=1`). No test proves Muse's Windows shell permits breakaway, so claiming *"Detached runs are safe from a Muse shell on Windows"* in `docs/hosts.md:58` and telling Muse the run *"keeps running in the background"* unconditionally is unsafe.

### Reading scope and limits
Commands were disabled (`run_command` not permitted), so I could not run `git diff main..HEAD` or test suites; I read the changed files and related host/detach/work/MCP/engine/skill files directly at committed HEAD `91f80fd`.

## Requested checks
- **RC1**: Run `cargo test -p c3-core -p c3` and `cargo test -p c3-cli --test hook_antigravity --test compat_wave5 --test mcp_integration` in the repo root (read-only/test-tmp) to confirm all existing and new tests pass at `91f80fd`. Budget: ~3 min.
- **RC2**: In a live Windows Muse session, run `C3_DEBUG=1 c3 consult --detach --task muse-probe --prompt ping --dry-run` (without `--dry-run` against a test task, or inspect stderr under `C3_DEBUG=1`) with workspace-write permission to observe whether `consult -Detach spawn: job breakaway = yes` or `denied` is logged and whether the detached PID survives shell exit (settles findings #1 and #2). Budget: 1 command.
- **RC3**: In a live Muse session (Windows and Linux/macOS if applicable), dump `MUSE_*` and `TBH_*` env var names (read-only) to verify no additional session/socket/token variable beyond `MUSE_SESSION_ID`, `MUSE_THREAD_ID`, and `MUSE_TOOL_USE_ID` exists (settles Q2). Budget: 1 command.

---

### Findings

- **F02-1** [major] `crates/c3/src/hook/mod.rs:43`, `docs/hosts.md:59`, `crates/c3/src/consult/detach.rs:726`, `crates/c3/src/work/detach.rs:182` - MUSE_WAITING_NOTICE and docs/hosts.md falsely state that a --detach run's result is delivered to a Muse session automatically if the coordinator ends its turn, which will leave the session idle with no wake-up. Trigger: A Muse coordinator runs `c3 consult --detach`, `c3 work --detach`, or `c3_panel` (default `detach: true`), reads `MUSE_WAITING_NOTICE` on stderr, and ends its turn without arming any background `--wait` or timer. Evidence: read-code: MUSE_WAITING_NOTICE instructs the Muse coordinator to end its turn and wait for automatic delivery of a detached run, then run c3 consult --status (or c3 work --status).; read-code: start_detached_run spawns cmd.exe/detached child with bInheritHandles=FALSE, prints stdout/stderr (including waiting_notice), and returns 0 immediately with no callback or IPC back to the host session.; read-code: c3 work --detach similarly spawns a detached background process, prints waiting_notice(coordinator_host()) to stderr, and exits 0 immediately.; read-code: c3_panel MCP tool defaults detach=true and passes --detach to c3 consult, so an MCP-launched panel also exits immediately after spawning the background process. Verify: Run `c3 consult --detach --task t --prompt x` under `C3_HOST=muse` in a live Muse session and observe that the foreground exits 0 immediately and no notification arrives when the background finishes minutes later. Remedy: Distinguish detached vs non-detached waiting in MUSE_WAITING_NOTICE and docs/hosts.md (mirroring ANTIGRAVITY_WAITING_NOTICE): instruct Muse to run c3 consult / c3 work without --detach (or chained with --wait) in a Muse background shell task if automatic completion delivery is desired, and for --detach alone / c3_panel instruct it to wait via c3 consult --task <t> --wait --id <id> rather than ending its turn expecting push delivery.
- **F02-2** [major] `docs/hosts.md:58`, `crates/c3/src/hook/mod.rs:43`, `crates/c3/src/consult/detach.rs:772`, `crates/c3/src/work/detach.rs:220` - docs/hosts.md claims detached runs are safe from a Muse shell on Windows via CREATE_BREAKAWAY_FROM_JOB, and MUSE_WAITING_NOTICE unconditionally claims the detached run keeps running in the background, even though JobBreakaway::Denied silently keeps the child inside the parent kill-on-close Job without warning or test verification in Muse. Trigger: Running `c3 consult --detach` or `c3 work --detach` from a Windows Muse shell whose Job object sets `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` without `JOB_OBJECT_LIMIT_BREAKAWAY_OK`. Evidence: read-code: create_process_no_inherit retries without CREATE_BREAKAWAY_FROM_JOB on ERROR_ACCESS_DENIED and returns JobBreakaway::Denied, which leaves the child in the parent Job (proven by job_object_breakaway_harness).; read-code: spawn_background in both consult and work only records out.breakaway to telemetry::debug_log (visible only under C3_DEBUG=1) and never warns the caller or suppresses MUSE_WAITING_NOTICE when breakaway is Denied.; read-code: docs/hosts.md asserts detached runs are safe from a Muse shell on Windows while also noting the retry keeps the run in the Job when breakaway is forbidden. Verify: Run `c3 consult --detach` inside a live Windows Muse shell with `C3_DEBUG=1` and check whether the debug log reports `job breakaway = yes` or `denied` and whether the detached PID survives shell command exit. Remedy: Verify in a live Windows Muse shell whether create_process_no_inherit gets JobBreakaway::Yes or Denied; if Denied (or in general on JobBreakaway::Denied), emit a visible stderr warning and advise running without --detach (or chaining --wait) in a background shell command rather than claiming detached runs keep running.
- **F02-3** [minor] `plugin/skills/coordinate/SKILL.md:11`, `plugin/skills/coordinate/SKILL.md:43`, `plugin/skills/coordinate/SKILL.md:186`, `plugin/skills/setup-providers/SKILL.md:106` - plugin/skills/coordinate/SKILL.md and plugin/skills/setup-providers/SKILL.md still omit Muse in their coordinator host lists and host-specific waiting/restart sections despite docs/hosts.md instructing Muse operators to install those skills. Trigger: A Muse coordinator reads the installed `coordinate` or `setup-providers` skill (or runs `c3 consult --explain coordinate`) to learn how to wait on background runs or reload env vars. Evidence: read-code: coordinate/SKILL.md line 74 lists muse as a coordinator host, but line 11 still says '(Claude Code, Antigravity, or a plain shell)', and lines 13-26, 43-49, and 186-197 only cover Antigravity and Claude Code.; read-code: docs/hosts.md instructs Muse users to install coordinate, consult, setup-providers, c3-scout, and c3-fetch via muse skills install.; read-code: setup-providers/SKILL.md tells users to restart their host session '(Claude Code or Antigravity; ...)'. Verify: Inspect `plugin/skills/coordinate/SKILL.md` and `plugin/skills/setup-providers/SKILL.md` after updating. Remedy: Add Muse to the opening host list and add an `In Muse:` waiting and worker subsection in `plugin/skills/coordinate/SKILL.md`, and add Muse alongside Claude Code and Antigravity in `plugin/skills/setup-providers/SKILL.md`.
- **F02-4** [note] `crates/c3/src/work/mod.rs:655`, `crates/c3/src/work/mod.rs:744` - c3 work leaves child_env_scrubbed empty in run.json for muse and codex workers even though subprocess::run_turn scrubs HOST_MARKER_NAMES (including MUSE_SESSION_ID, MUSE_THREAD_ID, MUSE_TOOL_USE_ID) from the child process. Trigger: Running `c3 work` with a `muse` or `codex` worker inside a Muse session (`MUSE_SESSION_ID` set) and inspecting `run.json`. Evidence: read-code: worker_child_env returns Ok((None, Vec::new())) for WorkerEngine::Codex | WorkerEngine::Muse, and run_prepared writes rec.child_env_scrubbed = scrubbed.; read-code: run_turn unconditionally calls super::scrub_host_markers(&mut cmd), so the Muse markers are actually removed from the child environment. Verify: Inspect `run.json`'s `child_env_scrubbed` field after running `c3 work` with `MUSE_SESSION_ID=1`. Remedy: Populate `c3_core::host::host_marker_names()` in `worker_child_env` for `Codex` and `Muse` workers (matching `Claude` workers and `c3 consult`) so `run.json` accurately records scrubbed Muse marker names.

### Prior findings

_(none)_

## Verdict: HOLD

MUSE_WAITING_NOTICE and docs/hosts.md falsely instruct Muse coordinators to expect automatic session delivery from --detach runs and unconditionally claim Windows Job breakaway safety without handling JobBreakaway::Denied, and plugin/skills/coordinate/SKILL.md omits Muse waiting guidance.

### Blockers

_(none)_

### Unproven scenarios

- Could not run `git diff main..HEAD` or Cargo test suites because `run_command` is disallowed in this consultation.
- Whether a live Muse shell on Windows runs inside a Job object that grants `JOB_OBJECT_LIMIT_BREAKAWAY_OK` (`JobBreakaway::Yes`) or forbids breakaway (`JobBreakaway::Denied`).
- Whether Muse's runtime environment on non-Windows OSes or newer Muse versions sets any additional `MUSE_*` or `TBH_*` session/IPC variables beyond `MUSE_SESSION_ID`, `MUSE_THREAD_ID`, and `MUSE_TOOL_USE_ID`.
- Whether Muse has any internal host-side watcher or MCP mechanism outside C3 that monitors detached processes (none exists in C3's codebase).

### First-run checklist (observable)

_(none)_
