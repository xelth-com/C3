# Handoff 01 - Claude: diff review of 0.2.17 (the native `mimo` reviewer engine)

Date: 2026-12-09. Base: `0b0c6d7` (the 0.2.16 release commit on `main`). Head: `3282e41`
(branch `feat/mimo-native`, not pushed). The patch of `0b0c6d7..3282e41` is attached.

## What the change is

A new reviewer engine for Xiaomi's MiMo Code CLI (0.1.18): one `mimo run --format json` turn
per consultation in a throwaway worktree. The CLI specifics (flags, permission settings, event
stream, failure classes, fixtures, the fake launcher) were written by MiMo itself; the internal
part by a Claude worker. Plus two notes of the last 0.2.16 guard review (F08-1, F08-2).

Where: `crates/c3/src/engines/mimo.rs` (the engine), `crates/c3-core/src/mimo.rs` (pure
rules), `crates/c3-core/src/roster.rs` (`login_provider`), `crates/c3/src/providers.rs` (the
mimo row, credential check, billing guard), `crates/c3/src/consult/orchestrate/mod.rs`
(provider resolution, F08-1), `crates/c3/src/budget/mod.rs` + `crates/c3-core/src/roster_ext.rs`
(F08-2), tests `crates/c3-cli/tests/mimo_engine.rs`, `crates/c3-cli/tests/fixtures/fake-mimo.ps1`.

## CURRENT invariants claimed

1. **Read-only.** The mimo child cannot write, edit or run a command: `MIMOCODE_PERMISSION` is
   deny-by-default with read, glob and grep allowed, plus 16 `MIMOCODE_*` isolation switches.
2. **Auth `login` (default) - the CLI's own sign-in.** C3 never reads the content of the
   sign-in file and gives the child no key variable. The turn runs in C3's private mimo home
   (`<codex home>/c3/mimo-home`); the operator's `auth.json` is shared into it by a hard link
   that exists only while a mimo process runs under the home lock: made after the lock is
   taken, removed right after the turn on every exit path, a crashed run's leftover removed at
   the next start or sign-in check. Removal never touches the operator's own file.
3. **Fallback.** When the link cannot be made (another volume) the turn runs in the operator's
   own mimo home with the same permission and switches, and says so in one `WARNING:` line,
   the reply header and the ledger.
4. **Provider.** The roster entry's `ext.c3.login_provider` (shape-checked; an id outside
   `xiaomi-token-plan-<region>` only with `"api_billing": "accepted"`), else the one Token Plan
   provider `mimo models` lists; several are refused before launch; none fails `auth`.
5. **Auth `endpoint` (explicit).** The inline config names the key variable, never its value;
   the per-token billing guard holds on both routes.
6. **A reading child asks nobody.** With `no_network` on (a reviewer or worker child, or
   `--no-network`) no mimo process starts and no link is made; the row says "not checked".
7. **F08-1 / F08-2** are closed: a reading child's dry run starts no `--version` probe; the
   test budget base is honoured only for http to a loopback IP literal.

Not measured: where a token lands that the CLI refreshes during a turn; Linux and macOS (never
run - CI only compiles and runs the fake); no check of the CLI's version.

## Questions (most important first)

- **Q1 - the credential.** Can the link outlive the turn, or be made where another account or
  process controls the path (a planted folder, a junction, a symlink in `mimo-home`)? Can
  removing it delete or change the operator's own `auth.json`? Can the reviewer model read the
  credential with its read tool (is `read` scoped to the worktree; what about `data/auth.json`
  in the private home, or any file outside the repository) and print it into the reply or the
  ledger? Does any log, error or ledger line carry the file's content?
- **Q2 - concurrency.** Two C3 processes with mimo turns (a panel, the MCP server beside a
  CLI run), or `c3 providers` during a turn: can one remove the link under the other, or leave
  it behind? What does a dead lock holder leave?
- **Q3 - read-only.** Name any way the child writes to the repository, runs a command or
  loads a tool the permission does not cover (plugins, MCP servers, skills, hooks) - in the
  private home and, separately, in the fallback, where the operator's global mimo
  configuration is read.
- **Q4 - billing.** Can a run be billed per token (provider `xiaomi`) without
  `"api_billing": "accepted"` - through the roster key, the discovery pick, a `--model` that
  carries a provider prefix, or an inherited variable?
- **Q5 - the child rule and F08.** Are F08-1 and F08-2 closed? Does any mimo path start a
  process or make the link inside a reading child?
- **Q6 - outcomes.** The CLI exits 0 on in-run failures. Can a failed, empty or killed turn be
  recorded as a usable reply, or a real reply be lost? Are 401, 402, unknown model and
  session-not-found classified as the code claims?

Answer by number. Findings with `file:line`, a failure scenario and the smallest fix; verdict
ACCEPT or HOLD. Read only: no edits, do not run `mimo` or `c3`, do not open any file outside
the repository. Under 700 words.
