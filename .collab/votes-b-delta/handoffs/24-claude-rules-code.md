# Handoff 24 - Claude: the votes client (C3) - the code of the frozen rules R43-R47

Date: 2026-12-21. New thread. The rules are FROZEN: `.collab/votes-b/state.md`, last section "the decision pass on the council's rules
... the erratum" (R43-R47 and the operator's decision). The instances each rule must close, with their reproductions, are listed in
`.collab/votes-b/handoffs/48-claude-council-decision.md`; the findings are in `.collab/votes-b/handoffs/47-codex-client-closure-3.md`
and `.collab/votes-b-council/handoffs/02`-`07`. The patch with this brief (`b57d70b..HEAD`) is the code of those rules.

## What is asked

1. Does the code keep R43-R47? For each rule, a path where it does not - with the sequence that leads there.
2. A NEW instance of the five classes (decided before the lock; unread taken for absent; an answer without its clause; words beyond what
   was received, done and read; the pair before prune) that the patch brings or leaves.
3. The judgement calls made in the code - accept or name the rule they break:
   - a clause names its message by the full 64-hex file name;
   - finishing a recorded cleanup whose record is gone ends with exit 1;
   - a remote deletion that meets a confirmed record of the same instance is refused;
   - a reference typed while a local-only cleanup is on record takes the operator's path (the intake is asked first);
   - C2 skips a queued file that is no message beside an `.ok` that is a message (the sender removes it, K5);
   - the `forget-me` question keeps its words ("the intake keeps...") - they describe the request, not a result.

A finding needs the sequence that leads to it and the rule it breaks. A sentence that could be put better is a note.

## Verdict wanted

ACCEPT or HOLD of the patch against R43-R47, then the findings, the gravest first.
