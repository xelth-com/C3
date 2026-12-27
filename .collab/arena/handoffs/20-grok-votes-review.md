# Handoff 20 - Grok (grok): votes-review

Date: 2026-12-17 15:12 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from -Provider, model from -Model; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (~/.grok/auth.json) - subscription (grok.com oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 12 of 37 for -Provider grok (engine applied).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: e00ae1d0-c53a-416b-b5f5-5ec0ddb6e4e0.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-a30bf6b054e64e63898f2fffe77c2be4.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28449-c8eb-70b0-86ac-77836f76f8e9` (source: events).
Brief: `.collab/arena/handoffs/19-claude-votes-review.md` (sha256 6ee80705cedf). Reviewed: 75deaac, base 75deaac9edd32659dd42e687dab61c22bd90657a, tree sha256 0de2c5bde728, 0 changed files.
Bridge outcome: usable reply. Wall time: 970.6 s. Tokens: in 148997 (cached 1995392), out 59647, reasoning 51554.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The payload, signature, notice, and the normal forget path match the contract, but a case that has started waiting can still emit its old revision, a lost key is reported as if the hub had no votes, and a missing or unreadable findings file can stick a withdrawal. Findings: 0 blocker, 3 major, 2 minor, 0 note (F20-1..F20-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/20-grok-votes-review.reply.json`.
Raw event stream: `handoffs/20-grok-votes-review.events.jsonl`.
Verbatim reply follows.

---

## 1. What leaves the machine
The case body is only `v`, `kind`, `case`, `rev`, `rules`, `units`, and players (`m`, `proven`, `lost`, `lower`). A model is sent only as the player key of the token `reviewer_class` returns (closed list or published set). `other`, `unknown`, or an unresolved Claude alias makes the whole case wait, and the private name stays in the local reason. The signing seed is not in `Debug` or the logs; on Unix the key file is created mode `0600`. Posts go to the configured intake `/v2/arena` (no redirects). Test mode refuses a non-loopback hub. `CODEX_CONSULT_TELEMETRY` off plans and sends nothing. The sender posts nothing before the notice marker is level 2. A ledger entry with `telemetry: off` is dropped before the case is built.

Hole: once a revision is due, a later wait does not stop it (finding #1). That payload still leaves the machine after the case has been ruled unsayable.

## 2. Wrong votes
The content digest, "newer decision wins", and replacing an untried revision in place match the contract. A case that is not in this read is left as it is. A read case with no duel becomes a higher rev with `units: 0`, or is dropped if the hub was never tried. The sender counts the attempt and saves before the POST; a crash resends, and the hub's `duplicate` counts as sent. The state lock is not held across that POST.

Two failures: the waiting hole above, and a missing or unreadable `findings.json` treated as no findings, which can withdraw a sent case and then not put it back (finding #3).

## 3. Forgetting
The signed `forget` is sent before the key is removed. A refusal keeps the key, sets the pending mark, and blocks planning and sending. `--local` cleanup removes the spool and the salt, not `arena.key`. Two gaps: a missing key plus a state file is reported as "never sent" and the local record is erased even when that file shows sent votes (finding #2); the floor timestamp is truncated to a whole second, so a decision in that same second is voted again under a new case id (finding #4).

## 4. Commands
Vote errors are logged and do not fail `c3 findings` or `c3 arena`. The read happens before the state lock; the send path drops that lock before the network. A second flush finds `flush.lock` busy and skips. `forget_in` holds the vote-state lock across its POST, so a findings or arena command in that window waits up to 2s and then skips the plan (finding #5).

## 5. model_key and the lists
`mistral-medium` and `devstral-medium` keep `-medium`. A later effort word still drops (`mistral-medium-high` → `mistral-medium`). Every other id still loses one trailing effort word, `-medium` included (`gemini-4-neon-medium`, `mistral-large-4-medium`). `same_model` no longer equates those two names with `mistral` and `devstral`. Arena `player_key` strips a vendor slash before `model_key`, so the vote key is `mistral-medium`. The new closed-list entries are exact public ids; any other id is still `other`. I did not find a caller that needs the old collapse.

Not read in full: `crates/c3-cli/tests/arena_votes.rs`, the rest of `votes/tests.rs` after the forget and notice tests, and the hub repository (counting lives there).


---

### Findings

- **F20-1** [major] `crates/c3/src/telemetry/votes/plan.rs:134`, `crates/c3/src/telemetry/votes/mod.rs:321` - When a counted case starts waiting, the plan records the reason and leaves every already-due revision in place. The sender then posts that payload, so a case the client has classified as unsayable still leaves the machine, including after a newer decision that was not allowed to replace it. Trigger: A case with a duel is planned (revision due, attempts 0). Before it is sent, another reply in the same case uses a model outside the closed list and the published set, or an unresolved Claude alias. The next plan sets waiting. At the due time the old payload is posted. Evidence: read-code: Kind::Waits only inserts state.waiting and does not touch state.cases or the due vote.; read-code: pick selects any vote with state due whose time has come. It does not consult waiting.; read-code: The wait test covers only a case that was never counted, then becomes counted. Verify: Plan a counted case, plan the same digest as Waits while the revision is due with attempts 0, then run send_due and confirm the old payload is posted. Remedy: While a case waits, drop every due revision with attempts 0 (nothing tried has reached the hub). Leave a revision already sent or already tried unchanged, and do not write a new one until the case counts again.
- **F20-2** [major] `crates/c3/src/telemetry/votes/mod.rs:561`, `crates/c3/src/telemetry/votes/mod.rs:645` - If arena.key is already gone, forget_in treats any remaining state as "no vote was ever sent", asks nothing of the hub, and replaces the file. That is false when the file lists sent or tried revisions: those votes stay on the hub and the local record of them is destroyed. Separately, after the hub confirms, a failed rewrite of the state still returns Deleted, leaving the key gone and the old file (with its forget mark) on disk. Trigger: Delete arena.key while arena-votes.json still has a vote in state sent or with attempts greater than 0, then run c3 forget-me. Or confirm forget, remove the key, and fail the following state save. Evidence: read-code: KeyState::Missing and a present state file saves an empty floor state and returns Deleted with the text that no vote was ever sent, without reading cases or vote states.; read-code: The key is removed only after a confirmed deletion, but a failed save of the fresh state still returns Deleted.; read-code: The test encodes the missing-key path as success and does not cover a state that already shows sent votes. Verify: Write a state with one sent vote, remove arena.key, call forget_in, and check that it returns NotDeleted, posts nothing, and leaves the file. Then repeat a confirmed forget whose state save fails and check the return is not success. Remedy: If the key is missing and any revision is sent, refused, stale, or has attempts greater than 0, return NotDeleted and keep the file, naming that the hub copy cannot be deleted without the key. Return NotDeleted when the post-confirm rewrite fails, too. Treat missing key as never sent only when every recorded revision is still untried.
- **F20-3** [major] `crates/c3/src/arena.rs:144`, `crates/c3/src/arena.rs:211`, `crates/c3/src/telemetry/votes/plan.rs:173`, `crates/c3/src/telemetry/votes/plan.rs:186` - A missing or unreadable findings.json is treated as a task that was read and has no findings. If a reply in that case is newer than the stored decision, the plan withdraws the sent vote. The next good read often has the same decided time (that reply is still the newest event), and a counted outcome replaces a withdrawal only when its time is strictly newer, so the withdrawal stays until some later decision. Trigger: A sent case whose newest stored decision is a judgment. Add a consultation on the same content key with a later when. While findings.json is missing or the read fails, run c3 arena (or findings on that task). Then make the file readable again and plan once more without a newer decision. Evidence: read-code: read_json uses fs::read(path).ok(), so any IO error is indistinguishable from a missing file and produces no note.; read-code: None becomes an empty findings list and the task is still returned. A parse error skips the task instead.; read-code: NotCounted withdraws when decided is newer. Counted then continues when the time is not strictly newer, even if the stored outcome is a withdrawal and the new outcome is not. Verify: Send one case, add a newer reply on the same digest, plan once with findings removed, restore the same findings bytes, plan again, and check the due vote is still a withdrawal. Remedy: If findings.json is missing or unreadable, skip that task the way an unreadable ledger is skipped, so the case is not read and is left as it is. Do not turn an IO failure into an empty finding list.
- **F20-4** [minor] `crates/c3/src/telemetry/votes/mod.rs:555`, `crates/c3/src/telemetry/votes/plan.rs:62`, `crates/c3-core/src/arena.rs:175` - The post-forget floor is formatted with second precision, while decision times have milliseconds. newer is a strict instant comparison, so any case whose newest decision falls later in that same UTC second than the truncated floor is planned again, under a new case id, after the hub was asked to delete it. Trigger: A counted case decided at 10:00:00.400Z and c3 forget-me at 10:00:00.800Z. The floor is 10:00:00Z. The next plan votes the case again. Evidence: read-code: time_text uses SecondsFormat::Secs. forget_in sets floor from that text.; read-code: newer parses both strings and uses a strict greater-than on the instants.; read-code: An unknown digest is voted when its decided time is newer than the floor. The floor test uses a decision a full second later, not one inside the truncated second. Verify: Set floor to a whole-second timestamp and plan a counted case whose decided time is 500ms later in that second. Expect no new case; today plan emits one. Remedy: Record the floor at millisecond precision, strictly after the forget instant (and after every decision already stored).
- **F20-5** [minor] `crates/c3/src/telemetry/votes/mod.rs:589`, `crates/c3/src/telemetry/votes/mod.rs:608` - forget_in holds the vote-state lock across the hub POST (up to 8s). plan_in waits at most 2s for that lock and then returns an error, which c3 findings and c3 arena log and ignore, so the command is delayed and that invocation does not record the decision. Trigger: Run c3 forget-me against a slow or hung intake and, during the POST, run c3 findings --severity or c3 arena. Evidence: read-code: The state lock is taken before the forget POST and dropped only when forget_in returns.; read-code: STATE_WAIT is 2s. The request budget is 8s. send_due's pick saves and releases the lock before its POST.; read-code: after_decision runs in the findings command after the findings file is written and calls plan_in. Verify: Hold the intake open during forget_in and time a concurrent plan_in. It should fail at about 2s with the lock-busy error, and the decision should be absent until a later plan. Remedy: Record the pending forget mark, release the state lock, post, then take the lock again to apply the answer, as send_due does.

### Prior findings

- F08-1 - still-open - Still true and accepted: a signature does not prove a review happened.
- F08-2 - fixed - The case payload has no purpose, judge, or day. Co-arrival is the accepted remainder.
- F08-3 - fixed - The contract caps a voter on the whole table, b/(5+sum of b), not per pair.
- F08-4 - fixed - Shared-draw weight 1/4, then 1/(k-1), then the voter divisor, are all specified.
- F08-5 - fixed - The contract puts disconnected models in separate groups with no order between them.
- F08-6 - still-open - Places now need 10 confirmed voters, but identical voter resamples can still have a zero-width range.
- F08-7 - fixed - A read case with no duel is a higher rev with units 0. Finding #3 is a bad trigger for that path, not a missing message.
- F08-8 - still-open - The judge field is gone. Author-judge refutation still moves the table; the design says the page names it.
- F09-1 - still-open - Fresh keys still count in the all-votes fit. The bounded fit is admin-only.
- F09-2 - still-open - GitHub confirmation still does not bind a payload to a review that happened.
- F09-3 - still-open - purpose, judge, and day are gone. Co-arrival and a GitHub link can still associate a vote with an installation. Accepted.
- F09-4 - fixed - Votes are deleted first; an intake failure leaves a pending transaction the next forget retries. The key stays if the vote deletion is not confirmed.
- F09-5 - fixed - A shared-only draw keeps weight 1/4 before the voter divisor.
- F09-6 - fixed - Same as F08-5: no cross-group order in the contract.
- F09-7 - still-open - Author judgments still decide credit. The design names the lean; it does not remove it.
- F09-8 - fixed - A case that loses its last duel emits a withdrawal rev instead of silence.
- F10-1 - fixed - The signature covers the payload bytes, which include case and rev. A lower outcome emits a new rev. An edited rev would not verify.
- F10-2 - still-open - Separate voter id only. Co-arrival of a vote and that day's events is still possible and is accepted.
- F10-3 - fixed - The key is removed only after the hub confirms. --local cleanup does not delete arena.key. Finding #2 is the case where the key is already gone.
- F10-4 - still-open - The divisor is now global, but one heavy voter still approaches weight 1 and a one-duel voter stays at 1/6.
- F10-5 - still-open - Places start at 10 confirmed voters and ratings are null before that. The virtual draw of weight 1 is still in the fit.
- F10-6 - still-open - Key age was removed, so it no longer blanks the page. Fresh keys can still vote. Accepted.
- F10-7 - fixed - One GitHub account's keys are one voter in both views.
- F10-8 - fixed - The vote has no judge field, so two judge families are not forced into one class.
- F10-9 - fixed - purpose is not in the payload and no counting rule uses it.
- F10-10 - fixed - A model outside the closed list and the published set makes the whole case wait instead of being sent as other.
- F10-13 - still-open - The counting rules still reward a refutation with losses for the finder. The design says the page names the judge's lean.
- F12-1 - still-open - Three fresh keys can still meet the all-votes side. Accepted: a review cannot be proved.
- F12-2 - still-open - A client can still withhold a case. Nothing in this side detects a gap.
- F12-3 - still-open - There is no key age and no hardware binding. Accepted.
- F12-4 - still-open - The payload no longer carries the fingerprint fields. Joining by arrival batch is still possible and accepted.
- F12-5 - fixed - Weight is no longer per pair toward 1. One voter's total is sum/(5+sum), and the range resamples voters.
- F12-6 - still-open - Same author-judge direction as F10-13. The page text is the hub's, not this diff.
- F13-1 - still-open - Three unconfirmed keys can still publish on the all-votes side. The bounded fit does not change that view.
- F13-2 - still-open - A confirmed key's signature still does not prove the consultation happened.
- F13-3 - still-open - Display now waits for 10 confirmed voters. The fit still mixes voter weights with an anchor of weight 1.
- F13-4 - still-open - A refuted claim still scores against its claimant versus everyone who did not name it.
- F13-5 - still-open - No shared id. purpose, judge, and day are gone; co-arrival remains and is accepted.
- F13-7 - fixed - The case id and the state file live under the telemetry home, not in the project tree.
- F13-8 - fixed - The seven-day age rule was removed, so forget-me cannot restart it.
- F14-2 - still-open - All-votes still accepts a self-signed key per voter. GitHub collapses keys of one account.
- F14-4 - still-open - Each duel now weighs 1/(k-1) and the range resamples voters. Duels from one case are still one fit, not one observation.
- F14-5 - still-open - The judge is still excluded as a player and still settles refutations. The design says to name that.
- F15-3 - fixed - A voter's total weight is sum/(5+sum of every duel), so it no longer grows without limit across pairs.
- F15-4 - still-open - Unjudged findings still score nothing and refutations still count against the finder.
- F15-6 - still-open - An unconfirmed key is a full voter in the all-votes fit. Confirmation does not prove the case.
- F16-2 - still-open - The new key signs the vote. Nothing proves the binary is a real installation. Accepted.
- F16-3 - still-open - Under b/(5+sum b), fifty one-duel keys still outweigh one fifty-duel voter by several times.
- F16-4 - still-open - 1/(k-1) stops a ten-model case weighing 45. Those duels are still separate terms in one fit.
- F16-6 - fixed - The first-run notice and the one-time votes paragraph name arena votes, and forget-me sends the signed forget.
- F16-7 - still-open - A coordinator's refutation still moves other models. Not re-filed.
- F17-2 - fixed - case_duels multiplies each duel by 1/(k-1), so a four-player case is not six unweighted games.
- F17-3 - still-open - Same refutation rule as F13-4. The lab exclusion is only by family of the judge's own model.
- F17-4 - fixed - The notice names the votes. forget-me deletes them with the key only after the hub confirms, and blocks sends while a deletion is pending.
- F17-7 - fixed - The contract states separate groups and no order between groups that never met.

## Verdict: HOLD

The payload, signature, notice, and the normal forget path match the contract, but a case that has started waiting can still emit its old revision, a lost key is reported as if the hub had no votes, and a missing or unreadable findings file can stick a withdrawal.

### Blockers

- **F12-1** (prior, still-open) `.collab/arena/design-stage2.md:29` - All-votes table is Sybil-trivial: 3 fresh keys outvote the 3-voter publication threshold; signatures only bind a key to its own claims.

### Unproven scenarios

- The hub repository was not read, so the three fits, the group split, and the page text are taken from stage2-contract.md only.
- No run was executed: the withdrawal-stuck path and the same-second floor path are from the control flow, not from a fixture.
- crates/c3-cli/tests/arena_votes.rs and the later vote tests were not read, so a test may already cover part of finding #1 or #2.
- Whether Windows often fails fs::read on findings.json was not measured.

### First-run checklist (observable)

_(none)_
