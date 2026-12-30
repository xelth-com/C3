//! Unit tests for the budget module: multiplier math, the kimi `/usages` parse, the snapshot
//! round-trip and the display cells.

use super::*;
use std::sync::Mutex;

/// Serialises the tests that read / write `CODEX_CONSULT_BUDGET_ROUTING` so one test's env does
/// not leak into another's multiplier.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn utc(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn period_of(name: &str) -> f64 {
    match name {
        "5h" => 5.0 * 3600.0,
        "week" | "wk" => 7.0 * 86_400.0,
        "month" | "mo" => 30.0 * 86_400.0,
        "day" | "daily" => 86_400.0,
        _ => 0.0,
    }
}

fn win(name: &str, used: f64, elapsed: f64, stale: bool) -> BudgetWindow {
    BudgetWindow {
        plan: "p".into(),
        name: name.into(),
        used_ratio: used,
        elapsed_ratio: elapsed,
        period_secs: period_of(name),
        resets_at: utc("2026-11-26T00:00:00Z"),
        source: "test".into(),
        observed_at: utc("2026-11-08T00:00:00Z"),
        stale,
        // The multiplier tests exercise the boost path, so the default helper window is fresh; the
        // age-floor tests build their own non-fresh windows.
        fresh: true,
        fetch_failure: String::new(),
    }
}

#[test]
fn multiplier_kimi_example_has_headroom() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    // Kimi: used .1425, elapsed .4 -> h = .8575 / .6 = 1.4292.
    let (m, gov) = budget_multiplier(&[win("month", 0.1425, 0.4, false)]);
    assert!((m - 1.4292).abs() < 1e-3, "m = {m}");
    assert_eq!(gov.as_deref(), Some("month"));
}

#[test]
fn multiplier_openai_full_5h_pulls_below_one() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    // 72% used, ~? elapsed: a nearly-spent 5h window with little time left -> below 1.
    let (m, gov) = budget_multiplier(&[win("5h", 0.72, 0.5, false)]);
    // h = .28 / .5 = .56
    assert!((m - 0.56).abs() < 1e-6, "m = {m}");
    assert_eq!(gov.as_deref(), Some("5h"));
}

#[test]
fn multiplier_clamps_to_bounds() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    // huge headroom (0 used, period almost gone) -> clamped to MAX
    let (hi, _) = budget_multiplier(&[win("month", 0.0, 0.99, false)]);
    assert_eq!(hi, ROUTING_BUDGET_MAX);
    // fully spent -> clamped to MIN
    let (lo, _) = budget_multiplier(&[win("month", 1.0, 0.1, false)]);
    assert_eq!(lo, ROUTING_BUDGET_MIN);
}

#[test]
fn multiplier_takes_the_most_constraining_window() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    let w = vec![
        win("month", 0.1425, 0.4, false), // h ~ 1.43
        win("5h", 0.9, 0.5, false),       // h = .1 / .5 = .2 -> clamp .25
    ];
    let (m, gov) = budget_multiplier(&w);
    assert_eq!(m, ROUTING_BUDGET_MIN);
    assert_eq!(gov.as_deref(), Some("5h"));
}

#[test]
fn stale_snapshot_does_not_drive_the_multiplier() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    let (m, gov) = budget_multiplier(&[win("month", 0.9, 0.1, true)]);
    assert_eq!(m, 1.0);
    assert_eq!(gov, None);
}

#[test]
fn env_off_pins_to_one() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::set_var("CODEX_CONSULT_BUDGET_ROUTING", "off");
    let (m, gov) = budget_multiplier(&[win("month", 0.1425, 0.4, false)]);
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    assert_eq!(m, 1.0);
    assert_eq!(gov, None);
}

/// The verified live kimi `/usages` response shape (brief fixture).
const KIMI_FIXTURE: &str = r#"{"limits":[{"window":{"duration":300,"timeUnit":"TIME_UNIT_MINUTE"},"detail":{"limit":"100","remaining":"100","resetTime":"2026-11-08T17:16:53.643321Z"}}],"usages":{"limit_5h":{"used_ratio":0,"reset_time":"2026-11-08T17:16:53Z"},"limit_month_total":{"used_ratio":0.1425,"reset_time":"2026-11-26T00:00:00Z"},"limit_month_code":{"used_ratio":0.1425,"reset_time":"2026-11-26T00:00:00Z"}}}"#;

#[test]
fn kimi_parse_yields_5h_and_month() {
    let now = utc("2026-11-08T12:00:00Z");
    let w = parse_kimi(KIMI_FIXTURE, "kimi", now, now);
    assert_eq!(w.len(), 2);
    let five = &w[0];
    assert_eq!(five.name, "5h");
    assert_eq!(five.used_ratio, 0.0);
    assert_eq!(five.source, "kimi-usages");
    let month = &w[1];
    assert_eq!(month.name, "month");
    assert!((month.used_ratio - 0.1425).abs() < 1e-9);
    // period = Nov 26 minus one calendar month = Oct 26 -> 31 days; remain Nov 26 - Nov 8 12:00
    // = 17.5 d. elapsed = 1 - 17.5/31 = 0.4355
    assert!(
        (month.elapsed_ratio - 0.4355).abs() < 0.005,
        "elapsed = {}",
        month.elapsed_ratio
    );
}

#[test]
fn kimi_bad_body_yields_nothing() {
    let now = utc("2026-11-08T12:00:00Z");
    assert!(parse_kimi("not json", "kimi", now, now).is_empty());
    assert!(parse_kimi("{}", "kimi", now, now).is_empty());
}

/// The verified live z.ai `quota/limit` response shape (nothing secret). The `TIME_LIMIT` item is a
/// monthly MCP-tools allowance (ignored); the `TOKENS_LIMIT` item is the 5-hour model-token window.
const ZAI_FIXTURE: &str = r#"{"code":200,"msg":"Operation successful","data":{"limits":[{"type":"TIME_LIMIT","unit":5,"number":1,"usage":100,"currentValue":2,"remaining":98,"percentage":2,"nextResetTime":1795471745995,"usageDetails":[{"modelCode":"search-prime","usage":1},{"modelCode":"web-reader","usage":1},{"modelCode":"zread","usage":0}]},{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":1,"nextResetTime":1794757032954}],"level":"lite"},"success":true}"#;

#[test]
fn zai_parse_yields_only_the_tokens_5h_window() {
    let resets = epoch_ms(1_794_757_032_954).unwrap();
    let now = resets - chrono::Duration::hours(1);
    let w = parse_zai(ZAI_FIXTURE, "zai", now, now);
    // only TOKENS_LIMIT becomes a window; TIME_LIMIT (the MCP-tools allowance) is ignored.
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].name, "5h");
    assert!((w[0].used_ratio - 0.01).abs() < 1e-9);
    assert_eq!(w[0].source, "zai-quota");
    assert_eq!(w[0].resets_at, resets);
    // period 5h, remain 1h -> elapsed = 1 - 1/5 = 0.8
    assert!(
        (w[0].elapsed_ratio - 0.8).abs() < 1e-6,
        "{}",
        w[0].elapsed_ratio
    );
}

#[test]
fn zai_bad_body_yields_nothing() {
    let now = utc("2026-11-08T12:00:00Z");
    assert!(parse_zai("not json", "zai", now, now).is_empty());
    assert!(parse_zai("{}", "zai", now, now).is_empty());
    // no TOKENS_LIMIT item -> nothing.
    assert!(parse_zai(
        r#"{"data":{"limits":[{"type":"TIME_LIMIT","percentage":2,"nextResetTime":1795471745995}]}}"#,
        "zai",
        now,
        now
    )
    .is_empty());
}

/// The verified live `muse usage --json` shape with a populated allowance.
const MUSE_FIXTURE: &str = r#"{"schemaVersion":1,"allowance":{"tier":"Muse Code Everyday Usage","window":{"usedPercent":0,"resetsAtMs":1794757194000},"weekly":{"usedPercent":8,"resetsAtMs":1794787200000},"asOfMs":1794739221336,"source":"mint"},"reason":null,"hint":null}"#;
/// The `muse usage --json` shape before the first use in a window (no usage data).
const MUSE_NODATA: &str = r#"{"schemaVersion":1,"allowance":null,"reason":"server_sent_no_usage","hint":"the server sent no usage data for this subscription; this can happen before your first use in a new window"}"#;

#[test]
fn muse_parse_yields_5h_and_weekly() {
    let now = epoch_ms(1_794_757_194_000).unwrap() - chrono::Duration::hours(1);
    let w = parse_muse(MUSE_FIXTURE, "meta", now, now);
    assert_eq!(w.len(), 2, "{w:?}");
    assert_eq!(w[0].name, "5h");
    assert_eq!(w[0].used_ratio, 0.0);
    assert_eq!(w[0].source, "muse-usage");
    // period 5h, remain 1h -> elapsed 0.8
    assert!(
        (w[0].elapsed_ratio - 0.8).abs() < 1e-6,
        "{}",
        w[0].elapsed_ratio
    );
    assert_eq!(w[1].name, "week");
    assert!((w[1].used_ratio - 0.08).abs() < 1e-9);
    assert_eq!(w[1].source, "muse-usage");
}

#[test]
fn muse_no_usage_data_yields_nothing() {
    // a null allowance (before the first use in a window) yields no windows, so a snapshot still
    // applies.
    let now = utc("2026-11-08T12:00:00Z");
    assert!(parse_muse(MUSE_NODATA, "meta", now, now).is_empty());
    assert!(parse_muse("not json", "meta", now, now).is_empty());
    assert!(parse_muse("{}", "meta", now, now).is_empty());
}

#[test]
fn snapshot_round_trip() {
    let resets = utc("2026-11-26T00:00:00Z");
    let observed = utc("2026-11-08T00:00:00Z");
    let now = utc("2026-11-09T00:00:00Z");
    let v = snapshot_json("month", 0.42, resets, observed, Some(30));
    let w = window_from_snapshot("kimi", &v, now).unwrap();
    assert_eq!(w.name, "month");
    assert!((w.used_ratio - 0.42).abs() < 1e-9);
    assert_eq!(w.resets_at, resets);
    assert_eq!(w.source, "snapshot");
    assert!(!w.stale);
    // period 30 days, remain Nov 26 - Nov 9 = 17 days -> elapsed = 1 - 17/30 = 0.433
    assert!(
        (w.elapsed_ratio - 0.4333).abs() < 0.01,
        "elapsed = {}",
        w.elapsed_ratio
    );
}

#[test]
fn snapshot_older_than_stale_days_is_stale() {
    let resets = utc("2026-11-26T00:00:00Z");
    let observed = utc("2026-10-20T00:00:00Z"); // 20 days before `now`
    let now = utc("2026-11-09T00:00:00Z");
    let v = snapshot_json("month", 0.42, resets, observed, Some(30));
    let w = window_from_snapshot("kimi", &v, now).unwrap();
    assert!(w.stale);
    // a stale window contributes no multiplier
    assert_eq!(budget_multiplier(&[w]).0, 1.0);
}

#[test]
fn explain_cell_shows_used_over_elapsed() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    let w = vec![win("month", 0.14, 0.40, false)];
    let (_m, gov) = budget_multiplier(&w);
    assert_eq!(explain_budget_cell(&w, &gov), "month 14%/40%");
    assert_eq!(explain_budget_cell(&[], &None), "-");
}

#[test]
fn providers_cell_openai_and_snapshot_styles() {
    let now = utc("2026-11-08T12:00:00Z");
    // month snapshot, seen 3 days ago
    let mut w = win("month", 0.14, 0.40, false);
    w.source = "snapshot".into();
    w.observed_at = utc("2026-11-05T12:00:00Z");
    w.resets_at = utc("2026-11-26T00:00:00Z");
    let cell = providers_quota_cell(&[w], now);
    assert!(cell.starts_with("mo 14% until "), "cell = {cell}");
    assert!(cell.contains("(seen 3d ago)"), "cell = {cell}");
}

#[test]
fn effective_multiplier_never_boosts_a_below_neutral_lineage() {
    let neutral = 1.125;
    // below neutral + idle plan -> no boost
    assert_eq!(effective_multiplier(0.95, neutral, 2.0), 1.0);
    // below neutral + hot plan -> the penalty still applies
    assert_eq!(effective_multiplier(0.95, neutral, 0.5), 0.5);
    // at / above neutral -> the plan multiplier as is
    assert_eq!(effective_multiplier(1.125, neutral, 1.45), 1.45);
    assert_eq!(effective_multiplier(1.9, neutral, 0.4), 0.4);
}

