# Handoff 05 - Grok (grok): delta-review-grok

Date: 2026-12-16 19:36 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 39 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: c1808fa1-ec4c-42fe-b19d-4ae78f645a30.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-24ebbe6bad594ad3bcf7d44bab034af7.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2801c-bd5c-7483-b585-77e40313ddb4` (source: events).
Brief: `.collab/arena/handoffs/04-claude-delta-review.md` (sha256 77bdf257893d). Reviewed: 0c351ea, base 0c351ea13a5c1b7da91bf003323de06ae5bb6d79, tree sha256 b2e0a77b06cd, 0 changed files.
Bridge outcome: usable reply. Wall time: 472.5 s. Tokens: in 120493 (cached 1284992), out 35320, reasoning 31303.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - F02-1 through F03-5 are closed on the operator path: one current verdict stays on the canonical finding, and a status, link, odc, or reopen still refuses before any write or writes the file once. Findings: 0 blocker, 0 major, 2 minor, 0 note (F05-1..F05-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/05-grok-delta-review-grok.reply.json`.
Raw event stream: `handoffs/05-grok-delta-review-grok.events.jsonl`.
Verbatim reply follows.

---

## 1. Closure

F02-1 closed. A rejection on a duplicate is still written, and `arena_hint` names the canonical id when that finding has no refutation.

F02-2 closed. The clean sheet reads findings of replies in `used` (replies that became players). A later reply of a key already taken stays out of `used`.

F02-3 closed. `canonical_of` returns the smallest id of a stored cycle, and of a chain that enters one.

F02-4 closed. `validate_in` and MCP `findings_severity` refuse `--severity` when `C3_PLUGIN_COMPAT=1`, before any write. The shim does not forward `--severity`.

F02-5 closed. A judgment is `HistoryEvent.severity.is_some()`. A rejection whose note starts with `severity judged:` still refutes.

F03-1 closed. `set_status` clears `judged` on a rejection. `apply_change` refuses a severity while the finding is or becomes rejected. A reopen leaves `judged` empty.

F03-2 closed on the normal command. Linking a judged finding moves `judged` onto the canonical finding, drops it when that finding already has one, and refuses the link while the canonical finding is rejected.

F03-3 closed. `refutation` keeps a rejection since the last other status that has evidence and `by_model`. A later rejection without evidence leaves the earlier one in force. A reopen ends the window.

F03-4 closed. Same typed `severity` member as F02-5.

F03-5 closed. Same refusal as F02-4, so the compat run writes neither `judged` nor `by_model` as an empty string.

## 2. Principles

Each rule in the brief matches the code and its test: `a_rejection_takes_the_judgment_off`, `a_rejection_counts_until_the_finding_is_reopened`, `a_note_with_the_prefix_is_no_judgment`, `a_judgment_follows_the_link`, `a_rejection_counts_only_at_the_canonical_finding`, `the_marker_of_a_reply_that_plays_no_part_opens_nothing`, `a_stored_cycle_is_one_problem`.

## 3. Commands outside the arena

`--status`, `--same-as`, `--odc`, and a reopen still fail before the first mutation, then the file is written once. `--odc` and a plain `--same-as` append no history event unless a judgment moves. Every non-compat status event now stores `by_model` (the key stays absent in the compat run). The status line is the same; a move, a drop, or a rejection that clears `judged` adds one line after it, then the finding line, then at most one arena hint.

## 4. One verdict

The tool keeps a single current `judged` on the canonical finding. A rejection clears it. A link moves it or drops it. A stored cycle is one id, and `--severity` on any other member is refused with that id. A rejection of a duplicate does not refute the canonical finding; the hint names the id to reject.

Two leftovers. With `C3_PLUGIN_COMPAT=1`, `--same-as` still links and the `c.plugin` guard skips the move, so the verdict stays on the duplicate, which the arena does not read (finding #1). `--status rejected` together with `--severity` is refused before the write, and the message says the finding is already rejected, so the rejection is not saved (finding #2). `--status rejected` alone still clears `judged`.

## Not read

No git and no cargo. I used the supplied patch against `5108078` and the current functions above. I did not read the Bradley-Terry loop past the update formulas, the PowerShell oracle texts, or `docs/port`.

---

### Findings

- **F05-1** [minor] `crates/c3/src/findings_tool/mod.rs:1714` - With C3_PLUGIN_COMPAT=1, --same-as on a judged finding writes the link and leaves judged on that duplicate. apply_change skips the hand-over when c.plugin is true. The arena reads only the canonical finding, so the verdict sits on a finding the rating does not use. Trigger: Judge F03-1 without the compat switch, then run C3_PLUGIN_COMPAT=1 c3 findings --id F03-1 --same-as F02-1 while F02-1 has no judged severity. Evidence: read-code: The hand-over match requires c.plugin to be false. The same_as assignment after it still runs, so the link is stored and judged stays on the duplicate.; read-code: task_cases calls proven and refuted on canonical_of, so a judged field left on the duplicate is ignored.; read-code: The shim sets C3_PLUGIN_COMPAT and does not forward --same-as. The direct binary still accepts the flag. Verify: Judge F03-1, link it to an unjudged F02-1 under C3_PLUGIN_COMPAT=1, and check that F03-1.judged is still set while F02-1.judged is absent. Remedy: In the compat run, refuse --same-as when the finding has judged, with the same sentence the normal run uses for a duplicate, so the link is not written without the move.
- **F05-2** [minor] `crates/c3/src/findings_tool/mod.rs:1702` - --status rejected together with --severity is refused before any write. rejected_after is true because the new status is rejected, and the error says the finding is already rejected and must be reopened. The rejection is not saved. --status rejected alone still clears judged. Trigger: A proposed finding that already has judged, then c3 findings --id F --status rejected --note why --severity none --evidence ran it (the none form also needs the note). Evidence: read-code: rejecting is folded into rejected_after, and any non-empty severity returns the reopen error before set_status.; read-code: set_status clears judged when the status becomes rejected, which is the path the combined command never reaches. Verify: On a judged proposed finding, run the combined command and confirm the process errors, findings.json is unchanged, and the same command without --severity clears judged. Remedy: Treat a rejection as the take-back: allow --status rejected with --severity none, or refuse it with a sentence that says the rejection itself clears the judgment, and do that check only when the finding is already rejected.

### Prior findings

- F02-4 - fixed - The listed trigger no longer writes by_model as an empty string. validate_in and MCP findings_severity return SEVERITY_IN_PLUGIN_MODE before mode_status.

## Verdict: ACCEPT

F02-1 through F03-5 are closed on the operator path: one current verdict stays on the canonical finding, and a status, link, odc, or reopen still refuses before any write or writes the file once.

### Blockers

_(none)_

### Unproven scenarios

- cargo test was not run, so the named unit tests were read and not executed.
- A findings.json already stored as rejected while judged was still set was not in this tree. Reopen clears judged only when the rejection itself ran under this set_status.
- The compat --same-as path and the combined reject-plus-severity refusal were read and not executed.
- A byte-identical rewrite of a live plugin findings.json was not compared.

### First-run checklist (observable)

_(none)_
