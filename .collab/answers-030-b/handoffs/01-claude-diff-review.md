# release 0.3.0 - the answers to the acceptance, read before the closure

**Purpose:** review of the answers, before the acceptor reads them. Verdict ACCEPT or HOLD. The acceptor read `2effa45` and said HOLD with 5 blockers, 8 majors, 3 minors
(`.collab/release-0.3.0/findings.json`, F02-1 to F02-16). The answers are the patch named in this prompt (`2effa45` to the commit checked out
here). The object is these 16 findings and what the answers changed - not the release again.

## The rulings (decided; judge the code against them)

| Finding | Ruling |
|---|---|
| F02-1 key in decoded text | One exact-value scrubber for all DECODED text that leaves the engine or a worker's capture; a published stream line is rewritten when its strings hold the value; when only the joined text holds it, the stream is withheld. |
| F02-2 key in the worker's patch | The same scrubber for what C3 derives from the changes; such a run is marked and `--apply` refuses it. |
| F02-3 second binding | One binding per process; a second acquisition reuses it, creates nothing, and refuses another identity. |
| F02-4 worker label | Exact label and model first; an exact match that is off refuses; a resume checks the route again. |
| F02-5, F02-6 salvage | A withheld turn is not brought back by salvage, partial, retry or substitution; the salvage reads through the handles. |
| F02-7, F02-8 off by endpoint | The effective endpoint is compared, also for an off qwen login entry whose settings name the host. An unreadable host stays exempt, as documented. |
| F02-9, F02-10 init | Before init only an explicit failure; the continuation trusts only the expected id on the accepted init. |
| F02-11 home | Absolute before use; a home inside the reviewed project is refused. |
| F02-12 mark | The ledger's mark of the same generation wins. |
| F02-13 worker's model | The init model is compared; a mismatch fails the run and names both. |
| F02-14 link as destination | Refused at the publish; a link planted between check and rename is replaced, never followed (documented). |
| F02-15 bytes | The promise is narrowed: an empty list or object that stood there before is dropped. |
| F02-16 printed command | Names `--collab-dir`. |

## What to decide

1. Per finding: closed, or not, with file and line. Not closed only with a concrete sequence that still works.
2. Did an answer bring a new defect that makes a promise false, loses or leaks data, or breaks an ordinary run?

A new wish, a hardening beyond the ruling or a defect older than 0.3.0 is a note: it goes into the tech-debt file. No builds, no tests.


## The findings in full

HOLD The combination still permits endpoint values to reach C3 records, changes the directory binding during a run, and allows launches on switched-off routes.

## 1 blocker | Qwen's endpoint scrubber runs before decoding and joining event text. The decoded reply, provider error or worker report can contain the endpoint value again. 
  trigger: A synthetic endpoint turn returns the value in two adjacent assistant text parts and a successful result with no independent answer, or returns an error string with an equivalent JSON escape. The serialized stream contains no contiguous form recognized by KeyScrub. 
  remedy: Apply the endpoint-specific scrubber to decoded fields and the final joined text, including failure, salvage and worker paths. Ensure the public event representation also remains safe after decoding. Withhold output if the transformation cannot be completed.
   - crates/c3/src/engines/qwen.rs:622-681,758-765,2204-2222 : KeyScrub replaces literal, trimmed and serde-escaped forms in serialized bytes. The subsequent turn_result parses that output. Only the runner's stderr, guard and error strings receive an additional direct scrub here.
   - crates/c3/src/engines/qwen.rs:1463-1469,1517-1536,1735-1748,1816-1822 : The parser joins decoded text parts and decodes result and error strings. Those strings supply the reply and failure diagnostics.
   - crates/c3/src/consult/orchestrate/mod.rs:5813,6514-6521 and crates/c3/src/work/attempt.rs:123-125, work/engines.rs:841-847, work/mod.rs:3065 : The consultation preserves the resulting raw reply. Worker capture also scrubs before parsing, and the report writer uses only the generic sanitizer.

## 2 blocker | The C3-generated worker patch can publish the endpoint key's value even when stdout and stderr were scrubbed successfully. 
  trigger: A Qwen endpoint worker produces a tracked text change containing an opaque synthetic endpoint value on a line without a recognizable credential name or vendor prefix. The work run publishes its patch. 
  remedy: Carry the active endpoint scrubber through artifact generation on initial, resumed and self-fix attempts. Scrub or withhold generated patches and other derived textual artifacts containing the value.
   - crates/c3/src/work/mod.rs:1824-1839,1885-1897,3050-3062 : The exact-value scrubber is used by capture.finish. The artifact refresh function receives no endpoint scrubber.
   - crates/c3/src/work/isolate.rs:4394-4425 and crates/c3/src/work/record.rs:1321-1337 : Both isolated and ordinary patch builders read worker-modified file content.
   - crates/c3/src/work/mod.rs:3172-3183,3211-3213 and CHANGELOG.md:31-35,54 : patch.diff receives only the generic pack redactor. The changelog acknowledges that unrecognized standalone values pass that redactor, while promising removal of the worker's endpoint value from its record.

