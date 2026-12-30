---
name: consult
description: Consult a second model - any reviewer wired in the roster - as a reasoning partner through the `c3` binary - at task framing, before a major decision, at a checkpoint, before accepting a result, for a diff review, or when stuck. One command runs a single reviewer or a whole panel, keeps each reviewer's thread alive, and records the brief, the verbatim reply and a ledger entry as files.
argument-hint: <task-id> [what you want the reviewer to judge]
allowed-tools: Bash(c3:*), Read, Write, Glob, Grep
disable-model-invocation: false
---

# Consult (c3)

A thin layer over the `c3` binary. The reviewer is a reasoning partner, not an executor — it runs **read-only** by
default and **you keep the final word**. Every consultation leaves two files you can commit
(your brief and the verbatim reply) plus one ledger entry (`sessions.json`). A `<task-id>`
groups one conversation: reuse the id and the thread continues.

The full flag surface, the panel, and detach/status/
wait/kick mechanics are in **`reference.md` next to this file**; the per-engine contracts (codex / agy / muse / grok / kimi / vibe / mcode / zcode / mimo / qwen / http)
are in **`engines.md`** beside it — read them
before running a panel, a background run, or a non-codex engine. `c3 consult --help` is always
the authoritative current list. Coordinator-wide rules (workers, waves, the live-member rule)
are the `coordinate` skill.

## When to consult

- **Framing** — before committing to an approach, to surface options you did not list.
- **Decision** — architectures, a fix order, a trade-off with no obvious winner.
- **Checkpoint** — at a milestone, to catch drift early.
- **Core-contract** — once the interfaces/recovery/persistence exist, before work builds on
  them; re-run whenever one of those changes.
- **Acceptance** — before declaring a substantial result done.
- **Diff review** — an adversarial read of a change before it lands.
- **Stuck** — a different model often has the angle you are missing.

Merge these into one brief when they coincide. Skip the consult for one-liners.

## 0. Before a review brief: reconcile

Before a checkpoint, core-contract, acceptance or diff-review brief, run
`c3 findings --task <task> --list` and fix any drift between what your summary claims and what
the tool shows (a "fixed" not yet `verified`, a status that no longer matches the code) before
writing the handoff.

Before planning a run against a second reviewer or a panel, run `c3 providers` (add
`--provider <name>` for one, `--short` for the one-line view). **A provider it reports
`unavailable` is not planned on** — `c3 consult` preflights the same check and will refuse
anyway. A refused preflight is not a bridge failure. Run it in the repository whose
consultations you mean: health comes from THAT repository's ledgers. **If a provider you need
is missing**, follow the `setup-providers` skill; never handle the key yourself.

**Quota windows (wave 8).** A subscription's 5-hour window can be spent by ONE review. The
bridge reads the windows Codex writes into each thread's rollout and, where a vendor offers one, the
vendor's own usage read: `c3 providers` shows the quota windows the bridge can read in
its QUOTA column (`5h 96% until 18:32; wk 15% until Oct 20`); where it shows none, a limit is known only from a
`failed: quota` outcome. A spent balance (402) is out until its window's reset, else 24 h, or until a usable reply. A window at 98 % or more is
`unavailable (5-hour window 99 % used, resets <iso>)` exactly like a usage limit, 80 % or more adds
`low quota: ...` to an available verdict - plan around it like any other outage. A failed vendor read keeps
the last reading (`seen 10m ago, refresh failed: auth`) and is named in the column (`fetch failed: timeout`). A codex run that has
started goes on to the vendor's own limit; only `--budget <percent>` of the 5-hour window (env
`CODEX_CONSULT_QUOTA_BUDGET`, `0` = off) stops its main turn before, the partial kept. Every codex run turns the reviewer's sub-agents OFF (`-c features.multi_agent=false`
and, for codex-cli 0.169.0's multi-agent v2, `-c agents.enabled=false`), and a guard stops any run that
spawns one anyway; `--codex-config features.multi_agent=true` (or `agents.enabled=true`) allows them
instead; it also runs the reviewer without your Codex plugins and skill list (`-c features.plugins=false
-c skills.include_instructions=false`); a `--mode fork` or
`resume` whose parent rollout is over `CODEX_CONSULT_FORK_MAX_KB` (512) is refused (unless C3's own budget stopped that thread) - start a NEW
thread (`--mode new`) and point the brief at the earlier reply instead of forking a large thread. The
ledger's `quota` and `tokens` say what each run spent (`docs/port/wave8-quota.md`).

## 1. Write the brief

Write it yourself, in English, to `.collab/<task>/handoffs/<NN>-<coordinator>-<slug>.md` — `<NN>` is
the next free 2-digit prefix (`c3 consult` picks the next one for its reply), and `<coordinator>` defaults to `claude` (override with `--brief-prefix` or `CODEX_CONSULT_BRIEF_PREFIX`). Start from
the plugin's `templates/` folder (`brief-framing.md` for framing/decision/stuck, or
`brief-review.md` for checkpoint/core-contract/acceptance/diff-review). Keep it to **one page**.
Most reviewers read a throwaway worktree of tracked files only: hand over any other file the brief
names (`.collab/<task>/context/`, `.c3/`) with `--artifact <path>`.
On a resume, write it as a **delta since the last review** plus pointers, but state the CURRENT
invariants explicitly. Do not paste the brief body into `--prompt`: the reviewer reads the
file; the prompt only points at it.

