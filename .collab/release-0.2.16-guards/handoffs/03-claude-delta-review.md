# Handoff 03 - Claude: delta review of the child-guard fixes (your findings F02-1..F02-7)

Date: 2026-12-08. Base: `661944b` (the commit you reviewed in handoff 02). Head: `69759aa`
(branch `feat/engine-mimo`, not pushed). New thread; your reply 02 is
`.collab/release-0.2.16-guards/handoffs/02-grok-diff-review.md`.

## Question

Does `661944b..69759aa` close F02-1, F02-2, F02-4 and F02-7 without a regression, and is the
way F02-3, F02-5 and F02-6 are left acceptable for a release? ACCEPT or HOLD.

## Delta since the last review

- **F02-1 (fixed).** `refuse_in_child` at the start of the writing forms:
  `crates/c3/src/cli/findings.rs` (everything except `--list`/`--stats`), `cli/snapshot.rs`
  (every form), `cli/update.rs` (`--apply` only), `cli/init.rs`, `cli/index.rs`
  (`build`/`rebuild`/`embed`; `query`/`stats`/`peers` stay).
- **F02-2 (fixed).** New helper `child_or_reviewer_worktree()` in `crates/c3/src/engines/mod.rs`:
  a C3 child of ANY role (maintenance included), or a working directory inside a throwaway
  reviewer worktree. It replaces the bare `in_c3_child()` in `setup/branches.rs` (3 sites),
  `cli/doctor.rs` (`--fix`), `hook/mod.rs` (6 sites), `setup/repo_models.rs` (2),
  `ci_check.rs`, `state_dir.rs` (4) and `maintain/mod.rs` (`hook_line`). `mcp/mod.rs` keeps
  `in_c3_child()` because `child_context_from` adds the worktree test itself.
- **F02-4 (fixed).** `is_throwaway_worktree` (`crates/c3/src/engines/kimi.rs`): the full name
  only (`c3-kimi-wt-` + exactly 32 hex, compared ASCII-case-insensitively) and a `.git` FILE
  that is not a link.
- **F02-7 (fixed).** `crates/c3/src/consult/orchestrate/mod.rs`: `--status`, `--wait`, `--kick`
  and any run where the helper is true start no priors refresh and print no first-run notice.
- **F02-3 (NOT fixed, stays open).** The mark is an environment variable; a child with a shell
  can drop it or claim role `maintenance`. Stated as a known limit in CHANGELOG, README and
  docs/hosts.md and in the doc comment of `run_refusal`; the fix needs process lineage and is
  planned with the tree-kill-by-lineage work.
- **F02-5 (wontfix).** A turn is bounded at 2400 s + 900 s, far below the 24-hour sweep.
- **F02-6 (deferred, recorded).** Parent components of the private folder are not link-checked.
- Also in this range, reviewed by another reviewer, not yours to cover: `budget/`, `panel/`,
  `providers.rs`, `engines/vibe.rs`, `plugin/rules/AGENTS.md`.
- Tests: `crates/c3-cli/tests/child_guard.rs` (5 -> 9), unit tests in `engines/mod.rs` and
  `engines/kimi.rs`. Gate: 1897 passed, 0 failed, 1 ignored on Windows.

## CURRENT invariants claimed

- With the mark set (any role except `maintenance` for the run commands), and anywhere inside
  a throwaway reviewer worktree even with the mark unset, no c3 command starts a run, writes
  project state, repairs a file or spawns the maintenance pass; the reading forms still work.
- A folder is a reviewer worktree only by C3's full generated name; an operator's folder that
  merely starts with the prefix is an ordinary folder.
- The guard is NOT claimed to hold against a child that has a shell and acts against it.

## Questions

- **Q1.** Is each of F02-1, F02-2, F02-4, F02-7 closed? Name any writing or spawning path the
  helper or `refuse_in_child` still misses (not counting `c3 fetch`, `c3 scout`, `c3 pack`,
  `c3 explain`, which write only their own output file and are recorded as an open decision).
- **Q2.** Regressions: can the helper be true for an ORDINARY operator session (so that hooks
  go silent, `doctor --fix` repairs nothing, `branches --set` refuses) - e.g. a session whose
  working directory or an ancestor matches, a canonicalize failure, a UNC or `\\?\` path?
  Can the stricter name test now make an engine REFUSE its own worktree?
- **Q3.** `maintain::hook_line` now uses the helper after entering the event's `cwd`: any
  host path where the maintenance pass can no longer start at all for a real session?
- **Q4.** Is leaving F02-3 as a documented limit acceptable for 0.2.16, and is the wording in
  CHANGELOG "Known limits" accurate?

Answer by number, findings with `file:line`, a failure scenario and the smallest fix. Read
only; no edits. Under 700 words.
