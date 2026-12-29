# release 0.3.0 - the answers to the second pass, read before the last one

**Purpose:** diff review. Verdict ACCEPT or HOLD. The acceptor read `06107e5` and said HOLD with ten findings (in full below,
F04-1 to F04-10). The answers are the patch named in this prompt (`06107e5` to the commit checked out here). The object is these ten findings and what
the answers changed - not the release again.

## The rulings (decided; judge the code against them)

| Finding | Ruling |
|---|---|
| F04-1 a stream the reader joins differently | The scrubber groups texts as the reader does (a list part also by its `type`); after cleaning the turn is READ with the engine's own reader, and if its text still shows the value, nothing is published and the turn is withheld; every text that leaves the engine is cleaned once more at the exit (`clean_run`). |
| F04-2, F04-3, F04-4 a worker's key in retained changes, error texts, live-change names | The class is removed, not patched: a qwen WORKER has no endpoint mode any more. It runs on the CLI's own sign-in, where C3 holds no key and gives the child none; an entry with an endpoint is refused at start and on a resume. The reviewer keeps both modes. What a worker's shell can read of the user's own files is a documented limit, as with every engine without a sandbox. |
| F04-5 worker wait | One function for both waits (`state_dir::pause_held`): held all the time on Unix, compared by identity after the pause on Windows; a run whose record disappears ends the wait with exit 1. |
| F04-6 cleanup removes a foreign link | Only what this turn wrote successfully is removed. |
| F04-7 partial lost | The record of a withheld stream has the init event, the line that says so, and the turn's cleaned text; every salvage reads it from there. |
| F04-8 home inside the project | A consultation names the reviewed project before anything is probed; `engine_home` refuses it for the probes too (qwen and mimo). |
| F04-9 early result | Before init only `is_error: true`, or an `error...` subtype without `is_error`, with no answer; an event without subtype is refused. |
| F04-10 leftover `inactive_meta` | The promise is narrowed in CHANGELOG, README and the code comment. |

## What to decide

1. Per finding: closed, or not, with file and line. Not closed only with a concrete sequence that still works.
2. Did an answer bring a new defect that makes a promise false, loses or leaks data, or breaks an ordinary run?

A new wish, a hardening beyond the ruling or a defect older than 0.3.0 is a note: it goes into the tech-debt file. No builds, no tests.

## Read before you

GLM-5.4: ACCEPT (one stale sentence, corrected). Gemini 4 Carbon: HOLD - the scrubber still grouped some nested shapes unlike the reader, a detached panel
probed before it named its project, the record of a withheld stream lost the tool boundary. Answered in the last commit: the answer is joined with the
reader's own selection (`answer_texts`), every other text by its field after it.

Known, in the tech-debt file: a `mimo` worker with an endpoint has the same class as F04-2 to F04-4 since 0.2.24 and promises nothing about it.

## What ran

- Linux arm64 at this commit: fmt, clippy `-D warnings`, the c3 library (1574) and the end-to-end tests of the touched parts (163), all green. The whole suite
  and CI on Linux and Windows go on beside you; both were green for `06107e5` but for the one known board failure (git 2.39.5).

## The findings in full

HOLD The patch fixes the original fixtures, but endpoint values can still reach published records, a resumed run can lose its apply prohibition, and directory and partial-reply handling have regressions.

## 1 blocker | The stream scrubber joins every string at a matching JSON field path, while the answer reader joins only content parts whose type is text. The reader can reconstruct the endpoint value from a stream the scrubber considered clean. 
  trigger: A fake framing turn emits a valid init, two assistant text parts containing successive fragments of a synthetic endpoint value, and an intervening non-text content part with its own unrelated text field. The successful result carries no independent answer. The guard accepts this event shape, and the answer reader skips the intervening part. 
  remedy: Use the answer reader's exact part-selection and joining semantics when deciding whether to withhold the stream. Apply the same scrubber to the final decoded reply, partial and diagnostics before they leave the engine.
   - crates/c3/src/engines/qwen.rs:734-757,859-875 : The scrubber groups by event type and field path. Array element types do not participate in the grouping.
   - crates/c3/src/engines/qwen.rs:1745-1773,2110-2116,2786-2789 : The reader ignores unrecognized content types and concatenates only text parts. The resulting reply leaves the engine without a final exact-value check.
   - crates/c3/src/consult/orchestrate/mod.rs:5832-5835,6541-6549 : The completed reply's raw text is copied into the publication path.

