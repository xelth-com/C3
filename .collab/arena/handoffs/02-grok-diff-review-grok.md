# Handoff 02 - Grok (grok): diff-review-grok

Date: 2026-12-16 19:05 local. Author: Grok (grok) (model grok-4.7, effort high), grok-cli 1.0.112.
Reviewer: grok :: grok-4.7 [grok] (provider from roster, model from roster; engine grok (C:\Users\Dmytro\.grok\bin\grok.exe); provider fingerprint 8c4f8ce6de16; harness grok-cli 1.0.112).
Preflight: ok: signed in (usable reply 46 min ago).
Effort: high sent (requested high, mapping grok-v1, by caps-v1: engine:grok, any model; not confirmed by the provider). Consultation id: 2948c6da-9d16-4d13-ab6f-9a670e925cee.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `grok --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-b6f94e6afa6c4ea997d84f85136b04ef.txt --output-format streaming-json -m grok-4.7 --reasoning-effort high --disable-web-search --tools read_file,list_dir,grep --disallowed-tools use_tool,search_tool,write,run_terminal_command --permission-mode dontAsk --no-subagents` (prompt from a file: --prompt-file).
Parent thread: (none - new thread). Result thread: `01a27ff8-aab6-7740-a06f-c605eac5196e` (source: events).
Brief: `.collab/arena/handoffs/01-claude-diff-review.md` (sha256 01aa538a830a). Reviewed: 84d8a68, base 84d8a6860078a6cbfa0f3d901cede7b360da4c19, tree sha256 fe756eb23a36, 0 changed files.
Bridge outcome: usable reply. Wall time: 1001.7 s. Tokens: in 142860 (cached 3003776), out 61341, reasoning 54657.
Engine turns: 1 (each one a SuperGrok subscription prompt).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - A rejection with evidence written on a same_as duplicate never refutes the canonical unit, so the rating can ignore a judgment the file already records. Findings: 0 blocker, 1 major, 4 minor, 0 note (F02-1..F02-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-grok-diff-review-grok.reply.json`.
Raw event stream: `handoffs/02-grok-diff-review-grok.events.jsonl`.
Verbatim reply follows.

---

## 1
A name is an id on that reply's `finding_ids`, walked by `canonical_of`. The author's severity does not make a unit: `proven` is the canonical `judged` blocker or major while status is other than `rejected`. An unjudged blocker or major is only `waiting`. A minor or note that links to a judged blocker still counts as naming it.

## 2
`duel_counts` matches the split. A is proven ids only the first player has, plus refuted blocker/major ids of the second that the first did not name and did not file as minor or note. S is the intersection. Weight is 1 and the score is `(A+S/8)/(A+B+S/4)`, or 1/4 at one half when only S is positive. Both filing a refuted claim scores for nobody. Who filed it lower is `named_lower` and is left out of that unit. The model case, the shared case, four players and the three-way refutation are tested.

Rejecting a duplicate does not follow that rule. `--severity` on a linked finding returns before any write and names the canonical id. `--status rejected` writes the rejection on the duplicate. `refuted` reads only the canonical, and the rejection hint is skipped when the canonical id differs (`findings_tool/mod.rs` 1483). Evidence on the duplicate leaves the unit unrefuted (finding 1).

A two-cycle makes `canonical_of` return the other end, so the two ids stay two units (finding 3). The status command refuses to create a new cycle. Reopening to `proposed` follows the written rule: status is no longer `rejected`, so a `judged` major still on the finding becomes proven.

## 3
Each unordered pair yields at most one duel. The same player key keeps the earliest eligible reply; a later reply is not a second player and its ids are not added. The coordinator model and every judgment or rejection `by_model` are removed by `player_key` and `same_family`. An unknown coordinator model removes that whole lab. Sonnet still plays when the coordinator is Opus; the new test locks that in.

`fit` adds one virtual draw of weight 1 against a fixed player at 1500, so an undefeated player stays finite and a lone quarter-weight draw stays at 1500. `duel` scores lie in [0, 1], wins stay at least 0.5, and the MM step is simultaneous over a `BTreeMap`. I see no NaN. Directory order does not enter: task directories are sorted, cases are sorted by task and first reply number, and those keys do not collide while consult numbers are unique.

A player who named nothing still takes a weight-1 win against a refuted blocker or major. That is rule 4. Weight stays 1 whether the margin is one problem or ten, so extra problems change the ratio only when the opponent also scored.

## 4
The clean sheet requires the first history event to be `by == "codex-consult"` with `by_model` present, including `""`. With no such finding the group is `older`: not silent, nothing waits, and a judgment today does not bring it back. One marked finding lets the other findings score, including older ones (`an_older_case_is_no_case`).

The marker scan walks every reply in the group, including a later reply of a key already taken. That reply can open the case while its ids never score (finding 2).

## Records and flags
`--status` and `--severity` are one update and one `write_text_atomic`. `--severity` with `--same-as`, a bad value, or `none` when nothing is judged returns before that write. `--id` is a single string. Plugin-compat status events leave `by_model` as `None`, and `skip_serializing_if` omits it. `--severity` in that mode still stores `Some("")` (finding 4). Absent `judged` and `by_model` are omitted. Both structs already had `extra`, so the parent C3 can read a file this version writes and write the new keys back. A rejection note that starts with `severity judged:` is skipped by `rejection()` (finding 5).

## Not read
I did not run cargo. I did not read `crates/c3-core/tests/contracts.rs`, the rest of `host.rs`, or the plugin beyond `tests/shim/codex-findings.ps1` (that shim does not forward `--severity`).

## Requested checks
RC1. Directory `C:\Users\Dmytro\C3-hosts\arena`. Command: `cargo test -p c3-core --test contracts findings_typed_round_trip_byte_for_byte -- --test-threads=1`. Permission: workspace-write. Observation: a pass means the design `findings.json` still round-trips byte for byte (old records undamaged); a mismatch means a rewrite changes plugin bytes. Budget: 10 minutes. Invariant: old findings.json round-trip.

---

### Findings

- **F02-1** [major] `crates/c3/src/findings_tool/mod.rs:1483`, `crates/c3/src/findings_tool/mod.rs:1598`, `crates/c3-core/src/arena.rs:214`, `crates/c3-core/src/findings.rs:299` - Rejecting a finding that is linked with same_as writes the rejection only on that duplicate. The arena refutes a unit only when the canonical finding is rejected with evidence and by_model, so the duplicate's rejection does not change the duel. --severity on a linked finding is refused before any write and names the canonical id; --status rejected is not, and the rejection hint is suppressed when the canonical id differs. Trigger: Two findings for one problem, F03-1 same_as F02-1, F02-1 still proposed or judged major, and c3 findings --id F03-1 --status rejected --note why --evidence ran it. Evidence: read-code: Severity on a non-empty same_as returns Err before mutation. set_status then runs on the named finding and the file is written once.; read-code: The rejected hint requires canon.id == f.id, so a duplicate gets no hint.; read-code: Each of the player's ids is replaced by canonical_of, and refuted reads that canonical finding's rejection. Verify: Build two findings, link the second with same_as to the first, reject only the second with evidence and by_model, and assert case_duels is empty while the first finding stays unrejected. Remedy: On --status rejected of a linked finding, refuse with the canonical id the way --severity does, or apply the rejection to the canonical finding in the same write, and point the hint at that id.
- **F02-2** [minor] `crates/c3-core/src/arena.rs:271`, `crates/c3-core/src/arena.rs:309` - The clean-sheet scan uses every reply in the group, including a later reply of a player key that was already taken. That later reply is not a player and its finding ids are never scored, but a by_model creation event on one of its findings makes the case count, so the first reply's older findings become units. Trigger: Same model, two eligible replies, same case key; the first reply's findings were created without by_model; the second reply's finding was created with by_model. Evidence: read-code: seen_keys skips the later reply before its ids are copied onto the player. own_findings is then built from group, which still contains that reply, and created_with_by_model on any of those findings lets the case through. Verify: Unit-test the trigger above with the first finding judged blocker and the second created with by_model, and check whether the case counts and which id is in proven. Remedy: Decide the clean sheet from findings on replies that became players (the used list), so a skipped reply cannot open the case.
- **F02-3** [minor] `crates/c3-core/src/findings.rs:309` - canonical_of stops a same_as cycle at the last new node, so each end of a two-cycle resolves to the other finding. The two ids remain two units, and a player who named one can be scored as if they had not named the other. Trigger: F06-1 same_as F06-2 and F06-2 same_as F06-1, each named by a different player, one or both judged blocker or major. Evidence: read-code: The walk breaks when the next id is already in seen and returns the current node. The test canonical_follows_same_as_to_the_end expects F06-1 to resolve to F06-2.; read-code: resolve_same_as_no_cycle refuses a new link that would close a cycle, so this needs a cycle already stored. Verify: Call canonical_of from each end of a two-cycle and then duel_counts for one player on each id. Remedy: Resolve every id in a cycle to one canonical, for example the smallest id, so both ends share one unit.
- **F02-4** [minor] `crates/c3/src/findings_tool/mod.rs:1626`, `crates/c3-core/src/findings.rs:228` - In C3_PLUGIN_COMPAT mode a status change omits by_model, but --severity still writes by_model as an empty string. judge_model returns None, unwrap_or_default turns that into "", and judge_severity always stores Some of that string. Trigger: C3_PLUGIN_COMPAT=1 and c3 findings --id F --severity major --evidence ran it on a finding that is not linked. Evidence: read-code: judge_model returns None when spelling::plugin() is set.; read-code: The status path assigns last.by_model = by_model, which stays None. The severity path sets Judged.by_model from unwrap_or_default.; read-code: The history event is pushed with by_model: Some(j.by_model.clone()), which serializes when it is Some.; read-code: The PowerShell shim sets C3_PLUGIN_COMPAT and does not forward --severity, so the plugin's own status path does not hit this. Verify: With C3_PLUGIN_COMPAT=1, record a severity and confirm the new history event contains "by_model":"". Remedy: Pass judge_model()'s Option through and leave HistoryEvent.by_model None in plugin-compat mode, including on judge_severity and take_back_judged.
- **F02-5** [minor] `crates/c3-core/src/findings.rs:413`, `crates/c3-core/src/findings.rs:277` - A history note that starts with "severity judged:" is treated as a severity judgment. rejection() skips it, so a real rejection whose note starts with that prefix does not refute the claim. Trigger: c3 findings --status rejected --note "severity judged: it is not real" --evidence ran it on a blocker, with by_model set on the event. Evidence: read-code: is_severity_judgment is note.starts_with(SEVERITY_NOTE_PREFIX).; read-code: rejection() keeps the latest rejected event whose note does not start with that prefix, and returns None when every rejected event is classified as a judgment. Verify: Reject a judged blocker with a note that starts with "severity judged:" and by_model set, then assert refuted is false. Remedy: Mark severity events with a dedicated field, or require the note to be exactly the generated severity note, so a rejection note cannot hide the rejection.

### Prior findings

_(none)_

## Verdict: HOLD

A rejection with evidence written on a same_as duplicate never refutes the canonical unit, so the rating can ignore a judgment the file already records.

### Blockers

_(none)_

### Unproven scenarios

- The cargo suite was not executed, including findings_typed_round_trip_byte_for_byte and the arena tests.
- fit was not executed on a large or ill-conditioned duel set; the no-NaN claim is from the update formulas only.
- A same_as cycle already stored on disk was not searched for.
- UTF-16 findings.json or sessions.json from an older PowerShell writer was not sampled; arena parses UTF-8 after stripping a UTF-8 BOM.

### First-run checklist (observable)

_(none)_
