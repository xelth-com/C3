# Handoff 07 - Claude: second delta review of 0.2.17 (after the HOLDs of handoffs 05 and 06)

Date: 2026-12-09. Base: `352409a` (what handoffs 05 and 06 reviewed). Head: `d6e2b46`
(branch `feat/mimo-native`, pushed). The patch of `352409a..d6e2b46` is attached. New
thread: read this brief and the patch. I verified each of your findings in the code first.

## What changed (`crates/c3/src/engines/mimo.rs` unless another file is named)

1. **Grok F05-1 / Qwen F06-1 - no process before the remote-configuration check.**
   `mimo_wellknown_refusal` and its `mimo providers list` process are gone. C3 now reads the
   ENTRY TYPES of the operator's sign-in file in-process, before any link and before any
   mimo process: `mimo_sign_in_refusal` (l.989) over `sign_in_entry_types`
   (`crates/c3-core/src/mimo.rs`, l.199). Only each top-level key and its `type` string are
   materialised (serde skips the other fields), one fixed buffer is read and overwritten,
   no bytes and no parser message are logged. Allowed: `api`, `oauth` (the credential types
   of the 0.1.18 binary's schema, a union on `type`: oauth / api / wellknown) and an empty
   object. Refused: `wellknown`, any other type, a file over 64 KiB, not one JSON object, an
   entry without a string `type`, an unreadable file. Order in `prepare_login_home` (l.965):
   the home checks, the type check, then the link. `c3 providers` makes the same check
   without a process, also when it answers from a recent usable reply (`mimo_credential`,
   l.490); inside a reviewer or worker child it is skipped (a child asks nobody).
   **This is a contract change I decided:** "C3 never opens the sign-in file" became "C3
   reads only each entry's type there, never a key or token".
2. **Grok F05-2 / Qwen F06-2 - adoption.** `crates/c3/src/state_dir.rs`, Windows `make_dir`
   (l.2899): a folder of the process's default owner becomes the user's or the call fails -
   the access-list-only fallback stays only for a folder the user already owns, and the
   owner is read again afterwards. New read-only `is_private_dir` (l.2602; Windows l.2958:
   owner is the user, protected access list with exactly the owner-only entry; Unix l.2688:
   owner is the effective user, no group or other bits). The mimo home and its `data` go
   through `ensure_private_unplanted` (l.599): a folder that exists, is not private yet and
   is not empty is refused BEFORE adoption; its security and children stay untouched.
3. **Grok F05-4 - the redirect targets.** Measured live: in a fresh private home the CLI
   creates only `cache`, `config`, `data`, `state`. So `.mimocode`, `managed`, `programdata`
   (`MIMO_ABSENT_IN_HOME`, l.167) must not exist before any mimo process - a folder, a file
   or a link there is refused, naming the path (`private_home_ready` l.745,
   `planted_layer_refusal` l.754); `config` is absent or a real folder. `ALLUSERSPROFILE`
   follows the `ProgramData` redirect.
4. **Grok F05-3, Qwen F06-3, F06-4 - export.** `turn_from_export` (l.2286): a selected user
   row without non-synthetic text gives nothing. `export_replaces_stream` (l.2391): an
   export whose usable reply is empty never replaces a stream that has an answer.
   `prompt_key` is unchanged on purpose (the CLI's wrapping and line endings vary).

## Measured live since your review (mimo 0.1.18, scratch homes, the final environment)

- Your RC about the read tool and `HOME`: the model was asked to print a sentinel file
  beside the sign-in link by `~/data/...`, by absolute path and by a `..` path from the
  worktree. `~` is not expanded (not found inside the worktree); the other two were denied
  by `external_directory`; the marker was in no reply, event file or stderr. The sign-in
  file itself was never asked for.
- A real `c3 consult --engine mimo` login turn with the built binary gave a usable reply.
- Your RC about the listing process is moot: no such process runs any more.

## Verification

Worker runs on Windows: c3-core library 277, c3 library 1099, `mimo_engine` 19,
`zcode_engine` 3, `child_guard` 14, `claude_engine` 20, clippy and fmt clean.
CI on the branch (run 48242392657, `d6e2b46`) is green in all three jobs: ubuntu default
features, ubuntu `index-surreal` (the first compile of the Unix `is_private_dir`), windows
default features (56 test targets, 1967 passed, 0 failed, 1 ignored; `mimo_engine` 19 of
19). The local full Windows gate is running on `d6e2b46` while you read (8 of 41 steps
done, all green).

Left open on purpose (CHANGELOG 0.2.17, Known limits): Grok F05-5 and the `data` check are
not handle-relative (same account only); a same-prompt resume inside the two-second slack;
C3's other private folders still adopt a non-empty folder; another administrator is outside
the model; the CLI's own allow for `<home>/data/tool-output/*`; facts are of mimo 0.1.18.
Not proven to you: the live measurements (scripts are not in the repository).

## Questions

- **Q1.** Is F05-1 / F06-1 closed? Can any mimo process still start with the sign-in linked
  before the type check has passed (every caller of `link_sign_in`, the discovery, the
  sign-in check, the version probe)? Can the type check be evaded (duplicate keys, a `type`
  that is not a string, nesting, a BOM, an entry the CLI would still load although C3 saw
  another type for it)?
- **Q2.** Does the in-process read leak anything: an error path, a log line, the ledger, a
  panic message, the entry name shown in a refusal?
- **Q3.** Is F05-2 / F06-2 closed for the mimo home? Can a non-private, non-empty folder
  still be adopted through another path (`mimo_home`, `private_data_dir`, the version probe,
  `c3 maintain`), or a private-looking folder be faked by another account?
- **Q4.** `MIMO_ABSENT_IN_HOME`: can the refusal lock the operator out in normal use, or
  be bypassed by a name variant the CLI also reads (case, `.mimocode` vs `mimocode`)?
- **Q5.** Anything else that blocks the release.

Answer with a verdict (ACCEPT or HOLD), findings with evidence (`file:line`), the state of
your earlier findings, and what you could not prove. Limits: one pass, no sub-agents, read
the patch and the cited functions rather than the whole repository.
