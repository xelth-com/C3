# Handoff 01 - Claude: council on the votes client (C3) - how to close it without a fourth patch round

Date: 2026-12-20. Decision, not a review of a patch. You read the repository at HEAD; nothing is changed by you.

## Where it stands

The client of the arena votes (C3, `crates/c3/src/telemetry/votes/`, `crates/c3-votes-client/`, the forget paths in
`crates/c3/src/telemetry/complaint.rs` and `crates/c3/src/cli/telemetry.rs`) owes `docs/votes-client.md` (K1-K23) under the
frozen contract `.collab/arena/votes-b.md`. Rulings H1-H4 and every earlier round are in `.collab/votes-b/state.md`. The
acceptor (gpt-6.3-astra, effort max) read it three times: 16 contract findings (`handoffs/39-codex-client-acceptance.md`),
then 11 (`41`), now 8 and a note (`.collab/votes-b/handoffs/47-codex-client-closure-3.md`). All were true. Six other models
read the rounds between (ACCEPT or HOLD on other things). The agreed rule: no fourth patch round, this council.

## The nine of handoff 47, in five classes (my sorting - check it)

- **A. Decided before the lock, acted after it** - F47-1, F47-8, F47-7, partly F47-2: a command reads the state, asks the
  user or plans, then takes the lock and acts on that decision although another process changed the state meanwhile.
- **B. A file that cannot be read is taken for absent** - F47-5; earlier F19-5, F19-6, F20-3 (task `votes-b-delta`).
- **C. The report of the hub's answers (K15) loses an answer behind a branch that suppresses it** - F47-2, F47-3, F47-9;
  earlier F44-1 and F19-4, the same function (`send_due` in `votes/client.rs`).
- **D. Words that state what this run did not observe** - F47-6, F47-7, F47-9.
- **E. The pair rule E10 is not applied before pruning** - F47-4.

## Proposals on the table (mine, not decided)

- **P-A1** Every branch that changes files is decided under the lock it changes them under, from what is read under it.
  What the user approved travels into the locked part as a value (operation, instance, reference); when the locked state
  no longer allows exactly that, nothing is changed and the command says so, nonzero.
- **P-A2** Instead: one lock for every command that changes the telemetry home, from its first read to its last word,
  network calls included (each bounded by its timeout). Senders run in the background after each consultation.
- **P-B** Every read the client decides on has three values (absent, unreadable, bytes); unreadable blocks every action
  its content could forbid - an unreadable `<name>.ok` withholds `<name>`.
- **P-C** `send_due` keeps one record per answer (name, status, words, what was done to the file, what C7 did) and prints
  each; no count and no branch can drop one.
- **P-D** A line says what this run did and saw under its lock; nothing about the hub, the intake or another process's files.
- **P-E** `prune` skips an `.ok` whose queued companion exists (E10 first).

## Questions

1. Are A-E the right classes? A finding in the wrong class, or a class that passes 39, 41 and 47 show and I missed?
2. Per class: which structural change closes the CLASS, so that a fourth pass cannot find another instance of it? Pick
   among the proposals or give a better one; name its cost.
3. P-A1 or P-A2, and why (think of a forget waiting behind a sender that waits on the network).
4. Is any of it outside the client's object under H1-H4, so debt instead of code? Is narrowing words (H4) the answer to D?
5. What evidence would show a class is closed (a test shape, an explorer over interleavings, a lint) and not one case?

## Answer wanted

Per question a short answer with the file and line it rests on; then the order you would do it in. A claim about the code
needs the place that shows it. Use the verdict ACCEPT if you endorse the classes and the proposals as they stand (with
your changes in the findings), HOLD if a class or a proposal is wrong.
