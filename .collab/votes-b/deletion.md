# The deletion of events and complaints, and what the client says (C3 0.2.25)

FROZEN 2026-12-21, after the acceptor's decision pass (handoff 53) and its one erratum. It carries out D1-D5
(`../votes-b-council/handoffs/15-claude-council-2-decision.md`; D5 and the time decided by the operator). It replaces R43-R46 for the telemetry
deletion and for every line of section 7; the votes' contract (`../arena/votes-b.md`) stands as it is. Code, vectors and search are made from it; a
gap in it is a defect of this page, closed by a numbered ruling at its end.

## 1. What is read: the view

One view = three values. "Unread" is never "absent".

| | file | values |
|---|---|---|
| R | `forget-pending.json` | absent; unread (cannot be read, or its bytes are no record, or its phase is none of the three); a record: phase `pending`, `confirmed` or `cleaning`, instance X (`""`: none), reference r (none, when it is no public_ref), `since`, duty (the local files are owed; a record without the field: no) |
| S | `salt` | absent; unread; blank (names no instance); names X |
| P | `refs.ndjson` | absent (also: no line that is not blank); unread; damaged (lines, and none gives a public_ref); r, of the last line that gives one |

The queued files Q (the spool, its left copies, the not-spooled files, the last flush) are not part of the view: they are listed when they are
removed.

`attempts` and `last_error` of the record are not compared. Appending to `refs.ndjson` ends a cut last line first, as the spool does.

## 2. What is asked: the request

The command (`forget-me`, or `telemetry --forget`), a typed reference or none, `--local` or not. A typed reference that is no public_ref is a usage
error: nothing is read, asked or removed, not even the votes. `local'` = `--local`, or the command is `forget-me`.

**The instance** is R's; without a record, the one S names; else none.
**The references**, in the order they are tried, each once: that of a pending R; the typed one; that of P. P counts for `forget-me`, and for
`telemetry --forget` when R is pending. They *cannot be told* when P counts and is unread and none was typed, or when P counts and is damaged, there
is no other, and `--local` was not given. A reference nobody typed counts as none when there is no instance.

## 3. The plan: one function of view and request

The first row that fits.

