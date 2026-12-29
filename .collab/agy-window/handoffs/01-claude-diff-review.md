# Diff review: allowances about to expire, the coordinator's mark on a worker run (879672d against main 71a945f)

Read-only. `git diff main` without `.collab/`. What it promises stands in CHANGELOG.md under [Unreleased]:
the Claude windows of the Antigravity plan are read (an unstarted window has no reset); `unspent:` line of `c3 providers` and the session
start; `c3 work --recommend` breaks ties within a tier by the window that resets first; `c3 work --mark as_asked|corrected|redone`
(ledger first, then run.json, under the existing locks; refused without a result, in a C3 child, while the run's coordinator lives);
a failed consultation takes no part in `c3 arena`.
Look for: a changed behaviour of 0.2.28 that is not named there; a lock order or a crash between the two writes of a mark that leaves a
run unusable; a wrong or misleading line about an allowance; a reading that blocks a healthy reviewer; a session start that gets slower
or longer than its limit; a claim the code does not keep. Per finding: file, line, input or state, what goes wrong. No style.
