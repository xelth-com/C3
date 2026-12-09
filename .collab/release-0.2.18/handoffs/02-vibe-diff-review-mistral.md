# Handoff 02 - Mistral Vibe (vibe): diff-review-mistral

Date: 2026-12-09 17:28 local. Author: Mistral Vibe (vibe) (model mistral-large-4, effort high), vibe 3.2.1.
Reviewer: mistral :: mistral-large-4 [vibe] (provider from roster, model from roster; engine vibe (C:\users\dmytro\.local\bin\vibe.exe); provider fingerprint db3eb348e7b4; harness vibe 3.2.1).
Preflight: ok: signed in (~/.vibe/auth_mechanism.json) - Mistral Vibe plan.
Effort: high sent (requested high, mapping vibe-v1, by caps-v1: engine:vibe, any model; not confirmed by the provider). Consultation id: f1f290df-71b8-4972-a253-dc3d5ae5a2b9.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `vibe --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-da9e78b7b0f74814a054d12de8b13d29.txt --output streaming --approval-policy ask --enabled-tools read_file --model mistral-large-4 --thinking high` (prompt from a file: --prompt-file).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-1da888941b5b4a5882b88c90ef6b305e` of HEAD bb6406f30cd62fb97619ebfd1a52c8c268681a3f (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `6e8ea526-15d4-4ddf-4400-8d4a3070215a` (source: events).
Brief: `.collab/release-0.2.18/handoffs/01-claude-diff-review.md` (sha256 28201461a7a0). Reviewed: bb6406f, base bb6406f30cd62fb97619ebfd1a52c8c268681a3f, tree sha256 8b51d5fdf741, 0 changed files.
Bridge outcome: usable reply. Wall time: 461.9 s. Tokens: in 3293138 (cached 3120128), out 28304, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The endpoint and provider-table routes now take the guarded, recorded and shown host only from the WHATWG parse and fail closed whenever the two readings disagree, with tests pinning refusal-before-any-process and no-echo on every endpoint route; the only observations left are pre-existing notes, not regressions of this diff. Findings: 0 blocker, 0 major, 0 minor, 2 note (F02-1..F02-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-vibe-diff-review-mistral.reply.json`.
Raw event stream: `handoffs/02-vibe-diff-review-mistral.events.jsonl`.
Verbatim reply follows.

---

Verdict: ACCEPT. I reviewed the patch (8e965ab..bb6406f) and then the working-tree code it names: crates/c3-core/src/config.rs (agreed_host, canonical_base_url, provider_endpoint), claude.rs (ENDPOINT_URL_RE, endpoint_url_host, endpoint_from_value), lineage.rs (resolve_reviewer_identity_auth), crates/c3/src/providers.rs (the patched OPENAI_BASE_URL block and the row builder), engines/mimo.rs (launch_problem), budget/mod.rs (plan predicates), http_engine/mod.rs, telemetry/classes.rs (vendor_by_host), index/federation.rs, c3-core roster_ext.rs (parse_base_url/check_key_host), and the plugin docs' endpoint URLs.

1. One host. endpoint_url_host (claude.rs:244) accepts only an ENDPOINT_URL_RE shape (claude.rs:218), then a url::Url parse, then config::agreed_host (config.rs:993); ClaudeEndpoint.host_name is the url::Url host - the host a WHATWG CLI connects to. I traced the attack shapes: backslash before an @ (the F02-1 shape), doubled backslash, tab/CR/LF, blanks, userinfo or a second @, %-escapes in the authority, a full-width dot, a Unicode host, an empty host, an empty port, a port over 65535, non-canonical IPv4 (0x7f.1, 2130706433) and non-canonical IPv6 ([0:0:...:1]; zone ids are rejected by the regex), a trailing-dot host - each is refused by the regex, the parse, or the equality. Every consumer reads that one host: the mimo billing guard calls billing_problem(&ep.host_name, ...) (engines/mimo.rs:1650), plan detection is is_zai/is_kimi/is_minimax on ep.host_name (budget/mod.rs:655), telemetry vendor_by_host uses agreed_host (classes.rs:331), and the codex routes (provider_endpoint config.rs:1104, lineage.rs:910, providers.rs:1886) fail closed on disagreement. No accepted input splits the parsers: acceptance requires the equality.

2. Refused means nothing happens. ENDPOINT_URL_WHY and BASE_URL_SPLIT_WHY never embed the value; the new tests assert the output lacks the crafted host and the token and that no claude/mimo process starts on providers, dry-run, run, direct, roster and --skip-preflight paths. One note: on the codex provider-table route the launcher's --version probe still runs for an unusable table (finding #1).

3. Nothing accepted changed identity. canonical is still the output of the untouched canonical_base_url; on every accepted URL the recorded host equals it byte for byte (that is the acceptance condition), and the lineage compat string uses ep.canonical. The documented endpoints (api.z.ai/api/anthropic, token-plan-ams.xiaomimimo.com/anthropic, api.kimi.ai/coding/, openrouter.ai/api/v1) are all in the accepted test list; the newly refused shapes (trailing dot, non-ASCII host, backslash) are named in the CHANGELOG known limits.

4. Provider tables fail closed, local endpoints work. formats.rs pins split base_url and split OPENAI_BASE_URL as unusable with a reason that omits the value, and http://127.0.0.1:11434/v1, http://localhost:1234/v1 and http://[::1]:8080/v1 as usable with byte-identical compat/host; a table without base_url is unchanged.

5. No other place. The http engine's parse_base_url is a single url::Url reading, the key is bound to that host by check_key_host, and the new test pins request host == bound host. Budget quota reads go to fixed vendor URLs keyed by ep.host_name. maintain's endpoint model source keys off the already-validated endpoint. index/federation.rs host_of is display-only for ws:// peers. No guard still reads canonical_base_url's host unvouched. Finding #2 notes a pre-existing echo: userinfo in an accepted table URL is shown with only the query stripped.

