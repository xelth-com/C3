//! (0.2.19) The ranking table's weekly download: the Arena coding (webdev) board, read from the
//! Hugging Face datasets server ([`ROWS_URL`]) page by page and written to
//! `<codex home>/c3/maintain/arena.json` in the format [`crate::router::arena`] reads (format 1).
//! The table weighs one thing only: the acceptor draw of a standing purpose.
//!
//! It is a second public source of the model step, fetched only for a roster that marks an active
//! acceptor (the table's only reader), and follows the public catalogs exactly
//! ([`super::web`]): the same keyless GET through [`Env::http_get`] (no cookie, no Authorization, no
//! token variable read; the client's own `c3/<version>` User-Agent), the same per-GET deadline and
//! same-origin redirect policy, the same test-mode routing (`C3_MAINTAIN_TEST_HTTP` maps a URL to a
//! file, `C3_MAINTAIN_TEST_HTTP_LOG` records every request), the same cadence (the maintenance
//! pass, every `C3_MAINTAIN_DAYS`, default 7; `c3 maintain --models` forces it) and the same
//! global switches (`C3_MAINTAIN_MODELS=off`, `C3_MODEL_WEB=off` / `"model_web": false`). Its own
//! switch, default ON: `C3_MODEL_RANKING=off` - no download, and the table is not read either
//! (every acceptor ranks equal; the draw line says `switched off`).
//!
//! The pages are read until the split's `num_rows_total` as page 1 reports it - never until a page
//! whose rows were all left out (a category's rows may come in any order). Every page must report
//! that same total and hold exactly the rows left before it (at most [`PAGE_ROWS`]); a page that is
//! short, empty or reports another total before the end fails the download.
//!
//! The answer is UNTRUSTED: at most [`MAX_PAGES`] pages of at most [`PAGE_CAP`] bytes and
//! [`PAGE_ROWS`] rows each; a row
//! is kept only with a clean name ([`clean_name`]), a finite rating within [`RATING_MIN`]..
//! [`RATING_MAX`], category `overall` and the latest publish date among such rows; fewer than
//! [`MIN_ROWS`] kept rows, or any failed page, is a failed download - the old file stays as it is.

use std::path::Path;
use std::time::{Duration, Instant};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Value};

use super::env::Env;
use super::web;

/// The rows endpoint of the board's dataset (the `latest` split of config `webdev`); the caller
/// appends `&offset=<n>&length=<PAGE_ROWS>`.
pub const ROWS_URL: &str = "https://datasets-server.huggingface.co/rows?dataset=lmarena-ai/leaderboard-dataset&config=webdev&split=latest";
/// The dataset named in the written file.
pub const SOURCE: &str = "lmarena-ai/leaderboard-dataset";
/// The licence named in the written file.
pub const LICENSE: &str = "CC-BY-4.0";
/// Rows asked for per page (the server's maximum).
pub const PAGE_ROWS: usize = 100;
/// The most pages one download reads; a split that needs more is a failed download.
pub const MAX_PAGES: usize = 40;
/// The largest page body accepted (bytes); a larger one fails the download.
pub const PAGE_CAP: usize = 2 * 1024 * 1024;
/// The fewest kept rows a download must yield to replace the file.
pub const MIN_ROWS: usize = 20;
/// The longest model name kept (characters).
pub const NAME_MAX: usize = 120;
/// The longest organisation word kept (characters); a longer or unclean one is dropped (`""`).
pub const ORG_MAX: usize = 60;
/// The rating bounds of a kept row.
pub const RATING_MIN: f64 = 300.0;
pub const RATING_MAX: f64 = 4000.0;
/// The most rows a download can write ([`MAX_PAGES`] pages of [`PAGE_ROWS`] rows): the reader
/// refuses a table that holds more ([`crate::router::arena`]).
pub const MAX_ROWS: usize = MAX_PAGES * PAGE_ROWS;
/// The whole download's budget across its pages (each GET has the catalogs' own deadline too).
const TOTAL_BUDGET: Duration = Duration::from_secs(120);

/// The switch, default ON: `C3_MODEL_RANKING=off` turns the download and the reading off.
pub const SWITCH: &str = "C3_MODEL_RANKING";