## 3 blocker | A panel member or detached background process can supersede its own original directory handles and write later records into a replacement directory. 
  trigger: On Unix, rename handoffs/ after member_early_accept rewrites the recovery record but before run_live acquires directories again. Leave the old pathname absent. The second acquisition creates a new handoffs/ and registers it under the same name. The equivalent window exists after background-started in a detached consultation. 
  remedy: Acquire the directories once per process and pass the existing binding through dispatch. If a second check is necessary, require identity equality with the first binding and refuse a different directory before registering it.
   - crates/c3/src/consult/orchestrate/member.rs:46-65,174-189 : The member acquires and retains its first handles before the pending write, then reaches a pause and dispatches the same process into the live run.
   - crates/c3/src/consult/orchestrate/mod.rs:4448-4467 and crates/c3/src/consult/detach.rs:1110-1125,1187-1189 : The live member calls run_dirs again. The detached background also holds directories before entering a flow that calls begin_run.
   - crates/c3/src/state_dir.rs:1719,1857-1862,1894 and crates/c3-core/src/run_fs.rs:74-83,139-149 : Missing directories are created during acquisition. Equal-length registered prefixes are resolved in favor of the newest registration ID.
   - crates/c3-cli/tests/run_dirs_swap.rs:279-285,335-346 : The member-started exchange occurs after the second acquisition. A rename leaving a missing or replacement real directory during the earlier pause exercises a different case.

## 4 blocker | A shared worker label allows an explicitly requested or resumed model belonging to a switched-off plan to run through the first active sibling entry. 
  trigger: Give two Qwen login worker entries the same provider label, distinct models and distinct plans. Configure the models on their respective plan hosts. Turn off the second plan, then request its model under the shared label or resume its existing run. 
  remedy: Resolve an exact worker label and model before falling back to an active entry. Reject an inactive exact match. Revalidate the trusted worker route on resume, including its engine and plan, while preserving supported overrides that have no matching roster entry.
   - crates/c3-core/src/roster.rs:1261-1284,254-267 : One label may have multiple models on the same engine, and inactivity is calculated per entry using plan and label.
   - crates/c3/src/work/mod.rs:262-269,296-300,464-478,3784-3787,3899-3911 : Worker selection first filters inactive entries and then matches only the provider. The requested model or trusted resume model is applied afterward.
   - crates/c3/src/work/mod.rs:723-729,1160-1169 and crates/c3-core/src/qwen.rs:632-646,677-686 : Qwen login resolves its actual settings entry from the supplied model. An active sibling can therefore authorize selection of the disabled model's configured route.

## 5 blocker | Orchestration can reconstruct and publish an answer after the Qwen engine has explicitly withheld it because output publication failed. 
  trigger: A zero-read primary causes a read-insist turn. Its valid events and assistant text are published successfully, but writing the scrubbed stderr destination fails. The engine returns a withheld provider failure. The failed re-ask branch then salvages the surviving events into the raw reply. 
  remedy: Propagate an explicit withholding disposition through orchestration and prevent salvage, substitution and retry from reviving that turn. Remove or quarantine partially published output when publication fails.
   - crates/c3/src/engines/qwen.rs:758-779,2215-2222,2371-2422 : Publication writes events first and stderr second. Failure leaves an already written events file in place. withhold clears the reply and returns failure or a stopped outcome without a partial.
   - crates/c3/src/consult/orchestrate/secondary.rs:1817-1898,1915-1920 and crates/c3/src/engines/qwen.rs:2500-2510 : The failed re-ask branch independently salvages the events for provider failures too. qwen_salvage checks the stream guard and text, with no knowledge of the publication refusal.
   - crates/c3/src/consult/orchestrate/mod.rs:6514-6521 and secondary.rs:2003-2023,2068 : A nonempty raw reply is preserved even after failure. Killed-turn partial generation also reconstructs text from the event stream independently of the engine's withholding decision.

## 6 major | Failed Qwen read-insist salvage reads its events by pathname and can lose the actual partial reply or read a different stream after a directory exchange. 
  trigger: During a Qwen read-insist turn on Unix, the held handoffs directory is renamed. The turn records some assistant text and then fails or times out. Its events remain in the held directory while the pathname now names something else. 
  remedy: Use run_fs::read_to_string for this branch or consume the engine's already authorized partial directly. Extend the source check to cover reads that feed subsequent record writes.
   - crates/c3/src/consult/orchestrate/secondary.rs:1870-1889,1915-1919 : Neighboring engines use run_fs::read_to_string. The Qwen branch alone calls std::fs::read_to_string and assigns its salvage to the final raw reply.
   - crates/c3/src/engines/qwen.rs:765,2568-2571 : Qwen's normal public event writer and event reader use run_fs, so the exceptional salvage read can disagree with both.

