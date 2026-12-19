# Handoff 24 - GLM (zcode): crate-review-zai

Date: 2026-12-19 17:14 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.4.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.4).
Preflight: ok: signed in (env ZAI_API_KEY set).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 111f92c1-b526-4423-807b-5c4af183c6a7.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-7b58d3c0ac854188b441160b0052707a.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-281965674f51478a98548a02a423cafb` of HEAD 43853532759c6922bd801bdce5cb4e8cdfcafe55 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `sess_c0de9c86-8794-4276-9741-f64164ece4bb` (source: events).
Brief: `.collab/votes-b/handoffs/23-claude-crate-decision.md` (sha256 bd69a402c99e). Reviewed: 4385353 + uncommitted, base 43853532759c6922bd801bdce5cb4e8cdfcafe55, tree sha256 c1832a81fb54, 1 changed files.
WARNING: the main working tree changed during the review (fingerprint before/after differ); the reviewer read its throwaway worktree, not the live tree.
Bridge outcome: usable reply. Wall time: 1297.9 s. Tokens: in 3961940 (cached 3729024), out 60202, reasoning 0.
Engine turns: 1.
Warnings: the main working tree changed during the run (1 file: crates/c3-votes/SENTENCES.md) - the reviewer ran in a throwaway worktree, the change is not the reviewer's.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every sentence of sections 6-7 I could trace holds in the crate's production code on my own reading, with no class C and no class M input found; R2 and R4 stand, R3 is a note, and what remains is documentation drift and vectors to add. Findings: 0 blocker, 0 major, 2 minor, 3 note (F24-1..F24-5, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/24-zcode-crate-review-zai.reply.json`.
Raw event stream: `handoffs/24-zcode-crate-review-zai.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** No C, no M, no D; four minor notes (section 3) and one on R3, none in the crate's logic.

## 1. Does the crate keep sections 6-7?

Yes, on my own reading of every production line of `src/` against the text:

- `merge.rs:122-162` is step 2 term for term; `join` (`24-36`) is the ⊔ table; `answer` (`98-108`) is step 3; "more than 1024" is `>` (`143`).
- `hub.rs`: H1-H6 at `283`, `338`, `371`, `438`, `468`, `514`; both caps (`301`, `314`); the month kept for a stored case (`321`). `hub_step` (`235`) orders (E3) removal, payload `400`, (E4) `404`, row - R2.
- `request.rs:179-214`: 413, envelope `400`, hex and verify `401`, payload and rules `400`; names compared after decoding (`238-244`).
- `payload.rs`: strict templates, every rule of form 1 (`234-280`, `762-787`), accepted bytes re-encode to themselves (`579`), so `==` of outcomes is byte equality.
- `answer.rs`: `confirmed` (`269`), R4 integers (`246`, `379`), the table (`349`). `json.rs`: RFC 8259 only, lone surrogates refused (R1), iterative. No `unwrap` or `expect` outside test modules.

Traced by hand: link, expiry, `link_status`; `link(x)` then `link(y)`; `unlink`; H6; `forget` in each state; a run-out attempt under `400`, `403`, `404`, `409`. No sentence breaks.

## 2. The three rulings

- **R2**: same ruling. (E3) removes at the voter's next verified request, "also when the request is then refused"; a `404` is handled and refused, and only a dead value is freed.
- **R3** (finding #5): I would rule otherwise, as a note, not a D - nothing is fixed for good (`until` is not on the wire; an attempt lives 600 s). Sentence: "A code is in time at 600 whole seconds, the second it was issued and the 599 after; `until` = issued + 599, so a repeated `link` in time never answers below `expires_in: 1`." As ruled, one second per attempt gets a `200` no client can confirm. One line (`hub.rs:421`), three vectors.
- **R4**: same ruling.

## 3. Findings

1. `SENTENCES.md:42` names `HubResult::NeedCode` (the code has `DrawAgain`, `hub.rs:195`); `:60` says H4 at `until` is `gone` and H6 "no such code" - the opposite of R3, of its own line 129 and of the tests it cites (`hub_rows.rs:469`, `538-541`).
2. The known limit is concrete: the explorer's `free_codes` (`votes_model.rs:4694-4700`) frees a value once it has run out while its attempt is still stored (draft 7's G2 wording, gone from the frozen text). The crate is right (`hub.rs:363-367`; vector `hub-r6-redraw-run-out-stored`). The GitHub searches over-approximate the crate there.
3. `free` (`hub.rs:363-368`) fails open on an inconsistent index: `held_by == Some(me)` with an in-time account holding another code issues the value. Unreachable with a consistent hub; `Some(_) => expired == Some(code)` fails closed.
4. `Player::new`'s doc (`payload.rs:146-148`) says it refuses a unit in both `lost` and `lower`; `check_structure` (`265`) does, not it (`156-161`). Values stay valid.

## 4. For the vectors

- `held_by: None` while the voter's own in-time account holds the candidate: `DrawAgain` (`hub.rs:365`).
- `link` of an unknown voter, `new_voters_full`, no account secret: `404`, not `429`.
- A 20-digit rules number with a leading zero: `400`.
- Repeated `link` at `until-1`, `until`, `until+1`: `1`, `0`, then a new code.

## 5. Not read, not run

No shell: test counts, clippy, fmt and the 436 vectors are the brief's. Not read: the other five vector files; `hub.json` beyond two vectors; `tests/mutations.rs`; most of `tests/vectors.rs` and `votes_model.rs`; `tools/vectors.py`; `state.md` 1-40.

## Requested checks

- **RC1** (finding #2), worktree, workspace-write, about 2 min: make `free_codes` (`tests/votes_model.rs:4696`) count an expired-but-stored attempt as holding its value (drop `!h.expired` there only); run `CARGO_PROFILE_TEST_OPT_LEVEL=2 cargo test -p c3-votes --test votes_model -j 1 -- --ignored`. Settles whether the two GitHub searches still find nothing under the frozen-text rule; record the new state counts.

---

### Findings

- **F24-1** [minor] `crates/c3-votes/SENTENCES.md:42`, `crates/c3-votes/SENTENCES.md:60` - SENTENCES.md is stale against the code and ruling R3: line 42 names `HubResult::NeedCode`, which does not exist (the variant is `DrawAgain`, hub.rs:195); line 60 says H4 answers `gone` at `until` and H6 'no such code' at `until`, the opposite of R3, of line 129 of the same file, of the tests it cites (hub_rows.rs:469 and 538-541) and of the vectors hub-expiry-boundary and hub-h6-at-until. Trigger: Anyone auditing coverage through the sentence map reads that the crate refuses at `until`. Evidence: read-code: NeedCode is named on line 42; line 60 says 'at until: gone' and 'at until: no such code'; line 129 states R3 (pending and confirms at until).; read-code: enum HubResult { Step, DrawAgain }; the test asserts LinkState::Pending at now == until and H6Answer::Confirmed at now == until (the holder's until is NOW + 1, the call is at NOW + 1). Verify: grep -n 'NeedCode' and 'at `until`' in crates/c3-votes/SENTENCES.md and compare each cell with tests/hub_rows.rs. Remedy: Write DrawAgain for NeedCode on line 42; on line 60 write that at `until` link_status says pending and H6 confirms (R3), run out at until + 1.
- **F24-2** [minor] `crates/c3-votes/tests/votes_model.rs:4696` - The explorer's own GitHub rows free a code value as soon as its attempt has run out, even while the attempt is still stored (free_codes relies on pending_in_time, which requires !expired). The frozen text frees a value only 'once no stored attempt holds it', and the crate blocks it (free(), held_by 'run out or not'). The GitHub searches therefore over-approximate the crate's rows on this axis, and the known limit (no refinement check of the crate's rows against the model) is a real gap. Trigger: A run-out attempt still stored (its voter made no verified request, the sweep has not run) while another voter's link draws that value. Evidence: read-code: pending_in_time(h, c) is LIVE && PENDING && !h.expired && h.code == c; free_codes keeps every value no voter is pending_in_time for; the comment cites G2 'gone when the code is ... run out'.; read-code: The frozen G2 has no such words; (E3) keeps a run-out attempt stored until the voter's next verified request or the sweep.; read-code: held_by is documented 'run out or not'; free() answers false for Some(other); the vector expects EFGH-6789 to be drawn after ABCD-2345, held by a voter whose attempt ran out at 1797336600 and is still stored at 1797336700. Verify: RC1. Remedy: Make the model's free-value rule the frozen text's (a stored attempt holds its value, run out or not), re-run the two GitHub searches, record the new state counts, then do the refinement check of the crate's rows.
- **F24-3** [note] `crates/c3-votes/src/hub.rs:366` - free() fails open on an inconsistent held-code index: with held_by == Some(me) and an account that is pending, in time, with another code, the candidate is issued. With a consistent hub the state is unreachable (the voter's only stored attempt is its account's); if the index were right, the hub would issue a value it still holds. Trigger: A hub whose held-code index disagrees with the voter record passed in the same step. Evidence: read-code: Some(holder) => holder == me && account.pending_code() != Some(candidate.code). Verify: Call hub_step with a link for a voter Live { Pending { nonce n1, code c1, until in the future } } and a candidate { code c2, held_by: Some(me) }: the Step has issued == Some(c2). Remedy: Some(_) => expired == Some(candidate.code): the only way a held value is free in this step is the (E3) removal of that very code.
- **F24-4** [note] `crates/c3-votes/src/payload.rs:146` - Player::new's doc says a unit in both lost and lower is refused there; the function checks only duplicates inside one list. Outcome::check_structure makes that check and every constructor goes through it, so values stay valid by construction; only the doc is wrong. Trigger: A reader who relies on Player::new alone for that rule. Evidence: read-code: Player::new sorts each list and refuses equal neighbours inside a list; LostAndLower is returned only in check_structure, which Outcome::new and decode_case call. Verify: Player::new("aa", vec![], vec![1], vec![1]) returns Ok(Player). Remedy: Move the sentence to Outcome::new's doc, or add the check to Player::new.
- **F24-5** [note] `crates/c3-votes/src/hub.rs:206`, `crates/c3-votes/src/hub.rs:421`, `.collab/votes-b/state.md:73` - R3 (in time while now <= until, until = issued + 600) leaves exactly one second per attempt at which a repeated link is in time with expires_in 0, an answer the client by definition does not confirm. I would rule otherwise: until = issued + 599 (600 whole seconds), under which every in-time repeated link answers expires_in of at least 1 and no sentence of sections 6-7 is contradicted. Not classed D: until is not on the wire and an attempt lives 600 seconds, so nothing is fixed for good. The crate implements R3 as ruled. Trigger: A repeated link with the same nonce at now == until. Evidence: read-code: in_time is now <= until; left = until - now, so 0 at until; confirmed() refuses expires_in outside 1..=600; a new code gets until = now + 600.; read-code: 'expires_in (an integer from 1 to 600: seconds left)'; 'It is in time for 600 seconds.'; R3 stands with its cost named, and the alternatives considered there contradict a sentence - issued + 599 was not among them. Verify: A closure-pass decision, not a check: read the four sentences with until = issued + 599 and confirm none is contradicted. Remedy: Sentence for the closure pass: 'A code is in time at 600 whole seconds, the second it was issued and the 599 after; until = issued + 599, so a repeated link in time never answers below expires_in: 1.' Then hub.rs:421 adds lifetime - 1 and the vectors hub-r3-at-until, hub-expiry-boundary and hub-h6-at-until move by one second.

### Prior findings

_(none)_

## Verdict: ACCEPT

Every sentence of sections 6-7 I could trace holds in the crate's production code on my own reading, with no class C and no class M input found; R2 and R4 stand, R3 is a note, and what remains is documentation drift and vectors to add.

### Blockers

_(none)_

### Unproven scenarios

- Nothing was run (no shell): the test counts, clippy and fmt results, the 436 vectors passing and the explorer's state counts are the brief's, not mine.
- Not read: vectors/requests.json, answers.json, merge.json, base.json, ledger.json; hub.json beyond its vector names and two vectors (hub-expiry-boundary, hub-r6-redraw-run-out-stored); tests/mutations.rs; tests/vectors.rs lines 1-499 and 785-end; tests/votes_model.rs outside lines 1370-1560 and 4674-4840; .collab/votes-b/tools/vectors.py; .collab/votes-b/state.md lines 1-40.
- The hub's obligations around the crate (a strict verifier that refuses weak keys, calling hub_step for every verified request including refusals after the signature, a fresh held_by per DrawAgain and a bounded draw loop, the daily sweep, H6 inside the holder's step with the re-read record) are outside the object and unpinned.
- The explorer's rows and the crate's rows agree only where hub.json says so; no refinement check was possible read-only.

### First-run checklist (observable)

- [ ] A request whose signature verifies only non-strictly, or whose key is weak, is answered 401 with the word bad_signature - proves the hub injected a strict verifier.
- [ ] A verified request refused after the signature (payload 400, E4 404, case-cap 403) from a voter with a run-out attempt returns Step.expired = Some, and the stored voter then shows account none.
- [ ] A per-address 429 is answered before check_request runs, and the hub state is identical before and after it.
- [ ] Every DrawAgain is followed by a new held_by lookup, the draw loop ends, and no 500 answer with the word internal ever leaves the hub.
- [ ] The sweep log shows remove_run_out applied to every live voter at least once a day.
- [ ] An H6 confirmation is applied inside the holder's step and stores exactly the voter h6_confirm returned.
