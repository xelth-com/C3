//! (0.2.19) The ranking table of the acceptor draw: the Arena coding (webdev) board, read from
//! `<codex home>/c3/maintain/arena.json`. Pure functions and one file read - no network (the weekly
//! download is `c3 maintain`'s, [`crate::maintain::ranking`]; `C3_MODEL_RANKING=off` stops both).
//!
//! The file (format 1): `{ "format": 1, "source": "...", "table": "webdev", "category": "overall",
//! "license": "CC-BY-4.0", "fetched_at": "<RFC 3339>", "publish_date": "YYYY-MM-DD", "rows": [ {
//! "name": "...", "org": "...", "rating": 1758.6, "votes": 3933 } ] }`. The file is untrusted like
//! the download's answer and is judged by the download's own rules ([`parse_table`]). A missing
//! file, one larger than [`MAX_FILE_BYTES`], JSON that does not parse, another `format`, an unclean
//! metadata string, a `fetched_at` more than a day ahead or older than [`MAX_AGE_DAYS`] days, too
//! many rows, or no usable row is no table: every rank factor is 1.0 and the note says why. Never an
//! error that stops a consultation.
//!
//! A roster entry meets its board row by name ([`match_row`]): the entry's `ext.c3.arena` names the
//! row exactly (case-insensitive, trimmed); otherwise both names are normalised (a board name loses
//! its trailing `(...)` variant tag and a trailing 6- or 8-digit date; a roster model loses a
//! `vendor/` prefix, a trailing `[1m]`, a trailing effort suffix and a trailing 4-, 6- or 8-digit
//! date; both are lower-cased to letters and digits) and equal keys match. When nothing matches, a
//! row may still be met with a lab word stripped from the front of either key - but only a row
//! whose `org` agrees with one of the entry's labs (`moonshot` and `kimi`, `zai` and `zhipu` count
//! as one lab), and only that one lab's words are stripped (`k3.1-pro` of lab `kimi` meets `Kimi
//! K3.1 Pro`, while `openai-m3` of lab `openai` never meets minimax's `MiniMax-M3`). A row without
//! an org, or an entry without a lab, is met by its exact key only. When the keys meet several rows - the variants of ONE model - the
//! row whose variant tag names the roster's effort wins; the SAME model at an effort the board does
//! not list (`gemini-4-neon-high` while the board lists only `Gemini 4 Neon (xHigh)`) takes that
//! model's highest-rated variant row. Nothing fuzzier: different models never match (no similarity,
//! no family, no other prefix than the lab word) - a wrong match is worse than none.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::maintain::ranking;

/// The table's file name under `<codex home>/c3/maintain/`.
pub const FILE_NAME: &str = "arena.json";
/// A table fetched longer ago than this is stale: no table.
pub const MAX_AGE_DAYS: i64 = 35;
/// The largest file read (bytes); a larger one is no table, and it is not read whole. The download
/// writes at most [`ranking::MAX_ROWS`] (4000) rows of at most about 830 bytes each (a 120-character
/// name and a 60-character org at 4 UTF-8 bytes a character, plus the pretty-printed keys and
/// numbers): about 3.3 MB at the very most, a real table well under 1 MB. 8 MiB is clearly above
/// anything the download can write.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// The attribution line `c3 router explain` prints with the table's numbers.
pub const ATTRIBUTION: &str =
    "Arena leaderboard dataset (lmarena-ai/leaderboard-dataset, CC BY 4.0)";
/// The rank factor's bounds.
pub const FACTOR_MIN: f64 = 0.10;
pub const FACTOR_MAX: f64 = 1.0;

/// The roster model's effort suffixes (`-high`), dropped before the names are compared.
const EFFORT_SUFFIXES: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// Lab words that name one lab on the board and in the roster (the board's `org` and a roster lab
/// or brand): they agree, and both are stripped when either is. Kept to the pairs a roster really
/// meets (the vendor table names z.ai's models `zhipu`, the board `zai`).
const LAB_ALIASES: &[(&str, &str)] = &[("moonshot", "kimi"), ("zai", "zhipu")];

/// One row of the board.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaRow {
    pub name: String,
    pub org: String,
    pub rating: f64,
    pub votes: i64,
}

/// A loaded, fresh table.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaTable {
    pub source: String,
    pub table: String,
    pub category: String,
    pub license: String,
    pub fetched_at: DateTime<Utc>,
    pub publish_date: String,
    pub rows: Vec<ArenaRow>,
}

/// The ranking a draw weighs with: a table, or why there is none (every factor 1.0).
#[derive(Debug, Clone, PartialEq)]
pub enum Ranking {
    Table(ArenaTable),
    None(String),
}

impl Ranking {
    /// The table, when there is one.
    pub fn table(&self) -> Option<&ArenaTable> {
        match self {
            Ranking::Table(t) => Some(t),
            Ranking::None(_) => None,
        }
    }

    /// The note of the draw line: `Arena coding board of <publish_date>`, or `no ranking table -
    /// equal ranks (<why>)`.
    pub fn note(&self) -> String {
        match self {
            Ranking::Table(t) => format!("Arena coding board of {}", t.publish_date),
            Ranking::None(why) => format!("no ranking table - equal ranks ({why})"),
        }
    }

