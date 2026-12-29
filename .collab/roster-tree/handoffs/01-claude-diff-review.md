# Diff review: the roster as a tree, and a switch

Object: the diff of commit 8ed67f7 (checked out here) against 71a945f. What is promised is the entry `[Unreleased]` of
CHANGELOG.md and the ruling below (R1-R7 with A1-A5). The ruling is decided; a wish outside it is a note at most.

Please check:
1. "Off" is off for every launcher: single consult, panel (planned and queued members), stand-ins, light seat, detached
   resume, `c3 work` (all forms), the maintain smoke, the draw, a manual `--provider/--model`, MCP. Find a way that still
   starts something switched off, or a thing switched on that is refused by mistake.
2. Writing the roster: unknown keys, comments, order and formatting kept; two writers at once; a failed write leaves the
   old file; `off` then `on` gives back the same file.
3. The view tells the truth: native against fallback, stand-ins, sign-in unknown, a roster that does not load, an empty
   roster, an entry that is `inactive` from older versions.
4. Text from a vendor or from the roster that reaches a terminal or a coordinator's context: control characters, length,
   text shaped like an instruction.
5. The session start: length, no network, no failure that disturbs the session.
6. Old rosters and old commands work as before.

Give per finding: file and line, a concrete sequence that shows it, the smallest fix. Style is not wanted. HOLD only for
a defect that makes a promise false or breaks an ordinary use. Do not run builds or tests, and do not touch the real
roster under ~/.codex: the machine is shared and the author ran the tests.

---

# Route tree: ruling of the coordinator after the council (2026-12-27)

Read when written: Kimi K3.1 Pro, Kimi K3.2 Flash, Muse Spark 1.3 Contributor, Mistral Large 4, Mistral 5 Flash (all ADVISE).
Then GLM-5.4 and Astra (both ADVISE; amendments at the end). MiMo failed (quota), and because it was a required member the panel
stopped before Qwen 4 Max and Fable started; Grok, Gemini and MiniMax had no quota. Seven replies, five labs.

IN 0.3.0
- R1 (P2) `c3 roster`: a view over the flat roster file. Positions never change, no second store.
  `c3 roster` = lab -> native route -> fallback routes, counts, one summary line of what is off; `c3 roster <lab>` expands.
- R2 `c3 roster off --plan <p> | --label <l> --why "<text>"`, `on` likewise. A bare item is accepted when it is only one of both.
  Unknown item: refused. `ext.c3.inactive` STAYS an array of strings (an older c3 refuses the whole roster otherwise);
  date and reason go to the sibling key `ext.c3.inactive_meta`. Written with a check against the read basis, backup kept.
- R3 the session start says in one short part what is off (names, count), so that a restarted model knows something was there.
- R4 (P4) native first = the existing `ext.c3.stands_in_for`, no new predicate. Fix: a primary that is INACTIVE releases its
  stand-ins; one kept out by policy (reserve, on request, coordinator's lab) still does not.
- R5 (P3) `c3 roster` also reports: engines installed and signed in without an entry; models a plan's list declares that no entry
  covers (from what `c3 maintain` already collects - no second prober, no network in this view); plans whose recorded failures say
  "no access / not paid", with the `off` command to run. It changes nothing. A source it cannot read is called unknown.
- R6 (P1) `c3 doctor` warns when a codex or claude route to another lab's models carries the bare lab name. No rename by C3.
- R7 (P5, small part) `initialize` answers only revisions the server really speaks (else its own latest), and sends short instructions.

AFTER 0.3.0: `c3 roster add`; MCP revision 2026-07-28 in full (`server/discover` with per-request `_meta`, `resultType`, `ttlMs`,
`cacheScope` - half of it is worse than none); session overlays; a reviewer that stops with a question and is resumed.
NOT PLANNED: A2A transport, agent cards, a server-side tool router. A2A stays a vocabulary; the work board is the simple tier.

Named honestly: the operator's "the orchestrator pulls it into the tree" is met as report + a command the coordinator runs.

## Amendments after GLM-5.4 and Astra (17:50)
- A1 (Astra) An item that is off is off for EVERY launcher: also `c3 maintain` (smoke tests, model collection) and `c3 work` with
  its recommendation, and a provider of the Codex config that shares the plan. Test: a disabled plan is never chosen for a smoke.
- A2 (Astra, GLM) The report never infers a cancellation from a timeout, a 401 or a 429 alone; it repeats the recorded words of the
  vendor ("no access", "balance spent") with their date and leaves the decision open.
- A3 (GLM) The view marks per native route: installed / signed in / unknown; a skipped stand-in never says "it runs when #N is out"
  while #N is off.
- A4 (GLM) A board question (`INPUT_REQUIRED`) that is dropped at the cap is named in the run's status. Small; only if cheap.
- A5 The compared candidates include entries that are off, so that nothing switched off is reported as new.
