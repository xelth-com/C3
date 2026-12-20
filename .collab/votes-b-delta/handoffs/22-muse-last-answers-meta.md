# Handoff 22 - Meta Muse (muse): last-answers-meta

Date: 2026-12-20 20:27 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (usable reply 20 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 3a9bf5e9-0166-4bbe-9ca1-7e6d12d83aa6.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-7bb0f66ec8f241f69b55b214c44a3092.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a294e8-6416-75a0-9a3f-a7ea1de3d71e` (source: events).
Brief: `.collab/votes-b-delta/handoffs/21-claude-last-answers.md` (sha256 b893ec0736a1). Reviewed: 6423ef0, base 6423ef01a6ddd9740e4475434c41daacc6d6ca0e, tree sha256 19607f7a889a, 0 changed files.
Bridge outcome: usable reply. Wall time: 240.2 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b-read\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - All asked findings are closed except note-level residues (a whole non-JSON 400 still drops, the spool status line still prints its 0-counts above the new warning), and the answers bring no new breakage. Findings: 0 blocker, 0 major, 0 minor, 5 note (F22-1..F22-5, tracked in `findings.json`). Structured reply: `handoffs/22-muse-last-answers-meta.reply.json`.
Raw event stream: `handoffs/22-muse-last-answers-meta.events.jsonl`.
Verbatim reply follows.

---

**ACCEPT** — the patch closes F19-1, F19-2, F19-4, F20-1, F20-2, F20-3, F20-5 and two of the three F19-6/F20-4 status lines, each with a test; what stays open is note-level.

## 1. Earlier findings

- **F19-1 closed** — `complain_to` now requires `"ok": true` and an `is_public_ref` reference before `store_ref` (`complaint.rs:160-175`); `a_complaint_needs_the_intakes_yes` pins four rejecting bodies.
- **F19-2 / F20-2 closed** — the salt clause is gone; the line speaks only of the record (`complaint.rs:850-853`). The blank-record-beside-a-salt case is tested and asserts no `no salt`.
- **F19-3 half closed** — a *cut* 400 drops nothing now (finding #1 keeps the rest): every answer goes through `whole_body` (`spool.rs:1018-1020`), with test `a_cut_refusal_drops_no_event`. Still open: a *whole* 400 that is not the intake's JSON error still drops via regex (`spool.rs:894-895` over `spool.rs:317-321`).
- **F19-4 closed** — refusal reasons split into `refusals` on the refused count, keep reasons on the kept count (`votes/client.rs:403,462-466,484-487`); new two-reason test.
- **F19-6 / F20-4, the three `--status` lines** — last-flush closed (`cli/telemetry.rs:557-561`), instance-id closed (`:592-596`). Spool half open (finding #2): the new `cannot be read … unknown` line is *added*, but the `0 event(s) … in 0 file(s)` line above it still prints (`:486-494`, `spool.rs:1220`).
- **F20-1 closed** — same fix as F19-3's cut half; comment reworded honestly.
- **F20-3 closed** — producers and `complain_to` go through `instance_to_send`, which errors on `Unreadable` without minting (`mod.rs:287,307`, `complaint.rs:92`); `instance_id()` is removed and `instance_id_in`'s only non-test caller is the guarded path. Test seeds an unreadable salt.
- **F20-5 closed** — `newest_ref` deleted; no callers remain; tests read `refs.ndjson` directly.

## 2. What the answers brought of their own

- **`instance_to_send`** — three callers, all under the spool lock as its doc requires: both `record_*` run it inside `enqueue_built`'s build closure (which runs under the lock, `spool.rs:466-474`), `complain_to` under its explicit spool lock. Failure always speaks: consultation warns and counts not-spooled, rating warns and stays for the backfill, complaint exits 1 with `nothing was sent`. Wart: stale `[`instance_id`]` doc link where the function was removed (finding #4).
- **`complain_to`** — the `ok:true` gate and ref gate are right, including `Err` (not silent `Ok(None)`) when the intake takes the complaint but names no usable reference. A retry then duplicates the complaint, but the message says it was taken, so this is honest.
- **`post_events`** — the 400 fix is correct; side effect (finding #3): any non-2xx without one `Content-Length` now reports `is not the intake's JSON answer`, even when chunked text held the reason. The 413 single-drop is status-only and unaffected, which is fine.
- **`send_due` counts** — clean: `refused` counts noted refusals exactly as before, `waiting` cannot underflow (at most one of sent/refused/missing per message), un-noted refusals fall into kept/waiting as before, and the 410/`gone` suppression is unchanged.

Not read: `notspooled.rs`, `sender.rs`, `backfill.rs` bodies, ureq sources, the hub; no command or test ran (read-only).

## Requested checks

- **RC1** (repo root; workspace-write; 20 min): `cargo test -p c3 --test telemetry`, `cargo test -p c3 telemetry::votes`, `cargo test -p c3-cli --test arena_votes`. Settles that the four new tests pass.
- **RC2** (finding #4; repo root; workspace-write for target dir; 5 min): `cargo doc -p c3 --no-deps`. Settles the broken `[`instance_id`]` link warning at `mod.rs:340`.

---

### Findings

- **F22-1** [note] `crates/c3/src/telemetry/spool.rs:895`, `crates/c3/src/telemetry/spool.rs:317` - F19-3 is half closed: a whole 400 whose body is not the intake's JSON error still drops an event via regex over the raw text. Trigger: POST /v2/events answers a whole HTTP 400 (one Content-Length) whose body is not a JSON object with ok:false/error yet contains 'events[i]: <reason>' text. Evidence: read-code: Every answer now goes through whole_body; a whole non-JSON body yields its raw text.; read-code: PostAnswer::answer puts the raw body into error when the body is no JSON object, and event_refusal matches events[i]: in that error string.; read-code: The 400 arm drops events[i+k] on that match with no check that the body was the intake's JSON refusal. Verify: Loopback test: whole 400 with body 'events[0]: bogus' (text/plain, one Content-Length), two queued events; observe whether event 0 leaves spool.ndjson. Remedy: Gate the 400 per-event drop on the body being the intake's JSON (object with ok false and an error string naming events[i]:), as F19-3's remedy asked.
- **F22-2** [note] `crates/c3/src/cli/telemetry.rs:486`, `crates/c3/src/cli/telemetry.rs:495`, `crates/c3/src/telemetry/spool.rs:1220` - --status prints contradictory spool lines for an unreadable spool.ndjson: '0 event(s), 0 complaint(s) in 0 file(s)' above 'how much it holds is not known'. Trigger: Make spool.ndjson unreadable (directory of that name, ACL denial) and run c3 telemetry --status. Evidence: read-code: The counts line prints unconditionally from spool.counts(); the cannot-be-read line is added after it instead of replacing it.; read-code: counts() reads with unwrap_or_default, so an unreadable spool counts as (0,0,0,None).; read-code: The new test asserts the warning line is present but never asserts the 0-counts line is gone. Verify: Run --status with spool.ndjson a directory and read both spool lines. Remedy: When unread() is Some, print only the cannot-be-read spool line (or mark the counts unknown) instead of printing 0-counts first.
- **F22-3** [note] `crates/c3/src/telemetry/spool.rs:1018` - Since every /v2/events answer goes through whole_body, non-2xx answers without one Content-Length (chunked, close-delimited) now report 'is not the intake's JSON answer' instead of any reason they carried. Trigger: Any 403/429/5xx (or un-matched 400) answered chunked or without Content-Length during a flush. Evidence: read-code: A non-whole answer becomes empty text for every status now, not just 2xx.; read-code: Empty body yields why 'HTTP {status} (...) is not the intake's JSON answer', which then feeds report.stopped. Verify: Loopback flush with a chunked 500 carrying text; observe the stopped reason. Remedy: Keep a distinct reason for 'answer did not come whole' (as complain_to has) instead of reusing the not-JSON sentence.
- **F22-4** [note] `crates/c3/src/telemetry/mod.rs:340` - The doc comment on instance_id_in still links [`instance_id`], the function this patch removed, leaving a broken rustdoc link. Trigger: Build docs for the c3 crate. Evidence: read-code: Doc reads '[`instance_id`] with an explicit directory (for tests)'.; read-code: instance_id() is gone; instance_to_send is the replacement. Search for 'instance_id()' in src finds no definition. Verify: Run RC2 and look for the unresolved-link warning. Remedy: Reword the doc to name instance_to_send/instance_id_if_exists_in as the live neighbours.
- **F22-5** [note] `crates/c3/src/cli/telemetry.rs:62` - The new unread() helper reads entire files (fs::read) just to test readability, so --status now reads spool.ndjson and the last-flush record twice, once fully. Trigger: Run c3 telemetry --status with a large spool.ndjson. Evidence: read-code: unread() calls std::fs::read(path) and discards the bytes.; read-code: counts() already read the same spool file just above the unread() call. Verify: Inspect --status I/O or code; no behaviour check needed. Remedy: Probe readability with File::open (or a 1-byte read) instead of fs::read.

### Prior findings

_(none)_

## Verdict: ACCEPT

All asked findings are closed except note-level residues (a whole non-JSON 400 still drops, the spool status line still prints its 0-counts above the new warning), and the answers bring no new breakage.

### Blockers

_(none)_

### Unproven scenarios

- No test, build or doc command ran (read-only session); the four new tests are read, not executed.
- Whether the real intake ever answers non-2xx chunked or without Content-Length, which now degrades flush reasons (finding #3).
- ureq chunked/close-delimited behaviour relied on for the cut-400 fix was not re-read in this consultation.

### First-run checklist (observable)

_(none)_
