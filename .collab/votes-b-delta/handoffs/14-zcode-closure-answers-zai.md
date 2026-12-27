# Handoff 14 - GLM (zcode): closure-answers-zai

Date: 2026-12-20 18:14 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 314cd7cc-eed8-400e-bbb0-46027b103aae.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-27e3d34aae2d41438fad23fa2a86c24c.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-a1b30663b0d34629bc4d3f18e1812791` of HEAD 2241c6613af92f5cc5b1bacf69cf5462e761227e (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_80b273b7-c046-4d6e-84ed-48861ea280a7` (source: events).
Brief: `.collab/votes-b-delta/handoffs/13-claude-closure-answers.md` (sha256 75d8bc02b37b). Reviewed: 2241c66, base 2241c6613af92f5cc5b1bacf69cf5462e761227e, tree sha256 9df707b7e15f, 0 changed files.
Bridge outcome: usable reply. Wall time: 1184.1 s. Tokens: in 4292087 (cached 4059584), out 67568, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The twelve F41 findings are closed in the code and its tests as far as I read; what remains is wording and one contrived hardening case, none of which loses a vote, key or proof, reports an unconfirmed deletion, or sends what must not. Findings: 0 blocker, 0 major, 1 minor, 4 note (F14-1..F14-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/14-zcode-closure-answers-zai.reply.json`.
Raw event stream: `handoffs/14-zcode-closure-answers-zai.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** The twelve F41 findings are closed as far as I read; I found no sequence that loses a vote, a key or a proof, reports a deletion that was not confirmed, or sends what must not go. Five small items follow, none blocking.

## Closure of F41-1..12

Closed, each read in code (the behaviour ones with a test the old code fails):
- F41-1: `answer.rs` `whole_body` takes a body only as long as its `Content-Length`; a chunked or close-framed answer is its status alone (`wire.rs`: four framings; binary test `cut`).
- F41-2, F41-11: `read_record` tells apart no record, a file that is no record, and one that cannot be read; `forget_inner` exits 1 over the latter, resuming or not; an instance that cannot be named is said.
- F41-3, F41-4: `delete_instance` follows no redirect and takes only a whole 2xx that says `"ok": true`.
- F41-5: `--public-ref` is `Option`; a blank one is refused by both commands before anything runs.
- F41-6: a gone file's answer is said. F41-7: `wait_a_little`. F41-9: the retiring wording is scoped to that key. F41-10: `start_sender_to`. F41-12: `vars_os`; no `env::vars()` is left under any `src/`.
- F41-8: notice and README no longer equate a case that does not count with a message without model names; `cases.rs` `sent_outcome` gives the empty outcome for a reply without a name, as the new example says.

## 1. Fault sequences

None. One contrived residual (#3): ureq 2.12.1 frames a body by chunks whenever `Transfer-Encoding` is present, while `whole_body` trusts `Content-Length`; an answer with both, cut inside its last chunk after exactly that many bytes, confirms. It needs a crafted intake; one line closes it.

## 2. Lines that are untrue

- #1 `backfill.rs:259` (made untrue by this change): Unix, telemetry on, `CODEX_CONSULT_TELEMETRY_URL` that is no text, `c3 telemetry --backfill-ratings` with one event spooled. It prints that the next consultation's sender or `c3 telemetry --flush` delivers the spool; both refuse while that setting stands.
- #2 `client.rs:491`: two due messages; the key's drop removes the folder during the first request; the hub answers 429, then nothing. One line gives the last answer for both: "2 not confirmed, and no longer queued here (no answer ...)".
- #5 `cli/telemetry.rs:522`: a record present but not readable (a denied read). The status says the block ends when it is removed or a forget rewrites it; since this change the forget refuses over it.

## 3. Other places of the same kind

- #3 `answer.rs:12`, above.
- #4 `complaint.rs:160`, outside the diff: the complaint POST still follows redirects; a 307/308 sends the text again to the host `Location` names and stores that answer's `public_ref`. The event POST is already strict: 2xx JSON `ok: true`, and a failed read keeps the spool.

## Not read

Nothing was built or run (no shell). `votes/tests.rs` beyond the hunks, `files.rs`, the `c3-votes` crate (`classify`, `on_answer`), the hub, the plugin's PowerShell, and ureq beyond `response.rs` were not read.

## Requested checks

- RC1 (repo root, workspace-write, 10 min): `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`; both exit 0.
- RC2 (repo root, workspace-write, 20 min): `cargo test -p c3 --test telemetry` and `cargo test -p c3-cli --test arena_votes`; all pass.
- RC3 (finding #3; repo root, workspace-write, 15 min): add to the `wire.rs` tests one answer with `content-length` equal to the body and `transfer-encoding: chunked`, one chunk one byte longer, then close; `reply.body` non-empty confirms it, empty after the remedy.
- RC4 (finding #1; Unix, repo root, workspace-write, 15 min): an integration test with a non-Unicode `CODEX_CONSULT_TELEMETRY_URL` and an isolated `CODEX_HOME` runs `c3 telemetry --backfill-ratings` on a task with an unsent rating; the last line must not promise a delivery.
- RC5 (repo root, workspace-write, 5 min): isolated telemetry home; `c3 telemetry --forget --public-ref ""` and `--public-ref "  "`: exit 1, "is not a public_ref", no `forget-pending.json`, no request.

---

### Findings

- **F14-1** [minor] `crates/c3/src/telemetry/backfill.rs:259` - After this change the backfill's failure line promises a delivery that cannot happen: when the sender does not start because the intake is refused, the line still says the next consultation's sender or `c3 telemetry --flush` delivers the spool, and both refuse while that setting stands. Trigger: Unix, telemetry on, an eligible unsent rating, `CODEX_CONSULT_TELEMETRY_URL` holding a value that is no text and no `C3_TELEMETRY_HUB`; `c3 telemetry --backfill-ratings` spools one event. Evidence: read-code: `start_sender` calls `start_sender_to(&hub())`, which returns `Err(hub.error)` when the base is empty, so nothing is spawned.; read-code: `hub()` reads the environment on every call; the same non-text value gives the same refusal (base empty, error set) for the next run and for a manual flush.; read-code: `--flush` prints `not delivered: {error}` and returns 1 when `hub.error` is set.; read-code: On `Err(why)` it prints `the sender did not start ({why}) - the next consultation's sender, or c3 telemetry --flush, delivers the spool.`; inferred: In the refused state neither named route delivers, so the tail of the line is false; before the change the sender did start (to the default intake, F41-10), so the line is made untrue by this change. Verify: On Unix, in an integration-test process with an isolated CODEX_HOME, set the variable to a non-Unicode OsString and run `c3 telemetry --backfill-ratings` on a task with an unsent rating; read the last line (RC4). Remedy: When `start_sender` fails with the intake's refusal (`hub.error` non-empty), print that nothing is delivered while that setting stands; keep the present tail for a spawn failure alone.
- **F14-2** [note] `crates/c3/src/telemetry/votes/client.rs:491` - The new line `N not confirmed, and no longer queued here (...)` carries the answer of the LAST message whose file is gone; when several are gone and the hub answered differently, one answer is reported for all of them. Trigger: Two due messages of one voter; the key's drop (`c3 arena --forget`, under the key lock) removes `arena-msg/<voter>` while the first request is in flight; the hub answers 429 to the first and the second gets no answer. Evidence: read-code: `missing += 1; away = reply.words();` overwrites `away` on every message whose file is gone.; read-code: One line is pushed for all of `missing`, with the single `{away}` in parentheses. Verify: A unit test in `votes/tests.rs` with a Tools whose post removes both files and answers 429, then no answer; the line must name both answers. Remedy: Collect the distinct answers of the gone messages (a count per answer) instead of the last one.
- **F14-3** [note] `crates/c3/src/telemetry/answer.rs:12` - `whole_body` trusts `Content-Length` without looking at `Transfer-Encoding`. ureq 2.12.1 frames the body by chunks whenever `transfer-encoding` is present (it wins over the length) but leaves the `content-length` header readable; an answer with both headers, cut inside its last chunk after exactly `Content-Length` bytes, reads as whole and can confirm a deletion. Trigger: An intake or middlebox answering the instance DELETE or `/v2/arena` with `content-length` equal to the confirmation object and `transfer-encoding: chunked`, one chunk declared one byte longer, the object, then a clean close. Evidence: read-code: `is_chunked` is any non-empty `transfer-encoding`; `BodyType::Chunked` is chosen before `content-length` is looked at; the header list is stripped only for compression (line 608).; read-code: Only `content-length` is consulted; the decoded body's length is compared to it.; inferred: A clean end of the connection inside a chunk leaves the decoded prefix without a read error; I did not read `chunked.rs` myself. Verify: Add to the `wire.rs` tests one answer with `content-length` equal to the body and `transfer-encoding: chunked`, one chunk one byte longer, then close; `reply.body` non-empty confirms the gap (RC3). Remedy: In `whole_body`, return `None` when `resp.has("transfer-encoding")`.
- **F14-4** [note] `crates/c3/src/telemetry/complaint.rs:160` - Another place of the kind F41-3 named, outside the diff: the complaint POST is sent with ureq's default redirect following, so a 307/308 makes C3 POST the complaint again to whatever host `Location` names and take that answer's `public_ref` as the intake's proof; the event POST and both deletions set `redirects(0)`. Trigger: The intake, or something between it and C3, answers `POST /v2/complaints` with 307 or 308 to another host that returns 200 JSON with a `public_ref`. Evidence: read-code: `AgentBuilder::new().timeout(REQUEST_TIMEOUT).build()` with no `.redirects(0)`; `resp.into_json()` yields the `public_ref` that `store_ref` keeps.; read-code: The event POST sets `redirects(0)`.; read-code: The instance DELETE and the arena POST set `redirects(0)`. Verify: With `raw_mock` answering 307 with a `location:` header and a second connection answering `{"public_ref":"CC-7Q"}`, run the complaint send and count the connections. Remedy: `.redirects(0)` on the complaint's agent, and take only a 2xx answer.
- **F14-5** [note] `crates/c3/src/cli/telemetry.rs:522` - The status line for a record that cannot be read says the block ends when it is removed or a forget rewrites it; since this change a forget refuses over a record it cannot read and rewrites only a file that is no record, so for the unreadable kind the second way is gone. Trigger: `forget-pending.json` exists and its read fails with another error than `InvalidData` (a denied read); `c3 telemetry --status`, then `c3 forget-me --local --yes`. Evidence: read-code: `forgetting : the deletion record ... cannot be read - nothing is spooled or sent until it is removed or a forget rewrites it`.; read-code: Only `!resume` with `InvalidData` goes on to a new record; every other read error returns exit 1 with `cannot be read ... run the command again` and the file untouched. Verify: Run the sequence: the status line, then the forget's `cannot be read` and exit 1 with the file unchanged. Remedy: Say `until it is removed or can be read again; a forget rewrites a file that is no record`.

### Prior findings

_(none)_

## Verdict: ACCEPT

The twelve F41 findings are closed in the code and its tests as far as I read; what remains is wording and one contrived hardening case, none of which loses a vote, key or proof, reports an unconfirmed deletion, or sends what must not.

### Blockers

_(none)_

### Unproven scenarios

- Nothing was built or run (no shell): fmt, clippy -D warnings and the test suites of this patch are unverified by me (RC1, RC2).
- `c3 telemetry --forget --public-ref ""` (and a blank one): the new refusal at cli/telemetry.rs:398-402 has no test; only `c3 forget-me` is tested for it (RC5).
- F41-9: the two-Run sequence (a consultation that starts during one key's retirement and finds another active) is not exercised; only the wording changed.
- Finding #3 depends on the chunk decoder's clean end of stream inside a chunk, which I did not read.
- The production intake's answers as they arrive through the real path (a single `Content-Length`, `"ok": true` on the instance DELETE): without them every forget now stays unconfirmed.

### First-run checklist (observable)

_(none)_
