# Handoff 02 - GLM (zcode): reply-zai

Date: 2026-12-30 08:25 local. Author: GLM (zcode) (model GLM-5.4, effort max), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (/home/radxa/.local/bin/zcode); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (usable reply 59 min ago).
Effort: max sent (requested max, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 6c55e447-bbab-444f-b85b-3e1fd174f61e.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: decision). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file /tmp/codex-consult-prompt-13f4a18f2bae4228b7581a5edc2c3c7f.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `/tmp/c3-kimi-wt-b595bdc6e5c44880951e2a72a4bf3663` of HEAD 9c67becae1b569c32cbe986d346dd7947faca84c (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_e46bba25-cc10-4e3f-8ca1-d041c7a32ea4` (source: events).
Brief: `.collab/council-process/brief.md` (sha256 b9573588a22b). Reviewed: 9c67bec, base 9c67becae1b569c32cbe986d346dd7947faca84c, tree sha256 5b25715a8903, 0 changed files.
WARNING: the main working tree changed during the review (fingerprint before/after differ); the reviewer read its throwaway worktree, not the live tree.
Bridge outcome: usable reply. Wall time: 670.3 s. Tokens: in 730778 (cached 653824), out 41693, reasoning 0.
Engine turns: 1.
Warnings: the main working tree changed during the run (58 files: .claude-plugin/marketplace.json, CHANGELOG.md, Cargo.lock, Cargo.toml, README.md, ...) - the reviewer ran in a throwaway worktree, the change is not the reviewer's.
Timeout: 3600 s (the default of purpose decision); continuation after a timeout kill: up to 900 s.
Verdict: ADVISE - The three context files the brief names are missing from the worktree and the live checkout, so the 13 candidates and rules 0-5 cannot be ranked; the reply gives the ledger facts any pick must survive and three labelled substitutes. Findings: 1 blocker, 0 major, 0 minor, 4 note (F02-1..F02-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-zcode-reply-zai.reply.json`.
Raw event stream: `handoffs/02-zcode-reply-zai.events.jsonl`.
Verbatim reply follows.

---

**0. What I could read.** The three context files the brief names exist in neither this worktree nor the live checkout (`/home/radxa/C3/.collab/` has no `council-process/`). I never saw the 13 candidates or rules 0-5 and will not guess them (finding #1); the picks below are substitutes, labelled.

**1. Take / take changed / leave**

*Q1, per candidate and per rule: not answerable as posed* (finding #1). By family:

- **Digest candidates (13, unseen): leave by default.** Deciding factor: the brief names no ledger number for any. Failure mode of taking: a rule whose effect can never be read stays forever.
- **Wave rules 0-5 (unseen): take changed, at most one.** `workers-waves-1-3` ran 24 acceptance consults in 15 waves over 42 h; consults 7-16 were ten consecutive REJECT/HOLD, nine from one reviewer, yet 238 of the task's 258 findings ended `verified` and 210 carry blocker/major. Deciding factor: the chain was long because the work was defective, not the reviewer. Failure mode of a count-based stop: stopping with proven blockers open.
- **Workers that wait: leave.** `plugin/skills/coordinate/SKILL.md:226-233` already says how; no ledger field separates a worker's wait turns from work turns (`run.json` holds `usage`, `turns`, `tool_calls`). Deciding factor: unmeasured. Failure mode of taking: context spent on a cost nobody can see.

**2. Up to three picks, ranked (substitutes until the digest is readable)**

1. **End a review chain on evidence, not count** (finding #2). Six lines into `plugin/skills/consult/SKILL.md` after line 214; out: the lab-ladder sentences, lines 129-135, to `reference.md`. Number: tail waves per task - waves after the last that raised a new, verified blocker/major. Read: `.collab/<task>/sessions.json` `codex.consults[]` (`purpose`, `when`, `finding_ids`) joined to `findings.json` (`status`, `severity`, same-as link). Judged after 10 tasks; removed if the tail shrank by under one wave.
2. **Displace, never append** (finding #3). Every `SKILL.md` is held under 20,000 characters (`crates/c3-cli/tests/hook_codex.rs:109`), so each rule names the text it replaces. `coordinate/SKILL.md` lines 15-26 become 3 lines pointing at `hosts.md`. Number: headroom by `wc -c`, judged at once by the size test - no ledger number exists. Failure mode: text beside the skill is not read when needed.
3. **A size gate at the first review, conditional** (finding #4). The flagship chain opened on a 341,817-byte, 25-file patch (`sessions.json:905-912`). Two lines into `consult/SKILL.md` after line 73, only if RC4 shows large first patches taking twice the waves. Number: acceptance waves per task and uncached reviewer input tokens, both in `sessions.json`. Judged after 10 tasks. Failure mode: more briefs, the same tokens.

Cost sides are in no ledger (finding #5): all numbers are benefit-only.

**3. Strongest argument against pick 1**

It optimises the only cheap part of the chain, and its judge is interested. The stop could save at most waves 13-15 (6 consults, about 3 of 42 h), and only if the 6 blockers and 9 majors claimed at consults 18-22 were repeats or judged lower; new verified findings there mean it saves nothing. `New` is the coordinator's `--same-as` call - by the party that gains from stopping. The real cost sat upstream, in a 342 KB first patch, which pick 1 does not touch.

## Requested checks

- **RC1** (finding #1) - `/home/radxa/C3`, read-only: `ls -la .collab/council-process/ .collab/council-process/context/`. Files listed: the digest exists, stage it; else it is nowhere on this machine. 1 min.
- **RC2** (finding #3) - repository root, read-only: `wc -c plugin/skills/*/SKILL.md`. Under 1,500 spare characters on `consult`: picks 1 and 3 need their removals. 1 min.
- **RC3** (finding #2) - repository root, read-only: `c3 findings --task workers-waves-1-3 --list`; count findings of `source.consult` 17-22 that are `verified`, blocker or major and not same-as linked. Few: pick 1 trims the tail; many: it moves nothing. 10 min.
- **RC4** (finding #4) - repository root, read-only: for each `.collab/*/sessions.json`, pair the first acceptance consult's `diff.bytes` with the task's acceptance waves (grouped by `when`). Twice the waves above a break point admits pick 3; none drops it. 20 min.
- **RC5** - repository root, read-only: count `Bash` calls in `.collab/*/work/*/events.jsonl` running `c3 ... --status` or `sleep`. Non-trivial: worker waits become measurable; near zero: that family stays out. 15 min.

---

### Findings

- **F02-1** [blocker] `.collab/council-process/brief.md:4` - The three context files the brief names (skills-digest.md with 13 candidates, waves-by-severity.md with rules 0-5, workers-that-wait.md) are absent from the consultation worktree and from the live checkout, so no reviewer given this path can rank the candidates or the rules; question 1 is unanswerable as posed. Trigger: Any council member opens .collab/council-process/context/ in a worktree of HEAD 9c67bec or in /home/radxa/C3. Evidence: ran-command: Only brief.md is listed; there is no context/ directory.; ran-command: File not found: the directory does not exist in the live checkout either.; ran-command: Only .collab/council-process/brief.md matches. Verify: In /home/radxa/C3 run `ls -la .collab/council-process/ .collab/council-process/context/` (read-only). Remedy: Stage the three files into every council worktree and re-run the council on them; before reading any reply, check it names at least three digest candidates - a reply that ranks them without the files invented them.
- **F02-2** [note] `plugin/skills/consult/SKILL.md:214`, `plugin/skills/consult/SKILL.md:129`, `.collab/workers-waves-1-3/sessions.json:6094` - Pick 1. consult/SKILL.md says when a finding is proven (a judged blocker or major) but never when a review chain ends; the flagship ledger shows the gap (24 acceptance consults, 15 waves) and that only an evidence-based stop is safe (ten consecutive holds were backed by 238 verified findings). Trigger: A task whose acceptance waves pass five. Evidence: read-code: `--same-as` and the severity judgment are defined; no sentence says when a chain ends.; ran-command: 24 acceptance consults from 2026-12-14 00:32 to 2026-12-15 18:15; consults 7-16 are all REJECT or HOLD, nine of them `openai :: gpt-6.3-astra` claiming 5-9 blockers and 7-12 majors (the tenth, claude-opus-5-5-high, 1/1); consults 23-24 ACCEPT with 0 findings.; ran-command: 258 finding ids, 238 top-level `verified`, 0 left `implemented`, 20 in other statuses, 210 carrying blocker or major severity. Verify: Run RC3: count the findings of consults 17-22 that are new, verified and blocker/major; that is the tail pick 1 can remove. Remedy: Add after plugin/skills/consult/SKILL.md line 214 (6 lines): **When a review chain ends.** Judge a wave by what it adds, never by its number. After each acceptance or diff-review wave, link every finding that restates an earlier one (`--same-as`) and judge the rest. A wave that leaves no NEW judged blocker or major ends the chain: the acceptor's ACCEPT stands, and a HOLD of the same wave reopens it only with a new judged blocker or major. Ten holds in a row are no reason to stop; one wave without a new proven problem is. Out: lines 129-135 (the lab-ladder sentences) to reference.md, leaving one line: 'On a weighty purpose a family above the coordinator's may sit; ladders: reference.md.' Number: tail waves per task, read from .collab/<task>/sessions.json (codex.consults[]: purpose, when, finding_ids) joined to findings.json (status, severity, same-as link). Judged after 10 tasks; removed if the tail shrank by under one wave.
- **F02-3** [note] `plugin/skills/coordinate/SKILL.md:15`, `crates/c3-cli/tests/hook_codex.rs:110` - Pick 2. Every plugin/skills/*/SKILL.md is held under 20,000 characters by the test every_skill_md_survives_a_compaction_whole, so a council rule appended without displaced text fails the build; coordinate/SKILL.md lines 15-26 carry twelve lines of Claude-Code-only waiting detail that hosts.md line 28 largely repeats. Trigger: Adding pick 1, pick 3 or any digest candidate without naming the text it replaces. Evidence: read-code: LIMIT 20_000 for every SKILL.md under plugin/skills; 'more belongs in a file beside it'.; read-code: Twelve lines of WAITING RULE, Claude Code only, ending '(The SessionStart hook prints the same rule.)'.; read-code: The Claude Code section already states the 1800 s ScheduleWakeup heartbeat and its cache reason.; assumed: Character headroom was not measured: no shell in this consultation. Verify: Run RC2: `wc -c plugin/skills/*/SKILL.md`. Remedy: Replace plugin/skills/coordinate/SKILL.md lines 15-26 with (3 lines): **WAITING RULE (Claude Code; the operator's standing instruction, every session).** Before you end a turn with anything of yours still running, call `ScheduleWakeup` with `delaySeconds` 1800 and a one-line prompt. Why, and what it overrides: `hosts.md`, *Claude Code*. Out: the other nine lines to hosts.md's Claude Code section (add there the 'why' and the 'overrides the tool's own advice' sentences, which line 28 lacks). Number: headroom in characters per SKILL.md, read with `wc -c`; judged at once by the size test, not by a ledger - no ledger records coordinator context (finding #5).
- **F02-4** [note] `plugin/skills/consult/SKILL.md:73`, `.collab/workers-waves-1-3/sessions.json:910` - Pick 3, conditional. The flagship chain opened on a 341,817-byte, 25-file patch; consult/SKILL.md caps the brief at one page but not the change under review, so one first review can be handed more than a wave can settle. Trigger: An acceptance or diff-review brief whose diff.bytes is in the hundreds of KB. Evidence: read-code: diff.files 25, diff.bytes 341817 for consult 1, whose verdict is REJECT with 7 blockers and 14 majors.; read-code: 'Keep it to one page' is the only size rule, and it is about the brief, not the patch.; inferred: That patch size predicts wave count is deduced from one task; not checked across ledgers. Verify: Run RC4 across every task ledger: first acceptance diff.bytes against acceptance waves. Remedy: Add only if RC4 shows large first patches taking twice the waves. Add after plugin/skills/consult/SKILL.md line 73 (2 lines): A diff-review or acceptance brief names a patch under 150 KB (`diff.bytes` in `sessions.json`); a larger change is reviewed per invariant, one brief each, and accepted in one wave of those. The 150 KB is a placeholder for RC4's break point. Out: nothing if pick 1's removal (lines 129-135) landed first. Number: acceptance waves per task and uncached reviewer input tokens (usage.input_tokens minus usage.cached_input_tokens), both in .collab/<task>/sessions.json. Judged after 10 tasks; removed if the median did not drop.
- **F02-5** [note] `.collab/workers-waves-1-3/sessions.json:6` - C3's ledgers record children only (consults in sessions.json, work runs in run.json); the coordinator's own context - the cost a rule adds to every session - is recorded nowhere, so a rule can be judged only by its benefit. Trigger: Judging any council rule after N tasks. Evidence: read-code: Ledger entries are consults with reviewer, usage and tokens; nothing measures the coordinator's turn size.; read-code: `c3 findings --stats` prints cost and finding counts per consultation - per consultation, not per coordinator session. Verify: Check whether `c3 findings --task workers-waves-1-3 --stats --json` carries any coordinator context figure; none means the cost side stays unmeasured. Remedy: Accept it for this council: state every number as benefit-only, and keep a rule out of files read every session unless its benefit number moves.

### Prior findings

_(none)_

## Verdict: ADVISE

The three context files the brief names are missing from the worktree and the live checkout, so the 13 candidates and rules 0-5 cannot be ranked; the reply gives the ledger facts any pick must survive and three labelled substitutes.

### Blockers

- **F02-1** `.collab/council-process/brief.md:4` - The three context files the brief names (skills-digest.md with 13 candidates, waves-by-severity.md with rules 0-5, workers-that-wait.md) are absent from the consultation worktree and from the live checkout, so no reviewer given this path can rank the candidates or the rules; question 1 is unanswerable as posed. Verify: In /home/radxa/C3 run `ls -la .collab/council-process/ .collab/council-process/context/` (read-only). Remedy: Stage the three files into every council worktree and re-run the council on them; before reading any reply, check it names at least three digest candidates - a reply that ranks them without the files invented them.

### Unproven scenarios

- The content of the 13 digest candidates and of wave rules 0-5 - never seen (finding #1).
- Whether the findings at consults 18-22 were new and verified or repeats (RC3); it decides whether pick 1 moves anything.
- Whether patch size at the first review predicts wave count beyond the one task read (RC4).
- Whether workers spend measurable turns waiting (RC5); the 28 `--status|sleep` matches in the one events.jsonl counted were not inspected and probably belong to the work-mode source that run was editing, so they prove nothing either way.
- Character headroom of consult/SKILL.md and coordinate/SKILL.md under the 20,000 limit (RC2).
- How picks 1-3 overlap or conflict with the digest's candidates and with rules 0-5.

### First-run checklist (observable)

_(none)_
