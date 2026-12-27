# Handoff 14 - Grok (grok): delta-review-3-grok

Date: 2026-12-17 02:37 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 52 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 89d4e626-5777-415d-9e16-61f880bba24c.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-d1ab2571b7be4152b692a02fc568a7bb.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28196-cb69-73f3-ab46-03216f43fa6a` (source: events).
Brief: `.collab/release-0.2.23/handoffs/13-claude-delta-review-3.md` (sha256 29b80b4a2362). Reviewed: 285c144, base 285c1448f75361917590265893ed80c3532daf81, tree sha256 958f85f04947, 0 changed files.
Bridge outcome: usable reply. Wall time: 963.6 s. Tokens: in 131711 (cached 1588096), out 53980, reasoning 50780.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The unified stop rule, the single-line Linux row, and the changed sentences match the stated invariants, and the remaining kill windows are the ones already accepted. Findings: none. Structured reply (prompt-only transport): `handoffs/14-grok-delta-review-3-grok.reply.json`.
Raw event stream: `handoffs/14-grok-delta-review-3-grok.events.jsonl`.
Verbatim reply follows.

---

## 1
No sequence beyond the known limits. A taken pid is signalled only when `same` still says Alive. An unheld process is `ended` for good when a read misses it, shows another start time, or `same` says Gone, and it is never a parent again (`sweep_rounds`). A later row that only shares the pid is reported by `orphans_of` (including a holder with the same start time) and is not signalled. Still open, and already accepted: a Unix signal in the gap after the start time was re-read, a same-tick replacement that no read saw absent, a clock step, and a Linux helper reparented between looks (the stop can read as confirmed while it runs).

## 2
Not for an ordinary stop. Children already in the snapshot are taken and killed in that round. On the deadline path a process-group member is still taken after the leader has left the table; `reaped_at` does not gate the group match. Those processes are not left in `unknown`, so the stop can finish confirmed. A helper first seen naming a parent that has already ended unheld is only reported: round 4 on Linux would have killed it while the ppid still matched. That is the wanted report, and the stop is then not confirmed, not confirmed-while-running. Rounds are capped (5 for a deadline, 60 for a tree) and each new post-kill wait returns within 10 seconds. This path does not hang. `run_cli`'s reader joins stay unbounded, as accepted.

## 3
Yes for parent, start time, zombie, and an unreadable entry, on a stable process. Parent is still field 4 after the last `)`; the start time is still `start_iso_from_stat` (boot time once per walk); a zombie still has no start time; a failed `stat` read is still ppid 0, no start time, name from `comm`. On a successful read the name is the stat comm rather than `/proc/<pid>/comm`. I did not compare those two strings on a live kernel.

## 4
No. `C3_PLUGIN_COMPAT=1` still weighs marks (`weighs_marks` is `plugin()`). The helper sentences include a parent C3 itself stopped, between two looks, with a confirmed stop while that helper runs. The four kill waits call `root_exited_within(..., 10_000)`; only the panel member and the claude sign-in append that the process still runs. `linux-port.md` no longer says the parent must end by itself.

Did not run tests or a live `/proc` walk, and did not re-read Windows enumeration or `findings_tool` outside `apply_change`.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

The unified stop rule, the single-line Linux row, and the changed sentences match the stated invariants, and the remaining kill windows are the ones already accepted.

### Blockers

_(none)_

### Unproven scenarios

- Whether the stat comm equals /proc/<pid>/comm when the name contains a space or a backslash, on the kernel CI uses.
- A same-tick pid reuse in which every sweep read still shows the original start time, so ended is never set.
- A Linux walk that records a child's old ppid and then misses the parent: that child is reported, not killed, which is the wanted rule, but the race was not simulated.

### First-run checklist (observable)

_(none)_