| | R | S | and | plan |
|---|---|---|---|---|
| 1 | unread | any | | refused |
| 2 | any | unread | | refused |
| 3 | a record of X (or of none) | names another instance | | refused: two instances |
| 4 | confirmed; cleaning with r | any other | | **finish** X |
| 5 | any other | any other | the references cannot be told | refused |
| 6 | any other | any other | a typed reference, no instance | refused: no instance |
| 7 | any other | any other | one reference or more | **remote** (X, the references, duty: yes when R is cleaning, else R's duty or `local'`) |
| 8 | cleaning | any other | | **finish** X |
| 9 | absent; pending | any other | `--local` | **local only** X (the record of a pending one is kept) |
| 10 | absent; pending | any other | | nothing |

Row 4: the intake confirmed that deletion, and it erases everything of X; a typed reference is not needed for it, and the line says so.
A remote plan is refused when the intake's address C3 is set to is refused; the address is read once, at the start of the command. Rows 7 and 8 are
the operator's decision of 2026-12-20: a local-only cleanup that did not finish meets a reference - typed or, for `forget-me`, stored - and the intake
is asked first.

## 4. The commands

**What is approved is the view and the request**, not a sentence. Under the locks the view is read again; one value that differs: refused, none of the
telemetry files changed, exit 1. No difference is excused; the command can be given again.

`c3 forget-me`:
1. The view, the plan. Refused or nothing: said now; when no key file is there at this look either, forget-1 is said too and the command ends with 1.
2. The question, always, unless `--yes`: the votes - also of a key that comes meanwhile - and the plan with its instance (section 7). No: del-7, exit
   1 when the plan was refused, else 0.
3. C4 (the votes' contract, row C4), whatever the plan is.
4. Finish, remote, local only: section 5.
5. Exit: that of section 5 (1 for a refused plan, 0 for nothing); when it is 0, that of C4.

`c3 telemetry --forget`: 1 without the votes; "nothing" is a usage error (exit 1); it asks only for *local only* without `--yes` (no: del-7, exit 1);
then section 5.

## 5. Under the locks

The sender's lock (10 s), then the spool's (5 s), both held to the end. One not got: refused.
1. The view again; it differs: refused.
2. The marker, when the plan removes local files; it cannot be written: refused.
3. **finish** X: the cleanup of X, its record its own.
   **local only** X: R absent: write `cleaning` (X, no r, duty) - it cannot be written: refused -, then the cleanup, its record its own. R pending:
   the cleanup, the record kept.
   **remote** (X, references, duty): for each reference r in turn write `pending` (X, r, `since` kept or now, duty) - the first cannot be written:
   refused - and ask the DELETE with r. *Confirmed*: no other is tried; without duty remove the record, with duty write `confirmed`, then the cleanup,
   its record its own. *Unknown*, a whole 404 or 400 that says `ok: false` with an `error`
   that names `public_ref` (no such complaint; not the shape of a reference): the next one; after the last, the way out
   or exit 3. *Anything else*: exit 3, no other is tried. At exit 3 the record stays. A write or removal of the record that fails after an answer:
   stopped, exit 1.

**The way out.** The intake takes only a reference of a complaint it holds for that instance, so a DELETE whose answer was lost, or one after a
reference that died, is unknown for ever. When `--local` was given, no reference was typed, and every reference was answered with unknown: write
`cleaning` (X, no r, duty), then the cleanup, its record its own; it ends with 3, not 0. (The new record holds no r: a r there says the intake
confirmed.)

**The cleanup of X** - each step from reads of this hold; *stopped* = exit 1, the record as the last write left it, nothing further removed:
1. S again: unread, or another instance: stopped.
2. List Q, in every folder it can lie in; a folder that is there and cannot be listed: stopped. A record of its own becomes `cleaning`; it cannot:
   stopped.
3. Remove Q, list again, remove what came; then P; then S (it names X, or it is blank). A file that is not there when it is removed is not counted as
   removed; any other failure: stopped.
4. A record of its own is removed last. Exit 0.

**The flush** (`c3 telemetry --flush`, the sender in the background), under the same locks: R absent: it sends. R unread or pending: it sends nothing.
R confirmed or cleaning: the cleanup, and nothing is sent in this run; row 3's case is stopped by step 1.
The flush writes no marker.
**Producers** make nothing while a record is there, unread included; a salt is made only after that look, in the same hold of the spool's lock.
**A complaint** looks again after the user's answer, under both locks: no record, and the salt names the instance of the payload that was shown; else
nothing is sent. It is sent and its reference stored under the sender's lock.

## 6. What the search must show

Two commands of any kind and request, each cut into its unlocked read and its locked part; a producer; a complaint, its store cut by a crash; a flush;
a crash after every write, request and removal; any slot unread for a while; the DELETE confirmed, refused, or done with its answer lost. Two
instances X, Y; two references each held or not, and a wrong one.
- A. Refused: R, S, P, Q are as they were, exit not 0 (a question answered with no is not a refusal).
- B. No file of an instance other than the approved one is removed.
- C. A DELETE names an instance and a reference that one approval held together.
- D. Local files go only after the intake confirmed, under an approval that knew no reference, or by the way out.
- E. No duty is lost: a confirmed remote deletion with duty, or a local-only one that began, has its record until Q, P and S of X are gone; a DELETE
  goes out only with its record written.
- F. No event and no complaint goes out while a record is there; a stored reference is one of the instance the salt names.
- G. Exit 0 of a plan: what was approved is done - the intake confirmed it, when it was asked -, and the record is gone (row 9 with a kept record; row
  10 did nothing).
- H. No dead end: from every state these actors reach, `forget-me` or `forget-me --local` ends without a record, when the intake confirms a reference
  it holds and answers unknown to any other, no slot is unread, the locks are free and no write or removal fails.
- I. While the intake holds a complaint of X whose reference R or P had when a remote plan began, R or P has such a reference.
To the states they reach are added those of row 3, which only a hand makes (A and B hold there too, H does not). C and F are in the model the way its
actors are written; in the code a test per actor shows them. The marker and the second listing are for the writer of not-spooled lines, which takes no
lock: a test in the code shows them too, not the model.
Planted, each to be found: S compared after the first removal; the view compared without P; the duty not in the record; a list that failed taken for
empty; the DELETE before the record; the cleanup's step 1 left out; the way out left out; the way out taken for any answer, or after the first
unknown; the typed reference before the record's; a refused DELETE taken for confirmed; a complaint without its second look.

## 7. The lines

**The rule.** The lines of the sender, of C4, of the deletion and of `forget-me` are the variants below, made by one renderer; a variant can be made
only from what it carries: an answer, the result of an act of this run, or a read (under the lock where one is held). A hint carries nothing and says
only how C3 works. There is no other sentence. `{}` is carried. One record of an answer makes one clause; no clause is dropped; a line equal to one
this run said is not said again. Silent on purpose: a run that had nothing to do, a message queued, an old file removed as the contract says, and a
sender that finds another at work.

The deletion of events and complaints:
- del-1 `refused: {why}; no deletion of events and complaints was asked for, and nothing of their salt, spool and references removed.` - why: `the
  deletion record {path} cannot be read ({e})`; `... holds no record ({e})`; `the salt {path} cannot be read ({e})`; `the references {path} cannot be
  read ({e})`; `no line of {path} holds a reference`; `the record names {X}, the salt {Y}`; `there is no instance here to name in a DELETE`; `{the
  address's reason}`; `{what} was {before} at the first look and is {now} under the locks`; `the lock {path} was held for {n} s`; `the lock {path}
  could not be taken ({e})`; `the marker {path} could not be written ({e})`; `the record {path} could not be written ({e})`
- del-2, one for each DELETE: `DELETE of instance {X} with {r} at {intake}: {HTTP status: words | no answer (e)}, {confirmed | not confirmed}.`
- del-3 `removed here{ without the intake's confirmation, as --local asks | }: {names | nothing}{; the record {path} of a pending deletion was kept |
  }.` (the first: the way out)
- del-4 `stopped: {why}; removed before that: {names | nothing}; this run left the record {path} as "{phase}".` (or: `the record {path} was kept.`) -
  why: a file that cannot be read, listed, written or removed `({e})`; `the record names {X}, the salt {Y}`
- del-5 `this run found no reference of a delivered complaint, so it asks for no deletion of events and complaints.` (`forget-me` alone: it read P)
- del-6 after a finish or a local-only plan: `about events and complaints this run asked the intake nothing{: the record says it confirmed the
  deletion of instance {X} | }{; the reference given was not used | }.`
- del-7 `nothing was asked and nothing removed.` (the question was answered with no)
C4 (`c3 arena --forget`) and the sender's forget:
- forget-1 `there is no key here; what a lost key sent stays at the hub as it is: C3 cannot delete it.` (the contract's words, row C4)
- forget-2 `{n} file(s) under {path} when this run read the keys; it removed none of them.`
- forget-3 `forget {name} at {intake}: {HTTP status: words | no answer (e)}, {confirmed, {n} case(s) deleted | not confirmed}`; after `confirmed`
  alone, what the removal did: `; {this run removed the key and its messages here | the key was not the retiring one any more, this run removed
  nothing | the removal of the key and its messages stopped ({path}: {e})}`
- forget-4 `this step asked no forget{ at {intake} | }: {why}` (no time left; the key could not be read; it could not be retired; it was not the
  retiring one any more)
- forget-5 `after {n} rounds there was still a key here.`
The sender and C2, one line of a run, clauses joined by `; `:
- send-1 `{name} at {intake}: {HTTP status: words | no answer (e)}{, confirmed | , not confirmed}; {act}` - act: `renamed to .ok`; `due set to {t}`;
  `the queued copy removed`; `its file was gone`; `left: {queued slot}, .ok {slot}`; `{act} failed ({e})`; `the lock was not got ({e})`. After a
  `410`, C7: `the key that signed it was {retired here | not the one here any more | not retired ({e})}`, then, when its forget was tried, the clause
  of that
- send-2 `{n} due message(s) not sent ({why})`; send-3 `nothing was sent: {why}`; send-4 `the messages could not be listed ({e})`; send-5 `{n} file(s)
  could not be removed ({e})`; send-6 `the messages of a lost key were removed` (the act was done); send-7 `{n} message file(s) could not be read and
  were left`
- mark-1 per outcome of C2, with its count: `could not be queued ({e})`; `withheld: a file of the case cannot be read`; `a queued copy beside its .ok
  could not be removed ({e})`; `an older message of the case could not be removed ({e})`; mark-2 `the records of {tasks} could not be read`; mark-3
  `no mark for this consultation ({e})`; mark-4 `no snapshot was made ({e})`
The question: the votes' sentence as it is today (it describes the request); then one of: `then it asks {intake} to erase every event and complaint of
instance {X} ({references}), and once that is confirmed {or, as --local asks, once it answers that it has no such complaint} removes the telemetry
salt, spool and references under {dir}`; `then it finishes the recorded deletion of {instance {X} | this machine's data}: it removes ... under {dir}
and asks the intake nothing`; `then it removes ... of {...} under {dir} and asks the intake nothing`; or nothing more.
The hints: `while a deletion record is there C3 queues and sends no events and complaints`; `c3 forget-me asks again, or finishes what the record
says` (these two when a record is left); `c3 forget-me --local asks the intake first when C3 has a reference, and removes the local files also when it
answers to each that it has no such complaint; without a reference it removes the local files alone`; `--public-ref <ref> names a reference` (these
two after del-1, del-5 and an unconfirmed del-2); `c3 arena --forget asks again` (after an unconfirmed forget-3, forget-4 and forget-5); `the nightly
backups there keep what was deleted for up to 14 days` (after something was confirmed). Each at most once, at the end.
Outside the set: a usage error, in the words of the command line, and the flush's own report of its events; the flush that finishes a cleanup says
del-3 or del-4 in it.

The displays (`c3 arena`, `--sent`, `c3 telemetry --status`) read without a lock and say so once: `as read just now, without the lock`.

## 8. Not promised (the operator's boundary, D5)

- Telemetry files edited, renamed or put back by hand. (Row 3 and step 1 refuse the case that would harm another instance.)
- The displays: two of their reads may be of different moments.
- An older C3 on the same folder drops the duty from a record it writes, and may make a salt beside a record (row 3).
- What the intake holds without a complaint it still knows cannot be deleted from here; `c3 forget-me --local` then ends the record and the local
  files - also for a record without duty: no command ends that one and keeps them.
- What the hub's and the intake's nightly backups keep, up to 14 days.

## Rulings after the freeze

- **T1** (F05-1). The hint about `--local` reads: `c3 forget-me --local without --public-ref asks the intake first when C3 has a reference, and removes the
  local files also when it answers to each that it has no such complaint; without a reference it removes the local files alone`. The question has the
  clause `or, as --local asks, once ...` only when the way out is open: `--local` given and no reference typed.
- **T2** (F06-1). P stands for its last reference alone: the intake removes the complaints of an instance only all together, so when it does not know
  the last one stored, it knows none before it. (An intake set back to an older copy of its data is outside.) Property I speaks of that value.
- **T3** (the code's author). `c3 arena --forget asks again` is said also after a forget-3 whose removal stopped: the key is still here.
- **T4** (GLM-5.4, on the code, F08-1). Section 5's flush is one that runs: with telemetry off, or the intake's address refused, `--flush` ends before it
  and finishes no cleanup; `c3 forget-me` does. A flush that finished one sent nothing and ends as a skipped flush does, with 1.
- **T5** (F08-2). A record without the field `phase` - an older C3 wrote it - is `pending`. That is a rule of reading, no new value of R.
- **T6** (F08-3). Q also holds the copies of `forget-pending.json` that a cut write of it left beside it: they name an instance and a reference, and
  nothing reads them. B does not speak of them.
- **T7** (Astra, on the code, F55-1). Beside a deletion record a flush folds and removes nothing of its own; it only writes its report into the last
  flush's record.
- **T8** (F55-2). A failed write takes its temporary file away again. Where the disk refuses that too, the copy stays, the next cleanup takes one of a file of Q
  (F57-3), and A does not speak of it.
- **T9** (F55-3). "S names X" is said of the salt together with the machine's name: `COMPUTERNAME` where it is set and not blank; else on Windows what Windows says,
  elsewhere `HOSTNAME`, else `/etc/hostname`, none where there is no such file. A name that cannot be read, or is no text (F57-2), beside a salt: S is unread, and no
  detached sender is started. Not promised: a process whose environment names another machine names another instance; an older C3 did so on Windows
  in a process without `COMPUTERNAME`.
- **T10** (F55-4, F55-5, F55-6). Three lines say only what the run knows. del-5: `this run found no instance with a reference of a delivered complaint, so
  it asks for no deletion of events and complaints.` After a `410`: `this run could not confirm that the key that signed it is retired
  ({e})` (F57-5: a step may take effect and report an error), and forget-4 in the same words. No time: `too little of the
  {n} s of a run was left`.
- **T11** (F55-7, F55-8, F55-9), outside the set. Producers, the flush, a complaint and the status say one wording of the record: what is recorded here,
  never what the intake got. The marker: `the marker {path} says that pid {n} is deleting the local telemetry data{ since t}`; one that cannot be read
  - every answer but "not found" (F57-1) - refuses like one whose owner lives. A complaint says when it read, not when a deletion began (F57-4). No line foretells who removes a marker. A lock record of the sender that cannot be read names nobody.
