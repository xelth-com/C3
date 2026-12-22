# The GitHub commands: rulings R48-R56 (2026-12-22)

`c3 arena --confirm-github` and `c3 arena --forget-github` get their code. The contract `.collab/arena/votes-b.md` is
frozen and is NOT changed: row C6 and note (g) of section 5, forms 4-6, the answer members and the third column of the
table in section 7, rows H3-H6 and (E4) of section 6, G1, G2, G6, "Not promised" 6, 9 and 12 already say what happens.
These rulings decide only what that text leaves open. Where a ruling and the contract seem to differ, the contract holds
and the ruling is wrong.

Why now: the public table (xelth.com/C3/ARENA, live since 2026-12-22) shows places only from ten voters confirmed through
GitHub; the hub's side (`link`, `link_status`, `unlink`, the page `/F/arena`) is deployed and the server offers the
sign-in. The reason R23 gave (no sign-in on the server) is gone.

## The rulings

- **R48 - R23 is lifted.** Row C6, note (g), the third column of section 7's table and "Not promised" 12 get code as
  they stand. K22 of `docs/votes-client.md` is replaced by K24-K27 (R56).

- **R49 - "refused, with the reason" (row C6).** The reason is the FIRST that holds, in this order, and it is named by
  the same function that decides `allowed` (no second copy of the conditions):
  1. state `retiring`: `a deletion of this machine's votes is on its way` - whatever the run is (the row's own words);
  2. the build has the votes off: `this build sends no votes`;
  3. the run's context (R15): `this is a child run of C3` / `this run is in a reviewer's worktree` / `this run goes
     under the plugin's spelling`;
  4. telemetry is off for the run: `telemetry is off`;
  5. no notice of level 2 or more on record: `the notice that names the votes was not shown here yet`;
  6. the key file holds no key or cannot be read ("Not promised" 2): `the key file cannot be used ({e})`;
  7. the active key names another intake than the run's: `the key here is for {key's intake}, this run for {run's
     intake}`;
  8. state `none`, the run allowed, and `make` failed: `no key could be made ({e})`.
  A refused command sends nothing, makes no key (reason 8: tried and failed) and ends nonzero.

- **R50 - `--forget-github` follows row C6 to the letter**: in state `none` an allowed run makes a key and sends
  `unlink` signed with it (the hub answers an unknown voter `200`, row H5). No special case.

- **R51 - the turns of `--confirm-github`** (note g made exact). `t0` is the moment the confirmed answer to `link` was
  received, on a clock that never goes back. Then, again and again: wait 5 seconds; if 600 seconds or more have passed
  since `t0`, end nonzero ("not confirmed within ten minutes") without sending; otherwise send `link_status` with the
  attempt's nonce and handle its answer by section 7's table: state `confirmed` - end zero; state `gone` - end nonzero;
  state `pending`, `429`, "anything else" (another status, no answer, a `200` that is not confirmed) - the next turn;
  `410` - C7 for the signing key, end nonzero; `400`, `401`, `403`, `413` - end nonzero and say why. Every request of
  the command is one POST with the limits every other request has (no retry inside a turn). The command stores
  nothing: after it ended, or was interrupted, only a new `link` tells (`409` = already confirmed).

- **R52 - the address.** The `url` of a confirmed `link` answer is printed only when it is an `https://` address whose
  host is the host of the key's intake (in a test build also `http://` on a loopback host), is at most 200 bytes and
  holds only printable ASCII without a space. Otherwise the command prints the code, says that the hub named no address
  it prints, and goes on as R51 says. The code is printed as `Code::written()` gives it; nothing else of the answer is
  printed but its status words, through the renderer every other answer goes through.

- **R53 - the notice does not change** (level 2 stays). The notice names what C3 sends by itself. A GitHub request is
  sent only by these two commands, typed by the person; `--confirm-github` says in its own lines what the hub then
  keeps and how it is removed (gh-2 below).

