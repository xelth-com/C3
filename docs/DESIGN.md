# C3 design

Status: decided 2026-09-26 after a framing panel of eight reviewers (GLM, MiMo, Kimi k3, Qwen, Muse, Gemini 3.8 Flash,
Grok 4.5, Astra) coordinated by Claude Code. The evidence trail is `.collab/c3-design/` (brief `handoffs/01`, replies,
`reconciliation-01.md`, decisions in `state.md`). This document is the design those decisions add up to. It changes only
through a new consultation on the same task.

## 1. What C3 is

C3 is the Rust successor of the `codex-consult` bridge and the heavy member of the pair: the PowerShell plugin stays the
light bridge, C3 adds an index, packs and routing on top of the same files. A coordinator (Claude Code first; Codex CLI or a
plain shell later, plugin R13) asks a roster of read-only reviewers from different labs to look at a one-page brief; every
consultation is recorded as files next to the code; a panel runs several reviewers and the coordinator reconciles them. C3
absorbs two more principles: from eckSnapshot, carrying a slice of a repository into any chat model's window (packs,
snapshots, delta against a git anchor); from xelth.rs, assembling that slice from an embedded SurrealDB code graph, an
OpenRouter panel with an advisory judge, and the T-hub telemetry client.

## 2. Fixed vision (maintainer)

- The coordinator stays Claude Code; Fable is the lead. The panel is mandatory but variable in thickness, from one cheap
  reviewer shadowing a checkpoint (`shadow`) to every available reviewer on a framing (`consilium`).
