# Arena, stage 2: votes of many installations (second draft, 2026-12-16; nothing built)

Stage 1 counts locally. Stage 2 sends the outcome of a case to the hub, stage 3 shows the table on
https://xelth.com/C3/ARENA. Decided by the operator: telemetry on by default with an off switch, a clean sheet,
GitHub sign-in voluntary, the switch "all votes / only GitHub votes", two or more models per case counted pairwise.
A council of nine models read the first draft (handoffs 08-17, all nine: change it before building). What it changed
is marked (c). The operator's answers of the same evening: 1 yes, 3 yes, 2 "has to be tested in reality".

## What the table promises (c)
With an open program nobody can prove that a review took place: a signature proves who sent a vote, not that it is
true, and a truthful user can still send only the cases their favourite won. So the page does not say "cannot be
forged". It says: reported by installations; one voter can move it only a little; here is how many voted. And it
names the judge's lean: the judge is usually the model that wrote the code, so a bug it does not recognise earns
nothing, and a wrongly refuted one costs the model that found it.

## What leaves the machine
One event `arena_case` per counted case: `case` (16 random hex digits, made once, kept only in C3's telemetry home,
never inside the repository), `rev`, `rules` (1), how many problems are decided, and per player its model class and
the NUMBERS of the problems it proved, claimed and lost, named lower. Nothing else.
- (c) `purpose`, `judge` and the day are gone: no counting rule needs them, and together they point at a known review.
- (c) A withdrawal is a higher `rev` without players: a reopened or lost case takes its old win back.
- (c) Sent apart from other telemetry, at a random time within a day; the hub keeps no address with it. The voter's
  id is never sent together with `instance_id` or `consult_ref`. The page promises pseudonymous, not unlinkable.
- (c) A model outside the closed list: the case waits locally until a release knows the model.
- (c) It is a second kind of event, so the first-run notice names it and is shown again once.
The case is sent, not the rating: the hub computes, and a changed formula can be applied to all votes again.

## Who votes
Every installation makes an Ed25519 key at its first vote; the voter's id is the hash of the public key. (c) The
signature covers the exact bytes of the whole event, `case` and `rev` included. `c3 forget-me` deletes the votes by a
signed request; (c) the private key is deleted only after the hub confirmed, a half-done deletion says so and can be
repeated. `CODEX_CONSULT_TELEMETRY=off` sends no votes. Several keys confirmed by one GitHub account are one voter,
(c) in both views.

## How the hub counts (c)
1. A case weighs one game per player, however many models read it: with k models each of the k(k-1)/2 duels weighs
   1/(k-1). Without that one case with ten models would weigh as 45 cases with two. (Operator: yes; in stage 1 too.)
2. One voter weighs at most 1 in the whole table: a duel of weight b counts b / (5 + sum of all b of this voter).
3. OPEN, decided with real votes (operator: «не знаю надо тестировать как будет в реальности»): may all unconfirmed
   voters together weigh at most as much as all confirmed ones? A thousand made-up keys could then not outvote them.
   The hub keeps the cases, never only a result, and works out three fits: GitHub votes, all votes as they are, all
   votes with that bound. The page shows the first two (the switch); the third and the gap between them stand in the
   admin view, and the rule can be chosen later for all votes already in. No age of keys: a script waits as well.
4. One Bradley-Terry fit per group of models that are connected through duels; no order across unconnected groups.
   The range resamples voters.
5. Places only from 10 confirmed voters on. Before that the page shows pairs: who was ahead how often, from how many
   voters, "preliminary". (With today's three installations that is what there will be to see.)

## Order of work
(a) hub: intake, checks, storage, withdrawal, deletion, the counts, JSON, tests; nothing public links to it.
(b) C3: key, local state, event, notice, `c3 arena --sent` (what was sent, word for word). (c) GitHub confirmation
(`c3 arena --confirm-github`: C3 shows a code, the user signs in at the forum's GitHub sign-in and types it; the hub
keeps a salted hash of the account id, `--forget-github` takes it back). (d) the page with the switch.
Left out of the first version: an admin list of influential voters, per-case pages, trends.

## The old table and who sits in a panel
All nine: the usefulness marks say almost nothing about quality (86 % "useful"; the score follows the number of marks,
rank correlation 0.84). Done: the page shows use only, without places and scores. Done on branch `feat/neutral-draw`
(operator: yes): the marks no longer weigh in C3's own draw of reviewers; what stays is the plan's remaining budget, one
seat per lab, the exploration and the acceptors' own rule. Later the arena's result takes the place of the marks.
