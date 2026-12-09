# Handoff 08 - Gemini (agy): acceptance-neon-resume

Date: 2026-12-09 19:06 local. Author: Gemini (agy) (model gemini-4-neon-high, effort tier in the model id), agy-cli (version unknown).
Reviewer: gemini :: gemini-4-neon-high [agy] (provider from -Provider, model from -Model; engine agy (C:\Users\Dmytro\AppData\Local\Microsoft\WinGet\Packages\Google.AntigravityCLI_Microsoft.Winget.Source_8wekyb3d8bbwe\agy.exe); provider fingerprint a612ba12e63e; harness agy-cli (version unknown)).
Preflight: ok: signed in (20 models).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 6 of 33 for -Provider gemini (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine agy, the tier is part of the model id; not confirmed by the provider). Consultation id: a52b590a-ded9-4024-a1c3-38c0cfff9d36.
Invocation: `codex-consult.ps1` (mode: resume, sandbox: read-only, purpose: acceptance). Argv: `agy -p= --input-format stream-json --output-format stream-json --model gemini-4-neon-high --json-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --print-timeout 0 --sandbox --disable-slash-commands --conversation 7002aedf-47a7-43d0-8cf5-100ca3c42414` (prompt on stdin as one NDJSON line).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-ccbe9aceb76145fdadd57cb2d48be6a6` of HEAD b683ccc9fa80f0d912a51b3a14e7c1eeefb9b6ba (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: `7002aedf-47a7-43d0-8cf5-100ca3c42414`. Result thread: `7002aedf-47a7-43d0-8cf5-100ca3c42414` (source: events).
Brief: `.collab/release-0.2.18/handoffs/07-claude-acceptance-resume.md` (sha256 68e2a3afa912). Reviewed: b683ccc, base b683ccc9fa80f0d912a51b3a14e7c1eeefb9b6ba, tree sha256 c2fbdb452199, 0 changed files.
Bridge outcome: usable reply. Wall time: 109.9 s. Tokens: in 420350 (cached 6616115), out 48072, reasoning 36855.
Engine turns: 1.
Warnings: the brief names the git range `8e965ab..b683ccc`, but the agy reviewer has no shell to run git: pass -Diff 8e965ab..b683ccc so the change reaches it as a patch file.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Range 8e965ab..b683ccc closes F02-1 across endpoints, Codex provider tables, OPENAI_BASE_URL, and telemetry, fixes all four prior findings (F04-1, F04-2, F04-3, F04-5), preserves lineage byte-identity for all still-accepted URLs, and leaves only one minor pre-walk probe ordering edge case. Findings: 0 blocker, 0 major, 1 minor, 0 note (F08-1, tracked in `findings.json`). Structured reply: `handoffs/08-agy-acceptance-neon-resume.reply.json`.
Raw event stream: `handoffs/08-agy-acceptance-neon-resume.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** Range `8e965ab..b683ccc` closes F02-1 across `claude`/`mimo` endpoints, Codex provider tables, `OPENAI_BASE_URL`, and telemetry, resolves all four prior findings (`F04-1`, `F04-2`, `F04-3`, `F04-5`), and preserves lineage byte-identity for every still-accepted URL. One minor pre-walk ordering edge case is noted below (non-blocking).

### 1. Can `endpoint_from_value` accept a URL that a WHATWG parser connects to on a different host than `host_name`?
**No.** Tracing `endpoint_from_value` -> `endpoint_url_host` (`crates/c3-core/src/claude.rs:217,246-262`) -> `config::agreed_host` (`crates/c3-core/src/config.rs:999-1007`):
- `ENDPOINT_URL_RE` anchors `^...$` (no multiline mode) to `https://` (case-insensitive), followed strictly by either an ASCII reg-name `[A-Za-z0-9_][A-Za-z0-9_.-]*` or a bracketed IPv6 literal `\[[0-9A-Fa-f:.]+\]`, an optional 1-5 digit `:port`, and an optional `/` path of RFC 3986 path characters + `%HH`. Backslashes, `@` in authority, `%` in host, whitespace, control characters, non-ASCII, queries, and fragments are rejected before parsing.
- `url::Url::parse` (`url 2.5.8`) then enforces `https`, empty userinfo, no query/fragment, and valid `u16` port, and `agreed_host` requires `url::Url::host_str().to_ascii_lowercase() == canonical_base_url(bu).1` (which for regex-matched inputs is the literal authority host lowercased), plus `!host.ends_with('.')`.
- That equality forces canonical 4-octet decimal IPv4 (rejecting octal, hex, shorthand, and leading-zero forms), canonical RFC 5952 IPv6 (rejecting uncompressed/dotted-quad/leading-zero forms), lowercase ASCII domains without trailing dots, and UTS #46 nontransitional-valid `xn--` labels. Across `url 2.5.8`, Node (`ada`), and Bun (WebKit/ICU), all such hosts resolve to the identical `host_name` (at worst, a Unicode table mismatch on an obscure `xn--` label fails to parse rather than connecting to another host).

