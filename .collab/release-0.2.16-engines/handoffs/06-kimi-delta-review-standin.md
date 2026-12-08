# Handoff 06 - Kimi (kimi): delta-review-standin

Date: 2026-12-08 20:16 local. Author: Kimi (kimi) (model kimi-code/kimi-for-coding, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/kimi-for-coding [kimi] (provider from -Provider, model from -Model; engine kimi (C:\Users\Dmytro\.kimi-code\bin\kimi.exe); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (~/.kimi-code/credentials) - Kimi Code plan (managed oauth).
Roster: C:\Users\Dmytro\.codex\codex-consult-roster.json - entry 9 of 30 for -Provider kimi (engine applied).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: 2202fa94-9f53-4e03-a202-6b4a72170f30.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-39ac4c9d48a644098e37a984655f983d.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/kimi-for-coding` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-12b2a2a3345f4397842be81c7794c11b` of HEAD 69759aa844de323dcd06d0f537e5701e334c23a4 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage kimi :: kimi-code/kimi-for-coding in this task's ledger; other lineage(s): meta :: muse-spark-1.3-contributor [muse]). Result thread: `session_a5178d53-0119-4d03-baa9-3dbfe6a664c0` (source: events).
Brief: `.collab/release-0.2.16-engines/handoffs/05-claude-delta-review-standin.md` (sha256 661f4e0853f9). Reviewed: 69759aa, base 69759aa844de323dcd06d0f537e5701e334c23a4, tree sha256 dbd45880b19f, 0 changed files.
Bridge outcome: usable reply. Wall time: 435.5 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - F02-1..F02-4 are closed for their reported triggers with tests that pin the new behavior, F02-5 is narrowed to a doctor-only notice (still minor), and the three new findings are minor/note-level, none a blocker. Findings: 0 blocker, 0 major, 2 minor, 1 note (F06-1..F06-3, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-kimi-delta-review-standin.reply.json`.
Raw event stream: `handoffs/06-kimi-delta-review-standin.events.jsonl`.
Verbatim reply follows.

---

# Delta review of 661944b..69759aa — answers by number

**Q1. Are F02-1..F02-5 closed?**
- **F02-1: closed for the trigger.** `budget_key` falls through to `credential_key` (`crates/c3/src/budget/mod.rs:447-502`), `plan_windows_and_failure` derives the same `source@keyvar` slug for an empty plan (:376-389), and the group is homogeneous, so the derived key always equals the group's. The RC3 test (`budget/tests.rs:732`) proves the cached 100% z.ai window blocks the plan-less api.z.ai entry, the native zcode sibling, the providers verdict and the draw multiplier, while another key and an unread entry stay untouched. One counter-example where the invariant still fails: the native **kimi** engine (finding #2).
- **F02-2: closed for the trigger.** `coordinator_lab_in` (`crates/c3/src/panel/plan.rs:226-248`) resolves model → provider → first token → `roster_label_lab` → host; `zai` → `zhipu` is tested, case-insensitively, with model-first and inferred-source precedence intact. One corner still reverts to the wrong (host) lab: an **inactive** entry carrying the label (finding #1).
- **F02-3: closed.** `VIBE_CHILD_ENV_NAMES = [MISTRAL_API_KEY, VIBE_HOME]` (`crates/c3/src/engines/vibe.rs:69`), the `VIBE_` prefix pass is gone (:76-81), the forced seven are unchanged and applied via `extra_env` after the scrub (:310-334). Tests assert `VIBE_SOMETHING`/`VIBE_TOKEN_STORE`/`VIBE_ENABLE_MCP`/`VIBE_ACTIVE_MODEL` are dropped. Inheriting `VIBE_HOME` is the documented sign-in trade-off; the OIDC/`VIBE_TOKEN_STORE` loss is recorded.
- **F02-4: closed.** The split sits at the last **completed read** (`vibe.rs:723-728`); the fixture proves a trailing todo, a failed shell and a cancelled read no longer void the answer, and a cut stream still splits at the in-flight call so salvage drops drafts. Residual in Q4.
- **F02-5: not fully closed.** The warn line and `--json test_mode` exist only in `c3 doctor` (`crates/c3/src/cli/doctor.rs:302,313-317`); `c3 providers` and consult output still print nothing (no test-mode reference in `providers.rs`), so by the finding's own verify (`c3 providers` under `CODEX_CONSULT_TEST_MODE=1`) the leaked-variable scenario stays silent on the surfaces a coordinator reads. Still-open, narrowed.

**Q2. F02-1 regressions.** Two plans on one variable: safe — each group reads with its own `endpoint_env_key` taken from its own members (:1905-1916), so no entry is judged by another credential's window; a plan-less entry's group derives the same variable the read sends. A custom endpoint on a vendor host is keyed by its own `env_key`; a foreign token there yields an `auth` note, never a block. An unset key variable makes the fetch return `None` → no windows → available (`live_read` :1884-1888), same fail-open as keyed entries. A failed source cannot newly block: kept readings judge only while fresh and non-stale (:239-241). The one real counter-example is kimi: the plan-less native entry is grouped `kimi@KIMI_API_KEY` and judged by that variable's window (:480-484, :953-972), while the engine's credential is the managed OAuth sign-in (`crates/c3/src/engines/kimi.rs:23-26,424-428`) — a different account blocks it, or (variable unset) it is never judged at all (finding #2).

**Q3. F02-2 regressions.** A label shared by two labs returns `""` → host (tested, `mix`) — rule off, not a wrong lab. A label equal to a lab name is caught by `lab_named_by` before the roster (:232-234); a host-name label falls through harmlessly. But an **inactive** entry carrying the label does name a wrong lab: `roster_label_lab` (:254-277) iterates all entries with no `e.inactive` filter, while every selection surface uses `active_entries()`; one inactive entry with a different or unknown lab vetoes the lookup and the rule silently reverts to the host lab (finding #1).

**Q4. F02-4 split risks.** Keeping dropped text: yes, narrowly — committed narration between the last completed read and a trailing non-read effect is now in the reply (read → "Let me double-check. " → todo → `{json}` yields reply `"Let me double-check. {json}"`, `structured` false at :1040-1044, costing a format-repair turn). That is the unavoidable mirror of the fix and the recorded no-read limit covers only the no-read case (finding #3, note). Losing the answer: only when a completed read is the last event after the final message — intended, tested, and correct for a truncated turn; the cut-stream in-flight clause is covered.

F02-6 as wontfix with the recorded post-update smoke (one denied write) is acceptable. Child-guard files not reviewed (assigned elsewhere); the known-and-recorded items were not re-reported.

## Requested checks
- RC1 (finding #1): in repo root, add a unit case to `cargo test -p c3 panel`: entries = active `zai/glm-5.3` plus `zai` inactive with `lab:"moonshot"`; assert `coordinator_lab_in(provider "zai")` — today it returns the host lab, "zhipu" after the fix. workspace-write (build); 15 min.
- RC2 (finding #2): scratch `CODEX_HOME`, `KIMI_API_KEY=scratch`, seed a cached `kimi@KIMI_API_KEY` 100% window, run `c3 providers` on a roster with a plan-less native kimi entry — observe whether it is `unavailable` although the engine's OAuth account is untouched. workspace-write; 20 min.
- RC3 (F02-5): `CODEX_CONSULT_TEST_MODE=1 c3 providers` against a stale cache — confirm no output line names the cache-only mode. workspace-write (scratch home); 10 min.

---

### Findings

- **F06-1** [minor] `crates/c3/src/panel/plan.rs:260`, `crates/c3/src/panel/plan.rs:271`, `crates/c3/src/panel/run.rs:421` - roster_label_lab counts INACTIVE roster entries when deriving the coordinator's lab from a bare provider label, while every selection surface ignores them (Roster::active_entries); one inactive entry under the label with a different or unknown lab vetoes the lookup, so the coordinator-lab rule silently reverts to the host's lab - the wrong lab F02-2 was about. Trigger: CODEX_CONSULT_COORDINATOR names provider `zai`; the roster has an active zai/glm-5.3 entry and an entry the operator marked inactive (`ext.c3.inactive`) under the same label whose lab differs (declared other lab, other vendor model, or unknown model -> Singleton lineage). Evidence: read-code: roster_label_lab filters only by provider label; any member with empty lab, Singleton source, or a disagreeing lab returns "" with no e.inactive check.; read-code: active_entries() is documented as the choke point for every selecting surface; inactive entries stay in `entries`, which all four coordinator_lab_in call sites pass (panel/run.rs:421, cli/router.rs:304, providers.rs:372, consult/orchestrate/mod.rs:1828).; read-code: the new test covers two-lab and unknown-lab vetoes but never an inactive entry. Verify: Add the RC1 unit case (active zai entry + inactive zai entry with lab "moonshot") and observe coordinator_lab_in return the host lab instead of "zhipu". Remedy: Skip entries with `e.inactive` in roster_label_lab (or pass active entries at the call sites), matching the selection surfaces.
- **F06-2** [minor] `crates/c3/src/budget/mod.rs:481`, `crates/c3/src/budget/mod.rs:959`, `crates/c3/src/engines/kimi.rs:23` - A plan-less native kimi engine entry is now grouped `kimi@KIMI_API_KEY` and judged by the window read with the KIMI_API_KEY environment variable, but the kimi engine's credential is the managed OAuth sign-in; when the two name different accounts the reviewer is blocked by a window that is not its credential's, and with the variable unset it is never judged at all (fail-open, so F02-1 stays open for kimi). Trigger: KIMI_API_KEY is exported (old or second account) while the kimi CLI is OAuth-signed into another account whose 5h window is spent - or the reverse: OAuth account spent, KIMI_API_KEY unset, the kimi reviewer stays available. Evidence: read-code: credential_key and kimi_windows both resolve the token to the endpoint env_key else KIMI_API_KEY; the fetch sends env_token(KIMI_API_KEY) to api.kimi.ai/usages.; read-code: the engine documents the billing route as a managed oauth sign-in with no per-token API-key route; precheck has no key handling.; inferred: fetch returning None (variable unset) yields no windows, so the OAuth-only machine keeps the pre-fix fail-open behavior. Verify: RC2: seed a cached kimi@KIMI_API_KEY 100% window with KIMI_API_KEY set and a plan-less native kimi roster entry; check whether c3 providers reports it unavailable. Remedy: Either read the kimi window with the credential the CLI actually uses (e.g. the CLI's own usage probe), or exempt the native kimi engine from credential_key (keep "") until such a read exists, so an unrelated key never judges it.
- **F06-3** [note] `crates/c3/src/engines/vibe.rs:723` - With the split at the last completed read, committed narration emitted AFTER that read and BEFORE a trailing non-read effect (todo, discovery) is now kept in the reply; the old split at the last effect dropped it. A structured consultation then gets narration-prefixed JSON (structured=false) and pays a format-repair turn. Trigger: Stream: completed read -> assistant "Let me double-check. " -> completed todo effect -> assistant final JSON; reply becomes "Let me double-check. {json}". Evidence: read-code: final_text concatenates every kept message after the last completed read; structured is set only when the trimmed reply starts with '{'.; read-code: the fixture's narration precedes the read, so this ordering is not exercised. Verify: Feed read_vibe_events a stream of completed read -> narration message -> completed todo -> JSON message and inspect final_text. Remedy: Accept as the cost of the F02-4 fix, or strip a leading non-JSON prefix when the tail parses as the reply object; at minimum record the limit next to the existing no-completed-read note.

### Prior findings

- F02-1 - fixed - budget_key/credential_key group plan-less entries by source@keyvar and plan_windows_and_failure derives the same slug; the RC3 test proves the block end-to-end. Narrow remainder for the native kimi engine filed as new finding #2 (its credential is OAuth, not KIMI_API_KEY).
- F02-2 - fixed - coordinator_lab_in resolves a bare label through the roster (zai -> zhipu, tested, case-insensitive). Corner case with inactive entries under the label filed as new finding #1.
- F02-3 - fixed - Only MISTRAL_API_KEY and VIBE_HOME are inherited (vibe.rs:69); the VIBE_ prefix pass is gone and tests assert other VIBE_* names are dropped; forced env unchanged and applied after the scrub.
- F02-4 - fixed - Split at the last completed read (vibe.rs:723); fixture and tests cover trailing todo/failed/cancelled effects and the cut-stream in-flight case. Residual narration-keeping noted as finding #3.
- F02-5 - still-open - Narrowed: c3 doctor now prints the [warn] line and --json test_mode (doctor.rs:302,313-317), but c3 providers and consult output still say nothing, so the finding's own verify (providers under a leaked CODEX_CONSULT_TEST_MODE) still shows a silent cache-only mode.

## Verdict: ACCEPT

F02-1..F02-4 are closed for their reported triggers with tests that pin the new behavior, F02-5 is narrowed to a doctor-only notice (still minor), and the three new findings are minor/note-level, none a blocker.

### Blockers

_(none)_

### Unproven scenarios

- The 1897-passed gate is taken from handoff 03; I ran no build or tests (read-only consultation).
- Whether the kimi CLI itself honors KIMI_API_KEY over its OAuth sign-in when both exist - this decides whether finding #2's wrong-block scenario can fire.
- Whether a real Vibe 3.2.1 stream ever emits committed narration between the last completed read and a trailing bookkeeping effect (finding #3's frequency).
- The roster-walk eligibility path beyond budget_verdict and the QUOTA cell (I read those two consumers of entry_windows/plan_windows_and_failure, not every walk branch).
- Child-guard files (cli/*, setup/, hook/, state_dir.rs, engines/mod.rs, engines/kimi.rs guard parts) were not reviewed - assigned to another reviewer.

### First-run checklist (observable)

_(none)_
