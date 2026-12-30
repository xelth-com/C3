# `c3 consult` — full reference

The `consult` skill points here for the exhaustive surface. `c3 consult --help` is the
authoritative, current list; this file explains what each part is *for*. Everything below
is implemented in today's binary (built from commit `4e8d1a8`).

## Purposes, effort and word caps

`--purpose` selects the paragraph the reviewer answers under, and its default effort,
word cap and timeout:

| `--purpose` | Effort | Max words | Default timeout (s) |
|---|---|---|---|
| *(none)* | max | 700 | 2400 |
| `framing` | max | 700 | 3600 |
| `decision` | max | 700 | 3600 |
| `checkpoint` | max | 500 | 2400 |
| `core-contract` | max | 900 | 3600 |
| `acceptance` | max | 900 | 3600 |
| `diff-review` | max | 700 | 3600 |
| `stuck` | max | 700 | 3600 |
| `chore` | low | 400 | 600 |

`max` is the highest level the reviewer takes: each engine's own word for it, and for Codex and Vibe
the top level their own model list names for the model. A reviewer is never run cheaper to save
quota; the budget decides who is asked, not how hard they think. C3 never chooses
Codex's `ultra` and `persistent`, which start sub-agents or keep working on their own; only `--native-effort` sends them.

`chore` is a bounded search/extraction task — a plain-text reply like `--raw` (no schema,
no findings bookkeeping) for grunt work that should not cost a weighty reviewer's tokens;
hand it to a cheap roster member. `--effort` and `--max-words` override the preset.

## Flag table

| Flag | Meaning |
|---|---|
| `--task <slug>` | mandatory; groups one conversation |
| `--collab-dir <path>` | default `.collab` |
| `--mode new\|fork\|resume` | empty = auto: fork the newest thread of this lineage, else new |
| `--thread <uuid>` | pick a specific parent; needs `--mode fork` or `resume` |
| `--brief <path>` | the brief file; `c3` never writes briefs |
| `--prompt <text>` | the one-line ask (points at the brief; do not paste the brief here). The reviewer sees the repository and the staged task files only - never your knowledge base or memory: quote what it needs in the brief (a project may forbid a topic to go to a panel at all) |
| `--model <id>` | omit and the model comes from the roster entry, else the Codex config top level |
| `--purpose <name>` | see table above |
| `--effort low\|medium\|high\|xhigh\|max` | overrides the purpose preset |
| `--native-effort <value>` | an effort value sent verbatim; excludes `--effort` (endpoints with no known vocabulary) |
| `--sandbox read-only\|workspace-write` | default `read-only`; `danger-full-access` is refused |
| `--max-words <n>` | 0 = purpose preset |
| `--timeout-sec <n>` | 0 = purpose default |
| `--continue-sec <n>` | -1 = min(timeout, 900); 0 = no continuation turn |
| `--stall-sec <n>` | stall cut without an event; 0 = off, -1 = roster entry's `stall_sec`, else 1800 at effort `max` / `xhigh` and 900 below |
| `--range <base..head>` | diff-review/acceptance only; a single revision is refused |
| `--diff <range>` | hand the reviewer the change as a patch in the task's handoffs: `base..head`, `base...head`, or ONE revision diffed against the working tree. A one-revision diff carries the tracked changes only; the untracked files left out are counted and up to ten named before the reviewer starts (stderr, the handoff's warnings, the ledger's `untracked_left_out`). C3's own files under `.c3/`, `.eck/` and the collab directory are left out, a document the project tracks there is not; a change of nothing but left-out files refuses before the start. The patch is `<stem>.<sha256>.patch` (the full sha256 of its bytes): the same bytes there are reused, a file of that name with other bytes is never overwritten (the run fails); on a file system without hard links it is published under a name of its own, `<stem>.<sha256>.<32 hex>.patch`. The prompt and the ledger's `diff.patch` name the file the run wrote |
| (no `--diff`) | a brief or prompt that names a range is enough for a reviewer without a shell (also `claude`): C3 attaches the patch itself and says so in one line |
| `--diff-untracked` | with a one-revision `--diff`: carry every untracked, not ignored file in the patch too, with its content (only secret-shaped values are redacted); the run names them the same way. MCP: `diff_untracked` on `c3_consult` / `c3_panel` |
| `--diff-tracked-only` | still accepted: names the default (tracked changes only) |
| `--reply-name <slug>` | the handoff base name; default `reply` |
| `--artifact <path>` | repeatable; hash a built artifact into the ledger so the review is bound to it |
| `--raw` | plain-text reply: no schema, no findings bookkeeping |
| `--codex-exe <path>` | env override `CODEX_CONSULT_EXE` |
| `--provider <name>` | a `[model_providers.<name>]` entry, or a roster label; needs `--model` unless a roster entry supplies one |
| `--off-peak-only` | refuse (not warn) inside the provider's peak window |
| `--skip-preflight` | bypass the preflight — only for an endpoint that needs no credential, or once after a rotation; never to push past a real refusal |
| `--spend-reserve` | seat a PROTECTED reviewer even when its budget reserve would hold it back (single and panel); without it a held protected entry is kept for acceptance / core-contract |
| `--codex-config k=v` | repeatable; identity/effort keys (`model`, `model_provider`, `model_reasoning_effort`, `profile`, `model_providers.*`) are refused |
| `--schema-transport output-schema\|prompt-only` | empty = the caps-v1 default for the endpoint |
| `--format-retry 0\|1` | default 1: one recorded repair turn when the reply is not valid JSON |
| `--telemetry on\|off` | default on; `CODEX_CONSULT_TELEMETRY=off` also disables |
| `--dry-run` | print the plan and exit; writes nothing, makes no network call |

