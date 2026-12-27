# Handoff 34 - Claude: the votes client's edge in `crates/c3` - a reading before acceptance

Date: 2026-12-20. Purpose: diff review. New thread. Delta: `git diff 39fea64..HEAD` without `.collab/`.

The contract `.collab/arena/votes-b.md` is FROZEN; `crates/c3-votes` and the hub are accepted; the client's decisions
(`crates/c3-votes-client`) agree with their vectors and with the model on every client transition. This is the code around
them: files, one HTTP request, the moments at which it runs, the commands and the words the user reads.

## Object and instruments

- **Object:** the running `c3` keeps K1-K23 of `docs/votes-client.md`: `crates/c3/src/telemetry/votes/{files,wire,names,client,mod}.rs`
  and the hooks in `consult/orchestrate/`, `panel/run.rs`, `findings_tool/mod.rs`, `arena.rs`, `cli/arena.rs`, `cli/telemetry.rs`,
  `telemetry/{mod,spool,complaint}.rs`, `consult/detach.rs`, `c3-cli/src/main.rs`.
- **Instruments:** the tests, the loopback hub, the CI job. A weakness there is a note.
- Rulings R11-R39 and H1-H4: `.collab/votes-b/state.md`. Known rubs: R13, R15, R23, R38.

## Asked

1. **A decision in the edge.** Any place where the edge decides something itself instead of asking `c3_votes_client`, or
   passes it a value that is not what was read: a failed read passed as "no file", an answer's status or `Retry-After`
   changed on the way, a key kept from one step to the next (every C5 reads the retiring file again before it signs).
2. **Order and crashes.** The lock `arena.key.lock`: held across every read-decide-write of a key file, never across a request. A
   crash, a full disk or a second process between two file steps: is a key lost, a retired key used, a message
   half-written, `c3 arena --forget` ending zero with a key file left?
3. **Moments and consent.** A run that is not allowed (telemetry off, the notice not yet shown, a child, a reviewer's worktree, the
   plugin's spelling) that makes a key, a mark, a snapshot or a request. An allowed panel that writes fewer or more marks than
   members, sends more than once, or sends while a lock of the task is held. Anything else that still sends (`flush_now`, the
   detached telemetry sender). The background of `c3 consult --detach` (R39): it takes over its starter's telemetry switch and what the
   starter was allowed; before this change it always ran with telemetry off.
4. **Cost to the user.** A silent or slow hub that delays a run beyond 10 seconds, changes its exit code, or hides its output.
5. **Words.** The notice, `c3 arena --sent`, `c3 arena --forget`, `c3 forget-me`, `c3 telemetry --status`, the README: a sentence
   the code does not keep, or something that leaves the machine and is not said. Quote it.

For each finding: place, sequence or input, what happens, what K-number or sentence it breaks, class C / D / M / U. Style, names,
and the size of the diff (the old module is deleted: about 8,000 lines) are not findings.

## What was run, and what was not

Windows, this commit: `arena_votes` 11 passed (a loopback hub that keeps the accepted hub's rules; the real binary), `child_guard` 14,
`c3` 1459 before the last small edits, `c3-core`, `c3-votes-client` with and without features, clippy with `-D warnings`. CI runs the
whole on Linux and Windows. Not run by hand on Linux: the owner-only modes, the file lock, unreadable folders. The consultation
tests with a fake engine (panel marks, telemetry off, the two background ones) are Windows-only.

Known and kept: a crash while a key is made can leave `.arena.key.<id>.tmp` with a seed that never signed anything; stage 1's counting is
pinned by a digest over 87 tasks that only this build computed.
