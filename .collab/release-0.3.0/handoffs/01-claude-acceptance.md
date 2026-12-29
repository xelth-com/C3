# release 0.3.0 - acceptance

**Purpose:** acceptance before a release. Verdict ACCEPT or HOLD. You are the acceptor. The change is the patch named in this
prompt (against `71a945f` = v0.2.28, new files included). Every part was read by two other labs before you; nobody has read
the COMBINATION of the parts but its author.

## The object

The section `[0.3.0]` of `CHANGELOG.md`: every sentence there is a promise to a user, and the object is that these hold.
The parts and where they live:

1. **The `qwen` engine** (`crates/c3/src/engines/qwen.rs`, `crates/c3-core/src/qwen.rs`, the guard in `engines/subprocess.rs`,
   the worker in `work/engines.rs`).
2. **Records bound to directory handles** (`crates/c3-core/src/run_fs.rs`, `store.rs`, `crates/c3/src/state_dir.rs`,
   `engines/worktree.rs`).
3. **The roster as a tree and a switch** (`crates/c3/src/roster_tree.rs`, `cli/roster.rs`, `providers.rs`, `maintain/`,
   `mcp/mod.rs`).
4. **Small ones:** the code of `c3 suggest --yes` and the Claude Code hook (`cli/telemetry.rs`, `plugin/hooks/`), the redactor
   (`pack/redact.rs`), the allowance about to expire and the tie-breaker (`budget/mod.rs`, `work/arena.rs`), the
   coordinator's mark (`work/isolate/mark.rs`).

## What was read before you

| Part | Reviewer | Verdict | State |
|---|---|---|---|
| qwen | Gemini 4 Carbon | HOLD, 2 blockers, 3 major | all fixed, re-read by GLM-5.4: ACCEPT, its small points fixed after it |
| qwen | GLM-5.4 | ACCEPT | answered |
| handles | GLM-5.4 | HOLD, 1 major (a panel member's first write) | fixed, NOT re-read |
| handles | Qwen 4 Max | HOLD, 1 major (Windows: removal with an open handle) | fixed, NOT re-read |
| roster | Muse Spark 1.3, Mistral 5 Flash | ACCEPT, ACCEPT | answered |
| allowance, mark | Kimi K3.2 Flash | HOLD, 1 major (`--mark` followed the id inside run.json) | fixed, NOT re-read |
| allowance, mark | Mistral Large 4 | ACCEPT | answered |
| suggest, redactor, rule | Qwen 4 Max, Mistral Large 4 | HOLD on one doubt (does the manifest's hook file replace `hooks.json`) | shown live that both load; the rest answered |

- Tests on Linux arm64 at this commit's parent: fmt, clippy `-D warnings`, 2558 passed, the one known board failure (below) and one
  mistake in a new test, corrected in `2effa45`. CI (Linux, Windows) runs beside you; an earlier state of the combination passed on
  Windows but for two tests, both answered since.

## What to decide

1. The three fixes marked NOT re-read: are they right, and complete for their kind?
2. The combination: the qwen engine and the worker's mark were written before the handles existed. Does every record of theirs
   go through the held directories (`dfd23d8`, the commit "Combination: ...")? Does the switch of the roster hold for the
   qwen engine and for the worker's routes?
3. The key of the qwen engine's endpoint mode: any way it reaches a file in the project, a log, an error text or the
   terminal? Any way a reviewer turn writes or runs something?
4. A record that lands outside the checked directory, or an ordinary run that is refused now although it worked in 0.2.28.
5. `crates/c3/src/telemetry/votes/names.rs`: the votes keep the names of rules 1 while the events learn the engine. Can a
   vote still carry a name the hub would count wrongly?
6. A sentence of the section `[0.3.0]` the code does not keep.

## Known limits - no findings

- What the CHANGELOG lists as a known limit or out of scope is decided.
- `branches::descriptions_are_exact_and_odd_names_address_their_own_key` fails on this board only (git 2.39.5).
- The overlay of the roster for one session, sampling over MCP and other wishes of the council's "after 0.3.0" list.
- Key forms of six vendors that could not be looked up; they are known by the name before the value.

Read with purpose: the patch is large. Start with 1 to 3, spend what is left on 4 to 6. No builds, no tests: they run beside you.
Per finding: file and line, a concrete sequence, the smallest fix. HOLD only for a defect that makes a promise false, loses or leaks
data, or breaks an ordinary run.
