# Handoff 02 - Kimi (kimi): diff-review-kimi

Date: 2026-12-09 02:40 local. Author: Kimi (kimi) (model kimi-code/k3.1-pro, effort tier in the model id), kimi-cli (version unknown).
Reviewer: kimi :: kimi-code/k3.1-pro [kimi] (provider from roster, model from roster; engine kimi (C:\Users\Dmytro\.kimi-code\bin\kimi.exe); provider fingerprint 282da20c8e15; harness kimi-cli (version unknown)).
Preflight: ok: signed in (~/.kimi-code/credentials) - Kimi Code plan (managed oauth).
Effort: nothing sent (requested high, mapping model-tier, by caps-v1: engine kimi, the tier is part of the model id; not confirmed by the provider). Consultation id: e6083558-0190-4965-970e-50566fdf4c48.
Invocation: `codex-consult.ps1` (mode: new, sandbox: read-only, purpose: diff-review). Argv: `kimi -p Your brief is the file C:\Users\Dmytro\AppData\Local\Temp\codex-consult-prompt-8980d23414be4fdcaffce6789ec3a792.txt. Read it completely first, then follow it; answer in the format it requires. --output-format stream-json -m kimi-code/k3.1-pro` (a pointer to the prompt file, inline in argv: --prompt).
Isolation: the reviewer ran in a throwaway git worktree `C:\Users\Dmytro\AppData\Local\Temp\c3-kimi-wt-421a2d8e043c434bac92f965030c318a` of HEAD 3282e41a3fd23f63304c313905b8e69d5d8286b3 (removed after the run). The main working tree was dirty at launch; the reviewer saw the committed HEAD only.
Parent thread: (none - new thread). Result thread: `session_2f3b27d6-5d87-4b32-a2b4-216c23599ebd` (source: events).
Brief: `.collab/release-0.2.17/handoffs/01-claude-diff-review.md` (sha256 adb3b64e5ef0). Reviewed: 3282e41, base 3282e41a3fd23f63304c313905b8e69d5d8286b3, tree sha256 5750de75fdfe, 0 changed files.
Bridge outcome: usable reply. Wall time: 379.8 s. Tokens: not reported by kimi.
Engine turns: 1.
Timeout: 2400 s (the default of purpose diff-review); continuation after a timeout kill: up to 900 s.
Verdict: HOLD - The sign-in cleanup follows an unchecked `data` reparse point, and export recovery can attribute a previous completed reply to a new empty turn. Findings: 1 blocker, 1 major, 0 minor, 0 note (F02-1..F02-2, tracked in `findings.json`). Structured reply (prompt-only transport): `handoffs/02-kimi-diff-review-kimi.reply.json`.
Raw event stream: `handoffs/02-kimi-diff-review-kimi.events.jsonl`.
Verbatim reply follows.

---

1. **Q1 — HOLD.** Normal hard-link removal deletes only C3’s directory entry, and the guard covers ordinary early returns. A crash or failed removal can leave the link until the next locked start/check. However, finding #1 is a credential-path vulnerability: `data` is not checked as a private, non-reparse directory. The supplied denied-read fixture supports outside-worktree reads being denied; C3’s parsed errors retain only name/message/status, not response bodies. Raw streams still record whatever a permitted tool returns.

2. **Q2 — ACCEPT for cooperating C3 processes.** The OS file lock serializes turns and discovery; the link is dropped before lock release. `c3 providers` uses a zero-wait lock and neither removes nor replaces a running turn’s link. A dead holder releases its lock but can leave the link for the next cleanup. Non-C3 mimo processes are outside this protocol.

3. **Q3 — ACCEPT statically, with RC3 outstanding.** Both private-home and fallback turns receive the same deny-by-default permission and all 16 isolation switches (`crates/c3/src/engines/mimo.rs:109`, `:118`). I found no enabled write, shell, hook, skill, plugin, or MCP execution path. Actual global-config merging in fallback is not proven by the fake.

4. **Q4 — ACCEPT.** Roster provider ids are shape-checked and non-plan providers require acceptance; discovery retains only Token Plan ids. Model validation forbids provider-prefixed model input, login routing replaces the provider explicitly, and inherited MiMo settings/key variables are removed. Endpoint hosts receive the corresponding guard.

5. **Q5 — ACCEPT.** Reading-child paths suppress harness/version probes, provider discovery, sign-in checks, and link creation. F08-2 now requires plain HTTP with a parsed loopback IP literal; hostnames including `localhost` do not pass.

