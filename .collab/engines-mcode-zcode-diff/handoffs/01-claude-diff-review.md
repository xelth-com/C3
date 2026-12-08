# Handoff 01 - Claude: diff-review of the native mcode and zcode reviewer engines + live quota

Date: 2026-12-08. Base: `3675f8843330ba1193e055a72f61a38737fe027f`. Head: `ce456318eedbd104b81925611a4fd15fbea5c703` (on `main`, released in `v0.2.15`).

## Question

Commit `ce45631` shipped in v0.2.15 without its own diff-review. Is it correct and safe as released - read-only enforcement of both engines, credential handling, the quota readers, stream parsing and registration - or does something need a fix release?

## Delta since the last review

First review of this task. The commit adds two reviewer engines next to codex, claude, agy, muse, kimi, grok, vibe and http:

- `crates/c3/src/engines/mcode.rs` (new, 1024 lines): drives MiniMax Code CLI `mcode` 0.8.5; `--config` carrying the symbolic `${MINIMAX_API_KEY}` and the tool list `[read, grep, glob]`, `--no-ptc`, effort vocabulary `mcode-v1`, the reply schema in the prompt (`prompt-only`), cwd = a throwaway worktree.
- `crates/c3/src/engines/zcode.rs` (new, 1078 lines): drives Z Code's bundled `zcode.cjs` 0.18.3 through `node`; `--mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill`; an ephemeral BOM-free provider config file handed over as `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE` through `SpawnRequest::extra_env`, which is applied AFTER the child-env scrub of `ZCODE_*`; effort `zcode-v1`; hook events filtered from the stream; cwd = a throwaway worktree.
- `crates/c3/src/engines/subprocess.rs` (+11): `extra_env` on the spawn request.
- `crates/c3/src/budget/mod.rs` (+192/-14) and `budget/tests.rs`: `is_zai` also matches the native `zcode` engine; new source `minimax-remains` (`GET https://api.minimax.io/v1/token_plan/remains`, a 5-hour and a weekly window) for `mcode` and the `api.minimax.io` endpoints.
- `crates/c3/src/providers.rs` (+274): availability verdicts for both engines.
- Registration: `crates/c3-core/src/{engine,effort,lineage,roster}.rs`, `crates/c3/src/consult/orchestrate/{engine,mod,secondary,tree,render}.rs`, `consult/args.rs`, `telemetry/classes.rs`, `maintain/engine.rs`, `work/mod.rs`.
- Tests: `crates/c3-cli/tests/{mcode_engine,zcode_engine}.rs`, fakes `crates/c3-cli/tests/fixtures/fake-{mcode,zcode}.{cmd,ps1}`, stream fixtures under `crates/c3/src/engines/fixtures/`.

## CURRENT invariants claimed

- A reviewer never writes in the live checkout: every turn of either engine (primary, continuation after a timeout, read-insist, format-retry, resume) runs in a throwaway worktree that is removed on success, failure, timeout and kill; the main tree is checked as the second guard.
- A credential is named, never written: no key value in argv, in a file that outlives the run, in the events stream, the handoff, the ledger or stderr.
- A child never inherits the coordinator's session identity; `extra_env` cannot bring a host marker back.
- A quota reader talks https only, sends the key only in a header, and an error text never carries the key.
- One seat per lab: `zai` on zcode, `ZAI-claude` and `zai-codex` are one lab (zhipu); `minimax`, `minimax-claude`, `minimax-codex` are one lab.

## Changed files

43 files, about +3,900/-40 (`git show --stat ce45631`). Read the two engine files, `budget/mod.rs`, `providers.rs` and `subprocess.rs` in full; the registration files as far as the questions need. Compare with the accepted pattern `crates/c3/src/engines/kimi.rs` and `grok.rs`, and `engines/worktree.rs`.

## Open findings

From `c3 findings --task engines-mcode-zcode-diff --list`: (none open) - first review of this task.

## Evidence

- CI on `0ecd0f1` (the release commit on top of `ce45631`): fmt, clippy `-D warnings` on Linux and Windows, tests on Linux - green. Local Windows run by the author: `c3-core` 306, `c3` 1099 passed, a SELECTED set of `c3-cli` suites 45 passed (the full serial `c3-cli` run is being repeated now).
- Live today: `c3 providers` reports `zai [zcode]` as `available` with QUOTA `5h 100% until 16:13`, and the roster default "would select zai :: GLM-5.4 [zcode]". The percentages in that column are USED shares (the openai row reads `wk 98%` and is `unavailable (weekly window 98 % used ...)`).
- `minimax-claude` (the same plan key on the claude engine) shows `auth: ... 401 invalid api key` from 04:25 today while `minimax [mcode]` is `ok: signed in`.

## Questions

- **Q1.** Read-only: can either engine write into the live checkout or run a shell command on any turn kind? Name the exact flag or config that prevents it, and what remains if the CLI ignores that flag.
- **Q2.** Credentials: can a key value reach argv, a temp or config file, the events stream, a handoff, the ledger or stderr? For the zcode provider config file: what it contains, where it lives, who can read it, and whether it is removed on success, failure, timeout and kill.
- **Q3.** `extra_env` after the scrub: can it re-introduce a host session marker, or be influenced by roster content or user input?
- **Q4.** Quota: `minimax-remains` - request hygiene, used-vs-remaining, reset time zone, cache, behaviour on 401/429/5xx/malformed JSON. `is_zai` on zcode - is the zai row above (100 % used, `available`, picked as the default) a defect of this commit, and what should a full window do?
- **Q5.** Stream parsing in both engines: session id, tool-call count (the zero-tool-call guard depends on it), final answer, classification of quota/auth/capability failures, salvage on timeout; does the zcode hook-event filter ever drop a real event?
- **Q6.** Registration: is any `match` on the engine left to a wildcard arm that gives mcode or zcode the wrong behaviour?
- **Q7.** Tests: what the fakes and suites do not exercise that matters most.

Answer by number. Findings with `file:line`, a failure scenario and the smallest fix. Keep it under 900 words.
