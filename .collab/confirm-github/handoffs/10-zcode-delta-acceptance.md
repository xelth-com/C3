# Handoff 10 - GLM (zcode): delta-acceptance

Date: 2026-12-23 00:20 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from -Provider, model from -Model; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 4 of 39 for -Provider zai (engine applied).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 0c262411-1975-47db-b02f-bd8fda618d53.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-e9cc40cfb1594c9c9f3f7b73360fbfef.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-3c4dbf836ffd4eb4b1e621ea2fb6417a` of HEAD ac96fd1b6d6d01d09db9bb7a145ba5d0e2fe48db (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_4003afe2-3925-4ee8-aefa-5f5c6e4637d3` (source: events).
Brief: `.collab/confirm-github/handoffs/06-claude-delta-after-acceptance.md` (sha256 675e846587fa). Reviewed: ac96fd1, base ac96fd1b6d6d01d09db9bb7a145ba5d0e2fe48db, tree sha256 9dbdb7f0ccfb, 0 changed files.
Bridge outcome: usable reply. Wall time: 672.5 s. Tokens: in 2698454 (cached 2532352), out 45961, reasoning 0.
Engine turns: 1.
Timeout: 3600 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The delta changes only how one confirmed link is rendered (four lines, the code on its own), keeps every accepted invariant, and answers both notes of handoff 05 by two rulings and one sentence in the reference; only notes remain. Findings: 0 blocker, 0 major, 0 minor, 3 note (F10-1..F10-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/10-zcode-delta-acceptance.reply.json`.
Raw event stream: `handoffs/10-zcode-delta-acceptance.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** The delta keeps the accepted behaviour, both notes of handoff 05 are answered, and I found no defect - three notes, none a HOLD.

**1. The accepted behaviour is kept.** Under `crates/` the patch touches one arm of code, `Line::Code` in `crates/c3/src/telemetry/lines.rs:834-843`, and three test files. `confirm_github` (`crates/c3/src/telemetry/votes/client.rs:898-944`) has no hunk: `wire::address` at `:932`, `code.written()` at `:937`, `said.end()` before the waiting at `:942`; `ask`, `end`, `turns`, both exit codes and the vectors are as accepted. The block holds the six fields the old line held (`name`, `intake`, `heard`, `code`, `secs`, `url`) - only the labels `code:` and `page:` and the imperative are new. Nothing is written: `crates/c3-cli/tests/arena_votes.rs:729-730` still finds `arena.key` and its lock only.

**2. R61 against the code and the tests: word for word.** `.collab/votes-b/github.md:164-175` and `lines.rs:839-842` agree for both forms, the three spaces after `arena votes:` and the two no-address lines included. (The ruling's last sentence lists what the answer carried; the first line also carries `name`, `intake` and `heard`, as before.) `Said::say` (`lines.rs:383-392`) renders the variant once, prefixes it and compares the whole string: one entry, one `println!`, and said twice it stands once (`lines_tests.rs:568-571`). `lines_tests.rs:542-566` holds both blocks line by line and the three hints after them; `votes/tests.rs:3140-3149` fixes the order block, three hints, status; `a_strange_address_is_not_printed` (`votes/tests.rs:3497-3531`) takes the other host, ESC and BEL, an LF inside the address, 280 bytes, `http://` off loopback and the empty string - five entries each; `arena_votes.rs:710-714` runs the built binary and finds the fourth line followed directly by `hint: `. No test, README or doc outside `.collab/` still expects `Code {code}, good for`.

**3. Can a hub's `url` or `code` break the block's shape? No.** `wire::address` (`votes/wire.rs:136-142`) admits at most 200 bytes of `is_ascii_graphic()` (0x21-0x7E: no CR, LF, TAB, ESC, DEL, nothing non-ASCII), with `https://` and the intake's own host. `Code::written()` (`crates/c3-votes/src/code.rs:73-82`) is exactly `XXXX-XXXX` out of 32 uppercase characters, and the hub's `code` reaches it only through `Code::parse_written` (`crates/c3-votes/src/answer.rs:311`). The rest cannot either: `{heard}` is put on one line, its control characters dropped, 200 characters at most (`lines.rs:26-33`); `{name}` is hex; `{secs}` a number. The block is always four lines; its code row is about 50 characters and stands alone in an 80-column window.

**4. R59 and R60 say what is true.**
- R59: `github_key` (`client.rs:761-798`) answers every refusal of reasons 1-7 before `C6::Make` makes anything; `NoNonce` arises at `client.rs:906`, after `github_key` said `Go`. A reason-9 refusal may leave the key the run made. One interleaving is outside the sentence: finding #3.
- R60: the only caller of the two functions is `crates/c3/src/cli/arena.rs:80-93`, from the parsed flag; no hook or script of the plugin names them; the child guard refuses them (`arena.rs:53-58`). C3 cannot tell who started it - so.
- The reference's sentence (`plugin/skills/consult/reference.md:112-114`) is one an assistant will follow: a plain `do not run them yourself`, the reason, and what to do instead, standing where the two commands are introduced. Two notes: #1 and #2.

**5. The acceptor's two notes** are answered: F05-1 by R59 (a ruling; the code is rightly unchanged), F05-2 by R60 and the sentence in the reference.

**6. Findings** - three notes:
- #1 `reference.md:113-114` names `--confirm-github` alone as the command to hand to the person; for `--forget-github` the assistant is told not to run it and nothing about what to say.
- #2 `arena.rs:37-46`, `README.md:613-617`: the rule lives in the skill's reference alone; `c3 arena --help` and the README still read as an invitation to whoever runs the command.
- #3 `client.rs:779-785`: after a `make` that succeeded, the next read can answer `Retiring` (a deletion that began meanwhile) - reason 1 after a key was made.

**7. Not read, not run.** I ran nothing: 151 and 14 passed, fmt and clippy clean are the brief's counts. Not read: handoffs 07-09, the 240 / 32 / 23 vectors, `votes_model.rs`, the hub's server side, the body of `c3_core::one_line`.

## Requested checks
- RC1 (read-only, repository root): in the repository's CI open the run of commit `ac96fd1b6d6d` on `feat/confirm-github` (`gh run list --branch feat/confirm-github --commit ac96fd1b6d6d` on GitHub Actions). Linux and Windows green with every suite, fmt and clippy settles the suites the brief left to CI. Budget: one look once the run ended.
- RC2 (workspace-write, repository root), only if RC1 is not available: `cargo test --workspace -j 1`, beside no release build; all green settles the same. Budget: one workspace run.

---

### Findings

- **F10-1** [note] `plugin/skills/consult/reference.md:114` - The sentence tells an assistant not to run either GitHub command but names only `c3 arena --confirm-github` as the one to hand to the person; for `--forget-github` it says nothing about what to do instead. Trigger: The user asks the assistant to remove the GitHub link of the votes. Evidence: read-code: 'do not run them yourself' covers both commands; 'tell them to run c3 arena --confirm-github in their own terminal' covers one. R60 (.collab/votes-b/github.md:150-154) says the same. Verify: Ask an assistant that has this paragraph loaded to unlink the votes from GitHub, and see whether it hands the person `c3 arena --forget-github` for their own terminal or only declines. Remedy: Write: tell them to run `c3 arena --confirm-github` / `--forget-github` in their own terminal.
- **F10-2** [note] `crates/c3/src/cli/arena.rs:38`, `README.md:613` - R60's rule (the person's own commands) is written only in the skill's reference; the help text of the two flags and the README describe what the commands do with no word that an assistant must not run them, so an assistant that learns the flag from `c3 arena --help` or the README never reads the rule. Trigger: A user asks an assistant that has not opened the arena paragraph of reference.md to link the votes; it finds the flag in the help text or the README and runs it. Evidence: read-code: Both clap doc comments describe the effect ('prints a code to type on the hub's page, signed in there with GitHub'); neither says the command is typed by the person.; read-code: 'it prints a code that you type on the hub's page' and 'C3 sends these requests only when you type one of the commands' - addressed to 'you', the reader, who may be an agent. Verify: Run `c3 arena --help` and read the two flags' descriptions: neither carries the rule. Remedy: One clause in each clap doc comment, e.g. 'The person's own command: run it in your own terminal, not from an assistant.'; the same clause in the README bullet.
- **F10-3** [note] `crates/c3/src/telemetry/votes/client.rs:781`, `.collab/votes-b/github.md:146` - R59's sentence 'refused for reasons 1-7 it makes no key' has one interleaving outside it: after `make` succeeded, `github_key` reads again, and that read can answer `Retiring` (a deletion that began meanwhile), so the command is refused with reason 1 although a key was made. Trigger: No key, an allowed run, and a retiring key file appearing between the `make` and the next `read_keys` (a `c3 forget-me` or `c3 arena --forget` started in that moment). Evidence: read-code: The loop: C6::Make sets made, calls home.make, and goes round; the next c6 may answer C6::Refused(why), returned as Err(Retiring | Run | KeyUnusable | OtherIntake) after the key was made.; read-code: c6 answers Refused(Retiring) first when the view is KeyView::Retiring, whatever came before.; inferred: Nothing orders a second process's deletion after the second read, so the two reads can see different states. Verify: In crates/c3/src/telemetry/votes/tests.rs, drive confirm_github with a home whose make leaves a retiring key file before the next read; expect 'refused: a deletion of this machine's votes is on its way; no GitHub request was sent.' and a key file on disk. Remedy: A clause in R59 - 'unless the files changed between the two reads: a deletion that began meanwhile is reason 1' - or nothing: the corner needs a second command in the same instant.