/// Whether the ranking table is downloaded and read: `C3_MODEL_RANKING=off` (any case) turns both
/// off; default ON.
pub fn enabled() -> bool {
    std::env::var(SWITCH)
        .map(|v| !v.trim().eq_ignore_ascii_case("off"))
        .unwrap_or(true)
}

/// What one refresh did.
#[derive(Debug, Clone, PartialEq)]
pub enum Refresh {
    /// The file was replaced: its publish date and row count.
    Written { publish_date: String, rows: usize },
    /// Nothing was requested (the reason).
    Skipped(String),
    /// The download failed (the reason); the old file is untouched.
    Failed(String),
}

impl Refresh {
    /// The line a pass prints and records in its notes.
    pub fn line(&self) -> String {
        match self {
            Refresh::Written { publish_date, rows } => format!(
                "ranking table: {rows} rows of the Arena coding board of {publish_date} written"
            ),
            Refresh::Skipped(why) => format!("ranking table not fetched ({why})"),
            Refresh::Failed(why) => {
                format!("ranking table not updated ({why}) - the old file stays")
            }
        }
    }
}

/// Download the board into `dir/arena.json` when `on` (the caller's switches: [`enabled`] and the
/// public sources' own), else request nothing. Never panics, never fails the caller: any problem is
/// a [`Refresh::Failed`] and leaves the old file byte for byte.
pub fn refresh(env: &dyn Env, dir: &Path, now: DateTime<Utc>, on: bool) -> Refresh {
    if !on {
        return Refresh::Skipped("switched off".to_string());
    }
    let started = Instant::now();
    let mut kept: Vec<Kept> = Vec::new();
    let mut total: Option<usize> = None;
    let mut offset = 0usize;
    for page in 0..MAX_PAGES {
        if started.elapsed() > TOTAL_BUDGET {
            return Refresh::Failed(format!(
                "over the {}-second budget after {page} page(s)",
                TOTAL_BUDGET.as_secs()
            ));
        }
        let url = format!("{ROWS_URL}&offset={offset}&length={PAGE_ROWS}");
        let Some(body) = web::keyless_get_capped(env, &url, PAGE_CAP) else {
            return Refresh::Failed(format!(
                "page {} did not load (status, timeout, size or network)",
                page + 1
            ));
        };
        let p = match parse_page(&body) {
            Ok(p) => p,
            Err(why) => return Refresh::Failed(format!("page {}: {why}", page + 1)),
        };
        // (F08-1) the total is latched on page 1; every later page must report the same one
        let t = match total {
            None => {
                if p.total > MAX_PAGES * PAGE_ROWS {
                    return Refresh::Failed(format!(
                        "the split holds {} rows, more than {MAX_PAGES} pages",
                        p.total
                    ));
                }
                *total.insert(p.total)
            }
            Some(t) if t != p.total => {
                return Refresh::Failed(format!(
                    "page {} reports {} rows in the split, page 1 reported {t}",
                    page + 1,
                    p.total
                ));
            }
            Some(t) => t,
        };
        // (F08-1) every page holds exactly the rows left before the total, at most PAGE_ROWS: an
        // empty, short or overlong page before the end is an inconsistent answer, never the end
        let want = PAGE_ROWS.min(t.saturating_sub(offset));
        if p.raw != want {
            return Refresh::Failed(match p.raw {
                0 => format!(
                    "page {} holds no row at row {offset} of {t} (the answer ended early)",
                    page + 1
                ),
                n => format!(
                    "page {} holds {n} rows at row {offset} of {t}, {want} expected",
                    page + 1
                ),
            });
        }
        kept.extend(p.kept);
        offset += PAGE_ROWS;
        // (F05-1, F08-1) the split ends at its total only - never at a page whose rows were all
        // left out (another category, a dropped row): the rows of a category may come in any
        // order. A total that is a multiple of PAGE_ROWS ends here without asking for another page.
        if offset >= t {
            return finish(dir, now, kept);
        }
    }
    Refresh::Failed(format!("more than {MAX_PAGES} pages"))
}

/// One row that passed the checks of its page.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    name: String,
    org: String,
    rating: f64,
    votes: i64,
    date: NaiveDate,
}

/// One page as read: the `overall` rows that pass the checks, the split's `num_rows_total` and how
/// many rows the page held at all (kept or not - the pagination counts these).
struct Page {
    kept: Vec<Kept>,
    total: usize,
    raw: usize,
}

