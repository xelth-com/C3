# Delta review: the answers to the two reviews of the qwen engine

Object: `dc75bdd..2492a77` (checked out here). The findings it answers are in `.collab/qwen-030/findings.json` (Gemini 4
Carbon, HOLD: 2 blockers, 3 majors) and `.collab/qwen-030b/findings.json` (yours, ACCEPT). The rest of the engine was
read before; only what the delta changed or broke is the object.

1. For each blocker and major: closed in the code, and does its test fail without the fix? Name file and line.
2. The new parts: the output kept private until the key's value is out of it (every path out: reply, partial, events,
   log, error text, worker record, a kill in the middle); the continuation after a timeout only on a session whose init
   passed; the wait of at most 60 s for the home; the second start when the CLI missed its prompt (can one prompt be
   paid or executed twice, for a worker above all?).
3. A sentence of the CHANGELOG `[Unreleased]` about qwen that the code does not keep.

Give per finding: file and line, a concrete sequence that shows it, the smallest fix. Known limits named in the
CHANGELOG are decided. HOLD only for a defect that leaks the key, lets a reviewer write, or makes a promise false. No
builds, no tests, no live runs. Never print a key.
