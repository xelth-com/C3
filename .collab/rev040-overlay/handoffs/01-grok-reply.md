# Handoff 01 - Grok (grok): reply

Date: 2026-12-30 07:06 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.122.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from roster; engine grok (/home/radxa/.local/bin/grok); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.122).
Preflight: ok: signed in (usable reply 32 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 12 of 42 for -Provider grok (engine, model applied).
Effort: high sent (requested max, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: a469b0f5-c5ed-4eb3-89e4-a7e03155dfc8.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file /tmp/codex-consult-prompt-bfc7a235b1654de29fae5633ca4b0e23.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2c584-0871-74a0-8d37-ff35741b4b82` (source: events).
Brief: `.collab/rev040-overlay/brief.md` (sha256 42cb43dbc577). Reviewed: d4aa15b, base d4aa15be28a8e982751ed623a2f4182236c16b9b, tree sha256 e8d1daa31360, 0 changed files.
Bridge outcome: usable reply. Wall time: 711.7 s. Tokens: in 160409 (cached 2363648), out 54508, reasoning 48545.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A host session's clear deletes the shared project overlay other sessions use, and a require matcher that hits both an in-session and an out-of-session entry drops the outside reviewer with no error or warning. Findings: 0 blocker, 2 major, 3 minor, 0 note (F01-1..F01-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-grok-reply.reply.json`.
Raw event stream: `handoffs/01-grok-reply.events.jsonl`.
Verbatim reply follows.

---

## 1. Routing paths and required reviewers
Consult, panel planning, `router explain`, the roster walk, stand-ins, work start and `work --recommend` take the roster through `routing_roster`. `c3 providers` and the session-start hook use `for_display` (read, no idle refresh). A panel member does not re-read the overlay: the seat and the session line are fixed in the member spec. Work resume reads the roster file only and keeps the trusted worker. Status, wait, kick and cancel do not re-route. `C3_PLUGIN_COMPAT=1` and a maintenance child skip the overlay and print nothing; a normal `c3 consult` does not set that switch.

`--require` of a matcher that is entirely outside the session refuses. A roster-file `require` that is entirely outside is dropped and the panel says so. A matcher that also hits an in-session entry keeps only the inside positions and records neither an error nor a dropped warning (finding #2). Those outside reviewers are not seated and are not required.

## 2. Other sessions and projects
A host session id is stored as `s-<hash>.json` under the checkout hash. Another id does not read that file. With no session id the file is `project.json`, and every session of that checkout with no live file of its own uses it (the new test sets this up). The file stores the project path; a mismatch refuses the run. `clear` in a process that has a session id deletes the session file and `project.json` (finding #1), so the project overlay other sessions are using disappears.

## 3. Protections
`also` of an exact name (`#n` or `label :: model`) clears `on_request` on the in-memory roster only. Reserve, an outage, `ext.c3.inactive`, and a missing worker role stay. Naming a switched-off entry is refused at `set`. A role list does not grant `worker`.

## 4. A run already going, and a bad file
A detached consult keeps the reviewer in `drawn`. Panel members keep the spec. Work resume does not read the overlay, so a resume of the same worker continues; a plan switched off since launch still refuses. The next new start reads the overlay again. An unreadable file, a version other than 1, a bad time, or a stamp that cannot be read refuses consult, panel, work start and recommend. `providers` and the hook print that and still show the plain roster. Saves use `write_text_atomic` (temp, flush, rename, at most eight tries, 250 ms apart). A crash leaves the previous file. `clear` deletes without parsing, so a damaged file can be removed.

## 5. The other checks
With no overlay file, seat choice matches the previous roster walk. A malformed `CODEX_CONSULT_NOW` now fails those commands because `routing_roster` reads the clock. Nothing here starts the same review twice. The file lock waits at most 10 s and is dropped with the handle; the rename wait is at most 2 s. `show` says a role with nobody left is refused unless the command names a model; `--provider` alone still starts and warns (finding #3). The skill text matches the code. Windows drive letters are lowercased after canonicalize. If canonicalize fails, the key is git's path string; a successful UNC canonicalize becomes `UNC\server\...` after `dunce_simplify`, a different key, so the overlay is missed (finding #4). A failed stamp write is ignored, so the 12 h idle clock does not move (finding #5).

Not read in full: telemetry, doctor, setup and findings roster reads; the detach child's environment; the pre-existing roster tests outside this patch. The patch was read, not applied.

---

### Findings

- **F01-1** [major] `crates/c3/src/roster_session.rs:666` - `c3 roster session clear` in a process that has a host session id deletes that session's overlay and the shared project.json, so every other session of the checkout that was using the project overlay loses it. Trigger: A no-id `c3 roster session only` writes project.json and a second session with no file of its own is bound by it. A Claude session that has its own overlay then runs `c3 roster session clear`. Later no-id calls and the second session no longer see the project overlay. Evidence: read-code: candidates() is the session file, then project.json. clear() removes every candidate. The new test sets a project overlay, clears session "one", and asserts only that session one shows no overlay; it never checks session two after the clear.; inferred: Before the clear, session two is asserted to show the project overlay (only #1). Deleting project.json is what makes session one's later read show no overlay, because a missing session file falls through to project.json. Verify: With a temp codex home and the SESSION roster, run `roster session only #1` with no session id, then `roster session only #3` and `roster session clear` with CLAUDE_CODE_SESSION_ID=one. `providers --short` with no id, and with SESSION_ID=two, must still show only #1. Today both lose it. Remedy: When this process has a session id, delete only s-<hash>.json. If clear must not fall through onto project.json, write a per-session tombstone; do not delete the shared file.
- **F01-2** [major] `crates/c3/src/panel/plan.rs:899` - resolve_required_reviewers omits session-out positions with no error and no dropped warning when the same matcher also matches an in-session entry, so a required reviewer is left out and the panel can finish without them. Trigger: The session overlay keeps one of two active, non-on-request entries of one label and leaves the other out. Then `c3 consult --panel --require <that-label>`, or a roster `require.<purpose>` of that label. Evidence: read-code: Positions are partitioned into left_out and active. The error (explicit) and r.dropped (roster file) run only when active is empty. When active is non-empty, left_out is discarded and the loop continues. The new test covers only a matcher that is entirely outside (#1 under only #3). Verify: Roster with two non-on-request entries of label L. `roster session only` the second. `consult --task t --purpose checkpoint --panel --require L --dry-run` must refuse or warn that the first entry was required and left out. Today it plans with only the second required. Remedy: If any position of the matcher is session_out, refuse an explicit --require, and for a roster-file require push the matcher to dropped and warn, including when other positions of that matcher remain.
- **F01-3** [minor] `crates/c3/src/roster_session.rs:741` - `roster session show` says a role with nobody left is refused unless the command names a model, but naming only --provider still starts that run and prints the outside warning. Trigger: `roster session only #1` (not a worker). show prints `work: nobody - such a run is refused unless it names its model`. `c3 work --provider spare` and `c3 consult --provider <an outside label>` both start. Evidence: read-code: describe() uses that sentence for an empty left() list. The only_these test expects exit 0 for `--provider nat-route` with no model, plus the outside warning. The coordinate skill says a reviewer named with --provider or --model still runs. Verify: After `only #1`, run `roster session show` and `consult --task t --purpose checkpoint --provider spare --dry-run`. show says refused; the dry run exits 0 and warns. Remedy: Say the run is refused unless the command names the reviewer with --provider or --model.
- **F01-4** [minor] `crates/c3/src/roster_session.rs:99`, `crates/c3/src/providers.rs:3486` - On Windows the overlay key is not stable for a UNC checkout: a failed canonicalize keeps git's path, while a successful one becomes `UNC\server\...` after dunce_simplify strips only `\\?\`, so the overlay file is not found and the full roster is used. Trigger: The checkout is on a UNC path. One `c3 roster session only` runs while canonicalize fails (git's `//server/share/repo` is stored). A later consult runs when canonicalize succeeds. Evidence: read-code: Place::here canonicalizes the git toplevel and, on failure, keeps that string, then lowercases it on Windows. dunce_simplify only strips the `\\?\` prefix, so `\\?\UNC\server\share\repo` becomes `UNC\server\share\repo`, not `\\server\share\repo`. The directory name is the hash of that string. A missing file is treated as no overlay. Verify: On Windows, with a UNC repo, compare the project string Place::here would store when canonicalize succeeds and when it fails. They differ, and the second process does not load the first process's overlay. Remedy: Normalize UNC the same way every time (`\\?\UNC\` to `\\`). If the root could not be canonicalized, refuse to read or write a session overlay.
- **F01-5** [minor] `crates/c3/src/roster_session.rs:416` - A failed write of the `.used` stamp is ignored, so runs do not extend the 12 hour idle life. Twelve hours after set_at the next routing run says the overlay ended and deletes it. Trigger: The overlay JSON is writable and the sibling `.used` file is not (rename denied, or the stamp write returns an error). Consults keep succeeding. After 12 hours from set_at, the next consult or `work --recommend` drops the overlay. Evidence: read-code: The stamp write is `let _ = write_text_atomic(...)`. read() uses max(set_at, stamp). With no new stamp, used stays set_at. Expiry is `now - used > 12h`, and a real run then removes the file. Verify: Make the `.used` path undeletable or unwritable after `roster session only`, run a consult inside 12 hours (it should succeed), then advance CODEX_CONSULT_NOW past 12 hours from set_at and run `work --recommend`. The overlay is reported ended and removed. Remedy: If the stamp write fails, surface the error on the run. Do not treat the overlay as unused.

### Prior findings

_(none)_

## Verdict: HOLD

A host session's clear deletes the shared project overlay other sessions use, and a require matcher that hits both an in-session and an out-of-session entry drops the outside reviewer with no error or warning.

### Blockers

_(none)_

### Unproven scenarios

- The new roster tests were not executed; the clear and mixed-require claims are from reading the patch.
- A live Windows UNC canonicalize failure was not observed.
- The detached child's environment was not fully read. The seat is pinned by drawn, so a missing session id on the child should not reseat it; that was not run.
- run_prepared(may_move false) does not reload the overlay. The start path only pins a kept worker when select_worker returns that same position, so the launch should match; a two-entry same-model worker start was not executed.
- telemetry, doctor, setup and findings still call read_reviewer_roster; those are views, not seat selection, and their bodies were not re-read.

### First-run checklist (observable)

_(none)_