#[test]
fn an_idle_plan_at_most_doubles() {
    assert_eq!(ROUTING_BUDGET_MAX, 2.0);
}

#[test]
fn a_snapshot_whose_window_already_reset_is_stale() {
    let now = Utc::now();
    let v = serde_json::json!({
        "window": "week", "used_ratio": 0.03,
        "resets_at": (now - chrono::Duration::hours(2)).to_rfc3339(),
        "observed_at": (now - chrono::Duration::days(1)).to_rfc3339(),
        "period_days": 7
    });
    let w = window_from_snapshot("supergrok", &v, now).expect("window");
    assert!(
        w.stale,
        "a rolled-over snapshot must not drive the multiplier"
    );
    assert_eq!(budget_multiplier(std::slice::from_ref(&w)).0, 1.0);
    assert!(providers_quota_cell(&[w], now).contains("window reset since - refresh"));
}

#[test]
fn openai_fallback_windows_keep_future_and_show_their_age() {
    let now = utc("2026-11-15T12:00:00Z");
    // A recorded quota whose weekly window reset is still ahead and whose 5h window already reset.
    let quota = serde_json::json!({
        "primary":   {"used_percent": 60, "window_minutes": 300,   "resets_at": "2026-11-15T10:00:00Z"},
        "secondary": {"used_percent": 97, "window_minutes": 10080, "resets_at": "2026-11-20T00:00:00Z"},
    });
    let observed = utc("2026-11-13T00:00:00Z"); // 2 days before `now`
    let w = windows_from_quota("", &quota, observed, "codex-recorded", now);
    assert_eq!(w.len(), 2);
    // keep_future drops the 5h window (reset in the past), keeps the weekly one.
    let kept = keep_future(w, now);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].name, "wk");
    assert!((kept[0].used_ratio - 0.97).abs() < 1e-9);
    assert!(kept[0].is_long());
    // The display names the real observation age.
    let cell = providers_quota_cell(&kept, now);
    assert!(cell.contains("(seen 2d ago)"), "cell = {cell}");
    // The fallback window drives the multiplier (not stale) and a 15% reserve holds on it
    // (97% used at ~71% of the week).
    assert!(reserve_hold(&kept, 15, now).is_some());
}

#[test]
fn parse_when_accepts_dates_instants_and_minute_precision() {
    // A bare date is taken as midnight UTC.
    assert_eq!(
        parse_when("2026-11-26").unwrap().with_timezone(&Utc),
        utc("2026-11-26T00:00:00Z")
    );
    // A full RFC 3339 instant (the already-accepted form) still works.
    assert_eq!(
        parse_when("2026-11-16T15:18:00Z")
            .unwrap()
            .with_timezone(&Utc),
        utc("2026-11-16T15:18:00Z")
    );
    // The `--help` example `2026-11-26T00:00Z` (no seconds) is now accepted.
    assert_eq!(
        parse_when("2026-11-26T00:00Z").unwrap().with_timezone(&Utc),
        utc("2026-11-26T00:00:00Z")
    );
    // A minute-precision UTC instant.
    assert_eq!(
        parse_when("2026-11-16T15:18Z").unwrap().with_timezone(&Utc),
        utc("2026-11-16T15:18:00Z")
    );
    // A minute-precision instant with an explicit offset.
    assert_eq!(
        parse_when("2026-11-16T15:18+02:00")
            .unwrap()
            .with_timezone(&Utc),
        utc("2026-11-16T13:18:00Z")
    );
    // Garbage is still rejected.
    assert!(parse_when("not-a-date").is_none());
    assert!(parse_when("2026-11-16T15Z").is_none());
}

// ------------------------------------------------------------------ reserve hold (0.2.4)

/// A long (weekly) window with explicit used / elapsed, reset still ahead of `HOLD_NOW`.
fn long_win(name: &str, used: f64, elapsed: f64) -> BudgetWindow {
    let mut w = win(name, used, elapsed, false);
    w.resets_at = utc("2026-11-26T00:00:00Z"); // ahead of HOLD_NOW below
    w
}

const HOLD_NOW_STR: &str = "2026-11-20T00:00:00Z";
fn hold_now() -> DateTime<Utc> {
    utc(HOLD_NOW_STR)
}

#[test]
fn reserve_hold_corners_for_15_percent() {
    let now = hold_now();
    let n = 15;
    // start of the week: 0% used, 0% elapsed -> min(15, 85) = 15; 0 < 15 -> not held.
    assert!(reserve_hold(&[long_win("week", 0.0, 0.0)], n, now).is_none());
    // mid-week on pace: 50% used at 50% elapsed -> min(65, 85) = 65; 50 < 65 -> not held.
    assert!(reserve_hold(&[long_win("week", 0.50, 0.50)], n, now).is_none());
    // mid-week ahead: 70% used at 50% elapsed -> 70 >= 65 -> HELD.
    assert!(reserve_hold(&[long_win("week", 0.70, 0.50)], n, now).is_some());
    // the last N%: 86% used near the end (90% elapsed) -> min(105, 85) = 85; 86 >= 85 -> HELD.
    assert!(reserve_hold(&[long_win("week", 0.86, 0.90)], n, now).is_some());
    // just under the reserve line at the end: 84% used -> 84 < 85 -> not held.
    assert!(reserve_hold(&[long_win("week", 0.84, 0.90)], n, now).is_none());
}

#[test]
fn reserve_hold_ignores_short_windows_and_missing_data() {
    let now = hold_now();
    // a 5-hour window, nearly spent, is exempt (not long).
    assert!(reserve_hold(&[long_win("5h", 0.99, 0.10)], 15, now).is_none());
    // no data at all -> not held.
    assert!(reserve_hold(&[], 15, now).is_none());
    // reserve 0 is never a hold.
    assert!(reserve_hold(&[long_win("week", 0.99, 0.10)], 0, now).is_none());
}

#[test]
fn reserve_hold_ignores_stale_and_already_reset_windows() {
    let now = hold_now();
    // a stale window is not a live fact -> not held even though it is over the line.
    let mut stale = long_win("week", 0.95, 0.10);
    stale.stale = true;
    assert!(reserve_hold(&[stale], 15, now).is_none());
    // a window whose reset already passed carries no info for the new period -> ignored.
    let mut past = long_win("week", 0.95, 0.10);
    past.resets_at = now - chrono::Duration::hours(2);
    assert!(reserve_hold(&[past], 15, now).is_none());
}

#[test]
fn reserve_hold_note_reads_naturally() {
    let w = long_win("wk", 0.97, 0.55);
    assert_eq!(
        reserve_hold_note(&w, 15, hold_now()),
        "weekly window 97% used at 55% of the week, reserve 15%"
    );
    let mut mo = long_win("mo", 0.80, 0.40);
    mo.name = "mo".into();
    assert_eq!(
        reserve_hold_note(&mo, 20, hold_now()),
        "monthly window 80% used at 40% of the month, reserve 20%"
    );
}

// ------------------------------------------------------------------ observation age (F06-4/F07-1)

/// A long (weekly) window observed `days` ago (not fresh unless `days == 0`), reset still ahead.
fn aged_win(name: &str, used: f64, elapsed: f64, days: i64, now: DateTime<Utc>) -> BudgetWindow {
    let observed = now - chrono::Duration::days(days);
    BudgetWindow {
        plan: "p".into(),
        name: name.into(),
        used_ratio: used,
        elapsed_ratio: elapsed,
        period_secs: period_of(name),
        resets_at: now + chrono::Duration::days(1),
        source: "codex-rollout-8d".into(),
        observed_at: observed,
        stale: false,
        fresh: observed_fresh(observed, now),
        fetch_failure: String::new(),
    }
}

#[test]
fn an_old_high_reading_still_holds_and_names_its_age() {
    let now = hold_now();
    // A 6-day-old 97% weekly reading, reset ahead: it is NOT stale, so it still holds a 15% reserve
    // (usage can only have grown), and the note names the age because the reading is not fresh.
    let w = aged_win("week", 0.97, 0.20, 6, now);
    assert!(!w.fresh);
    let held = reserve_hold(std::slice::from_ref(&w), 15, now);
    assert!(held.is_some(), "a stale-but-high old reading must hold");
    let note = reserve_hold_note(held.unwrap(), 15, now);
    assert!(note.contains("(seen 6d ago)"), "note = {note}");
}

#[test]
fn an_old_low_reading_neither_holds_nor_boosts() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    let now = hold_now();
    // A 6-day-old 20% reading early in the window: not held (20 < min(60+15, 85)=75), and although a
    // fresh reading this idle would boost (h = .8/.4 = 2.0), the OLD reading is a floor - no boost.
    let w = aged_win("week", 0.20, 0.60, 6, now);
    assert!(reserve_hold(std::slice::from_ref(&w), 15, now).is_none());
    let (m, _gov) = budget_multiplier(std::slice::from_ref(&w));
    assert!(m <= 1.0, "an old reading must never boost (got {m})");
    // The same reading seen just now DOES boost.
    let fresh = aged_win("week", 0.20, 0.60, 0, now);
    assert!(fresh.fresh);
    assert!(budget_multiplier(&[fresh]).0 > 1.0);
}

#[test]
fn a_merged_old_weekly_window_keeps_its_own_age_not_the_aggregate() {
    // (R5) A recent primary (5h) observed just now is merged with an OLD weekly (secondary) observed
    // 6 days ago. The aggregate observed_at is "now" (the newest), but each window must keep ITS OWN
    // age: the weekly window is NOT fresh, so an idle old weekly reading cannot raise a routing
    // weight above 1. Before the fix every window inherited the aggregate time and the stale weekly
    // reading looked fresh and boosted.
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("CODEX_CONSULT_BUDGET_ROUTING");
    let now = utc("2026-11-15T12:00:00Z");
    let quota = serde_json::json!({
        "primary": {"used_percent": 10, "window_minutes": 300, "resets_at": "2026-11-15T16:00:00Z"},
        "secondary": {"used_percent": 20, "window_minutes": 10080, "resets_at": "2026-11-18T00:00:00Z"},
        "observed_at": "2026-11-15T12:00:00Z",
        "primary_observed_at": "2026-11-15T11:59:00Z",
        "secondary_observed_at": "2026-11-09T12:00:00Z"
    });
    let w = windows_from_quota("", &quota, now, "codex-rollout", now);
    let weekly = w
        .iter()
        .find(|x| x.period_secs > 100_000.0)
        .expect("the weekly window is present");
    assert!(
        !weekly.fresh,
        "the old weekly window is not fresh despite a recent primary"
    );
    let (m, _gov) = budget_multiplier(std::slice::from_ref(weekly));
    assert!(m <= 1.0, "an old weekly reading must never boost (got {m})");
    // the 5h primary window DID keep its own recent instant and is fresh.
    let primary = w
        .iter()
        .find(|x| x.period_secs < 100_000.0)
        .expect("the primary window is present");
    assert!(primary.fresh, "the recent primary window is fresh");
}

#[test]
fn a_future_dated_observation_is_ignored() {
    let now = hold_now();
    // Beyond a few minutes of clock skew in the future: not fresh, and not accepted as a reading.
    assert!(!observed_fresh(now + chrono::Duration::minutes(10), now));
    assert!(!observed_not_future(
        now + chrono::Duration::minutes(10),
        now
    ));
    // Within skew and within the hour: fresh and accepted.
    assert!(observed_fresh(now - chrono::Duration::minutes(30), now));
    assert!(observed_not_future(now + chrono::Duration::minutes(2), now));
    // Over an hour old: a valid (floor) reading but not fresh.
    assert!(!observed_fresh(now - chrono::Duration::hours(2), now));
    assert!(observed_not_future(now - chrono::Duration::hours(2), now));
}

#[test]
fn a_two_day_rollout_window_past_its_reset_is_dropped_by_keep_future() {
    // (F06-4 a) windows_from_quota keeps a past-reset window; keep_future drops it, so openai_windows
    // falls through to the next source instead of returning a dead period's figure.
    let now = utc("2026-11-15T12:00:00Z");
    let quota = serde_json::json!({
        "primary": {"used_percent": 80, "window_minutes": 10080, "resets_at": "2026-11-14T00:00:00Z"},
    });
    let w = windows_from_quota(
        "",
        &quota,
        now - chrono::Duration::days(1),
        "codex-rollout",
        now,
    );
    assert_eq!(w.len(), 1, "the window is parsed");
    assert!(
        keep_future(w, now).is_empty(),
        "but dropped once its reset is in the past"
    );
}