/// One page body ([`Page`]). `Err` for a body that is not JSON, has no `rows` array or no
/// `num_rows_total`, or holds more than the [`PAGE_ROWS`] rows asked for.
fn parse_page(body: &str) -> Result<Page, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "not JSON".to_string())?;
    let total = v
        .get("num_rows_total")
        .and_then(Value::as_u64)
        .ok_or_else(|| "no num_rows_total".to_string())? as usize;
    let rows = v
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| "no rows array".to_string())?;
    if rows.len() > PAGE_ROWS {
        return Err(format!(
            "{} rows, more than the {PAGE_ROWS} asked for",
            rows.len()
        ));
    }
    Ok(Page {
        kept: rows.iter().filter_map(kept_row).collect(),
        total,
        raw: rows.len(),
    })
}

/// A row kept: `row.category == "overall"`, a clean `model_name` ([`clean_name`]), a finite JSON
/// number `rating` within the bounds, a `leaderboard_publish_date` of the form `YYYY-MM-DD`. The
/// organisation is kept when it is clean and short, else `""`; `vote_count` when it is a
/// non-negative integer, else 0.
fn kept_row(item: &Value) -> Option<Kept> {
    let r = item.get("row")?;
    if r.get("category")?.as_str()? != "overall" {
        return None;
    }
    let name = clean_name(r.get("model_name")?.as_str()?)?;
    let rating = r.get("rating")?.as_f64().filter(|r| rating_ok(*r))?;
    let date =
        NaiveDate::parse_from_str(r.get("leaderboard_publish_date")?.as_str()?, "%Y-%m-%d").ok()?;
    let org = r
        .get("organization")
        .and_then(Value::as_str)
        .and_then(clean_org)
        .unwrap_or_default();
    let votes = r
        .get("vote_count")
        .and_then(Value::as_i64)
        .filter(|v| *v >= 0)
        .unwrap_or(0);
    Some(Kept {
        name,
        org,
        rating,
        votes,
        date,
    })
}

/// A model name as it is kept: at most [`NAME_MAX`] characters, no control character, not empty
/// once trimmed (the trimmed name). The reader applies the same rule ([`crate::router::arena`]).
pub(crate) fn clean_name(raw: &str) -> Option<String> {
    clean_text(raw, NAME_MAX).filter(|t| !t.is_empty())
}

/// An organisation word as it is kept: at most [`ORG_MAX`] characters, no control character (the
/// trimmed word, possibly empty); `None` when it fails. The download keeps `""` then, the reader
/// leaves the row out.
pub(crate) fn clean_org(raw: &str) -> Option<String> {
    clean_text(raw, ORG_MAX)
}

/// A text of at most `max` characters without a control character (an ANSI escape included),
/// trimmed; `None` otherwise.
pub(crate) fn clean_text(raw: &str, max: usize) -> Option<String> {
    if raw.chars().count() > max || raw.chars().any(char::is_control) {
        return None;
    }
    Some(raw.trim().to_string())
}

/// A rating a row may carry: finite, within [`RATING_MIN`]..[`RATING_MAX`].
pub(crate) fn rating_ok(rating: f64) -> bool {
    rating.is_finite() && (RATING_MIN..=RATING_MAX).contains(&rating)
}