    /// The source line `c3 router explain` prints: the table's source, publish date and licence,
    /// with the attribution - or why there is no table.
    pub fn source_line(&self) -> String {
        match self {
            Ranking::Table(t) => format!(
                "ranking table: {ATTRIBUTION} - source {}, table {}/{}, published {}, licence {}, fetched {}",
                t.source,
                t.table,
                t.category,
                t.publish_date,
                t.license,
                t.fetched_at.format("%Y-%m-%d")
            ),
            Ranking::None(why) => {
                format!("ranking table: none ({why}) - every acceptor ranks equal (factor 1.0)")
            }
        }
    }
}

/// (0.2.19) The one line `c3 maintain` prints about the table the acceptor draw reads now:
/// `ranking table: Arena coding board of <publish_date>, fetched <date>, <n> rows`, or
/// `ranking table: none (<why>)`.
pub fn status_line(r: &Ranking) -> String {
    match r {
        Ranking::Table(t) => format!(
            "ranking table: Arena coding board of {}, fetched {}, {} rows",
            t.publish_date,
            t.fetched_at.format("%Y-%m-%d"),
            t.rows.len()
        ),
        Ranking::None(why) => format!("ranking table: none ({why})"),
    }
}

/// `<codex home>/c3/maintain/arena.json`; `None` when no codex home resolves.
pub fn table_path() -> Option<PathBuf> {
    crate::maintain::state_dir().map(|d| d.join(FILE_NAME))
}

/// The ranking of the machine's table ([`table_path`]) at `now`. (0.2.19) `C3_MODEL_RANKING=off`
/// ([`crate::maintain::ranking::enabled`]): no table is read - `switched off`.
pub fn load(now: DateTime<Utc>) -> Ranking {
    if !crate::maintain::ranking::enabled() {
        return Ranking::None("switched off".to_string());
    }
    match table_path() {
        Some(p) => load_from(&p, now),
        None => Ranking::None("no codex home".to_string()),
    }
}

/// The ranking of the table at `path` at `now`. A file larger than [`MAX_FILE_BYTES`] is not read
/// (no table).
pub fn load_from(path: &Path, now: DateTime<Utc>) -> Ranking {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return Ranking::None(format!("no {FILE_NAME} under <codex home>/c3/maintain"));
    };
    let too_large = || Ranking::None(format!("{FILE_NAME} is larger than {MAX_FILE_BYTES} bytes"));
    if file.metadata().is_ok_and(|m| m.len() > MAX_FILE_BYTES) {
        return too_large();
    }
    let mut text = String::new();
    if file
        .take(MAX_FILE_BYTES + 1)
        .read_to_string(&mut text)
        .is_err()
    {
        return Ranking::None(format!("{FILE_NAME} cannot be read as UTF-8 text"));
    }
    if text.len() as u64 > MAX_FILE_BYTES {
        return too_large();
    }
    match parse_table(&text, now) {
        Ok(t) => Ranking::Table(t),
        Err(why) => Ranking::None(why),
    }
}

/// Parse a table's text and judge it at `now`: `Err(why)` for JSON that does not parse, another
/// `format`, a metadata string (`source`, `table`, `category`, `license`, `publish_date`) with a
/// control character or longer than [`ranking::NAME_MAX`] characters, a missing or unreadable
/// `fetched_at`, one more than a day in the future, a table older than [`MAX_AGE_DAYS`] days, more
/// than [`ranking::MAX_ROWS`] rows, or no usable row. The file is untrusted like the download's
/// answer, so a row is judged by the download's own rules ([`crate::maintain::ranking`]): a clean
/// `name` (at most [`ranking::NAME_MAX`] characters, no control character, not empty), an `org`
/// that is absent or clean (at most [`ranking::ORG_MAX`] characters, no control character) and a
/// finite `rating` within [`ranking::RATING_MIN`]..[`ranking::RATING_MAX`]; other rows are left
/// out. A reason never quotes the file's text.
pub fn parse_table(text: &str, now: DateTime<Utc>) -> Result<ArenaTable, String> {
    let v: Value =
        serde_json::from_str(text).map_err(|_| format!("{FILE_NAME} does not parse as JSON"))?;
    if v.get("format").and_then(Value::as_i64) != Some(1) {
        return Err(format!("{FILE_NAME} is not format 1"));
    }
    let s = |k: &str| -> Result<String, String> {
        let raw = v.get(k).and_then(Value::as_str).unwrap_or("");
        ranking::clean_text(raw, ranking::NAME_MAX).ok_or_else(|| {
            format!(
                "{FILE_NAME}: {k} holds a control character or is longer than {} characters",
                ranking::NAME_MAX
            )
        })
    };
    let (source, table, category, license, publish_date) = (
        s("source")?,
        s("table")?,
        s("category")?,
        s("license")?,
        s("publish_date")?,
    );
    let fetched_at = DateTime::parse_from_rfc3339(&s("fetched_at")?)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|_| format!("{FILE_NAME} has no readable fetched_at"))?;
    if fetched_at - now > chrono::Duration::days(1) {
        return Err(format!("{FILE_NAME}: fetched_at lies in the future"));
    }
    let age_days = (now - fetched_at).num_days();
    if now - fetched_at > chrono::Duration::days(MAX_AGE_DAYS) {
        return Err(format!(
            "{FILE_NAME} is stale: fetched {age_days} days ago (at most {MAX_AGE_DAYS})"
        ));
    }
    let raw_rows = v.get("rows").and_then(Value::as_array);
    if raw_rows.is_some_and(|a| a.len() > ranking::MAX_ROWS) {
        return Err(format!(
            "{FILE_NAME} holds more than {} rows",
            ranking::MAX_ROWS
        ));
    }
    let rows: Vec<ArenaRow> = raw_rows
        .map(|a| a.iter().filter_map(table_row).collect())
        .unwrap_or_default();
    if rows.is_empty() {
        return Err(format!("{FILE_NAME} has no rows"));
    }
    Ok(ArenaTable {
        source,
        table,
        category,
        license,
        fetched_at,
        publish_date,
        rows,
    })
}

