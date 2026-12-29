# Council: route names, the self-managing route tree, MCP, A2A - what of it belongs in C3 0.3.0

You are one of several models from different labs asked the same question. Read-only. Answer in one page.

## The operator's words (2026-12-08, translated)
"Not an ordinary list but something soft and managed, like a program managed by an AI: when a new subscription appears the
orchestrator pulls it into the tree; when something is gone, we stopped paying for example, it is deactivated, so that after a
restart the model only knows that something was there, and unneeded information does not spoil the context." "If native engines
exist, work only through them; if they are not installed, use the fallback routes." On talk between agents: "perhaps a simpler
direct way for those who do not connect graphs". On naming: "rename the routes, for example minimax to minimax-codex, and all
the others that work through codex."

## Inputs (read them)
- `.collab/route-tree/context/mcp-digest.md`, `a2a-digest.md`, `frenemy-digest.md` (written 2026-12-08)
- the code: `crates/c3-core/src/roster.rs` (`inactive`, `ext.c3`), `crates/c3/src/providers.rs`, `crates/c3/src/maintain/`,
  `crates/c3/src/mcp/mod.rs`, `crates/c3/src/work/board.rs`, `docs/work-mode.md`

## What exists today (0.2.28, checked in the code by the coordinator)
1. Names: a route label already says lab and route on this machine (`minimax`, `minimax-codex`, `minimax-claude`,
   `anthropic-agy`). It is a convention of the user's files; the code neither proposes nor checks it.
2. Roster: a flat JSON list of 41 entries with stable positions (`#6` is used in commands and notes). `ext.c3.inactive` is a
   list of plan slugs or labels that are kept and hidden; it is edited by hand, holds no date and no reason. `c3 maintain`
   updates engine CLIs and moves a seated model id to its successor by itself; it does not add a new subscription.
   `c3 providers` prints everything on demand; the session start prints one line with who is out.
3. Workers: every engine can be a worker (isolated worktree, apply, revert).
4. Talk: `c3 work` has a pointer-only board per task, in files (`BOARD_NOTE`, `INPUT_REQUIRED`, `POINTER`; at most 280
   characters, untrusted text). A reviewer has no such channel; its reply has a field for open questions.
5. MCP: `c3 mcp` is a stdio server with about 20 tools; it answers `initialize` with whatever version the client asks (default
   2025-06-18). It does not know `server/discover` (revision 2026-07-28), sends no server instructions and has one flat list.

## The coordinator's proposal - attack it
- **P1 names:** keep names a convention; C3 warns in `c3 doctor` when a label hides its route (a codex or claude route whose label
  is the bare lab name). No rename by C3.
- **P2 tree = a view, not a new store.** The roster file stays the one source and stays flat, positions stay. `c3 roster` prints
  the tree lab -> native route -> fallback routes with counts, and one line per tombstone (what, since when, why);
  `c3 roster <lab>` expands a node; `c3 roster off <plan|label> --why "<text>"` and `on` write `ext.c3.inactive` with date and reason
  (backup, atomic write). No model edits the file by itself; the coordinator runs the command.
- **P3 discovery** only reports: `c3 roster` lists engines that are installed and signed in, and models a plan's CLI declares, that no
  entry covers. It adds nothing without the command `c3 roster add`.
- **P4 native first:** when a lab has a usable native route, its fallback routes are drawn only when the native one is out
  or when they are named. Today plan sharing and `on_request` do part of this.
- **P5 MCP:** answer both eras (`server/discover` beside `initialize`), send short server instructions, one `c3_roster` tool that
  expands a node; no server-side tool router.
- **P6 A2A:** vocabulary only. The board is the simple tier. No transport, no agent card document, no database in 0.3.0.

## Decide
For each of P1 to P6: KEEP, CHANGE (say exactly how) or DROP, with the reason in one or two sentences and, where you know one, a
counterexample in this code. Then:
- **A.** Which of them must be IN 0.3.0 for the operator's wish to be met honestly, and which are better after it? The release also
  brings the native Qwen engine and writes bound to directory handles; every extra mechanism is new surface for the acceptance.
- **B.** The one failure you would fear most in P2 to P4 and the test that would catch it.
- **C.** Anything in the operator's words that this proposal quietly leaves out.
