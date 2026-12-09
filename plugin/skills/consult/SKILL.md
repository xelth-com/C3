---
name: consult
description: Consult OpenAI Codex (or another wired reviewer - Gemini via agy, Meta Muse via muse, an OpenRouter/API model via the http engine) as a second reasoning partner through the `c3` binary - at task framing, before a major decision, at a checkpoint, before accepting a result, for a diff review, or when stuck. One command runs a single reviewer or a whole panel, keeps each reviewer's thread alive, and records the brief, the verbatim reply and a ledger entry as files.
argument-hint: <task-id> [what you want the reviewer to judge]
allowed-tools: Bash(c3:*), Read, Write, Glob, Grep
disable-model-invocation: false
---

# Consult (c3)

The C3 port of the `codex-consult` plugin's `consult-codex` skill: a thin layer over the `c3`
binary. The reviewer is a reasoning partner, not an executor — it runs **read-only** by
default and **you keep the final word**. Every consultation leaves two files you can commit
(your brief and the verbatim reply) plus one ledger entry (`sessions.json`). A `<task-id>`
groups one conversation: reuse the id and the thread continues.

The full flag surface, the panel, and detach/status/
wait/kick mechanics are in **`reference.md` next to this file**; the per-engine contracts (codex / agy / muse / grok / kimi / vibe / mcode / zcode / mimo / http)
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
bridge reads the windows Codex writes into each thread's rollout and, for z.ai, MiniMax, Kimi, muse, agy and Grok, the
vendor's own usage read: `c3 providers` shows them in
its QUOTA column (`5h 96% until 18:32; wk 15% until Oct 20`), a window at 98 % or more is
`unavailable (5-hour window 99 % used, resets <iso>)` exactly like a usage limit, 80 % or more adds
`low quota: ...` to an available verdict - plan around it like any other outage. A failed vendor read keeps
the last reading (`seen 10m ago, refresh failed: auth`) and is named in the column (`fetch failed: timeout`). Every codex run
stops its main turn at `--budget` (default 90 % of the 5-hour window, env `CODEX_CONSULT_QUOTA_BUDGET`,
`0` = off) and keeps the partial; it turns the reviewer's sub-agents OFF (`-c features.multi_agent=false`
and, for codex-cli 0.169.0's multi-agent v2, `-c agents.enabled=false`), and a guard stops any run that
spawns one anyway; `--codex-config features.multi_agent=true` (or `agents.enabled=true`) allows them
instead; it also runs the reviewer without your Codex plugins and skill list (`-c features.plugins=false
-c skills.include_instructions=false`); a `--mode fork` or
`resume` whose parent rollout is over `CODEX_CONSULT_FORK_MAX_KB` (512) is refused - start a NEW
thread (`--mode new`) and point the brief at the earlier reply instead of forking a large thread. The
ledger's `quota` and `tokens` say what each run spent (`docs/port/wave8-quota.md`).

## 1. Write the brief

Write it yourself, in English, to `.collab/<task>/handoffs/<NN>-<coordinator>-<slug>.md` — `<NN>` is
the next free 2-digit prefix (`c3 consult` picks the next one for its reply), and `<coordinator>` defaults to `claude` (override with `--brief-prefix` or `CODEX_CONSULT_BRIEF_PREFIX`). Start from
the plugin's `templates/` folder (`brief-framing.md` for framing/decision/stuck, or
`brief-review.md` for checkpoint/core-contract/acceptance/diff-review). Keep it to **one page**.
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

**Which reviewer.** A bare consultation (no `--provider`) is routed by purpose:

- **acceptance, core-contract** - the standing partner answers (the roster's first available entry,
  on this roster Astra); its reserve is never held back on these purposes. A reviewer of the
  coordinator's lab is not seated by itself: see the lab rule below.
- **every other purpose** (diff-review, checkpoint, framing, decision, stuck, chore, none) - the
  router picks ONE reviewer by the same seeded weighted draw a panel uses, among the entries a panel
  of that purpose would seat (usefulness score x remaining-budget multiplier). So repeated bare
  consultations spread instead of draining the first entry, and a drained or held reviewer yields to
  another. The bare run prints the pick, its weight and why the first entry was not it. Pass
  `--provider`/`--model` to name a reviewer yourself, or `--panel-seed` to reproduce a draw.

