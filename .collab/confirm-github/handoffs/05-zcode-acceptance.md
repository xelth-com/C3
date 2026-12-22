# Handoff 05 - GLM (zcode): acceptance

Date: 2026-12-22 21:20 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 59 min ago).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 39 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 3d03576a-563e-48ea-af83-9ec8d3fef3b9.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-4a121e748f884a6f8eaa9035eb91bd2d.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-68129e5512e541d586682c674ac83438` of HEAD 0eb895cd52fc3df2177afbdd64b6bf33366b4e0a (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage zai :: GLM-5.4 in this task's ledger; other lineage(s): grok :: grok-4.7 [grok], meta :: muse-spark-1.3-contributor [muse]). Result thread: `sess_7707f64f-5c56-4406-88bf-10fe6298fbbc` (source: events).
Brief: `.collab/confirm-github/handoffs/04-claude-acceptance.md` (sha256 0ebde4a76811). Reviewed: 0eb895c, base 0eb895cd52fc3df2177afbdd64b6bf33366b4e0a, tree sha256 3b953cb31776, 0 changed files.
Bridge outcome: usable reply. Wall time: 1219.1 s. Tokens: in 6494111 (cached 6229120), out 55512, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - On every path I could read the two commands do what row C6, note (g), C7, section 7's third column and rulings R48-R58 say; the two notes are not defects, and what is unproven (the real hub, Linux) is gated before the tag by the first-run checklist. Findings: 0 blocker, 0 major, 0 minor, 2 note (F05-1..F05-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/05-zcode-acceptance.reply.json`.
Raw event stream: `handoffs/05-zcode-acceptance.events.jsonl`.
Verbatim reply follows.

---

**1. Can this be released as C3 0.2.26? - ACCEPT.**

I found no input with which the two commands do something other than row C6, note (g), C7, section 7's third column, G1, Not promised 12 and R48-R58 say. No blocker, no major or minor defect.

What holds, by reading:
- `c6` (`crates/c3-votes-client/src/github.rs:42-56`): R49's reasons in order, `allowed` being `rows::not_allowed` alone (`rows.rs:296-311`); a retiring file without a key is reason 6.
- `after` (`github.rs:124-152`) is section 7's third column cell for cell; `Turns` (`:175-181`) is R51.
- The command (`crates/c3/src/telemetry/votes/client.rs`): `github_key` (`:761-798`) makes once; `ask` (`:830-850`) is one POST to the key's own intake through `c3_votes::classify`; `end` (`:854-874`) runs the sender's `c7`/`c5` after a `410` and ends nonzero whatever it did; `turns` (`:877-893`) waits 5 s from the handled answer. A refused command sends nothing. The three payloads are built only there (`:887`, `:922`, `:962`): no nonce, code or answer reaches a file, a line or a Debug output.
- R52: `wire::address` (`wire.rs:136-142`).
- R54: gh-1 to gh-5 and the hints, `lines.rs:653-716`, word for word; the hub's words as they came (R57).
- Both commands return before `crate::arena::run` (`crates/c3/src/cli/arena.rs:80-96`): no task read, no sender; the child guard refuses them (`:53-58`).
- Vectors `after` (32) and `turns` (23) read in full; `tests/github.rs:21-34` holds the exact counts (R58).

**2. Findings** - two notes, neither a HOLD.
- (a) `client.rs:906` against `.collab/votes-b/github.md:30`. Input: no key file, an allowed run, a random source that fills the key's 32 bytes and fails the nonce's 16. Result: reason 9, and a key file exists - R49's 'a refused command ... makes no key' fails for reason 9. Harmless (row C6 orders make first). Refuted by that sequence leaving no `arena.key`. Remedy: a clause in the erratum, or nothing.
- (b) `plugin/skills/consult/reference.md:111`. The consult skill names both commands to the assistant, saying only 'refused in a child run'. Input: an agent that is neither a child nor under the plugin's spelling runs `--confirm-github` in an allowed run. Result: a `link` the person did not type (R53), the code in the agent's transcript. Remedy: say there that the person runs them in their own terminal.

