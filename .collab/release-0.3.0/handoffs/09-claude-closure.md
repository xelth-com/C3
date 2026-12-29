# release 0.3.0 - closure of the third pass

**Purpose:** verdict ACCEPT or HOLD. The third pass read `1738d08` and said HOLD with six findings (in full below). The answers are the patch named in this
prompt (`1738d08` to the commit checked out here). The object is these six findings and what the answers changed - not the release again.

## The rulings (decided; judge the code against them)

| Finding | Ruling |
|---|---|
| 1 interim text behind a tool call | Fixed: no text changes its part. A value the joined parts hold only behind split escapes has no place (`Split::Unplaced`): the endpoint turn is withheld, nothing of it is used. |
| 2 a partial event file | Fixed: a destination is the turn's from the moment it was opened; every later failure removes it. A destination whose opening was refused is left alone. |
| 3 captures of an earlier build, 4 its `key_in_changes` | Rejected, no code. Both need state written by an endpoint qwen worker of the unreleased development build `06107e5`. That mode was in no release (0.2.28 has no qwen engine). It ran only on this board; no `.unredacted` file and no record with `key_in_changes: true` was found in its state and consultation folders. |
| 5 the short record without text | Fixed: an accepted init event and the tool calls stay also when the turn has no text; a refused stream keeps the line only. |
| 6 a later run in `--wait` | Fixed: every run the command has seen pending is waited for; when its record goes away the command ends with exit 1. |

## Questions

1. Is each of 1, 2, 5, 6 closed as ruled? A finding that is not closed needs the code place and a trigger an ordinary user or a fault can reach.
2. Did an answer bring a new defect that makes a promise false, loses or leaks data, or breaks an ordinary run?
3. Is the ruling on 3 and 4 wrong for anybody who uses a RELEASED version? Say how.

A new wish, a hardening beyond the ruling or a defect older than 0.3.0 is a note: it goes into the tech-debt file. No builds, no tests.

## What ran

- Linux arm64: clippy `-D warnings`; the c3 library, the qwen end-to-end tests, `work`, `work_isolate`, the directory tests with a new one for finding 6.
- Read before you: Mistral Large 4 ACCEPT and GLM-5.4 ACCEPT on these answers (notes only; they are in the tech-debt file or fixed in the test).
- The whole suite ran at `ee8d845` (2578 passed, one known board failure); CI of `1738d08` is green on Linux and Windows, that of this commit goes on beside you.

## The findings of the third pass

HOLD The revised scrubber can promote an interim answer past a tool call, failed publication can retain a partial event file, and recovery can publish private data retained by the reviewed base build.

## 1 blocker | Cleaning an escaped value split across assistant parts can move all pre-tool text into a post-tool part. The engine can consequently accept a draft as the final answer or salvage it as text written after the last tool call. 
  trigger: A valid endpoint stream contains a structured draft in two text parts before a read tool call. A synthetic value inside the draft is represented by an inner JSON Unicode escape split between those parts. Put an unrelated thinking part with its own text between them. The read succeeds, the only subsequent assistant text is whitespace, and a successful result carries no independent answer. The new answer-only join detects the escaped value and moves the cleaned draft to the trailing whitespace part. 
  remedy: Preserve the tool boundaries while mapping decoded matches back to text parts. If an escaped match cannot be mapped safely, withhold the ambiguous answer or clean each section while retaining its original position. Determine final-answer eligibility from the original part boundaries.
   - crates/c3/src/engines/qwen.rs:742-744,795-824,897-912 : The new answer pass collects text across all tool calls. When decoded matching succeeds without locating a literal occurrence, clean_parts clears every collected string and assigns the entire cleaned join to the last part.
   - crates/c3/src/engines/qwen.rs:1828-1848,2187-2207,2932-2942 : The reader clears final_text at a tool call. Both successful answer selection and killed-turn salvage use the text now located after that call.
   - crates/c3/src/engines/qwen.rs:873-885,3766-3772,3851-3858 : The reduced record reconstructs the boundary from the already transformed final_text. The tests exercise an ordinary split followed by a tool and an escaped split separately.
   - Composition of clean_stream, read_qwen_events and qwen_turn_outcome : With a trailing whitespace text part, the fallback supplies nonempty post-tool text where the original stream supplied no answer. A successful read also satisfies the review tool count.

## 2 blocker | A publication failure after the events destination has been created can leave a partial event stream in the public handoff directory despite the turn being withheld. The new cleanup tracks only destinations whose entire write succeeded. 
  trigger: The endpoint turn has a valid private event stream. Creating its public destination succeeds and a prefix is written, then the remaining write fails, for example because the filesystem becomes full. 
  remedy: Track ownership immediately after successful creation and clean up on every subsequent write failure, or stage output in an owned temporary file and publish only after the complete write. Preserve destinations whose open was refused.
   - crates/c3-core/src/run_fs.rs:365-374,401-403 : run_fs::write creates or truncates the final destination and calls write_all directly. It has no rollback on an error after a partial write.
   - crates/c3/src/engines/qwen.rs:1080-1110 : The destination is pushed into wrote only inside the successful Result::map. Cleanup iterates only that vector.
   - crates/c3/src/engines/qwen.rs:2598-2604 and crates/c3/src/consult/orchestrate/mod.rs:7625-7630 : The later engine cleanup is restricted to login turns. Orchestration removes its temporary last-message and stderr files, leaving the endpoint event destination in place.
   - CHANGELOG.md:51 : The publication failure contract says nothing of a withheld turn is kept.

