# release-0.3.0 - state

Started 2026-12-27 17:25 on the Orion board (brief ~/xlt-work/c3/BRIEF-0.3.md, report ~/xlt-work/c3/REPORT-0.3.md). Coordinator: Claude Opus 5.6.

0.3.0 list (ROADMAP "Version 0.3.0 closes this list"): qwen engine; every engine a worker (done 0.2.21, qwen owed);
council on names / route tree / MCP / A2A; wave A: tree kill (done 0.2.23), run writes on directory handles (open).

Branches and worktrees (C3-hosts/): next = release/next (integration, gaps of 0.2.28), qwen-native, run-handles, agy-window.
All four are worked on by one worker each; merge them into release/next, then one candidate.
Builds: xlt-heavy, CARGO_TARGET_DIR=~/C3/target shared.

17:40 K3.2 Flash seated (#40, #41), proven. idle-compact closed (its .c3 kept in ~/xlt-work/c3/idle-compact-dotc3).
17:31 council `route-tree`: panel 33e82a2c (nine), Astra 59cdebad; brief .collab/route-tree/handoffs/01.
17:31 c3 plugin installed for Claude Code (marketplace = ~/C3).
17:41 council ruling in .collab/route-tree/decision.md; worker on feat/roster-tree builds R1-R7. Merge order: next <- agy-window <- roster-tree <- run-handles <- qwen-native.
Site: arena changes uncommitted in ~/xelth.com (throwaway test zz_throwaway_dump to be removed), version bump after the tag.
17:52 council complete (seven replies); amendments A1-A5 sent to the roster-tree worker. Astra after it: 5h 37 %, week 29 %.
18:40 site: arena commit e929fd7 pushed (124 tests ok; clippy not installed for that toolchain). Version bump of the C3 page owed after the tag.
19:05 resumed after the first run ended with live workers. NEVER end the turn with work owed. Workers resumed by SendMessage; builds through tools/heavy2 (two slots). Site deployed by the Orion session, origin/main there ca25e8c.
19:42 qwen reviews: Gemini Carbon HOLD (2 blocker, 3 major), GLM-5.4 ACCEPT (3 minor); records in C3-hosts/review-qwen/.collab/qwen-030{,b}; rulings sent to the qwen worker. agy-window done, ready to merge.

## 20:16
- gaps (`release/next` 6f19989): worker done, 1493+333 lib tests, clippy, fmt. Reviews running in review-qwen: tasks gaps-0228 (Mistral Large 4), gaps-0228-b (Qwen 4 Max).
  Not done: key forms of Mistral, Z.ai, Kimi, MiniMax, Meta, MiMo - web search was refused to the worker by the permission system; not worked around.
- run-handles (5e877d3, pushed): Linux tests done; CI run 52158136231 for Windows. Reviews in review-agy: run-handles (GLM-5.4), run-handles-b (Gemini 4 Carbon).
- agy-window: Kimi HOLD, Mistral Large ACCEPT (1 minor, 4 notes); worker a13d1cf0d8db92cbd is answering both.
- running: qwen ae30f2b17487927b4 (review answers), roster-tree a0e1fae46a9913f6c (tests).

## 22:45
- release/next = release/0.3.0 = candidate 2effa45 (all branches merged, version 0.3.0). Full Linux run green; CI 52173293368 (Windows running). Live: zcode and qwen turn of the candidate ok.
- Closures: Kimi (mark) ACCEPT, GLM (handles) ACCEPT, GLM (qwen delta) ACCEPT.
- **Astra acceptance: HOLD, 5 blockers, 8 majors, 3 minors** (~/xlt-work/c3/acc/astra1.txt). Fixing: qwen worker 1,2,5,6,9,10,11,13; handles worker 3,14; roster worker 4,7,8,15; me 12,16 (uncommitted in next).
- After the fixes: merge the three branches, candidate.sh, CI, ONE closure by Astra (brief: the 16 findings), records commit, tag. Page update: ~/xlt-work/c3/tools/page-030.py <date> --write.
- After installing: roster line for qwen (#42), only for c3 0.3.0 or later.

15:30 Astra closure on 06107e5: HOLD (4 blocker, 4 major, 2 minor; ~/xlt-work/c3/acc/astra2.txt). RULING: the qwen WORKER loses its endpoint mode (findings 2,3,4 are one class: a worker can put its key anywhere); login mode only, refused up front otherwise. Reviewer keeps endpoint mode, checked at the engine's exit. Worker removes it in qwen-native; coordinator fixes 1,5,6,7,8,9,10 in next.
15:35 all ten answered in release/next (qwen worker endpoint mode removed, 044061d merged). Running: candidate.log, CI on release/0.3.0. Then: second closure by Astra, records, tag.
16:25 candidate 2e9b861; Astra's third pass starts by tools/astra3.sh at 17:16 (quota reset 17:15); CI on release/next
16:50 HEAD moved to 1738d08 (Windows lint in a test); CI restarted
17:33 Astra pass 3 on 1738d08: HOLD 6; 1,2,5,6 fixed, 3+4 rejected (dev build only); Kimi+GLM read, then handoff 09 to Astra
17:55 Astra closure 4 started on 872d2a0 (handoff 09)
17:58 Astra closure stopped at the quota (90 %, resets 22:15); neon.sh 18:04, astra4.sh 22:16
19:09 Neon ACCEPT (2 notes); CI on 872d2a0 started; Astra 22:16
22:23 Astra closure on 872d2a0 (handoff 11): HOLD, one blocker (a stream the live guard refused kept its tool calls), one note
22:56 answered in 4e50be3 + c4f04e6; GLM-5.4 ACCEPT, Gemini 4 Neon ACCEPT (tasks answers5-030, answers5-030-neon)
23:02 **Astra ACCEPT on c4f04e6** (handoff 13; 2 notes, both in TECH_DEBT). Then: records commit, main, CI, tag v0.3.0 (30.12.)
