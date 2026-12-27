# Diff review: a senior model of the coordinator's own lab may take a weighty seat

**Read:** `.collab/coordinator-model/design.md` (the agreed design; section B is the operator's decision and not open), then
the diff `main...HEAD` of this branch. Code: `crates/c3-core/src/host.rs`, `crates/c3/src/panel/plan.rs`,
`crates/c3/src/consult/orchestrate/mod.rs`, `crates/c3/src/panel/run.rs`, `crates/c3/src/providers.rs`,
`crates/c3/src/cli/router.rs`; tests beside them and `crates/c3-cli/tests/claude_code_host_model.rs`.

**What it does.** C3 asks other models to review work. The model that leads the session (the coordinator) should not be
judged by itself. Until now every reviewer of its lab stayed out of automatic seats. Now (A) C3 reads the leading model
from Claude Code's session journal, and (B) on framing, decision, core-contract, acceptance and stuck a reviewer whose
family stands ABOVE the coordinator's on a fixed ladder may be seated. Anything unknown keeps the whole lab out.

**State:** fmt and clippy clean; c3-core host 35, c3 panel 107, providers 33 tests and the c3-cli suites around the rule
pass on Windows. Tried in a live Claude Code session as a dry run: the model was found, the same-lab reviewer stayed out.

**Please answer:**
1. Can the coordinator's own model, or a junior one, get an automatic seat on any path (panel draw, `--panel-all`, routed
   bare default, acceptor draw, continuation of the previous reviewer, roster walk, fallback)? Name the inputs.
2. Can the journal reader name a WRONG model (another session's, a sub-agent's, a stale one), or fail in a way that stops
   a consultation instead of falling back? The five-minute freshness limit is there because a `c3 mcp` server may keep an
   old session id.
3. Does the changed own-model warning (`same_model`, whatever provider label or engine) warn where it must not, or stay
   silent where it must speak?
4. Does anything read or keep more of the private journal than the model id?
5. Is a path of the rule untested that should be tested?

**Not wanted:** style, the ladder's order, the choice of purposes. Report only what you traced in the code, with the place and
the input that triggers it. At most 600 words.