Lineage rule: **a second model is consulted in its own lineage; never fork/resume across
providers.** `c3` refuses a `--thread` or automatic parent whose lineage does not match the
current `--provider`/`--model`.

`c3 consult` creates `handoffs/` and `sessions.json` when missing, and writes:
`handoffs/<NN>-<engine>-<slug>.md` (verbatim reply + rendered findings/verdict, unless
`--raw`), `.reply.json` (raw structured reply, structured mode), `.events.jsonl` (event
stream), appends findings to `findings.json` (structured mode, when there is at least one),
and one `sessions.json` ledger entry (the commit point). A failed run is still recorded as an
entry; a refusal exits non-zero with a `c3: <message>` line and writes nothing.

## Findings and the arena

`c3 findings --task <t> --id <F..> --severity blocker|major|minor|note --evidence "<what was run>"`
records the severity the coordinator confirmed by a check (`judged` on the finding, one history
event with the status unchanged and `severity`); alone or with `--status`. `--severity none --note
"<why>"` takes it back. One problem has one verdict, kept at its canonical finding: a finding linked
with `--same-as` is judged there (refused here); linking a judged finding moves its judgment there,
or drops it when the canonical finding has its own, and is refused while the canonical finding is
rejected. A rejection takes the judged severity off; a rejected finding is not judged (reopen it
first); a rejection counts only at the canonical finding. Refused with `C3_PLUGIN_COMPAT=1`. Every
history event C3 writes carries `by_model`, the coordinator's model (empty when unknown).

`c3 arena [--task <t>] [--json] [--cases]` rates the reviewers over this repository's `.collab/`:
a case is the structured replies of one task on the same purpose, brief, tree, base commit and
diff; who named a proven (judged blocker/major, not rejected) problem beats the players who did
not, a shared one is a draw at a quarter of the weight, a refuted blocker/major claim (rejected
with evidence) loses to the players who did not name it at all (who named it minor or note takes
no part in it). Any number of models can share a case; every pair of them is counted, and the case
weighs at most one game per player (with k models each duel weighs 1/(k-1)). The coordinator's and the judge's model (by family) are not players. The table
shows rating, range (90 % of 200 seeded resamples of the cases), cases, found alone, missed,
shared, refuted and `provisional` (under 10 cases or a range over 200). `--cases` adds one line
per case. A case counts only when one of its findings was created with `by_model` in its first
history event; older cases are left out (one line, `cases_older` in `--json`), their claims never
wait for the judge. Workers have a record of their own: `c3 work --record`.

