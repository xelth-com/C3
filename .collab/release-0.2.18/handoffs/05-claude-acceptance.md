# Acceptance: 0.2.18, a base URL is read by one parser

**Purpose:** acceptance before the tag `v0.2.18`. **Range:** `8e965ab..b683ccc` (two commits).
**Reply:** under 800 words; verdict ACCEPT or HOLD; findings with file and line.

## What is being accepted

A defect of released code (0.2.17 and earlier), found as F02-1 of the qwen engine's review: C3
accepted an endpoint `base_url` by a `url::Url` parse but took the host it guards, records and
shows from a second, hand-written reading (`canonical_base_url`,
`crates/c3-core/src/config.rs`). On a URL the two read differently, the billing and plan checks
looked at one host while the reviewer CLI sent the key to another.

The fix: `config::agreed_host` returns a host only when both readings agree;
`claude::endpoint_url_host` (`crates/c3-core/src/claude.rs`) applies a strict pattern
(`ENDPOINT_URL_RE`), https only, no userinfo, query or fragment, no host ending with a dot, then
`agreed_host`; `endpoint_from_value` and `endpoint_problem` both use it. Codex provider tables and
`OPENAI_BASE_URL` become unusable when the readings disagree (`config.rs`, `lineage.rs`,
`crates/c3/src/providers.rs`). The telemetry vendor class uses the same helper.

## What two reviewers already said (same task, handoffs 02 and 04)

Mistral (the finder) and MiniMax read `bb6406f`: both ACCEPT. Their notes were closed in
`b683ccc`: `endpoint_problem` now applies the full rule; the generated-strings test checks
against the literal authority; the claude roster route is tested under `--skip-preflight`; the
refused mimo runs carry a token marker that must appear nowhere; a fixture of 2011 hosts that
Node's `new URL()` reads as another host (IPv4 number forms, IPv6 literals not in shortest form)
is refused row by row. Recorded without a change: the `codex --version` probe still runs before
a provider table is resolved (no request is made); a trailing-dot host in a provider table.

## Decide

1. Is there an input `endpoint_from_value` ACCEPTS on which a WHATWG parser (Node, Bun, the
   Rust `url` crate) connects to a host other than `host_name`? Trace it through
   `ENDPOINT_URL_RE` and `agreed_host`; a guess is not a finding.
2. Is there a path on which a `ClaudeEndpoint`, a provider table or `OPENAI_BASE_URL` reaches a
   launch, the ledger or the console with a host that did not pass `agreed_host`?
3. Did any URL that 0.2.17 accepted and real users plausibly have (README,
   `plugin/skills/setup-providers/`, `plugin/skills/consult/engines.md`) become refused, or
   change its canonical string, host or lineage identity?
4. Does the CHANGELOG section 0.2.18 claim more than the code and the tests show?

## Not in scope

`--skip-preflight` starting a Codex provider with an unusable table (the operator's override);
which variable may go to which host on the endpoint routes (open design decision, F03-9 of the
task `engine-qwen`); the qwen engine.

## Rules

Read-only. No network requests.