## 2 blocker | A resumed endpoint worker can republish a previously redacted value and clear its trusted apply prohibition after the endpoint variable changes. The retained worktree spans attempts, but the scrubber covers only the current attempt. 
  trigger: An isolated worker changes a tracked text file containing an opaque synthetic endpoint value and then parks on quota. Its first record is correctly marked. The variable is rotated before a foreground resume. The resumed worker succeeds without changing that file. The regenerated patch contains the previous value, both flags become false, and an otherwise eligible run can be applied. 
  remedy: Prevent a marked run from republishing retained changes under a different or unavailable scrubber. Preserve the trusted prohibition across attempts until the affected changes have been safely revalidated. A conservative option is to refuse resume of a marked run before artifact regeneration.
   - crates/c3/src/engines/qwen.rs:647-653,2271-2276 : Each worker runtime constructs its scrubber from the current environment.
   - crates/c3/src/work/mod.rs:3765-3816,3833-3894,4035-4047,4363-4394 : Resume checks trusted launch metadata and reconstructs the runtime. It refreshes the entire original-baseline change set with the new scrubber and has no guard against continuing a previously marked run.
   - crates/c3/src/work/mod.rs:3255-3291,3310-3319 : The patch is published before the flag is reset and recomputed solely from the current scrubber.
   - crates/c3/src/work/isolate.rs:1584-1606,1635-1640,5229-5231 : The trusted setter accepts false after true. Promotion and apply consult the resulting flags.
   - crates/c3/src/pack/redact.rs:24-34 : The generic sanitizer cannot guarantee removal of an opaque previous value on an ordinary text line.

## 3 blocker | Artifact inspection errors can publish an endpoint value embedded in a changed path. These errors leave the refresh function before its path-cleaning pass and are copied verbatim to run.json and stderr. 
  trigger: An isolated fake endpoint worker creates a changed symbolic link whose filename contains a synthetic endpoint value. The contained file reader correctly refuses the link, but its diagnostic includes the original relative path. 
  remedy: Clean errors derived from worker changes before they enter the common failure recorder, including first attempts, resumes and self-fixes. Keep the path-specific explanation after cleaning.
   - crates/c3/src/work/isolate.rs:2306-2322,4681-4705 : Changed-path inspection propagates errors containing the complete relative path, including a refused link's name.
   - crates/c3/src/work/mod.rs:3203-3212,3271-3308 : The fallible changed-file computation runs before path scrubbing.
   - crates/c3/src/work/mod.rs:1756-1773,1962,2935-2939,2970-2990 : The failure path stores the original error in the record and prints it.
   - crates/c3/src/work/record.rs:341-344 : Record serialization directly serializes the supplied fields.

## 4 blocker | The live-checkout change diagnostics bypass the new endpoint scrubber. A matching filename can reach the trusted ledger, public record and terminal through tampered_paths. 
  trigger: During an isolated fake endpoint run, the live checkout acquires a regular root-level file whose name contains the synthetic endpoint value. There is no sibling apply that accounts for the change. The isolated worktree itself can be clean. 
  remedy: Apply the endpoint scrubber to live-change diagnostics before persistence and display. If a redacted path cannot safely support later confirmation, retain an explicit non-confirmable reason and keep apply blocked.
   - crates/c3/src/consult/revision.rs:365-378 and crates/c3/src/work/isolate.rs:2097-2129 : The snapshot includes working-tree paths and the comparison returns changed names.
   - crates/c3/src/work/mod.rs:1964-1986,2191-2199,2297-2301,4402-4428 : These names are gathered after artifact cleaning, passed to trusted verification and printed without exact-value cleaning.
   - crates/c3/src/work/isolate.rs:1697-1699 and crates/c3/src/work/isolate/own_changes.rs:162-181 : The trusted record merges and sorts the supplied path strings without removing the endpoint value.

## 5 major | The worker wait drops its directory handles on every platform and accepts whatever it finds afterward. A wait for a known pending run can return success when that run disappears from the newly opened directory. 
  trigger: On Unix, start c3 work --wait --id for a pending run. During its two-second sleep rename work/ and leave the old name absent or install an empty replacement. The original run is still pending in the renamed directory. 
  remedy: Keep the worker wait's handles on Unix. Where release is required, validate both task and work identities on reacquisition and fail explicitly if the selected run disappears.
   - crates/c3/src/work/detach.rs:440-453,494-510 : Only the initial selection rejects a missing requested id. Every iteration unconditionally drops and reacquires the handles without comparing identities.
   - crates/c3-core/src/run_fs.rs:69-76,564-593 : Dropping Held unregisters its directories. Subsequent reads use the newly registered directory or the pathname.
   - crates/c3/src/work/record.rs:667-672 and crates/c3/src/work/detach.rs:400-430,519-539 : A missing directory produces an empty list. Both JSON and text output return zero for an empty list.
   - crates/c3/src/consult/detach.rs:2058-2079 : The consultation wait has a platform guard and identity comparison that the worker wait lacks.

