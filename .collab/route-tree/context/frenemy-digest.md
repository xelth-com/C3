# frenemy (github.com/noblehacks/frenemy) as a source of ideas for C3 - digest, 2026-12-08

## 1. The two projects

**C3:** a single Rust binary. A coordinator agent session (one of ten host CLIs) asks read-only reviewer CLIs from other AI labs to review code, alone or as a panel. Panels are routed by track record and remaining subscription quota. Every consultation is recorded as files under `.collab/<task>/`: brief, verbatim reply, ledger, findings with statuses. `c3 work` runs a model as a coding worker (claude, codex and muse engines only) in the live checkout. C3 also has an MCP server and an optional SurrealDB index.

**frenemy:** MIT, Node.js standard library only. It registers Claude Code, Codex, Antigravity (`agy`, Gemini) and Kimi Code as MCP servers inside each other. The app the user types into is the "driver" and can call the other three. Each peer offers:
- `ask_<peer>`: a read-only consult.
- `ask_<peer>_write`: work in an isolated copy that the driver applies later.
- `crew_job_status`, `crew_job_apply`, `crew_job_abandon`, `crew_job_recover`.

A VS Code panel ("Snitch") shows who is working.

## 2. Facts and maturity

- **Repository:** created 2026-07-18, last push 2026-11-16. 243 stars, 63 forks, one author.
- **History:** 5 commits. v1.0, then "2.0.0" as one 16k-line commit.
- **Size:** 104 files, about 16k lines, about 6.4k of them tests that use stand-in CLIs.
- **Live testing (RELEASE-STATUS.md):** real apps were used only on the author's Mac. The Kimi route was never confirmed. agy and Kimi were never tested as drivers. "Not certified for production use."
- **Verdict:** careful engineering in a narrow scope, not a toy. The README reads like marketing, but the code matches its claims. There is no routing, no record of consultations, no panel and no database.

## 3. Architecture

**Call chain:**
1. The host calls the relay `tools/ask-<peer>-mcp.mjs`.
2. The relay uses `tools/relay-core.mjs` (`serve`, `runWrapper`, `envelope`, `killTree`).
3. That starts a wrapper built on `tools/wrapper-common.mjs`.
4. The wrapper runs the vendor CLI with the prompt between two copies of a guard line ("Do not delegate to another agent or invoke MCP tools").

**Write path:** write tools go through `tools/worker-guard.mjs` to `tools/worker-workspace.mjs`.

**Installer:** `install.mjs` writes every peer into each host's global config, with `FRENEMY_DRIVER=<host>`.

**Read-only enforcement:**
- Codex: `--sandbox read-only`.
- Claude: `--disallowedTools Bash Edit Write ... --strict-mcp-config`.
- Kimi: `--agent-file tools/kimi-consult-agent.md`, whose frontmatter `disallowedTools` lists Write, Edit, Bash, Cron*, Agent and AgentSwarm. The wrapper refuses to run if the file is missing.
- agy: only leaves out `--dangerously-skip-permissions`.

## 4. Comparison

| Capability | frenemy | C3 today | Gap / overlap |
|---|---|---|---|
| Multi-model review | One-shot free-text ask; no panel or schema | Panels, structured findings | C3 far ahead |
| Workers | Every peer; isolated copy; driver-applied apply; parallel on disjoint files | 3 engines; live tree; scope checked after the run; one run per task | frenemy ahead on isolation; C3 on records and quota |
| Agent channel | Synchronous MCP call, stateless, answer inline | Files, resumable threads | C3 more durable |
| Shared memory | Job claims and journal; a panel only humans read | Ledger, findings; SurrealDB graph planned | Neither has an agent-readable store |
| Decision records | None | Ledger, statuses, ratings | C3 ahead |
| Routing | The driver picks by tool name | Weighted draw, priors | C3 ahead |
| Quota | Error-text regex; agy log tripwire; reassignment | Live quota, budget windows, parking | C3 ahead; take two details |
| Read-only | CLI flags, Kimi profile | Worktrees plus tree check | C3 stronger |
| Hosts | 4; edits each host's global config | 10; plugins | C3 broader |
| MCP | The transport, one server per peer | One read-and-record server; no worker tool | Different roles |
| Persistence | JSON plus fsync'd journal, nothing deleted | Files; optional SurrealDB | Same philosophy |
| Tests | Adversarial guard cases, crash at every step | Rust suite, fake CLIs | Borrow the case list |

## 5. Ideas worth taking, ranked

**1. Isolated worker with a coordinator-applied transaction** (`worker-workspace.mjs`: `cmdPrepare`, `verifyBeforeWrite`, `cmdApply`, `cmdRecover`).
- **What frenemy does.**
  - Prepare claims exact files, hashes them and copies the tree into staging.
  - Apply first rejects any staged change outside the claimed files, and any original that changed since prepare.
  - It then backs up, replaces each file atomically and journals with fsync.
  - A crash blocks every other job until `recover --stopped`.
