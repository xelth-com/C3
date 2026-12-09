# Diff review: a base URL is read by one parser (0.2.18 candidate)

**Purpose:** diff-review, adversarial. **Range:** `8e965ab..bb6406f` (one commit on `main`).
**Reply:** under 900 words, findings with file and line, verdict ACCEPT or HOLD.

## What the change is

Finding F02-1 of the qwen engine's review (2026-12-09): C3 accepted an endpoint `base_url` by a
`url::Url` parse (WHATWG rules) but took the host it guards, records and shows from a second,
hand-written reading, `canonical_base_url` (`crates/c3-core/src/config.rs`). On a URL the two
read differently (a backslash before an `@` is the known shape), the billing and plan checks
looked at one host while the reviewer CLI - Node or Rust, both WHATWG - sent the key to another.

The fix: `config::agreed_host(url)` returns a host only when both readings agree on it.
`claude::endpoint_url_host` (`crates/c3-core/src/claude.rs`) replaces `base_url_ok`: a strict
pattern `ENDPOINT_URL_RE`, https only, no userinfo / query / fragment, no host ending with a
dot, then `agreed_host`. `provider_endpoint` and the `OPENAI_BASE_URL` route
(`config.rs`, `lineage.rs`, `crates/c3/src/providers.rs`) make a provider unusable when the
readings disagree. `telemetry/classes.rs` `vendor_by_host` uses the same helper.

## Invariants to attack

1. **One host.** For every URL C3 accepts on an endpoint route (`claude` engine
   `auth: endpoint`; `mimo` endpoint mode by roster entry or by `--base-url` / `--key-env`), the
   host C3 guards (`mimo::billing_problem`, plan detection), records (ledger, lineage) and shows
   (dry run, `c3 providers`) is the host a WHATWG URL parser connects to. Look for an accepted
   input on which Node's `new URL()` and Rust's `url` crate, or either of them and
   `canonical_base_url`, name different hosts: percent-escapes, IPv4 number forms, IPv6
   literals and zone ids, upper case, ports, default ports, dots, `xn--` labels, an underscore.
2. **Refused means nothing happens.** A refused URL is never echoed (console, ledger, error
   text) and no child process starts - not a version probe either - on the direct, dry-run,
   `--skip-preflight` and roster paths.
3. **Nothing accepted changed its identity.** For a URL accepted before and now, the canonical
   string, the host and the lineage identity are byte-identical. Look for a documented or
   plausible real endpoint that is now refused (README, `plugin/skills/setup-providers/`,
   `plugin/skills/consult/engines.md`), and for an identity string that changed.
4. **Provider tables fail closed, local endpoints work.** A `[model_providers.*]` table or an
   `OPENAI_BASE_URL` on which the readings disagree is unusable; `http://127.0.0.1:<port>/v1`
   and `http://localhost:<port>/v1` stay usable.
5. **No other place.** Find any remaining place where a host from `canonical_base_url`, or
   from another hand-written reading of a URL, decides a guard or is shown as where a key goes
   (`crates/c3/src/http_engine/mod.rs`, `crates/c3/src/budget/`, `crates/c3-core/src/mimo.rs`
   `plan_host`, `crates/c3/src/maintain/`, `crates/c3/src/index/federation.rs`).

## Also check

- The tests: do the new cases in `crates/c3-core/tests/formats.rs`, `claude.rs`,
  `crates/c3-cli/tests/{mimo_engine,claude_engine,compat_wave2b}.rs` show what their names say?
  Is the generated-strings test able to produce the dangerous shapes at all?
- `CHANGELOG.md`, section 0.2.18: is any sentence stronger than the code?

## Known, not to be reported again

`--skip-preflight` still starts a Codex provider whose table is unusable (the operator's own
override, as for every unusable table). Which variable may be sent to which host on the
endpoint routes (F03-9) is a separate, open decision. The qwen engine is not in this range.

## Rules

Read-only. No network requests. Verify every claim in the code before reporting it: an input is
a finding only when you have traced it through `ENDPOINT_URL_RE` and both readings.