## 6 major | The new withheld-turn cleanup removes a pre-existing event-file link even when publication refused to open it. Cleanup has no record of which destinations this turn actually created. 
  trigger: The next numbered Qwen endpoint events.jsonl destination is already a symbolic link. Number allocation skips it. The scrubbed event write fails on that link and the withholding branch removes the link itself. 
  remedy: Track ownership of each created output or stage the outputs under fresh names. Remove only artifacts successfully created by this turn, including partial writes that the turn owns.
   - crates/c3-core/src/store.rs:882-895 and crates/c3/src/consult/orchestrate/mod.rs:2931-2937 : Numbering counts regular files and the event destination is derived from the allocated number.
   - crates/c3-core/src/run_fs.rs:324-353,423-429 : Held writes refuse links, while remove_file unlinks the directory entry.
   - crates/c3/src/engines/qwen.rs:1003-1027,2542-2553 : Any publication failure triggers unconditional removal of both output destinations, including the one whose write failed.

## 7 major | A timeout loses an available cleaned Qwen partial when the stream alone was withheld because a value spanned parts. The main and continuation paths reconstruct salvage from the one-line placeholder instead of preserving the engine's cleaned partial. 
  trigger: A guarded endpoint turn emits useful assistant text containing a split synthetic value, then times out with continuation disabled. Publication succeeds with a withheld-stream record. The engine returns a cleaned partial, but partial.md reports no assistant message. A killed continuation has the analogous path. 
  remedy: Carry the cleaned partial or structured salvage through the main and continuation outcomes. Use it when the stream alone is withheld, while continuing to suppress all content from a genuinely withheld turn.
   - crates/c3/src/engines/qwen.rs:770-778,851-855,1008-1027,2628-2665 : The engine keeps the cleaned stream in memory, publishes a single placeholder and computes a partial from the cleaned stream.
   - crates/c3/src/consult/orchestrate/mod.rs:5844-5850,6239-6245,6683-6698 : The primary timeout match discards partial and passes the published events text to the partial builder.
   - crates/c3/src/consult/orchestrate/secondary.rs:837-853,1898-1908,2089,2110-2137 : The read-insist branch preserves the engine partial. Main and continuation salvage instead parse the published files.
   - crates/c3/src/consult/secondary.rs:174-175 : An empty salvage renders as no agent message or reasoning text.

## 8 major | Consultation setup can create and use the engine's private home inside the reviewed project before the new project-boundary refusal runs. The Qwen version probe writes settings and starts the CLI there. 
  trigger: Run the existing relative-home fixture with CODEX_HOME pointing to a fresh directory inside the checkout and a working fake launcher. Context construction requests the harness version before starting the review turn. The turn is eventually refused, but the home has already been used. 
  remedy: Validate the selected engine home against the project before any consultation harness or sign-in probe that uses it. Propagate the project to these probes or perform an equivalent early check.
   - crates/c3/src/consult/orchestrate/mod.rs:2351-2368 and crates/c3/src/providers.rs:4761-4773,5046-5050 : Context construction obtains the Qwen or MiMo version through the engine harness.
   - crates/c3/src/engines/qwen.rs:380-383,1148-1188,2396-2399 : The probe passes None as project, creates or opens the home, writes settings and launches --version. The actual turn passes Some(project) later.
   - crates/c3/src/state_dir.rs:2782-2793 and crates/c3/src/engines/mimo.rs:459-473 : The project exclusion applies only with a supplied project. MiMo's version probe also passes None.
   - crates/c3-cli/tests/qwen_engine.rs:351-355,1743-1751 : The regression test counts only log entries of kind turn, excluding the version probe.

## 9 minor | The new early_failure predicate accepts an unrecognized result subtype without affirmative failure evidence, contrary to the explicit-failure-only rule. 
  trigger: A stream emits a result with subtype pending, no is_error and no answer, followed by a valid init and an ordinary successful result. Both guard passes accept the early record and the later result replaces it. 
  remedy: Require an affirmative error indicator or a specifically recognized failure subtype, while retaining the checks for success and answer content.
   - crates/c3/src/engines/qwen.rs:1334-1336,1429-1435,1488-1496 : Any nonempty subtype other than success qualifies when is_error is absent or not a boolean and result is absent, null or blank.
   - crates/c3/src/engines/qwen.rs:1805-1816,2029-2043 : Subsequent results overwrite the previous result state and determine the outcome.

