# Diff review: a run's writes bound to directory handles

Object: the diff of commit 5e877d3 (checked out here) against 71a945f. Main files: `crates/c3-core/src/run_fs.rs` (new),
`crates/c3-core/src/store.rs`, `crates/c3/src/state_dir.rs`, `crates/c3/src/work/isolate.rs`,
`crates/c3/src/engines/worktree.rs`, `crates/c3/src/consult/`, `crates/c3-cli/tests/run_dirs_swap.rs`.

What is promised, and nothing more: the entry `[Unreleased]` of CHANGELOG.md. A record C3 writes lands in the directory
the run's start checked, or the write fails with one line naming the path. The out-of-scope list there is decided;
a finding inside it is a note at most.

Please check:
1. A writer of a run's records that still goes by path and is not in the guard test's exception list, or an exception
   whose reason is wrong (`crates/c3/src/state_dir/tests.rs`).
2. The registry: lookup of a path below a held directory (prefixes, `..`, relative against absolute, two runs in one
   process, nested holds), when a handle is dropped, a handle kept too long, and threads.
3. The atomic publish (temporary file, rename, sync) through handles: same durability and same behaviour on failure as
   before. Locks: is the lock still one lock for all processes?
4. Windows: code compiled only in CI. Read it for errors: sharing modes of a held directory handle against a rename or
   removal C3 does itself, for example removing a worktree or moving `.eck` to `.c3`.
5. `git worktree add --no-checkout` and the checkout afterwards: sparse checkout, LFS or filters, hooks, submodules, a
   failure between the two steps (is the half-made worktree cleaned up?), index state.
6. Something that worked before for an ordinary user and is refused now, beyond what the changelog names.

Give per finding: file and line, a concrete sequence that shows it, the smallest fix. Style is not wanted.
HOLD only for a defect that makes a promise false or breaks an ordinary run. Do not run builds or tests: the machine
is shared and the author ran them on Linux.
