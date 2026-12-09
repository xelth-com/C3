# Handoff 04 - MiniMax (mcode): diff-review-2-minimax

Date: 2026-12-09 17:57 local. Author: MiniMax (mcode) (model MiniMax-M4, effort high), mcode 0.8.5.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.5).
Preflight: ok: signed in (usable reply 52 min ago).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: a9e3b712-f9a9-4fc9-99b0-51bb0ae67014.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M4 --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-535e67f5a65e4114a647076731f857b4` of HEAD bb6406f30cd62fb97619ebfd1a52c8c268681a3f (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage minimax :: MiniMax-M4 in this task's ledger; other lineage(s): mistral :: mistral-large-4 [vibe]). Result thread: `mvs_2b136ad8e0df4aec8a9cc5759c1f2acd` (source: events).
Brief: `.collab/release-0.2.18/handoffs/01-claude-diff-review.md` (sha256 28201461a7a0). Reviewed: bb6406f, base bb6406f30cd62fb97619ebfd1a52c8c268681a3f, tree sha256 8b51d5fdf741, 0 changed files.
Bridge outcome: usable reply. Wall time: 439.1 s. Tokens: in 63463 (cached 1738368), out 38676, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The endpoint and provider-table routes are fail-closed on one agreed host with no identity change for accepted URLs; what remains is a scope gap on the codex route (F02-1) and three test-coverage notes. Findings: 0 blocker, 0 major, 2 minor, 3 note (F04-1..F04-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/04-mcode-diff-review-2-minimax.reply.json`.
Raw event stream: `handoffs/04-mcode-diff-review-2-minimax.events.jsonl`.
Verbatim reply follows.

---

## 1. One host — holds
`endpoint_url_host` (`crates/c3-core/src/claude.rs:246`) gates on `ENDPOINT_URL_RE`, then the same `url::Url` parse, then `agreed_host`; `host_name` is that parse's host. Every consumer takes it: billing (`crates/c3/src/providers.rs:3905`), budget/plan (`crates/c3/src/budget/mod.rs:609`), panel lab (`crates/c3/src/panel/plan.rs:184`), model list (`crates/c3/src/maintain/models.rs:163`). `ClaudeEndpoint` has no production constructor besides `endpoint_from_value` (only test fixtures build it directly). Percent-escapes, non-canonical IPv4/IPv6, trailing dots and non-ASCII are refused because the canonical reading differs. I found no accepted shape the two readings split on.

## 2. Refused means nothing happens — endpoint routes yes, codex route no
Endpoint refusals fire at roster read (`crates/c3-core/src/roster.rs:1026`) or at `crates/c3/src/consult/orchestrate/mod.rs:2134`, both before the harness probe at line 2160, so the zero-process assertions of the claude and mimo tests match the code. On the codex table route `get_codex_version` runs at `orchestrate/mod.rs:2157`, before identity resolution (2167) and the refusal (2207): F02-1 stands.

## 3. Identity — unchanged
`canonical_base_url` is untouched and `host_name` equals its host for every accepted URL by construction. The documented endpoints (README:115, `plugin/skills/setup-providers/engines.md:35,111,244`, SKILL.md:92) are plain https and stay accepted. Newly refused: trailing-dot hosts, non-canonical IP spellings, an empty port, non-ASCII hosts — none documented.

## 4. Provider tables — fail closed, local endpoints work
`crates/c3-core/src/config.rs:1104` refuses on disagreement; `formats.rs` pins `127.0.0.1`, `localhost` and `[::1]` as usable. `crates/c3/src/maintain/smoke.rs:257` goes through the same gate. The `OPENAI_BASE_URL` guard (`lineage.rs:910`, `providers.rs:1886`) matches.

## 5. No other place
The remaining hand-written readings are not key-destination guards: `ci_check.rs:299` (git remote), `engines/mimo.rs:1136` (display of a refused sign-in entry), `budget/mod.rs:1856` (test-hook path rewrite), `models.rs:185` (legacy source name). The http engine reads once (`roster_ext.rs:161-177`).

## Tests
The generated-strings test cannot produce the defect's own shape (finding #1); the claude test does not exercise `--skip-preflight` (finding #2); the mimo test does not assert that a token value is absent (finding #3). The explicit accepted/refused tables do show what their names say.

## CHANGELOG 0.2.18
Only the clause 'before any process starts, also under `--skip-preflight`' outruns the claude test; the mimo test proves it. The rest matches the code I read.