### Prior findings

_(none)_

## Verdict: ACCEPT

The delta changes only how one confirmed link is rendered (four lines, the code on its own), keeps every accepted invariant, and answers both notes of handoff 05 by two rulings and one sentence in the reference; only notes remain.

### Blockers

_(none)_

### Unproven scenarios

- The new wording has not run against the real hub; the end-to-end test runs the built binary against the test hub.
- The suites outside telemetry:: and arena_votes were not rerun on this tip locally; by grep no other test or doc expects the old wording, and CI of ac96fd1 is the proof (RC1).
- I ran nothing (no shell): 151 and 14 passed, fmt and clippy clean are the brief's counts; nothing was checked on Linux.
- Not read: handoffs 07-09, the 240 / 32 / 23 vectors, votes_model.rs, the hub's server side, the body of c3_core::one_line.

### First-run checklist (observable)

- [ ] With telemetry on, the notice shown and a key NOT yet confirmed (an already-confirmed key answers 409 and prints no code), `c3 arena --confirm-github` prints at once exactly four lines, each starting `arena votes: `: `link <64 hex> at https://xelth.com/T: HTTP 200, confirmed.` / ` code: <XXXX-XXXX> (good for <n> s)` / ` page: https://xelth.com/F/arena...` / ` open the page, sign in there with the GitHub account these votes shall count for, and type the code.`
- [ ] The code row holds its prefix, the code and the seconds only (about 50 characters): no address, no words of the hub; it stands alone in an 80-column window.
- [ ] The page row carries the hub's address, not 'the hub named no address this C3 prints'; no line lacks the prefix; no escape sequence or carriage return in the output.
- [ ] The three hint lines follow at once - keeps a keyed hash ... / give it to nobody / asks every 5 s for up to ten minutes - then silence while it waits.
- [ ] After the code is typed on the hub's page: `arena votes: link_status at https://xelth.com/T: HTTP 200: confirmed - the votes of this key now count for that GitHub account.`, exit code 0, and the four lines are not printed again.
- [ ] The telemetry home holds arena.key and its lock only; the code is in no file.
- [ ] CI of ac96fd1 is green on Linux and Windows with every suite, fmt and clippy before a run of this tip is taken as proof of it.
