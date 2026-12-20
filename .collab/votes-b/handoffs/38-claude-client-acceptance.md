# Handoff 38 - Claude: the votes client (C3) - acceptance of the client's behaviour, decision pass

Date: 2026-12-20. New thread. You accepted the crate `c3-votes` and the hub. This is the last of the three objects:
what `c3` itself does. The contract `.collab/arena/votes-b.md` is FROZEN. One decision pass, one closure pass.

## What is accepted

The object is **the client's behaviour: the running `c3` keeps K1-K23** of `docs/votes-client.md` - the code in
`crates/c3-votes-client/src`, `crates/c3/src/telemetry/votes/` (`mod`, `client`, `files`, `names`, `wire`), its hooks
(`consult/orchestrate/mod.rs`, `consult/orchestrate/member.rs`, `consult/detach.rs`, `panel/run.rs`,
`findings_tool/mod.rs`, `arena.rs`, `cli/arena.rs`, `cli/telemetry.rs`, `telemetry/complaint.rs`), and stage 1 in `c3-core`
(`arena.rs`, `findings.rs`) as far as a snapshot or the local table depends on it.

Instruments, not the object: the vectors and their generator, the model and its adapter (`crates/c3-votes/tests/`), the
tests of the edge, the CI job, "What has been run". A defect there is a note. If a sentence of K1-K23 is true
only because an instrument holds, say which: that is a finding against the client.

Rulings H1-H4 and R1-R39 are in `.collab/votes-b/state.md`. Outside this pass: `consult/effort.rs` and the time limits
(another change on the same branch, read by MiniMax, task `max-effort`).

## Known rubs, named so that they are not found

- **R13** against row C0 ("C3 for every due message"): the sender runs inside the process, stops at the first no-answer,
  `503` or `429`, and after 10 seconds in all. To the hub that is a sender that died ("Not promised" 10).
- **R23** against row C6: this client has no GitHub command at all, where the row says "refused, with the reason".
- **R15** against section 1's `allowed` (three conditions): a child run, a reviewer's worktree and the plugin's spelling are in
  effect a fourth. It only withholds, but a reply of such a run stays without a mark for good, so its case never counts with
  players. The same holds for a consultation whose read at its end failed (K4). Both are on the page under "Not promised".
- **R38**: the local table counts a stored link that no event names (builds before 0.2.24); the votes do not.
- **R39**: the background of `c3 consult --detach` is the run its starter asked for; the run that showed the notice makes no
  vote, not even there.
- The model reads the key state without failures; failed reads are covered by `rows.json` and the edge's tests only.
- A sender reads every message file here; 1000 files cost 0.9 s at the first reading, 5000 cost 8 s of its 10 (F35-6).
- Two `c3` at once: what one queues while the other clears a lost key's folder can go with it and is made again later (F35-4,
  F36-2). A key made after `c3 arena --forget` took its last read stays: nothing was signed with it (F36-1).

## What has been run

- `c3-votes-client`: 14 accepted and 73 own cases, 31 key files, 467 rows, written from the text without reading the code.
- Two readings of the page and the pure crate (GLM: ACCEPT; Muse: HOLD on one sentence): no counterexample, six findings on
  words, answered by narrowing.
- Three readings of the edge at full effort (GLM: ACCEPT, Muse: ACCEPT, Mistral 5 Flash: HOLD on one README sentence): no
  counterexample in the behaviour, 16 findings, each answered in `.collab/votes-b/findings.json` (F35-F37).
- The model: on every client transition of eleven exhaustive searches (about 12.8 million states) the crate's row gives what
  the model's own rule gives; 44 named results, each reached; 19 planted changes, each found.
- The edge: 40 tests on a real file system with planted failures at every file change; 11 tests of the binary against a
  loopback hub that runs the accepted crate (request counts, the bound on a silent hub, the notice, the background runs).
- One live turn of the candidate with a home of its own, real reviewers and the real hub (2026-12-20): the first run showed
  the notice and left no mark; a panel of two in the background marked both replies; five decisions queued five messages, due
  in 16 to 23 hours; made due by hand, `c3 arena` sent all five in 2 s and the hub acknowledged each; `c3 arena --forget`
  was confirmed ("1 case") and left no key and no message, and a second one said there is no key here.
- CI on fdb007e, the code of this pass (run 50627393091): the votes job and the default features on Ubuntu green; the index job and
  Windows were still running when this was written. 3bdacdb, the edge before the readings, was green on all four.

## What this pass is asked

1. **The client.** Is there a sequence - runs, panels, decisions, a crash between two file steps, a second process, files put
   back, an answer of the hub - in which the running client signs with a key it may not use, sends something other than the
   three forms, loses a deletion the user asked for, reports a deletion that did not happen, sends from a run that is not
   allowed, or breaks a sentence of K1-K23? That is a C, and it alone holds. Give the sequence and the falsifier.
2. **Consent and words.** Does the notice, `c3 arena --sent`, `c3 arena --forget` or `c3 forget-me` say something the code
   does not keep, or leave out something that leaves the machine? That is a C too.
3. **Notes.** Anything else, shortest first. The items of "Not promised" are not findings.

## Verdict wanted

ACCEPT or HOLD of the client's behaviour, with the count of C; then the notes.
