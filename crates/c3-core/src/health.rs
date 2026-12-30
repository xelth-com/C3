//! Recorded endpoint health from the task ledgers (`Get-EndpointHealth`) and the
//! reset-time reader (`Get-RetryAfter`), ported from `codex-consult-common.ps1`.
//!
//! The reader has both of the plugin's modes: at READ time ([`retry_after_ref`], what
//! `codex-providers` and the health view use) a wall-clock reset time is read with the
//! offset of the failure's own `when` (`-ReferenceOffset`); at WRITE time
//! ([`retry_after_in`], a consultation recording its provider failure) it is read with the
//! rules of a zone ([`ResetZone`]: `chrono::Local` there, daylight saving included), and a
//! time without a date (0.6.1) is placed on the day before, of or after the reference.
//! Health is computed per endpoint fingerprint, newest by completion wins, and a later
//! usable reply clears an earlier auth or quota failure. The retention windows, what clears each
//! mark and the order marks are checked in are the policy owned by [`crate::retention`]; this module
//! calls its predicates instead of inline constants.
//!
//! (C3 wave 1b, the plugin's 0.6.0 wave 29b E5/E15/E16) [`endpoint_health_set`] reads the
//! records of SEVERAL fingerprints as one record set (the routes of one coding plan), every
//! record carrying its fingerprint; a usable reply whose ledger entry carries
//! `engine_run.quota_mark` also counts as that quota failure 1 ms after it; the machine-wide
//! file keeps an endpoint record's `quota_mark` and a running row's `plan`, and
//! [`machine_running_count`] counts the rows of a set of plans too.

use chrono::{
    DateTime, Datelike, Duration, FixedOffset, LocalResult, NaiveDate, NaiveDateTime, NaiveTime,
    Offset, TimeZone, Timelike, Utc,
};
use regex::Regex;
use serde_json::Value;

use crate::sha256_hex;

/// The fingerprint entries recorded before 0.3.0 count as (built-in openai).
pub fn builtin_openai_fingerprint() -> String {
    sha256_hex(b"cc-provider-v1|builtin:openai")
}

const QUOTA_TEXT: &str =
    r"(?i)usage[ _]limit|quota|rate[ _]limit|resource_exhausted|too many requests";
const CONTEXT_OVERFLOW: &str = r"(?i)supports?\s+only\b.{0,80}?\b(?:context|tokens?)\b|context[ _-]?(?:length|window)|maximum\s+context|context_length_exceeded|prompt\s+is\s+too\s+long|input\s+(?:is\s+)?too\s+long|input\s+token\s+count|exceeds?\s+the\s+maximum\s+number\s+of\s+tokens";

fn quota_re() -> Regex {
    Regex::new(QUOTA_TEXT).unwrap()
}
fn context_overflow_re() -> Regex {
    Regex::new(CONTEXT_OVERFLOW).unwrap()
}

/// `Test-ContextOverflow`.
pub fn is_context_overflow(msg: &str) -> bool {
    !msg.is_empty() && context_overflow_re().is_match(msg) && !quota_re().is_match(msg)
}

/// (0.2.17) A balance that ran out, in any wording that names both: "insufficient" and "balance" in
/// the one message, case ignored (the mimo CLI's 402 says "Insufficient account balance", and an
/// error read without its status code must still be `quota`).
fn insufficient_balance(message: &str) -> bool {
    let m = message.to_lowercase();
    m.contains("insufficient") && m.contains("balance")
}

/// Words that say the account must be PAID before it answers again: a balance or credits that ran out,
/// a subscription that ended or does not cover the CLI (Kimi: "Your current subscription does not have
/// access to Kimi Code right now. Upgrade your plan"). A usage window that merely offers to sell more
/// ("5-hour usage limit reached ... purchase extra usage or upgrade") is none of them.
fn billing_refusal(message: &str) -> bool {
    insufficient_balance(message)
        || Regex::new(
            r"(?i)\b(?:balance|credits?)\s+(?:(?:is|are|has been|have been)\s+)?(?:exhausted|depleted|used up)|credit balance is too low|\b(?:subscription|plan)\s+(?:(?:has|is)\s+)?expired|\bsubscription\s+(?:does not|doesn['’]t)\s+(?:have access|include|cover)|\bno active subscription\b",
        )
        .unwrap()
        .is_match(message)
}

/// `Get-ProviderFailureClass`: permission | capability | auth | quota | transport | unknown.
pub fn provider_failure_class(message: &str) -> String {
    // Ordered patterns; capability short-circuits on context overflow, auth on quota text.
    let patterns: [(&str, &str); 5] = [
        (
            "permission",
            r"(?i)no output produced|auto-denied|permission that headless mode",
        ),
        (
            "capability",
            r"(?i)not supported|unsupported|does(?: not|n[’']t) support|do not support|feature_not_supported|json_schema|invalid_argument|invalid model selection|conflicts with --effort",
        ),
        (
            "auth",
            r"(?i)\b40[13]\b|unauthori[sz]ed|forbidden|invalid[ _]api[ _]key|\bauthentication\b|\bauth\b|\bapi key\b|permission_denied|unauthenticated|not signed in|login required|sign in to",
        ),
        (
            "quota",
            r"(?i)usage[ _]limit|quota|rate[ _]limit|\b429\b|insufficient balance|too many requests|credits? exhausted|credit balance|payment required|\b402\b|token plan|plan exhausted|billing|resource_exhausted|rate_limit_exceeded",
        ),
        (
            "transport",
            r"(?i)timeout|timed out|connection|econn|enotfound|\bdns\b|\btls\b|certificate|\b50[234]\b|network|\bunavailable\b|deadline_exceeded",
        ),
    ];
    for (name, pat) in patterns.iter() {
        if *name == "capability" && is_context_overflow(message) {
            return "capability".into();
        }
        if *name == "auth" && (quota_re().is_match(message) || billing_refusal(message)) {
            return "quota".into();
        }
        if Regex::new(pat).unwrap().is_match(message) {
            return (*name).into();
        }
    }
    "unknown".into()
}

// The retention / clearing / precedence policy lives in [`crate::retention`]; these constants are
// re-exported from there so the `c3_core::health::` paths stay unchanged.
pub use crate::retention::{
    BALANCE_OUT_MINUTES, BURST_OUT_MINUTES, CAP_PAIR_RETENTION_MINUTES, INSTANT_429_SECS,
    QUOTA_OUT_MINUTES,
};

fn burst_text_re() -> Regex {
    Regex::new(r"(?i)\b429\b|too many requests|concurren").unwrap()
}

fn quota_window_re() -> Regex {
    Regex::new(r"(?i)usage[ _]?limit|\bquota|resource_exhausted|insufficient|\bbalance|\bcredits?\b|\bbilling|\bpayment|\b402\b|token[ _]plan|plan exhausted|\b(?:hours?|days?|weeks?|months?)\b|hourly|daily|weekly|monthly|\bwindow|\bresets?\b").unwrap()
}

/// `Get-FailureKind` (wave 24c): `"burst"` for a quota failure whose text names a 429 /
/// too-many-requests / concurrency condition but NO usage window, quota, balance, credits,
/// billing, token plan or reset; `"balance"` for one that says the account has to be paid (HTTP 402,
/// a balance or credits that ran out, a subscription that ended); `""` for every other failure (and
/// every non-quota class).
pub fn failure_kind(class: &str, text: &str) -> String {
    if class != "quota" || text.is_empty() {
        return String::new();
    }
    if billing_refusal(text)
        || Regex::new(r#"(?i)(status|http|error|code)[^0-9a-z]{0,8}(code[^0-9a-z]{0,4})?402\b|^\W*402\b|payment[ _]required"#)
            .unwrap()
            .is_match(text)
    {
        return "balance".into();
    }
    if burst_text_re().is_match(text) && !quota_window_re().is_match(text) {
        return "burst".into();
    }
    String::new()
}

/// `Test-UsableOutcome`.
pub fn is_usable_outcome(outcome: &str) -> bool {
    outcome == "usable reply" || outcome == "usable reply (after a timeout continuation)"
}

/// (C3 model-health) How long a model-unsupported mark keeps a roster entry out; see
/// [`crate::retention::MODEL_UNSUPPORTED_RETENTION_MINUTES`] for the policy.
pub use crate::retention::MODEL_UNSUPPORTED_RETENTION_MINUTES;

/// A failure text that clearly means the MODEL (not a feature, not the whole provider) cannot be
/// used on this login / plan, cut to [`MODEL_UNSUPPORTED_TEXT_MAX`] chars; `None` for every other
/// failure. Pure, so it is unit-tested with sample texts per engine.
///
/// The clear per-engine shapes (`provider_failure.code` / `.message` as the ledger kept them):
/// - **codex**: an HTTP 400 `invalid_request_error` whose message names the model and says it
///   "is not supported" (`The 'gpt-6.1-sol' model is not supported when using Codex with a ChatGPT
///   account.`), "does not exist", "is not available" or "not found".
/// - **grok**: `Couldn't set model '...': Invalid params: "unknown model id". ...`.
/// - **claude** / **http** (Anthropic + OpenAI-compatible): a `not_found_error` / `model_not_found`
///   whose message names the model and says it "does not exist" / "not found" / "you do not have
///   access to it".
/// - **agy** (gemini): `models/<id> is not found for API version ...` / the model "is not supported".
/// - **muse**: a start failure naming the model as unknown / unsupported.
///
/// It deliberately does NOT fire for a generic capability refusal (a feature / `json_schema` /
/// context-window limit - those name no model), nor for a transient "model is overloaded /
/// temporarily unavailable" 5xx, which is a provider blip, not an account-tier restriction.
pub fn model_unsupported_message(code: &str, message: &str) -> Option<String> {
    if message.is_empty() && code.is_empty() {
        return None;
    }
    // A transient blip ("overloaded", "temporarily unavailable", "try again", a 5xx) is a provider
    // outage, not a per-model entitlement: never a model-unsupported mark.
    let transient =
        Regex::new(r"(?i)overload|temporar|try again|\bcapacity\b|\b50[234]\b|too many requests")
            .unwrap();
    if transient.is_match(message) {
        return None;
    }
    let code_hit = {
        let c = code.trim().to_ascii_lowercase();
        matches!(
            c.as_str(),
            "model_not_found" | "model_not_supported" | "invalid_model" | "unknown_model"
        )
    };
    // Every message pattern is ANCHORED to the word "model" (or the distinctive grok / gemini
    // wording), so "json_schema is not supported" and "supports only N tokens" never match.
    let msg_hit = MODEL_UNSUPPORTED_MSG_PATTERNS
        .iter()
        .any(|p| Regex::new(p).unwrap().is_match(message));
    if !code_hit && !msg_hit {
        return None;
    }
    let text = if message.is_empty() {
        code.to_string()
    } else {
        crate::one_line(message)
    };
    Some(text.chars().take(MODEL_UNSUPPORTED_TEXT_MAX).collect())
}

/// How many characters of the model-unsupported message the mark keeps.
pub const MODEL_UNSUPPORTED_TEXT_MAX: usize = 100;

/// The message shapes [`model_unsupported_message`] recognises (model-anchored, case-insensitive).
const MODEL_UNSUPPORTED_MSG_PATTERNS: [&str; 8] = [
    // grok: Couldn't set model '...': Invalid params: "unknown model id".
    r"(?i)unknown model id",
    // kimi: config.invalid: Model "..." is not configured in config.toml.
    r"(?i)\bmodel\b.{0,40}?is not configured",
    // codex: ... model is not supported when using Codex with a ChatGPT account.
    r"(?i)\bmodel\b.{0,40}?not supported",
    // OpenAI / claude: The model `x` does not exist or you do not have access to it.
    r"(?i)\bmodel\b.{0,40}?does(?:n't| not) exist",
    // not found: model not found / no such model / gemini models/<id> is not found
    r"(?i)\bmodel\b.{0,40}?not found",
    r"(?i)\bno such model\b",
    r"(?i)\bmodels?/\S+ is not found",
    // model not available on this login / plan
    r"(?i)\bmodel\b.{0,40}?not available",
];

/// `ConvertFrom-ProviderErrorText`: (code, message) from an SSE/JSON error payload,
/// else the one-lined text.
pub fn convert_from_provider_error_text(text: &str) -> (String, String) {
    let mut message = crate::one_line(text);
    let code = String::new();
    if text.is_empty() {
        return (code, message);
    }
    let mut candidates: Vec<String> = Vec::new();
    let sse = Regex::new(r"(?m)data:\s*(\{.*\})\s*$").unwrap();
    for c in sse.captures_iter(text) {
        candidates.push(c[1].to_string());
    }
    if let Some(at) = text.find("{\"error\"") {
        candidates.push(text[at..].trim().to_string());
    }
    for json in candidates {
        let o: Value = match serde_json::from_str(&json) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let e = &o["error"];
        if e.is_null() {
            continue;
        }
        if let Some(s) = e.as_str() {
            return (String::new(), crate::one_line(s));
        }
        let mut code = e["code"].as_str().unwrap_or("").to_string();
        if code.is_empty() {
            code = e["type"].as_str().unwrap_or("").to_string();
        }
        if let Some(m) = e["message"].as_str() {
            message = crate::one_line(m);
        }
        return (code, message);
    }
    (code, message)
}

const DUR_UNIT: &str = r"(?:weeks?|wks?|w|days?|d|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)";

fn duration_seconds(n: i64, unit: &str) -> i64 {
    let u = unit.to_lowercase();
    if u.starts_with('w') {
        n * 604800
    } else if u.starts_with('d') {
        n * 86400
    } else if u.starts_with('h') {
        n * 3600
    } else if u.starts_with('m') {
        n * 60
    } else {
        n
    }
}

fn go_duration_seconds(text: &str) -> Option<f64> {
    let re = Regex::new(r"(?i)(?P<n>[0-9]+(?:\.[0-9]+)?)\s*(?P<u>ms|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)").unwrap();
    let mut total = 0.0;
    let mut any = false;
    for c in re.captures_iter(text) {
        let n: f64 = c["n"].parse().ok()?;
        let u = c["u"].to_lowercase();
        if u == "ms" {
            total += n / 1000.0;
        } else if u.starts_with('h') {
            total += n * 3600.0;
        } else if u.starts_with('m') {
            total += n * 60.0;
        } else {
            total += n;
        }
        any = true;
    }
    if any {
        Some(total)
    } else {
        None
    }
}

fn compact_duration_seconds(text: &str) -> Option<f64> {
    let re = Regex::new(r"(?i)(?P<n>[0-9]+(?:\.[0-9]+)?)(?P<u>w|d|h|ms|m|s)").unwrap();
    let mut total = 0.0;
    let mut any = false;
    for c in re.captures_iter(text) {
        let n: f64 = c["n"].parse().ok()?;
        match c["u"].to_lowercase().as_str() {
            "w" => total += n * 604800.0,
            "d" => total += n * 86400.0,
            "h" => total += n * 3600.0,
            "m" => total += n * 60.0,
            "ms" => total += n / 1000.0,
            _ => total += n,
        }
        any = true;
    }
    if any {
        Some(total)
    } else {
        None
    }
}

/// The zone a wall-clock reset time is read in (`Get-RetryAfter -TimeZone`, F15-1): the offsets
/// a wall-clock time can have there (one; both in the repeated hour of a fall-back night, the
/// earlier instant first; none inside a spring-forward gap) and its offset at an instant. Every
/// chrono [`TimeZone`] is one: `chrono::Local` at write time (the machine that saw the failure),
/// a zone database's zone in the tests.
pub trait ResetZone {
    /// The offsets the zone itself reports for `wall` - its own classification, which is NOT
    /// trusted at the exact edges of a transition (see [`ResetZone::wall_offsets`]).
    fn reported_wall_offsets(&self, wall: NaiveDateTime) -> LocalResult<FixedOffset>;
    /// This zone's offset at the UTC instant `utc`.
    fn utc_offset(&self, utc: NaiveDateTime) -> FixedOffset;

    /// (F04-2) The offsets `wall` GENUINELY has in this zone, normalised against a UTC-to-local
    /// round trip: an offset `o` is genuine only when the zone's offset at the instant `wall - o`
    /// is `o` again (local(utc(wall at o)) == wall). The candidates are the reported offsets and
    /// the zone's offsets a day before and a day after (both sides of any transition near
    /// `wall`). Two genuine offsets: the repeated hour (`Ambiguous`, the earlier instant first);
    /// one: `Single`; none: a spring-forward gap (`None`). This corrects chrono's Windows
    /// `Local`, whose boundary classification counts the exact END of a repeated hour (03:00 on
    /// the Berlin fall-back day) as ambiguous and the exact START of a gap (02:00 on the
    /// spring-forward day) as a single wall time at the earlier offset - .NET (the plugin) and the
    /// zone database say: 03:00 is +01:00 only, 02:00 does not exist.
    ///
    /// (F06-1) The UTC lookup is the authority only when the round-trip instant `wall - o` falls in
    /// the SAME calendar year as `wall`. A Windows zone keeps one rule set per year (dynamic DST),
    /// and its UTC lookup picks the rules by the UTC year (chrono's `Local`, as
    /// `SystemTimeToTzSpecificLocalTime`) while the wall time belongs to its local year (.NET's
    /// `TimeZoneInfo` and the zone's own classification pick the rules by the local date). Within
    /// the hours around New Year where the two years differ, a zone whose rules change between the
    /// years (Windows' Samoa Standard Time: 2011 bias 660, 2012 bias -780) would lose a genuine
    /// offset: 2012-01-01 00:00 is +14:00, but its instant 2011-12-31T10:00Z is looked up with the
    /// 2011 rules (-10:00). There the zone's own (local-year) classification decides. The DST
    /// edges F04-2 corrects lie far from New Year and keep the round trip.
    fn wall_offsets(&self, wall: NaiveDateTime) -> LocalResult<FixedOffset> {
        let reported: Vec<FixedOffset> = match self.reported_wall_offsets(wall) {
            LocalResult::Single(o) => vec![o],
            LocalResult::Ambiguous(a, b) => vec![a, b],
            LocalResult::None => Vec::new(),
        };
        let mut cands = reported.clone();
        let probes = [
            wall.checked_sub_signed(Duration::days(1)),
            wall.checked_add_signed(Duration::days(1)),
        ];
        cands.extend(probes.into_iter().flatten().map(|p| self.utc_offset(p)));
        let mut genuine: Vec<FixedOffset> = Vec::new();
        for o in cands {
            let round_trip = wall.checked_sub_offset(o).is_some_and(|utc| {
                if utc.year() == wall.year() {
                    self.utc_offset(utc) == o
                } else {
                    // (F06-1) another year's rules would answer: the local year's decide
                    reported.contains(&o)
                }
            });
            if round_trip && !genuine.contains(&o) {
                genuine.push(o);
            }
        }
        // the earlier instant first: the larger offset
        genuine.sort_by_key(|o| std::cmp::Reverse(o.local_minus_utc()));
        match genuine.as_slice() {
            [] => LocalResult::None,
            [o] => LocalResult::Single(*o),
            [a, b, ..] => LocalResult::Ambiguous(*a, *b),
        }
    }
}

impl<T: TimeZone> ResetZone for T {
    fn reported_wall_offsets(&self, wall: NaiveDateTime) -> LocalResult<FixedOffset> {
        self.offset_from_local_datetime(&wall).map(|o| o.fix())
    }
    fn utc_offset(&self, utc: NaiveDateTime) -> FixedOffset {
        self.offset_from_utc_datetime(&utc).fix()
    }
}

/// A wall-clock time at a fixed offset (`None` only out of chrono's range).
fn at_offset(wall: NaiveDateTime, off: FixedOffset) -> Option<DateTime<FixedOffset>> {
    off.from_local_datetime(&wall).single()
}

/// The first offset a wall-clock time has in `zone` (the earlier instant's when ambiguous).
fn first_wall_offset(zone: &dyn ResetZone, wall: NaiveDateTime) -> Option<FixedOffset> {
    match zone.wall_offsets(wall) {
        LocalResult::Single(o) => Some(o),
        LocalResult::Ambiguous(a, _) => Some(a),
        LocalResult::None => None,
    }
}

/// `ConvertFrom-WallClock`: a wall-clock time -> an instant, at the offset `zone` has at that time
/// (a nonexistent time: the offset after the transition; an ambiguous one: the offset before
/// it), or without a zone (`-ReferenceOffset`) at the reference's offset.
fn from_wall_clock(
    wall: NaiveDateTime,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    let Some(z) = zone else {
        return at_offset(wall, *reference.offset());
    };
    let off = match z.wall_offsets(wall) {
        LocalResult::Single(o) => o,
        LocalResult::None => first_wall_offset(z, wall + Duration::days(1))?,
        LocalResult::Ambiguous(_, _) => first_wall_offset(z, wall - Duration::days(1))?,
    };
    at_offset(wall, off)
}

/// `ConvertTo-ZoneTime`: an instant shown in `zone` (without one, in the reference's offset).
fn to_zone_time(
    at: DateTime<FixedOffset>,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> DateTime<FixedOffset> {
    match zone {
        Some(z) => at.with_timezone(&z.utc_offset(at.naive_utc())),
        None => at.with_timezone(reference.offset()),
    }
}

/// (0.6.1, F06-3) How late a time-only reset may be parsed and still be TODAY's (passed): the
/// message shows whole minutes, and its delivery and parsing take time.
pub const TIME_ONLY_LATE_MINUTES: i64 = 5;

/// (0.6.1, F06-4) `Get-WallClockCandidates`: every instant a wall-clock time can mean in `zone`
/// (without one: the reference's offset - one instant): an ambiguous time (the repeated hour of a
/// fall-back night) BOTH instants, earliest first; a time inside a spring-forward gap the FIRST
/// valid instant after the gap (its first valid minute, at the offset after the transition);
/// else the one.
fn wall_clock_candidates(
    wall: NaiveDateTime,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Vec<DateTime<FixedOffset>> {
    let Some(z) = zone else {
        return at_offset(wall, *reference.offset()).into_iter().collect();
    };
    match z.wall_offsets(wall) {
        LocalResult::Single(o) => at_offset(wall, o).into_iter().collect(),
        LocalResult::Ambiguous(a, b) => {
            let mut v: Vec<DateTime<FixedOffset>> =
                [a, b].iter().filter_map(|o| at_offset(wall, *o)).collect();
            v.sort();
            v
        }
        LocalResult::None => {
            let mut c = wall
                .with_second(0)
                .and_then(|w| w.with_nanosecond(0))
                .unwrap_or(wall);
            let mut i = 0;
            while i < 1440 && matches!(z.wall_offsets(c), LocalResult::None) {
                c += Duration::minutes(1);
                i += 1;
            }
            first_wall_offset(z, c)
                .and_then(|o| at_offset(c, o))
                .into_iter()
                .collect()
        }
    }
}

/// (0.6.1, F06-3, F06-4) `Select-TimeOnlyReset`: the instant of a time-only reset (`tod`): of
/// the candidates on the day before, the day of and the day after the reference's date - at
/// `fixed` when the message named an offset ([`time_only_zone`]), else in the zone
/// ([`wall_clock_candidates`]; without a zone the reference's offset) - the EARLIEST that is not
/// more than [`TIME_ONLY_LATE_MINUTES`] before the reference. So: today, unless today's is more
/// than 5 minutes past (then tomorrow); a reset that has just passed stays passed (the hold ends
/// at once); in the repeated hour the second instant when the first is past; just after midnight
/// yesterday's when it passed within the 5 minutes.
fn select_time_only_reset(
    tod: NaiveTime,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
    fixed: Option<FixedOffset>,
) -> Option<DateTime<FixedOffset>> {
    let floor = reference - Duration::minutes(TIME_ONLY_LATE_MINUTES);
    let day = match fixed {
        Some(f) => reference.with_timezone(&f).date_naive(),
        None => to_zone_time(reference, reference, zone).date_naive(),
    };
    let mut best: Option<DateTime<FixedOffset>> = None;
    for d in [-1i64, 0, 1] {
        let wall = (day + Duration::days(d)).and_time(tod);
        let cands: Vec<DateTime<FixedOffset>> = match fixed {
            Some(f) => at_offset(wall, f).into_iter().collect(),
            None => wall_clock_candidates(wall, reference, zone),
        };
        for c in cands {
            if c < floor {
                continue;
            }
            if best.map(|b| c < b).unwrap_or(true) {
                best = Some(c);
            }
        }
    }
    best
}

/// What [`time_only_zone`] read after a time-only clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TimeOnlyZone {
    /// The named offset (UTC/GMT/Z: zero), `None` when no qualifier follows.
    offset: Option<FixedOffset>,
    /// A zone word the bridge does not read, or a malformed qualifier: the wording is not parsed.
    declined: bool,
}

/// (0.6.1, F08-2) A character of a time-only zone qualifier token: anything but a space, a comma,
/// a semicolon, a bracket, a quote, `!`, `?`, `|` or a backslash.
const TIME_ONLY_TOKEN_CHAR: &str = r#"[^\s,;()\[\]{}<>!?"'\x{201C}\x{201D}|\\]"#;

fn time_only_re() -> &'static fancy_regex::Regex {
    static RE: std::sync::OnceLock<fancy_regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        fancy_regex::Regex::new(
            r"(?i)(?:try\s+again\s+(?:at|after)|resets?\s+at|available\s+(?:again\s+)?(?:at|after)|until)\s+(?P<hour>[0-9]{1,2}):(?P<min>[0-9]{2})(?::(?P<sec>[0-9]{2}))?(?![0-9:])(?:\s*(?P<ampm>[ap])\.?\s?m\b\.?)?",
        )
        .unwrap()
    })
}

fn time_only_zone_token_re() -> &'static Regex {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(&format!(
            r"^[ \t]*\(?[ \t]*(?P<tok>{TIME_ONLY_TOKEN_CHAR}*)"
        ))
        .unwrap()
    })
}

fn time_only_zone_next_re() -> &'static Regex {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!(r"^[ \t]+(?P<tok>[+-]{TIME_ONLY_TOKEN_CHAR}*)")).unwrap())
}

fn time_only_other_zone_re() -> &'static fancy_regex::Regex {
    static RE: std::sync::OnceLock<fancy_regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        fancy_regex::Regex::new(r"^[ \t]*\(?[ \t]*(?P<w>[A-Z]{2,5})(?![A-Za-z0-9])").unwrap()
    })
}

/// The zone word a qualifier token starts with (`TimeOnlyZoneWord`): UTC / GMT in any case, or
/// `Z` when it does not start a lower-case word; `""` when none.
fn time_only_zone_word(tok: &str) -> &str {
    if let Some(head) = tok.get(..3) {
        if head.eq_ignore_ascii_case("utc") || head.eq_ignore_ascii_case("gmt") {
            return head;
        }
    }
    if let Some(rest) = tok.strip_prefix('Z') {
        if !rest.starts_with(|c: char| c.is_ascii_lowercase()) {
            return &tok[..1];
        }
    }
    ""
}

/// `TimeOnlyOffset`: a COMPLETE numeric offset - `+H`, `+HH`, `+H:MM`, `+HH:MM` or `+HHMM`
/// (`-` likewise) - as (negative, hours, minutes), `None` for anything else.
fn time_only_offset(text: &str) -> Option<(bool, u32, u32)> {
    let negative = match text.chars().next()? {
        '+' => false,
        '-' => true,
        _ => return None,
    };
    let body = &text[1..];
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (h, m) = match body.split_once(':') {
        Some((h, m)) if (1..=2).contains(&h.len()) && digits(h) && m.len() == 2 && digits(m) => {
            (h, m)
        }
        Some(_) => return None,
        None if (1..=2).contains(&body.len()) && digits(body) => (body, "0"),
        None if body.len() == 4 && digits(body) => (&body[..2], &body[2..]),
        None => return None,
    };
    Some((negative, h.parse().ok()?, m.parse().ok()?))
}

/// Whether a text starts with spaces and then a digit (a number after a lone sign).
fn number_follows(s: &str) -> bool {
    let t = s.trim_start_matches([' ', '\t']);
    t.len() < s.len() && t.starts_with(|c: char| c.is_ascii_digit())
}

/// (0.6.1, F06-5; F08-2) `Get-TimeOnlyZone`: the zone qualifier right after a time-only clock
/// (`clock`: the matched wording, `rest`: the text after it; spaces or an opening parenthesis
/// between - after a period that ends the sentence, "9:43 PM.", nothing more is read; the period
/// of "p.m." is the abbreviation's). The qualifier is read as a WHOLE token (up to a space, a
/// comma, a semicolon, a bracket, a quote, `!` or `?`; a sentence-ending period stripped) and must
/// be complete: UTC, GMT (any case) or Z alone -> offset 00:00; UTC / GMT followed by a numeric
/// offset (UTC+2, UTC+05:30, also UTC +02:00) or a bare one (+02:00, +0200, +02, +2, -05:30) ->
/// that offset. A token that STARTS a qualifier (UTC, GMT, Z, a sign) but is not one of these - a
/// dangling sign (UTC+), an incomplete minute (UTC+05:3), excess digits (+02:000), letters after
/// the sign (UTC+oops), Z with an offset, beyond 14 hours or minutes of 60 and more (+15:00,
/// +02:60) - DECLINES the wording: never a shorter prefix of it. A lone sign between words
/// (`21:43 - or upgrade`) is a dash, unless a number follows it (`21:43 + 2`: declined). Another
/// zone-like word - two to five capital letters (PST, CET, CEST, BST) other than AND / OR - ->
/// declined: the bridge does not guess what an abbreviation means. A comma, "and", a period or
/// the end stays fine (no qualifier: the zone's local time).
fn time_only_zone(clock: &str, rest: &str) -> TimeOnlyZone {
    let mut r = TimeOnlyZone::default();
    let ampm_period = Regex::new(r"(?i)[ap]\.\s?m\.$").unwrap();
    if clock.ends_with('.') && !ampm_period.is_match(clock) {
        return r;
    }
    let Some(lead) = time_only_zone_token_re().captures(rest) else {
        return r;
    };
    let lead_len = lead.get(0).map(|m| m.end()).unwrap_or(0);
    let mut tok = lead.name("tok").map(|m| m.as_str()).unwrap_or("");
    let after = &rest[lead_len..];
    // a period that ends the sentence ends the qualifier too: nothing after it is read
    let ended = tok.ends_with('.');
    if ended {
        tok = tok.trim_end_matches('.');
    }
    let zone_word = time_only_zone_word(tok);
    if !zone_word.is_empty() || tok.starts_with('+') || tok.starts_with('-') {
        let mut off_text = tok[zone_word.len()..].to_string();
        if zone_word.is_empty() && (off_text == "+" || off_text == "-") {
            // a lone sign: a dash between words - unless a number follows it (a spaced offset)
            if !ended && number_follows(after) {
                r.declined = true;
            }
            return r;
        }
        if !zone_word.is_empty() && off_text.is_empty() && !ended {
            // the offset after spaces (UTC +02:00); a lone sign there is a dash unless a number
            // follows
            if let Some(next) = time_only_zone_next_re().captures(after) {
                let t2 = next.name("tok").map(|m| m.as_str()).unwrap_or("");
                if t2 == "+" || t2 == "-" {
                    let next_len = next.get(0).map(|m| m.end()).unwrap_or(0);
                    if number_follows(&after[next_len..]) {
                        r.declined = true;
                        return r;
                    }
                } else {
                    off_text = t2.trim_end_matches('.').to_string();
                }
            }
        }
        // Z takes no offset
        if zone_word == "Z" && !off_text.is_empty() {
            r.declined = true;
            return r;
        }
        if off_text.is_empty() {
            r.offset = FixedOffset::east_opt(0);
            return r;
        }
        let Some((negative, h, mm)) = time_only_offset(&off_text) else {
            r.declined = true;
            return r;
        };
        if h > 14 || mm > 59 || h * 60 + mm > 840 {
            r.declined = true;
            return r;
        }
        let secs = (h * 3600 + mm * 60) as i32;
        r.offset = FixedOffset::east_opt(if negative { -secs } else { secs });
        return r;
    }
    if let Ok(Some(w)) = time_only_other_zone_re().captures(rest) {
        let word = w.name("w").map(|m| m.as_str()).unwrap_or("");
        if word != "AND" && word != "OR" {
            r.declined = true;
        }
    }
    r
}

/// Form 1b (0.6.1), a time without a date: "try again at 9:43 PM.", "try again at 21:43" (also after
/// `resets at`, `available at`, `until`): today at that time unless that moment is more than 5
/// minutes before the reference (the moment of parsing) - then tomorrow; a reset just passed stays
/// passed (F06-3); both instants of a repeated wall time, the first after a spring gap (F06-4); a
/// UTC / GMT / Z or numeric-offset qualifier is honoured, another zone word declines the wording
/// (F06-5, F08-2).
fn time_only_reset(
    text: &str,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    let c = time_only_re().captures(text).ok().flatten()?;
    let whole = c.get(0)?;
    let mut hour: u32 = c.name("hour")?.as_str().parse().ok()?;
    let minute: u32 = c.name("min")?.as_str().parse().ok()?;
    let second: u32 = match c.name("sec") {
        Some(s) => s.as_str().parse().ok()?,
        None => 0,
    };
    let mut ok = minute <= 59 && second <= 59;
    if let Some(ap) = c.name("ampm") {
        if !(1..=12).contains(&hour) {
            ok = false;
        }
        let pm = ap.as_str().eq_ignore_ascii_case("p");
        if hour == 12 {
            hour = 0;
        }
        if pm {
            hour += 12;
        }
    } else if hour > 23 {
        ok = false;
    }
    if !ok {
        return None;
    }
    let qualifier = time_only_zone(whole.as_str(), &text[whole.end()..]);
    if qualifier.declined {
        return None;
    }
    let tod = NaiveTime::from_hms_opt(hour, minute, second)?;
    let at = select_time_only_reset(tod, reference, zone, qualifier.offset)?;
    // a qualified time is an instant: shown in the zone, as an ISO instant is
    if qualifier.offset.is_some() {
        return Some(to_zone_time(at, reference, zone));
    }
    Some(at)
}