## Requested checks
- **RC1** (workspace-write, ~15 min, repo root): `cargo test -p c3-core --test formats a_provider_base_url_the_two_readings_split_is_unusable && cargo test -p c3-core --lib claude && cargo test -p c3-cli --test mimo_engine two_hosts && cargo test -p c3-cli --test claude_engine two_hosts && cargo test -p c3-cli --test compat_wave2b two_hosts`. Settles whether the new cases pass and whether `split >= 10` is met (finding #1).
- **RC2** (workspace-write, ~10 min, repo root): built binary, scratch `CODEX_HOME` with `[model_providers.P] base_url = 'https://user:pw@api.z.ai/x'`, then `c3 providers --provider P` and one consult; read the ENDPOINT column and the ledger's `reviewer.provider_config.base_url`. Settles F02-2, which my reading contradicts.
- **RC3** (read-only, ~10 min, repo root): run the compat_wave2b test with the dump directory kept and list the `version-*` files; check whether one holds `RT_ZAI_KEY`. Settles F02-1's key-in-probe question.

---

### Findings

- **F04-1** [minor] `crates/c3-core/src/claude.rs:1109` - The property test `whenever_an_endpoint_is_accepted_the_url_parser_reads_its_host` cannot generate the shape the change exists for: its alphabet has no backslash, tab, CR, LF, non-ASCII or upper-case character, so no generated string is a backslash before an `@`, a dropped control character or an IDNA case; the `split >= 10` floor can only be met by decimal-IPv4 and `%`-in-authority shapes, and the accepted branch's `parsed.host_str() == host_name` cannot fail because `host_name` is that parse's host. Trigger: A future regression that only shows on backslash, tab/newline or non-ASCII input (the headline defect) would leave this test green. Evidence: read-code: `const ALPHABET: &[u8] = b"a.@\/:%?#0123456789"`; every string is `https://` plus a tail over that alphabet; the Ok branch asserts the url host equals `ep.host_name`, which `endpoint_url_host` derives from `agreed_host`'s url parse.; read-code: `host_name` is `agreed_host(bu)`'s host, i.e. the host of the same `url::Url` parse the test re-runs. Verify: Add `\`, `\t`, `\n` and one non-ASCII character to the alphabet (or a second alphabet) and assert that at least one generated string contains a backslash before an `@`; run `cargo test -p c3-core --lib whenever_an_endpoint_is_accepted`. Remedy: Widen the alphabet to include a backslash, tab, CR, LF, an upper-case letter and one non-ASCII character, and assert that the run produced at least one backslash-before-`@` string and at least one control-character string.
- **F04-2** [minor] `crates/c3-cli/tests/claude_engine.rs:820`, `CHANGELOG.md:26` - The CHANGELOG sentence 'without the URL being echoed and before any process starts, also under `--skip-preflight`' is proven only for the mimo endpoint route; the new claude test runs `--dry-run` and a real run, never `--skip-preflight`, so for the claude engine's `auth: endpoint` route the claim rests on the code, not on a test. Trigger: A future change that moved the claude endpoint check behind the preflight gate would not be caught by this test. Evidence: read-code: `for extra in [&["--dry-run"][..], &["--reply-name", "two"][..]]` — no `--skip-preflight` in the list.; read-code: the mimo test's list is `[&[], &["--dry-run"], &["--skip-preflight"]]`, so only mimo covers the flag.; read-code: the endpoint is validated while the roster is read, which is why `--skip-preflight` cannot bypass it today. Verify: Add `--skip-preflight` to the claude test's `extra` list and run `cargo test -p c3-cli --test claude_engine two_hosts`. Remedy: Add the flag to the claude test, or narrow the CHANGELOG sentence to the mimo route.
- **F04-3** [note] `crates/c3-cli/tests/mimo_engine.rs:1331` - The mimo refusal test asserts only that the URL is not echoed; unlike the claude test it does not assert that a token value is absent from the output, and no token value is placed in the environment for the refused runs, so the test cannot show that a refused endpoint never prints a key. Trigger: A change that echoed the key variable's value in a refusal message on the mimo route would leave this test green. Evidence: read-code: the run passes only `FAKE_MIMO_TOOLCALL`; the assertions are on the message text and on `evil.example`.; read-code: the claude test sets `F021_FAKE_ZAI_TOKEN` and asserts `!t.contains("fake-token-f021")`. Verify: Set the key variable to a marker value in the mimo test and assert the marker is absent from the output of all four refused runs. Remedy: Mirror the claude test: pass a fake token in the environment and assert it never appears.
- **F04-4** [note] `crates/c3-core/tests/formats.rs:97`, `crates/c3/src/providers.rs:1908` - The endpoint route refuses a trailing-dot host because the exact host comparisons would miss it, but the provider-table route still accepts `https://plan.example./v1` and then compares that host exactly (`caps(&host)`), so the row silently loses its vendor capability row and reads 'unknown (needs -NativeEffort)'. Trigger: `[model_providers.P] base_url = 'https://plan.example./v1'` (or any documented vendor host with a trailing dot), then `c3 providers`. Evidence: read-code: `("https://plan.example./v1", "plan.example.")` is in the accepted list with host `plan.example.`.; read-code: `match caps(&host)` on the exact host string; `None` yields the unknown vocabulary.; read-code: the endpoint route filters `!host.ends_with('.')` for exactly this reason. Verify: Run `c3 providers` with such a table and read the row's vocabulary column. Remedy: Either refuse a trailing-dot host on the provider-table route too, or normalise the host before `caps()` and the vendor lookup (fail-closed is acceptable; say so in the CHANGELOG).
- **F04-5** [note] `crates/c3-core/src/claude.rs:326` - `endpoint_problem` re-validates the endpoint with a second, weaker rule (https plus a non-empty host, no `agreed_host`, no trailing-dot check). It is harmless today because every `ClaudeEndpoint` is built by `endpoint_from_value`, but it is a gate that would admit a split URL if a future construction path bypassed that function. Trigger: Any new code that builds a `ClaudeEndpoint` (or mutates `base_url`) and relies on `endpoint_problem` as its only gate. Evidence: read-code: `endpoint_problem` parses `ep.base_url` and checks only scheme and non-empty host.; read-code: the only production constructions are in `claude.rs:307` and callers of `endpoint_from_value` (roster.rs:1026/1053, lineage.rs:1410, orchestrate/mod.rs:2134, engines/mimo.rs:3593 test, claude_auth.rs:885 test); the other literals are test fixtures. Verify: Add a unit test that builds a `ClaudeEndpoint` with a split URL and calls `endpoint_problem`, or drop the redundant parse. Remedy: Make `endpoint_problem` call `endpoint_url_host(&ep.base_url)` and compare with `ep.host_name`, or document that it is a cheap re-check behind the only constructor.

### Prior findings

- F02-1 - still-open - Confirmed and located precisely: `crates/c3/src/consult/orchestrate/mod.rs:2157` calls `get_codex_version(&launcher)` (the `codex --version` child, `orchestrate/mod.rs:4018-4042`, environment inherited, only host markers scrubbed) before `resolve_reviewer_identity_auth` (2167) and before the refusal of an explicit provider whose table is unusable (2207). The compat test still filters `version-*` dumps (`crates/c3-cli/tests/compat_wave2b.rs:1346`), so it does not prove 'no child process starts' on the codex route. The probe makes no request; RC3 settles whether the table's key variable is in its environment.
- F02-2 - not-checked - I read the display path and could not reproduce the premise: `canonical_base_url` (`crates/c3-core/src/config.rs:960-986`) rebuilds the URL from the authority AFTER its last `@`, so the userinfo is dropped from the canonical string; both echo sites use that canonical (`config.rs:1117` for the ledger's provider_config, `crates/c3/src/providers.rs:1867` for the ENDPOINT column). `https://user:pw@api.z.ai/x` is displayed as `https://api.z.ai/x`. The diff neither introduces nor fixes anything here. RC2 is the finding's own verification; if it shows no credential, close it as invalid rather than fixed.

## Verdict: ACCEPT

The endpoint and provider-table routes are fail-closed on one agreed host with no identity change for accepted URLs; what remains is a scope gap on the codex route (F02-1) and three test-coverage notes.

### Blockers

_(none)_

### Unproven scenarios

- I ran no command: the new tests in formats.rs, claude.rs, mimo_engine.rs, claude_engine.rs and compat_wave2b.rs were read, not executed (RC1).
- url-crate behaviours the tests assert but I did not execute: `host_str()` bracketing for IPv6, IDNA handling of non-ASCII hosts, and that `$` refuses a trailing newline.
- Whether `c3 providers --provider SPLIT` itself starts the version probe; I traced only the consult path (orchestrate/mod.rs:2157).
- That the Codex CLI and the reviewer CLIs parse a base URL exactly as the Rust `url` crate does; the diff assumes it and no test can show it.
- The ledger content of a refused consult (only console output is asserted by the tests).

### First-run checklist (observable)

_(none)_