With telemetry on, a decided case also goes to the hub as a signed message - model names, numbers and
fingerprints of the records, no text - due within a day, at the end of a `c3 consult`, a `c3 findings` with a
decision or a `c3 arena`.
`c3 arena --sent` shows the messages here word for word; `c3 arena --forget` deletes at the hub what the key
here signed (refused in a child run; the hub's nightly backups keep it for up to 14 days).
`c3 arena --confirm-github` / `--forget-github` link the votes to the user's GitHub account and remove the link (a
person types the code on the hub's page; refused in a child run). These two are the person's own commands: do not
run them yourself, and do not ask for the code - whoever types it links their own GitHub account. When the user
wants one of them, tell them to run it in their own terminal. The `"arena"` mark in
a ledger entry is how this installation knows its own replies again: leave it as it is.
Judge with `--severity` as soon as the check is done, and link the same problem with `--same-as`: the
local table needs both.

## Engines (`--engine`)

The per-engine contracts (`codex`, `agy`, `muse`, `grok`, `kimi`, `vibe`, `mcode`, `zcode`, `mimo`, `http`) are in
`engines.md` next to this file: read it before using or wiring a non-codex engine.

## The panel

`--panel` sends the **same brief to as many roster reviewers as the purpose needs** (chore/none
/checkpoint 1, diff-review 2, framing/decision 3, core-contract/acceptance 4, stuck every
eligible one; `--panel-size <n>` overrides). Needs a roster; refused with `--provider`,
`--thread` or `--mode resume`.

- **One seat per lab.** A panel seats at most one roster entry per lab — the model's maker, from
  the entry's `"lab"` or its model id's prefix (`glm` and `zai-<id>` zhipu, `qwen` alibaba, `deepseek`, `kimi`/`k3`
  moonshot, `mimo` xiaomi, `gemini` google, `muse` meta, `mistral`/`devstral` mistral, `grok` xai,
  `gpt`/`o<n>` openai, `claude` anthropic, `dola`/`seed` bytedance), NOT the provider label: `kimi` and `kimi-claude`
  are one lab, Qwen and DeepSeek behind `alibaba-claude` are two (a `claude` name on a vendor's endpoint is
  that vendor's own model and counts as its lab). The labs are drawn
  by weight (a lab weighs what its best entry weighs); then the entry that sits for a lab is drawn
  among its eligible entries, with a chance that grows with the cube of the weight; the weakest
  keeps about 5 %, a little less in a lab with many entries (roster order: the first one). A sibling shows `not picked: lab zhipu already seated by #3`; a size above the lab
  count is cut to one seat per lab with a warning. Every `--require`d entry is seated (two of one
  lab with a warning); `--panel-all` seats every eligible entry and warns once; the bare default's
  single pick is unchanged. `c3 router explain` marks an entry its lab's pick keeps out.
- **The coordinator's lab** (`CODEX_CONSULT_COORDINATOR`, else the model of the session's latest turn in
  Claude Code or Antigravity, else the host) is not seated by itself: the draw (`--panel-all` too), the bare
  default and the acceptor draw skip it unless `--require`, `--provider` or `--model` names one, and say so in
  one line; if only that lab is available it is seated anyway, and said. On a weighty purpose a family above
  the coordinator's model on its lab's ladder may sit (the ladders: the `consult` skill, *The coordinator's
  lab*); an unknown model or family keeps the whole lab out.
- **The upper tier on weighty questions.** On framing / decision / core-contract / acceptance /
  stuck, a panel of two or more seats gives one seat to a `"panel": "weighty"` entry when one is
  eligible (available, not held, not on-request) and no required entry already is one (rule
  `tier-draw`, or `tier` in roster order).
- `--panel-all` — include `"weighty"` roster entries whatever the purpose (forces size 0).
- `--panel-order routed` (default, a seeded draw that weighs the budget left of each plan; the usefulness marks weigh nothing) or `roster`.
- `--panel-seed <nonce>` — pins the draw so a dry run and the real run seat the same members.
- `--panel-concurrency <k>` — 0 = no cap, 1 = strictly sequential, k = at most k at once.
- Each member is a complete, independent consultation: its own preflight, lineage and reply
  file. Members see the same pre-panel open-findings snapshot. A failing member stops nobody,
  a required one neither. A seat (not a required one) whose provider refuses the turn before any reply -
  quota, billing, sign-in, capacity - goes to the next reviewer of the draw. The run exits 0 when every
  required member (with none required: at least one) produced a usable reply, 5 when a required one did
  not; `WARNING: panel incomplete` names the lost ones.
- A reviewer whose availability check got no answer is seated only when no checked one is left, or when required.
- `--mode fork` with `--panel`: a member without a thread or without a fork in its engine starts a new
  thread with the same brief; the plan and the header say so.

`--require <matcher>` (repeatable) — reviewers that must take part: `#<n>`, a provider label,
or `<provider> :: <model> [engine]`. A bare label never seats an on-request entry. One that is out refuses the run before anything starts;
`--require none` alone drops the roster's requirement (only after the operator agreed).

`--role <name>` (one role for every member) / `--roles <a> --roles <b>` (roles by willingness, then seat order):
`edge-cases`, `security`, `tests`, `docs` ship as `templates/role-*.md`; a repo adds its own as
`<collab>/roles/<name>.md`. The role narrows what the reviewer looks at; the format and verdict
rules stay.

`--topic <slug>` (repeatable) — what the consultation is about; recorded on the ledger and its
rating, and a routed panel scores its members on those topics.

## Protected and on-request reviewers (roster `ext`)

Two per-entry settings live under a roster entry's `ext` object (invisible to the plugin, which
treats `ext` as a free-form object):

