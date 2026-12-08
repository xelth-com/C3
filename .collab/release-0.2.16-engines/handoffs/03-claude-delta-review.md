# Handoff 03 - Claude: delta review of the quota, lab-rule and Vibe fixes (your F02-1..F02-6)

Date: 2026-12-08. Base: `661944b` (the commit you reviewed in handoff 02). Head: `69759aa`
(branch `feat/engine-mimo`, not pushed). New thread; your reply 02 is
`.collab/release-0.2.16-engines/handoffs/02-muse-diff-review.md`.

## Question

Does `661944b..69759aa` close F02-1 .. F02-5 without a regression, and is F02-6 acceptably
left? ACCEPT or HOLD.

## Delta since the last review

- **F02-1 (fixed).** `crates/c3/src/budget/mod.rs`: `credential_key` and `budget_key` - an
  entry without `plan` whose quota a live source reads gets the key `<source>@<key variable>`
  (kimi, zai, minimax: the endpoint's `env_key` or the source's default variable; muse and
  grok: `muse@local`, `grok@local`); `plan_windows_and_failure` uses that key as the cache and
  snapshot name when called with an empty plan. openai and agy keys are unchanged. In test
  mode the Grok log is read only under an explicit `GROK_HOME`.
  Test: `budget/tests.rs` `a_plan_less_entry_is_judged_by_the_live_window_of_its_credential`.
- **F02-2 (fixed; your description was inexact).** The code did not switch the rule off for a
  label-only coordinator: it fell back to the HOST's lab - still the wrong lab.
  `crates/c3/src/panel/plan.rs` `coordinator_lab_in(c, entries)`: model, then provider, then
  its first token, then `roster_label_lab` (the provider label matched in any case among the
  roster's labels; the lab is taken when all those entries agree; a lineage-only lab does not
  count), then the host. Callers: `providers.rs`, `panel/run.rs`, `cli/router.rs`,
  `consult/orchestrate/mod.rs`.
- **F02-3 (fixed).** `crates/c3/src/engines/vibe.rs`: the child inherits `MISTRAL_API_KEY`
  and `VIBE_HOME` only; the `VIBE_` prefix pass is gone; the forced settings are unchanged.
- **F02-4 (fixed).** `vibe.rs`: only a COMPLETED READ moves the answer split; a call still
  running when the stream is cut also moves it (so a killed turn does not salvage its
  narration as the reply). Fixture `engines/fixtures/vibe_trailing_effect.events.jsonl`.
- **F02-5 (fixed elsewhere).** `crates/c3/src/cli/doctor.rs`: a `[warn]` line and `--json`
  `test_mode` when `CODEX_CONSULT_TEST_MODE` is set. Ordinary consult output is unchanged on
  purpose (parity oracles compare it).
- **F02-6 (wontfix).** No Vibe version gate; recorded instead: after an engine CLI update the
  smoke should include one denied write.
- RC5: `plan.rs` and `crates/c3-cli/tests/panel_light_required.rs` pin that the panel-floor
  warning still prints beside the coordinator-lab line.
- Also in this range, reviewed by another reviewer, not yours to cover: the child-guard
  files (`cli/*`, `setup/`, `hook/`, `state_dir.rs`, `engines/mod.rs`, `engines/kimi.rs`).
- Gate: 1897 passed, 0 failed, 1 ignored on Windows.

## CURRENT invariants claimed

- Every roster entry whose quota a live source can read is judged by that source's windows,
  with or without `plan`; an entry no source reads is never blocked by a window.
- The coordinator's lab comes from its model, else its provider name, else its roster label
  (when the entries agree), else the host.
- The Vibe reviewer child gets no inherited `VIBE_*` except `VIBE_HOME`.

## Known and recorded - do not re-report

- A plan-less entry and its keyed sibling on the same vendor key keep SEPARATE cache files
  (`zai` and `zai@ZAI_API_KEY`): with the network on, both read the vendor; in the cache-only
  modes (test mode, `router explain`, smoke) each sees only its own file.
- A Vibe sign-in that depends on `VIBE_TOKEN_STORE` or OIDC variables is not carried.
- With no completed read, narration before a refused call stays in the reply and may cost
  one format-repair turn.

## Questions

- **Q1.** Is each of F02-1 .. F02-5 closed? Give a counter-example where it is not.
- **Q2.** Regressions of F02-1: can an entry now be blocked by a window that is NOT its
  credential's (two plans on one variable, a custom endpoint on a vendor host, an entry whose
  key variable is unset), or an available reviewer become unavailable because a source fails?
- **Q3.** Regressions of F02-2: a label shared by entries of two labs, a label equal to a lab
  or host name, an inactive entry carrying the label - does the rule name a wrong lab?
- **Q4.** F02-4: with the new split, can a reply now KEEP text that should have been dropped
  (pre-tool narration presented as the answer), or lose the answer after a late read?

Answer by number, findings with `file:line`, a failure scenario and the smallest fix. Read
only; no edits. Under 700 words.