**The coordinator's lab.** The bare default, the standing partner and every panel draw (`--panel-all` included)
skip reviewers of the coordinator's own lab (from `CODEX_CONSULT_COORDINATOR`, else the detected host) unless
`--require`, `--provider` or `--model` names one; the run says so in one line. When only that lab is available
the old choice stands and is said.

You can still name a reviewer explicitly (`--provider meta`, `--provider grok`) whenever you want a
particular second opinion. The operator's goal is to **drain every plan's allowance by the end of
its window, not long before it** - a window spent on day one means days of waiting; one left half
full is paid for nothing. Two protections back this up:

- **A protected entry** (`ext.reserve_percent: N` in the roster) is HELD on non-standing purposes
  once its usage runs past the reserve line on a long budget window (`used% >= min(elapsed% + N,
  100 - N)`) - it may not run more than N points ahead of the calendar, and its last N % is kept for
  acceptance / core-contract. A held reviewer is skipped by the bare default and the panel, and an
  explicit `--provider` naming it is refused ("is held ...; kept for acceptance and core-contract").
  Pass `--spend-reserve` to spend the reserve anyway, or choose another reviewer.
- **The heavy Muse model** (`meta :: muse-wonder-1.0`) is marked `ext.on_request` and is never seated
  automatically - not by the bare default, a panel draw or `--panel-all`. Run it ONLY when the
  operator's own prompt asks for the strongest models, and then name it explicitly
  (`--provider meta --model muse-wonder-1.0`, or `--require` it into a panel). The **Muse
  contributor** (`--provider meta`) stays the near-constant, near-free companion.

Do not let one reviewer take every consultation: the track record that seats panels is built from
marks, and a reviewer that is never asked never earns a seat. So:

- A **cheap, near-free reviewer** (on this roster the Muse contributor, `--provider meta`) may be
  asked on almost every consultation, as the constant second opinion.
- A plan in a **trial or oversized month** (Grok until about 2026-11-29) is asked as readily as
  the standing partner; afterwards back to its normal share.
- **diff-review, checkpoint, chore, a plain second opinion** - alternate the cheap and the
  generous reviewers (`--provider grok`, `--provider meta`); the standing partner only when the
  change is security-, contract- or release-shaped.
- **framing, decision, stuck** - a panel (below), so several labs answer the same brief.
- **acceptance, core-contract** - the standing partner (or the reviewer who raised the findings).
- A reviewer that **hits its limit** (Kimi: `failed: quota` on the scoreboard, `c3 providers`
  QUOTA column for codex plans) keeps a small share; a plan the operator is **not renewing**
  but has allowance left on is **used up**, not saved (MiMo: the last ~10 % of its yearly limit -
  an ordinary panel seat until it fails `quota`, then it goes to `ext.c3.inactive`); a plan paid
  for the year (Alibaba Qwen) is an ordinary seat.

Before choosing, glance at `c3 scoreboard` (per-reviewer counts of this repository) and
`c3 providers` (quota windows where the bridge can read them: codex plans and the vendor reads of z.ai,
MiniMax, Kimi, muse, agy and Grok; a plan with no readable window shows its limit only through
`failed: quota` outcomes).

A panel (same brief to several roster reviewers, sized by purpose, seated by track record):

```
c3 consult --task <task> --panel --purpose <purpose> --brief .collab/<task>/handoffs/<NN>-<coordinator>-<slug>.md --reply-name <slug> [--detach]
```

Add `--require`, `--role`/`--roles`, `--topic`, `--panel-size`, `--panel-all` as needed — see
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

## 4. Rate the consultation

```
c3 findings --task <task> --rate <n> --useful yes|partly|no --note "<why, required for no>"
```

`<n>` is the ledger entry number, not a finding id. Rate **every** consultation, including a
prose reply that raised no ids. `c3 scoreboard` (add `--task`, `--json`, or `--by topic`) sums
these marks per reviewer and purpose, and a routed panel seats members by them. Rate a failed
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
  the reviewer who raised the findings** — a stand-in's ACCEPT is recorded, the tag waits.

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
   while files are being edited runs from a clean worktree. Telemetry is on by default, carries
   classes only, and `CODEX_CONSULT_TELEMETRY=off` switches it off. An explainer pack
   (`c3 explain`) leaves the machine only after you confirm it; free and stealth API models may
   log prompts.
