# Brief: a page before the code - the deletion as one table, and a closed set of lines

Four acceptance passes of C3's release 0.2.25 found 46 true defects in the client; 12 in the deletion of events and complaints and 20 in sentences.
A council said why: the choice "what may be deleted" is made in four places, and any function prints free words. The decision
(`.collab/votes-b-council/handoffs/15-claude-council-2-decision.md`, D1-D5) puts one pure table and one closed set of lines in their place. No code
is written yet. **The object is the page `.collab/votes-b/deletion.md`** (sections 1-8). Its model and search is `.collab/votes-b/tools/deletion_model.py`
(3707 states, a million commands, seven planted faults found; 6 s with `python -X utf8`).

## Read
- the page, whole; the model where a row or step is not clear;
- the frozen contract of the votes, `.collab/arena/votes-b.md`: rows C0, C2-C7 (what the sender, C2 and C4 do; the page only gives them lines);
- today's code, as the list of what can happen: `crates/c3/src/telemetry/votes/client.rs` (C2, the sender, C4), `crates/c3/src/telemetry/complaint.rs`
  (the deletion), `crates/c3/src/telemetry/spool.rs` 690-740 (the flush), `crates/c3/src/cli/telemetry.rs` 143-260 (`forget-me`).

## Decided already - not to be argued again
- The operator's boundary (section 8), and that a reference met by an interrupted local-only cleanup asks the intake first (rows 6, 8).
- D2 said "a file gone by the approved cleanup itself is progress". The page is stricter: any difference is refused, the command is given again.
- The intake stays as it is; the way out (section 5) is what ends a deletion it answers with 404 for ever.

## Answer these four questions, nothing else
1. **A state or an order** the actors of section 6 reach for which the table, the way out or the cleanup does harm, is silent, or contradicts itself.
   Name R, S, P, I, the command, and what goes wrong.
2. **An outcome without a line, or a line that says more than it carries.** Walk every outcome of C2, the sender, C4 and the deletion in today's code:
   which has no variant in section 7? Which variant could be printed when it is false?
3. **Page against model:** a place where the model does something else than the page says, or a property it checks more weakly than section 6 words it.
4. **What can go** without loss: a row, a step, a variant, a word.

A finding needs its case (state, order, sentence). Severity: blocker = data of the user's or of another instance is lost or sent wrongly, or a line is
false; major = the page cannot be implemented as written; minor/note = the rest. `ACCEPT` when 1 and 2 are empty. Do not propose new features or new
promises. One page.