## 10 minor | The narrowed roster round-trip promise still excludes a real data-loss case. A compact, nonempty inactive_meta record for a currently active label is silently discarded by an off/on cycle. 
  trigger: Start with an active label and a valid nonempty inactive_meta entry for that label containing a previous date and reason, with the label absent from inactive. Switch it off with a new reason and back on. The original metadata disappears entirely. 
  remedy: Preserve existing unlisted metadata or refuse the conflicting edit with an explanation. If discarding stale metadata is intentional, explicitly narrow the promise to cover that case.
   - crates/c3-core/src/roster.rs:241-249,271-312 : The loader accepts the metadata shape independently of membership in inactive. The label remains active when absent from the list.
   - crates/c3/src/roster_tree.rs:995-1009,1035-1039,1057-1064 : The edit starts a fresh record when listed is false, overwrites the existing entry and removes it on reactivation.
   - README.md:499-502 and CHANGELOG.md:59-62 : The documented exceptions cover empty containers and compact formatting, without covering removal of existing nonempty metadata.

## Your own findings on the state before (46837a4)
HOLD F04-1 remains open via nested content arrays plus a synthetic c3/resume stream record that clears read_qwen_events before publish_scrubbed's check, and F04-8 remains open on detached panel consultations (c3 consult --panel --detach).