**The reviewer cannot see your knowledge base or your memory.** It reads the repository (and the
task files staged for it) and nothing else - not the project's knowledge base behind MCP, not
your memory files, not this conversation. C3 hands it no knowledge-base credential and fetches
nothing for it, because either would send that content to an outside provider. Quote what the
reviewer needs in the brief; a project may forbid a topic to go to a panel at all - then it stays
out of the brief too.

## 2. Run one command

One reviewer:

```
c3 consult --task <task> --mode fork --purpose <purpose> --brief .collab/<task>/handoffs/<NN>-<coordinator>-<slug>.md --prompt "<one-line ask>" --reply-name <slug>
```

On the FIRST consultation of a task, leave `--mode` out (auto) or pass `--mode new`. A specific
reviewer: add `--provider <name> --model <id>`. Set `CODEX_CONSULT_COORDINATOR` to name your
own model: the bridge warns when it seats it as a reviewer and keeps your lab out of automatic seating — keep the operator's value when
set; do not guess your own.

**Which reviewer.** Rules that belong to one project or one operator (which plans to favour, which model to save) live in that project's own notes - `.c3/CONTEXT.md` - not in this skill; read them there. A bare consultation (no `--provider`) is routed by purpose:

- **acceptance, core-contract** - when the roster marks acceptors (`ext.c3.acceptor: true`), the bare
  default draws ONE acceptor among the available ones. The weight is the model's rank on a public
  coding leaderboard times the plan's remaining-budget multiplier, so a stronger model is drawn more
  often and a plan running ahead of its calendar less often (`--panel-seed` reproduces a draw;
  `c3 router explain --purpose acceptance` shows each acceptor's rank, multiplier and weight; the
  ranking table is `<codex home>/c3/maintain/arena.json`, refreshed weekly by `c3 maintain` while the
  roster marks an acceptor; `C3_MODEL_RANKING=off` switches it off - without a fresh one every rank is 1.0 and
  the budget decides alone). `--mode resume|fork` keeps the task's previous reviewer. When no acceptor
  is available the first available entry stands in and the run says "not an acceptor": its ACCEPT is
  recorded, a release tag waits for an acceptor. A panel on these purposes seats acceptors first, one
  per lab. A roster without the mark behaves as before: the first available entry answers. A reserve
  is never held back on these purposes. A reviewer of the coordinator's lab is not seated by itself
  (a senior model of it may be): see the lab rule below.
- **every other purpose** (diff-review, checkpoint, framing, decision, stuck, chore, none) - the
  router picks ONE reviewer by the same seeded weighted draw a panel uses, among the entries a panel
  of that purpose would seat (by the budget left of each plan; the usefulness marks weigh nothing). So repeated bare
  consultations spread instead of draining the first entry, and a drained or held reviewer yields to
  another. The bare run prints the pick, its weight and why the first entry was not it. Pass
  `--provider`/`--model` to name a reviewer yourself, or `--panel-seed` to reproduce a draw.

**Stand-in routes.** An entry with `ext.c3.stands_in_for` is a second route to the same or a
neighbouring model on another plan. It is skipped while its primary is available and takes its place
when the primary is out (refused or unavailable, e.g. out of quota); naming it (`--provider`/`--model`, `--require`) runs it at any time;
a stand-in that is also `ext.on_request` runs only when named.

