# Handoff 02 - Gemini (agy): reply

Date: 2026-12-29 19:09 local. Author: Gemini (agy) (model gemini-4-neon-xhigh, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-neon-xhigh [agy] (provider from -Provider, model from -Model; engine agy (/home/radxa/.local/bin/agy); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (23 models).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 1 of 41 for -Provider gemini (engine applied).
Effort: nothing sent (requested max, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: 61f5dd75-31f5-48a9-a96e-3f364c73e721.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-neon-xhigh --json-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-c2b7526dd3e14f98915196cd68240f8c` of HEAD 872d2a0bfcaabbd7817c759cc18ba930ad871399 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `faa9a974-6b4d-40a9-b8f8-c41e04be13dc` (source: events).
Brief: `.collab/answers4-030-neon/handoffs/01-claude-closure.md` (sha256 dae2fc9e1136). Reviewed: 872d2a0, base 872d2a0bfcaabbd7817c759cc18ba930ad871399, tree sha256 ae48b202dca0, 0 changed files.
Bridge outcome: usable reply. Wall time: 427.2 s. Tokens: in 256593 (cached 2153596), out 62586, reasoning 55149.
Engine turns: 1.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Findings 1, 2, 5, and 6 are closed as ruled without introducing regressions, and the rejection of findings 3 and 4 holds for all released versions. Findings: 0 blocker, 0 major, 0 minor, 2 note (F02-1..F02-2, tracked in `findings.json`). Structured reply: `handoffs/02-agy-reply.reply.json`.
Raw event stream: `handoffs/02-agy-reply.events.jsonl`.
Verbatim reply follows.

---

## Verdict: ACCEPT

All four rulings requiring code changes (findings 1, 2, 5, and 6) are closed in the patch (`1738d08`..`872d2a0bfcaa`), no new blocking or major defect was introduced, and the rejection of findings 3 and 4 is sound for every released version.

## Q1. Closure of findings 1, 2, 5, and 6

- **Finding 1 (interim text behind a tool call) — Closed.** `KeyScrub::clean_parts` (`crates/c3/src/engines/qwen.rs:795-820`) no longer moves joined text into the last part: literal matches across parts are replaced in place at their original offsets, and if `self.holds(&parts.concat())` still holds afterward (e.g., a value hidden behind split JSON escapes), every part is cleared and `Split::Unplaced` is returned. `clean_stream` propagates `Split::Unplaced` via `Split::max` across both `answer_texts` and `each_text` (`crates/c3/src/engines/qwen.rs:743-763`). `publish_scrubbed` fails whenever `events.unplaced` is true (`crates/c3/src/engines/qwen.rs:1097-1102`), triggering `withhold` (`crates/c3/src/engines/qwen.rs:2585-2615,2777-2829`) and the orchestrator's `withheld` guards (`crates/c3/src/consult/orchestrate/mod.rs:6073-6079`; `crates/c3/src/consult/orchestrate/secondary.rs:1848,2149`) so nothing of the turn is kept, salvaged, or continued. `CHANGELOG.md:51` matches this contract.
- **Finding 2 (partial event file) — Closed.** `publish_scrubbed` (`crates/c3/src/engines/qwen.rs:1082-1125`) opens each destination via `c3_core::run_fs::create(to)?` and pushes `to` to `made` immediately upon successful open, before calling `f.write_all(text.as_bytes())`. A destination whose open is refused (directory, symlink, non-regular file) returns `Err` before `made.push` and is left untouched. Any subsequent write failure (or failure on the other stream file) exits the closure (closing `f`, safe on Windows) and runs `remove_withheld` over every path in `made` through `run_fs::remove_file`.
- **Finding 5 (short record without text) — Closed.** `CleanStream::record` (`crates/c3/src/engines/qwen.rs:873-895`) removes the `!read.text.trim().is_empty()` requirement and gates preservation solely on `Some(init) if read.guard.is_none()`. Empty text parts are dropped by `parts.retain(|p| p["text"] != "")` (retaining `tool_use` entries where `p["text"]` is `Null`); when tool calls exist without text, `{init}\n{line}{assistant}\n` preserves the accepted `init` and synthetic `tool_use` parts for `qwen_turn_salvage` and `format_partial_body`, while `qwen_salvage` still returns `None`. When neither text nor tools exist, `{init}\n{line}` is written. Streams with no `init` or `read.guard.is_some()` still emit only `{line}`.
- **Finding 6 (later run in `--wait`) — Closed.** `work::detach::query` (`crates/c3/src/work/detach.rs:485-516`) makes `waiting` mutable and appends each run ID observed in a pending status on any poll (`if !waiting.contains(&r.id) { waiting.push(r.id.clone()); }`). Each poll checks disappearance against the full `waiting` vector (`crates/c3/src/work/detach.rs:497-502`), returning `refuse(...)` (exit `1`) if any previously observed pending run vanishes—even when earlier runs completed `done`. Covered by `a_wait_says_when_a_later_runs_record_is_gone` (`crates/c3-cli/tests/run_dirs_swap.rs:576-628`).

## Q2. New defects

None that break an ordinary run, invalidate a promise, or lose/leak data. Two tech-debt `note` observations are recorded in `findings[]`:
- Finding #1: in `publish_scrubbed`, when `raw.events` fails, the second loop iteration still writes and immediately deletes `to.stderr` (and can overwrite `done`'s error if `to.stderr` also fails); pre-existing structure, no leak or retained output.
- Finding #2: the new Unix-only `--wait` regression test uses fixed sleeps (`1.5 s` / `5 s`) and finishes while its detached `--isolate` workers are still sleeping.

## Q3. Ruling on findings 3 and 4 for released versions

The ruling is not wrong for any user of a released version. `0.2.28` is the latest release (`CHANGELOG.md:21-29, 51-54, 152`) and has no `qwen` engine. None of the ten worker engines shipped in `0.2.21`–`0.2.28` (`claude`, `codex`, `muse`, `vibe`, `zcode`, `mcode`, `mimo`, `kimi`, `grok`, `agy`) ever wrote `.unredacted` capture markers or a `key_in_changes` field (`docs/work-mode.md:64-66`; `crates/c3/src/work/mod.rs:780-810`; `crates/c3/src/work/record.rs:140-230`). Both artifacts existed only in unreleased `0.3.0` development builds (`06107e5`) for endpoint `qwen` workers, which `0.3.0` refuses before launch and on resume (`crates/c3/src/work/mod.rs:795-805`). Only someone who ran that unreleased development build could have such retained state.

## Not read

Git history of `06107e5`, `.c3/TECH_DEBT.md`, CI logs for `872d2a0bfcaa`, and modules unrelated to `qwen` scrubbing, `run_fs`, `consult/orchestrate`, `work/detach`, and worker launch/recovery paths.

---

### Findings

- **F02-1** [note] `crates/c3/src/engines/qwen.rs:1089`, `crates/c3/src/engines/qwen.rs:1113` - In publish_scrubbed, when the raw.events iteration fails (for example due to events.unplaced or a partial write error), the second loop iteration still scrubs and writes to.stderr before remove_withheld deletes it, and a second error writing to.stderr overwrites the raw.events error in done. Trigger: An endpoint qwen turn whose raw.events fails withholding (e.g., split JSON escapes) while raw.stderr exists and to.stderr either succeeds (unnecessary create+unlink) or also fails (masking the events error). Evidence: read-code: The loop over [(&raw.events, &to.events), (&raw.stderr, &to.stderr)] runs write(to, &k.clean(&text)) on the second iteration even when done is already Err, pushes to.stderr to made, overwrites done if written is Err, and then deletes all entries in made after the loop. Verify: Add a unit test in crates/c3/src/engines/qwen.rs with events.unplaced == true and an unwritable to.stderr, asserting that the returned error still reports the events withholding reason and to.stderr is not created when writable. Remedy: When done is already Err before the raw.stderr iteration, remove raw.stderr without creating to.stderr, and preserve the first error in done.
- **F02-2** [note] `crates/c3-cli/tests/run_dirs_swap.rs:576`, `crates/c3-cli/tests/run_dirs_swap.rs:612` - The new regression test a_wait_says_when_a_later_runs_record_is_gone relies on fixed wall-clock sleeps (1500 ms and 5000 ms against 12 s and 20 s detached workers) and exits while both detached --isolate workers are still sleeping, leaving their temp worktrees un-discarded and creating potential CI timing sensitivity under load. Trigger: Running crates/c3-cli/tests/run_dirs_swap.rs on a heavily loaded Linux host where c3 work --wait startup exceeds 1500 ms or 02- registration exceeds 5000 ms. Evidence: read-code: The test sleeps 1500 ms after spawning c3 work --wait before starting the 02- run, sleeps 5000 ms before moving 02- away, asserts waiting for 1 work run, and drops Env (removing only e.work) without waiting for or discarding the two sleeping isolated workers. Verify: Run cargo test -p c3-cli --test run_dirs_swap a_wait_says_when_a_later_runs_record_is_gone repeatedly under CPU load and check temp for leftover c3-work-wt-* directories. Remedy: Synchronize test transitions on observable state (e.g., waiting until --wait prints its initial line and until 02- has been observed across a poll) and keep worker sleeps minimal or clean up their retained worktrees after the wait exits.

### Prior findings

_(none)_

## Verdict: ACCEPT

Findings 1, 2, 5, and 6 are closed as ruled without introducing regressions, and the rejection of findings 3 and 4 holds for all released versions.

### Blockers

_(none)_

### Unproven scenarios

- A real mid-write_all I/O failure (such as ENOSPC after run_fs::create succeeds on to.events) is verified by code inspection only; the unit test in crates/c3/src/engines/qwen.rs exercises an open refusal (directory target) rather than a partial write failure.
- Windows execution of publish_scrubbed partial-write cleanup and c3 work --wait disappearance detection for a later pending run (run_dirs_swap.rs is #![cfg(unix)], and CI for 872d2a0bfcaa was still running at review time).
- Live execution against qwen CLI 0.31.0 in endpoint mode for split JSON escapes and no-text tool-only timeouts (this consultation is read-only and ran no commands).
- Absence of .unredacted files or key_in_changes: true records on the maintainer's board (accepted from the brief; git history of 06107e5 and host state outside this throwaway worktree were not inspected).

### First-run checklist (observable)

- [ ] CI for commit 872d2a0bfcaa finishes green on both Linux and Windows, including the qwen unit tests in crates/c3 and run_dirs_swap (with a_wait_says_when_a_later_runs_record_is_gone) on Linux.
- [ ] On the first real endpoint qwen consultation that succeeds, output reports usable reply with exit code 0, handoffs/NN-qwen-<slug>.events.jsonl starts with an accepted system/init event and contains zero occurrences of the endpoint key value, and no c3-turn-* files remain in <codex home>/c3/qwen-home.
- [ ] On an endpoint qwen turn withheld due to unplaced split escapes or write failure, output prints WARNING: C3 could not write the qwen turn's output without the value of <ENV_KEY> ...; the reply is withheld (naming only the variable, never the value), exit code is non-zero, no .events.jsonl or .reply.json remains in handoffs/, and no continuation or salvage is created.
- [ ] On a timed-out endpoint qwen turn with tool calls, no assistant text, and a split key in tool results, handoffs/NN-qwen-<slug>.events.jsonl begins with the accepted init line followed by the {"type":"c3","subtype":"withheld",...} line and synthetic tool_use parts, and .partial.md prints **Tool calls (<N>):** with N matching the actual tool calls rather than 0.
- [ ] On a real c3 work --task <t> --wait run where a second isolated worker starts during the wait, --wait stays active after the first finishes; if a waited run's record disappears, stderr prints the record of run <id> is not in <work_root> any more; stopped waiting, the run was not touched and the command exits 1.
