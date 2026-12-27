# Handoff 03 - Grok (grok): diff-review-grok

Date: 2026-12-16 03:14 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: d7c5bddf-df2f-416e-bd37-1efd65542601.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-4decd65728da46c3aa0e3d2bd439ece0.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27c96-faf6-7b01-9302-ac438dea001d` (source: events).
Brief: `.collab/coordinator-model/handoffs/01-claude-diff-review.md` (sha256 8af9bf4440ba). Reviewed: 9e190ba, base 9e190ba930162f0e5a0cbaff458f11832de3c32f, tree sha256 c9bfb9295a93, 0 changed files.
Bridge outcome: usable reply. Wall time: 661.3 s. Tokens: in 209182 (cached 2026752), out 45871, reasoning 42102.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Automatic seats keep the coordinator's own family and every lower rung out except the documented fallback and an explicit name, and a journal failure falls back instead of refusing the consultation. Findings: none. Structured reply (prompt-only transport): `handoffs/03-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/03-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

## 1

With another candidate still eligible, the panel draw, `--panel-all`, the routed bare default, the acceptor draw, resume/fork continuation, and the roster walk leave the coordinator's own family and every lower rung unseated. `CoordinatorLab::keeps_out` (`crates/c3/src/panel/plan.rs`) keeps `member <= coordinator` out on a weighty purpose and the whole lab out on every other purpose. Panel `build` (the `--panel-all` size is applied after the rule), `route_single_default` (the rule runs before `prefer_position`), `route_acceptor_default` via `WalkGates`, `walk_full_ctx`, and `seat_marks` in `crates/c3/src/cli/router.rs` all pass that value and the purpose. A higher family stays eligible.

The own model or a junior is seated for these inputs:

- Fallback when skipping the lab would leave no `run` member. `apply_coordinator_lab_rule` then changes nothing; `walk_full_ctx` repeats the walk with the rule off. The old order can pick the own model or a junior. Under `--panel-all` every remaining `run` member of that lab is seated. Continuation keeps the previous reviewer only when that fallback left the entry `run` or `WalkGate::Pass`.
- An explicit name: `--require`, a roster requirement (those positions are not skipped), `--provider`, or `--model`. A non-empty `o.model` disables the rule in `build`, both route functions, and `walk_full_ctx`.
- `C3_PLUGIN_COMPAT=1`, which makes `coordinator_lab_rule_on` false.

`c3 providers` "would select" calls `keeps_out` with purpose `""`, so seniors stay out there too unless that fallback has nobody else.

## 2

An unclean session id, a relative `CLAUDE_CONFIG_DIR`, no `<id>.jsonl`, two such files, an unreadable `projects/` entry (`folder.ok()?` in `claude_code_journal_path`), an mtime older than five minutes, and any I/O or parse miss return `None`. `resolve_coordinator` adopts the id only inside `if let Some` / `if let Ok` and otherwise keeps the inferred host. The consultation continues.

A stale session id still supplies a model while that journal's mtime is inside five minutes. The check is `metadata().modified()` in `claude_code_session_model_from`: a user or tool line refreshes it, and a timestamp in the future counts as fresh. That is the window a long-lived `c3 mcp` server still has after `/clear`.

A sidechain line is skipped only when top-level `isSidechain` is JSON `true`. The id kept is the latest other assistant `message.model`, so a sub-agent that runs `c3` is recorded as the main thread. The one matching file is used whichever project folder holds it.

## 3

`own_model_warning` runs before provider, engine, and auth. `same_model` drops one trailing effort word (`-low`, `-medium`, `-high`, `-xhigh`, `-max`) and a trailing `[1m]`, then uses `model_match` for Claude ids and case-folded equality otherwise. Alias `opus` matches every `claude-opus-*` id. `claude-opus-5-5` matches `claude-opus-5-5-high` and stays distinct from `claude-opus-4-8` and from Fable. The warning fires across labels and engines, including an Antigravity host-model record against a Claude reviewer. The origin is Claude Code's session journal only for `host-model` plus host `claude-code`; any other `host-model` record says the Antigravity transcript; every other source says `CODEX_CONSULT_COORDINATOR`.

A second effort suffix is left in place, so `id-high-max` and `id` stay silent. A different family stays silent.

## 4

`read_session_tail` holds at most the last 1 MiB in a local `String`. The only stored value is an id that passes `valid_host_model_id` (at most 80 bytes; letters, digits, `.`, `_`, `-`, `/`), on the coordinator record. The dry-run line and the warning name that id and the source label. The path and the message body are dropped. A line that does not parse is skipped.

## 5

Resume/fork continuation and the acceptor draw have no test with a known coordinator model. Both call `keeps_out`. The acceptor test still uses a lab with no model (`"zhipu".into()`), so a senior is never admitted there. `--panel-all` shares `build` with `--panel`. Already covered: journal path and age, the sidechain boolean, the ladders, the roster walk, and the CLI dry-runs for the panel, the standing walk, diff-review, `router explain`, and `c3 providers`.

## Unread

Read the design (A–C), the patch, and the current draw, route, walk, would-select, resolver, and warning functions. The rest of `run.rs` and `providers.rs`, and the engine launch path, were not read. No test command was run.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

Automatic seats keep the coordinator's own family and every lower rung out except the documented fallback and an explicit name, and a journal failure falls back instead of refusing the consultation.

### Blockers

_(none)_

### Unproven scenarios

- Claude Code may write isSidechain as something other than a JSON boolean; the skip compares Bool(true) only, and the tests use that boolean.
- A live c3 mcp server in the five minutes after /clear: the code treats the old journal's mtime as fresh, and this reading did not observe a live server.
- Acceptor draw and resume/fork continuation with a known coordinator model were read and not executed.

### First-run checklist (observable)

_(none)_