- **R54 - the lines** join the closed set of `deletion.md` section 7 under the same rule (one renderer; a variant is
  made only from what it carries; a hint carries nothing). `{heard}` is `{HTTP status: words | no answer (e)}` as in
  forget-3; `{name}` is the message's name.
  - gh-1 `refused: {why of R49}; no GitHub request was sent.`
  - gh-2 after a confirmed `link`: `link {name} at {intake}: {heard}, confirmed. Code {code}, good for {n} s{: type it
    at {url}, signed in there with the GitHub account these votes shall count for | ; the hub named no address this C3
    prints}.`
  - gh-3 the end of the waiting: `link_status at {intake}: {heard}: confirmed - the votes of this key now count for
    that GitHub account.` | `link_status at {intake}: {heard}: gone - the attempt was replaced, unlinked or ran out.` |
    `not confirmed within ten minutes; {n} question(s) asked, the last: {heard | none}.` | (`400`, `401`, `403`, `413`)
    `link_status at {intake}: {heard}, refused for good.`
  - gh-4 a `link` that ends the command: `link {name} at {intake}: {heard}, {this key is already confirmed | this
    intake offers no GitHub confirmation | try later{, in {n} s} | refused for good | not confirmed}.`
  - gh-5 `unlink {name} at {intake}: {heard}, {confirmed: the hub holds no GitHub link of this key | try later{, in
    {n} s} | refused for good | not confirmed}.`
  - after a `410` to any of the three: the request's line with `{heard}`, then the C7 clause send-1 already has (`the
    key that signed it was {retired here | not the one here any more | not retired ({e})}` and, when its forget was
    tried, that clause).
  - hints (each at most once, at the end): after gh-2 `the hub keeps a keyed hash of that account's id with this key
    until c3 arena --forget-github or c3 arena --forget`, `whoever types the code while it is good links their own
    GitHub account: give it to nobody`, `C3 asks every 5 s for up to ten minutes; ending the command does not end the
    attempt`; after a confirmed gh-5 `the votes stay at the hub and count without GitHub; c3 arena --forget deletes
    them`; after gh-1 with reason 4 `c3 arena --forget deletes the votes and the GitHub link also while telemetry is
    off`; after gh-1 with reason 5 `a c3 consult shows the notice`; after gh-1 with reason 1 `c3 arena --forget
    finishes it`; after an unconfirmed gh-4 or gh-5 and after a gh-3 that is not "confirmed" `c3 arena
    --confirm-github` / `--forget-github` `asks again`.
  Exit code: zero after gh-3 "confirmed", gh-4 "already confirmed" and a confirmed gh-5; nonzero otherwise.

- **R55 - where the decision lives.** The pure crate `c3-votes-client` gets row C6 (state, run facts, intake ->
  refused with its reason | make, then again | go with the key), the third column of section 7's table (request kind,
  answer class -> what the command does next) and the turns of R51 as a state machine without a clock of its own. They
  are checked by vectors `crates/c3-votes-client/vectors/github.json`, written from this page and the contract by a
  second hand that does not see the code. The command in `c3` only reads, sends, waits and renders what they say.

- **R56 - the client's page.** `docs/votes-client.md`: K22 becomes "why a message is still queued is not kept" alone;
  new obligations: **K24** a GitHub request is made and sent only by its command, in an allowed run, signed with the
  usable active key, to that key's intake (G1, C6); **K25** the nonce is made new for each run of `--confirm-github`
  from the system's random source and is not written to any file; nothing of an attempt, a code or an answer is stored
  (note g); **K26** every answer to the three requests is handled by section 7's table and R51, and the command's exit
  code and lines are those of R54; **K27** the code and the address are printed only by `--confirm-github`, only after
  a confirmed `link`, the address only as R52 allows; no line, debug output or log holds the key's seed or the nonce.

## Not promised (unchanged from the contract, said again for the commands)

- That the person who typed the code is the owner of this C3 ("Not promised" 12).
- That an interrupted `--confirm-github` did not confirm: the attempt lives at the hub until it runs out.
- What the hub's nightly backups keep of a removed link, up to 14 days.
- The page `/F/arena` itself: its sign-in, its limits of tries, its texts (the hub's obligations O8, O10).

## Erratum (2026-12-22, after the code and its vectors met) - the one erratum of this page

It narrows words; it promises nothing new.

- **R49.** (a) In a child run and in a reviewer's worktree both commands are refused before row C6 by the child guard,
  with the guard's own sentence, as `--forget` is since 0.2.16; the words of reason 3 are said only where the guard
  lets a run through. (b) Reason 1 is a retiring key that reads; a retiring file that holds no key is reason 6 and
  names the file. (c) Reason 7 when the run has no intake (a refused address): `this run for none`; with no key here
  that is reason 8. (d) Reason 8 also when the key `make` made was gone at the next read (`it was gone at the next
  read`); `make` is tried once. (e) A ninth reason, in the gh-1 form: `no nonce could be made ({e})`.
- **R51.** The files are read once, at the command's start; a key retired while the command waits still signs its
  questions until the hub ends them (`410`, `gone`). The 600 seconds are tested only before a question is sent: an
  answer that arrives later to a question asked before is handled like any other. The 5 seconds count from the moment
  the previous answer was handled.
- **R52.** In a test build `http://` is printed only for the intake's own host, when that is a loopback host.
- **R54.** The hints of gh-2 are said with it, before the waiting: a warning not to give the code away comes too late
  at the end. `, in {n} s` is said only when the hub's `Retry-After` reads. After a `410` the clause is the one ruling
  T10 gave send-1, the forget's own line follows, and no hint says that the request asks again. Words of the hub that
  repeat the nonce are dropped; an address that holds the nonce is not printed.
