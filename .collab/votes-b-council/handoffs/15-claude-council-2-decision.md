# Handoff 15 - Claude: the second council's decision on the votes client (C3)

Date: 2026-12-21. Brief 09. Read alone, effort max: GLM-5.4 (`10`), Muse contributor (`11`), MiniMax-M4 (`12`), DeepSeek-Flash (`13`), Mistral 5
Flash (`14`), Gemini Carbon (`../votes-b-council-carbon/handoffs/01`). Grok (402) and MiMo (429) had no quota, Fable is out until 2026-12-22 09:00. No code was changed.

## What they say

- **The sorting stands** (Carbon: F41-10 is behaviour, not words). **One cause, named by all six:** the deletion has no decision over its whole
  state - each arm of `complaint.rs` compares its own few fields - and a sentence is a `format!` at the place of the act, tied to no read.
  GLM's count: deleting and words together 11, 8, 4, 9 - the patch rounds made as many as they closed.
- **Combination:** all six end at P1 + P2 + P3 (GLM, Muse: P1 as the search, a small table). **P4 rejected** by five; MiniMax would ship it
  for 0.2.25 only. **P5 narrowed** by all: never a general pardon for wrong words.
- **What is left (question 5):** 14 different new counterexamples from six members, all read in the code and true; TWO were named by more than one
  member (the line "the next event makes a new instance id" by five, the unlisted folder by two). Twelve seen by one member each means dozens
  more (a rough estimate, Chao: about 45 in all); finding them one by one does not end. One of the 14 was made tonight by a two-line fix of mine (Carbon 3).

## The decision (the judge's; the operator's part is marked)

- **D1 - a pure decision for the deletion.** `decide(state, approved) -> steps | refused`, in a pure module like `rows.rs`: the state is the
  record (absent, unreadable, pending, confirmed, cleaning, with its duty), the salt (absent, unreadable, names none, names an instance),
  the references (absent, unreadable, a line that is none, the newest), the arena key (there or not), files that cannot be listed. The edge
  reads the state under its locks, calls it, does the steps. The flush that finishes a cleanup uses the same function.
- **D2 - the approval is what was read.** Compared whole: phase, instance, reference, `since`, the duty left (not `attempts`, `last_error`, not
  the spool), the salt's identity, the newest reference, whether an arena key was there (its presence, not its identity: K16). A difference
  is a refusal with none of the own files changed; a file already gone by the approved cleanup itself is progress, not a difference. A
  recorded cleanup is approvable only when the salt is missing or names its instance (GLM 4: comparing alone does not close F51-1).
  The duty to finish locally is a field of the record (F51-11). `forget-me` always asks unless `--yes`, and names the instance.
- **D3 - a closed set of lines.** One enum, one renderer for the sender, C4, the deletion and `forget-me`. A variant carries what it states: an
  answer (name, status, words), an act and its result, a read under the lock. No variant for a future, for advice that promises, or for an
  absence that was not read. What fits none is deleted. Outside: `--sent`, `--status`, `c3 arena` - they say "as read without the lock".
- **D4 - the evidence, and the end.** Vectors written from the table by another hand than the code; an exhaustive search over two commands, a
  producer, a crash after each write; properties: refused leaves the own files as they were and ends nonzero; nothing of another instance is
  removed; no DELETE without the approved reference; a duty is never lost; unreadable is never absent; planted spoils are found. A test per
  line variant; a check that no other file of these prints words. The acceptor is asked three closed questions: a state the actors reach
  that the table lacks; a sequence in which a property fails; a line that says more than it carries. "None" is ACCEPT.
- **D5 - the boundary (the operator's).** Holds a release: what C3's own commands, two of them at once, a crash, or a file that cannot be read can
  lead to. Does not: a file edited, renamed or put back by hand in the telemetry folder (F51-1, F51-3, F51-5, F51-9), and the displays that
  read without a lock (F51-6). Those are written under "Not promised" - and F51-1 is closed all the same, it costs one rule of D2.

## Where they differ, and what the operator decides

1. **D5**, the boundary above. Recommended: yes.
2. **When.** (a) D1-D4 in 0.2.25, one round like the votes' own table (Carbon, Mistral, DeepSeek); (b) 0.2.25 now with about ten small fixes and the list of
   known limits, D1-D4 in 0.2.26 (GLM, MiniMax; Muse in between). Recommended: (a) - tonight's two-line fix that made a new wrong sentence
   is the argument against (b).

## The 14 (Mu Muse, Mi Mistral, MM MiniMax, C Carbon, G GLM, D DeepSeek)

Inside the boundary: Mi1 a forget that was never asked is said as "not confirmed"; MM1 a cut last line of `refs.ndjson` counts as no reference; MM3
"there is no arena key here" read without the lock; C1 a reference stored while `forget-me --local` waits is removed unasked; C3 an
acknowledged message is said as "could not be queued"; G1 = D1 a folder that cannot be listed counts as cleaned; G2 the question that finishes a
cleanup names no instance; D3 the question offers to erase instance "(none)", which the run then refuses; Mu3 "finishes that" promises. Outside: Mu1 files of another instance put there during a DELETE; Mu2 = Mi2 = C2 = G3 = D2 "a
new instance id" beside a kept salt; Mi3 an act said as done when the file was gone; MM2 an `.ok` that is no message said as no file; MM4 the
flush does not say a kept salt.
