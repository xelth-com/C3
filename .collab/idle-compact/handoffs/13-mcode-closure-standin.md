# Handoff 13 - MiniMax (mcode): closure-standin

Date: 2026-12-23 19:15 local. Author: MiniMax (mcode) (model MiniMax-M4, effort max), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M4 [mcode] (provider from -Provider, model from -Model; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (usable reply 17 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 15 of 39 for -Provider minimax (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 77e95a2d-eba3-4e45-9df5-8b60d63bb12a.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `mcode exec --model minimax/MiniMax-M4 --effort max --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-80d76bbfa40044ab96850dc061c6a4cc` of HEAD 25a08746baaf7f18ad2db5816cea1c3f0aec879b (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage minimax :: MiniMax-M4 in this task's ledger; other lineage(s): meta :: muse-spark-1.3-contributor [muse], zai :: GLM-5.4 [zcode]). Result thread: `mvs_2b6e69a6bff24c3baab305fc05b47c13` (source: events).
Brief: `.collab/idle-compact/handoffs/12-claude-closure-standin.md` (sha256 35c873634c3a). Reviewed: 25a0874, base 25a08746baaf7f18ad2db5816cea1c3f0aec879b, tree sha256 330ce7cb1e44, 0 changed files.
Bridge outcome: usable reply. Wall time: 408.5 s. Tokens: in 54489 (cached 725888), out 41066, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The delta does what the changed rulings say, no new way to a write or a new silence in the named state was found, and the residual issues are one minor documentation/behaviour mismatch and five notes. Findings: 0 blocker, 0 major, 1 minor, 5 note (F13-1..F13-6, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/13-mcode-closure-standin.reply.json`.
Raw event stream: `handoffs/13-mcode-closure-standin.events.jsonl`.
Verbatim reply follows.

---

## Verdict: ACCEPT

No blocker and no major defect. The four code changes match the changed sentences of I4, I6 and I9; none opens a new way to a write, and the one new silence I found lies outside the state I9 names.

**Read:** brief 12, `09-claude-closure.md`, `rulings.md` (I4, I6, I7, I8, I9, limits), the whole patch (809 lines), `setup/idle_compact.rs` 416-900, `contain.rs` (`stage_temp`, `publish_exchange_*`, `Kept`, `displaced_name`, `settle_displaced`), `hook/mod.rs` (`MAX_LINE_CHARS`, `capped_line`, `Printed`), `cli/doctor.rs` 173-186, 426-430, 559-560. **Not read:** the rest of `contain.rs` and `hook/mod.rs`, `README.md` outside its hunk. No command was run (read-only, no shell).

1. **`writable`** - asked last in `obstacle` (idle_compact.rs:451-456), only when the file exists and nothing else stops the write, so it can never create a file. Windows: open for writing with Rust's default sharing (read/write/delete), no truncate, handle dropped at once; Unix: `faccessat(W_OK, AT_EACCESS)`, no open. It fails for an ordinary writable file only while another program holds it without write sharing (I4 says so; finding #2). Where it passes and the replace still fails (an access list that denies DELETE, an immutable file), the write ends in an error and the reason is said. The surprise is that a plain `c3 doctor` asks it too (finding #1).

2. **`beside` on the create path** - `KEPT_PREFIX` equals what `displaced_name` writes (`settings.json.displaced-<stamp>`, also with `-2`, `-3`), and the `.tmp.displaced` leftover is counted, so no name that may hold the earlier settings is missed. A kept name blocking creation is exactly I4. One gap: a plain `.tmp` leftover beside a missing settings file blocks creation but is not named at session start (finding #4).

3. **`missing_line`** - speaks only when `earlier()` is non-empty (missing plus a `.displaced` leftover or a kept edit) and names one file, `.displaced` first. It is silent for a present key, a link, a read-only or held file, unparsable text, an absent folder and an unlistable folder. With the switch off it reads entry names and one metadata call, no file content beyond what `compute` already read.

4. **`short_line` and the cap** - it counts characters as `capped_line` does (400, cut at a character boundary) and reserves four for `c3: `; control characters are replaced before measuring, so a line break in a folder name cannot split the line. Above the cap it falls back to the name plus its place, and `kept_line` puts the reason last, so a cut removes only the reason. Residual: a very long entry name (finding #5).

5. **Order of questions** - `compute`: read, `beside`, plan, switch, then `obstacle` (link, read-only, `beside`, probe). `commit`: `unchanged()` asks the same four questions with its own temporary file excluded, then re-reads and compares bytes - before staging, after staging, and directly before every `ReplaceFileW`. Nothing is asked only after the comparison; parsing is the only question not repeated, and the byte comparison replaces it.

6. **`shown`** - every path and folder name this module prints goes through it (`Written::line`, `Report::line`, `words`, `short_line`, the name in `kept_line`); no printed text is used to open or write anything. Two strings are not covered (finding #3).

7. **The words** - README and CHANGELOG say what the code does: the kept edit is Windows only, the missing-file line, no creation beside such a file. I4's clause about another program holding the file is Windows only in the code (finding #6).

**Findings:** #1 minor; #2 to #6 notes.

## Requested checks

- **RC1** (workspace-write, 15 min): in `crates/c3`, run `cargo test -p c3 --lib setup::idle_compact` on Windows with a scratch `CLAUDE_CONFIG_DIR`, then record modified/created times and `icacls` of a *writable* settings.json without the key, run `c3 doctor`, and compare. Settles finding #1 and the times claim of `writable`.
- **RC2** (read-only, 10 min): on macOS or a BSD box, run `cargo test -p c3 --lib setup::idle_compact`; if rustix returns EINVAL for `AT_EACCESS`, C3 would refuse every writable file there. Settles finding #6.
- **RC3** (workspace-write, 10 min): in `crates/c3`, with a scratch config dir, hold settings.json open without write sharing and run `c3 hook` and `c3 doctor`. Observation: no retry wait and no hook line, doctor says `cannot be opened for writing`. Settles finding #2.
- **RC4** (workspace-write, 10 min): in a scratch config dir with no settings.json, create `settings.json.displaced-` plus 380 characters, run `c3 hook`. Observation: whether `may hold the settings` survives the 400-character cut. Settles finding #5.
- **RC5** (read-only, 10 min): in `crates/c3`, read `plugin/hooks/c3-hook.ps1` and `c3-hook.sh` for how lines are forwarded; a second `c3:` line is new for them.

---

### Findings

- **F13-1** [minor] `crates/c3/src/setup/idle_compact.rs:747`, `crates/c3/src/setup/idle_compact.rs:638`, `crates/c3/src/setup/idle_compact.rs:562`, `crates/c3/src/cli/doctor.rs:185` - A plain `c3 doctor` (no `--fix`) now opens the person's settings.json for writing on Windows, although `inspect` is documented as 'Reads only' and 09-claude-closure.md says the probe is asked 'only on the way to a write'. Trigger: `c3 doctor` or `c3 doctor --json` on Windows while the key is absent and the switch allows a write: `inspect` calls `compute`, which reaches `obstacle` and so `writable`. Evidence: read-code: `Plan::Insert` returns early only when the switch is not Write; otherwise `obstacle(&dir, None)` runs, and `obstacle` ends in `writable(&file)`.; read-code: `pub fn inspect` is `compute(get).0` under the comment 'The state of the settings file. Reads only.'; read-code: `let idle = idle_compact::inspect(&real_env);` runs for every doctor invocation, with or without `--fix`.; read-code: The test asserts that `inspect(..).line(None)` contains 'it cannot be opened for writing (', which proves the probe runs inside `inspect`. Verify: RC1 and RC3: with a scratch `CLAUDE_CONFIG_DIR` whose settings.json lacks the key, run `c3 doctor` on Windows and check the file's modified/created times, its `icacls` output and whether a program holding the file makes doctor report a refusal. Remedy: Give `compute`/`obstacle` a flag so that `inspect` skips `writable` (doctor then reports the state without opening the file), or correct the comment on `inspect` and say in the rulings that `c3 doctor` opens the settings file for writing on Windows.
- **F13-2** [note] `crates/c3/src/setup/idle_compact.rs:455`, `crates/c3/src/setup/idle_compact.rs:562`, `crates/c3/src/setup/idle_compact.rs:580`, `crates/c3/src/contain.rs:1246` - The probe turns a sharing violation into an immediate refusal before any replace is tried, so the hook's two tries and `--fix`'s eight tries no longer apply to the case they exist for; the session start then prints nothing, so a person whose file is held at every start never gets the key and is told only by `c3 doctor`. Trigger: Another program (sync tool, editor, scanner) holds settings.json open without write sharing at the instant of `obstacle`, in `compute` or in `commit`'s `unchanged()`. Evidence: read-code: `obstacle` returns `Some(..cannot be opened for writing..)` on the first failed probe; nothing retries it.; read-code: The guard's `check` is `(p.check)(Stage::BeforeRename)`; an `Err` from it becomes `PublishError::Check` and the publish is abandoned before `ReplaceFileW` is called.; read-code: `HOOK_TRIES`/`FIX_TRIES` are documented as 'how often the replacement is tried while another program holds the file'.; read-code: I4 already states 'another program holds it at that moment - then without a second try', so the behaviour is intended, not accidental. Verify: RC3: hold a scratch settings.json with `share_mode(0)` and run `c3 hook`; observe that no 250 ms wait happens, nothing is printed, and `c3 doctor` names the reason. Remedy: On Windows treat ERROR_SHARING_VIOLATION from the probe as 'try again' inside the existing tries budget (the write path already retries this case), or print one session-start line in that state.
- **F13-3** [note] `crates/c3/src/setup/idle_compact.rs:812`, `crates/c3/src/setup/idle_compact.rs:726`, `crates/c3/src/contain.rs:1541` - `shown` does not cover every string this module prints: the `why` of `kept_line` and the `PublishError::Rename` text are taken from `contain.rs` unchanged, and `contain.rs` builds them with a raw `to_string_lossy()` name; the claim in 09-claude-closure.md that every printed name is cleaned is therefore not literally true. Trigger: A kept file whose `place_displaced` failed (the reason then names the tried name), or a rename error that names the kept version, in a folder whose leaf name holds a control character. Evidence: read-code: `unproven` is built with `format!("{}it could not be renamed to {} ({e})", .., name.to_string_lossy())` - no control-character cleaning.; read-code: A rename error message embeds `kept.to_string_lossy()`.; read-code: `kept_line` formats `({why})` and `commit` formats `({e})` without `shown`; `doctor.rs:559-560` prints that text.; inferred: The names involved are C3's own (`settings.json.displaced-<stamp>` or `<tmp>.displaced`), so no control character can appear today; the gap is an unenforced invariant. Verify: Grep `to_string_lossy` in `crates/c3/src/contain.rs` for every string that reaches `idle_compact::commit`'s error or `Kept::unproven`, and check whether each can carry a name that is not C3's own. Remedy: Pass `why` through `shown` in `kept_line` and clean the rename-error text in `commit` (or clean it where `contain.rs` builds it).
- **F13-4** [note] `crates/c3/src/setup/idle_compact.rs:525`, `crates/c3/src/setup/idle_compact.rs:776` - While settings.json is missing and a plain `.settings.json.c3-...tmp` leftover (no `.displaced`) lies beside it, C3 creates nothing but every session start stays silent, although that temporary file holds the staged text, which is the earlier settings plus the key. Trigger: An interrupted write left `<tmp>`, then settings.json disappeared (or was deleted by a person) before the next session start. Evidence: read-code: `earlier()` keeps only leftovers ending in `.displaced` plus kept edits, and only when `missing`.; read-code: `missing_line` returns `None` when `earlier()` is empty, so the hook prints nothing in that state.; read-code: I4 blocks creation for any leftover that 'may hold earlier settings', while I9 names only 'a `.displaced` leftover or a kept edit'; the code follows I9 exactly. Verify: In a scratch config dir with no settings.json, create `.settings.json.c3-1-2.tmp` holding `{}`, run `c3 hook` and `c3 doctor`: the hook prints nothing, doctor names the leftover and no file is created. Remedy: Either include non-`.displaced` leftovers in `earlier()` when the settings file is missing, or state in I9 that such a leftover is not named at session start.
- **F13-5** [note] `crates/c3/src/setup/idle_compact.rs:799` - The fallback of `short_line` can still exceed the hook's 400-character cap when the folder entry's own name is long, because `beside` counts any entry with the two prefixes, not only C3's own names; `capped_line` then cuts the `what` text, so the person sees a truncated name with `... #<tag>` and no explanation. Trigger: An entry such as `settings.json.displaced-` followed by a few hundred characters in the config dir while settings.json is missing. Evidence: read-code: The length test uses the whole path plus `what`; the fallback prints `shown(name)` plus a fixed phrase plus `what` without bounding the name.; read-code: `beside` accepts every entry starting with `TMP_PREFIX` or `KEPT_PREFIX`, whatever its length.; read-code: The test covers only the longest names C3 itself writes, so the fallback is never exercised with an over-long name. Verify: RC4: create such an entry in a scratch config dir without settings.json and run `c3 hook`; check whether the printed line still contains `may hold the settings`. Remedy: In the fallback, shorten the name (keep its tail, mark the cut) so that `what` always survives the cap.
- **F13-6** [note] `crates/c3/src/setup/idle_compact.rs:562`, `.collab/idle-compact/rulings.md:35` - On Unix the probe is an access check, not an open, so I4's clause 'another program holds it at that moment' never applies there, and the probe passes for a file whose write is blocked by something other than permissions (an immutable file); the write then fails with an error and the reason is said, so nothing is lost, but the ruling describes Windows behaviour only. Trigger: A settings.json on Linux or macOS held by another program, or marked immutable (`chattr +i`). Evidence: read-code: `#[cfg(unix)]` uses `accessat(CWD, file, Access::WRITE_OK, AtFlags::EACCESS)` and never opens the file; the open exists only under `#[cfg(not(unix))]`.; read-code: I4 lists both causes without naming a platform.; assumed: Not checked; no macOS job exists in `.github` (grep for macos/darwin found nothing). Verify: RC2 on macOS/BSD, plus `chattr +i` on a scratch settings.json on Linux followed by `c3 doctor --fix`: expect an error with a stated reason, not a wrong write. Remedy: Say 'on Windows' in I4's parenthetical, and name the immutable-file case among the limits.

### Prior findings

_(none)_

## Verdict: ACCEPT

The delta does what the changed rulings say, no new way to a write or a new silence in the named state was found, and the residual issues are one minor documentation/behaviour mismatch and five notes.

### Blockers

_(none)_

### Unproven scenarios

- No command was run: the patch, the code and the documents were read only, so nothing about runtime behaviour was observed.
- Whether a successful Windows probe leaves the file's times, attributes and access list untouched and raises no change notification; the existing test only compares times for a file the probe fails to open.
- Whether rustix's `accessat(..., AT_EACCESS)` works on macOS/BSD (no CI job) and whether it uses effective ids on Linux without faccessat2.
- A Windows access list that grants write data but denies DELETE: the probe passes and the replace fails - expected to end in a stated error, not observed.
- The immutable-file case on Unix (probe passes, write fails later).
- That the SessionStart scripts forward a second `c3:` line and the missing-file line as they are (`plugin/hooks/c3-hook.ps1`, `c3-hook.sh` were not read).
- The rest of `contain.rs` and `hook/mod.rs`, and `README.md` outside its hunk, were not read.

### First-run checklist (observable)

- [ ] First session start with the key absent and the file writable: exactly one line `c3: set CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS to "100000" in <path> (C3_IDLE_COMPACT_MIN_TOKENS=off keeps C3 out)`, and settings.json afterwards holds the key with every other byte unchanged.
- [ ] Second session start: no `c3:` line at all about this key.
- [ ] With settings.json missing and a `settings.json.displaced-<time>` or `.tmp.displaced` file beside it: exactly one line naming that file, and no settings.json created in the folder.
- [ ] With the file present and a kept edit beside it: no session-start line, and `c3 doctor` still shows `[ok]` for the key.
- [ ] On Windows with the file held by another program: the hook prints nothing, and `c3 doctor` says `it cannot be opened for writing (...)`.
- [ ] A plain `c3 doctor` on Windows with the key absent leaves the file's times and `icacls` output as they were, and its line claims no write.
- [ ] No hook line exceeds 400 characters and no line contains a control character or a line break.
- [ ] The exit code of `c3 hook` and of `c3 doctor` is unchanged by any of these states.
