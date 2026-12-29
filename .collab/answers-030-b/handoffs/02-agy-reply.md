# Handoff 02 - Gemini (agy): reply

Date: 2026-12-29 14:29 local. Author: Gemini (agy) (model gemini-4-carbon-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-carbon-high [agy] (provider from -Provider, model from -Model; engine agy (/home/radxa/.local/bin/agy); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (23 models).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 6 of 41 for -Provider gemini (engine applied).
Effort: nothing sent (requested max, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: feeb6cb9-518d-4929-8782-bb0dbe555447.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-carbon-high --json-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-789c2ee0912b4a788f2dfdadf5aee9a9` of HEAD 52228042668d068c2a7e63c21083692bd2ac878f (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `d8c27861-b215-41ff-aee1-e70bcd66c46c` (source: events).
Brief: `.collab/answers-030-b/handoffs/01-claude-diff-review.md` (sha256 087f7389a608). Reviewed: 5222804, base 52228042668d068c2a7e63c21083692bd2ac878f, tree sha256 5df26ba21945, 0 changed files.
Bridge outcome: usable reply. Wall time: 1740.1 s. Tokens: in 337167 (cached 8483437), out 87094, reasoning 75694.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Fourteen of the sixteen findings are closed, but F02-1 and F02-2 remain open along two concrete paths that still allow a Qwen endpoint key value to reach C3 records. Findings: 1 blocker, 1 major, 0 minor, 0 note (F02-1..F02-2, tracked in `findings.json`). Structured reply: `handoffs/02-agy-reply.reply.json`.
Raw event stream: `handoffs/02-agy-reply.events.jsonl`.
Verbatim reply follows.

---

### 1. Per-finding disposition (F02-1 to F02-16)

- **F02-1 — Not closed** (`crates/c3/src/engines/qwen.rs:726,1639`, `crates/c3/src/engines/stream.rs:84-87`; finding #1). `KeyScrub::clean` and `clean_stream` (`qwen.rs:662-829`) handle JSON escapes and `\n`-delimited parts, but `clean_stream` splits only on `\n` (`split_inclusive('\n')`, `qwen.rs:726`) whereas `read_qwen_events` splits on `\n`, `\r\n`, and lone `\r` (`stream_lines`, `qwen.rs:1639`, `stream.rs:84-87`). **Sequence:** in an endpoint Qwen review or worker turn, emit a valid `\n`-terminated `system/init` (and one read tool call for review purposes), then emit two `assistant` text objects separated by a lone `\r` holding halves of the key (`{..."sec"}\r{..."ret-value-1"}\n`), then a `\n`-terminated `result` (`result: ""`). `InitGuard::judge` (`qwen.rs:1383-1403`) ignores non-init non-JSON chunks after `seen_init`; `clean_stream` sees one chunk where `holds` is false and `stream_line` returns `Damaged`, so it neither scrubs nor withholds; `read_qwen_events` splits on `\r` and joins the unredacted key into `.events.jsonl`, `.reply.json`, handoff `.md`, and worker `report.md`.
- **F02-2 — Not closed** (`crates/c3/src/work/mod.rs:3260,3274`, `crates/c3/src/work/record.rs:1070,1388`; finding #2). Derived texts are scrubbed and `key_in_changes` blocks `--apply` (`work/mod.rs:3131-3149,3254-3299,5907-5915`, `work/isolate.rs:1637,5229`), but path scrubbing gates on `changed.iter().any(|p| k.holds(p))` (`work/mod.rs:3260,3274`). **Sequence:** run `c3 work --unrestricted --scope "src/**"` on an endpoint Qwen worker that creates `out/<KEY_VALUE>.txt` in a new untracked directory `out/`. `status_short` (`record.rs:1070`, without `-uall`) reports `"?? out/"`, so `changed` is `["out/"]` and `named` is `false`, while `record::scope_violations` (`record.rs:1388`) expands `"out/"` via `expand_path` into `"out/<KEY_VALUE>.txt"`, leaking the raw key into `run.json`, the trusted ledger, stdout (`work/mod.rs:2346`), and stderr (`work/mod.rs:2317`).
- **F02-3 — Closed** (`crates/c3-core/src/run_fs.rs:607-612`, `crates/c3/src/state_dir.rs:1797-1802,1847-1884`). `same_run_dirs` reuses the process's held binding, creates nothing (`create: false`), and verifies `contain::dir_id` equality.
- **F02-4 — Closed** (`crates/c3/src/work/mod.rs:299-325,356-374,510,1681,3901`, `crates/c3/src/work/isolate.rs:625,1093`). `select_worker` refuses inactive exact `(label, model)` matches and ranks exact model then `plan` first; `resume_worker` rechecks `plan`, route, and engine.
- **F02-5 — Closed** (`crates/c3/src/engines/qwen.rs:1943,2535-2547,2708-2765`, `crates/c3/src/consult/orchestrate/mod.rs:390,6240-6245`, `crates/c3/src/consult/orchestrate/secondary.rs:499,751,1880-1882,2112-2116`). `withhold` clears reply/thread/partial/review_guard, deletes written turn files, and propagates `withheld` to block salvage, retry, continuation, and partial reconstruction.
- **F02-6 — Closed** (`crates/c3/src/consult/orchestrate/secondary.rs:1897-1909`). Qwen read-insist salvage consumes the engine's `AttemptOutcome` `partial` first, else `run_fs::read_to_string`.
- **F02-7 — Closed** (`crates/c3/src/consult/orchestrate/mod.rs:2331-2345`, `crates/c3/src/providers.rs:3999-4031`). Effective endpoint hosts are checked via `off_endpoint` before probes or launch, preserving active same-label entries.
- **F02-8 — Closed** (`crates/c3/src/providers.rs:4010-4015,4035-4047`). `off_endpoint` resolves inactive Qwen login hosts via `qwen_login_host` (covering consult and `maintain/smoke.rs:246`), exempting unreadable/expanding settings.
- **F02-9 — Closed** (`crates/c3/src/engines/qwen.rs:1423-1430,1481-1490,1649,2012-2020`). Only `early_failure` (`is_error != false`, non-empty non-`success` subtype, empty `result`) passes before `init`; live and final guards latch refusal otherwise.
- **F02-10 — Closed** (`crates/c3/src/engines/qwen.rs:1338,1412-1420,2004-2009,2614-2620`). Conflicting later `init` sessions are refused; continuation trusts only a valid `expect_thread` on `events.init`.
- **F02-11 — Closed** (`crates/c3/src/state_dir.rs:2775-2812`, `crates/c3/src/engines/qwen.rs:380-384,2389`, `crates/c3/src/engines/mimo.rs:605-609,1639`, `crates/c3/src/work/mod.rs:1207`, `crates/c3/src/work/isolate.rs:803-806`). `engine_home` makes `CODEX_HOME` absolute and refuses homes inside `real_path(project)` before creation.
- **F02-12 — Closed** (`crates/c3/src/work/isolate/mark.rs:65-71`). `LedgerMarks::fill` applies any matching-generation ledger mark over `run.json`, keeping `run.json` for pruned rows.
- **F02-13 — Closed** (`crates/c3/src/engines/qwen.rs:2216-2238`, `crates/c3/src/work/mod.rs:1918,2994-2998,4321,6236`). `worker_model_problem` compares every `system/init` model (and requires `init` on `result/success`), failing mismatches as `died` naming both.
- **F02-14 — Closed** (`crates/c3-core/src/run_fs.rs:27-28,514-526`). `run_fs::rename` rejects link destinations via `td.symlink_metadata(&t)`; the check-to-rename replacement window is documented.
- **F02-15 — Closed** (`CHANGELOG.md:60-61`, `README.md:500-501`). Docs narrow the byte-identity promise for pre-existing empty containers and non-compact `inactive_meta`.
- **F02-16 — Closed** (`crates/c3/src/cli/telemetry.rs:299-301`). `command_with_code` emits `--collab-dir "<dir>"` whenever `args.collab_dir != ".collab"`.

### 2. New defects introduced by the answers

Aside from the two incomplete closures above (findings #1 and #2), the patch introduces no new false promise, data loss/leak, or breakage of ordinary runs. Releasing `hold_task` during `--wait` sleeps (`consult/detach.rs:2059-2061`, `work/detach.rs:507-509`) only unblocks Windows renames between read-only polls.

### Not read

Read the brief, full patch, `docs/work-mode.md`, and surrounding code in all touched files plus `stream.rs`, `subprocess.rs`, `store.rs`, `roster.rs`, `c3-core/src/qwen.rs`, `lineage.rs`, `maintain/smoke.rs`, `work/board.rs`, and `work/isolate/events.rs`; omitted `.c3/JOURNAL.md` and unrelated modules.

---

### Findings

- **F02-1** [blocker] `crates/c3/src/engines/qwen.rs:726`, `crates/c3/src/engines/qwen.rs:1639`, `crates/c3/src/engines/stream.rs:84` - KeyScrub::clean_stream splits lines only on '\n', whereas read_qwen_events splits lines on '\n', '\r\n', and lone '\r' via stream_lines, allowing an endpoint key value split across two '\r'-separated JSON records to bypass both scrubbing and stream withholding and appear unredacted in the published event stream, decoded reply, and worker report. Trigger: An endpoint-mode Qwen review or worker turn emits a valid '\n'-terminated system/init (and a tool call for review purposes), then emits two assistant text records separated by a lone '\r' on one '\n'-line carrying the two halves of the endpoint key value, followed by a '\n'-terminated success result with an empty result string. Evidence: read-code: Once seen_init is true, InitGuard::judge returns None on non-JSON '\n'-lines that carry no init marker and are not >1 MiB system events, so two '\r'-joined assistant objects pass the live stream guard (and workers do not run InitGuard).; read-code: KeyScrub::clean_stream splits raw with split_inclusive('\n'); clean() finds no contiguous or escaped key in the combined chunk because JSON framing separates the halves, and stream_line() returns StreamLine::Damaged on two '\r'-separated JSON objects, so both records are omitted from cross-part joining and published unwithheld.; read-code: read_qwen_events iterates stream_lines(events_text), which splits on lone '\r', parses both assistant records cleanly, and concatenates their text parts into the unredacted endpoint key value. Verify: Add a unit test in crates/c3/src/engines/qwen.rs passing two '\r'-separated assistant text events holding halves of KeyScrub's secret to clean_stream() followed by read_qwen_events(), and confirm that neither CleanStream::published() nor read_qwen_events().text contains the raw secret. Remedy: Split raw in KeyScrub::clean_stream on lone '\r' as well as '\n' and '\r\n' (matching stream_lines) so every record parsed by read_qwen_events goes through clean() and clean_parts().
- **F02-2** [major] `crates/c3/src/work/mod.rs:3260`, `crates/c3/src/work/mod.rs:3274`, `crates/c3/src/work/record.rs:1070`, `crates/c3/src/work/record.rs:1388` - In refresh_artifacts_for_run, scrubbing of rec.files_changed and rec.scope_violations only runs when unexpanded non-collab changed paths satisfy k.holds(p); in --unrestricted mode git status --short reports new untracked directories as 'dir/' while record::scope_violations expands them via expand_path, leaving an endpoint key value in a nested out-of-scope filename (or a non-ignored collab-dir filename in files_changed) unredacted in run.json, the trusted ledger, stdout, and stderr. Trigger: Run c3 work --unrestricted --scope 'src/**' on an endpoint-mode Qwen worker that creates a new untracked directory out/ containing out/<KEY_VALUE>.txt. Evidence: read-code: status_short runs 'git status --short' (without -uall), producing '?? out/' in files_changed, whereas scope_violations calls expand_path ('git ls-files --others --exclude-standard -- out/') and records 'out/<KEY_VALUE>.txt'.; read-code: changed filters out collab_rel and keeps 'out/' unexpanded; line 3260 computes named = changed.iter().any(|p| k.holds(p)), which evaluates to false and skips the line 3274 loop that scrubs rec.files_changed and rec.scope_violations.; read-code: rec.scope_violations and rec.files_changed are persisted directly to the trusted ledger and run.json (without KeyScrub) and printed to stdout and stderr. Verify: Run an integration test with an endpoint-mode Qwen worker using --unrestricted --scope 'src/**' where the fake worker writes out/$QWEN_TEST_KEY_VAR.txt, and check run.json scope_violations, stdout, and stderr for the raw key value. Remedy: Compute named across expanded paths as well as rec.files_changed and rec.scope_violations (e.g. checking rec.files_changed.iter().chain(&rec.scope_violations).any(|p| k.holds(p))), or unconditionally clean those path lists and map keys whenever scrub is Some(k).

### Prior findings

_(none)_

## Verdict: HOLD

Fourteen of the sixteen findings are closed, but F02-1 and F02-2 remain open along two concrete paths that still allow a Qwen endpoint key value to reach C3 records.

### Blockers

- **F02-1** `crates/c3/src/engines/qwen.rs:726`, `crates/c3/src/engines/qwen.rs:1639`, `crates/c3/src/engines/stream.rs:84` - KeyScrub::clean_stream splits lines only on '\n', whereas read_qwen_events splits lines on '\n', '\r\n', and lone '\r' via stream_lines, allowing an endpoint key value split across two '\r'-separated JSON records to bypass both scrubbing and stream withholding and appear unredacted in the published event stream, decoded reply, and worker report. Verify: Add a unit test in crates/c3/src/engines/qwen.rs passing two '\r'-separated assistant text events holding halves of KeyScrub's secret to clean_stream() followed by read_qwen_events(), and confirm that neither CleanStream::published() nor read_qwen_events().text contains the raw secret. Remedy: Split raw in KeyScrub::clean_stream on lone '\r' as well as '\n' and '\r\n' (matching stream_lines) so every record parsed by read_qwen_events goes through clean() and clean_parts().

### Unproven scenarios

- No cargo test or live Qwen CLI execution was run in this read-only review (per brief: no builds, no tests); Windows directory-handle release across --wait sleeps was verified by code reading only.

### First-run checklist (observable)

_(none)_