- **Note (h), K12.** The two commands read no task and start no sender: "`c3 arena`" there is the run that reads the
  tasks, as `--sent` and `--forget` stand since 0.2.25. What is queued goes out at the next allowed run that sends.
- **The vectors.** `after` has 32 vectors: the pairs of request and answer that can occur (`link` 10, `unlink` 10,
  `link_status` 12).

## Rulings after the first readings (2026-12-22)

- **R57 - the nonce is not a secret; K25 and K27 say what C3 does, not what a hub may echo** (Grok, confirm-github
  F03-1, F03-2, F03-3). The findings are true of the words as they stood: a hub can repeat the nonce in an error string
  of any answer (also of the forget after a `410`), percent-encoded in its `url`, or cut and split so that no search
  finds it; no redaction closes that. The words were wider than their reason. The seed is the secret: the hub never
  has it, so nothing it sends can hold it. The nonce is made for one attempt, is sent to the hub in every request of
  the command, and without the key's signature does nothing. So:
  - K25 stands: the nonce is made new for each run and C3 writes it into no file.
  - K27 reads: the code and the address are printed only by `--confirm-github`, only after a confirmed `link`, the
    address only as R52 allows; no line, Debug output or log holds the key's seed; C3 puts the nonce into no line of
    its own making. What the hub sent - its words through the renderer every answer goes through, its address through
    R52 - is printed as it came (R46: a line says what this run received), whatever it repeats.
  - The erratum's sentence "Words of the hub that repeat the nonce are dropped; an address that holds the nonce is not
    printed" is withdrawn, and the code that tried it is removed.
- **R58 - the vectors' test holds the file's exact counts** (Muse, F02-1): 240, 32, 23 - a vector taken away fails it.

## Rulings after the acceptance (2026-12-22; GLM-5.4: ACCEPT, two notes - `confirm-github` handoff 05)

- **R59 - what a refused command has made** (F05-1). R49's sentence "A refused command sends nothing, makes no key"
  reads: a refused command sends nothing; refused for reasons 1-7 it makes no key. Reason 8 tried to make one and
  failed. Reason 9 comes after row C6's `make`: where there was no key, the one an allowed run makes is there, as
  after any allowed consultation. The code is not changed.
- **R60 - "typed by the person" is a rule for the assistant, not a check of the program** (F05-2). C3 cannot tell who
  started it. R53's words mean: nothing in C3 starts these commands by itself - no sender, no hook, no other command.
  The skill's reference tells an assistant not to run them and not to ask for the code, and to have the person run
  `c3 arena --confirm-github` in their own terminal. (The coordinator's one turn against the real hub before this
  ruling, with nobody typing the code, ended "not confirmed within ten minutes" and left nothing.)

## Rulings after the first turn with a person (2026-12-22)

The operator ran the accepted candidate (`a23eb60`) in his own terminal against the real hub, signed in on the hub's
page with GitHub and typed the code: `link` 200 confirmed, then `link_status at https://xelth.com/T: HTTP 200:
confirmed - the votes of this key now count for that GitHub account.`, exit 0; the hub shows one confirmed voter and
the public table `voters: all 1, github 1`. One thing went wrong on the way: he did not find the code - it stood in
the middle of a line of 270 characters.

- **R61 - the code stands on a line of its own** (replaces the wording of gh-2 in R54; nothing else of R54 changes).
  After a confirmed `link` the command says four lines, each with the prefix every line of the votes has:
  ```
  arena votes: link {name} at {intake}: {heard}, confirmed.
  arena votes:   code: {code}   (good for {n} s)
  arena votes:   page: {url}
  arena votes:   open the page, sign in there with the GitHub account these votes shall count for, and type the code.
  ```
  Where R52 allows no address, the third line is `arena votes:   page: the hub named no address this C3 prints` and
  the fourth `arena votes:   on the hub's page, signed in with the GitHub account these votes shall count for, type
  the code.` The three hints follow as before, before the waiting. The four lines are one variant of the renderer,
  made only from what the answer carried (the code, the seconds, the address R52 let through).

## Rulings after the delta acceptance (2026-12-23; GLM-5.4: ACCEPT, three notes - `confirm-github` handoff 10)

- **R62 - R59 said too much by one case.** Its sentence reads: a refused command sends nothing; refused before row
  C6's `make` it makes no key. Refused after it - reason 9, or reason 1 where a deletion began between the `make` and
  the next read of the key - the key an allowed run makes may be there. The code is not changed.
- **R63 - where R60's rule is written.** Not only in the skill's reference: the help text of the two flags and the
  README say that the two commands are for the person at the keyboard and that an assistant does not run them and
  does not ask for the code. The reference hands both commands to the person, not `--confirm-github` alone.
