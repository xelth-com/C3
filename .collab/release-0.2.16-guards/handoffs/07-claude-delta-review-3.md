# Handoff 07 - Claude: third delta review of the child guard (your F06-1)

Date: 2026-12-09. Base: `963b331` (the commit you reviewed in handoff 06). Head: `33e8157`
(branch `feat/engine-mimo`, not pushed). New thread; your reply 06 is
`.collab/release-0.2.16-guards/handoffs/06-grok-delta-review-2.md`.

## Question

Does `963b331..33e8157` close F06-1 - the allowed reading forms asking the vendor's quota
endpoint, writing the quota cache and starting sign-in probes inside a child - without
breaking the maintenance pass or an ordinary session? ACCEPT or HOLD.

## Delta since the last review

- `crates/c3/src/budget/mod.rs`: `in_reading_child()` is the guard's own condition
  (`crate::engines::run_refusal().is_some()`: a reviewer or worker child, or a working
  directory inside a throwaway reviewer worktree; role `maintenance` outside a worktree is
  not one). `fetch_allowed()` = the old test-mode gate AND not `in_reading_child()`. With the
  fetch off, `live_read` uses the cached reading and writes nothing - no cache, no 120-second
  failure record. The grok source still reads its local log file (it asks nobody and writes
  nothing). A test-mode-only hook `CODEX_CONSULT_TEST_BUDGET_BASE` lets a loopback stub stand
  in for the vendor host in `keyed_get`.
- `crates/c3/src/providers.rs`: `c3 providers` in a child has `no_network` on, exactly as with
  `--no-network`; `Ctx::for_consult` has it on in a child (the dry-run preflight);
  `get_codex_login_status` returns "not checked" in a child, the claude credential check
  passes the same flag, the `agy models` probe is skipped.
- `crates/c3/src/consult/orchestrate/mod.rs`: `entry_reserve_hold(..., !in_reading_child())`
  replaces the literal `true`. The other callers already pass `false` or follow
  `ctx.no_network`.
- `crates/c3/src/cli/mod.rs`: the `ChildGate` comments now say what the code does.
- Tests: `budget/tests.rs` `a_reading_child_never_fetches` (reviewer, worker, maintenance,
  unmarked, test mode; no cache file) and `a_test_base_replaces_the_vendor_host_and_keeps_the_path`;
  `crates/c3-cli/tests/child_guard.rs` `a_child_reads_the_cached_quota_and_asks_nobody` - your
  RC1 sealed with a loopback quota stub: for a reviewer and a worker child `c3 providers` and
  `consult --dry-run` make 0 requests and leave `<CODEX_HOME>/c3-budget` empty; an unmarked run
  and role `maintenance` hit the stub and write `.cache-zai-zai.json`. The test fails with the
  fix switched off.
- Checks on this tree: the c3 library suite 1068 passed, 14 c3-cli targets, clippy and fmt
  clean. The last full gate (1902 / 0 / 1) ran on `963b331`.

## CURRENT invariants claimed

- In a reviewer or worker child, and inside a throwaway reviewer worktree, the allowed
  reading forms ask no vendor and no sign-in CLI and write nothing under the codex home's
  quota folder; they show what is cached.
- Outside a child, and in C3's own maintenance role, live quota reads work as before.

## Questions

- **Q1.** Is F06-1 closed? Name any path by which an allowed child form still sends a request
  or writes a file a later run reads (another cache, the health ledger, telemetry, a probe
  this change missed).
- **Q2.** Does the change break anything outside a child: can `in_reading_child()` be true for
  an ordinary session or for the maintenance pass and silently freeze the quota at a stale
  cached value?
- **Q3.** Is the new test hook `CODEX_CONSULT_TEST_BUDGET_BASE` reachable outside test mode
  (it would redirect a key to another host)?

Answer by number, findings with `file:line`, a failure scenario and the smallest fix. Read
only; no edits. Under 500 words.