### 2. Can an endpoint, provider table, or `OPENAI_BASE_URL` reach launch, ledger, or console without passing `agreed_host`?
**No** (excluding the out-of-scope `--skip-preflight` override on an unusable Codex table/default provider, where `id.host` and `id.base_url` still stay empty `""`).
- **`ClaudeEndpoint`:** built only via `endpoint_from_value` (`crates/c3-core/src/roster.rs:1026,1053`; `crates/c3/src/consult/orchestrate/mod.rs:2134`) and re-checked via `endpoint_problem` (`crates/c3-core/src/claude.rs:335-342`) in `lineage::resolve_engine_identity` (`crates/c3-core/src/lineage.rs:1045`), `claude::child_environment`/`probe_environment` (`crates/c3-core/src/claude.rs:545,603`, covering `ClaudeEngine::run_detailed`, `claude_auth::sign_in`, `claude_auth::local_credential`, and `c3 work`), and `MimoEngine::launch_problem` (`crates/c3/src/engines/mimo.rs:1631`).
- **Codex provider tables:** gated in `config::provider_endpoint` (`crates/c3-core/src/config.rs:1104`), used by both `lineage::resolve_reviewer_identity_auth` (`crates/c3-core/src/lineage.rs:955`) and `providers::Ctx::build_codex_row` (`crates/c3/src/providers.rs:1855`).
- **`OPENAI_BASE_URL`:** gated by `agreed_host` in both `lineage::resolve_reviewer_identity_auth` (`crates/c3-core/src/lineage.rs:913`) and `providers::Ctx::build_codex_row` (`crates/c3/src/providers.rs:1886`).
- **Telemetry:** `vendor_by_host` (`crates/c3/src/telemetry/classes.rs:333`) calls `agreed_host`.

### 3. Did any documented or plausible 0.2.17 URL become refused or change identity?
**No.** Every base URL in `README.md`, `plugin/skills/setup-providers/SKILL.md`, `plugin/skills/setup-providers/engines.md`, and `plugin/skills/consult/engines.md` (z.ai, Xiaomi MiMo, Kimi, MiniMax, OpenRouter, and local `http://` provider tables) remains accepted. Because `canonical_base_url` (`crates/c3-core/src/config.rs:960-986`) is unchanged and `agreed_host` admits a URL only when `url::Url`'s host equals `canonical_base_url`'s host byte-for-byte, `canonical`, `host`/`host_name`, `compat_string`, and `provider_fingerprint` are byte-identical for every still-accepted URL. The only plausible newly-refused inputs are non-ASCII Unicode hosts (write `xn--`, documented in `CHANGELOG.md`) and trailing-dot endpoint hosts.

### 4. Does `CHANGELOG.md` 0.2.18 claim more than code and tests show?
Mostly accurate, with one minor finding and two small test-coverage gaps (in `unproven`):
- **Finding #1 (minor):** `CHANGELOG.md:26` states bad endpoint URLs on the `mimo` `--base-url` route are refused "before any process starts". When a valid roster with an active `mimo` login entry exists and the user runs `c3 consult --engine mimo --base-url <bad> --key-env <KEY>` without `--provider` or `--skip-preflight`, `build_context` (`crates/c3/src/consult/orchestrate/mod.rs:1826-1905`) walks the roster and runs preflight (`crates/c3/src/providers.rs:741`, which can probe `mimo --version`/`mimo models`) before `--base-url` is checked at line 2134. Neither `--base-url` nor the key reaches that probe and no turn starts.
- `c3 providers` with a split `OPENAI_BASE_URL` is implemented cleanly (`crates/c3/src/providers.rs:1886-1898`) and tested at `resolve_reviewer_identity` (`crates/c3-core/tests/formats.rs:2958-2972`), but has no CLI integration test.

