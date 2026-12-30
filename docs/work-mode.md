# `c3 work` — a worker run (design v1, 2026-10-20)

Operator decision (2026-10-20): besides reviews and panels, `c3` must be able to run a roster
model as an ordinary CODING WORKER for low-stakes or test work: the model reads and edits the
repository, runs the test command it is allowed, and reports. First workers: GLM-5.3,
GLM-5.3-flash (z.ai endpoint), DeepSeek-4.1-flash (byteplus endpoint) — all through the `claude`
engine, which already drives them for reviews. Nothing about reviews changes.

## Command

```
c3 work --task <slug> --brief <file> --provider <roster label> [--model <id>]
        [--prompt <text>] [--effort low|medium|high|xhigh] [--max-turns <n>=80]
        [--timeout-sec <s>=3600] [--allow <tool pattern>]... [--collab-dir <dir>=.collab]
        [--detach] [--status [--id <id>]] [--wait [--id <id>] [--wait-timeout-sec <s>]]
        [--max-resumes <n>=3] [--quota-window-sec <s>] [--unrestricted]
```

- `--provider` names a roster entry with `"engine": "claude"` and `"roles"` containing
  `"worker"` (the EXISTING `roles` key — no roster schema change). `--model` overrides the
  entry's model id (same endpoint). Any other entry is refused with the list of worker entries;
  an entry with another engine is refused in v1 ("workers run on the claude engine only").
- `--allow` adds Claude Code `--allowedTools` patterns (repeatable), e.g.
  `--allow "Bash(cargo test:*)"`. Default allow list: `Bash(cargo test:*)`, `Bash(cargo check:*)`,
  `Bash(cargo clippy:*)`, `Bash(cargo fmt:*)`. `Bash(git:*)` is REFUSED on the command line: a
  worker never commits.
- One live work run per task; a second `c3 work` on the same task is refused while one runs.
- The prompt on stdin = a fixed worker preamble + the brief file + `--prompt`. Preamble (verbatim
  in the code, tested):
  > You are a coding worker inside this repository. Do only what the brief asks, touch only the
  > files it names or clearly implies, never run git, never leave the repository, and never
  > commit. Finish with a final report: what you changed (file list), the exact test commands you
  > ran and their result counts, any deviation from the brief and why, and what you could not do.
  The prompt is refused above 1 MiB (the engine's `MAX_PROMPT_BYTES`).

## The child

Argv (built by a pure function with a unit test, like `claude_args`):

```
claude -p --output-format stream-json --verbose --strict-mcp-config --disable-slash-commands
       --permission-mode acceptEdits --tools Read,Edit,Write,Grep,Glob,Bash
       --allowedTools <allow list joined by ','> --model <id> [--effort <e>]
       --max-turns <n> --session-id <uuid>
```

No `--restricted` (it would remove the write tools). Environment: exactly the endpoint route the
review engine uses — `ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN` (the value of the entry's
`env_key`, read at launch, never logged), `API_TIMEOUT_MS`; host markers scrubbed
(`c3_core::host::host_marker_names()`, recorded by NAME in `run.json` as `child_env_scrubbed`);
`CLAUDE_CONFIG_DIR` and `DISABLE_AUTOUPDATER=1` as for reviews. Reuse the engine's launcher
discovery (`lineage::launcher_names` / `install_launchers`) and the endpoint environment builder
in `engines/claude_auth.rs` rather than writing a second one. The prompt travels on stdin.

## The record

`<collab-dir>/<task>/work/<NN>-<provider>-<model>/` (NN = 2-digit sequence per task):

- `brief.md` — the prompt as sent (preamble + brief + `--prompt`).
- `events.jsonl` — the child's stream: the first attempt as it is, each later one behind a
  `{"type":"c3","subtype":"resume",…}` line and with the line ends at its very end reduced to one.
  (0.4.0) Secret-shaped values are taken out when an attempt has ended, before the copy is written, as
  at the end of a consultation; a record in which nothing was found is kept byte for byte. What a build
  before 0.4.0 wrote stays raw, and `--scan-secrets` does not look at `work/`. The child does not write it: its stdout
  and stderr go into the run's private storage (see "Waves 1–3"), the run is judged by what is read
  there, and `events.jsonl` (like `.stderr`) is a copy C3 makes when an attempt has ended - so it
  does not grow while a worker runs. It is also the history the next attempt is appended to: the
  trusted ledger keeps the SHA-256 of what C3 wrote, and a history that is not exactly that is left
  as it is and ends the run as `artifact_error` - before a resume or a self-fix starts a worker, and
  again before the attempt is appended. A run an earlier build left without that digest cannot be
  resumed for the same reason, whether the file is there or not. An edit saved in the very moment
  C3 puts the new version in place is kept beside it as `events.jsonl.displaced-<time>` and named on
  stderr. Where the file system has no atomic exchange (a Windows drive mounted into WSL), C3 adds the
  attempt to the end of the file and replaces nothing; an edit saved meanwhile stays and ends the run
  as `artifact_error`. A worker that could not be started leaves no `events.jsonl`.
- **Writer contract (0.2.4, F93-1):** `run.json` is written only by its owning process (the c3
  process that claimed the record, writing its own live record) or under the task admission lock
  after a re-read; a reader never writes. The status/`--wait`/resume readers persist a dead owner's
  `died` transition only through the locked recovery (`recover_dead_run`), which re-reads and
  refuses to overwrite a newer generation.
- **Secret contract (0.2.4, F89-5):** `run.json`, `report.md` and `diff.txt` pass the project's
  single sanitizer (the pack redactor — 12 secret kinds plus an entropy pass); secret-shaped
  values are redacted with `[REDACTED:<kind>]`, the same rules as a pack. `events.jsonl` and
  `.stderr` pass the same rules when they are read back (0.4.0). (The usage allow list and the argv grammar remove the most
  likely leak paths; the sanitizer is the catch-all for the report text.)
- `report.md` — the final assistant text (the `result` event's text; the last assistant text if
  the run died).
- `diff.txt` — `git status --short` before the run (the baseline) and after, plus
  `git diff --stat` after; computed by c3, not by the worker.
- `run.json` — `{task, seq, provider, model, engine:"claude", argv (no secrets — every `--allow`
  value is validated by the grammar below, so no free text travels there), child_env_scrubbed,
  started, ended, exit_code, status, pid + pid_start (the owning process — see Liveness), attempt,
  max_resumes, quota_window_sec, unrestricted, permission, turns, tool_calls: {Read, Edit, Write,
  Bash, ...}, files_changed: [...], usage, error}`. `status` is one of `done | died | timeout |
  refused | quota | running | waiting_quota | artifact_error`. `usage` is **rebuilt from an allow
  list of numeric counters** (`input_tokens`, `output_tokens`, `cache_creation_input_tokens`,
  `cache_read_input_tokens`, `total_cost_usd`, `duration_ms`, `num_turns`, and the codex/muse token
  equivalents) — never a cloned usage object, so a sentinel or secret in an extra field never
  reaches the record. `error` carries the terminal error text when the run ended `died` (e.g.
  `no terminal event`) or `artifact_error`.

### Liveness (0.2.4, F89-1)

Every `running`/`waiting_quota` record carries the OWNING process's `pid` and `pid_start` (its
start time, the anchor against pid reuse): a foreground run writes its OWN pid before it spawns the
child; a detached run's background writes its pid. A run is live only while that pid with that
start time is alive. The start grace (120 s) applies ONLY to a record that has no pid yet. So a
foreground run that lasts longer than the grace stays `running` for `--status` and still makes a
second same-task launch refuse.

