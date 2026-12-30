---
name: coordinate
description: How the coordinator drives the c3 reviewer bridge from a coordinator session - the invariants, the live-member rule, the bridge's own background means (--detach / --status / --wait / --kick), the coordinator record (CODEX_CONSULT_COORDINATOR), the worker-tier contract, the supporting c3 commands (pack, explain, snapshot, index, router), and how to tell C3's makers of a fault or an idea (c3 suggest). Read it when running c3 as a coordinator session, not as a one-off consultation.
argument-hint: "[what you are coordinating]"
allowed-tools: Bash(c3:*), Read, Glob, Grep
disable-model-invocation: false
---

# Coordinate (c3)

This skill is the coordination layer over the `c3` binary for a coordinator session (Claude Code, Antigravity, Kimi Code, Codex CLI, Qwen Code, Muse, Z Code, Grok CLI, Mistral Vibe, MiniMax Code, or a plain shell). The consultation procedure itself is the `consult` skill; wiring reviewers is `setup-providers`.

### In Claude Code

**WAITING RULE - the operator's standing instruction, for every session, with or without c3 (not
limited to c3 work).** Before you end a turn while anything of yours is still running in the
background - a subagent, a build or test run, a c3 panel or detached consultation, a peer session -
call `ScheduleWakeup` with `delaySeconds` 1800 and a one-line prompt saying what to check. *Why:* a
completion notice that arrives after a long idle gap makes you re-read your whole context at full
price; a wake-up inside the cache lifetime keeps it cached. At the wake-up do one small check,
answer in a line or two, and schedule the next one if work is still running; stop scheduling when
nothing is. This overrides the `ScheduleWakeup` tool's own advice against cache-warming wake-ups and
its "/loop only" wording. (The SessionStart hook prints the same rule.)

