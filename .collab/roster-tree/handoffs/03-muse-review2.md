# Handoff 03 - Meta Muse (muse): review2

Date: 2026-12-27 20:37 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.5.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from -Provider, model from -Model; engine muse (/home/radxa/.local/bin/muse); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.5).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Roster: /home/radxa/.codex/codex-consult-roster.json - entry 10 of 41 for -Provider meta (nothing applied).
Effort: max sent (requested max, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: f063868a-cb66-4314-9fdd-38ff0b901a76.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file /tmp/codex-consult-prompt-6cfa7c5f05724a338b49b81938b715c6.txt --output-schema /home/radxa/.codex/c3/schemas/consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread; no thread of lineage meta :: muse-spark-1.3-contributor in this task's ledger; other lineage(s): gemini :: gemini-4-neon-high [agy]). Result thread: `01a2b8fe-601f-7510-8f74-e5036bca1b47` (source: events).
Brief: `.collab/roster-tree/handoffs/01-claude-diff-review.md` (sha256 4e0ef25db0ae). Reviewed: 8ed67f7, base 8ed67f797e8479f6e4cb87fdf81899d7d726a00e, tree sha256 f6593e064f0d, 0 changed files.
Bridge outcome: usable reply. Wall time: 257.6 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at /home/radxa/C3-hosts/review-roster/AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every R1–R7/A1–A5 promise holds on the paths I traced; the findings are edge-case hardening, none falsifies a promise or breaks ordinary use. Findings: 0 blocker, 0 major, 5 minor, 4 note (F03-1..F03-9, tracked in `findings.json`). Structured reply: `handoffs/03-muse-review2.reply.json`.
Raw event stream: `handoffs/03-muse-review2.events.jsonl`.
Verbatim reply follows.

---

# Roster tree + switch — diff review

## 1. “Off” for every launcher
No bypass found that would *start* switched-off work. Single consult and panel members both pass the new gate in `build_context`, which re-reads the roster per call: planned members come from `active_entries`, each member child re-resolves by position from the fresh roster, and a member switched off mid-panel is refused at start. Stand-ins are released only for inactive primaries (`primary_outage`); reserve, `on_request` and coordinator-lab holds still block release, and the panel tests pin both halves. Light seats, the router draw and `recommend` all iterate `active_entries`. Detached consult resume goes through `build_context`; work resume/`kick` re-runs `select_worker`, which refuses inactive labels. Maintain smoke filters the override and codex-config targets via `off()`, seats from `active_entries`, and re-checks at run time (`bound_roster`, `off_now`); an unloadable roster yields no target. Manual `--provider` hits the entry branch or the endpoint match in `off_in_roster`. MCP consult/panel share the CLI path, and `off`/`on` are refused in a child. Edges: duplicate provider labels can false-refuse (finding #4), `off_in_roster` ignores plan/label narrowing (#6), and unreadable/default endpoints never match (#7).

## 2. Writing the roster
Two writers are serialized (lock + compare-and-exchange, tested end-to-end and in unit tests). Edits touch only the two keys byte-wise via `set_json_member`; unknown keys, order and formatting otherwise survive. Failed writes return before publish and publish atomically, so the old file stays. Comments cannot exist in JSON — such a file is refused unwritten, correctly. One residue: `off` then `on` leaves an empty `"inactive_meta": {}` instead of the original bytes (#3).

## 3. The view tells the truth
Native/route/fallback roles handle the codex-builtin and claude-endpoint rules; the off stand-in text no longer promises “runs when #N is out” while #N is off (A3). Sign-in shows all five states; unreadable sources are called unknown. An unloadable roster errors (correct — there is no tree to show); an empty roster prints a 0/0 header; old plain-string `inactive` renders without since/why. Gap: `doctor` uses the unresolved model, so empty-model bare routes escape the warning (#5).

## 4. Untrusted text
`shown()` escapes controls/bidi nearly everywhere, and no-access quotes are truncated to 100 chars with their date (A2). Gaps: collected model ids (#1), `marks()` plan/panel strings and the doctor label (#2) print raw; the top-view `off:`/models lines are length-unbounded (#8). Instruction-shaped vendor words are quoted but not marked untrusted (see unproven).

## 5. Session start
One line, names capped at 160 chars inside the hook’s 400-char `Printed` cap; it only reads the roster file (no launcher, no network) and returns `None` on any failure. Holds.

## 6. Old rosters, old commands
`inactive` stays an array of strings; `inactive_meta` is ignored by older builds (documented both-hidden for ambiguous names); old-style `on` works. Backup/lock files are inert to old code. Seating changes are exactly the intended R4/A1 fixes.

*Limits: per the brief I ran nothing; I read the full patch plus targeted ranges (orchestrate, providers, smoke, work, roster_tree, hook, mcp, plan). I did not read the full panel scheduler or serve loop.*

---

### Findings

- **F03-1** [minor] `crates/c3/src/roster_tree.rs:571` - Collected model ids are printed raw into the `c3 roster` text view, so a control character, newline or bidi override in a plan's model list breaks the line structure and can inject spoofed lines into the terminal and the coordinator's context (including via MCP c3_roster). Trigger: A plan list recorded by `c3 maintain` contains an id with '\n' or U+202E; run `c3 roster` (text form). Evidence: read-code: report_lines formats `shown(name)` but `ids[..].join(", ")` without shown(), unlike every neighbouring field. Verify: Add a unit test calling report_lines with an id containing '\n' and assert the output stays one line. Remedy: Wrap each id in shown(), e.g. map ids through shown() before joining.
- **F03-2** [minor] `crates/c3/src/roster_tree.rs:277`, `crates/c3/src/roster_tree.rs:289`, `crates/c3/src/cli/doctor.rs:372` - Roster-controlled plan names, panel strings (`marks()`) and the doctor bare-label warning are printed without the shown() escaping the rest of the view applies, so control characters from the roster reach the terminal raw. Trigger: A roster entry with plan or panel containing '\n'/controls; run `c3 roster <lab>`; or a bare-label provider with controls; run `c3 doctor`. Evidence: read-code: marks() interpolates e.plan and e.panel directly; no shown() call.; read-code: The warn line interpolates {label} directly. Verify: Run `c3 roster <lab>` and `c3 doctor` on a scratch roster whose plan is 'a\nb' and check for a line break. Remedy: Pass e.plan, e.panel and the doctor label through shown().
- **F03-3** [minor] `crates/c3/src/roster_tree.rs:1003` - `off` then `on` does not restore the original file bytes: after the last item is switched back on, an empty `"inactive_meta": {}` member remains where the basis had none. Trigger: Roster without ext.c3: `c3 roster off --plan p --why w` then `c3 roster on --plan p`; diff the file against the original. Evidence: read-code: `if stays || had_meta.is_some()` writes inactive_meta whenever the read basis had the key, even when the resulting map is empty.; read-code: The test itself expects the residue: back == ROSTER with `"inactive_meta": {}` added. Verify: Run the off/on sequence on a scratch roster and diff before/after. Remedy: When the resulting meta map is empty, omit the member if the basis lacked it (extend set_json_member with member removal, or document the residue as intended).
- **F03-4** [minor] `crates/c3/src/consult/orchestrate/mod.rs:1857`, `crates/c3/src/consult/orchestrate/mod.rs:2105` - With two roster entries sharing one provider label, a direct `--provider`/`--thread` request is refused as inactive when the first match is off even if a later same-label entry is active, because only the first match's flag is checked while off_in_roster (any-active-answers) is consulted solely when no entry matched. Trigger: Entries #1 (provider dup, plan p, p off) and #2 (provider dup, active); run `c3 consult --provider dup ...`. Evidence: read-code: Provider branch refuses when the single find_roster_entry result is inactive.; read-code: Final gate matches Some(e) inactive without considering sibling same-label entries; None arm alone calls off_in_roster. Verify: Dry-run a consult with such a scratch roster and observe the inactive refusal despite the active entry. Remedy: Before refusing, check whether any same-provider (and engine) entry is active and use it, mirroring off_in_roster's any-active rule.
- **F03-5** [minor] `crates/c3/src/roster_tree.rs:1068` - `bare_labels_of` classifies labs from the unresolved `e.model` while the tree view uses the resolved identity model, so a codex/claude entry with an empty model, no declared lab, and a config-resolved foreign model escapes the R6 doctor warning. Trigger: Entry {provider deepseek, engine codex, model ''} with config model resolving to a DeepSeek id; run `c3 doctor`. Evidence: read-code: bare_labels_of calls lab_of(e, &e.model); show() calls lab_of via ctx.identity_of(e).model.; read-code: member_lab with empty model and no declared lab/endpoint-lab falls to Singleton, which bare_labels_of filters out. Verify: Run `c3 doctor` on a scratch roster with that entry and confirm no warning. Remedy: Resolve the model for bare-label classification the same way show() does, or document the empty-model blind spot.
- **F03-6** [note] `crates/c3/src/providers.rs:3883` - off_in_roster uses the coarse is_item_inactive(provider) and ignores the plan/label narrowing that off_as provides, so a name switched off only as a plan still refuses a same-named config-only provider on another engine whose label is on. Trigger: Name n off as plan only (record narrows it) while an active entry carries n as label on engine claude; consult `--provider n --engine codex` with codex-config provider n. Evidence: read-code: `listed` is set from is_item_inactive(provider) with no off_as consultation. Verify: Exercise off_in_roster with that roster/config combination and observe Some(..) instead of None. Remedy: Narrow `listed` with roster.off_as(provider): only the label kind refuses a provider lookup.
- **F03-7** [note] `crates/c3/src/providers.rs:3902` - The endpoint match silently allows config-only providers whose host cannot be read (no base_url, built-in openai, env overrides), so a provider reaching an off plan's default endpoint is used despite the refuse-on-uncertainty rationale applied to readable hosts. Trigger: Off entry on built-in provider openai; consult `--provider myopenai` where myopenai has no base_url and defaults to api.openai.com. Evidence: read-code: Empty host returns None (allowed) before any comparison. Verify: Dry-run the consult above on a scratch home and confirm it is not refused. Remedy: Document that unreadable endpoints are out of the guarantee, or refuse config-only providers with no readable host when any off entry also has none.
- **F03-8** [note] `crates/c3/src/roster_tree.rs:362` - The top-view `off:` line (and the models/unknown report lines) have no length cap, unlike the hook line and the 100-char no-access quotes, so a roster with many off items emits one arbitrarily long line into the terminal and coordinator context. Trigger: Roster with dozens of items on the inactive list; run `c3 roster`. Evidence: read-code: off_line joins all names with no truncation; hook_text caps at HOOK_NAMES_CHARS. Verify: Render off_line with 60 off items and measure the line length. Remedy: Cap names like hook_text ('N more') and truncate long model ids per id.
- **F03-9** [note] `crates/c3/src/mcp/mod.rs:500` - MCP c3_roster with action `on` plus a `why` argument silently drops `why` instead of refusing it, while action `view` refuses misplaced keys; a coordinator gets no signal the reason was ignored. Trigger: tools/call c3_roster {action on, item p, why w}. Evidence: read-code: Only the off branch pushes --why; the on branch ignores args.why with no error, unlike the view branch which errors on misplaced keys. Verify: Call build_argv for that input and confirm Ok without why in argv. Remedy: Return an error like the view branch ('why goes with action off').

### Prior findings

_(none)_

## Verdict: ACCEPT

Every R1–R7/A1–A5 promise holds on the paths I traced; the findings are edge-case hardening, none falsifies a promise or breaks ordinary use.

### Blockers

_(none)_

### Unproven scenarios

- Vendor failure text shaped as an instruction: A2 mandates repeating the recorded words, and the output quotes them with a date but carries no untrusted-source framing; whether a coordinator model could mistake them for instructions was not tested.
- Batch acceptance on pre-2025-03-26 clients: handle_line answers batches regardless of negotiated revision; harmless superset but unverified against a strict 2024-11-05 client.

### First-run checklist (observable)

_(none)_
