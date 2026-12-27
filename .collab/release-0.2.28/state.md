# release-0.2.28 - state

Started 2026-12-27 03:45 on the Orion board (brief: ~/xlt-work/c3/BRIEF-release.md). Coordinator: Claude Opus 5.6.
Limit: nothing that must not be cut from 07:40 on (restart of the board 08:00-09:30).

Scope
- A. The way in for faults, ideas and complaints (roadmap 2026-12-27): session-start line, rule in both skills, `c3 suggest`
  (aliases feedback, report, idea), `--file`, refuse above 8 KiB, the ready command after an internal error.
- B. `coordinate/SKILL.md` below 20,000 characters, a test that holds the limit; the waiting rule names whom it is for.
- C. Workers: a run without a result is no defeat (tech debt 2026-12-25). `c3 work --record`, `--arena` stays as an alias.
- D. "Do not ask for a yes already given" (tech debt 2026-12-25) in the coordinate skill.
- E. Small debts that are ripe (402 balance, wait bound of c3_work, one test for shown names, closed pipe).
Not in: councils (window of the writers, mattpocock/skills, superpowers), anything for Windows only.

04:20 commit 168a26d (candidate, version raised) on local main, pushed as branch release/0.2.28 only; CI dispatched there.
Acceptance running: Fable 2b028a90, GLM-5.4 c01c3061 (brief 07). Tests: ~/xlt-work/c3/tools/run-tests.py (2411 passed; 1 fails
because of this board's git). Next: findings -> fixes -> live turn with the built binary -> records commit -> push main -> CI
green -> tag v0.2.28 -> install -> delete the remote branch. .git/info/exclude holds a temporary block: restore from
~/xlt-work/c3/git-exclude.before at the end.

05:03 Acceptance: Fable ACCEPT (08), GLM-5.4 HOLD (09, one blocker: waiting_quota). All answered in 03e5b8b (branch
release/0.2.28, CI 52054035489). Closure running: GLM fe424d7e (brief 10). Board: clippy + tests of that tree in
~/xlt-work/c3/run2.log. Fresh-session proof done (TECH_DEBT). Next: closure ACCEPT + CI green -> build release binary, live turn
-> records commit -> push main -> CI -> tag.

05:36 GLM-5.4: closure 11 HOLD (key forms, fixed in cd14efe), closure 13 ACCEPT. Release binary of cd14efe: live turn with GLM-5.3-Flash
through zcode, hook line, key refusal, closed pipes - all as meant (~/xlt-work/c3/tools/live.sh, fresh.sh). After it only
wording in CHANGELOG.md. Next: records commit -> push main -> CI green -> tag v0.2.28 -> install.
