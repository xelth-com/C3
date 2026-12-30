# Handoff 01 - Grok (grok): reply

Date: 2026-12-30 06:28 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.122.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from roster; engine grok (/home/radxa/.local/bin/grok); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.122).
Preflight: ok: signed in (usable reply 43 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 12 of 42 for -Provider grok (engine, model applied).
Effort: high sent (requested max, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: a3c0c1ad-4b3e-48e3-99e2-099818da4839.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file /tmp/codex-consult-prompt-3c324f584e8e4680978680090448c249.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2c566-a2da-79b0-8e5a-5ba65a2b88e4` (source: events).
Brief: `/tmp/claude-1000/s/851468486178/scratchpad/hub/brief.md` (sha256 cbca2fadf71d). Reviewed: e596375, base e5963756d21e4c56dfd790e46aa4fae41052d65f, tree sha256 15f49aa80177, 0 changed files.
Bridge outcome: usable reply. Wall time: 330.8 s. Tokens: in 163468 (cached 4200704), out 35142, reasoning 28401.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - A stored rules-1 case stays one counted row, and the same case id sent again under rules 2 does not add a second count. Findings: none. Structured reply (prompt-only transport): `handoffs/01-grok-reply.reply.json`.
Raw event stream: `handoffs/01-grok-reply.events.jsonl`.
Verbatim reply follows.

---

## 1. Stored cases of rules 1

No untouched rules-1 case changes its result or vanishes. A case row is keyed by voter id and case id, and this patch writes no migration. `scan::read_case` counts a row in state `one` with players when `rules` is in `COUNTED_RULES` (`1` and `2`), so a row that counted under 1 still counts. `MODELS` and `ALIASES` only gain keys (`deepseek-v4-1-flash-1214`, `k3-2-flash`); no key a rules-1 vote can send is removed or remapped. The count still ignores the rules cell except as that filter. Sampled `count.json` vectors keep the same ratings; only the envelope member `rules` flips from 1 to 2.

A later accepted message for that same case id can change the row. That is the merge already in pinned `c3-votes` (rev `b66f535`): `V` becomes `max(V, N)`. A rules-2 message with the same tokens replaces the outcome. A rules-1 message after that does not. An untouched rules-1 row does neither.

## 2. One case under both numbers

It does not count twice. The case id is an HMAC of the content digest, and that digest does not include the rules number (`c3-votes-client` in the rules-2 tree: `words::case_id`, `cases` snapshot). Both messages are one row. `merge` keeps a single `(U, V, C)`. The new hub test sends one case as rules 1, then 2, then 1 again; `scan::read` returns that case id once and `other_rules` is 0. Rules 3 is `400` before a write.

## 3. What an old C3 (rules 1) sees

C3 0.3.0 (`031-quota`, `c3_votes_client::RULES = 1`) still sends rules 1. `ACCEPTED_RULES` is now `[1, 2]` and still accepts 1, so those votes stay `200` and stay in the same table. Public and admin JSON say `rules` 2 even when every stored case is rules 1: that member is the highest number the count reads (`count::RULES`), not the number on the rows. `/C3/ARENA` does not read it (`render_arena`). The 0.3.0 `c3` crate does not fetch `/T/v2/public/arena`, so `c3 arena` on the machine is unchanged. Pair and place numbers for the same stored cases stay the same. The two new models get a public row only once a vote names them.

## 4. Rollback

A binary rollback deletes nothing. This deploy does not rewrite rows. Before any rules-2 message is stored, rolling back runs the old program on the same rules-1 rows. After a rules-2 message has been merged, that row's `rules` is 2 and the previous outcome is not kept beside it; the old program counts only rules 1, so the case leaves the table until this program is restored. The row remains. That is why this hub is deployed before the release that sends rules 2.

## Other checks

No regression against 0.3.0 in acceptance, storage, or the count of a rules-1 row. The claim that rules 2 counts the same way and can name every rules-1 token matches the diff: tokens and models are only added. No new wait, lock, or second run. A row `CaseRecord::from_row` refuses is still unreadable, not counted. `arena-names.json` is marked `-text`, so a Windows checkout does not rewrite the bytes the SHA-256 is taken from. Its opening, middle, and closing lines match `040-rules2/docs/arena-names.json`.

Not read to the end: tests were not run and the names-file SHA was not recomputed; `count.json` was sampled, not compared vector by vector; a rules-2 resend with a different player list was traced in `merge`, not executed.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

A stored rules-1 case stays one counted row, and the same case id sent again under rules 2 does not add a second count.

### Blockers

_(none)_

### Unproven scenarios

- The pinned SHA-256 of crates/arena_hub/vectors/arena-names.json was not recomputed, and the file was compared to 040-rules2/docs/arena-names.json on three ranges rather than byte for byte.
- count.json was sampled (envelope rules flipped, ratings unchanged on those vectors), not compared on every vector.
- A rules-2 resend whose outcome differs from the stored rules-1 outcome was traced in c3-votes merge at rev b66f535, not executed against the hub.

### First-run checklist (observable)

_(none)_
