# Handoff 18 - GLM (zcode): delta-review-5-standin-zai

Date: 2026-12-09 12:53 local. Author: GLM (zcode) (model GLM-5.4, effort high), zcode 0.18.3.
Reviewer: zai :: GLM-5.4 [zcode] (provider from roster, model from roster; engine zcode (C:\Program Files\ZCode\resources\glm\zcode.cjs); provider fingerprint 2f5210acc5f3; harness zcode 0.18.3).
Preflight: ok: signed in (env ZAI_API_KEY set).
Effort: high sent (requested high, mapping zcode-v1, by caps-v1: engine:zcode, any model; not confirmed by the provider). Consultation id: 837ed4e1-0cf3-4627-b41c-17ec4175e7f9.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `zcode --mode plan --disallowed-tools Write,Edit,Bash,TodoWrite,Skill --no-color --no-browser --output-format stream-json -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-d7944688cd164538a7f255821a7681e5.txt. Read it completely first, then follow it; answer in the format it requires.` (a pointer to the prompt file, inline in argv: -p).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-0b15f7553bf04bc088794b0e758e7f77` of HEAD d8c088141db11bc6ee1f525951d6a341e5062015 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread; no thread of lineage zai :: GLM-5.4 in this task's ledger; other lineage(s): alibaba-claude :: qwen4-max [claude], grok :: grok-4.7 [grok], kimi :: kimi-code/k3.1-pro [kimi]). Result thread: `sess_aa8b591a-f386-4b76-aab2-9a06a8c79e83` (source: events).
Brief: `.collab/release-0.2.17/handoffs/15-claude-delta-review-5.md` (sha256 99b8523a4fa5). Reviewed: d8c0881, base d8c088141db11bc6ee1f525951d6a341e5062015, tree sha256 cc8c1cd4f40b, 0 changed files.
Bridge outcome: usable reply. Wall time: 1191.8 s. Tokens: in 2708134 (cached 2410368), out 71574, reasoning 0.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: ACCEPT - The delta removes adoption instead of repairing its post-check, every existing entry at the mimo home or its data is now only read, and the two issues found are notes on wording and on volumes without owner or DACL. Findings: 0 blocker, 0 major, 0 minor, 2 note (F18-1..F18-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/18-zcode-delta-review-5-standin-zai.reply.json`.
Raw event stream: `handoffs/18-zcode-delta-review-5-standin-zai.events.jsonl`.
Verbatim reply follows.

---

**Verdict: ACCEPT.** The delta closes F11-1 by removing the open-folder moment instead of patching the post-check. Nothing blocks; two notes.

**Q1 - closed; no cross-account way under the stated premise.** `private_or_created` (`crates/c3/src/engines/mimo.rs:619`) only reads an entry that exists: `is_private_dir` (`crates/c3/src/state_dir.rs:2641`) answers false for a link (any reparse point on Windows), a non-folder, and a folder whose owner is not the current user or that lets others in (`2741`, `3021-3030`); nothing is chmod'ed or re-ACL'ed. The only write is the create step (`create_private_dir`, `state_dir.rs:2607`): Unix `mkdir 0700` then `chmod 0700` (`2697-2700`), Windows `CreateDirectoryW` with the user as owner and the protected one-entry DACL (`2954-2964`), read back (`2622-2632`). Another account cannot produce a folder this user owns, so "private already" is never its doing. `data` is made only by C3: every process start (`mimo.rs:459`, `1214`, `1662`) follows `private_home_ready` (`785`). What stays is the path to the folder (F14-1), a home a branch build already adopted (documented), and a volume without owner or DACL (finding 1).

**Q2 - sound.** `created_or_private_by_now` (`mimo.rs:647`) changes nothing when it loses: after `PRIVATE_DIR_EXISTS` it re-reads with the first branch's own predicate (`651-653`). It accepts exactly what `Ok(true)` accepts and makes nothing private, so the open-folder window is not re-created. Residual: a same-account swap between the two reads.

**Q3 - acceptable as a Known limit, not a blocker.** Default homes are safe (Unix `0755`; a Windows profile ACL of user, SYSTEM, Administrators), and an account that can write `<codex home>/c3` already holds that home's own contents. Tighten the wording (finding 2).

**Q4 - nothing else blocks.** `make_dir` keeps `ensure_private_dir`'s behaviour for `zcode-prov` (`state_dir.rs:2702-2718`, `2966-3016`); `shown_name` (`mimo.rs:1132-1140`) only over-strips; a refusal reaches the turn as `capability` (`mimo.rs:1682-1685`).

**Findings**
1. note - On a volume that stores no owner or DACL (exFAT/FAT32, some shares) the create succeeds, the read-back refuses and the folder stays; every later start then says "remove it, then C3 makes its own", which cannot succeed there. Inferred, not run.
2. note - The F14-1 Known limit (`CHANGELOG.md:29`) reads "closed with the handle-relative operations" as if done, and omits the cost of a swap: an account with write and delete rights on `<codex home>/c3` could win the path-based window in `link_sign_in` (`mimo.rs:989-1000`) and get the operator's sign-in hard-linked into a folder it reads.

