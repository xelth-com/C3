# Handoff 44 - Gemini (agy): client-neon

Date: 2026-12-20 19:16 local. Author: Gemini (agy) (model gemini-4-neon-xhigh, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-neon-xhigh [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (23 models).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 1 of 39 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: e89cf1e8-67bc-4243-a6e4-673181629024.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-neon-xhigh --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-566a6ebe29e248f49a33c5bea11c0be1` of HEAD 02b29fc1a34fbe73c6cec34df9d28ccc48777b9a (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage gemini :: gemini-4-neon-xhigh in this task's ledger; other lineage(s): openai :: gpt-6.3-astra, mistral :: mistral-5-flash [vibe], meta :: muse-spark-1.3-contributor [muse], zai :: GLM-5.4 [zcode], minimax-claude :: DeepSeek-Flash [claude], mistral :: mistral-large-4 [vibe]; 1 unverified rollout candidate(s) are never parents). Result thread: `00c65903-7b8f-4a11-91c6-7a7729de1d16` (source: events).
Brief: `.collab/votes-b/handoffs/42-claude-client-second-closure.md` (sha256 f613403bc099). Reviewed: 02b29fc, base 02b29fc1a34fbe73c6cec34df9d28ccc48777b9a, tree sha256 c6535e8748e1, 0 changed files.
Bridge outcome: usable reply. Wall time: 751.1 s. Tokens: in 407026 (cached 5029111), out 86279, reasoning 74871.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All twelve findings from F41 are closed without introducing a counterexample to K1-K23, and whole-client inspection found no sequence violating signing authority, wire forms, run allowance, or deletion guarantees. Findings: 0 blocker, 0 major, 0 minor, 3 note (F44-1..F44-3, tracked in `findings.json`). Structured reply: `handoffs/44-agy-client-neon.reply.json`.
Raw event stream: `handoffs/44-agy-client-neon.events.jsonl`.
Verbatim reply follows.

---

**ACCEPT — 0 C findings and 3 notes.** All eleven blockers (F41-1..F41-11) and the note (F41-12) from Astra's closure pass are closed; none of the answers introduces a counterexample to K1–K23 or the disclosure/deletion promises, and full inspection of the client found no remaining C.

## 1. Closure of F41-1..F41-12

| Finding | Decision | Basis |
|---|---|---|
| F41-1 | Closed | `telemetry/answer.rs:11` (`whole_body`) rejects any response with `Transfer-Encoding`, requires `Content-Length <= 65_536`, successful read, and exact byte count match; `votes/wire.rs:116` uses it. |
| F41-2 | Closed | `complaint.rs:301` (`read_record`) distinguishes `NotFound`, `InvalidData`, and I/O errors; `forget_inner` (`complaint.rs:727`) returns exit 1 with an unknown-state message on any read/parse failure during resume. `stored_reference` (`complaint.rs:1042`) also refuses unreadable `forget-pending.json` or `refs.ndjson`, preventing `--local` from deleting proof. |
| F41-3 | Closed | `delete_instance` (`complaint.rs:562`) sets `redirects(0)` and requires `(200..300).contains(&code)`. `complain_to` (`complaint.rs:160`) likewise disables redirects and requires 2xx. |
| F41-4 | Closed | `delete_instance` (`complaint.rs:569`) reads through `whole_body` and requires explicit `"ok": true`; read/size errors no longer fall through to `Ok(())`. |
| F41-5 | Closed | `public_ref` is `Option<String>` on `ForgetMeArgs` and `TelemetryArgs` (`cli/telemetry.rs:39,95`); empty or whitespace-only values are refused with exit 1 before prompts, C4, or `telemetry::forget`. |
| F41-6 | Closed | `send_due` (`votes/client.rs:455,489`) records non-confirmed answers for vanished or already-`.ok` files in `missing`/`away` via `name_once` and reports each distinct answer. |
| F41-7 | Closed | `spool.rs:127` (`wait_a_little`) caps each sleep to `left.min(25ms)` and returns `false` once `started.elapsed() >= wait`, preventing overruns and post-deadline lock attempts. |
| F41-8 | Closed | `VOTES_NOTICE` (`telemetry/mod.rs:61`) and `README.md:602` present mixed-mark cases as an example of playerless messages rather than equating non-counting with playerless snapshots. |
| F41-9 | Closed | `key_words` and `sent` (`votes/client.rs:781-851`) state only what the files hold without predicting what another run will observe or send during retirement. |
| F41-10 | Closed | `sender.rs:165` (`start_sender_to`) refuses to spawn a detached sender whenever `hub.base.is_empty()`. `CHANGELOG.md:61` and `backfill.rs:261` align. |
| F41-11 | Closed | `retry_words` (`complaint.rs:321`) reports `"its record cannot be read"` without promising `--public-ref` succeeds; `print_status` (`cli/telemetry.rs:531`) drops the rewrite promise; `forget_inner` (`complaint.rs:861`) distinguishes an existing record from a missing salt. |
| F41-12 | Closed | `c3-core/src/test_hooks.rs:133` and `maintain/env.rs:183` iterate `std::env::vars_os()`. |

## 2. Counterexamples in the answers

None (0 C). Every changed code path keeps K1–K23, and the revised notice, README, changelog, `--sent`, `--status`, `--forget`, and `forget-me` sentences match the implementation.

Three non-blocking notes remain in the changed code:
- **Finding #1 (`votes/client.rs:463,485`)**: in `send_due`, the catch-all arm adds `"the hub answered 410"` to `kept` even though C7 reports `410`. If an earlier due message in the same sender was confirmed or refused and a later one receives `410`, `(the hub answered 410)` is appended to the preceding count (e.g., `1 sent to <intake> (the hub answered 410); ...`).
- **Finding #2 (`telemetry/answer.rs:15`)**: `whole_body` reads only `resp.header("content-length")` and parses with `u64::from_str` (which accepts leading `+`), rather than requiring a single digits-only `Content-Length` header. Not reachable from RFC-compliant HTTP responses.
- **Finding #3 (`cli/telemetry.rs:205`)**: `run_forget_me` suggests `"run the command again, or name the reference with --public-ref <ref>"` for any `stored_reference` error; when `forget-pending.json` (rather than `refs.ndjson`) is unreadable, `--public-ref` still fails closed inside `forget_inner`.

## 3. Whole-client audit (K1–K23 and core safety properties)

No counterexample (0 C) across `c3-votes-client`, `telemetry/votes/*`, the hooks (`consult`, `panel`, `detach`, `findings_tool`, `arena`, `cli/*`), and stage 1 (`c3-core/src/{arena,findings}.rs`):
- **Signing authority**: `key.sign` is invoked only at `votes/client.rs:261` (C2, `Payload::Case`, using the locked read's active usable key) and `votes/client.rs:647` (C5, `Payload::Forget`, reading `arena.key.retiring` anew right before posting to that key's intake). `send_due` re-validates each queued file via `decode_message_file`.
- **Three wire forms only**: only `Payload::Case` (forms 1–2, switching to `over` past `Limits::V2`) and `Payload::Forget` (form 3) are constructed or accepted; no GitHub forms exist (R23).
- **Allowed runs only**: `Run::read` snapshots `allowed` before `show_first_run_notice`, propagates it via `and(by_starter)` to detached runs and panel members, blocks `Plugin`/`Child`/`ReviewerWorktree`, and fails closed on invalid or non-Unicode `CODEX_CONSULT_TELEMETRY`. Dry runs, `--sent`, `--status`, and `--flush` never send votes.
- **Deletions**: C4 runs regardless of switches with no precondition before `retire`, loops up to 8 rounds until `None`, removes `arena-msg/<k>` before `arena.key.retiring`, requires a complete `Content-Length` 200 confirmation, and returns nonzero on any error. `c3 forget-me` runs C4 first, leaves arena files untouched in its other steps, and exits nonzero if C4 did.

## Scope not read

Read-only consultation: no commands, tests, binary, or live hub turn were run. Not read: `crates/c3-votes/src/` (previously accepted), `crates/c3-votes/tests/votes_model*`, vector files/generators, test bodies outside patch hunks, `telemetry/{classes,event}.rs`, external `ureq 2.12.1` sources, excluded `consult/effort.rs`, and `votes-b-delta` handoffs.

## Requested checks

- **RC1** (repo root, read-only, budget 10 min): run `cargo test -p c3-votes -p c3-votes-client -p c3 --test telemetry`, `cargo test -p c3-cli --test arena_votes`, and `cargo clippy --workspace --all-targets -- -D warnings` on commit `02b29fc1a34f`. Settled when all pass with zero warnings, confirming F41-1..12 and K1–K23.
- **RC2** (isolated home, workspace-write + network, budget 15 min): repeat the live turn on the final candidate binary (notice run -> panel -> decisions -> send -> `c3 arena --forget` -> second forget). Settled when the real hub returns non-chunked `Content-Length` answers, acknowledgements rename to `.ok`, deletion confirms and removes key/messages, and the second forget reports no key (K12, K15–K17, R40).

---

### Findings

- **F44-1** [note] `crates/c3/src/telemetry/votes/client.rs:463`, `crates/c3/src/telemetry/votes/client.rs:485` - In send_due, the catch-all answer arm appends 'the hub answered 410' into kept even though 410 is handled and reported by C7, so a confirmed or refused message followed by a 410 in the same sender run attaches '(the hub answered 410)' onto the preceding count. Similarly, if a 413 whose set_due failed precedes a 410, counts is empty because gone suppresses waiting and the 413 status is not appended (the file-change error and C7 lines are still printed). Trigger: Queue two due messages for one active key; have the hub answer the first with a confirmed 200 (or 413) and the second with 410 during a single sender run. Evidence: read-code: The missing-file arm guards with reaction.key.is_none() with the comment 'what a 410 did is said with C7', while the final catch-all arm unconditionally runs name_once(&mut kept, &reply.words()).; read-code: When counts is non-empty (e.g. sent > 0 or refused > 0) and kept is non-empty, kept is appended in parentheses to counts[last]; when counts is empty (e.g. set_due failed on 413 so refused == 0, followed by 410 setting gone = true), kept is not printed. Verify: Add a unit test in crates/c3/src/telemetry/votes/tests.rs with two due messages answered [200 confirmed, 410] and inspect the sender summary line to confirm '(the hub answered 410)' is not attached to '1 sent to ...'. Remedy: Guard the catch-all arm with reaction.key.is_none() so 410 is not pushed into kept, and only attach kept to a refused/waiting count (or emit kept separately if a prior non-410 error occurred before a 410).
- **F44-2** [note] `crates/c3/src/telemetry/answer.rs:15` - whole_body reads only the first Content-Length header via resp.header("content-length") and parses it with u64::from_str, which accepts a leading '+' and does not reject responses carrying multiple Content-Length headers. Not reachable from RFC-compliant HTTP/1.1 responses, so not a counterexample, but stricter header parsing is trivial defense in depth. Trigger: A non-RFC-compliant intermediary or server sending duplicate Content-Length headers (e.g. 'Content-Length: 96' and 'Content-Length: 200') or a signed length ('Content-Length: +96'). Evidence: read-code: whole_body checks resp.has("transfer-encoding") and then parses resp.header("content-length")?.trim().parse::<u64>(), without checking resp.all("content-length").len() == 1 or requiring ASCII digits only. Verify: Add a unit case in crates/c3/src/telemetry/votes/wire.rs sending two conflicting Content-Length headers and one with '+11', asserting reply.body is empty. Remedy: Require resp.all("content-length") to contain exactly one value whose trimmed bytes are non-empty ASCII digits before parsing as u64 (and reject says > ANSWER_MAX before draining the body).
- **F44-3** [note] `crates/c3/src/cli/telemetry.rs:205` - When stored_reference fails because forget-pending.json (rather than refs.ndjson) cannot be read, run_forget_me prints 'run the command again, or name the reference with --public-ref <ref>', even though supplying --public-ref while forget-pending.json remains unreadable still fails closed inside forget_inner. Trigger: Make forget-pending.json unreadable (e.g. sharing denial or a directory of that name) and run c3 forget-me --yes, then follow the hint with c3 forget-me --public-ref <valid> --yes while the file remains unreadable. Evidence: read-code: stored_reference returns Err for an unreadable forget-pending.json or an unreadable refs.ndjson.; read-code: run_forget_me formats the same unread message suggesting '--public-ref <ref>' for both error sources.; read-code: forget_inner calls read_record(dir) under the locks and returns exit 1 on any non-InvalidData read error even when an explicit public_ref was provided. Verify: Inspect stdout of c3 forget-me --yes with an unreadable forget-pending.json and confirm the message only advises retrying once the record can be read. Remedy: Omit the '--public-ref <ref>' suggestion when the unreadable file is forget-pending.json, keeping it only when refs.ndjson could not be read.

### Prior findings

_(none)_

## Verdict: ACCEPT

All twelve findings from F41 are closed without introducing a counterexample to K1-K23, and whole-client inspection found no sequence violating signing authority, wire forms, run allowance, or deletion guarantees.

### Blockers

_(none)_

### Unproven scenarios

- No tests, clippy checks, or candidate binaries were executed in this read-only consultation; local test counts and CI status remain secondhand evidence.
- The final candidate binary's live end-to-end turn against the production hub (including verifying that production and any reverse proxy always emit non-chunked Content-Length responses for /v2/arena and DELETE /v2/instances) has not yet been observed.
- Concurrent OS-level lock contention, Windows file-sharing denial during interactive forget-me prompts, and Unix non-Unicode environment propagation were verified by code inspection rather than live execution.
- External ureq 2.12.1 internals, previously accepted crates/c3-votes/src, the exhaustive model/adapter, vector corpora, and telemetry/{classes,event}.rs were not read directly in this pass.

### First-run checklist (observable)

- [ ] Record the exact candidate binary version and commit hash before starting in an isolated CODEX_HOME and real HOME.
- [ ] On the first eligible consultation without a level-2 notice-shown marker, observe the updated arena votes notice on stdout, notice-shown written as 2 afterward, no "arena" mark in sessions.json for that run, no arena.key created, and zero POSTs to /v2/arena.
- [ ] On the next eligible panel (including a detached run), observe one arena.key (0600 on Unix, 0700 folder) bound to the configured intake, one 32-hex "arena" mark per completed member in sessions.json, and a single end-of-panel sender output line; verify a telemetry-off run creates no key, mark, snapshot, or request.
- [ ] After recording decisions via c3 findings (--status/--severity/--same-as), inspect the queued file under arena-msg/<voter>/<name>: confirm due time is within 24 h, the body decodes as form 1 or form 2 with rules=1 and no raw record text, seed hex, or task paths, and c3 arena --sent prints the message word for word matching disk state.
- [ ] When the message is due, run c3 arena and observe HTTP 200 responses from the real hub carrying Content-Length without Transfer-Encoding: chunked, the queued file renamed to <name>.ok, one sender summary line, and zero /v2/arena POSTs from c3 telemetry --status or c3 telemetry --flush.
- [ ] Run c3 arena --forget (with CODEX_CONSULT_TELEMETRY=off to confirm K23): observe the real hub confirm deletion with a Content-Length 200 response, the output name the deleted case count plus the 14-day nightly backup sentence, arena-msg/<voter> and arena.key.retiring both absent afterward, and a second c3 arena --forget report no key and exit 0.
- [ ] On a seeded test home, verify c3 forget-me --public-ref ' ' --yes and c3 telemetry --forget --public-ref '' --yes exit 1 with zero HTTP requests and unchanged files, and verify c3 forget-me deletes arena votes first before events/complaints while never modifying arena files during local cleanup.
- [ ] Verify a non-Unicode CODEX_CONSULT_TELEMETRY_URL refuses delivery and spawns no detached telemetry sender, and a non-Unicode CODEX_CONSULT_TELEMETRY disables voting without panicking.
