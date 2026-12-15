# Diff review: release candidate 0.2.21 (commit 036bdf0)

You review two small changes before a release. You are read-only. Give a verdict even if you could not
read everything, and say what you did not read.

## What is NOT asked
The isolated workers (`crates/c3/src/work/**`, `contain.rs`, docs of the waves) were accepted in fifteen
rounds by two other reviewers at commit 3085c1a. Do not review them again, except the one changed
message named under B.

## A. Code of 0.2.20 that no reviewer has read yet
`git diff efd0e04..036bdf0 -- crates/c3-core/src/host.rs crates/c3-core/src/ledger.rs
crates/c3/src/hook/mod.rs crates/c3/src/panel/plan.rs crates/c3/src/consult/orchestrate/mod.rs
crates/c3-cli/tests/antigravity_host_model.rs`

Intent: in an Antigravity session, when `CODEX_CONSULT_COORDINATOR` is unset, C3 reads which model the
session runs from the last 1 MiB of the session's own transcript (`<app data>/brain/<conversation id>/
.system_generated/logs/transcript.jsonl`), and uses it as the coordinator's identity (`source:
"host-model"`). Why: an Antigravity session may run a Claude model; before, its lab was taken for
Google, so Gemini reviewers were left out and Claude reviewers could be seated as "independent".

Invariants to check:
1. The explicit variable always wins; `C3_HOST_MODEL=off` and the plugin-compat mode switch it off; any
   failure (no file, unreadable, no valid line) falls back to the old behaviour, never to an error.
2. The path cannot leave the app data directory through the conversation id. The file is only read.
3. A transcript is written by a model and may hold text from anywhere: can a user message, a tool result
   or a forged line be taken for the model's name? What is the worst a wrong name can cause?
4. Every place that judged `source == "explicit"` and should now also accept `host-model` does; and a
   place that must stay `explicit` only does (the hook's line).
5. A name that is not in the roster, is there twice, or belongs to an inactive entry is handled.

## B. Changes of this release candidate on top of the accepted code
`git diff 3429f81..036bdf0 -- crates README.md docs plugin CHANGELOG.md`

- the help text (`crates/c3-cli/src/main.rs`), with `crates/c3-cli/tests/help_text.rs`;
- one refusal message in `crates/c3/src/work/isolate.rs` (`apply_run`) and the matching text in
  README.md, `docs/work-mode.md` and `plugin/skills/coordinate/SKILL.md`. Claim to check against the
  code: a run marked `tampered` keeps its worktree until the discard; `patch.diff` is written for it,
  leaves out binary files and is redacted; `--discard-reason operator` does not count against the
  worker in `work/arena.rs`.

## C. The new README, lines 1-140
Is a statement there wrong against the code (commands, flags, engine table, what a worker needs)?

## Reply
Findings with severity (blocker | major | minor), file and line, the failing scenario, and how you
checked it. Then one verdict: ACCEPT or HOLD. A HOLD needs at least one blocker or major.
