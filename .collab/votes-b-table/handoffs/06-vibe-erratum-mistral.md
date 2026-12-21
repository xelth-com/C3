# Handoff 06 - Mistral Vibe (vibe): erratum-mistral

Date: 2026-12-21 05:46 local. Author: Mistral Vibe (vibe) (model mistral-5-flash, effort max), vibe 3.2.7.
Reviewer: mistral :: mistral-5-flash [vibe] (provider from roster, model from roster; engine vibe (C:\users\dmytro\.local\bin\vibe.exe); provider fingerprint db3eb348e7b4; harness vibe 3.2.7).
Preflight: ok: signed in (~/.vibe/auth_mechanism.json) - Mistral Vibe plan.
Effort: max sent (requested max, mapping native, by -NativeEffort, sent verbatim; not confirmed by the provider). Consultation id: 6df80bfd-4104-4770-817e-66831e82a718.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `vibe --prompt-file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-051fa6b248174a68879031861d7c5373.txt --output streaming --approval-policy ask --enabled-tools read_file --model mistral-5-flash --thinking max` (prompt from a file: --prompt-file).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-d5fc518706f344548e73fd3bc5ecedf3` of HEAD 1e5817413559b534a3472615edfab8e37213e30c (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage mistral :: mistral-5-flash in this task's ledger; other lineage(s): meta :: muse-spark-1.3-contributor [muse], zai :: GLM-5.4 [zcode]). Result thread: `020efc94-daf6-7c6a-fc9f-aaa4e0c49611` (source: events).
Brief: `.collab/votes-b-table/handoffs/04-claude-erratum.md` (sha256 2678e066d108). Reviewed: 1e58174, base 1e5817413559b534a3472615edfab8e37213e30c, tree sha256 03d062064ab9, 0 changed files.
Bridge outcome: usable reply. Wall time: 838.3 s. Tokens: in 1252758 (cached 1156096), out 94150, reasoning 0.
Engine turns: 1.
Timeout: 1800 s (-TimeoutSec); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - All 14 findings of handoff 53 are closed and no changed section-7 line was found false, but the erratum's new list still tries only the last line of refs.ndjson while its new way out leaves earlier lines' proof destroyable and its new property I ambiguous and unverifiable for multi-line files (one major finding with a case), so the erratum is not clean. Findings: 0 blocker, 1 major, 0 minor, 0 note (F06-1, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/06-vibe-erratum-mistral.reply.json`.
Raw event stream: `handoffs/06-vibe-erratum-mistral.events.jsonl`.
Verbatim reply follows.

---

# Erratum review: does the erratum itself bring a new error?

## (1) A state where the list, its order, or the way out does harm — one case

The list tries only the last line of `refs.ndjson`. P is `r, of the last line that gives one` (deletion.md:16); the list is `that of a pending R; the typed one; that of P` (deletion.md:29) — earlier lines of the file are never tried. The way out (deletion.md:87-88) fires when every listed reference was answered unknown, and the cleanup removes P as a whole file (deletion.md:95).

Case: `refs.ndjson` holds lines (X,1) and (X,2) — two delivered complaints (deletion.md:21,104); the intake still holds complaint (X,1) while (X,2) has died (`a reference that died`, deletion.md:87; section 6 requires `two references each held or not`, deletion.md:110). R absent, S names X. `c3 forget-me --local`, no typed reference: the list is [(X,2)]; its DELETE gets a whole 404 `ok:false` naming `public_ref` (unknown); after the last, the way out fires (--local, no typed, all unknown) and the cleanup removes Q, the whole `refs.ndjson` — line (X,1) with it — then S and the record; exit 3. The intake still holds (X,1); its only local proof is destroyed; no later command can delete it.

