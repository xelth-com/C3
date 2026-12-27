# Handoff 20 - Grok (grok): delta-review-4-grok

Date: 2026-12-17 03:46 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 51 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: f205dbc0-b7a5-4580-93a0-7d62d15bc069.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-8b28f854887a4603a183524986742dc5.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a281d4-a07a-7aa0-8070-f579fc05fb86` (source: events).
Brief: `.collab/release-0.2.23/handoffs/18-claude-delta-review-4.md` (sha256 8cb96896bcdd). Reviewed: 43ae219, base 43ae219b5af03eea2098cf922124951281d1919d, tree sha256 043ec8ba1d46, 0 changed files.
Bridge outcome: usable reply. Wall time: 1075.7 s. Tokens: in 151541 (cached 2406528), out 73738, reasoning 69665.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The sweep matches the four claims and does not kill a foreign process or drop one of ours unreported; one changelog sentence about who is told a process still runs is wrong. Findings: 0 blocker, 0 major, 1 minor, 0 note (F20-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/20-grok-delta-review-4-grok.reply.json`.
Raw event stream: `handoffs/20-grok-delta-review-4-grok.events.jsonl`.
Verbatim reply follows.

---

**1.** Yes. `gone` is the list `descendant_tree` builds when the live start is missing or differs (`subprocess.rs` 1144-1149); `kill_tree_checked` passes it through. Round 0 marks a matching pair `ended` (`bounded.rs` 481-483) and the kill loop skips it (516-518). `parent` stays false (455), so a later occupant is not walked by `tree_to_reap`; `orphans_of` only reports. Children already in the first table are taken in that round and still face `identity_of`.

`c <= next` (236) puts a child stamped with the next holder's start into doubt, so it is reported and not killed. `next_holder` keeps the earliest other start for the sweep (208-218), for ended rows and unchecked rows (496-497), including after that row has gone. A doubtful pid is skipped as already listed only when the enumerated start is not `"<gone>"` and `pid_identity` is not `Gone` (1263-1267).

Nothing on this path terminates a process outside the snapshot, or leaves one of ours running with no report, past the limits already written down: same start time if the end was never seen; a Linux helper reparented between looks; a clock set back.

**2.** No. `orphans_of` runs only once the row is unheld and no longer listed as itself, so an ordinary stop gains no extra doubt and no extra round. A Windows kill holds the handle, and the pid is not reused. The sweep is capped at 60 looks 50 ms apart, or 5 looks on a deadline scan; `root_exited_within` is 10 s and `REAP_WAIT` is 5 s.

**3.** Yes. Line 89 says C3 waits ten seconds and for the first two says the process still runs. The panel member prints that after the full 10 s (`panel/run.rs` 2615). The sign-in timeout returns a fixed sentence and drops `Probe::hung` (`claude_auth.rs` 373). The `--version` probe, listed third, includes the hung note (817). `run_cli` does not print it (`mcp/mod.rs` 1371). The new same-tick sentence matches `gone` plus `next_holder`, and the MCP output sentence matches the unbounded `join` of the readers.

---

### Findings

- **F20-1** [minor] `CHANGELOG.md:89`, `crates/c3/src/panel/run.rs:2615`, `crates/c3/src/engines/claude_auth.rs:373`, `crates/c3/src/engines/claude_auth.rs:817`, `crates/c3/src/mcp/mod.rs:1371` - The Fixed bullet says that, of the four stops that now wait ten seconds, C3 says the process still runs for the first two. The sign-in check (second) returns a fixed timeout sentence and drops Probe::hung, so it never says that. The engine --version probe (third) does include the hung note, which can contain "the process itself still runs". The MCP run_cli path prints no such sentence. Trigger: A claude auth status probe is killed after its timeout and the process is still alive ten seconds later; the recorded reason is the fixed sentence only. Evidence: read-code: The bullet says C3 waits ten seconds and for the first two says that it still runs, after listing a panel member, a claude sign-in check, an engine probe, and an MCP command.; read-code: After root_exited_within(child, 10_000) fails, the panel prints that the member was told to stop and still runs.; read-code: On cap.timed_out the sign-in check returns a fixed "did not finish" sentence and does not include Probe::hung.; read-code: probe appends "the process itself still runs" to hung, and launcher_verdict puts hung into the --version result.; read-code: run_cli kills the child, waits 10 s for exit, then joins the output readers, with no still-runs message. Verify: Read the sign-in timeout return in claude_auth.rs and the version-probe verdict side by side: the sign-in format string has no hung note; launcher_verdict interpolates v.hung. Remedy: Say the panel member prints "still runs" after the full ten seconds, the engine probe includes the hung note, and the sign-in check keeps a fixed sentence.

### Prior findings

_(none)_

## Verdict: ACCEPT

The sweep matches the four claims and does not kill a foreign process or drop one of ours unreported; one changelog sentence about who is told a process still runs is wrong.

### Blockers

_(none)_

### Unproven scenarios

- The 1288 Windows tests and 92 Linux process tests were not executed here.
- A clock step during the sweep that makes a stored next-holder start earlier than a child of the ended process was not simulated; the remembered minimum would then omit that child from the report.
- The Toolhelp fallback, which reads each start after the snapshot and may blank it, was not replayed through next_holder.

### First-run checklist (observable)

_(none)_
