# Handoff 01 - Claude: diff-review A of 0.2.16 - child guard, host table, Z.ai key file

Date: 2026-12-08. Base: `0ecd0f1` (v0.2.15). Head: `661944b` (branch `feat/engine-mimo`, not pushed).

## Question

0.2.16 is a fix release from a re-check of 0.2.6-0.2.15. This review covers three of its parts.
Are they correct and complete, or can a child that C3 started still start C3 runs, recover a
host marker, or read another account's key?

## Delta since the last review

First review of this task. Read these in full:

- `crates/c3/src/engines/mod.rs` - `C3_CHILD_ROLE` (`reviewer` | `worker` | `maintenance`; unknown
  or missing = reviewer), `run_refusal`; `crates/c3/src/cli/*` - `refuse_in_child` at the top of
  consult, work, finish, fail, manifest and `maintain --run/--smoke/--models`.
- `crates/c3/src/engines/worktree.rs` - `THROWAWAY_WORKTREE_PREFIX`, the "cwd or an ancestor is a
  throwaway reviewer worktree" test; `crates/c3/src/mcp/mod.rs` - the ten-tool set in such a
  worktree even without the mark; `crates/c3/src/hook/mod.rs` - silent in a child.
- `crates/c3/src/engines/subprocess.rs` - `extra_env` filter, `ENGINE_OWN_MARKER_VARS`.
- `crates/c3-core/src/host.rs` - `C3_HOST` validation, `coordinator_host_detection`, the four
  spared `ZCODE_` names, the `__MAVIS_` prefix; `crates/c3/src/cli/doctor.rs` - the host line.
- `crates/c3/src/state_dir.rs` (`ensure_private_dir`, `create_private_file`) and
  `crates/c3/src/engines/zcode.rs` - the provider file with the `ZAI_API_KEY` value now lives in
  `<codex home>/c3/zcode-prov`; the hook-record filter by `hookRunId` / `hookInvocationId`.
- Tests: `crates/c3-cli/tests/child_guard.rs`, `zcode_engine.rs`, `crates/c3/tests/scrub_markers.rs`.

## CURRENT invariants claimed

- Inside a reviewer or worker child, and anywhere inside a throwaway reviewer worktree, no c3
  command starts a run or writes project state; the reading forms still work.
- An engine's `extra_env` can neither restore a host marker nor change the child mark.
- The Z.ai key file can be opened by the current account only, from its creation on (Windows:
  owner + one protected DACL entry; Unix: 0700 folder, 0600 file, exclusive create); with a key and
  no per-user home the turn refuses instead of using the temp folder.
- `C3_HOST` is taken only when it names a known host and never reaches a child.

## Known and out of scope

`mcode` has no hard read-only mode (plugin and MCP tools through `tool_search`); Vibe trusts a
folder whose parent is trusted. Both are recorded as open; do not re-report them.

## Questions

- **Q1.** Is any path that starts a reviewer, a worker or a detached process, or that writes
  project state, NOT behind `run_refusal`? Check the consult variants (panel, detach, kick, wait,
  resume), `c3 update`, `c3 snapshot`, `c3 branches --set`, `c3 findings --id/--rate`, and every
  MCP tool.
- **Q2.** The mark is an environment variable. For an engine WITH a shell (a `c3 work` worker,
  codex in `workspace-write`): what does the guard still stop once the child unsets the mark or
  sets role `maintenance`, and is the worktree rule a real second guard given that the worktree's
  `.git` file names the main repository?
- **Q3.** The worktree test: false positives (an operator's own folder with that name shape) and
  false negatives (a reviewer worktree made elsewhere, a symlinked or `\\?\` path, a case
  difference on Windows).
- **Q4.** The key file: a window between create and ACL; an inherited or pre-existing folder ACL;
  a junction or symlink at any path component; the sweep deleting a file a running turn still
  needs; handle inheritance into the child; Unix umask.
- **Q5.** `host.rs`: can one of the four spared `ZCODE_` names carry session identity; is the
  detection order still right now that `GROK_AGENT` is no hint; does the scrub list miss a name
  of a current host CLI that you know.
- **Q6.** Tests: what matters most that they do not exercise.

Answer by number. Findings with `file:line`, a failure scenario and the smallest fix. Under 900 words.