/// Form 1, the Codex wording: a month-name date with a wall-clock time ("try again at Sep 28th,
/// 2026 8:35 PM"); without a year the reference's year, the next one when that date is more than
/// a day past. A wording that names no valid time falls through to the next form.
fn dated_reset(
    text: &str,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    let codex = Regex::new(
        r"(?i)(?:try\s+again\s+(?:at|on|after)|resets?\s+(?:at|on)|available\s+(?:again\s+)?(?:at|on|after)|until)\s+(?P<mon>jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\.?\s+(?P<day>[0-9]{1,2})(?:st|nd|rd|th)?\b,?\s*(?:(?P<year>[0-9]{4})\b,?\s*)?(?:at\s+)?(?P<hour>[0-9]{1,2}):(?P<min>[0-9]{2})(?::(?P<sec>[0-9]{2}))?(?:\s*(?P<ampm>[ap])\.?\s?m\b\.?)?"
    ).unwrap();
    let c = codex.captures(text)?;
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mon3 = c["mon"][..3].to_lowercase();
    let month = months.iter().position(|m| *m == mon3)? as u32 + 1;
    let day: u32 = c["day"].parse().ok()?;
    let mut hour: u32 = c["hour"].parse().ok()?;
    let minute: u32 = c["min"].parse().ok()?;
    let second: u32 = match c.name("sec") {
        Some(s) => s.as_str().parse().ok()?,
        None => 0,
    };
    if let Some(ap) = c.name("ampm") {
        if !(1..=12).contains(&hour) {
            return None;
        }
        let pm = ap.as_str().eq_ignore_ascii_case("p");
        if hour == 12 {
            hour = 0;
        }
        if pm {
            hour += 12;
        }
    }
    let build = |year: i32| -> Option<DateTime<FixedOffset>> {
        let wall = NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(hour, minute, second)?;
        from_wall_clock(wall, reference, zone)
    };
    if let Some(y) = c.name("year") {
        return build(y.as_str().parse().ok()?);
    }
    let at = build(reference.year())?;
    if at < reference - Duration::days(1) {
        return build(reference.year() + 1);
    }
    Some(at)
}

/// Form 2, an ISO timestamp after try again / retry / reset / until / available: with an offset
/// that instant (shown in the zone), without one a wall-clock time of the zone.
fn iso_reset(
    text: &str,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    let iso = Regex::new(r"(?i)(?:try\s+again|retry|resets?|until|available)[^0-9\r\n]{0,24}?(?P<date>[0-9]{4}-[0-9]{2}-[0-9]{2})[T ](?P<time>[0-9]{2}:[0-9]{2}(?::[0-9]{2}(?:\.[0-9]+)?)?)(?P<tz>Z|[+-][0-9]{2}:?[0-9]{2})?").unwrap();
    let c = iso.captures(text)?;
    let time = if c["time"].len() == 5 {
        format!("{}:00", &c["time"])
    } else {
        c["time"].to_string()
    };
    let stamp = format!("{}T{}", &c["date"], time);
    if let Some(tz) = c.name("tz") {
        let mut tzs = tz.as_str().to_string();
        if tzs.len() == 5 && tzs != "Z" && tzs != "z" {
            tzs = format!("{}:{}", &tzs[..3], &tzs[3..]);
        }
        let dto = DateTime::parse_from_rfc3339(&format!("{stamp}{}", tzs.to_uppercase())).ok()?;
        return Some(to_zone_time(dto, reference, zone));
    }
    let format = if time.contains('.') {
        "%Y-%m-%dT%H:%M:%S%.f"
    } else {
        "%Y-%m-%dT%H:%M:%S"
    };
    let wall = NaiveDateTime::parse_from_str(&stamp, format).ok()?;
    from_wall_clock(wall, reference, zone)
}

/// (0.2.19) How far ahead a yearless reset date ([`month_day_utc_reset`]) may lie and still be
/// read: a monthly plan's reset, with a margin.
pub const MONTH_DAY_RESET_MAX_DAYS: i64 = 62;

/// Form 2b (0.2.19), a month-day date without a year and a UTC time, the Alibaba Token Plan's
/// wording ("The quota will reset at 12-26 16:00:00 UTC."): the first such instant at or after the
/// reference (this year's, else next year's), read only when it lies at most
/// [`MONTH_DAY_RESET_MAX_DAYS`] ahead - an impossible date, a moment in the past or further ahead,
/// and a time without `UTC` / `GMT` fall through to the next form, as before.
fn month_day_utc_reset(
    text: &str,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    let re = Regex::new(r"(?i)\bresets?\s+at\s+(?P<mon>[0-9]{2})-(?P<day>[0-9]{2})\s+(?P<hour>[0-9]{2}):(?P<min>[0-9]{2})(?::(?P<sec>[0-9]{2}))?\s*(?:UTC|GMT)\b").unwrap();
    let c = re.captures(text)?;
    let num = |name: &str| c[name].parse::<u32>().ok();
    let (month, day, hour, minute) = (num("mon")?, num("day")?, num("hour")?, num("min")?);
    let second = match c.name("sec") {
        Some(s) => s.as_str().parse().ok()?,
        None => 0,
    };
    let latest = reference + Duration::days(MONTH_DAY_RESET_MAX_DAYS);
    [reference.year(), reference.year() + 1]
        .into_iter()
        .filter_map(|year| {
            let wall =
                NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(hour, minute, second)?;
            Some(Utc.from_utc_datetime(&wall).fixed_offset())
        })
        .find(|at| *at >= reference)
        .filter(|at| *at <= latest)
        .map(|at| to_zone_time(at, reference, zone))
}

/// `Get-RetryAfter` on the read path (`-ReferenceOffset`): the reset time a message names, with
/// the offset of `reference` (the failure's own `when` - the reader's zone may not be the
/// recorder's), or `None`.
pub fn retry_after_ref(
    message: &str,
    reference: DateTime<FixedOffset>,
) -> Option<DateTime<FixedOffset>> {
    retry_after_with(message, reference, None)
}

/// `Get-RetryAfter` at write time (`New-ProviderFailure`, on the machine that saw the failure):
/// a wall-clock reset time is read with the rules of `zone` (`chrono::Local` there; daylight
/// saving included - F15-1, and for a time without a date the 0.6.1 rules), every instant is
/// shown in it. `reference` is the moment of parsing (the consult clock).
pub fn retry_after_in(
    message: &str,
    reference: DateTime<FixedOffset>,
    zone: &dyn ResetZone,
) -> Option<DateTime<FixedOffset>> {
    retry_after_with(message, reference, Some(zone))
}

/// The vendors that print a reset as a wall-clock time of THEIR zone without saying so: the words that
/// tell the vendor's message on every route (its own CLI, codex, claude), and the zone in hours east.
/// Z.ai is measured: a 5-hour limit hit at 09:42 in UTC+1 "will reset at 2026-12-01 16:37:11", 08:37 UTC.
const VENDOR_RESET_ZONES: [(&str, i32); 1] = [(r"(?i)\byour limit will reset at\b", 8)];

/// Form 0, an ISO timestamp without an offset in the message of a vendor whose zone is known
/// ([`VENDOR_RESET_ZONES`]). A timestamp that carries its offset is left to form 2.
fn vendor_zone_reset(
    text: &str,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    let (_, hours) = VENDOR_RESET_ZONES
        .iter()
        .find(|(words, _)| Regex::new(words).unwrap().is_match(text))?;
    let re = fancy_regex::Regex::new(r"(?i)\breset at\s+(?P<date>[0-9]{4}-[0-9]{2}-[0-9]{2})[T ](?P<time>[0-9]{2}:[0-9]{2}:[0-9]{2})(?!\s*(?:Z\b|UTC|GMT|[+-][0-9]))").unwrap();
    let c = re.captures(text).ok().flatten()?;
    let stamp = format!("{}T{}", &c["date"], &c["time"]);
    let wall = NaiveDateTime::parse_from_str(&stamp, "%Y-%m-%dT%H:%M:%S").ok()?;
    let at = FixedOffset::east_opt(hours * 3600)?
        .from_local_datetime(&wall)
        .single()?;
    Some(to_zone_time(at, reference, zone))
}

/// Form 2c, Claude Code's wording "resets 3:30pm (Europe/Berlin)", "resets Dec 22, 9am (Europe/Berlin)":
/// a wall-clock time of the zone in brackets. The CLI prints the zone of the machine it runs on, so the
/// time is read as this machine's (the recorder's on the read path); `(UTC)` is taken as it stands.
fn claude_reset(
    text: &str,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    let re = Regex::new(r"(?i)\bresets\s+(?:at\s+)?(?:(?P<mon>[a-z]{3})[a-z]*\s+(?P<day>[0-9]{1,2}),?\s+(?:at\s+)?)?(?P<hour>[0-9]{1,2})(?::(?P<min>[0-9]{2}))?\s?(?P<ampm>[ap])m\s+\((?P<zone>UTC|[A-Za-z_]+/[A-Za-z_/+-]+)\)").unwrap();
    let c = re.captures(text)?;
    let min = c.name("min").map(|m| m.as_str()).unwrap_or("00");
    let clock = format!("{}:{min} {}m", &c["hour"], &c["ampm"]);
    let utc = FixedOffset::east_opt(0)?;
    let named_utc = c["zone"].eq_ignore_ascii_case("utc");
    let (from, rules) = if named_utc {
        (reference.with_timezone(&utc), None)
    } else {
        (reference, zone)
    };
    let at = match (c.name("mon"), c.name("day")) {
        (Some(mon), Some(day)) => {
            let dated = format!("resets at {} {} {clock}", mon.as_str(), day.as_str());
            dated_reset(&dated, from, rules)
        }
        _ => time_only_reset(&format!("resets at {clock}"), from, rules),
    }?;
    Some(to_zone_time(at, reference, zone))
}

/// `Get-RetryAfter`: the reset time a message names, in this order - 0. a vendor's own wording whose
/// zone is known (z.ai), 1. the Codex month-name
/// wording, 2. an ISO timestamp, 2b. a yearless month-day UTC date (0.2.19), 2c. Claude
/// Code's time with the zone in brackets, 1b. a time without a
/// date (0.6.1), 3. `Retry-After: N`, 4. "try
/// again in <parts>", 5. a compact duration, 6. Google's "retry in", 7. gRPC `retryDelay`, 8. a
/// rolling window (an upper bound). `zone` `None` is `-ReferenceOffset`.
fn retry_after_with(
    message: &str,
    reference: DateTime<FixedOffset>,
    zone: Option<&dyn ResetZone>,
) -> Option<DateTime<FixedOffset>> {
    if message.is_empty() {
        return None;
    }
    let text = message.replace(['\u{2018}', '\u{2019}'], "'");
    let shown = |at: DateTime<FixedOffset>| to_zone_time(at, reference, zone);

    if let Some(at) = vendor_zone_reset(&text, reference, zone) {
        return Some(at);
    }
    if let Some(at) = dated_reset(&text, reference, zone) {
        return Some(at);
    }
    if let Some(at) = iso_reset(&text, reference, zone) {
        return Some(at);
    }
    if let Some(at) = month_day_utc_reset(&text, reference, zone) {
        return Some(at);
    }
    if let Some(at) = claude_reset(&text, reference, zone) {
        return Some(at);
    }
    if let Some(at) = time_only_reset(&text, reference, zone) {
        return Some(at);
    }

    // 3. retry-after: N unit (negative lookahead -> fancy-regex)
    let after = fancy_regex::Regex::new(&format!(
        r"(?i)retry[- ]after[:\s]\s*(?P<n>[0-9]+)(?![0-9:.\-])(?:\s*(?P<u>{DUR_UNIT}))?"
    ))
    .unwrap();
    if let Ok(Some(c)) = after.captures(&text) {
        let n: i64 = c.name("n").unwrap().as_str().parse().unwrap();
        let unit = c.name("u").map(|m| m.as_str()).unwrap_or("s");
        return Some(shown(
            reference + Duration::seconds(duration_seconds(n, unit)),
        ));
    }

    // 4. try again / resets in <parts>
    let in_re = Regex::new(&format!(r"(?i)(?:try\s+again|resets?)\s+in\s+(?P<parts>[0-9]+\s*{DUR_UNIT}(?:(?:\s*,\s*|\s+and\s+|\s+)[0-9]+\s*{DUR_UNIT})*)")).unwrap();
    if let Some(c) = in_re.captures(&text) {
        let part = Regex::new(&format!(r"(?i)(?P<n>[0-9]+)\s*(?P<u>{DUR_UNIT})")).unwrap();
        let mut total = 0i64;
        for p in part.captures_iter(&c["parts"]) {
            total += duration_seconds(p["n"].parse().unwrap(), &p["u"]);
        }
        return Some(shown(reference + Duration::seconds(total)));
    }

    // 5. compact duration (negative lookahead -> fancy-regex)
    let compact = fancy_regex::Regex::new(r"(?i)\b(?:try\s+again|resets?|retry|available(?:\s+again)?)\s+in\s+(?P<dur>(?:[0-9]+(?:\.[0-9]+)?(?:w|d|h|ms|m|s))+)(?![A-Za-z0-9])").unwrap();
    if let Ok(Some(c)) = compact.captures(&text) {
        if let Some(secs) = compact_duration_seconds(c.name("dur").unwrap().as_str()) {
            return Some(shown(reference + Duration::seconds(secs.ceil() as i64)));
        }
    }

    // 6. Google "retry in ..."
    let retry_in = fancy_regex::Regex::new(r"(?i)\bretry\s+in\s+(?P<dur>(?:[0-9]+(?:\.[0-9]+)?(?:ms|h|m|s))+(?![A-Za-z0-9])|[0-9]+(?:\.[0-9]+)?\s*(?:hours?|hrs?|minutes?|mins?|seconds?|secs?)\b(?:(?:\s*,\s*|\s+and\s+|\s+)[0-9]+(?:\.[0-9]+)?\s*(?:hours?|hrs?|minutes?|mins?|seconds?|secs?)\b)*)").unwrap();
    if let Ok(Some(c)) = retry_in.captures(&text) {
        if let Some(secs) = go_duration_seconds(c.name("dur").unwrap().as_str()) {
            return Some(shown(reference + Duration::seconds(secs.ceil() as i64)));
        }
    }

    // 7. gRPC retryDelay
    let retry_delay = fancy_regex::Regex::new(r#"(?i)retryDelay"?\s*[:=]\s*(?:\{\s*"?seconds"?\s*:\s*"?(?P<sec>[0-9]+)|"?(?P<dur>(?:[0-9]+(?:\.[0-9]+)?(?:ms|h|m|s))+)(?![A-Za-z0-9]))"#).unwrap();
    if let Ok(Some(c)) = retry_delay.captures(&text) {
        let secs = if let Some(s) = c.name("sec") {
            Some(s.as_str().parse::<f64>().unwrap())
        } else {
            c.name("dur").and_then(|d| go_duration_seconds(d.as_str()))
        };
        if let Some(s) = secs {
            return Some(shown(reference + Duration::seconds(s.ceil() as i64)));
        }
    }

    // 8. rolling window
    let window = Regex::new(r"(?i)\bresets?\s+when\s+the\s+current\s+(?P<n>[0-9]+)[- ](?P<u>minute|hour|day|week)s?\s+window\s+ends").unwrap();
    if let Some(c) = window.captures(&text) {
        return Some(shown(
            reference + Duration::seconds(duration_seconds(c["n"].parse().unwrap(), &c["u"])),
        ));
    }

    None
}

/// `Format-OffsetIso`.
pub fn format_offset_iso(v: DateTime<FixedOffset>) -> String {
    v.format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// One health record.
#[derive(Debug, Clone)]
pub struct Record {
    /// (wave 1b, E5) the endpoint fingerprint the record was recorded on (a plan's record set
    /// spans several).
    pub fingerprint: String,
    /// (C3 model-health) the roster entry's model this record was recorded on (`reviewer.model`);
    /// `""` for a record that names none. The per-MODEL unsupported mark groups by it.
    pub model: String,
    pub class: String,
    /// `"burst"` for a reset-less burst 429, else `""` (wave 24c).
    pub kind: String,
    pub code: String,
    pub message: String,
    pub when: String,
    pub age_minutes: i64,
    pub retry_after: Option<DateTime<FixedOffset>>,
    pub retry_after_iso: String,
    pub hit: DateTime<FixedOffset>,
    pub hit_iso: String,
    pub until: DateTime<FixedOffset>,
    /// (wave 8 = plugin wave 30) `window` for a quota window observed at
    /// [`crate::quota::QUOTA_BLOCK_PERCENT`] or more with its reset ahead (`New-QuotaWindowRecord`),
    /// else `""`.
    pub failure_kind: String,
    /// (wave 9, D4) Seconds the run took (`finished_at - when`, else the recorded wall seconds).
    pub wall_secs: f64,
    /// (wave 9b, F66-3) The consultation's id, and whether the row is a machine-wide synthetic one.
    pub consult_id: String,
    pub machine: bool,
    // sort keys
    order: DateTime<FixedOffset>,
    n: i64,
    ok: bool,
    age: f64,
}

/// `Get-EndpointHealth`'s result.
#[derive(Debug, Clone, Default)]
pub struct EndpointHealth {
    pub auth: Option<Record>,
    pub quota: Option<Record>,
    pub quota_known: bool,
    pub last_limit: Option<Record>,
    pub last_failure: Option<Record>,
    pub recent_usable: Option<Record>,
    /// (wave 8 = plugin wave 30) The newest observed quota windows of the endpoint
    /// ([`crate::quota::endpoint_window`]), `None` when none was observed.
    pub window: Option<crate::quota::EndpointWindow>,
    /// (wave 9, D4) The hits (newest first) of the instant 429s with no window text - burst
    /// failures that came back in under 2 s - newer than the endpoint's newest usable reply. A
    /// roster entry that declares a monthly/weekly/daily plan cap reads them in
    /// [`crate::plan::plan_cap_verdict`].
    pub instant_429s: Vec<DateTime<FixedOffset>>,
    /// The QUOTA column / the dry run's quota line (`5h 96% until 18:32; wk 15% until Oct 20`).
    pub window_text: String,
    /// `low quota: 5-hour window 84 % until 18:32` (a window at 80 % or more), else `""`.
    pub window_low: String,
    /// (C3 model-health) one record per MODEL of this endpoint whose NEWEST outcome is a
    /// model-unsupported failure (within [`MODEL_UNSUPPORTED_RETENTION_MINUTES`]) that no later
    /// usable reply from that model has cleared - the per-MODEL "not supported on this login" mark.
    /// Each record carries its [`Record::model`]; [`crate::verdict`] looks the queried model up here.
    pub models_unsupported: Vec<Record>,
}

fn dto(v: &Value) -> Option<DateTime<FixedOffset>> {
    let s = v.as_str()?;
    DateTime::parse_from_rfc3339(s).ok()
}

/// The bridge outcome of a quota mark read as a failure (`Get-EndpointHealth`, E15).
const QUOTA_MARK_OUTCOME: &str =
    "failed: quota (a rate limit rejected a request during a usable turn)";

/// (wave 29b, E15) The quota failure a usable reply's `engine_run.quota_mark` stands for: an
/// entry of its own 1 ms after the entry that carries it (by completion), so the route stays out
/// until the mark's reset (or 60 minutes, 10 for a burst) exactly as after a failed quota turn,
/// and a later usable reply clears it as usual. `None` without a mark of class quota.
fn quota_mark_entry(c: &Value) -> Option<Value> {
    let qm = &c["engine_run"]["quota_mark"];
    if !qm.is_object() || qm["class"].as_str() != Some("quota") {
        return None;
    }
    let at = dto(&c["when"])?;
    let order = dto(&c["finished_at"]).unwrap_or_else(|| {
        let ws = c["wall_seconds"]
            .as_f64()
            .or_else(|| c["wall_seconds"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(0.0);
        if ws > 0.0 {
            at + Duration::milliseconds((ws * 1000.0) as i64)
        } else {
            at
        }
    });
    let finished =
        (order + Duration::milliseconds(1)).to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
    Some(serde_json::json!({
        "n": c["n"].clone(),
        "when": c["when"].clone(),
        "finished_at": finished,
        "bridge_outcome": QUOTA_MARK_OUTCOME,
        "reviewer": c["reviewer"].clone(),
        "provider_failure": qm.clone(),
    }))
}

/// `Get-EndpointHealth`: health of one endpoint fingerprint from all task consults.
pub fn endpoint_health(
    consults: &[Value],
    fingerprint: &str,
    now_utc: DateTime<Utc>,
) -> EndpointHealth {
    endpoint_health_set(consults, &[fingerprint.to_string()], now_utc)
}

/// `Get-EndpointHealth -Fingerprints` (wave 29b, E5): the records of every fingerprint in
/// `fingerprints` read as ONE record set - the routes of one coding plan, of which only the
/// quota is used ([`crate::plan::plan_quota`]). Every record carries its fingerprint.
pub fn endpoint_health_set(
    consults: &[Value],
    fingerprints: &[String],
    now_utc: DateTime<Utc>,
) -> EndpointHealth {
    let mut h = EndpointHealth::default();
    let fp_set: Vec<&str> = fingerprints
        .iter()
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    if fp_set.is_empty() {
        return h;
    }
    let builtin = builtin_openai_fingerprint();
    // (E15) the quota marks as entries of their own, after the entries that carry them
    let marks: Vec<Value> = consults.iter().filter_map(quota_mark_entry).collect();
    let mut records: Vec<Record> = Vec::new();
    for c in consults.iter().chain(marks.iter()) {
        let rev = &c["reviewer"];
        let fp = if rev.is_null() {
            builtin.clone()
        } else {
            rev["provider_fingerprint"]
                .as_str()
                .unwrap_or("")
                .to_string()
        };
        if fp.is_empty() || !fp_set.contains(&fp.as_str()) {
            continue;
        }
        let outcome = c["bridge_outcome"].as_str().unwrap_or("");
        if outcome.is_empty() {
            continue;
        }
        let at = match dto(&c["when"]) {
            Some(a) => a,
            None => continue,
        };
        let at_utc = at.with_timezone(&Utc);
        let age_ms = (now_utc - at_utc).num_milliseconds() as f64;
        let age = (age_ms / 60000.0).max(0.0);
        let mut order = dto(&c["finished_at"]);
        if order.is_none() {
            let mut ord = at;
            if let Some(ws) = c["wall_seconds"]
                .as_f64()
                .or_else(|| c["wall_seconds"].as_str().and_then(|s| s.parse().ok()))
            {
                if ws > 0.0 {
                    ord = at + Duration::milliseconds((ws * 1000.0) as i64);
                }
            }
            order = Some(ord);
        }
        let n = c["n"]
            .as_i64()
            .or_else(|| c["n"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(0);
        let ok = is_usable_outcome(outcome);
        let when = at.format("%Y-%m-%dT%H:%M:%S%:z").to_string();
        let mut rec = Record {
            fingerprint: fp,
            model: rev["model"].as_str().unwrap_or("").to_string(),
            class: String::new(),
            kind: String::new(),
            code: String::new(),
            message: String::new(),
            when,
            age_minutes: age.floor().max(0.0) as i64,
            retry_after: None,
            retry_after_iso: String::new(),
            hit: at,
            hit_iso: String::new(),
            until: at + Duration::minutes(60),
            failure_kind: String::new(),
            wall_secs: order
                .map(|o| (o - at).num_milliseconds() as f64 / 1000.0)
                .unwrap_or(0.0)
                .max(0.0),
            consult_id: c["consult_id"].as_str().unwrap_or("").to_string(),
            machine: c["machine"].as_bool().unwrap_or(false),
            order: order.unwrap(),
            n,
            ok,
            age,
        };
        if !ok {
            let mut reference = at;
            let pf = &c["provider_failure"];
            if !pf.is_null() {
                let mut class = pf["class"].as_str().unwrap_or("unknown").to_string();
                let pmsg = pf["message"].as_str().unwrap_or("");
                if (class == "auth" && quota_re().is_match(pmsg))
                    || (matches!(class.as_str(), "auth" | "unknown") && billing_refusal(pmsg))
                {
                    class = "quota".into();
                } else if class == "auth" && is_context_overflow(pmsg) {
                    class = "capability".into();
                }
                rec.class = class;
                rec.code = pf["code"].as_str().unwrap_or("").to_string();
                rec.message = pmsg.to_string();
                if let Some(w) = dto(&pf["when"]) {
                    reference = w;
                }
                let recorded = &pf["retry_after"];
                if !recorded.is_null() && !recorded.as_str().unwrap_or("").is_empty() {
                    rec.retry_after = dto(recorded);
                }
            } else {
                let (code, message) = convert_from_provider_error_text(outcome);
                rec.class = provider_failure_class(&format!("{code} {outcome}"));
                rec.code = code;
                rec.message = message;
            }
            // (wave 24c) the failure kind decides the reset-less out-window: a burst 429 is
            // out for 10 minutes, a real usage window for 60, a spent balance for a day.
            rec.kind = failure_kind(&rec.class, &format!("{} {}", rec.code, rec.message));
            let out_minutes = crate::retention::kind_out_minutes(&rec.kind);
            if rec.retry_after.is_none() {
                rec.retry_after = retry_after_ref(&rec.message, reference);
            }
            let mut hit = reference;
            if hit.with_timezone(&Utc) > now_utc {
                hit = now_utc.with_timezone(hit.offset());
            }
            rec.hit = hit;
            rec.hit_iso = format_offset_iso(hit);
            rec.until = hit + Duration::minutes(out_minutes);
            if let Some(ra) = rec.retry_after {
                rec.retry_after_iso = format_offset_iso(ra);
                rec.until = ra;
            }
            // (wave 26c, D2 / F26-2) a machine-wide record's stored until (and a quota mark's) is
            // its until - the tie-break of two records at the same time
            if let Some(stored) = dto(&c["provider_failure"]["until"]) {
                rec.until = stored;
            }
            let msg_chars: Vec<char> = rec.message.chars().collect();
            if msg_chars.len() > 100 {
                rec.message = msg_chars[..100].iter().collect();
            }
        }
        records.push(rec);
    }
    // wave 26c D2: newest `order` wins, ties broken by higher `n`, then by later `until` so
    // an artificial tie (e.g. two machine-health records minted in the same instant) still
    // resolves deterministically.
    records.sort_by(|a, b| {
        b.order
            .cmp(&a.order)
            .then(b.n.cmp(&a.n))
            .then(b.until.cmp(&a.until))
    });

    // (C3 model-health) the per-MODEL "not supported on this login" mark. Per the retention table
    // ([`crate::retention`], `MarkKind::ModelUnsupported`) the mark is cleared ONLY by a later
    // USABLE reply from the SAME model - never by a later quota/transport failure. So for each model
    // the DECIDING record is the newest one that is either a usable reply (clears) or itself a
    // model-unsupported failure (marks, if within the 24 h window); a newer failure of any other
    // kind is transparent and must not drop the mark (Muse, review-2026-10-30: the old "newest
    // record decides" dropped it). The provider's other models are untouched.
    {
        let mut seen_models: Vec<&str> = Vec::new();
        for r in &records {
            if r.model.is_empty() || seen_models.contains(&r.model.as_str()) {
                continue;
            }
            let is_unsupported = !r.ok && model_unsupported_message(&r.code, &r.message).is_some();
            // Only a usable reply or a model-unsupported mark decides this model; skip any other
            // failure and keep looking back for the deciding record.
            if !r.ok && !is_unsupported {
                continue;
            }
            seen_models.push(r.model.as_str());
            if is_unsupported && crate::retention::model_unsupported_live(r.age_minutes) {
                h.models_unsupported.push(r.clone());
            }
        }
    }

    {
        let newest_ok = records.iter().find(|r| r.ok).map(|r| r.order);
        // (wave 9d, F72-1/2) the pair is built from rows that carry a consult id ONLY (the machine
        // file's retention prunes on write, never on read). A row without an id (a ledger entry or
        // machine record from before 9b) takes no part: it keeps the plain 10-minute burst. Identity
        // is exact: the same non-empty consult id is one hit (a run in the ledger AND mirrored on the
        // machine file), different ids are two, whatever their instants or texts.
        // (wave 9e, F76-1) hits are retained up to a generous fixed bound (35 days); the per-entry
        // cap-period rule is applied downstream in `plan_cap_verdict`, which knows the roster entry.
        let cands: Vec<&Record> = records
            .iter()
            .filter(|r| {
                !r.ok
                    && r.class == "quota"
                    && r.kind == "burst"
                    && crate::retention::is_instant_429(r.wall_secs)
                    && !r.consult_id.is_empty()
                    && crate::retention::within_cap_retention(r.age_minutes)
                    && newest_ok.is_none_or(|o| r.order > o)
            })
            .collect();
        let mut hits: Vec<DateTime<FixedOffset>> = Vec::new();
        let mut seen_ids: Vec<&str> = Vec::new();
        for r in &cands {
            if seen_ids.contains(&r.consult_id.as_str()) {
                continue;
            }
            seen_ids.push(r.consult_id.as_str());
            hits.push(r.hit);
        }
        h.instant_429s = hits;
    }
    let auth = records.iter().find(|r| r.ok || r.class == "auth").cloned();
    if let Some(a) = auth {
        if !a.ok && crate::retention::within_failure_retention(a.age_minutes) {
            h.auth = Some(a);
        }
    }
    let quota = records.iter().find(|r| r.ok || r.class == "quota").cloned();
    if let Some(q) = quota {
        if !q.ok {
            if let Some(ra) = q.retry_after {
                if ra.with_timezone(&Utc) > now_utc {
                    h.quota = Some(q);
                }
            } else if q.until.with_timezone(&Utc) > now_utc {
                h.quota = Some(q);
            }
        }
    }
    h.quota_known = h
        .quota
        .as_ref()
        .map(|q| q.retry_after.is_some())
        .unwrap_or(false);
    h.last_limit = records
        .iter()
        .find(|r| {
            !r.ok && r.class == "quota" && crate::retention::within_failure_retention(r.age_minutes)
        })
        .cloned();
    h.last_failure = records
        .iter()
        .find(|r| !r.ok && crate::retention::within_failure_retention(r.age_minutes))
        .cloned();
    if h.last_limit.is_none() {
        h.last_limit = h.quota.clone();
    }
    if h.last_failure.is_none() {
        h.last_failure = h.quota.clone();
    }
    h.recent_usable = records
        .iter()
        .find(|r| r.ok && crate::retention::is_recent_usable(r.age))
        .cloned();
    // (wave 8 = plugin wave 30) the newest observed quota windows (the ledgers' and the machine
    // file's `quota`, the codex home's newest rollout for the built-in openai endpoint when the live
    // source is on): shown (window_text, window_low), and a window at 98 % or more whose reset lies
    // ahead keeps the endpoint out until that reset - a quota record with a known reset, like a
    // usage limit that named its reset time (every caller: the walk, -Require, the panel, the
    // listing, -Short)
    h.window = crate::quota::endpoint_window_at(consults, &fp_set, &builtin, now_utc);
    if let Some(w) = h.window.clone() {
        h.window_text = crate::quota::format_windows(&w.quota, now_utc);
        h.window_low = crate::quota::format_low_warning(&w.quota, now_utc);
        if let Some(wrec) = quota_window_record(&w, now_utc) {
            let replace = h
                .quota
                .as_ref()
                .map(|q| q.until < wrec.until)
                .unwrap_or(true);
            if replace {
                h.quota = Some(wrec.clone());
                h.quota_known = true;
                if h.last_limit.is_none() {
                    h.last_limit = Some(wrec.clone());
                }
                if h.last_failure.is_none() {
                    h.last_failure = Some(wrec);
                }
            }
        }
    }
    h
}

/// (wave 8 = plugin wave 30) `New-QuotaWindowRecord`: the health record of a window that keeps its
/// endpoint out (judged at `now`): the blocking window with the latest reset - class `quota`,
/// failure kind `window`, a known reset (retry_after = until = resets_at), message `<window> <n> %
/// used` - or `None`.
pub fn quota_window_record(
    w: &crate::quota::EndpointWindow,
    now_utc: DateTime<Utc>,
) -> Option<Record> {
    let s = crate::quota::blocking_window(&w.quota, now_utc)?;
    let resets = s.resets_at?;
    let obs = w.observed_at;
    let age_ms = (now_utc - obs.with_timezone(&Utc)).num_milliseconds() as f64;
    let age = (age_ms / 60000.0).max(0.0);
    let local_obs = crate::quota::to_local(obs);
    Some(Record {
        fingerprint: w.fingerprint.clone(),
        model: String::new(),
        class: "quota".into(),
        kind: String::new(),
        code: String::new(),
        message: format!("{} {} % used", s.name, crate::quota::format_percent(s.used)),
        when: format_offset_iso(local_obs),
        age_minutes: age.floor() as i64,
        retry_after: Some(resets),
        retry_after_iso: format_offset_iso(resets),
        hit: obs,
        hit_iso: format_offset_iso(local_obs),
        until: resets,
        failure_kind: "window".into(),
        wall_secs: 0.0,
        consult_id: String::new(),
        machine: false,
        order: obs,
        n: 0,
        ok: false,
        age,
    })
}

// --------------------------------------------------------------------------- machine health
//
// One JSON file per machine (`codex-consult-health.json` under the codex home, or the path
// named by `CODEX_CONSULT_HEALTH`) that repositories share so they see each other's endpoint
// failures and running panel members. Ported from the plugin's machine-wide health file
// (wave 26c). `endpoint_health` above stays ledger-only; `machine_endpoint_consults` folds
// these records in as synthetic consults for a caller that wants the merge.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

const MACHINE_HEALTH_FILE: &str = "codex-consult-health.json";
const MACHINE_HEALTH_MAX_ENDPOINTS: usize = 500;

/// One endpoint record in the machine-wide health file.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct MachineEndpoint {
    #[serde(default)]
    pub endpoint: String,
    /// (C3 model-health) the roster entry's model this record was recorded on, so a per-MODEL
    /// "not supported on this login" failure recorded in one repository is attributed to the right
    /// model when folded into another's health. Empty (and skipped) for a provider-wide record.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub until: Option<String>,
    #[serde(default)]
    pub retry_after: Option<String>,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub when: String,
    #[serde(default)]
    pub message: String,
    /// (wave 29b, E15) on an `ok` record whose turn saw a rejecting rate-limit event: the quota
    /// failure it stands for (`{class, kind, until, retry_after, message, when}`). C3 does not
    /// write one yet (the claude engine, wave 4) but keeps a record's mark when it rewrites the
    /// file, prunes by it and reads it ([`machine_endpoint_consults`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_mark: Option<Value>,
    /// (wave 8 = plugin wave 30) the quota windows the run's rollout named (`{primary, secondary,
    /// observed_at}` - the ledger's `quota`); a run with neither a usable reply nor a provider
    /// failure (a timeout, a stall, a budget stop) writes a record of class `""` that carries only
    /// them (a reader before wave 30 skips a record without a class).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<Value>,
    /// (wave 9b, F66-3) The consultation this record stands for (the ledger entry's `consult_id`),
    /// so a run that is in the repository ledger AND on the machine file counts once; empty for a
    /// record written before 9b.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub consult_id: String,
}

/// One running-member row in the machine-wide health file.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct MachineRunning {
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub start_time: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub task: String,
    #[serde(default)]
    pub nn: String,
    #[serde(default)]
    pub panel: String,
    #[serde(default)]
    pub since: String,
    /// (wave 29b, E16) the roster entry's plan - written only when the entry names one, so a
    /// panel elsewhere counts this run against the plan's limit too ([`machine_running_count`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub plan: String,
}

/// [`machine_running_count`]'s result (`Get-MachineRunningCount`): the live rows that count, and
/// those of them that count ONLY through their plan (their endpoint is none of the group's).
#[derive(Clone, Debug, Default)]
pub struct MachineRunningCount {
    pub rows: Vec<MachineRunning>,
    pub by_plan: Vec<MachineRunning>,
}

/// The parsed machine health file. Not the wire shape directly — `update_machine_health`
/// writes the `{health_version, endpoints, running}` object the file actually holds.
#[derive(Clone, Debug, Default)]
pub struct MachineHealth {
    pub endpoints: Vec<MachineEndpoint>,
    pub running: Vec<MachineRunning>,
}

/// The fields an `Add-MachineHealthRecord` needs from a provider failure.
#[derive(Clone, Debug, Default)]
pub struct MachineFailure {
    pub class: String,
    pub kind: String,
    pub when: String,
    pub retry_after: Option<String>,
    pub message: String,
}

/// `Get-MachineHealthPath`: `CODEX_CONSULT_HEALTH` wins when set and non-blank (the literal
/// `none`, case-insensitively, disables the file), else `<codex_home>/codex-consult-health.json`,
/// else `None` when there is no codex home.
pub fn machine_health_path(codex_home: &str) -> Option<PathBuf> {
    if let Ok(v) = std::env::var("CODEX_CONSULT_HEALTH") {
        let v = v.trim();
        if !v.is_empty() {
            if v.eq_ignore_ascii_case("none") {
                return None;
            }
            return Some(PathBuf::from(v));
        }
    }
    if codex_home.is_empty() {
        return None;
    }
    Some(Path::new(codex_home).join(MACHINE_HEALTH_FILE))
}

/// `Read-MachineHealth`: never errors — a missing, unreadable, or unparseable file reads as
/// empty. Endpoint entries with an empty `endpoint` fingerprint are dropped.
pub fn read_machine_health(path: &Path) -> MachineHealth {
    match crate::run_fs::read_bounded(path) {
        Ok(b) => parse_machine_health(&b),
        Err(_) => MachineHealth::default(),
    }
}

/// The machine health file's bytes parsed - tolerant, as [`read_machine_health`].
fn parse_machine_health(bytes: &[u8]) -> MachineHealth {
    let mut out = MachineHealth::default();
    let v: Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(_) => return out,
    };
    if let Some(arr) = v["endpoints"].as_array() {
        for e in arr {
            if let Ok(rec) = serde_json::from_value::<MachineEndpoint>(e.clone()) {
                if !rec.endpoint.is_empty() {
                    out.endpoints.push(rec);
                }
            }
        }
    }
    if let Some(arr) = v["running"].as_array() {
        for r in arr {
            if let Ok(rec) = serde_json::from_value::<MachineRunning>(r.clone()) {
                out.running.push(rec);
            }
        }
    }
    out
}

fn now_offset() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&FixedOffset::east_opt(0).unwrap())
}

/// `Add-MachineHealthRecord`: builds a `MachineEndpoint` from an outcome/failure and merges
/// it into the machine-wide file. Returns `false` without writing when there is nothing to
/// record: no fingerprint, an operator-class failure, or neither a usable outcome nor a
/// failure.
pub fn add_machine_health_record(
    path: &Path,
    fingerprint: &str,
    outcome: &str,
    failure: Option<&MachineFailure>,
    repo: &str,
    is_alive: &dyn Fn(u32, &str) -> bool,
) -> HealthUpdate {
    add_machine_health_record_with(
        path,
        fingerprint,
        outcome,
        failure,
        repo,
        is_alive,
        LockBudget::full(),
    )
}

/// (wave 27c, D8) `add_machine_health_record` with the BOUNDED in-lock budget (one attempt of at
/// most one second): used at the ledger commit while the task write lock is held, so the health
/// retry never extends the hold on it. The caller does the full retry after releasing the lock.
pub fn add_machine_health_record_bounded(
    path: &Path,
    fingerprint: &str,
    outcome: &str,
    failure: Option<&MachineFailure>,
    repo: &str,
    is_alive: &dyn Fn(u32, &str) -> bool,
) -> HealthUpdate {
    add_machine_health_record_with(
        path,
        fingerprint,
        outcome,
        failure,
        repo,
        is_alive,
        LockBudget::bounded(),
    )
}

fn add_machine_health_record_with(
    path: &Path,
    fingerprint: &str,
    outcome: &str,
    failure: Option<&MachineFailure>,
    repo: &str,
    is_alive: &dyn Fn(u32, &str) -> bool,
    budget: LockBudget,
) -> HealthUpdate {
    match new_machine_health_record(fingerprint, outcome, failure, repo) {
        Some(record) => update_machine_health(path, Some(record), None, 0, is_alive, budget),
        None => HealthUpdate::Skipped,
    }
}

/// (wave 28b, D13) `Add-MachineHealthRecord -Record`: merge a record built ONCE by
/// [`new_machine_health_record`] (the one a run journals at its commit and retries after it - the
/// same `when`, so applying it twice adds it once) with the full lock budget.
pub fn add_machine_health_endpoint(
    path: &Path,
    record: &MachineEndpoint,
    is_alive: &dyn Fn(u32, &str) -> bool,
) -> HealthUpdate {
    update_machine_health(
        path,
        Some(record.clone()),
        None,
        0,
        is_alive,
        LockBudget::full(),
    )
}

/// (wave 28b, D13) `New-MachineHealthRecord`: the endpoint record of a run's outcome - class `ok`
/// for a usable reply, else its provider failure (class `operator` excepted) - or `None` when there
/// is nothing to record (no fingerprint, an operator-class failure, neither a usable outcome nor a
/// failure). Its `when` is fixed here, so the journaled record and the retried one are the same.
pub fn new_machine_health_record(
    fingerprint: &str,
    outcome: &str,
    failure: Option<&MachineFailure>,
    repo: &str,
) -> Option<MachineEndpoint> {
    new_machine_health_record_marked(fingerprint, outcome, failure, repo, None)
}

/// `New-MachineHealthRecord -QuotaMark` (wave 29b, E15): as [`new_machine_health_record`], and a
/// usable reply whose turn saw a REJECTING rate-limit event (the claude engine) carries the quota
/// failure it stands for in its `ok` record - `quota_mark {class quota, kind, until, retry_after,
/// message, when}` (`until` = the reset, else 60 minutes after it, 10 for a burst) - which every
/// reader takes as that quota failure right after the reply.
pub fn new_machine_health_record_marked(
    fingerprint: &str,
    outcome: &str,
    failure: Option<&MachineFailure>,
    repo: &str,
    quota_mark: Option<&MachineFailure>,
) -> Option<MachineEndpoint> {
    new_machine_health_record_quota(fingerprint, outcome, failure, repo, quota_mark, None)
}

/// `New-MachineHealthRecord -QuotaMark -Quota` (wave 8 = plugin wave 30): as
/// [`new_machine_health_record_marked`], and the quota windows of the run (`{primary, secondary,
/// observed_at}`, when one of them is named) travel on the record; a run without an outcome record
/// (a timeout, a stall, an operator or budget stop) writes a record of class `""` that carries only
/// them.
pub fn new_machine_health_record_quota(
    fingerprint: &str,
    outcome: &str,
    failure: Option<&MachineFailure>,
    repo: &str,
    quota_mark: Option<&MachineFailure>,
    quota: Option<&Value>,
) -> Option<MachineEndpoint> {
    if fingerprint.is_empty() {
        return None;
    }
    let named = quota
        .filter(|q| q.is_object() && (!q["primary"].is_null() || !q["secondary"].is_null()))
        .cloned();
    let mut rec = new_machine_health_record_base(fingerprint, outcome, failure, repo, quota_mark);
    if let Some(q) = named {
        let r = rec.get_or_insert_with(|| MachineEndpoint {
            endpoint: fingerprint.to_string(),
            model: String::new(),
            class: String::new(),
            kind: String::new(),
            until: None,
            retry_after: None,
            repo: repo.to_string(),
            when: format_offset_iso(now_offset()),
            message: String::new(),
            quota_mark: None,
            quota: None,
            consult_id: String::new(),
        });
        r.quota = Some(q);
    }
    rec
}

fn new_machine_health_record_base(
    fingerprint: &str,
    outcome: &str,
    failure: Option<&MachineFailure>,
    repo: &str,
    quota_mark: Option<&MachineFailure>,
) -> Option<MachineEndpoint> {
    if is_usable_outcome(outcome) {
        let now = now_offset();
        let mark = quota_mark.filter(|m| m.class == "quota").map(|m| {
            let m_when = DateTime::parse_from_rfc3339(&m.when).unwrap_or(now);
            let ra = m
                .retry_after
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok());
            let until = ra.unwrap_or_else(|| {
                m_when + Duration::minutes(crate::retention::kind_out_minutes(&m.kind))
            });
            let msg: String = m.message.chars().take(200).collect();
            serde_json::json!({
                "class": "quota",
                "kind": m.kind,
                "until": format_offset_iso(until),
                "retry_after": ra.map(format_offset_iso),
                "message": msg,
                "when": format_offset_iso(m_when),
            })
        });
        return Some(MachineEndpoint {
            endpoint: fingerprint.to_string(),
            model: String::new(),
            class: "ok".into(),
            kind: String::new(),
            until: None,
            retry_after: None,
            repo: repo.to_string(),
            when: format_offset_iso(now),
            message: String::new(),
            quota_mark: mark,
            quota: None,
            consult_id: String::new(),
        });
    }
    let f = failure?;
    let class = f.class.clone();
    if class.is_empty() || class == "operator" {
        return None;
    }
    let when = DateTime::parse_from_rfc3339(&f.when).unwrap_or_else(|_| now_offset());
    let kind = f.kind.clone();
    let (until, retry_after) = if class == "quota" {
        let ra = f
            .retry_after
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok());
        match ra {
            Some(r) => (Some(r), Some(r)),
            None => {
                let mins = crate::retention::kind_out_minutes(&kind);
                (Some(when + Duration::minutes(mins)), None)
            }
        }
    } else if class == "auth" {
        (
            Some(when + Duration::minutes(crate::retention::FAILURE_RETENTION_MINUTES)),
            None,
        )
    } else {
        (None, None)
    };
    let mut message = f.message.clone();
    let chars: Vec<char> = message.chars().collect();
    if chars.len() > 200 {
        message = chars[..200].iter().collect();
    }
    Some(MachineEndpoint {
        endpoint: fingerprint.to_string(),
        model: String::new(),
        class,
        kind,
        until: until.map(format_offset_iso),
        retry_after: retry_after.map(format_offset_iso),
        repo: repo.to_string(),
        when: format_offset_iso(when),
        message,
        quota_mark: None,
        quota: None,
        consult_id: String::new(),
    })
}