## 1 blocker | F04-1 is not closed: KeyScrub::clean_stream still assigns nested arrays (where x.get("type") is None) and object keys containing '#' (e.g. "content#text") the same "assistant/message/content#text/text" field path that read_qwen_events ignores, and a subsequent {"type":"c3","subtype":"resume"} record clears read_qwen_events's text, final_text, result_text, and error accumulators before publish_scrubbed's k.holds check runs. As a result, publish_scrubbed writes the unwithheld raw stream containing the split endpoint key to events.jsonl, and on a timeout qwen_turn_salvage (which does not reset on c3/resume) reconstructs the split key parts into partial.md. Additionally, to_outcome parses Reply.structured before clean_run scrubs Reply.raw_text. 
  trigger: In endpoint mode (key value "secret-value-1"), a turn emits a valid system/init record, then {"type":"assistant","message":{"content":[{"type":"text","text":"secret-"},[{"type":"text","text":"-"}],{"type":"text","text":"value-1"}]}} (or an intervening {"type":"assistant","message":{"content#text":{"text":"-"}}}), then {"type":"c3","subtype":"resume"}, and either times out (with continuation disabled) or finishes with an ordinary reply. 
  remedy: Extract assistant text parts in clean_stream using read_qwen_events's exact shallow content-part selection (or encode array nesting depth and escape '#'/'/' in each_text), reject or ignore synthetic {"type":"c3",...} records in single-turn reviewer streams (or check k.holds before any c3/resume clear and across read.final_text and read.denied), and re-parse Reply.structured from cleaned raw_text in clean_run.
   - crates/c3/src/engines/qwen.rs:871-885,1780-1792 : each_text leaves part == field when an array element has no string "type" (such as a nested Value::Array) and formats object keys with format!("{field}/{k}") without escaping '#', so both [{"type":"text","text":"-"}] inside message.content and message["content
   - crates/c3/src/engines/qwen.rs:1035-1044,1467,1763-1771 : InitGuard::judge accepts ("c3", "resume") once seen_init is true; read_qwen_events clears r.text, r.final_text, r.result_text, and r.error on ("c3", "resume"); publish_scrubbed then checks [&read.text, &read.result_text, &read.error] after the full stream and 
   - crates/c3/src/engines/qwen.rs:2898-2936 : qwen_turn_salvage iterates assistant lines in the published events.jsonl without resetting on ("c3", "resume"), skipping the nested array element and emitting the split secret fragments into Salvage.items for partial.md.
   - crates/c3/src/engines/qwen.rs:2571-2573,2728,2805-2812 : to_outcome constructs Reply { raw_text, structured: parse_structured(&t.reply), .. } before clean_run runs, and clean_run only mutates r.raw_text, leaving r.structured uncleaned.

## 2 major | F04-8 is not closed for detached panel consultations: consult::orchestrate::detach_foreground branches to panel::run::detach_foreground before build_context without calling state_dir::set_reviewed_project, and panel::run::build never calls set_reviewed_project either. During detached panel setup, preflight probes qwen and mimo with project: None while REVIEWED is None, creating and running inside <CODEX_HOME>/c3/qwen-home or mimo-home inside the reviewed project. 
  trigger: Run c3 consult --task t --brief b.md --panel --detach (or --panel-all --detach) with CODEX_HOME pointing to a fresh directory inside the reviewed project, an active qwen or mimo entry in the roster, and a working qwen or mimo launcher. 
  remedy: Call crate::state_dir::set_reviewed_project(&providers::resolve_repo_root(&cwd)) in consult::orchestrate::detach_foreground before branching to panel::run::detach_foreground, and in panel::run::build immediately after resolving repo_root.
   - crates/c3/src/consult/orchestrate/mod.rs:1436-1438,1460-1482,1671-1673 : run_normal (line 1437) and build_context (line 1673) call state_dir::set_reviewed_project, but detach_foreground branches at lines 1474-1477 to crate::panel::run::detach_foreground(o, r, home, votes) before build_context is called.
   - crates/c3/src/panel/run.rs:75,277-359 : panel::run::detach_foreground calls build(&o, &r), which resolves repo_root without calling set_reviewed_project and invokes ctx.panel_members(...) with network probes enabled.
   - crates/c3/src/providers.rs:1168-1174,1831-1866 : panel_members_of calls Ctx::preflight with QwenCheck::Probe and MimoCheck::Probe, invoking qwen_version -> qwen_home(None) and mimo_version / mimo_login_providers -> mimo_home(None) while REVIEWED is None, creating the engine home inside the checkout, writing 

## 3 minor | CleanStream::record collapses all assistant text (read.text, including pre-tool-call chatter) into a single assistant record and drops all tool_use records. When a read-insist re-ask emits pre-tool text containing a split endpoint key, makes a tool call, and then times out or fails before emitting post-tool text, turn_result returns partial: None and secondary.rs falls back to qwen_salvage on the published 3-line record—which sees saw_tool == false and copies pre-tool chatter into raw_text instead of clearing it (and qwen_turn_salvage loses the turn's tool list in partial.md). 
  trigger: A diff-review or acceptance Qwen endpoint run enters read-insist after a zero-tool primary; the re-ask emits valid init, two assistant text parts splitting the endpoint key, and a read_file tool_use, then times out or exits with a provider error before emitting post-tool text. 
  remedy: Preserve tool_use boundaries in CleanStream::record (or record pre-tool text before a synthetic tool_use record and read.final_text after it when read.saw_tool is true) so qwen_salvage and qwen_turn_salvage observe the same saw_tool, final_text, and tools on the published record as on CleanStream::text.
   - crates/c3/src/engines/qwen.rs:847-866 : CleanStream::record emits init, the withheld line, and one synthetic assistant text record containing read.text, omitting any tool_use records.
   - crates/c3/src/engines/qwen.rs:2644-2648,2880-2890 : On the full stream in turn_result, qwen_salvage sees e.saw_tool == true and empty e.final_text and returns None; on the published 3-line record, qwen_salvage sees e.saw_tool == false and returns Some(read.text).
   - crates/c3/src/consult/orchestrate/secondary.rs:1898-1909,1938-1941 : In read-insist death handling, partial.unwrap_or_else re-reads the published events file whenever partial is None (both TimedOut/Stopped with no post-tool text and ProviderFailure) and assigns the result to *raw_text, contrary to the F02-5/F04-5 post-tool-only

## 4 minor | CHANGELOG.md:51 (and the CleanStream::withheld doc comment) still promises that when a Qwen endpoint key is split across stream parts "the record has one line instead of the stream", which F04-7's three-line CleanStream::record format made false. 
  trigger: Any Qwen endpoint turn that passes the init guard and emits assistant text containing an endpoint key split across multiple stream parts. 
  remedy: Update CHANGELOG.md:51 and the CleanStream doc comment in crates/c3/src/engines/qwen.rs to state that the record of a split-value stream keeps only the init event, the withheld line, and the turn's cleaned assistant text.
   - CHANGELOG.md:51 : CHANGELOG.md line 51 states: "When it was split over several parts of the stream, the reply has the marker and the record has one line instead of the stream."
   - crates/c3/src/engines/qwen.rs:834-866,1043 : publish_scrubbed now writes events.record(&read), which writes three lines ({init}\n{line}{text}\n) whenever init passed the guard and read.text is non-empty.