## 7 major | A direct Qwen endpoint request under an unlisted provider label is never compared with the readable endpoint of an inactive roster plan. 
  trigger: The roster contains an inactive Qwen endpoint entry. A direct Qwen consultation names the same flat-plan endpoint and key variable under a different, unlisted provider label. 
  remedy: Perform the inactive-host comparison using the effective endpoint after resolution and before probing or launching. Preserve the documented active-entry exception.
   - crates/c3/src/consult/orchestrate/mod.rs:2117-2130,2307-2325,2648-2655 : The inactive-route decision precedes direct endpoint construction. Later validation checks billing eligibility without comparing the resolved host to inactive routes.
   - crates/c3/src/providers.rs:3969-3991 : For an unlisted non-Codex provider, off_in_roster supplies an empty host and returns no refusal.
   - crates/c3-core/src/lineage.rs:1110-1118 and crates/c3-core/src/qwen.rs:185-199 : An explicit provider label is accepted and a known plan host passes the direct billing check.

## 8 major | The Codex-config endpoint alias check misses an inactive Qwen login entry even when its model's configured host is readable. 
  trigger: An inactive Qwen login entry has a unique model entry in readable version-4 settings. An unlisted Codex-config provider reaches that same Alibaba plan host. It is considered for consultation or maintenance smoke. 
  remedy: Resolve the inactive login entry's readable model host using the existing Qwen settings visitor and compare normalized hosts. Retain the documented exemption when the host genuinely cannot be determined.
   - crates/c3/src/providers.rs:3992-4003 : An inactive entry without an explicit endpoint is compared through claude::lab_of_host and the engine's native lab.
   - crates/c3-core/src/claude.rs:861-881 and crates/c3/src/roster_tree.rs:104 : The host classifier deliberately returns an empty lab for Alibaba, while the roster tree classifies Qwen as Alibaba.
   - crates/c3-core/src/qwen.rs:217-219,632-646 and crates/c3/src/maintain/smoke.rs:243-249 : Qwen's login reader retains a model-specific host. The Codex smoke candidates depend on the same off_in_roster decision without consulting that host.

## 9 major | A successful result containing an answer can precede init and still be accepted when a valid init arrives later. 
  trigger: A framing consultation emits a successful result carrying answer text, then a valid system/init for the expected session, and exits successfully. 
  remedy: Allow only explicit failure results before init. Latch refusal for any successful or answer-bearing pre-init result in both the live and final stream checks.
   - crates/c3/src/engines/qwen.rs:1084-1087,1147-1160 : The guard intends to allow early authentication or session errors, but exempts every result subtype before init.
   - crates/c3/src/engines/qwen.rs:1428-1433,1517-1528,1788-1822 : The parser retains the early successful result. The outcome requires an init somewhere in the stream and chooses the retained result text.

## 10 major | A timeout continuation can use a session ID that no accepted init event actually identified. 
  trigger: An otherwise valid init omits its session ID or carries an invalid one, a later event supplies the expected session ID, and the process times out with a confirmed kill and no survivors. 
  remedy: Bind conversation trust to a valid expected session ID on the accepted init itself. Reject conflicting session identities across later init events.
   - crates/c3/src/engines/qwen.rs:1391-1396,1408-1433 : The generic parser accepts the first valid session ID from any event and records an init even if its own session ID is invalid.
   - crates/c3/src/engines/qwen.rs:2275-2284 and crates/c3/src/consult/orchestrate/mod.rs:6325-6335 : The candidate condition uses init presence, absence of a guard failure and the aggregate session ID. The orchestrator passes that candidate into continuation.

## 11 major | A relative CODEX_HOME disconnects the reviewer's checked private home from the paths supplied to the Qwen child and can place private raw captures inside the project. 
  trigger: Start C3 from a checkout with a relative CODEX_HOME and use a throwaway review worktree. C3 creates the home relative to its own working directory. Qwen receives the relative home and settings paths after its working directory changes. 
  remedy: Resolve the private home to a stable absolute path before validation, file creation and environment construction. Keep raw endpoint captures outside the reviewed project or explicitly refuse an unsuitable home location.
   - crates/c3/src/providers.rs:3117-3121,3135-3141 and crates/c3/src/engines/qwen.rs:377-385 : The configured home is returned without absolute resolution. qwen_home joins subdirectories and checks their privacy without converting the result to an absolute path.
   - crates/c3/src/engines/qwen.rs:317-338,747-752,2140-2172 : Settings, trusted-folder paths and HOME variables use that spelling. Unscrubbed endpoint stream files are also created below the supplied home.
   - crates/c3/src/consult/orchestrate/mod.rs:1263-1268,5291-5294 and crates/c3/src/engines/subprocess.rs:855-858 : The child working directory is the review worktree when present, which can resolve those relative paths differently.