#[test]
fn cache_path_is_keyed_by_source_and_plan() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("c3-budget-cachekey-test");
    std::env::set_var("CODEX_HOME", &dir);
    let kimi = cache_path("kimi", "shared").expect("home set");
    let zai = cache_path("zai", "shared").expect("home set");
    let muse = cache_path("muse", "shared").expect("home set");
    // Two sources on ONE plan slug get distinct cache files, so neither reads the other's body.
    assert_ne!(kimi, zai);
    assert_ne!(kimi, muse);
    assert_ne!(zai, muse);
    assert!(kimi.to_string_lossy().contains("kimi"));
    assert!(kimi.to_string_lossy().contains("shared"));
    std::env::remove_var("CODEX_HOME");
}

#[test]
fn a_past_reset_live_window_is_dropped() {
    // A live reading whose window has already reset carries no info for the new period: drop it, so
    // a snapshot or "no data" applies instead of a pre-reset usage figure driving the multiplier.
    // kimi: 5h reset 2026-11-08T17:16:53Z and month reset 2026-11-26; `now` after both -> no windows.
    let now = utc("2026-11-27T00:00:00Z");
    assert!(
        parse_kimi(KIMI_FIXTURE, "kimi", now, now).is_empty(),
        "kimi past reset"
    );
    // zai: TOKENS_LIMIT nextResetTime 1794757032954 ms, now one hour later -> no windows.
    let zai_resets = epoch_ms(1_794_757_032_954).unwrap();
    assert!(
        parse_zai(
            ZAI_FIXTURE,
            "zai",
            zai_resets + chrono::Duration::hours(1),
            zai_resets + chrono::Duration::hours(1)
        )
        .is_empty(),
        "zai past reset"
    );
    // muse: 5h resetsAtMs 1794757194000 past, weekly resetsAtMs 1794787200000 still future.
    let muse_5h = epoch_ms(1_794_757_194_000).unwrap();
    let w = parse_muse(
        MUSE_FIXTURE,
        "meta",
        muse_5h + chrono::Duration::hours(1),
        muse_5h + chrono::Duration::hours(1),
    );
    assert_eq!(
        w.len(),
        1,
        "only the still-open weekly window survives: {w:?}"
    );
    assert_eq!(w[0].name, "week");
}

const AGY_FIXTURE: &str = "\
Gemini Models\tWeekly Limit Remaining\t98%\t2026-12-13T18:00:55Z
Gemini Models\tFive Hour Limit Remaining\t98%\t2026-12-06T23:00:55Z
Claude and GPT models\tWeekly Limit Remaining\t100%\t1970-01-01T00:00:00Z
Claude and GPT models\tFive Hour Limit Remaining\t100%\t1970-01-01T00:00:00Z
";

#[test]
fn agy_usage_parses_groups_epoch_zero_and_malformed_lines() {
    let now = utc("2026-12-06T18:15:00Z");
    let with_noise = format!(
        "{AGY_FIXTURE}\n\
         Gemini Models\tBad Column\n\
         Gemini Models\tUnknown Window\t50%\t2026-12-10T00:00:00Z\n\
         Gemini Models\tFive Hour Limit Remaining\tnotpct\t2026-12-06T23:00:55Z\n\
         Gemini Models\tFive Hour Limit Remaining\t120%\t2026-12-06T23:00:55Z\n\
         Gemini Models\tFive Hour Limit Remaining\t50%\tbad-date\n"
    );

    // Gemini group: 5h sorted before week, remaining 98% -> used 2%.
    let gw = parse_agy(&with_noise, "", "Gemini Models", now, now);
    assert_eq!(gw.len(), 2);
    assert_eq!(gw[0].name, "5h");
    assert_eq!(gw[1].name, "week");
    assert_eq!(gw[0].source, "agy-usage");
    assert!((gw[0].used_ratio - 0.02).abs() < 1e-9);
    assert!((gw[1].used_ratio - 0.02).abs() < 1e-9);
    assert!(gw[0].fresh && gw[1].fresh);

    // Claude/GPT group: 1970-01-01T00:00:00Z means unstarted -> 0% used, 0 elapsed, no "Jan 1".
    let cw = parse_agy(&with_noise, "", "Claude and GPT models", now, now);
    assert_eq!(cw.len(), 2);
    assert_eq!(cw[0].name, "5h");
    assert_eq!(cw[1].name, "week");
    assert_eq!(cw[0].used_ratio, 0.0);
    assert_eq!(cw[0].elapsed_ratio, 0.0);
    assert_eq!(cw[1].used_ratio, 0.0);
    assert_eq!(cw[1].elapsed_ratio, 0.0);
    let cell = providers_quota_cell(&cw, now);
    assert_eq!(cell, "5h 0%; wk 0%");
    assert!(!cell.contains("Jan"));
    assert!(reserve_hold(&cw, 15, now).is_none());
}

#[test]
fn agy_entries_without_plan_share_budget_key_by_group() {
    let e1 = RosterEntry {
        provider: "gemini".into(),
        engine: "agy".into(),
        model: "gemini-4-carbon-high".into(),
        ..Default::default()
    };
    let e2 = RosterEntry {
        model: "gemini-4-neon-high".into(),
        ..e1.clone()
    };
    let e3 = RosterEntry {
        model: "gemini-4-hydrogen-high".into(),
        ..e1.clone()
    };
    let e_claude = RosterEntry {
        model: "claude-opus-5-5-high".into(),
        ..e1.clone()
    };

    assert_eq!(budget_key(&e1), "agy-gemini");
    assert_eq!(budget_key(&e2), "agy-gemini");
    assert_eq!(budget_key(&e3), "agy-gemini");
    assert_eq!(budget_key(&e_claude), "agy-claude-gpt");
}