// ----------------------------------------------------------------------------- the journal
//
// (wave 28b, D13 / F36-6, F37-1) THE JOURNAL beside the health file: `<health file>.journal`,
// append-only NDJSON, one endpoint record per line. A run whose health update failed before its
// ledger commit appends its record there INSIDE the commit (a local append - no wait for the health
// lock; [`add_machine_health_journal`]); every health update (the retry after the commit, the next
// run of ANY repository - its registration, its outcome) applies the journal under the health lock
// and empties it once the health file is written. Applying is idempotent: a record already in
// `endpoints[]` (the same endpoint, class, kind, when and repository - and quota mark) is not added
// again. (wave 28c, D10) A line that does not parse is moved to `<health file>.journal.bad`
// (appended: the time, a tab, the line's bytes) and counted in a note; the journal loses only what
// was applied or moved. The plugin and C3 share the health file and its journal.
//
// (wave 2i, F29-1) THE APPLIED MARKS, inside the journal itself: the endpoint list is not a durable
// replay ledger - the retention (24 h, or 35 days for id-carrying instant-429 cap evidence, wave 9f
// F78-2, and likewise for each endpoint's clearing anchor, wave 9h F82-1), the supersede drop (wave 9g
// F80-1: evidence older than a clearing success / anchor) and the
// 500-record cap remove keys from it, after which a
// journal line still on disk would apply again as a new record (resurrected, displacing another);
// and a ledger beside the journal (wave 2h's `<journal>.applied` list, retired) is lost to the
// plugin, which shares the journal and neither reads nor keeps such a file. The marks are members
// of a journal line - the plugin's parser takes any JSON object with an `endpoint` and ignores
// every other member, and its writer keeps the lines it keeps verbatim - APPENDED as copies of the
// record (never an in-place rewrite):
// - BEFORE the health file is written, every record of the journal that has no applied copy yet
//   gets a copy with `"applying":"<sha256 of the health file's bytes before this write>"` (`none`:
//   no file; `unreadable`) - the write-ahead mark;
// - AFTER it, a journal that is KEPT (its unreadable lines could not be moved to `.bad`, or emptying
//   it failed) gets a copy with `"applied":true` of every record that has none; an emptied journal
//   needs none.
// A record (its key) is APPLIED - never applied again, from the journal or directly, whatever the
// endpoint list holds - when any line of the journal carries `applied` (any value but false/null),
// or `applying` with a fingerprint other than the current file's (that write happened, or another
// writer changed the file since) or that is not a string: fail closed. `applying` equal to the
// current file's fingerprint names a write that never happened: the record is applied as usual.
// A copy is always appended AFTER its original, and the plugin keeps only a suffix (from its first
// unmovable line), so whatever of a record the plugin keeps, its marks are kept with it. A crash
// at any point leaves either no write (the `applying` marks still match) or a written file (they
// no longer do); a torn copy is an unreadable line like any other.

/// `Get-MachineHealthJournalPath`: `<health file>.journal`.
pub fn machine_health_journal_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".journal");
    PathBuf::from(os)
}

/// (wave 28c, D10) The notes of the journal's apply in this process ("health journal: <n>
/// unreadable line(s) kept in <file>"), taken by [`take_machine_health_journal_notes`].
static JOURNAL_NOTES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// `Get-MachineHealthJournalNotes`: the notes so far, and the list starts again - the run puts them
/// into its `warnings[]` (before the commit) or its summary (after it).
pub fn take_machine_health_journal_notes() -> Vec<String> {
    match JOURNAL_NOTES.lock() {
        Ok(mut g) => std::mem::take(&mut *g),
        Err(e) => std::mem::take(&mut *e.into_inner()),
    }
}

fn push_journal_note(note: String) {
    match JOURNAL_NOTES.lock() {
        Ok(mut g) => g.push(note),
        Err(e) => e.into_inner().push(note),
    }
}

/// Open a file for exclusive use (Windows: share mode none; elsewhere an advisory `flock`).
#[cfg(windows)]
fn open_exclusive(path: &Path, append: bool, create: bool) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut o = OpenOptions::new();
    if append {
        o.append(true);
    } else {
        o.read(true).write(true);
    }
    o.create(create).share_mode(0).open(path)
}

#[cfg(not(windows))]
fn open_exclusive(path: &Path, append: bool, create: bool) -> std::io::Result<std::fs::File> {
    let mut o = OpenOptions::new();
    if append {
        o.append(true);
    } else {
        o.read(true).write(true);
    }
    let f = o.create(create).open(path)?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => {
            Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
        }
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// `Add-MachineHealthJournal`: append one endpoint record to the journal (exclusive open, retried up
/// to 2 s). `Err(why)` when it was not written; never panics.
pub fn add_machine_health_journal(path: &Path, record: &MachineEndpoint) -> Result<(), String> {
    use std::io::Write;
    let j = machine_health_journal_path(path);
    if let Some(dir) = j.parent() {
        if !dir.as_os_str().is_empty() && !dir.is_dir() {
            return Err(format!("the directory {} does not exist", dir.display()));
        }
    }
    let mut line = serde_json::to_vec(record).map_err(|e| crate::one_line(&e.to_string()))?;
    line.push(b'\n');
    let started = std::time::Instant::now();
    loop {
        match open_exclusive(&j, true, true) {
            Ok(mut f) => {
                return f
                    .write_all(&line)
                    .and_then(|_| f.sync_all())
                    .map_err(|e| crate::one_line(&e.to_string()));
            }
            Err(e) => {
                // a sharing violation (32), a lock violation (33), a held flock: busy - wait
                let busy = matches!(
                    e.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::WouldBlock
                ) || matches!(e.raw_os_error(), Some(32) | Some(33));
                if !busy {
                    return Err(crate::one_line(&e.to_string()));
                }
                if started.elapsed() >= std::time::Duration::from_secs(2) {
                    return Err(format!("the journal {} stayed busy", j.display()));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

/// .NET ticks (100 ns since 0001-01-01 UTC) of an ISO time, `""` when it does not parse.
fn utc_ticks(iso: &str) -> String {
    match DateTime::parse_from_rfc3339(iso.trim()) {
        Ok(d) => {
            let d = d.with_timezone(&Utc);
            const UNIX_EPOCH_TICKS: i128 = 621_355_968_000_000_000;
            let t = UNIX_EPOCH_TICKS
                + d.timestamp() as i128 * 10_000_000
                + (d.timestamp_subsec_nanos() / 100) as i128;
            t.to_string()
        }
        Err(_) => String::new(),
    }
}

/// `Get-MachineHealthRecordKey`: the identity of an endpoint record for the journal's idempotent
/// apply - endpoint, class, kind, repository and the instant of `when`; (wave 29b, A6) a record that
/// carries a quota mark adds the mark's `until`.
fn machine_record_key(e: &MachineEndpoint) -> String {
    let mut k = format!(
        "{}|{}|{}|{}|{}",
        e.endpoint,
        e.class,
        e.kind,
        e.repo,
        utc_ticks(&e.when)
    );
    if let Some(m) = &e.quota_mark {
        k.push_str("|mark:");
        k.push_str(&utc_ticks(m["until"].as_str().unwrap_or("")));
    }
    k
}

/// (wave 2e, F11-1) Test-only faults in the journal's I/O (this thread only): the RC1 fixtures.
#[cfg(test)]
mod journal_faults {
    use std::cell::Cell;
    thread_local! {
        /// `Some(n)`: the journal read gets its first `n` bytes, then fails.
        pub static READ_FAILS_AFTER: Cell<Option<usize>> = const { Cell::new(None) };
        /// `true`: the journal's rewrite (emptying it) fails.
        pub static REWRITE_FAILS: Cell<bool> = const { Cell::new(false) };
        /// (wave 2h, F22-1) `true`: the update dies right after the health file is written (no
        /// applied mark appended, the journal not emptied) - a crash between the apply and the
        /// clearing.
        pub static CRASH_AFTER_WRITE: Cell<bool> = const { Cell::new(false) };
        /// (wave 2i, F29-1) `true`: the update dies right after the `applying` marks, before the
        /// health file is written.
        pub static CRASH_BEFORE_WRITE: Cell<bool> = const { Cell::new(false) };
        /// (wave 2i, F29-1) `true`: appending the `applying` marks fails.
        pub static APPLYING_MARK_FAILS: Cell<bool> = const { Cell::new(false) };
        /// (wave 2i, F29-1) `true`: appending the `applied` marks fails.
        pub static APPLIED_MARK_FAILS: Cell<bool> = const { Cell::new(false) };
    }
}

/// (wave 2e, F11-1) Read the whole journal from its start; a seek or read error is returned (the
/// bytes read so far are in `out` - the caller must not apply them).
fn read_journal(f: &mut std::fs::File, out: &mut Vec<u8>) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    f.seek(SeekFrom::Start(0))?;
    #[cfg(test)]
    if let Some(n) = journal_faults::READ_FAILS_AFTER.with(|c| c.get()) {
        f.take(n as u64).read_to_end(out)?;
        return Err(std::io::Error::other("injected read fault"));
    }
    f.read_to_end(out).map(|_| ())
}

/// (wave 2e, F11-1) Empty the journal - the only rewrite it ever gets.
fn empty_journal(f: &std::fs::File) -> std::io::Result<()> {
    #[cfg(test)]
    if journal_faults::REWRITE_FAILS.with(|c| c.get()) {
        return Err(std::io::Error::other("injected write fault"));
    }
    f.set_len(0)
}

/// (wave 2i, F29-1) The fingerprint of the health file's bytes that an `applying` mark carries and
/// is judged by: the lowercase hex SHA-256 of the file; `none` when there is no file; `unreadable`
/// when it cannot be read (it is then read as empty, as the plugin does).
fn health_fingerprint(bytes: &std::io::Result<Vec<u8>>) -> String {
    match bytes {
        Ok(b) => crate::sha256_hex(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "none".to_string(),
        Err(_) => "unreadable".to_string(),
    }
}

/// (wave 2i, F29-1) What a journal line's marks say about its record - see the journal section.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum JournalMark {
    /// No mark: the record as a run appended it - applied against the endpoint keys.
    Plain,
    /// `applying` with the current file's fingerprint: the write it was for never happened.
    Unwritten,
    /// `applying` with another fingerprint, or not a string: applied by that write, or since.
    Applying,
    /// `applied` (any value but false/null): applied.
    Applied,
}

fn journal_mark(v: &Value, current_fp: &str) -> JournalMark {
    if v.get("applied")
        .is_some_and(|a| !a.is_null() && *a != Value::Bool(false))
    {
        return JournalMark::Applied;
    }
    match v.get("applying") {
        None | Some(Value::Null) => JournalMark::Plain,
        Some(Value::String(f)) if f == current_fp => JournalMark::Unwritten,
        Some(_) => JournalMark::Applying,
    }
}

/// (wave 2i, F29-1) Append a marked copy of each record to the journal - its members as they are,
/// any earlier mark dropped, `member` set to `value` - each on a line of its own (a journal whose
/// last line has no line end, a torn append, gets one first: the torn bytes stay one unreadable
/// line), and flush it to disk. The journal is only ever appended to or emptied whole.
fn append_journal_marks(
    f: &mut std::fs::File,
    ends_with_newline: bool,
    records: &[&Value],
    member: &str,
    value: &Value,
) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let mut buf: Vec<u8> = Vec::new();
    if !ends_with_newline {
        buf.push(b'\n');
    }
    for r in records {
        let mut copy: serde_json::Map<String, Value> = r
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| k.as_str() != "applied" && k.as_str() != "applying")
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();
        copy.insert(member.to_string(), value.clone());
        serde_json::to_writer(&mut buf, &copy).map_err(std::io::Error::other)?;
        buf.push(b'\n');
    }
    f.seek(SeekFrom::End(0))?;
    // test builds: a fault writes half of the marks (a torn copy), then fails
    #[cfg(test)]
    if (member == "applying" && journal_faults::APPLYING_MARK_FAILS.with(|c| c.get()))
        || (member == "applied" && journal_faults::APPLIED_MARK_FAILS.with(|c| c.get()))
    {
        f.write_all(&buf[..buf.len() / 2])?;
        return Err(std::io::Error::other("injected mark fault"));
    }
    f.write_all(&buf)?;
    f.sync_all()
}

/// One unreadable journal line: its byte range (the line end included when there is one).
struct BadLine {
    start: usize,
    end: usize,
}

/// `Register-MachineRunning`: removes any existing row for `row.pid`, then adds it.
pub fn register_machine_running(
    path: &Path,
    row: MachineRunning,
    is_alive: &dyn Fn(u32, &str) -> bool,
) -> bool {
    let pid = row.pid;
    update_machine_health(path, None, Some(row), pid, is_alive, LockBudget::full())
        == HealthUpdate::Written
}

/// `Unregister-MachineRunning`: drops any running row for `pid`.
pub fn unregister_machine_running(
    path: &Path,
    pid: u32,
    is_alive: &dyn Fn(u32, &str) -> bool,
) -> bool {
    update_machine_health(path, None, None, pid, is_alive, LockBudget::full())
        == HealthUpdate::Written
}

/// `Get-MachineRunningCount`: the live running rows (per `is_alive`) whose endpoint is one of
/// `fingerprints` or - (wave 29b, E16) - whose plan is one of `plans` (whatever their endpoint,
/// engine and repository), excluding `exclude_panel`'s own rows when that panel id is non-empty.
/// Reads the file directly, not under the write lock.
pub fn machine_running_count(
    path: &Path,
    fingerprints: &[String],
    exclude_panel: &str,
    plans: &[String],
    is_alive: &dyn Fn(u32, &str) -> bool,
) -> MachineRunningCount {
    let rows: Vec<MachineRunning> = read_machine_health(path)
        .running
        .into_iter()
        .filter(|r| {
            (!r.endpoint.is_empty() && fingerprints.iter().any(|f| f == &r.endpoint))
                || (!r.plan.is_empty() && plans.iter().any(|p| !p.is_empty() && p == &r.plan))
        })
        .filter(|r| !(!exclude_panel.is_empty() && r.panel == exclude_panel))
        .filter(|r| is_alive(r.pid, &r.start_time))
        .collect();
    let by_plan = rows
        .iter()
        .filter(|r| !fingerprints.iter().any(|f| f == &r.endpoint))
        .cloned()
        .collect();
    MachineRunningCount { rows, by_plan }
}

/// The outcome of a machine-health update: written, skipped (nothing to record), blocked by a lock
/// timeout, or a write failure (wave 26c D2, wave 27c D7). Every non-`Written`/`Skipped` outcome
/// carries a cause the caller names in `machine-wide health not updated (<cause>)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthUpdate {
    /// The file was updated.
    Written,
    /// Nothing to record (no fingerprint, an operator-class failure, or no usable outcome/failure).
    Skipped,
    /// `<file>.lock` could not be acquired within the retry budget (`MachineHealthLastError`).
    LockTimeout,
    /// The lock was held but the read-modify-write itself failed (serialize/atomic-write); the
    /// string is the cause (wave 27c, D7).
    Failed(String),
}

impl HealthUpdate {
    /// (wave 27c, D7) The cause to name in the warning, or `None` for `Written`/`Skipped`.
    pub fn cause(&self) -> Option<String> {
        match self {
            HealthUpdate::Written | HealthUpdate::Skipped => None,
            HealthUpdate::LockTimeout => Some("lock timeout".to_string()),
            HealthUpdate::Failed(why) => Some(why.clone()),
        }
    }
    /// Whether the update did not happen for a real reason (a cause the caller warns about).
    pub fn failed(&self) -> bool {
        matches!(self, HealthUpdate::LockTimeout | HealthUpdate::Failed(_))
    }
}

/// Seconds per lock attempt (`CODEX_CONSULT_TEST_HEALTH_LOCK_SEC`, else 5); three attempts are
/// made (wave 26c, D2).
fn machine_lock_attempt_secs() -> f64 {
    crate::test_hooks::hook("CODEX_CONSULT_TEST_HEALTH_LOCK_SEC")
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| *v > 0.0)
        .unwrap_or(5.0)
}

const MACHINE_LOCK_ATTEMPTS: u32 = 3;

/// (wave 27c, D8) The lock budget of a machine-health update. The FULL budget — three attempts of
/// five seconds each (`CODEX_CONSULT_TEST_HEALTH_LOCK_SEC` shortens an attempt) — runs only OUTSIDE
/// the task write lock. Inside the write lock a run takes the BOUNDED budget (one attempt of at
/// most one second) so the health retry never extends the hold on the commit lock.
#[derive(Debug, Clone, Copy)]
pub struct LockBudget {
    attempts: u32,
    attempt_secs: f64,
}

impl LockBudget {
    /// The full budget: three attempts of `CODEX_CONSULT_TEST_HEALTH_LOCK_SEC` (else 5) seconds.
    pub fn full() -> Self {
        LockBudget {
            attempts: MACHINE_LOCK_ATTEMPTS,
            attempt_secs: machine_lock_attempt_secs(),
        }
    }
    /// The bounded in-lock budget: one attempt of at most one second.
    pub fn bounded() -> Self {
        LockBudget {
            attempts: 1,
            attempt_secs: machine_lock_attempt_secs().min(1.0),
        }
    }
}

/// Acquire the machine-health lock file (`<path>.lock`, wave 26c D2 / 27c D8) within `budget`, each
/// attempt polling with a doubling back-off (25 ms, capped at 500 ms). `None` when the lock could
/// never be taken.
#[cfg(windows)]
fn acquire_machine_lock(lock_path: &Path, budget: LockBudget) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let open = || {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(lock_path)
    };
    let attempt = std::time::Duration::from_secs_f64(budget.attempt_secs);
    for _ in 0..budget.attempts {
        let started = std::time::Instant::now();
        let mut delay = std::time::Duration::from_millis(25);
        loop {
            match open() {
                Ok(f) => return Some(f),
                Err(_) => {
                    if started.elapsed() >= attempt {
                        break;
                    }
                    std::thread::sleep(delay);
                    delay = (delay * 2).min(std::time::Duration::from_millis(500));
                }
            }
        }
    }
    None
}

