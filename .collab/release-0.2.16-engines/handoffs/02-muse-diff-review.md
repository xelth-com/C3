# Handoff 02 - Meta Muse (muse): diff-review

Date: 2026-12-08 17:14 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.4.25-R9361.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.4.25-R9361.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 10 of 30 for -Provider meta (engine applied).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: fe153428-2deb-4ebd-ab94-322ab18e9acf.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-ccdaa51879474651b6a6b99a94a71601.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a2566b-edc0-7b60-a316-7d7be8f785c3` (source: events).
Brief: `.collab/release-0.2.16-engines/handoffs/01-claude-diff-review.md` (sha256 353889e2d379). Reviewed: 661944b, base 661944b0044dd630e4ef73e62c2dccda5146fdf9, tree sha256 717d8f4c215d, 0 changed files.
Bridge outcome: usable reply. Wall time: 221.1 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\engine-mimo\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Live-window blocking is sound, but a plan-less entry sharing a spent key escapes the block and a label-only `zai` coordinator silently disables the lab rule. Findings: 0 blocker, 2 major, 3 minor, 1 note (F02-1..F02-6, tracked in `findings.json`). Structured reply: `handoffs/02-muse-diff-review.reply.json`.
Raw event stream: `handoffs/02-muse-diff-review.events.jsonl`.
Verbatim reply follows.

---

# Diff review B of 0.2.16 — answers by number

**Q1. Vibe read-only.** Yes for the named paths: argv names only `read_file` with `ask`, no `--trust`/`--auto-approve`, env is an allow-list, forced `VIBE_*` apply after the marker scrub so inherited same-name values lose, and `run_typescript` is denied on measured 3.2.1. Two gaps: any `VIBE_*` name (finding #3, e.g. `VIBE_HOME`) passes through unpinned, and nothing pins the CLI version (finding #6). The system allow-list (PATH, SystemRoot, TEMP/TMP, HOME/USERPROFILE, proxy/CA) looks sufficient to start on both OSes, but no live Windows launch is in evidence. User-level `~/.vibe` config/hooks beyond the seven forced keys are unverified — see Requested checks.

**Q2. Stream parser.** Sound on all three: only committed+settled assistant messages form the answer, only completed reads count (`effect_reads` requires `completed`; denied/failed/cancelled/skipped never count, so the zero-read guard fails closed), and late status updates edit in place without moving the split. One edge: the split sits after the last effect of *any* kind, so a trailing bookkeeping effect voids a good reply (finding #4).

**Q3. Quota.** Fresh means observed within 3600 s with 300 s future skew; kept stale readings carry their real age and can never block (`judges_availability` needs fresh). The 120 s failure cache is file-backed, hence cross-process. Resets compare in UTC (display is local-only, harmless); epoch-0 resets never block, only add a dateless `low quota` note. Per-plan blocking (not endpoint-group) is right when plans are distinct caps, but plan-less entries sharing a spent key escape entirely (finding #1, the one invariant break). Rejected-key state persists per env-var name until a good read; a rotated key clears only on the next successful fetch.

**Q4. Coordinator-lab rule.** Ten hosts map correctly; explicit model, then provider/first-token, then host. Label-only `zai` resolves to `""` and silently disables the rule (finding #2). On a Codex host the standing partner for acceptance/core-contract is skipped with a printed `--provider` note, falling back to the old choice with its own line when alone — announced and right, though the partner can rotate versus 0.2.15. `required` is exempt, `--model` lifts the rule, `--panel-all` does not, and every skip prints its flag; floor interplay under a skip is unverified — see RC5.

**Q5. Test mode.** `fetch_allowed` correctly gates network in test mode, and a fresh cached 98%+ window still blocks. The hole is silence: nothing prints cache-only mode, so a leaked `CODEX_CONSULT_TEST_MODE` seats newly-spent reviewers with only an aged QUOTA cell as hint (finding #5).

**Q6. Biggest test gaps.** (1) Real-CLI drift: version, config/hook bypass, Windows launch. (2) Plan-less entry sharing a spent key (finding #1 has no test). (3) Label-only coordinator `zai` (finding #2 has no test). (4) Trailing-effect split (finding #4). (5) Floor warning after a lab skip pushes a panel under minimum.

## Requested checks
RC1: `VIBE_HOME=/tmp/vibe-cfg c3 consult --task t --prompt x --provider vibe --dry-run` in repo root; needs workspace-write (temp dir); settles whether the redirect survives (finding #3); budget 15 min.
RC2: feed `read_vibe_events` a final-message-then-todo-effect stream via `cargo test -p c3 vibe` in repo root; needs workspace-write (build); settles finding #4; budget 20 min.
RC3: scratch CODEX_HOME with cached 100% zai window plus plan-less api.z.ai entry, run `c3 providers`; needs workspace-write; settles finding #1; budget 20 min.
RC4: unit-check `coordinator_lab` with provider `zai`; needs workspace-write (build); settles finding #2; budget 10 min.
RC5: draw a 1-seat panel on a host whose only other seats are its lab and check the floor warning fires alongside the skip line; needs read-only plus a scratch roster (workspace-write); settles Q4 floor interplay; budget 20 min.

---

### Findings

- **F02-1** [major] `crates/c3/src/budget/mod.rs:430` - Entries with no plan (empty budget group) never get live-window availability: a reviewer sharing a spent vendor key escapes the block and can be seated and default-picked. Trigger: Roster holds a plan entry (e.g. plan zai at 100%, reset ahead) and a plan-less endpoint entry on the same vendor key; the plan-less reviewer stays available and can win the walk. Evidence: read-code: budget_key returns "" for any non-openai, non-agy entry with an empty plan; multipliers_for skips empty keys and entry_windows returns no windows, so live_window_block has nothing to judge. Verify: Seed a cached 100% zai window, add a plan-less api.z.ai endpoint entry sharing the key, and check its providers verdict and walk eligibility. Remedy: Group keyed entries by credential (endpoint host + env_key) when plan is empty, or fall back to the same plan group as the keyed sibling, so the 98%-spent key blocks all its seats.
- **F02-2** [major] `crates/c3/src/panel/plan.rs:214` - A coordinator named by a bare provider/plan label such as `zai` resolves to no lab, silently switching the coordinator-lab rule off. Trigger: CODEX_CONSULT_COORDINATOR names provider `zai` (or another slug that is neither a model id nor a lab name) on any host. Evidence: read-code: coordinator_lab tries model_lab(provider) then lab_named_by on the provider and its first token; model_lab("zai") is "" (the zai- rule needs a suffix) and "zai" is not a lab name (the lab is "zhipu"), so the result is "" and every caller treats "" as rule-off. Verify: Unit-check coordinator_lab with provider "zai" (source explicit) and confirm it returns "zhipu" instead of "". Remedy: Map known coordinator provider slugs to labs (zai->zhipu, and any other slug in the roster's provider labels) before falling back to the host, and say which lab was derived.
- **F02-3** [minor] `crates/c3/src/engines/vibe.rs:68` - The vibe child inherits every VIBE_* variable (any prefix match), while the forced list pins only seven names; names like VIBE_HOME or token/config overrides pass through and select which user config the CLI reads. Trigger: Operator environment exports VIBE_HOME (or a similar VIBE_* config selector) pointing at a config tree with plugins, MCP servers, or hooks. Evidence: read-code: vibe_child_env_name_allowed allows any name with the VIBE_ prefix; vibe_forced_env fixes only ENABLE_MCP/CONNECTORS/SUBAGENTS/BACKGROUND_PROCESSES/OUTSIDE_WORKDIR/BYPASS_TOOL_PERMISSIONS/ENABLED_TOOLS, applied later via extra_env.; read-code: extra_env is applied after the host-marker scrub, so forced values win on name collision but pass through every other inherited VIBE_* name untouched. Verify: Spawn the vibe child env with VIBE_HOME set to a scratch dir and check whether the variable survives into the child environment. Remedy: Replace the VIBE_ prefix pass-through with an exact allow-list of Vibe settings the reviewer needs (plus the test pass prefix), and drop the rest.
- **F02-4** [minor] `crates/c3/src/engines/vibe.rs:718` - A trailing non-read effect after the final assistant message voids a good reply: any effect moves the answer split, so bookkeeping emitted last yields 'made tool calls but produced no answer'. Trigger: Stream ends with final assistant text followed by a late bookkeeping effect (todo/scratchpad/discovery update) from the main session. Evidence: read-code: effects counts every distinct tool call of any kind/state, and final_text only accumulates messages after the last effect position; vibe_turn_outcome fails when effects > 0 and final_text is empty. Verify: Feed read_vibe_events a stream of message-final then a trailing completed todo effect and check whether final_text is empty. Remedy: Split the answer at the last read-effect (or the last effect that is not pure bookkeeping) instead of the last effect of any kind.
- **F02-5** [minor] `crates/c3/src/budget/mod.rs:1731` - Test mode forces cache-only quota reads with no line saying so; a production process with CODEX_CONSULT_TEST_MODE set can seat a reviewer whose window filled after the cache was written. Trigger: CODEX_CONSULT_TEST_MODE=1 leaks into a real coordinator shell (or CI) while a cached window is fresh but the live window is spent. Evidence: read-code: fetch_allowed returns false in test mode unless TEST_BUDGET_NETWORK=on; live_read then serves the last cached reading, and no caller prints a test-mode notice. Verify: Run c3 providers with CODEX_CONSULT_TEST_MODE=1 against a stale cache and check whether any output names the cache-only mode. Remedy: Print one line (providers, explain, preflight) when test mode forces cache-only quota, or refuse draws when the cache is older than FRESH_SECS in that mode.
- **F02-6** [note] `crates/c3-core/src/engine.rs:1505` - Read-only rests on Vibe 3.2.1's allow-list semantics with no launcher version check; a newer Vibe that adds default-allow tools or re-ranks layers silently widens the reviewer. Trigger: Operator upgrades Vibe past 3.2.1 and the CLI adds a tool, changes --enabled-tools to last-wins, or ranks project config above VIBE_* forced values. Evidence: read-code: Comments pin the allow-list, forced-env precedence, and export behavior to measurements on Vibe 3.2.1; plan_vibe and the adapter take no version and assert none.; read-code: Unit tests pin the forced env and argv shape against fixtures and a fake launcher, so a behavior change in a real newer CLI is not exercised. Verify: Install or fake a newer Vibe reporting a different version and check whether the turn proceeds without any version notice. Remedy: Record the minimum/maximum verified Vibe version, probe `vibe --version` at precheck, and fail closed (or warn loudly) outside the verified range.

### Prior findings

_(none)_

## Verdict: HOLD

Live-window blocking is sound, but a plan-less entry sharing a spent key escapes the block and a label-only `zai` coordinator silently disables the lab rule.

### Blockers

_(none)_

### Unproven scenarios

- Whether a user-level ~/.vibe hook, plugin, or skill can execute shell/network despite --enabled-tools read_file and the forced VIBE_ENABLE_*=false layer.
- Whether the allow-listed system variables suffice for a real Vibe launch on Windows (no live launch evidence read).
- Whether the framing/decision below-minimum warning still fires distinctly after the coordinator-lab skip shrinks a panel.

### First-run checklist (observable)

_(none)_
