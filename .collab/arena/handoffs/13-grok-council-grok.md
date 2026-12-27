# Handoff 13 - Grok (grok): council-grok

Date: 2026-12-16 20:18 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 33 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 9e90feca-5c3d-4791-b227-5b25f853a7d1.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: framing). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-82f00658bb284f299beb7580d01482d6.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2803b-125d-7cf1-8dcd-5af4f8b299a1` (source: events).
Brief: `.collab/arena/handoffs/07-claude-framing-votes.md` (sha256 e31dd68cdd02). Reviewed: b70e9d4, base b70e9d465e2061606e7467bd63804d0f2d060741, tree sha256 f7fdd61039de, 0 changed files.
Bridge outcome: usable reply. Wall time: 1024.2 s. Tokens: in 88183 (cached 476672), out 52186, reasoning 46551.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Warnings: required reviewers #2, #3 share lab openai - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #4, #5 share lab zhipu - each is seated because it is required (a panel otherwise seats one entry per lab); required reviewers #15, #16, #36 share lab minimax - each is seated because it is required (a panel otherwise seats one entry per lab).
Timeout: 1800 s (the default of purpose framing); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - The draft should change before it is built: three self-signed keys meet the publication rule, and the usefulness score used for seating tracks how often a model was marked. Findings: 0 blocker, 6 major, 1 minor, 1 note (F13-1..F13-8, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/13-grok-council-grok.reply.json`.
Raw event stream: `handoffs/13-grok-council-grok.events.jsonl`.
Verbatim reply follows.

---

## Framing

An open client can sign any payload. The draft says a signature does not prove a case happened, then ranks models at three keys. Decide what the page may claim. Omitted options: a GitHub-only order; merging keys that file the same outcomes; k of m voters per pair instead of one Elo; a smaller stage-1 anchor; case ids outside the git tree. To choose: the 90-day count of honest installations, whether address and arrival time are kept, and whether the switch can open on GitHub.

## 1

All-votes: three keys, 20 cases each (the daily cap), A alone proved problem 1, B did not. Weight 0.8 each. Three voters show the row, and A moves on a pair nobody else played. Seven days of key age only schedules that send. forget-me or a reinstall starts the wait again.

GitHub: the same cases from three confirm-github accounts. The account is checked. One honest account says nothing about pairs it never played.

One measure: the public order takes a voter only after GitHub confirmation, and orders a model only from about 10 confirmed voters. Key age is the wrong clock.

## 2

No name, path, task, prompt, or instance id. The event still has a durable key, judge class, player classes, purpose, and the day. A rating shares consult_ref with a consultation that already carries instance_id. Matching day, purpose, and judge joins the vote to that mark. A kept source address makes the join obvious.

Keep the separate id so a leak cannot join on instance_id. forget-me deletes both or reports that the votes remain. Store case ids only in the telemetry home. Leave purpose and judge out until a table uses them.

## 3

n/(n+5) is a fraction of a vote. The three-voter line counts a one-case key in full. Four models in one case are six pair rows. fit adds a draw of weight 1 against 1500. Three keys at weight 0.8 swamp that draw. Three at 1/6 sit under it and still display, because the provisional gate (10 cases, or a range over 200) is not in the draft.

Use one stage-1 fraction per voter per pair, weight n/(n+5) on that row, an anchor near 0.2, and resample voters. Until the confirmed set is dense, print how many of them had A ahead.

## 4

Yes. The judge is unscored and still labels every unit. A refuted blocker loses to everyone who never named it. A minor or note sits the unit out. The author-judge refutes four of A's blockers and confirms one; B named none; B wins the duel. Print that the column is bugs the author-judge confirmed, and that heavy refutation rewards silence.

## 5

Leave out key age, an influence list, purpose and judge in the payload, resampling cases inside a voter, and any public order before GitHub confirmation works. Keep the signature, the weight cap, the stage-1 duel rule, voter resampling, the range, c3 arena --sent, and a delete that fails closed.

## 6

