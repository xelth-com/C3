# Handoff 01 - Claude: the last changes to the arena votes' client - diff review

Date: 2026-12-20. Read `.collab/votes-b-delta/handoffs/01-delta.patch` (3bdacdb..fdb007e, sources and documents only); the tree is at
fdb007e. What the client owes is `docs/votes-client.md` (K1-K23); the rulings are in `.collab/votes-b/state.md`.

Three reviewers read the client before these changes. The patch holds my answers to them, plus the parts of another change that
touch the same files (reviewers think at `max` by default; that one was read too). Nobody has read the answers yet.

## What changed in the votes

1. `wire.rs`: the hub's name is looked up on a thread, within the bound of a step; a step is 3 s, or half of what is left if that
   is less (address first, then connection). The whole sender keeps its 10 s (R13).
2. `files.rs`, `client.rs`: `sender_lock()` returns why the lock cannot be taken, and the sender says it. Held elsewhere stays silent.
3. `client.rs`: a folder of tasks that cannot be read is counted as "could not be read"; one that is not there is not.
4. `client.rs`: `c3 arena --forget` and `c3 forget-me` name the message files a lost key left.
5. `client.rs`: `c3 arena`, `c3 arena --sent` and `c3 telemetry --status` say when the key names another intake than C3 is set to.
6. `client.rs`: the sender's line of a deletion carries the sentence on the hub's backups.
7. `detached.rs`, `panel/run.rs`, `secondary.rs`, `mcp/mod.rs`: the turn after a refused tool may take 900 s instead of 300 s, both guards
   count it, and the MCP server waits two hours for a consultation.
8. README, the notice, the changelog, the skill's reference: words.

## What I ask

1. Does one of the changes break a sentence of K1-K23 or a ruling, or bring a fault of its own (a hang, a panic, a line that is
   wrong, a lock kept, a thread that holds the process)? Give the sequence.
2. Is a sentence in README, notice, changelog or reference not true of the code as it is now?
3. Is there a limit that still counts 300 s for the turn after a refused tool, or one hour for the MCP server?

Verdict: ACCEPT, or HOLD with what must change. Shortest first; an empty list is a good answer.