The erratum's new property I (deletion.md:122) does not catch this. Read over the view values, `a reference R or P had` excludes earlier lines (P's value was (X,2)), so I holds vacuously while proof is destroyed; read over the file (section 1 names P as `refs.ndjson`), the prescribed way out violates I. The model cannot decide which: P is single-valued (deletion_model.py:9), the list is built from that one value (deletion_model.py:38), and the I-check sees only `v_ref(w.R)` and `refs_of(w.P)` (deletion_model.py:285-287) — the 6470-state search proves nothing about multi-line files. Caveat: the whole-file removal predates the erratum (draft 4's way out also removed P, F53-1); what is new is that the list still omits earlier lines and property I claims proof preservation without covering them.

## (2) One of the 14 findings not closed — none

All 14 are closed in the frozen text: F53-1 (P unread and none typed now refuses at row 5, deletion.md:30-31,43; `telemetry --forget` with R pending now counts P, deletion.md:29-30); F53-2 (record-first order, deletion.md:29; model line 38); F53-3 (no-exit, deletion.md:62-63; A's parenthetical, deletion.md:111); F53-4 (H's conditions, deletion.md:120-121); F53-5 (del-5 rescoped, deletion.md:149); F53-6 (del-1 why `at the first look … under the locks`, deletion.md:142); F53-7 (way out in the same run, deletion.md:87-88; hint reworded, deletion.md:177-178); F53-8 (hint scoped to `events and complaints`, deletion.md:176 — true in the page's vocabulary, DELETE retries and C5 being neither); F53-9 (forget-4 `this step`, deletion.md:158); F53-10 (del-1 why `the lock … could not be taken`, deletion.md:143); F53-11 (`it cannot be written: refused`, deletion.md:77); F53-12 (silent: `a message queued`, deletion.md:135); F53-13 (send-7, deletion.md:167-168); F53-14 (send-1 `when its forget was tried`, deletion.md:164-165; forget-4 `it was not the retiring one any more`, deletion.md:158-159).

## (3) A changed line that can be false — none among the section 7 lines; the added property I

del-1, del-2, del-5, forget-4, send-1, send-7, the hints, the silent list and the no-exit were each walked against their trigger states; no false case found (del-5's `found no reference` is reachable only for forget-me row 10, where P was read and gave none). The added property I (deletion.md:122) can be false under the file reading — the same case as (1).

## Requested checks

- RC1 (finding #1): in `.collab/votes-b/tools`, extend the model's P to a list of lines (or add the world: P lines (X,1),(X,2), intake holding (X,1) only, R absent, S=X) and re-run `python -X utf8 deletion_model.py` — read-only, about a minute; observe whether property I fails or the state is unrepresentable.
- RC2 (finding #1): once the code exists, run `c3 forget-me --local` in a scratch home whose `refs.ndjson` holds (X,1),(X,2) with the intake holding only (X,1) — workspace-write, scratch home only; observe whether `refs.ndjson` and line (X,1) survive.
- RC3: `python -X utf8 deletion_model.py` in `.collab/votes-b/tools` — read-only, about a minute; confirm the printed search line with 6470 states and A-I hold and all twelve spoils found (I had no shell in this consultation).
- RC4: read the deployed intake's DELETE handler or fixtures — read-only; quote whether a 400 `ok:false` naming `public_ref` can answer a reference the intake holds (the erratum widened unknown from 404 to `404 or 400`, deletion.md:81-82; handoff 52 decided only the 404 behavior).

---

### Findings

- **F06-1** [major] `.collab/votes-b/deletion.md:16`, `.collab/votes-b/deletion.md:29`, `.collab/votes-b/deletion.md:87`, `.collab/votes-b/deletion.md:95`, `.collab/votes-b/deletion.md:122`, `.collab/votes-b/tools/deletion_model.py:9`, `.collab/votes-b/tools/deletion_model.py:38`, `.collab/votes-b/tools/deletion_model.py:285` - The erratum's list of references tries only the last line of refs.ndjson (P is `r, of the last line that gives one`), and the new way out — reachable in the same run, no longer needing a record in the view — fires when every listed reference was answered unknown; the cleanup then removes refs.ndjson as a whole file. In a file holding two lines of X whose last reference has died while an earlier one is still held by the intake, `forget-me --local` destroys the earlier line's proof of a live complaint. The erratum's new property I neither covers this (worded over the single-valued view values, where it holds vacuously) nor is safe under the file reading of `P had` (where the prescribed way out violates it), and the model's single-valued P makes the state unrepresentable, so the 6470-state search cannot prove I for multi-line files. The whole-file removal mechanism predates the erratum; what is new is the list still omitting earlier lines and property I claiming proof preservation without covering them. Trigger: refs.ndjson holds lines (X,1) and (X,2); the intake holds complaint (X,1) but (X,2) has died; R absent, S names X; the user runs `c3 forget-me --local` with no typed reference. The list is [(X,2)]; its DELETE is answered with a whole 404 ok:false naming public_ref (unknown); after the last reference the way out fires (--local, no typed, all unknown) and the cleanup removes Q, the whole refs.ndjson, S and the record, exit 3 — while the intake still holds (X,1) and no property A-I trips. Evidence: read-code: P is `r, of the last line that gives one`; `damaged (lines, and none gives a public_ref)` shows the file can hold several lines.; read-code: The references tried are `that of a pending R; the typed one; that of P` — earlier lines of the file are not in the list.; read-code: The way out needs only --local, no typed reference and unknown for every reference; no record in the view is required; it writes cleaning and runs the cleanup, ending with 3.; read-code: Cleanup step 3 removes P as a whole file (`then P`), earlier lines with it.; read-code: Property I (new in this erratum): `While the intake holds a complaint of X whose reference R or P had when a remote plan began, R or P has such a reference` — ambiguous between the view value and the file.; read-code: Section 6 requires the search to cover `two references each held or not`, i.e. each reference of an instance held or not independently.; read-code: The model's P is a single reference; the list is built from that one value (out = [own, q.typed, v.P ...]); the I-check's knew set is drawn only from v_ref(w.R) and refs_of(w.P) — multi-line files are unrepresentable, so the search cannot prove I for them.; inferred: list=[(X,2)] -> row 7 remote -> DELETE (X,2) unknown -> after the last the way out -> cleanup removes refs.ndjson; no property A-I trips (I is vacuous under the view reading).; read-code: The same whole-file removal existed in draft 4 (the way out `removes R, Q, P and S`); the mechanism predates the erratum — what is new is the list still omitting earlier lines and property I claiming proof preservation. Verify: Extend the model's P to a list of lines (or add the world: P lines (X,1),(X,2), intake refs {(X,1)}, R absent, S=X) and re-run the search; then, once the code exists, run `c3 forget-me --local` in a scratch home with that refs.ndjson and observe whether the file and line (X,1) survive. Remedy: One numbered ruling at the end of the page: either word property I over the file (every line of refs.ndjson that gives a reference) and make the list try each line of P in turn, or scope the way out to a refs.ndjson whose every reference-giving line was tried and answered unknown (otherwise exit 3, record stays); extend the model's P to lines so the search covers the state.

### Prior findings

_(none)_

## Verdict: HOLD

All 14 findings of handoff 53 are closed and no changed section-7 line was found false, but the erratum's new list still tries only the last line of refs.ndjson while its new way out leaves earlier lines' proof destroyable and its new property I ambiguous and unverifiable for multi-line files (one major finding with a case), so the erratum is not clean.

### Blockers

_(none)_

### Unproven scenarios

- No shell in this consultation: I could not run `git diff 5d25b10 -- .collab/votes-b/deletion.md`; draft 4's exact wording was reconstructed from handoff 53's quotes, the brief's change list and state.md, so every changed-line judgment rests on that reconstruction.
- Whether the deployed intake can answer a reference it holds with a 400 ok:false naming public_ref — the erratum widened unknown from 404 to `404 or 400` (deletion.md:81-82) while handoff 52 decided only the 404 behavior; if it can, the way out can fire while the complaint is held.
- Whether references die individually at the intake while an earlier reference of the same instance stays held — finding #1's state needs individual death (`a reference that died`, deletion.md:87); wholesale per-instance death would make it unreachable.
- Whether real refs.ndjson files hold more than one reference line of one instance (two delivered complaints).
- F53-8 residual: hint 1 (deletion.md:176) is true in the page's vocabulary, but a reader taking it as `sends nothing at all` would still be misled while DELETE retries and C5 go out under a record.

### First-run checklist (observable)

- [ ] Run `python -X utf8 deletion_model.py` in .collab/votes-b/tools: before the page's search claims are believed, the output must show the search line with 6470 states and A-I hold, then each of the twelve planted spoils reported found, with exit code 0.
- [ ] crates/c3/tests/deletion_table.json must exist and be regenerated from the model (--vectors); spot-check rows for row 5 (references untold), row 7 with two references in the order record-typed-stored, and the way-out why.
- [ ] On the first real `c3 forget-me` run of the code written from the page, the question must list every reference the plan will try (record, typed, stored) before any DELETE is sent, and a refused plan must exit 1.
