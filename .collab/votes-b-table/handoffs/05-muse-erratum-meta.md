# Handoff 05 - Meta Muse (muse): erratum-meta

Date: 2026-12-21 05:38 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (usable reply 59 min ago).
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 1eb8a640-36dc-4911-ad44-54e235d57544.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-7c311a8a1ac34192abed0738111cfa5f.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a296df-973a-71b3-9fa6-c8a2a3e1a136` (source: events).
Brief: `.collab/votes-b-table/handoffs/04-claude-erratum.md` (sha256 2678e066d108). Reviewed: 1e58174, base 1e5817413559b534a3472615edfab8e37213e30c, tree sha256 03d062064ab9, 0 changed files.
Bridge outcome: usable reply. Wall time: 372 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b-read\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 1800 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: REJECT - The erratum leaves one changed hint false by omitting the no-typed qualifier that F53-7 required. Findings: 1 blocker, 0 major, 0 minor, 0 note (F05-1, tracked in `findings.json`). Structured reply: `handoffs/05-muse-erratum-meta.reply.json`.
Raw event stream: `handoffs/05-muse-erratum-meta.events.jsonl`.
Verbatim reply follows.

---

# Erratum review

**1. List, order, or way out causing harm or a dead end: none found.**

F53-1 is closed because unread P with no typed reference is now refused by row 5, and pending plus stored references are each tried with the way out needing unknown for every one. Telemetry forget with pending R counts P and tries pending before stored, while any typed reference blocks the way out. F53-2 is closed because the record, typed, stored order tries live pending proof before dead stored proof, and dead pending before live stored still confirms on the second DELETE, with property I holding at each write. The way out without a recordlets the first --local delete on all-unknown, but locks plus the view recheck and record gating block complaint and producer races, and H still terminates through the untyped pair. I found no new dead end.

**2. Finding not closed: F53-7, in part.**

The record part is closed since the way out no longer needs a record, so the first --local with all unknown deletes. The no-typed part is not closed: section 5 still requires no typed reference, yet the rewritten --local hint omits that qualifier (see finding #1). The other thirteen findings read as closed.

**3. Changed line that can be false: the --local hint.**

Case: R absent, S=X, P absent, and `forget-me --local` with typed dead b. The single DELETE is unknown, the typed reference blocks the way out, and the run exits 3 retaining pending(b) with nothing removed. The hint shown after that unconfirmed del-2 still says --local removes when the intake answers to each that it has no such complaint, and without a reference removes alone. Both clauses are false here on either reading of has a reference. Fix: add when no reference was typed.

*Not read or run: the draft-4 diff and the model because the shell is disabled, prior readings 02/03, and any implementation.*

---

### Findings

- **F05-1** [blocker] `.collab/votes-b/deletion.md:178`, `.collab/votes-b/deletion.md:87` - The rewritten --local hint omits the no-typed-reference condition, so it promises local removal on all-unknown answers in a typed run where the way out is blocked and nothing is removed. Trigger: R absent, S=X, P absent, command `forget-me --local` with a typed but dead reference b: the one DELETE returns unknown, the typed reference blocks the way out, the record stays pending(b), and the hint is shown after the unconfirmed del-2. Evidence: read-code: The way out requires --local, no typed reference, and unknown for every reference.; read-code: The --local hint promises removal when the intake answers to each that it has no such complaint, with no typed-reference qualifier, and is shown after an unconfirmed del-2.; read-code: F53-7 remedy explicitly asked for a no-reference-typed qualifier on this hint. Verify: Render `forget-me --local` with one typed dead reference and check the printed --local hint against the retained record and unremoved files. Remedy: Add 'when no reference was typed' to the --local hint, and suppress or qualify the question's --local or-clause when a reference was typed.

### Prior findings

_(none)_

## Verdict: REJECT

The erratum leaves one changed hint false by omitting the no-typed qualifier that F53-7 required.

### Blockers

- **F05-1** `.collab/votes-b/deletion.md:178`, `.collab/votes-b/deletion.md:87` - The rewritten --local hint omits the no-typed-reference condition, so it promises local removal on all-unknown answers in a typed run where the way out is blocked and nothing is removed. Verify: Render `forget-me --local` with one typed dead reference and check the printed --local hint against the retained record and unremoved files. Remedy: Add 'when no reference was typed' to the --local hint, and suppress or qualify the question's --local or-clause when a reference was typed.

### Unproven scenarios

- Whether the deployed intake can return 400 naming public_ref for a held valid reference; treated as unknown it would open the way out while proof remains, but the model never produces that answer and intake forms were not checked.

### First-run checklist (observable)

_(none)_