- **Why it beats C3.** C3 workers edit the live checkout, and scope violations are fixed by hand. Engines without a sandbox can only become workers safely this way (direction 1).
- **How it maps onto C3.** `c3 work --isolate` uses `engines/worktree.rs` plus an overlay of uncommitted files, and `c3 work --apply <id>` writes through `contain.rs`.
- **Cost:** 4-6 days.
- **Risks:** per-worktree build directories (disk, cargo memory); correctness of the overlay.

**2. Per-file claims for parallel workers** (`checkScopeClaims`, `scopeKey`: case/NFC probe, ancestor clash).
- **What it gives C3.** It replaces "one run per task". Later the claims become SurrealDB records.
- **Cost:** 2 days after #1.

**3. A Kimi agent profile that denies tools.**
- **What it gives C3.** C3's kimi engine has no restriction flag and detects writes only after the fact. A profile prevents them, and also turns off AgentSwarm, a quota leak.
- **How it maps onto C3.** `engines/kimi.rs` passes `--agent-file` and refuses to run without it.
- **Cost:** about 1 day plus a live probe.
- **Risk:** it is unverified that kimi honours the profile in `-p` mode.

**4. A boundary canary after CLI updates** (unmerged PR #2).
- **What the PR does.** A static argv check, plus a live write/shell/nested-agent probe whose checker has a selftest. An inconclusive result never counts as a pass.
- **How it maps onto C3.** A write-attempt turn in the `c3 maintain` smoke, judged by `tree_check`, with rollback on failure.
- **Cost:** 1-2 days.

**5. A mid-run agy quota tripwire** (`wrapper-common.mjs` `agyQuota`).
- **What frenemy does.** It tails `--log-file` every second for agy's own `RESOURCE_EXHAUSTED (code 429): Individual quota reached` line, kills agy and parses the reset time.
- **Why it beats C3.** A fixture in C3's `panel/run.rs` shows an agy member failing on this text after 297.6 s.
- **Cost:** about 1 day.

**6. Hand a quota-stopped job to another seat** (`notes/WORKER-SAFEGUARDS.md`).
- **The protocol.** Confirm the old process stopped, keep the partial work, re-assign the rest, never run both.
- **How it maps onto C3.** `c3 work --handoff <id> --provider <lab>-codex|<lab>-claude` carrying `patch.diff`. This is direction 3.
- **Cost:** 2-3 days.

**7. Pointer-only channels with a single writer each** (unmerged PR #6, "Hive-Lite").
- **The pattern.** Append-only one-line pointer entries, one writer per channel, a single board, bounded job cards, attempt-numbered results, a wake on inbox change at zero tokens, and requested versus observed model recorded.
- **How it maps onto C3.** SurrealDB tables with LIVE SELECT, and MCP returning pointers (direction 2).
- **Cost:** 3-5 days.
- **Risk:** the source is unmerged and Linux-only.

**8. Liveness judged on evidence** (`model.js` `windowsFor`).
- **What it does.** A silence verdict comes only from a declared bound, a declared beat interval or the job's observed rhythm.
- **How it maps onto C3.** `--status` labels members `quiet` or `dead`.
- **Cost:** about 1 day.

**Confirmations, not new ideas:**
- The pid plus start-time check before each signal is weaker than C3's planned fix.
- The nonce-tagged untrusted envelope suits future agent messages.

## 6. Communication, shared structures, MCP economy

- **Channel.** A synchronous call that starts a fresh process with no thread, and returns a "Driver receipt" for write jobs.
- **Recursion.** Only the guard line blocks it: every peer sits in every host's MCP config, and only the Claude consult path uses `--strict-mcp-config`.
- **Shared state agents act on.** Only `.worker-state/` (claims, hashes, journal, mkdir locks with heartbeat).
- **State no agent reads.** The `~/.fleet` rows, which feed the human panel.
- **What is missing.** No knowledge tree, decision record, database or blackboard.
- **MCP context economy.** None: answers come back inline up to 300 KiB, and three peers mean 18 tool schemas, 12 of them duplicates. Cancellation is handled well: a cancel kills the process tree and checks that it stopped.

## 7. Do not take

- **The all-to-all mesh.** It costs context and leaves the recursion hole open.
- **Inline answers and stateless consults.** They would lose C3's file records.
- **Copying the whole tree as staging.** A Rust `target/` would be copied.
- **The Node runtime, the global-config installer and the panel.** C3 is Rust-only and ships plugins.
- **agy "read-only" by not pre-approving tools.** Weaker than what C3 has.

## 8. License

MIT (© 2026 Zakariya Syed). Code may be reused if the notice is kept. In practice, for a Rust project, the reuse is ideas and test-case lists. Treat the unmerged PRs as ideas only.
