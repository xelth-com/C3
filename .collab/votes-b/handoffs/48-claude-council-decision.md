# Handoff 48 - Claude: the votes client (C3) - the council's decision, for the acceptor's decision pass

Date: 2026-12-20. New thread. A decision pass: you accept or refuse the RULES and the shape of the code below before any
code is written. Your third pass on the client (`handoffs/47-codex-client-closure-3.md`) found 8 contract findings after 16
(`39`) and 11 (`41`). By the agreed stopping rule a council followed instead of a fourth patch round: brief
`.collab/votes-b-council/handoffs/01-claude-council.md`, answers `02`-`07` there (GLM-5.4, Muse, MiniMax-M4, DeepSeek-Flash,
Mistral 5 Flash, Gemini Carbon; Grok's plan was out of credit). Rulings H1-H4 and R11-R42 are in `.collab/votes-b/state.md`.
Finding ids below are of task `votes-b-council` (F02-x is GLM's, F07-x Carbon's) unless they start with F47, F44, F41, F39.

## Rejected

One lock over a whole command, network included (P-A2): all six against - §4 ("never across a request"), K3, K12, K13, R13.
No lock is held across a request or a prompt. Nothing here changes the frozen text.

## R43 - a decision and its act share one hold (class A)

Every act on a file (write, rename, remove) is decided from reads taken in the same hold of the lock it acts under. A read
taken before that hold, before a request or before a prompt shapes a question or a line, never an act. What the user
approved travels as a value - the operation (asking the intake with a reference; local only; finishing a recorded cleanup),
the instance, the reference, the record's `since` - to every locked part that acts on it, across C4; when what is read there
does not allow exactly that, nothing is changed, the command says so and ends nonzero. Code shape:
(a) C0's local phase - key read, listing, removals, reading the due payloads - in one hold of `arena.key.lock`, released
before the first request (F07-3: a sender with a stale key read removes the folder of a key made meanwhile; F04-2: a sender
removes the file C2 is writing); (b) C2 decides `c2_write` on a key read inside its hold (F02-6); (c) `forget_inner` takes an
`Approved` value: the local-only branch needs "local", another instance under the locks is refused (F47-1, F47-8, F02-4);
(d) a value used to act - time left, too - is read after the blocking step (F04-6; earlier F39-6, F41-7).
Not a defect: between C0's hold and a POST another process may put a file back; G7 says that may send a message twice, so no
check before the POST is owed.

## R44 - nothing unread is taken for absent or for whole (classes B and E are one)

A decision on a message file reads a slot of four values from its content in the hold: absent, unreadable, no message (bytes
that do not decode), message. The pair `<name>`/`<name>.ok` is resolved by NAME over the listing: an `.ok` in any state but
absent stands for the pair - while it cannot be read it withholds the queued copy from sending and from removal (E10, K5) -
and an `.ok` is never pruned while a file named `<name>` is listed in any state (E10 before K6). Only an `.ok` that is a
message acknowledges. A deletion record that cannot be read or parsed is unreadable, never absent: nothing is written over it
and nothing removed. Code shape: a pure slot and folder index in `c3-votes-client`, used by `file_now` (metadata only today,
F07-1), `c0`, `prune`, `c2_write` and `on_answer`; `messages_of` leaves the decision path (F47-4, F47-5, F02-2); one
three-valued read of `forget-pending.json` at every decision site, the two `InvalidData => None` exceptions removed (F07-2,
F02-8). Earlier instances: F19-5, F19-6, F20-3 (task `votes-b-delta`).

## R45 - every answer has its clause (class C)

The sender makes one record per answer before any branch - name, status, the hub's words, what was done to the file, what C7
or C5 did - and the run's one line (K15, §7: one line per run, unchanged) holds one clause per record. No counter replaces a
record, nothing merges equal words (`name_once`), nothing drops a clause by its tail (`end`), and a `410` whose C7 has
nothing to do has its clause (F47-2, F47-3; earlier F44-1, F19-4, F41-6). "One line per answer" (F06-7) is not taken.

## R46 - a line says what this run received, did and read (class D; H4: words narrowed, none added)

In the past tense: the answer received, what this run did, what it read under its lock. A sentence about a file's present
state comes from a read under the lock taken for that sentence, or is not said; nothing about what the hub or the intake
holds beyond the answer received (F47-6, F47-7, F47-9, F02-5 with three sentences, F02-9).

Listed and closed already: an answer taken for whole (F39-1, F41-1, F41-3, F41-4) - one reader, `whole_body` (F04-5).

## R47 - scope (H1)

The object is K1-K23. F47-6, F47-8, F02-4, F02-5 (b), F02-8 and F07-2 lie in the telemetry deletion, not in the votes;
`forget-me` runs through the same `forget_inner`, so they are fixed in this round by R43 and R44, with tests, but a finding
there is no counterexample to the client. F47-1 reaches it through `forget-me` and stays in. One cell is the operator's (a
consent question, open): an approved remote deletion meets an interrupted local-only cleanup of the same instance (F02-10).
Recommended to him: send the DELETE first, then finish the cleanup; until he answers, it is refused with nothing changed.

## Evidence (instruments, H1 notes)

The model's comparison gains failed reads, E10 pairs and `prune` (state.md lists them as not compared), each with a planted
spoil (F05-7, F06-3); a permutation test of answers and injected file failures where the clauses equal the answers received
(F04-7); a test at each hold boundary (C0, C2, forget) with a second process acting between read and act; the tests that pin
the old words are rewritten (F06-6).

## Asked

1. Do R43-R46 close the classes of your passes 39, 41 and 47? Name a finding of them that none covers.
2. Does a rule promise more than the frozen text or K1-K23 (H4), or contradict them?
3. Is R47's scope right?

Verdict: ACCEPT (the rules and shapes as they stand) or HOLD with the rule that is wrong and its falsifier. No code is asked about.