**Earlier findings.** Fixed: F02-1, F02-2, F03-1, F03-2, F03-3, F05-1, F05-2, F05-3, F05-4, F06-1, F06-2, F06-3, F06-4, F08-1, F08-2, F09-1, F09-2, F09-4, F11-1, F11-2, F12-1, F14-2. Still open, documented: F05-5.

**Not proven.** Another account's folder refused (reasoned from the owner check, not run with a second account); the two-process race through `private_or_created` (only `created_or_private_by_now` is unit-tested); that the real mimo 0.1.18 leaves `data` private (fake-mimo only) - a CLI that re-permissions or recreates it would make every later start refuse; macOS (`is_private` reads mode bits, not ACLs); CI and gate results on `d8c0881` (from the brief; its local gate stood at 23 of 41).

## Requested checks
- RC1 - Any checkout, workspace-write, 10 min. Fresh `CODEX_HOME`, real mimo 0.1.18: two login turns, then `icacls <home>\data` (Windows) or `stat -c %a` (Unix). Settled if `data` shows one protected user ACE or `700` after both and no start is refused.
- RC2 - Any checkout, workspace-write, 5 min. Eight `c3 providers` started at once on one fresh `CODEX_HOME`. Settled if none says "appeared while C3 was creating it" and the home is private.
- RC3 - Any checkout, workspace-write, 10 min. Elevated: create `<CODEX_HOME>\c3\mimo-home`, then `icacls <dir> /inheritance:r /grant:r <user>:(OI)(CI)F /setowner Administrators`; run `c3 providers` non-elevated. Settled by a refusal and an unchanged `icacls`.
- RC4 - Any checkout, workspace-write, 10 min. `CODEX_HOME` on an exFAT volume, `c3 providers` twice. Settled if the first refuses in the read-back and the second says "remove it, then C3 makes its own" (finding 1).

---

### Findings

