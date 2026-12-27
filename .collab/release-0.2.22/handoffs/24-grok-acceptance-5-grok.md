# Handoff 24 - Grok (grok): acceptance-5-grok

Date: 2026-12-16 14:19 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 48bd32e7-f3e1-4887-be51-fa83e51203e8.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-3941fb03b6b24b64ab221e82fe5e4567.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27efe-4f74-7113-b728-41dcf3b5e694` (source: events).
Brief: `.collab/release-0.2.22/handoffs/22-claude-acceptance-5.md` (sha256 4b242da1e279). Reviewed: 4141d74, base 4141d744066150c6bff917fb53f548cd77b8fb3e, tree sha256 f47302a05dc4, 0 changed files.
Bridge outcome: usable reply. Wall time: 237.3 s. Tokens: in 84253 (cached 675712), out 30961, reasoning 28004.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - F20-1, F20-2 and F21-1 are closed in the settlement path, and the delta does not add a way to drop an in-memory result or to record a pass that skips the existing gates. Findings: none. Structured reply (prompt-only transport): `handoffs/24-grok-acceptance-5-grok.reply.json`.
Raw event stream: `handoffs/24-grok-acceptance-5-grok.events.jsonl`.
Verbatim reply follows.

---

**1.** F20-1, F20-2 and F21-1 do not still fail in the ways that were found.

F20-1: `say` is `writeln!` to stderr with the error ignored. `settle` and the check.log warning use it, and `own_changes.rs` has no `eprintln!`. A closed or full stderr does not kill this process, so the result stays in the retry loop.

F20-2: every `admission_lock_in` error is `NotOpen::Access` and becomes `Settled::NotNow` with no call to `write_result`. A busy lock, a lock that is not a regular file, and an open or lock error keep the reservation and try again.

F21-1: `load_trusted_run` runs before `run.json` and is `NotOpen::Access`. A ledger read error is another try, not a refusal, so a pass is not cleared.

**2.** No step beyond that give-up. `CheckRan` stays in memory until `Settled::Written` or `NotOurs`. Lock and ledger errors are `NotNow`. The only give-up of a pass while this C3 is alive is `NotOpen::Record` (the work folder, the run folder, `run.json`, or `verify_rec_matches_trusted`): `write_result` is called with a refusal, `own_check` is cleared, and `check_passed` is not set. That is the accepted unreadable-`run.json` case, and this delta keeps the same give-up for the work folder and the run folder. A failed check on that path is still stored when the row is unchanged and there is no drift.

**3.** No. A pass is stored only in the closure, after `refuse_unless_confirmable` returns Ok, and only when the check passed, `hits` is empty, there is no drift, and the row is unchanged. `NotOpen::Record` always passes a refusal, so it cannot set `check_passed`. The closure returns `T` and `confirm` uses `??`, so an open error is not taken as `Admitted::Confirmed`. After that, `apply_run` still recomputes the verified set and fingerprints before it writes.

ACCEPT.

Not read: `apply_run` after that compare, `run_check_cmd`, and the other own-changes tests. Tests were not executed here.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

F20-1, F20-2 and F21-1 are closed in the settlement path, and the delta does not add a way to drop an in-memory result or to record a pass that skips the existing gates.

### Blockers

_(none)_

### Unproven scenarios

- fmt, clippy and the own_changes tests were not executed in this consultation
- closed-stderr settlement was not observed on Linux here
- no test injects a transient read error of the trusted ledger; F21-1 is from reading with_run_open
- apply_run after the verified-set compare was not read

### First-run checklist (observable)

- [ ] If the ledger write waits, stderr contains 'still has to be written down' with the run id and passed or failed, and the process is still running.
- [ ] Exit code 0 only after the trusted row has check_passed true, own_check absent, own_changes set and apply_eligible true, and run.json has check.passed true and status done.
- [ ] The check command shows one new invocation for that confirmation.
- [ ] The applied file bytes match the verified worker output.
