# Handoff 03 - MiniMax (mcode): diff-review-minimax

Date: 2026-12-16 19:00 local. Author: MiniMax (mcode) (model MiniMax-M3.1-Flash, effort high), mcode 0.8.8.
Reviewer: minimax :: MiniMax-M3.1-Flash [mcode] (provider from roster, model from roster; engine mcode (C:\Users\Dmytro\AppData\Roaming\npm\mcode.cmd); provider fingerprint 7ea2d561f637; harness mcode 0.8.8).
Preflight: ok: signed in (usable reply 46 min ago).
Effort: high sent (requested high, mapping mcode-v1, by caps-v1: engine:mcode, any model; not confirmed by the provider). Consultation id: 7a7c9006-7129-479f-ad06-3bfdf399bdcd.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `mcode exec --model minimax/MiniMax-M3.1-Flash --effort high --permission smart --no-ptc --output-format stream-json --input -` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-dae15c39190546909bd06c86e67abac8` of HEAD 84d8a6860078a6cbfa0f3d901cede7b360da4c19 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `mvs_c47f6d56c61e412087bd3a96dd46922c` (source: events).
Brief: `.collab/arena/handoffs/01-claude-diff-review.md` (sha256 01aa538a830a). Reviewed: 84d8a68, base 84d8a6860078a6cbfa0f3d901cede7b360da4c19, tree sha256 fe756eb23a36, 0 changed files.
Bridge outcome: usable reply. Wall time: 690.6 s. Tokens: in 179245 (cached 3631104), out 57864, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - Two flows distort the rating the arena publishes (a reopened rejection turns a refuted claim into a win, and linking a finding after it was judged deletes the unit), while the rest of the rules, the fit and the command match the design on the paths I could read. Findings: 0 blocker, 2 major, 3 minor, 0 note (F03-1..F03-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/03-mcode-diff-review-minimax.reply.json`.
Raw event stream: `handoffs/03-mcode-diff-review-minimax.events.jsonl`.
Verbatim reply follows.

---

**Verdict: HOLD** - the arena's rules, fit and command match `.collab/arena/design.md` on every path I could check, but two flows produce a wrong rating (F1, F2).

## 1. Older/plugin records: read, changed, written back without loss?
No loss found. `FindingsFile`, `Finding` and `HistoryEvent` all keep a `#[serde(flatten)] extra` (`crates/c3-core/src/findings.rs:63,170,406`), so unknown members of a plugin/old-C3 file survive a rewrite by this one, and `judged`/`by_model` survive a rewrite by an older C3 (it sees them as unknown members). `judged` and `by_model` are `skip_serializing_if = Option::is_none`, so an old file round-trips unchanged. Caveat F5: a `C3_PLUGIN_COMPAT=1` run still writes `by_model: ''` and the `judged` member, though the design says 'In C3_PLUGIN_COMPAT mode nothing is written'.

## 2. A pair/unit counted twice or for the wrong side?
- `same_as` chains: `canonical_of` walks to the end of the chain with cycle protection (`findings.rs:299`), and both sides of a shared problem collapse onto one canonical id, so one unit, a draw. But linking *after* a judgment deletes the unit (F2), and the chain's end decides which finding is canonical.
- Reopened after a rejection: **wrong rating** (F1).
- A model that answered twice: the first reply of a model is the player (`arena.rs:270`); the second reply's findings count for nobody, so the opponent gets a free win for problems that model did name. The design says 'its first reply counts', so this is as specified, but it is harsh.
- The judge as a player: excluded through the coordinator's model and through the `by_model` of any finding used in the case (`arena.rs:236-262`). Two holes: the judge set only covers findings the case's replies named, and the coordinator exclusion needs the reply's `coordinator` record (a reply without one leaves the judge in).

## 3. The fit
No divergence, no NaN, no file-order dependence. `wins` starts at 0.5 (one virtual draw against the fixed player at strength 1) and `denom` always contains `1/(p_i+1) > 0`, so `p` stays positive and finite and the MM converges (1e-12, 100k iterations, `arena.rs:426`); the anchor keeps a never-losing model finite. Order independence: cases sorted by (task, first reply), players by name, pair weights in a `BTreeMap`, resample by SHA-256 of the seed (`arena.rs:532`). Caveat: adding a task shifts the resample index, so the range moves when the case set changes (inherent to bootstrapping).