## 3 blocker | The new recovery path publishes private `.unredacted` worker captures left by the earlier 0.3.0 endpoint implementation. Removing endpoint launches does not remove previously interrupted runs from storage. 
  trigger: An endpoint worker run under 06107e5 is interrupted after its fake CLI writes a synthetic endpoint value to stdout or stderr. The coordinator subsequently uses the reviewed binary to reconcile that run or discard its retained isolated worktree. 
  remedy: Keep the legacy .unredacted exclusion in recovery independently of whether new launches produce such files. Explain when a private capture was withheld and preserve or retire it according to the existing private-storage lifecycle.
   - Patch for crates/c3/src/work/attempt.rs, old lines 46-55 and 80-87 : The removed implementation marked endpoint captures with .unredacted and recognized that marker even on files moved aside.
   - crates/c3/src/work/isolate/runtime.rs:347-399 and its patch : The exclusion of captures marked as potentially containing a key was deleted. Every regular file in the recorded capture directory is now read and passed to keep_public_copy.
   - crates/c3/src/work/isolate/reconcile.rs:352-373,547-559 and crates/c3/src/work/isolate.rs:6527-6537 : Reconciliation and discard copy leftover captures without going through the current worker launch guard.
   - crates/c3/src/work/attempt.rs:133-154 : The public copy receives the original bytes directly.
   - git log -n 1 --format='%h %s' 06107e5 : The reviewed base is itself a 0.3.0 development build. This exposure concerns retained state from that build.

## 4 major | A retained endpoint worktree marked key_in_changes by the base build loses that restriction when the roster entry is converted to login and the run is resumed using the reviewed binary. An earlier synthetic value can reappear in patch.diff and the run can regain trusted apply eligibility. 
  trigger: Under 06107e5, an isolated endpoint worker changes a tracked text file containing an opaque synthetic value and parks on quota with key_in_changes set. The operator changes the same provider, model and plan entry to login. Under the reviewed build, a successful resumed attempt leaves the file unchanged and satisfies the ordinary scope and check conditions. 
  remedy: Continue decoding the legacy prohibition and refuse automated resume, artifact regeneration and apply for flagged generations. Retain the trusted prohibition across ledger rewrites and eligibility recalculation. New login-only runs need no endpoint scrubber.
   - Patch for crates/c3/src/work/record.rs:223 and crates/c3/src/work/isolate.rs:689,1634,5226 : The serialized key_in_changes fields and the corresponding trusted promotion and apply checks were removed.
   - crates/c3/src/work/isolate.rs:591-626,937-945 and crates/c3/src/work/mod.rs:3678-3729,3832-3836 : The ledger is still decoded using the same schema version range. Trusted resume validation compares the stored launch identifiers and then chooses the current roster entry. It does not retain the old prohibition or bind the historical authentication mode.
   - crates/c3/src/work/mod.rs:3169-3178,3221-3232,4275-4305 : Resume regenerates the patch against the original overlay and applies only the generic pack sanitizer.
   - crates/c3/src/work/mod.rs:4452-4456,4521-4534 and crates/c3/src/work/isolate.rs:1603-1608 : An otherwise successful resumed run is promoted without consulting the prior key flag.

## 5 major | The reduced record of a withheld stream discards an accepted init and all tool names when the turn has no nonblank assistant text. A timeout after actual tool activity can therefore report zero tool calls. 
  trigger: A valid endpoint turn emits init, two read tool calls and their results. The two tool-result content strings together contain a split synthetic value. The turn times out before its first assistant text part. The generic field pass withholds the stream, and read.text is empty. 
  remedy: Preserve a valid accepted init independently of assistant text. Emit the synthetic tool parts whenever tool calls exist, omitting only empty text parts. Continue withholding all salvage for a guard refusal.
   - crates/c3/src/engines/qwen.rs:742-762,915-937 : The second pass joins other strings by field path and list-part type. Tool-result strings can trigger withholding independently of assistant text.
   - crates/c3/src/engines/qwen.rs:860-888,1836-1848 : The record builder requires nonblank assistant text before preserving even the init and tool names. Otherwise it returns only the withholding line, although the reader collected the tools.
   - crates/c3/src/engines/qwen.rs:2948-2954,2985 and crates/c3/src/consult/secondary.rs:192-201 : Structured salvage derives its tool list from the retained events and the partial formatter prints its count.
   - CHANGELOG.md:51 : The revised promise includes the init event in the reduced stream record.

## 6 major | An unfiltered worker wait can observe a new pending run, wait for that run, and subsequently return success when its record disappears. The disappearance check uses a fixed initial set while the pending check uses every run in the current poll. 
  trigger: Start work --wait with run A pending. Before a later poll, A finishes successfully and run B starts under the same task. The poll observes B pending and continues waiting. B's record then disappears while A's completed record remains. The next poll finds every initially selected ID and no pending record, allowing exit 0. 
  remedy: Remember every pending ID that causes the waiter to continue, or consistently restrict both waiting and terminal evaluation to the original selection. Detect disappearance for every run the command has undertaken to wait for.
   - crates/c3/src/work/detach.rs:444-450,485-516 : waiting is captured once. Each iteration selects the current runs, checks disappearance only against waiting, and tests pending status across the entire new selection.
   - crates/c3/src/work/record.rs:685-690 : A directory whose run.json disappears is omitted from enumeration.
   - crates/c3/src/work/detach.rs:404-430 : A remaining completed run without tampering or scope violations produces exit 0.
   - crates/c3-cli/tests/run_dirs_swap.rs:541-572 : The added regression covers a single initially selected run by ID and a rename of work/. It does not cover a later pending arrival.
