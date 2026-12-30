# Handoff 01 - GLM (zcode): reply

Date: 2026-12-30 06:19 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 45 min ago).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 4 of 42 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: ed12f668-0162-40a4-a8ae-e4300cd8bbe8.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-bdea1ac0ac574178a1842f23c976a08b.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-65668dbe4283412b97305f2b119407be` of HEAD 72292adaa96ae33d523fec67dd64ef59ae2690ba (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_ddcdf01c-2b3a-4bad-80e5-7fe337580f9e` (source: events).
Brief: `.collab/rev040-rules2/brief.md` (sha256 dfa43b52d7b4). Reviewed: 72292ad, base 72292adaa96ae33d523fec67dd64ef59ae2690ba, tree sha256 802f31e4ddc4, 0 changed files.
Bridge outcome: usable reply. Wall time: 821.4 s. Tokens: in 5244002 (cached 5094272), out 51661, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No fault with a concrete trigger at any severity: a rules-1 queue survives by file name and by the reader's any-rules check, the merge cannot count a re-sent case twice, consent is untouched and no key collides; only the hub-side claims stay unverified. Findings: none. Structured reply (prompt-only transport): `handoffs/01-zcode-reply.reply.json`.
Raw event stream: `handoffs/01-zcode-reply.events.jsonl`.
Verbatim reply follows.

---

## Diff review: counting rules 2 of the arena votes

**Verdict: ACCEPT.** No fault with a concrete trigger at any severity.

### The special questions

1. **Counted twice? No.** A queue file is named `SHA-256(P)` and `P` carries `"rules":N` (`crates/c3-votes/src/payload.rs:509-516`), so a case re-read under 2 is a second file beside the first, not a rewrite. At the hub a case is one row per (voter, case) with `V = max(N)`; the rules-2 message drops the old `C` and supplies the new outcome, in either arrival order (`crates/c3-votes/src/merge.rs:122-162`). Cases never re-read keep their rules-1 outcome, as the CHANGELOG says.
2. **Lost? No.** A message file is read with `check_request(.., |_| true)`: any rules number (`crates/c3-votes-client/src/rows.rs:608`). `c0` plans per file name with no per-case dedupe (`rows.rs:731-790`); `prune` removes only `.ok` files whose tokens are a strict subset, never a queued file (`rows.rs:486-507`). Against a hub that lags, `400 rules_not_accepted` sets due in a day (K15): deferred, not dropped.
3. **Without consent? No.** `allowed` and `NOTICE_LEVEL` (K7) are untouched; the notice already names 'model names' as what leaves (`crates/c3/src/telemetry/mod.rs:66`).
4. **Does the rules-1 queue survive the upgrade? Yes** - points 1 and 2.
5. **Name collision? None.** The new tokens give `k3-2-flash` and `deepseek-v4-1-flash-1214` (new rows), `glm-5-4` (already there through zai) and `k3-1-pro-highspeed` (already through `kimi-code/`); every row of `docs/arena-names.json` holds spellings of one model. A case holding both `k3.2-flash` and `kimi-code/k3.2-flash` was empty under rules 1 (`NoName`) and is empty under 2 (`SameName`): no regression.

### The look-for list

- **Regression against 0.3.0:** none. Rules-1 names cannot move: `engines` and alibaba's hosts only grew, and no earlier vendor's host matches the two new ones (`cases.rs:114-128`; order in `classes.rs:57`).
- **Said but not true:** nothing checkable here. K10's 'more names, the same counting' holds: `LocalIdentity` reads `player_key` and `model_lab` (panel tables), not the telemetry lists (`crates/c3/src/arena.rs:86-114`). The corpora hold no entry the new names change (only the pre-existing `glm-5.4` display name), so the unchanged counting digest `6c93172b...` is consistent.
- **Unbounded wait, lock kept, value read as good:** none introduced. The sender's 10 s bound and lock holds are untouched; the names-file test fails, not passes, on an unreadable file.
- **Windows:** `docs/arena-names.json text eol=lf` keeps the bytes the test and the hub's SHA-256 compare; the test's path is `join("../../docs")`, portable.

### Not read
The hub's repository; `.c3/DEPLOY_CHECKLIST.md` (absent from the worktree); `votes/files.rs` beyond its signatures (untouched by the patch); `votes_model.rs` beyond a grep; `c3-cli/tests/arena_votes.rs` beyond lines 350-410. No command was run.

### Requested checks
- **RC1** (workspace-write, ~10 min), repo root: `cargo test -p c3 --lib telemetry::votes::names`. Observation that settles it: 5 passed, among them `the_closed_lists_and_the_counting_are_those_of_rules_2` (tables `54f73548...`, counting `6c93172b...`), `the_names_file_is_what_the_tables_give`, `every_declared_model_has_a_name`.
- **RC2** (read-only, 2 min), hub repository: `sha256sum` of its copy of `arena-names.json` against `sha256sum docs/arena-names.json` here; a grep of its model rows for `k3-2-flash` and `deepseek-v4-1-flash-1214`. Observation: same digest and both rows present (the `about` string's two claims).
- **RC3** (read-only, 2 min), hub repository: its accepted rules list (config or test) holds `1` and `2`. Observation: a 0.4.0 client cannot draw `rules_not_accepted`.
- **RC4** (workspace-write, ~15 min), `crates/c3/src/telemetry/votes/tests.rs`: plant a due queued file holding a `rules = 1` `CaseMessage` signed by the active key, run `Run::sender` against the loopback hub. Observation: one POST with `"rules":1`, answered confirmed, file renamed `.ok` - the 0.4.0 sender drains a rules-1 queue.

---

### Findings

_(none)_

### Prior findings

_(none)_

## Verdict: ACCEPT

No fault with a concrete trigger at any severity: a rules-1 queue survives by file name and by the reader's any-rules check, the merge cannot count a re-sent case twice, consent is untouched and no key collides; only the hub-side claims stay unverified.

### Blockers

_(none)_

### Unproven scenarios

- The hub's own code (another repository) merges a case re-sent under rules 2 into one (voter, case) row; only its model, crates/c3-votes/src/merge.rs, was read.
- xelth.com holds a byte-identical copy of docs/arena-names.json and has a row for k3-2-flash, deepseek-v4-1-flash-1214, glm-5-4 and k3-1-pro-highspeed - said in the file's about string and in .gitattributes, not checkable here.
- The pinned tests in crates/c3/src/telemetry/votes/names.rs pass at this HEAD (tables digest 54f73548..., counting digest 6c93172b..., generated names file byte-equal); no shell in this consultation.
- No end-to-end run of the 0.4.0 sender over a queue holding a rules-1 file: it is read as a message (rows.rs:608) and planned by c0, but no test exercises it.
- The deployed hub accepts rules 2 before this release - the brief's premise, not observable from this repository.

### First-run checklist (observable)

_(none)_
