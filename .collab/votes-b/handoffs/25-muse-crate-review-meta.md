# Handoff 25 - Meta Muse (muse): crate-review-meta

Date: 2026-12-19 16:57 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort high), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (~/.config/muse/auth.json: providers.meta, mechanism oauth).
Effort: high sent (requested high, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: 8add08da-b45a-4a3b-bb1e-a4f24d6814b1.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-b1f4df5c0ee34083bc67db41be93bf44.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort high --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a28f00-6f7f-7c50-9091-45d2d88ebffe` (source: events).
Brief: `.collab/votes-b/handoffs/23-claude-crate-decision.md` (sha256 bd69a402c99e). Reviewed: 4385353 + uncommitted, base 43853532759c6922bd801bdce5cb4e8cdfcafe55, tree sha256 c1832a81fb54, 1 changed files.
Bridge outcome: usable reply. Wall time: 328.4 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\votes-b\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No class-C, class-D or class-M disagreement found between the crate and sections 6-7 (as narrowed by R1-R9); the one defect found is a doc wording nit. Findings: 0 blocker, 0 major, 0 minor, 1 note (F25-1, tracked in `findings.json`). Structured reply: `handoffs/25-muse-crate-review-meta.reply.json`.
Raw event stream: `handoffs/25-muse-crate-review-meta.events.jsonl`.
Verbatim reply follows.

---

# Crate decision pass: ACCEPT

I read the brief, sections 6-7 of the frozen text, rulings R1-R9, and the crate sources (`hub.rs`, `merge.rs`, `request.rs`, `payload.rs`, `answer.rs`, `code.rs`, `json.rs`, `hex.rs`, `limits.rs`), plus the E3/R3 tests and the sentence table. I found no input on which the crate and the text disagree.

## 1. Does the crate keep sections 6-7 (and the wire words of 1 and 8)?

Yes, on every check I traced. `check_request` enforces the text's order 413/400/401/400 (`request.rs:179-213`), with the payload's 400 after the signature so E3 cleanup applies. `hub_step` removes a run-out attempt before the payload check, E4, rows and caps, and every row returns `..base`, so the removal survives 400/404/403/409 (`hub.rs:235-276`). The merge is the text's two steps verbatim, limits passed as a parameter (`merge.rs:122-162`). All five voter-state columns of H1-H5, the month rule, the case cap, and H6 match the table (`hub.rs:283-543`). Integers follow R4 (`answer.rs:246-259`), `Retry-After` follows HTTP's rule (`answer.rs:379-404`), codes follow R8 (`code.rs:54-70`), and the JSON reader rejects lone surrogates, BOMs and non-RFC whitespace per R1/E11 (`json.rs`). `confirmed` requires `expires_in` 1-600, so the R3 boundary `0` is correctly not confirmed (`answer.rs:311`).

## 2. The three rulings: I would not class any as D

- **R2** follows E3 plus exclusion 8's reading of E4's "changes nothing"; the crate implements exactly that.
- **R3** is forced: "past `until`" plus one meaning of "in time" leaves `now <= until` as the only consistent reading, and the crate pins it in code and tests (`hub_rows.rs:469,538-541`).
- **R4** is forced: the payload spelling is the only fixed integer spelling in the text, and `Retry-After` is separately fixed as HTTP's.

## 3. Known limits

The missing refinement check (crate rows vs model rows) is the one gap that could hide a C, and I could not close it read-only; the 31-sequence `hub.json` corpus plus `hub_rows.rs` cover each row's branches but not the refinement property. Nothing I read suggests a hidden disagreement.

## 4. What I did not read

`lib.rs`, the vector corpus and its runner, `mutations.rs`/`limits.rs`/`votes_model.rs` test bodies, and most of `SENTENCES.md` past line 60. No shell, so no test run was observed.

## Requested checks

- **RC1**: `cargo test -p c3-votes -j 1` in repo root (read-only; budget ~5 min). Settles finding #1 negatively and confirms the 32+22+5+3+7 unit/integration passes with zero ignored except `votes_model`.
- **RC2**: `CARGO_PROFILE_TEST_OPT_LEVEL=2 cargo test -p c3-votes --test votes_model -j 1 -- --ignored` in repo root (read-only; budget ~3 min). Settles the explorer counts (447423 … 853360) this review could not observe.
- **RC3**: `cargo clippy -p c3-votes --all-targets -j 1 -- -D warnings` and `cargo fmt --all -- --check` in repo root (read-only; budget ~3 min). Confirms the cleanliness claim.

---

### Findings

- **F25-1** [note] `crates/c3-votes/SENTENCES.md:60` - The E3 table row's parentheticals say link_status is `gone` and H6 says `no such code` 'at until', but R3, the code and the tests all say at now == until the attempt is still in time (pending / confirmed). Trigger: Reading the sentence table's E3 row after R3 and the boundary tests. Evidence: read-code: Row says h4 '(at until: gone)' and h6 '(at until: no such code)', then '- R3: in time at until'.; read-code: Tests assert Pending at until==NOW and Confirmed at NOW+1==until, NoSuchCode only past it; hub.rs in_time is now <= until. Verify: Reword the two parentheticals to 'past until' and re-run hub_rows tests. Remedy: Change '(at `until`: `gone`)' to '(past `until`: `gone`)' and '(at `until`: no such code)' to '(past `until`: no such code)'.

### Prior findings

_(none)_

## Verdict: ACCEPT

No class-C, class-D or class-M disagreement found between the crate and sections 6-7 (as narrowed by R1-R9); the one defect found is a doc wording nit.

### Blockers

_(none)_

### Unproven scenarios

- The refinement property (every crate hub-row step is one of the model's branches) was assessed feasible but not done; read-only review compared branches by eye only.

### First-run checklist (observable)

- [ ] cargo test -p c3-votes passes with the brief's counts and nothing ignored except the 11 votes_model searches.
- [ ] The --ignored explorer run passes with the brief's per-search state counts.
- [ ] The vectors generator run changes no byte and clippy/fmt are clean.