**The coordinator's lab.** The bare default, the acceptor draw and every panel draw (`--panel-all` included)
skip reviewers of the coordinator's own lab (from `CODEX_CONSULT_COORDINATOR`, else the model of the session's
latest turn - Claude Code's session journal, the Antigravity transcript; `C3_HOST_MODEL=off` stops that - else
the detected host) unless `--require`, `--provider` or `--model` names one; the run says so in one line. On a
weighty purpose (framing, decision, core-contract, acceptance, stuck) a reviewer whose family stands ABOVE the
coordinator's model on its lab's ladder may sit: Opus leading may seat Fable, Fable leading seats no one of its
lab. Ladders, low to high: anthropic haiku < sonnet < opus < fable; google flash-lite < flash < helium <
carbon < neon; openai luna < terra < sol < astra; meta glimmer < ember < spark < wonder. The same family
(another version, effort, provider or engine) is not above; an unknown model or family, or a lab without a
ladder, keeps the whole lab out; the ladder never lifts `on_request` or a reserve hold. When only that lab is
available the old choice stands and is said.

You can still name a reviewer explicitly (`--provider <label>`) whenever you want a particular second
opinion. The budget weighting aims to **drain every plan's allowance by the end of its window, not
long before it** - a window spent on day one means days of waiting; one left half full is paid for
nothing. Two protections back this up:

- **A protected entry** (`ext.reserve_percent: N` in the roster) is HELD on non-standing purposes
  once its usage runs past the reserve line on a long budget window (`used% >= min(elapsed% + N,
  100 - N)`) - it may not run more than N points ahead of the calendar, and its last N % is kept for
  acceptance / core-contract. A held reviewer is skipped by the bare default and the panel, and an
  explicit `--provider` naming it is refused ("is held ...; kept for acceptance and core-contract").
  Pass `--spend-reserve` to spend the reserve anyway, or choose another reviewer.
- **An entry marked `ext.on_request`** is never seated automatically - not by the bare default, a
  panel draw or `--panel-all`. Run it only when the operator's own prompt asks for it, and then name
  it (`--provider`/`--model`, or `--require` it into a panel).

Do not let one reviewer take every consultation: the arena compares models that read the same change,
and a reviewer that is never asked is never compared. So:

- A **cheap, near-free reviewer** may be asked on almost every consultation, as the constant second
  opinion.
- A plan in a **trial or oversized period** is asked as readily as an acceptor; afterwards back to
  its normal share.
- **diff-review, checkpoint, chore, a plain second opinion** - alternate the cheap and the
  generous reviewers (`--provider <label>`); an acceptor only when the change is security-, contract-
  or release-shaped.
- **framing, decision, stuck** - a panel (below), so several labs answer the same brief.
- **acceptance, core-contract** - an acceptor (or the reviewer who raised the findings).
- A reviewer that **hits its limit** (`failed: quota` on the scoreboard, the `c3 providers` QUOTA
  column where it shows one) keeps a small share; a plan the operator is **not renewing** but has
  allowance left on is **used up**, not saved - an ordinary seat until it fails `quota`, then it is
  switched off: `c3 roster off --plan <p> --why "<text>"`.

`c3 roster` shows who is there per lab (native route, fallbacks) and what is off; `c3 roster <lab>` why.

Before choosing, glance at `c3 scoreboard` (per-reviewer counts of this repository) and
`c3 providers` (the quota windows the bridge can read; where it shows none, a limit is known only from
a `failed: quota` outcome).

A panel (same brief to several roster reviewers, sized by purpose, seated by a draw that weighs the budget left):

```
c3 consult --task <task> --panel --purpose <purpose> --brief .collab/<task>/handoffs/<NN>-<coordinator>-<slug>.md --reply-name <slug> [--detach]
```

The end line `WARNING: panel incomplete` names every member that gave no usable reply. The exit is 0 when all
required members answered (with none required: at least one), 5 when a required one is missing. Add `--require`, `--role`/`--roles`, `--topic`, `--panel-size`, `--panel-all` as needed — see
`reference.md`. A long panel should be `--detach`ed; come back with `--status --id <id>`.

## 3. Read, verify, record

Read the reply file. **Verify every finding yourself** before acting — open the cited location,
run the build, run the test. The reviewer proposes; you verify and decide. It may answer in
prose instead of JSON; with `--format-retry` (default on) `c3` spends one repair turn, else the
prose is kept with no verdict/findings (not a bridge failure). Then record with the tool, not a
paraphrase:

```
c3 findings --task <task> --id F04-1 --status implemented|verified|rejected|wontfix|superseded --note "<why>" --evidence "<what you ran>"
```

