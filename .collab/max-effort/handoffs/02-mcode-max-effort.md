# Handoff 02 - MiniMax (mcode): max-effort

Date: 2026-12-20 13:29 local. Author: MiniMax (mcode) (model MiniMax-M4, effort max), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from -Provider, model from -Model; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (usable reply 45 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 15 of 39 for -Provider minimax (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 9068d052-6139-4dd2-9c88-4b0c4f771b77.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort max --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-2c4398cf62324492b88501561e94dca6` of HEAD c7cb77e720e8e1f2de53cb957c5d2c0dcc637aaf (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_bf642f18e0b14879ac9c3a6279b5d3a2` (source: events).
Brief: `.collab/max-effort/handoffs/01-claude-max-effort.md` (sha256 d9ef891e5074). Reviewed: c7cb77e, base c7cb77e720e8e1f2de53cb957c5d2c0dcc637aaf, tree sha256 659a2afd7dd8, 0 changed files.
Bridge outcome: usable reply. Wall time: 684.6 s. Tokens: in 128738 (cached 4014448), out 39260, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The table and the two vendor-list readers are right for the measured cases, but the fallbacks around them now send levels a reviewer can refuse (Codex, http, mcode) and the stall watch and the MCP bound still assume the old thinking length. Findings: 0 blocker, 5 major, 3 minor, 0 note (F02-1..F02-8, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-mcode-max-effort.reply.json`.
Raw event stream: `handoffs/02-mcode-max-effort.events.jsonl`.
Verbatim reply follows.

---

**Verdict: HOLD.** The mapping table and the two vendor-list readers are right for the measured cases, but the fallbacks around them now send levels a reviewer can refuse, and two bounds that assume the old thinking length were not moved.

### 1. A level a reviewer refuses, or less than its highest
- **Codex, list does not answer** (missing, unreadable, or the model not named in `models_cache.json`): `max` falls back to the table's `xhigh` (`effort.rs:28`, `:98-107`). The default is now `max` for every purpose, so every default Codex consultation sends `xhigh` where it used to send `high`; a model whose list tops at `high` — the patch's own `gpt-small` fixture — refuses it. Finding #1.
- **http engine**: it shares the `openai` vocabulary, consults no list, and now sends `reasoning.effort = xhigh` by default (`http_engine/mod.rs:561`). Finding #2.
- **mcode**: the row is `Models::Any` and `max` was measured on MiniMax-M4 only, while `MiniMax-M3.1-Flash` is served too. Finding #3.
- Not defects: panel members, detached runs, the timeout continuation and the read-insist turns rebuild the request from `ctx.effort.sent`; codex, claude, muse and mcode resend the level on fork and resume.

### 2. A path that still sends an old default
- **Vibe resume**: `--thinking` is passed on `Mode::New` only (`c3-core/src/engine.rs:1591-1605`), so a resumed thread keeps the level it was created with. Finding #6.
- **Denial retry (claude)**: it resends the main level, now `max`, inside `min(timeout, 300)` s. Finding #7.
- The MCP tool forwards `--effort` unvalidated and its description was updated; `c3_panel` takes no effort and its members re-derive the preset. The format-repair turn still uses the table's `low`.

### 3. The longer limits against old assumptions
- **MCP bound**: `CONSULT_TIMEOUT` is 3600 s, now the default single-turn timeout. A run may take 3600 + 900 + 300 + 300 s; `run_cli` kills the child and answers `[timed out]`. `c3_status --wait` defaults to the run's budget (5100–5400 s) and is killed at 3600 s. Finding #4.
- **Stall watch**: still 900 s (`args.rs:508`, `subprocess.rs:948`) against a 3600 s budget. Finding #5.
- Detached budgets scale with the timeout (`member_guard`); they are only larger.

### 4. Sentences the code does not keep
- `docs/port/cli-surface.md:40` still lists the old purpose timeouts.
- `CHANGELOG.md:21`: "`--effort high` gives the old behaviour for one run" — false for checkpoint (was `medium`), core-contract and stuck (were `xhigh`) and for the timeouts.
- `CHANGELOG.md:17-19` omits ark (`high`), alibaba and http (`xhigh`) and Codex's fallback (`xhigh`). Finding #8.

**Not read:** the real vendor list files (only fixtures exist in the repository), the panel scheduler, the `c3 work` path.

## Requested checks
- **RC1** (repo root, read-only, 1 min): `CODEX_HOME=<empty temp dir> c3 consult --task probe --prompt "x" --purpose diff-review --engine codex --model gpt-small --dry-run` — the effort line reading `xhigh sent` settles finding #1.
- **RC2** (repo root, read-only dry run, then one live turn with a key, ≤ 10 min): `c3 consult --task probe --prompt "x" --purpose diff-review --engine http --base-url https://openrouter.ai/api/v1 --key-env OPENROUTER_API_KEY --model <model> --dry-run`, then the same without `--dry-run` — `xhigh sent` and an HTTP 400 settle finding #2.
- **RC3** (repo root, network + MiniMax M Plan quota, one turn, ≤ 10 min): `c3 consult --task probe --prompt "Reply with one word." --purpose chore --effort max --engine mcode --model MiniMax-M3.1-Flash` — a refusal of `max` settles finding #3.
- **RC4** (repo root, workspace-write, 1 min): `c3 consult --task probe --prompt "x" --purpose diff-review --detach` — a printed `budget N s` above 3600 settles finding #4.
- **RC5** (repo root, workspace-write for `target/`, 10 min): `cargo test -p c3 --lib consult::effort` — passing against hand-written fixtures only shows that no test reads a real `models_cache.json` or `model_catalog_cache.json`.

---

### Findings

- **F02-1** [major] `crates/c3/src/consult/effort.rs:28`, `crates/c3/src/consult/effort.rs:98`, `crates/c3/src/consult/prompt.rs:31` - With the default effort now `max`, a Codex run whose `models_cache.json` is missing, unreadable or does not name the model is sent the table's `xhigh` instead of the old default `high`; a Codex model whose list tops at `high` refuses `xhigh` and the whole consultation is lost. Trigger: engine codex (host builtin:openai), no `--effort`, and a model not named in `<CODEX_HOME>/models_cache.json` or a missing/unparsable file. Evidence: read-code: the openai row maps max to xhigh, and sent_level_in sends the table value whenever the list does not answer; read-code: the fixture itself contains a model gpt-small whose supported levels are low and high only; read-code: every purpose but chore now asks for max, so this fallback is the default path, not an explicit xhigh request. Verify: Run RC1: a dry run with CODEX_HOME pointing at an empty directory must print `xhigh sent` for a model whose list tops at high. Remedy: When the list does not answer, fall back to `high` (the highest level the table can be sure of) or refuse to send anything above `high` without the list; confirm the real path and shape of `models_cache.json` against a live Codex home.
- **F02-2** [major] `crates/c3/src/consult/effort.rs:28`, `crates/c3/src/consult/effort.rs:98`, `crates/c3/src/http_engine/mod.rs:561` - The http engine shares the openai vocabulary, consults no vendor list, and now sends `reasoning.effort = xhigh` on every default consultation; an OpenAI-compatible endpoint that accepts only low/medium/high refuses it, where the old default `high` was accepted. Trigger: `--engine http` (OpenRouter or a custom `--base-url`), any model, no `--effort`. Evidence: read-code: only builtin:openai and engine:vibe consult a list; engine:http always takes the table value xhigh; read-code: the request body sets reasoning.effort to the sent level with no fallback on a 400; inferred: the row is Models::Any over the OpenAI vocabulary (low/medium/high/xhigh), so no model-specific knowledge limits the level. Verify: Run RC2: the dry run prints `xhigh sent`; the live turn shows whether the endpoint rejects it. Remedy: Map `max` to `high` for `engine:http`, or keep `xhigh` only for models known to take it.
- **F02-3** [major] `crates/c3/src/consult/effort.rs:46`, `crates/c3-core/src/effort.rs:198`, `plugin/skills/consult/engines.md:101` - The mcode row is `Models::Any` and now maps `max` to `max`, but the measurement is only for MiniMax-M4; `MiniMax-M3.1-Flash` is a served model whose `--effort` list was measured as low..xhigh, so a default consultation on it may be sent a level it refuses. Trigger: engine mcode, model MiniMax-M3.1-Flash, no `--effort`. Evidence: read-code: the comment scopes the max measurement to MiniMax-M4; read-code: the caps row is Models::Any, so the vocabulary applies to every mcode model; read-code: the engine serves MiniMax-M4 and MiniMax-M3.1-Flash; read-code: the old comment measured low/medium/high/xhigh across MiniMax-M4 and MiniMax-M3.1-Flash. Verify: Run RC3: one live mcode turn on MiniMax-M3.1-Flash with `--effort max`. Remedy: Measure M3.1-Flash, or scope the row to the models measured (`Models::List`) and cap M3.1-Flash at `xhigh`.
- **F02-4** [major] `crates/c3/src/mcp/mod.rs:39`, `crates/c3/src/mcp/mod.rs:512`, `crates/c3/src/mcp/mod.rs:1359`, `crates/c3/src/consult/detached.rs:591` - `CONSULT_TIMEOUT` (3600 s) is now equal to the default single-turn timeout; a non-detached MCP `c3_consult` whose main turn uses its 3600 s and then needs a continuation (900 s), a repair (300 s) or a denial retry (300 s) is killed by `run_cli` and answered `[timed out]`, and `c3_status --wait`, whose default limit is the run's budget (5100-5400 s for one default run), is killed at the same 3600 s. Trigger: an MCP `c3_consult` call that is not detached and runs past 3600 s in total, or an MCP `c3_status` with `wait` on a detached run. Evidence: read-code: the consult and wait tools use CONSULT_TIMEOUT; run_cli kills the child at the bound and marks the result timed out; read-code: member_guard adds 180 s, min(timeout,300) per repair and denial and the continuation (min(timeout,900)) to the timeout, and detached_budget adds 120 s; read-code: without --wait-timeout-sec the wait limit is the run's own budget_sec. Verify: Run RC4: the detach line prints `budget N s`; N above 3600 confirms the arithmetic. Remedy: Raise `CONSULT_TIMEOUT` to the single-run guard (timeout + continuation + repair/denial + slack), or have the MCP tool detach and return the run id instead of blocking.
- **F02-5** [major] `crates/c3/src/consult/args.rs:508`, `crates/c3/src/engines/subprocess.rs:948`, `crates/c3/src/consult/orchestrate/mod.rs:4996` - The default stall cut stays at 900 s while the default timeout rose to 3600 s: a primary turn whose event stream does not grow for 900 s with no tool call open is killed as stalled, so the longer thinking the new timeouts were meant to allow can be cut 2700 s early. Trigger: any engine, a default purpose, and a max-effort turn that thinks more than 900 s without emitting an event. Evidence: read-code: the stall baseline is still 900 s unless --stall-sec or the roster entry overrides it; read-code: the cut fires at silent >= stall_sec; the timer is suspended only while a tool call is open, and only up to 2 x stall; read-code: every engine's primary turn is given ctx.stall_sec; inferred: the change assumes a max-effort turn needs up to 3600 s, which a 900 s silence cut contradicts. Verify: Run a default consultation on a model known to think silently for more than 900 s and look for `no output for 900 s` in the outcome. Remedy: Scale the default stall with the timeout (for example max(900, timeout/2)) or suspend the timer while a reasoning item is open.
- **F02-6** [minor] `crates/c3-core/src/engine.rs:1595`, `plugin/skills/consult/engines.md:94` - A resumed Vibe thread is sent no `--thinking` at all (a new-session-only flag), so the reviewer keeps the level the session was created with, although the request carries the catalog's top level. Trigger: `--mode resume --thread <uuid>` on the vibe engine with a thread created at a lower level. Evidence: read-code: Mode::New pushes --model and --thinking; Mode::Resume pushes only --resume; read-code: the document states the same: --model/--thinking are omitted on resume. Verify: Dry-run a vibe resume and check that the argv carries no --thinking. Remedy: Warn in the ledger that the level is inherited, or start a new session when the resumed session's level is unknown.
- **F02-7** [minor] `crates/c3/src/consult/orchestrate/secondary.rs:1512`, `crates/c3/src/consult/orchestrate/engine.rs:188` - The claude denial retry resends the main effort (now `max`) inside a fixed cap of min(timeout, 300) s that was sized for `high`; at max the retry turn is likely to be killed and the run ends without a usable reply. Trigger: engine claude, a tool auto-denied with an empty first turn, no `--effort`. Evidence: read-code: the retry's timeout is ctx.r.timeout_sec.min(300) and its request comes from make_live_request_engine; read-code: the request's effort is ctx.effort.sent, the main level; read-code: claude has denial_retry: true. Verify: Read a ledger with a denial retry on a max-effort claude run and compare its wall seconds with 300. Remedy: Scale the retry cap with the timeout (for example min(timeout, 900)) or send the retry at a lower level.
- **F02-8** [minor] `docs/port/cli-surface.md:40`, `CHANGELOG.md:21`, `CHANGELOG.md:17` - Three sentences the code does not keep: the port table still lists the old purpose timeouts; the changelog's "`--effort high` gives the old behaviour for one run" is false for checkpoint (was `medium`), core-contract and stuck (were `xhigh`) and for the timeouts; and its engine list omits ark (`high`), alibaba and http (`xhigh`) and Codex's fallback (`xhigh`). Trigger: a reader of the port table, the changelog or the skill reference acting on those sentences. Evidence: read-code: the -TimeoutSec row still says checkpoint/none 900, framing/decision 1800, diff-review/core-contract/stuck 2400; read-code: the code now returns 3600 for those purposes and 2400 for checkpoint and no purpose; read-code: the old defaults were high/medium/xhigh per purpose, and the table also maps ark to high and alibaba, http and the Codex fallback to xhigh. Verify: Compare `git show c7cb77e -- docs/port/cli-surface.md` with `crates/c3/src/consult/prompt.rs:47-55`. Remedy: Update the -TimeoutSec row to 600/2400/3600 and reword the changelog: `--effort high` gives one run the old level, not the old timeouts, and list the remaining engines.

### Prior findings

_(none)_

## Verdict: HOLD

The table and the two vendor-list readers are right for the measured cases, but the fallbacks around them now send levels a reviewer can refuse (Codex, http, mcode) and the stall watch and the MCP bound still assume the old thinking length.

### Blockers

_(none)_

### Unproven scenarios

- The real path and shape of Codex's `models_cache.json` and Vibe's `model_catalog_cache.json` (no other reader exists in the repository; the tests use hand-written fixtures).
- Whether a Codex model, an OpenAI-compatible endpoint or MiniMax-M3.1-Flash actually refuses `xhigh` or `max` (no live turn was run).
- Whether a max-effort turn can be silent for more than 900 s on any engine, which decides how often the stall cut fires.
- The panel scheduler and the `c3 work` path were not read.

### First-run checklist (observable)

_(none)_
