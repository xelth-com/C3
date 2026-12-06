# Handoff 03 - Meta Muse (muse): meta-diff-review

Date: 2026-12-06 22:32 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.4.25-R9361.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.4.25-R9361.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 16 of 19 for -Provider meta (engine, model applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 95c76ed5-5c43-4652-a8dd-f6f79efe8f40.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-53555b0606984e5fa5daf9841935803c.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-a9e96d72014c47b598f1dac55f233334` of revision 09ed0a49c365069fa30c7914ef24b402e455eba7 (--rev 09ed0a4; removed after the run).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): gemini :: gemini-4-hydrogen-high [agy]). Result thread: `01a24d42-d33f-7241-b2b6-bcb08d92d376` (source: events).
Brief: `.collab/multi-host/handoffs/01-antigravity-diff-review.md` (sha256 7dcda01a4c9a). Reviewed: 09ed0a4, base 09ed0a49c365069fa30c7914ef24b402e455eba7, tree sha256 d6ef1b08472d, 0 changed files. Live HEAD at launch: 09ed0a49c365069fa30c7914ef24b402e455eba7.
Bridge outcome: usable reply. Wall time: 173.7 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: roster: label meta names 2 entries; the first (meta :: muse-spark-1.3-contributor [muse]) is used - pass -Model for another; muse: warning: rules file at \\?\C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-a9e96d72014c47b598f1dac55f233334\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Quota attribution (F02-1/F02-2/F02-4) and child-MCP reach (F02-5) remain, plus a new SessionStart hang risk on an open stdin pipe. Findings: 0 blocker, 1 major, 1 minor, 0 note (F03-1..F03-2, tracked in `findings.json`). Structured reply: `handoffs/03-muse-meta-diff-review.reply.json`.
Raw event stream: `handoffs/03-muse-meta-diff-review.events.jsonl`.
Verbatim reply follows.

---

# Diff review: main..09ed0a4 (Antigravity second host)

1. **No host leakage:** PASS with F02-3 noted. `ANTIGRAVITY_` prefix scrub plus `AGY_*` kept is implemented (`host.rs:58-62`) and covered by the `agyhost` compat test. `C3_HOST` still inherits into non-`claude` children (prior F02-3); `claude` children drop it via allow-list. Impact looks low (an override hint, not a credential), but it is still an unscrubbed coordinator marker.

2. **Hook safety:** MOSTLY PASS, one new risk. `C3_CHILD` short-circuits to `{}`; empty/TTY/invalid-JSON paths exit 0 in the tested shapes. New finding #1: a non-TTY pipe held open without EOF blocks `read_to_end` with no deadline, so the hook can hang past the 20 s `hooks.json` timeout. New finding #2 (minor): a relative `--collab-dir` is resolved after `set_current_dir`, making it payload-dependent.

3. **MCP child safety:** STRUCTURE PRESENT, priors remain. List/call refusal for non-allow-listed tools is implemented and tested. F02-5 still applies: allowed `c3_providers` (default network, spawns `agy usage`, writes `.cache-agy-*`) and `c3_status --wait` (up to 3600 s block) are reachable from inside `C3_CHILD`.

4. **Quota probe safety:** BOUNDED, attribution priors remain. `agy_get` is bounded with scrubbed env; `parse_agy` skips malformed/past rows and special-cases epoch-0 without panicking. F02-1/F02-2/F02-4 still apply: explicit-`plan` collapse, first-group-only `agy_windows`, provider-row grouping, and plan-only cache key without `AGY_ACCOUNT`.

5. **Dual-host plugin & Windows paths:** PASS with notes. `hooks.json`/`mcp_config.json`/`rules/AGENTS.md` match the documented layout; `extract_antigravity_cwd`/`read_stdin_capped`/`parse_agy`/`budget_key` edge cases read as handled except findings #1-#2 above. `mcp_config.json` relies on bare `c3` on `PATH`; Windows forward-slash install note is docs-only and untested here.

**Priors:** F02-1, F02-2, F02-3, F02-4, F02-5 all still-open on this revision (see `prior_findings`).

## Requested checks

- RC1 (finding #1, read-only): hold a pipe open to `c3 hook --host antigravity` with no EOF and time the output. Settles hang vs prompt `{}`/error JSON.
- RC2 (finding #2, workspace-write): run the antigravity hook with a relative `--collab-dir` and two different payload `cwd` values; record which directory is read.
- RC3 (F02-1/F02-2, workspace-write): roster with one `gemini-*` and one `claude-*` `agy` entry sharing `plan`, plus `c3 providers`; record the row QUOTA cell and `entry_windows` per entry.

---

### Findings

- **F03-1** [major] `crates/c3/src/hook/mod.rs:208` - c3 hook --host antigravity can block until stdin EOF: read_stdin_capped uses read_to_end with no timeout, so a SessionStart pipe left open with no bytes hangs the hook past its 20 s timeout. The TTY/empty checks do not cover an open non-TTY pipe. Trigger: Antigravity launches the SessionStart hook with stdin a pipe that stays open without EOF (no payload yet, slow writer). Evidence: read-code: run_antigravity branches on stdin.is_terminal() else calls read_stdin_capped(stdin.lock(), 1MiB); read_stdin_capped does reader.take(max+1).read_to_end(&mut buf) with no deadline.; read-code: Antigravity hook entry allows 20 s; no timeout is applied around the stdin read. Verify: Launch c3 hook --host antigravity with stdin a pipe held open and no writer close; observe whether it prints within ~20 s or blocks. Remedy: Bound the stdin read (e.g. read with a short deadline or read only already-available bytes and treat timeout/no-EOF as empty), so an open pipe degrades to {} behavior instead of hanging.
- **F03-2** [minor] `crates/c3/src/hook/mod.rs:228` - run_antigravity resolves a relative --collab-dir after set_current_dir, so the same relative collab dir resolves to different directories depending on the payload cwd/workspacePaths[0]. Trigger: c3 hook --host antigravity --collab-dir <relative> with a payload cwd different from the invoker cwd. Evidence: read-code: run_antigravity extracts cwd then calls std::env::set_current_dir(&dir) before collect_lines(collab_dir, ...); collect_lines/state resolution then interprets a relative collab_dir against the new cwd. Verify: Run the hook twice with the same relative --collab-dir, once with payload cwd A and once with cwd B, and compare which collab directory is read. Remedy: Canonicalize collab_dir to an absolute path before set_current_dir (or resolve it against the pre-switch cwd).

### Prior findings

- F02-1 - still-open - budget_key still returns plan verbatim when non-empty; agy_windows still derives one group from the first agy entry only.
- F02-2 - still-open - providers.rs still groups the QUOTA/reserve lookup by (provider,engine) and shows only the first entry's key/group windows.
- F02-3 - still-open - HOST_MARKER_NAMES/PREFIXES still omit C3_HOST; scrub_host_markers still passes it to non-claude children (claude allow-list drops it).
- F02-4 - still-open - agy_windows cache path still .cache-agy-<plan>.json with no AGY_ACCOUNT key.
- F02-5 - still-open - CHILD_READ_ONLY_TOOLS still allows c3_providers (network/cache write) and c3_status wait:true (consult --wait up to 3600 s).

## Verdict: HOLD

Quota attribution (F02-1/F02-2/F02-4) and child-MCP reach (F02-5) remain, plus a new SessionStart hang risk on an open stdin pipe.

### Blockers

_(none)_

### Unproven scenarios

- Whether bounded::within/run_registered performs tree-kill of agy usage descendants on Windows and POSIX (read-only review only).
- Exact live agy usage TSV group/label spellings and reset formats beyond the fixture and parse_agy match arms.
- Antigravity hook stdin behavior when the host sends a payload larger than 1 MiB or keeps the pipe open after the payload.

### First-run checklist (observable)

_(none)_