/// One row of the file by the download's rules ([`parse_table`]), or `None` (left out).
fn table_row(r: &Value) -> Option<ArenaRow> {
    let name = ranking::clean_name(r.get("name")?.as_str()?)?;
    let rating = r
        .get("rating")?
        .as_f64()
        .filter(|x| ranking::rating_ok(*x))?;
    let org = match r.get("org") {
        None | Some(Value::Null) => String::new(),
        Some(o) => ranking::clean_org(o.as_str()?)?,
    };
    Some(ArenaRow {
        name,
        org,
        rating,
        votes: r.get("votes").and_then(Value::as_i64).unwrap_or(0),
    })
}

/// Lower-case, letters and digits only.
fn alnum_lower(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `s` without a trailing `-<digits>` whose digit count is one of `lens`.
fn strip_trailing_date<'a>(s: &'a str, lens: &[usize]) -> &'a str {
    if let Some((head, tail)) = s.rsplit_once('-') {
        if lens.contains(&tail.len()) && tail.chars().all(|c| c.is_ascii_digit()) {
            return head;
        }
    }
    s
}

/// A board name's key and its variant tag (the trailing `(...)`, `""` when none): `Gemini 4 Neon
/// (xHigh)` -> (`gemini4neon`, `xHigh`), `DeepSeek-V4.1-Flash-20261017 (Max)` ->
/// (`deepseekv41flash`, `Max`).
pub fn board_key(name: &str) -> (String, String) {
    let mut base = name.trim();
    let mut variant = String::new();
    if base.ends_with(')') {
        if let Some(open) = base.rfind('(') {
            variant = base[open + 1..base.len() - 1].trim().to_string();
            base = base[..open].trim_end();
        }
    }
    let base = strip_trailing_date(base, &[6, 8]);
    (alnum_lower(base), variant)
}

/// A roster model's keys: `full` keeps an effort-looking suffix (a model may be NAMED so -
/// `qwen4-max`), `stripped` drops it (`effort` is what it dropped, lower-case, `""` when none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelKeys {
    pub full: String,
    pub stripped: String,
    pub effort: String,
}

/// [`ModelKeys`] of a roster model: a `vendor/` prefix, a trailing `[1m]`, (for `stripped`) a
/// trailing effort suffix and a trailing 4-, 6- or 8-digit date are dropped before the key is taken.
pub fn model_keys(model: &str) -> ModelKeys {
    let mut m = model.trim();
    if let Some((_, last)) = m.rsplit_once('/') {
        m = last;
    }
    let m = match m.len().checked_sub(4).and_then(|cut| m.get(cut..)) {
        Some(tail) if tail.eq_ignore_ascii_case("[1m]") => &m[..m.len() - 4],
        _ => m,
    };
    let full = alnum_lower(strip_trailing_date(m, &[4, 6, 8]));
    let mut effort = String::new();
    let mut base = m;
    if let Some((head, tail)) = m.rsplit_once('-') {
        let t = tail.to_lowercase();
        if EFFORT_SUFFIXES.contains(&t.as_str()) && !head.is_empty() {
            effort = t;
            base = head;
        }
    }
    let stripped = alnum_lower(strip_trailing_date(base, &[4, 6, 8]));
    ModelKeys {
        full,
        stripped,
        effort,
    }
}

/// `key` and every form of it with one of `words` stripped from its front (a non-empty rest).
fn prefix_forms(key: &str, words: &[String]) -> Vec<String> {
    let mut forms = vec![key.to_string()];
    for w in words {
        if !w.is_empty() && key.len() > w.len() && key.starts_with(w.as_str()) {
            let f = key[w.len()..].to_string();
            if !forms.contains(&f) {
                forms.push(f);
            }
        }
    }
    forms
}

