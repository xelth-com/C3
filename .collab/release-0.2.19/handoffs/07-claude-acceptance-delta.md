# Acceptance delta: 0.2.19 after your HOLD (handoff 05)

**Purpose:** acceptance before the tag `v0.2.19`. **Range of this delta:** `e914b12..8a715bc` (one
commit). Your earlier reply is `.collab/release-0.2.19/handoffs/05-agy-acceptance-gemini.md`.
**Reply:** under 600 words; verdict ACCEPT or HOLD; findings with file and line.

## Your findings and what was done

- **F05-1** (download stops on a page with zero kept rows): `crates/c3/src/maintain/ranking.rs`
  `parse_page` returns a `Page { kept, total, raw }`; `refresh` stops only at `offset >= total` or
  `raw == 0`; a page holding more rows than the 100 asked for is refused. Test
  `a_page_without_an_overall_row_does_not_end_the_download` (middle page only `coding` rows; the
  last page's rows are written). For the record: today's real split lists all 166 `overall` rows
  on its first two pages, so the old code worked by luck.
- **F05-2** (cross-lab match in the lab retry): `crates/c3/src/router/arena.rs`
  `agreed_lab_words` - the retry pairs a row only when its `org` agrees with one of the entry's labs
  (aliases `moonshot`/`kimi`, `zai`/`zhipu`) and strips only that lab's words; a row without an org
  or an entry without a lab gets exact keys only. Your four negative cases plus `k3.1-pro` without
  a lab are `None` in the tests; the roster's real models still match.

Also in this commit (MiniMax's minor findings, handoff 06): `--panel-order roster` on the acceptor
draw takes the first available acceptor (`crates/c3/src/panel/run.rs`); `c3 maintain` leaves out
the stored ranking note for a roster without an active acceptor (`crates/c3/src/maintain/mod.rs`).

## Decide

1. Are F05-1 and F05-2 closed by the code and its tests? Can the new lab-agreement rule still pair
   two different models, or does it lose a correct match the roster relies on (Kimi K3.1 Pro,
   Gemini 4 Neon, GLM-5.4, Qwen4-Max, MiMo-V2.6-Pro)?
2. Does the pagination change open a new problem (an endless loop, reading past `MAX_PAGES`, a
   truncated table written as good)?
3. Does the CHANGELOG section 0.2.19 still claim only what the code shows?

## Rules

Read-only. No network requests.
