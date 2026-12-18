# Handoff 41 - GLM (zcode): delta-after-38-glm

Date: 2026-12-19 00:40 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 72b24d18-18cc-4d32-8cf4-c6619be46204.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-6e05155a9120454a9b367083b0456b42.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-6e88e24a96474a81960da5cf297f14e0` of HEAD 0e3cf7c5cb2d347b948dcdec716349341defd21b (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_73c9c389-f034-4e8f-b4fa-55093f461caf` (source: events).
Brief: `.collab/release-0.2.24/handoffs/39-claude-delta-after-38.md` (sha256 602ad0b96e05). Reviewed: 0e3cf7c, base 0e3cf7c5cb2d347b948dcdec716349341defd21b, tree sha256 4955974fdb87, 0 changed files.
Bridge outcome: usable reply. Wall time: 1015.4 s. Tokens: in 6338326 (cached 6150144), out 49213, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - F38-1 is closed in the reader and in the worker's verdict, the four conditions hold as coded for every stream I could derive, and what remains are three minor matters outside the fix: a masked later cause, an unread export, and one condition worded wider than the code. Findings: 0 blocker, 0 major, 3 minor, 0 note (F41-1..F41-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/41-zcode-delta-after-38-glm.reply.json`.
Raw event stream: `handoffs/41-zcode-delta-after-38-glm.events.jsonl`.
Verbatim reply follows.

---