/// One lab's words as keys (letters and digits, lower-case): the lab itself and its aliases
/// ([`LAB_ALIASES`]); empty for an empty lab.
fn lab_group(lab: &str) -> Vec<String> {
    let w = alnum_lower(lab);
    if w.is_empty() {
        return Vec::new();
    }
    let mut words = vec![w.clone()];
    for (a, b) in LAB_ALIASES {
        let alias = if w == *a {
            b
        } else if w == *b {
            a
        } else {
            continue;
        };
        if !words.iter().any(|x| x == alias) {
            words.push(alias.to_string());
        }
    }
    words
}

/// (F05-2) The lab words the retry may strip for a board row: the words of the ONE entry lab that
/// agrees with the row's `org` (aliases counted on both sides); `None` when the row names no org,
/// the entry no lab, or none of its labs agrees - then the row is met by its exact key only.
fn agreed_lab_words(org: &str, labs: &[String]) -> Option<Vec<String>> {
    let org_words = lab_group(org);
    if org_words.is_empty() {
        return None;
    }
    labs.iter()
        .map(|l| lab_group(l))
        .find(|g| g.iter().any(|w| org_words.contains(w)))
}

/// The board row a roster entry's model meets, or `None` ([`board_key`], [`model_keys`]). `labs` are
/// the entry's lab words (its declared lab, the lab the vendor table gives its model); `arena` is its
/// `ext.c3.arena` (then only the row of exactly that name, case-insensitive and trimmed, matches).
/// The exact keys first (the name as written, then without its effort suffix); then the lab retry
/// (F05-2): a row whose `org` agrees with one of `labs` ([`agreed_lab_words`], aliases counted) is
/// compared with that lab's words stripped from the front of both keys, in the same order (F08-2:
/// the name as written first, then without its effort suffix) - a row of another lab, a row without
/// an org, or an entry without a lab gets no retry.
/// Several matching rows - the variants of one model, whose keys are equal once the variant tag is
/// dropped: the one whose variant tag's first word equals the model's effort suffix, else the
/// highest rating (the first on a tie). So the SAME model at an effort level the board does not list
/// takes that model's highest-rated variant row (`gemini-4-neon-high` meets `Gemini 4 Neon (xHigh)`
/// when no `(High)` row exists); different models never match, since their keys differ.
pub fn match_row<'a>(
    table: &'a ArenaTable,
    model: &str,
    labs: &[String],
    arena: Option<&str>,
) -> Option<&'a ArenaRow> {
    if let Some(name) = arena {
        let want = name.trim().to_lowercase();
        return table
            .rows
            .iter()
            .find(|r| r.name.trim().to_lowercase() == want);
    }
    let mk = model_keys(model);
    if mk.full.is_empty() {
        return None;
    }
    let keyed: Vec<(&ArenaRow, String, String)> = table
        .rows
        .iter()
        .map(|r| {
            let (k, v) = board_key(&r.name);
            (r, k, v)
        })
        .collect();
    let direct = |key: &str| -> Vec<(&ArenaRow, String)> {
        keyed
            .iter()
            .filter(|(_, k, _)| k == key)
            .map(|(r, _, v)| (*r, v.clone()))
            .collect()
    };
    // the name as written first (a model may be NAMED `-max`), then without its effort suffix
    let mut effort = "";
    let mut hits = direct(&mk.full);
    if hits.is_empty() && mk.stripped != mk.full {
        hits = direct(&mk.stripped);
        effort = &mk.effort;
    }
    // (F05-2) the lab retry: only rows whose org agrees with one of the entry's labs, that lab's
    // words stripped from the front of both keys
    let retry = |key: &str| -> Vec<(&ArenaRow, String)> {
        keyed
            .iter()
            .filter(|(r, bk, _)| {
                let Some(words) = agreed_lab_words(&r.org, labs) else {
                    return false;
                };
                let mine = prefix_forms(key, &words);
                prefix_forms(bk, &words).iter().any(|b| mine.contains(b))
            })
            .map(|(r, _, v)| (*r, v.clone()))
            .collect()
    };
    // (F08-2) in the direct pass's order: the name as written first, then without its effort
    // suffix - a row named with the suffix wins over a variant row of the bare name
    if hits.is_empty() {
        effort = "";
        hits = retry(&mk.full);
        if hits.is_empty() && mk.stripped != mk.full {
            hits = retry(&mk.stripped);
            effort = &mk.effort;
        }
    }
    if hits.is_empty() {
        return None;
    }
    if !effort.is_empty() {
        if let Some((r, _)) = hits.iter().find(|(_, v)| {
            v.split(',')
                .next()
                .is_some_and(|w| w.trim().eq_ignore_ascii_case(effort))
        }) {
            return Some(r);
        }
    }
    let mut best: Option<&ArenaRow> = None;
    for (r, _) in &hits {
        if best.is_none_or(|b| r.rating > b.rating) {
            best = Some(r);
        }
    }
    best
}

