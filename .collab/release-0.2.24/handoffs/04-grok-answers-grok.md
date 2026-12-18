# Handoff 04 - Grok (grok): answers-grok

Date: 2026-12-17 22:45 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 37 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 9a79a223-7e82-479c-8687-145162ffc6ca.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-c3702a97f1e54ea3a38106b1471c7df6.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage grok :: grok-4.7 in this task's ledger; other lineage(s): openai :: gpt-6.3-astra). Result thread: `01a285e9-741a-7b23-b771-021e2452aed4` (source: events).
Brief: `.collab/release-0.2.24/handoffs/03-claude-answers.md` (sha256 834581274b42). Reviewed: f521756, base f5217563640baddacb23692f937d987154c863ec, tree sha256 602af8b40879, 0 changed files.
Bridge outcome: usable reply. Wall time: 886.2 s. Tokens: in 162480 (cached 2681344), out 57306, reasoning 50579.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A changed hub is not reported on c3 arena, and an unreadable vote state can send a second case id or let forget-me remove the key while the original hub still holds the votes. Findings: 0 blocker, 3 major, 1 minor, 0 note (F04-1..F04-4, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/04-grok-answers-grok.reply.json`.
Raw event stream: `handoffs/04-grok-answers-grok.events.jsonl`.
Verbatim reply follows.

---

## 1
A normal consultation records consent. `finish` writes `"telemetry": "on"` or `"off"` unless `C3_PLUGIN_COMPAT=1`, and `read_task` admits only the exact string `on`. An entry that says nothing does not vote.

A vote is doubled after the state file stops parsing. `load` copies it aside and replaces it with an empty state: `floor` is now, `voter` and `hub` are blank when the key is still present, and the case ids are not kept. A later coordinator decision is newer than that floor, `plan` sees no case for the digest, and it mints a new id. The hub still has the first id. Nothing withdraws it. The comment on `State` says the floor stops a case going out twice under two ids; that is not true of a decision made after the floor.

A deletion is then called done while those votes remain, if the intake URL is no longer the hub that stored them. `forget_in` skips the hub check when `hub` is empty, posts `forget` to the current URL, and on `{"ok":true,"deleted":{"cases":0}}` removes the key and returns `Deleted` (exit 0). The original hub keeps the votes. Losing the address is the accepted case; reporting success and destroying the key is not.

The per-finding check holds. A read missing a known reply, or whose folder mark is older (time, then event count), is not taken. Equal time and equal event count is the accepted tie. A missing finding freezes the vote, which the changelog already states. A 200 is `Sent` only when `ok`, `rev` and `state` name the revision posted. The notice marker is written only after `writeln` and `flush` both succeed.

## 2
No deadlock and no step lost to the locks. The state lock is not held across HTTP. The sender holds `arena-send.lock` for the whole flush (at most 64 requests) and takes the state lock only inside `pick` and `apply`. `forget_in` writes the mark, drops the state lock, then waits at most 10s; on timeout the mark stays and the next `c3 forget-me` retries. A plan waits at most 200ms. `mode_status` drops the task lock before `after_decision`. GitHub confirm holds the sender lock only for the link request, not for the poll.

## 3
Yes.
- Changelog and the contract: with another intake address nothing is sent and `c3 arena` says why. Nothing is sent (`bind` refuses), but `status_line`, `sender_due` and `print_sent` call `not_ours` with no hub, so the mismatch is not printed. The flush logs it only when `C3_DEBUG=1`.
- Changelog, README and the contract: the key is made at the first vote. `c3 arena --confirm-github` calls `bind` / `key_or_make` before any case exists.
- Changelog: every ledger entry says `on` or `off`. `finish` writes that only when `C3_PLUGIN_COMPAT` is not `1`.

Not read in full: the vote test module past the cases cited, the hub implementation, and `engines.md` against `c3 work --isolate`. No tests were executed.

## Requested checks
RC1. Working directory: repo root. Permission: workspace-write. Command: a lib test that writes a state with `hub` `https://votes.example` and one `sent` case, overwrites `arena-votes.json` with `{`, calls `load` while the key exists, then `plan` of that digest with `decided` after the floor. Observation: a second case id is inserted; the aside file still has the first. Budget: under 2 minutes. Confirms finding #2.
RC2. Same permission. After RC1, call `forget_in` with the hub base set to `http://127.0.0.1` and a fake 200 `{"ok":true,"deleted":{"cases":0}}`. Observation: result is `Deleted`, the key file is gone, exit would be 0. Budget: under 2 minutes. Confirms finding #3.

---

### Findings

- **F04-1** [major] `crates/c3/src/telemetry/votes/mod.rs:102`, `crates/c3/src/telemetry/votes/mod.rs:207`, `crates/c3/src/telemetry/votes/mod.rs:289`, `crates/c3/src/telemetry/votes/mod.rs:909`, `crates/c3/src/telemetry/votes/mod.rs:548`, `CHANGELOG.md:28`, `.collab/arena/stage2-contract.md:83` - When the live intake URL differs from state.hub, no vote is sent, but c3 arena does not say why. not_ours reports a hub mismatch only if base is Some. status_line, sender_due and print_sent pass None, so the status line still shows due votes as sendable. send_due records the bind failure only through debug_log, which prints only when C3_DEBUG=1. The changelog and the contract say c3 arena says why. Trigger: arena-votes.json has hub https://old.example and a due vote; CODEX_CONSULT_TELEMETRY_URL is https://new.example; run c3 arena, then a flush, with C3_DEBUG unset. Evidence: read-code: The hub comparison is base.filter(|b| *b != s.hub). base None skips it. A different key or a missing key is still reported.; read-code: sender_due, status_line and print_sent all call not_ours with None. print_sent prints the stored hub and does not compare it with the current one.; read-code: pick calls bind with the real base and returns Err on mismatch. send_due passes that report only to debug_log, which is silent unless C3_DEBUG=1.; read-code: Both say that with another hub nothing is sent and the reason is said; the changelog names c3 arena. Verify: Point CODEX_CONSULT_TELEMETRY_URL at a second https URL, leave a due vote bound to the first, run c3 arena with C3_DEBUG unset, and confirm the line has no 'none is sent' while a flush sends nothing. Remedy: Pass the resolved hub base into status_line, sender_due and print_sent. When it differs, print the not_ours sentence and do not start the sender.
- **F04-2** [major] `crates/c3/src/telemetry/votes/state.rs:307`, `crates/c3/src/telemetry/votes/plan.rs:188`, `crates/c3/src/telemetry/votes/state.rs:7` - After an unreadable arena-votes.json is replaced, a coordinator decision newer than the new floor is sent under a new case id while the hub still holds the previous id for the same digest. load keeps the key but writes voter and hub empty and drops every case. plan treats a missing digest whose decided time is after the floor as a brand-new case. The aside file is not used to withdraw the old id. Trigger: A case was sent. Overwrite arena-votes.json with '{'. Run c3 arena or c3 findings so load runs while arena.key still exists. Then record a new --severity, --status or --same-as whose timestamp is after that floor, and let the sender run against the same hub. Evidence: read-code: On parse failure the file is copied to arena-votes.unreadable-<stamp>.json and replaced by State { floor: now, voter: '' if the key exists, otherwise '?' }, with default empty hub, cases and forgotten.; read-code: The floor skip applies only when the digest is absent and decided is not newer than the floor. A newer decision with no case inserts revision 1 under a new random id.; read-code: The module comment says the floor exists so that no case goes to the hub twice under two ids. Verify: In a temp telemetry dir, corrupt a state that already has one sent case, call load while the key exists, then plan the same digest with decided after the floor. Expect two ids for one digest, the first only in the aside file. Remedy: While an unreadable aside exists and the rebuilt state has an empty voter, do not plan or send. Say that c3 forget-me must finish against the hub named in the aside file before votes start again.
- **F04-3** [major] `crates/c3/src/telemetry/votes/mod.rs:680`, `crates/c3/src/telemetry/votes/mod.rs:726`, `crates/c3/src/telemetry/votes/mod.rs:764`, `crates/c3/src/telemetry/votes/mod.rs:829` - forget-me calls the deletion done and deletes the arena key when the live state has an empty hub, even if that state was rebuilt from an unreadable file and the current intake URL is not the hub that holds the votes. A 200 with deleted.cases 0 is enough. Exit is 0 (Deleted, votes_left false). The same empty voter and zero tried cases make forget_without_key return Deleted without reading aside files, if the key is already gone. Trigger: Sent votes at hub A. Corrupt arena-votes.json and let load rewrite it while the key exists (hub becomes empty). Set CODEX_CONSULT_TELEMETRY_URL to hub B. Run c3 forget-me. Hub B answers 200 {"ok":true,"deleted":{"cases":0}}. Evidence: read-code: The hub mismatch return runs only when begun.hub is non-empty. An empty hub falls through, the signed forget is posted to the current base, and a 200 with ok and a cases count removes the key.; read-code: cases 0 is still Deleted. Deleted maps to votes_left false, so the exit code is 0. The message does not say votes remain elsewhere.; read-code: forget_without_key returns Deleted when voter is empty and tried_cases is 0. to_forget ignores arena-votes.unreadable-* files, so a later forget-me sees nothing to delete. Verify: Replay the trigger with a fake hub B that returns deleted.cases 0. Expect ForgetVotes::Deleted, no arena.key, and hub A unchanged. Remedy: If hub is empty, or an unreadable aside exists, do not post forget to the current URL and do not remove the key. Return KeyLost, exit 3, and name the aside file. Treat deleted.cases 0 as success only when this state had recorded that hub.
- **F04-4** [minor] `crates/c3/src/telemetry/votes/mod.rs:1082`, `crates/c3/src/telemetry/votes/mod.rs:117`, `crates/c3/src/consult/orchestrate/mod.rs:6842`, `CHANGELOG.md:21`, `README.md:606`, `.collab/arena/stage2-contract.md:84` - The changelog, README and contract say the arena key is made at the first vote. confirm_github reaches bind and key_or_make on the link request, before any case exists. The changelog also says every new ledger entry records telemetry on or off. finish writes that field only when C3_PLUGIN_COMPAT is not 1, so those entries omit it and never vote. Trigger: c3 arena --confirm-github on a machine with no arena.key and no arena-votes.json. Separately, c3 consult with C3_PLUGIN_COMPAT=1. Evidence: read-code: link_and_wait takes the sender lock, calls bind, and saves voter and hub before the link POST. bind calls key_or_make.; read-code: The telemetry member is inserted only inside if !plugin().; read-code: All three documents say the key is made at the first vote. The changelog says every ledger entry now says on or off. Verify: Run c3 arena --confirm-github against a loopback hub with an empty telemetry dir and confirm arena.key exists before any case payload is posted. Run one consult under C3_PLUGIN_COMPAT=1 and confirm the new ledger object has no telemetry member. Remedy: Say the key is made at the first hub request (a vote or a GitHub link). Say the telemetry member is written on every consult except a C3_PLUGIN_COMPAT=1 run, which never votes.

### Prior findings

_(none)_

## Verdict: HOLD

A changed hub is not reported on c3 arena, and an unreadable vote state can send a second case id or let forget-me remove the key while the original hub still holds the votes.

### Blockers

_(none)_

### Unproven scenarios

- A POST that times out locally can still be applied by the hub after forget_in has returned Deleted and removed the key. The client drops the sender lock when post returns; hub queue order was not executed.
- Whether the hub rejects a revision that skips numbers (local due rev already above the stale rev) was not executed. The stale branch leaves that higher rev unchanged.
- engines.md now calls grok, kimi, vibe, mcode, zcode and mimo workers. That was not checked against c3 work --isolate.
- The library tests named in the brief were not run; this session cannot run commands.

### First-run checklist (observable)

_(none)_