/// Non-Windows: there is no share mode, so the lock is an exclusive advisory `flock` on the file
/// (the same mechanism `store.rs` uses for the task lock). The file is created once and kept; a
/// crash releases the lock with the handle, so a stale `.lock` can never block the next writer
/// (a `create_new` file would).
#[cfg(not(windows))]
fn acquire_machine_lock(lock_path: &Path, budget: LockBudget) -> Option<std::fs::File> {
    let open = || -> std::io::Result<std::fs::File> {
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        match f.try_lock() {
            Ok(()) => Ok(f),
            Err(std::fs::TryLockError::WouldBlock) => {
                Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    };
    let attempt = std::time::Duration::from_secs_f64(budget.attempt_secs);
    for _ in 0..budget.attempts {
        let started = std::time::Instant::now();
        let mut delay = std::time::Duration::from_millis(25);
        loop {
            match open() {
                Ok(f) => return Some(f),
                Err(_) => {
                    if started.elapsed() >= attempt {
                        break;
                    }
                    std::thread::sleep(delay);
                    delay = (delay * 2).min(std::time::Duration::from_millis(500));
                }
            }
        }
    }
    None
}

/// (wave 28b, D13) The test hook `CODEX_CONSULT_TEST_HEALTH_FAIL_FIRST=1` (test mode only) has been
/// used in this process.
static HEALTH_FAIL_FIRST_DONE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// (wave 9f, F78-2) Is this an id-carrying instant-429 cap-evidence row? `machine_endpoint_consults`
/// mirrors a machine record with `finished_at == when` (wall 0 < `INSTANT_429_SECS`), so a
/// burst-class quota record that carries a consult id is exactly the instant 429 the cap-pair
/// detector counts. Such a row is retained for `CAP_PAIR_RETENTION_MINUTES` and evicted last.
fn is_cap_evidence(e: &MachineEndpoint) -> bool {
    !e.consult_id.is_empty() && e.class == "quota" && e.kind == "burst"
}

/// (wave 9g, F80-1) Is this machine row what `endpoint_health` treats as a CLEARING SUCCESS - a
/// usable reply that suppresses older cap candidates (its `newest_ok`)? `machine_endpoint_consults`
/// mirrors a `class == "ok"` row as the outcome `"usable reply"`, which [`is_usable_outcome`]
/// accepts (`is_usable_outcome("usable reply")`); no other machine class yields a usable outcome, so
/// `class == "ok"` is the faithful machine-side form of that predicate.
fn is_clearing_success(e: &MachineEndpoint) -> bool {
    e.class == "ok"
}

/// A machine row's `when` as UTC, if it parses.
fn when_utc(e: &MachineEndpoint) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(&e.when)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// (wave 9h, F82-1 / wave 9i, F84-1) The CLEARING ANCHOR of each endpoint fingerprint: the identity
/// `(when, machine_record_key)` of EXACTLY ONE clearing-success row ([`is_clearing_success`]) - the
/// newest `when`, ties broken by the greater record key (lexicographic, so the choice is deterministic
/// across writers). The anchor is protected like cap evidence - kept for `CAP_PAIR_RETENTION_MINUTES`
/// and evicted only in the last cap tier - so evidence that arrives LATE (appended from a busy journal
/// held past the open retries, or a delayed direct retry) is still superseded on the update that merges
/// it and can never resurrect a refusal the success had cleared. Older `ok` rows AND redundant rows tied
/// on the newest `when` stay plain (tier 1), so they cannot consume the protected tier and crowd out
/// another endpoint's only clearing proof (F84-1). Computed once and reused for the supersede step,
/// retention and the cap.
fn anchor_of(
    endpoints: &[MachineEndpoint],
) -> std::collections::HashMap<String, (DateTime<Utc>, String)> {
    let mut anchors: std::collections::HashMap<String, (DateTime<Utc>, String)> =
        std::collections::HashMap::new();
    for e in endpoints {
        if is_clearing_success(e) {
            if let Some(w) = when_utc(e) {
                let key = machine_record_key(e);
                anchors
                    .entry(e.endpoint.clone())
                    .and_modify(|cur| {
                        if w > cur.0 || (w == cur.0 && key > cur.1) {
                            *cur = (w, key.clone());
                        }
                    })
                    .or_insert_with(|| (w, key.clone()));
            }
        }
    }
    anchors
}

/// (wave 9h, F82-1 / wave 9i, F84-1) Is this row the single chosen clearing anchor of its endpoint?
/// Both the `when` and the record key must match, so at most one row per endpoint is an anchor.
fn is_anchor(
    e: &MachineEndpoint,
    anchors: &std::collections::HashMap<String, (DateTime<Utc>, String)>,
) -> bool {
    is_clearing_success(e)
        && anchors
            .get(&e.endpoint)
            .is_some_and(|(w, key)| when_utc(e) == Some(*w) && machine_record_key(e) == *key)
}

/// Drop up to `drop` of the rows for which `pred` holds, OLDEST by `when` first (an unparseable `when`
/// sorts first, so it is dropped first). Returns how many still need dropping.
fn drop_oldest_matching(
    endpoints: &mut Vec<MachineEndpoint>,
    drop: usize,
    pred: impl Fn(&MachineEndpoint) -> bool,
) -> usize {
    if drop == 0 {
        return 0;
    }
    let mut cand: Vec<usize> = (0..endpoints.len())
        .filter(|&i| pred(&endpoints[i]))
        .collect();
    cand.sort_by_key(|&i| when_utc(&endpoints[i]));
    let cut: std::collections::HashSet<usize> = cand.into_iter().take(drop).collect();
    let removed = cut.len();
    let mut i = 0usize;
    endpoints.retain(|_| {
        let keep = !cut.contains(&i);
        i += 1;
        keep
    });
    drop - removed
}

/// (wave 9f, F78-2 / wave 9h, F82-1) Enforce the record cap in three tiers, protecting cap evidence
/// and the clearing anchors longest. First evict NON-protected rows (from the front, oldest first as
/// the list is built). If still over, evict cap evidence ([`is_cap_evidence`]) OLDEST FIRST by `when`.
/// Only if still over, evict the clearing anchors ([`is_anchor`]) oldest first. So an endpoint's older
/// evidence always goes before its anchor, and a lone old anchor outlives newer filler evidence -
/// without it, a success evicted here while its pair waits in a busy journal would restore the refusal
/// (F82-1). At most one row per endpoint is an anchor (wave 9i, F84-1), so redundant equal-time
/// successes are plain tier-1 rows and cannot crowd this protected tier.
fn cap_machine_endpoints(
    endpoints: &mut Vec<MachineEndpoint>,
    max: usize,
    anchors: &std::collections::HashMap<String, (DateTime<Utc>, String)>,
) {
    if endpoints.len() <= max {
        return;
    }
    let mut drop = endpoints.len() - max;
    // tier 1: non-protected rows, in list order (oldest first)
    endpoints.retain(|e| {
        if drop > 0 && !is_cap_evidence(e) && !is_anchor(e, anchors) {
            drop -= 1;
            false
        } else {
            true
        }
    });
    // tier 2: cap evidence, oldest by `when`
    drop = drop_oldest_matching(endpoints, drop, is_cap_evidence);
    // tier 3: the clearing anchors, oldest by `when`
    drop_oldest_matching(endpoints, drop, |e| is_anchor(e, anchors));
}

/// Read-modify-write the machine health file under the `<path>.lock` exclusive lock: apply the
/// journal (wave 28b, D13), then `add_endpoint`/`add_running`/`remove_pid`, prune stale endpoints and
/// dead running rows, cap endpoints to the last 500 (cap evidence and clearing anchors evicted last),
/// and write atomically; then move the journal's
/// unreadable lines to `<journal>.bad` and empty the journal by what was applied or moved; (wave 2i,
/// F29-1) the journal's records are marked `applying` before the write and, when the journal is
/// kept, `applied` after it, and a record so marked is never applied again. Never panics; a failure
/// is named.
fn update_machine_health(
    path: &Path,
    add_endpoint: Option<MachineEndpoint>,
    add_running: Option<MachineRunning>,
    remove_pid: u32,
    is_alive: &dyn Fn(u32, &str) -> bool,
    budget: LockBudget,
) -> HealthUpdate {
    // (wave 28b, D13) TEST HOOK (test mode only): CODEX_CONSULT_TEST_HEALTH_FAIL_FIRST=1 - the FIRST
    // update of this process that adds an endpoint record fails (a lock timeout): the run's own
    // record before the commit, so the journal and the retry after the commit can be watched.
    if add_endpoint.is_some()
        && crate::test_hooks::hook("CODEX_CONSULT_TEST_HEALTH_FAIL_FIRST")
            .map(|v| v.trim() == "1")
            .unwrap_or(false)
        && !HEALTH_FAIL_FIRST_DONE.swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return HealthUpdate::Failed(
            "lock timeout (test hook CODEX_CONSULT_TEST_HEALTH_FAIL_FIRST)".to_string(),
        );
    }
    // (wave 27c, D7) a failure that is NOT a lock timeout is named by its cause. A missing parent
    // directory is checked first (the plugin's `[IO.Directory]::Exists` guard) so it is not
    // mistaken for a lock timeout when the `.lock` cannot be created.
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() && !dir.is_dir() {
            return HealthUpdate::Failed(format!("the directory {} does not exist", dir.display()));
        }
    }
    let mut lock_os = path.as_os_str().to_os_string();
    lock_os.push(".lock");
    let lock_path = PathBuf::from(lock_os);
    // (wave 26c D2 / 27c D8) a lock timeout is a distinct outcome; inside the task write lock the
    // caller passes the BOUNDED budget and does the full retry after the lock is released.
    let lock = match acquire_machine_lock(&lock_path, budget) {
        Some(f) => f,
        None => return HealthUpdate::LockTimeout,
    };

    let result = (|| -> Result<(), String> {
        use std::io::Write;
        let health_bytes = crate::run_fs::read_bounded(path);
        // what was refused is not an empty file: writing over it would lose its records
        if let Err(e) = &health_bytes {
            if crate::run_fs::is_refusal(e) {
                return Err(crate::one_line(&e.to_string()));
            }
        }
        // (wave 2i, F29-1) the fingerprint the journal's `applying` marks are judged by (and that
        // this update's own marks carry): the file's bytes before this update writes it
        let current_fp = health_fingerprint(&health_bytes);
        let current = match &health_bytes {
            Ok(b) => parse_machine_health(b),
            Err(_) => MachineHealth::default(),
        };
        let mut endpoints = current.endpoints;
        let mut keys: std::collections::HashSet<String> =
            endpoints.iter().map(machine_record_key).collect();

        // (wave 28b, D13) the journal: held exclusively until the file is written, then emptied
        // (busy: left for the next update). (wave 28c, D10 / F42-6, F44-1) read as BYTES, line by
        // line: a line that parses is applied; one that does not (a torn append of a writer that
        // died) is MOVED to <journal>.bad after the write.
        let journal_path = machine_health_journal_path(path);
        let mut journal: Option<std::fs::File> = None;
        let mut j_bytes: Vec<u8> = Vec::new();
        let mut j_bad: Vec<BadLine> = Vec::new();
        // (wave 2i, F29-1) the journal's records in their order (the line's object, the record, its
        // key) and what their marks say: the keys applied (never applied again), the keys that
        // have an `applied` line, the keys that have an `applying` line of these very bytes
        let mut j_records: Vec<(Value, MachineEndpoint, String)> = Vec::new();
        let mut done: std::collections::HashSet<String> = Default::default();
        let mut marked: std::collections::HashSet<String> = Default::default();
        let mut unwritten: std::collections::HashSet<String> = Default::default();
        if journal_path.is_file() {
            for _ in 0..20 {
                match open_exclusive(&journal_path, false, false) {
                    Ok(f) => {
                        journal = Some(f);
                        break;
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                }
            }
            if let Some(f) = journal.as_mut() {
                // (wave 2e, F11-1) a seek or read error fails the update before anything is
                // written: the bytes read so far are not applied and the journal is not touched.
                read_journal(f, &mut j_bytes).map_err(|e| {
                    format!(
                        "journal read failed: {} (the journal {} is kept)",
                        crate::one_line(&e.to_string()),
                        journal_path.display()
                    )
                })?;
                let mut pos = 0usize;
                while pos < j_bytes.len() {
                    let end = match j_bytes[pos..].iter().position(|b| *b == b'\n') {
                        Some(i) => pos + i + 1,
                        None => j_bytes.len(),
                    };
                    let line = String::from_utf8_lossy(&j_bytes[pos..end]);
                    let t = line.trim().trim_start_matches('\u{feff}');
                    if !t.is_empty() {
                        let rec = serde_json::from_str::<Value>(t)
                            .ok()
                            .filter(|v| {
                                v.is_object()
                                    && v["endpoint"].as_str().is_some_and(|e| !e.is_empty())
                            })
                            .and_then(|v| {
                                serde_json::from_value::<MachineEndpoint>(v.clone())
                                    .ok()
                                    .map(|r| (v, r))
                            });
                        match rec {
                            Some((v, r)) => {
                                let k = machine_record_key(&r);
                                match journal_mark(&v, &current_fp) {
                                    JournalMark::Applied => {
                                        marked.insert(k.clone());
                                        done.insert(k.clone());
                                    }
                                    JournalMark::Applying => {
                                        done.insert(k.clone());
                                    }
                                    JournalMark::Unwritten => {
                                        unwritten.insert(k.clone());
                                    }
                                    JournalMark::Plain => {}
                                }
                                j_records.push((v, r, k));
                            }
                            None => j_bad.push(BadLine { start: pos, end }),
                        }
                    }
                    pos = end;
                }
                // (wave 2i, F29-1) applied in a second pass: a record's marks follow it anywhere
                // later in the journal
                for (_, r, k) in &j_records {
                    if !done.contains(k) && keys.insert(k.clone()) {
                        endpoints.push(r.clone());
                    }
                }
            }
        }

        if let Some(e) = add_endpoint {
            // (wave 2h, F22-1) the same record the journal already delivered is not added again
            let k = machine_record_key(&e);
            if !done.contains(&k) && keys.insert(k) {
                endpoints.push(e);
            }
        }
        let mut running = current.running;
        if remove_pid > 0 {
            running.retain(|r| r.pid != remove_pid);
        }
        if let Some(r) = add_running {
            running.push(r);
        }

        // (wave 9h, F82-1) the clearing anchors, computed ONCE from the merged rows and reused by the
        // supersede step, retention and the cap. The anchor (an endpoint's newest clearing success)
        // survives so that late-arriving evidence is still superseded.
        let anchors = anchor_of(&endpoints);

        // (wave 9g, F80-1) durably eliminate SUPERSEDED cap evidence, after merging and BEFORE
        // retention and the 500-cap. For each endpoint, the clearing anchor (its newest usable reply,
        // what `endpoint_health`'s `newest_ok` uses to suppress older candidates) drops every
        // id-carrying instant-429 evidence row of that endpoint whose `when` is not newer than it.
        // Without this, retention is asymmetric - evidence lives 35 days and is evicted last, a plain
        // success only 24 h and is evicted first - so a machine-only reader (no ledger of its own)
        // would lose the success and falsely reinstate the refusal. Dropping is durable and matches
        // how the cap/retention already evict rows; the journal's applied marks (written below from
        // `j_records`, not from survivors) still bar any resurrection.
        if !anchors.is_empty() {
            endpoints.retain(|e| {
                if is_cap_evidence(e) {
                    if let Some((succ, _)) = anchors.get(&e.endpoint) {
                        if when_utc(e).is_some_and(|w| w <= *succ) {
                            return false;
                        }
                    }
                }
                true
            });
        }

        let now = Utc::now();
        endpoints.retain(|e| {
            let recent = DateTime::parse_from_rfc3339(&e.when)
                .map(|w| crate::retention::machine_row_recent(now - w.with_timezone(&Utc)))
                .unwrap_or(false);
            // (wave 9f, F78-2) an id-carrying instant-429 cap-evidence row is kept for the full
            // cap-pair retention (35 days), even after its burst `until` expired, so a reader in
            // ANOTHER repository (with no ledger copies of its own) still sees the pair until the
            // entry's declared reset. The per-entry period rule still gates the verdict downstream.
            // (wave 9h, F82-1) the clearing anchor of an endpoint is kept just as long, so late
            // evidence merged by a later update is still superseded instead of reviving the refusal.
            let within_retention = when_utc(e)
                .map(|w| crate::retention::within_cap_retention_dur(now - w))
                .unwrap_or(false);
            let evidence_kept = is_cap_evidence(e) && within_retention;
            let anchor_kept = is_anchor(e, &anchors) && within_retention;
            // (wave 29b, E15) an ok record stays while its quota mark still blocks
            let until = e
                .until
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .or_else(|| {
                    e.quota_mark
                        .as_ref()
                        .and_then(|m| m["until"].as_str())
                        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                });
            // (wave 8 = plugin wave 30) and any record while a quota window it carries still blocks
            let until = until.or_else(|| {
                e.quota
                    .as_ref()
                    .and_then(|q| crate::quota::blocking_window(q, now))
                    .and_then(|w| w.resets_at)
            });
            let still_out = until.map(|u| u.with_timezone(&Utc) > now).unwrap_or(false);
            recent || still_out || evidence_kept || anchor_kept
        });
        cap_machine_endpoints(&mut endpoints, MACHINE_HEALTH_MAX_ENDPOINTS, &anchors);
        running.retain(|r| is_alive(r.pid, &r.start_time));

        let out = serde_json::json!({
            "health_version": 1,
            "endpoints": endpoints,
            "running": running,
        });
        // (wave 26b, D13) written through the Windows PowerShell 5.1 `ConvertTo-Json` formatter the
        // plugin uses (`ps_json`), not serde pretty: both tools rewrite the same file, so its bytes
        // must not flip with the last writer. The plugin writes it with `Write-TextAtomic` (no
        // CRLF->LF pass), so the on-disk form is CRLF between lines + a trailing LF.
        let bytes = crate::ps_json::to_ps_json_crlf_bytes(&out)
            .map_err(|e| format!("write failed: {}", crate::one_line(&e.to_string())))?;
        // (wave 2i, F29-1) the write-ahead marks: every record of the journal without an applied
        // line, and without an `applying` line of these bytes yet, gets an `applying` copy BEFORE
        // the file is written - a crash after the write leaves them naming bytes the file no longer
        // has (applied), a crash before it leaves them naming its bytes (not applied). A failure
        // here fails the update before anything is written.
        let mut j_ends_nl = j_bytes.last().is_none_or(|b| *b == b'\n');
        if let Some(f) = journal.as_mut() {
            let mut seen = std::collections::HashSet::new();
            let pend: Vec<&Value> = j_records
                .iter()
                .filter(|(_, _, k)| {
                    !done.contains(k) && !unwritten.contains(k) && seen.insert(k.clone())
                })
                .map(|(v, _, _)| v)
                .collect();
            if !pend.is_empty() {
                append_journal_marks(
                    f,
                    j_ends_nl,
                    &pend,
                    "applying",
                    &Value::String(current_fp.clone()),
                )
                .map_err(|e| {
                    format!(
                        "journal not marked: {} (the journal {} is kept; nothing applied)",
                        crate::one_line(&e.to_string()),
                        journal_path.display()
                    )
                })?;
                j_ends_nl = true;
            }
        }
        #[cfg(test)]
        if journal_faults::CRASH_BEFORE_WRITE.with(|c| c.get()) {
            return Err("injected crash before the health write".to_string());
        }
        crate::store::write_text_atomic(path, &bytes)
            .map_err(|e| format!("write failed: {}", crate::one_line(&e.to_string())))?;
        #[cfg(test)]
        if journal_faults::CRASH_AFTER_WRITE.with(|c| c.get()) {
            return Err("injected crash after the health write".to_string());
        }

        // (D13) applied: the journal is emptied (a crash before this applies it again - the
        // endpoint keys and the `applying` marks make that a no-op); (wave 28c, D10) first the
        // unreadable lines go to <journal>.bad (with the time). (wave 2e, F11-1) The journal is
        // only ever emptied WHOLE (or appended to), never rewritten in place: when a line could not
        // be moved, the whole journal stays, since an in-place rewrite of the suffix that failed
        // half-way would lose the bytes not yet rewritten. A failure to empty it fails the update
        // (the journal is kept whole). (wave 2i, F29-1) A KEPT journal is replayed later - by C3 or
        // by the plugin - when retention or the cap may have removed its records' keys from the
        // endpoint list: every record of it without an `applied` line gets one (an appended copy).
        if let Some(f) = journal.as_mut() {
            let mut empty_it = true;
            if !j_bad.is_empty() {
                let mut bad_os = journal_path.as_os_str().to_os_string();
                bad_os.push(".bad");
                let bad_path = PathBuf::from(bad_os);
                let moved = (|| -> std::io::Result<()> {
                    let mut b = open_exclusive(&bad_path, true, true)?;
                    for bl in &j_bad {
                        let mut len = bl.end - bl.start;
                        if len > 0 && j_bytes[bl.end - 1] == b'\n' {
                            len -= 1;
                        }
                        let head = format!(
                            "{}\t",
                            chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z")
                        );
                        b.write_all(head.as_bytes())?;
                        b.write_all(&j_bytes[bl.start..bl.start + len])?;
                        b.write_all(b"\n")?;
                    }
                    b.sync_all()
                })()
                .is_ok();
                if moved {
                    push_journal_note(format!(
                        "health journal: {} unreadable line(s) kept in {}",
                        j_bad.len(),
                        bad_path.display()
                    ));
                } else {
                    // not moved: they stay in the journal - the whole journal stays
                    empty_it = false;
                    push_journal_note(format!(
                        "health journal: {} unreadable line(s) could not be moved to {} - kept in {}",
                        j_bad.len(),
                        bad_path.display(),
                        journal_path.display()
                    ));
                }
            }
            // (wave 2i, F29-1) the `applied` copies a kept journal gets
            let mut seen = std::collections::HashSet::new();
            let to_mark: Vec<&Value> = j_records
                .iter()
                .filter(|(_, _, k)| !marked.contains(k) && seen.insert(k.clone()))
                .map(|(v, _, _)| v)
                .collect();
            let mark_applied = |f: &mut std::fs::File| -> std::io::Result<()> {
                if to_mark.is_empty() {
                    return Ok(());
                }
                append_journal_marks(f, j_ends_nl, &to_mark, "applied", &Value::Bool(true))
            };
            if empty_it {
                if let Err(e) = empty_journal(f) {
                    let marks = match mark_applied(f) {
                        Ok(()) => "its records are marked as applied".to_string(),
                        Err(e2) => format!(
                            "its records not marked as applied either: {} - their applying marks stand",
                            crate::one_line(&e2.to_string())
                        ),
                    };
                    return Err(format!(
                        "journal not emptied: {} (the journal {} is kept; {})",
                        crate::one_line(&e.to_string()),
                        journal_path.display(),
                        marks
                    ));
                }
            } else {
                mark_applied(f).map_err(|e| {
                    format!(
                        "journal not marked as applied: {} (the journal {} is kept; its records keep their applying marks)",
                        crate::one_line(&e.to_string()),
                        journal_path.display()
                    )
                })?;
            }
        }
        Ok(())
    })();

    // Release and remove the lock file we acquired (both platforms), so a waiter never inherits a
    // held name and the machine-wide `.lock` never lingers. Non-Windows: the handle's flock is the
    // lock and the file's NAME is what the next writer locks, so the file stays (removing it would
    // let a waiter that opened the old inode and a newcomer hold the lock at once).
    drop(lock);
    #[cfg(windows)]
    let _ = std::fs::remove_file(&lock_path);

    match result {
        Ok(()) => HealthUpdate::Written,
        // (wave 27c, D7) the lock was held but the read-modify-write failed: a named failure, not a
        // silent skip, so the caller sets the retry flag and warns.
        Err(why) => HealthUpdate::Failed(why),
    }
}

/// (wave 28b, D13) An update that only applies the journal (and prunes) - what every later update
/// does first; for the tests and a caller with nothing else to add.
pub fn apply_machine_health_journal(
    path: &Path,
    is_alive: &dyn Fn(u32, &str) -> bool,
) -> HealthUpdate {
    update_machine_health(path, None, None, 0, is_alive, LockBudget::full())
}

/// `Get-MachineEndpointConsults`: synthesizes a "consult" `Value` per machine-health record
/// for `fingerprint`, in the shape `endpoint_health` already reads, so a caller can fold the
/// machine file's records in alongside the ledger's own consults.
pub fn machine_endpoint_consults(path: &Path, fingerprint: &str) -> Vec<Value> {
    machine_consults_filtered(path, Some(fingerprint))
}

/// Every endpoint record of the machine file as a synthetic consult (all fingerprints), for
/// folding into an [`endpoint_health`] computation across a repository's own ledgers.
pub fn machine_endpoint_consults_all(path: &Path) -> Vec<Value> {
    machine_consults_filtered(path, None)
}

fn machine_consults_filtered(path: &Path, fingerprint: Option<&str>) -> Vec<Value> {
    read_machine_health(path)
        .endpoints
        .into_iter()
        .filter(|e| fingerprint.is_none_or(|fp| e.endpoint == fp))
        .filter_map(|e| {
            let mut v = serde_json::json!({
                "when": e.when,
                "n": 0,
                "finished_at": e.when,
                // (C3 model-health) the record's model travels on the synthetic reviewer, so a
                // per-MODEL unsupported mark folds into another repository's health on the right model
                "reviewer": { "provider_fingerprint": e.endpoint, "model": e.model },
                // (wave 9b, F66-3) a synthetic consultation: marked, and carrying the consult id
                // when the record has one
                "machine": true,
            });
            if !e.consult_id.is_empty() {
                v["consult_id"] = Value::String(e.consult_id.clone());
            }
            if e.class.is_empty() {
                // (wave 8 = plugin wave 30) a record of class '' carries only the quota windows of
                // a run: no outcome (a record without a class and without them is skipped)
                let q = e.quota.clone()?;
                v["bridge_outcome"] = Value::String(String::new());
                v["provider_failure"] = Value::Null;
                v["quota"] = q;
                return Some(v);
            }
            if e.class == "ok" {
                v["bridge_outcome"] = Value::String("usable reply".into());
                // (wave 29b, E15) a usable reply with a quota mark: the mark travels as
                // engine_run.quota_mark (its own when, reset and until when valid)
                if let Some(mk) = e.quota_mark.as_ref().filter(|m| m.is_object()) {
                    let valid = |k: &str| -> Value {
                        if dto(&mk[k]).is_some() {
                            mk[k].clone()
                        } else {
                            Value::Null
                        }
                    };
                    let when = if dto(&mk["when"]).is_some() {
                        mk["when"].clone()
                    } else {
                        Value::String(e.when.clone())
                    };
                    v["engine_run"] = serde_json::json!({
                        "quota_mark": {
                            "class": "quota",
                            "kind": mk["kind"].as_str().unwrap_or(""),
                            "code": "",
                            "message": mk["message"].as_str().unwrap_or(""),
                            "when": when,
                            "retry_after": valid("retry_after"),
                            "until": valid("until"),
                        }
                    });
                }
            } else {
                let msg = if !e.message.is_empty() {
                    e.message.clone()
                } else {
                    e.class.clone()
                };
                v["bridge_outcome"] = Value::String(format!("failed: {msg}"));
                v["provider_failure"] = serde_json::json!({
                    "class": e.class,
                    "kind": e.kind,
                    "message": e.message,
                    "when": e.when,
                    "retry_after": e.retry_after,
                    "until": e.until,
                });
            }
            v["quota"] = e.quota.clone().unwrap_or(Value::Null);
            Some(v)
        })
        .collect()
}

#[cfg(test)]
mod machine_health_tests {
    use super::*;

    fn journal_scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "c3-journal-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn ok_record(fp: &str, repo: &str) -> MachineEndpoint {
        new_machine_health_record(fp, "usable reply", None, repo).unwrap()
    }

    fn endpoints_of(path: &Path, fp: &str) -> usize {
        read_machine_health(path)
            .endpoints
            .iter()
            .filter(|e| e.endpoint == fp)
            .count()
    }

    /// A health file over the limit is not read as an empty one and written over.
    #[test]
    fn a_health_file_that_is_refused_is_left_as_it_is() {
        let dir = journal_scratch("huge");
        let hp = dir.join("health.json");
        let len = crate::run_fs::MAX_READ + 1;
        std::fs::File::create(&hp).unwrap().set_len(len).unwrap();
        let rec = ok_record("fp-huge", "C:\\repo-a");
        let alive = |_: u32, _: &str| true;
        let r = update_machine_health(&hp, Some(rec), None, 0, &alive, LockBudget::full());
        assert!(matches!(r, HealthUpdate::Failed(_)));
        assert_eq!(std::fs::metadata(&hp).unwrap().len(), len);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 28b, D13) the journal beside the health file: any later update applies it and empties
    // it; the same record again (journal + direct) adds nothing.
    #[test]
    fn the_journal_is_applied_once_and_emptied() {
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("apply");
        let hp = dir.join("health.json");
        let rec = ok_record("fp-28b", "C:\\repo-a");
        add_machine_health_journal(&hp, &rec).unwrap();
        let jp = machine_health_journal_path(&hp);
        assert_eq!(jp, dir.join("health.json.journal"));
        assert_eq!(std::fs::read_to_string(&jp).unwrap().lines().count(), 1);
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-28b"), 1);
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        add_machine_health_journal(&hp, &rec).unwrap();
        assert_eq!(
            add_machine_health_endpoint(&hp, &rec, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-28b"), 1);
        // a missing directory is named, for the journal as for the file
        let missing = dir.join("no-such").join("health.json");
        let e = add_machine_health_journal(&missing, &rec).unwrap_err();
        assert!(
            e.starts_with("the directory ") && e.ends_with(" does not exist"),
            "{e}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 28c, D10) torn lines go to <journal>.bad ("<time>\t<bytes>"), the good ones are
    // applied, the journal is emptied once everything was applied or moved; (wave 2e, F11-1) a
    // .bad that cannot be written keeps the WHOLE journal (never rewritten in place) - (wave 2i,
    // F29-1) its bytes stay a prefix, its records' marks are appended after them.
    #[test]
    fn torn_journal_lines_are_moved_aside_never_dropped() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("torn");
        let hp = dir.join("health-j.json");
        let jp = machine_health_journal_path(&hp);
        let bad_path = PathBuf::from(format!("{}.bad", jp.display()));
        let a = serde_json::to_string(&ok_record("fp-a", "C:\\repo-a")).unwrap();
        let b = serde_json::to_string(&ok_record("fp-b", "C:\\repo-b")).unwrap();
        let torn1 = r#"{"endpoint":"fp-torn","cla"#;
        let torn2 = r#"{"endpoint":"fp-tail"#;
        std::fs::write(&jp, format!("{a}\n{torn1}\n{b}\n{torn2}")).unwrap();
        let _ = take_machine_health_journal_notes();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        let notes = take_machine_health_journal_notes();
        assert_eq!(endpoints_of(&hp, "fp-a"), 1);
        assert_eq!(endpoints_of(&hp, "fp-b"), 1);
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        let bad = std::fs::read_to_string(&bad_path).unwrap();
        let bl: Vec<&str> = bad.lines().collect();
        assert_eq!(bl.len(), 2, "{bad}");
        assert!(
            bl[0].contains('\t') && bl[0].ends_with(&format!("\t{torn1}")),
            "{bad}"
        );
        assert!(bl[1].ends_with(&format!("\t{torn2}")), "{bad}");
        assert_eq!(
            notes,
            vec![format!(
                "health journal: 2 unreadable line(s) kept in {}",
                bad_path.display()
            )]
        );
        // the .bad cannot be written (a directory is in its place)
        std::fs::remove_file(&bad_path).unwrap();
        std::fs::create_dir_all(&bad_path).unwrap();
        let c = serde_json::to_string(&ok_record("fp-c", "C:\\repo-c")).unwrap();
        let d = serde_json::to_string(&ok_record("fp-d", "C:\\repo-d")).unwrap();
        std::fs::write(&jp, format!("{c}\ngarbage-line\n{d}\n")).unwrap();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        let notes2 = take_machine_health_journal_notes().join("|");
        let kept = std::fs::read_to_string(&jp).unwrap();
        assert!(
            kept.starts_with(&format!("{c}\ngarbage-line\n{d}\n")),
            "{kept}"
        );
        assert_eq!(mark_counts(&jp, "fp-c"), (1, 1));
        assert_eq!(mark_counts(&jp, "fp-d"), (1, 1));
        assert_eq!(kept.lines().count(), 3 + 4, "{kept}");
        assert!(
            notes2.contains("could not be moved to") && notes2.contains(" - kept in "),
            "{notes2}"
        );
        assert_eq!(endpoints_of(&hp, "fp-c"), 1);
        std::fs::remove_dir_all(&bad_path).unwrap();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        assert_eq!(endpoints_of(&hp, "fp-c"), 1);
        assert_eq!(endpoints_of(&hp, "fp-d"), 1);
        assert_eq!(
            take_machine_health_journal_notes(),
            vec![format!(
                "health journal: 1 unreadable line(s) kept in {}",
                bad_path.display()
            )]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The journal notes are process-wide: the tests that read them run one at a time.
    fn notes_lock() -> std::sync::MutexGuard<'static, ()> {
        static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
        L.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// (wave 2e, F11-1 / RC1) Runs `f` with a journal fault injected on this thread, cleared after.
    fn with_fault<T>(read_after: Option<usize>, rewrite: bool, f: impl FnOnce() -> T) -> T {
        journal_faults::READ_FAILS_AFTER.with(|c| c.set(read_after));
        journal_faults::REWRITE_FAILS.with(|c| c.set(rewrite));
        let r = f();
        journal_faults::READ_FAILS_AFTER.with(|c| c.set(None));
        journal_faults::REWRITE_FAILS.with(|c| c.set(false));
        r
    }

    // (wave 2e, F11-1 / RC1) a read that fails after part of the journal: the update fails before
    // anything is written - no record of the part read is applied, the add is not written either,
    // the journal keeps every byte; with the fault removed the replay applies everything once.
    #[test]
    fn a_partial_journal_read_failure_keeps_every_byte_and_fails() {
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("readfault");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        let a = serde_json::to_string(&ok_record("fp-ra", "C:\\repo-a")).unwrap();
        let b = serde_json::to_string(&ok_record("fp-rb", "C:\\repo-b")).unwrap();
        let journal = format!("{a}\n{b}\n");
        std::fs::write(&jp, &journal).unwrap();
        let direct = ok_record("fp-rdirect", "C:\\repo-d");
        // the first record and half of the second are read, then the read fails
        let cut = a.len() + 1 + b.len() / 2;
        let r = with_fault(Some(cut), false, || {
            add_machine_health_endpoint(&hp, &direct, &alive)
        });
        match &r {
            HealthUpdate::Failed(why) => assert!(
                why.starts_with("journal read failed: injected read fault (the journal ")
                    && why.ends_with(" is kept)"),
                "{why}"
            ),
            other => panic!("{other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&jp).unwrap(), journal);
        assert_eq!(endpoints_of(&hp, "fp-ra"), 0);
        assert_eq!(endpoints_of(&hp, "fp-rdirect"), 0);
        // the fault removed: the replay applies both records (and the add) once, the journal empties
        assert_eq!(
            add_machine_health_endpoint(&hp, &direct, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-ra"), 1);
        assert_eq!(endpoints_of(&hp, "fp-rb"), 1);
        assert_eq!(endpoints_of(&hp, "fp-rdirect"), 1);
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 2e, F11-1 / RC1) the journal's rewrite fails after the health file was written: a
    // failure result, the journal byte for byte as it was (never truncated after a failed
    // rewrite); a .bad that cannot be written plus the same fault: no rewrite is even attempted -
    // the whole journal stays; with the faults removed the replay applies every record once and
    // empties the journal.
    #[test]
    fn a_failed_journal_rewrite_keeps_every_byte() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("writefault");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        let bad_path = PathBuf::from(format!("{}.bad", jp.display()));
        let a = serde_json::to_string(&ok_record("fp-wa", "C:\\repo-a")).unwrap();
        let b = serde_json::to_string(&ok_record("fp-wb", "C:\\repo-b")).unwrap();
        let journal = format!("{a}\n{b}\n");
        std::fs::write(&jp, &journal).unwrap();
        let r = with_fault(None, true, || apply_machine_health_journal(&hp, &alive));
        match &r {
            HealthUpdate::Failed(why) => assert_eq!(
                why,
                &format!(
                    "journal not emptied: injected write fault (the journal {} is kept; its records are marked as applied)",
                    jp.display()
                )
            ),
            other => panic!("{other:?}"),
        }
        // (wave 2i, F29-1) every byte kept, the marks appended after them
        assert!(std::fs::read_to_string(&jp).unwrap().starts_with(&journal));
        assert_eq!(mark_counts(&jp, "fp-wa"), (1, 1));
        assert_eq!(mark_counts(&jp, "fp-wb"), (1, 1));
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-wa"), 1);
        assert_eq!(endpoints_of(&hp, "fp-wb"), 1);
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        // the archival fails (a directory in the .bad's place) and so would the rewrite
        std::fs::create_dir_all(&bad_path).unwrap();
        let c = serde_json::to_string(&ok_record("fp-wc", "C:\\repo-c")).unwrap();
        let journal2 = format!("{a}\n{c}\ntorn-line\n{b}\n");
        std::fs::write(&jp, &journal2).unwrap();
        let _ = take_machine_health_journal_notes();
        let r2 = with_fault(None, true, || apply_machine_health_journal(&hp, &alive));
        assert_eq!(r2, HealthUpdate::Written);
        assert!(std::fs::read_to_string(&jp).unwrap().starts_with(&journal2));
        assert!(take_machine_health_journal_notes()
            .join("|")
            .contains("could not be moved to"));
        assert_eq!(endpoints_of(&hp, "fp-wc"), 1);
        // the faults removed: the torn line goes to .bad, every record stays once, the journal empties
        std::fs::remove_dir_all(&bad_path).unwrap();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        for fp in ["fp-wa", "fp-wb", "fp-wc"] {
            assert_eq!(endpoints_of(&hp, fp), 1, "{fp}");
        }
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        assert!(std::fs::read_to_string(&bad_path)
            .unwrap()
            .ends_with("\ttorn-line\n"));
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (wave 2h, F22-1) Runs `f` with one of the boolean journal faults set on this thread.
    fn with_flag<T>(
        flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>,
        f: impl FnOnce() -> T,
    ) -> T {
        flag.with(|c| c.set(true));
        let r = f();
        flag.with(|c| c.set(false));
        r
    }

    /// Writes the health file with `endpoints` (what other runs' updates left there).
    fn write_endpoints(hp: &Path, endpoints: &[MachineEndpoint]) {
        let v = serde_json::json!({"health_version": 1, "endpoints": endpoints, "running": []});
        std::fs::write(hp, serde_json::to_vec(&v).unwrap()).unwrap();
    }

    /// (wave 2i, F29-1) The journal lines of record `fp` that carry an `applying` mark and an
    /// `applied` mark: `(applying, applied)`.
    fn mark_counts(jp: &Path, fp: &str) -> (usize, usize) {
        let text = std::fs::read_to_string(jp).unwrap_or_default();
        let mut out = (0, 0);
        for l in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(l) else {
                continue;
            };
            if v["endpoint"].as_str() != Some(fp) {
                continue;
            }
            if v.get("applying").is_some() {
                out.0 += 1;
            }
            if v.get("applied").is_some() {
                out.1 += 1;
            }
        }
        out
    }

    /// (wave 2i, F29-1) The plugin's `Update-MachineHealth` (v0.6.1, `codex-consult-common.ps1`),
    /// its journal and file steps ported line for line for the mixed fixtures, with a `.bad` that
    /// cannot be written (a directory in its place - the only case in which the plugin keeps any
    /// of the journal): a journal line is a record when it parses as a JSON object with a
    /// non-empty `endpoint` - every other member is ignored, the marks too; a record whose key is
    /// not in the file is added as parsed (its marks go into the file with it); then `own`; the
    /// cap keeps the last 500 (retention: every record here is recent); the file is written; then
    /// the bytes from the first unreadable line on are written back at offset 0 and the journal is
    /// cut to them (`$journalFs.Write($jBytes, $consumed, $rest)`, `SetLength($rest)`) - the
    /// applied prefix dropped, the rest verbatim; no unreadable line: emptied. It reads and keeps
    /// no other file of C3's.
    fn plugin_update(hp: &Path, own: Option<&MachineEndpoint>) {
        let jp = machine_health_journal_path(hp);
        assert!(PathBuf::from(format!("{}.bad", jp.display())).is_dir());
        let cur: Value = serde_json::from_slice(&std::fs::read(hp).unwrap()).unwrap();
        let mut eps: Vec<Value> = cur["endpoints"].as_array().cloned().unwrap_or_default();
        let mut keys: std::collections::HashSet<String> = eps
            .iter()
            .filter_map(|e| serde_json::from_value::<MachineEndpoint>(e.clone()).ok())
            .map(|e| machine_record_key(&e))
            .collect();
        let j = std::fs::read(&jp).unwrap_or_default();
        let mut first_bad: Option<usize> = None;
        let mut pos = 0usize;
        while pos < j.len() {
            let end = j[pos..]
                .iter()
                .position(|b| *b == b'\n')
                .map(|i| pos + i + 1)
                .unwrap_or(j.len());
            let line = String::from_utf8_lossy(&j[pos..end]);
            let t = line.trim();
            if !t.is_empty() {
                match serde_json::from_str::<Value>(t).ok().filter(|v| {
                    v.is_object() && v["endpoint"].as_str().is_some_and(|e| !e.is_empty())
                }) {
                    Some(v) => {
                        let r: MachineEndpoint = serde_json::from_value(v.clone()).unwrap();
                        if keys.insert(machine_record_key(&r)) {
                            eps.push(v);
                        }
                    }
                    None => {
                        first_bad.get_or_insert(pos);
                    }
                }
            }
            pos = end;
        }
        if let Some(o) = own {
            if keys.insert(machine_record_key(o)) {
                eps.push(serde_json::to_value(o).unwrap());
            }
        }
        if eps.len() > MACHINE_HEALTH_MAX_ENDPOINTS {
            let drop = eps.len() - MACHINE_HEALTH_MAX_ENDPOINTS;
            eps.drain(0..drop);
        }
        let v = serde_json::json!({"health_version": 1, "endpoints": eps, "running": []});
        std::fs::write(hp, serde_json::to_vec(&v).unwrap()).unwrap();
        std::fs::write(&jp, &j[first_bad.unwrap_or(j.len())..]).unwrap();
    }

    /// 499 newer records of other runs added to the file as it is (what other updates left there).
    fn add_newer_records(hp: &Path) {
        let mut eps = read_machine_health(hp).endpoints;
        for i in 0..499 {
            eps.push(ok_record(&format!("fp-n{i:03}"), "C:\\repo-n"));
        }
        write_endpoints(hp, &eps);
    }

    // (wave 2h, F22-1 / RC1 of handoff 22) a journal record applied, then evicted by the 500-record
    // cap, while the journal is kept whole (its .bad cannot be written): the next update must not
    // apply it again - no resurrected record, no newer record displaced - nor may the same record
    // come back directly; (wave 2i, F29-1) the journal's own marks say so, and a kept journal
    // whose records are all marked does not grow.
    #[test]
    fn an_applied_journal_record_evicted_by_the_cap_is_never_applied_again() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("evict");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        let bad_path = PathBuf::from(format!("{}.bad", jp.display()));
        std::fs::create_dir_all(&bad_path).unwrap();
        let old = ok_record("fp-old", "C:\\repo-old");
        let journal = format!("{}\ntorn-line\n", serde_json::to_string(&old).unwrap());
        std::fs::write(&jp, &journal).unwrap();
        // 1. applied once; the journal kept - its bytes a prefix, then the record's two marks
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-old"), 1);
        let marked = std::fs::read_to_string(&jp).unwrap();
        assert!(marked.starts_with(&journal), "{marked}");
        assert_eq!(mark_counts(&jp, "fp-old"), (1, 1));
        // 2. 500 newer records of other runs: 499 already in the file, the 500th through an
        //    update - the cap removes the oldest, fp-old
        add_newer_records(&hp);
        let last = ok_record("fp-n499", "C:\\repo-n");
        assert_eq!(
            add_machine_health_endpoint(&hp, &last, &alive),
            HealthUpdate::Written
        );
        assert_eq!(read_machine_health(&hp).endpoints.len(), 500);
        assert_eq!(endpoints_of(&hp, "fp-old"), 0);
        assert_eq!(endpoints_of(&hp, "fp-n000"), 1);
        // 3. the kept journal replayed: fp-old stays out, fp-n000 stays in; nothing appended
        assert_eq!(std::fs::read_to_string(&jp).unwrap(), marked);
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-old"), 0);
        assert_eq!(endpoints_of(&hp, "fp-n000"), 1);
        assert_eq!(read_machine_health(&hp).endpoints.len(), 500);
        assert_eq!(std::fs::read_to_string(&jp).unwrap(), marked);
        // 4. the same record directly (a retry after the commit): not added again either
        assert_eq!(
            add_machine_health_endpoint(&hp, &old, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-old"), 0);
        assert_eq!(endpoints_of(&hp, "fp-n000"), 1);
        // 5. the .bad writable again: the torn line moved, the journal emptied - fp-old still out
        std::fs::remove_dir_all(&bad_path).unwrap();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        assert_eq!(endpoints_of(&hp, "fp-old"), 0);
        assert_eq!(read_machine_health(&hp).endpoints.len(), 500);
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 9f, F78-2) the 500-record cap evicts non-protected rows first and cap evidence last.
    #[test]
    fn the_record_cap_evicts_cap_evidence_last() {
        let ev = |id: &str, when: &str| MachineEndpoint {
            endpoint: "fp".into(),
            class: "quota".into(),
            kind: "burst".into(),
            when: when.into(),
            consult_id: id.into(),
            ..Default::default()
        };
        // a non-success, non-evidence row (not an anchor)
        let plain = |fp: &str| MachineEndpoint {
            endpoint: fp.into(),
            class: "auth".into(),
            when: "2026-10-14T20:00:00+00:00".into(),
            ..Default::default()
        };
        let t = "2026-10-14T20:00:00+00:00";
        // enough plain rows to absorb the overflow: the evidence pair survives untouched
        let mut eps = vec![
            ev("c-1", t),
            ev("c-2", t),
            plain("a"),
            plain("b"),
            plain("c"),
        ];
        let anchors = anchor_of(&eps);
        cap_machine_endpoints(&mut eps, 2, &anchors);
        assert_eq!(eps.len(), 2);
        assert!(eps.iter().all(is_cap_evidence));
        // the overflow outlasts the plain rows: they go first, then the OLDEST evidence by `when`
        let mut eps2 = vec![
            ev("c-1", "2026-10-14T19:00:00+00:00"),
            ev("c-2", "2026-10-14T20:00:00+00:00"),
            ev("c-3", "2026-10-14T21:00:00+00:00"),
            plain("a"),
        ];
        let anchors2 = anchor_of(&eps2);
        cap_machine_endpoints(&mut eps2, 2, &anchors2);
        assert_eq!(
            eps2.iter()
                .map(|e| e.consult_id.clone())
                .collect::<Vec<_>>(),
            vec!["c-2".to_string(), "c-3".to_string()]
        );
    }

    // (wave 9h, F82-1) the cap's protected tier: the clearing anchor is kept, and an endpoint's older
    // evidence is evicted before its anchor.
    #[test]
    fn the_record_cap_keeps_the_anchor_over_older_evidence() {
        let base = Utc::now() - Duration::hours(48);
        let iso = |d: DateTime<Utc>| d.to_rfc3339();
        let ev = |fp: &str, id: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: fp.into(),
            class: "quota".into(),
            kind: "burst".into(),
            when: iso(when),
            consult_id: id.into(),
            ..Default::default()
        };
        let ok = |fp: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: fp.into(),
            class: "ok".into(),
            when: iso(when),
            ..Default::default()
        };
        // 499 recent evidence rows of other endpoints + the X anchor + an OLDER X evidence row: one
        // overflow, evicted from the protected tier oldest-first
        let mut rows: Vec<MachineEndpoint> = (0..499)
            .map(|i| {
                ev(
                    &format!("fp-o{i:03}"),
                    &format!("o-{i}"),
                    Utc::now() - Duration::minutes(5),
                )
            })
            .collect();
        rows.push(ok("X", base + Duration::hours(1)));
        rows.push(ev("X", "x-1", base));
        let anchors = anchor_of(&rows);
        cap_machine_endpoints(&mut rows, 500, &anchors);
        assert_eq!(rows.len(), 500);
        assert!(
            rows.iter()
                .any(|e| e.endpoint == "X" && is_anchor(e, &anchors)),
            "the anchor must be kept"
        );
        assert!(
            !rows.iter().any(|e| e.endpoint == "X" && is_cap_evidence(e)),
            "the older X evidence must be evicted"
        );
    }

    // (wave 9f, F78-2, RC2) through the PRODUCTION path: a cap pair seeded ONLY in the machine file
    // (two identified instant 429s, their burst `until` long expired, no quota window) survives an
    // unrelated `update_machine_health` 48 h later, so a reader in another repository (no ledger of
    // its own) still reads the hinted entry out until its declared reset.
    #[test]
    fn machine_health_retention_keeps_cap_evidence_until_the_period_ends() {
        use chrono::Datelike;
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("cap-evidence");
        let hp = dir.join("health.json");
        let base = Utc::now() - Duration::hours(48);
        let evid = |id: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: "fp-ev".into(),
            class: "quota".into(),
            kind: "burst".into(),
            until: Some((when + Duration::minutes(BURST_OUT_MINUTES)).to_rfc3339()),
            when: when.to_rfc3339(),
            message: "429 Too Many Requests".into(),
            consult_id: id.into(),
            ..Default::default()
        };
        write_endpoints(
            &hp,
            &[evid("c-1", base), evid("c-2", base + Duration::minutes(20))],
        );
        // an unrelated recent record for a different endpoint triggers the prune (at real `now`)
        assert_eq!(
            add_machine_health_endpoint(&hp, &ok_record("fp-other", "C:\\repo-x"), &alive),
            HealthUpdate::Written
        );
        // the 48 h-old evidence survives (the old 24 h bound would have dropped it)
        assert_eq!(endpoints_of(&hp, "fp-ev"), 2);
        let consults = machine_endpoint_consults(&hp, "fp-ev");
        let h = endpoint_health(&consults, "fp-ev", Utc::now());
        assert_eq!(
            h.instant_429s.len(),
            2,
            "cap evidence must survive retention"
        );
        // evaluated just after the pair, before any monthly reset: the hinted entry stays out
        let reset_day = (base + Duration::days(12)).day();
        let hinted = crate::roster::RosterEntry {
            provider: "ali".into(),
            plan_caps: vec!["monthly".into()],
            reset_hint: format!("monthly:{reset_day}T00:00+00:00"),
            ..Default::default()
        };
        let eval = base + Duration::hours(1);
        let v = crate::plan::plan_cap_verdict(
            crate::verdict::PreflightVerdict::available(),
            &hinted,
            Some(&h),
            eval,
        );
        assert_eq!(v.state, "unavailable");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 9g, F80-1, RC1) through the PRODUCTION path: a machine-only cap pair cleared by a later
    // usable reply must NOT resurrect the refusal once asymmetric retention/cap would otherwise keep
    // the pair and drop the success. The supersede drop removes the obsolete evidence durably.
    #[test]
    fn machine_health_drops_evidence_superseded_by_a_clearing_success() {
        use chrono::Datelike;
        let alive = |_: u32, _: &str| true;
        let base = Utc::now() - Duration::hours(48);
        let reset_day = (base + Duration::days(12)).day();
        let hinted = crate::roster::RosterEntry {
            provider: "ali".into(),
            plan_caps: vec!["monthly".into()],
            reset_hint: format!("monthly:{reset_day}T00:00+00:00"),
            ..Default::default()
        };
        let evid = |fp: &str, id: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: fp.into(),
            class: "quota".into(),
            kind: "burst".into(),
            until: Some((when + Duration::minutes(BURST_OUT_MINUTES)).to_rfc3339()),
            when: when.to_rfc3339(),
            message: "429 Too Many Requests".into(),
            consult_id: id.into(),
            ..Default::default()
        };
        let success = |fp: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: fp.into(),
            class: "ok".into(),
            when: when.to_rfc3339(),
            ..Default::default()
        };
        let eval = base + Duration::hours(2);
        let verdict_for = |hp: &Path| {
            let consults = machine_endpoint_consults(hp, "fp-ev");
            let h = endpoint_health(&consults, "fp-ev", Utc::now());
            (
                h.instant_429s.len(),
                crate::plan::plan_cap_verdict(
                    crate::verdict::PreflightVerdict::available(),
                    &hinted,
                    Some(&h),
                    eval,
                )
                .state,
            )
        };
        // 500 id-carrying evidence rows of OTHER endpoints at `fill_when`, to pressure the cap
        let others = |fill_when: DateTime<Utc>, pair: &[MachineEndpoint]| -> Vec<MachineEndpoint> {
            let mut rows: Vec<MachineEndpoint> = (0..500)
                .map(|i| evid(&format!("fp-o{i:03}"), &format!("o-{i}"), fill_when))
                .collect();
            rows.extend_from_slice(pair);
            rows
        };

        // (1) the pair + a later success; an unrelated update at +48 h -> zero hits, available
        let dir = journal_scratch("supersede-time");
        let hp = dir.join("health.json");
        write_endpoints(
            &hp,
            &[
                evid("fp-ev", "c-1", base),
                evid("fp-ev", "c-2", base + Duration::minutes(20)),
                success("fp-ev", base + Duration::hours(1)),
            ],
        );
        assert_eq!(
            add_machine_health_endpoint(&hp, &ok_record("fp-x", "C:\\repo-x"), &alive),
            HealthUpdate::Written
        );
        assert_eq!(verdict_for(&hp), (0, "available".to_string()));
        let _ = std::fs::remove_dir_all(&dir);

        // (2) the same pair + success under cap pressure: supersede drops the pair BEFORE the cap, so
        // even though the cap then evicts the (non-evidence) success, fp-ev reads available
        let dir = journal_scratch("supersede-cap");
        let hp = dir.join("health.json");
        write_endpoints(
            &hp,
            &others(
                Utc::now() - Duration::minutes(5),
                &[
                    evid("fp-ev", "c-1", base),
                    evid("fp-ev", "c-2", base + Duration::minutes(20)),
                    success("fp-ev", base + Duration::hours(1)),
                ],
            ),
        );
        assert_eq!(
            add_machine_health_endpoint(&hp, &ok_record("fp-x", "C:\\repo-x"), &alive),
            HealthUpdate::Written
        );
        assert!(read_machine_health(&hp).endpoints.len() <= MACHINE_HEALTH_MAX_ENDPOINTS);
        assert_eq!(verdict_for(&hp), (0, "available".to_string()));
        let _ = std::fs::remove_dir_all(&dir);

        // (3) a pair with NO clearing success survives cap pressure: with the filler evidence older
        // than the pair, tier 2 evicts the fillers first and the refusal holds until the declared reset
        let dir = journal_scratch("no-success-cap");
        let hp = dir.join("health.json");
        write_endpoints(
            &hp,
            &others(
                base - Duration::hours(1),
                &[
                    evid("fp-ev", "c-1", base),
                    evid("fp-ev", "c-2", base + Duration::minutes(20)),
                ],
            ),
        );
        assert_eq!(
            add_machine_health_endpoint(&hp, &ok_record("fp-x", "C:\\repo-x"), &alive),
            HealthUpdate::Written
        );
        assert_eq!(verdict_for(&hp), (2, "unavailable".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 9h, F82-1, RC1) through the PRODUCTION path with the real exclusive journal lock: a cap
    // pair sits in a BUSY journal (held past the update's open retries) while a clearing success is
    // added directly. The success is the endpoint's anchor - kept 35 days and evicted only after cap
    // evidence - so it survives the cap, and when the journal is later applied the pair is superseded.
    // Also: with no success anywhere, applying the journal still holds the refusal.
    #[test]
    fn machine_health_anchor_supersedes_evidence_from_a_skipped_journal() {
        use chrono::Datelike;
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let base = Utc::now() - Duration::hours(48);
        let reset_day = (base + Duration::days(12)).day();
        let hinted = crate::roster::RosterEntry {
            provider: "ali".into(),
            plan_caps: vec!["monthly".into()],
            reset_hint: format!("monthly:{reset_day}T00:00+00:00"),
            ..Default::default()
        };
        let evid = |fp: &str, id: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: fp.into(),
            class: "quota".into(),
            kind: "burst".into(),
            until: Some((when + Duration::minutes(BURST_OUT_MINUTES)).to_rfc3339()),
            when: when.to_rfc3339(),
            message: "429 Too Many Requests".into(),
            consult_id: id.into(),
            ..Default::default()
        };
        let success = |fp: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: fp.into(),
            class: "ok".into(),
            when: when.to_rfc3339(),
            ..Default::default()
        };
        let eval = base + Duration::hours(2);
        let verdict_for = |hp: &Path| {
            let consults = machine_endpoint_consults(hp, "fp-ev");
            let h = endpoint_health(&consults, "fp-ev", Utc::now());
            (
                h.instant_429s.len(),
                crate::plan::plan_cap_verdict(
                    crate::verdict::PreflightVerdict::available(),
                    &hinted,
                    Some(&h),
                    eval,
                )
                .state,
            )
        };
        let fillers = |fill_when: DateTime<Utc>| -> Vec<MachineEndpoint> {
            (0..500)
                .map(|i| evid(&format!("fp-o{i:03}"), &format!("o-{i}"), fill_when))
                .collect()
        };

        // (1) the success is added while the pair waits in a held journal
        let dir = journal_scratch("skipped-journal-success");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        write_endpoints(&hp, &fillers(Utc::now() - Duration::minutes(5)));
        add_machine_health_journal(&hp, &evid("fp-ev", "c-1", base)).unwrap();
        add_machine_health_journal(&hp, &evid("fp-ev", "c-2", base + Duration::minutes(20)))
            .unwrap();
        // hold the journal exclusively beyond the update's 20 x 50 ms open retries
        let held = open_exclusive(&jp, false, false).expect("hold the journal");
        assert_eq!(
            add_machine_health_endpoint(&hp, &success("fp-ev", base + Duration::hours(1)), &alive),
            HealthUpdate::Written
        );
        // the file is capped but the success (anchor) is NOT what the cap evicted
        let eps = read_machine_health(&hp).endpoints;
        assert!(eps.len() <= MACHINE_HEALTH_MAX_ENDPOINTS);
        assert!(
            eps.iter()
                .any(|e| e.endpoint == "fp-ev" && is_clearing_success(e)),
            "the clearing success must survive the cap"
        );
        // release the journal and apply the pair: the anchor supersedes it -> available, zero hits
        drop(held);
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(verdict_for(&hp), (0, "available".to_string()));
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);

        // (2) NO success anywhere: applying the journal pair still holds the refusal (the anchor rule
        // must not weaken it). The filler evidence is older, so the cap trims it before the pair.
        let dir = journal_scratch("skipped-journal-nosuccess");
        let hp = dir.join("health.json");
        write_endpoints(&hp, &fillers(base - Duration::hours(1)));
        add_machine_health_journal(&hp, &evid("fp-ev", "c-1", base)).unwrap();
        add_machine_health_journal(&hp, &evid("fp-ev", "c-2", base + Duration::minutes(20)))
            .unwrap();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(verdict_for(&hp), (2, "unavailable".to_string()));
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 9i, F84-1, RC1) through the PRODUCTION path with the real exclusive journal lock: redundant
    // equal-`when` successes of one endpoint must NOT each count as an anchor and crowd the protected
    // tier, evicting another endpoint's only clearing proof. Exactly one row per endpoint is the anchor
    // (newest `when`, ties broken by record key); the rest are plain and go in tier 1.
    #[test]
    fn redundant_equal_time_successes_do_not_evict_another_endpoints_anchor() {
        use chrono::Datelike;
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let base = Utc::now() - Duration::hours(48);
        let reset_day = (base + Duration::days(12)).day();
        let hinted = crate::roster::RosterEntry {
            provider: "ali".into(),
            plan_caps: vec!["monthly".into()],
            reset_hint: format!("monthly:{reset_day}T00:00+00:00"),
            ..Default::default()
        };
        let evid = |fp: &str, id: &str, when: DateTime<Utc>| MachineEndpoint {
            endpoint: fp.into(),
            class: "quota".into(),
            kind: "burst".into(),
            until: Some((when + Duration::minutes(BURST_OUT_MINUTES)).to_rfc3339()),
            when: when.to_rfc3339(),
            message: "429 Too Many Requests".into(),
            consult_id: id.into(),
            ..Default::default()
        };
        let success = |fp: &str, when: DateTime<Utc>, repo: &str| MachineEndpoint {
            endpoint: fp.into(),
            class: "ok".into(),
            when: when.to_rfc3339(),
            repo: repo.into(),
            ..Default::default()
        };
        let verdict_for = |hp: &Path| {
            let consults = machine_endpoint_consults(hp, "fp-x");
            let h = endpoint_health(&consults, "fp-x", Utc::now());
            (
                h.instant_429s.len(),
                crate::plan::plan_cap_verdict(
                    crate::verdict::PreflightVerdict::available(),
                    &hinted,
                    Some(&h),
                    base + Duration::hours(2),
                )
                .state,
            )
        };
        let x_has_success = |hp: &Path| {
            read_machine_health(hp)
                .endpoints
                .iter()
                .any(|e| e.endpoint == "fp-x" && is_clearing_success(e))
        };

        let dir = journal_scratch("tied-anchors");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        // 497 distinct-endpoint recent anchors + three equal-`when` fp-y successes (distinct keys) = 500
        let recent = Utc::now() - Duration::minutes(5);
        let tied = recent - Duration::minutes(1);
        let mut rows: Vec<MachineEndpoint> = (0..497)
            .map(|i| success(&format!("fp-o{i:03}"), recent, &format!("repo-{i:03}")))
            .collect();
        rows.push(success("fp-y", tied, "r-1"));
        rows.push(success("fp-y", tied, "r-2"));
        rows.push(success("fp-y", tied, "r-3"));
        write_endpoints(&hp, &rows);
        // fp-x's pair into the held journal
        add_machine_health_journal(&hp, &evid("fp-x", "c-1", base)).unwrap();
        add_machine_health_journal(&hp, &evid("fp-x", "c-2", base + Duration::minutes(20)))
            .unwrap();
        let held = open_exclusive(&jp, false, false).expect("hold the journal");
        // add fp-x's success (after its pair, before the fillers) while the journal is held
        assert_eq!(
            add_machine_health_endpoint(
                &hp,
                &success("fp-x", base + Duration::hours(1), "rx"),
                &alive
            ),
            HealthUpdate::Written
        );
        assert!(read_machine_health(&hp).endpoints.len() <= MACHINE_HEALTH_MAX_ENDPOINTS);
        assert!(
            x_has_success(&hp),
            "fp-x success must survive the first update"
        );
        // a newer fp-y success arrives (journal still held): the tied rows become plain
        assert_eq!(
            add_machine_health_endpoint(&hp, &success("fp-y", Utc::now(), "r-new"), &alive),
            HealthUpdate::Written
        );
        assert!(read_machine_health(&hp).endpoints.len() <= MACHINE_HEALTH_MAX_ENDPOINTS);
        assert!(
            x_has_success(&hp),
            "fp-x success must still survive the second update"
        );
        // release and apply: fp-x's anchor supersedes its journal pair -> available, zero hits
        drop(held);
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert!(read_machine_health(&hp).endpoints.len() <= MACHINE_HEALTH_MAX_ENDPOINTS);
        assert_eq!(verdict_for(&hp), (0, "available".to_string()));
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 2i, F29-1 / handoff 29) THE MIXED C3/PLUGIN SCHEDULE: C3 applies a journal record and
    // the journal is kept (its .bad cannot be written - nor can the plugin's); the plugin's
    // updates evict the record by the cap and write the journal back the plugin's way (the suffix
    // from its first unreadable line, verbatim; no file of C3's read or kept); C3's next update
    // must not apply the record again nor let it displace a newer one, and the same record
    // directly is not added either. Twice: after a finished update (`applying` and `applied`
    // copies), and after C3 died right after the health file (the crash - only the `applying`
    // copy, judged against a file the plugin has rewritten since).
    #[test]
    fn an_evicted_record_stays_out_after_the_plugins_journal_rewrite() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        for crash in [false, true] {
            let dir = journal_scratch(if crash { "mixed-crash" } else { "mixed" });
            let hp = dir.join("health.json");
            let jp = machine_health_journal_path(&hp);
            std::fs::create_dir_all(PathBuf::from(format!("{}.bad", jp.display()))).unwrap();
            let old = ok_record("fp-old", "C:\\repo-old");
            let journal = format!("{}\ntorn-line\n", serde_json::to_string(&old).unwrap());
            std::fs::write(&jp, &journal).unwrap();
            // 1. C3 applies it once; the journal kept, its bytes a prefix, the marks after them
            let r = if crash {
                with_flag(&journal_faults::CRASH_AFTER_WRITE, || {
                    apply_machine_health_journal(&hp, &alive)
                })
            } else {
                apply_machine_health_journal(&hp, &alive)
            };
            assert_eq!(r.failed(), crash, "{r:?}");
            assert_eq!(endpoints_of(&hp, "fp-old"), 1);
            assert!(std::fs::read_to_string(&jp).unwrap().starts_with(&journal));
            assert_eq!(
                mark_counts(&jp, "fp-old"),
                if crash { (1, 0) } else { (1, 1) }
            );
            // 2. the plugin's updates: 499 newer records in the file, the 500th the plugin's own
            //    record - its cap evicts fp-old; the journal written back the plugin's way: the
            //    applied original dropped, the torn line and the marks verbatim
            add_newer_records(&hp);
            plugin_update(&hp, Some(&ok_record("fp-n499", "C:\\repo-n")));
            assert_eq!(read_machine_health(&hp).endpoints.len(), 500);
            assert_eq!(endpoints_of(&hp, "fp-old"), 0);
            assert_eq!(endpoints_of(&hp, "fp-n000"), 1);
            let rewritten = std::fs::read_to_string(&jp).unwrap();
            assert!(rewritten.starts_with("torn-line\n"), "{rewritten}");
            assert_eq!(
                rewritten.lines().count(),
                if crash { 2 } else { 3 },
                "{rewritten}"
            );
            // 3. C3's next update: fp-old stays out, fp-n000 stays in
            assert_eq!(
                apply_machine_health_journal(&hp, &alive),
                HealthUpdate::Written
            );
            assert_eq!(endpoints_of(&hp, "fp-old"), 0, "crash {crash}");
            assert_eq!(endpoints_of(&hp, "fp-n000"), 1);
            assert_eq!(read_machine_health(&hp).endpoints.len(), 500);
            // the crash's `applying` copy now has its `applied` copy
            assert_eq!(mark_counts(&jp, "fp-old"), (1, 1));
            // 4. the same record directly (the run's retry): not added either
            assert_eq!(
                add_machine_health_endpoint(&hp, &old, &alive),
                HealthUpdate::Written
            );
            assert_eq!(endpoints_of(&hp, "fp-old"), 0);
            assert_eq!(endpoints_of(&hp, "fp-n000"), 1);
            let _ = take_machine_health_journal_notes();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // (wave 2h, F22-1) a crash between the apply and the clearing (the update dies right after the
    // health file is written): the next update applies nothing twice and empties the journal;
    // (wave 2i, F29-1) with a kept journal the record's `applying` copy already says it was
    // applied, so once retention or the cap removed it, the replay does not bring it back.
    #[test]
    fn a_crash_between_the_apply_and_the_clearing_applies_nothing_twice() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("crash");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        let a = ok_record("fp-ca", "C:\\repo-a");
        let b = ok_record("fp-cb", "C:\\repo-b");
        let journal = format!(
            "{}\n{}\n",
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
        std::fs::write(&jp, &journal).unwrap();
        let r = with_flag(&journal_faults::CRASH_AFTER_WRITE, || {
            apply_machine_health_journal(&hp, &alive)
        });
        assert!(matches!(r, HealthUpdate::Failed(_)), "{r:?}");
        assert_eq!(endpoints_of(&hp, "fp-ca"), 1);
        assert!(std::fs::read_to_string(&jp).unwrap().starts_with(&journal));
        assert_eq!(mark_counts(&jp, "fp-ca"), (1, 0));
        assert_eq!(mark_counts(&jp, "fp-cb"), (1, 0));
        // the next update (here the retry of fp-ca itself): nothing doubled, the journal emptied
        assert_eq!(
            add_machine_health_endpoint(&hp, &a, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-ca"), 1);
        assert_eq!(endpoints_of(&hp, "fp-cb"), 1);
        assert_eq!(read_machine_health(&hp).endpoints.len(), 2);
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        // a kept journal (a directory in the .bad's place): the crash leaves the `applying` copy ...
        let bad_path = PathBuf::from(format!("{}.bad", jp.display()));
        std::fs::create_dir_all(&bad_path).unwrap();
        let c = ok_record("fp-cc", "C:\\repo-c");
        let journal2 = format!("{}\ntorn-line\n", serde_json::to_string(&c).unwrap());
        std::fs::write(&jp, &journal2).unwrap();
        let r2 = with_flag(&journal_faults::CRASH_AFTER_WRITE, || {
            apply_machine_health_journal(&hp, &alive)
        });
        assert!(matches!(r2, HealthUpdate::Failed(_)), "{r2:?}");
        assert_eq!(endpoints_of(&hp, "fp-cc"), 1);
        assert_eq!(mark_counts(&jp, "fp-cc"), (1, 0));
        // ... once retention or the cap removed fp-cc, the replay does not bring it back (the
        // file is no longer the one that copy names) ...
        let eps: Vec<MachineEndpoint> = read_machine_health(&hp)
            .endpoints
            .into_iter()
            .filter(|e| e.endpoint != "fp-cc")
            .collect();
        write_endpoints(&hp, &eps);
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-cc"), 0);
        assert_eq!(read_machine_health(&hp).endpoints.len(), 2);
        // ... and that update adds the `applied` copy
        assert_eq!(mark_counts(&jp, "fp-cc"), (1, 1));
        assert!(std::fs::read_to_string(&jp).unwrap().starts_with(&journal2));
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 2i, F29-1) a crash after the `applying` copies and BEFORE the health file: the file
    // still has the bytes the copies name, so the next update applies the record (once) - nothing
    // is lost; and when the plugin's update comes first (it applies the plain line and keeps the
    // suffix with the copy), the copy no longer matches the file: C3 adds nothing, and after the
    // cap evicted the record the replay does not bring it back.
    #[test]
    fn a_crash_before_the_health_write_loses_nothing() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("crashbefore");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        write_endpoints(&hp, &[ok_record("fp-other", "C:\\repo-o")]);
        let before = std::fs::read(&hp).unwrap();
        let a = ok_record("fp-ba", "C:\\repo-a");
        let journal = format!("{}\n", serde_json::to_string(&a).unwrap());
        std::fs::write(&jp, &journal).unwrap();
        let r = with_flag(&journal_faults::CRASH_BEFORE_WRITE, || {
            apply_machine_health_journal(&hp, &alive)
        });
        assert!(r.failed(), "{r:?}");
        assert_eq!(std::fs::read(&hp).unwrap(), before);
        assert_eq!(mark_counts(&jp, "fp-ba"), (1, 0));
        let copy = std::fs::read_to_string(&jp).unwrap();
        assert!(
            copy.contains(&format!("\"applying\":\"{}\"", crate::sha256_hex(&before))),
            "{copy}"
        );
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-ba"), 1);
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        // the plugin's update first: a kept journal (.bad a directory, a torn line)
        std::fs::create_dir_all(PathBuf::from(format!("{}.bad", jp.display()))).unwrap();
        let b = ok_record("fp-bb", "C:\\repo-b");
        let journal2 = format!("{}\ntorn-line\n", serde_json::to_string(&b).unwrap());
        std::fs::write(&jp, &journal2).unwrap();
        let r2 = with_flag(&journal_faults::CRASH_BEFORE_WRITE, || {
            apply_machine_health_journal(&hp, &alive)
        });
        assert!(r2.failed(), "{r2:?}");
        assert_eq!(endpoints_of(&hp, "fp-bb"), 0);
        plugin_update(&hp, None);
        assert_eq!(endpoints_of(&hp, "fp-bb"), 1);
        assert_eq!(mark_counts(&jp, "fp-bb"), (1, 0));
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-bb"), 1);
        add_newer_records(&hp);
        assert_eq!(
            add_machine_health_endpoint(&hp, &ok_record("fp-n499", "C:\\repo-n"), &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-bb"), 0);
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-bb"), 0);
        assert_eq!(read_machine_health(&hp).endpoints.len(), 500);
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 2i, F29-1) the marks are judged fail-closed: `applied` with any value but false/null,
    // `applying` that is not a string or names other bytes - not applied; `applying` naming the
    // file's bytes and `applied: false` - applied as a plain line. A torn last line without a line
    // end stays one unreadable line: the marks start on a line of their own.
    #[test]
    fn the_journal_marks_are_judged_fail_closed() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("judge");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        write_endpoints(&hp, &[ok_record("fp-other", "C:\\repo-o")]);
        let fp_now = crate::sha256_hex(&std::fs::read(&hp).unwrap());
        let line = |fp: &str, mark: Option<(&str, Value)>| {
            let mut v = serde_json::to_value(ok_record(fp, "C:\\repo-j")).unwrap();
            if let Some((k, m)) = mark {
                v[k] = m;
            }
            serde_json::to_string(&v).unwrap()
        };
        let lines = [
            line("fp-yes", Some(("applied", Value::from("yes")))),
            line("fp-num", Some(("applying", Value::from(123)))),
            line(
                "fp-other-bytes",
                Some(("applying", Value::from("0".repeat(64)))),
            ),
            line(
                "fp-these-bytes",
                Some(("applying", Value::from(fp_now.clone()))),
            ),
            line("fp-false", Some(("applied", Value::Bool(false)))),
            line("fp-plain", None),
        ];
        std::fs::write(&jp, lines.join("\n") + "\n").unwrap();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        for (fp, n) in [
            ("fp-yes", 0),
            ("fp-num", 0),
            ("fp-other-bytes", 0),
            ("fp-these-bytes", 1),
            ("fp-false", 1),
            ("fp-plain", 1),
        ] {
            assert_eq!(endpoints_of(&hp, fp), n, "{fp}");
        }
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        // a torn last line (no line end) in a kept journal
        std::fs::create_dir_all(PathBuf::from(format!("{}.bad", jp.display()))).unwrap();
        let journal = format!("{}\n{{\"endpoint\":\"fp-to", line("fp-t", None));
        std::fs::write(&jp, &journal).unwrap();
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-t"), 1);
        let kept = std::fs::read_to_string(&jp).unwrap();
        assert!(kept.starts_with(&journal), "{kept}");
        let kl: Vec<&str> = kept.lines().collect();
        assert_eq!(kl.len(), 4, "{kept}");
        assert_eq!(kl[1], "{\"endpoint\":\"fp-to");
        assert_eq!(mark_counts(&jp, "fp-t"), (1, 1));
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 2i, F29-1) the marks' own failures are named: the `applying` copies not appended
    // fails the update before anything is written (half a copy is a torn line like any other);
    // a kept journal whose `applied` copies fail fails it after the file (its `applying` copies
    // still say applied, so an eviction cannot resurrect it); emptying and marking both failing.
    #[test]
    fn the_journal_mark_failures_are_named() {
        let _notes = notes_lock();
        let alive = |_: u32, _: &str| true;
        let dir = journal_scratch("markfault");
        let hp = dir.join("health.json");
        let jp = machine_health_journal_path(&hp);
        let a = ok_record("fp-ma", "C:\\repo-a");
        let journal = format!("{}\n", serde_json::to_string(&a).unwrap());
        std::fs::write(&jp, &journal).unwrap();
        let direct = ok_record("fp-mdirect", "C:\\repo-d");
        let r = with_flag(&journal_faults::APPLYING_MARK_FAILS, || {
            add_machine_health_endpoint(&hp, &direct, &alive)
        });
        assert_eq!(
            r,
            HealthUpdate::Failed(format!(
                "journal not marked: injected mark fault (the journal {} is kept; nothing applied)",
                jp.display()
            ))
        );
        assert!(!hp.exists());
        assert!(std::fs::read_to_string(&jp).unwrap().starts_with(&journal));
        // the fault removed: applied once, the half copy moved to .bad, the journal emptied
        assert_eq!(
            add_machine_health_endpoint(&hp, &direct, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-ma"), 1);
        assert_eq!(endpoints_of(&hp, "fp-mdirect"), 1);
        assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
        let bad_path = PathBuf::from(format!("{}.bad", jp.display()));
        assert_eq!(
            std::fs::read_to_string(&bad_path).unwrap().lines().count(),
            1
        );
        // a kept journal (.bad a directory now) whose `applied` copies fail
        std::fs::remove_file(&bad_path).unwrap();
        std::fs::create_dir_all(&bad_path).unwrap();
        let b = ok_record("fp-mb", "C:\\repo-b");
        let journal2 = format!("{}\ntorn-line\n", serde_json::to_string(&b).unwrap());
        std::fs::write(&jp, &journal2).unwrap();
        let r2 = with_flag(&journal_faults::APPLIED_MARK_FAILS, || {
            apply_machine_health_journal(&hp, &alive)
        });
        assert_eq!(
            r2,
            HealthUpdate::Failed(format!(
                "journal not marked as applied: injected mark fault (the journal {} is kept; its records keep their applying marks)",
                jp.display()
            ))
        );
        assert_eq!(endpoints_of(&hp, "fp-mb"), 1);
        assert_eq!(mark_counts(&jp, "fp-mb"), (1, 0));
        let eps: Vec<MachineEndpoint> = read_machine_health(&hp)
            .endpoints
            .into_iter()
            .filter(|e| e.endpoint != "fp-mb")
            .collect();
        write_endpoints(&hp, &eps);
        assert_eq!(
            apply_machine_health_journal(&hp, &alive),
            HealthUpdate::Written
        );
        assert_eq!(endpoints_of(&hp, "fp-mb"), 0);
        assert_eq!(mark_counts(&jp, "fp-mb"), (1, 1));
        // emptying fails and so does marking
        std::fs::remove_dir_all(&bad_path).unwrap();
        let c = ok_record("fp-mc", "C:\\repo-c");
        let journal3 = format!("{}\n", serde_json::to_string(&c).unwrap());
        std::fs::write(&jp, &journal3).unwrap();
        let r3 = with_fault(None, true, || {
            with_flag(&journal_faults::APPLIED_MARK_FAILS, || {
                apply_machine_health_journal(&hp, &alive)
            })
        });
        assert_eq!(
            r3,
            HealthUpdate::Failed(format!(
                "journal not emptied: injected write fault (the journal {} is kept; its records not marked as applied either: injected mark fault - their applying marks stand)",
                jp.display()
            ))
        );
        assert_eq!(endpoints_of(&hp, "fp-mc"), 1);
        assert_eq!(mark_counts(&jp, "fp-mc"), (1, 0));
        let _ = take_machine_health_journal_notes();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (wave 28b, D13) the record key: the same instant in another offset is the same record; a
    // quota mark makes another record.
    #[test]
    fn the_record_key_is_the_instant_and_the_mark() {
        let mut a = ok_record("fp", "r");
        a.when = "2026-10-09T10:00:00+00:00".into();
        let mut b = a.clone();
        b.when = "2026-10-09T12:00:00+02:00".into();
        assert_eq!(machine_record_key(&a), machine_record_key(&b));
        let mut m = a.clone();
        m.quota_mark = Some(serde_json::json!({"until": "2026-10-09T11:00:00+00:00"}));
        assert_ne!(machine_record_key(&a), machine_record_key(&m));
    }
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    // (wave 26b, D13) a machine-health file the plugin wrote (`(ConvertTo-Json -Depth 6) + "`n"`
    // via Write-TextAtomic under Windows PowerShell 5.1: CRLF between lines, trailing LF) must
    // round-trip byte for byte through c3's read + re-serialize, so both tools rewriting the same
    // file never flip its bytes.
    #[test]
    fn plugin_written_file_round_trips_byte_for_byte() {
        let fixture: &[u8] = include_bytes!("../tests/fixtures/machine-health.json");
        let path = temp_path("roundtrip");
        std::fs::write(&path, fixture).unwrap();
        let mh = read_machine_health(&path);
        assert_eq!(mh.endpoints.len(), 2);
        assert!(mh.running.is_empty());
        let out = serde_json::json!({
            "health_version": 1,
            "endpoints": mh.endpoints,
            "running": mh.running,
        });
        let bytes = crate::ps_json::to_ps_json_crlf_bytes(&out).unwrap();
        assert_eq!(
            bytes, fixture,
            "c3's PS-5.1 re-serialize must equal the plugin's bytes"
        );
        let _ = std::fs::remove_file(&path);
    }

    fn temp_path(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "c3-health-test-{}-{nanos:x}-{n:x}-{name}.json",
            std::process::id()
        ))
    }

    fn alive_true(_pid: u32, _start: &str) -> bool {
        true
    }
    fn alive_false(_pid: u32, _start: &str) -> bool {
        false
    }

    /// The three tests below change one process-wide variable; they take turns.
    static HEALTH_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn health_env() -> std::sync::MutexGuard<'static, ()> {
        HEALTH_ENV.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn machine_health_path_env_none_disables() {
        let _env = health_env();
        std::env::set_var("CODEX_CONSULT_HEALTH", "none");
        assert_eq!(machine_health_path("C:/codex-home"), None);
        std::env::set_var("CODEX_CONSULT_HEALTH", "  NoNe  ");
        assert_eq!(machine_health_path("C:/codex-home"), None);
        std::env::remove_var("CODEX_CONSULT_HEALTH");
    }

    #[test]
    fn machine_health_path_env_overrides() {
        let _env = health_env();
        std::env::set_var("CODEX_CONSULT_HEALTH", "C:/somewhere/health.json");
        assert_eq!(
            machine_health_path("C:/codex-home"),
            Some(PathBuf::from("C:/somewhere/health.json"))
        );
        std::env::remove_var("CODEX_CONSULT_HEALTH");
    }

    #[test]
    fn machine_health_path_default_from_codex_home() {
        let _env = health_env();
        std::env::remove_var("CODEX_CONSULT_HEALTH");
        assert_eq!(
            machine_health_path("C:/codex-home"),
            Some(PathBuf::from("C:/codex-home").join("codex-consult-health.json"))
        );
        assert_eq!(machine_health_path(""), None);
    }

    #[test]
    fn add_record_quota_failure_no_retry_after_uses_out_window() {
        let path = temp_path("quota");
        let failure = MachineFailure {
            class: "quota".into(),
            kind: String::new(),
            when: format_offset_iso(now_offset()),
            retry_after: None,
            message: "usage limit reached".into(),
        };
        let ok = add_machine_health_record(
            &path,
            "fp1",
            "failed: usage limit",
            Some(&failure),
            "repo-a",
            &alive_true,
        );
        assert_eq!(ok, HealthUpdate::Written);
        let health = read_machine_health(&path);
        assert_eq!(health.endpoints.len(), 1);
        let rec = &health.endpoints[0];
        assert_eq!(rec.class, "quota");
        assert!(rec.retry_after.is_none());
        assert!(!rec.message.is_empty());
        let when = DateTime::parse_from_rfc3339(&rec.when).unwrap();
        let until = DateTime::parse_from_rfc3339(rec.until.as_deref().unwrap()).unwrap();
        assert_eq!((until - when).num_minutes(), QUOTA_OUT_MINUTES);
        let _ = std::fs::remove_file(&path);
    }

    // (wave 27c, D8) the bounded in-lock budget is one attempt of at most one second; the full
    // budget is three attempts. Both write when the lock is uncontended, and a real failure names
    // its cause (D7) rather than reporting a silent skip.
    #[test]
    fn bounded_and_full_budgets_and_named_failure() {
        assert_eq!(LockBudget::bounded().attempts, 1);
        assert!(LockBudget::bounded().attempt_secs <= 1.0);
        assert_eq!(LockBudget::full().attempts, MACHINE_LOCK_ATTEMPTS);

        let path = temp_path("bounded");
        let ok = add_machine_health_record_bounded(
            &path,
            "fp-bounded",
            "usable reply",
            None,
            "repo-a",
            &alive_true,
        );
        assert_eq!(ok, HealthUpdate::Written);
        assert!(!ok.failed());
        assert!(ok.cause().is_none());
        // A named failure carries a cause for the warning.
        let failed = HealthUpdate::LockTimeout;
        assert!(failed.failed());
        assert_eq!(failed.cause().as_deref(), Some("lock timeout"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn add_record_usable_outcome_is_ok_class() {
        let path = temp_path("ok");
        let ok =
            add_machine_health_record(&path, "fp2", "usable reply", None, "repo-a", &alive_true);
        assert_eq!(ok, HealthUpdate::Written);
        let health = read_machine_health(&path);
        assert_eq!(health.endpoints.len(), 1);
        assert_eq!(health.endpoints[0].class, "ok");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn merge_newer_ok_clears_older_quota() {
        let older = now_offset() - Duration::minutes(30);
        let newer = now_offset();
        let ledger_consult = serde_json::json!({
            "when": format_offset_iso(older),
            "finished_at": format_offset_iso(older),
            "n": 1,
            "reviewer": { "provider_fingerprint": "fp3" },
            "bridge_outcome": "failed: usage limit",
            "provider_failure": {
                "class": "quota",
                "kind": "",
                "message": "usage limit reached",
                "when": format_offset_iso(older),
                "retry_after": null,
            },
        });
        let path = temp_path("merge-ok");
        add_machine_health_record(&path, "fp3", "usable reply", None, "repo-a", &alive_true);
        // stamp the ok record's `when` to be newer than the ledger consult
        {
            let mut h = read_machine_health(&path);
            h.endpoints[0].when = format_offset_iso(newer);
            let out = serde_json::json!({
                "health_version": 1,
                "endpoints": h.endpoints,
                "running": h.running,
            });
            std::fs::write(&path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
        }
        let machine_consults = machine_endpoint_consults(&path, "fp3");
        let mut consults = vec![ledger_consult];
        consults.extend(machine_consults);
        let health = endpoint_health(&consults, "fp3", Utc::now());
        assert!(health.quota.is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn merge_newer_quota_keeps_quota() {
        let older = now_offset() - Duration::minutes(30);
        let newer = now_offset();
        let ledger_consult = serde_json::json!({
            "when": format_offset_iso(older),
            "finished_at": format_offset_iso(older),
            "n": 1,
            "reviewer": { "provider_fingerprint": "fp4" },
            "bridge_outcome": "usable reply",
        });
        let path = temp_path("merge-quota");
        let failure = MachineFailure {
            class: "quota".into(),
            kind: String::new(),
            when: format_offset_iso(newer),
            retry_after: None,
            message: "usage limit reached".into(),
        };
        add_machine_health_record(
            &path,
            "fp4",
            "failed: usage limit",
            Some(&failure),
            "repo-a",
            &alive_true,
        );
        let machine_consults = machine_endpoint_consults(&path, "fp4");
        let mut consults = vec![ledger_consult];
        consults.extend(machine_consults);
        let health = endpoint_health(&consults, "fp4", Utc::now());
        assert!(health.quota.is_some());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn prune_drops_old_expired_keeps_old_still_out_drops_dead_running() {
        let path = temp_path("prune");
        let old_when = now_offset() - Duration::hours(48);
        let past_until = now_offset() - Duration::hours(1);
        let future_until = now_offset() + Duration::hours(1);
        let expired = MachineEndpoint {
            endpoint: "fp-expired".into(),
            model: String::new(),
            class: "quota".into(),
            kind: String::new(),
            until: Some(format_offset_iso(past_until)),
            retry_after: None,
            repo: "repo-a".into(),
            when: format_offset_iso(old_when),
            message: String::new(),
            quota_mark: None,
            quota: None,
            consult_id: String::new(),
        };
        let still_out = MachineEndpoint {
            endpoint: "fp-still-out".into(),
            model: String::new(),
            class: "auth".into(),
            kind: String::new(),
            until: Some(format_offset_iso(future_until)),
            retry_after: None,
            repo: "repo-a".into(),
            when: format_offset_iso(old_when),
            message: String::new(),
            quota_mark: None,
            quota: None,
            consult_id: String::new(),
        };
        let running_row = MachineRunning {
            endpoint: "fp-run".into(),
            label: "label".into(),
            pid: 4242,
            start_time: format_offset_iso(now_offset()),
            repo: "repo-a".into(),
            task: "task".into(),
            nn: "01".into(),
            panel: String::new(),
            since: format_offset_iso(now_offset()),
            plan: String::new(),
        };
        // seed the file directly, then run one update via unregister with a no-op pid to
        // trigger the prune pass.
        let seed = serde_json::json!({
            "health_version": 1,
            "endpoints": [expired, still_out],
            "running": [running_row],
        });
        std::fs::write(&path, serde_json::to_string_pretty(&seed).unwrap()).unwrap();
        let ok = unregister_machine_running(&path, 0, &alive_false);
        assert!(ok);
        let health = read_machine_health(&path);
        let endpoints: Vec<&str> = health
            .endpoints
            .iter()
            .map(|e| e.endpoint.as_str())
            .collect();
        assert!(!endpoints.contains(&"fp-expired"));
        assert!(endpoints.contains(&"fp-still-out"));
        assert!(health.running.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    fn run_row(endpoint: &str, label: &str, pid: u32, panel: &str, plan: &str) -> MachineRunning {
        MachineRunning {
            endpoint: endpoint.into(),
            label: label.into(),
            pid,
            start_time: "2026-10-08T10:00:00.0000000Z".into(),
            repo: "C:\\repo-e".into(),
            task: "t".into(),
            nn: "01".into(),
            panel: panel.into(),
            since: "2026-10-08T12:00:00+02:00".into(),
            plan: plan.into(),
        }
    }

    // (wave 29b, E16) the running row carries the entry's plan - written only when there is one,
    // as the plugin's Register-MachineRunning adds it - and the plan's rows count for a panel of
    // another route, engine or repository.
    #[test]
    fn running_rows_carry_the_plan_and_count_by_plan() {
        let with = serde_json::to_value(run_row("fp-a", "ZAI", 11, "", "zai")).unwrap();
        assert_eq!(with["plan"], "zai");
        let keys: Vec<&str> = with
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(
            keys,
            vec![
                "endpoint",
                "label",
                "pid",
                "start_time",
                "repo",
                "task",
                "nn",
                "panel",
                "since",
                "plan"
            ]
        );
        let without = serde_json::to_value(run_row("fp-a", "ZAI", 11, "", "")).unwrap();
        assert!(without.get("plan").is_none(), "no plan key without a plan");
        let _env = health_env();
        let path = temp_path("plan-count");
        let seed = serde_json::json!({
            "health_version": 1,
            "endpoints": [],
            "running": [
                run_row("fp-a", "ZAI", 11, "", "zai"),
                run_row("fp-b", "ZAI-b", 12, "p1", "zai"),
                run_row("fp-c", "mimo", 13, "", "mimo"),
                run_row("fp-d", "openai", 14, "", ""),
            ],
        });
        std::fs::write(&path, serde_json::to_string_pretty(&seed).unwrap()).unwrap();
        // a ZAI-b group (endpoint fp-b, plan zai) of panel p2: its endpoint row and the plan's
        let c = machine_running_count(&path, &["fp-b".into()], "p2", &["zai".into()], &alive_true);
        let pids: Vec<u32> = c.rows.iter().map(|r| r.pid).collect();
        assert_eq!(pids, vec![11, 12]);
        let by_plan: Vec<u32> = c.by_plan.iter().map(|r| r.pid).collect();
        assert_eq!(
            by_plan,
            vec![11],
            "fp-b's own row counts through its endpoint"
        );
        // the panel's own rows never count; dead rows never count
        let c = machine_running_count(&path, &["fp-b".into()], "p1", &["zai".into()], &alive_true);
        assert_eq!(c.rows.iter().map(|r| r.pid).collect::<Vec<_>>(), vec![11]);
        let c = machine_running_count(&path, &["fp-b".into()], "p2", &["zai".into()], &alive_false);
        assert!(c.rows.is_empty());
        // without plans: the endpoint alone (the wave 26b rule)
        let c = machine_running_count(&path, &["fp-a".into()], "", &[], &alive_true);
        assert_eq!(c.rows.iter().map(|r| r.pid).collect::<Vec<_>>(), vec![11]);
        assert!(c.by_plan.is_empty());
        // a group with only a plan (its identities unresolved)
        let c = machine_running_count(&path, &[], "", &["mimo".into()], &alive_true);
        assert_eq!(
            c.by_plan.iter().map(|r| r.pid).collect::<Vec<_>>(),
            vec![13]
        );
        // a register keeps the plan of another run's row when it rewrites the file
        assert!(register_machine_running(
            &path,
            run_row("fp-e", "x", 15, "", ""),
            &alive_true
        ));
        let mh = read_machine_health(&path);
        assert_eq!(mh.running.len(), 5);
        assert_eq!(mh.running[0].plan, "zai");
        assert!(mh.running[4].plan.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    // (wave 29b, E15 - C3 wave 4) the claude engine's quota mark on a usable reply's ok record:
    // `{class quota, kind, until (the reset), retry_after, message, when}`; without a reset 60 minutes
    // after it; a failure is recorded as before (the mark is for usable replies only).
    #[test]
    fn a_usable_reply_carries_its_quota_mark() {
        let mark = MachineFailure {
            class: "quota".into(),
            kind: String::new(),
            when: "2026-10-09T10:00:00+00:00".into(),
            retry_after: Some("2026-10-09T13:00:00+00:00".into()),
            message: "usage limit reached (claude rate_limit_event rejected, five_hour); resets at 2026-10-09T13:00:00Z".into(),
        };
        let r = new_machine_health_record_marked("fp", "usable reply", None, "C:/r", Some(&mark))
            .unwrap();
        assert_eq!(r.class, "ok");
        let qm = r.quota_mark.unwrap();
        assert_eq!(qm["class"], "quota");
        assert_eq!(qm["until"], "2026-10-09T13:00:00+00:00");
        assert_eq!(qm["retry_after"], "2026-10-09T13:00:00+00:00");
        let no_reset = MachineFailure {
            retry_after: None,
            ..mark.clone()
        };
        let r2 =
            new_machine_health_record_marked("fp", "usable reply", None, "C:/r", Some(&no_reset))
                .unwrap();
        assert_eq!(r2.quota_mark.unwrap()["until"], "2026-10-09T11:00:00+00:00");
        assert!(
            new_machine_health_record("fp", "usable reply", None, "C:/r")
                .unwrap()
                .quota_mark
                .is_none()
        );
    }

    // (wave 29b, E15) an ok record's quota_mark (written by the plugin's claude engine) survives
    // C3's rewrite of the file, keeps the record while it blocks, and is read as a quota failure.
    #[test]
    fn a_quota_mark_survives_a_rewrite_and_is_read() {
        let _env = health_env();
        let path = temp_path("quota-mark");
        let now = Utc::now();
        let old_when =
            (now - Duration::hours(30)).with_timezone(&FixedOffset::east_opt(7200).unwrap());
        let mark_until =
            (now + Duration::hours(2)).with_timezone(&FixedOffset::east_opt(7200).unwrap());
        let seed = serde_json::json!({
            "health_version": 1,
            "endpoints": [{
                "endpoint": "fp-claude", "class": "ok", "kind": "", "until": null,
                "retry_after": null, "repo": "C:\\other", "when": format_offset_iso(old_when),
                "message": "",
                "quota_mark": {
                    "class": "quota", "kind": "", "until": format_offset_iso(mark_until),
                    "retry_after": format_offset_iso(mark_until), "message": "rejected",
                    "when": format_offset_iso(old_when)
                }
            }],
            "running": [],
        });
        std::fs::write(&path, serde_json::to_string_pretty(&seed).unwrap()).unwrap();
        // an update (any) rewrites the file: the 30-hour-old ok record stays (its mark blocks)
        assert!(unregister_machine_running(&path, 0, &alive_true));
        let mh = read_machine_health(&path);
        assert_eq!(mh.endpoints.len(), 1);
        let mk = mh.endpoints[0]
            .quota_mark
            .as_ref()
            .expect("the mark is kept");
        assert_eq!(mk["until"], format_offset_iso(mark_until));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"quota_mark\""));
        // read: the route is out until the mark's reset
        let consults = machine_endpoint_consults(&path, "fp-claude");
        let h = endpoint_health(&consults, "fp-claude", now);
        let q = h.quota.expect("the mark reads as a quota failure");
        assert_eq!(
            q.retry_after.map(format_offset_iso),
            Some(format_offset_iso(mark_until))
        );
        assert!(h.quota_known);
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod retry_after_tests {
    use super::*;

    /// Berlin by its IANA id (the plugin's harness: `W. Europe Standard Time` / `Europe/Berlin`).
    fn berlin() -> chrono_tz::Tz {
        "Europe/Berlin".parse().expect("the Europe/Berlin zone")
    }

    fn dto(s: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(s).unwrap()
    }

    /// EVERY sample of the plugin's `harness-roster.ps1` UNIT `Get-RetryAfter` check (v0.6.1, 69
    /// samples): (name, message, reference, expected ISO or "" for none, read time). A write-time
    /// sample reads in Berlin, a read-time one (`-ReferenceOffset`) in the reference's offset.
    const SAMPLES: &[(&str, &str, &str, &str, bool)] = &[
        ("Codex wording, curly apostrophe", "You\u{2019}ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/codex/settings/usage to purchase more credits or try again at Sep 28th, 2026 8:35 PM.", "2026-09-24T12:54:23.000+02:00", "2026-09-28T20:35:00+02:00", false),
        ("read time (-ReferenceOffset): Codex wording read in the reference offset (-05:00)", "You\u{2019}ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/codex/settings/usage to purchase more credits or try again at Sep 28th, 2026 8:35 PM.", "2026-09-24T12:54:23.000-05:00", "2026-09-28T20:35:00-05:00", true),
        ("DST: Berlin failure 2026-10-25T01:00+02:00, reset \"Oct 26th, 2026 8:35 PM\" -> +01:00 (19:35Z)", "You\u{2019}ve hit your usage limit ... try again at Oct 26th, 2026 8:35 PM.", "2026-10-25T01:00:00.000+02:00", "2026-10-26T20:35:00+01:00", false),
        ("DST, read time (-ReferenceOffset): the reference offset +02:00 (the documented fallback)", "try again at Oct 26th, 2026 8:35 PM.", "2026-10-25T01:00:00.000+02:00", "2026-10-26T20:35:00+02:00", true),
        ("DST gap: 2026-03-29 02:30 does not exist in Berlin -> the offset after (+02:00)", "try again at Mar 29th, 2026 2:30 AM", "2026-03-28T12:00:00.000+01:00", "2026-03-29T02:30:00+02:00", false),
        ("DST overlap: 2026-10-25 02:30 is ambiguous in Berlin -> the offset before (+02:00)", "try again at Oct 25th, 2026 2:30 AM", "2026-10-24T12:00:00.000+02:00", "2026-10-25T02:30:00+02:00", false),
        ("a duration across the DST change is shown in the zone offset then (same instant)", "try again in 2 days", "2026-10-24T12:00:00.000+02:00", "2026-10-26T11:00:00+01:00", false),
        ("straight apostrophe, full month, no ordinal", "You've hit your usage limit ... try again at September 28, 2026 8:35 PM", "2026-09-24T12:54:23.000+02:00", "2026-09-28T20:35:00+02:00", false),
        ("resets at, 12 AM = midnight", "Limit reached; resets at Oct 1st, 2026 12:05 AM.", "2026-09-24T12:54:23.000+02:00", "2026-10-01T00:05:00+02:00", false),
        ("until + 24-hour clock", "blocked until Sep 30, 2026 17:45", "2026-09-24T12:54:23.000+02:00", "2026-09-30T17:45:00+02:00", false),
        ("missing year -> the reference year", "try again at Sep 28th 8:35 PM.", "2026-09-24T12:54:23.000+02:00", "2026-09-28T20:35:00+02:00", false),
        ("missing year, date already past -> next year", "try again at Jan 3rd, 9:00 AM", "2026-12-30T10:00:00.000+01:00", "2027-01-03T09:00:00+01:00", false),
        ("ISO after \"until\" keeps its own offset", "rate limited until 2026-09-25T08:00:00Z", "2026-09-24T12:54:23.000+02:00", "2026-09-25T10:00:00+02:00", false),
        ("ISO without offset -> a wall-clock time of the zone", "Retry at 2026-09-25 08:00:00 please", "2026-09-24T12:54:23.000+02:00", "2026-09-25T08:00:00+02:00", false),
        ("Retry after 30 seconds", "Rate limit exceeded. Retry after 30 seconds.", "2026-09-24T12:54:23.000+02:00", "2026-09-24T12:54:53+02:00", false),
        ("Retry-After: 120 (no unit = seconds)", "429 Too Many Requests; Retry-After: 120", "2026-09-24T12:54:23.000+02:00", "2026-09-24T12:56:23+02:00", false),
        ("try again in 5 minutes", "Please try again in 5 minutes.", "2026-09-24T12:54:23.000+02:00", "2026-09-24T12:59:23+02:00", false),
        ("resets in 1 hour 30 minutes", "quota resets in 1 hour 30 minutes", "2026-09-24T12:54:23.000+02:00", "2026-09-24T14:24:23+02:00", false),
        ("nothing -> null", "the model produced nothing", "2026-09-24T12:54:23.000+02:00", "", false),
        ("mixed days + hours + minutes are summed", "You've hit your usage limit. Upgrade to Pro or try again in 3 days 1 hour 7 minutes.", "2026-09-24T12:54:23.000+02:00", "2026-09-27T14:01:23+02:00", false),
        ("resets in 2 days", "Your quota resets in 2 days.", "2026-09-24T12:54:23.000+02:00", "2026-09-26T12:54:23+02:00", false),
        ("retry after 1 week", "Plan exhausted - retry after 1 week", "2026-09-24T12:54:23.000+02:00", "2026-10-01T12:54:23+02:00", false),
        ("try again in 2 weeks, 1 day", "try again in 2 weeks, 1 day", "2026-09-24T12:54:23.000+02:00", "2026-10-09T12:54:23+02:00", false),
        ("no reset time named -> null", "You've hit your usage limit. Upgrade to Pro or try again later.", "2026-09-24T12:54:23.000+02:00", "", false),
        ("time only, still ahead today -> today", "You\u{2019}ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/codex/settings/usage to purchase more credits or try again at 9:43 PM.", "2026-10-07T21:00:00.000+02:00", "2026-10-07T21:43:00+02:00", false),
        ("time only, already past -> tomorrow (the day rollover)", "You\u{2019}ve hit your usage limit. ... or try again at 9:43 PM.", "2026-10-07T22:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F06-3 time only, 24-hour clock, parsed 0.5 s after the minute -> today (passed)", "try again at 21:43", "2026-10-07T21:43:00.500+02:00", "2026-10-07T21:43:00+02:00", false),
        ("F06-3 time only, 24-hour clock, 30 s past -> today (passed)", "try again at 21:43", "2026-10-07T21:43:30.000+02:00", "2026-10-07T21:43:00+02:00", false),
        ("F06-3 time only, 9:43 PM, 4 min past -> today (passed)", "try again at 9:43 PM.", "2026-10-07T21:47:00.000+02:00", "2026-10-07T21:43:00+02:00", false),
        ("F06-3 time only, 6 min past -> tomorrow", "try again at 21:43", "2026-10-07T21:49:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F06-3 time only, 23:59 parsed at 00:02 -> yesterday's (passed 3 min ago), not tonight's", "try again at 23:59", "2026-10-08T00:02:00.000+02:00", "2026-10-07T23:59:00+02:00", false),
        ("F06-4 Berlin fall-back 2026-10-25, reference the SECOND 02:15 (+01:00), \"2:30 AM\" -> the second 02:30 that day (+01:00), 15 min away", "try again at 2:30 AM", "2026-10-25T02:15:00.000+01:00", "2026-10-25T02:30:00+01:00", false),
        ("F06-4 Berlin fall-back, reference the FIRST 02:15 (+02:00), \"2:30 AM\" -> the first 02:30 (+02:00)", "try again at 2:30 AM", "2026-10-25T02:15:00.000+02:00", "2026-10-25T02:30:00+02:00", false),
        ("F06-4 Berlin spring-forward 2026-03-29, reference 01:50 (+01:00), \"2:30 AM\" (inside the gap) -> 03:00 (+02:00)", "try again at 2:30 AM", "2026-03-29T01:50:00.000+01:00", "2026-03-29T03:00:00+02:00", false),
        ("F06-5 \"resets at 21:43 UTC\" -> 21:43Z (23:43+02:00), not 21:43 local", "Limit reached; resets at 21:43 UTC.", "2026-10-08T21:00:00.000+02:00", "2026-10-08T23:43:00+02:00", false),
        ("F06-5 \"9:43 PM GMT.\" -> 21:43Z", "try again at 9:43 PM GMT.", "2026-10-08T21:00:00.000+02:00", "2026-10-08T23:43:00+02:00", false),
        ("F06-5 \"21:43Z\" -> 21:43Z", "try again at 21:43Z", "2026-10-08T21:00:00.000+02:00", "2026-10-08T23:43:00+02:00", false),
        ("F06-5 \"23:30 UTC\" parsed at 01:00+02:00 (23:00Z) -> the UTC day's 23:30Z, 30 min away", "resets at 23:30 UTC", "2026-10-08T01:00:00.000+02:00", "2026-10-08T01:30:00+02:00", false),
        ("F06-5 \"21:43 +02:00\" -> that offset", "try again at 21:43 +02:00", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F06-5 \"21:43 -0500\" -> 02:43Z next day (04:43+02:00)", "until 21:43 -0500", "2026-10-08T21:00:00.000+02:00", "2026-10-09T04:43:00+02:00", false),
        ("F06-5 \"23:43 +2\" -> that offset", "available at 23:43 +2", "2026-10-08T21:00:00.000+02:00", "2026-10-08T23:43:00+02:00", false),
        ("F06-5 \"9:43 PM PST\" -> null (another zone word: not parsed)", "try again at 9:43 PM PST", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F06-5 \"21:43 CET.\" -> null", "until 21:43 CET.", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F06-5 \"9:43 PM PDT\" -> null", "try again at 9:43 PM PDT", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F06-5 \"21:43 (BST)\" -> null", "resets at 21:43 (BST)", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F06-5 a trailing comma, \"and\", a period and the end stay fine (local)", "try again at 21:43, or upgrade", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F06-5 \"... 21:43 and ...\" -> local", "try again at 21:43 and retry", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F06-5 \"9:43 PM. API keys ...\" - the period ends the sentence -> local", "try again at 9:43 PM. API keys are not affected.", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F08-2 \"21:43 UTC+05:3\" (an incomplete minute) -> null, not UTC+05", "resets at 21:43 UTC+05:3", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 +02:000\" (excess digits) -> null, not +02", "resets at 21:43 +02:000", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 UTC+oops\" (letters after the sign) -> null, not UTC", "resets at 21:43 UTC+oops", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 UTC+\" (a dangling sign) -> null", "try again at 21:43 UTC+", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 +15:00\" (beyond 14 hours) -> null", "until 21:43 +15:00", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 +02:60\" (minutes of 60) -> null", "until 21:43 +02:60", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 +020\" (three digits) -> null", "until 21:43 +020", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 Z+02\" (Z takes no offset) -> null", "try again at 21:43 Z+02", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 + 2\" (a spaced sign before a number) -> null", "try again at 21:43 + 2", "2026-10-08T21:00:00.000+02:00", "", false),
        ("F08-2 \"21:43 UTC+05:30.\" (a complete offset, the sentence's period) -> 16:13Z next day", "try again at 21:43 UTC+05:30.", "2026-10-08T21:00:00.000+02:00", "2026-10-09T18:13:00+02:00", false),
        ("F08-2 \"21:43 +0200\" -> that offset", "until 21:43 +0200", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F08-2 \"21:43 +02\" -> that offset", "until 21:43 +02", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F08-2 \"21:43 -05:30\" -> 03:13Z next day (05:13+02:00)", "until 21:43 -05:30", "2026-10-08T21:00:00.000+02:00", "2026-10-09T05:13:00+02:00", false),
        ("F08-2 \"21:43 UTC +02:00\" (the offset after a space) -> that offset", "resets at 21:43 UTC +02:00", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F08-2 \"21:43 (GMT+2)\" -> that offset", "resets at 21:43 (GMT+2)", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("F08-2 \"21:43 UTC!\" -> 21:43Z", "resets at 21:43 UTC!", "2026-10-08T21:00:00.000+02:00", "2026-10-08T23:43:00+02:00", false),
        ("F08-2 \"21:43 - or upgrade\" (a dash, no qualifier) -> local", "try again at 21:43 - or upgrade", "2026-10-08T21:00:00.000+02:00", "2026-10-08T21:43:00+02:00", false),
        ("time only, 12:05 AM after 23:00 -> tomorrow 00:05", "Limit reached; resets at 12:05 AM.", "2026-10-07T23:00:00.000+02:00", "2026-10-08T00:05:00+02:00", false),
        ("time only, tomorrow across the DST change -> the offset then (+01:00)", "try again at 3:30 AM", "2026-10-24T23:00:00.000+02:00", "2026-10-25T03:30:00+01:00", false),
        ("time only, read time (-ReferenceOffset): the reference's day and offset, rolled over", "try again at 9:43 PM.", "2026-10-07T22:00:00.000-05:00", "2026-10-08T21:43:00-05:00", true),
        ("time only, not a clock time (13:43 PM) -> null", "try again at 13:43 PM", "2026-09-24T12:54:23.000+02:00", "", false),
    ];

    #[test]
    fn get_retry_after_plugin_unit_samples() {
        assert_eq!(SAMPLES.len(), 69);
        let zone = berlin();
        let mut bad: Vec<String> = Vec::new();
        for (name, msg, reference, want, ref_offset) in SAMPLES {
            let r = dto(reference);
            let got = if *ref_offset {
                retry_after_ref(msg, r)
            } else {
                retry_after_in(msg, r, &zone)
            };
            let got = got.map(format_offset_iso).unwrap_or_default();
            if got != *want {
                bad.push(format!("{name}: got '{got}', want '{want}'"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    // z.ai prints its own zone's wall clock and no offset: the same instant whatever the reader's zone
    // (the ledger: hit 2026-12-01 09:42 in Berlin, "will reset at 16:37:11" = 09:37:11 there)
    #[test]
    fn a_zai_reset_is_read_in_the_vendors_zone() {
        let zone = berlin();
        let r = dto("2026-12-01T09:42:00+01:00");
        let want = "2026-12-01T09:37:11+01:00";
        for msg in [
            "usage limit: API Error: Request rejected (429) \u{b7} [1308][Usage limit reached for 5 hour. Your limit will reset at 2026-12-01 16:37:11][20261201]",
            "Usage limit reached for 5 hour. Your limit will reset at 2026-12-01 16:37:11",
            "[1310][Weekly/Monthly Limit Exhausted. Your limit will reset at 2026-12-01T16:37:11][x]",
        ] {
            let at = retry_after_in(msg, r, &zone).map(format_offset_iso);
            assert_eq!(at.as_deref(), Some(want), "{msg}");
            let at = retry_after_ref(msg, r).map(format_offset_iso);
            assert_eq!(at.as_deref(), Some(want), "{msg}");
        }
        // a stated offset is believed, another vendor's bare time stays the machine's
        let at = |msg: &str| retry_after_in(msg, r, &zone).map(format_offset_iso);
        assert_eq!(
            at("Your limit will reset at 2026-12-01 16:37:11Z").as_deref(),
            Some("2026-12-01T17:37:11+01:00")
        );
        assert_eq!(
            at("Quota used up, resets at 2026-12-01 16:37:11").as_deref(),
            Some("2026-12-01T16:37:11+01:00")
        );
    }

    #[test]
    fn claude_codes_reset_with_the_zone_in_brackets_is_read() {
        let zone = berlin();
        let r = dto("2026-12-20T14:00:00+01:00");
        let at = |msg: &str| retry_after_in(msg, r, &zone).map(format_offset_iso);
        let day = "You've hit your Fable limit \u{b7} resets Dec 22, 9am (Europe/Berlin)";
        assert_eq!(at(day).as_deref(), Some("2026-12-22T09:00:00+01:00"));
        let clock = "You've hit your limit \u{b7} resets 3:30pm (Europe/Berlin)";
        assert_eq!(at(clock).as_deref(), Some("2026-12-20T15:30:00+01:00"));
        assert_eq!(
            at("resets 3:30pm (UTC)").as_deref(),
            Some("2026-12-20T16:30:00+01:00")
        );
        assert_eq!(at("resets 3pm"), None);
    }

    /// The harness-roster TIMEONLY section's three recorded resets (parsed at the consult clock,
    /// in the machine's zone there - Berlin here): 21:00 -> today 21:43; 22:00 -> tomorrow 21:43
    /// (the day rollover); 21:43:30 -> today 21:43 (F06-3: passed, the hold ends at once).
    #[test]
    fn timeonly_section_resets() {
        let zone = berlin();
        let msg = "You\u{2019}ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/codex/settings/usage to purchase more credits or try again at 9:43 PM.";
        let cases = [
            ("2026-10-07T21:00:00+02:00", "2026-10-07T21:43:00+02:00"),
            ("2026-10-07T22:00:00+02:00", "2026-10-08T21:43:00+02:00"),
            ("2026-10-07T21:43:30+02:00", "2026-10-07T21:43:00+02:00"),
        ];
        for (reference, want) in cases {
            let got = retry_after_in(msg, dto(reference), &zone).map(format_offset_iso);
            assert_eq!(got.as_deref(), Some(want), "parsed at {reference}");
        }
        // the hold: at 21:40 the next day the reset (tomorrow 21:43) is still ahead, at 21:44 past
        let until = dto("2026-10-08T21:43:00+02:00");
        assert!(dto("2026-10-08T21:40:00+02:00") < until);
        assert!(dto("2026-10-08T21:44:00+02:00") > until);
    }

    /// (0.2.19) The Alibaba Token Plan's monthly quota text (the wording the claude engine recorded
    /// on 2026-10-22 and 2026-11-24): the yearless reset date is read when it lies ahead within
    /// 62 days; anything else behaves as before.
    #[test]
    fn a_token_plan_reset_date_without_a_year_is_read() {
        let msg = |at: &str| {
            format!("usage limit: API Error: Request rejected (429) \u{b7} Your token-plan 1-month quota has been exhausted. The quota will reset at {at} UTC.")
        };
        let cases = [
            // (reference, the reset as written, expected or "" for none)
            (
                "2026-12-09T21:48:00+01:00",
                "12-26 16:00:00",
                "2026-12-26T17:00:00+01:00",
            ),
            (
                "2026-10-22T09:44:25+02:00",
                "10-26 16:00:00",
                "2026-10-26T18:00:00+02:00",
            ),
            (
                "2026-11-24T09:03:57+01:00",
                "11-26 16:00:00",
                "2026-11-26T17:00:00+01:00",
            ),
            // the year turns: January is next year's
            (
                "2026-12-28T10:00:00+01:00",
                "01-26 16:00:00",
                "2027-01-26T17:00:00+01:00",
            ),
            // exactly 62 days ahead is read, a minute more is not
            (
                "2026-10-25T16:00:00+00:00",
                "12-26 16:00:00",
                "2026-12-26T16:00:00+00:00",
            ),
            ("2026-10-25T15:59:00+00:00", "12-26 16:00:00", ""),
            // in the past (and next year's is too far), too far ahead, an impossible date
            ("2026-12-27T10:00:00+01:00", "12-26 16:00:00", ""),
            ("2026-10-01T10:00:00+02:00", "12-26 16:00:00", ""),
            ("2026-12-09T21:48:00+01:00", "02-30 16:00:00", ""),
            ("2026-12-09T21:48:00+01:00", "13-26 16:00:00", ""),
            ("2026-12-09T21:48:00+01:00", "12-26 25:00:00", ""),
        ];
        for (reference, at, want) in cases {
            let got = retry_after_ref(&msg(at), dto(reference)).map(format_offset_iso);
            assert_eq!(
                got.as_deref().unwrap_or(""),
                want,
                "{at} parsed at {reference}"
            );
        }
        // at write time the instant is shown in the machine's zone
        let got = retry_after_in(
            &msg("12-26 16:00:00"),
            dto("2026-12-09T21:48:00+01:00"),
            &berlin(),
        )
        .map(format_offset_iso);
        assert_eq!(got.as_deref(), Some("2026-12-26T17:00:00+01:00"));
        // the outage lasts until that moment
        let r = dto("2026-12-09T21:48:00+01:00");
        assert_eq!(
            retry_after_ref(&msg("12-26 16:00:00"), r).map(|at| at.with_timezone(&Utc)),
            Some(Utc.with_ymd_and_hms(2026, 12, 26, 16, 0, 0).unwrap())
        );
        // without UTC the wording is not this form (as before: no reset)
        let no_zone = "Your token-plan 1-month quota has been exhausted. The quota will reset at 12-26 16:00:00.";
        assert_eq!(retry_after_ref(no_zone, r), None);
        // the plan's other texts are unchanged: the 5-hour wording is the rolling window
        let window = "API Error: Request rejected (429) \u{b7} You've reached your 5-hour usage limit. Your quota will reset when the current 5-hour window ends.";
        assert_eq!(
            retry_after_ref(window, r).map(format_offset_iso).as_deref(),
            Some("2026-12-10T02:48:00+01:00")
        );
        // the class stays quota
        assert_eq!(provider_failure_class(&msg("12-26 16:00:00")), "quota");
    }

    #[test]
    fn time_only_qualifier_tokens() {
        let off = |h: i32, m: i32| FixedOffset::east_opt(h * 3600 + h.signum() * m * 60);
        let cases: [(&str, &str, Option<FixedOffset>, bool); 12] = [
            ("21:43", " UTC.", off(0, 0), false),
            ("21:43", " (GMT+2)", off(2, 0), false),
            ("21:43", " UTC +02:00", off(2, 0), false),
            ("21:43", " -05:30", off(-5, 30), false),
            ("21:43", " +0200", off(2, 0), false),
            ("21:43", " Z+02", None, true),
            ("21:43", " + 2", None, true),
            ("21:43", " - or upgrade", None, false),
            ("21:43", " UTC + 2", None, true),
            ("9:43 PM.", " PST", None, false),
            ("9:43 p.m.", " PST", None, true),
            ("21:43", " AND more", None, false),
        ];
        for (clock, rest, offset, declined) in cases {
            let z = time_only_zone(clock, rest);
            assert_eq!((z.offset, z.declined), (offset, declined), "{clock}{rest}");
        }
    }

    #[test]
    fn dated_wording_needs_a_word_boundary_after_the_day() {
        // "until jun 21:43" is no month-name date (the plugin's \b after the day): never Jun 2 1:43
        let r = dto("2026-10-08T21:00:00+02:00");
        assert_eq!(
            retry_after_ref("blocked until jun 21:43", r).map(format_offset_iso),
            None
        );
    }

    // ---- (F04-2) the exact edges of a transition, normalised against a UTC round trip ----

    /// (F04-2) The exact edges of Berlin's 2026 transitions: (name, message, reference, expected).
    /// The expected instants are the plugin's own (`Get-RetryAfter -TimeZone` with `W. Europe
    /// Standard Time`, v0.6.1, run on .NET): 03:00 on the fall-back day is +01:00 only (the
    /// repeated hour is 02:00..02:59), 02:00 on the spring-forward day does not exist (dated: the
    /// offset after the transition; time-only: the first valid instant after the gap).
    const BOUNDARIES: &[(&str, &str, &str, &str)] = &[
        ("autumn time-only 03:00 at the second 02:00 -> 03:00+01:00, one hour after the reference", "try again at 3:00 AM", "2026-10-25T02:00:00+01:00", "2026-10-25T03:00:00+01:00"),
        ("autumn dated 03:00 -> +01:00", "try again at Oct 25th, 2026 3:00 AM", "2026-10-24T12:00:00+02:00", "2026-10-25T03:00:00+01:00"),
        ("spring dated 02:00 (the gap's start) -> the offset after the transition, +02:00", "try again at Mar 29th, 2026 2:00 AM", "2026-03-28T12:00:00+01:00", "2026-03-29T02:00:00+02:00"),
        ("spring time-only 02:00 (the gap's start) -> the first valid instant after the gap", "try again at 2:00 AM", "2026-03-29T01:50:00+01:00", "2026-03-29T03:00:00+02:00"),
        ("autumn dated 02:00 (the repeated hour's start) -> the offset before, +02:00", "try again at Oct 25th, 2026 2:00 AM", "2026-10-24T12:00:00+02:00", "2026-10-25T02:00:00+02:00"),
        ("spring time-only 03:00 (the gap's end) -> 03:00+02:00", "try again at 3:00 AM", "2026-03-29T01:50:00+01:00", "2026-03-29T03:00:00+02:00"),
    ];

    fn boundary_failures(zone: &dyn ResetZone) -> Vec<String> {
        BOUNDARIES
            .iter()
            .filter_map(|(name, msg, reference, want)| {
                let got = retry_after_in(msg, dto(reference), zone)
                    .map(format_offset_iso)
                    .unwrap_or_default();
                (got != *want).then(|| format!("{name}: got '{got}', want '{want}'"))
            })
            .collect()
    }

    fn wall(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    fn hours(h: i32) -> FixedOffset {
        FixedOffset::east_opt(h * 3600).unwrap()
    }

    /// Berlin 2026 as chrono's Windows `Local` classifies it (chrono 0.4.45
    /// `lookup_with_dst_transitions`): the fold's wall-time range is closed at BOTH ends (03:00 on
    /// the fall-back day ambiguous), the gap's start a single wall time at the earlier offset
    /// (02:00 on the spring-forward day +01:00); its UTC-to-local offsets are right. So the F04-2
    /// normalisation is proven on every machine, not only on a Berlin Windows one.
    struct WindowsLikeBerlin2026;

    impl ResetZone for WindowsLikeBerlin2026 {
        fn reported_wall_offsets(&self, w: NaiveDateTime) -> LocalResult<FixedOffset> {
            if w <= wall("2026-03-29T02:00:00") {
                LocalResult::Single(hours(1))
            } else if w < wall("2026-03-29T03:00:00") {
                LocalResult::None
            } else if w < wall("2026-10-25T02:00:00") {
                LocalResult::Single(hours(2))
            } else if w <= wall("2026-10-25T03:00:00") {
                LocalResult::Ambiguous(hours(2), hours(1))
            } else {
                LocalResult::Single(hours(1))
            }
        }
        fn utc_offset(&self, utc: NaiveDateTime) -> FixedOffset {
            if utc >= wall("2026-03-29T01:00:00") && utc < wall("2026-10-25T01:00:00") {
                hours(2)
            } else {
                hours(1)
            }
        }
    }

    #[test]
    fn wall_offsets_are_normalised_against_a_utc_round_trip() {
        let z = WindowsLikeBerlin2026;
        // the raw classification is the faulty one ...
        assert_eq!(
            z.reported_wall_offsets(wall("2026-10-25T03:00:00")),
            LocalResult::Ambiguous(hours(2), hours(1))
        );
        assert_eq!(
            z.reported_wall_offsets(wall("2026-03-29T02:00:00")),
            LocalResult::Single(hours(1))
        );
        // ... the normalised one is the zone's: false ambiguity dropped, the boundary gap
        // recognised, the genuine repeated hour kept (earlier instant first)
        let cases = [
            ("2026-10-25T01:59:00", LocalResult::Single(hours(2))),
            (
                "2026-10-25T02:00:00",
                LocalResult::Ambiguous(hours(2), hours(1)),
            ),
            (
                "2026-10-25T02:59:00",
                LocalResult::Ambiguous(hours(2), hours(1)),
            ),
            ("2026-10-25T03:00:00", LocalResult::Single(hours(1))),
            ("2026-03-29T01:59:00", LocalResult::Single(hours(1))),
            ("2026-03-29T02:00:00", LocalResult::None),
            ("2026-03-29T02:59:00", LocalResult::None),
            ("2026-03-29T03:00:00", LocalResult::Single(hours(2))),
        ];
        for (w, want) in cases {
            assert_eq!(z.wall_offsets(wall(w)), want, "{w} (Windows-like)");
            assert_eq!(berlin().wall_offsets(wall(w)), want, "{w} (Europe/Berlin)");
        }
    }

    /// (F06-1, F23-5) One year's rules of a Windows zone: a `REG_TZI_FORMAT` blob of the registry's
    /// `Time Zones\<zone>\Dynamic DST\<year>` (Bias, StandardBias, DaylightBias in minutes west of
    /// UTC; StandardDate - the daylight->standard transition, in daylight time - and DaylightDate -
    /// the standard->daylight transition, in standard time - as SYSTEMTIMEs, a rule when wYear is 0).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Tzi {
        bias: i32,
        standard_bias: i32,
        daylight_bias: i32,
        standard_date: [u16; 8],
        daylight_date: [u16; 8],
    }

    impl Tzi {
        /// The blob as `reg query` prints it (88 hex digits).
        fn from_hex(hex: &str) -> Option<Tzi> {
            let hex = hex.trim();
            let b: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| {
                    hex.get(i..i + 2)
                        .and_then(|h| u8::from_str_radix(h, 16).ok())
                })
                .collect::<Option<_>>()?;
            if b.len() != 44 {
                return None;
            }
            let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
            let st_at = |o: usize| {
                let mut st = [0u16; 8];
                for (k, v) in st.iter_mut().enumerate() {
                    *v = u16::from_le_bytes([b[o + 2 * k], b[o + 2 * k + 1]]);
                }
                st
            };
            Some(Tzi {
                bias: i32_at(0),
                standard_bias: i32_at(4),
                daylight_bias: i32_at(8),
                standard_date: st_at(12),
                daylight_date: st_at(28),
            })
        }
    }

    /// chrono 0.4.45's `naive_date_time_from_system_time` (Windows `TzInfo`): a SYSTEMTIME as a
    /// transition in `year` (`None`: no transition) - a concrete date, or the nth weekday of the
    /// month (5: the last; the 4th when the month has no 5th).
    fn system_time_in(st: [u16; 8], year: i32) -> Option<NaiveDateTime> {
        let [w_year, w_month, w_day_of_week, w_day, hour, minute, second, milli] = st;
        if w_year == 0 && w_month == 0 {
            return None;
        }
        let time =
            NaiveTime::from_hms_milli_opt(hour as u32, minute as u32, second as u32, milli as u32)?;
        if w_year != 0 {
            return NaiveDate::from_ymd_opt(w_year as i32, w_month as u32, w_day as u32)
                .map(|d| d.and_time(time));
        }
        let weekday = match w_day_of_week {
            0 => chrono::Weekday::Sun,
            1 => chrono::Weekday::Mon,
            2 => chrono::Weekday::Tue,
            3 => chrono::Weekday::Wed,
            4 => chrono::Weekday::Thu,
            5 => chrono::Weekday::Fri,
            _ => chrono::Weekday::Sat,
        };
        NaiveDate::from_weekday_of_month_opt(year, w_month as u32, weekday, w_day as u8)
            .or_else(|| NaiveDate::from_weekday_of_month_opt(year, w_month as u32, weekday, 4))
            .map(|d| d.and_time(time))
    }

    /// (F06-1, F23-5) A Windows zone as chrono 0.4.45's Windows `Local` reads it - a port of its
    /// `offset_from_local_datetime` (`lookup_with_dst_transitions`: the rules of the wall time's own
    /// year) and `offset_from_utc_datetime` (the rules of the UTC year, as
    /// `SystemTimeToTzSpecificLocalTime`) over `TzInfo::for_year` - built from the registry's
    /// per-year rules (`GetTimeZoneInformationForYear`: a year before the first or after the last
    /// entry takes that entry's). chrono's `Local` is the machine's zone and cannot be switched per
    /// test; this zone takes ANY zone's rules.
    struct ChronoWindowsZone {
        years: std::collections::BTreeMap<i32, Tzi>,
    }

    /// One year's rules resolved: (standard, daylight, the daylight->standard transition in
    /// daylight time, the standard->daylight transition in standard time).
    type YearRules = (
        FixedOffset,
        FixedOffset,
        Option<NaiveDateTime>,
        Option<NaiveDateTime>,
    );

    impl ChronoWindowsZone {
        fn rules(&self, year: i32) -> YearRules {
            let first = *self.years.keys().next().expect("a year");
            let last = *self.years.keys().next_back().expect("a year");
            let t = self.years[&year.clamp(first, last)];
            let west = |m: i32| FixedOffset::west_opt(m * 60).expect("an offset");
            (
                west(t.bias + t.standard_bias),
                west(t.bias + t.daylight_bias),
                system_time_in(t.standard_date, year),
                system_time_in(t.daylight_date, year),
            )
        }
    }

    /// `wall` minus `o` (a wall time at offset `o` as its UTC instant).
    fn minus(wall: NaiveDateTime, o: FixedOffset) -> NaiveDateTime {
        wall - Duration::seconds(o.local_minus_utc() as i64)
    }

    impl ResetZone for ChronoWindowsZone {
        fn reported_wall_offsets(&self, w: NaiveDateTime) -> LocalResult<FixedOffset> {
            let (std, dst, to_std, to_dst) = self.rules(w.year());
            // (instant, offset before, offset after), sorted by instant
            let mut ts: Vec<(NaiveDateTime, FixedOffset, FixedOffset)> = Vec::new();
            if let Some(s) = to_std {
                ts.push((minus(s, dst), dst, std));
            }
            if let Some(d) = to_dst {
                ts.push((minus(d, std), std, dst));
            }
            if ts.len() == 2 && ts[0].0 == ts[1].0 {
                return LocalResult::Single(std);
            }
            ts.sort_by_key(|t| t.0);
            let Some(last) = ts.last().copied() else {
                return LocalResult::Single(std);
            };
            for (utc, before, after) in ts {
                let (lo, hi) = if after.local_minus_utc() > before.local_minus_utc() {
                    (before, after)
                } else {
                    (after, before)
                };
                let earliest = utc + Duration::seconds(lo.local_minus_utc() as i64);
                let latest = utc + Duration::seconds(hi.local_minus_utc() as i64);
                if w < earliest {
                    return LocalResult::Single(before);
                } else if w <= latest {
                    return match after.local_minus_utc().cmp(&before.local_minus_utc()) {
                        std::cmp::Ordering::Equal => LocalResult::Single(before),
                        std::cmp::Ordering::Less => LocalResult::Ambiguous(before, after),
                        std::cmp::Ordering::Greater => {
                            if w == earliest {
                                LocalResult::Single(before)
                            } else if w == latest {
                                LocalResult::Single(after)
                            } else {
                                LocalResult::None
                            }
                        }
                    };
                }
            }
            LocalResult::Single(last.2)
        }
        fn utc_offset(&self, utc: NaiveDateTime) -> FixedOffset {
            let (std, dst, to_std, to_dst) = self.rules(utc.year());
            match (to_std, to_dst) {
                (Some(s), Some(d)) => {
                    let s_utc = minus(s, dst);
                    let d_utc = minus(d, std);
                    if d_utc < s_utc {
                        if utc >= d_utc && utc < s_utc {
                            dst
                        } else {
                            std
                        }
                    } else if utc >= s_utc && utc < d_utc {
                        std
                    } else {
                        dst
                    }
                }
                (Some(s), None) => {
                    if utc < minus(s, dst) {
                        dst
                    } else {
                        std
                    }
                }
                (None, Some(d)) => {
                    if utc < minus(d, std) {
                        std
                    } else {
                        dst
                    }
                }
                (None, None) => std,
            }
        }
    }

    /// Windows' `Samoa Standard Time` rules for 2011 and 2012, as this machine's registry held them
    /// when the pinned plugin's results below were taken (2026-10-09; `reg query "HKLM\SOFTWARE\
    /// Microsoft\Windows NT\CurrentVersion\Time Zones\Samoa Standard Time\Dynamic DST"`): 2011 Bias
    /// 660, DaylightBias -60, standard from the first Saturday of April 04:00, daylight from the
    /// fourth Saturday of September 03:00; 2012 Bias -780, DaylightBias -60, the first Sunday of
    /// April 04:00, the last Sunday of September 03:00.
    const SAMOA_TZI: &[(i32, &str)] = &[
        (
            2011,
            "9402000000000000C4FFFFFF0000040006000100040000000000000000000900060004000300000000000000",
        ),
        (
            2012,
            "F4FCFFFF00000000C4FFFFFF0000040000000100040000000000000000000900000005000300000000000000",
        ),
    ];

    fn zone_of(years: &[(i32, String)]) -> ChronoWindowsZone {
        ChronoWindowsZone {
            years: years
                .iter()
                .map(|(y, h)| (*y, Tzi::from_hex(h).expect("a REG_TZI_FORMAT blob")))
                .collect(),
        }
    }

    fn samoa_captured() -> ChronoWindowsZone {
        zone_of(
            &SAMOA_TZI
                .iter()
                .map(|(y, h)| (*y, h.to_string()))
                .collect::<Vec<_>>(),
        )
    }

    /// (F23-5) .NET's own classification of Windows' `Samoa Standard Time` - the plugin's zone
    /// (`TimeZoneInfo.FindSystemTimeZoneById`: `IsInvalidTime`, `IsAmbiguousTime` +
    /// `GetAmbiguousTimeOffsets`, `GetUtcOffset`; Windows PowerShell 5.1, 2026-10-09) - at every DST
    /// edge of 2011 and 2012 and around the year boundary (Windows' Samoa does not skip 2011-12-30:
    /// its rules change at the LOCAL year boundary). `single|<minutes>`, `ambiguous|<lo>,<hi>`,
    /// `none` (a gap).
    const SAMOA_DOTNET: &[(&str, &str)] = &[
        // 2011: the fall-back end (04:00 back to 03:00), the spring-forward gap (03:00 to 04:00)
        ("2011-04-02T02:59:00", "single|-600"),
        ("2011-04-02T03:00:00", "ambiguous|-660,-600"),
        ("2011-04-02T03:59:00", "ambiguous|-660,-600"),
        ("2011-04-02T04:00:00", "single|-660"),
        ("2011-09-24T02:59:00", "single|-660"),
        ("2011-09-24T03:00:00", "none"),
        ("2011-09-24T03:59:00", "none"),
        ("2011-09-24T04:00:00", "single|-600"),
        // around 2011-12-30/31 and New Year 2012
        ("2011-12-29T23:59:00", "single|-600"),
        ("2011-12-30T00:00:00", "single|-600"),
        ("2011-12-30T12:00:00", "single|-600"),
        ("2011-12-31T00:00:00", "single|-600"),
        ("2011-12-31T09:59:00", "single|-600"),
        ("2011-12-31T10:00:00", "single|-600"),
        ("2011-12-31T20:00:00", "single|-600"),
        ("2011-12-31T23:59:00", "single|-600"),
        ("2012-01-01T00:00:00", "single|840"),
        ("2012-01-01T05:00:00", "single|840"),
        ("2012-01-01T09:59:00", "single|840"),
        ("2012-01-01T10:00:00", "single|840"),
        ("2012-01-01T14:00:00", "single|840"),
        ("2012-01-02T00:00:00", "single|840"),
        // 2012: the fall-back end (its exact end 04:00 is +13:00 only - F04-2), the gap
        ("2012-04-01T02:59:00", "single|840"),
        ("2012-04-01T03:00:00", "ambiguous|780,840"),
        ("2012-04-01T03:59:00", "ambiguous|780,840"),
        ("2012-04-01T04:00:00", "single|780"),
        ("2012-09-30T02:59:00", "single|780"),
        ("2012-09-30T03:00:00", "none"),
        ("2012-09-30T03:59:00", "none"),
        ("2012-09-30T04:00:00", "single|840"),
    ];

    /// (F23-5, RC4) The pinned plugin's `Get-RetryAfter -TimeZone (FindSystemTimeZoneById 'Samoa
    /// Standard Time')` (v0.6.1, Windows PowerShell 5.1, 2026-10-09, with the registry rules of
    /// [`SAMOA_TZI`]): (message, reference, result) - the New Year trigger (F06-1), time-only resets
    /// across the year boundary, dated ones on both sides, and every DST edge.
    const SAMOA_RESETS: &[(&str, &str, &str)] = &[
        (
            "try again at 12:00 AM",
            "2012-01-01T14:01:00+14:00",
            "2012-01-02T00:00:00+14:00",
        ),
        (
            "try again at 12:00 AM",
            "2011-12-31T20:00:00-10:00",
            "2012-01-02T00:00:00+14:00",
        ),
        (
            "try again at 12:00 AM",
            "2011-12-31T23:58:00-10:00",
            "2012-01-02T00:00:00+14:00",
        ),
        (
            "try again at 11:00 PM",
            "2011-12-31T20:00:00-10:00",
            "2011-12-31T23:00:00-10:00",
        ),
        (
            "try again at 9:00 AM",
            "2012-01-01T08:00:00+14:00",
            "2011-12-31T09:00:00-10:00",
        ),
        (
            "try again at Jan 1st, 2012 12:00 AM",
            "2011-12-31T12:00:00-10:00",
            "2012-01-01T00:00:00+14:00",
        ),
        (
            "try again at Dec 31st, 2011 11:00 PM",
            "2011-12-31T12:00:00-10:00",
            "2011-12-31T23:00:00-10:00",
        ),
        (
            "try again at Dec 30th, 2011 12:00 PM",
            "2011-12-29T12:00:00-10:00",
            "2011-12-30T12:00:00-10:00",
        ),
        (
            "try again at Apr 1st, 2012 4:00 AM",
            "2012-03-31T12:00:00+14:00",
            "2012-04-01T04:00:00+13:00",
        ),
        (
            "try again at Apr 1st, 2012 3:00 AM",
            "2012-03-31T12:00:00+14:00",
            "2012-04-01T03:00:00+14:00",
        ),
        (
            "try again at 4:00 AM",
            "2012-04-01T03:00:00+13:00",
            "2012-04-01T04:00:00+13:00",
        ),
        (
            "try again at 3:00 AM",
            "2012-04-01T02:30:00+14:00",
            "2012-04-01T03:00:00+14:00",
        ),
        (
            "try again at Sep 30th, 2012 3:00 AM",
            "2012-09-29T12:00:00+13:00",
            "2012-09-30T03:00:00+14:00",
        ),
        (
            "try again at 3:00 AM",
            "2012-09-30T02:50:00+13:00",
            "2012-09-30T04:00:00+14:00",
        ),
        (
            "try again at 4:00 AM",
            "2012-09-30T02:50:00+13:00",
            "2012-09-30T04:00:00+14:00",
        ),
        (
            "try again at Apr 2nd, 2011 4:00 AM",
            "2011-04-01T12:00:00-10:00",
            "2011-04-02T04:00:00-11:00",
        ),
        (
            "try again at Apr 2nd, 2011 3:00 AM",
            "2011-04-01T12:00:00-10:00",
            "2011-04-02T03:00:00-10:00",
        ),
        (
            "try again at Sep 24th, 2011 3:00 AM",
            "2011-09-23T12:00:00-11:00",
            "2011-09-24T03:00:00-10:00",
        ),
        (
            "try again at 3:00 AM",
            "2011-09-24T02:50:00-11:00",
            "2011-09-24T04:00:00-10:00",
        ),
    ];

    /// A normalised classification in [`SAMOA_DOTNET`]'s form.
    fn classified(r: LocalResult<FixedOffset>) -> String {
        let m = |o: FixedOffset| o.local_minus_utc() / 60;
        match r {
            LocalResult::None => "none".to_string(),
            LocalResult::Single(o) => format!("single|{}", m(o)),
            LocalResult::Ambiguous(a, b) => {
                let (lo, hi) = (m(a).min(m(b)), m(a).max(m(b)));
                format!("ambiguous|{lo},{hi}")
            }
        }
    }

    /// Every mismatch of `zone` against .NET's classification (`dotnet`) and the pinned plugin's
    /// resets.
    fn samoa_failures(zone: &dyn ResetZone, dotnet: &[(String, String)]) -> Vec<String> {
        let mut bad: Vec<String> = dotnet
            .iter()
            .filter_map(|(w, want)| {
                let got = classified(zone.wall_offsets(wall(w)));
                (got != *want).then(|| format!("{w}: {got}, .NET {want}"))
            })
            .collect();
        bad.extend(SAMOA_RESETS.iter().filter_map(|(msg, reference, want)| {
            let got = retry_after_in(msg, dto(reference), zone)
                .map(format_offset_iso)
                .unwrap_or_default();
            (got != *want).then(|| format!("{msg} @ {reference}: {got}, the plugin {want}"))
        }));
        bad
    }

    fn pinned_dotnet() -> Vec<(String, String)> {
        SAMOA_DOTNET
            .iter()
            .map(|(w, c)| (w.to_string(), c.to_string()))
            .collect()
    }

    #[test]
    fn samoa_year_boundary_keeps_the_local_years_offset() {
        let z = samoa_captured();
        // the two raw lookups disagree across the year boundary ...
        assert_eq!(
            z.reported_wall_offsets(wall("2012-01-01T00:00:00")),
            LocalResult::Single(hours(14))
        );
        assert_eq!(z.utc_offset(wall("2011-12-31T10:00:00")), hours(-10));
        assert_eq!(z.utc_offset(wall("2012-01-01T10:00:00")), hours(14));
        // ... and chrono's boundary quirks are there (the fall-back END reported ambiguous, the
        // gap's start a single time at the earlier offset) - the normalisation corrects them
        assert_eq!(
            z.reported_wall_offsets(wall("2012-04-01T04:00:00")),
            LocalResult::Ambiguous(hours(14), hours(13))
        );
        assert_eq!(
            z.reported_wall_offsets(wall("2012-09-30T03:00:00")),
            LocalResult::Single(hours(13))
        );
        // the normalised classification is .NET's at every edge and around New Year; every reset
        // is the pinned plugin's - the trigger included: tomorrow's midnight, not an artificial
        // gap's end (14:00, passed)
        let bad = samoa_failures(&z, &pinned_dotnet());
        assert!(bad.is_empty(), "Windows-like Samoa:\n{}", bad.join("\n"));
        assert_eq!(
            z.wall_offsets(wall("2012-04-01T04:00:00")),
            LocalResult::Single(hours(13))
        );
        // the zone database agrees on the trigger (Pacific/Apia skipped 2011-12-30 instead)
        let apia: chrono_tz::Tz = "Pacific/Apia".parse().expect("the Pacific/Apia zone");
        let got = retry_after_in(
            "try again at 12:00 AM",
            dto("2012-01-01T14:01:00+14:00"),
            &apia,
        )
        .map(format_offset_iso);
        assert_eq!(got.as_deref(), Some("2012-01-02T00:00:00+14:00"));
        // and the Berlin edges (F04-2) are untouched by the cross-year rule
        assert!(boundary_failures(&WindowsLikeBerlin2026).is_empty());
    }

    /// (F23-5, RC4) The production zone's rules: Windows' `Samoa Standard Time` as THIS machine's
    /// registry holds it, read at test time (`reg query ... \Samoa Standard Time\Dynamic DST`, every
    /// year), in chrono's Windows reading ([`ChronoWindowsZone`]) - compared with .NET's own
    /// classification of the same zone read now (`TimeZoneInfo.FindSystemTimeZoneById`, the
    /// plugin's zone object, through Windows PowerShell) at every sample of [`SAMOA_DOTNET`], and
    /// with the pinned plugin's resets ([`SAMOA_RESETS`], when the registry still holds the rules
    /// they were taken with). A machine without the zone, or without Windows PowerShell, skips the
    /// part it cannot run (it says so). When this machine's own zone IS Samoa, production
    /// `chrono::Local` runs the same resets.
    #[test]
    #[cfg(windows)]
    fn samoa_registry_rules_match_dotnet_and_the_pinned_plugin() {
        const KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\Samoa Standard Time\Dynamic DST";
        let out = std::process::Command::new("reg")
            .args(["query", KEY])
            .output();
        let text = match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
            _ => {
                println!("samoa_registry_rules SKIPPED: no 'Samoa Standard Time' in this machine's registry");
                return;
            }
        };
        let years: Vec<(i32, String)> = text
            .lines()
            .filter_map(|l| {
                let parts: Vec<&str> = l.split_whitespace().collect();
                match parts.as_slice() {
                    [y, "REG_BINARY", hex] => Some((y.parse::<i32>().ok()?, hex.to_string())),
                    _ => None,
                }
            })
            .collect();
        assert!(
            years.iter().any(|(y, _)| *y == 2011) && years.iter().any(|(y, _)| *y == 2012),
            "the registry's Samoa rules name 2011 and 2012: {text}"
        );
        let live = zone_of(&years);
        let captured = SAMOA_TZI.iter().all(|(y, h)| {
            years
                .iter()
                .any(|(ly, lh)| ly == y && lh.eq_ignore_ascii_case(h))
        });

        // .NET's classification of the same zone, read now
        let script = format!(
            "$tz = [TimeZoneInfo]::FindSystemTimeZoneById('Samoa Standard Time'); foreach ($s in @({})) {{ $w = [datetime]::SpecifyKind([datetime]::ParseExact($s, 'yyyy-MM-ddTHH:mm:ss', [Globalization.CultureInfo]::InvariantCulture), 'Unspecified'); if ($tz.IsInvalidTime($w)) {{ \"$s|none\" }} elseif ($tz.IsAmbiguousTime($w)) {{ \"$s|ambiguous|\" + (($tz.GetAmbiguousTimeOffsets($w) | ForEach-Object {{ [int]$_.TotalMinutes }} | Sort-Object) -join ',') }} else {{ \"$s|single|\" + [int]$tz.GetUtcOffset($w).TotalMinutes }} }}",
            SAMOA_DOTNET
                .iter()
                .map(|(w, _)| format!("'{w}'"))
                .collect::<Vec<_>>()
                .join(",")
        );
        let ps = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .env_remove("PSModulePath")
            .output();
        let dotnet: Vec<(String, String)> = match ps {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| {
                    let (w, c) = l.trim().split_once('|')?;
                    Some((w.to_string(), c.to_string()))
                })
                .collect(),
            _ => Vec::new(),
        };
        if dotnet.len() == SAMOA_DOTNET.len() {
            // .NET now says what it said when the table was pinned (same registry rules) ...
            if captured {
                assert_eq!(dotnet, pinned_dotnet(), ".NET's Samoa classification");
            }
            // ... and the live-registry zone, normalised, says what .NET says now
            let bad: Vec<String> = dotnet
                .iter()
                .filter_map(|(w, want)| {
                    let got = classified(live.wall_offsets(wall(w)));
                    (got != *want).then(|| format!("{w}: {got}, .NET {want}"))
                })
                .collect();
            assert!(
                bad.is_empty(),
                "registry Samoa vs .NET:\n{}",
                bad.join("\n")
            );
            println!(
                "samoa_registry_rules: {} wall times classified as .NET's TimeZoneInfo does",
                dotnet.len()
            );
        } else {
            println!(
                "samoa_registry_rules: .NET's classification SKIPPED (Windows PowerShell gave {} of {} lines)",
                dotnet.len(),
                SAMOA_DOTNET.len()
            );
        }
        if captured {
            let bad = samoa_failures(&live, &pinned_dotnet());
            assert!(bad.is_empty(), "registry Samoa:\n{}", bad.join("\n"));
        } else {
            println!(
                "samoa_registry_rules: the pinned plugin's resets SKIPPED - the registry's 2011/2012 rules are not the ones they were taken with"
            );
        }

        // production chrono::Local - only on a machine whose own zone is Samoa
        let local = chrono::Local;
        let off = |utc: &str| ResetZone::utc_offset(&local, dto(utc).naive_utc());
        let samoa_machine = off("2011-12-31T09:00:00Z") == hours(-10)
            && off("2012-06-15T12:00:00Z") == hours(13)
            && off("2012-01-15T12:00:00Z") == hours(14);
        if samoa_machine && captured {
            let bad = samoa_failures(&local, &pinned_dotnet());
            assert!(bad.is_empty(), "chrono::Local (Samoa):\n{}", bad.join("\n"));
            println!("samoa_registry_rules: production chrono::Local is Samoa - checked");
        } else {
            println!(
                "samoa_registry_rules: production chrono::Local SKIPPED (the machine zone is not Samoa Standard Time)"
            );
        }
    }

    #[test]
    fn reset_boundaries_follow_the_plugin_in_every_zone_implementation() {
        let bad = boundary_failures(&berlin());
        assert!(bad.is_empty(), "Europe/Berlin:\n{}", bad.join("\n"));
        let bad = boundary_failures(&WindowsLikeBerlin2026);
        assert!(bad.is_empty(), "Windows-like Berlin:\n{}", bad.join("\n"));
    }

    /// (F04-2, RC2) The production zone: `chrono::Local` on a Windows machine whose zone is
    /// `W. Europe Standard Time`. Any other machine zone skips the test (it says so): the zone is
    /// recognised by its 2026 offsets (+01:00 in winter, +02:00 in summer) and transition instants
    /// (01:00Z on 2026-03-29 and 2026-10-25), which every zone with Berlin's rules shares.
    #[test]
    #[cfg(windows)]
    fn windows_local_reset_boundaries() {
        let local = chrono::Local;
        let off = |utc: &str| {
            ResetZone::utc_offset(&local, dto(utc).naive_utc()).local_minus_utc() / 3600
        };
        let berlin_rules = [
            ("2026-01-15T12:00:00Z", 1),
            ("2026-07-15T12:00:00Z", 2),
            ("2026-03-29T00:59:59Z", 1),
            ("2026-03-29T01:00:00Z", 2),
            ("2026-10-25T00:59:59Z", 2),
            ("2026-10-25T01:00:00Z", 1),
        ]
        .iter()
        .all(|(utc, h)| off(utc) == *h);
        if !berlin_rules {
            println!(
                "windows_local_reset_boundaries SKIPPED: the machine zone is not W. Europe Standard Time (offsets {:+} / {:+} in winter / summer 2026)",
                off("2026-01-15T12:00:00Z"),
                off("2026-07-15T12:00:00Z")
            );
            return;
        }
        println!(
            "windows_local_reset_boundaries: the machine zone has W. Europe Standard Time's 2026 rules - production chrono::Local"
        );
        for w in ["2026-10-25T03:00:00", "2026-03-29T02:00:00"] {
            println!(
                "  {w}: chrono reports {:?}, normalised {:?}",
                local.reported_wall_offsets(wall(w)),
                local.wall_offsets(wall(w))
            );
        }
        for (name, msg, reference, want) in BOUNDARIES {
            let got = retry_after_in(msg, dto(reference), &local).map(format_offset_iso);
            println!("  {name}: {msg} @ {reference} -> {got:?}");
            assert_eq!(got.as_deref(), Some(*want), "{name}");
        }
        assert_eq!(
            local.wall_offsets(wall("2026-10-25T03:00:00")),
            LocalResult::Single(hours(1))
        );
        assert_eq!(
            local.wall_offsets(wall("2026-03-29T02:00:00")),
            LocalResult::None
        );
        assert_eq!(
            local.wall_offsets(wall("2026-10-25T02:30:00")),
            LocalResult::Ambiguous(hours(2), hours(1))
        );
    }
}

// (wave 8 = plugin wave 30, T15) the quota windows in the endpoint health and the verdict - the
// UNIT cases of the plugin's harness-quota.
#[cfg(test)]
mod failure_class_tests {
    use super::*;

    // Real refusals of vendors that want to be paid: class quota, kind balance
    #[test]
    fn a_billing_refusal_is_quota_of_kind_balance() {
        for m in [
            r#"Internal error: { "message": "API error (status 402 Payment Required): Grok Build usage balance exhausted", "http_status": 402 }"#,
            "Grok Build usage balance exhausted",
            "failed to run prompt: provider.auth_error: Your current subscription does not have access to Kimi Code right now. Upgrade your plan",
            "Credit balance is too low",
            "[1113][Insufficient balance or no resource package. Please recharge.]",
            "your subscription has expired",
            "all credits are exhausted",
        ] {
            assert_eq!(provider_failure_class(m), "quota", "{m}");
            assert_eq!(failure_kind("quota", m), "balance", "{m}");
        }
        // a used-up window that offers to sell more is a window
        for m in [
            "You've reached your 5-hour usage limit. It resets later; purchase extra usage or upgrade",
            "You've hit your usage limit. Upgrade to Pro, purchase more credits or try again at 9:43 PM.",
            "Token Plan usage limit reached, purchase Credits to go on",
            "Individual quota reached. Contact your administrator",
        ] {
            assert_eq!(provider_failure_class(m), "quota", "{m}");
            assert_eq!(failure_kind("quota", m), "", "{m}");
        }
        // 402 is a status only where it stands as one
        for (m, kind) in [
            (r#"{"code":402,"message":"plan"}"#, "balance"),
            ("exceeded quota: HTTP 402", "balance"),
            ("402 quota exceeded", "balance"),
            ("usage limit reached: 402 requests this hour", ""),
        ] {
            assert_eq!(failure_kind("quota", m), kind, "{m}");
        }
        assert_eq!(failure_kind("quota", "429 too many requests"), "burst");
        assert_ne!(
            provider_failure_class("the subscription list was not found"),
            "quota"
        );
    }

    // the record of an earlier build, which kept Kimi's refusal as `unknown`, holds the seat too; a
    // later usable reply ends it
    #[test]
    fn a_billing_refusal_holds_six_hours_and_a_reply_ends_it() {
        let run = |when: &str, outcome: &str, pf: Value| {
            serde_json::json!({"n": 1, "when": when, "finished_at": when, "bridge_outcome": outcome,
                "reviewer": {"provider_fingerprint": "fp"}, "provider_failure": pf})
        };
        let hit = "2026-12-29T10:00:00+00:00";
        let refused = run(
            hit,
            "failed: provider error",
            serde_json::json!({"class": "unknown", "code": "", "when": hit,
                "message": "Your current subscription does not have access to Kimi Code right now."}),
        );
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let quota = |runs: &[Value], now: &str| endpoint_health(runs, "fp", at(now)).quota;
        let one = [refused.clone()];
        let q = quota(&one, "2026-12-29T15:59:00+00:00").unwrap();
        assert_eq!((q.class.as_str(), q.kind.as_str()), ("quota", "balance"));
        assert!(quota(&one, "2026-12-29T16:01:00+00:00").is_none());
        let ok = run("2026-12-29T12:00:00+00:00", "usable reply", Value::Null);
        assert!(quota(&[refused, ok], "2026-12-29T13:00:00+00:00").is_none());
    }

    // (0.2.17, Grok F03 "unproven scenarios") the mimo CLI's 402 wording without its status code
    // is still `quota`: "insufficient" and "balance" in one message, case ignored, any words between
    #[test]
    fn an_insufficient_balance_is_quota_with_or_without_a_status() {
        for m in [
            "Insufficient account balance",
            "Insufficient account balance (APIError)",
            "insufficient balance",
            "INSUFFICIENT_BALANCE",
            "Your API key has an insufficient balance",
            "balance is insufficient for this request",
            "402 Insufficient account balance (APIError, HTTP 402)",
        ] {
            assert_eq!(provider_failure_class(m), "quota", "{m}");
        }
        // one word alone is not enough
        assert_ne!(provider_failure_class("insufficient permissions"), "quota");
        assert_ne!(provider_failure_class("balance sheet unavailable"), "quota");
    }
}

#[cfg(test)]
mod quota_window_tests {
    use super::*;
    use crate::credential::CredentialResult;
    use crate::verdict::verdict_with_credential;
    use serde_json::json;

    fn clock() -> DateTime<Utc> {
        "2026-10-13T12:00:00Z".parse().unwrap()
    }

    fn entry(fp: &str, used: f64, reset: &str) -> Value {
        json!({
            "n": 1,
            "when": "2026-10-13T11:30:00+00:00",
            "finished_at": "2026-10-13T11:36:00+00:00",
            "bridge_outcome": "usable reply",
            "reviewer": {"provider": "openai", "provider_fingerprint": fp},
            "provider_failure": null,
            "quota": {
                "primary": {"used_percent": used, "window_minutes": 300, "resets_at": reset},
                "secondary": {"used_percent": 15.0, "window_minutes": 10080, "resets_at": "2026-10-20T11:32:16+00:00"},
                "observed_at": "2026-10-13T11:35:49+00:00"
            }
        })
    }

    fn ident() -> crate::lineage::ReviewerIdentity {
        let cfg = crate::config::scan_config_text("", "model = \"gpt-5.1\"\n");
        crate::lineage::resolve_reviewer_identity(&cfg, "openai", "gpt-5.1", "", "codex", "")
    }

    #[test]
    fn a_window_at_99_percent_is_a_usage_limit_with_its_reset() {
        let fp = builtin_openai_fingerprint();
        let h = endpoint_health(
            &[entry(&fp, 99.0, "2026-10-13T16:32:16+00:00")],
            &fp,
            clock(),
        );
        let q = h.quota.clone().expect("a quota record");
        assert!(h.quota_known);
        assert_eq!(q.failure_kind, "window");
        assert_eq!(q.retry_after_iso, "2026-10-13T16:32:16+00:00");
        assert!(
            h.window_text.starts_with("5h 99% until "),
            "{}",
            h.window_text
        );
        let v =
            verdict_with_credential(&ident(), Some(&h), CredentialResult::ok("logged in"), true);
        assert_eq!(v.state, "unavailable");
        assert_eq!(v.kind, "quota");
        assert_eq!(
            v.reason,
            "5-hour window 99 % used, resets 2026-10-13T16:32:16+00:00"
        );
        assert_eq!(v.until, q.retry_after);
        assert!(v.refusal.starts_with(
            "provider openai is not usable: its 5-hour window 99 % used (observed at "
        ));
        assert!(v
            .refusal
            .contains("until the window resets at 2026-10-13T16:32:16+00:00; nothing was started"));
    }

    #[test]
    fn a_window_at_84_percent_is_low_quota_and_available() {
        let fp = builtin_openai_fingerprint();
        let h = endpoint_health(
            &[entry(&fp, 84.0, "2026-10-13T16:32:16+00:00")],
            &fp,
            clock(),
        );
        assert!(h.quota.is_none());
        let lt = crate::quota::to_local("2026-10-13T16:32:16+00:00".parse().unwrap())
            .format("%H:%M")
            .to_string();
        let v =
            verdict_with_credential(&ident(), Some(&h), CredentialResult::ok("logged in"), true);
        assert_eq!(v.state, "available");
        assert_eq!(
            v.quota_warning,
            format!("low quota: 5-hour window 84 % until {lt}")
        );
        assert!(v
            .label
            .ends_with(&format!("; low quota: 5-hour window 84 % until {lt})")));
    }

    #[test]
    fn a_past_reset_changes_nothing_and_the_newest_observation_decides() {
        let fp = builtin_openai_fingerprint();
        let h = endpoint_health(
            &[entry(&fp, 99.0, "2026-10-13T11:00:00+00:00")],
            &fp,
            clock(),
        );
        assert!(h.quota.is_none());
        assert!(h.window_text.starts_with("5h reset (last 99% until "));
        let v =
            verdict_with_credential(&ident(), Some(&h), CredentialResult::ok("logged in"), true);
        assert_eq!(v.state, "available");
        assert!(v.quota_warning.is_empty());
        // a 0.6.1 entry without the keys stays valid
        let old = json!({"n": 1, "when": "2026-10-13T11:30:00+00:00", "bridge_outcome": "usable reply",
            "reviewer": {"provider": "openai", "provider_fingerprint": fp}, "provider_failure": null});
        let h_old = endpoint_health(std::slice::from_ref(&old), &fp, clock());
        assert!(h_old.window.is_none() && h_old.quota.is_none());
        // a later entry at 30 % lifts the 99 % one
        let newer = json!({"n": 2, "when": "2026-10-13T11:40:00+00:00", "finished_at": "2026-10-13T11:41:00+00:00",
            "bridge_outcome": "usable reply", "reviewer": {"provider": "openai", "provider_fingerprint": fp},
            "provider_failure": null, "quota": {"primary": {"used_percent": 30.0, "window_minutes": 300,
            "resets_at": "2026-10-13T16:40:00+00:00"}, "secondary": null, "observed_at": "2026-10-13T11:41:00+00:00"}});
        let h_new = endpoint_health(
            &[entry(&fp, 99.0, "2026-10-13T16:32:16+00:00"), newer],
            &fp,
            clock(),
        );
        assert!(h_new.quota.is_none());
        assert!(h_new.window_text.starts_with("5h 30% until "));
    }

    #[test]
    fn the_machine_record_carries_the_quota_and_class_empty_without_an_outcome() {
        let fp = builtin_openai_fingerprint();
        let q = json!({"primary": {"used_percent": 99.0, "window_minutes": 300,
            "resets_at": format_offset_iso(now_offset() + Duration::hours(2))}, "secondary": null,
            "observed_at": format_offset_iso(now_offset())});
        let t = new_machine_health_record_quota(
            &fp,
            "failed: timeout after 60 s (process tree killed)",
            None,
            "r",
            None,
            Some(&q),
        )
        .unwrap();
        assert_eq!(t.class, "");
        assert_eq!(t.quota.as_ref().unwrap()["primary"]["used_percent"], 99.0);
        let ok = new_machine_health_record_quota(&fp, "usable reply", None, "r", None, Some(&q))
            .unwrap();
        assert_eq!(ok.class, "ok");
        assert!(ok.quota.is_some());
        let op = MachineFailure {
            class: "operator".into(),
            message: "x".into(),
            ..Default::default()
        };
        let rop = new_machine_health_record_quota(
            &fp,
            "failed: stopped at the quota budget: x",
            Some(&op),
            "r",
            None,
            Some(&q),
        )
        .unwrap();
        assert_eq!(rop.class, "");
        let none = json!({"primary": null, "secondary": null, "observed_at": null});
        assert!(new_machine_health_record_quota(
            &fp,
            "failed: timeout after 60 s",
            None,
            "r",
            None,
            Some(&none)
        )
        .is_none());
        // the record round-trips the machine file and another repository reads the window
        let dir = std::env::temp_dir().join(format!("c3-quota-machine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hp = dir.join("health.json");
        let alive = |_: u32, _: &str| true;
        assert!(!add_machine_health_endpoint(&hp, &t, &alive).failed());
        let consults = machine_endpoint_consults(&hp, &fp);
        assert_eq!(consults.len(), 1);
        assert_eq!(consults[0]["bridge_outcome"], "");
        let h = endpoint_health(&consults, &fp, Utc::now());
        assert_eq!(
            h.quota.as_ref().map(|q| q.failure_kind.as_str()),
            Some("window")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// (C3 model-health, TECH_DEBT "router picks a model the account cannot use") the per-MODEL
// "not supported on this login" classifier and mark: recorded, shown, skipped and cleared.
#[cfg(test)]
mod model_unsupported_tests {
    use super::*;
    use crate::credential::CredentialResult;
    use crate::verdict::verdict_with_credential;
    use serde_json::json;

    fn clock() -> DateTime<Utc> {
        "2026-10-13T12:00:00Z".parse().unwrap()
    }

    // --------------------------------------------------------------- the pure classifier

    #[test]
    fn codex_chatgpt_tier_restriction_is_model_unsupported() {
        // the exact evidence from the TECH_DEBT item (codex, HTTP 400 invalid_request_error)
        let msg =
            "The 'gpt-6.1-sol' model is not supported when using Codex with a ChatGPT account.";
        let got = model_unsupported_message("invalid_request_error", msg);
        assert_eq!(got.as_deref(), Some(msg));
    }

    #[test]
    fn grok_unknown_model_id_is_model_unsupported() {
        let msg = "Couldn't set model 'grok-nonexistent-9': Invalid params: \"unknown model id\". Run 'grok models' to see available models.";
        assert!(model_unsupported_message("", msg).is_some());
    }

    #[test]
    fn kimi_not_configured_model_is_model_unsupported() {
        let msg = "failed to run prompt: config.invalid: Model \"kimi-code/does-not-exist-9\" is not configured in config.toml. Add a [models.\"...\"] entry with max_context_size.";
        assert!(model_unsupported_message("", msg).is_some());
        // A json_schema / feature refusal must NOT match (the pattern is model-anchored).
        assert!(model_unsupported_message("", "json_schema is not configured").is_none());
    }

    #[test]
    fn openai_and_claude_not_found_shapes_are_model_unsupported() {
        // OpenAI-compatible (http engine)
        assert!(model_unsupported_message(
            "model_not_found",
            "The model `gpt-9` does not exist or you do not have access to it."
        )
        .is_some());
        // code alone (an OpenAI-compatible error whose message was stripped)
        assert!(model_unsupported_message("model_not_found", "").is_some());
        // Anthropic not_found_error naming the model
        assert!(model_unsupported_message(
            "not_found_error",
            "model: claude-nonexistent-9 - the model was not found"
        )
        .is_some());
    }

    #[test]
    fn gemini_model_not_found_is_model_unsupported() {
        assert!(model_unsupported_message(
            "",
            "models/gemini-9-ultra is not found for API version v1beta, or is not supported."
        )
        .is_some());
    }

    #[test]
    fn a_generic_capability_refusal_is_not_model_unsupported() {
        // a feature/schema/context limit names no MODEL: never a per-model mark
        assert!(
            model_unsupported_message("", "response_format json_schema is not supported").is_none()
        );
        assert!(model_unsupported_message(
            "",
            "This endpoint supports only 128000 tokens, but the prompt is too long."
        )
        .is_none());
        assert!(
            model_unsupported_message("invalid_argument", "tool_choice is not supported").is_none()
        );
    }

    #[test]
    fn a_transient_model_blip_is_not_model_unsupported() {
        // overloaded / temporarily / 5xx is a provider outage, not an entitlement
        assert!(
            model_unsupported_message("", "The model is overloaded. Please try again later.")
                .is_none()
        );
        assert!(model_unsupported_message("", "model is temporarily unavailable (503)").is_none());
    }

    // --------------------------------------------------------------- the health mark round-trip

    fn failed(fp: &str, model: &str, when: &str, message: &str) -> Value {
        json!({
            "n": 1,
            "when": when,
            "finished_at": when,
            "bridge_outcome": format!("failed: capability ({message})"),
            "reviewer": {"provider": "openai", "model": model, "provider_fingerprint": fp},
            "provider_failure": {
                "class": "capability",
                "code": "invalid_request_error",
                "message": message,
                "when": when,
                "retry_after": null
            }
        })
    }

    fn usable(fp: &str, model: &str, when: &str) -> Value {
        json!({
            "n": 2,
            "when": when,
            "finished_at": when,
            "bridge_outcome": "usable reply",
            "reviewer": {"provider": "openai", "model": model, "provider_fingerprint": fp},
            "provider_failure": null
        })
    }

    fn ident_for(model: &str) -> crate::lineage::ReviewerIdentity {
        let cfg = crate::config::scan_config_text("", &format!("model = \"{model}\"\n"));
        crate::lineage::resolve_reviewer_identity(&cfg, "openai", model, "", "codex", "")
    }

    const SOL: &str =
        "The 'gpt-6.1-sol' model is not supported when using Codex with a ChatGPT account.";

    #[test]
    fn a_model_unsupported_failure_is_recorded_shown_and_skipped() {
        let fp = "fp-openai";
        let h = endpoint_health(
            &[failed(fp, "gpt-6.1-sol", "2026-10-13T11:40:00+00:00", SOL)],
            fp,
            clock(),
        );
        // recorded against THAT model only
        assert_eq!(h.models_unsupported.len(), 1);
        assert_eq!(h.models_unsupported[0].model, "gpt-6.1-sol");

        // the verdict skips the entry, kind "model"
        let v = verdict_with_credential(
            &ident_for("gpt-6.1-sol"),
            Some(&h),
            CredentialResult::ok("logged in"),
            true,
        );
        assert_eq!(v.state, "unavailable");
        assert_eq!(v.kind, "model");
        assert_eq!(
            v.reason,
            format!("model not supported on this login: {SOL}")
        );

        // shown by `c3 providers` (the availability record's short carries the message)
        let rec = crate::availability::convert_to_availability_record(
            &crate::availability::AvailabilityInput {
                position: 1,
                provider: "openai",
                model: "gpt-6.1-sol",
                engine: "codex",
                group: 0,
                verdict: Some(&v),
                block: "",
                now_utc: clock(),
            },
        );
        assert_eq!(rec.state, "out");
        assert_eq!(rec.kind, "model");
        assert!(
            rec.short.starts_with("model not supported on this login:"),
            "{}",
            rec.short
        );
    }

    #[test]
    fn another_model_of_the_same_provider_stays_available() {
        let fp = "fp-openai";
        let h = endpoint_health(
            &[failed(fp, "gpt-6.1-sol", "2026-10-13T11:40:00+00:00", SOL)],
            fp,
            clock(),
        );
        // gpt-6-astra shares the endpoint but has no mark of its own
        let v = verdict_with_credential(
            &ident_for("gpt-6-astra"),
            Some(&h),
            CredentialResult::ok("logged in"),
            true,
        );
        assert_eq!(v.state, "available", "{}", v.reason);
    }

    #[test]
    fn a_later_usable_reply_from_the_model_clears_the_mark() {
        let fp = "fp-openai";
        let h = endpoint_health(
            &[
                failed(fp, "gpt-6.1-sol", "2026-10-13T11:40:00+00:00", SOL),
                usable(fp, "gpt-6.1-sol", "2026-10-13T11:50:00+00:00"),
            ],
            fp,
            clock(),
        );
        assert!(h.models_unsupported.is_empty());
        let v = verdict_with_credential(
            &ident_for("gpt-6.1-sol"),
            Some(&h),
            CredentialResult::ok("logged in"),
            true,
        );
        assert_eq!(v.state, "available", "{}", v.reason);
    }

    #[test]
    fn a_later_quota_failure_does_not_clear_the_model_mark() {
        // (Muse, review-2026-10-30) Per the retention table a model-unsupported mark is cleared
        // ONLY by a later usable reply from the same model - a later quota/transport failure of
        // that model must NOT drop it (the old "newest record decides" check did).
        // model-unsupported at 10:30, then a reset-less quota failure at 10:50 (out 60 min, so it
        // has expired by the 12:00 clock). The model mark must survive the quota failure so, once
        // the quota window passes, the model is still correctly out.
        let fp = "fp-openai";
        let quota_failed = json!({
            "n": 2,
            "when": "2026-10-13T10:50:00+00:00",
            "finished_at": "2026-10-13T10:50:00+00:00",
            "bridge_outcome": "failed: quota (usage limit reached)",
            "reviewer": {"provider": "openai", "model": "gpt-6.1-sol", "provider_fingerprint": fp},
            "provider_failure": {
                "class": "quota",
                "code": "rate_limit_exceeded",
                "message": "usage limit reached",
                "when": "2026-10-13T10:50:00+00:00",
                "retry_after": null
            }
        });
        let h = endpoint_health(
            &[
                failed(fp, "gpt-6.1-sol", "2026-10-13T10:30:00+00:00", SOL),
                quota_failed,
            ],
            fp,
            clock(),
        );
        // the mark survives the newer quota failure
        assert_eq!(h.models_unsupported.len(), 1, "{:?}", h.models_unsupported);
        assert_eq!(h.models_unsupported[0].model, "gpt-6.1-sol");
        // the quota failure has expired, so the model mark is what keeps the entry out.
        let v = verdict_with_credential(
            &ident_for("gpt-6.1-sol"),
            Some(&h),
            CredentialResult::ok("logged in"),
            true,
        );
        assert_eq!(v.state, "unavailable", "{}", v.reason);
        assert_eq!(v.kind, "model", "{}", v.reason);
    }

    #[test]
    fn the_mark_travels_through_the_machine_file() {
        // a machine record carrying the model folds into another repo's health on the right model
        // a recent `when`, so the machine file's retention keeps the record (the prune judges
        // against the real wall clock, not the fixed test clock)
        let now = Utc::now();
        let when = now.to_rfc3339();
        let mut rec = new_machine_health_record(
            "fp-openai",
            &format!("failed: capability ({SOL})"),
            Some(&MachineFailure {
                class: "capability".into(),
                kind: String::new(),
                when: when.clone(),
                retry_after: None,
                message: SOL.into(),
            }),
            "repoA",
        )
        .expect("a failure record");
        rec.model = "gpt-6.1-sol".into();
        assert_eq!(rec.model, "gpt-6.1-sol");

        let dir = std::env::temp_dir().join(format!(
            "c3-model-mark-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("codex-consult-health.json");
        let alive = |_: u32, _: &str| true;
        assert!(matches!(
            add_machine_health_endpoint(&path, &rec, &alive),
            HealthUpdate::Written
        ));
        let synth = machine_endpoint_consults(&path, "fp-openai");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(synth.len(), 1, "the record must survive the write/prune");
        assert_eq!(synth[0]["reviewer"]["model"].as_str(), Some("gpt-6.1-sol"));
        let h = endpoint_health(&synth, "fp-openai", now);
        assert_eq!(h.models_unsupported.len(), 1);
        assert_eq!(h.models_unsupported[0].model, "gpt-6.1-sol");
    }
}