## 4. A way to raise a rating without finding anything?
None found: every duel needs a proven problem or a refuted claim by the opponent; a player that names nothing only wins through the opponent's refuted claim (rule 4, by design), and naming a proven problem as a note still counts as naming it (rule 5). The ways to distort a rating are F1 and F2.

## 5. `--severity` beside `--status`, `--same-as`, `--id` lists; refused half-way?
- `--severity` needs `--id` (`findings_tool/mod.rs:579`) and `--evidence` (`--note` for `none`).
- With `--status`: allowed; two events (status change, judgment), both carrying `by_model`; the note stays on its own status event.
- With `--same-as`: refused with the canonical id **before** the status change and before the write (`mod.rs:1574-1593`, write at 1646), so nothing is written.
- With `--list`/`--stats`: refused by the 'exactly one action' rule (`mod.rs:474-489`), nothing written.
- A gated transition (`verified` without evidence) leaves the file untouched (the gate runs before the append, `findings.rs:195`).
- But linking a finding that already carries a judgment is **not** refused (F2).

## Not read
No commands were run (no shell in this consultation): the patch's Rust and CLI tests were not executed. I did not read the PowerShell plugin scripts, `docs/port/*`, the stage-2 hub code, or `crates/c3/src/panel/run.rs` beyond the diff context.

---

### Findings

