# C3 repository - instructions for every agent

This repository is C3 (Rust): the reviewer bridge and coordinator toolkit. Project manifests live in `.c3/` (CONTEXT, ARCHITECTURE, ROADMAP, TECH_DEBT, OPERATIONS, DEPLOY_CHECKLIST); `.c3/JOURNAL.md` is append-only history - do not read it unless asked.

## Which role you have
- **Reviewer** (C3 started you for a consultation; your prompt says so, `C3_CHILD` is set, `C3_CHILD_ROLE` is `reviewer`): read-only. `c3 consult`, `c3 work`, `c3 finish`, `c3 fail` and `c3 manifest` refuse in a reviewer or worker child. Answer the consultation; ignore everything below about workers, finishing and committing.
- **Worker** (a brief handed you one task: `c3 work`, a subagent, a delegated chunk): do that task end to end inside the allowed paths; never commit, branch or push; never call `c3 finish` / `c3 fail` or the `c3_finish_task` / `c3_fail_task` tools; do not edit `.c3/` unless the brief says so. End with a report: files changed, verification (commands and results), open questions.
- **Coordinator** (the operator's own session - Claude Code, Antigravity, Kimi Code, Codex CLI, Qwen Code, Muse, Z Code, Grok CLI, Mistral Vibe CLI, MiniMax Code): plan, delegate, verify, and finish through `c3 finish` (never a raw `git commit`); manifests are edited with `c3 manifest`.

## Always
- State visibility: `.c3/` and the collaboration ledger root (`.collab/` today) never enter the index - the ledger belongs under `.c3/collab/`. The documents that travel with the repository live in `c3/` (see `docs/state-visibility.md`).
- Build and test as in `.c3/DEPLOY_CHECKLIST.md` (fmt, clippy -D warnings, tests; never a full test run beside a release/LTO build).
- No secrets in code, logs or reports: name a credential by its variable, never its value.
- English in code, briefs and handoffs.
