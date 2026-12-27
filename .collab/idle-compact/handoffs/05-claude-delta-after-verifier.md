# idle-compact - delta review of `8a137ca..HEAD` (d49c98e), with `c4aae21..8a137ca` for context

**Purpose:** an adversarial read of what changed after the first reading. Verdict ACCEPT or HOLD. New thread: the first
reading is `.collab/idle-compact/handoffs/02-muse-diff-review.md` (ACCEPT; F02-1 and F02-2 fixed in 8a137ca, F02-3
rejected - the shared test folder is never created).

## The object

`.collab/idle-compact/rulings.md`, as it stands at HEAD: I1, I4 and I6 and the limits were rewritten in this delta from
what the code does. Read it first. The feature: C3 inserts `env.CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` into Claude Code's
user `settings.json` only when the key is absent.

## Why this delta exists

A fresh verifier ran 60 000 generated settings texts and IO experiments against 8a137ca: no wrong write, no wrong
"present", no ordinary file refused. It found that on Windows temp-file-plus-rename gave the settings file the FOLDER's
access list and dropped its attributes, named streams and creation time. The file can hold tokens. So:

- **Windows:** the write goes through the system's replace-file call - new `contain::publish_exchange_guarded` in
  `crates/c3/src/contain.rs`, used by `crates/c3/src/setup/idle_compact.rs`. The temporary file is staged under the
  settings file's own access list (`copy_access_list`). The guard (I4's questions plus the byte comparison) is asked
  before every try, with no wait between the last comparison and the call. An edit another program saved in the last
  instant is kept as `settings.json.displaced-<time>` and the printed line says so.
- **A leftover stops C3:** any `.settings.json.c3-*` in the config folder (a temporary file or its `.displaced` twin
  of an interrupted write) stops a write and a create; `c3 doctor` names it. `settings.json.displaced-<time>` is not
  such a leftover.
- **Unix:** the temporary file is created 0600 whenever the caller names a final mode (`create_temp`).
- **Tries:** a session start tries the replace at most twice, `c3 doctor --fix` eight times.
- A refusal reason reworded; an empty `CLAUDE_CONFIG_DIR` counts as not set.

`contain.rs` is shared: the roster repair, the agent-file repair, the work board and others publish through it.

## What to try to break

1. **Other callers of `contain.rs`.** Did any existing caller's behaviour change - flags, retries, the mode of a
   final file on Unix (a caller that names no final mode must still get the default), the temporary file's name?
2. **The guarded exchange.** Is the guard really asked before every try and nothing waits between the last check and
   the OS call? What happens when copying the access list onto the temporary file fails - is anything written with a
   wider list? The error paths of the replace call (the half-done states, moving the original back, the branch where
   that fails and the original keeps its `.tmp.displaced` name - this branch has no test).
3. **The leftover rule.** Can an ordinary situation lock C3 out for good or make it refuse wrongly (two C3 processes
   at once; a leftover of ANOTHER C3 file in the same folder; a name that only looks like one)? Can C3 still create a
   fresh `settings.json` over a gap that holds the person's earlier settings under a leftover's name?
4. **Where the access list can still be lost** on Windows - any path to a write that does not go through the
   replace-file call, the create-new path included (a new file taking the folder's list is intended).
5. **The Unix branches were never compiled on the author's machine.** Read them as a compiler would
   (`#[cfg(unix)]` in `contain.rs` and `idle_compact.rs`, the new Unix-only test) and as a reviewer: is the 0600
   temporary file really private from the open, and is the final mode still set?
6. **Rulings against code:** I1, I4, I6 and the two new limits - does a sentence say more than the code does?

## Known limits - do not report these

Everything under "Not promised" in the rulings. Also: what a crash leaves on disk is derived from the code, not tried;
a true file symlink on Windows could not be made on the author's account (the refusal is read, and tested on Unix
only); clippy and the whole suite run on CI (run 51318126972 on d49c98e; c4aae21 was green on all four jobs);
harnesses outside this repository.

## Tests run by the author (Windows)

`idle_compact` + `contain::` 46 passed; the other users of `contain.rs`, doctor and hook 191 passed; the `init_doctor`
integration binary 24 passed; `cargo fmt --all -- --check` clean.

## Reply

Verdict, then findings: severity (blocker / major / minor / note), file and line, the input or state that shows it,
and what you ran or read. Say what you could not check.
