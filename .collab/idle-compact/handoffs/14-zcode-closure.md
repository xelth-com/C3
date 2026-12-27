# Handoff 14 - GLM (zcode): closure

Date: 2026-12-23 20:33 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 39 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 506ecee8-b9e0-41b2-ac63-42c84100730b.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-935fd2ae4c274b4a8df2dca4c3e0f193.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-2bfe6d1336d34612a0655a0bd32a88af` of HEAD 3205ab68abeda2e887bbe18c134743807f0f7be4 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_ae16b280-833f-4d85-9188-b080a72e5c21` (source: events).
Brief: `.collab/idle-compact/handoffs/09-claude-closure.md` (sha256 6f33e3ce3592). Reviewed: 3205ab6, base 3205ab68abeda2e887bbe18c134743807f0f7be4, tree sha256 4d814f63019e, 0 changed files.
Bridge outcome: usable reply. Wall time: 738.7 s. Tokens: in 3700155 (cached 3522624), out 52616, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The four code changes do exactly what the changed sentences of I4, I6 and I9 say, open no new way to a write and leave no new silence where a person must act; one note remains. Findings: 0 blocker, 0 major, 0 minor, 1 note (F14-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/14-zcode-closure.reply.json`.
Raw event stream: `handoffs/14-zcode-closure.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** CI run 51405850236 is taken from the brief (no shell here); the rest is from reading the code.

### 1. Do the changes do what the sentences say, and nothing more?
Yes.
- **F08-1 (I6).** `Written::line` (`idle_compact.rs:824`) carries the write only; `notice` is `kept_line` (814) through `short_line` (801): the whole path first while the whole line fits 396 characters, else the name with 'beside settings.json, in the same folder'. `hook_lines` (767) and `c3 doctor --fix` (`doctor.rs:428`) print it on its own line. `contain.rs` is untouched; every name it leaves a kept version under starts with `settings.json.displaced-` or is the `.tmp.displaced` name - both counted by `beside`.
- **F08-5 (I4).** `obstacle` (440) asks `beside` (496); `earlier` (525) makes a kept edit an obstacle only while `settings.json` is missing. Asked in `compute` (639) and in `commit`'s `unchanged` (696): during the write too.
- **F08-2 (I9).** `missing_line` (778) runs only when `write` did not answer `Ok`, takes `earlier().first()` (a `.displaced` leftover before a kept edit).
- **F08-3 (I4).** `writable` (563) is asked last in `obstacle`, which `compute` reaches only when a write is due and the switch allows it, and `commit` before each replace. In rustix 1.1.5 (`linux_raw/fs/syscalls.rs:1405-1452`) `AtFlags::empty()` never tries `faccessat2`: it goes straight to `__NR_faccessat`.

### 2. A new way to a write, or a new silence?
No new way to a write: `obstacle` only gained a refusal; on the create path the probe is never reached.
- **The probe.** Windows: opened for writing, no create, no truncate, share all, handle dropped at once - nothing written. Unix: `accessat(W_OK)`, no open; real ids equal effective ids. What passes is a file the account may write. `ReplaceFileW` also needs delete: where write is allowed and delete denied, the probe passes and the replace fails - nothing written, the reason less precise (unproven 3).
- **Create path.** No name of C3's is missed: `.tmp` always counts; `.tmp.displaced` and every kept name count while the file is missing. A plain `.tmp` beside a gap stays silent (F13-4, deferred): on the create path it holds C3's key only.
- **The missing-file line.** It speaks exactly in the state I4 refuses in, and is silent in every other state I could build: file present with or without a kept edit, folder not listable, relative `CLAUDE_CONFIG_DIR`, no config dir. A kept edit a person ignores, then a settings file they delete, makes it speak at every start until the file is removed - I9's ruling, and true.

### 3. README and CHANGELOG
They say what the code does: 'read-only or cannot be opened for writing', 'a second line names it', 'creates no new file' and 'every session start names it in one line' each match `obstacle`, `hook_lines`, `missing_line`. Neither calls `c3 doctor` read-only, nor does the `inspect` comment. `--json`'s `idle_compact_fixed.notice` now holds the kept line (undocumented).

### Finding 1 (note): `idle_compact.rs:789`, `shown`
Only Unicode `Cc` characters become `?`. U+2028, U+2029 and the bidi overrides U+202A-E, U+2066-9 pass, from a folder path or a planted entry name with a kept or leftover prefix. `Printed::lines` splits on `\n` only, so C3 prints one line, but a viewer that breaks on U+2028 or honours bidi controls shows the line a person must act on split or misread. Remedy: replace those ranges too and add them to `a_control_character_in_a_path_splits_no_line`.

Not read: `contain.rs` outside the publish, kept-naming and exchange excerpts; `is_link`; the bodies of the two end-to-end tests in `c3-cli/tests/init_doctor.rs`; replies 08, 11, 13.

### Unproven
1. The CI run: taken from the brief.
2. `c3 doctor --fix` printing `[!] <kept line>` (`doctor.rs:428`): no test drives it through the binary.
3. Windows, write allowed and delete denied: expected 'it could not be replaced', nothing written.
4. Unix, immutable file or read-only mount: the probe may pass and the rename fail - nothing written either way.
5. A kept edit appearing between the last check and the create path's no-replace rename: C3's file is created beside it without I9's line.
6. Kernels before 5.8, macOS, FreeBSD; Unix as root (the test skips); a move-back that actually runs; that Claude Code honours the value.

### First run - what must be seen
1. First start, key absent, ordinary file: one line `c3: set CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS to "100000" in <path> (C3_IDLE_COMPACT_MIN_TOKENS=off keeps C3 out)`; the key under `env`; every other byte equal to a copy taken before; no `.settings.json.c3-*` left behind.
2. Second start: no line; `c3 doctor` prints `[ok] ... is "100000"` with the exit code it had without this line.
3. Plain `c3 doctor`, key absent: LastWriteTime, CreationTime, attributes and `icacls` output identical before and after (Unix: mtime and mode).
4. Windows, not elevated, an editor holding the file without sharing write: no wait, no line; `c3 doctor` says 'cannot be opened for writing'; after it closes the next start writes.
5. Key present: rename settings.json to `settings.json.displaced-<time>`; the next start prints exactly one line ending 'may hold the settings: no settings.json, C3 wrote nothing (c3 doctor)', no new settings.json appears, `c3 doctor` names the file; renamed back, the next start is silent.
6. Same with `C3_IDLE_COMPACT_MIN_TOKENS=off`: the line still appears, nothing is created.


---

### Findings

- **F14-1** [note] `crates/c3/src/setup/idle_compact.rs:789` - `shown` replaces only Unicode Cc control characters by `?`. U+2028, U+2029 and the bidi overrides U+202A-E and U+2066-9 pass into every path and entry name idle_compact.rs prints, so a line a person must act on can still be shown split or reordered by a viewer that treats U+2028 as a line break or honours bidi controls. The line C3 itself emits stays one line. Trigger: The config folder path, or a file name starting with `settings.json.displaced-` or `.settings.json.c3-`, contains U+2028, U+2029 or a bidi override, and settings.json is missing (I9's line) or C3 kept an edit (I6's line). Evidence: read-code: shown() maps each char through `if c.is_control() { '?' } else { c }` and nothing else.; read-code: whole_line removes only carriage returns; Printed::lines splits only on line feeds; no other separator is handled.; inferred: U+2028 and U+2029 are Zl and Zp, the bidi overrides are Cf: none is Cc, so is_control() is false for them and shown() keeps them. Not executed in this consultation. Verify: Outside the tree, compile and run a scratch program that prints `['a', char::from_u32(0x2028).unwrap(), 'b'].iter().find(|c| c.is_control())`: it prints None, which is what shown() leaves unreplaced; a line feed in the same expression prints Some. Remedy: In shown() replace U+2028, U+2029, U+202A-E and U+2066-9 as well (optionally U+200E, U+200F, U+061C), and add those characters to a_control_character_in_a_path_splits_no_line.

### Prior findings

_(none)_

## Verdict: ACCEPT

The four code changes do exactly what the changed sentences of I4, I6 and I9 say, open no new way to a write and leave no new silence where a person must act; one note remains.

### Blockers

_(none)_

### Unproven scenarios

- CI run 51405850236 green on the tip 3205ab6: taken from the brief; nothing was run in this consultation.
- c3 doctor --fix printing the kept line as `[!] <line>` (crates/c3/src/cli/doctor.rs:428): no test drives it through the binary; the unit tests call hook_lines and kept_line directly, and the two end-to-end tests cover the plain write only.
- Windows access list that allows writing and denies deleting: the probe should pass and ReplaceFileW fail with 'it could not be replaced', nothing written - inferred from the code, not tried.
- Unix, an immutable file or a read-only mount: accessat(W_OK) may pass and the rename fail - nothing written either way; not tried.
- A kept edit appearing in the instant between the last check and the no-replace rename on the create path: C3's new file is created beside it without I9's line (same instant window as F11-3/F11-4).
- Linux kernels before 5.8, macOS and FreeBSD (the plain-call claim is verified by reading rustix 1.1.5 only); Unix as root (the test skips it); a move-back after a half-done replace that actually runs; that Claude Code honours the value.

### First-run checklist (observable)

- [ ] First session start with the key absent and an ordinary settings file: exactly one line `c3: set CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS to "100000" in <path> (C3_IDLE_COMPACT_MIN_TOKENS=off keeps C3 out)`; the key sits under `env`; every other byte equals a copy taken before; no `.settings.json.c3-*` file is left in the folder.
- [ ] Second session start: no line about the key; `c3 doctor` prints `[ok] CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS is "100000" in <path>` and its exit code is the one it had without this line.
- [ ] Plain `c3 doctor` while the key is absent: LastWriteTime, CreationTime, attributes and the `icacls` output of settings.json are identical before and after (Unix: mtime and mode).
- [ ] Windows, not elevated, an editor holding settings.json open without sharing write: the session start waits no quarter second and prints nothing; `c3 doctor` says 'cannot be opened for writing'; after the editor closes, the next session start writes as in item 1.
- [ ] With the key present, rename settings.json to `settings.json.displaced-<time>`: the next session start prints exactly one line ending 'may hold the settings: no settings.json, C3 wrote nothing (c3 doctor)', no new settings.json appears, `c3 doctor` names the file; renamed back, the next session start is silent.
- [ ] The same gap with C3_IDLE_COMPACT_MIN_TOKENS=off or an unusable value: the line still appears at every session start and nothing is created.
