# Handoff 02 - Meta Muse (muse): diff-review-meta

Date: 2026-12-22 19:20 local. Author: Meta Muse (muse) (model muse-spark-1.3-contributor, effort max), muse-cli 1.5.1-R11278.1.
Reviewer: meta :: muse-spark-1.3-contributor [muse] (provider from roster, model from roster; engine muse (C:\Users\Dmytro\AppData\Local\Programs\muse\muse.cmd); provider fingerprint 1c6f62bb040d; harness muse-cli 1.5.1-R11278.1).
Preflight: ok: signed in (usable reply 59 min ago).
Effort: max sent (requested max, mapping muse-v1, by caps-v1: engine:muse, muse-spark-1.3-contributor; not confirmed by the provider). Consultation id: e0cc9cc9-b589-414b-a8fb-d6f1ee9e3223.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `muse exec --json --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-d83c78cd52724cc89b724603c5466c40.txt --output-schema C:\Users\Dmytro\.codex\c3\schemas\consult-reply.v1.json --model muse-spark-1.3-contributor --reasoning-effort max --no-foreign-personal-context --disable-web-tools --disable-write --disable-shell --approval-mode never` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a29ef4-ff1a-7bf1-a982-5a0e14be37c2` (source: events).
Brief: `.collab/confirm-github/handoffs/01-claude-diff-review.md` (sha256 81f26f049245). Reviewed: a335687, base a3356877470902ac3b0813b6a46c93d5f9c7ffbe, tree sha256 a41e68f90dd0, 0 changed files.
Bridge outcome: usable reply. Wall time: 417.1 s. Tokens: not reported by muse.
Engine turns: 1 (each one a Muse Code subscription prompt); MSP schema_version 1.
Warnings: muse: warning: rules file at \\?\C:\Users\Dmytro\C3-hosts\confirm-github\AGENTS.md exists, but the workspace is untrusted, so it is skipped for this session; restart with --trust-workspace to load project rules; muse: warning: project MCP servers from .mcp.json, if any, are not loaded because the workspace is untrusted; restart with --trust-workspace to load them.
Timeout: 3600 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - No input was found where the code, a vector and the text disagree; gaps are test-coverage weaknesses with correct code. Findings: 0 blocker, 0 major, 2 minor, 2 note (F02-1..F02-4, tracked in `findings.json`). Structured reply: `handoffs/02-muse-diff-review-meta.reply.json`.
Raw event stream: `handoffs/02-muse-diff-review-meta.events.jsonl`.
Verbatim reply follows.

---

# github-decisions review

**Q1 — the brief's single Question ("Is it wrong anywhere, by your role's list?"):** No wrong-result defect found in scope. `c6`, `after`, `Turns`, `not_allowed`/`allowed` and the sampled vectors agree with votes-b sections 1/5/7 plus R49/R51 and the erratum. HOLD would need an input with a wrong result; none is stated, so ACCEPT. Refutation: one such input (state+facts+intake, request+class, or answer+latency sequence) where text and code/vector differ.

## Checked against the texts

1. **Code/vector/text mismatch:** none found. `c6` orders retiring before `not_allowed` before key/intake reasons (R49 1–7); `NoKey`/`Failed` correctly fall after allowed reasons, so erratum (b) holds. `after` matches the third column for all 32 pairs, including 409/404 as "anything else" (poll → `again`). `Turns` tests `>=600` only before asking, so late answers still count (erratum); border vectors at 595/599/600/601 and the 700-latency vector are correct.
2. **Vector expectation wrong by text:** none in the sampled `c6` (order, retiring-first), all 32 `after`, and timeout/late/border `turns` (asked 119/46/2/1 with correct ends).
3. **Wrong implementation that would still pass:** see findings #2–#4 (`NoKey(Retiring)→Retiring`; selected wrong-kind `after` arms; `notice==2` / `intake==` for github vectors alone).
4. **Caller of `allowed` changed by reshaping:** none. `allowed` is now `not_allowed().is_none()` and `votes_on` is `votes_off().is_none()`; both are logically identical to the old conjunctions (`Some(3)` still allowed, `None`/`<2` refused). Only in-repo caller `rows::allowed` is `Run::read` in `client.rs`, factored to `facts()` with the same value.
5. **Accepted without checking:** findings #1–#4: `turns` holds `>=10` not 23; `NoKey(Retiring)` never fed; wrong-kind matrix partial; github-only notice/normalisation gaps (covered by `rows` tests).

## Not checked

Full 240/32/23 vector counts (sampled only); `c3_votes::classify` status→class mapping (trusted); the generator script; edge code (commands, rendering, R52/R54); the patch outside `rows.rs`/`github.rs` hunks.

---

### Findings

- **F02-1** [minor] `crates/c3-votes-client/tests/github.rs:245`, `crates/c3-votes-client/vectors/README.md:123` - The turns test requires >=10 vectors while the format documents 23, so deleting any 13 turns vectors (e.g. all border/timeout cases) still passes. Trigger: github.json turns array truncated to any 10 entries; test vectors("turns", 10) still satisfied and each() checks only what remains. Evidence: read-code: the_turns_are_the_vectors calls vectors("turns", 10); read-code: github.json section documents 240 c6, 32 after, 23 turns. Verify: Remove 13 turns vectors (keep 10) and run cargo test -p c3-votes-client --test github the_turns_are_the_vectors; it passes. Remedy: Require 23 (vectors("turns", 23)) and assert the exact id set or len == 23.
- **F02-2** [minor] `crates/c3-votes-client/tests/github.rs:102`, `crates/c3-votes-client/src/github.rs:54` - NoKey(Retiring) is never exercised: vectors collapse every unreadable/no-key file into key_unusable and the test feeds only NoKey(Active) and Failed, so an implementation returning Retiring (reason 1) for a retiring file that holds no key would pass, contradicting erratum (b) reason 6. Trigger: view KeyView::NoKey(Retiring), allowed run facts, run intake equal to nothing relevant; correct refused:key_unusable, wrong refused:retiring, both untested for this view. Evidence: read-code: key_unusable maps to NoKey(Active) only, plus a second pass with Failed; NoKey(Retiring) never constructed; read-code: c6 maps both NoKey variants and Failed to KeyUnusable (correct but unproven for Retiring file); read-code: Erratum (b): a retiring file that holds no key is reason 6 and names the file. Verify: Call c6(&NoKey(Retiring), &allowed_facts, INTAKE) and assert KeyUnusable; mutate that arm to Retiring and confirm the github tests still pass. Remedy: Add a third each() pass feeding NoKey(Retiring) over the key_unusable vectors, or split the vector state.
- **F02-3** [note] `crates/c3-votes-client/tests/github.rs:210` - The wrong-kind test covers 5 combos and misses (Unlink x LinkStatus.*), (Link x LinkStatus Pending/Confirmed) and (any Ask x Case/Forget confirmed), so wrong after arms for those inputs would pass vectors plus tests. Trigger: e.g. after(Unlink, Confirmed LinkStatus Pending) wrongly returning Unlinked, or after(Link, Confirmed Case) wrongly returning Turns; no vector or assertion feeds them. Evidence: read-code: an_answer_of_another_kind checks (Link,Unlink),(Unlink,Link),(Link,Gone) and LinkStatus with Link/Unlink only; read-code: after relies on catch-alls (Link|Unlink)->NotConfirmed and LinkStatus->_->Again for all other Confirmed variants. Verify: Feed every Confirmed variant (Case, Forget, Link, Unlink, LinkStatus x3) to every Ask and assert the table; mutate one uncovered arm and confirm tests still pass. Remedy: Extend the wrong-kind test to the full Confirmed-variant x Ask matrix.
- **F02-4** [note] `crates/c3-votes-client/vectors/github.json`, `crates/c3-votes-client/src/rows.rs:220` - Github c6 vectors alone would pass notice==2 instead of >=2 and intake == instead of same_intake (vectors use only null/1/2 and exact intake strings); coverage for those lives only in rows tests/vectors. Trigger: notice_level Some(3) should allow but ==2 would refuse; key intake differing only by trailing slash/whitespace should be usable but == would refuse. Evidence: read-code: sampled c6 vectors use notice null/1/2 and exact INTAKE/ELSEWHERE strings; read-code: k7_allowed asserts Some(3) allowed; usable normalisation covered by rows vectors (R37). Verify: Mutate not_allowed to ==NOTICE_LEVEL or c6 to direct == and run only the github test (passes) versus the rows tests (fail). Remedy: Document the split coverage or add github vectors for notice 3 and slash/whitespace intakes.

### Prior findings

_(none)_

## Verdict: ACCEPT

No input was found where the code, a vector and the text disagree; gaps are test-coverage weaknesses with correct code.

### Blockers

_(none)_

### Unproven scenarios

- Exact counts 240/32/23 of github.json (vectors sampled, not fully counted).
- c3_votes::classify mapping of HTTP statuses and bodies to AnswerClass (trusted as oracle).
- Edge command behaviour (reads, waits, rendering, R52/R54) outside the decisions scope.

### First-run checklist (observable)

_(none)_
