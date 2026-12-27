# Handoff 50 - Claude: the votes client (C3) - the closure pass on the code of R43-R47

Date: 2026-12-21. New thread. Your decision pass (`handoffs/49-codex-council-decision.md`) held on four words of the council's rules; the
one erratum fixed them and froze R43-R47: `.collab/votes-b/state.md`, the section "the decision pass on the council's rules ... the
erratum", with the operator's decision on the consent cell. The rules are not read again. The patch with this brief (`b57d70b..HEAD`) is
their code; brief 48 (`handoffs/48-claude-council-decision.md`) lists the instances each rule must close.

## What is asked

1. Does the code keep R43-R47? A counterexample is a sequence through the client's behaviour (K1-K23 and what `forget-me` owes by brief 38,
   R47) that breaks one of them.
2. Each instance of brief 48 and F49-1..4: closed, or the path that still shows it.

By H1-H4 a defect of a test, a vector or a "shown" line is a note; a sentence that could be put better is a note; a HOLD names its falsifier.

## Judgement calls made in the code (accept or name the rule they break)

- a clause names its message by the full 64-hex file name;
- finishing a recorded cleanup whose record is gone ends with exit 1;
- a remote deletion that meets a confirmed record of the same instance is refused;
- a reference typed - or stored here - while a local-only cleanup is on record takes the operator's path (the intake is asked first);
- C2 skips a queued file that is no message beside an `.ok` that is a message (the sender removes it, K5);
- the `forget-me` question keeps its words ("the intake keeps...") - they describe the request, not a result;
- with no key every folder under `arena-msg/` is removed whole, as row C0 of the contract says; R44's pair is applied to the files of the
  active key's folder, not to a folder that goes (F26-2 of `votes-b-delta`);
- "what a lost key sent stays at the hub" is asked for by the contract (row C4; "Not promised" 2 for `--sent`), and R46 allows nothing about
  what the hub holds. Both are kept by "stays at the hub as it is: C3 cannot delete it", true whatever the hub holds (F26-1 there).

## Known limits

- The vectors' generator for R44 was extended by the hand that wrote the code: there the vectors are not independent; the model's adapter
  (`crates/c3-votes/tests/votes_model/client.rs`) is the independent witness, and it checks single steps, not sequences.
- R13, R23, R15, R38, R39 and the rubs named in brief 45 stand as they were.
- The one hold of R43 now covers the listing: past about 2000 message files another run's 2 s wait for `arena.key.lock` can run out; that
  step fails and is said (K4).
- The page's K9 still has the words from before R44; the ruling is the later text and wins. The page was not opened in this round.

## What has been run

- Two readers of the code of R43-R47 (d504a0f, effort max; `.collab/votes-b-delta/handoffs/25`, `26`): GLM-5.4 ACCEPT with two minor findings
  and five notes, Mistral 5 Flash HOLD on the lost-key sentences above, with one minor and two notes. True and fixed since: F25-1, F25-2,
  F25-5, F25-6, F26-1, F26-4. Left, with the reason in `findings.json`: F25-3, F25-4, F25-7, F26-2, F26-3.
- Locally (Windows): every test of brief 48's instances failed on b57d70b (F04-6 passed before) and passes now; c3-votes-client plain and
  with all features; c3-votes with the exhaustive search (11 searches, ok); c3 lib filters 124, `tests/telemetry` 56, `arena_votes` 13,
  `notspooled_parity` 21, `telemetry_parity` 14; both clippy commands with `-D warnings`; fmt. The CI
  of d504a0f was red on Linux in one test: a path under a file that is no folder read as unreadable there, as absent on Windows; it is absent
  now, and C2 says a snapshot it withholds beside an unreadable file. The CI of 2ccf59c is green
  on all four jobs (run 50704083968).
- A live turn with a binary of 2ccf59c, the code as it stands (2026-12-21, 01:56-02:00), real reviewers, the real intake and hub: the notice
  on the first run, a panel of two, an event delivered, five votes sent with one clause each, acknowledged, and deleted by
  `c3 arena --forget`; a second one found no key. The same turn passed on d504a0f (00:51-00:54, six votes).

## Verdict wanted

ACCEPT or HOLD of the client against R43-R47, then the findings, the gravest first.
