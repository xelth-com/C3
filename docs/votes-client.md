# The arena votes client, variant B: what C3 owes (ruled 2026-12-20; the GitHub commands 2026-12-22)

**Status: written before the code; ruled 2026-12-20 (R1-R39 in `.collab/votes-b/state.md`); nothing shown yet.** The
object of acceptance is the client's BEHAVIOUR - what `c3` does with the telemetry home, the records and the hub -
under the frozen text `.collab/arena/votes-b.md`, the rulings R1-R39 and the accepted crate `crates/c3-votes`. No
promise is added: each sentence names its source and its falsifier; what nothing can falsify is "Not promised".
Tests, fixtures and CI are instruments, listed apart (H1).

Falsifiers: **[L]**/**[B]**/**[A]** a vector of `ledger.json`/`base.json`/`answers.json` (`crates/c3-votes/vectors/`);
**[L2]**/**[K]**/**[R]**/**[G]** of `ledger2.json`/`keyfile.json`/`rows.json`/`github.json` (`crates/c3-votes-client/vectors/`); **[M]** a
step of the model (`votes_model.rs`); **[P]** a planted fault; **[FS]** a real file system; **[I]** `c3` against a
loopback hub.

Since 2026-12-21 the page `.collab/votes-b/deletion.md` (frozen) decides the deletion of events and complaints and every line the client says; where an
obligation below words a line otherwise, that page stands. Since 2026-12-22 the rulings R48-R63 (`.collab/votes-b/github.md`) give the two GitHub
commands their code: R23 is lifted, K24-K27 are new.

## The client's obligations

What it keeps on disk
- **K1** The votes' files lie in `telemetry_dir()` - `arena.key` or `arena.key.retiring`, `arena-msg/<voter>/<name>`,
  `<name>.ok` - with the locks `arena.key.lock` and `arena-send.lock` (the sender's own); `notice-shown` stays where it is today. `arena-votes.json`,
  `arena-plan-owed/`, `arena.key.no-key-*` are never read or written. (§4, R11) [FS: listing after each scripted run]
- **K2** A key file is written as seed (64 lowercase hex), LF, intake, LF; it holds a key when line 1 (BOM and white
  space at both ends removed) is 64 hex in either case and line 2, trimmed, is not empty. (§4, NP2, R31, R35) [K]
- **K3** Key files change only by `make`, `retire(k)`, `drop(k)`, each under `arena.key.lock` and naming the key it
  expects; the lock is never held across a request; a false condition changes nothing; no lock, or a failure at the
  first file change, changes nothing and is said; `drop` removes `arena-msg/<k>` first. (§4, note a, R11) [R; M; FS: a
  failure planted at each file change]
- **K4** A key-state read is one step under the lock (retiring, else active, else none) and a row acts on one read; a
  read without the lock, or of a key file that holds no key or cannot be read, is a failed step: C4 ends nonzero, no
  mark, the sender does nothing, C2 makes no snapshot and says so once. (E1, R12) [R `key_view`; FS; M]
- **K5** A message file is the due time (decimal seconds), LF, the body, LF, written beside and renamed; only the due
  time is rewritten, and only in a queued file still there. A sender that finds no key removes every folder; one that
  finds an active and usable key removes every folder of another voter, and in its own a file that does not read so,
  whose name is not its payload's or whose `key` is not the folder's voter, and a queued `<name>` beside `<name>.ok`;
  any other sender removes nothing. (§4, E10, R27, R33) [R `c0`, `message_file`; FS: planted files; M search 4]
- **K6** If C2 prunes, it removes only `.ok` files of case-form snapshots of the same case whose tokens are a strict
  subset of the new one's - never a queued file, never an `over` file. (§4) [R `prune`; FS]

What it makes, and when
- **K7** `allowed` is read once when a run starts: the build's switch, the run's telemetry switch (environment and
  `--telemetry`; no switch of the votes alone, R16), `notice-shown` at level 2 (R18); never in a child run, a
  reviewer's worktree or under the plugin's spelling (R15). (§1, G1, R32) [R `allowed`; I: telemetry off]
- **K8** An allowed consultation runs `make` at its start and remembers the key it answers with if usable; at its end
  it reads the state once and writes `"arena": mark(k)` into its ledger entry only when the active key is the
  remembered one; else, and in a run not allowed, no mark. A mark is never changed; in a panel, per member (R17).
  (§1, C1, C1e, C1x, R37) [B `mark`; R `c1e`; M planted `c1e_ignores_remembered`; I]
- **K9** C2 runs only at the moments of note f, after a successful read showing a usable key: for every case that is
  mine, contested and decided it makes the snapshot and writes `<name>` due within 24 h (R14) unless `<name>` or
  `<name>.ok` is there (both there: the `.ok` stands, the queued one is removed unsent); a failed write queues nothing,
  leaves nothing beside, says one line, the run goes on. (G5, C2, E6, E10, note f, R30, R36) [L: all 14; R `c2_write`; FS: unwritable folder, failing rename; M]
- **K10** A snapshot is a pure function of (records, key, rules number - which stands for the build's tables, R19):
  case id and tokens per §1 and §8 from the values of the two files (R20), the task as its directory entry is spelled; the sent outcome by `case_vote`, each
  player named `player_key(token)` per E9 from the build's own tables (R5, R22), contested by player keys before
  anyone is left out (E8), `arena` compared after §8's trimming, byte for byte (R6); empty unless whole (E5) or when
  two names coincide (R22); `over` past a limit of §7. `RULES = 2` since 0.4.0, 1 before (R19): more
  names, the same counting. (§1, §7, §8, R25, R34) [L, L2, B]
- **K11** Stage 1 - for the snapshot and the local table alike - takes a case's replies in the order (`n`,
  `consult_id`), replays status, judged severity and link from the history as R21 says (it wins over stored members),
  and the evidence follows every link any event ever named. Only the local table also counts a stored link of a finding
  whose history names none (builds before 0.2.24). (§1, E2, R21, R25, R36, R38) [L `ledger-e2-tied-n`; L2]

What it sends, and when
- **K12** A sender runs in the process, at the end of an allowed run of `c3 consult` (once per panel, R17), of
  `c3 findings` that wrote a decision, and of `c3 arena`, after the run's own output; C4 also tries C5. Nothing else
  sends - no detached sender, not `c3 telemetry --flush`. The background of `c3 consult --detach` IS that run: it has
  its starter's telemetry switch, and is allowed only if its starter was (R39). (note h, R13) [I: requests counted per
  command; a background run]
- **K13** The sender takes a try-lock (held elsewhere: it does nothing; not to be had: nothing is sent, and it says so) and acts by C0 on one read: none - removes every
  folder under `arena-msg/`; active and usable - removes the other voters' folders, then C3 for the due messages (a
  due time more than two days ahead counts as due, R14); active, not usable - nothing; retiring - C5, no case message.
  It stops at the first no-answer, `503` or `429`, after a `410` (C7 first), and within the bounds of R13; what it did not
  reach stays queued. (C0, note d, R13, R14, R27, R28) [R `c0`, `stops`; M searches 1, 7; planted "a sender with a key that is not usable"]
- **K14** C3 POSTs the file's body unchanged to `<intake>/v2/arena` of the signing key, one request per message; every
  request but those of K24 is one of forms 1-3 of §7 (case, `over`, `forget`), signed over `c3-arena-v2\n` and P. (C3, G2, G6, §7)
  [I: the hub runs `c3_votes::check_request`; M planted "a forget to the run's intake"]
- **K15** An answer is sorted by `c3_votes::classify` and handled by §7's table: confirmed - `<name>.ok`; `410` - C7
  for the signing key; `400/401/403/413` - due in a day; `429` - due at now plus the delay (R4); anything else (`503`
  too, no answer, a `200` not confirmed) - kept as it is. An answer for a file that is gone, or whose `.ok` is there,
  changes no message file but removes a leftover queued one. A sender never changes its run's exit code; it says one
  line on the run's own output. (§7, E7, E10, R4, R13, R26, R28) [A and R `on_answer`; FS]

Forget, a lost key
- **K16** C4 (`c3 arena --forget`; the first step of `c3 forget-me`, `--local` too) has no precondition before `retire`,
  goes round until the files show no key (at most eight rounds), stops nonzero at the first failing step - a key file
  that holds no key among them, named (R12) - and ends zero only with no key file left; `c3 forget-me` goes on whatever
  C4 ended with, never touches a key file or `arena-msg/` in its other steps, ends nonzero when C4 did. (C4, notes a,
  b, P5, R29, R12) [R `c4`, `c4_after`; M searches 1, 8; planted "C4 stops after the first drop"; I]
- **K17** A `forget` is signed only with the key read from `arena.key.retiring` and goes to that key's intake;
  confirmed - `drop(k)`; otherwise the file stays. (G6, C5) [R `on_answer`, `drop`; M; planted]
- **K18** After `retire(k)`, a run that starts later writes no mark of k and signs nothing with k but the `forget`.
  (G6) [M]
- **K19** A `410` to a request signed by j: j active - `retire(j)`, then C5; j retiring - C5; another key - nothing.
  (C7, §7) [R `c7`; M planted "the C7 of draft 1"]
- **K20** A key file gone or holding no key: nothing is sent and `c3 arena` says so; `c3 arena` and `--sent` show only
  what the files hold. (note e, NP2, E7, R12) [FS]

What it never sends or stores
- **K21** Of the records only the case id, the tokens, the rules number and the sent outcome (or `over`) leave; the seed
  is never printed, logged or in a `Debug`. (G2) [I: every captured body decodes as one of the forms; the seed's hex is in
  no output and in no file but the key files; unit on `Debug`]
- **K22** Why a message is still queued is not kept. (E7) [FS listing]

The GitHub commands (`c3 arena --confirm-github`, `--forget-github`)
- **K24** A GitHub request is made and sent only by its command, in an allowed run, signed with the usable active key,
  to that key's intake. (G1, C6, R49, R50) [G `c6`; I: requests counted per command]
- **K25** The nonce is made new for each run of `--confirm-github` from the system's random source and is not written to any
  file; nothing of an attempt, a code or an answer is stored. (note g) [FS listing; I]
- **K26** Every answer to the three requests is handled by §7's table and R51, and the command's exit code and lines
  are those of R54. (§7, note g, R51, R54) [G `after`, `turns`; I]
- **K27** The code and the address are printed only by `--confirm-github`, only after a confirmed `link`, the address
  only as R52 allows; no line, debug output or log holds the key's seed; C3 puts the nonce into no line of its own
  making. What the hub sent - its words through the renderer every answer goes through, its address through R52 - is
  printed as it came, whatever it repeats. (R46, R52, R57) [unit; I]

The switch
- **K23** A run that is not allowed makes no key, mark, snapshot or case message and sends nothing queued; the deletion
  (C4 with its C5) runs whatever the switches say. (G1, C1x, NP5, NP10, R15, R16)
  [R `allowed`; I: `CODEX_CONSULT_TELEMETRY=off` - the telemetry home changes only by C4]

## The shape that makes this checkable

- `crates/c3-votes-client` (its dependencies and features as R11 lists them) holds the pure functions, each with
  named results:
  - `words`: `Key::from_seed` (public key, voter id by `c3_votes::voter_id`, `mac`), `mark`, `case_id`, `token`. [B]
  - `canon` (records feature): §8's `F`, `B` and the canonical texts of replies, findings and events from the raw JSON
    values with R20 - never from `ReplyRecord` or `Finding`, which trim, coerce and default; the case digest is stage
    1's, of the key it grouped the case by (R34). [B, L2]
  - `cases` (records feature): for EVERY group of eligible replies (`ledger-e8-left-out` is contested with one player,
    which stage 1 does not list as a case) the predicates, the evidence and `snapshot -> NotMine | NotContested |
    NotDecided | Message(CaseMessage) | Refused(error)` (a rules number of 0 or no token: cannot occur while `RULES` is not 0
    and a case that is mine has a reply) through `CaseMessage::snapshot`; stage 1's order and replay from `c3-core`
    (R21); the build's name function (in `c3`: closed lists, an EMPTY published set, R5, R22) enters as an input.
    [L, L2]
  - `rows` (no records; the adapter uses it without the feature), the functions of `rows.json` (its README names
    every input and result): `key_view -> None | Active(k) | Retiring(k) | NoKey(file) | Failed`, `allowed`, `usable`,
    `make`, `c1`, `c1e`, `retire`, `drop`, `c0 -> SenderPlan`, `stops`, `message_file`, `c2_write`, `prune`,
    `on_answer -> {file: RenameOk | DueAt(t) | Keep | RemoveQueued, key: C7(j) | Drop(k), exit: Nonzero}`, `c7`, `c4`,
    `c4_after`. [R, A, M, P]
  - `github` (R55): `c6 -> Refused(reason) | Make | Go(k)`, its reason from `rows::not_allowed`, the function `allowed` is
    made of; `after` - §7's third column; `Turns` - the turns of R51, given the seconds since the answer to `link`. [G]
- The edge, in `crates/c3/src/telemetry/votes/`: `files` (the lock, key and message files, a listing as a value),
  `wire` (POST giving raw status, body bytes and `Retry-After`; no redirect; R13's bounds), hooks (C1/C1e in the
  consult orchestration before the ledger commit; C2 after `c3 findings`, `c3 consult`, `c3 arena`; the sender in
  the same process at the run's end; C4 for `c3 arena --forget` and `c3 forget-me`; C6 for the two GitHub commands).
- From `c3-votes`: `CaseMessage`, `Outcome`, `Player`, `Model`, `Token`, `CaseId`, `Payload`, `encode_body`,
  `signed_bytes`, `message_name`, `voter_id`, `classify`, `Limits::V2`; the client adds no wire rule.
- E2's tie-break lives in stage 1 (`ReplyRecord` gains `consult_id`; `task_cases` sorts by (`n`, `consult_id`)), so the
  table and the votes read one order; R21's replay is ONE function that stage 1 and `cases` share.
- The model: as `CrateRows` does for the hub, a `ClientRows` adapter in `crates/c3-votes/tests/` (its `src` untouched,
  R11) runs `rows` on every client transition the explorer takes (sender start, C2's write, C1e, C4's read, `retire`,
  `drop`, an answer) and must give the model's successor; planted spoils of `rows` must be found.

## Instruments (not the object)

- Unit: `words`/`canon` against `base.json`; `cases` against `ledger.json` and `ledger2.json` (predicates, names, seen,
  outcome, payload, name, sig, body); `rows` against `rows.json` (its `on_answer` covers `answers.json`); the key file
  reader and writer against `keyfile.json`. The client's vectors are written by
  `.collab/votes-b/tools/vectors_client.py`, by a worker who does not read the client's code.
- FS, Windows and Linux: the two assumptions (a second process holds the lock; a failure planted before, at and after
  each write, rename, remove); put-back key files; both message names; garbage files. Model: `ClientRows`, planted.
- I: a loopback hub running `check_request` and `hub_step` in memory: consult -> mark, findings -> queued, sender ->
  `.ok`, forget -> retired and gone, telemetry off -> nothing, requests per command. CI: the eleven `#[ignore]`d
  searches (`CARGO_PROFILE_TEST_OPT_LEVEL=2 cargo test -p c3-votes --test votes_model -- --ignored`, ~2 min, ~1 GB) on
  Linux when the crate, the model or `rows` change; the test that pins the tables to `RULES` (R19). Shown: nothing yet.

## Rulings (`.collab/votes-b/state.md`)

- O1 -> **R11**: files, lock, the new pure crate.
- O2 -> **R12**: a failed step; the user removes it.
- O3, O4 -> **R13**: in the process, bounded.
- O5 -> **R14**: uniform within 24 h; two-day cap.
- O6 -> **R15**: children are not allowed.
- O7 -> **R16**: no separate switch.
- O8 -> **R17**: per member; once per panel.
- O9 -> **R18**: level 2, new text.
- O10 -> **R19**: `RULES` pinned to the lists and the counting (1; 2 since 0.4.0).
- O11 -> **R20**: string, integer, else empty.
- O12 -> **R21**: one replay function.
- O13 -> **R22**: `player_key(token)`; duplicates empty.
- O14 -> **R23**: GitHub out; lifted by **R48**.
- O15 -> **R24**: sentences after; 14 days said.
- Vectors -> **R12**, made exact: a file that holds no key.
- Vectors -> **R15**, made exact: no fourth condition.
- Vectors -> **R20**, made exact: an integer; a parent; a slot.
- Vectors -> **R25**: two readings, one rule.
- Vectors -> **R26**: due.
- Vectors -> **R27**: the sender's removals follow C0.
- Vectors -> **R28**: after a `410`.
- Vectors -> **R29**: C4's end.
- Vectors -> **R30**: C2 without a snapshot.
- Vectors -> **R31**: reading a key file.
- Vectors -> **R32**: the notice level.
- Vectors -> **R33**: what a message file is.
- Vectors -> **R34**: one key, one digest; replaces R25 for the case key.
- Vectors -> **R35**: a mark on the second line.
- Vectors -> **R36**: records stage 1 cannot read.
- Vectors -> **R37**: comparing intakes.
- Measured -> **R38**: a link no event names; the local table only.
- The GitHub commands -> **R48-R63** (`.collab/votes-b/github.md`).

## Not promised

From the text: NP1, NP2, NP4 (a renamed task is a new case), NP5, NP6 (counts and empty snapshots reach the hub),
NP7, NP8, NP9, NP10, NP11, NP12 (whoever types the code); NP3 is the hub's. By the rulings: an interrupted
`--confirm-github` may still be confirmed - the attempt lives at the hub until it runs out (R51); what a stopped sender left queued waits for the next allowed
run (R13, NP10). Found here: a rename the disk did not keep (G7 covers message files; a lost `retire` comes back as an
active key and ends by C7); a mark stays in the ledger and in git history after a deletion, meaningless without the
key (note c); another program holding a file on Windows turns a step into a failed one (K4), so C4 may have to run
again; a consultation whose read at its end failed (K4), or whose run was not allowed (K7), stays without a mark for good,
so no case it belongs to ever counts with players; records written by hand or by another build go into the canonical text as they are; of two `c3` at once, what one queues
while the other clears a lost key's folder can go with it, and is made again at the next reading of its task; the hub's nightly export
keeps for up to 14 days what a `forget` removed (R24).

## The existing module (0.2.24, switched off) and what touches it

| File | Lines | What it does | Verdict |
|---|---|---|---|
| `votes/mod.rs` | 1838 | plans, owed plans, forget marker, key/state binding, `send_due`, `forget_in`, `--sent`, status lines, GitHub (`confirm_github`, `link_and_wait`, `forget_github`, `unlink_in`) | DELETE, the GitHub parts included (R23); REUSE only the `switched_on` gate |
| `votes/key.rs` | 343 | key file, Ed25519, voter id, randomness | REUSE `read_key`'s line reading and `write_owner_only`; DELETE `c3-arena-v1` signing, `envelope`, `key_or_make` (no lock), set-aside names, the nonce helpers, uuid randomness |
| `votes/plan.rs` | 654 | revisions, floors, plans | DELETE |
| `votes/read.rs` | 480 | records -> cases | REUSE `player_m` (R5, alias checks, pattern) on an empty published set; DELETE `read_task` (drops unmarked replies, counted cases only), `outcome_of` (16 KiB, "waits"), `contract_problem` |
| `votes/send.rs` | 267 | POST, v1 verdicts | REUSE `post` (no redirect, bounds) with raw bytes and raw `Retry-After`, and `loopback`; DELETE `Verdict` |
| `votes/state.rs` | 591 | `arena-votes.json` | DELETE (§4: never read or written) |
| `votes/tests.rs`, `walk_tests.rs` | 2775, 1093 | v1 tests | DELETE; REUSE scratch-home helpers |
| `votes/testdata/stage2-vectors.json` | 39 | v1 vectors | DELETE (named in a comment at `c3-core/src/arena.rs:1732`) |
| `c3-cli/tests/arena_votes.rs` | 637 | v1 end to end | REWRITE; REUSE `spawn_hub`, `reply`, `finding`, `scratch` |

Call sites (all under `crates/`): `c3/src/telemetry/mod.rs:22`, `:236-264` (`:237`), `:269-281` (`:275`);
`c3/src/telemetry/spool.rs:1498-1507` (`flush_now` sends votes, `:1505` - against note h), read at
`c3/src/cli/telemetry.rs:351`; `c3/src/telemetry/complaint.rs:41`, `:644`, `:658`, `:680`, `:702`, `:944-951` (votes in
the middle of a forget - C4 must come first); `c3/src/cli/telemetry.rs:149-166`, `:202-226`, `:232`, `:558`,
`:563-576`, `:602`; `c3/src/cli/arena.rs:28-40` (`--confirm-github`, `--forget-github`: DELETE, R23; no `--forget`
yet), `:62-68`; `c3/src/arena.rs:304` (C2 of `c3 arena`); `c3/src/findings_tool/mod.rs:1643` (C2 of `c3 findings`),
`:1351`; `c3/src/consult/orchestrate/mod.rs:6840-6847` (the entry's `"telemetry"` member: C1e's mark goes here, before
the commit), `:7161`; `c3/src/panel/run.rs:1631`; `c3-cli/src/main.rs:274`, `:322-324` (child gates; the two GitHub
forms go, `arena --forget` is owed). Stage 1 and tables: `c3-core/src/arena.rs:46-66` (`ReplyRecord`: no
`consult_id`, `telemetry_on`), `:272` (`used_findings`: today's `same_as` only), `:434` (`sort_by_key(|r| r.n)`, E2);
`c3-core/src/findings.rs:177`, `:354` (stored members); `c3/src/telemetry/classes.rs:386-388` (`model_token` reads
`published_ids()`, which E9 excludes).

User-facing texts: `c3/src/telemetry/mod.rs:54`, `:66-68`, `:72` (notice, level 2); `c3/src/cli/arena.rs:28-38`
(help); `c3/src/telemetry/votes/mod.rs:85-86`; `c3/src/telemetry/complaint.rs:673`, `:681`, `:683`;
`c3/src/cli/telemetry.rs:163`, `:205`, `:226`; `README.md:596-599`, `:1069-1070`;
`plugin/skills/consult/reference.md:101-102`; `CHANGELOG.md` (history, unchanged).
