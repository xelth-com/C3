# Acceptance: release 0.2.21 (delta pass)

You accept or hold the release. You are read-only. The isolated workers (waves 1-3) were accepted by you
and by Gemini at commit `3085c1a`; that review stands and is not asked again. Asked: everything in code
that changed since, and the code of 0.2.20 that shipped without a review record.

Use `git diff` with the paths below, one at a time. The revision under review is HEAD of
`release/0.2.21` (given with `--rev`).

## A. Code changed after the accepted commit
`git diff 3085c1a..HEAD -- crates`

1. `crates/c3/src/work/arena.rs` (`push_kind`): a run discarded with reason `operator` is left out of the
   evaluated and rework counts, unless the run had failed by itself (died, timeout, failed check, revert).
   Before, three such runs ruled a worker out in `--recommend`.
2. `crates/c3/src/work/isolate.rs`: `mark_arena_discarded` keeps the reason for a run that has no arena
   part yet; `TAMPERED_ADVICE` is one text for the end of a run (`work/mod.rs`) and for the refusal of
   `--apply`.
3. `crates/c3/src/work/mod.rs` (`resume_once`): the arena part is now also filled for a tampered run, as
   the first finish already does; board directives of a tampered run are still not harvested.
4. `crates/c3-core/src/host.rs`: the model of an Antigravity session is taken only from a transcript line
   whose `source` is the string `MODEL`.
5. `crates/c3-cli/src/main.rs`: help text; `c3 panel` names `c3 consult --panel`.

Questions: does any of 1-3 let a tampered or failed run be applied, or let a worker that really broke out
look clean when the operator did not say so? Is a discard still crash-safe (the order of the ledger, the
record and the cleanup is meant to be unchanged)? Is any claim of the advice text false?

## B. The code of 0.2.20 (Antigravity host model)
`git diff efd0e04..HEAD -- crates/c3-core/src/host.rs crates/c3-core/src/ledger.rs
crates/c3/src/hook/mod.rs crates/c3/src/panel/plan.rs crates/c3/src/consult/orchestrate/mod.rs`

Two labs read it (handoffs 03 and 04 of this task): the explicit variable wins, every failure falls back
to the old behaviour, the conversation id cannot leave the app data directory, the file is only read, the
hook's line stays `explicit` only. Look for what they missed, not for a repetition.

## C. The texts that ship
`CHANGELOG.md` (section 0.2.21), `README.md` lines 1-140, `plugin/skills/coordinate/SKILL.md` and
`workers.md`, `.github/workflows/ci.yml`: is a statement wrong against the code?

## Evidence so far
Windows: fmt and clippy `-D warnings` clean; c3-core `host` 17, c3 `work` 100, c3-cli `work` 32,
`work_isolate` 13 of 56 (tamper, discard, arena), `hook_codex`, `help_text`, `antigravity_host_model` and
six hook suites pass. CI of the previous candidate (`036bdf0`) had one red test on all three jobs, the
24,000-byte limit of a skill file, fixed by moving text into `workers.md`. CI of this revision runs beside
this review; the tag waits for it.

## Reply
Findings with severity, file and line, the failing scenario and how you checked it; then ACCEPT or HOLD.
A HOLD needs a blocker or a major that spoils or loses work, leaks something, or makes a shipped
statement dangerously wrong. Smaller things are listed as minor and go to the tech debt.
