# A senior model of the coordinator's own lab may take a weighty seat

Operator, 2026-12-16: when Opus leads a project it has to be able to call Fable for the acceptance and, in hard cases,
for the council; the model that judges does not judge itself. Today neither works by itself: under Claude Code C3
records `coordinator: {host: claude-code, model: null}`, and the coordinator-lab rule keeps every Anthropic reviewer out.

## A. Know the model under Claude Code
1. `CODEX_CONSULT_COORDINATOR` unset, host `claude-code`, `C3_HOST_MODEL` not `off`: read the model of the latest
   assistant turn of the session's own journal, as is done for Antigravity (`antigravity_agent_model_from`,
   `crates/c3-core/src/host.rs`; caller `resolve_coordinator`, `crates/c3/src/consult/orchestrate/mod.rs:105`).
2. File: `<config dir>/projects/<any one folder>/<CLAUDE_CODE_SESSION_ID>.jsonl`. Config dir = `CLAUDE_CONFIG_DIR` when
   set and absolute, else `USERPROFILE`/`HOME` + `.claude`. The id must be a clean `[A-Za-z0-9-]{1,64}`. The folder name
   is Claude Code's encoding of the start directory: do not rebuild it, list `projects/` one level deep and take the
   folder that holds the file; more than one such file = not known.
3. A line counts when `type` is `assistant`, `isSidechain` is not `true` and `message.model` is a valid model id
   (`valid_host_model_id`; `<synthetic>` fails it). Last 1 MiB only, read-only, nothing but the id is kept or shown.
   Any failure = not known = today's behaviour (the host's lab).
4. The record: `provider: anthropic`, the model id as found, `source: host-model`, as for Antigravity (the roster entry
   that is this model gives provider and engine when there is one). Texts that say "the Antigravity transcript" for
   `host-model` must name the right host.

## B. The rule (changed by the operator on 2026-12-16 while this was being built: only a SENIOR model of the own lab)
1. On the weighty purposes (`c3_core::purpose::is_weighty`) a reviewer of the coordinator's lab may be seated only when
   its family stands ABOVE the coordinator's family on that lab's ladder. Fable may be called by Opus; Opus is not called
   by Fable, Hydrogen is not called by Neon. Same family (another version, effort, provider or engine) = not above.
   On every other purpose the whole lab stays out, as today.
2. The ladders, low to high, one small table in code next to the lab table of `plan.rs`:
   - anthropic: haiku, sonnet, opus, fable
   - google: flash-lite, flash, hydrogen, carbon, neon
   - openai: luna, terra, sol, astra
   - meta: glimmer, ember, spark, wonder
   The family is a whole word of the id between `-`, `.`, `_`, `/` or the ends (`flash-lite` before `flash`), any case;
   the aliases `opus`, `fable`... are such ids.
3. Not known = kept out: the coordinator's model is not known, its family or the reviewer's family is not on the ladder
   (a new family, `gemini-4-argon`), or the lab has no ladder. So the whole lab stays out on every purpose, as today. An entry
   one operator wants only on request (here: Muse Wonder, a small plan) is kept out by `on_request` in that operator's
   roster, not by this table: the ladder never overrides `on_request`, a reserve or any other gate. Arena ratings are not used for this:
   they put Opus 5.5 level with Fable 5.2 and Carbon above Neon.
4. One decision function, used by every place that applies the rule today: the panel draw, the routed bare default, the
   acceptor draw (`WalkGates.lab`), the roster walk, `c3 providers`' "would select", `c3 router explain`. No place may
   keep a lab-only copy.
5. Unchanged: `--require` / `--provider` / `--model` name anyone; one seat per lab; the fallback when nothing else is
   available; `C3_PLUGIN_COMPAT=1` (rule off).
6. The lines say what happened. Where a senior model was let through, the line about the others still holds ("2
   reviewer(s) of the coordinator's lab (anthropic) not seated; ..."); the reason of a kept-out member stays today's text.
7. The own-model warning (`coordinator_reviewer_warning_auth`): a reviewer that runs the coordinator's own model is warned
   about whatever its provider label or engine (a native Claude reviewer in an Antigravity session that runs that Claude
   model; TECH_DEBT, Astra F06-7 of release-0.2.21). Same model: Claude ids by `c3_core::claude::model_match`; other ids
   case-folded, without a trailing effort word (`-low|-medium|-high|-xhigh`; `-max` only of a Claude id: `qwen4-max` is a name).

## C. Not in this change
The roster (the operator's file; the coordinator adds the Fable entry after the release), the arena, the budget weights.