6. **Q6 — HOLD.** Stream errors, nonzero exits, empty replies, and killed turns ordinarily fail or remain partial; 401→auth, 402→quota, unknown model→capability, and session-not-found→unknown are implemented. Finding #2 nevertheless permits a stale completed export to become a usable reply for a rapid empty resume.

## Requested checks
- **RC1 (finding #1):** Repository root; workspace-write; add a Windows regression with `mimo-home/data` as a junction to a sentinel directory containing `auth.json`, then run `cargo test -p c3 engines::mimo`; cleanup must refuse and preserve the sentinel. Budget: 15 minutes.
- **RC2 (finding #2):** Repository root; workspace-write; add an export regression where the preceding user/assistant pair lies inside two-second slack and the new resume adds no user message, then run `cargo test -p c3 engines::mimo`; it must not yield the old reply. Budget: 15 minutes.
- **RC3 (Q3):** Isolated test repository and disposable mimo account; workspace-write; with a fallback global config declaring a write/MCP tool, run one real turn and confirm denial plus unchanged trees without printing credentials. Budget: 20 minutes.

---

### Findings

- **F02-1** [blocker] `crates/c3/src/engines/mimo.rs:610`, `crates/c3/src/engines/mimo.rs:678`, `crates/c3/src/state_dir.rs:2585` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in. Trigger: A same-account process, or an attacker controlling an unchecked ancestor, plants or swaps `mimo-home/data` as a reparse point before link creation or cleanup. Evidence: read-code: Removal uses path-based symlink_metadata/remove_file; creation uses create_dir_all(data), with no reparse/private-directory validation of data.; read-code: ensure_private_dir rejects a reparse point only for the directory passed to it; mimo_home passes only mimo-home. Verify: Create a disposable junction at `mimo-home/data` targeting a sentinel directory and invoke the locked sign-in cleanup; the current path removes the target’s auth.json. Remedy: Validate/create `data` with the same private non-reparse guarantee and perform link/unlink relative to a held no-follow directory handle, eliminating the check/remove race; add junction and retargeting regressions.
- **F02-2** [major] `crates/c3/src/engines/mimo.rs:1899`, `crates/c3/src/engines/mimo.rs:1922`, `crates/c3/src/engines/mimo.rs:1934`, `crates/c3/src/engines/mimo.rs:1460` - Export recovery selects the first user message inside a two-second pre-start window and consumes every later assistant message without stopping at the next user; a rapid empty resume can therefore return the preceding turn’s completed reply as usable, or mix two turns. Trigger: A resume starts within two seconds of the preceding user message, emits no usable stream, and either never records its user message or performs an immediate secondary turn. Evidence: read-code: position() chooses the first timestamp inside slack; the loop crosses subsequent user messages and retains prior completion/error state.; read-code: An export result replaces the incomplete stream before ordinary usable-reply evaluation. Verify: Feed turn_from_export an export containing a completed prior turn inside the slack and no new user message, then evaluate it as the current resume; it currently selects the old completed answer. Remedy: Identify the exact current user message (including prompt content), stop parsing at the next user message, and return None when that current turn is absent; cover rapid resume and format-repair cases.

### Prior findings

_(none)_

## Verdict: HOLD

The sign-in cleanup follows an unchecked `data` reparse point, and export recovery can attribute a previous completed reply to a new empty turn.

### Blockers

- **F02-1** `crates/c3/src/engines/mimo.rs:610`, `crates/c3/src/engines/mimo.rs:678`, `crates/c3/src/state_dir.rs:2585` - The private home is reparse-checked, but its `data` child is not: cleanup follows a planted junction/symlink and unlinks `auth.json` in its target; retargeting between the canonical-path check and removal can also redirect deletion to the operator’s sign-in. Verify: Create a disposable junction at `mimo-home/data` targeting a sentinel directory and invoke the locked sign-in cleanup; the current path removes the target’s auth.json. Remedy: Validate/create `data` with the same private non-reparse guarantee and perform link/unlink relative to a held no-follow directory handle, eliminating the check/remove race; add junction and retargeting regressions.

### Unproven scenarios

- Real mimo permission precedence and global-config/plugin/MCP behavior in fallback were not exercised; the fake cannot establish them.
- Linux/macOS behavior, token refresh replacing auth.json, and non-fixture provider error variants remain unmeasured.

### First-run checklist (observable)

_(none)_
