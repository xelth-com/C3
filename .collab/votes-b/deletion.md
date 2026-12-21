# The deletion of events and complaints, and what the client says (C3 0.2.25)

Draft 2, 2026-12-21. It carries out D1-D5 (`../votes-b-council/handoffs/15-claude-council-2-decision.md`; D5 and the time decided by the operator). It
replaces R43-R46 for the telemetry deletion and for every line of section 7; the votes' contract (`../arena/votes-b.md`) stands as it is. Once
accepted it is frozen: code, vectors and search are made from it, and a gap in it is a defect of this page.

## 1. What is read: the view

One view = four values. "Unread" is never "absent".

| | file | values |
|---|---|---|
| R | `forget-pending.json` | absent; unread (cannot be read, or its bytes are no record, or its phase is none of the three); a record: phase `pending`, `confirmed` or `cleaning`, instance X (`""`: none), reference r (none, when it is no public_ref), `since`, duty (the local files are owed; a record without the field: no) |
| S | `salt` | absent; unread; blank (names no instance); names X |
| P | `refs.ndjson` | absent (also: no line that is not blank); unread; damaged (lines, and none gives a public_ref); r, of the last line that gives one |
| I | the intake's address C3 is set to | usable; refused |

The queued files Q (the spool, its left copies, the not-spooled files, the last flush) are not part of the view: they are listed when they are
removed.

`attempts` and `last_error` of the record are not compared. Appending to `refs.ndjson` ends a cut last line first, as the spool does.

## 2. What is asked: the request

The command (`forget-me`, or `telemetry --forget`), a typed reference or none, `--local` or not. A typed reference that is no public_ref is a usage
error: nothing is read, asked or removed, not even the votes. `local'` = `--local`, or the command is `forget-me`.

**The reference** is the typed one; else, for `forget-me` alone, that of P; else that of a pending R; else, for `forget-me` alone, it *cannot be told*
when P is unread, or damaged and `--local` was not given; else none. (P before R: C3 stored it, so a mistyped one does not stick.) **The instance** is
R's; without a record, the one S names; else none. A reference nobody typed counts as none when there is no instance.

## 3. The plan: one function of view and request

The first row that fits.