- **F03-1** [major] `crates/c3-core/src/findings.rs:273`, `crates/c3-core/src/arena.rs:208`, `crates/c3-core/src/arena.rs:214` - A finding that the judge refuted and then reopened becomes a PROVEN problem again, so the finder gets a full win for a problem the judge rejected with evidence, and the players who did not name it lose the free win rule 4 gives them. `judged` is never invalidated by a rejection (`set_status` touches only history and status), `proven()` excludes only the current status `rejected`, and `rejection()` returns None once the status is no longer `rejected`. Trigger: Judge a claimed blocker/major, then `--status rejected --note ... --evidence ...`, then `--status proposed --note ...` (the transition gate allows any status to follow any other, a reopen needs only a note). The finding then has status=proposed and judged.severity=blocker: `proven()` is true, `refuted()` is false. Evidence: read-code: A status change cannot clear or invalidate the judged severity.; read-code: After a reopen the rejection event is invisible to the arena.; read-code: Status=proposed + judged=blocker is a proven problem, so the duel flips from 0:100 to 100:0 with no new evidence.; read-code: Rejected -> proposed is reachable with a note. Verify: In a scratch repo, judge F01-1 as blocker, reject it with evidence, reopen it to proposed, then run `c3 arena --task t --cases`: the duel against the player who named nothing must show 100:0 instead of 0:100. Remedy: Clear `judged` (or record a matching 'severity judged: none' event) when a finding is rejected, and make `refuted()` look at the latest rejection event in the history rather than only at the current status.
- **F03-2** [major] `crates/c3-core/src/arena.rs:284`, `crates/c3/src/findings_tool/mod.rs:1536`, `crates/c3/src/findings_tool/mod.rs:1615` - A judgment recorded before the duplicate link is silently lost: the arena only reads the canonical finding's `judged` and status, but `c3 findings --id F03-1 --same-as F02-1` is accepted on a finding that already carries a judgment, and the tool then refuses any further judgment on F03-1. The unit is neither proven nor refuted, the finder gets no credit and the claim waits for the judge. Trigger: Judge F03-1 as blocker/major, then link it with `--same-as F02-1` (the plugin's SKILL.md tells the judge to link duplicates after the replies). `canonical_of(F03-1)` is now F02-1, whose `judged` is None. Evidence: read-code: A judgment on a duplicate is never read by the arena.; read-code: Linking a finding that already has `judged` is allowed and nothing warns about it.; read-code: After the link the judge cannot repair the duplicate, only the canonical. Verify: In a scratch repo: judge F03-1 as blocker, link it with `--same-as F02-1`, then `c3 arena --task t --json`: the case must show no proven unit and `waiting` must list F02-1 although the judge already judged the problem. Remedy: Refuse `--same-as` on a finding that already has a `judged` severity (or move the judgment to the canonical when linking), so a judged finding can never become an invisible duplicate.
- **F03-3** [minor] `crates/c3-core/src/findings.rs:273`, `crates/c3-core/src/arena.rs:214` - `rejection()` returns the LAST rejected event whatever its evidence, so a later rejection without evidence erases an earlier refutation that had evidence: the claim then counts for nobody instead of losing to the players who did not name it. Trigger: Reject a claimed blocker with `--evidence`, then reject the same finding again with a note but without evidence (re-rejecting the same status is allowed). The latest rejected event has empty evidence, so `refuted()` is false. Evidence: read-code: `rejection()` picks the latest rejected non-severity event; `refuted()` then requires that one event to carry evidence.; inferred: Rejected -> Rejected is reachable, so the refutation can be dropped by a second command. Verify: Reject a finding with evidence, then reject it again without evidence, and check `c3 arena --cases`: the duel that should be a loss for the claimant disappears. Remedy: Search the history for the latest rejected event that carries evidence (or keep the last refutation with evidence) instead of the latest rejected event.
- **F03-4** [minor] `crates/c3-core/src/findings.rs:285`, `crates/c3-core/src/findings.rs:413` - A severity judgment is recognised only by its note prefix ('severity judged:'), so an ordinary status event whose free-text note starts with that prefix is misread as a severity event and is skipped by `rejection()`: a rejection can become invisible to the arena. Trigger: `c3 findings --id F01-1 --status rejected --note 'severity judged: not really' --evidence ...` writes a status event whose note starts with the marker prefix; `is_severity_judgment()` returns true for it, so `rejection()` skips it. Evidence: read-code: The marker is free text, not a typed field.; read-code: A real rejection can be skipped, so the refutation counts for nobody. Verify: Reject a finding with a note that begins with 'severity judged:' and check that `c3 arena` no longer treats the claim as refuted. Remedy: Mark the severity event with a typed member (or a prefix that cannot collide, e.g. a dedicated history kind) instead of a note prefix.
- **F03-5** [minor] `crates/c3/src/findings_tool/mod.rs:1621`, `crates/c3-core/src/findings.rs:215` - In C3_PLUGIN_COMPAT mode the tool still writes the `judged` member and a `by_model: ''` key on the severity event, although the design says that in this mode nothing is written; the plugin-compat findings.json is then no longer the plugin's byte shape. Trigger: Run the C3 findings tool with C3_PLUGIN_COMPAT=1 and `--severity blocker --evidence ...`: `judge_model()` returns None, so `by_model` becomes the empty string and `judge_severity` writes `Some("")` into the history event, plus the `judged` object on the finding. Evidence: read-code: The empty string is written, not omitted.; read-code: The plugin-compat event gains a key the plugin never writes.; read-code: The design expects the compat run to write no by_model at all. Verify: Run the findings tool with C3_PLUGIN_COMPAT=1 and --severity on a scratch task, then diff the findings.json against the plugin's expected shape: 'by_model' and 'judged' appear. Remedy: In plugin-compat mode skip the severity write (or omit by_model entirely rather than writing an empty string) so the compat file stays the plugin's shape.

### Prior findings

_(none)_

## Verdict: HOLD

Two flows distort the rating the arena publishes (a reopened rejection turns a refuted claim into a win, and linking a finding after it was judged deletes the unit), while the rest of the rules, the fit and the command match the design on the paths I could read.

### Blockers

_(none)_

### Unproven scenarios

- The patch's own Rust unit tests and the new `crates/c3-cli/tests/arena.rs` end-to-end test were not executed: this consultation has no shell, so I cannot confirm the tree compiles or that the asserted numbers (rating > 1500, cases_counted 1, provisional) hold.
- The PowerShell plugin's own byte behaviour was not read (plugin/codex-findings.ps1 and the harness oracle texts), so the plugin-shape claim of F5 rests on the Rust side only.
- No real `.collab` task was run through `c3 arena`: the case count, the waiting list and the rating on this repository's own records were not observed.
- The stage-2 hub reuse of `c3_core::arena` (same cases read by a signed public board) is out of scope here and was not reviewed.

### First-run checklist (observable)

_(none)_