`verified` requires `--evidence`; `rejected` and a reopen to `proposed` require `--note`. A
reviewer calling a finding "fixed" is evidence to cite, not a status change — you move it.
`c3 findings --task <task> --stats` prints cost and finding counts per consultation. `--list`
and `--stats` only read; `--id`/`--status`/`--rate` hold the task lock and are refused while a
consultation runs.

Then, for the arena (`c3 arena`): when two reviewers name the same problem, link the later one
with `--same-as <canonical id>`; then judge the severity of the canonical finding by a check:

```
c3 findings --task <task> --id F04-1 --severity blocker|major|minor|note --evidence "<what you ran>"
```

Alone or together with `--status`. Only a judged blocker or major is a proven problem. **When a chain
of reviews ends:** before the next wave every open blocker or major claim is judged, with `--evidence`;
an unjudged one counts as open; settle one lower only on a check. A new full wave needs an open proven
problem. With only minor ones left: fix or note them, one short look at the fixes, done. One problem has one verdict, at its canonical finding: linking a
judged finding moves its judgment there. A rejected blocker/major claim counts with `--evidence` on
the rejection of the canonical finding. A rejection takes the judged severity off; to judge a
rejected finding, reopen it first. `--severity none --note "<why>"` takes a judgment back.

## 4. Rate the consultation

```
c3 findings --task <task> --rate <n> --useful yes|partly|no --note "<why, required for no>"
```

`<n>` is the ledger entry number, not a finding id. Rate **every** consultation, including a
prose reply that raised no ids. `c3 scoreboard` (add `--task`, `--json`, or `--by topic`) sums
these marks per reviewer and purpose; they are a note on how useful a reply was and seat nobody. Rate a failed
consultation `--useful no` only when the failure was the reviewer's (a refusal, an invented
finding, an unformattable reply); **skip the rating** when a timeout or plan limit killed it —
resume it instead.

## The operator's council (role split)

Treat every reviewer in play — the coordinator and each reviewer — as a council:

- **The coordinator is an equal participant and the judge by default**; its own ideas are on
  the table. Hand the judge role to a reviewer only through a deliberate `--purpose decision`
  consultation, recorded in `state.md`. You still execute and verify.
- **Framing/decision go to a panel of at least one companion — never only your own judgement.**
- **Disagreement is signal, not noise** — record it in `state.md` until evidence settles it.
- **Check `c3 scoreboard` before picking a reviewer** for a hard question. **Chores go to cheap
  reviewers** (`--purpose chore`); pre-digest large inputs into the brief.
- **A provider without a credential or tokens is not used.** **Acceptance authority stays with
  the reviewer who raised the findings** — a stand-in's ACCEPT is recorded; the tag waits while a
  blocker or major of theirs is open or unjudged.

A fresh-context verifier of the coordinator's own family (mechanics: build/lint/test wiring, does the
code do what the summary claims) is an orthogonal division of labour from the reviewer
(protocol/state-machine correctness, naming what the evidence does not show) — either may
challenge the other.

## Invariants

1. **Read-only by default.** `--sandbox workspace-write` only when the user made the reviewer
   the author of a stage; `danger-full-access` is refused with no override.
2. **The coordinator keeps the final word.** A consultation is evidence, not an instruction.
3. **Project isolation.** Everything is scoped to the git repository you run from; the parent
   thread for fork/resume comes only from THAT repository's `sessions.json`. Never pass a
   `--thread` from another project, never point a brief outside the repository.
4. **One reviewer thread belongs to one task directory** (not enforced — on you to avoid).
5. **A verdict is not an outcome.** The bridge succeeding means a reply came back; a delivered
   HOLD is a success of the bridge.
6. **Never use a provider without a credential or tokens** — `c3 providers` checks it.
7. **Judge delegation is explicit** — a `--purpose decision` consultation recorded in
   `state.md`, never an implicit "whoever answered ACCEPT wins".
8. **The bridge never touches a key.** The user sets the environment variable; you only confirm
   it is set through `c3 providers`. **C3 never commits.** A consultation of this repository
   while files are being edited runs from a clean worktree. Telemetry is on by default; what goes
   by itself is classes only, and `CODEX_CONSULT_TELEMETRY=off` switches it off. An explainer pack
   (`c3 explain`) leaves the machine only after you confirm it; free and stealth API models may
   log prompts.

## Telling C3's makers something

"Tell C3", a fault of C3, a measurement others could use: `c3 suggest --kind idea|fault|complaint "<text>"` shows the
payload and sends nothing; the steps and the user's yes: the `coordinate` skill.
