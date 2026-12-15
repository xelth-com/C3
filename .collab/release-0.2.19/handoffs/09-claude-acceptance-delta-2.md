# Acceptance delta 2: 0.2.19 after your ACCEPT with F08-1 and F08-2 (handoff 08)

**Purpose:** acceptance before the tag `v0.2.19`. **Range of this delta:** `8a715bc..0162729` (one
commit, `crates/c3/src/maintain/ranking.rs`, `crates/c3/src/router/arena.rs`, one CHANGELOG line).
**Reply:** under 400 words; verdict ACCEPT or HOLD; findings with file and line.

## Your findings and what was done

- **F08-1:** `refresh` latches the total of page 1; a later page reporting another total, an empty
  page before the end, a short page, or a page with more rows than are left fails the download and
  keeps the old file byte for byte; the loop ends only at `offset >= total` (a total of whole
  pages makes no extra request). Tests `an_inconsistent_answer_fails_and_keeps_the_old_file` (seven
  cases) and `a_total_of_whole_pages_ends_without_another_request`. The real split as downloaded
  on 2026-12-09 (718 rows: seven pages of 100, one of 18, `num_rows_total` 718 on every page)
  passes these rules.
- **F08-2:** the lab retry tries the name as written first (no effort preference), then the name
  without its effort suffix with the effort picking the variant. Test
  `the_lab_retry_tries_the_name_as_written_first`.

## Decide

1. Are F08-1 and F08-2 closed? 2. Can the stricter page rules refuse a well-formed answer of the
real datasets server (the last page, `partial`, a split whose total is a multiple of 100)?

## Rules

Read-only. No network requests.
