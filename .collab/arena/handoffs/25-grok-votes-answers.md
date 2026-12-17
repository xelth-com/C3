# Handoff 25 - Grok (grok): votes-answers

Date: 2026-12-17 17:20 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 37 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: fd24c91a-1eda-4440-bde8-d2203b5841da.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-232e5fe599c441c492da22507717542a.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a284c3-a6e6-73e3-990b-cce6d4e9352b` (source: events).
Brief: `.collab/arena/handoffs/24-claude-votes-answers.md` (sha256 93841df04d92). Reviewed: bb59f7c, base bb59f7c23c7c315768193d13df4891ed4ec0f4ed, tree sha256 2885cc995aa0, 0 changed files.
Bridge outcome: usable reply. Wall time: 683.8 s. Tokens: in 128993 (cached 1487616), out 51703, reasoning 44077.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - F23-2, F23-5, the stale stop and the skill paragraph hold, but F23-1 can freeze or release a vote, F23-3 can send a deleted case again, and F23-4 can drop the key on the first short count after any other failure. Findings: 0 blocker, 3 major, 0 minor, 0 note (F25-1..F25-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/25-grok-votes-answers.reply.json`.
Raw event stream: `handoffs/25-grok-votes-answers.events.jsonl`.
Verbatim reply follows.

---

## Verdict

HOLD. F23-2, F23-5, the stale stop and the skill text hold. F23-1, F23-3 and F23-4 still drop a real update, resend a deleted case, or remove the key on the first short count after some other failure.

## 1. F23-1

A folder with fewer replies changes nothing (`plan.rs:138`); the test covers that. The count is written before the read is kept (`plan.rs:140`). An older read with more replies raises `replies` and is then ignored (`plan.rs:208`, `:221`). `plan_in` saves that (`mod.rs:119`). The folder that voted now has fewer replies, so a newer decision there is skipped. That older read also passes the wait check, which requires `r.replies <= w.replies` (`plan.rs:154`). `NotCounted` then drops the wait (`plan.rs:217`) before the time check, and a held vote goes out. Equal size is not a partial copy: only `<` counts, and the test treats three replies as the whole case (`tests.rs:876`).

## 2. F23-2

Holds. `NotDeleted` sets `votes_left` and falls through (`complaint.rs:832`). Exit 3 comes from `done` (`complaint.rs:256`). Cleanup does not remove `arena.key`. The new test is the reference path with `--local`.

## 3. F23-3

The floor is the deletion time, and one future case in `cases` stays out. `emptied` chains those cases and then the old `forgotten` map (`mod.rs:688`). The map keeps the later insert, so the old stamp replaces the later one. A second deletion sends that case again when the stamp is still ahead of the clock: it is newer than the floor and newer than the restored stamp. Waiting cases are not copied (`mod.rs:687` walks `s.cases` only). A later read counts the same decision once the model is on the closed list (`read.rs:136`).

## 4. F23-4

Two short answers in a row match the test: the key stays, then the deletion ends. `attempts` increases before the answer (`mod.rs:589`), and the pause is `attempts < 2` (`mod.rs:631`). A first ask that gets 502 or 404 leaves `attempts` at 1. The next short answer is already attempt 2, so that call removes the key. The other intake can no longer be named.

## 5. F23-5

Holds. The unreadable file is copied, then replaced by a state with the floor (`state.rs:285`), via an atomic rename. The lost-key path does the same (`mod.rs:737`).

## 6. Stale

A second `stale` for one case ends the flush (`mod.rs:469`). The answer is applied first, so the next revision is due on the next flush. One retry, then stop. A repeated 409 does not spin inside the flush.

## 7. Skill text

True. It matches the notice: model names and problem numbers, the telemetry switch, `c3 arena --sent` printing each payload, `--confirm-github` / `--forget-github`, and `c3 forget-me`. `--severity` plans a vote; `--same-as` is the canonical finding the count uses.

## Not read