### Success (0.2.4, F89-8 / F91-4)

`done` requires BOTH process exit 0 AND AFFIRMATIVE successful terminal evidence from the engine,
kept separate from message extraction: claude a `result` event with `is_error` present AND false
(and `subtype == "success"` when the stream carries a subtype) — a result missing `is_error` is
NOT success; codex the successful turn terminal `turn.completed` — an `agent_message` item alone is
NOT success; muse its explicit `completed` terminal. An error terminal or a rejecting rate-limit
takes precedence over exit 0 (→ `died`/`quota`); an empty or incomplete stream with exit 0 is
`died` with reason `no terminal event`. Exit 0 alone never establishes success.

### Artifact durability (0.2.4, F89-3 / F91-3)

Artifact write AND read failures are never swallowed: the run becomes `artifact_error` (exit
non-zero) with the error text in `run.json`, never `done`. Each attempt writes two files of its own
in the run's private storage (`attempts/.events-resume-<turn>.jsonl` and `.stderr-resume-<turn>`;
the turn is `0` for the first launch, the attempt's number, or `sf-<n>`). They are preserved until
their bytes were read AND durably appended to `events.jsonl` (flushed), then deleted. When the
result of an attempt cannot be recorded, or the coordinator died, what is left of them is copied
into the run's record directory for reading - by the failed attempt itself, by `--reconcile`, or by
`--discard`; C3 takes nothing from those copies, and a name that is taken there (a `.stderr` too) is
left alone: the copy gets a name of its own, which is printed. Output that cannot be copied is not
removed either: `--discard` refuses, and the private storage of a run in the live checkout stays
until `--reconcile --id <id>` has copied it. The separate stderr of a resumed or self-fix attempt is
meant for exactly those cases: when the attempt was recorded it is deleted without a copy - for a
run in the live checkout just before the last write of `run.json`, so it is gone if that one write
fails. `report.md` and the numbers in `run.json` are
computed from the verified stream in memory, never from the file read again.

### Admission (0.2.4, F89-2 / F91-1 / F91-2)