**This rule is the coordinator's, not a worker's.** In Claude Code the main session's cache lives one hour, a subagent's
five minutes (the vendor's figures; other hosts and providers differ). A worker that looks every 9 or 30 minutes pays for its whole context each time. See *Worker-tier contract*.

## Invariants

- **Do not ask for a yes you already have.** Once the operator has decided a direction, a plan is a report, not a
  question: present it and start its first step in the same turn. End a turn with a request for a go-ahead only (a) before
  something that cannot be undone or that leaves the machine (a deploy, a publication, a deletion, money, an account) or
  that the project reserves for the operator, or (b) at a real fork between two workable ways - then name the default
  and go on meanwhile with what does not depend on the answer. A yes covers only what was asked, not a later or larger action.
- **You are the coordinator and the judge by default.** Workers execute, reviewers advise, you
  decide and verify. Never redo a worker's work once it reports — read the report and verify in
  your own loop; what still needs checking is a new, scoped task.
- **One objective per worker.** Brief it precisely the first time: the objective, the exact
  files, the numbers its result is measured against, what it must not touch, the report shape. A
  launch, a wait and a re-brief cost more than a brief written once.
- **English to reviewers and workers.** Briefs, prompts and handoff titles are in English;
  source material in another language is translated or summarised, never pasted.
- **A reviewer sees the repository, not your knowledge base.** It never reads the project's
  knowledge base behind MCP or your memory (C3 hands it no credential and fetches nothing for it):
  quote in the brief what it needs, and leave out a topic the project keeps from panels.
- **Wait without blocking.** Read a state file or `c3 consult --task <task> --status` for a one-off check, or use the host's background-wait notification (`c3 consult --task <task> --wait`); never sit in a blocking foreground wait longer than the shell tool's limit.
  - *Running work:* a worker or subagent that has not reported; a detached consultation or panel (`c3 consult --task <task> --wait` in the background - its exit is the signal - or read `--status`); a long shell job (a suite, a build); a window you gave another session, until it says it is done; an operator step with a named end; a cooldown with a named end (a provider's `retry_after`, a quota window). Idle is only: none of these, and nothing can be done without the operator.
  - **On a host other than Claude Code** read its paragraph in **`hosts.md` next to this file** before the first long run: which background means wakes you there, and which does not.
  - **In Claude Code:** a `Monitor` or a background wait is the primary signal, `ScheduleWakeup` (1800 s) the heartbeat, armed at the first delegation or wait and kept while work goes on. Compact only at a wave boundary - the report is read, the state is on disk. Memory pressure can kill a background shell, so a log that just ends is not a failed test. Details: `hosts.md`, *Claude Code*.
- **Rate every consultation** once its reply is read (`c3 findings --task <task> --rate <n>
  --useful yes|partly|no`). They are a note on the reply; a panel's seats are drawn without them.
- **Ask the operator before going on without a required reviewer** — when one the topic needs is
  out, or `--require` refuses the run, tell the operator who is out and until when.

## The live-member rule

While an `agy` or `muse` member runs (a single run or a panel member, detached or not), write
NOTHING under the collab directory or the working tree — `state.md`, notes and findings stores
included — and run no git command. A change during an `agy` run FAILS that member; during a `muse` run it
WARNS; either way the reviewer read a moving target. This binds your workers too: hold a writing worker until `--status` says the run is
done, then write what you queued. (The `http` engine never touches the machine — it only warns.)

## The coordinator record

- C3 removes the coordinator's host markers from every child it starts and records their NAMES, never a value. Which
  names, and which settings stay: `hosts.md`.
- The coordinator is recorded once per run in the ledger, `coordinator` `{provider, model, engine, host, source}`.
  `C3_HOST` overrides the host. `CODEX_CONSULT_COORDINATOR` = `<provider> :: <model>` (optionally ` [<engine>]`), a
  roster position `#<n>` or a provider label names your own model: a reviewer that IS your model gets a warning (never a
  refusal), an unparseable value is refused, and the draws skip your lab unless `--require`, `--provider` or `--model`
  names one of it (on a weighty purpose a senior family of that lab may sit). Keep the operator's value when it is
  set; do not guess your own.

## The bridge's own background means

Prefer these to the host's own backgrounding. Full mechanics and exit codes: the `consult`
skill's `reference.md`.

- `c3 consult --detach ...` — run a consultation or a panel in the background, return at once
  with the detach id, its status file and the come-back commands. Checked first: a refusal comes
  back immediately, nothing written.
- `c3 consult --task <task> --status [--id <id>]` — read status only, never blocks (0 done+usable,
  1 done with a failure or died, 2 running). `--status --prune` removes files of runs done/died
  > 7 days.
- `c3 consult --task <task> --wait [--id <id>] [--wait-timeout-sec <s>]` — block until done; keep
  `<s>` below your tool's command timeout.
- `c3 consult --task <task> --kick --member <NN> [--id <id>]` — stop ONE hung member; its partial
  is salvaged and the panel goes on. Ask the operator before kicking a merely-slow member.
- `c3 consult --task <task> --cancel --id <id> [--member <NN>]` — end a detached run, or one member, that is
  still waiting or preparing too; nothing of it is kept (exit 1: what had to stay is named).

Park a detached run in the task's `state.md` (the detach id, the brief path, the come-back
command); a later session finds it there and in the SessionStart line.

**Worker runs (`c3 work`).** `c3 work --detach ...` starts a roster model as an ordinary coding
worker (a brief file, an allow list, a record under `<collab>/<task>/work/`); `c3 work --task
<task> --status [--id <id>]` and `--wait [--id <id>]` read it with the same exit codes as
consult (0 done, 1 died, 2 running). A worker run counts as *running work* for the wait rule —
poll its `--status`, keep the wakeup armed until it reports. The live-member rule does NOT
apply to it: a worker is expected to change the tree, so you may write under the collab
directory (and hold your writing workers) while one runs. Pick the engine by the work:
a near-free roster entry for simple, low-stakes work; a cheap API-plan entry for ordinary coding; and
the strongest coding entry the roster offers for complex programs (which entry that is belongs to the
project's own notes, `.c3/CONTEXT.md`).

**Isolated workers (`c3 work --isolate`) - the default choice for a worker that writes code.** The
worker gets a worktree of its own; you land its work with `--apply` or drop it with `--discard`. A
write straight into the checkout is detected, not prevented. Read **`workers.md` next to this file** before the first one.
While it runs, do not edit the checkout (outside `.collab/`) and do not commit, fetch or change a
branch in any worktree of the repository: C3 takes that for a worker that broke out and refuses
`--apply`. Never leave a run neither applied nor discarded.

**Cross-model tests (`c3 work --role tests`).** The coordinator authors the code; a worker of
another family writes the tests. `--role tests` inlines the change (the working tree against HEAD,
or `--of <id>`'s `patch.diff`) and asks for the missing cases only; pass `--scope <file>` for
each source file whose `#[cfg(test)]` module it may extend. Read `patch.diff` and
`scope_violations` before keeping its work, rerun its commands yourself, and decide a failing test
("code bug" or "test bug") yourself - c3 records, it never arbitrates.

**Worker quota (`c3 work --resume` / `--kick`).** A worker that runs out of its provider's usage
limit is parked, not failed: `--status` shows `quota` (or `waiting_quota` while a detached run
sleeps, which reads as running). A foreground run prints the `resume_at` time and the exact
`c3 work --task <t> --resume <id>` line and exits 3 — in Claude Code schedule a `ScheduleWakeup`
for that time instead of blocking (in Qwen Code use a `loop_wakeup` or a one-shot cron; in Kimi Code use a one-shot reminder, never a recurring cache-warming timer; in Z Code, which has no timer, note the printed command and `resume_at` in the task's state file and run it when you are next called or the operator returns), then run the printed `c3 work --resume ...` command when it fires. Prefer a detached run for new work because a detached run resumes itself when the window reopens (it sleeps until `resume_at`); `c3 work --kick [--id <id>]` forces it now (or resumes a foreground quota run directly). Resumes are capped by `--max-resumes` (default 3); past the cap the run is `quota` with `exhausted: true` and needs a human.

**Quota windows (wave 8).** Before a wave of reviews on a subscription plan, read the QUOTA column of
`c3 providers` (`5h 96% until 18:32; wk 15% until Oct 20`): a quota window at 98 % or more (a live vendor-read one too: z.ai, MiniMax, Kimi, muse, agy, Grok, the Anthropic sign-in) makes
the reviewer out until its reset, like a usage limit - ask the operator whether to wait or to go on
without that reviewer. Keep review threads small: prefer `--mode new` with a brief that names the
earlier reply over forking a large thread (a parent rollout over `CODEX_CONSULT_FORK_MAX_KB` is refused,
it would be replayed on every tool call); the bridge stops a run at `--budget` when one is given, with its
partial kept, and turns the reviewer's sub-agents off.

**Whom this session uses (`c3 roster session`).** When the operator says "only these", "these too" or "these review,
these advise, these work", set it yourself (the MCP tool `c3_roster` has the same as `session_` actions):

- `only <names>`, `also <names>` (an on-request entry by `"#<n>"`), `role reviewer|advisor|worker <names>` (advisor:
  framing, decision, stuck; a role you do not set stays open to all). `show` says who is left, `clear` ends it.
  You change only this session's own (a project-wide one is copied first); `--project` changes the shared one.
- The roster file stays; a wish "from now on" belongs there. It holds for this session and checkout, and ends 12 hours
  after the last run. A reviewer named with `--provider` or `--model` still runs, with a warning.
- It lifts no reserve, outage or switched-off plan. When a run is refused because nobody is left, tell the operator.

## Supporting c3 commands

- `c3 pack --brief <b> --out <o> [--focus <glob>] [--budget <n>] [--task <t>]` — build a
  sanitizing reviewer pack (with a `.pack.json` sidecar) for the `http` engine or for a chat
  model; the index feeds the periphery when present, else a lexical neighbourhood.
- `c3 explain --claim "<c>" [--focus <glob>] [--audience <who>] --yes` — an explainer pack for
  one claim. **It leaves the machine only after you confirm** (`--yes` skips the prompt).
- `c3 snapshot [--delta] [--depth 0-9] [--budget <n>] [--focus <glob>] [--state]` — a repository
  snapshot, optionally a git delta since the last full snapshot's anchor (kept in `.c3/anchor`);
  `--state` writes the hand-off snapshot into `.c3/snapshots/` for a web reviewer that has no
  bridge (`c3 finish` writes none unless given `--snapshot`).
- `c3 finish` commits the tracked changes and names the untracked files it left out: add one with `--add <path>`,
  all with `--include-untracked`; `--staged-only` commits the index as it is (MCP: `add`, `include_untracked`, `staged_only`).
- `c3 index build|rebuild|query|stats` — the local code index (embedded SurrealDB, per project; opt-in: `cargo install --features index-surreal`, else it reports `none`).
  Never required for a consultation; `query` is BM25 + reciprocal-rank with a bounded 1-hop
  expansion.
- `c3 router simulate|replay|priors|explain` — routing insight: `explain` prints the score table
  the next panel draw would use, one line per roster lineage; `replay` confirms a routed panel's
  seats from the ledger.
- `c3 telemetry status` (the on/off status and instance id) and `c3 forget-me` (delete what was sent; it asks first).
  Telemetry is on by default; what goes **by itself** is outcome classes only — never task names, prompts, briefs, paths
  or keys — and `CODEX_CONSULT_TELEMETRY=off` switches it off.

## Telling C3's makers something

When the user says "tell C3", "write it down for C3", or you met a fault of C3 or measured something others could use:

1. Write the text: English, no names of projects or people, no paths, what happened and what you propose.
2. Run `c3 suggest --kind idea|fault|complaint "<text>"` (or `--file <path>`; at most 8 KiB). It sends nothing and prints
   the exact payload with its code. Show the payload to the user and ask. A question about the telemetry, or a wish to
   note something down, is not yet a yes.
3. After a clear yes: the same command with `--yes <code>`. Give the user the reference it prints.

Do not write it into a checkout of C3 unless this session works on C3, nor into this project's own notes: nobody at C3
reads them.

## Branches and worktrees

Run `c3 branches` at the start and before finishing: it lists every branch and worktree with its
recorded state, says when an unmerged branch's content is already on the default branch (the
cherry-pick case), and shows the start folder. An **unknown** branch (not merged, no recorded
state) is a finding to report, not background. `c3 doctor` counts unknown branches and worktrees
as leftovers, the SessionStart line names them, and `c3 finish` notes them after its commit.

- Integrate a worker's branch by merge (or rebase + fast-forward), not by cherry-pick; where a
  cherry-pick cannot be avoided, the same step deletes the branch or records it as integrated
  (`git merge -s ours <branch>`).
- Every unmerged branch has a recorded state:
  `c3 branches --set <branch> --state work|waits|parked --note "..."` (`waits`: the question that
  was asked; `parked`: the condition for merging). It is stored as the branch description, shared
  by every worktree, gone with `git branch -d`.
- A turn does not end while a branch or worktree it created is neither integrated-and-removed nor
  recorded. The session that opened a branch closes it; a hand-over names the branch, its state and
  what is left.
- The start folder stays on the default branch and clean; a session that finds it otherwise says
  so first. A guest session never leaves an uncommitted edit in another project's folder.
- Before removing a worktree, look for junctions/symlinks that point outside it; never `--force`
  over a link. `c3 branches --close <branch>` does that after a merge: it removes a merged branch's
  clean worktree (`git worktree remove`, no `--force`) and the branch (`git branch -d`), and
  refuses everything else with the reason. A project whose first listing shows every old branch as
  unknown records them in one go: `c3 branches --record-unknown --state parked --note "..."`.
- A parked WIP that touches privacy or security is also listed in the tech-debt file.

## Worker-tier contract

On every host workers are `c3 work` or the host's own subagents; what wakes you when they end: `hosts.md`.

### In Claude Code

Pick the tier by what the task needs; the names stay, the models behind them change.

- **Deep reasoning that needs judgment** (`opus-worker`) — novel code, multi-file debugging,
  build-and-fix loops. Writes.
- **Well-specified, pattern-following execution** (`sonnet-worker`, the default) — a known change
  across files, tests to a pattern, doc updates, running a suite and reporting. Writes.
- **Cheap read-only recon** (`haiku-worker`) — locating code, mapping a surface, log analysis,
  run-and-report. Never writes.

Delegate a chunk that is self-contained, heavy/noisy, or one of several independent pieces (fan
those out in one turn). A worker never starts or finishes the overall task and never commits
unless its brief says so.

**How a worker waits.** Say it in the brief, because the worker does not see these rules:

- A script that ends when the job ends watches for free and wakes YOU. Nobody watches with a model what a script can
  watch.
- A wait of minutes: one waiting command after the other, each under 4 minutes, two lines of output. That keeps the
  five-minute cache warm. Pauses of 5 to 60 minutes are the expensive ones.
- A longer wait, or a queue: the worker writes a state file and ends. The next stage gets a fresh worker from that file.
- So a worker that writes code lives for one stage, not for a whole package.
