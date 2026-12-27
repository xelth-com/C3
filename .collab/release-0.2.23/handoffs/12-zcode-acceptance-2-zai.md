# Handoff 12 - GLM (zcode): acceptance-2-zai

Date: 2026-12-17 01:59 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: c7eeb132-9048-429d-9268-a39ffbb3957c.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: acceptance). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-4a265346f23e4a3792eb05719c3a5652.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-97e0a9dc23f34134899026c5989c9230` of HEAD b148498c738f01a9bea9f1e82bd951999f981165 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_4c29e1e6-8412-4e82-a494-053056c8a340` (source: events).
Brief: `.collab/release-0.2.23/handoffs/10-claude-acceptance-2.md` (sha256 469d32c0a14f). Reviewed: b148498, base b148498c738f01a9bea9f1e82bd951999f981165, tree sha256 7988be534855, 0 changed files.
WARNING: the main working tree changed during the review (fingerprint before/after differ); the reviewer read its throwaway worktree, not the live tree.
Bridge outcome: usable reply. Wall time: 1154.5 s. Tokens: in 5572901 (cached 5335936), out 70608, reasoning 0.
Engine turns: 1.
Warnings: the main working tree changed during the run (1 file: crates/c3/src/bounded.rs) - the reviewer ran in a throwaway worktree, the change is not the reviewer's.
Timeout: 3600 s (the default of purpose acceptance); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every answer to the first pass is true in the code and none opens a new way to end a foreign process or to hang a stop; what remains is one minor and one note, both outside the patch. Findings: 0 blocker, 0 major, 1 minor, 1 note (F12-1..F12-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/12-zcode-acceptance-2-zai.reply.json`.
Raw event stream: `handoffs/12-zcode-acceptance-2-zai.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** No blocker, no major.

**1. The answers in the code; does one open something new?** All true by reading; none opens anything new.

- **F02-1.** `sweep_rounds` (`bounded.rs:392-418`): a taken process that left the table unheld makes everything naming it doubtful on Windows; `unreadable_below` reports it with what is below; nothing is terminated; the pid is not asked again (`:452-457`); `exited` keeps the set's handles (`:89`, `:901`). I traced all seven tables of `nothing_started_under_a_pid_that_was_free_is_terminated` (`:1564`) by hand: they match.
- **F02-2.** `start_of_listed`, `proc.rs:41-47`, used only by `toolhelp_table` (`:1298`); the main `NtQuerySystemInformation` table is one read.
- **F02-3.** Not closed, as said. Linux holds no pid (`HeldProcess {}`, `proc.rs:1633`), so it is the window of 0.2.22, now written down. Not worse than 0.2.22: no hold.
- **F02-4, F02-9.** `root_exited_within(.., 10_000)` at `panel/run.rs:2613`, `claude_auth.rs:226`; `StopReport::lines`, `bounded.rs:255-283`.
- **F02-5.** `member_lab_in`, `plan.rs:190`.
- **F02-6, F02-7.** `apply_change`, `findings_tool/mod.rs:1721-1766`: no plugin gate; every refusal comes before the first write; the cycle test covers move, refusal, the refutation notice and the no-op cut.
- **F02-8.** Wontfix, agreed. **F02-10.** See 3.

**2. A foreign process ended; a stop that hangs or is needlessly not confirmed.**

- *Ended:* no sequence found. Every termination goes through a handle the caller holds or through `terminate_started`, which re-reads the creation time through the handle it kills with (`proc.rs:1372-1391`). The new `Err(())` arm of `stop_held_tree` (`bounded.rs:608`) kills by bare pid; its three callers hold it (`claude_auth.rs:224`, `panel/run.rs:2606`, `orchestrate/mod.rs:4739`).
- *Hangs:* none in what the patch touches. Two waits of the class of F02-4 remain outside it (finding #1, minor).
- *Needlessly not confirmed:* only the accepted cases (a helper turning up below an unheld parent; the fallback table's 50 ms). An ordinary stop still ends at the first look after the kills.

**3. README, CHANGELOG, docs.** Nothing untrue about the stop or the arena. One statement has an exception it does not name (finding #2, note): with `C3_PLUGIN_COMPAT=1` the marks still weigh (`router/mod.rs:73`).

**Not read:** brief 01 and replies 02, 03, 05, 06, 08, 09; `.c3/` manifests; the arena maths of `c3-core`; tests not named here.

**First run:** CI green on `b148498` (Linux, both feature sets; Windows); the six tests the patch adds pass on Windows; a real Windows stop of a tree whose member ends by itself during the stop says `whether pid <n> belongs to the stopped tree cannot be told`, is not confirmed, and leaves `<n>` alive; a Linux stop is confirmed in under three seconds and never mentions `taskkill`.

## Requested checks

- **RC1.** `gh run list --commit b148498c738f --json name,status,conclusion` at the repository root (read-only): every run `success`; 1 minute once it has ended.
- **RC2.** In `crates/c3/src/bounded.rs:399` make the condition `if false {`, then `cargo test -p c3 --lib bounded::tests::nothing_started_under_a_pid_that_was_free_is_terminated` (workspace-write): it fails at `assert!(got.terminated.is_empty())`; then `git checkout -- crates/c3/src/bounded.rs`. 10 minutes.

---

### Findings

- **F12-1** [minor] `crates/c3/src/mcp/mod.rs:1361`, `crates/c3/src/mcp/mod.rs:1371`, `crates/c3/src/providers.rs:3914` - Two stops still wait without a limit after a kill, the class F02-4 closed for the panel and the `claude` sign-in check: `run_cli` (the MCP server's run of `c3`) does `child.kill(); child.wait();` and then joins its two pipe readers with no bound, and `run_with_timeout` (the launcher probes) does `child.kill(); child.wait();`. Trigger: The killed child does not end in reasonable time (a thread stuck in a driver's wait that cannot be cancelled), or, for `run_cli`, a grandchild it started still holds the stdout or stderr pipe: the tool call or the probe blocks past its own timeout. Evidence: read-code: on timeout: child.kill(); child.wait(); break None; then out_handle.join() and err_handle.join() with no deadline; read-code: on timeout: child.kill(); child.wait(); return None; read-code: 'Two stops no longer wait without a limit' names a panel member and the claude sign-in check only, so the sentence itself is true; inferred: neither file is in the diff: unchanged by this release, not a regression. Verify: Start a program that forks a child keeping stdout open and then exits, call `providers::run_with_timeout` on it with a short timeout and time the return; or grep the non-test code for `kill()` followed by `wait()`. Remedy: Use `root_exited_within(child, 10_000)` in both places as the panel does, bound the two reader joins in `run_cli` (or drop the pipes after the wait), and say so in the CHANGELOG. It can wait for the next release.
- **F12-2** [note] `README.md:573`, `CHANGELOG.md:45`, `CHANGELOG.md:48`, `docs/DESIGN.md:23` - 'The usefulness marks no longer decide who reviews', 'every reviewer now has the same weight', 'every reviewer weighs the same (since 0.2.23)' and 'the draw of reviewers uses no ratings at all' hold only for C3's own draw: in the plugin-compat run (`C3_PLUGIN_COMPAT=1`) the marks still weigh, as the plugin's draw does. The F02-5 entry names that exception for the lab; these sentences do not. Trigger: A reader runs with `C3_PLUGIN_COMPAT=1` and expects equal weights, or reads README:573 for that run. Evidence: read-code: weighs_marks() returns c3_core::spelling::plugin(): only the plugin-compat run weighs the marks; score() is neutral otherwise; read-code: the Changed entry states the new rule without the compat exception; read-code: 'Today the draw of reviewers uses no ratings at all, neither yours nor the collected ones'; read-code: the F02-5 entry names the compat exception for the lab. Verify: With marks on a repository, compare `c3 router explain` with and without `C3_PLUGIN_COMPAT=1`: under the variable the lineages weigh differently. Remedy: Add 'with `C3_PLUGIN_COMPAT=1` the marks still weigh, as in the plugin' to these sentences, as the F02-5 entry does.

### Prior findings

_(none)_

## Verdict: ACCEPT

Every answer to the first pass is true in the code and none opens a new way to end a foreign process or to hang a stop; what remains is one minor and one note, both outside the patch.

### Blockers

_(none)_

### Unproven scenarios

- A foreign process that receives a taken pid inside the same kernel clock tick (about 16 ms) as the original's creation stamp is not told apart by `terminate_started` (crates/c3/src/liveness/proc.rs:1387); this is the ground the release already accepts (F06-1), not new, and reading cannot settle it.
- Whether the `NtQuerySystemInformation` table lists an exited process whose handle C3 keeps: by reading the sweep is right in both cases (`process_start_iso` reads the exit time), but no run shows it.
- Linux and the Toolhelp fallback table were read, not run (no shell in this consultation); the fallback's 50 ms rule has a unit test and no live one.
- The brief's 'it fails with the old rule' (RC2) and the CI run on b148498 (RC1) are the coordinator's statements, not observed here.

### First-run checklist (observable)

- [ ] CI on commit b148498c738f is green on Linux (both feature sets) and Windows; a red run stops the release.
- [ ] On Windows these pass by name: bounded::tests::nothing_started_under_a_pid_that_was_free_is_terminated, a_set_keeps_the_pids_of_its_exited_children, a_held_child_is_stopped_whatever_its_start_time_says, a_deadline_stop_says_what_it_could_not_do, liveness::proc::tests::a_start_read_after_the_list_counts_only_when_it_is_older_than_the_list, findings_tool::tests::a_verdict_follows_the_cut_of_a_cycle.
- [ ] On Windows, a real stop of a tree whose member ends by itself during the stop reports the kill as not confirmed with `whether pid <n> belongs to the stopped tree cannot be told`, and pid <n> is still alive afterwards.
- [ ] On Linux, an ordinary stop is reported as confirmed in under three seconds, and no line of the run mentions `taskkill`.
- [ ] A panel member killed at its guard prints `still runs` only when it outlives ten seconds, and the panel prints its report after it either way.
- [ ] A `claude` sign-in check that times out ends within ten seconds and says `the process itself still runs` when the process does.
- [ ] With C3_PLUGIN_COMPAT=1: `c3 findings --severity` is refused, and a DeepSeek model on a `claude` endpoint of the minimax host counts as minimax in `c3 router explain`.
- [ ] `c3 findings --id <x> --same-as` that cuts a stored cycle prints `judged severity <s> moved to <canonical>, the canonical finding.`
