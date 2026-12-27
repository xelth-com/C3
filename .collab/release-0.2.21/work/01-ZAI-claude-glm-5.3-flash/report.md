All green. Final report:

## Report

**Files changed**
- `crates/c3-cli/src/main.rs` — new `about` string ("C3 — AI models from other labs for your coding assistant: reviewers, panels and workers"); module `//!` comment rewritten (consultation paragraph kept, Rust-rewrite/parity/milestones paragraph replaced by one sentence naming the plugin origin `github.com/xelth-com/claude-codex-consult` and `docs/DESIGN.md`, plus the `c3 work` worker sentence); all `(milestone N)` / `(wave N)` markers removed from the `Commands` doc comments with the sentences and full stops kept; `Router` and `Work` help lines exactly as briefed; `panel` help line is now "Not a command of its own: run a panel with `c3 consult --panel`."; running `c3 panel` prints the briefed stderr line and keeps exit code 2 and its `ChildGate::Refused("c3 panel")` entry; the `stub` helper deleted (nothing used it any more).
- `crates/c3-cli/tests/help_text.rs` (new) — two tests via `env!("CARGO_BIN_EXE_c3")` with `C3_CHILD`/`C3_CHILD_ROLE` removed: `--help` exits 0, contains the new about sentence, contains no "milestone"/"(wave"/"claude-codex-consult"; `c3 panel` exits 2, stderr contains "c3 consult --panel", no "not implemented".

**Commands run and results**
1. `cargo fmt --all -- --check` — clean (no output).
2. `cargo test -p c3-cli --test help_text -j 2` — **2 passed, 0 failed** (after one fix, see below).
3. `cargo fmt --all -- --check && cargo clippy -p c3-cli --all-targets -j 2 -- -D warnings` — both clean (clippy finished with no warnings).

**Deviation from the brief**
The brief anticipated only the `C3_CHILD` env-var refusal. On the first run, `c3 panel` was additionally refused with exit code 1 because the run guard also detects the *working directory*: this worktree itself is a throwaway `c3 work` worktree (`throwaway_worktree_of`), so `env_remove` alone was not enough. The test now runs the `c3 panel` child from a fresh plain temp directory (same scratch-dir pattern the neighbouring `delegation_rule.rs` uses), while still removing the two env vars as briefed. No production code was changed for this.

**Could not do**
Nothing else outstanding; all three brief verification commands pass.