### Prior findings
All four (`F04-1`, `F04-2`, `F04-3`, `F04-5`) are **fixed** in `b683ccc`.

### What I did not read / run
- No commands were run (read-only consultation: `cargo fmt`, `clippy`, `test`, and the external 5.7M-string Node check were not executed here).
- Spot-checked the 2011-row fixture `endpoint_hosts_node_normalises.tsv` (lines 1-1180 and 1978-2011) rather than reading every line.
- Did not read modules outside the URL/identity/provider/engine/telemetry paths (`index`, `pack`, `mcp`, `setup`, `update`, `budget` HTTP fetchers).

## Requested checks
- **RC1** (release verification, read-only, cwd repo root, budget 3 min): run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; settle by observing 0 warnings and all new F02-1 / F04-* tests green.
- **RC2** (`OPENAI_BASE_URL` CLI coverage, read-only, cwd repo root, budget 15 s): run `c3 providers --provider openai` with `OPENAI_BASE_URL='https://evil.example\@api.openai.com/v1'`; settle by observing exit code 2, the `OPENAI_BASE_URL` unusable reason, and no `evil.example` in output.

---

### Findings

- **F08-1** [minor] `crates/c3/src/consult/orchestrate/mod.rs:2134`, `CHANGELOG.md:26` - When a reviewer roster exists with a `mimo` login entry and the caller invokes a direct `--engine mimo --base-url <bad-url> --key-env <KEY>` run without `--provider` and without `--skip-preflight`, `build_context` walks the roster and runs preflight on the roster's `mimo` login entry (which can spawn `mimo --version` / `mimo models`) before validating `--base-url` at line 2134. Neither `--base-url` nor the key reaches that probe and the run still refuses before any turn, so the only discrepancy is the CHANGELOG wording "before any process starts". Trigger: `c3 consult --task t --engine mimo --model mimo-v2.6-pro --base-url 'https://evil.example\@token-plan-ams.xiaomimimo.com/v1' --key-env MIMO_TEST_KEY --prompt hi` run while a valid roster containing an active `mimo` login entry is present and neither `--provider` nor `--skip-preflight` is passed. Evidence: read-code: `build_context` enters the `else` roster-walk branch (`route_single_default` / `walk_ctx.walk_full_ctx`) when `roster.exists`, `member.is_none()`, `o.provider.is_empty()`, and `o.thread.is_empty()`, before reaching the direct mimo `--base-url` / `--key-env` `endpoint_from_value` check at lines 2115-2140.; read-code: `walk_pass` calls `self.preflight(&id, ...)` when `!skip_preflight`, which runs engine credential probes for matching roster entries.; read-code: CHANGELOG claims bad endpoint URLs on the `mimo` engine's endpoint mode (by roster entry or by `--base-url`) are refused "without the URL being echoed and before any process starts, also under `--skip-preflight`". Verify: Add a case to `mimo_an_endpoint_url_with_two_hosts_is_refused_before_anything_starts` in `crates/c3-cli/tests/mimo_engine.rs` that runs the direct `--base-url` command with a valid `mimo` login roster in `CODEX_CONSULT_ROSTER` and asserts `e.logs().is_empty()`. Remedy: Validate non-empty `--base-url` / `--key-env` for explicit `--engine mimo` before the roster walk in `build_context` (or qualify the CHANGELOG wording to note that no turn or endpoint process starts).

### Prior findings