**3. What I did not check**
- I ran nothing (no shell): every pass count is the brief's.
- Not read line by line: the 240 `c6` vectors, the long answer lists of the `turns` vectors, `votes_model.rs`, `test_hub.rs` and `files.rs` beyond their hunks, the hub's server side, handoffs 02 and 03.
- Nothing on Linux.

**Unproven** (the field lists them all): the real hub's answers, the page with a real sign-in, the `https` address path end to end, a real `410`, Ctrl-C during the wait, Linux, the ignored model runs.

**First-run checklist** (telemetry on, notice shown; the field has all eight)
1. `c3 arena --confirm-github` prints at once `link <64 hex> at https://xelth.com/T: HTTP 200, confirmed. Code <code>, good for <n> s: type it at https://xelth.com/F/arena..., signed in there with the GitHub account these votes shall count for.` - not 'the hub named no address this C3 prints'.
2. The three hints follow before the waiting; silence after them is expected.
3. After the typing: `link_status at https://xelth.com/T: HTTP 200: confirmed - the votes of this key now count for that GitHub account.`, exit code 0.
4. At the hub: one `link`, questions with that nonce at least 5 s apart, none after the confirmed one, no case or forget body.
5. The telemetry home holds `arena.key` and its lock only; the code in no file.
6. `--forget-github`: `unlink <64 hex> at https://xelth.com/T: HTTP 200, confirmed: the hub holds no GitHub link of this key.`, exit code 0.

## Requested checks
- RC1 (repository root, HEAD `0eb895c`, workspace-write for `target/`, 15 min): `cargo test -p c3-votes-client` and `cargo test -p c3 --lib`. Settled by: 36 and 1456 passed, 0 failed - the tree is the one the brief measured.
- RC2 (CI on the pushed branch, read-only, one run): the four test commands, fmt and clippy green on Linux, before the tag.
- RC3 (a machine with telemetry on and a person's GitHub sign-in, 15 min): the field's checklist items 1-8, each line and exit code compared. Settles the real-hub items.
- RC4 (finding (a), workspace-write, 10 min): a unit test whose `Tools::random` succeeds once and then fails, on an empty home - does `arena.key` exist after the refusal?

---

### Findings

- **F05-1** [note] `crates/c3/src/telemetry/votes/client.rs:906`, `.collab/votes-b/github.md:30` - The nonce is drawn after the key is made, so a command refused for reason 9 (no nonce could be made) may have made a key: R49's sentence 'a refused command sends nothing, makes no key' does not hold for reason 9. Harmless - row C6 itself orders make first in an allowed run, and any allowed consultation makes the same key. Trigger: No key file, an allowed run, and a system random source that fills the key's 32 bytes and then fails on the nonce's 16 bytes. Evidence: read-code: `github_key(...)` runs first and calls `home.make` when row C6 says Make; only then is `tools.random()` called for the nonce and its error mapped to `NoGithub::NoNonce`.; read-code: R49: 'A refused command sends nothing, makes no key (reason 8: tried and failed) and ends nonzero.' Erratum (e) adds reason 9 without saying what a key made before it stands.; read-code: The NoNonce test starts from a home that already holds `arena.key`, so the no-key case is not covered. Verify: A unit test on an empty scratch home whose `Tools::random` succeeds once and then fails: call `confirm_github`, then check whether `arena.key` exists after the refusal. Remedy: Either add a clause to R49's erratum (reason 9 may leave a key made, as row C6 orders make first) or leave both as they are; no code change is needed.
- **F05-2** [note] `plugin/skills/consult/reference.md:111` - The consult skill's reference names the two GitHub commands to the assistant and says only 'refused in a child run'. From a session that is neither a child nor under the plugin's spelling an agent can run them, so a `link` goes out that the person did not type (R53: 'typed by the person') and the code lands in the agent's transcript. The child guard, a reviewer's worktree, the plugin's spelling, telemetry off and the missing notice all refuse correctly. Trigger: An agent that reads the reference runs `c3 arena --confirm-github` in an ordinary allowed run (telemetry on, notice shown). Evidence: read-code: '`c3 arena --confirm-github` / `--forget-github` link the votes to the user's GitHub account and remove the link (a person types the code on the hub's page; refused in a child run).'; read-code: R53: 'A GitHub request is sent only by these two commands, typed by the person.'; read-code: The guard refuses in a child only; the other refusals need a reviewer's worktree, the plugin's spelling, telemetry off or no notice - none of which an ordinary agent session has. Verify: From a session with none of C3_CHILD, a reviewer worktree or the plugin spelling, with telemetry on and the notice shown, run `c3 arena --confirm-github`: observe whether a `link ... HTTP 200, confirmed` line appears and a request reaches the hub. Remedy: Say in the reference that the person runs the two commands in their own terminal and that the assistant does not; or leave it, since Not promised 12 already covers whoever holds the code.

