# Closure: the findings on "a run's writes bound to directory handles"

The first reading was of `5e877d3`; the answers are `f6a2468` and `281c424`, both in the commit checked out here. Your findings then: (major) a
panel member's first record write went by path (`consult/orchestrate/member.rs`); (minor) the claim handle still open when a failed checkout
is removed on Windows (`engines/worktree.rs`); (minor) commands that are not a run and a linked `handoffs/`; (note) git's repository variables
in `checkout_in`; (note) the guard's blind spots. A second reviewer added: linked files below a held directory (now said in the CHANGELOG) and
`..` resolved by text (now said in the module doc).

Read `git diff 5e877d3 281c424 -- crates CHANGELOG.md` and the code around it. For each: closed, or not, with file and line. Did a fix bring
something new? ACCEPT when all are closed. No builds, no tests.
