# Closure: the findings on `c3 work --mark` and the allowance that is about to expire

The first reading was of `879672d` (verdict HOLD); the answer is `a88b61f`, contained in the commit checked out here. The findings: (major)
`--mark` took the directory from the id inside `run.json`, not the one `--id` matched; (minor) a mark that only the ledger has was not shown;
(minor) daily windows counted as weekly in `spare_windows`; (note) `--recommend` gave "expires soonest" as the reason when it was not.

Read `git diff 879672d a88b61f -- crates CHANGELOG.md README.md docs` and the code around it. For each: closed, or not, with file and line. Did
a fix bring something new? ACCEPT when all are closed. No builds, no tests.