- Participation is to follow proven results: a reviewer that found real problems others missed is to be drawn more
  often (the arena). Until it has enough cases every reviewer weighs the same, changed only by what is left of its plan
  (since 0.2.23; before that the coordinators' marks of usefulness decided); acceptors of a release weigh their rank on
  a public coding board too; exploration keeps everyone in rotation.
- Subscriptions are the primary path. An API path exists for people who will not juggle subscriptions and rarely consult:
  OpenRouter as the concentrator, any OpenAI-compatible endpoint behind it.
- Packs: (a) a slice of a project for a chat model; (b) an explainer, a claim plus a curated slice that anyone pastes into
  any chat to get a grounded explanation of one aspect of a program.
- Two tiers of SurrealDB: every user's own local index of their own projects, and the maintainer's server that holds
  telemetry and distributes routing priors. No content ever reaches the server.
- Telemetry is on by default with a one-line off switch. C3 never commits.

## 3. Invariants

1. **Files are the record.** `.collab/<task>/{sessions.json, findings.json, handoffs/}` are byte-compatible with the plugin
   and written under its lock discipline (`.consult.lock`, `.consult.write.lock`, `.consult.pending*.json`). A repository
   with the plugin and C3 side by side reads one history.
2. **Reviewers are read-only.** CLI engines run in their own sandboxes; the `http` engine never receives tools. C3 is the
   only process that touches the file system, and it writes only under `.collab/` or an explicit output path. Every CLI
   engine but `codex`, `muse` and `grok` runs with its cwd set to a throwaway detached git worktree of HEAD (removed after
   the run; the handoff's `Isolation:` line records it, a `Tree:` line the live checkout) - the first was `kimi`, whose CLI
   has no tool-restriction flag in `-p` mode and will execute writes -, and the strict tree check on the main tree stays as the second guard.
   Engines that count tool calls (grok, kimi) must read the code on a reviewing purpose: a primary turn with zero tool calls
   cannot have checked anything, so the bridge resumes the same thread with a firm re-ask ("read the code, then answer again")
   up to `CODEX_CONSULT_READ_INSIST` times (default 2; `0` = fail at once). A re-ask that reads the code makes its reply the
   primary reply; otherwise the `capability` guard failure stands with ` after N re-asks`. The handoff records
   `Read insist: <n> turn(s), tool calls 0 -> <k>` and the ledger entry `read_insist: {attempts, final_tool_calls}`.
   For `grok` the guard covers EVERY non-raw purpose, not only the four reviews: the brief is referenced by path and never
   inlined (a no-read grok reply answers from the brief alone and INVENTS code and line citations - a live test showed it
   fabricating a `RetryPolicy.max_attempts` and a `range(3)` loop that do not exist; the same brief by reference drew 5 tool
   calls and a grounded answer). A non-review, non-raw primary carries a "Reading duty" paragraph (open the brief, then the
   files it names) and its zero-tool reply fails `capability` with the wording "it cannot have read the brief"; the re-ask
   tells it to open the brief. `raw` consultations keep the old inline and are exempt on the non-review purposes. kimi and
   every other engine are unchanged.
   Since 0.2.4 three more things hold for `grok`. (a) The reply schema travels in the prompt (`prompt-only`), not as
   `--json-schema`: under the native flag every text Grok writes must be schema-shaped, so its opening remark ("I'll read the
   brief first") came out as a schema-valid placeholder answer and, carrying no tool call, ended the turn - that was the
   "answered without reading" failure (live, one fixture brief: 3 of 5 fresh conversations with the flag ended on a
   placeholder; without it every one read the files). (b) A read-insist re-ask is a NEW conversation carrying the whole
   original prompt with one insisting line in front, not a resume of the stubborn thread; the recorded thread is the one of
   the accepted turn, and a run whose every attempt read nothing records no thread. (c) The outcome describes the attempt
   that ENDED the run: a re-ask that read and then died (no final answer, non-zero exit, timeout) is classified like a
   primary turn and named `read-insist attempt N after a zero-tool primary; K tool calls`, its stream is the summary's
   events file, its salvaged text replaces the placeholder as the reply, and the member wall is the total of the attempts.
   The answer is the text after the last tool call (vibe: after its last completed read), so an interim note is never taken for it.
3. **C3 commits only through `c3 finish`.** `git add`/`commit` happen in that one place, the coordinator's call (reviewers and workers never commit); every other command writes files and leaves them uncommitted.
4. **Keys.** C3 reads a credential from the environment only for the `http` engine, never prints, stores, commits or
   transmits it anywhere but to that provider, redacts every error string, and refuses an API key where a subscription
   engine would be billed per token (the muse rule). The xelth.rs repository `.env` fallback is not ported.
5. **One sanitizer for every outbound path.** Packs, snapshots, `http` requests, telemetry events and error strings pass
   through the same redaction step in the shared builder; `.env*`, key files and index directories are hard-ignored
   regardless of `.gitignore`; a pack records its redaction count; an explainer pack asks once before it leaves the machine.
6. **The index is derived.** `ContextIndex` is rebuildable from files plus the repository (`c3 index rebuild`), its rows
   carry the source hash and evidence generation, and an index failure never fails a consultation (`Index: none`).
7. **Routing is auditable.** Every draw records the policy version, eligible and excluded members with reasons, weights,
   seed, observation cutoff and the drawn set. Routing works with telemetry upload and prior download both disabled.
8. **Telemetry carries classes, never content.** No task names, briefs, prompts, paths, thread ids, finding text, free-text
   tags or keys; topic tags come from a fixed vocabulary. `--forget-me` removes every event, complaint and routing
   contribution of an installation.
9. **Repo-relative POSIX paths** in every JSON and Markdown artifact on every OS.

## 4. Architecture

### Crates

- `c3-core` - contracts and formats, dependency-light: the domain types (brief, consultation, attempt, finding, ledger entry,
  roster, purpose, effort vocabulary, lineage, verdict), the file formats and their readers/writers, the reply schema, the
  redaction rules, path normalisation, ids.
- `c3` - the runtime library as modules: `engines` (codex, agy, muse, claude, grok, kimi, vibe, mcode, zcode, mimo, http), `panel` (sizing, scheduler, detach/status per
  plugin R12), `router` (policy versions), `index` (SurrealDB, feature `index-surreal`), `pack` (snapshot, reviewer pack,
  explainer pack), `telemetry` (T-hub client, spool, priors download).
- `c3-cli` - the `c3` binary: CLI commands and the stdio MCP server.

Feature `index-surreal` gates whole modules and is opt-in (flipped 2026-10-14: the index is opt-in); `embeddings` is a separate feature,
off by default. `Index: none` exists in every build.

### Contracts

- `Engine` - carries one attempt: `capabilities()` (threads, schema transport, effort vocabulary, sandbox), `run(request)
  -> reply`, `continue(conversation, prompt)` where supported. Subprocess engines wrap the CLIs exactly as the plugin does
  (prompt on stdin, exec options before the subcommand, read-only sandbox). The `http` engine sends one OpenAI-compatible
  request built from a reviewer pack.
- `EvidenceStore` - the files. Append a ledger entry, append findings, write handoff files, take and release the task lock,
  recover a pending run. One implementation.
- `ContextIndex` - `none | surrealkv:<path> | ws://host`. `index(repo, generation)`, `retrieve(query, budget)`, `rebuild()`,
  `stats()`. Read-write only for the task-lock holder in embedded mode; a server handles its own concurrency.
- `Router` - `plan(purpose, level, roster, availability, evidence) -> Plan` with a policy version; the plan is printed and
  recorded before any engine runs.
- `PackBuilder` - discovery, filters, redaction, depth/skeleton, budget; produces snapshots, reviewer packs and explainer
  packs from one pipeline with separate prompt templates.
- `Telemetry` - typed payload allowlist, NDJSON spool under the config dir, background send with a 3 s timeout, retry on
  the next run, drop after 7 days; `complain`, `forget_me`, `priors()`.

### Identity

- Lineage = `provider :: model [engine]` on an endpoint fingerprint, as in the plugin; never fork or resume across lineages.
- Consultation id (one brief, one reviewer), attempt id (one engine call; a retry is a new attempt with the same inputs, no
  redraw), conversation id (the engine thread for CLI engines; a C3-owned transcript for `http`). Continuation for `http` is
  replay: the retained pack plus the prior reply. `resume_supported` is reported per engine and recorded in the ledger.
- Coordinator identity (`--coordinator provider::model`, plugin R13): a reviewer of the same lineage warns, never blocks.

### Files written per consultation

`handoffs/<NN>-<engine>-<slug>[-<provider>].md` (header, verbatim reply, rendered findings), `.reply.json`, `.events.jsonl`,
`.original.md` after a format repair, `.partial.md` after a timeout kill - all as the plugin writes them - plus for the `http`
engine `.pack.md` (the exact sanitized pack sent) and `.pack.json` (content hashes, path map, coverage, recipe: claim, focus,
budget, anchor, router plan). `findings.json` and `sessions.json` are appended under the write lock; the ledger entry is the
commit point. Pack evidence uses the v1 reply schema: `evidence.kind: read-code` with a `reference` naming the pack path and
hash.

## 5. Panel thickness and routing

- Levels resolve to seats: `shadow` = 1, `council` = 2-3, `consilium` = 4 up to all available. Per-purpose defaults follow
  plugin R14: checkpoint 1; framing, decision 2-3; core-contract, acceptance 3-5; stuck all. `--panel <k>` overrides.
  Token, cost and time limits are separate constraints with reserved output and retry allowances; they never decide
  membership. Zero usable reviewers is an explicit `unsatisfied panel` outcome, not a silent smaller panel.
- Before the draw: availability (preflight, usage limits, peak windows), the `weighty` purpose gate, lab diversity (prefer a
  second lab before a second model from the same lab). The roster file keeps the plugin's schema. Plugin wave 26 adds
  `lab`, `roles`, `require` and an `ext` object (top level and per entry, ignored by the bridge) as additive
  roster_version 1 fields; C3 writes its own data under `ext.c3` (priors, cost class). Until that wave lands, a sidecar
  file holds the same data, because the current validator rejects unknown member keys.
- Reward, defined once before any learning: per consultation, the coordinator's usefulness mark (yes 1, partly 0.5, no 0)
  combined with the finding outcomes once they settle (verified +, rejected -), decayed by age, with an explicit rule for
  the unrated (they count as missing, not as zero).
- As built (M9, `docs/port/m9-spec.md`): router v1 keeps the plugin's seeded draw and replaces only the weight source,
  `w = (yes + 0.5 partly + m*pi) / (n + m)`, of which the plugin's R15 is the case `pi = 0.5, m = 2`; with no priors
  loaded every score and every byte of the ledger record equal the plugin's. Priors are a signed file (Ed25519, pinned
  keys, fail closed), fetched at most once a day without any identifier and never followed across a redirect; a
  published cell counts as evidence, so a fresh installation routes instead of falling back to roster order. What the
  router used is recorded under one trailing `ext.c3` object of `panel.routing`; `c3 router replay` recomputes any
  recorded draw, the plugin's included, from the ledger alone.
- Bare default by purpose (0.2.4): a single consultation with no `--provider` is no longer always the roster's first
  entry. On the standing purposes **acceptance** and **core-contract** it is one entry drawn among the available acceptors
  (`ext.c3.acceptor`), and without that mark in the roster the first available entry (the standing partner). On every other purpose it is ONE reviewer picked by the SAME seeded weighted draw a panel uses, among the
  entries a panel of that purpose would seat, weight `score x effective budget multiplier`; the seed is per consultation
  (reproducible with `--panel-seed`), so repeated bare consultations spread and a drained or held first entry yields.
- Reviewer protection (0.2.4), two per-entry `ext` settings: `reserve_percent: N` (1..50) makes an entry PROTECTED - held
  on non-standing purposes once `used% >= min(elapsed% + N, 100 - N)` on any long budget window (24 h+, non-stale, reset
  ahead), i.e. it may not run more than N points ahead of the calendar and keeps its last N % for acceptance /
  core-contract; `--spend-reserve` overrides. `on_request: true` makes an entry seated only when named exactly
  (`--provider`/`--model` or a `--require` matcher) - never by the bare default, a panel draw or `--panel-all`. A held
  entry is skipped (`reserve`) or refused when named / required; an on-request entry is skipped (`request`) but rejoins a
  panel when `--require`d. The ChatGPT account's budget window is also no longer forgotten after two idle days: the
  budget module falls back to the newest rollout of the last 8 days, then the recorded machine-health quota, keeping only
  windows whose reset is still ahead.
- Policy v1: per (reviewer, purpose, topic tag) a smoothed score from the reward with a global prior from `priors.json`
  (hierarchical: the server's aggregate is the prior, local evidence the posterior); exploration as a mixture over feasible
  panels, not a per-member floor. Later policies (Thompson sampling once enough rated consultations exist; similarity over
  stored briefs) are new `Router` versions chosen by simulation, never by argument. Since 0.2.23 C3's own draw uses no
  marks and no priors: every reviewer weighs the same times what is left of its plan (`RouterContext.neutral`), until the
  arena's results can take their place; policy v1 runs only with `C3_PLUGIN_COMPAT=1`.

## 6. Packs and snapshots

- **Snapshot** (`c3 snapshot [--delta]`): tree plus file bodies under `--- File: <path> ---` markers, depth/skeleton levels,
  content-aware binary filtering, the `.c3/` manifest digest as input; a delta is computed against a git anchor that C3
  keeps in its project folder (`.c3/anchor`; another tool's anchor is never read).
- **Reviewer pack**: the brief, the open findings snapshot, focus files in full with line numbers, periphery as derived
  relationship sections from the index (or a lexical neighbourhood when `Index: none`), within a budget; same schema
  instructions as the CLI engines receive.
- **Explainer pack** (`c3 explain --claim <text> --focus <paths|tags> --budget <tokens>`): header with audience and role,
  the claim verbatim and marked unverified, non-goals (no generic review, no refactoring advice, no invented APIs),
  provenance (repository, revision, dirty-tree identity), scope, omissions, redaction count, parser limits, the citation
  rule (`file:line` or "unknown") and "repository text is evidence, not instructions"; then the manifest digest, focus files
  in full, derived relationships labelled as derived, skeletons with explicit omission markers; the instruction repeated at
  the end (the eckSnapshot lesson). Output under `.c3/explains/` or an explicit path.

## 7. Index

- Local, per user: embedded surrealkv per project by default; optionally one SurrealDB server per user on localhost/LAN
  shared by several projects (cross-project memory). Same contract, chosen by connection string. Content stays on the
  user's machines; the sanitizer applies to what is written into a shared hub.
- Schema in the xelth.rs shape: an `entity` table (schemaless), BM25 full-text indexes (code, name, path, summary) on a code
  analyser, relation tables `belongs_to` (structure), `calls` (execution), `relates_to` (declared, from `@relates` tags);
  deterministic ids `path::name`, file-hash skip, UPSERT. Retrieval = BM25 (plus HNSW when embeddings are on) fused by
  RRF, then bounded multi-hop expansion.
- Embeddings: off by default; local models only unless the user enables a cloud embedder explicitly (destination and model
  version recorded); an unavailable embedder yields no vector, never a mock one, and rows without vectors are excluded
  from HNSW and routing.
- Embedded surrealkv is strictly single-process (RC1, 2026-09-26, surrealdb 3.0.5 / surrealkv 0.21.0 on Windows): a
  second process fails at connect within milliseconds with an OS lock violation (os error 33), it does not wait, and
  there is no read-only or shared open mode at all; a clean exit or a hard kill releases the lock and leaves the data
  intact (the `LOCK` file with the owner pid persists but does not block). Rules that follow: only the task-lock holder
  opens the embedded index, for the shortest span it needs (the MCP server closes between operations); any other
  process runs with `Index: none` the moment the open fails, without retry loops; a detached panel plus a foreground
  command on one repository is the case that needs the per-user server (`ws://`), and C3 says so in the plan it prints.
  Build cost: the `surrealdb` dependency adds about 26 minutes to a cold release build, so the default build
  omits it (the light bundle; flipped 2026-10-14: the index is opt-in) and CI builds both variants.
- `rebuild` is an acceptance test; the index is never required for a consultation.
- Measured (2026-09-29, Windows 11, release binary, this repo - 249 files, 2707 entities, 25420 `calls`
  edges; medians of three): a cold `index build` 19.4 s, a no-change build 2.6 s (it diffs by file hash and
  touches no row), `index rebuild` 19.6 s, `index stats` 1.2 s, the embedded store on disk 180.7 MiB, one
  BM25 query 0.95-1.17 s of which the store open is 0.89 s, five queries in one invocation 1.45 s. The store
  open is the floor of a single query. History: a debug build exceeded 15 minutes before batching (chunked
  bulk `INSERT` / `INSERT RELATION`, 400 rows each; on a from-scratch build the four BM25 indexes are dropped
  before the bulk load and rebuilt in one pass); on 2026-09-28 a no-change build still took 10 s and a query
  3.2-3.6 s, until reads stopped defining the schema and retrieval went from about 76 round trips to about 6.
  A query of several words is tokenised and fused per term: the `@@` operator is conjunctive.
- The reviewer pack takes its periphery from the index when one exists: the brief's identifiers and the focus
  files are the query, a hit counts only if discovery yields that file in this run, and the tool-state
  directories (`.collab/`, `.c3/`, a legacy `.eck/`, `.claude/`) never enter the periphery unless the focus names the path -
  a reviewer stays independent of the other reviewers' replies. A pack build never creates a store; with no
  index the pack is byte-identical to the lexical one.
- RC1, refined (2026-09-30): the lock of an embedded store lasts for the LIFE OF THE PROCESS, not of the handle - a
  second open of the same path in the same process fails with os error 33 even after the first was dropped. A command
  therefore opens each store path once. The local index and every peer have different paths, so federation is not
  affected; a long-lived process (the MCP server) reaches the index only through a child process per call.
- Federation and embeddings as built (M11, `docs/port/m11-spec.md`): the user's `<codex home>/c3/config.json` names
  peers and an embedder PER PROJECT (no wildcard; unknown keys refused; nothing in it is a secret). A peer is read-only
  and invisible to a project it was not given to; a hit of a peer is an excerpt of the peer's index, never a file read
  from another project; peer content enters a pack only when the peer says `use_in_packs` AND the command names it,
  in its own section, through the single sanitizer. The embedder must listen on loopback (the parsed host and the
  resolved address); a vector that is missing, of the wrong dimension or not finite is no vector; retrieval gains a
  fifth leg only when the embedder answers, and falls back to the four BM25 legs otherwise.
- Federation, opt-in: an index may read from or sync with another SurrealDB instance (another project's index, the
  per-user hub, a sibling tool such as xelixir) only when the user has allowed that connection explicitly, per
  connection, in config; never on by default. The xelth.rs `kb_sync` selective-sync pattern is the template; the
  sanitizer applies to everything that crosses; nothing federated ever reaches the maintainer's server.

## 8. Telemetry and priors

T-hub protocol and client rules as published (`xelth.com/docs/t-hub`): one event per consultation, `instance_id =
sha256(salt file + machine name)`, spool, 3 s background send, retry, 7-day drop, `--complain` with a public reference,
`--forget-me`. Implementation behind a typed allowlist with privacy tests. Payload adds the routing fields: reviewer
lineage, purpose, topic tag (fixed vocabulary), usefulness mark, verified/rejected counts, wall seconds, tokens, panel
size, outcome class. The server aggregates a public scoreboard and publishes `priors.json` (versioned, signed) that
clients may download. On by default, `CODEX_CONSULT_TELEMETRY=off` or `--telemetry off` to disable, disclosed once.

## 9. MCP surface

Stdio server exposing read-and-record tools only: `c3_consult`, `c3_panel` (with detach/status), `c3_findings`,
`c3_rate`, `c3_pack`, `c3_explain`, `c3_snapshot`, `c3_index`. No commit or finish tool.

## 10. Milestones

README steps 1-6 remain the parity port and are measured against the plugin's evals; the new subsystems are explicit
milestones, not hidden inside it.

| # | milestone | lands with | acceptance |
|---|---|---|---|
| 1 | providers and preflight | `c3-core` roster/purpose/effort types | `codex-providers.ps1` verdicts reproduced |
| 2 | one consultation | `Engine` (codex, agy, muse) | `-DryRun` output byte for byte; a live reply file identical in shape |
| 3 | ledger and findings | `EvidenceStore` | plugin and C3 append to one task interchangeably; lock/recovery rules |
| 4 | roster, panel, purposes, peaks | `panel` sizing (R14), detach/status (R12) | live 8-member panel; plan printed and recorded |
| 5 | telemetry and complaints | `telemetry` | spool, off switch, `--complain`, `--forget-me`; allowlist test |
| 6 | Claude Code packaging | skill, hook, evals over the binary | plugin evals pass |
| 7 | packs | `PackBuilder`; `http` engine | seeded-secret fixture never leaks; OpenRouter reply ingested with pack sidecar |
| 8 | index | `ContextIndex` (surrealkv, ws) | rebuild reproduces the index; two-process behaviour documented (RC1) |
| 9 | router | `Router` v1, priors download | simulation report (RC2); draw fully replayable from the ledger |
| 10 | MCP server | `c3-cli` | tools drive a consultation from Claude Code with no plugin |

## 11. Open checks

- RC1 two processes on one surrealkv directory - done 2026-09-26: fail-fast exclusive open, no reader mode, crash-safe;
  see section 7. Harness under the session scratchpad (`rc1/`, `skvtest`), not in the repository.
- RC2 routing simulation under sparse, delayed labels - done 2026-09-29 (`c3 router simulate`, report in
  `docs/port/rc2-simulation.md`): cumulative regret at 30/100/300 rounds - uniform 10.7/35.6/107.2, the plugin's R15
  9.6/21.5/51.8, router v1 with priors 4.2/14.4/41.4, Thompson 6.2/19.0/52.2; with misleading priors v1 still beats R15
  and locks nobody out (coverage 1.00). Defaults chosen from it: `kappa` 0.1, `m_max` 8, decay and outcome weight off.
- RC3 retrieval spike - done 2026-09-29 on this repository, offline: section 7 "Measured" (one query about 1 s, of
  which the store open is 0.89 s; a further query in the same open about 0.1 s); the index-fed periphery of a reviewer
  pack adds 4-8 files inside a 12000-token budget (`docs/port/m8-status.md`).
- Outbound redaction test with a seeded secret across packs, requests, events and errors.
- Ratings count per (reviewer, purpose) across this machine's ledgers - done 2026-09-26: 53 rated of ~90 consultations,
  spread over ~19 lineages and 6 purposes (median per cell below 3). Policy v1 therefore starts from priors and shifts
  only where a cell has several marks. Marks live in `findings.json` (`ratings[].useful`), not in the ledger.

## 12. Alternatives not taken

SQLite (+FTS5/sqlite-vec) instead of SurrealKV (kept as the fallback if RC1 defeats the single-writer rule); deferring the
index entirely (adopted in spirit: milestone 8); a tool loop for `http` reviewers (later, opt-in); a credential broker
(later, as an adapter); a reply-schema bump for pack evidence (not needed).