Hub code, F08–F17, version bumps past the hunks. No test was run.

## Requested checks

- RC1 (finding #1). Repository root, workspace-write, 15 min. In `crates/c3/src/telemetry/votes/tests.rs`: counted `replies` 2 at T2, then the same digest `replies` 3 at T1. Outcome and `replies` must stay. Then `replies` 2 at T3 must revise. Today the middle read sets `replies` to 3 and the last read does nothing.
- RC2 (finding #2). Same place, workspace-write, 15 min. Counted case at now+2 days, `forget_in` with `deleted.cases` 0, plan now+2 days+1 hour (a case), `forget_in` again, plan that later stamp. Expect no case. Today a case is created.
- RC3 (finding #3). Same place, workspace-write, 10 min. Send one vote, `forget_in` on HTTP 502, then `forget_in` on `deleted.cases` 0. Expect `NotDeleted` and the key present. Today the second call is `Deleted` and the key is gone.

---

### Findings

- **F25-1** [major] `crates/c3/src/telemetry/votes/plan.rs:140`, `crates/c3/src/telemetry/votes/plan.rs:138`, `crates/c3/src/telemetry/votes/plan.rs:154`, `crates/c3/src/telemetry/votes/plan.rs:217`, `crates/c3/src/telemetry/votes/mod.rs:119`, `crates/c3/src/telemetry/votes/tests.rs:876` - F23-1 stores the reply count before the read is accepted, and only a smaller count is treated as a partial folder. An older read with more replies raises the stored count, is discarded, and is saved; the folder that voted then has fewer replies, so a newer decision there is ignored. That same older read fails the wait check (it requires replies <= the stored wait) and NotCounted removes the wait before the time check, so a held due vote is sent. A different set of the same size is applied as the whole case. Trigger: Folder A voted a case with 2 replies at T2. Folder B, same digest, has 3 replies whose newest decision is T1. After B is planned, A judges again at T3. Or B's read is NotCounted while A's due revision is held by a newer wait. Evidence: read-code: If replies is not strictly less, c.replies is set to the new count before forgotten, wait, or outcome checks.; read-code: An older Counted or NotCounted read then continues without changing the outcome, after the count was already raised. NotCounted calls waiting.remove before that time check.; read-code: An older wait is kept only when the new read also has replies <= the wait. A larger older read falls through.; read-code: plan_in saves whenever the state value changed, so the raised count is persisted.; read-code: The test uses replies 1 against a stored 2, then treats replies 3 as the whole case and expects a withdrawal. Verify: Plan Counted replies 2 at T2, then replies 3 at T1, and expect the outcome and replies unchanged; then replies 2 at T3 and expect a revision. Separately, hold a due vote with a wait of replies 2 at T2 and plan NotCounted replies 3 at T1; expect the wait to remain. Remedy: Change replies only when the read is applied. Ignore a read unless its decision is newer, or it carries a strictly larger count and is not older. Remove a wait only in that same case. Compare reply identity, not only the count, before treating a folder as the whole case.
- **F25-2** [major] `crates/c3/src/telemetry/votes/mod.rs:688`, `crates/c3/src/telemetry/votes/mod.rs:687`, `crates/c3/src/telemetry/votes/read.rs:136` - F23-3's forgotten set drops a later stamp when the same digest is already in the old map, and it never records a case that is only waiting. A second deletion therefore sends again a clock-ahead case whose new stamp is still after the floor. A waiting case with a future stamp is planned again as soon as a later read counts it, including when the model enters the closed list and the decision time does not change. Trigger: A counted case stamped now+2 days is forgotten, then planned again at now+2 days+1 hour, then forgotten again while that stamp is still ahead; the next plan sends it. Or a case only in waiting is stamped now+1 day, forgotten, and later read as Counted at that same time because its model is now on the list. Evidence: read-code: emptied sets the floor from the deletion instant, builds forgotten from s.cases and then s.forgotten, and State::default drops waiting. The later pair wins in the BTreeMap, so the old stamp replaces the case's later decided.; read-code: A digest is skipped only when it is unknown and its decided is not newer than the forgotten time or the floor. A stamp still ahead of both is planned.; read-code: player_m failing the closed list returns Waits; the same ledger returns Counted once the model is accepted. decided comes from the case, not from the list.; inferred: Iterator collect inserts in order and replaces an existing key, so the forgotten chain's later old time overwrites the case time. Verify: Plan a counted case at now+2 days, forget with deleted.cases 0, plan it at now+2 days+1 hour, forget again, and plan that later stamp: expect no case. Also forget a waiting-only case stamped now+1 day and plan it as Counted at that stamp: expect no case. Remedy: When a digest is in both maps, keep the newer time. Copy waiting entries into forgotten the same way. Do not let an older stamp replace a later one.
- **F25-3** [major] `crates/c3/src/telemetry/votes/mod.rs:589`, `crates/c3/src/telemetry/votes/mod.rs:631`, `crates/c3/src/telemetry/complaint.rs:832` - F23-4's one-time pause is the forget mark's attempt count, which increases on every ask before the hub answers. After any earlier failure (502, 404, a body that is not a deletion), the first short count is already attempt 2, so that call removes the key and the records. The user never gets the warning that says to name the other intake and repeat. F23-2 makes this ordinary: a 404 still deletes the events and leaves the mark at one attempt. Trigger: c3 forget-me while POST /T/v2/arena returns 404 or 502 (events are still deleted). The next c3 forget-me gets {ok:true,deleted:{cases:0}} while the records show a sent case. Evidence: read-code: attempts is incremented and saved before the POST. A non-deletion answer stores last_error and returns NotDeleted, leaving the mark in place.; read-code: The key is kept only when cases < sent and attempts < 2. Otherwise a smaller count still empties the records and the success text says the others were not there.; read-code: The test calls forget_in twice with a short count and no earlier failure. The first stays NotDeleted; the second is Deleted and the key is gone.; read-code: NotDeleted, including a 404 from the arena endpoint, sets votes_left and continues into the events DELETE. Verify: Send one vote, call forget_in against HTTP 502, then forget_in against deleted.cases 0. Expect NotDeleted and the key still present. Today the second call deletes the key. Remedy: Count short-count warnings on their own. Keep the key until a short count has been reported once, however many earlier failures the mark has.

### Prior findings

- F08-1 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F08-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F08-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F08-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F08-5 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F08-6 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F08-7 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F08-8 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-1 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-5 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-6 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-7 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F09-8 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-1 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-5 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-6 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-7 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-8 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-9 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-10 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F10-13 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F12-1 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F12-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F12-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F12-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F12-5 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F12-6 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F13-1 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F13-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F13-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F13-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F13-5 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F13-7 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F13-8 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F14-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F14-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F14-5 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F15-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F15-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F15-6 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F16-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F16-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F16-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F16-6 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F16-7 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F17-2 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F17-3 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F17-4 - not-checked - Out of scope: the brief says not to go through F08-F17.
- F17-7 - not-checked - Out of scope: the brief says not to go through F08-F17.

## Verdict: HOLD

F23-2, F23-5, the stale stop and the skill paragraph hold, but F23-1 can freeze or release a vote, F23-3 can send a deleted case again, and F23-4 can drop the key on the first short count after any other failure.

### Blockers

- **F12-1** (prior, not-checked) `.collab/arena/design-stage2.md:29` - All-votes table is Sybil-trivial: 3 fresh keys outvote the 3-voter publication threshold; signatures only bind a key to its own claims.

### Unproven scenarios

- No test was executed. The three defects are from the control flow, not from a run.
- A real hub's deleted.cases was not observed. The short-count path treats any 200 with an integer as a finished forget.
- The hub crate and F08-F17 were not read.

### First-run checklist (observable)

_(none)_