One task-level admission lock covers starts, resumes and the detached alarm. Under the lock the
claimer re-reads the record and validates EVERYTHING against that locked read — the permitted
status (no record for a start; `quota`/`timeout`/`waiting_quota` for a resume), exhaustion, owner
liveness, and the expected attempt generation (the resume count must be unchanged) — then computes
the next attempt number from the locked record and writes `running` + new pid/start + attempt
durably BEFORE spawning. A stale claim (the record went `done`/`exhausted` or advanced by a
concurrent resume since the caller's unlocked read) refuses before any launch. Two concurrent
`--resume` of one record: exactly one spawns.

Admission **fails closed on inspection errors** (F91-2): `run_dirs`, `read_record`, `live_run` and
`other_live_run` return errors; only a confirmed `NotFound` is absence. A directory with the `NN-`
prefix whose `run.json` exists in any form (including a replaced or permission-denied file) is a
candidate, so an unreadable record is never silently treated as an absent run — admission refuses,
naming the directory, never the contents.

No evidence check, no findings, no rating prompt: a work run is not a consultation. It does not
touch the review ledger; `c3 consult --status` does not list it.

## Detach / status / wait

Same shape as the consult flags: `--detach` starts the run in the background and prints the
work id, the record directory and the come-back commands; `--status` prints every work run of
the task (id, provider/model, status, started/ended, files changed) — exit 0 all done, 1 a run
died/timed out, 2 running; `--wait` blocks until done (bounded by `--wait-timeout-sec`, below
the host tool's limit) then prints as `--status`. Reuse `consult/detach.rs` if its machinery
fits without a `DetachArgs` explosion; otherwise a small `work/detach.rs` with a `run.json`
state field is acceptable in v1 — say which in the report.

## Quota, resume and the alarm (0.2.3)

A worker that runs out of its provider's usage limit is not a failure: it is paused and resumed
when the window reopens. The operator's wording: "we leave GLM writing code, it runs out of its
limits, they come back when the 5-hour cycle refreshes — at that moment nudge it so it starts
again."

- **Classification.** After the child ends, a rejecting `rate_limit_event`, or a result/stderr
  matching the quota wording, makes the status `quota` (not `died`). The detection is the review
  engine's own `quota_evidence` (`engines/claude.rs`), so a worker and a reviewer read one wording
  and one regex. `run.json` gains `quota: {text, reset_at: <RFC3339 utc or null>, resume_at:
  <RFC3339 utc>, resumes: <n>, exhausted: <bool>}`. `resume_at` = `reset_at` + 60 s when the
  provider gave a reset time, else now + `--quota-window-sec` (default 18000 = 5 h; a roster
  entry's `ext.quota_window_sec` overrides the default).
- **`--resume [<id>]`** (same `--task`): the run must be `quota` or `timeout`. c3 relaunches the
  child with the same argv but `claude --resume <session-id>` instead of `--session-id`, the prompt
  on stdin "Your usage limit has reset. Continue the brief from where you stopped; do not redo
  finished steps; finish with the final report." (the brief is NOT re-sent — the session has it).
  The attempt is appended to `events.jsonl` after a `{"type":"c3","subtype":"resume","n":<k>,
  "at":<utc>}` separator; `report.md`/`diff.txt`/`run.json` are recomputed over the whole record;
  `quota.resumes` increments. Resumes are capped by `--max-resumes` (default 3); past the cap the
  status stays `quota` with `exhausted: true`. The effective `max_resumes` and `quota_window_sec`
  are persisted in `run.json` at the first run and reused by a later plain `--resume` (an explicit
  flag still overrides), so following the printed `--resume` line never silently resets a custom
  cap (0.2.4, F89-6).
- **The alarm (detached runs).** The background does NOT exit on quota. It writes status
  `waiting_quota` with `quota.resume_at`, sleeps in 30 s slices until then (checking a kick file
  `<record dir>/.kick` each slice), then resumes in-process; it repeats on a further quota hit up
  to the cap. The liveness check treats `waiting_quota` like `running` (the background pid is
  alive), so `--status` reads it as running (exit 2) and the one-live-run guard still holds.
- **`--kick [--id <id>]`.** On a `waiting_quota` run it creates the kick file (the sleeper resumes
  at once). On a foreground `quota` run (no sleeper) it resumes directly — so `--kick` is a
  one-word "try now" in both cases. On any other run it refuses with the state. Like every form that
  starts a worker it refuses on a bad line of `.c3/secret-patterns`.
- **Foreground runs** on quota print the `resume_at` time and the exact `c3 work --task <t>
  --resume <id>` line, exit code 3. `--status`: `waiting_quota until <local time> (resume
  <n>/<max>)` plus the `quota` line; exit codes — `waiting_quota` counts as running (2), a `quota`
  run (exhausted or not) needs a hand (1). `--wait` keeps waiting through `waiting_quota`.
- **Secrets.** Nothing new is logged; the resume reuses the first launch's endpoint environment.

## Guards (refusals before anything starts)

- missing `--task`/`--brief`/`--provider`; brief unreadable; prompt > 1 MiB;
- the entry is not a worker (roles) or not engine claude; its `env_key` variable is unset;
- the launcher is not found; `--allow` contains `git`;
- a live work run exists for the task.
- (0.2.4, tests role) `--role` other than `tests`; `--of` without `--role tests`; a `--scope` that
  is not a valid glob; `--role tests` on the muse worker; `--of` naming a run that is not done or
  has no `patch.diff`; a tests run whose change is empty.

## Cross-model tests (0.2.4, consilium 2026-10-29)

Operator decision: the coordinator (Claude) authors the code; a roster worker of another family
writes or completes the tests. Two modes, the same mechanism: the tester sees the change and the
existing tests and writes only what is missing; or a cheap worker writes first and the
coordinator completes. The coordinator arbitrates a failing test ("code bug" or "test bug");
c3 records, never decides.

- `patch.diff` (every run): for each `files_changed` path outside the collab directory, the
  unified diff from its start content - the stored blob of a pre-dirty path (`baseline_hashes`
  now writes it with `hash-object -w`; a loose object, no commit, no ref), else HEAD's blob, else
  nothing - to its content now. Hunks are `git diff <blob> <blob>`; the header names the path.
  An untracked directory (`?? dir/`) expands to its files. Sanitized like `diff.txt`.
- `--role tests [--of <id>]`: the prompt is the work preamble, the tests preamble, the change
  between `<author-change>` tags (sanitized), then the brief. Without `--of` the change is the
  working tree against HEAD (a staged rename includes the old path's deletion); with `--of` the
  done run's `patch.diff`. `run.json` records `role`, `of` (the resolved id) and `scope`.
- `--scope <glob>` (any run; a tests run adds `tests/**`, `**/tests/**`, `**/tests.rs`,
  `**/*_test.rs`, `**/*_tests.rs`): after the run, `files_changed` outside every glob and outside
  the collab directory go to `scope_violations`; the run prints `OUT OF SCOPE` and exits 1 - on
  the first launch and on a resumed or detached run alike. Inline `#[cfg(test)]` modules live in
  source files, so a tests run names those files in `--scope`; a path scope cannot tell a test
  hunk from a code hunk there (accepted; the coordinator reads `patch.diff`). `--status` prints
  the violations but keeps its status exit code.
- Not in v1 (by the consilium): enforcing a different family (warning only, on the author's own
  provider), a fail-before/pass-after validity gate (manual for now), a `--continue` of a done
  author session (the coordinator is the author).

## Tests (harness: `cargo test && cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`)

- `work_args` unit test: the exact argv above for a sample entry, `--allow` joined, `--effort`
  present/absent, `--max-turns` default 80.
- roster selection: a worker entry is found by label; a non-worker label is refused with the
  worker list; a non-claude engine is refused; `--model` override keeps the endpoint.
- a fake launcher (cmd stub on Windows, sh elsewhere, like the existing `claude_auth` stubs)
  that echoes three stream-json lines (init, an assistant text, a result) and writes one file in
  the repo: the record directory gets all five files, `diff.txt` shows the file, `run.json` has
  `status: done`, `files_changed` = that file, `tool_calls` counted from the events.
- the preamble is tested verbatim (it is a contract with the worker).
- `--status` exit codes 0/1/2 from synthetic `run.json` files.

## Docs

README: a "Worker runs" section (what it is for, the three first workers, the refusals);
CHANGELOG: "0.2.3-dev: `c3 work`"; the plugin skill `coordinate` gets one paragraph (a worker
run is "running work" for the wait rule; the live-member rule does NOT apply to it — a worker
is expected to change the tree).

## Roster (the operator's file, edited by the coordinator, not by c3)

Add `"roles": ["worker"]` to `ZAI-claude glm-5.3`, add an entry `ZAI-claude glm-5.3-flash`
(same endpoint, `roles: ["worker"]`), add `"roles": ["worker"]` to `byteplus-claude
deepseek-v4-1-flash`.

## v1.1 engines (2026-10-21)

A work run may drive the `codex` or `muse` engine beside `claude`. `select_worker` accepts a
worker entry (role `"worker"`) on any of the three; the refusal names all three. The record
layout, the detach/status/wait lifecycle and the quota alarm are unchanged; only the child argv,
the prompt channel, the resume form and the write mode differ. The seam is `work/engines.rs`
(`enum WorkerEngine { Claude, Codex, Muse }` with per-engine argv / prompt-delivery / summary /
quota / session functions); each engine reuses the review adapter's own stream parsers
(`engines/claude.rs`, `engines/codex.rs`, `engines/muse.rs`), so a worker and a reviewer read one
event stream the same way. `run.json` gains the engine in its `engine` field and the `--status`
line shows a `[codex]`/`[muse]` suffix like the review lineage.

| engine | child argv (first launch) | prompt channel | resume | write mode |
|--------|---------------------------|----------------|--------|------------|
| `claude` | `claude -p … --permission-mode acceptEdits --tools Read,Edit,Write,Grep,Glob,Bash --allowedTools <list> --model <id> [--effort] --max-turns <n> --session-id <uuid>` | stdin | `claude --resume <uuid>` (same argv, `--session-id`→`--resume`) | the Claude Code write tools under the `--allow` list |
| `codex` | `codex exec --sandbox workspace-write --color never --json -C <repo> -m <model> [-c model_reasoning_effort="<e>"] -` | stdin (`-`) | `codex exec … resume <thread> -` (the thread parsed from the first run's stream) | the `workspace-write` sandbox — `--allow` does not apply |
| `muse` | `muse exec --json --prompt-file <brief.md> --model <id> [--reasoning-effort <e>] --workspace <repo> --approval-mode never --trust-workspace --disable-sandbox --session-id <uuid>` | `--prompt-file` | `muse exec … --session-id <uuid> --prompt-file <resume-prompt>` (same minted session) | writes + shell ON; the workspace is the write mode — `--allow` does not apply |

**`--allow` applies to claude only** (it maps to Claude Code `--allowedTools`); `run.json`'s
`permission` field states this. For codex the boundary is the real `--sandbox workspace-write`; for
muse it is the (unrestricted) `--disable-sandbox` workspace. The allow list does not apply to
codex or muse.

**The allow-list grammar (0.2.4, F89-4).** Without `--unrestricted`, every operator `--allow`
pattern must match `<Tool>`, `<Tool>(<exe>)` or `<Tool>(<exe>:*)` where `<exe>` is a plain
executable name `[A-Za-z0-9_.+-]+`, optionally followed by plain subcommand words of the same
alphabet separated by single spaces (`Bash(cargo test:*)`, `Bash(npm run lint:*)`; a word never
starts with `-`, so `Bash(python -c:*)` is refused; no `*`, no quotes, no shell operators), and the
executable is not one of
`git`, `sh`, `bash`, `zsh`, `pwsh`, `powershell`, `cmd`. `Bash(*)`, `*`, `Bash(python -c:*)` and
the like are refused, naming the position (never echoing the pattern, which could carry a
credential). The built-in default allow list is trusted and exempt from the grammar.

**`--unrestricted` (0.2.4, F89-4)** is the explicit operator opt-in (flag, or roster
`ext.unrestricted: true`): it lifts the allow-list grammar (every pattern accepted, git included)
and is **required** for the muse worker, whose `--disable-sandbox` has no shell containment. With
it, `run.json` records `unrestricted: true`. codex always keeps `--sandbox workspace-write` (a real
boundary) regardless. Treat a codex/muse/unrestricted worker's tree as the worker's to change and
review its `diff.txt` as always.

**Credentials / launch guard.** claude reuses the endpoint route (`env_key` token, host markers
scrubbed, `env: None` becomes the endpoint env). codex and muse inherit the parent environment
(`env: None`, as the review adapters do); codex relies on the ChatGPT login (a missing/unsupported
model fails the run as `died`, with the provider's message in `report.md`), and muse is guarded by
the per-token-billing / oauth launch block (`get_muse_launch_block`) before anything starts — a
set `META_API_KEY`/`MODEL_API_KEY` or a non-oauth sign-in refuses the run.

**Muse write-mode findings (probed live, muse-spark-1.3-contributor, 2026-10-21).** `muse exec`
writes files headlessly with `--approval-mode never --trust-workspace` and a `--workspace <root>`.
Running a shell command (e.g. `cargo`/`dir`) additionally needs `--disable-sandbox`: the default
shell sandbox reports "sandbox enforcement unavailable (windows_elevated setup_required)" on this
Windows host and every shell call fails without it. `--trust-workspace` IS accepted by `exec`. No
`--permission-profile` id is documented or needed; `--approval-mode never` is the headless switch.
Resume is NOT the `muse resume <id>` subcommand (interactive, no prompt/`--json`): it is
`muse exec --json --session-id <uuid>` with a fresh `--prompt-file`, and a minted `--session-id`
both creates and later continues the session (verified: a second exec on the same id recalled the
first turn's work). The byteplus worker's ark model id is `deepseek-v4-1-flash-261017` (the roster
now carries a second byteplus worker entry with it).

## Waves 1–3: Isolation, All 11 Engines, Cross-Lab Board & Passive Arena

1. **Transactional Isolated Worktrees (Wave 1a):**
   - `--isolate` runs a worker inside a retained detached worktree under temp (`c3-work-wt-<32hex>`, marked with `c3-work-keep`) seeded with `HEAD` + live dirty overlay.
   - Live-tree snapshots detect out-of-worktree writes across tracked, untracked, and git-ignored live paths plus shared `.git` admin state (`tampered: true`, blocking `--apply`); writes outside the repository remain outside worktree containment. This is detection after the fact, not a barrier: what a worker overwrote in the checkout is not restored, neither by `--discard` nor by `--revert` (which takes back an `--apply`).
     C3 cannot tell who made such a change. An edit of yours in the checkout (the collab directory is left out), or a commit, fetch or branch change in any worktree of the repository while the worker runs, blocks `--apply` too. The work is not lost then: after looking at the named paths, take it over by hand and discard the run with `--discard-reason operator`, which does not count against the worker. The worktree that `--status` names holds everything until the discard; `patch.diff` is a redacted copy for reading, and `git apply` refuses it when the run added a binary file.
     `--apply --own-changes <code>` is the other way. The refusal of `--apply` lists every path the live snapshots saw change, marks those the worker changed too, and, when C3 can take your word for them, prints the whole command with a code: the first 12 hex digits of a sha256 over the run id, its generation, how often changes were seen and the sorted list. The code fits that state only; when anything more is seen, also a path that is listed already, it is dead and the next refusal prints a new one. The trusted ledger decides: its row keeps `tampered` (never cleared), the union of the paths of all attempts (`tampered_paths`) and the confirmation (`own_changes`: code, paths, time); `run.json` mirrors both for `--status`. A `run.json` that names a change the ledger does not know is refused; one that is behind the ledger (C3 ended between the two writes: at the end of the run, or within a confirmation) is written anew from it by the next confirmation, and `--apply` prints the command for that. `.git/config` and `.git/info` can be confirmed (`c3 branches --set` writes the first), but the refusal says to read them first: git can be told there to run programs. Never confirmable: a snapshot error, an incomplete snapshot, a confirmation's check that was interrupted (C3 was stopped) when the checkout is no longer as it was before it - a commit or fetch since then counts too, a change C3 could not attribute, anything under `.git/hooks`, a row of an earlier version without a list, and a run that did not end `done` (a `check_failed` counts only when the check stopped because of the change and had passed until then). The code waives nothing else: a `--check` that was skipped or stopped runs once in the run's worktree (no self-fix, outside the repository lock, with live snapshots before and after); it must pass, and a change of the checkout during it joins the list and kills the code. It counts only for the worker's output: the files in the worktree must be the ones C3 verified when the worker ended, before the check and after it; else its result is not kept (a check that writes tracked or untracked files there leaves the way by hand). What git does not report in the worktree is not compared, as for every `--check`: ignored files, and with `core.fileMode=false` a changed mode; neither is what C3 never counts as a worker's output, the collaboration folder and the folder of its prompt. While it runs, the run counts as busy: a second confirmation, `--discard` and another worker of the task that is not provably apart are refused. When the check has ended while another C3 holds a lock, or the ledger cannot be written, C3 keeps the result and waits, without a limit, and says every minute what it waits for; stopping it then is the case of an interrupted check. Scope, the verified files, the live-versus-start comparison (an edit of yours in a file the worker changed is a conflict), the journal and the backup stay as for every `--apply`. A confirmed and applied run counts in the arena like any applied run, not as tampered. The flag works on the command line only: MCP does not offer it, a C3 child is refused, and without `--apply --id` it is refused before anything is done. `--resume`, `--kick` and the quota alarm still refuse a tampered run, confirmed or not.
   - `--apply [--id]`, `--revert [--id]`, and `--discard --discard-reason <operator|superseded|bad_code|tampered|check_failed|out_of_scope>` manage transactional landing and backup journals.
   - `--reconcile --id <id>` closes a run whose worker launch was interrupted: the ledger says `launching`, or `running` without a worker it can name, and nobody can say from the record whether a worker started. It looks for the recorded processes, their children, and processes whose command line names the run's worktree, private storage or session (on Linux also processes that work in them); when none is left, the run becomes `died` and its worktree stays for a look. Until then `--resume` and `--discard` refuse and name this command. When the ledger was closed but `run.json` could not be written, the same command finishes that. A `run.json` of another run (another generation) is left as it is, here and by every other command: the ledger alone is closed, and the message says so. It also completes a run that had finished (`done` in the ledger, its check passed) when C3 ended before `run.json` and the permission to `--apply` were written; not while the coordinator of the run is alive.
   - Finding no worker is not always proof that there is none. When the ledger names the worker of the last launch, that one is looked at, on every system. Otherwise only Windows has a trace a worker cannot lose: the pid of the coordinator that started it, or a command line that names the run; an engine like `agy` or `mimo` names nothing of the run there, and a row an earlier version wrote may have no coordinator either. On Linux and macOS a process may change its working directory and its command line and gets another parent when its own dies: what C3 sees there finds a worker, but not seeing one proves nothing. Such a run is left as it is, with the reason, and `--reconcile --id <id> --confirm-no-worker` closes it after you have looked yourself (on Linux every C3 worker has `C3_CHILD_ROLE=worker` in `/proc/<pid>/environ`). The flag replaces only that missing proof: a process that is found, a live recorded worker and a live coordinator still refuse. It is not offered through MCP.
   - `--status` and `--wait` start, stop and remove nothing. One thing they do write: a run whose coordinator died is recorded as such when they come across it. Given together with `--apply`, `--revert`, `--discard`, `--reconcile`, `--resume`, `--kick`, `--mark`, `--record`, `--recommend` or a `--board-*` mode they are refused.
   - `--discard --id <id>` also removes a run of which only the ledger is left (no `run.json`, or no run directory): it writes a closing `run.json` with `apply_state: discarded`, unless the `run.json` there belongs to another run (one that names another task or id is refused: somebody put it there). The id is matched against the records AND the ledger, whatever the state of the runs; a prefix that fits two is refused. Whether a coordinator still works on the run, or waits for its usage limit, is read from the ledger before anything else, not from `run.json`.
   - Runs in parallel admission, and the runs that forbid a change of the live checkout, are read from the ledger too: a live worker whose public record is gone or says otherwise still counts.
   - An engine's private home, the prompt files of file-reading engines and the output files of the workers live in `<codex home>/c3/work-ledger/run-rt/<repository>-<generation>/`, outside the worktree and `.collab/`. C3 records the identity of each directory it makes there, uses and removes only those, and checks right before each start of a worker that they still are the ones the launch was prepared with. A removal stays owed (tried again by the repository's next worker run, and by `--discard` or `--reconcile` of that run) when it fails, when another directory has taken the place, and when there is a directory C3 has no record of - an empty one too: an allocation that was interrupted before its record leaves one, and nothing tells it from somebody else's. The message names it; look at it and move it away.
   - The backup of an apply (`.apply-backup/` and `pre/` in the run's record directory) has to belong to you with the permissions `700`. That is checked each time it is opened, before anything is written or restored; one that was there before with other permissions is refused, not taken over. A file system without permission bits (a Windows drive mounted into WSL without `metadata`, FAT) reports every directory as open to all, so `--apply` and `--revert` refuse there. The same holds for the private stage of a deletion. On Windows these directories have the access list of their parent, and C3 does not check it.
   - POSIX limit: a rename or an unlink names a file, it does not hold it. C3 uses names of its own and checks identity and content right before each step, but it cannot stop a process that may write to the same directory from swapping such a name between two system calls; a file renamed over C3's own in exactly that step is removed without a message. The delete stages, the apply backup, the ledger and the runtime storage are private to the user (`0o700`); a temporary beside a file of the checkout and the run's record directory have the permissions of the checkout. On Windows C3 deletes the open file itself, so there a removal has no such gap.
   - One clean-up of an EARLIER version's leftovers is not durable on POSIX: a delete stage it was interrupted in can hold a second link of a file that was already put back. C3 removes that link after checking that the file is there. If another process removes the file between that check and the removal, C3 writes the content back from its open handle - but when that write fails (a full disk; C3 reports it), or C3 is killed or the machine stops before it is done, the content is lost. No second copy is made beforehand. This version makes no such second link.
   - What is private to the user is not protected from the user's own processes: whoever may write into `<codex home>/c3/work-ledger/` can change a worker's output in place, the ledger, or an engine's home.
   - `--check <cmd>` + `--max-self-fix <0..=3>` runs baseline-aware verification and bounded self-fix resumes (stopping on `no_progress` or test-weakening guards).
   - With `--isolate --check` the check runs once before the worker. A file only that run made or changed, and that the worker left as it was, is not the worker's: it is named once as `left by the check` (`left_by_check` in `run.json`), is not in `files_changed` and is not applied. What a later run of the check writes to those same files stays the check's.
   - A check sees the worktree, `--apply` carries over what git reports. So C3 notes before the worker what is on disk of the tracked files marked `skip-worktree` or `assume-unchanged` (existence, kind, content, mode) and the modes git does not see (`core.fileMode=false`), and compares before each check after it. A file marked only since then, one that cannot be read or is larger than 64 MB, and more than 10,000 such files count as a difference. What the check itself writes into a file that was marked before the worker does not; a file the check marks does, for good. `--apply` looks once more. It also keeps the worktree of an applied run, with or without a check, when a marked file in it holds a change that was not carried over, or a file has another execute bit that git did not report, and names it (`--revert` too; `--discard` only names it). A difference that is not among the reported changes makes a check that passed `unproven`: the run is `check_failed`, the stop reason names the files, and there is no self-fix. `--apply --own-changes` refuses to run its check then. Limit: files git ignores (a build cache, a `.env`) are not compared. A check that passes only because of one of them is not noticed.
   - `--status --json` emits a compact machine digest; `c3_work` exposes worker operations to MCP coordinators while staying refused inside worker/reviewer children.

2. **All 11 CLI Engines (Wave 1b; `qwen` since 0.3.0):**
   - `WorkerEngine` supports `claude`, `codex`, `muse`, `vibe`, `zcode`, `mcode`, `mimo`, `qwen`, `kimi`, `grok`, and `agy`.
   - `muse` requires `--unrestricted` (`--disable-sandbox`); `vibe`, `zcode`, `mcode`, `mimo`, `qwen`, `kimi`, `grok`, and `agy` require `--isolate` or `--unrestricted`.
   - `codex` and `muse` receive strict allow-listed child environments (foreign vendor API keys stripped).
   - `mimo` runs only on the CLI's own sign-in, for the reason given for `qwen` below: an entry with an `endpoint` is refused before anything starts, and on a resume. As a reviewer `mimo` keeps both modes.
   - `mcode` with an API key knows only MiniMax's own models from a table inside the CLI. For another model of the plan C3 describes it in the run's private configuration, with cautious limits (200,000 tokens of context, 32,000 of output).
   - When a worker counts as `done`: exit code 0 and the engine's own successful end. For `vibe` that is `outcome: finished` in the `export.json` it writes; without that file, a message as the last thing the main session did, with no tool call open. For `grok` it is the stop reason `end_turn` (or none recorded); any other reason is `died` and is named. A damaged line in the event stream does not fail a run that has its engine's end: `stream_damage` in `run.json` holds the line numbers of `events.jsonl`, and the summary and `--status` say it. Without that end the run is `died` and the reason says that the stream is damaged and where.
   - A stop that is not confirmed says why. On Linux every engine child carries `C3_TURN=<uuid>`; what still carries it after the stop is named with pid and name, and is left running.
   - `qwen` gets the four read tools plus `write_file`, `edit` and `run_shell_command`, in a private home of the run and with no folder trusted, so an `AGENTS.md` or `.qwen/` of the repository is not loaded: put into the brief what the worker has to know. `HOME` is that private home; `CARGO_HOME` and `RUSTUP_HOME` point to yours. It runs only on the CLI's own sign-in (`login`). An entry with an `endpoint` is refused before anything starts, and on a resume: a worker could write a key it holds anywhere, and C3 cannot keep it out of the record. Sign in with `qwen` and use an entry without `endpoint`, or run the same plan through the `claude` engine. Limits: its shell can write outside the worktree (as with every engine without a sandbox) and can read your Qwen settings file, where the CLI keeps the key. C3 does not have that key, so it cannot take it out of what the worker writes, and it does not compare the file before and after, as it does for a reviewer.

3. **Disjoint Parallel `--scope` & Cross-Lab Pointer Board (Wave 2):**
   - Multiple `--isolate` runs on one task run concurrently when every live run and incoming run declare non-empty `--scope` globs that are provably disjoint (`scopes_disjoint`).
   - `<collab>/<task>/board/board.json` stores capped (<=280 chars), redacted, pointer-only messages (`--board-read`, `--board-post`, `--board-resolve`), injected inside `<UNTRUSTED_BOARD_CONTEXT>` tags and harvested from `BOARD_NOTE:`, `INPUT_REQUIRED:`, and `POINTER:` lines.

4. **Findings Tags & the Workers' Record (Wave 3):**
   - `c3 findings --same-as <id> --odc <tag>` deduplicates and tags findings with closed ODC categories without changing status formats.
   - `c3 work --record [--task <t>] [--task-kind <k>] [--json]` adds up what the `run.json` files say of each worker (applied, reverted, discarded, checks, `c3 finish` survival ratios) with zero extra LLM runs. It is each worker's own record and no ranking: every worker had other tasks. `--arena` is its old name and still works.
   - A run that ended without a result (`died`, `timeout`, `artifact_error`, or `quota` past its resumes or discarded, also while it waited; `exhausted` in old records) is no defeat: the worker did not take part. It is counted as `no-answer` (`no_answer` in the JSON), neither as judged nor as rework. What it left behind still counts once somebody judged it: a check that ran and failed, a revert, a tampered tree, a discard with the reason `bad_code`, `check_failed` or `out_of_scope`; and work that was applied counts as judged. `--recommend` names such runs when it knows nothing else of a worker.
   - `c3 work --task <t> --mark <as_asked|corrected|redone> --reason "<one line>" --id <run>` keeps the coordinator's own word on a finished run beside the facts: taken as it came, had to be corrected, done again by the coordinator. The steps name what happened, not how much it pleased. The mark (`coordinator_mark`: `mark`, `reason`, `marked_at`, `changed_at`) is written under the repository lock and the task's admission lock, first into the run's row in the trusted ledger, then into `run.json`; when the ledger no longer has the row (old finished ones are pruned), into `run.json` alone. One mark per run: marking again replaces step and reason, keeps the time of the first mark and notes the time of the change. Refused: a run without a result (any status but `done` and `check_failed`, in `run.json` or in the ledger), a run whose coordinator has not ended yet, a reason that is empty, longer than 280 characters, more than one line or looks like it holds a key, and every call inside a C3 child. `--status` shows the mark, `--record` counts the marks per step (`marks` in the JSON); both take it from the ledger when C3 ended before it was in `run.json`, and `--recommend` does not read them. In MCP: `c3_work` with `action: "mark"`.
   - `c3 work --recommend [--task-kind <k>] [--json]` recommends the cheapest healthy worker tier (`NearFree` -> `Economy` -> `Frontier`), filters out `OUT` providers on quota/auth cooldown, and auto-escalates past tampered runs, high rework (`>= 45%` over `>= 3` runs), or low survival (`< 50%` over `>= 3` runs).
   - Within one tier `--recommend` keeps the roster's order, with one tie-breaker: a worker whose plan has a weekly or monthly window that was read, is less than half used and has a known reset goes first; of several the one that resets first, at the same reset the one with the most left. It reads what is recorded locally (the last readings of `c3 providers`, the codex rollouts) and asks no vendor, so run `c3 providers` before it; a reading over an hour old says its age. A plan with a window that is used up right now gets no preference. When that is why a worker is taken before another healthy one, the output says so (`taken before the other healthy workers of its tier because its allowance would expire soonest: wk 3 % used, resets Mon 19:00`), and the JSON has it as `allowance`. The tier, the health state and the rework rules decide first.

## An allowance that would expire

`c3 providers` names plans whose weekly or monthly window resets within a day mostly unused. A
reviewer seat cannot always spend them: a panel leaves out the coordinator's own lab, so under a
Claude coordinator the Claude models of the Antigravity plan (`anthropic-agy`, engine `agy`) sit only when
somebody names them. A worker does not review the coordinator's reasoning, so that rule does not
touch it. Give the entry the worker role in the roster (`~/.codex/codex-consult-roster.json`):

```json
{ "provider": "anthropic-agy", "engine": "agy", "model": "claude-sonnet-5-5-high",
  "panel": "light", "roles": ["worker"] }
```

Everything else of the entry stays as it is: `roles` changes neither who may review nor who may
accept. Then:

```
c3 work --task <slug> --brief <file> --provider anthropic-agy --isolate --scope "<glob>" --check "<command>"
```

`agy` has no write containment of its own and needs `--isolate`. With two worker entries under one
label the first one runs; `--model <id>` names the other. The Gemini and the Claude models of that plan
have separate windows, so work on one leaves the other alone. A Claude window that has not been used
has no reset (`agy usage` prints none): nothing of it expires until the first use starts its week, and
until then `--recommend` gives it no preference.