Tests. The new cases assert what their names say (refusal text, no echo, no process, neighbours still usable). The generated-strings property test's small alphabet over the split-relevant punctuation does produce the dangerous shapes - it asserts split >= 10 - but cannot generate whitespace, non-ASCII or bracketed IPv6; those live in the table test. The accepted-implies-one-host property holds by construction, so the property test is regression value rather than new proof.

CHANGELOG 0.2.18. Every sentence maps to code I read (the plain-syntax refusal list, fail-closed tables, telemetry agreement, byte-identical identity); nothing is stronger than the code. "Also under --skip-preflight" is tested on the mimo direct route; the claude roster + --skip-preflight combination is untested (see unproven).

## Requested checks
- RC1: from the repository root run `cargo test --workspace 2>&1 | tail -n 30` (workspace-write for target/, otherwise read-only; budget one full build). Settles that all new tests (formats.rs, claude.rs unit tests, mimo_engine, claude_engine, compat_wave2b) pass.
- RC2: from the repository root run `grep -rn canonical_base_url crates --include='*.rs'` (read-only) and confirm every non-test caller is either behind an agreed_host guard or uses only the canonical string. Settles invariant 5 and the scope of finding #2.
- RC3: with node available, run `new URL(u).hostname` over the accepted list of the claude.rs unit test and compare to the expected hosts (read-only, no network). Settles the one equivalence the Rust-only tests assume: Node's WHATWG host equals ep.host_name on every accepted URL.

Not read: the full 8.7k-line consult/orchestrate/mod.rs, all of providers.rs beyond the patched region and row builder, engines/mimo.rs beyond the endpoint/login-guard path, quota.rs and ledger.rs internals, and the PowerShell plugin sources.

---

### Findings

- **F02-1** [note] `crates/c3-cli/tests/compat_wave2b.rs:1345`, `crates/c3/src/providers.rs:1957` - On the codex provider-table route, a table whose base_url the two readings split is reported unusable, but the launcher's --version probe child process still starts for it on the providers/consult paths - the new compat_wave2b test filters version-* dump files and calls the probe "the only codex process". Invariant 2's "not a version probe either" is fully enforced only on the claude/mimo endpoint routes, where the tests assert zero processes. The probe makes no request, so this is a wording/scope note, not a key leak by itself. Trigger: config.toml [model_providers.SPLIT] with base_url 'https://evil.example<backslash>@api.z.ai/api/v1', then `c3 providers --provider SPLIT` or a consult of that provider. Evidence: read-code: The new test asserts no non-version dump files exist, i.e. a version- probe ran; the comment names it "the launcher's --version probe ... the only codex process".; read-code: The !table_ok branch only sets the verdict text ("unavailable (table unusable: ...)"); nothing in the row builder suppresses the launcher probe that the preflight runs. Verify: Run the compat_wave2b test with the dump dir kept and inspect the version-* env dump: list its files and check whether it contains the table's key variable (RT_ZAI_KEY) value. Remedy: Skip the launcher version probe when the table is unusable (table_ok false), or strip the table's env_key from the probe's child environment; alternatively state explicitly in the invariant that a keyless --version probe is permitted on the codex route.
- **F02-2** [note] `crates/c3/src/providers.rs:1871`, `crates/c3-core/src/config.rs:1040`, `crates/c3-core/tests/formats.rs:54` - An ACCEPTED provider-table or OPENAI_BASE_URL value may carry userinfo ('https://user:pw@api.z.ai/x' is in the new accepted test list, because agreed_host compares hosts only), and `c3 providers` then displays the canonical base URL with only the query stripped (strip_query / audit_base_url), so a credential pasted into the userinfo of an accepted URL is echoed on the console and in the ledger's provider_config. Pre-existing behavior (0.2.17 displayed the same canonical string); invariant 2 covers refused URLs only, and this diff neither introduces nor fixes it. Trigger: [model_providers.P] with base_url = 'https://user:pw@api.z.ai/x' (readings agree, table usable), then `c3 providers` or a consult that writes the ledger. Evidence: read-code: The accepted list includes "https://user:pw@api.z.ai/x" with host api.z.ai.; read-code: endpoint display = strip_query(&ep.base_url); ep.base_url is the canonical URL whose authority still contains the userinfo.; read-code: Only the query string is replaced with '?...'; userinfo is kept in the provider_config echo. Verify: Run the built binary with a scratch CODEX_HOME containing such a table and observe the ENDPOINT column of `c3 providers` and the ledger's reviewer.provider_config.base_url. Remedy: Strip the userinfo (everything up to the last @ in the authority) in audit_base_url and in the providers ENDPOINT display, keeping scheme+host+port+path.

### Prior findings

_(none)_

## Verdict: ACCEPT

The endpoint and provider-table routes now take the guarded, recorded and shown host only from the WHATWG parse and fail closed whenever the two readings disagree, with tests pinning refusal-before-any-process and no-echo on every endpoint route; the only observations left are pre-existing notes, not regressions of this diff.

### Blockers

_(none)_

### Unproven scenarios

- Node's new URL() reads the same host as Rust's url crate on every accepted endpoint URL - asserted in comments and pinned for the http engine against url::Url only; no test executes Node's parser.
- The codex --version probe started for an unusable table does not carry the table's key value in its child environment - the compat_wave2b dump is asserted free of non-version processes but not of the key (see finding #1).
- A claude roster entry with a split base_url is refused under --skip-preflight as well - tested for the mimo direct route and for the claude roster route without the flag, not for the combination.

### First-run checklist (observable)

_(none)_
