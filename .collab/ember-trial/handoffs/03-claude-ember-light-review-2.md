# Light review: the ranking-table download (C3 0.2.19)

**Purpose:** diff-review (a trial of a new light reviewer). **Artifact:** `.collab/ember-trial/artifacts/ranking.rs` (shown in full) - a working copy of `crates/c3/src/maintain/ranking.rs`; review it as that file.

## What the file does
`c3 maintain` downloads the public Arena WebDev leaderboard (Hugging Face datasets server,
dataset `lmarena-ai/leaderboard-dataset`, config `webdev`, split `latest`) page by page,
100 rows a page, keeps the `overall` rows, and writes `<codex home>/c3/maintain/arena.json`.
A later reader weighs a draw of reviewers by these ratings.

## Invariants the code must keep
1. A download either writes a complete table or keeps the old file untouched (no partial table).
2. The loop ends only when the rows read reach the total the server announced on the first page;
   a page that is empty, short (before the end), over 100 rows, or announces a different total
   fails the download.
3. Names, organisations and texts are cleaned (length caps, no control characters); ratings must
   be finite and in a sane range; at most `MAX_ROWS` rows.
4. The request carries no cookie, token or user data.

## Ask
Read the file and report real defects only: a way the invariants above can be broken, a panic,
a wrong error path, a test that does not test what its name says. Cite the line. Do not report
style. If you find nothing, say so. Answer as JSON:
`{"verdict": "ACCEPT|HOLD", "findings": [{"id": "F1", "severity": "blocker|major|minor", "location": "file:line", "claim": "...", "evidence": "..."}]}`
