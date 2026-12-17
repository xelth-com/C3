# Handoff 34 - GLM (zcode): delta-review-7

Date: 2026-12-17 08:52 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: f4e2f947-0212-4b0b-ae10-ca50fa02cc4b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-7fd25dc6d4fe487e955726fd8c699b50.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-4fb5c66c427a4a50b90b4821d5fcf417` of HEAD 0150496593b5a7ab4753dfa32d97608645682c8e (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_9c36d89c-9ede-4acd-aec5-285c45d4a7a2` (source: events).
Brief: `.collab/release-0.2.23/handoffs/33-claude-delta-review-7.md` (sha256 7b4c8f433f73). Reviewed: 0150496, base 0150496593b5a7ab4753dfa32d97608645682c8e, tree sha256 2e17ba782ac4, 0 changed files.
Bridge outcome: usable reply. Wall time: 1977.2 s. Tokens: in 3098256 (cached 2882240), out 77444, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The start of a held root is now asked once and carried through enumeration, termination and report, Windows takes nothing below an unknown start, and I found no remaining double ask, no path that ends a foreign process and no untrue CHANGELOG sentence; two notes remain, neither blocking. Findings: 0 blocker, 0 major, 0 minor, 2 note (F34-1..F34-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/34-zcode-delta-review-7.reply.json`.
Raw event stream: `handoffs/34-zcode-delta-review-7.events.jsonl`.
Verbatim reply follows.

---

**1.** No second ask can win now. `HeldRoot::find` (bounded.rs:913) asks table, then handle, once; `sweep_rounds` only fills a missing start, never one from before the spawn (:77, :606); the deadline stop re-asks only what was missing at spawn (:766); `look` (:439) keeps one answer per pid. No path ends a process not ours: Windows takes nothing below a root without a start (:187) and reports all that names it (:293); with a start S a row is taken only from S on, never on a tie, and the pid is held through the sweep in all three stop paths. Linux keeps its two seconds.

**2.** Ordinary stops do not change: on Windows `started_held` answers for any child C3 holds, so an unknown start needs a denied query; a Linux zombie root is swept from spawn minus 2 s as before. Where rule 2 applies (Windows), children stay running, the stop is not confirmed, and `kill_tree_checked` now spends its whole 3 s loop, since `unsure` never empties (subprocess.rs:1302): accepted design, but no process-level test shows it (#1). No wait lost its bound; ties and orphans were reported before. One hole in F32-4 for `kill_tree_checked`: only survivors left gives `confirmed: false` with an empty `why` (#2; older than this diff).

**3.** No sentence untrue. Against the code: taken only after the parent (Linux: same tick, or two seconds for an unknown start); re-checked through the ending handle; an unreadable table stops only the run's own process, not confirmed; three seconds, five looks; reported, not ended, for ties and for all below an unknown start on Windows; the known limits.

Not read: tests outside the patch, the Linux table reader, `claude_auth.rs` and `orchestrate` past their call sites.

## Requested checks
- RC1 (workspace-write, one CI run), repo root: `cargo test -p c3 --lib` on Linux at 0150496; all pass.
- RC2 (workspace-write, one test), repo root: hook `CODEX_CONSULT_TEST_START_UNREADABLE` on a shim that started a child, then `kill_tree_checked`; the child is alive and named after about 3 s: finding #1.

---

### Findings

- **F34-1** [note] `crates/c3/src/bounded.rs:187`, `crates/c3/src/bounded.rs:293`, `crates/c3/src/engines/subprocess.rs:1302` - On Windows a held root whose start nobody knows leaves its whole tree running: nothing below it is taken, everything naming it is only reported, the stop is not confirmed, and `kill_tree_checked` runs its full three-second look loop because `unsure` never empties. This is rule 2 as designed; before this round the tree was swept from 100 ms before the spawn. Trigger: `started_held` and every table read give no start for a child C3 holds on Windows: a denied OpenProcess query, or the test hook `CODEX_CONSULT_TEST_START_UNREADABLE`. Evidence: read-code: `tree_to_reap` skips a root without a start whenever `ties_in_doubt` is set, so on Windows nothing below it reaches `out` or the frontier.; read-code: For every root without a start `doubtful_children` adds all rows naming it since `no_earlier()`, a row without a start included; `unreadable_below` then adds everything below them to `unknown`, which is never terminated.; read-code: The look loop breaks before its deadline only when `left == Left::default()`; a live entry of `found.unknown` lands in `unsure`, so with an unknown root start the loop runs the full three seconds.; inferred: `started_held` opens the pid with PROCESS_QUERY_LIMITED_INFORMATION and reads GetProcessTimes, which also answers for an exited child while C3 holds its handle; so in production the trigger needs OpenProcess to be denied.; assumed: Both drive table fixtures only; no test starts a real root whose start is unknown. Verify: Run RC2: with the hook on a real shim's pid, a child the shim started must still run and be named in `check.unverified` after about three seconds. Remedy: Nothing for acceptance. Add one process-level Windows test with the hook (child survives, is named, the loop takes about 3 s), and let the look loop of `kill_tree_checked` end early when only `unsure` is left, since another look cannot change it.
- **F34-2** [note] `crates/c3/src/engines/subprocess.rs:1344`, `crates/c3/src/engines/subprocess.rs:1318` - `kill_tree_checked` returns `confirmed: false` with an empty `why` and `unverified` when the only trouble is a process still running after the wait (the root after ten seconds plus three, or a descendant still exiting). The brief's F32-4 says every reason is named in `kill_tree_checked` too. Older than this diff: the survivors go back in the first return value. Trigger: The root does not exit within `root_exited_within(child, 10_000)` and the three-second loop, with nothing unread or unsure and the sweep finished. Evidence: read-code: `why` receives only the unread pids, the unsure pids and `stopped.incomplete(root)`.; read-code: `stop_descendants` leaves `left` at `Left::default()`, so `incomplete` never adds its 'still runs' reason on this path.; read-code: A non-empty `alive` clears `confirmed` and adds nothing to `why` or `unverified`. Verify: Trace crates/c3/src/engines/subprocess.rs:1316-1346 with `alive = [root]`, `unread` and `unsure` empty and `stopped.finished == true`: `check.confirmed` comes back false and `check.why` comes back empty. Remedy: When `alive` is not empty, push a 'pid ... still runs' line into `why` before it is joined into `check.why`.

### Prior findings

_(none)_

## Verdict: ACCEPT

The start of a held root is now asked once and carried through enumeration, termination and report, Windows takes nothing below an unknown start, and I found no remaining double ask, no path that ends a foreign process and no untrue CHANGELOG sentence; two notes remain, neither blocking.

### Blockers

_(none)_

### Unproven scenarios

- Linux: no test was run in this review. By reading, the touched tests are platform-independent (`fake_rules` forces `ties_in_doubt`, the rest branches on `cfg!(windows)`), but the sweep with `ties_in_doubt: false` is not exercised by the table fixtures.
- No process-level test on Windows of a held root whose start nobody knows: children left running and named, `kill_tree_checked` taking about three seconds.
- That OpenProcess with PROCESS_QUERY_LIMITED_INFORMATION answers for an exited child whose handle C3 still holds (`started_held` on Windows) is taken from the code, not observed here.

### First-run checklist (observable)

_(none)_