- `"ext": {"reserve_percent": N}` (integer 1..50) — a **protected** entry. On every LONG budget
  window (24 h or more — weekly, monthly; the 5-hour window is exempt), non-stale, reset still ahead,
  the entry is HELD when `used% >= min(elapsed% + N, 100 - N)`: it may not run more than N points
  ahead of the calendar, and its last N % is kept back. The hold is waived on the standing purposes
  **acceptance** and **core-contract**, and by `--spend-reserve`. A held entry is skipped by the bare
  default and by a panel (skip kind `reserve`); an explicit `--provider`/`--model` naming it is
  refused in preflight; a `--require` naming it refuses the run (exit 5). `c3 providers` adds the
  hold to the entry's row (VERDICT stays `available`) and `c3 router explain` marks it `[held:
  reserve]`.
- `"ext": {"on_request": true}` — an **on-request** entry. It is never seated automatically: not by
  the bare default, not by any panel draw, not by `--panel-all`. It runs only when named exactly —
  `--provider <label> --model <its model>`, or a `--require` matcher that names the entry itself
  (`#<n>` or `<provider> :: <model> [engine]`). In listings it shows as skipped with kind `request`
  ("on request only"); `c3 router explain` marks it `[on request]`.

## Parking a run (detach) and member control

A panel acceptance runs 15–60 minutes. Add `--detach` and carry on.

- `--detach` — run in the background, return at once. It is checked first: a refusal (missing
  brief, no available reviewer, a live consultation of the task) comes back immediately, exit 1,
  nothing written. Success prints the detach id, the status file and the come-back commands.
- `--status [--id <id>]` — read status files only, never blocks: exit 0 = done and every member
  usable (a panel: every required one), 1 = done with a failure (or the background died), 2 = still
  running, 5 = done without a required member. Before its engine turn a member shows its phase
  (`preparing: worktree`), not `running`. An ambiguous id
  prefix is refused. `--status --prune` deletes status files/logs of runs done/died > 7 days
  and the throwaway worktree an ended run left, unless a process of that run is still alive.
- `--wait [--id <id>] [--wait-timeout-sec <s>]` — block until done; without a timeout, up to the
  run's own budget. Use a value below your tool's command timeout.
- `--kick --member <NN> [--id <id>]` — stop ONE running member by its handoff number; its
  partial is salvaged, it is recorded `failed: stopped by the operator`, and the panel goes on.
  Exit 0 once acknowledged, 3 if not within 10 s. Ask the operator before kicking a merely-slow
  member.

- `--cancel --id <id> [--member <NN>]` — end a detached run, or one member of its panel, in ANY state (waiting,
  preparing, running): processes stopped, reservation released, its throwaway worktree removed, state
  `cancelled`, no ledger entry and no partial. Exit 1: something had to stay (a live process, a file or worktree
  that could not be cleaned or removed; named), and `--status` says "not cancelled in full" - `--cancel` again, the next run
  of the task or `--status --prune` tries once more. (A finished consultation with a good reply keeps exit 0; a `WARNING` line
  names what stayed.) To keep what a running reviewer wrote, use `--kick`.

Record the detach id, the brief path and the come-back command in the task's `state.md`. While
a detached run is live: never start a second consultation on the task, never edit the brief or
the files under review, and do not act on a reply you have not read.

## Secrets in the records

At the end of a run C3 takes secret-shaped values out of the files the run left (event streams, reply, partial) and
says so in the reply file. Known are: the usual key forms, the VALUES of the key variables the roster and the Codex
config name (16 or more characters), and the project's own patterns in `.c3/secret-patterns` (one regular expression
per line, `#` a comment; a bad line refuses the run and names its number). Of a known value a piece of 16 or more
characters goes too. In a JSON file (`*.reply.json`, the ledger, the findings) only text values are cleaned; what matches in a
field name, in an id or across fields stays, and the file is named as not clean. Not found: a shorter piece, another encoding (base64), and a key known only by its form that is
split over lines or over different fields of an event. A run that was cut off leaves its stream
raw until the next run of the task, `--cancel` or `--status --prune`; its recovery record stays while a file could not
be cleaned (`--cancel` exits 1 then). Before the reviewer starts, tracked files that
hold a key are named as a warning, in the tree the reviewer will read: it can read them, and its vendor gets what it
reads. Files that were not checked (over 1 MB, unreadable) are named too.

- `c3 consult --scan-secrets [--task <t>]` — list what older records hold (`handoffs/`, `sessions.json`, `findings.json`): file, line, kind, never the value; exit 1
  when there is anything or a place could not be checked (a link in the place of a directory is never entered).
  `--fix` cleans in place, except while a run of the task is alive. What was committed or pushed stays there: replace such a key.
