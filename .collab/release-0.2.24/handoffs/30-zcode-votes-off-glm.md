# Handoff 30 - GLM (zcode): votes-off-glm

Date: 2026-12-18 21:51 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 47 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 37 for -Provider zai (engine applied).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: f300075b-5623-460e-b359-b45ededdda07.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-f195d569301d4abfb9e72ca5bd87dfb2.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-0aee38c7436f42d0b31e9b065313cda7` of HEAD 8ac18dabc1b7756f2d5a9658fbb2bb80c34dcab1 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_e03ef304-8997-4732-8275-48a0fb173e08` (source: events).
Brief: `.collab/release-0.2.24/handoffs/29-claude-votes-off.md` (sha256 a69e642ee2c8). Reviewed: 8ac18da, base 8ac18dabc1b7756f2d5a9658fbb2bb80c34dcab1, tree sha256 641501b152a2, 0 changed files.
Bridge outcome: usable reply. Wall time: 689.6 s. Tokens: in 4177821 (cached 3984512), out 41574, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every way into the votes module returns before touching a path, so with the switch off no vote file, arena request or key can be made, and nothing a user sees claims a vote is sent or deleted by this release; what remains is minor. Findings: 0 blocker, 0 major, 1 minor, 2 note (F30-1..F30-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/30-zcode-votes-off-glm.reply.json`.
Raw event stream: `handoffs/30-zcode-votes-off-glm.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** No path runs the votes with the switch off, and nothing a user sees claims a vote is sent or deleted by this release.

**1. Ways in.** All 25 `votes::` references outside the module (7 files) end in a function whose first statement is the `switched_on()` check: `after_decision` (findings_tool/mod.rs:1643, shared by the CLI and the MCP tool), `after_arena` (arena.rs:304), `send_due` (spool.rs:1505: every flush, the detached sender too), `forget_in` (complaint.rs:945), `to_forget`, `forget_alone`, `status_lines` and the three `c3 arena` commands. The rest is harmless: `key::read_key` runs only after the check (cli/telemetry.rs:152), `send::post` only through a closure `forget_in` never calls, `key::random_hex8` is pure. `key_or_make` has one caller (`bind`, votes/mod.rs:170) and `start_sender_if_due` two, all behind gated entries. Nothing outside the module names `arena.key`, `arena-votes*`, the owed files or `/v2/arena`; no hook or `c3 work` path touches votes. `c3 arena` prints no line for `None` (arena.rs:355); `--json` has no votes field.

**2. Lines.** README, CHANGELOG and the skill reference say only "not switched on in this release"; `forget-me --help` and `telemetry --help` are clean; the three arena flags are hidden; the notice is the four-sentence text with marker `1`. `c3 forget-me` asks and says 0.2.23-shaped words only; `--status` adds one line saying the votes are off. One gap the other way: files a pre-release build left are neither named nor removed (finding 1).

**3. Other behaviour.** None: `ForgetVotes::Nothing` adds no line and keeps `votes_left` false, so the local table, events, complaints and the rest of a forget are as before. Still on, as the CHANGELOG says: the ledger's `telemetry` field, link events, `model_resolved`.

**Tests.** Older tests through the real binary cover the shipped off-branches of a local forget and of the no-reference message (c3/tests/telemetry.rs:640, telemetry_parity.rs:1329). Not covered: the `forget-me` question with a reference and the hiding of the flags (finding 2).

**Not proven:** the restored texts equal 0.2.23 byte for byte (no history readable here); no test, fmt or clippy was run.

## Requested checks
- RC1 (read-only, after a release build, 1 min): `./target/release/c3 arena --help`, `arena -h` and `forget-me --help` piped to `grep -i -e vote -e --sent` print nothing (finding 2).
- RC2 (read-only, 5 min): `git show <0.2.23 tag>:crates/c3/src/cli/telemetry.rs` and `.../telemetry/mod.rs`; the three texts equal the off-branches.
- RC3 (workspace-write, one build): `cargo test -p c3-cli --test arena_votes --test telemetry_parity --test notspooled_parity` and `cargo test -p c3 --test telemetry` pass; `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass.

---

### Findings

- **F30-1** [minor] `crates/c3/src/telemetry/complaint.rs:380`, `crates/c3/src/cli/telemetry.rs:223`, `crates/c3/src/telemetry/votes/mod.rs:1525`, `crates/c3/src/telemetry/votes/mod.rs:1426`, `crates/c3/src/telemetry/votes/mod.rs:1769`, `CHANGELOG.md:16` - Files that a pre-release 0.2.24 build left (arena.key, arena-votes.json, arena-plan-owed/, arena-forget-owed, the two locks) are neither named nor removed by this release, and nothing in it can delete votes or a GitHub confirmation such a build left at the hub. c3 forget-me --local says it removes the local data and leaves the key and the records on disk; c3 telemetry --status and c3 arena --sent say nothing is recorded or sent; --forget-github exits 1. Trigger: c3 forget-me --local --yes on a machine whose telemetry home holds an arena.key from a build before this release: prints 'removes the LOCAL data only' and the arena files survive. Evidence: read-code: run_local_cleanup targets the spool, its temporaries, the not-spooled files, last-flush.json and refs.ndjson, then the salt; no arena file is named and no read_dir sweep removes unknown files.; read-code: votes_part calls votes::forget_in, which returns ForgetVotes::Nothing with the switch off: no line, votes_left stays false, so no exit 3 and no mention.; read-code: print_sent, status_lines and forget_github return one 'not switched on' line (exit 0, -, 1) without reading the telemetry home.; read-code: The --local help text promises to remove the LOCAL data only.; assumed: Pre-release builds with the votes on were run on real machines; whether any sent votes to the production hub is not known to me. Verify: On a machine that ran a pre-release build, list ~/.codex/c3/telemetry before and after c3 forget-me --local --yes: the arena* entries are still there. Remedy: One sentence in CHANGELOG and README: a build before this release may have left arena.key, arena-votes.json, arena-plan-owed/ and arena-forget-owed in the telemetry home; c3 forget-me of this release does not remove them, remove them by hand; votes or a GitHub confirmation such a build left at the hub need the hub's operator. Or make --status name and --forget --local remove present arena* files.
- **F30-2** [note] `crates/c3/src/cli/telemetry.rs:152`, `crates/c3/src/cli/telemetry.rs:590`, `crates/c3/src/cli/arena.rs:30`, `crates/c3-cli/tests/arena_votes.rs:407` - switched_on() is cfg!(test), so the unit tests of the c3 crate always take the votes-on branches: the question forget_me_question returns with the switch off (the text that ships) is run by no test, and the only test of that function asserts the votes-on words. votes_are_switched_off also never looks at c3 arena --help, so the hiding of the three flags is unasserted. Trigger: A later edit of the off-branch question or of a hide expression changes the shipped behaviour without a failing test. Evidence: read-code: pub fn switched_on() -> bool { cfg!(test) }.; read-code: The off-branch returns at line 152-157; the unit test at 590 asserts 'every arena vote of this installation'. No other test calls forget_me_question (grep for its words found none in crates/c3-cli/tests).; read-code: The test runs consult, findings, arena, the three flags, --flush, --status and forget-me --local --yes; it never runs --help nor forget-me with a stored reference. Verify: Temporarily make the off-branch question name votes and set hide = false on one flag, then run cargo test: everything stays green. Remedy: In votes_are_switched_off, run arena --help and arena -h and assert that none of --sent, --confirm-github, --forget-github and 'vote' appears; store a delivered complaint's reference (refs.ndjson) and run forget-me with stdin closed, so its question lands in the said-lines filter.
- **F30-3** [note] `CHANGELOG.md:20` - The 0.2.24 entry points to .collab/votes-determinism/ for the council's advice, a directory that never enters the repository, so a reader of the release cannot follow it. Trigger: A user reads why the votes were switched off and looks for the council's reasoning. Evidence: read-code: '( .collab/votes-determinism/ )' is the only pointer to the council.; read-code: .collab/ never enters the index.; assumed: That the council files are not published anywhere else. Verify: git ls-files .collab prints nothing at HEAD. Remedy: Drop the path from the CHANGELOG, or name the place where the advice is or will be published.

### Prior findings

_(none)_

## Verdict: ACCEPT

Every way into the votes module returns before touching a path, so with the switch off no vote file, arena request or key can be made, and nothing a user sees claims a vote is sent or deleted by this release; what remains is minor.

### Blockers

_(none)_

### Unproven scenarios

- The restored notice, the forget-me messages and the question are byte-equal to the 0.2.23 texts: no history is readable in this worktree.
- c3 arena --help and -h really omit the three flags and the word 'vote': read from the clap hide expression, not observed.
- c3 arena --sent, --confirm-github, --forget-github and c3 telemetry --status with the switch off: read, not run.
- The MCP tool c3_findings_status with a severity was not run with the switch off; it shares after_decision with the CLI.
- The detached sender was read (flush_now, spool.rs:1498-1506), not run.
- No test, fmt or clippy run was made: no shell in this consultation.
- Whether any pre-release build sent votes or made a GitHub confirmation at the production hub (finding 1).

### First-run checklist (observable)

_(none)_
