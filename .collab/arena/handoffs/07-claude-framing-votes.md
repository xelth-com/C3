# Council: the arena's votes of many installations (stage 2), and what the old table is worth

Read-only. Read `.collab/arena/design.md` (stage 1, built and merged) and `.collab/arena/design-stage2.md` (the draft
in question, nothing built). Improve the draft: what is wrong, what is missing, what can go. At most 900 words, and
for every objection the concrete sequence (what a forger or an honest user does, what the table then shows).

## The goal, in the operator's words (translated)
A public table of which model finds real bugs, "so that nobody can forge the values", from a program whose source is
open. Simple for the user: on by default with an off switch, GitHub confirmation voluntary, a switch "all votes / only
GitHub votes". Two or more models per case, counted pairwise. A clean sheet.

## Decided, not up for review
The counting rules of stage 1; telemetry on by default; GitHub voluntary; the switch; no scores taken from the
separate "usefulness" table.

## Questions
1. Forgery: which cheap attack still moves the table of the "all votes" view, and of the "GitHub" view? Which ONE
   measure stops most of it for the least work? Is an age of the key worth having?
2. Privacy: can anything in the event `arena_case` tell who the user is, what they work on, or link the votes to the
   usefulness marks the same installation sends? Is the separate voter id worth its price?
3. Statistics: is "at most one vote per pair of models and voter, w = n / (n + 5)" sound together with one
   Bradley-Terry fit over all? What would you use instead, if it is not?
4. The judge is usually the model that wrote the code under review, and it proves or refutes the claims. Does that
   bias the table in a direction the page has to name?
5. What can be left out of the first public version without losing the point?
6. The old table, "usefulness" (https://xelth.com/C3/ARENA below the arena). After every consultation the coordinator,
   itself a model, marks the reply useful, partial or no. The score is the 5th percentile of a Dirichlet posterior, a
   partial counts half. The operator asks: is there any sense in it, or is it subjective and says almost nothing?
   Measured today over 39 rows of both programs: 992 useful, 121 partial, 38 no (86 % useful, 3 % no). The rank
   correlation between a model's score and its mere NUMBER of marks is 0.84. GLM-5.3 stands near the top of both
   halves, although in our own cases it passed a real problem 18 times and caught one. The same marks also steer who
   is seated in C3's panels (score x remaining budget). The rows also hold plain facts: failed runs by kind, usable
   share, minutes, findings per consultation.
   Say which of these to do, and why: (a) keep the table as it is; (b) keep only the facts and drop score and order;
   (c) repair the mark (how exactly, at no extra work for the user); (d) remove it from the page once the arena has
   numbers. And what should seat the panels until the arena has enough cases?

Verdict ACCEPT when the draft can be built as it is, HOLD when something has to change first.