- **F18-1** [note] `crates/c3/src/state_dir.rs:2622`, `crates/c3/src/engines/mimo.rs:628`, `crates/c3/src/engines/mimo.rs:656` - On a volume that stores no owner and no DACL (exFAT or FAT32, some network shares), create_private_dir succeeds in creating the folder but its read-back refuses it (is_private_dir false or unreadable) and the folder is left there; from then on every start of a mimo process refuses with 'remove it, then C3 makes its own', which cannot succeed on that volume. Before this delta the same volume got a folder that passed without a read-back, so the new behaviour is the safer one; only the dead end and its advice are wrong. Trigger: CODEX_HOME on a drive or share without owner/DACL support, first use of the mimo engine (c3 providers, a consult, or c3 maintain's version probe). Evidence: read-code: create_private_dir runs create_dir, then is_private_dir; Ok(false) and Err both return an error naming the folder, and nothing removes the folder just created.; read-code: The read-back error is Err(Some(..)) and is shown as is; the next call takes the Ok(false) arm, whose text says 'remove it, then C3 makes its own'.; inferred: Private means an owner equal to the current user and nothing else allowed; a file system that keeps neither owner nor ACL cannot satisfy it, so the read-back refuses. Verify: RC4: point CODEX_HOME at an exFAT or FAT32 volume and run c3 providers twice; read both messages. Remedy: When the read-back refuses a folder C3 just created, remove it while it is still empty (remove_dir fails on content) and word the error as a property of the volume: this volume stores no owner or ACL, C3 cannot make a private folder there - move the codex home. Keep that apart from the wording for a folder C3 did not create.
- **F18-2** [note] `CHANGELOG.md:29`, `crates/c3/src/engines/mimo.rs:989` - The F14-1 Known limit is acceptable for this release but misworded: 'closed with the handle-relative operations' reads as done, and the text says 'redirect or swap the path' without the consequence. An account that can write and delete in <codex home>/c3 could swap the home for a link in the path-based window between private_data_dir's check and the hard link (or a removal), and the operator's mimo sign-in would then be linked into a folder that account reads. The default homes do not allow it (Unix 0755, Windows profile ACL of user, SYSTEM and Administrators), and such an account already holds the Codex home's own contents. Trigger: A Codex home, or its c3 folder, that another account can write, plus winning the check-then-use race in link_sign_in, remove_sign_in_link or the home check. Evidence: read-code: '(F14-1; closed with the handle-relative operations)' and 'lets that account redirect or swap the path' with no consequence named.; read-code: private_data_dir is checked by path, then hard_link or remove_file runs on the path again: nothing ties the operation to the folder that was checked.; read-code: The parent <codex home>/c3 is made by create_dir_all, an ordinary folder that inherits the Codex home's mode or ACL.; inferred: The home itself is owner-only, so the swap needs rights on the parent c3 folder; the exposure is possible only while the Codex home grants them. Verify: Read the Known limit text: it must say the operations are planned, not done, and name what a swap would expose. Remedy: Reword to 'to be closed with handle-relative operations' and add that with such a Codex home the operator's mimo sign-in can be exposed to that account, so a shared Codex home must not be used with auth login.

### Prior findings

- F02-1 - fixed - private_data_dir (mimo.rs:892) runs private_or_created before every removal; a link at data is Ok(false) in is_private_dir (state_dir.rs:2641-2647), so nothing is removed through it.
- F02-2 - fixed - turn_from_export takes the last user row of the window and stops at the next user message (mimo.rs:2407-2409, 2435).
- F03-1 - fixed - link_sign_in checks data through private_data_dir first (mimo.rs:989-991); the folder is never adopted now (state_dir.rs:2607).
- F03-2 - fixed - mimo_version takes the home lock without waiting (mimo.rs:454).
- F03-3 - fixed - The export replaces the stream only through export_replaces_stream (mimo.rs:1920-1925, 2489-2496) and only for a user row that carries the prompt (2420).
- F05-1 - fixed - Decided in-process: mimo_sign_in_refusal runs before the link and before any process (mimo.rs:1037, 1350); no providers list process is started any more (starts: 459, 1214, 1662).
- F05-2 - fixed - The mimo home and data are never adopted (private_or_created, mimo.rs:619); for zcode-prov the adoption sets owner and DACL in one call and reads the owner back (state_dir.rs:2992-3014). The path-based swap stays the documented same-account limit.
- F05-3 - fixed - A user row without non-synthetic text is None (mimo.rs:2417-2421); whitespace-insensitive prompt_key is by design; the same-prompt resume inside the slack stays the documented limit.
- F05-4 - fixed - planted_layer_refusal refuses anything at .mimocode, managed, programdata and a link at config (mimo.rs:794-822), before every process.
- F05-5 - still-open - open_home_lock is unchanged (mimo.rs:1479-1495): symlink_metadata, then an open by path. Documented under Known limits as the same-account family.
- F06-1 - fixed - No mimo providers list process is started any more; the remote-configuration check is in-process before the link (mimo.rs:1037, 1350).
- F06-2 - fixed - The mimo home and data are never adopted, so nothing planted before an adoption survives through C3 (state_dir.rs:2607-2633, mimo.rs:619-638); zcode-prov still adopts, as documented.
- F06-3 - fixed - export_replaces_stream returns false when the stream has an answer and the export's usable reply is empty (mimo.rs:2490-2495).
- F06-4 - fixed - A user row without non-synthetic text is never this turn's record (mimo.rs:2417-2421).
- F08-1 - fixed - mimo_version takes the lock, then runs private_home_ready and clear_leftover_sign_in before --version (mimo.rs:453-458); c3 maintain uses that probe (maintain/engine.rs:107-110, maintain/env.rs:135-136).
- F08-2 - fixed - A repeated entry name or field is RepeatedName (c3-core/src/mimo.rs:196-225, 241-270).
- F09-1 - fixed - installed_version_of asks Env::mimo_version, the engine's own probe (maintain/engine.rs:107-110); no launcher start with only MIMOCODE_HOME.
- F09-2 - fixed - clear_leftover_sign_in runs before the version process (mimo.rs:458).
- F09-4 - fixed - The CHANGELOG now says a refusal shows entry names and type values, truncated, never a credential field; shown_name drops a URL's userinfo (mimo.rs:1126-1140).
- F11-1 - fixed - Adoption is gone: an existing entry that is not private is refused on every call and left as it is (mimo.rs:619-638); a folder C3 creates is private from the creating call (state_dir.rs:2607-2633). The state can still exist from an unreleased branch build, as the Known limit says.
- F11-2 - fixed - shown_name strips everything up to the LAST @ of the name (mimo.rs:1132-1140); tests at 4000-4022.
- F12-1 - fixed - clear_leftover_sign_in says 'a sign-in entry at <path> cannot be removed' and leaves the cause to the inner message (mimo.rs:925-934).
- F14-2 - fixed - created_or_private_by_now uses a folder that is private by then and refuses the rest (mimo.rs:647-657).

## Verdict: ACCEPT

The delta removes adoption instead of repairing its post-check, every existing entry at the mimo home or its data is now only read, and the two issues found are notes on wording and on volumes without owner or DACL.

### Blockers

- **F02-1** (prior, fixed) `crates/c3/src/engines/mimo.rs:610` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in.

### Unproven scenarios

- Another account's folder is refused: reasoned from the owner check (state_dir.rs:2741, 3024); not run with a second account on either OS.
- The two-process creation race (F14-2): created_or_private_by_now is unit-tested on an existing private folder only; no concurrent run went through private_or_created.
- That the real mimo 0.1.18 leaves data private after models, a login turn, export and session list (fake-mimo tests only). Since any non-private data is now refused for good, a CLI that re-permissions or recreates the folder would stop every later start.
- Behaviour on a volume without owner or DACL support (finding 1): inferred, not run.
- macOS: is_private reads the mode bits only; an inheritable ACL entry is neither read nor refused.
- CI and the local gate on d8c0881 as the brief reports them; its local gate stood at 23 of 41 steps when it was written.

### First-run checklist (observable)

_(none)_