| | R | S | and | plan |
|---|---|---|---|---|
| 1 | unread | any | | refused |
| 2 | any | unread | | refused |
| 3 | a record of X (or of none) | names another instance | | refused: two instances |
| 4 | confirmed; cleaning with r | any other | | **finish** X |
| 5 | cleaning without r | any other | the reference cannot be told | refused |
| 6 | cleaning without r | any other | a reference, an instance | **remote** (X, reference, duty) |
| 7 | cleaning without r | any other | a typed reference, no instance | refused: no instance |
| 8 | cleaning without r | any other | no reference | **finish** X |
| 9 | absent; pending | any other | the reference cannot be told | refused |
| 10 | absent; pending | any other | a reference, an instance | **remote** (X, reference, duty = R's duty or `local'`) |
| 11 | absent; pending | any other | a typed reference, no instance | refused: no instance |
| 12 | absent; pending | any other | no reference, `--local` | **local only** X (the record of a pending one is kept) |
| 13 | absent; pending | any other | no reference, no `--local` | nothing |

A remote plan with I refused is refused. Rows 6 and 8 are the operator's decision of 2026-12-20: a local-only cleanup that did not finish meets a
reference - the intake is asked first.

## 4. The commands

**What is approved is the view and the request**, not a sentence. Under the locks the view is read again; one value that differs: refused, none of the
telemetry files changed, exit 1. No difference is excused; the command can be given again.

`c3 forget-me`:
1. The view, the plan. Refused or nothing: said now. And no key file there at this look: exit 1, nothing asked, no C4.
2. The question, always, unless `--yes`: the votes - also of a key that comes meanwhile - and the plan with its instance (section 7). No: nothing is
   done.
3. C4 (the votes' contract, row C4), whatever the plan is.
4. Finish, remote, local only: section 5.
5. Exit: that of section 5 (1 for a refused plan, 0 for nothing); when it is 0, that of C4.

`c3 telemetry --forget`: 1 without the votes; "nothing" is a usage error (exit 1); it asks only for *local only* without `--yes`; then section 5.

## 5. Under the locks

The sender's lock (10 s), then the spool's (5 s), both held to the end. One not got: refused.
1. The view again; it differs: refused.
2. The marker, when the plan removes local files; it cannot be written: refused.
3. **finish** X: the cleanup of X, its record its own.
   **local only** X: R absent: write `cleaning` (X, no r, duty), then the cleanup, its record its own. R pending: the cleanup, the record kept.
   **remote** (X, r, duty): write `pending` (X, r, `since` kept or now, duty); it cannot be written: refused. Ask the DELETE. Not confirmed: the
   record stays, exit 3 - save for *the way out*. Confirmed without duty: remove the record. Confirmed with duty: write `confirmed`, then the cleanup,
   its record its own. A write or removal of the record that fails after the answer: stopped, exit 1.

**The way out.** The intake takes only a reference of a complaint it holds for that instance, so a DELETE whose answer was lost, or one after a
reference that died, is a 404 for ever. When the view had a record, `--local` was given, no reference was typed, and the whole answer is a 404 that
says `ok: false`: write `cleaning` (X, no r, duty), then the cleanup, its record its own; it ends with 3, not 0.

**The cleanup of X** - each step from reads of this hold; *stopped* = exit 1, the record as the last write left it, nothing further removed:
1. S again: unread, or another instance: stopped.
2. List Q, in every folder it can lie in; a folder that is there and cannot be listed: stopped. A record of its own becomes `cleaning`; it cannot:
   stopped.
3. Remove Q, list again, remove what came; then P; then S (it names X, or it is blank). A file that is not there when it is removed is not counted as
   removed; any other failure: stopped.
4. A record of its own is removed last. Exit 0.

**The flush** (`c3 telemetry --flush`, the sender in the background), under the same locks: R absent: it sends. R unread or pending: it sends nothing.
R confirmed or cleaning: the cleanup, and nothing is sent in this run; row 3's case is stopped by step 1.
**Producers and complaints** make nothing while a record is there, unread included; a salt is made only after that look, under the spool's lock.

## 6. What the search must show

Two commands of any kind and request, each cut into its unlocked read and its locked part; a producer; a complaint, its store cut by a crash; a flush;
a crash after every write, request and removal; any slot unread for a while; the DELETE confirmed, refused, or done with its answer lost. Two
instances X, Y; two references.
- A. Refused: R, S, P, Q are as they were, exit not 0.
- B. No file of an instance other than the approved one is removed.
- C. A DELETE names an instance and a reference that one approval held together.
- D. Local files go only after the intake confirmed, under an approval that knew no reference, or by the way out.
- E. No duty is lost: a confirmed remote deletion with duty, or a local-only one that began, has its record until Q, P and S of X are gone; a DELETE
  goes out only with its record written.
- F. No event and no complaint goes out while a record is there.
- G. Exit 0: what was approved is done, and its record is gone (rows 10 with no duty, 12 with a kept record: as they say).
- H. No dead end: from every state these actors reach, `forget-me` or `forget-me --local` ends without a record, with an intake that answers and no
  slot unread.
To the states they reach are added those of row 3, which only a hand makes (A and B hold there too, H does not). C and F are in the model the way its
actors are written; in the code a test per actor shows them.
Planted, each to be found: S compared after the first removal; the view compared without P; the duty not in the record; a list that failed taken for
empty; the DELETE before the record; the cleanup's step 1 left out; the way out left out.

## 7. The lines

**The rule.** The lines of the sender, of C4, of the deletion and of `forget-me` are the variants below, made by one renderer; a variant can be made
only from what it carries: an answer, the result of an act of this run, or a read (under the lock where one is held). A hint carries nothing and says
only how C3 works. There is no other sentence. `{}` is carried. One record of an answer makes one clause; no clause is dropped.

The deletion of events and complaints:
- del-1 `refused: {why}; this run asked the intake nothing and removed none of the telemetry files.` - why: `the deletion record {path} cannot be read
  ({e})`; `... holds no record ({e})`; `the salt {path} cannot be read ({e})`; `the references {path} cannot be read ({e})`; `no line of {path} holds
  a reference`; `the record names {X}, the salt {Y}`; `there is no instance here to name in a DELETE`; `{I's reason}`; `{what} was {before} when you
  were asked and is {now} now`; `the lock {path} was held for {n} s`; `the marker {path} could not be written ({e})`; `the record {path} could not be
  written ({e})`
- del-2 `DELETE of instance {X} at {intake}: {HTTP status: words | no answer (e)}, {confirmed | not confirmed}.`
- del-3 `removed here: {names | nothing}.`
- del-4 `stopped: {why}; removed before that: {names | nothing}; this run left the record {path} as "{phase}".` (or: `the record {path} was kept.`)
- del-5 `this run found no reference of a delivered complaint, so it asks the intake nothing.`
C4 (`c3 arena --forget`) and the sender's forget:
- forget-1 `there is no key here; what a lost key sent stays at the hub as it is: C3 cannot delete it.` (the contract's words, row C4)
- forget-2 `{n} file(s) under {path} when this run read the keys; it removed none of them.`
- forget-3 `forget {name} at {intake}: {HTTP status: words | no answer (e)}, {confirmed, {n} case(s) deleted | not confirmed}`, then `; {this run
  removed the key and its messages here | the key was not the retiring one any more, this run removed nothing | the key was not removed ({e})}`
- forget-4 `no forget was asked at {intake}: {why}` (no time left; the key could not be read; it could not be retired)
- forget-5 `after {n} rounds there was still a key here.`
The sender and C2, one line of a run, clauses joined by `; `:
- send-1 `{name} at {intake}: {HTTP status: words | no answer (e)}{, confirmed | , not confirmed}; {act}` - act: `renamed to .ok`; `due set to {t}`;
  `the queued copy removed`; `its file was gone`; `left: {queued slot}, .ok {slot}`; `{act} failed ({e})`; `the lock was not got ({e})`. The C7 of a
  `410` is a forget-3 or forget-4 clause, or `the key was not {name}'s any more`
- send-2 `{n} due message(s) not sent ({why})`; send-3 `nothing was sent: {why}`; send-4 `the messages could not be listed ({e})`; send-5 `{n} file(s)
  could not be removed ({e})`; send-6 `the messages of a lost key were removed` (the act was done)
- mark-1 per outcome of C2, with its count: `could not be queued ({e})`; `withheld: a file of the case cannot be read`; `a queued copy beside its .ok
  could not be removed ({e})`; mark-2 `the records of {tasks} could not be read`; mark-3 `no mark for this consultation ({e})`; mark-4 `no snapshot
  was made ({e})`
The question: the votes' sentence as it is today (it describes the request); then one of: `then it asks {intake} to erase every event and complaint of
instance {X} (reference {r}), and once that is confirmed {or - where the way out is open - once it answers that it has no such complaint} removes the
telemetry salt, spool and references under {dir}`; `then it finishes the recorded deletion of {instance {X} | this machine's data}: it removes ...
under {dir} and asks the intake nothing`; `then it removes ... of {...} under {dir} and asks the intake nothing`; or nothing more.
The hints: `while a deletion record is there C3 spools and sends nothing`; `c3 forget-me asks again, or finishes what the record says`; `c3 arena
--forget asks again`; `--public-ref <ref> names a reference, --local removes the local files alone`; `the hub's nightly backups keep what was deleted
there for up to 14 days`.

The displays (`c3 arena`, `--sent`, `c3 telemetry --status`) read without a lock and say so once: `as read just now, without the lock`.

## 8. Not promised (the operator's boundary, D5)

- Telemetry files edited, renamed or put back by hand. (Row 3 and step 1 refuse the case that would harm another instance.)
- The displays: two of their reads may be of different moments.
- An older C3 on the same folder drops the duty from a record it writes.
- What the intake holds without a complaint it still knows cannot be deleted from here; `c3 forget-me --local` then ends the record and the local
  files.
- What the hub's and the intake's nightly backups keep, up to 14 days.