## 12 major | An interrupted replacement mark leaves status and aggregate counts reporting the old step even though the trusted ledger contains the new mark. 
  trigger: Mark a finished run as_asked, then replace it with corrected. Interrupt after the ledger commit and before the run.json replacement, or cause the second write to fail. Read --status and --record. 
  remedy: Prefer the matching-generation trusted ledger mark whenever it exists, including replacements. Fall back to the public mark for pruned ledger rows and retain the generation mismatch protection.
   - crates/c3/src/work/isolate/mark.rs:140-161 : The ledger receives the new mark first and the public record is written afterward.
   - crates/c3/src/work/isolate/mark.rs:62-71,257-262 : LedgerMarks::fill immediately returns if the public record already has any mark. The existing test explicitly preserves that precedence.
   - crates/c3/src/work/detach.rs:509-512 and crates/c3/src/work/arena.rs:375,416 : Both status and aggregate mark counting use this fallback function.

## 13 major | A Qwen worker can be recorded as successfully completing under the requested model even when its init reports a different model. 
  trigger: The worker CLI silently falls back to another model and returns a successful terminal event with exit code zero. 
  remedy: Add a worker-specific init model check independent of the reviewer's read-only tool and permission checks. Record the observed model and refuse mismatched attribution on every attempt.
   - crates/c3/src/work/engines.rs:919-923,1285-1294 : The worker reader supplies no expected model. Worker success checks completion and error fields without comparing the reported model.
   - crates/c3/src/work/mod.rs:2936-2952,3407-3414 : A successful terminal event plus exit zero becomes done, and the record stores the preflight model.
   - crates/c3/src/engines/fixtures/qwen_fallback.events.jsonl:1,4 : The repository already contains a fallback transcript with a reported model and a successful terminal result.

## 14 minor | Atomic replacement can remove a pre-existing symbolic-link destination instead of refusing the linked file as promised. 
  trigger: On Unix, the next numbered reply.json destination is already a symbolic link. Number allocation ignores it because it is not a regular file. A successful consultation publishes the raw reply there. 
  remedy: Check the destination leaf through the held parent before atomic replacement and reject link or reparse-point destinations. Keep the existing no-follow parent handling.
   - crates/c3-core/src/run_fs.rs:567-576 and crates/c3-core/src/store.rs:880-895 : The directory listing uses the entry's own type and number allocation skips nonregular entries.
   - crates/c3/src/consult/orchestrate/mod.rs:2915-2918,6514-6521 and crates/c3-core/src/store.rs:598-623 : The raw reply is published through a temporary file followed by run_fs::rename.
   - crates/c3-core/src/run_fs.rs:263-283,426-431 : The rename operation resolves parent handles and forwards the leaf names to rename without checking the destination leaf for a link.
   - Unix rename replacement semantics : Replacing the destination link removes that directory entry while leaving its target untouched. This contradicts the documented refusal behavior.

## 15 minor | The roster off/on transformation does not restore the original bytes for all valid rosters. 
  trigger: Start with a valid roster containing an explicitly empty ext.c3.inactive array. Switch a label off with a reason, then switch it on. The original empty array disappears, and empty parent objects may disappear too. 
  remedy: Preserve enough original structure to restore pre-existing empty containers and edit only the affected metadata spans, or narrow the byte-preservation promise to the formats actually supported.
   - crates/c3-core/src/roster.rs:1413-1428 : An empty inactive array passes validation.
   - crates/c3/src/roster_tree.rs:985-1006,1041-1064,1075-1090 : The presence of the constructed metadata record controls removal of the last inactive list member. The code cannot distinguish a previously existing empty array from an array it introduced. It prunes empty parents and serializes metadata compactly.

## 16 minor | The suggested noninteractive resend command omits a custom --collab-dir and can therefore construct a different payload from the one whose code it prints. 
  trigger: Preview a suggestion using a custom collaboration directory with a different latest consultation summary from the default directory. Follow the generated resend command with the same text and printed code. 
  remedy: Carry the original --collab-dir into the generated resend command when it affects selection, with appropriate argument quoting.
   - crates/c3/src/cli/telemetry.rs:40-43,246,277-279,292-302 : The preview reads the configured collaboration directory. The generated command includes the kind, code and text source but omits the directory.
   - crates/c3/src/telemetry/mod.rs:626-631 and crates/c3/src/telemetry/complaint.rs:107-121 : The directory determines context.last_run, and the serialized context contributes to the confirmation code.
