# release 0.4.0 - acceptance

**Purpose:** acceptance before a release. Verdict ACCEPT or HOLD. You are the acceptor. The change is the patch named in this
prompt (against v0.3.0). Every part was read by one or two other labs before you; nobody has read the COMBINATION of the
parts but its author.

## The object

The section `[0.4.0]` of `CHANGELOG.md`: every sentence there is a promise to a user, and the object is that these hold.

1. **Keys in the records** (`pack/redact.rs`, `pack/clean.rs`, `consult/scrub.rs`): files of a run are cleaned after its last
   turn, of a dead run by the next one, `consult --scan-secrets [--fix]`, `.c3/secret-patterns`.
2. **What a commit takes** (`finish/`): tracked changes only, the rest named; the gate on contents and names.
3. **Panels** (`panel/`, `consult/cancel.rs`, `detach.rs`, `patch_scope.rs`, `reviewed.rs`): the seats of the start, a seat's
   replacement, exit 0/5, `--cancel`, documents of `.c3/` in the patch, no default stop at 90 % of a window, a sleep is no stall.
4. **Limits** (`budget/`, `c3-core/src/health.rs`): a spent balance, z.ai's clock, Claude's and Grok's windows.
5. **Workers** (`work/`, `contain.rs`, `engines/vibe.rs`, `turn_mark.rs`): `done` and `died`, `--reconcile`, what git hides.
6. **A session's own roster** (`roster_session.rs`) and **the dashboard** (`dashboard/`).
7. **Counting rules 2** of the arena votes (`telemetry/votes/names.rs`, `docs/arena-names.json`). The hub that counts them
   side by side with rules 1 is live since today.

## What was read before you

| Part | First reading | Reading of the fixes |
|---|---|---|
| Limits | GLM: ACCEPT | - |
| Workers | Grok: HOLD | **not re-read** |
| Panels, `--cancel`, patch scope | Gemini Neon: HOLD, 13 | Qwen: ACCEPT, 1 minor, fixed after it |
| Keys and `c3 finish` | Kimi: REJECT, 7; GLM: HOLD, 5 (2 refused with reasons) | Gemini Neon: HOLD, 5 (1 major: `c3 work --kick` wrote uncleaned output). Their fixes 11ae077..9aeffe7: **not re-read** |
| Dashboard | Kimi: HOLD, 6 | Grok: HOLD, 2. Their fixes 7c391d7: **not re-read** |
| Session roster | Grok: HOLD, 5 | Kimi: no finding on them |
| Kimi's effort, `doctor --fix` for Z Code and Muse | Kimi: HOLD, 3 | their fixes 65c953b: **not re-read** |
| Counting rules 2 | GLM: ACCEPT; the hub's side Grok: ACCEPT | - |

Tests: whole suite on Linux arm64 at d9a8fd1: 2771 passed, 0 failed, 13 ignored; fmt and clippy clean. After it came the last key fixes
and one line of the panel's plan: their own tests passed, the whole suite runs beside you. GitHub CI at 5d497db: the three Linux
jobs green, Windows still running. No live turn of the release binary yet; it follows before the tag.

## What to decide

1. The fixes marked "not re-read": are they right, and complete for their kind?
2. The combination: does every path that ends a run (normal, stall, `--cancel`, `--kick`, dead run found later, a panel's
   member) clean its files, release its reservation and remove its worktree - and never those of a live run?
3. Cleaning rewrites files: can it lose a reply, a ledger entry or a finding, or leave the task directory through a link?
4. Can a panel or a run end with 0 although a REQUIRED review is missing - through the replacement of a seat, the session's
   own roster, or a cancelled member?
5. Can `c3 finish` commit what it did not name, or leave out a change of a tracked file in silence?
6. The dashboard: data without the key of this run; a write or a request it should not make.
7. A sentence of the section `[0.4.0]` the code does not keep.

## Known limits - no findings

- What the CHANGELOG and the docs list as a known limit is decided.
- `C3_TURN` only names what survived a stop; it does not kill. No Windows Job Objects in this release.
- macOS, the Copilot engine and a local embedder are postponed by the operator.

The patch is large. Start with 1 to 4, spend what is left on 5 to 7. No builds, no tests: they run beside you.
Per finding: file and line, a concrete sequence, the smallest fix. HOLD only for a defect that makes a promise false, loses or
leaks data, or breaks an ordinary run.
