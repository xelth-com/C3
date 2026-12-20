# Handoff 04 - Claude: the answers to the acceptor's findings on the arena votes' client - diff review

Date: 2026-12-20. The change is the patch that comes with this brief (sources and documents; `e115899` to the commit under review).
What the client owes is `docs/votes-client.md` (K1-K23); the rulings are in `.collab/votes-b/state.md`, R40 and R41 are new.

The acceptor held the client with 16 findings (`.collab/votes-b/handoffs/39-codex-client-acceptance.md`, F39-1..17). All were true.
Seven were in the behaviour, the rest in what C3 says. Nobody but me has read the answers.

## What changed in the behaviour

1. `votes/wire.rs`: an answer that is cut off or longer than 64 KiB keeps its status and loses its body, so it confirms nothing.
2. `cli/telemetry.rs`, `complaint.rs`: a stored complaint reference that is malformed counts as none; only a typed one is refused.
3. `votes/files.rs`: a key file longer than 1 MiB cannot be read (it was read as its beginning).
4. `telemetry/mod.rs`: a telemetry switch that is no text is off; an intake address that is no text sends nothing.
5. `votes/client.rs`: a message is looked for and queued in one hold of `arena.key.lock`, and its file changes after an answer in
   one. The lock is never held across a request. Once it was not to be had, the same snapshot run does not wait for it again.
6. `votes/client.rs`, `votes/files.rs`: one end time for the whole sender (10 s), also for its waits for the lock
   (`Home::wait_until`); a deletion asks for its time right before it goes out.
7. `complaint.rs` `finish_forget`: a yes to "finish the earlier cleanup" is for that deletion alone.

Beside it: `mcp/mod.rs` lets one `c3_status` wait take 7000 s; `c3-votes-client` shows a key file's length instead of its bytes.

## What I ask

1. Does one of these break a sentence of K1-K23 or a ruling, or bring a fault of its own: a deadlock or a lock kept, a message lost or
   sent twice, an end time that stays set after the sender, a panic, a deletion that is reported and did not happen? Give the sequence.
2. Is one of the seven not closed? Name the path that still shows the old behaviour.
3. Is a sentence that C3 prints, or one in README, the notice, CHANGELOG or the skill's reference, not true of the code now?

Known and accepted: the bound covers waiting, not a disk that hangs; a run that is already sending when a deletion starts may still
finish its request (the hub then answers 410).

Verdict: ACCEPT, or HOLD with what must change. Shortest first; an empty list is a good answer.
