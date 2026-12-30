# Digest for the council: what four public sources offer C3

Read on 2026-12-30. Nothing was installed or run; the clones are in `skills/`, `superpowers/`, `ponytail/` beside this file.
C3 state = `C3-hosts/031-next` (plugin skills, templates, Rust prompts). Builds on `.c3/ROADMAP.md` 172-205 and does not repeat it.
All figures from the sources are their own claims, not checked by us.

## 1. Sources

**mattpocock/skills** (commit 558baad, 2026-12-28; newer than the roadmap's 688f28b)
- MIT. 1.9 MB, 244 files.
- A personal set of small composable skills: grilling, spec, tickets, implement, review, debugging, retro. Harness-neutral text.
- Gives no measurements; the value is in `.changeset/` and `.out-of-scope/` (what broke, what is refused).

**obra/superpowers** (commit 522986d, 2026-12-11)
- MIT. 2.6 MB, 239 files.
- A whole method: brainstorm, plan, subagent execution with review gates, debugging, skill writing; many harnesses.
- Measures its rule changes and keeps design documents and failures. The most to learn from.

**DietrichGebert/ponytail** (commit c018488, 2026-12-14)
- MIT. 14 MB, 234 files.
- A short ruleset for the least code that works, injected by hooks into sessions and subagents; a review skill.
- Has a paired benchmark with hidden checks and injected bugs.

**skills.sh** (one fetch of the front page, answered normally)
- A public directory of agent skills with install counts (`npx skills add <owner/repo>`); "All Time 1,855,175" installs.
- Most-used around our subjects (rank, installs): grill-me 6, 1.8M; grill-with-docs 8, 1.5M; to-spec 28, 968K; to-tickets 30, 961K;
  brainstorming 142, 481K; caveman-review 147, 474K; systematic-debugging 173, 394K; writing-plans 188, 351K;
  verification-before-completion 193, 332K; subagent-driven-development 207, 297K; receiving-code-review 214, 281K; diagnose 230, 228K.
- Installs show popularity, not effect. No page beyond the front page was read.

## 2. Candidates, by expected use

Paths: `mp` = mattpocock/skills, `sp` = obra/superpowers, `pt` = ponytail. "consult" and "coordinate" are C3's skills.

| # | Idea | Where | C3 today | Would change | Figure that shows it | Cost / risk |
|---|------|-------|----------|--------------|----------------------|-------------|
| 1 | Review against what was asked: missing, unasked, misread, apart from code quality | mp `skills/engineering/code-review/SKILL.md`; sp `skills/subagent-driven-development/task-reviewer-prompt.md` | `templates/brief-review.md` has claimed invariants but no requirements; the diff-review and acceptance paragraphs do not ask | A "What was asked" section (verbatim) and one question in the template | Planted omissions found, replayed on past changes, with and without | Low. Longer briefs; a brief may misquote the ask |
| 2 | Define each severity, not only the top one | sp `task-reviewer-prompt.md` (Calibration) | `consult/prompt.rs`: only blocker is explained | One or two lines: what makes major, what stays minor | Share of major findings later settled lower with `c3 findings --severity` (already recorded) | Very low. May shift arena counts across the change |
| 3 | A closure review is its own kind: verdict per old finding, new ones only from the fix diff, the rest non-blocking; a round cap | sp `re-review-prompt.md`, `references/fix-loop.md` | "delta since the last review" in the brief; `prior_findings` statuses exist; scope and rounds unlimited (narrow briefs by habit) | A closure paragraph in the reviewer prompt; round number in the ledger | Passes and tokens per closure; defects found after the tag | Medium. A scoped pass can miss what a fresh one found |
| 4 | Worker preamble: no sub-agents or reviewers of its own; stop and report a status when the brief is unclear; end with what was skipped and the risk | sp `implementer-prompt.md`; pt `AGENTS.md` | `c3-core/src/claude.rs` `WORK_PREAMBLE`: files, no git, report "could not do". Codex has sub-agents off by flag; the preamble forbids none | Three sentences | `c3 work --mark` corrected/redone share; nested agent calls in `events.jsonl` | Very low. Stop-and-ask may raise unfinished runs |
| 5 | A new test must be shown to fail without the change | pt `benchmarks/agentic/` (injected bugs); sp `skills/verification-before-completion`; mp `skills/engineering/tdd/SKILL.md` | `--role tests` asks for a case list; no proof a test can fail (`role-tests.md` asks a reviewer to look) | `c3 work --role tests` runs the new tests against the base, reports which stayed green | Share of new tests green on the base; injected bugs caught | Medium: code. Edge-case tests may rightly pass on base |
| 6 | A skill description says only when to use it, never how it works | sp `skills/writing-skills/references/discovery.md:62` (their test: the summary was followed, the body not read) | consult and coordinate descriptions summarise their content | Shorter trigger-only descriptions | Share of sessions that load the body before the first `c3 consult`; description bytes | Low. Triggers may fire less; measure first |
| 7 | A brief must not steer the verdict ("do not flag", "at most minor", "the plan chose this") | sp `subagent-driven-development/SKILL.md` section 3 | nothing | One rule in consult section 1 | Findings per review with and without such lines; weak | Very low. Real out-of-scope notes must stay allowed |
| 8 | Worker briefs carry the project-wide constraints verbatim and the interfaces consumed and produced | sp `skills/writing-plans/SKILL.md` | coordinate: objective, files, numbers, must-not-touch, report shape | Two more items in that list | corrected/redone share for briefs that had them | Low. Longer briefs |
| 9 | Before parallel workers: a table of shared files and interfaces, each conflict ruled on | sp `references/preflight.md` | `skills/coordinate/workers.md`: scopes must not overlap; interfaces not looked at | One step for multi-worker waves | Failed checks or build breaks after `--apply` | Low to medium: coordinator tokens |
| 10 | A "stuck" brief gives the command that shows the fault and the hypotheses already refuted | mp `diagnosing-bugs/SKILL.md` phases 1-4; sp `skills/systematic-debugging` | `templates/brief-framing.md`, also used for stuck: nothing about reproduction | Two sections for stuck | `--useful yes` share of stuck consultations | Very low. Few stuck runs, slow to measure |
| 11 | Test that plain user words load the right skill | sp `tests/explicit-skill-requests/` | `plugin/evals`: three smoke cases, one checks finding consult | A few trigger cases (needed to judge 6 and 12) | Trigger rate over 5 runs | Low; each run costs a session |
| 12 | Delete sentences the model obeys anyway; one place per meaning | mp `skills/productivity/writing-for-agents/SKILL.md:74-81` | consult 19.2 kB and coordinate 19.0 kB, both close to the 20k limit; rules repeated in both | A pruning pass | Bytes; evals of 11 unchanged. Effect otherwise unmeasured | Medium: a rule that did work may go |
| 13 | Each decision taken for the operator is logged with reason and cost if wrong, listed at the end | sp `subagent-driven-development/SKILL.md` "Rulings" | coordinate says to go on without asking; no record of what was decided | A list in the `c3 finish` report | Decisions reversed later; no measurable effect yet | Low. Becomes noise if everything is logged |

Already covered, so not candidates: verify review findings before acting; a concrete trigger per finding (`trigger` field);
"cannot verify" items (`unproven`, `## Requested checks`); findings dropped by a word cap (mp removed its cap; C3's prompt
exempts findings); worktree removal deleting ignored files (`setup/branches.rs` `close_branch` checks them).
The roadmap's likely fault (coordinate over 20,000 characters) is fixed in 031-next: 18,983 bytes and a test
(`c3-cli/tests/hook_codex.rs`, `every_skill_md_survives_a_compaction_whole`).

## 3. Attractive, but not to take

- **A mandatory bootstrap skill in every context** (sp `using-superpowers`, use a skill at a 1% chance): every session and
  compaction pays for it, and it pulls a process onto small tasks. C3 is one tool, not the session's method.
- **Ponytail's ruleset always on, for every model:** its own earlier run (`benchmarks/results/2026-06-17-cost-verification.md`)
  shows it 26% dearer on gpt-5.4-mini and 39% dearer on gpt-5.5; the 2026-10-07 run is Claude only. Test per model, writers only.
- **"Least powerful model for each role"** (sp Model Selection): goes against the operator's rule of full effort for reviewers;
  C3 already routes by budget.
- **A review gate after every task:** reviewer quota is the scarce thing here; one review of the change stays.
- **Iron laws, capital letters, excuse tables:** tuned on their evals for their models; unmeasured here, and mp argues that
  prohibitions make the forbidden thing more present. Take a rule only with our own failing run.
- **A fixed list of code smells in every review** (mp code-review): adds judgement-call findings that would dilute severity
  and arena figures.
- **Test seams agreed with the user before any test** (mp `tdd`): adds a wait to a workflow meant to run alone.
- **Installing from skills.sh, or counts as proof:** foreign instructions; popularity is not effect.

## 4. Questions for the council

1. Does a closure review that may only look at old findings and the fix diff lose real defects? Which past rounds of C3 would
   it have missed, and is a cap of rounds acceptable for an acceptance?
2. Should "what was asked" be a required part of every review brief, and who writes it so that the coordinator does not grade
   its own reading of the task (the operator's words verbatim)?
3. Which of candidates 2, 4 and 6 can be shown to work with data C3 already records, and what difference counts, fixed in advance?
4. Are the skills the right carrier at all? Which sentences belong in the Rust prompts or a check (preambles, severity, tests
   against the base), where every host and engine gets them?
5. At most three changes: which three, and which present rule or text is removed for each?