Do (b) now. (a) ranks by mark count. When the arena page is the quality table, (d) drops the score and the yes/partial/no sort; keep failures by kind, usable share, minutes, and findings. (c) cannot repair this label: it records that the coordinator could use the reply, and the mark no is a reviewer-fault failure. 992 / 121 / 38 is about 86% yes, so a 5th percentile rises with n, and so does the seater (yes + 0.5*partly + 1) / (n + 2) scaled into [0.25, 2], times budget. The 0.84 correlation and GLM-5.3's 18 misses and one catch are the brief's numbers, not recomputed here.

Until confirmed arena votes clear a provisional line, seat on budget alone at the neutral quality weight. Leave the acceptor leaderboard. Keep exploration.

## Requested checks

RC1. Read-only, directory with a dump of the 39 rows: correlate score with mark count and with the yes rate. Settles finding #6. One hour.

RC2. Read-only on the hub host: do arena and telemetry intake keep source address and arrival time in one store? Settles finding #5. The retention setting and one sample row.

---

### Findings

- **F13-1** [major] `.collab/arena/design-stage2.md:26`, `.collab/arena/design-stage2.md:27`, `.collab/arena/design-stage2.md:30` - Three new keys can each file the daily cap of 20 fabricated cases and meet the three-voter display rule, so the all-votes order moves on a pair no honest voter played. Trigger: Three keys send arena_case events in which A alone proved problem 1 and B did not, with no GitHub confirmation. Evidence: read-code: Up to 20 cases a day are counted, weight is n/(n+5), a model is shown from 3 voters, and one Bradley-Terry fit covers all voters.; read-code: The signature does not prove the program is unmodified or that the case took place.; inferred: n=20 gives weight 0.8 per key; three such keys are the whole sample for that pair. Verify: Unit-test the hub rules with three voters and 20 identical A-beats-B duels each, and check that each weight is 0.8 and that A is ordered above B. Remedy: Show a public order only for GitHub-confirmed voters, and only once a model has about 10 of them.
- **F13-2** [major] `.collab/arena/design-stage2.md:36`, `.collab/arena/design-stage2.md:43` - GitHub confirmation binds an account to a key and does not bind the payload to a review that happened, and the work order publishes the page before confirmation exists. Trigger: Three confirmed accounts submit the fabricated cases from finding 1, or step (c) ships the all-votes fit with no confirmed voter. Evidence: read-code: Confirm-github stores a salted account hash beside the key and shows no names; the page is step (c) and GitHub confirmation is step (d). Verify: Accept a syntactically valid signed payload from a confirmed key whose problem sets match no local consultation, and confirm it enters the GitHub fit. Remedy: State on the page that GitHub proves account control only. Let the switch exist, and show an order only on the confirmed side after confirmation is enforced.
- **F13-3** [major] `.collab/arena/design-stage2.md:29`, `crates/c3-core/src/arena.rs:433`, `.collab/arena/design.md:87` - Voter weight n/(n+5), a three-voter display rule, and the stage-1 virtual draw of weight 1 are different evidence scales, and stage 2 drops the provisional gate. Trigger: The hub reuses fit() on duels that sum to at most 1 per voter per pair and displays a model at 3 voters of any interval width. Evidence: read-code: fit() starts each player with half a win against a fixed player, one meeting of weight 1.; read-code: Stage 1 marks a model provisional under 10 cases or when the range is wider than 200 points.; read-code: Stage 2 shows a model from 3 voters and does not restate the provisional rule. Verify: Call fit() with three duels of weight 0.8 and with three of weight 1/6, and compare distance from 1500. Remedy: Aggregate to one stage-1 fraction per voter per pair, set the anchor near 0.2, restore a provisional gate on voter count and range, and resample voters for the published interval.
- **F13-4** [major] `.collab/arena/design.md:11`, `crates/c3-core/src/arena.rs:372`, `.collab/arena/design-stage2.md:22` - A refuted blocker loses to every player who never named it, so an author-judge who rejects claims moves the table toward silence, and the draft's page line does not say so. Trigger: The judge confirms one blocker from A, rejects four other blockers from A, and B has no finding on those ids. Evidence: read-code: Naming a proven problem beats everyone who did not; a refuted blocker/major loses to everyone who did not name it; the judge's model is not a player.; read-code: duel_counts gives the other player each refuted claim they did not themselves name or name lower.; read-code: The only page sentence is that results are reported by installations. Verify: Unit-test duel() on that set and expect B's count 4 and A's count 1. Remedy: Print that the column is bugs the author-judge confirmed, and that a claim never named beats a claim the judge refuted.
- **F13-5** [major] `.collab/arena/design-stage2.md:19`, `crates/c3/src/telemetry/event.rs:97`, `crates/c3/src/telemetry/event.rs:267`, `crates/c3/src/telemetry/mod.rs:305` - A separate voter id blocks a join on instance_id and does not block a join of arena_case to usefulness marks on day, purpose, judge class, and player classes. Trigger: One installation sends a consultation, a rating of it, and an arena_case for the same panel on the same day. Evidence: read-code: Consultation and rating events both carry consult_ref, so the mark is already tied to the consultation.; read-code: instance_id is the SHA-256 of the salt plus the machine name.; read-code: arena_case sends purpose, judge class, and player classes, and the voter id is defined to be distinct from instance_id. Verify: Join a fixture consultation, its rating, and an arena_case that share purpose, judge class, and day, with no shared id. Remedy: Keep the separate id. Omit purpose and judge until a table uses them. Store case ids only in the telemetry home. forget-me deletes both stores or reports that the votes remain.
- **F13-6** [major] `crates/c3/src/scoreboard/routing.rs:261`, `crates/c3/src/panel/plan.rs:1192`, `plugin/skills/consult/SKILL.md:221` - When almost every mark is yes, the usefulness score rises with the number of marks, and panel seating multiplies that score by remaining budget. Trigger: A model marked yes many times outranks a model with the same yes rate and fewer marks, and a bare consultation seats on that product. Evidence: read-code: routing_rate is (yes + 0.5*partly + 1) / (n + 2), then scaled into [0.25, 2].; read-code: Draw weight is the lineage score times the plan multiplier.; read-code: Non-acceptor seats use usefulness times budget; the mark no is for a reviewer-fault failure, and a timeout is skipped.; assumed: Those figures are not in this repository. A yes rate near 86% makes the local formula increase with n. Verify: Correlate each public row's score with its mark count and with its yes rate. Remedy: Drop the score and the yes/partial/no sort from the public page now; keep failures, usable share, minutes, and findings. Seat on budget at neutral quality until GitHub-confirmed arena votes clear a provisional line.
- **F13-7** [minor] `.collab/arena/design-stage2.md:9` - The case id is kept in unspecified local state, so a copy written inside the repository joins the public vote to the project when that tree is published. Trigger: The implementation stores the id under .collab or .c3 and the operator pushes the branch. Evidence: read-code: The id is made once per case and kept in the local state, with no directory named.; read-code: The telemetry home is under the Codex home, outside the repository. Verify: After implementation, confirm the new file is under the telemetry directory and git status shows no case id. Remedy: Write case ids only under the telemetry home.
- **F13-8** [note] `.collab/arena/design-stage2.md:49`, `.collab/arena/design-stage2.md:23` - A seven-day key age is restarted by forget-me plus a new key and by reinstall, and an aged key can still upload a full day of fabricated cases. Trigger: The forger waits seven days and sends 20 cases, or deletes the key and mints another. Evidence: read-code: forget-me deletes the votes of the key, and the open question treats key age as the control for the all-votes view. Verify: Specify the age rule in a test: a key created after forget-me has age 0, and a key older than 7 days may still count 20 cases that day. Remedy: Do not add key age. A delay, if kept, belongs to the GitHub account link and still sits behind the voter floor.

### Prior findings

_(none)_

## Verdict: ADVISE

The draft should change before it is built: three self-signed keys meet the publication rule, and the usefulness score used for seating tracks how often a model was marked.

### Blockers

_(none)_

### Unproven scenarios

- The brief's 992 useful, 121 partial, 38 no, the 0.84 rank correlation, and GLM-5.3's 18 misses and one catch are not stored in this repository.
- The public Dirichlet prior (parameters, how a partial enters, and whether the 5th percentile is of the score) is not in this repository.
- Whether the hub keeps source address and arrival time beside both intakes was not visible in this repository.
- The practical cost of three GitHub accounts on the forum sign-in (phone check or similar) is not described in the draft.

### First-run checklist (observable)

_(none)_