**1. F38-1: closed.** The `"error"` arm always sets `error` (`vibe.rs:736-746`); an attempt that exited 0 ends only `quota` or `died`. Still passed over: a main-session `effect`/`message` record with a string `error` member (finding #3); another spelling of the type without a string `error`; a line not starting with `{` after a BOM or colour code; an error written only to `export.json`, which a worker never reads (finding #2).

**2. Holds as coded, not quite as written.** (1), (3), (4) hold: worker spawns carry no stall, kick or budget, so `Some(0)` means the child exited alone; at exit 0 every damaged line is malformed; `answer()` is the committed text after the last completed read. (2) is wider than the code (finding #3). Beyond the four conditions, a turn Vibe ends at `--max-turns` is `done` for a worker and fails for a reviewer (finding #2).

**3. No healthy turn fails.** Only records of type `error` read differently; the four recorded streams hold none, and a failed call keeps its error under `state.error`. On unhealthy streams a silent first error record now hides a later descriptive one: `died` where 0.2.23 said `quota` (finding #1).

**Verdict: ACCEPT** - F38-1 closed, no blocker or major.

## Requested checks

- RC1 (finding #1) - repo root, workspace-write, 5 min: beside `vibe_attempt`, classify `vibe_ok` + `{"type":"error","message":null}` + `{"type":"error","message":"quota limit"}`, `false, Some(0)`. HEAD: `died`; d682002: `quota`.
- RC2 (finding #2) - scratch dir, network, `MISTRAL_API_KEY`, 2 min: `vibe --max-turns 1 --output streaming --output-dir <tmp> --prompt-file <p>` (a prompt needing one read). Note the exit code, `export.json` `outcome`, and whether committed text follows the last completed read.
- RC3 (finding #3) - repo root, workspace-write, 5 min: `vibe_attempt` on `vibe_ok` + `{"type":"message","role":"assistant","error":"boom","content":[{"type":"text","text":"ok"}],"outcome":{"type":"committed"}}`, `false, Some(0)`. `done` confirms.
- RC4 (question 3) - live checkout, read-only, 2 min: `rg -o '"type":"[A-Za-z_.-]+"' .collab -g '*vibe*.events.jsonl'`. An `error` type inside a usable recorded turn settles it.

---

### Findings

- **F41-1** [minor] `crates/c3/src/engines/vibe.rs:739`, `crates/c3/src/engines/vibe.rs:694`, `crates/c3/src/work/mod.rs:2867`, `crates/c3/src/work/engines.rs:1023` - A `type: error` record that says nothing now fills `error` with the general text, and because the arm writes only while `error` is empty, a later error record with the real cause is dropped. The attempt still fails (F38-1 holds), but the cause and its class are lost: a later quota wording no longer makes a worker's attempt `quota` (it becomes `died`, so no resume), and a reviewer's turn gets class `unknown`. Trigger: `vibe_ok.events.jsonl`, then `{"type":"error","message":null}`, then `{"type":"error","message":"quota limit"}`, empty stderr, `timed_out = false`, `exit_code = Some(0)`. Evidence: read-code: The error arm writes only while r.error is empty and takes the general text from unwrap_or_else, so a first record that says nothing fills error and every later error record is ignored.; read-code: The new block 'the first error stays' asserts that {type:error,message:null} followed by {type:error,message:later} leaves the general text.; read-code: A Vibe worker's quota evidence is matched on ev.error, then on stderr lines; the general text carries no quota wording.; read-code: Without quota text a Terminal::Error attempt is 'died'. At d682002 the first record left error empty, the second set it to 'quota limit', and the same call returned 'quota'.; read-code: A reviewer's turn reports the general text; provider_failure_class matches none of its patterns for it and returns 'unknown'.; inferred: Nothing was executed; the statuses follow from reading them. Verify: Run RC1: the same call gives 'died' on HEAD and 'quota' at d682002. Remedy: Keep the fact that an error record was seen separately (a flag, or setting the general text after the pass when error is still empty), so a later record that says something supplies the cause; change the assertion of that pair in 'the first error stays' to 'later'.
- **F41-2** [minor] `crates/c3/src/work/engines.rs:1152`, `crates/c3/src/work/engines.rs:223`, `crates/c3/src/work/engines.rs:238`, `crates/c3/src/engines/vibe.rs:958`, `crates/c3/src/engines/vibe.rs:1019`, `crates/c3/src/engines/fixtures/vibe_export.json:2` - A Vibe worker's verdict reads only the event stream; `export.json`, which the worker's own launch produces (`--output-dir`) and which a reviewer's turn reads, is never consulted. A turn that Vibe ended at `--max-turns` (`stop_reason: max_turns`, `outcome: turn_limit`), or that reports an `error` there, exiting 0 with committed text after its last completed read, is `done` for the worker and fails for the reviewer. The export also carries `outcome: finished` on a healthy turn, so the accepted statement that Vibe writes no end record holds for the stream only. Not a breach of the four conditions; the Vibe twin of the accepted F38-2, missing from the accepted list. Trigger: `vibe_tools.events.jsonl` (or `vibe_trailing_effect.events.jsonl`), exit 0, with an `export.json` of `{"outcome":"turn_limit","stop_reason":"max_turns"}`: `classify_attempt(WorkerEngine::Vibe, ..)` gives `done`; `vibe_turn_outcome` with the same export fails with 'vibe reached --max-turns before finishing'. Whether Vibe exits 0 there is not known. Evidence: read-code: The Vibe arm of terminal_outcome reads the event stream only.; read-code: The only caller outside tests is engines/vibe.rs:365, the reviewer's run_detailed.; read-code: A worker is launched with --output-dir and, when max_turns > 0, --max-turns; the export it writes is never read.; read-code: A reviewer's turn fails on stop_reason max_turns / outcome turn_limit and on a non-empty export error, whatever the exit code.; read-code: Existing tests: the worker is done on vibe_tools at exit 0, and the same stream with a turn_limit export is refused by the reviewer.; read-code: A healthy turn's export carries outcome 'finished': an end record Vibe does write, outside the stream.; read-code: An earlier review (F02-3, major) had this gap for a reviewer's turn and it was closed there; the worker never received the check. Verify: Run RC2: a real `vibe --max-turns 1` turn shows its exit code, its export outcome and whether committed text follows the last completed read. Remedy: After a Vibe worker's process ends, read `<output-dir>/export.json` with `read_vibe_export` and refuse `Terminal::Success` on max_turns / turn_limit or a non-empty error (or require outcome 'finished' when the export exists). Otherwise add the case to the accepted list and correct the statement: no end record in the stream; the outcome lives in the export.
- **F41-3** [minor] `crates/c3/src/engines/vibe.rs:666`, `crates/c3/src/engines/vibe.rs:718`, `crates/c3/src/engines/vibe.rs:747` - Condition (2) of the guarantee is wider than the code. The `effect` and `message` arms never look at a top-level `error` member, and the catch-all arm takes only a non-blank string `error`; so a main-session `effect` or `message` record carrying a string `error`, or a record whose type is spelled otherwise than `error` without a string `error`, leaves `error` empty and the attempt can be `done`. No recorded Vibe record has either shape (a recorded tool failure nests `{code, message}` under `state.error`), so this is a wording defect with a synthetic trigger. Trigger: `vibe_ok.events.jsonl` + `{"type":"message","role":"assistant","error":"boom","content":[{"type":"text","text":"ok"}],"outcome":{"type":"committed"}}`, `timed_out = false`, `exit_code = Some(0)` gives `done`. Evidence: read-code: The effect and message arms read state, detail and content only; a top-level error member is never examined.; read-code: The catch-all arm takes a string error only, and an empty string leaves error empty.; read-code: The type is compared with the exact string 'error'.; read-code: A recorded failed call nests {code, message} under state.error; no fixture has a top-level error on a message or effect record.; assumed: That Vibe spells the type otherwise, or puts a string error on a message or effect record, is not known. Verify: Run RC3: 'done' confirms the pass-over. Remedy: Either narrow condition (2) to 'a record of a type other than effect and message, with a non-blank string error', or read a top-level string error in the effect and message arms too and treat a type equal to 'error' ignoring case as an error record.

### Prior findings

_(none)_

## Verdict: ACCEPT

F38-1 is closed in the reader and in the worker's verdict, the four conditions hold as coded for every stream I could derive, and what remains are three minor matters outside the fix: a masked later cause, an unread export, and one condition worded wider than the code.

### Blockers

_(none)_

### Unproven scenarios

- No test or build was run here (no shell): the brief's 1429 passed, clippy and fmt are not reproduced.
- Whether a healthy Vibe turn (reviewer or worker) ever carries a type error record, in any spelling, with a null, blank or structured payload: only the four fixtures were inspectable; the recorded reviewer streams named under .collab/ are not in this worktree (RC4).
- Whether Vibe exits 0 at --max-turns, and what its stream holds then (RC2).
- Real worker streams beyond vibe_ok plus appended records: the new worker test appends the error record to a turn without calls only.
- Whether Vibe writes an error to stdout as a line that does not start with '{' (it would be skipped as foreign, not malformed).

### First-run checklist (observable)

_(none)_
