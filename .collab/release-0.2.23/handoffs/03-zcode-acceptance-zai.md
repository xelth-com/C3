# Handoff 03 - GLM (zcode): acceptance-zai

Date: 2026-12-16 23:42 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 4 min ago).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: b71c355d-42a0-45a4-ab65-650afb5e8399.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-cc6d5037e30141acaf615578befe0c24.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-83a79c685f2c48c0a2a7468ac866ea8f` of HEAD 0a7feced1961528f18c87f7fe32a82bf5b298003 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_c2693466-04ae-475e-ba26-580be38a25c7` (source: events).
Brief: `.collab/release-0.2.23/handoffs/01-claude-acceptance.md` (sha256 2dacc5dae8e3). Reviewed: 0a7fece, base 0a7feced1961528f18c87f7fe32a82bf5b298003, tree sha256 f637131389d3, 0 changed files.
Bridge outcome: usable reply. Wall time: 1376 s. Tokens: in 8030450 (cached 7487872), out 73253, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No blocker or major: the stop terminates only what matches by lineage and start time, re-checked through the terminating handle, with every wait bounded; the draw and the replay follow their recorded keys; c3 findings refuses before it writes; what remains is two minor defects (the compat run draws the lab's entry, a stale README sentence) and four notes. Findings: 0 blocker, 0 major, 2 minor, 4 note (F03-1..F03-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-zcode-acceptance-zai.reply.json`.
Raw event stream: `handoffs/03-zcode-acceptance-zai.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** No blocker or major. Two minor defects, neither in the stop path, and four notes.

**1. The stop.** I found no sequence, beyond your listed limits, that ends a foreign process, confirms while something of ours is known alive, or hangs.

- `terminate_started` (`liveness/proc.rs`): on Windows the creation time is compared through the same handle that calls `TerminateProcess`; pid 0 and C3 itself are refused. Unix re-reads, then signals by pid (your accepted limit).
- `tree_to_reap` (`bounded.rs`): a row is taken only under its parent's pid and with a start at or after the parent's; a reaped root whose pid has a new holder stops at that holder's start; `own_line` keeps C3 and its ancestors off every list.
- An exited process that a handle still holds reads as gone on both platforms (exit FILETIME; state `Z`), so the sweep can reach `finished`.
- `taskkill` is gone from `crates/c3/src`. Every wait has a limit: 60 × 50 ms sweep, 10 s for the root, 3 s poll, `REAP_WAIT`. The by-pid `terminate_pid` in `stop_held_tree` runs only under a pid the caller holds.
- Limits that stay: on Unix a child forked between the pre-kill read and its parent's death, outside the group, is lost and the stop may confirm (F03-1, as before). With the table unreadable on Windows, children are now left and the stop is unconfirmed (as documented).

**2. The draw.** No reviewer is shut out. Under `RouterContext.neutral` the score basis is empty and the floor is 0.0, so `prepare` never falls back to the roster; `load_context()` feeds the panel and the bare default; the priors refresh runs only under `weighs_marks()`. `lab_member` draws inside the lab's own pool, and `left.retain(lab != ...)` keeps one seat per lab. Replay reads `ext.c3.weighs` and `seating.lab_model`; a record without them keeps the old rule. One deviation (finding 1): the compat run also draws the lab's entry, so 'the plugin's draw' holds for the weights and the floor only; its records carry `lab_model: draw` and replay.

**3. `c3 findings`.** Nothing lost, duplicated or misplaced on my reading. `apply_change` refuses before the first write; a duplicate is refused with its canonical id; a link moves a judgment or drops it with a notice (its event stays in the history); unlinking keeps it; a rejection takes it off; `canonical_of` settles cycles. Nothing 0.2.22 accepted is newly refused unless a judgment exists, apart from the reworded error `--same-as/--odc/--severity require -Id`. `c3 arena` only reads files.

**4. Docs.** One untrue sentence: README.md:1048 still says Windows kills trees with `taskkill /T` (finding 2). README never names `c3 arena` or `--severity`, though line 576 refers to the arena (finding 3). CHANGELOG, DESIGN.md, hosts.md and the skill texts agree with the code where I compared them.

**Not read:** the rating arithmetic (`c3-core/src/arena.rs`) and most of `c3/src/arena.rs`, the test files, the engine hunks beyond the `on_running` signature, `host.rs` and `lib.rs`. I ran nothing: no shell in this consultation.

## Requested checks

- **RC1** (workspace-write, repo root): `cargo test -p c3 --test recovery_wave3a`. The clean kill must report `confirmed` on Windows; the unreadable and the denied case keep their verdicts. 5 min.
- **RC2** (workspace-write, repo root): `cargo test -p c3-cli --test kill_record_durable --test child_guard --test arena`. All pass, and the arena test leaves its `.collab` unchanged. 15 min.
- **RC3** (read-only, live checkout): `c3 router replay --task <task with routed panels recorded by 0.2.22>`. No difference on any record.
- **RC4** (read-only, repo root): with `C3_PLUGIN_COMPAT=1`, `c3 router explain --purpose diff-review` on a roster with marks and a lab of two eligible entries. A line `its seat is drawn among` confirms finding 1. 2 min.
- **RC5** (read-only, repo root): `c3 arena --json --task <task with one judged finding>`. `cases_counted` is at least 1, and no file under `.collab/<task>` changes its mtime. 1 min.

---

### Findings

- **F03-1** [minor] `crates/c3/src/panel/plan.rs:1352`, `crates/c3/src/panel/plan.rs:1359`, `crates/c3/src/panel/plan.rs:1581` - Under C3_PLUGIN_COMPAT=1 a routed one-seat-per-lab panel also draws the entry that sits for a lab (LabModel::Draw is passed unconditionally), where 0.2.22 gave the lab's seat to its best entry. The rule 'with C3_PLUGIN_COMPAT=1 the draw is the plugin's' therefore holds for the weights and the first-seats floor only. The records carry ext.c3.seating.lab_model = draw and replay correctly. Trigger: C3_PLUGIN_COMPAT=1, a routed panel on a roster with marks, a lab with two or more eligible entries whose weights differ. Evidence: read-code: invoke_lab_draw_tiered and invoke_lab_draw_reserve are called with routing::LabModel::Draw; nothing tests ctx.neutral or weighs_marks(); read-code: every routed record gets ext.c3.seating.lab_model = draw, with no test of the run's mode; read-code: the replay takes LabModel::Draw exactly when the record says lab_model = draw. Verify: With C3_PLUGIN_COMPAT=1, run c3 router explain --purpose diff-review on a roster with marks and a lab of two eligible entries: a line 'its seat is drawn among' shows the drawn rule is active in the compat run. Remedy: Pass LabModel::Best when ctx.neutral is false (and write no lab_model key for such records), or state in the CHANGELOG and the brief that the compat run draws the lab's entry too.
- **F03-2** [minor] `README.md:1048` - README still describes the Windows tree kill as taskkill /T ('the tree kill come from /proc and kill instead of the Win32 APIs and taskkill /T'). Since this change no platform uses taskkill, so the sentence is untrue. Trigger: Reading the Platforms paragraph of README 0.2.23. Evidence: read-code: the sentence is there unchanged; ran-command: only comments remain (bounded.rs:385, 578, 581; subprocess.rs:1195); no Command::new call for taskkill; read-code: says taskkill /T is not used any more. Verify: grep -rn taskkill README.md crates/c3/src: the code has comments only, the README still names it as the Windows mechanism. Remedy: Reword: process liveness and the tree kill come from /proc and kill instead of the Win32 process APIs; neither platform uses taskkill /T since 0.2.23.
- **F03-3** [note] `README.md:108`, `README.md:576` - README does not document c3 arena or c3 findings --severity anywhere, while line 576 refers to 'the results of the arena' as the marks' future replacement; a reader of README alone cannot find the command. Trigger: A reader who uses only README. Evidence: ran-command: no c3 arena and no --severity; the only arena commands are c3 work --arena (line 328) and the passing mention on line 576. Verify: grep -nE 'c3 arena|--severity' README.md returns nothing. Remedy: Add c3 findings --severity and c3 arena to the quick-start list and one short paragraph.
- **F03-4** [note] `crates/c3/src/consult/orchestrate/mod.rs:4739`, `crates/c3/src/consult/orchestrate/mod.rs:4744`, `crates/c3/src/bounded.rs:486` - When the registration of a running engine fails and stop_held_tree takes the child for another process's by its start time (foreign_root), nothing is terminated at all, yet the pending record's note and the error say the engine 'was stopped' and add 'nothing below it was stopped'; the callback leaves the child running. Reachable only through the known clock limit, since launch is stamped just before the spawn. Trigger: The system clock set back between the launch stamp and the child's creation, together with a failed write of the running record. Evidence: read-code: the Err arm of listed_start returns without terminate_started or terminate_pid; stop_descendants then returns foreign_root and terminates nothing; read-code: the record's note 'the engine process could not be registered; it was stopped' is written whatever left says; the error only adds 'not everything below it may be stopped'; read-code: launch is taken immediately before cmd.spawn. Verify: In a test set CODEX_CONSULT_TEST_REGISTER_FAIL and a launch stamp an hour ahead of the child's creation: after the callback the child is still alive while the pending record says it was stopped. Remedy: In that branch either stop the root by its held pid as well (the caller holds it, so a by-pid kill is safe), or say in the note that the process was not stopped and why.
- **F03-5** [note] `crates/c3/src/bounded.rs:337`, `crates/c3/src/bounded.rs:354`, `crates/c3/src/bounded.rs:841` - Sweep.unknown only grows: a pid recorded as not checkable in one round stays in the list when a later round shows it gone or readable. StopReport (the deadline stop) then prints 'left process(es) it could not check' for a process that may already be gone. kill_tree_checked is not affected, its poll re-evaluates each pid. Trigger: A tree row whose start time is unreadable in one sweep round and gone or readable in a later one (Toolhelp table fallback on Windows, an unreadable /proc entry on Linux). Evidence: read-code: both sites push into out.unknown; nothing removes from it; read-code: StopReport.unknown is sweep.unknown, and the deadline stop prints it as 'process(es) it could not check'; read-code: kill_tree_checked asks each pid again in its poll, so its verdict does not depend on that list. Verify: Drive sweep_rounds with a fake table that lists a row without a start time in one round and omits it in the next: Sweep.unknown still names it. Remedy: Recompute unknown from the last table at the end of the sweep, or drop a pid once a later read shows it gone or terminated.
- **F03-6** [note] `crates/c3/src/mcp/mod.rs:1240` - The doc comment 'Validate val against a fixed enumeration.' now sits on findings_severity, inserted between the comment and its function; validate_enum (line 1256) has no doc. Cosmetic. Trigger: Reading or generating documentation. Evidence: read-code: the first doc line lies above findings_severity; validate_enum follows without one. Verify: Read crates/c3/src/mcp/mod.rs:1240-1265. Remedy: Move the first doc line back above validate_enum.

### Prior findings

_(none)_

## Verdict: ACCEPT

No blocker or major: the stop terminates only what matches by lineage and start time, re-checked through the terminating handle, with every wait bounded; the draw and the replay follow their recorded keys; c3 findings refuses before it writes; what remains is two minor defects (the compat run draws the lab's entry, a stale README sentence) and four notes.

### Blockers

_(none)_

### Unproven scenarios

- The arena's rating (c3-core/src/arena.rs) and most of its case building (c3/src/arena.rs): not read; only that c3 arena reads files and writes nothing was checked.
- The tests in the patch, and the claims of fmt, clippy and CI: I had no shell and ran nothing.
- A real pid given out again during a stop on Windows: covered only by the pure test a_recycled_parent_pid_makes_no_descendants, not end to end.
- A Windows host whose process table cannot be read: children are now left running by design; whether the next run of the task is then refused until they end was not traced through liveness/pending.rs.
- The engine hunks (agy, claude, codex, grok, kimi, mcode, mimo, muse, vibe, zcode) were seen as on_running signature changes only.
- The claude auth probe on a real helper that keeps the pipe open: only the unit test with a fake reader was read.

### First-run checklist (observable)

- [ ] Windows, a timeout, stall or kick of a reviewer behind a shim (cmd, then node, then the engine): the result's kill check reads confirmed, the kill record naming the root and the enumerated tree is written before anything stops, and no taskkill process is started.
- [ ] An ordinary panel member timeout prints no line 'c3: a panel member was stopped, but not everything below it may be'.
- [ ] c3 consult --dry-run --panel prints 'Routing: drawn by the budget left' and 'budget x<mult>' on every eligible entry with no score; c3 router explain prints 'weight: the budget left of each plan; the usefulness marks seat nobody' and, on a lab with several entries, 'its seat is drawn among'.
- [ ] After the first routed panel: c3 router replay reports no difference, and the ledger entry's panel.routing.ext.c3 carries weighs: budget and seating.lab_model: draw.
- [ ] c3 router priors status says the draw uses no ratings, and a consultation leaves the priors cache under the codex home untouched.
- [ ] c3 findings --task T --id F.. --severity major --evidence '<check>' prints 'severity judged: major', the list line shows [judged=major], and findings.json has judged plus one history event with severity and by_model.
- [ ] c3 arena --task T counts that case and changes nothing under .collab: file mtimes before and after are equal.