/// The board row of a roster entry: [`match_row`] on the entry's resolved `model` with its labs (the
/// declared lab and the vendor table's lab of the model) and its `ext.c3.arena`.
pub fn entry_row<'a>(
    table: &'a ArenaTable,
    entry: &c3_core::roster::RosterEntry,
    model: &str,
) -> Option<&'a ArenaRow> {
    let mut labs: Vec<String> = Vec::new();
    if !entry.lab.trim().is_empty() {
        labs.push(entry.lab.trim().to_lowercase());
    }
    let vendor = crate::panel::plan::model_lab(model);
    if !vendor.is_empty() && !labs.contains(&vendor) {
        labs.push(vendor);
    }
    match_row(table, model, &labs, entry.arena.as_deref())
}

/// The rank factor of each candidate of ONE draw from its board rating (`None`: no row):
/// `10^((rating - top) / 400)`, `top` the highest rating among the matched candidates, clamped to
/// [`FACTOR_MIN`]..[`FACTOR_MAX`]; a candidate without a row takes the median factor of the matched
/// ones (1.0 when none matched).
pub fn rank_factors(ratings: &[Option<f64>]) -> Vec<f64> {
    let matched: Vec<f64> = ratings
        .iter()
        .flatten()
        .copied()
        .filter(|r| r.is_finite())
        .collect();
    if matched.is_empty() {
        return vec![1.0; ratings.len()];
    }
    let top = matched.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let factor = |r: f64| 10f64.powf((r - top) / 400.0).clamp(FACTOR_MIN, FACTOR_MAX);
    let mut fs: Vec<f64> = matched.iter().map(|&r| factor(r)).collect();
    fs.sort_by(|a, b| a.total_cmp(b));
    let n = fs.len();
    let median = if n % 2 == 1 {
        fs[n / 2]
    } else {
        (fs[n / 2 - 1] + fs[n / 2]) / 2.0
    };
    ratings
        .iter()
        .map(|r| match r {
            Some(r) if r.is_finite() => factor(*r),
            _ => median,
        })
        .collect()
}

/// (0.2.19) One acceptor's weight in a draw and its two parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcceptorWeight {
    /// The rank factor ([`rank_factors`] over the draw's candidates).
    pub rank: f64,
    /// The plan's budget multiplier, used directly (`budget::multipliers_for`, clamped 0.25..2.0
    /// there); a value that is not finite and positive counts 1.0.
    pub budget: f64,
    /// `rank * budget`.
    pub weight: f64,
}

