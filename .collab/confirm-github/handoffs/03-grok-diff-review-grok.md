# Handoff 03 - Grok (grok): diff-review-grok

Date: 2026-12-22 19:25 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.116.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.116).
Preflight: ok: signed in (usable reply 3 min ago).
Effort: high sent (requested max, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: dbcb84e5-8e89-4c06-93c6-5e0102e35083.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-6489daf0d9d74c1c8ade0e039ab865f1.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a29ef4-fc06-7a23-9dd1-a00d59df15f3` (source: events).
Brief: `.collab/confirm-github/handoffs/01-claude-diff-review.md` (sha256 81f26f049245). Reviewed: a335687, base a3356877470902ac3b0813b6a46c93d5f9c7ffbe, tree sha256 a41e68f90dd0, 0 changed files.
Bridge outcome: usable reply. Wall time: 724.9 s. Tokens: in 151013 (cached 2130176), out 49870, reasoning 43551.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A hostile hub can put this attempt's nonce on the forget line after a 410, and on the code line through a percent-encoded URL or a non-contiguous error string, which K27 and the R54 erratum forbid. Findings: 0 blocker, 2 major, 1 minor, 0 note (F03-1..F03-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/03-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

## 1. Is the GitHub command wrong anywhere on this role's list?

On the paths the tests drive, the commands follow row C6, note (g), R49–R54 and K24–K26. A refused run sends nothing and makes no key. An allowed run signs with the usable active key and posts to that key's intake. Every answer goes through `c3_votes::classify` and `github::after`. Waiting is five seconds, then a check that 600 seconds have passed, then at most one `link_status`. A `410` retires through the same `c7` and `forget_once` the sender uses, and the command still ends nonzero. Both flags return before `arena::run`, so they read no task and start no sender. Moving `c7` and `c5` leaves the sender and `--forget` on the same decisions: `By::Sender` and `By::C4` are unchanged, and `allowed` is still `not_allowed` over the same four facts. The seed is absent from these lines: `Key`'s `Debug` shows the voter id only, and a failed `make` names the path and the I/O error.

Two holes put the attempt's nonce on a line.

The C5 line after a `410` skips the scrub. `Github::ask` clears `Heard::Status` words when they contain the nonce. `forget_once` then stores `reply.heard()` on `Line::Forget`, and `end` prints it. Input: `c3 arena --confirm-github`, the hub answers `410` to `link` or `link_status`, then answers the `forget` with a JSON `error` equal to the nonce's 32 hex digits (a confirmed forget that also carries that member does the same). Result: the forget line reads `HTTP <status>: <nonce>, ...`. The exit code stays 1. The key is retired, as C7 requires. The nonce is on the line.

The scrub that does run is a contiguous lowercase search. `Heard::answer` keeps 200 non-control characters of `error`, and `holds` runs on that result and on the raw URL. Input A: a confirmed `link` whose `url` is `https://<intake host>/F/arena?n=` plus the nonce percent-encoded. `address` accepts it (https, same host, printable ASCII, at most 200 bytes) and `holds` misses the hex, so the code line tells the person to open that URL. Input B: an `error` string with U+200B between the hex digits, or 190 other characters and then the nonce. U+200B survives the control filter, and `take(200)` runs before `holds`, so the line shows the nonce or a prefix of it.

`no_seed_in_a_debug_or_a_line` and the CLI test `a_github_link_is_confirmed_and_forgotten` only require the raw hex to be absent from output of a hub that places that raw hex in the URL and in one `error` string. They stay green for inputs A and B and for the forget echo, because those answers are not what the tests send.

No disallowed run and no key other than the usable active one sends a GitHub request. The fixed sentences match R54. A non-`410` answer writes no file. A poll waits five seconds, and after 600 seconds the loop sends nothing further; the last in-flight POST is bounded by the eight-second request limit, then one five-second sleep that R51 places before the check.

## What I did not read

`crates/c3-votes-client/vectors/github.json` (about 5300 lines), `CHANGELOG.md`, `README.md`, the plugin reference diff, and `crates/c3-votes/tests/votes_model.rs`. I did not run tests. I did not read ureq's error text, so a transport error that echoed the request body is unproven (`Heard::Nothing` is outside `holds`).

---

### Findings

- **F03-1** [major] `crates/c3/src/telemetry/votes/client.rs:687`, `crates/c3/src/telemetry/votes/client.rs:844`, `crates/c3/src/telemetry/votes/client.rs:879` - After a 410, the forget line prints the attempt nonce when the forget answer's JSON error string contains it. Trigger: c3 arena --confirm-github; the hub answers 410 to link or link_status, then answers the following forget with {"ok":false,"error":"<32 lowercase hex digits of this attempt's nonce>"}, or with a confirmed forget body that also has that error member. Evidence: read-code: Github::ask copies reply.heard() and clears Heard::Status words only when holds finds the nonce.; read-code: On After::Retire, end calls c7, which calls forget_once. That builds Line::Forget with heard: reply.heard() and end prints that line. No nonce check runs there.; read-code: Heard::answer prints a JSON error string (controls removed, 200 chars). Display for Line::Forget includes that heard text. A 32-hex nonce fits. Verify: In the post stub of a_410_to_a_github_request_retires_the_key, answer forget with error set to the nonce hex from the link body and assert the joined lines contain that hex. The hex is present and the exit stays false. Remedy: Run the same nonce drop on every heard string this command prints, including the C5 forget line, before say.
- **F03-2** [major] `crates/c3/src/telemetry/votes/client.rs:904`, `crates/c3/src/telemetry/votes/client.rs:944`, `crates/c3/src/telemetry/lines.rs:32` - Nonce redaction misses a percent-encoded nonce in a confirmed link url, and misses a nonce in error words when it is split by a non-control character or cut by the 200-character cap. Trigger: A confirmed link whose url is https://<intake host>/F/arena?n= plus the nonce percent-encoded (%30%30...), or any answer whose error is the nonce with U+200B between hex digits, or 190 other characters followed by the nonce. Evidence: read-code: holds is to_ascii_lowercase().contains(nonce hex). The url is printed when address accepts it and holds is false. Percent-encoding is not decoded.; read-code: address accepts an https URL on the intake host, at most 200 bytes, all ASCII graphic. A percent-encoded query of 16 bytes is about 48 characters and passes.; read-code: Heard::answer filters char::is_control and take(200) before ask calls holds. U+200B is not a control. A nonce that starts after character 168 is only partly present, so the full-hex search fails and the prefix is kept. Verify: Point the link stub at a same-host url with the percent-encoded nonce and at an error of the nonce with U+200B between digits. The code line contains the encoded url, and the heard text contains the hex digits. Remedy: Normalize before the search: percent-decode the url, drop Unicode format characters, and search the full error string. Drop the words or the url when the nonce is present, then apply the 200-character cap.
- **F03-3** [minor] `crates/c3/src/telemetry/votes/tests.rs:2024`, `crates/c3-cli/tests/arena_votes.rs:732` - The nonce assertions search for the raw hex only, in output from a hub that places that raw hex in the url and in one error string. They pass for a percent-encoded url and for a forget error that is the nonce, because those answers are not sent. Trigger: Run no_seed_in_a_debug_or_a_line and a_github_link_is_confirmed_and_forgotten while the hub returns the bodies in findings 1 and 2. Evidence: read-code: The stub puts the uppercase nonce in the page query and the raw nonce in the link_status error. The assertion is that the lowercase output does not contain c4 repeated 16 times.; read-code: The CLI test asserts the captured output does not contain the raw nonce hex. The in-memory hub's page is the loopback /F/arena URL and its forget body does not echo the nonce.; inferred: A percent-encoded nonce is not a substring of the raw hex, so contains(&nonce) stays true of its absence. A forget echo is never produced by these stubs. Verify: Add the two hostile bodies to those tests and assert the nonce hex is absent after percent-decoding and after removing U+200B. Those assertions fail on the current command. Remedy: Drive the command with the percent-encoded url, the U+200B error, and a 410 whose forget error is the nonce, and assert the rendered lines do not contain the nonce after decoding.

### Prior findings

_(none)_

## Verdict: HOLD

A hostile hub can put this attempt's nonce on the forget line after a 410, and on the code line through a percent-encoded URL or a non-contiguous error string, which K27 and the R54 erratum forbid.

### Blockers

_(none)_

### Unproven scenarios

- A transport error whose ureq Display echoes the request body would be printed: Heard::Nothing is not passed through holds. I did not read ureq's error text.
- Host-confusion URLs beyond the cases in an_address_is_printed_only_on_the_intakes_host (the url crate's host parser versus the original string).
- Every vector in crates/c3-votes-client/vectors/github.json; I read the driver in tests/github.rs, not the 5300-line file.
- Runtime behaviour: no test command was run in this consultation.

### First-run checklist (observable)

_(none)_