### Prior findings

_(none)_

## Verdict: ACCEPT

On every path I could read the two commands do what row C6, note (g), C7, section 7's third column and rulings R48-R58 say; the two notes are not defects, and what is unproven (the real hub, Linux) is gated before the tag by the first-run checklist.

### Blockers

_(none)_

### Unproven scenarios

- The real hub's answers as this code reads them: the `link` answer's `url` and code, the `link_status` words, `Retry-After`, error words - no turn against xelth.com yet.
- The page /F/arena with a real GitHub sign-in, and the time from typing the code to the next question.
- The `https` address path end to end: the end-to-end test prints an `http` loopback address; `https` is covered by the unit test of `wire::address` alone.
- A `410` from the real hub and the forget that follows it.
- Interrupting the wait (Ctrl-C) on Windows: by reading nothing is stored; not run.
- Linux build and tests (CI on the pushed branch), and the ignored long model runs of `c3-votes`.
- Every test count is the brief's: this consultation had no shell.
- Two concurrent `--confirm-github` runs on one key (each `link` kills the other's code, which then ends 'gone') - by reading only.

### First-run checklist (observable)

- [ ] With telemetry on and the notice shown, `c3 arena --confirm-github` prints at once: `arena votes: link <64 hex> at https://xelth.com/T: HTTP 200, confirmed. Code <code>, good for <n> s: type it at https://xelth.com/F/arena..., signed in there with the GitHub account these votes shall count for.` - and NOT the variant 'the hub named no address this C3 prints' (which would mean the real `url` has another host, or is over 200 bytes, or is not ASCII).
- [ ] The three hints (keyed hash, give the code to nobody, asks every 5 s) follow in the same burst, before the waiting starts; silence after them for up to ten minutes is expected.
- [ ] After the code is typed on the page: `arena votes: link_status at https://xelth.com/T: HTTP 200: confirmed - the votes of this key now count for that GitHub account.` and the process exit code is 0.
- [ ] At the hub: exactly one `link` from this voter for the attempt, `link_status` requests with the same nonce at least 5 s apart, none after the confirmed one, and no case or forget body from this run.
- [ ] The telemetry home afterwards holds `arena.key` (and `arena.key.lock`) only; the code string is in no file there; the seed's hex is in no output line.
- [ ] A second `c3 arena --confirm-github` at once: `arena votes: link <64 hex> at https://xelth.com/T: HTTP 409: <hub word>, this key is already confirmed.` and exit code 0.
- [ ] `c3 arena --forget-github`: `arena votes: unlink <64 hex> at https://xelth.com/T: HTTP 200, confirmed: the hub holds no GitHub link of this key.` then `hint: the votes stay at the hub and count without GitHub; c3 arena --forget deletes them`, exit code 0; the public table then shows the voter without GitHub.
- [ ] With `CODEX_CONSULT_TELEMETRY=off`: `arena votes: refused: telemetry is off; no GitHub request was sent.` and `hint: c3 arena --forget deletes the votes and the GitHub link also while telemetry is off`, exit code 1, and nothing reaches the hub.
- [ ] In a C3 child (`C3_CHILD=1`): the guard's own refusal sentence, a nonzero exit code, and nothing reaches the hub.