/// (0.2.19) The acceptor weight of each candidate of ONE draw: `rank factor x budget multiplier`,
/// `ratings[i]` its board rating (`None`: no row) and `budgets[i]` its plan multiplier.
pub fn acceptor_weights(ratings: &[Option<f64>], budgets: &[f64]) -> Vec<AcceptorWeight> {
    rank_factors(ratings)
        .into_iter()
        .enumerate()
        .map(|(i, rank)| {
            let budget = budgets
                .get(i)
                .copied()
                .filter(|b| b.is_finite() && *b > 0.0)
                .unwrap_or(1.0);
            AcceptorWeight {
                rank,
                budget,
                weight: rank * budget,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_text() -> String {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("arena_webdev_2026-12-08.json");
        std::fs::read_to_string(p).unwrap()
    }

    fn at(rfc: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(rfc)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn fixture() -> ArenaTable {
        parse_table(&fixture_text(), at("2026-12-10T00:00:00Z")).unwrap()
    }

    #[test]
    fn the_fixture_parses_with_its_source_and_licence() {
        let t = fixture();
        assert_eq!(t.source, "lmarena-ai/leaderboard-dataset");
        assert_eq!(t.license, "CC-BY-4.0");
        assert_eq!(t.table, "webdev");
        assert_eq!(t.publish_date, "2026-12-08");
        assert!(t.rows.len() > 100);
        let r = Ranking::Table(t);
        assert_eq!(r.note(), "Arena coding board of 2026-12-08");
        assert!(r.source_line().contains(ATTRIBUTION));
        assert!(r
            .source_line()
            .contains("published 2026-12-08, licence CC-BY-4.0"));
    }

    // The expected matches of the brief, on the 2026-12-08 board.
    #[test]
    fn roster_models_meet_their_board_rows() {
        let t = fixture();
        let labs = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // (roster model, its labs, its `ext.c3.arena`, the expected row and rating)
        type Case<'a> = (
            &'a str,
            &'a [&'a str],
            Option<&'a str>,
            Option<(&'a str, f64)>,
        );
        let cases: &[Case] = &[
            (
                "gemini-4-neon-high",
                &["google"],
                None,
                Some(("Gemini 4 Neon (xHigh)", 1758.9)),
            ),
            (
                "gemini-4-carbon-high",
                &["google"],
                None,
                Some(("Gemini 4 Carbon (High)", 1758.1)),
            ),
            (
                "gemini-4-hydrogen-high",
                &["google"],
                None,
                Some(("Gemini 4 Hydrogen (xHigh)", 1700.3)),
            ),
            (
                "gpt-6.2-astra",
                &["openai"],
                None,
                Some(("GPT-6.2 Astra (Max)", 1769.3)),
            ),
            (
                "gpt-6.2-sol",
                &["openai"],
                None,
                Some(("GPT-6.2 Sol (Max)", 1752.9)),
            ),
            ("GLM-5.4", &["zhipu"], None, Some(("GLM-5.4 (Max)", 1688.3))),
            (
                "GLM-5.3-Flash",
                &["zhipu"],
                None,
                Some(("GLM-5.3-Flash", 1612.4)),
            ),
            (
                "zai-glm-5-3",
                &["zai"],
                None,
                Some(("GLM-5.3 (Max)", 1621.9)),
            ),
            (
                "zai-glm-5-3",
                &["zhipu"],
                None,
                Some(("GLM-5.3 (Max)", 1621.9)),
            ),
            (
                "qwen4-max",
                &["alibaba"],
                None,
                Some(("Qwen4-Max (xHigh)", 1743.9)),
            ),
            (
                "k3.1-pro",
                &["kimi"],
                None,
                Some(("Kimi K3.1 Pro (Max)", 1680.1)),
            ),
            (
                "k3.1-pro",
                &["moonshot"],
                None,
                Some(("Kimi K3.1 Pro (Max)", 1680.1)),
            ),
            (
                "grok-4.7",
                &["xai"],
                None,
                Some(("Grok 4.7 (xHigh)", 1639.7)),
            ),
            (
                "mistral-large-4",
                &["mistral"],
                None,
                Some(("Mistral Large 4", 1569.5)),
            ),
            (
                "mimo-v2.6-pro",
                &["xiaomi"],
                None,
                Some(("MiMo-V2.6-Pro", 1625.4)),
            ),
            (
                "deepseek-v4-1-flash-1017",
                &["deepseek"],
                None,
                Some(("DeepSeek-V4.1-Flash-20261017 (Max)", 1658.7)),
            ),
            (
                "claude-opus-5-5",
                &["anthropic"],
                None,
                Some(("Claude Opus 5.5 (Max)", 1817.0)),
            ),
            (
                "claude-opus-5-5[1m]",
                &["anthropic"],
                None,
                Some(("Claude Opus 5.5 (Max)", 1817.0)),
            ),
            (
                "anthropic/claude-opus-5-5",
                &["anthropic"],
                None,
                Some(("Claude Opus 5.5 (Max)", 1817.0)),
            ),
            (
                "claude-sonnet-5-5",
                &["anthropic"],
                None,
                Some(("Claude Sonnet 5.5 (xHigh)", 1772.0)),
            ),
            (
                "kimi-code/k3.1-pro",
                &["moonshot"],
                None,
                Some(("Kimi K3.1 Pro (Max)", 1680.1)),
            ),
            (
                "gpt-6.2-astra",
                &[],
                None,
                Some(("GPT-6.2 Astra (Max)", 1769.3)),
            ),
            // (F05-2) the lab retry pairs a row only with an entry lab its org agrees with: a
            // lab word stripped never lets one lab's model meet another lab's row
            ("openai-m3", &["openai"], None, None),
            ("google-large-4", &["google"], None, None),
            ("meta-v4-pro", &["meta"], None, None),
            ("zhipu-k3", &["zhipu"], None, None),
            // ... and an entry without a lab gets no retry
            ("k3.1-pro", &[], None, None),
            ("MiniMax-M4", &["minimax"], None, None),
            ("opus", &["anthropic"], None, None),
            ("muse-wonder-1.0", &["meta"], None, None),
            (
                "muse-wonder-1.0",
                &["meta"],
                Some(" muse wonder full (max) "),
                Some(("Muse Wonder Full (Max)", 1723.2)),
            ),
            ("gpt-6.2-astra", &["openai"], Some("No Such Row"), None),
        ];
        for (model, l, arena, want) in cases {
            let got = match_row(&t, model, &labs(l), *arena).map(|r| (r.name.as_str(), r.rating));
            assert_eq!(got, *want, "{model} (labs {l:?}, arena {arena:?})");
        }
    }

    #[test]
    fn a_variant_matching_the_effort_suffix_wins() {
        let t = fixture();
        let none: Vec<String> = Vec::new();
        assert_eq!(
            match_row(&t, "claude-sonnet-5-5-high", &none, None).map(|r| r.rating),
            Some(1713.8)
        );
        assert_eq!(
            match_row(&t, "claude-sonnet-5-5-xhigh", &none, None).map(|r| r.rating),
            Some(1772.0)
        );
        // no row of that variant: the highest rating
        assert_eq!(
            match_row(&t, "claude-sonnet-5-5-low", &none, None).map(|r| r.rating),
            Some(1772.0)
        );
    }

    /// (F08-2) The lab retry keeps the direct pass's order: the name as written first (a row NAMED
    /// with the suffix), then without its effort suffix (the variant rows, the effort's first).
    #[test]
    fn the_lab_retry_tries_the_name_as_written_first() {
        let mut t = fixture();
        let row = |name: &str, rating: f64| ArenaRow {
            name: name.to_string(),
            org: "zai".to_string(),
            rating,
            votes: 100,
        };
        let zhipu = vec!["zhipu".to_string()];
        t.rows = vec![row("GLM-5-Max", 1600.0), row("GLM-5 (Max)", 1700.0)];
        assert_eq!(
            match_row(&t, "zai-glm-5-max", &zhipu, None).map(|r| r.name.as_str()),
            Some("GLM-5-Max")
        );
        // without a row of that name: the variant row of the effort, not the higher rating
        t.rows = vec![row("GLM-5 (Max)", 1700.0), row("GLM-5 (High)", 1750.0)];
        assert_eq!(
            match_row(&t, "zai-glm-5-max", &zhipu, None).map(|r| r.name.as_str()),
            Some("GLM-5 (Max)")
        );
        // ... and the highest rating when the board lists no row of that effort
        assert_eq!(
            match_row(&t, "zai-glm-5-low", &zhipu, None).map(|r| r.name.as_str()),
            Some("GLM-5 (High)")
        );
    }

    #[test]
    fn the_names_are_normalised_as_specified() {
        assert_eq!(
            board_key("DeepSeek-V4.1-Flash-20261017 (Max)"),
            ("deepseekv41flash".to_string(), "Max".to_string())
        );
        assert_eq!(board_key("Hy4"), ("hy4".to_string(), String::new()));
        assert_eq!(
            board_key("GPT-5.6 Sol (xHigh, Codex Harness)").1,
            "xHigh, Codex Harness"
        );
        let k = model_keys("openai/gpt-6.2-astra-xhigh");
        assert_eq!(
            (k.full.as_str(), k.stripped.as_str(), k.effort.as_str()),
            ("gpt62astraxhigh", "gpt62astra", "xhigh")
        );
        let k = model_keys("deepseek-v4-1-flash-261017-high");
        assert_eq!(k.stripped, "deepseekv41flash");
        assert_eq!(
            model_keys("deepseek-v4-1-flash-20261017").full,
            "deepseekv41flash"
        );
        // a 5-digit tail is no date
        assert_eq!(model_keys("m-12345").full, "m12345");
    }

    #[test]
    fn a_missing_stale_or_malformed_table_is_no_table() {
        let now = at("2026-12-10T00:00:00Z");
        let dir = std::env::temp_dir().join(format!("c3-arena-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = load_from(&dir.join("absent.json"), now);
        assert!(matches!(missing, Ranking::None(_)));
        assert!(missing
            .note()
            .starts_with("no ranking table - equal ranks ("));
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{ not json").unwrap();
        match load_from(&bad, now) {
            Ranking::None(why) => assert!(why.contains("does not parse"), "{why}"),
            other => panic!("{other:?}"),
        }
        let good = dir.join("good.json");
        std::fs::write(&good, fixture_text()).unwrap();
        assert!(matches!(load_from(&good, now), Ranking::Table(_)));
        let _ = std::fs::remove_dir_all(&dir);
        // 35 days old is still fresh, 36 is stale
        assert!(parse_table(&fixture_text(), at("2027-01-13T18:30:00Z")).is_ok());
        let stale = parse_table(&fixture_text(), at("2027-01-14T18:31:00Z")).unwrap_err();
        assert!(stale.contains("stale: fetched 36 days ago"), "{stale}");
        let other_format = fixture_text().replacen("\"format\": 1", "\"format\": 2", 1);
        assert!(parse_table(&other_format, now)
            .unwrap_err()
            .contains("not format 1"));
        let no_rows = r#"{"format":1,"fetched_at":"2026-12-09T00:00:00Z","publish_date":"2026-12-08","rows":[]}"#;
        assert!(parse_table(no_rows, now).unwrap_err().contains("no rows"));
        let bad_rows = r#"{"format":1,"fetched_at":"2026-12-09T00:00:00Z","rows":[{"name":"","rating":1},{"name":"x","rating":"high"}]}"#;
        assert!(parse_table(bad_rows, now).unwrap_err().contains("no rows"));
        let no_date = r#"{"format":1,"rows":[{"name":"x","rating":1}]}"#;
        assert!(parse_table(no_date, now)
            .unwrap_err()
            .contains("no readable fetched_at"));
    }

    /// (0.2.19, F02-3/F03-3) The reader judges the file by the download's rules: an unclean row is
    /// left out, an unclean metadata string, a future `fetched_at`, too many rows or too large a
    /// file is no table - and no reason quotes the file's text.
    #[test]
    fn the_reader_applies_the_download_rules() {
        let now = at("2026-12-10T00:00:00Z");
        let table = |meta: &str, rows: &str| {
            format!(
                r#"{{"format":1,"source":"s","table":"webdev","category":"overall","license":"CC-BY-4.0","fetched_at":"2026-12-09T18:30:00Z","publish_date":"2026-12-08"{meta},"rows":[{rows}]}}"#
            )
        };
        let good = r#"{"name":"Good Model","org":"lab","rating":1500.0,"votes":10}"#;
        // a clean table parses
        let t = parse_table(&table("", good), now).unwrap();
        assert_eq!(t.rows.len(), 1);
        // rows: an ANSI escape in the name, a name over 120 characters, an org with a control
        // character or over 60 characters, a rating below / above the bounds - each left out
        let long_name = "n".repeat(121);
        let long_org = "o".repeat(61);
        let bad_rows = [
            r#"{"name":"Evil\u001b[31m Model","org":"lab","rating":1500.0}"#.to_string(),
            format!(r#"{{"name":"{long_name}","rating":1500.0}}"#),
            r#"{"name":"Org Ctl","org":"la\u0007b","rating":1500.0}"#.to_string(),
            format!(r#"{{"name":"Org Long","org":"{long_org}","rating":1500.0}}"#),
            r#"{"name":"Low","rating":299.9}"#.to_string(),
            r#"{"name":"High","rating":4000.1}"#.to_string(),
            r#"{"name":"Org Number","org":7,"rating":1500.0}"#.to_string(),
        ];
        for bad in &bad_rows {
            let t = parse_table(&table("", &format!("{good},{bad}")), now).unwrap();
            assert_eq!(t.rows.len(), 1, "{bad}");
            assert_eq!(t.rows[0].name, "Good Model", "{bad}");
            // alone, the row leaves no table
            let why = parse_table(&table("", bad), now).unwrap_err();
            assert!(why.contains("has no rows"), "{bad}: {why}");
        }
        // the bounds themselves and a missing org are kept
        let edge = r#"{"name":"Min","rating":300.0},{"name":"Max","org":null,"rating":4000.0}"#;
        assert_eq!(parse_table(&table("", edge), now).unwrap().rows.len(), 2);
        // a metadata string with a control character (an ANSI escape) or over 120 characters
        for key in ["source", "table", "category", "license", "publish_date"] {
            let doc = table("", good).replacen(
                &format!(r#""{key}":""#),
                &format!(r#""{key}":"\u001b[2J"#),
                1,
            );
            let why = parse_table(&doc, now).unwrap_err();
            assert_eq!(
                why,
                format!(
                    "arena.json: {key} holds a control character or is longer than 120 characters"
                )
            );
            assert!(!why.contains('\u{1b}'), "{why}");
            let doc = table("", good).replacen(
                &format!(r#""{key}":""#),
                &format!(r#""{key}":"{}"#, "x".repeat(121)),
                1,
            );
            assert!(parse_table(&doc, now).unwrap_err().contains(key));
        }
        // fetched_at: up to a day ahead is tolerated (clock skew), 2099 is not
        let soon = table("", good).replace("2026-12-09T18:30:00Z", "2026-12-10T23:00:00Z");
        assert!(parse_table(&soon, now).is_ok());
        let future = table("", good).replace("2026-12-09T18:30:00Z", "2099-01-01T00:00:00Z");
        assert_eq!(
            parse_table(&future, now).unwrap_err(),
            "arena.json: fetched_at lies in the future"
        );
        // more rows than a download can write
        let many = vec![good; ranking::MAX_ROWS + 1].join(",");
        assert_eq!(
            parse_table(&table("", &many), now).unwrap_err(),
            format!("arena.json holds more than {} rows", ranking::MAX_ROWS)
        );
        let most = vec![good; ranking::MAX_ROWS].join(",");
        assert!(parse_table(&table("", &most), now).is_ok());
        // a file over the size cap is not read: no table
        let dir = std::env::temp_dir().join(format!("c3-arena-cap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.json");
        let pad = " ".repeat(MAX_FILE_BYTES as usize);
        std::fs::write(&big, format!("{}{pad}", table("", good))).unwrap();
        match load_from(&big, now) {
            Ranking::None(why) => assert_eq!(why, "arena.json is larger than 8388608 bytes"),
            other => panic!("{other:?}"),
        }
        let ok = dir.join("ok.json");
        std::fs::write(&ok, table("", good)).unwrap();
        assert!(matches!(load_from(&ok, now), Ranking::Table(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rank_factors_follow_the_elo_gap_clamped_with_the_median_for_a_missing_row() {
        let f = rank_factors(&[Some(1800.0), Some(1400.0), Some(1000.0)]);
        assert!((f[0] - 1.0).abs() < 1e-12);
        assert!((f[1] - 0.1).abs() < 1e-12, "{f:?}");
        assert!((f[2] - 0.1).abs() < 1e-12, "clamped at 0.10: {f:?}");
        let f = rank_factors(&[Some(1769.3), Some(1688.3)]);
        assert!((f[1] - 10f64.powf(-81.0 / 400.0)).abs() < 1e-12);
        // a missing row takes the median of the matched factors
        let f = rank_factors(&[Some(1800.0), None, Some(1700.0), Some(1600.0)]);
        let mid = 10f64.powf(-100.0 / 400.0);
        assert!((f[1] - mid).abs() < 1e-12, "{f:?}");
        // even count: the mean of the two middle factors
        let f = rank_factors(&[Some(1800.0), Some(1700.0), None]);
        assert!((f[2] - (1.0 + mid) / 2.0).abs() < 1e-12, "{f:?}");
        // none matched: every factor 1.0
        assert_eq!(rank_factors(&[None, None]), vec![1.0, 1.0]);
        assert!(rank_factors(&[]).is_empty());
    }
}