- F04-1 - fixed - Fixed in `b683ccc` (`crates/c3-core/src/claude.rs:1091-1160` / patch lines 552-619): `ALPHABET` now includes `\\`, `\t`, `'A'`, `'\u{FF0E}'`, checks accepted URLs against a hand-written `literal_host` independent of `canonical_base_url`/`agreed_host`, and asserts `two_host >= 100` for backslash-before-`@` shapes (`\r`/`\n` remain pinned in `the_endpoint_host_is_the_url_parser_reads`).
- F04-2 - fixed - Fixed in `b683ccc` (`crates/c3-cli/tests/claude_engine.rs:820-850` / patch lines 107-132): `an_endpoint_url_with_two_hosts_is_refused_and_no_claude_starts` now runs `&["--skip-preflight", "--reply-name", "skip"]` alongside `--dry-run` and a normal run, asserting non-zero exit, refusal text, absence of URL and token marker, and `e.starts().is_empty()`.
- F04-3 - fixed - Fixed in `b683ccc` (`crates/c3-cli/tests/mimo_engine.rs:1325-1410` / patch lines 215-291): sets `(KEY_ENV, marker)` on all four refused runs, asserts `!t.contains(marker)` on each, and walks `.collab` via `collab_has_marker()` to confirm the marker never lands on disk.
- F04-5 - fixed - Fixed in `b683ccc` (`crates/c3-core/src/claude.rs:335-342` and test `endpoint_problem_requires_the_agreed_host`): `endpoint_problem` now runs `endpoint_url_host(&ep.base_url)` and requires `host == ep.host_name` while preserving legacy messages for empty/non-https/relative URLs.

## Verdict: ACCEPT

Range 8e965ab..b683ccc closes F02-1 across endpoints, Codex provider tables, OPENAI_BASE_URL, and telemetry, fixes all four prior findings (F04-1, F04-2, F04-3, F04-5), preserves lineage byte-identity for all still-accepted URLs, and leaves only one minor pre-walk probe ordering edge case.

### Blockers

_(none)_

### Unproven scenarios

- Test suite execution (`cargo test --workspace`, `cargo clippy -D warnings`, `cargo fmt --check`) was not run in this read-only consultation.
- End-to-end CLI behavior of `c3 providers` and `c3 consult` with a split `OPENAI_BASE_URL` is covered by `resolve_reviewer_identity` unit tests (`crates/c3-core/tests/formats.rs:2958-2972`) and code inspection (`crates/c3/src/providers.rs:1886-1898`), but has no CLI integration test.
- The `mimo` roster route refusal under `--skip-preflight` is guaranteed by code order (`crates/c3/src/consult/orchestrate/mod.rs:1576` reads/validates the roster before preflight) and tested for `claude`, but `mimo_an_endpoint_url_with_two_hosts_is_refused_before_anything_starts` passes `--skip-preflight` only on the direct `--base-url` route, not the roster sub-case.
- The 5.7 million-string Node `new URL()` sweep that produced `crates/c3-core/tests/fixtures/endpoint_hosts_node_normalises.tsv` was not independently re-executed (only the fixture test consuming its 2011 rows was inspected).

### First-run checklist (observable)

- [ ] Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; observe 0 warnings and passing runs of `the_endpoint_host_is_the_url_parser_reads`, `whenever_an_endpoint_is_accepted_the_url_parser_reads_its_host`, `every_host_node_normalises_is_refused` (2011 rows), `endpoint_problem_requires_the_agreed_host`, `a_provider_base_url_the_two_readings_split_is_unusable`, `the_bound_host_and_the_request_host_come_from_one_parse`, `an_endpoint_url_with_two_hosts_is_refused_and_no_claude_starts`, `a_provider_table_with_two_hosts_is_unusable_and_never_launched`, and `mimo_an_endpoint_url_with_two_hosts_is_refused_before_anything_starts`.
- [ ] Run `c3 providers` against the live `~/.codex/config.toml` and reviewer roster; observe every existing provider table and claude/mimo endpoint entry reports the same availability, endpoint, and host as 0.2.17 with no unexpected `unusable` or `endpoint.base_url` refusal.
- [ ] Run `c3 providers --provider openai` in a subshell with `OPENAI_BASE_URL='https://evil.example\@api.openai.com/v1'`; observe exit code 2, `the built-in provider openai is not usable - OPENAI_BASE_URL is not read the same way by C3 and by a URL parser` in output, and no occurrence of `evil.example`.
- [ ] Run `c3 consult --dry-run` on an existing task for a configured endpoint entry and a configured Codex provider table; observe the printed `lineage`, `endpoint`, and `provider_fingerprint` match prior entries in `sessions.json`.
