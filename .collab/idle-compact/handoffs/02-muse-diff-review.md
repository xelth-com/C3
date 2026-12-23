# Handoff 02 - Meta Muse (muse): diff-review

Date: 2026-12-23 11:38 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.4-R11531.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.4-R11531.1).
Preflight: ok: signed in (usable reply 32 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 39 for -Provider meta (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 27d90552-1c83-4877-a1b8-e1a33cae2e99.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-308ce78edd544816b514da42c41c039d.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2a274-6916-7102-8575-1fccddf04d84` (source: events).
Brief: `.collab/idle-compact/handoffs/01-claude-diff-review.md` (sha256 663b05b0708d). Reviewed: c4aae21, base c4aae211a00d40b5f79bdf81b8803b707570af08, tree sha256 9af09733641f, 0 changed files.
Bridge outcome: usable reply. Wall time: 470.4 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\idle-compact\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them; the collab directory changed during the run (2 files: .collab/idle-compact/handoffs/03-mimo-diff-review-second.events.jsonl, .collab/idle-compact/handoffs/03-mimo-diff-review-second.md) - muse ran write-disabled, the change is not the reviewer's.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No input was found that corrupts, misplaces, or misdirects the write; the gaps are a narrow read-only race and two notes. Findings: 0 blocker, 0 major, 1 minor, 2 note (F02-1..F02-3, tracked in `findings.json`). Structured reply: `handoffs/02-muse-diff-review.reply.json`.
Raw event stream: `handoffs/02-muse-diff-review.events.jsonl`.
Verbatim reply follows.

---

# Diff review: idle-compact (main..HEAD)

ACCEPT — no blocker; one minor race and two notes below.

**1. Existing key (I3).** Safe. `plan` checks presence with serde-decoded keys before the scanner runs, so any JSON type, an escaped spelling of the key or of `env`, and duplicate keys inside one `env` all return `Present` and nothing is written. Duplicate top-level `env` keys fall into the net: the scanner edits the first, serde reads the last, the comparison fails, and the write is refused (covered by `what_c3_does_not_edit`).

**2. Insertion (I5).** I could not construct a text the net lets through wrongly. `insert` is a pure splice after one `{`, and `plan` requires the re-parsed text to equal old-plus-exactly-this-key, which a misplaced splice cannot satisfy. The net guards the file-exists path; the no-file path builds a constant template with a digits-only value (finding #2 notes it skips the net and interpolates raw).

**3. Where it writes (I1, I4).** Non-absolute `CLAUDE_CONFIG_DIR` (drive-relative `C:foo` included) is refused; a missing dir means no write and no folder creation (`open_anchor` never creates); links and read-only files are refused; `commit` re-verifies bytes plus link-ness right before the rename. One gap: read-only is checked only in `compute`, not re-checked at commit (finding #1).

**4. Who writes (I8).** `doctor --fix` is gated by `child_or_reviewer_worktree`, which covers child and reviewer worktree despite the "child" comment. The hook checks the same guard early and again inside `collect_lines_with_pointer`, after the event workspace is entered — including the qwen/mcode paths via `hook_stdin_object`. `child_guard.rs` proves a throwaway-worktree event leaves settings untouched.

**5. Whole or not at all (I6).** Exclusive temp create, checks before create and before rename plus a pre-publish re-read, rename-by-handle, read-back verification, temp removal on failure with cleanup failures reported. A tmp-name collision fails safe via `create_new`.

**6. Switch and report (I7, I9).** Parser edges are right: trim, `off` any case, exactly `0` (`00` is unusable per the ruling), digits-only with range check, overflow-safe. `clean` and the exit code provably exclude idle state. `hook_line` returns `Some` only on a completed write, and the module has no panicking calls outside tests, so hook errors stay silent with exit 0 (contain internals taken as-is).

**7. Tests and the real home.** Every `hook`/`doctor` spawn found sets a scratch `CLAUDE_CONFIG_DIR` (or the shim switches the write off); the `hook_codex.rs`, `notspooled_parity.rs` and `work_isolate.rs` hits are manifest text or wording, not spawns. Only `cli/hook.rs` and `cli/doctor.rs` pass the real environment, and no unit test reaches the write path with it. Hygiene note: four helpers share one temp-dir config path (finding #3).

**8. Texts.** CHANGELOG, README and `docs/hosts.md` match the code. "Never inside a child" understates the guard (reviewer worktrees excluded too), which is the safe direction.

Not read in full: `contain.rs` (only the `publish`/`stage_temp`/`open_anchor` regions), hook JSON-path helpers beyond the guard flow, and test files beyond the cited hunks and helpers.

## Requested checks

RC1: `cargo test -p c3 --lib -- idle_compact` in the repo root (needs workspace-write for `target/`); settles that the scanner/net/switch unit tests pass here. Budget: under 10 min.

RC2: on a Unix machine, `cargo test -p c3 --lib -- a_link_is_read_and_not_replaced_and_the_mode_is_kept` (needs workspace-write); settles finding-adjacent link refusal and mode preservation, which never compiled on the author's Windows box. Budget: under 10 min.

RC3: add a regression test for finding #1 — `compute()` on writable `{}` in a scratch dir, then set the file read-only, then `commit()` must return `Err` mentioning read-only (needs workspace-write); settles whether the race is real. Budget: under 30 min.

---

### Findings

- **F02-1** [minor] `crates/c3/src/setup/idle_compact.rs:484`, `crates/c3/src/setup/idle_compact.rs:503` - A settings file made read-only after compute() but before the rename is still replaced: the BeforeRename re-check verifies bytes and link-ness but not the read-only bit, so I4's read-only promise holds only at compute time. Trigger: A read-only attribute landing between compute()'s obstacle() check and publish's BeforeRename check (microsecond window), with file bytes unchanged so the basis comparison still passes. Evidence: read-code: obstacle() (link or read-only refusal) is consulted only in compute(), before the Computed edit is built.; read-code: The unchanged() closure re-checked at commit matches bytes, Missing, Link, Io/NotFile — it never inspects the read-only bit.; read-code: publish runs the caller's check again at BeforeRename, so the closure is the re-check point and read-only slips through it. Verify: Unit test: compute() on writable "{}" in a scratch dir, set the file read-only, then commit() — assert Err mentioning read-only; today it writes. Remedy: Check the read-only bit inside unchanged() (metadata through the root handle) so the BeforeCreate/BeforeRename re-checks refuse with "it is read-only".
- **F02-2** [note] `crates/c3/src/setup/idle_compact.rs:93` - plan(None, value) interpolates value into JSON text without escaping and returns Insert without running the parse-and-compare net, so any non-decimal-digits value would write invalid or unintended JSON. Trigger: A future caller passing a non-digit value to the public plan(); current callers only pass switch-derived digits, so no live path triggers it. Evidence: read-code: The no-file branch builds new_text with format!() interpolating {value} raw inside quotes.; read-code: The parse-and-compare net guards only the Some-text path via insert().; read-code: switch() constrains Write values to DEFAULT_VALUE or u64 to_string(), i.e. digits only today. Verify: Call plan(None, "1\",\"x\": 2") and parse the returned text — it splices unescaped. Remedy: Run the fresh template through the same parse-and-compare (or serialize the value with serde_json) before returning Insert.
- **F02-3** [note] `crates/c3-cli/tests/branches.rs:101`, `crates/c3-cli/tests/delegation_rule.rs`, `crates/c3-cli/tests/finish.rs`, `crates/c3-cli/tests/init_doctor.rs` - Four c3-cli test helpers point CLAUDE_CONFIG_DIR at one shared temp-dir path, so parallel test binaries share a single settings file and whichever hook/doctor --fix run lands first creates the key (and, for hook, prints the idle line once), making that output order-dependent. Trigger: Running the c3-cli suite with parallel test binaries; currently harmless because assertions filter (hook_lines) or use contains, and the suite is green. Evidence: read-code: run_c3 sets CLAUDE_CONFIG_DIR to shared temp_dir().join("c3-test-no-claude-config"); the patch shows the identical default in delegation_rule.rs, finish.rs (twice) and init_doctor.rs.; read-code: hook_lines() filters for branch-specific lines only, so the extra idle line cannot break those assertions today. Verify: Run the branches and init_doctor test binaries concurrently and check which run's hook output contains the idle-key line — exactly one first-writer prints it. Remedy: Use per-test scratch config dirs (as the hook_*.rs tests do) or set C3_IDLE_COMPACT_MIN_TOKENS=off where the idle write is irrelevant.

### Prior findings

_(none)_

## Verdict: ACCEPT

No input was found that corrupts, misplaces, or misdirects the write; the gaps are a narrow read-only race and two notes.

### Blockers

_(none)_

### Unproven scenarios

- No command was executed in this read-only session; all behavioral claims rest on code reading, with the author's test results and CI run 51309777571 taken on trust.
- contain::publish/stage_temp panic-freedom, which hook exit-0 relies on for every internal failure, was not audited beyond the regions read.

### First-run checklist (observable)

_(none)_
