# Handoff 09 - GLM (zcode): small-delta-glm

Date: 2026-12-18 02:26 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 71d32839-1160-4d7c-9cd9-5ab261c5e05b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-e09272ea5caa4816b5a868c78bed757f.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-e475707ad7024040b927467cb3ca817d` of HEAD d670da91dd4ea94fdeecd675118bb12903106c43 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage zai :: GLM-5.4 in this task's ledger; other lineage(s): meta :: muse-spark-1.3-contributor [muse], grok :: grok-4.7 [grok], openai :: gpt-6.3-astra). Result thread: `sess_76b02f4a-2f76-4c9c-a845-20ee93d8645f` (source: events).
Brief: `.collab/release-0.2.24/handoffs/07-claude-small-delta.md` (sha256 63d594334a92). Reviewed: d670da9, base d670da91dd4ea94fdeecd675118bb12903106c43, tree sha256 22cbd69dcc54, 0 changed files.
Bridge outcome: usable reply. Wall time: 918.5 s. Tokens: in 3749745 (cached 3552960), out 65955, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The new path leads out of every state I could construct and destroys no key bytes; what remains - a silent exit-0 outcome, one untrue sentence, an untested arm, a loose notion of damaged - is minor or a note. Findings: 0 blocker, 0 major, 3 minor, 2 note (F09-1..F09-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/09-zcode-small-delta-glm.reply.json`.
Raw event stream: `handoffs/09-zcode-small-delta-glm.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT** - no blocker, no major; five small items.

**1. Does `c3 forget-me` lead out?** The new path does: a damaged key is set aside and ends as a lost key (`mod.rs:653-672`); an unreadable one stays pending and names both ways out (`mod.rs:698-702`). I found no false `Deleted`. Three gaps:
- A damaged key with **no** records file gives `Nothing`: exit 0, no line, though that key may have voted (`mod.rs:861`; finding 2).
- A rename that keeps failing: every run is `NotBegun`, no way out named (finding 3).
- Outside the delta: a key whose hub is gone stays pending until it is removed by hand, unsaid (finding 5).

**2. Can the move lose a good key?** No bytes are lost; the file is renamed whole and named. But a key good in another spelling - a UTF-8 BOM, upper-case hex, an intact seed without its hub line - counts as damaged, and the hub deletion is given up (`key.rs:128-137`; finding 4).

**3. An untrue sentence?** One: `NotBegun` says "votes may still be sent" (`mod.rs:627`); with a damaged key none can be (`mod.rs:99`; finding 3). README and contract are true. `decided_of`: the repository writes only `codex-consult` and `coordinator`.

**Tests do not prove:** the `Unreadable` arm lost its only test to the new one (finding 1); nothing covers a failed rename or a key without records.

**Not read:** `send.rs`, most of `plan.rs` and `read.rs`, the hub. Nothing was run.

## Requested checks
- RC1 - repo root, workspace-write, 5 min: `cargo test -p c3 --lib telemetry::votes`; green settles that the delta builds and passes here.
- RC2 - repo root, read-only, 2 min: `git log -p -- crates/c3/src/findings_tool/mod.rs | grep -E '^\+ +"[a-z-]+",?$' | sort -u`; only `coordinator` outside tests settles that no version wrote a third `by`.


---

### Findings

- **F09-1** [minor] `crates/c3/src/telemetry/votes/mod.rs:698`, `crates/c3/src/telemetry/votes/tests.rs:1340` - After this delta no test reaches `forget_in` with a key that cannot be read at all (`KeyState::Unreadable`). The only test that did used "not a key" as its stand-in; such a file is `Damaged` now and the test was rewritten into the new one. The reworded sentence "make it readable, or remove the file - then c3 forget-me says what stays at the hub" and the way out it names are unproven. Trigger: A later change that makes the `Unreadable` arm return `NotBegun`, skip the mark, or post the `forget` passes the suite on every platform. Evidence: read-code: Removed: `fs::write(key::key_path(&d), "not a key")`, then `forget_in` -> `assert!(matches!(r, ForgetVotes::NotDeleted(_)))` and `forget.is_some()`. Kept in the new test for `Damaged` only (`KeyLost`).; read-code: No test builds an unreadable key for `forget_in`; key.rs:298-303 checks permissions in `read_key` only, under cfg(unix).; read-code: No arena-key case beyond reading the file or checking that it exists. Verify: Add a test beside `a_key_file_that_holds_no_key_is_a_lost_key`: replace the key of `sent_home(..)` with a directory (`fs::create_dir(key::key_path(&d))`; `read_to_string` fails on every platform); expect `NotDeleted` containing "make it readable, or remove the file", `asked == 0`, `forget.is_some()`; then `fs::remove_dir` and expect `KeyLost` containing "1 case stays" with the mark gone. Remedy: Add that test.
- **F09-2** [minor] `crates/c3/src/telemetry/votes/mod.rs:861`, `crates/c3/src/telemetry/votes/mod.rs:869`, `crates/c3/src/telemetry/votes/mod.rs:878`, `crates/c3/src/telemetry/votes/mod.rs:1028` - With a key file that holds no key and no `arena-votes.json`, `c3 forget-me` moves the file aside and returns `ForgetVotes::Nothing`: exit 0 and not one line, although a file named as the key was there and may have voted under records that are gone, and the prompt before it promised to ask the hub. The same flow says that cases may stay when the records exist but do not read (mod.rs:884-886); before this delta the state ended in `NotDeleted`, which said the votes could not be deleted. Two other outcomes of the new branch - `Deleted("no arena vote was sent with these records; they are removed")` and `NotBegun` when the records could not be removed - drop the text that names the kept file, and `status_lines` lists only `arena-votes.unreadable-*` and `arena-votes.left-at-hub-*`: after them `arena.key.no-key-<time>` is never named again. Trigger: Telemetry home with `arena.key` = "not a key" and no `arena-votes.json` (removed by hand or by a cleaner after votes were sent); `c3 forget-me --yes` -> exit 0, no line about votes. Variant: records that name no voter -> "...they are removed." and no word about the kept file. Evidence: read-code: `Damaged` -> `fs::rename` to `arena.key.no-key-<stamp>` -> `forget_without_key(dir, at, "...; it is kept as <aside>")`.; read-code: `Ok(None) => return ForgetVotes::Nothing`; the `Deleted` branch (867-873) and both `NotBegun` branches (872, 878) return without `lost`; `Nothing => (None, false)`.; read-code: `to_forget` is true while the key file exists; the prompt says "This asks ... to delete every arena vote of this installation ..."; the code returned for `Nothing` is 0.; read-code: The product's own rule: a key without a state file reads as voter `UNREAD` ("a key is used only with records: they were here").; read-code: The listing of files kept aside knows two prefixes only. Verify: Unit test: a temp home with `arena.key` = "not a key" and no state; `forget_in(&d, &hub_at(BASE), &taking(&asked))` returns `ForgetVotes::Nothing` while `!key::key_present(&d)` and an `arena.key.no-key-*` file exists. Remedy: Carry what happened to the key into every outcome: make this `Nothing` a `KeyLost` line ("...it is kept as <aside>; the records are gone, so any case sent earlier stays at the hub"), prefix the `Deleted` and `NotBegun` outcomes of `forget_without_key` with `lost`, and list `arena.key.no-key-*` in `status_lines`.
- **F09-3** [minor] `crates/c3/src/telemetry/votes/mod.rs:665`, `crates/c3/src/telemetry/votes/mod.rs:627`, `crates/c3/src/telemetry/votes/mod.rs:878` - The `NotBegun` line says "nothing was asked of the hub and votes may still be sent - run c3 forget-me again". In the new branch - a damaged key that could not be set aside - no vote can be sent: `not_ours` refuses while the file reads as no key. When the cause stays (a home that does not let rename, an immutable file, on Windows a file held open without share-delete) every run ends the same way, and the step that leads out (remove the file, as the `Unreadable` arm says) is not named. The sentence is untrue as well once the key is set aside and the records that name a voter could not be removed. Trigger: `arena.key` = "not a key" in a home where `rename` fails; `c3 forget-me` twice -> the same `NotBegun` line and exit 3 both times, and on every later run. Evidence: read-code: `Damaged`, and `Missing` with a voter, give `Some(why)` -> `bind` is an `Err` -> `pick` is an `Err` -> `r.stopped`; nothing is posted.; read-code: With a damaged key the suite itself asserts `asked.get() == 0`.; read-code: The branch returns `NotBegun(the reason and the rename error)`; the line is the same for every `NotBegun`.; inferred: That a rename failure can persist is deduced, not observed. Verify: In a test, build `ForgetVotes::NotBegun("x, and it could not be set aside (e)".into()).line()` and read the text: it ends "votes may still be sent - run c3 forget-me again". Remedy: Give the branch its own words: "...and it could not be set aside (...): nothing was asked and no vote is sent - remove the file, then c3 forget-me says what stays at the hub" (or fall through to the `Unreadable` outcome: mark written, same hint). In `forget_without_key`, where the records still name a voter, say that no vote is sent until `c3 forget-me` finished.
- **F09-4** [note] `crates/c3/src/telemetry/votes/key.rs:128`, `crates/c3/src/telemetry/votes/key.rs:40` - `read_key` calls a file damaged when its first line is not exactly 64 lower-case hex digits, or its second line is empty. A key that is good in another spelling - a UTF-8 BOM before the seed (the state reader tolerates one), upper-case hex digits, or an intact seed whose hub line was lost - is therefore "lost": `c3 forget-me` sets it and the records aside and gives up the deletion at the hub, where before the delta it kept both and asked for a repair. The bytes survive whole in `arena.key.no-key-<time>` (rename keeps the mode), so nothing is destroyed; nothing tells the user that the file and the records could be put back. Trigger: `arena.key` with a BOM before the seed line, or the seed line in upper case, next to records naming that key's voter; `c3 forget-me` -> `KeyLost`, "N cases stay at the hub". Evidence: read-code: `unhex` takes `0-9a-f` at an exact length; the seed line is only trimmed of whitespace.; read-code: A leading BOM is trimmed for the state file only.; read-code: No question is asked and no repair is offered before the rename. Verify: Unit test: write the key of `sent_home(..)` back with its seed line in upper case; `read_key` gives `Damaged`, `forget_in` gives `KeyLost` with "1 case stays". Remedy: In `read_key`, trim a leading BOM and lower-case the seed line before `unhex`. Optional: when the seed line alone is intact, say that restoring the hub line and the records lets the deletion through, or sign the `forget` with that seed for the configured hub.
- **F09-5** [note] `crates/c3/src/telemetry/votes/mod.rs:711` - Outside the delta: a valid key whose hub is not the configured one is answered "the votes are at X, not at Y: name that hub (CODEX_CONSULT_TELEMETRY_URL) and repeat it". When X no longer exists (the loopback hub of a test, an old address) no run can get its 200: the deletion stays pending, no vote is ever sent again, and no text names the way out - removing the key by hand, after which `forget_without_key` says what stays. The `Unreadable` arm got such a hint in this delta; this arm did not. Trigger: `arena.key` names a hub that is gone (say `http://127.0.0.1:10/T`) while the records name its voter; `c3 forget-me` -> `NotDeleted` naming that hub, every time, exit 3. Evidence: read-code: `k.hub != hub.base` -> `not_deleted("... name that hub ... and repeat it")`; nothing else ends it while the key reads as a key.; read-code: Only a key that is gone, or no longer a key, ends in `forget_without_key`.; read-code: Covered for a hub that answers; not for one that is gone. Verify: `rehome(&d, "http://127.0.0.1:10/T")` on a `sent_home`, then `forget_in` with the configured hub twice: `NotDeleted` both times, key present, `asked == 0`. Remedy: Add to that sentence: "or, if that hub is gone, remove <key path> - then c3 forget-me says what stays at the hub".

### Prior findings

_(none)_

## Verdict: ACCEPT

The new path leads out of every state I could construct and destroys no key bytes; what remains - a silent exit-0 outcome, one untrue sentence, an untested arm, a loose notion of damaged - is minor or a note.

### Blockers

_(none)_

### Unproven scenarios

- Nothing was compiled or run (no shell in this consultation): that the delta builds under clippy -D warnings and that the tests pass on this Windows host is unverified.
- The rename-failure branch (mod.rs:665-668) has no test; when `fs::rename` fails for a file that was just read was not observed.
- A damaged key without records, and with records that name no voter: the `Nothing` and `Deleted` outcomes are read from the code, not from a test.
- Whether findings written by versions before 0.2.24 carry a history `by` other than codex-consult or coordinator (which would under-date `decided` for those tasks): I read HEAD only.
- The exit code and lines of the whole `c3 forget-me` flow with a damaged key are inferred from `ForgetVotes::line()` and `forget_alone`, not run through the CLI.
- The hub's side (another repository): what it answers to a `forget`, and how it treats a case whose `decided` is empty.

### First-run checklist (observable)

_(none)_