/// Keep the rows of the latest publish date (one per name, the higher rating), check the count and
/// write the file atomically.
fn finish(dir: &Path, now: DateTime<Utc>, kept: Vec<Kept>) -> Refresh {
    let Some(latest) = kept.iter().map(|k| k.date).max() else {
        return Refresh::Failed(format!("no usable row (at least {MIN_ROWS} needed)"));
    };
    let mut rows: Vec<Kept> = Vec::new();
    for k in kept.into_iter().filter(|k| k.date == latest) {
        match rows.iter_mut().find(|r| r.name == k.name) {
            Some(r) if k.rating > r.rating => *r = k,
            Some(_) => {}
            None => rows.push(k),
        }
    }
    if rows.len() < MIN_ROWS {
        return Refresh::Failed(format!(
            "{} usable row(s), at least {MIN_ROWS} needed",
            rows.len()
        ));
    }
    rows.sort_by(|a, b| b.rating.total_cmp(&a.rating));
    let publish_date = latest.format("%Y-%m-%d").to_string();
    let doc = json!({
        "format": 1,
        "source": SOURCE,
        "table": "webdev",
        "category": "overall",
        "license": LICENSE,
        "fetched_at": now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "publish_date": publish_date,
        "rows": rows.iter().map(|r| json!({
            "name": r.name,
            "org": r.org,
            "rating": (r.rating * 10.0).round() / 10.0,
            "votes": r.votes,
        })).collect::<Vec<_>>(),
    });
    let Ok(bytes) = serde_json::to_vec_pretty(&doc) else {
        return Refresh::Failed("the table did not serialise".to_string());
    };
    if std::fs::create_dir_all(dir).is_err() {
        return Refresh::Failed("the maintain directory cannot be created".to_string());
    }
    let path = dir.join(crate::router::arena::FILE_NAME);
    let tmp = dir.join(format!("{}.tmp", crate::router::arena::FILE_NAME));
    if std::fs::write(&tmp, &bytes).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Refresh::Failed("the table cannot be written".to_string());
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Refresh::Failed("the table cannot be moved into place".to_string());
    }
    Refresh::Written {
        publish_date,
        rows: rows.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maintain::env::{GetPolicy, RunResult};
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Answers by URL (unmapped: 404) and records every request with its header count and policy.
    struct FakeHttp {
        pages: HashMap<String, (u16, String)>,
        seen: RefCell<Vec<(String, usize, GetPolicy)>>,
    }
    impl Env for FakeHttp {
        fn run(&self, _p: &str, _a: &[&str], _e: &[(&str, &str)], _c: Option<&Path>) -> RunResult {
            RunResult::default()
        }
        fn http_get(
            &self,
            url: &str,
            headers: &[(&str, &str)],
            policy: GetPolicy,
        ) -> Result<(u16, String), String> {
            self.seen
                .borrow_mut()
                .push((url.to_string(), headers.len(), policy));
            Ok(self.pages.get(url).cloned().unwrap_or((404, String::new())))
        }
    }

    fn page_url(offset: usize) -> String {
        format!("{ROWS_URL}&offset={offset}&length=100")
    }

    fn row(name: &str, rating: f64, category: &str, date: &str) -> Value {
        json!({ "row": {
            "model_name": name, "organization": "acme", "rating": rating, "vote_count": 1000,
            "rank": 1, "category": category, "leaderboard_publish_date": date
        }})
    }

    fn page(rows: Vec<Value>, total: usize) -> String {
        json!({ "features": [], "rows": rows, "num_rows_total": total, "num_rows_per_page": 100, "partial": false })
            .to_string()
    }

    fn fake(pages: Vec<(usize, u16, String)>) -> FakeHttp {
        FakeHttp {
            pages: pages
                .into_iter()
                .map(|(o, s, b)| (page_url(o), (s, b)))
                .collect(),
            seen: RefCell::new(Vec::new()),
        }
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d =
            std::env::temp_dir().join(format!("c3-ranking-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-09T18:30:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    /// Two pages, 131 rows (100 + 31): 30 `overall` rows of 2026-12-08 spread over both pages, older
    /// `overall` rows of 2026-12-01 and rows of another category - only the 30 are kept.
    fn good_pages() -> Vec<(usize, u16, String)> {
        let mut first: Vec<Value> = Vec::new();
        let mut second: Vec<Value> = Vec::new();
        for i in 0..30 {
            let r = row(
                &format!("Model {i}"),
                1500.0 + i as f64 + 0.04,
                "overall",
                "2026-12-08",
            );
            if i < 20 {
                first.push(r);
            } else {
                second.push(r);
            }
        }
        for i in 0..50 {
            first.push(row(&format!("Model {i}"), 1400.0, "overall", "2026-12-01"));
            // at most PAGE_ROWS rows a page: the other category's rows spill onto the second
            let coder = row(&format!("Coder {i}"), 1600.0, "coding", "2026-12-08");
            if i < 30 {
                first.push(coder);
            } else {
                second.push(coder);
            }
        }
        // a later date in another category does not move the publish date
        second.push(row("Model X", 1500.0, "coding", "2026-12-20"));
        assert_eq!(first.len() + second.len(), 131, "fixture size");
        vec![(0, 200, page(first, 131)), (100, 200, page(second, 131))]
    }

    #[test]
    fn a_good_multi_page_answer_writes_the_overall_rows_of_the_latest_date() {
        let dir = temp_dir("good");
        let env = fake(good_pages());
        let r = refresh(&env, &dir, now(), true);
        assert_eq!(
            r,
            Refresh::Written {
                publish_date: "2026-12-08".into(),
                rows: 30
            }
        );
        // the two pages, keyless, under the catalogs' public policy with the page cap
        let seen = env.seen.borrow();
        let urls: Vec<&str> = seen.iter().map(|(u, _, _)| u.as_str()).collect();
        assert_eq!(urls, vec![page_url(0), page_url(100)]);
        assert!(seen.iter().all(|(_, h, p)| *h == 0
            && p.cap == PAGE_CAP
            && p.timeout == web::PUBLIC_GET.timeout
            && p.redirects == web::PUBLIC_GET.redirects));
        // the file stage 1 reads
        let t = crate::router::arena::load_from(&dir.join("arena.json"), now());
        let t = t.table().expect("a table");
        assert_eq!(t.publish_date, "2026-12-08");
        assert_eq!(t.source, SOURCE);
        assert_eq!(
            (t.table.as_str(), t.category.as_str()),
            ("webdev", "overall")
        );
        assert_eq!(t.license, LICENSE);
        assert_eq!(t.fetched_at, now());
        assert_eq!(t.rows.len(), 30);
        assert!(t.rows.iter().all(|r| r.name.starts_with("Model ")));
        // sorted by rating, one decimal
        assert_eq!(t.rows[0].name, "Model 29");
        assert_eq!(t.rows[0].rating, 1529.0);
        assert!(!dir.join("arena.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_download_keeps_the_old_file_byte_for_byte() {
        let old = b"{\"format\":1,\"old\":true}\r\n".to_vec();
        let few: Vec<Value> = (0..5)
            .map(|i| row(&format!("M{i}"), 1500.0, "overall", "2026-12-08"))
            .collect();
        let pages = good_pages();
        // (what, the pages served: offset, status, body)
        type Pages = Vec<(usize, u16, String)>;
        let cases: Vec<(&str, Pages)> = vec![
            ("http 500", vec![(0, 500, pages[0].2.clone())]),
            (
                "second page 500",
                vec![pages[0].clone(), (100, 500, String::new())],
            ),
            (
                "truncated json",
                vec![(0, 200, pages[0].2[..pages[0].2.len() / 2].to_string())],
            ),
            (
                "no rows array",
                vec![(0, 200, r#"{"num_rows_total":10}"#.to_string())],
            ),
            ("five rows", vec![(0, 200, page(few, 5))]),
            ("too many pages", vec![(0, 200, page(vec![], 4001))]),
            ("page too big", vec![(0, 200, " ".repeat(PAGE_CAP + 1))]),
            (
                "a page of more rows than asked for",
                vec![(
                    0,
                    200,
                    page(
                        (0..101)
                            .map(|i| row(&format!("M{i}"), 1500.0, "overall", "2026-12-08"))
                            .collect(),
                        101,
                    ),
                )],
            ),
        ];
        for (what, pages) in cases {
            let dir = temp_dir("fail");
            std::fs::write(dir.join("arena.json"), &old).unwrap();
            let r = refresh(&fake(pages), &dir, now(), true);
            assert!(matches!(r, Refresh::Failed(_)), "{what}: {r:?}");
            assert!(r.line().ends_with(" - the old file stays"), "{what}");
            assert_eq!(
                std::fs::read(dir.join("arena.json")).unwrap(),
                old,
                "{what}"
            );
            assert!(!dir.join("arena.json.tmp").exists(), "{what}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// (F05-1) A page whose rows are all of another category does not end the download: the split
    /// ends at its total, so `overall` rows after such a page are read and written.
    #[test]
    fn a_page_without_an_overall_row_does_not_end_the_download() {
        let mut first: Vec<Value> = (0..15)
            .map(|i| {
                row(
                    &format!("Model {i}"),
                    1500.0 + i as f64,
                    "overall",
                    "2026-12-08",
                )
            })
            .collect();
        first.extend((0..85).map(|i| row(&format!("Coder {i}"), 1600.0, "coding", "2026-12-08")));
        let second: Vec<Value> = (85..185)
            .map(|i| row(&format!("Coder {i}"), 1600.0, "coding", "2026-12-08"))
            .collect();
        let third: Vec<Value> = (0..10)
            .map(|i| {
                row(
                    &format!("Late {i}"),
                    1700.0 + i as f64,
                    "overall",
                    "2026-12-08",
                )
            })
            .collect();
        let dir = temp_dir("late");
        let env = fake(vec![
            (0, 200, page(first, 210)),
            (100, 200, page(second, 210)),
            (200, 200, page(third, 210)),
        ]);
        let r = refresh(&env, &dir, now(), true);
        assert_eq!(
            r,
            Refresh::Written {
                publish_date: "2026-12-08".into(),
                rows: 25
            }
        );
        let urls: Vec<String> = env
            .seen
            .borrow()
            .iter()
            .map(|(u, _, _)| u.clone())
            .collect();
        assert_eq!(urls, vec![page_url(0), page_url(100), page_url(200)]);
        let t = crate::router::arena::load_from(&dir.join("arena.json"), now());
        let t = t.table().expect("a table");
        assert_eq!(t.rows[0].name, "Late 9");
        assert_eq!(
            t.rows
                .iter()
                .filter(|r| r.name.starts_with("Late "))
                .count(),
            10
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `n` `overall` rows of 2026-12-08 named `<prefix> <i>`.
    fn overall(prefix: &str, n: usize) -> Vec<Value> {
        (0..n)
            .map(|i| {
                row(
                    &format!("{prefix} {i}"),
                    1500.0 + i as f64,
                    "overall",
                    "2026-12-08",
                )
            })
            .collect()
    }

    /// (F08-1) An inconsistent answer fails and leaves the old file byte for byte - never a
    /// truncated table: an empty page before the total, a short non-final page, a short or long
    /// last page, a page that reports another total than page 1.
    #[test]
    fn an_inconsistent_answer_fails_and_keeps_the_old_file() {
        let old = b"{\"format\":1,\"old\":true}\n".to_vec();
        // a full first page: 25 `overall` rows and 75 of another category
        let full = || {
            let mut r = overall("Model", 25);
            r.extend((0..75).map(|i| row(&format!("Coder {i}"), 1600.0, "coding", "2026-12-08")));
            r
        };
        // (what, the pages served, a word of the reason, the requests made)
        type Pages = Vec<(usize, u16, String)>;
        let cases: Vec<(&str, Pages, &str, usize)> = vec![
            (
                "25 rows of 300, then an empty page",
                vec![
                    (0, 200, page(overall("Model", 25), 300)),
                    (100, 200, page(vec![], 300)),
                ],
                "holds 25 rows at row 0 of 300, 100 expected",
                1,
            ),
            (
                "a full page of 300, then an empty page",
                vec![(0, 200, page(full(), 300)), (100, 200, page(vec![], 300))],
                "page 2 holds no row at row 100 of 300 (the answer ended early)",
                2,
            ),
            (
                "50 rows of 200",
                vec![(0, 200, page(overall("Model", 50), 200))],
                "holds 50 rows at row 0 of 200, 100 expected",
                1,
            ),
            (
                "a short last page",
                vec![
                    (0, 200, page(full(), 150)),
                    (100, 200, page(overall("Late", 30), 150)),
                ],
                "page 2 holds 30 rows at row 100 of 150, 50 expected",
                2,
            ),
            (
                "a last page longer than the rows left",
                vec![
                    (0, 200, page(full(), 150)),
                    (100, 200, page(overall("Late", 60), 150)),
                ],
                "page 2 holds 60 rows at row 100 of 150, 50 expected",
                2,
            ),
            (
                "a total of 200, then 100",
                vec![
                    (0, 200, page(full(), 200)),
                    (100, 200, page(overall("Late", 100), 100)),
                ],
                "page 2 reports 100 rows in the split, page 1 reported 200",
                2,
            ),
            (
                "a total of 200, then 300",
                vec![
                    (0, 200, page(full(), 200)),
                    (100, 200, page(overall("Late", 100), 300)),
                ],
                "page 2 reports 300 rows in the split, page 1 reported 200",
                2,
            ),
        ];
        for (what, pages, reason, requests) in cases {
            let dir = temp_dir("inconsistent");
            std::fs::write(dir.join("arena.json"), &old).unwrap();
            let env = fake(pages);
            let r = refresh(&env, &dir, now(), true);
            match &r {
                Refresh::Failed(why) => assert!(why.contains(reason), "{what}: {why}"),
                other => panic!("{what}: {other:?}"),
            }
            assert!(r.line().ends_with(" - the old file stays"), "{what}");
            assert_eq!(env.seen.borrow().len(), requests, "{what}");
            assert_eq!(
                std::fs::read(dir.join("arena.json")).unwrap(),
                old,
                "{what}"
            );
            assert!(!dir.join("arena.json.tmp").exists(), "{what}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// (F08-1) A split whose total is a multiple of [`PAGE_ROWS`] ends with its last full page:
    /// no further page is asked for.
    #[test]
    fn a_total_of_whole_pages_ends_without_another_request() {
        let mut first = overall("Model", 25);
        first.extend((0..75).map(|i| row(&format!("Coder {i}"), 1600.0, "coding", "2026-12-08")));
        let second: Vec<Value> = (75..175)
            .map(|i| row(&format!("Coder {i}"), 1600.0, "coding", "2026-12-08"))
            .collect();
        let dir = temp_dir("whole");
        // the third page would be refused if it were asked for (another total)
        let env = fake(vec![
            (0, 200, page(first, 200)),
            (100, 200, page(second, 200)),
            (200, 200, page(overall("Extra", 30), 999)),
        ]);
        let r = refresh(&env, &dir, now(), true);
        assert_eq!(
            r,
            Refresh::Written {
                publish_date: "2026-12-08".into(),
                rows: 25
            }
        );
        let urls: Vec<String> = env
            .seen
            .borrow()
            .iter()
            .map(|(u, _, _)| u.clone())
            .collect();
        assert_eq!(urls, vec![page_url(0), page_url(100)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn switched_off_sends_no_request() {
        let dir = temp_dir("off");
        let env = fake(good_pages());
        let r = refresh(&env, &dir, now(), false);
        assert_eq!(r, Refresh::Skipped("switched off".into()));
        assert!(env.seen.borrow().is_empty());
        assert!(!dir.join("arena.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hostile_row_is_dropped_and_the_rest_is_kept() {
        let mut rows: Vec<Value> = (0..25)
            .map(|i| row(&format!("Model {i}"), 1500.0, "overall", "2026-12-08"))
            .collect();
        rows.push(row("Evil\u{1b}[2J model", 1500.0, "overall", "2026-12-08"));
        rows.push(row("bad\nline", 1500.0, "overall", "2026-12-08"));
        rows.push(row(&"x".repeat(500), 1500.0, "overall", "2026-12-08"));
        rows.push(row("Huge", 1e308, "overall", "2026-12-08"));
        rows.push(row("Tiny", 12.0, "overall", "2026-12-08"));
        rows.push(row("   ", 1500.0, "overall", "2026-12-08"));
        rows.push(json!({ "row": { "model_name": "NaN model", "rating": "NaN",
            "category": "overall", "leaderboard_publish_date": "2026-12-08" } }));
        rows.push(json!({ "row": { "model_name": 42, "rating": 1500.0,
            "category": "overall", "leaderboard_publish_date": "2026-12-08" } }));
        rows.push(json!({ "row": { "model_name": "Bad date", "rating": 1500.0,
            "category": "overall", "leaderboard_publish_date": "9999-99-99" } }));
        rows.push(
            json!({ "row": { "model_name": "Org evil", "organization": "a\u{7}b",
            "rating": 1500.0, "vote_count": -5, "category": "overall",
            "leaderboard_publish_date": "2026-12-08" } }),
        );
        rows.push(json!("not an object"));
        let n = rows.len();
        let dir = temp_dir("hostile");
        let r = refresh(&fake(vec![(0, 200, page(rows, n))]), &dir, now(), true);
        assert_eq!(
            r,
            Refresh::Written {
                publish_date: "2026-12-08".into(),
                rows: 26
            }
        );
        let t = crate::router::arena::load_from(&dir.join("arena.json"), now());
        let t = t.table().expect("a table");
        let evil = t.rows.iter().find(|r| r.name == "Org evil").expect("kept");
        assert_eq!((evil.org.as_str(), evil.votes), ("", 0));
        assert!(t
            .rows
            .iter()
            .all(|r| r.name.chars().count() <= NAME_MAX && !r.name.chars().any(char::is_control)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
