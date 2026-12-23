# Handoff 06 - Meta Muse (muse): delta-review

Date: 2026-12-23 12:17 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.4-R11531.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.4-R11531.1).
Preflight: ok: signed in (usable reply 42 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 39 for -Provider meta (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 1adab50c-99c7-452a-85c7-8bcda9e11446.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-b08a7664975f47f1a16b596ec3a1e275.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2a29b-a977-74f2-a922-b60087406aab` (source: events).
Brief: `.collab/idle-compact/handoffs/05-claude-delta-after-verifier.md` (sha256 c39f97ea5df7). Reviewed: d49c98e, base d49c98e15e53dd57d468f189d84fcbd73d4e54ef, tree sha256 1c0d478d2ba2, 0 changed files.
Bridge outcome: usable reply. Wall time: 223.7 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\idle-compact\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No wrong write or ACL regression found; remaining items are a narrow leftover TOCTOU gap and ruling-wording overstatements. Findings: 0 blocker, 1 major, 3 minor, 1 note (F06-1..F06-5, tracked in `findings.json`). Structured reply: `handoffs/06-muse-delta-review.reply.json`.
Raw event stream: `handoffs/06-muse-delta-review.events.jsonl`.
Verbatim reply follows.

---

# Verdict: ACCEPT

No wrong write, wrong "present", or unintended access-list loss found. One narrow gap (finding #1) plus ruling sentences that overstate the code (findings #2–#4); nothing blocks acceptance.

## 1. Other callers of `contain.rs`

Unchanged. `publish_with` passes `like_leaf=false`, and `publish_exchange_strict` passes `guard=None`, so flags (`IGNORE_*`) and 8 retries are as before; temp names stay caller-supplied. On Unix the temp is 0600 only when `permissions` is `Some` (only `isolate.rs` passes one, via `mode_to_cap_perm`), and the final mode is still set after the write; `None` keeps the default create mode. The only effect is that `isolate` temps are briefly more private, never wider.

## 2. The guarded exchange

The guard check sits at the top of every `ReplaceFileW` try with no sleep between check and call; sleeps happen only after a failed try, before the next check, and the staged-verify waits precede the guard check. A `copy_access_list` failure becomes a `Write` error with the partial temp removed, so nothing is published with a wider list. The `1177` half-done branch moves the backup back (result unchecked) and keys the outcome off `entry(backup)`; guarded failures keep `<tmp>.displaced` as a blocking leftover. That logic reads right but has no test (finding #5).

## 3. The leftover rule

No ordinary permanent lockout. A concurrent live temp causes a transient "interrupted (or still running)" refusal that clears when the first writer finishes; other C3 files use different temp names, so they never match `.settings.json.c3-*`; lookalike names block until a person clears them, which is the documented intent and `doctor` names them. Fresh create over a gap is normally refused (tested), except for a narrow TOCTOU: `commit` never re-checks leftovers, so one landing between `compute` and `commit` would not stop a create (finding #1; a fix must exclude the writer's own temp or it self-blocks).

## 4. Where the access list can still be lost

Nowhere unintended. The only writer is `commit`: an existing file goes through `ReplaceFileW` with flags `0`, and create-new takes the folder's list via no-replace rename, which is intended. The staged copy is DACL-only; other-account ownership is explicitly untried and out of scope.

## 5. The Unix branches

They read correctly: 0600 at create (`& ~umask` stays owner-only), final mode set after the write, `None` keeping the default; the Unix-only test uses the expected `cap_std` APIs. I could not compile them here (shell disabled), so compilation stays unproven.

## 6. Rulings against code

I1 matches (blank counting as unset is broader than "empty" by whitespace only). I4 matches apart from finding #1. I6 overstates twice: "private from its first byte" and "Windows replace-file call" do not hold for a fresh create (folder ACL/default mode, no-replace rename). The "one writes, other skips" limit overstates Unix, where a plain rename can let the second writer clobber the first (benign when both compute the same value).

## What I did not read

The patch tail past the shown hunks (only trailing test-table lines) and files outside the diff except the callers checked above; I ran nothing (read-only session).

## Requested checks

RC1: `cargo test -p c3 idle_compact contain::` in repo root (read-only), expect all pass; budget 10 min; settles findings #2–#4 behavior claims. RC2: `cargo check --target x86_64-unknown-linux-gnu -p c3` or native `cargo check` on Linux (read-only), expect clean; budget 10 min; settles Q5 compilation. RC3: fault-injection test forcing `ERROR_UNABLE_TO_MOVE_REPLACEMENT_2` in `exchange` on Windows (workspace-write for the test only), expect file restored or leftover blocks next write; budget 2 h; settles finding #5.

---

### Findings

- **F06-1** [major] `crates/c3/src/setup/idle_compact.rs:610`, `crates/c3/src/setup/idle_compact.rs:473` - commit() never re-checks leftovers, so a leftover appearing between compute() and commit() does not stop a write; a fresh settings.json can be created over a gap whose earlier settings sit under a leftover's name, contrary to I4 and the crash limit. Trigger: A crash leaves .settings.json.c3-*.tmp.displaced with settings.json missing after another C3 already computed basis None; that C3's commit then creates a fresh file. Evidence: read-code: compute() lists leftovers and refuses Insert when any match TMP_PREFIX, including when basis is None.; read-code: commit's unchanged closure checks only obstacle() plus basis bytes; no leftover check on the commit path. Verify: Add a race-hook test that drops a leftover file after compute and before commit, then assert commit refuses (currently it would create). Remedy: Re-check leftovers in commit excluding the writer's own tmp (and its .tmp.displaced), else it self-blocks; refuse with the same text.
- **F06-2** [minor] `.collab/idle-compact/rulings.md:42`, `crates/c3/src/setup/idle_compact.rs:627` - I6 says the temp is private from its first byte (Windows: file's own access list; Unix: 0600), but a fresh create stages under the folder's access list / default mode because permissions is None. Trigger: No settings.json exists, so commit passes permissions None and like_leaf false. Evidence: read-code: permissions is None when basis is None, and the create path calls the unguarded publish.; read-code: 0600 applies only when p.permissions.is_some(); like_leaf copy applies only to the guarded path. Verify: Observe the staged temp's mode/ACL during a fresh create via the verified race hook. Remedy: Qualify I6: the privacy sentence applies when replacing an existing file; a created file intentionally takes the folder default.
- **F06-3** [minor] `.collab/idle-compact/rulings.md:45`, `crates/c3/src/setup/idle_compact.rs:592` - I6 says the Windows replace is the system's replace-file call, but the create-new path uses a no-replace rename, not ReplaceFileW. Trigger: No settings.json exists on Windows. Evidence: read-code: basis None calls publish_exchange_strict MustNotExist (no-replace rename); only basis Some calls publish_exchange_guarded. Verify: Hook test on Windows asserting a fresh create leaves no ReplaceFileW retry-try trace. Remedy: Qualify I6: ReplaceFileW applies when replacing; creation uses an atomic no-replace rename.
- **F06-4** [minor] `.collab/idle-compact/rulings.md:77`, `crates/c3/src/setup/idle_compact.rs:601` - The two-process limit says one C3 writes and the other skips, but on Unix both can pass BeforeRename and the second plain rename clobbers the first. Trigger: Two C3 processes compute the same absent key on Unix at once with different SWITCH values. Evidence: read-code: Non-Windows publish calls contain::publish, a plain rename with no compare-and-swap.; inferred: After the BeforeRename check there is no second basis comparison before rename, matching the documented Unix last-instant limit. Verify: Run two concurrent Unix fix calls with differing SWITCH values and check whether both renames land. Remedy: Qualify the limit to the Windows guarded path, or note the Unix outcome is last-writer-wins but benign when both compute the same value.
- **F06-5** [note] `crates/c3/src/contain.rs:1706` - The ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 branch ignores the MoveFileExW move-back result and has no test; correctness rests solely on the entry(backup) probe afterwards. Trigger: ReplaceFileW fails after moving the original to backup but before moving the replacement into place. Evidence: read-code: MoveFileExW return value is discarded; left is set from entry(dir, backup), and guarded failures keep that name as the leftover. Verify: Fault-injection test forcing code 1177, asserting the file is restored at target or the leftover blocks the next write. Remedy: Check/log the move-back result and add a test for both outcomes.

### Prior findings

_(none)_

## Verdict: ACCEPT

No wrong write or ACL regression found; remaining items are a narrow leftover TOCTOU gap and ruling-wording overstatements.

### Blockers

_(none)_

### Unproven scenarios

- Unix cfg compilation and the Unix-only staged-mode test (shell disabled, could not run cargo).
- Full test suite and clippy on this delta (could not run; CI run cited in brief not inspected).
- Live Windows ACL/attribute/stream/creation-time preservation and the untested 1177 move-back branch.

### First-run checklist (observable)

_(none)_
