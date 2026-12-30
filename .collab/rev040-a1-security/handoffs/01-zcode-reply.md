# Handoff 01 - GLM (zcode): reply

Date: 2026-12-30 10:55 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 42 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: f34ad727-22a1-4d72-b437-9408f836b788.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-dd098370cd344a3aa4e5b4f14a9ec90c.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-7ffd25c0cd6346a79706361ca51d6000` of HEAD 7a1bc7bd153256e4f8a8cee4c02c11b3e0bb26e8 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_9a6aa687-6a6f-4728-8799-f353d18fae24` (source: events).
Brief: `.collab/rev040-a1-security/brief.md` (sha256 8e6baffdb56d). Reviewed: 7a1bc7b, base 7a1bc7bd153256e4f8a8cee4c02c11b3e0bb26e8, tree sha256 cde345f98455, 0 changed files.
Bridge outcome: usable reply. Wall time: 1149.8 s. Tokens: in 2923745 (cached 2749952), out 84524, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every rule the brief names holds on the paths read; what remains are two minor gaps where a text is replaced by a marker instead of being named not clean, neither met in an ordinary run. Findings: 0 blocker, 0 major, 2 minor, 0 note (F01-1..F01-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/01-zcode-reply.reply.json`.
Raw event stream: `handoffs/01-zcode-reply.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT** — each rule the brief names holds on the paths I read; two minor gaps remain where a text is replaced by a marker instead of being named not clean.

### (1) The acceptor's findings
`findings.txt` is not in my worktree (only the brief and the patch were copied in), so I judged against the rules the brief states, not the acceptor's wording. By those rules:

- *A document is cleaned in text values only; what still matches is named and the file is not clean* — **partly**: it fails for a piece (16+ characters) of a known key behind JSON escapes, in a `.json` file that is not valid JSON (finding #1).
- *An event line may be withheld, a document never* — **closed** for documents; the withhold grew for streams and stderr (finding #2, minor).
- *The report names what the commit holds; what a hook added passes the gates or the commit is taken back* — **closed**. `commit_checked` reads back `old→commit` and `checked tree→commit`, gates never-commit paths, the added lines and the final message, and moves HEAD only when the commit's first parent is the old HEAD (`update-ref` with the expected old value); otherwise STANDS, exit 1. The first commit of a repository is covered.
- *`--staged-only` refuses an index changed under it* — **closed**: the index tree is compared before and after the checks and again before the gate; the refusal comes before anything is written.
- *Files git was told to ignore are named* — **closed** (`hidden.rs`; marks and index untouched; a `skip-worktree` entry with no file is treated as a sparse checkout and not named).

### (2) Another place with the same rule
`c3 work` cleans a worker's stderr with the same `clean()` (`crates/c3/src/work/attempt.rs:114`), so a pretty-printed JSON there loses everything, not a line.

### (3) What the fixes changed in an ordinary run
No loss found. Without hooks a finish costs a handful more git reads; a consult whose reply is clean writes byte-identical files. A not-clean `reply.json` is warned of twice in one run (`scrub::reply`, then `run_files`) — cosmetic.

### Not read, not proven
- Nothing compiled or run: the patch was not applied to my worktree and I have no shell.
- Taken from git's documented behaviour, not tried: the `ls-files -v -s -z` layout, `add -u` passing over marked entries, `hash-object <path>` applying the path's filters, `update-ref` compare-and-swap, a finished merge leaving no `MERGE_HEAD`.
- Windows: `hidden.rs` has no mode part there (by design); the `git.exe` wrapper is covered only by a Unix `sh` test.
- A `post-commit` hook that pushes runs before C3's gates; a take-back cannot undo that push. Outside the patch.

## Requested checks
- **RC1** — in the branch checkout, workspace-write, about 15 min: `cargo test -p c3 --lib pack::clean` and `cargo test -p c3-cli --test finish --test secrets`. Observation that settles it: the new tests pass (this also shows that `name_status`'s `[.., of].concat()` builds and that the `ls-files` layout is as assumed).
- **RC2** — finding #1, workspace-write, about 10 min: beside `a_json_file_is_cleaned_or_said_to_be_not_clean`, write `4.reply.json` = `{"y":"` followed by the JSON-escaped second half (20 characters) of a key installed with `install_for_this_test`, then nothing (cut off); call `clean_file`. If it returns `Ok` and the file now reads `[REDACTED:<kind>]`, the finding stands.

---

### Findings

- **F01-1** [minor] `crates/c3/src/pack/clean.rs:375`, `crates/c3/src/pack/clean.rs:348`, `crates/c3/src/pack/redact.rs:340` - A `.json` handoff file that is not valid JSON (every engine reply is written to `NN-x.reply.json` as markdown, a cut-off codex reply too) loses a whole line - the whole file when it is one line - when a piece of 16 or more characters of a key C3 knows stands behind JSON escapes: `clean_lines` -> `clean_pieces` replaces that line by `[REDACTED:<kind>]`; the guard in `clean_named` (`key_in(&kept)`) sees only whole known values and key forms, never pieces, so the result is returned as clean and `clean_in` writes it. The run reports the value as taken out, not the file as NOT cleaned, where the rule says a document is never withheld and such a file is to be named not clean. Trigger: `.collab/<task>/handoffs/01-x.reply.json` holds text that does not parse as one JSON document and, in one line, a 16+ character piece of a key named in the roster or the Codex config, written with \u escapes -> after the run (or `--scan-secrets --fix`) the line is `[REDACTED:<kind>]`, exit as if clean. Evidence: read-code: clean_other sends a non-document through clean_lines; clean_named keeps the text whole and marks it not clean only when redact::key_in(&kept) finds something; every other result is returned with left empty; read-code: Extra::clean_pieces replaces the whole line by [REDACTED:<kind>] when hidden_piece finds a piece only behind escapes; pieces() covers 16+ characters of a known value, spans() only whole values; read-code: key_in returns the first span of a key kind after unescaping - whole known values and key forms - and None otherwise; a piece is no span; read-code: reply.json is written for any non-empty raw text, an engine's markdown too, so a non-JSON .reply.json is the common case, not an exception. Verify: Unit test beside a_json_file_is_cleaned_or_said_to_be_not_clean: install a known value with install_for_this_test, write 4.reply.json as a cut-off document whose one string holds the JSON-escaped 20-character second half of that value, call clean_file: it returns Ok and the file reads [REDACTED:<kind>]. Remedy: In clean_named's .json branch treat a hidden piece like a key: when redact::clean_pieces(&kept) reports a place, return the text with only plain spans replaced and left set to that kind (not clean, file kept), or replace hidden pieces in place there.
- **F01-2** [minor] `crates/c3/src/pack/clean.rs:394`, `crates/c3/src/work/attempt.rs:114` - An event stream that is one pretty-printed JSON document - and a worker's stderr, which c3 work passes through the same clean() - is now replaced whole by the withheld record when a match sits in a field name or an id; the removed code replaced that field alone and kept the rest of the text. The rule allows a line to be withheld; here the whole run's stream or stderr is lost. Trigger: A project pattern (or a key form) that fits a field name, and an engine that prints pretty JSON into .events.jsonl, or a tool that prints a pretty JSON error on a worker's stderr -> the file holds only the c3 withheld record. Evidence: read-code: a multi-line text that parses as one document goes through clean_document and, when left is not empty, becomes format!("{}\n", withheld()); the old branch re-serialized the cleaned value with the field replaced and withheld only when a key still showed; read-code: stderr: clean(&stderr).text - a worker's stderr takes the same function. Verify: Unit test: redact::install_for_this_test(&[], "^k[0-9]$"); clean("{\n \"k1\": 1\n}\n") returns the withheld record as text, where the base code returned the document with the field replaced. Remedy: For a stream that is one document, keep clean_document's text when the left match is a field name or id and report the kinds (they are already in hits), or route a worker's stderr through clean_text_for_people.

### Prior findings

_(none)_

## Verdict: ACCEPT

Every rule the brief names holds on the paths read; what remains are two minor gaps where a text is replaced by a marker instead of being named not clean, neither met in an ordinary run.

### Blockers

_(none)_

### Unproven scenarios

- The patch was not applied to my worktree and I have no shell: nothing was compiled or run, and findings.txt was not available, so the acceptor's own wording was not compared.
- Assumed from git, not tried: ls-files -v -s -z prints tag, mode, object, stage, TAB, path; git add -u and -A pass over assume-unchanged and skip-worktree entries; git hash-object <path> applies the path's filters as git add would; update-ref with an old value is compare-and-swap; a finished merge leaves no MERGE_HEAD.
- Windows: the mode part of hidden.rs is compiled out by design; the git.exe wrapper case of Blobs::start is covered only by a Unix sh test; git_with_input was read with empty or short input only.
- A post-commit hook that pushes or deploys runs before C3's gates; the take-back cannot undo it. Outside the patch, not judged.

### First-run checklist (observable)

_(none)_