#[test]
fn agy_entries_with_shared_plan_keep_separate_model_groups() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("c3-budget-agy-shared-plan");
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CODEX_HOME", &dir);
    std::env::remove_var("AGY_ACCOUNT");

    let e_gem = RosterEntry {
        provider: "agy".into(),
        engine: "agy".into(),
        model: "gemini-4-hydrogen-high".into(),
        plan: "antigravity".into(),
        ..Default::default()
    };
    let e_claude = RosterEntry {
        provider: "agy".into(),
        engine: "agy".into(),
        model: "claude-opus-5-5-high".into(),
        plan: "antigravity".into(),
        ..Default::default()
    };
    assert_eq!(budget_key(&e_gem), "antigravity:gemini");
    assert_eq!(budget_key(&e_claude), "antigravity:claude-gpt");

    let now = utc("2026-12-06T18:15:00Z");
    let cache = cache_path("agy", &agy_cache_plan("antigravity")).unwrap();
    write_cache(Some(&cache), now, AGY_FIXTURE);

    let roster = c3_core::roster::Roster {
        entries: vec![e_gem.clone(), e_claude.clone()],
        ..Default::default()
    };
    let gem_w = entry_windows(&roster, &e_gem, now, false);
    assert_eq!(gem_w.len(), 2);
    assert!((gem_w[0].used_ratio - 0.02).abs() < 1e-9);

    let claude_w = entry_windows(&roster, &e_claude, now, false);
    assert_eq!(claude_w.len(), 2);
    assert_eq!(claude_w[0].used_ratio, 0.0);
    assert_eq!(providers_quota_cell(&claude_w, now), "5h 0%; wk 0%");

    std::env::remove_var("CODEX_HOME");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn agy_cache_plan_isolates_accounts_and_runs_launcher() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join("c3-budget-agy-exec");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("CODEX_HOME", &dir);

    std::env::set_var("AGY_ACCOUNT", "work");
    let p_work = cache_path("agy", &agy_cache_plan("")).unwrap();
    std::env::set_var("AGY_ACCOUNT", "personal");
    let p_personal = cache_path("agy", &agy_cache_plan("")).unwrap();
    assert_ne!(p_work, p_personal);

    // Execute agy_get() / agy_windows() end-to-end against a fake agy launcher.
    #[cfg(windows)]
    let launcher = {
        let p = dir.join("fake-agy.cmd");
        std::fs::write(
            &p,
            "@echo off\r\n\
             if \"%1\"==\"usage\" (\r\n\
               echo Gemini Models\tWeekly Limit Remaining\t98%%\t2026-12-13T18:00:55Z\r\n\
               echo Gemini Models\tFive Hour Limit Remaining\t98%%\t2026-12-06T23:00:55Z\r\n\
               exit /b 0\r\n\
             )\r\n\
             exit /b 1\r\n",
        )
        .unwrap();
        p
    };
    #[cfg(not(windows))]
    let launcher = {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("fake-agy.sh");
        std::fs::write(
            &p,
            "#!/bin/sh\n\
             if [ \"$1\" = \"usage\" ]; then\n\
               printf 'Gemini Models\\tWeekly Limit Remaining\\t98%%\\t2026-12-13T18:00:55Z\\n'\n\
               printf 'Gemini Models\\tFive Hour Limit Remaining\\t98%%\\t2026-12-06T23:00:55Z\\n'\n\
               exit 0\n\
             fi\n\
             exit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };

    std::env::set_var("CODEX_CONSULT_AGY_EXE", &launcher);
    let now = utc("2026-12-06T18:15:00Z");
    let entry = RosterEntry {
        provider: "gemini".into(),
        engine: "agy".into(),
        model: "gemini-4-hydrogen-high".into(),
        ..Default::default()
    };
    TEST_FETCH.with(|c| c.set(true));
    let live = agy_windows("", std::slice::from_ref(&entry), now, true).windows;
    TEST_FETCH.with(|c| c.set(false));
    assert_eq!(live.len(), 2);
    assert_eq!(live[0].source, "agy-usage");
    assert!(p_personal.is_file(), "cache file should be populated");

    // Cache hit with network == false even after removing the launcher override.
    std::env::remove_var("CODEX_CONSULT_AGY_EXE");
    let cached = agy_windows("", &[entry], now, false).windows;
    assert_eq!(cached.len(), 2);

    std::env::remove_var("AGY_ACCOUNT");
    std::env::remove_var("CODEX_HOME");
    let _ = std::fs::remove_dir_all(&dir);
}

fn grok_credits_line(percent: &str, kind: &str, end: &str, ts: &str) -> String {
    format!(
        r#"{{"msg":"billing: fetched credits config","ts":"{ts}","ctx":{{"config":{{"creditUsagePercent":{percent},"currentPeriod":{{"type":"{kind}","end":"{end}"}}}}}}}}"#
    )
}

#[test]
fn grok_log_keeps_the_last_open_weekly_reading() {
    let now = utc("2026-12-07T12:00:00Z");
    let open_end = "2026-12-14T00:00:00Z";
    let ended = "2026-12-01T00:00:00Z";
    let body = [
        grok_credits_line(
            "10",
            "USAGE_PERIOD_TYPE_WEEKLY",
            open_end,
            "2026-12-07T10:00:00Z",
        ),
        grok_credits_line(
            "80",
            "USAGE_PERIOD_TYPE_MONTHLY",
            open_end,
            "2026-12-07T11:00:00Z",
        ),
        grok_credits_line(
            "40",
            "USAGE_PERIOD_TYPE_WEEKLY",
            ended,
            "2026-12-07T11:30:00Z",
        ),
        grok_credits_line(
            "150",
            "USAGE_PERIOD_TYPE_WEEKLY",
            open_end,
            "2026-12-07T11:40:00Z",
        ),
        grok_credits_line(
            "25.5",
            "USAGE_PERIOD_TYPE_WEEKLY",
            open_end,
            "2026-12-07T11:50:00Z",
        ),
        r#"{"msg":"something else"}"#.to_string(),
    ]
    .join("\n");
    let windows = windows_from_grok_log(&body, "xai", now);
    assert_eq!(windows.len(), 1);
    let w = &windows[0];
    assert_eq!(w.source, "grok-log");
    assert_eq!(w.name, "week");
    assert_eq!(w.plan, "xai");
    assert!((w.used_ratio - 0.255).abs() < 1e-9);
    assert_eq!(w.period_secs, 7.0 * 86_400.0);
    assert!(w.fresh);
    assert!(!w.stale);
    assert!(w.resets_at > now);
    // An ended period after the open one is skipped, so the earlier open reading remains.
    let ended_last = format!(
        "{}\n{}",
        grok_credits_line(
            "25.5",
            "USAGE_PERIOD_TYPE_WEEKLY",
            open_end,
            "2026-12-07T11:50:00Z"
        ),
        grok_credits_line(
            "90",
            "USAGE_PERIOD_TYPE_WEEKLY",
            ended,
            "2026-12-07T11:55:00Z"
        ),
    );
    let older = windows_from_grok_log(&ended_last, "xai", now);
    assert_eq!(older.len(), 1);
    assert!((older[0].used_ratio - 0.255).abs() < 1e-9);
    assert!(windows_from_grok_log("", "xai", now).is_empty());
    assert!(windows_from_grok_log(
        &grok_credits_line(
            "-1",
            "USAGE_PERIOD_TYPE_WEEKLY",
            open_end,
            "2026-12-07T11:50:00Z"
        ),
        "xai",
        now
    )
    .is_empty());
    // Overage on the newest open line is clamped to full, so it wins over an older lower reading.
    let over = [
        grok_credits_line(
            "10",
            "USAGE_PERIOD_TYPE_WEEKLY",
            open_end,
            "2026-12-07T10:00:00Z",
        ),
        grok_credits_line(
            "150",
            "USAGE_PERIOD_TYPE_WEEKLY",
            open_end,
            "2026-12-07T11:50:00Z",
        ),
    ]
    .join("\n");
    let over_w = windows_from_grok_log(&over, "xai", now);
    assert_eq!(over_w.len(), 1);
    assert!((over_w[0].used_ratio - 1.0).abs() < 1e-9);
}

#[test]
fn grok_log_windows_at_reads_a_temp_file_and_not_other_engines() {
    let _guard = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!(
        "c3-grok-log-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(dir.join("logs")).unwrap();
    let path = dir.join("logs").join("unified.jsonl");
    let now = utc("2026-12-07T12:00:00Z");
    std::fs::write(
        &path,
        grok_credits_line(
            "12",
            "USAGE_PERIOD_TYPE_WEEKLY",
            "2026-12-14T00:00:00Z",
            "2026-12-07T11:00:00Z",
        ),
    )
    .unwrap();
    let from_file = grok_log_windows_at(&path, "xai", now);
    assert_eq!(from_file.len(), 1);
    assert_eq!(from_file[0].source, "grok-log");
    assert!((from_file[0].used_ratio - 0.12).abs() < 1e-9);

    let prev = std::env::var("GROK_HOME").ok();
    std::env::set_var("GROK_HOME", &dir);
    let grok = RosterEntry {
        provider: "xai".into(),
        engine: "grok".into(),
        model: "grok".into(),
        plan: "xai".into(),
        ..Default::default()
    };
    let seated = plan_windows("xai", &[grok], now, false);
    assert_eq!(seated.len(), 1);
    assert_eq!(seated[0].source, "grok-log");
    let other = RosterEntry {
        provider: "otherlab".into(),
        engine: "claude".into(),
        model: "other".into(),
        plan: "other".into(),
        ..Default::default()
    };
    let untouched = plan_windows("other", &[other], now, false);
    assert!(untouched.iter().all(|w| w.source != "grok-log"));
    match prev {
        Some(v) => std::env::set_var("GROK_HOME", v),
        None => std::env::remove_var("GROK_HOME"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn grok_log_tail_keeps_the_window_when_the_cut_splits_utf8() {
    let now = utc("2026-12-07T12:00:00Z");
    let billing = grok_credits_line(
        "25.5",
        "USAGE_PERIOD_TYPE_WEEKLY",
        "2026-12-14T00:00:00Z",
        "2026-12-07T11:00:00Z",
    );
    let tail = 1024 * 1024;
    let mut after = Vec::new();
    after.extend_from_slice(b"\n{\"bad\":");
    after.push(0xFF);
    after.extend_from_slice(b"}\n");
    after.extend_from_slice(billing.as_bytes());
    after.push(b'\n');
    let fill = tail - 1 - after.len();
    assert!(fill > 0, "tail fixture must leave room for the cut byte");
    let mut bytes = Vec::with_capacity(tail + 1);
    bytes.push(0xD1);
    bytes.push(0x8F);
    bytes.extend(std::iter::repeat_n(b'x', fill));
    bytes.extend_from_slice(&after);
    assert_eq!(bytes.len(), tail + 1);
    let start = bytes.len() - tail;
    assert_eq!(
        bytes[start], 0x8F,
        "the 1 MiB cut must land on a continuation byte"
    );

    let dir = std::env::temp_dir().join(format!(
        "c3-grok-tail-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(dir.join("logs")).unwrap();
    let path = dir.join("logs").join("unified.jsonl");
    std::fs::write(&path, &bytes).unwrap();
    let windows = grok_log_windows_at(&path, "xai", now);
    assert_eq!(
        windows.len(),
        1,
        "a split UTF-8 cut must not drop the window"
    );
    assert_eq!(windows[0].source, "grok-log");
    assert!((windows[0].used_ratio - 0.255).abs() < 1e-9);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn grok_log_quota_cell_names_an_old_reading() {
    let now = utc("2026-12-07T12:00:00Z");
    let mut old = win("week", 0.25, 0.5, false);
    old.source = "grok-log".into();
    old.fresh = false;
    old.observed_at = utc("2026-12-04T12:00:00Z");
    old.resets_at = utc("2026-12-14T00:00:00Z");
    let cell = providers_quota_cell(&[old], now);
    assert!(cell.contains("(seen 3d ago)"), "cell = {cell}");

    let mut fresh = win("week", 0.25, 0.5, false);
    fresh.source = "grok-log".into();
    fresh.observed_at = now;
    fresh.resets_at = utc("2026-12-14T00:00:00Z");
    let fresh_cell = providers_quota_cell(&[fresh], now);
    assert!(!fresh_cell.contains("seen"), "cell = {fresh_cell}");
}

#[test]
fn is_zai_matches_native_zcode_engine() {
    let zcode = RosterEntry {
        provider: "zai".into(),
        engine: "zcode".into(),
        model: "GLM-5.4".into(),
        endpoint: None,
        ..Default::default()
    };
    assert!(is_zai(&zcode));
    assert!(!is_minimax(&zcode));
}

#[test]
fn is_minimax_matches_native_mcode_and_endpoint() {
    let mcode = RosterEntry {
        provider: "minimax".into(),
        engine: "mcode".into(),
        model: "MiniMax-M4".into(),
        endpoint: None,
        ..Default::default()
    };
    assert!(is_minimax(&mcode));
    assert!(!is_zai(&mcode));

    let endpoint_entry = RosterEntry {
        provider: "minimax-claude".into(),
        engine: "claude".into(),
        model: "MiniMax-M4".into(),
        endpoint: Some(c3_core::claude::ClaudeEndpoint {
            base_url: "https://api.minimax.io/anthropic".into(),
            canonical: "https://api.minimax.io/anthropic".into(),
            host_name: "api.minimax.io".into(),
            env_key: "MINIMAX_API_KEY".into(),
            timeout_ms: 3_000_000,
            plan: "minimax".into(),
        }),
        ..Default::default()
    };
    assert!(is_minimax(&endpoint_entry));
    assert!(!is_zai(&endpoint_entry));
}

#[test]
fn parse_minimax_reads_5h_and_weekly_windows() {
    let now = utc("2026-12-08T04:00:00Z");
    let start_5h = utc("2026-12-08T02:00:00Z").timestamp_millis();
    let end_5h = utc("2026-12-08T07:00:00Z").timestamp_millis();
    let start_wk = utc("2026-12-07T00:00:00Z").timestamp_millis();
    let end_wk = utc("2026-12-14T00:00:00Z").timestamp_millis();
    let body = json!({
        "model_remains": [{
            "model_name": "general",
            "start_time": start_5h,
            "end_time": end_5h,
            "current_interval_remaining_percent": 98,
            "weekly_start_time": start_wk,
            "weekly_end_time": end_wk,
            "current_weekly_remaining_percent": 96
        }],
        "base_resp": {
            "status_code": 0,
            "status_msg": "success"
        }
    })
    .to_string();

    let windows = parse_minimax(&body, "minimax", now, now);
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].name, "5h");
    assert_eq!(windows[0].source, "minimax-remains");
    assert!((windows[0].used_ratio - 0.02).abs() < 1e-9);
    assert_eq!(windows[1].name, "week");
    assert_eq!(windows[1].source, "minimax-remains");
    assert!((windows[1].used_ratio - 0.04).abs() < 1e-9);

    let cell = providers_quota_cell(&windows, now);
    assert!(cell.contains("5h 2% until "), "cell = {cell}");
    assert!(cell.contains("wk 4% until "), "cell = {cell}");
}

#[test]
fn parse_minimax_prefers_general_rejects_error_and_drops_past_resets() {
    let now = utc("2026-12-08T04:00:00Z");
    let err_body = json!({
        "model_remains": [{
            "model_name": "general",
            "start_time": utc("2026-12-08T02:00:00Z").timestamp_millis(),
            "end_time": utc("2026-12-08T07:00:00Z").timestamp_millis(),
            "current_interval_remaining_percent": 50
        }],
        "base_resp": {
            "status_code": 1004,
            "status_msg": "unauthorized"
        }
    })
    .to_string();
    assert!(parse_minimax(&err_body, "minimax", now, now).is_empty());

    let multi_body = json!({
        "model_remains": [
            {
                "model_name": "MiniMax-Speech",
                "start_time": utc("2026-12-08T02:00:00Z").timestamp_millis(),
                "end_time": utc("2026-12-08T07:00:00Z").timestamp_millis(),
                "current_interval_remaining_percent": 10
            },
            {
                "model_name": "general",
                "start_time": utc("2026-12-07T20:00:00Z").timestamp_millis(),
                "end_time": utc("2026-12-08T01:00:00Z").timestamp_millis(),
                "current_interval_remaining_percent": 20,
                "weekly_start_time": utc("2026-12-07T00:00:00Z").timestamp_millis(),
                "weekly_end_time": utc("2026-12-14T00:00:00Z").timestamp_millis(),
                "current_weekly_remaining_percent": 85
            }
        ],
        "base_resp": {
            "status_code": 0,
            "status_msg": "success"
        }
    })
    .to_string();
    let windows = parse_minimax(&multi_body, "minimax", now, now);
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].name, "week");
    assert!((windows[0].used_ratio - 0.15).abs() < 1e-9);
}

// ------------------------------------------------------------------ 0.2.16: live windows judge availability

/// A live (vendor-read) window: `used` share, reset `reset_in` from `now`, observed `age` ago.
fn live_win(
    name: &str,
    used: f64,
    now: DateTime<Utc>,
    reset_in: chrono::Duration,
    age: chrono::Duration,
) -> BudgetWindow {
    let observed = now - age;
    BudgetWindow {
        plan: "p".into(),
        name: name.into(),
        used_ratio: used,
        elapsed_ratio: 0.5,
        period_secs: period_of(name),
        resets_at: now + reset_in,
        source: "zai-quota".into(),
        observed_at: observed,
        stale: false,
        fresh: observed_fresh(observed, now),
        fetch_failure: String::new(),
    }
}

/// (F03-1 / W2b-2) The codex rule over a live window: fresh, 98 % or more, reset ahead -> it
/// blocks; 80 % or more -> low. A codex window, an old reading, a passed or unknown reset never
/// block.
#[test]
fn a_fresh_live_window_at_98_percent_blocks_until_its_reset() {
    let now = utc("2026-12-08T12:00:00Z");
    let h = chrono::Duration::hours;
    let m = chrono::Duration::minutes;
    let full = live_win("5h", 0.98, now, h(2), m(3));
    assert!(live_window_block(std::slice::from_ref(&full), now).is_some());
    // 97.9 % is low, not out
    let almost = live_win("5h", 0.979, now, h(2), m(3));
    assert!(live_window_block(std::slice::from_ref(&almost), now).is_none());
    assert!(live_window_low(std::slice::from_ref(&almost), now).is_some());
    // 79 % is neither
    let fine = live_win("5h", 0.79, now, h(2), m(3));
    assert!(live_window_low(std::slice::from_ref(&fine), now).is_none());
    // a codex window is judged by the health verdict, a snapshot is not live
    for source in ["codex-rollout", "codex-rollout-8d", "snapshot"] {
        let mut w = full.clone();
        w.source = source.into();
        assert!(live_window_block(&[w], now).is_none(), "{source}");
    }
    // an old reading (not fresh), a stale one, a passed reset: no block
    let old = live_win("5h", 1.0, now, h(2), h(2));
    assert!(live_window_block(&[old], now).is_none());
    let mut stale = full.clone();
    stale.stale = true;
    assert!(live_window_block(&[stale], now).is_none());
    let passed = live_win("5h", 1.0, now, -m(1), m(3));
    assert!(live_window_block(&[passed], now).is_none());
    // (W2b-6) an unknown reset never blocks, but it is still low
    let mut unknown = live_win("week", 0.99, now, h(2), m(3));
    unknown.resets_at = DateTime::<Utc>::UNIX_EPOCH;
    assert!(live_window_block(std::slice::from_ref(&unknown), now).is_none());
    assert_eq!(
        live_low_note(
            live_window_low(std::slice::from_ref(&unknown), now).unwrap(),
            now
        ),
        "low quota: weekly window 99 %"
    );
    // of two blocking windows, the later reset
    let wk = live_win("week", 1.0, now, h(48), m(3));
    let b = [full.clone(), wk.clone()];
    assert_eq!(live_window_block(&b, now).unwrap().name, "week");
}

/// The block reason and refusal pieces are worded as the codex window's.
#[test]
fn a_live_block_is_worded_as_the_codex_window() {
    let now = utc("2026-12-08T12:00:00Z");
    let w = live_win(
        "5h",
        0.995,
        now,
        chrono::Duration::hours(2),
        chrono::Duration::minutes(1),
    );
    assert_eq!(live_block_message(&w), "5-hour window 99.5 % used");
    let reason = live_block_reason(&w);
    assert!(
        reason.starts_with("5-hour window 99.5 % used, resets 2026-12-08T"),
        "{reason}"
    );
    assert_eq!(
        reason,
        format!("5-hour window 99.5 % used, resets {}", reset_iso(&w))
    );
    let mut other = w.clone();
    other.name = "tokens".into();
    other.period_secs = 0.0;
    assert_eq!(window_long_name(&other), "tokens window");
    other.period_secs = 3.0 * 3600.0;
    assert_eq!(window_long_name(&other), "3-hour window");
    other.name = "mo".into();
    assert_eq!(window_long_name(&other), "monthly window");
}

/// (W2b-6) `agy usage`'s epoch-0 reset is unknown, not passed: the reported percentage stands.
#[test]
fn an_agy_window_with_an_unknown_reset_keeps_its_percentage() {
    let now = utc("2026-12-06T18:15:00Z");
    let body = "Claude and GPT models\tWeekly Limit Remaining\t10%\t1970-01-01T00:00:00Z\n";
    let w = parse_agy(body, "", "Claude and GPT models", now, now);
    assert_eq!(w.len(), 1);
    assert!((w[0].used_ratio - 0.9).abs() < 1e-9, "{w:?}");
    assert_eq!(w[0].elapsed_ratio, 0.0);
    assert!(live_window_block(&w, now).is_none());
    assert!(live_window_low(&w, now).is_some());
    assert_eq!(providers_quota_cell(&w, now), "wk 90%");
}

#[test]
fn a_failed_read_is_classed_in_one_word() {
    assert_eq!(status_class(401), "auth");
    assert_eq!(status_class(403), "auth");
    assert_eq!(status_class(429), "quota");
    assert_eq!(status_class(503), "http-503");
    assert_eq!(status_class(302), "http-302");
    assert_eq!(json_body("{}".into()), Ok("{}".to_string()));
    assert_eq!(json_body("<html>".into()), Err("malformed".to_string()));
    // a 200 that says it failed
    let zai = |code: i64| json!({"success": false, "code": code, "msg": "x"}).to_string();
    assert_eq!(zai_body_check(zai(401)), Err("auth".to_string()));
    assert_eq!(zai_body_check(zai(429)), Err("quota".to_string()));
    assert_eq!(zai_body_check(zai(500)), Err("error".to_string()));
    let ok = json!({"success": true, "data": {}}).to_string();
    assert_eq!(zai_body_check(ok.clone()), Ok(ok));
    let mm = |code: i64| json!({"base_resp": {"status_code": code, "status_msg": "x"}}).to_string();
    assert_eq!(minimax_body_check(mm(1004)), Err("auth".to_string()));
    assert_eq!(minimax_body_check(mm(1002)), Err("quota".to_string()));
    assert_eq!(minimax_body_check(mm(2013)), Err("error".to_string()));
    assert!(minimax_body_check(mm(0)).is_ok());
    assert_eq!(fetch_failure_note("timeout"), None);
    assert!(fetch_failure_note("auth").unwrap().contains("401/403"));
    assert!(fetch_failure_note("quota").unwrap().contains("429"));
}

fn scratch_cache(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let d = std::env::temp_dir().join(format!(
        "c3-budget-live-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d.join(".cache-zai-p.json")
}

/// The test parse: the body is the used share of one 5-hour window resetting at `reset`.
fn parse_used(
    reset: DateTime<Utc>,
    now: DateTime<Utc>,
) -> impl Fn(&str, DateTime<Utc>) -> Vec<BudgetWindow> {
    move |body: &str, at: DateTime<Utc>| {
        vec![BudgetWindow {
            plan: "p".into(),
            name: "5h".into(),
            used_ratio: body.trim().parse().unwrap_or(0.0),
            elapsed_ratio: 0.5,
            period_secs: 18_000.0,
            resets_at: reset,
            source: "zai-quota".into(),
            observed_at: at,
            stale: false,
            fresh: observed_fresh(at, now),
            fetch_failure: String::new(),
        }]
    }
}

/// (F03-4 / W2b-5) A failed refresh keeps the last good reading, marked with the failure's class
/// and its real age, and is not tried again within FAILURE_CACHE_SECS; a fetch that could not be
/// tried (no key) gives nothing, as before.
#[test]
fn a_failed_refresh_keeps_the_last_reading_and_is_not_retried_at_once() {
    TEST_FETCH.with(|c| c.set(true));
    let cache = scratch_cache("keep");
    let t0 = utc("2026-12-08T12:00:00Z");
    let reset = t0 + chrono::Duration::hours(3);
    let calls = std::cell::Cell::new(0);
    // a good read is cached
    let r = live_read(
        Some(&cache),
        t0,
        true,
        "ZAI_API_KEY",
        || {
            calls.set(calls.get() + 1);
            Some(Ok("0.5".to_string()))
        },
        parse_used(reset, t0),
    );
    assert_eq!(
        (r.windows.len(), r.failure.as_str(), calls.get()),
        (1, "", 1)
    );
    // within CACHE_SECS: no fetch
    let t1 = t0 + chrono::Duration::seconds(60);
    let r = live_read(
        Some(&cache),
        t1,
        true,
        "ZAI_API_KEY",
        || {
            calls.set(calls.get() + 1);
            Some(Ok("0.6".to_string()))
        },
        parse_used(reset, t1),
    );
    assert_eq!(calls.get(), 1);
    assert!((r.windows[0].used_ratio - 0.5).abs() < 1e-9);
    // after CACHE_SECS the refresh fails with a 401: the old reading stays, marked
    let t2 = t0 + chrono::Duration::seconds(600);
    let r = live_read(
        Some(&cache),
        t2,
        true,
        "ZAI_API_KEY",
        || {
            calls.set(calls.get() + 1);
            Some(Err("auth".to_string()))
        },
        parse_used(reset, t2),
    );
    assert_eq!(calls.get(), 2);
    assert_eq!(r.failure, "auth");
    assert_eq!(r.windows.len(), 1);
    assert_eq!(r.windows[0].fetch_failure, "auth");
    assert_eq!(
        r.windows[0].observed_at, t0,
        "the kept reading keeps its real time"
    );
    let cell = providers_quota_cell(&r.windows, t2);
    assert!(
        cell.ends_with(" (seen 10m ago, refresh failed: auth)"),
        "{cell}"
    );
    // the failure is remembered: no new try within FAILURE_CACHE_SECS
    let t3 = t2 + chrono::Duration::seconds(60);
    let r = live_read(
        Some(&cache),
        t3,
        true,
        "ZAI_API_KEY",
        || {
            calls.set(calls.get() + 1);
            Some(Ok("0.7".to_string()))
        },
        parse_used(reset, t3),
    );
    assert_eq!(calls.get(), 2);
    assert_eq!(r.failure, "auth");
    // after it: tried again, and a good read clears the failure
    let t4 = t2 + chrono::Duration::seconds(FAILURE_CACHE_SECS + 1);
    let r = live_read(
        Some(&cache),
        t4,
        true,
        "ZAI_API_KEY",
        || {
            calls.set(calls.get() + 1);
            Some(Ok("0.7".to_string()))
        },
        parse_used(reset, t4),
    );
    assert_eq!(calls.get(), 3);
    assert_eq!(r.failure, "");
    assert!((r.windows[0].used_ratio - 0.7).abs() < 1e-9);
    assert!(r.windows[0].fetch_failure.is_empty());
    // no key / no launcher: nothing tried, nothing kept from it
    let t5 = t4 + chrono::Duration::seconds(CACHE_SECS + 1);
    let r = live_read(
        Some(&cache),
        t5,
        true,
        "ZAI_API_KEY",
        || None,
        parse_used(reset, t5),
    );
    assert!(r.windows.is_empty() && r.failure.is_empty());
    TEST_FETCH.with(|c| c.set(false));
    let _ = std::fs::remove_dir_all(cache.parent().unwrap());
}

/// (F02-3) A failed first read (nothing to keep) is named in the QUOTA column instead of nothing.
#[test]
fn a_failed_read_with_nothing_kept_is_named_in_the_quota_column() {
    TEST_FETCH.with(|c| c.set(true));
    let cache = scratch_cache("none");
    let t0 = utc("2026-12-08T12:00:00Z");
    let r = live_read(
        Some(&cache),
        t0,
        true,
        "",
        || Some(Err("timeout".to_string())),
        parse_used(t0, t0),
    );
    assert!(r.windows.is_empty());
    assert_eq!(r.failure, "timeout");
    assert_eq!(
        providers_quota_text(&r.windows, &r.failure, t0).as_deref(),
        Some("fetch failed: timeout")
    );
    assert_eq!(providers_quota_text(&[], "", t0), None);
    // without the network the recorded failure is still said
    let r = live_read(
        Some(&cache),
        t0 + chrono::Duration::hours(1),
        false,
        "",
        || unreachable!(),
        parse_used(t0, t0),
    );
    assert_eq!(r.failure, "timeout");
    TEST_FETCH.with(|c| c.set(false));
    let _ = std::fs::remove_dir_all(cache.parent().unwrap());
}

/// (F03-4) A rejected MINIMAX_API_KEY is found in any plan's minimax cache, only while no good read
/// came after it, and only for the env var that was sent.
#[test]
fn a_rejected_key_is_found_until_a_good_read_comes_after_it() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("c3-budget-rejected-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CODEX_HOME", &dir);
    assert_eq!(env_key_rejected("minimax", "MINIMAX_API_KEY"), None);
    let t0 = utc("2026-12-08T12:00:00Z");
    let cache = cache_path("minimax", "mplan").unwrap();
    write_cache(Some(&cache), t0, "{}");
    let st = read_cache_state(Some(&cache));
    let t1 = t0 + chrono::Duration::minutes(10);
    write_cache_failure(Some(&cache), &st, t1, "auth", "MINIMAX_API_KEY");
    assert_eq!(env_key_rejected("minimax", "MINIMAX_API_KEY"), Some(t1));
    assert_eq!(env_key_rejected("minimax", "OTHER_KEY"), None);
    assert_eq!(env_key_rejected("zai", "MINIMAX_API_KEY"), None);
    // the good reading survived the failure record
    let st = read_cache_state(Some(&cache));
    assert_eq!(st.fetched_at, Some(t0));
    assert_eq!(st.body.as_deref(), Some("{}"));
    // a later good read clears it
    write_cache(Some(&cache), t1 + chrono::Duration::minutes(5), "{}");
    assert_eq!(env_key_rejected("minimax", "MINIMAX_API_KEY"), None);
    // a timeout is no rejection
    let st = read_cache_state(Some(&cache));
    write_cache_failure(
        Some(&cache),
        &st,
        t1 + chrono::Duration::minutes(9),
        "timeout",
        "MINIMAX_API_KEY",
    );
    assert_eq!(env_key_rejected("minimax", "MINIMAX_API_KEY"), None);
    std::env::remove_var("CODEX_HOME");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A claude endpoint entry on `host` whose token is in `env_key`, with `plan` (`""`: none).
fn endpoint_entry(provider: &str, host: &str, env_key: &str, plan: &str) -> RosterEntry {
    RosterEntry {
        provider: provider.into(),
        engine: "claude".into(),
        model: "glm-5.3".into(),
        auth: "endpoint".into(),
        plan: plan.into(),
        endpoint: Some(c3_core::claude::ClaudeEndpoint {
            base_url: format!("https://{host}/api/anthropic"),
            canonical: format!("https://{host}/api/anthropic"),
            host_name: host.into(),
            env_key: env_key.into(),
            timeout_ms: 3_000_000,
            plan: plan.into(),
        }),
        ..Default::default()
    }
}

/// (0.2.16, F02-1; Muse's RC3) An entry without a plan whose quota a live source reads is judged by
/// that source's windows: it is grouped by the source and the credential it reads with, so a cached
/// z.ai window at 100 % makes a plan-less api.z.ai entry (and the plan-less native zcode entry on the
/// same key) unavailable, while an entry on another key, or one no source reads, is not touched.
#[test]
fn a_plan_less_entry_is_judged_by_the_live_window_of_its_credential() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("c3-budget-planless-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("CODEX_HOME", &dir);
    let native = |engine: &str| RosterEntry {
        provider: engine.into(),
        engine: engine.into(),
        model: "m".into(),
        ..Default::default()
    };
    let keyed = endpoint_entry("ZAI-keyed", "api.z.ai", "ZAI_API_KEY", "zai");
    let planless = endpoint_entry("ZAI-claude", "api.z.ai", "ZAI_API_KEY", "");
    let other_key = endpoint_entry("ZAI-other", "api.z.ai", "ZAI_OTHER_KEY", "");
    let zcode = native("zcode");
    let unread = endpoint_entry("router", "openrouter.ai", "OPENROUTER_API_KEY", "");
    assert_eq!(budget_key(&keyed), "zai");
    assert_eq!(budget_key(&planless), "zai@ZAI_API_KEY");
    assert_eq!(budget_key(&zcode), "zai@ZAI_API_KEY");
    assert_eq!(budget_key(&other_key), "zai@ZAI_OTHER_KEY");
    assert_eq!(budget_key(&native("kimi")), "kimi@KIMI_API_KEY");
    assert_eq!(budget_key(&native("mcode")), "minimax@MINIMAX_API_KEY");
    assert_eq!(budget_key(&native("muse")), "muse@local");
    assert_eq!(budget_key(&native("grok")), "grok@local");
    assert_eq!(budget_key(&unread), "");
    // the codex account and agy keep their own keys
    let openai = RosterEntry {
        provider: "openai".into(),
        model: "gpt-6".into(),
        ..Default::default()
    };
    assert_eq!(budget_key(&openai), "openai-account");
    assert_eq!(budget_key(&native("agy")), "agy-gemini");

    // the z.ai 5-hour window at 100 %, read a minute ago, resetting in two hours
    let now = Utc::now();
    let reset_ms = (now + chrono::Duration::hours(2)).timestamp_millis();
    let body = format!(
        r#"{{"data":{{"limits":[{{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":100,"nextResetTime":{reset_ms}}}]}},"success":true}}"#
    );
    let cache = cache_path("zai", "zai@ZAI_API_KEY").unwrap();
    write_cache(Some(&cache), now - chrono::Duration::minutes(1), &body);
    let roster = c3_core::roster::Roster {
        exists: true,
        entries: vec![
            keyed.clone(),
            planless.clone(),
            other_key.clone(),
            zcode.clone(),
            unread.clone(),
        ],
        ..Default::default()
    };
    let w = entry_windows(&roster, &planless, now, false);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].plan, "zai@ZAI_API_KEY");
    assert!((w[0].used_ratio - 1.0).abs() < 1e-9);
    assert!(live_window_block(&w, now).is_some());
    assert!(live_window_block(&entry_windows(&roster, &zcode, now, false), now).is_some());
    assert!(entry_windows(&roster, &other_key, now, false).is_empty());
    assert!(entry_windows(&roster, &unread, now, false).is_empty());
    // the draw multiplier sees the same window
    let mults = multipliers_for(&roster.entries, now, false);
    assert!(mults.get("zai@ZAI_API_KEY").copied().unwrap_or(1.0) < 1.0);

    // the providers verdict: the plan-less reviewer is unavailable until the reset
    let ctx = crate::providers::Ctx::for_consult(
        c3_core::config::scan_config_text("", ""),
        vec![],
        roster.clone(),
        String::new(),
        String::new(),
        now,
    );
    let id = ctx.entry_identity(&planless, "claude", "");
    let v = ctx.budget_verdict(
        c3_core::verdict::PreflightVerdict::available(),
        &planless,
        &id,
    );
    assert_eq!(v.state, "unavailable", "{v:?}");
    assert_eq!(v.kind, "quota");
    assert!(
        v.reason.starts_with("5-hour window 100 % used, resets "),
        "{}",
        v.reason
    );
    let v = ctx.budget_verdict(
        c3_core::verdict::PreflightVerdict::available(),
        &other_key,
        &ctx.entry_identity(&other_key, "claude", ""),
    );
    assert_eq!(v.state, "available");
    std::env::remove_var("CODEX_HOME");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (0.2.16, F06-1) A reviewer or worker child (the run guard's own condition) reads the cached
/// windows only: no vendor read, no cache written; C3's maintenance role and an unmarked process
/// may fetch, and test mode still says no on its own.
#[test]
fn a_reading_child_never_fetches() {
    let child = |c3: Option<&str>, role: Option<&str>| {
        crate::engines::run_refusal_from(
            c3.map(std::ffi::OsStr::new),
            role.map(std::ffi::OsStr::new),
            None,
        )
        .is_some()
    };
    assert!(!fetch_allowed_from(
        true,
        child(Some("1"), Some("reviewer"))
    ));
    assert!(!fetch_allowed_from(true, child(Some("1"), Some("worker"))));
    assert!(fetch_allowed_from(
        true,
        child(Some("1"), Some("maintenance"))
    ));
    assert!(fetch_allowed_from(true, child(None, None)));
    assert!(!fetch_allowed_from(false, child(None, None)));
    // the no-fetch path of a live read writes nothing: no cache, no failure record
    let cache = scratch_cache("child");
    let reset = utc("2026-12-08T15:00:00Z");
    let now = utc("2026-12-08T12:00:00Z");
    let mut fetched = false;
    let read = live_read(
        Some(&cache),
        now,
        false,
        "ZAI_API_KEY",
        || {
            fetched = true;
            Some(Err("auth".to_string()))
        },
        parse_used(reset, now),
    );
    assert!(!fetched);
    assert!(read.windows.is_empty() && read.failure.is_empty());
    assert!(!cache.exists(), "nothing written on the no-fetch path");
    let _ = std::fs::remove_dir_all(cache.parent().unwrap());
}

/// (0.2.16, F06-1) In test mode a loopback stub can stand in for a vendor's quota host: the path
/// is kept, scheme and host are the hook's.
#[test]
fn a_test_base_replaces_the_vendor_host_and_keeps_the_path() {
    let url = "https://api.z.ai/api/monitor/usage/quota/limit";
    assert_eq!(vendor_url(url), url);
    let _h = c3_core::test_hooks::set_thread_hook(
        "CODEX_CONSULT_TEST_BUDGET_BASE",
        "http://127.0.0.1:4711/",
    );
    assert_eq!(
        vendor_url(url),
        "http://127.0.0.1:4711/api/monitor/usage/quota/limit"
    );
    // (0.2.17, F08-2) a base that is not plain http on a loopback IP literal is refused: the vendor
    // URL is kept (the name `localhost`, https, another address, another host)
    for refused in [
        "http://localhost:4711",
        "https://127.0.0.1:4711",
        "http://10.0.0.5:4711",
        "http://listener.example:80",
    ] {
        let _r = c3_core::test_hooks::set_thread_hook("CODEX_CONSULT_TEST_BUDGET_BASE", refused);
        assert_eq!(vendor_url(url), url, "{refused}");
    }
    let _v6 =
        c3_core::test_hooks::set_thread_hook("CODEX_CONSULT_TEST_BUDGET_BASE", "http://[::1]:9");
    assert_eq!(
        vendor_url(url),
        "http://[::1]:9/api/monitor/usage/quota/limit"
    );
}

/// `agy usage` of 1.6.4 as printed on 2026-12-27: an unstarted window has an EMPTY reset, and the
/// 5-hour window of a group whose weekly limit is hit is `disabled`.
#[test]
fn agy_1_6_4_prints_an_empty_reset_for_an_unstarted_window() {
    let now = utc("2026-12-27T16:29:00Z");
    let body = "Gemini Models\tWeekly Limit Remaining\t0%\t2026-12-27T18:00:55Z\n\
                Gemini Models\tFive Hour Limit Remaining\tdisabled\t\n\
                Claude and GPT models\tWeekly Limit Remaining\t100%\t\n\
                Claude and GPT models\tFive Hour Limit Remaining\t100%\t\n";
    let gemini = parse_agy(body, "", "Gemini Models", now, now);
    assert_eq!(gemini.len(), 1, "{gemini:?}");
    assert_eq!(
        (gemini[0].name.as_str(), gemini[0].used_ratio),
        ("week", 1.0)
    );
    assert!(live_window_block(&gemini, now).is_some());
    let claude = parse_agy(body, "", "Claude and GPT models", now, now);
    assert_eq!(providers_quota_cell(&claude, now), "5h 0%; wk 0%");
    let (mult, governing) = budget_multiplier(&claude);
    assert_eq!(mult, 1.0);
    assert_eq!(explain_budget_cell(&claude, &governing), "5h 0%/0%");
    // nothing of a window that has not started expires
    assert!(unspent_window(&claude, now).is_none());
    assert!(expiring_window(&claude, now).is_none());
    // after the first use both have a reset
    let used = "Claude and GPT models\tWeekly Limit Remaining\t100%\t2027-01-03T16:29:46Z\n\
                Claude and GPT models\tFive Hour Limit Remaining\t99%\t2026-12-27T21:29:46Z\n";
    let claude = parse_agy(used, "", "Claude and GPT models", now, now);
    assert_eq!(claude.len(), 2);
    assert!(claude.iter().all(|w| w.resets_at > now));
    assert!(unspent_window(&claude, now).is_none(), "a week ahead");
    assert_eq!(expiring_window(&claude, now).unwrap().name, "week");
}

/// A weekly window read from a vendor, `used` of it, its reset `hours` ahead.
fn weekly(used: f64, hours: i64, now: DateTime<Utc>) -> BudgetWindow {
    BudgetWindow {
        plan: String::new(),
        name: "week".into(),
        used_ratio: used,
        elapsed_ratio: 0.9,
        period_secs: 7.0 * 86_400.0,
        resets_at: now + chrono::Duration::hours(hours),
        source: "agy-usage".into(),
        observed_at: now,
        stale: false,
        fresh: true,
        fetch_failure: String::new(),
    }
}

#[test]
fn a_window_is_unspent_when_it_resets_within_a_day_with_more_than_half_left() {
    let now = utc("2026-12-27T16:00:00Z");
    let is = |w: BudgetWindow| unspent_window(&[w], now).is_some();
    assert!(is(weekly(0.0, 24, now)));
    assert!(is(weekly(0.49, 1, now)));
    assert!(!is(weekly(0.5, 1, now)), "half is used");
    assert!(!is(weekly(0.0, 25, now)), "not within a day");
    assert!(!is(weekly(0.0, -1, now)), "reset already");
    // only a long window that was read and is not stale
    let edit = |f: &dyn Fn(&mut BudgetWindow)| {
        let mut w = weekly(0.0, 3, now);
        f(&mut w);
        w
    };
    assert!(!is(edit(&|w| w.period_secs = 5.0 * 3600.0)));
    let daily = edit(&|w| {
        w.name = "24h".into();
        w.period_secs = 86_400.0;
    });
    assert!(expiring_window(std::slice::from_ref(&daily), now).is_none());
    assert!(!is(daily), "a daily window is neither weekly nor monthly");
    assert!(!is(edit(&|w| w.source = "snapshot".into())));
    assert!(!is(edit(&|w| w.stale = true)));
    // another window of the plan is used up until then or longer: nothing can be spent
    let mut month = weekly(1.0, 200, now);
    month.name = "month".into();
    assert!(unspent_window(&[weekly(0.0, 3, now), month], now).is_none());
    // a 5-hour window that is used up for an hour more leaves time to spend, but not right now
    let mut five = weekly(1.0, 1, now);
    five.name = "5h".into();
    five.period_secs = 5.0 * 3600.0;
    let both = [five, weekly(0.0, 3, now)];
    assert_eq!(unspent_window(&both, now).unwrap().name, "week");
    assert!(expiring_window(&both, now).is_none());
}

#[test]
fn unspent_plans_names_the_three_with_the_most_left() {
    let now = utc("2026-12-27T16:00:00Z");
    let plan = |label: &str, w: BudgetWindow| (vec![label.to_string()], vec![w]);
    let mut old = weekly(0.2, 3, now);
    old.fresh = false;
    old.observed_at = now - chrono::Duration::hours(5);
    let got = unspent_plans(
        &[
            plan("d", weekly(0.4, 3, now)),
            plan("full", weekly(0.9, 3, now)),
            plan("c", old),
            plan("b", weekly(0.034, 3, now)),
            (
                vec!["a".into(), "a-claude".into()],
                vec![weekly(0.0, 3, now)],
            ),
        ],
        now,
    );
    assert_eq!(got.len(), UNSPENT_MAX);
    assert!(
        got[0].starts_with("a+a-claude :: wk 0 % used, resets "),
        "{got:?}"
    );
    assert!(got[1].starts_with("b :: wk 3.4 % used, resets "), "{got:?}");
    assert!(
        got[2].starts_with("c :: wk 20 % used (seen 5h ago), resets "),
        "{got:?}"
    );
    assert!(unspent_plans(&[], now).is_empty());
}

/// 2026-12-27 is a Sunday: a week ahead is one, too.
#[test]
fn a_reset_a_week_ahead_is_named_by_its_date() {
    let now = utc("2026-12-27T12:00:00Z");
    let week = spare_window_text(&weekly(0.0, 7 * 24, now), now);
    assert!(week.contains("resets Jan 3 "), "{week}");
    let near = spare_window_text(&weekly(0.0, 5 * 24, now), now);
    assert!(near.contains("resets Fri "), "{near}");
}

// ---------------------------------------------------------------- grok's billing answer (0.4.0)

fn grok_entry(plan: &str) -> RosterEntry {
    RosterEntry {
        provider: "grok".into(),
        engine: "grok".into(),
        model: "grok-4.7".into(),
        plan: plan.into(),
        ..Default::default()
    }
}

/// The answer as grok 1.0.122 gives it, with a notification of the agent's own before it.
const GROK_ANSWER: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","method":"_x.ai/mcp/servers_updated","params":{}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":2,"result":{"config":{"creditUsagePercent":2.0,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"2026-12-28T15:18:42.968+00:00","end":"2027-01-04T15:18:42.968+00:00"},"prepaidBalance":{"val":77},"isUnifiedBillingUser":true},"subscription_tier":"tier-of-the-account"}}"#,
    "\n"
);

#[test]
fn a_billing_answer_is_cut_to_the_share_and_the_period() {
    let reply = grok_billing_reply(GROK_ANSWER.as_bytes()).unwrap();
    let body = grok_billing_body(&reply).unwrap();
    for gone in ["prepaid", "77", "tier", "Unified"] {
        assert!(!body.contains(gone), "{body}");
    }
    let now = utc("2026-12-30T12:00:00Z");
    let w = grok_config_window(
        &serde_json::from_str(&body).unwrap(),
        "xai",
        "grok-billing",
        now,
        now,
    )
    .unwrap();
    assert_eq!((w.name.as_str(), w.used_ratio), ("week", 0.02));
    assert_eq!(w.resets_at, utc("2027-01-04T15:18:42.968Z"));
    // half a line is no answer yet; the first answer is not the billing one
    let cut = &GROK_ANSWER.as_bytes()[..GROK_ANSWER.len() - 1];
    assert!(grok_billing_reply(cut).is_none());
    let refused = |m: &str| {
        let line = format!("{{\"id\":2,\"error\":{{\"code\":-32000,\"message\":\"{m}\"}}}}\n");
        grok_billing_body(&grok_billing_reply(line.as_bytes()).unwrap())
    };
    assert_eq!(refused("not signed in"), Err("auth".to_string()));
    assert_eq!(refused("internal"), Err("error".to_string()));
    assert_eq!(
        grok_billing_body(&json!({"id": 2, "result": {"config": {}}})),
        Err("malformed".to_string())
    );
}

/// The newer reading of the billing answer and the TUI's log counts.
#[test]
fn the_newer_of_the_billing_answer_and_the_log_counts() {
    let at = |used: f64, when: &str| {
        let mut w = win("week", used, 0.5, false);
        w.observed_at = utc(when);
        vec![w]
    };
    let used = |w: Option<Vec<BudgetWindow>>| w.map(|w| w[0].used_ratio);
    let (old, new) = ("2026-12-30T10:00:00Z", "2026-12-30T11:00:00Z");
    assert_eq!(
        used(newer_reading(Some(at(0.1, new)), at(0.9, old))),
        Some(0.1)
    );
    assert_eq!(
        used(newer_reading(Some(at(0.1, old)), at(0.9, new))),
        Some(0.9)
    );
    assert_eq!(
        used(newer_reading(Some(at(0.1, old)), at(0.9, old))),
        Some(0.1)
    );
    assert_eq!(used(newer_reading(None, at(0.9, old))), Some(0.9));
    assert_eq!(
        used(newer_reading(Some(at(0.1, old)), Vec::new())),
        Some(0.1)
    );
    assert_eq!(used(newer_reading(None, Vec::new())), None);
}

/// A fake `grok agent stdio` that, like the real one, stops when its input ends and then answers
/// nothing: the window is read, only the four fields are cached, and the reading survives an agent that
/// does not end after its answer.
#[cfg(unix)]
#[test]
fn the_grok_window_is_read_over_the_agent_protocol() {
    use std::os::unix::fs::PermissionsExt;
    let _g = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("c3-budget-grok-exec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let answer = dir.join("answer");
    std::fs::write(&answer, GROK_ANSWER).unwrap();
    let say = format!("cat '{}'", answer.display());
    let fake = |name: &str, then: &str| {
        let p = dir.join(name);
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\n[ \"$1 $2\" = 'agent stdio' ] || exit 2\nread a; read b\n\
                 case \"$b\" in *_x.ai/billing*) ;; *) exit 3;; esac\n{then}\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    };
    std::env::set_var("CODEX_HOME", &dir);
    std::env::set_var("GROK_HOME", dir.join("no-log"));
    let ends_with_its_input =
        format!("exec 3<&0\n(cat <&3 >/dev/null; kill $$) &\nsleep 1\n{say}\nwait");
    let ok = fake("grok-ok", &ends_with_its_input);
    std::env::set_var("CODEX_CONSULT_GROK_EXE", ok);
    let now = utc("2026-12-30T12:00:00Z");
    TEST_FETCH.with(|c| c.set(true));
    let w = plan_windows("xai", &[grok_entry("xai")], now, true);
    TEST_FETCH.with(|c| c.set(false));
    let cached = std::fs::read_to_string(cache_path("grok", "xai").unwrap()).unwrap();
    let again = plan_windows("xai", &[grok_entry("xai")], now, false);
    let lingering = grok_run(
        fake("grok-lingers", &format!("{say}\nsleep 30")),
        Duration::from_secs(4),
    );
    let silent = grok_run(fake("grok-silent", "exit 0"), Duration::from_secs(10));
    std::env::remove_var("CODEX_CONSULT_GROK_EXE");
    std::env::remove_var("GROK_HOME");
    std::env::remove_var("CODEX_HOME");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(
        (w[0].source.as_str(), w[0].used_ratio),
        ("grok-billing", 0.02)
    );
    assert!(!cached.contains("tier-of-the-account"), "{cached}");
    assert_eq!(again.len(), 1);
    assert!(lingering.is_ok(), "{lingering:?}");
    assert_eq!(silent, Err("error".to_string()));
}

// ---------------------------------------------------------------- the Anthropic windows (0.4.0)

/// The event of a Fable run, as the CLI writes it.
fn fable_event(week: f64, own: f64, reset: i64) -> Value {
    json!({
        "status": "allowed", "resetsAt": reset, "rateLimitType": "seven_day",
        "unifiedWindows": {
            "seven_day": {"utilization": week, "resetsAt": reset, "status": "allowed"},
            "seven_day_overage_included": {"utilization": own, "resetsAt": reset, "status": "allowed"}
        },
        "usageScopes": {"claimed": {"usage_scope": "264d05e766ec", "utilization": own}}
    })
}

#[test]
fn a_claude_run_fills_the_windows_and_a_models_own_window_is_its_own() {
    let dir = scratch_cache("claude").parent().unwrap().to_path_buf();
    let now = utc("2026-12-30T12:00:00Z");
    let reset = (now + chrono::Duration::days(3)).timestamp();
    let earlier = now - chrono::Duration::hours(3);
    record_claude_windows_in(
        &dir,
        "claude-fable-5-2",
        &fable_event(0.4, 1.0, reset),
        earlier,
    );
    let written = std::fs::read_to_string(claude_cache_path(&dir, "fable")).unwrap();
    assert!(!written.contains("264d05e766ec"), "{written}");
    let show = |w: &[BudgetWindow]| {
        w.iter()
            .map(|w| format!("{} {:.0}", w.name, w.used_ratio * 100.0))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let fable = claude_windows_in(&dir, "p", "claude-fable-5-2", now);
    assert_eq!(show(&fable), "week 40, wk (fable) 100");
    let opus = claude_windows_in(&dir, "p", "claude-opus-5-5[1m]", now);
    assert_eq!(show(&opus), "week 40", "Fable's own window is not Opus's");
    assert!(providers_quota_cell(&opus, now).ends_with("(seen 3h ago)"));
    // an old reading blocks nobody; a fresh one blocks the model alone
    assert!(live_window_block(&fable, now).is_none());
    record_claude_windows_in(&dir, "claude-fable-5-2", &fable_event(0.4, 1.0, reset), now);
    let block = |m: &str| {
        live_window_block(&claude_windows_in(&dir, "p", m, now), now).map(|w| w.name.clone())
    };
    assert_eq!(block("claude-fable-5-2").as_deref(), Some("wk (fable)"));
    assert_eq!(block("claude-opus-5-5"), None);
    // a later Opus run brings the newer share of the week both have
    let later = now + chrono::Duration::minutes(5);
    let five = json!({"unifiedWindows": {
        "five_hour": {"utilization": 0.2, "resetsAt": reset - 200_000},
        "seven_day": {"utilization": 0.5, "resetsAt": reset}}});
    record_claude_windows_in(&dir, "claude-opus-5-5", &five, later);
    let fable = claude_windows_in(&dir, "p", "claude-fable-5-2", later);
    assert_eq!(show(&fable), "5h 20, week 50, wk (fable) 100");
    // past its reset nothing is left; an event without windows writes nothing
    let after = now + chrono::Duration::days(4);
    assert!(claude_windows_in(&dir, "p", "claude-fable-5-2", after).is_empty());
    record_claude_windows_in(&dir, "claude-haiku-4-5", &json!({"status": "allowed"}), now);
    assert!(!claude_cache_path(&dir, "haiku").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_anthropic_sign_in_is_a_budget_group_per_model_family() {
    let entry = |model: &str, auth: &str, plan: &str| RosterEntry {
        provider: "anthropic".into(),
        engine: "claude".into(),
        model: model.into(),
        auth: auth.into(),
        plan: plan.into(),
        ..Default::default()
    };
    let key = |m: &str, a: &str, p: &str| budget_key(&entry(m, a, p));
    assert_eq!(key("fable", "subscription", ""), "claude@login:fable");
    assert_eq!(key("claude-opus-5-5", "subscription", "max"), "max:opus");
    assert_eq!(key("claude-opus-5-5", "api-key", ""), "");
    // a refusal that names one model's window does not hold the plan's other models
    let opus = entry("claude-opus-5-5", "subscription", "max");
    let own = |m: &str| is_one_models_limit(&opus, m);
    assert!(own("usage limit: You've hit your Fable limit"));
    assert!(own(
        "usage limit reached (claude rate_limit_event rejected, seven_day_overage_included)"
    ));
    assert!(!own(
        "usage limit reached (claude rate_limit_event rejected, seven_day)"
    ));
    assert!(!own("You've hit your weekly limit"));
    assert!(!is_one_models_limit(
        &grok_entry(""),
        "hit your Fable limit"
    ));
    // the week both families share is named once among the unspent
    let now = utc("2026-12-30T12:00:00Z");
    let mut w = win("week", 0.1, 0.9, false);
    w.source = "claude-event".into();
    w.resets_at = now + chrono::Duration::hours(5);
    w.observed_at = now;
    let plans = vec![
        (vec!["anthropic".to_string()], vec![w.clone()]),
        (vec!["anthropic".to_string()], vec![w]),
    ];
    assert_eq!(unspent_plans(&plans, now).len(), 1);
}

// ---------------------------------------------------------------- a recorded limit against the windows

/// The quota record of a failed run on `fp`, as the health read sees it.
fn hold_of(
    when: &str,
    retry_after: Option<&str>,
    message: &str,
    now: DateTime<Utc>,
) -> c3_core::health::Record {
    let run = json!({
        "n": 1, "when": when, "finished_at": when, "bridge_outcome": "failed: provider error",
        "reviewer": {"provider_fingerprint": "fp"},
        "provider_failure": {"class": "quota", "code": "", "message": message, "when": when,
            "retry_after": retry_after}
    });
    c3_core::health::endpoint_health(&[run], "fp", now)
        .quota
        .unwrap()
}

fn live(name: &str, used: f64, seen: &str, resets: &str) -> BudgetWindow {
    let mut w = win(name, used, 0.5, false);
    w.source = "zai-quota".into();
    w.period_secs = period_of(name);
    w.observed_at = utc(seen);
    w.resets_at = utc(resets);
    w
}

#[test]
fn the_earlier_of_the_named_reset_and_the_window_holds() {
    let now = utc("2026-12-01T09:00:00Z");
    // the case of the ledger: hit 08:42 UTC, the window ends 08:37 + ... ; the message read 7 h late
    let q = hold_of(
        "2026-12-01T08:42:00+00:00",
        Some("2026-12-01T18:30:00+00:00"),
        "usage limit: [1308][Usage limit reached for 5 hour.",
        now,
    );
    let seen = "2026-12-01T08:50:00Z";
    let full = live("5h", 1.0, seen, "2026-12-01T11:30:00Z");
    match judge_hold(std::slice::from_ref(&full), &q, now) {
        Hold::Until(at, why) => {
            assert_eq!(at, utc("2026-12-01T11:30:00Z"));
            assert!(
                why.contains("5-hour window") && why.contains("the earlier holds"),
                "{why}"
            );
        }
        other => panic!("{other:?}"),
    }
    // the window is later: the message's time stays, and the row still says that they disagree
    let late = live("5h", 1.0, seen, "2026-12-01T20:00:00Z");
    // (its start, 15:00, is after the hit, but it is used up, so nothing is cleared)
    assert!(
        matches!(judge_hold(&[late], &q, now), Hold::Until(at, _) if at == utc("2026-12-01T18:30:00Z"))
    );
    // ten minutes apart is the same reset
    let same = live("5h", 1.0, seen, "2026-12-01T18:22:00Z");
    assert_eq!(judge_hold(&[same], &q, now), Hold::Keep);
    let edge = live("5h", 1.0, seen, "2026-12-01T18:20:00Z");
    assert_eq!(judge_hold(&[edge], &q, now), Hold::Keep);
    // half a minute more is not, on either side
    for (resets, holds) in [
        ("2026-12-01T18:19:30Z", "2026-12-01T18:19:30Z"),
        ("2026-12-01T18:40:30Z", "2026-12-01T18:30:00Z"),
    ] {
        let apart = live("5h", 1.0, seen, resets);
        let hold = judge_hold(&[apart], &q, now);
        assert!(
            matches!(hold, Hold::Until(at, _) if at == utc(holds)),
            "{resets}: {hold:?}"
        );
    }
    // a reading from before the hit, a stale one and a hand-written one say nothing
    let before = live("5h", 1.0, "2026-12-01T08:00:00Z", "2026-12-01T11:30:00Z");
    let mut stale = full.clone();
    stale.stale = true;
    let mut hand = full.clone();
    hand.source = "snapshot".into();
    assert_eq!(judge_hold(&[before, stale, hand], &q, now), Hold::Keep);
    // a weekly window does not answer for a 5-hour limit
    let week = live("week", 0.3, seen, "2026-12-02T00:00:00Z");
    assert_eq!(judge_hold(std::slice::from_ref(&week), &q, now), Hold::Keep);
    // ... nor a 5-hour one for a weekly limit
    let w = hold_of(
        "2026-12-01T08:42:00+00:00",
        Some("2026-12-04T00:00:00+00:00"),
        "weekly limit reached",
        now,
    );
    assert_eq!(judge_hold(&[full], &w, now), Hold::Keep);
}

#[test]
fn a_new_window_ends_the_limit_of_the_old_one() {
    let now = utc("2026-12-01T12:00:00Z");
    let q = hold_of(
        "2026-12-01T08:42:00+00:00",
        Some("2026-12-01T18:30:00+00:00"),
        "Usage limit reached for 5 hour",
        now,
    );
    let new = live("5h", 0.02, "2026-12-01T11:59:00Z", "2026-12-01T16:50:00Z");
    assert!(matches!(judge_hold(&[new], &q, now), Hold::Cleared(_)));
}

#[test]
fn a_spent_balance_lasts_until_the_window_resets() {
    let now = utc("2026-12-30T12:00:00Z");
    let text = "API error (status 402 Payment Required): Grok Build usage balance exhausted";
    let q = hold_of("2026-12-30T10:00:00+00:00", None, text, now);
    assert_eq!(q.kind, "balance");
    assert_eq!(q.until, q.hit + chrono::Duration::hours(6));
    let reset = "2027-01-04T15:00:00Z";
    let spent = live("week", 1.0, "2026-12-30T11:55:00Z", reset);
    assert!(matches!(judge_hold(&[spent], &q, now), Hold::Until(at, _) if at == utc(reset)));
    // the account was topped up or reset: the later reading ends the hold; an earlier one does not
    let back = live("week", 0.02, "2026-12-30T11:55:00Z", reset);
    assert!(matches!(judge_hold(&[back], &q, now), Hold::Cleared(_)));
    // a low quota is not a used-up one
    let low = live("week", 0.85, "2026-12-30T11:55:00Z", reset);
    assert!(matches!(
        judge_hold(std::slice::from_ref(&low), &q, now),
        Hold::Cleared(_)
    ));
    let full = live("week", 0.98, "2026-12-30T11:55:00Z", reset);
    assert!(matches!(judge_hold(&[full], &q, now), Hold::Until(at, _) if at == utc(reset)));
    let earlier = live("week", 0.02, "2026-12-30T09:00:00Z", reset);
    assert_eq!(judge_hold(&[earlier], &q, now), Hold::Keep);
    // a new week began after the hit
    let new = live("week", 0.9, "2026-12-30T11:55:00Z", "2027-01-06T11:00:00Z");
    assert!(matches!(judge_hold(&[new], &q, now), Hold::Cleared(_)));
    // no window: the six hours. A 5-hour window says nothing about a balance
    assert_eq!(judge_hold(&[], &q, now), Hold::Keep);
    let five = live("5h", 0.0, "2026-12-30T11:55:00Z", "2026-12-30T16:00:00Z");
    assert_eq!(judge_hold(&[five], &q, now), Hold::Keep);
    // another vendor's refusal is not lifted by a window that has room, nor tied to its reset
    let other = hold_of(
        "2026-12-30T10:00:00+00:00",
        None,
        "402 insufficient balance",
        now,
    );
    let room = live("week", 0.02, "2026-12-30T11:55:00Z", reset);
    assert_eq!(judge_hold(&[room], &other, now), Hold::Keep);
    assert_eq!(judge_hold(&[low], &other, now), Hold::Keep);
}

#[test]
fn a_reading_is_stale_as_soon_as_it_is_older_than_the_bound() {
    let now = utc("2026-12-30T12:00:00Z");
    assert!(!too_old(utc("2026-12-23T12:00:00Z"), now));
    assert!(too_old(utc("2026-12-23T11:59:00Z"), now));
}

/// A cache that is no file is not an empty one: the reading says so, and the next one replaces it.
#[cfg(unix)]
#[test]
fn a_cache_that_is_a_pipe_is_refused_and_replaced() {
    let path = scratch_cache("pipe");
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.unwrap().success());
    let (st, unread) = c3_core::run_fs::noting_unread(|| read_cache_state(Some(&path)));
    assert_eq!(st.failure, "unreadable");
    assert!(unread.len() == 1 && unread[0].path == path && unread[0].refused);
    let now = utc("2026-12-30T12:00:00Z");
    let kept = live_read(Some(&path), now, false, "", || None, |_, _| Vec::new());
    assert_eq!(kept.failure, "unreadable");
    write_cache(Some(&path), now, "body");
    assert_eq!(read_cache_state(Some(&path)).body.as_deref(), Some("body"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// A cache over the limit may hold a reading: neither a refresh that failed nor one that worked writes
/// over it, and what was read just now still counts.
#[test]
fn a_cache_that_is_refused_is_never_written_over() {
    let path = scratch_cache("huge");
    let now = utc("2026-12-30T12:00:00Z");
    write_cache(Some(&path), utc("2026-12-30T11:00:00Z"), "old");
    let mut text = std::fs::read(&path).unwrap();
    text.resize(c3_core::run_fs::MAX_READ as usize + 1, b' ');
    std::fs::write(&path, &text).unwrap();
    TEST_FETCH.with(|c| c.set(true));
    let read = |answer: Result<String, String>| {
        live_read(
            Some(&path),
            now,
            true,
            "",
            || Some(answer),
            |body, _| {
                assert_eq!(body, "new");
                vec![win("week", 0.5, 0.5, false)]
            },
        )
    };
    let failed = read(Err("timeout".into()));
    let good = read(Ok("new".into()));
    TEST_FETCH.with(|c| c.set(false));
    assert_eq!(
        (failed.windows.len(), failed.failure.as_str()),
        (0, "timeout")
    );
    assert_eq!((good.windows.len(), good.failure.as_str()), (1, ""));
    assert!(std::fs::read(&path).unwrap() == text, "it was written over");
    assert!(kept_unread(&path).unwrap().contains(path.to_str().unwrap()));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// The whole way: a recorded 402 on the grok seat, and the verdict with the billing answer beside it.
#[test]
fn the_verdict_of_a_spent_grok_follows_the_billing_answer() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("c3-budget-402-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("CODEX_HOME", &dir);
    std::env::set_var("GROK_HOME", dir.join("no-log"));
    let now = Utc::now();
    let e = grok_entry("");
    let roster = c3_core::roster::Roster {
        exists: true,
        entries: vec![e.clone()],
        ..Default::default()
    };
    let config = || c3_core::config::scan_config_text("", "");
    let ctx_of = |runs: Vec<Value>| {
        crate::providers::Ctx::for_consult(
            config(),
            runs,
            roster.clone(),
            String::new(),
            String::new(),
            now,
        )
    };
    let id = ctx_of(vec![]).entry_identity(&e, "grok", "/bin/grok");
    assert!(id.resolved, "{id:?}");
    let hit = c3_core::health::format_offset_iso((now - chrono::Duration::hours(2)).fixed_offset());
    let run = json!({
        "n": 1, "when": hit, "finished_at": hit, "bridge_outcome": "failed: provider error",
        "reviewer": {"provider_fingerprint": id.fingerprint, "model": "grok-4.7"},
        "provider_failure": {"class": "quota", "code": "402", "when": hit,
            "message": "API error (status 402 Payment Required): Grok Build usage balance exhausted"}
    });
    let verdict = |used: f64| {
        let reset = now + chrono::Duration::days(3);
        let body = json!({"creditUsagePercent": used, "currentPeriod": {
            "type": "USAGE_PERIOD_TYPE_WEEKLY", "end": reset.to_rfc3339()}});
        let cache = cache_path("grok", "grok@local").unwrap();
        write_cache(
            Some(&cache),
            now - chrono::Duration::minutes(1),
            &body.to_string(),
        );
        let ctx = ctx_of(vec![run.clone()]);
        let h = c3_core::health::endpoint_health(std::slice::from_ref(&run), &id.fingerprint, now);
        let own = c3_core::verdict::verdict_with_credential(
            &id,
            Some(&h),
            c3_core::credential::CredentialResult::ok("signed in"),
            true,
        );
        assert_eq!(own.state, "unavailable");
        assert!(own.reason.starts_with("balance spent"), "{}", own.reason);
        (ctx.plan_verdict(own, &e, &id, true), reset)
    };
    let (v, reset) = verdict(100.0);
    let (back, _) = verdict(2.0);
    std::env::remove_var("GROK_HOME");
    std::env::remove_var("CODEX_HOME");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        (v.state.as_str(), v.kind.as_str()),
        ("unavailable", "quota")
    );
    assert_eq!(v.until.unwrap().timestamp(), reset.timestamp());
    assert_eq!(back.state, "available", "{back:?}");
    assert!(back.label.contains("is back"), "{}", back.label);
}
