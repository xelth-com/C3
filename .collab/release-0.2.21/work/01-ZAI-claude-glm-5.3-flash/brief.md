You are a coding worker inside this repository. Do only what the brief asks, touch only the files it names or clearly implies, never run git, never leave the repository, and never commit. Finish with a final report: what you changed (file list), the exact test commands you ran and their result counts, any deviation from the brief and why, and what you could not do.

# Brief: the help text of `c3` says what the program is today

## Objective
`c3 --help` still describes the program as a port in progress. Change the user-visible help text in
ONE source file and add ONE small test file. No behaviour changes except the message of `c3 panel`.

## Files you may change
- `crates/c3-cli/src/main.rs`
- `crates/c3-cli/tests/help_text.rs` (new)

Nothing else. Do not touch the CHANGELOG, the README, or any other crate.

## What to do in `crates/c3-cli/src/main.rs`
1. The `about` string becomes exactly:
   `C3 — AI models from other labs for your coding assistant: reviewers, panels and workers`
2. The module comment at the top (`//!` lines): keep the second paragraph's description of what a
   consultation is, drop the paragraph about the Rust rewrite, parity and milestones, and say in one
   sentence that C3 is the further development of the PowerShell plugin `codex-consult`
   (github.com/xelth-com/claude-codex-consult) and that the design is in `docs/DESIGN.md`. Add that a
   roster model can also work as a coding worker (`c3 work`).
3. In the doc comments of the `Commands` enum (they ARE the help lines): remove every
   "(milestone N)" and "(wave N)", keep the rest of each sentence and its full stop.
   `Router`: "Routing: the score table of the next draw, ledger replay, priors and a simulation."
   `Work`: "Run a roster model as a coding worker, also isolated with apply and revert (docs/work-mode.md)."
4. `c3 panel` is a stub that prints "not implemented yet (milestone 4)". Panels exist since long ago as
   `c3 consult --panel`. Keep the subcommand, its exit code 2 and its place in the run guard, but:
   - its help line becomes: "Not a command of its own: run a panel with `c3 consult --panel`."
   - running it prints on stderr: "c3 panel: run a panel with `c3 consult --panel` (see `c3 consult --help`)"
   - remove the helper `stub` when nothing uses it any more.

## The test `crates/c3-cli/tests/help_text.rs`
Run the built binary (`env!("CARGO_BIN_EXE_c3")`, as the neighbouring tests do - read
`crates/c3-cli/tests/delegation_rule.rs` for the pattern) and assert:
- `c3 --help` exits 0, contains the new about sentence, and contains neither "milestone" nor "(wave"
  nor "claude-codex-consult";
- `c3 panel` exits 2 and its stderr contains "c3 consult --panel" and not "not implemented".
Set `C3_CHILD` absent for the child (`env_remove("C3_CHILD")`, `env_remove("C3_CHILD_ROLE")`): you run
inside a C3 worker, and the run guard would refuse the command otherwise.

## Verify (always with `-j 2`, one cargo command at a time)
- `cargo fmt --all -- --check`
- `cargo test -p c3-cli --test help_text -j 2`
- `cargo clippy -p c3-cli --all-targets -j 2 -- -D warnings`

## Report
Files changed, the commands you ran with their result, anything you could not do.
