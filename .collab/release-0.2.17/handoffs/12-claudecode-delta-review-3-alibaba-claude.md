# Handoff 12 - Claude (claude): delta-review-3-alibaba-claude

Date: 2026-12-09 09:59 local. Author: Claude (claude) (model qwen4-max, effort high), claude-cli 2.1.340.
Reviewer: alibaba-claude :: qwen4-max [claude] (provider from roster, model from roster; engine claude (C:\users\dmytro\.local\bin\claude.exe), endpoint https://token-plan.ap-southeast-1.maas.aliyuncs.com/apps/anthropic (token from env ALIBABA_API_KEY); provider fingerprint 062ad8f461b5; harness claude-cli 2.1.340).
Preflight: ok: env ALIBABA_API_KEY set.
Effort: high sent (requested high, mapping claude-v1, by caps-v1: engine:claude, any model; not confirmed by the provider). Consultation id: 6813b631-6dcb-465d-ad28-7b3bd45fb463.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `claude -p --output-format stream-json --verbose --restricted --strict-mcp-config --disable-slash-commands --tools Read,Grep,Glob --permission-mode dontAsk --model qwen4-max --effort high --json-schema "{"$schema":"http://json-schema.org/draft-07/schema#","title":"codex-consult reply v1","type":"object","additionalProperties":false,"required":["schema_version","verdict","verdict_reason","reply_markdown","findings","prior_findings","unproven","first_run_checklist"],"properties":{"schema_version":{"type":"string","enum":["1"]},"verdict":{"type":"string","enum":["ACCEPT","HOLD","REJECT","ADVISE"]},"verdict_reason":{"type":"string"},"reply_markdown":{"type":"string"},"findings":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["severity","locations","claim","trigger","evidence","verification","remedy","supersedes"],"properties":{"severity":{"type":"string","enum":["blocker","major","minor","note"]},"locations":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["path","line"],"properties":{"path":{"type":"string"},"line":{"type":["integer","null"]}}}},"claim":{"type":"string"},"trigger":{"type":"string"},"evidence":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["kind","reference","observation"],"properties":{"kind":{"type":"string","enum":["read-code","ran-command","inferred","assumed"]},"reference":{"type":"string"},"observation":{"type":"string"}}}},"verification":{"type":"string"},"remedy":{"type":"string"},"supersedes":{"type":"array","items":{"type":"string"}}}}},"prior_findings":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["id","status","note"],"properties":{"id":{"type":"string"},"status":{"type":"string","enum":["fixed","still-open","not-checked","unknown-id"]},"note":{"type":"string"}}}},"unproven":{"type":"array","items":{"type":"string"}},"first_run_checklist":{"type":"array","items":{"type":"string"}}}}" --session-id 6557f949-739b-4e78-8612-ac1e70b0238e` (prompt on stdin).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-a996af2cc68643a7855ba3a14f25b64f` of HEAD e49050bee5b5f27bf805b190ddfc9afa34b579f7 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `6557f949-739b-4e78-8612-ac1e70b0238e` (source: events).
Brief: `.collab/release-0.2.17/handoffs/10-claude-delta-review-3.md` (sha256 a850439dcc43). Reviewed: e49050b, base e49050bee5b5f27bf805b190ddfc9afa34b579f7, tree sha256 2200eb0ae51d, 0 changed files.
Bridge outcome: usable reply. Wall time: 396.4 s. Tokens: in 1549897 (cached 1460725), out 24099, reasoning 0.
Engine turns: 1 (claude -p, auth endpoint; model qwen4-max; init tools Glob, Grep, Read, StructuredOutput; permission denials 0).
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - Every mimo launch now goes through the engine under the home lock after private_home_ready and clear_leftover_sign_in, the parser refuses repeated names without materialising credentials, and the F08-3 post-check closes the adoption gap; remaining residuals are the documented Known limits, with only a cosmetic refusal-wording note. Findings: 0 blocker, 0 major, 0 minor, 1 note (F12-1, tracked in `findings.json`). Structured reply: `handoffs/12-claudecode-delta-review-3-alibaba-claude.reply.json`.
Raw event stream: `handoffs/12-claudecode-delta-review-3-alibaba-claude.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** Read the full 911-line patch and the cited functions at HEAD `e49050b`.

## Q1 — F08-1 / F09-1 / F09-2 closed?
Yes. `run_mimo_local` is now private (`mimo.rs:381`); its only callers are `mimo_version` (455), `discover_in` (1206) and `MimoEngine::run_local` (1654, `export`/`session list`); the turn spawn is at 1776. Each start holds the home lock and runs `private_home_ready` + `clear_leftover_sign_in` first: `mimo_version` 450–454, `mimo_login_providers` 1236–1241, `mimo_login_sign_in` 1323–1332 (only when the lock is held), `run_detailed` 1682–1702. `discover_in` is only reached after `prepare_login_home`, which checks entry types in-process before making the link (1025–1035). `c3 maintain` no longer runs the launcher: `installed_version_of` delegates to `Env::mimo_version` (`engine.rs:108`), `SystemEnv` calls the engine probe (`env.rs:135`), the trait default starts nothing. `providers.rs:4236` and the consult harness use `mimo_version`. A grep across `crates` found no other mimo launch. Reading-child guards (446, 1232, 1310) start nothing.

## Q2 — `clear_leftover_sign_in` lockout / following links
No invisible or unrepairable lockout. The refusal (919) names the path and cause: a directory at the name (left alone — delete it), a sharing violation (close the holder), or the operator's `MIMOCODE_HOME` naming C3's home (point it elsewhere). Consult and `c3 providers` surface it; `maintain` shows only "version unknown", but the reason is visible elsewhere. Removal does **not** follow a link in the checked path: `private_data_dir` refuses a reparse `data` first (888); `remove_file` deletes only that entry (a hard link's other name and a symlink's target stay); a junction-to-directory at the name fails `remove_file` rather than being followed. The check→remove gap is the documented same-account limit (F05-5 class). One cosmetic wording note filed (finding #1).

## Q3 — map visitors
Nothing is accepted that the old parser refused; the visitors are strictly stricter (repeated entry names and repeated fields → `RepeatedName`; the old `BTreeMap` kept the last). Only entry names, field **names** and `type` values are materialised; every other value is `IgnoredAny` (never copied) and the buffer is wiped (1086). Field names are materialised but never displayed. The first pass is syntax-only (`IgnoredAny`); a non-object → `NotAnObject`; `de.end()` rejects trailing bytes. Duplicates nested inside skipped credential values are not detected, but they cannot affect the type decision.

## Q4 — anything else blocking
Nothing blocks. Residuals are the documented Known limits: same-account path swaps (F05-5), same-prompt resume inside the 2 s slack, branch-build private folders accepted as-is, Windows-only folder-name measurement, 0.1.18 facts. The F08-3 post-check covers the "present, non-private, empty" adoption branch; the "absent, then created non-empty in the gap" branch relies on the parent (`<codex home>/c3`) being owner-only — cross-account cannot plant there, same-account is documented.

## Prior findings
F03-2, F05-1, F05-2, F05-4, F06-3, F06-4, F08-1, F08-2, F08-3, F09-1, F09-2, F09-4: fixed. F02-1, F03-1, F06-1, F06-2: fixed modulo the documented same-account race. F02-2, F03-3, F05-3: fixed for the implemented parts; the same-prompt-in-slack residual remains as a documented Known limit. F05-5: still-open (left open on purpose).

## Requested checks
- **RC1** (finding F08-1/F09-1 defence-in-depth; workspace-write; scratch dir; ~5 min): in the engine's exact env, run `mimo --version` beside a `wellknown` entry aimed at a loopback marker server and a marker MCP in `HOME/.mimocode`; observe 0 requests / no marker (positive control `mimo debug config` fetches). Settles the live measurement I could not reproduce read-only.
- **RC2** (Q4 adoption gap; workspace-write; scratch; ~5 min): make `<codex home>/c3` writable by a second account, race a non-empty `mimo-home` into existence between `symlink_metadata` and `ensure_private_dir`, and check whether it is adopted with contents (post-check skipped). Confirms reachability is limited to a writable parent.

---

### Findings

- **F12-1** [note] `crates/c3/src/engines/mimo.rs:924`, `crates/c3/src/engines/mimo.rs:900` - clear_leftover_sign_in always attributes a refused removal to 'a sign-in link a crashed run left', but remove_sign_in_link's same_entry guard also fires when the operator's MIMOCODE_HOME names C3's private home and a real sign-in sits at data/auth.json - no crashed run is involved. The outer wording is misleading; the inner cause does name MIMOCODE_HOME and the repair, so it is cosmetic, not a lockout. Trigger: Operator sets MIMOCODE_HOME=<codex home>/c3/mimo-home and has an auth.json there; any mimo start (turn, version probe, sign-in check) then refuses with the 'crashed run left' message. Evidence: read-code: remove_sign_in_link returns LinkRefusal::Link('... is the operator's own sign-in file (MIMOCODE_HOME names C3's mimo home); left alone') when same_entry(link, user_auth).; read-code: clear_leftover_sign_in wraps any LinkRefusal in 'a sign-in link a crashed run left in C3's private mimo home cannot be removed ({why}); no mimo process is started beside it', regardless of the actual cause. Verify: Set MIMOCODE_HOME to the private mimo home with a sign-in file present, run a consult, and read the refusal: it says 'a crashed run left' although the entry is the operator's own sign-in. Remedy: Word the outer message neutrally (e.g. 'a sign-in entry at <path> cannot be removed ({why}); no mimo process is started beside it') or branch on the LinkRefusal cause so the MIMOCODE_HOME case is not described as a crashed run's leftover.

### Prior findings

- F02-1 - fixed - private_data_dir reparse-checks data before every removal/link (mimo.rs:766, 888); residual same-account swap is the documented Known limit.
- F02-2 - fixed - turn_from_export now takes the LAST user in the window, requires prompt_key match and breaks at the next user (2399-2427); same-prompt-in-slack residual remains as a documented Known limit.
- F03-1 - fixed - link_sign_in and remove_sign_in_link both call private_data_dir first (982, 888); a reparse data folder is refused, nothing removed/linked through it. Same-account race documented.
- F03-2 - fixed - mimo_version takes try_lock_home_now (450); a busy home starts nothing (MIMO_HOME_BUSY).
- F03-3 - fixed - export_replaces_stream (2481) never drops a stream answer for an export without one; turn_from_export requires assistant text. Same-prompt slack residual documented.
- F05-1 - fixed - mimo_sign_in_refusal reads entry types in-process before any link/process (prepare_login_home 1030); wellknown refused before the link.
- F05-2 - fixed - Adoption sets owner+DACL in one call and reads the owner back (CHANGELOG Fixed; state_dir), present in base d6e2b46.
- F05-3 - fixed - turn_from_export refuses a user row without non-synthetic text (2412); prompt_key whitespace/quote normalisation residual is the documented same-prompt Known limit.
- F05-4 - fixed - planted_layer_refusal (790) refuses anything at .mimocode/managed/programdata and a link at config before any start.
- F05-5 - still-open - open_home_lock (1471) still checks symlink_metadata then opens by path; left open on purpose, documented Known limit (same account only).
- F06-1 - fixed - The listing runs only after prepare_login_home's entry-type check before the link; a static wellknown can no longer be linked. Concurrent same-account content edit is within the documented limit.
- F06-2 - fixed - Non-private non-empty home/data refused; empty adoption post-checked (643); redirect layers refused; data rechecked each time. Branch-build private folders and same-account planting documented.
- F06-3 - fixed - export_replaces_stream returns false when the stream has an answer and the export's final_text is empty (2484); unit test tool_last covers it.
- F06-4 - fixed - A user row without non-synthetic text is never this turn's (2412); F09-5 measured no such rows on 0.1.18.
- F08-1 - fixed - All launches end in run_mimo_local/turn spawn under the lock after clear_leftover_sign_in; maintain uses the engine probe; --version measured to read no layers (defence in depth).
- F08-2 - fixed - sign_in_entry_types map visitors refuse repeated entry names and repeated fields (SignInFileError::RepeatedName); tests cover both orders.
- F08-3 - fixed - nothing_planted_during_adoption (643) re-lists an adopted empty folder once private and refuses anything found. Absent->created-in-gap branch relies on the owner-only parent (see RC2).
- F09-1 - fixed - installed_version_of delegates to Env::mimo_version (engine.rs:108); SystemEnv calls the engine probe; no run_clean of the mimo launcher remains.
- F09-2 - fixed - mimo_version calls clear_leftover_sign_in (454); integration test mimo_the_version_probe_removes_a_leftover_sign_in_first asserts auth_visible:false and no start when removal fails.
- F09-4 - fixed - Contract reworded to 'shows entry names and type values, truncated; never a credential field'; shown_name (1122) drops URL userinfo. Type values may still be shown by design.

## Verdict: ACCEPT

Every mimo launch now goes through the engine under the home lock after private_home_ready and clear_leftover_sign_in, the parser refuses repeated names without materialising credentials, and the F08-3 post-check closes the adoption gap; remaining residuals are the documented Known limits, with only a cosmetic refusal-wording note.

### Blockers

- **F02-1** (prior, fixed) `crates/c3/src/engines/mimo.rs:610` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in.

### Unproven scenarios

- The live measurements (mimo --version reads no configuration layer; marker MCP / loopback wellknown controls) - scripts are not in the repository; see RC1.
- The absent->created-non-empty-in-the-gap adoption race for mimo-home/data (post-check skipped when adopting_open is false); reachability depends on the parent being owner-only - see RC2.
- Concurrent same-account edit of auth.json between the entry-type check and the listing/turn (hard link reflects content changes); within the documented same-account limit but not separately measured.
- Unix behaviour of the redirected folder names (.mimocode/managed/programdata) - measured on Windows only (documented Known limit).

### First-run checklist (observable)

_(none)_
