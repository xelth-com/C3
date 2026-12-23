# Handoff 11 - Meta Muse (muse): delta-review

Date: 2026-12-23 17:42 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.4-R11531.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.4-R11531.1).
Preflight: ok: signed in (usable reply 56 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 39 for -Provider meta (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 79a70b09-3f9e-4a84-8ec4-e786bb90b173.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-228fe33c807d48368b1cf7b035baaf7f.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2a3c5-238f-7ac2-891b-e12e70366c06` (source: events).
Brief: `.collab/idle-compact/handoffs/10-claude-delta-review.md` (sha256 367f2a74a66f). Reviewed: e5cc0da, base e5cc0da47c522e4dc6a669316abdd328247c1341, tree sha256 4983e0c707f7, 0 changed files.
Bridge outcome: usable reply. Wall time: 240.9 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\idle-compact\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The delta does what the changed rulings say; the remaining gaps are exotic or transient and none breaks a promised behavior. Findings: 0 blocker, 0 major, 2 minor, 4 note (F11-1..F11-6, tracked in `findings.json`). Structured reply: `handoffs/11-muse-delta-review.reply.json`.
Raw event stream: `handoffs/11-muse-delta-review.events.jsonl`.
Verbatim reply follows.

---

# Delta review `3a3337f..HEAD` — ACCEPT

I read the brief, the closure memo, the rulings at HEAD, the full patch, and the cited code ranges. I ran nothing (read-only session).

## 1. `writable`

No byte/content change: Windows opens with write access and closes without writing or truncating; Unix uses `accessat(EACCESS)` with no open. The non-elevated test asserts bytes, names, mtime and ctime unchanged. Residuals are notes only: a transient write-share lock is refused up front as "cannot be opened for writing" (finding #2); the "no time changes" comment overclaims where last-access updates are enabled (finding #5); on Unix a permission change between the last check and the rename still replaces, since rename needs only directory write (finding #6). No state found where an ordinary writable file is permanently refused: a transient lock only skips one start.

## 2. `beside` on the create path

Kept naming matches `contain.rs` (`<leaf>.displaced-<stamp>Z`, `-<n>` on collision), own tmp and its `.displaced` twin are excluded, and kept files block only creation. Gaps are notes: directories matching the prefixes count, and matching is case-sensitive so an upper-case variant would not count on Windows (finding #3).

## 3. `missing_line`

Speaks exactly when settings are missing and an earlier file (`.displaced` leftover or kept edit) exists, including with the switch `off` (deliberate per the memo). It lists directory names only, so with `off` it reads no file contents. No lasting false speech beyond the named one-instant race. One ultra-narrow silence: a kept file landing between the last check and the rename on the create path is never named (finding #4); an unlistable folder is also silent, with `doctor` showing why.

## 4. `short_line` and the cap

Long paths fall back to name-plus-place with the full name intact; the unbounded `unproven` suffix is appended last so the cap cuts the reason, never the name; non-ASCII cuts on char boundaries. But a line break in the folder path splits the hook output into two lines (finding #1).

## 5. Question order

Nothing is asked only after the bytes were compared: `unchanged()` asks `obstacle` first, then compares bytes, in `commit`, in `stage_temp` (`BeforeCreate`, `BeforeRename`) on every path, and before each `ReplaceFileW` try on Windows. `plan` validity is covered by the byte comparison (any change refuses as changed).

## 6. Docs

Rulings, README and CHANGELOG hunks say only what the code does: Windows-only keeping, one named file per start, no creation beside earlier settings. One wording stretch: I4's "by the account" also covers transient share locks, but the message quotes the OS error, so `doctor` distinguishes them.

## Not checked

No commands run; CI run 51366685532 and the laptop runs taken from the memos; `contain.rs` guard internals beyond the cited ranges; full README/CHANGELOG outside the patch; hook scripts; real half-replace and non-NTFS behavior.

## Requested checks

- RC1: working dir repo root, read-only permission: `cargo test -p c3 idle_compact contain:: hook::` on a non-elevated Windows host; settles finding #2's test basis and the last-commit two-line test fix; budget ~10 min.
- RC2: working dir `%TEMP%` scratch, workspace-write permission: create `CLAUDE_CONFIG_DIR` with a `\n` in the folder name plus a `settings.json.displaced-x` file and run `c3 hook`; settles finding #1 (one line vs two); budget ~5 min.

---

### Findings

- **F11-1** [minor] `crates/c3/src/setup/idle_compact.rs:791`, `crates/c3/src/hook/mod.rs:938` - A line break in the config-dir path (or in a matching beside-file name on Unix) splits the must-act hook line into two printed lines, so no single line names the kept file with its reason. Trigger: CLAUDE_CONFIG_DIR containing '\n' (legal on Unix) with a kept/leftover file beside a missing settings.json, or a matching file name containing '\n'; run c3 hook. Evidence: read-code: short_line concatenates dir.join(name) with the reason without sanitizing newline characters.; read-code: capped_line strips only '\r'; Printed::lines splits each message on '\n' into separate printed lines. Verify: Create such a directory, run c3 hook, and count the printed lines for the kept file. Remedy: Sanitize '\n' (e.g. replace with a visible placeholder) in short_line before returning.
- **F11-2** [minor] `crates/c3/src/setup/idle_compact.rs:440` - A file that is transiently unshareable for writing is refused up front as 'cannot be opened for writing', skipping the I6 retry tries for that lock class and staying silent for that start. Trigger: On Windows, another program holds settings.json open with FILE_SHARE_READ only (share_mode 1) during a session start. Evidence: read-code: obstacle calls writable (plain open-for-write) before any publish attempt, so a sharing violation refuses in compute/commit without retries.; read-code: The retry-count test uses share_mode 3 (write-shared), so it never exercises the write-share-denied path that the new probe refuses. Verify: Hold settings.json with share_mode 1, run c3 hook with timing, and confirm it returns at once with no line instead of retrying. Remedy: Either retry the probe within the existing try budget before refusing, or narrow the ruling/message to name transient locks (the OS error text already distinguishes them).
- **F11-3** [note] `crates/c3/src/setup/idle_compact.rs:496` - beside() counts directories matching the prefixes and matches case-sensitively, so a directory named settings.json.displaced-* blocks creation and is named as holding settings, while an upper-case variant would not count. Trigger: A directory (not file) named 'settings.json.displaced-x' in the config dir with settings.json missing; or 'SETTINGS.JSON.DISPLACED-x' on Windows. Evidence: read-code: read_dir entries are classified by starts_with on the name only, with no file-type check and no case folding. Verify: Create such a directory entry and run c3 doctor plus c3 hook to observe the block and the line. Remedy: Filter to regular files (or document that any such name blocks); optionally case-fold on Windows.
- **F11-4** [note] `crates/c3/src/setup/idle_compact.rs:764` - A kept file appearing between the final re-check and the rename on the create path leaves a file created beside it that is never named anywhere afterwards. Trigger: A settings.json.displaced-* file lands after stage_temp's BeforeRename check but before the no-replace rename creates settings.json. Evidence: read-code: On Some(Ok) hook_lines reports only the write; on later starts settings exist so earlier() is empty and missing_line is silent.; read-code: words() reports kept files only while settings are missing, so doctor's leftover is None once the file exists. Verify: Review whether any post-create audit names kept files; attempt the race only via the existing RACE_HOOK points. Remedy: Accept as an microsecond residual, or have hook_lines also name earlier() files after a create-path write.
- **F11-5** [note] `crates/c3/src/setup/idle_compact.rs:557` - The comment promises the Windows probe causes 'no time changes', but an open-for-write handle may update last-access time where the volume enables it; tests assert only mtime/ctime. Trigger: Windows volume with last-access updates enabled; any obstacle() probe of an existing settings file. Evidence: read-code: Comment claims no time changes and no notification; probe is a real write-access open/close.; inferred: The locked-file test captures modified() and created() only, never accessed(). Verify: On a volume with last-access updates on, compare accessed() before/after an inspect run. Remedy: Soften the comment to 'no content, size, modification-time or creation-time change' or assert accessed() too.
- **F11-6** [note] `crates/c3/src/setup/idle_compact.rs:561` - On Unix the writable probe can pass and the replace can still land after the file becomes unwritable, because rename requires only directory write permission. Trigger: File passes accessat(W_OK), then its mode/ACL is changed to deny writing in the window before the rename. Evidence: read-code: Unix probe is accessat EACCESS on the file; replacement is a rename checked last in stage_temp's BeforeRename.; read-code: publish_with renames after the check with no further permission gate on the destination file. Verify: Code inspection only; live exploitation of the microsecond window is out of scope. Remedy: Accept as the standard check-then-use residual (same pre-existing window as the read-only check) or re-check writability immediately before the rename.

### Prior findings

_(none)_

## Verdict: ACCEPT

The delta does what the changed rulings say; the remaining gaps are exotic or transient and none breaks a promised behavior.

### Blockers

_(none)_

### Unproven scenarios

- Rust std OpenOptions default Windows share mode (probe-shares-everything was inferred from the passing share_mode-3 retry test, not read in std source).
- Real ReplaceFileW collision-suffix kept names (only displaced_name code read, no live collision observed).
- Probe behavior running as root on Unix (test skips for root).
- Last-access timestamp behavior on volumes with access updates enabled.

### First-run checklist (observable)

_(none)_
