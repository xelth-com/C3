//! Budget-aware routing (C3 wave 9): every roster lineage's draw weight is multiplied by a
//! factor derived from the remaining share of its subscription plan relative to the remaining
//! share of the plan's period. The same windows surface in `c3 providers` (QUOTA) and
//! `c3 router explain`.
//!
//! A [`BudgetWindow`] is one cap window of a plan: how much of it is used (`used_ratio`), how much
//! of its period has elapsed (`elapsed_ratio`), when it resets and where the reading came from.
//! Sources are tried per plan in order - openai codex rollouts, the kimi `/usages` endpoint, the
//! z.ai quota endpoint, the minimax M Plan remains endpoint, the muse and agy local probes, the
//! billing answer of `grok agent stdio` (`grok-billing`) or - when it is not newer - the credits tail
//! of the Grok TUI's `unified.jsonl` (`grok-log`), the windows the last claude run on the Anthropic
//! sign-in was told (`claude-event`), then a hand-written snapshot the operator refreshes from the
//! vendor's web console - and the first that yields windows wins.
//!
//! The multiplier ([`budget_multiplier`]) gives a plan with lots of headroom (used far below
//! elapsed) a weight above 1 and a plan burning fast a weight below 1; the most constraining
//! window governs. `CODEX_CONSULT_BUDGET_ROUTING=off` pins every multiplier to 1.0.
//!
//! (0.2.16) A window read from the vendor also judges AVAILABILITY, by the rule the codex windows
//! follow: fresh, at 98 % or more with its reset ahead, the reviewer is unavailable until that reset
//! ([`live_window_block`]); at 80 % or more its verdict says `low quota` ([`live_window_low`]). A
//! failed read keeps the last good reading (marked) instead of dropping it, is remembered for
//! [`FAILURE_CACHE_SECS`], and is named in the QUOTA column ([`providers_quota_text`]).
//!
//! A long window that resets within a day and is mostly unused is named by `c3 providers` and the
//! session start ([`unspent_plans`]); `c3 work --recommend` breaks ties by [`expiring_window`].

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Datelike, TimeZone, Timelike, Utc};
use serde_json::{json, Value};

use c3_core::roster::RosterEntry;

/// A snapshot older than this many days is stale: shown, but it does not drive the multiplier.
pub const STALE_DAYS: i64 = 7;
/// The multiplier clamp: a window never pulls a weight below this.
pub const ROUTING_BUDGET_MIN: f64 = 0.25;
/// ... nor above this: an idle plan at most doubles a seat's weight (a boost is cheaper evidence
/// than a penalty - the usefulness score still has to carry the seat).
pub const ROUTING_BUDGET_MAX: f64 = 2.0;
/// Live readings are cached this long (seconds) so providers / explain / consult do not hit the
/// network on every call.
const CACHE_SECS: i64 = 300;
/// (0.2.16, W2b-5 / F02-3) A live read that FAILED (a non-2xx answer, a timeout, a CLI probe that
/// did not exit cleanly) is not tried again for this long, so `c3 providers`, the reserve hold and a
/// panel draw do not each pay for it again (a hanging `agy usage` costs 30 s a try).
const FAILURE_CACHE_SECS: i64 = 120;
/// The kimi `/usages` GET timeout.
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);
/// The `agy usage` CLI probe timeout.
const AGY_USAGE_TIMEOUT: Duration = Duration::from_secs(30);
/// The `grok agent stdio` billing probe timeout (measured on 1.0.122: about 2 s).
const GROK_BILLING_TIMEOUT: Duration = Duration::from_secs(15);

/// One cap window of a plan, judged at a fixed instant.
#[derive(Debug, Clone)]
pub struct BudgetWindow {
    /// The roster entry `plan` the window belongs to (the built-in openai entries: `""`).
    pub plan: String,
    /// `5h` | `wk` | `month` | a vendor-specific short label.
    pub name: String,
    /// 0..1 share of the window used.
    pub used_ratio: f64,
    /// 0..1 share of the window's period already elapsed.
    pub elapsed_ratio: f64,
    /// The window's full period in seconds (`5h` = 18000, `week` = 604800, ...); `0.0` when the
    /// source could not fix it. A window is LONG (the protected reserve applies to it) when this is
    /// 24 h or more.
    pub period_secs: f64,
    pub resets_at: DateTime<Utc>,
    /// `codex-rollout` | `kimi-usages` | `zai-quota` | `minimax-remains` | `muse-usage` | `agy-usage` | `grok-billing` | `grok-log` | `claude-event` | `snapshot`.
    pub source: String,
    pub observed_at: DateTime<Utc>,
    /// A snapshot older than [`STALE_DAYS`]: not used for the multiplier at all.
    pub stale: bool,
    /// (0.2.4, F06-4/F07-1) The reading was observed within the last hour. An OLD reading (not
    /// fresh) is a FLOOR on usage - usage can only have grown since - so it may HOLD a protected
    /// reviewer and may PENALIZE a seat, but it must never BOOST one: [`budget_multiplier`] caps a
    /// non-fresh window's contribution at 1.0. This is distinct from `stale`, which drops a window
    /// entirely; a days-old 97 % weekly reading is not stale (it still holds) but not fresh (it
    /// cannot boost).
    pub fresh: bool,
    /// (0.2.16, F03-4 / F02-3) `""` normally; the one-word class of the refresh that failed
    /// (`auth` | `quota` | `http-<code>` | `timeout` | `unreachable` | `malformed` | `error`) when
    /// this reading is the last cached one, kept because the vendor could not be read again. A kept
    /// reading keeps its real observation time (so it stops being fresh after an hour) and is marked
    /// `stale` once it is older than [`STALE_DAYS`].
    pub fetch_failure: String,
}

/// (0.2.4) A reading observed within this many seconds of `now` is FRESH (may boost a seat); older
/// readings are a usage floor (hold / penalize only).
pub const FRESH_SECS: i64 = 3600;

/// Whether an observation at `observed_at` is fresh at `now`: within [`FRESH_SECS`], and not dated
/// in the future beyond a few minutes of clock skew.
fn observed_fresh(observed_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    let age = (now - observed_at).num_seconds();
    (-300..=FRESH_SECS).contains(&age)
}

/// `CODEX_CONSULT_BUDGET_ROUTING=off` turns the budget multiplier off for the whole process.
fn routing_off() -> bool {
    std::env::var("CODEX_CONSULT_BUDGET_ROUTING")
        .map(|v| v.trim().eq_ignore_ascii_case("off"))
        .unwrap_or(false)
}

/// The plan multiplier and the label of the window that governs it. The headroom of a window is
/// `h = (1 - used_ratio) / max(1 - elapsed_ratio, 0.05)`; its multiplier is `clamp(h, MIN, MAX)`;
/// the plan multiplier is the MINIMUM over the non-stale windows (the most constraining governs).
/// No non-stale window -> `(1.0, None)`. `CODEX_CONSULT_BUDGET_ROUTING=off` -> `(1.0, None)`.
pub fn budget_multiplier(windows: &[BudgetWindow]) -> (f64, Option<String>) {
    if routing_off() {
        return (1.0, None);
    }
    let mut m = f64::INFINITY;
    let mut governing: Option<String> = None;
    for w in windows.iter().filter(|w| !w.stale) {
        let denom = (1.0 - w.elapsed_ratio).max(0.05);
        let h = (1.0 - w.used_ratio) / denom;
        let mut mw = h.clamp(ROUTING_BUDGET_MIN, ROUTING_BUDGET_MAX);
        // (F06-4/F07-1) an old reading is a usage floor: it may penalize (mw < 1) but never boost.
        if !w.fresh {
            mw = mw.min(1.0);
        }
        if mw < m {
            m = mw;
            governing = Some(w.name.clone());
        }
    }
    if m.is_finite() {
        (m, governing)
    } else {
        (1.0, None)
    }
}

/// The multiplier that actually scales a seat: a plan's idle quota never BOOSTS a lineage whose
/// usefulness score sits below `neutral` (the ratings say it is worse than an unknown reviewer, so
/// its free quota is not worth seats); penalties (`mult < 1`) always apply.
pub fn effective_multiplier(score: f64, neutral: f64, plan_mult: f64) -> f64 {
    if plan_mult > 1.0 && score < neutral {
        1.0
    } else {
        plan_mult
    }
}

/// A window is LONG when its period is 24 h or more (weekly, monthly): the protected reserve
/// applies only to long windows (the 5-hour window is exempt). The threshold uses a small slack so
/// a period expressed as exactly a day is not lost to float error.
pub const LONG_WINDOW_SECS: f64 = 24.0 * 3600.0 - 1.0;

impl BudgetWindow {
    /// Whether this is a long window (period of 24 h or more).
    pub fn is_long(&self) -> bool {
        self.period_secs >= LONG_WINDOW_SECS
    }
}

/// (0.2.4, reviewer-protection) Whether a protected entry with reserve `reserve_percent` (1..=50)
/// is HELD at `now`, given its budget group's `windows`. The entry is held when, on ANY long window
/// (period >= 24 h), non-stale, whose reset is still ahead, its usage has run past the reserve line:
/// `used% >= min(elapsed% + N, 100 - N)`. In words, the route may not run more than N points ahead
/// of the calendar, and its last N % is kept back. No long window with data -> not held. Returns the
/// governing window (the first that holds) so the caller can name the hold; `None` when not held.
pub fn reserve_hold(
    windows: &[BudgetWindow],
    reserve_percent: i64,
    now: DateTime<Utc>,
) -> Option<&BudgetWindow> {
    if reserve_percent <= 0 {
        return None;
    }
    let n = reserve_percent as f64;
    windows.iter().find(|w| {
        if !w.is_long() || w.stale || w.resets_at <= now {
            return false;
        }
        let used = w.used_ratio * 100.0;
        let elapsed = w.elapsed_ratio * 100.0;
        used >= (elapsed + n).min(100.0 - n)
    })
}

/// (0.2.4, reviewer-protection) The note a held entry shows on `c3 providers` / `c3 router explain`
/// / the preflight refusal: `weekly window 97 % used at 55 % of the week, reserve 15 %`. When the
/// reading is not fresh (observed over an hour ago - an 8-day rollout fallback, a snapshot) the age
/// is named, since the hold rests on a reading that is only a floor: `... reserve 15 % (seen 6d ago)`.
pub fn reserve_hold_note(w: &BudgetWindow, reserve_percent: i64, now: DateTime<Utc>) -> String {
    let (adjective, period) = long_window_phrase(&w.name);
    let mut note = format!(
        "{adjective} {}% used at {}% of the {period}, reserve {reserve_percent}%",
        (w.used_ratio * 100.0).round() as i64,
        (w.elapsed_ratio * 100.0).round() as i64,
    );
    if !w.fresh {
        let days = (now - w.observed_at).num_days().max(0);
        if days >= 1 {
            note.push_str(&format!(" (seen {days}d ago)"));
        } else {
            let hours = (now - w.observed_at).num_hours().max(0);
            note.push_str(&format!(" (seen {hours}h ago)"));
        }
    }
    note
}

/// The human phrase for a long window's name: `(adjective window, period noun)`.
fn long_window_phrase(name: &str) -> (String, &'static str) {
    match name {
        "wk" | "week" | "weekly" => ("weekly window".to_string(), "week"),
        "mo" | "month" | "monthly" => ("monthly window".to_string(), "month"),
        "day" | "daily" => ("daily window".to_string(), "day"),
        other => (format!("{other} window"), "window"),
    }
}

// --------------------------------------------------------------------------- live-window availability

/// (0.2.16, F03-1 / W2b-2) Whether a window was read from the VENDOR (kimi `/usages`, the z.ai and
/// MiniMax quota endpoints, the muse and agy probes, the Grok credits log) - the windows the
/// availability rule below judges. The codex windows are left out (the health verdict already
/// judges the very same reading), and so is a hand-written snapshot.
fn is_live_source(source: &str) -> bool {
    source != "snapshot" && !source.starts_with("codex-")
}

/// A window's used share in percent, rounded to one decimal as the quota texts show it (so `0.98`
/// is exactly 98 and never 97.9999...).
fn used_percent(w: &BudgetWindow) -> f64 {
    (w.used_ratio * 1000.0).round() / 10.0
}

/// Whether a window is used up, to the block rule: what counts wherever a refusal is tied to a window.
/// [`c3_core::quota::QUOTA_WARN_PERCENT`] is for the `low quota` note alone.
fn used_up(w: &BudgetWindow) -> bool {
    used_percent(w) >= c3_core::quota::QUOTA_BLOCK_PERCENT
}

/// Whether a reading is older than [`STALE_DAYS`].
fn too_old(observed_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    now - observed_at > chrono::Duration::days(STALE_DAYS)
}

/// Whether a window's reset is unknown (`agy usage` prints epoch 0 for a window that has not
/// started: W2b-6).
fn reset_unknown(w: &BudgetWindow) -> bool {
    w.resets_at == DateTime::<Utc>::UNIX_EPOCH
}

/// Whether a live window may judge availability at `now`: read from the vendor, fresh (observed
/// within [`FRESH_SECS`]) and not stale.
fn judges_availability(w: &BudgetWindow) -> bool {
    is_live_source(&w.source) && w.fresh && !w.stale
}

/// (0.2.16, F03-1 / W2b-2) The live window that makes its reviewer UNAVAILABLE at `now` - the rule
/// the codex windows already follow ([`c3_core::quota::QUOTA_BLOCK_PERCENT`]): a live, fresh,
/// non-stale window at 98 % or more whose reset is known and still ahead. Of several, the one with
/// the latest reset (the codex choice). `None` when no window blocks.
pub fn live_window_block(windows: &[BudgetWindow], now: DateTime<Utc>) -> Option<&BudgetWindow> {
    windows
        .iter()
        .filter(|w| judges_availability(w) && !reset_unknown(w) && w.resets_at > now && used_up(w))
        .max_by_key(|w| w.resets_at)
}

/// (0.2.16) The live window that adds the `low quota` note at `now`: a live, fresh, non-stale window
/// at [`c3_core::quota::QUOTA_WARN_PERCENT`] (80 %) or more whose reset is still ahead or unknown -
/// the fullest one. `None` when none is that full.
pub fn live_window_low(windows: &[BudgetWindow], now: DateTime<Utc>) -> Option<&BudgetWindow> {
    windows
        .iter()
        .filter(|w| {
            judges_availability(w)
                && (reset_unknown(w) || w.resets_at > now)
                && used_percent(w) >= c3_core::quota::QUOTA_WARN_PERCENT
        })
        .max_by(|a, b| {
            used_percent(a)
                .partial_cmp(&used_percent(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

// --------------------------------------------------------------------------- a recorded limit against the live windows

/// How far the reset a refusal named and the reset of the quota window may lie apart and still be the
/// same reset.
const SAME_RESET_MINUTES: i64 = 10;

/// What the live windows say about a recorded usage limit.
#[derive(Debug, Clone, PartialEq)]
pub enum Hold {
    /// Nothing against it.
    Keep,
    /// The window it was hit in is over (the text says why).
    Cleared(String),
    /// It ends at another time than recorded (the text says why).
    Until(DateTime<Utc>, String),
}

/// Judge the recorded usage limit `q` by the live windows of its budget group.
///
/// With a named reset, the window is the one the message is about (hours: a short one, weeks or months:
/// a long one; no word of either: one that is used up). A window that began after the hit ends the
/// limit; one that resets more than [`SAME_RESET_MINUTES`] away from the named time leaves the EARLIER
/// of the two - a vendor may print its own zone's time, and being too early costs one refused call.
///
/// A spent balance without a reset ([`c3_core::health::failure_kind`] `balance`) lasts until the reset
/// of the long window; it ends when that window began after the hit, or when the message calls the
/// window itself the balance ("usage balance", Grok) and a later reading shows it is not used up.
pub fn judge_hold(
    windows: &[BudgetWindow],
    q: &c3_core::health::Record,
    now: DateTime<Utc>,
) -> Hold {
    let hit = q.hit.with_timezone(&Utc);
    let live = || {
        windows.iter().filter(|w| {
            is_live_source(&w.source) && !w.stale && !reset_unknown(w) && w.resets_at > now
        })
    };
    let fullest = |a: &&BudgetWindow, b: &&BudgetWindow| a.used_ratio.total_cmp(&b.used_ratio);
    let began_after = |w: &BudgetWindow| {
        w.period_secs > 0.0 && w.resets_at - chrono::Duration::seconds(w.period_secs as i64) > hit
    };
    let over = |w: &BudgetWindow| {
        Hold::Cleared(format!(
            "the limit hit at {} is over: a new {} has begun",
            q.hit_iso,
            window_long_name(w)
        ))
    };
    let message = q.message.to_lowercase();
    let Some(named) = q.retry_after.map(|t| t.with_timezone(&Utc)) else {
        if q.kind != "balance" {
            return Hold::Keep;
        }
        let Some(w) = live().filter(|w| w.is_long()).max_by(fullest) else {
            return Hold::Keep;
        };
        if began_after(w) {
            return over(w);
        }
        if w.observed_at > hit && message.contains("usage balance") && !used_up(w) {
            return Hold::Cleared(format!(
                "the balance spent at {} is back: {} {} % used",
                q.hit_iso,
                window_long_name(w),
                c3_core::quota::format_percent(used_percent(w))
            ));
        }
        // a window with room is not what was refused: its reset brings nothing back
        if !used_up(w) {
            return Hold::Keep;
        }
        return Hold::Until(
            w.resets_at,
            format!("the {} resets then", window_long_name(w)),
        );
    };
    let says = |words: &[&str]| words.iter().any(|w| message.contains(w));
    let read_after = || live().filter(|w| w.observed_at > hit);
    let window = if says(&["week", "month", "seven_day", "7-day", "7 day"]) {
        read_after().filter(|w| w.is_long()).max_by(fullest)
    } else if says(&["hour", "session limit", "5h"]) {
        read_after().filter(|w| !w.is_long()).max_by(fullest)
    } else {
        read_after()
            .filter(|w| used_up(w))
            .max_by_key(|w| w.resets_at)
    };
    let Some(w) = window else {
        return Hold::Keep;
    };
    if began_after(w) && !used_up(w) {
        return over(w);
    }
    if (w.resets_at - named).abs() <= chrono::Duration::minutes(SAME_RESET_MINUTES) {
        return Hold::Keep;
    }
    Hold::Until(
        w.resets_at.min(named),
        format!(
            "the {} resets {}, the vendor's message said {}: the earlier holds",
            window_long_name(w),
            reset_iso(w),
            q.retry_after_iso
        ),
    )
}

// --------------------------------------------------------------------------- unspent allowances

/// A window counts as unspent when it resets within this many hours ...
const UNSPENT_WITHIN_HOURS: i64 = 24;
/// ... and less than this share of it is used.
const UNSPENT_BELOW: f64 = 0.5;
/// At most this many plans are named, the ones with the most left first.
pub const UNSPENT_MAX: usize = 3;

/// A window at least this long is a weekly or a monthly one. Below a week by a day, because a period
/// may be computed from two rounded instants; a daily window is well under it.
const WEEKLY_SECS: f64 = 6.0 * 86_400.0;

/// The weekly and monthly windows that were READ - not written by hand with `c3 budget set` -,
/// are not stale, have a known reset ahead, and are less than half used. A window that has not
/// started has no reset, so nothing of it expires.
fn spare_windows(
    windows: &[BudgetWindow],
    now: DateTime<Utc>,
) -> impl Iterator<Item = &BudgetWindow> {
    windows.iter().filter(move |w| {
        w.period_secs >= WEEKLY_SECS
            && w.source != "snapshot"
            && !w.stale
            && w.resets_at > now
            && w.used_ratio < UNSPENT_BELOW
    })
}

/// Whether `w` is used up at `now`, to the share that stops a reviewer.
fn spent(w: &BudgetWindow, now: DateTime<Utc>) -> bool {
    !w.stale && w.resets_at > now && used_percent(w) >= c3_core::quota::QUOTA_BLOCK_PERCENT
}

/// The window of a plan that resets within a day with more than half of it left: the one with the
/// most left. `None` when there is none, or when another window of the plan is used up until that
/// reset or longer, so that nothing can be spent before it.
pub fn unspent_window(windows: &[BudgetWindow], now: DateTime<Utc>) -> Option<&BudgetWindow> {
    spare_windows(windows, now)
        .filter(|w| w.resets_at - now <= chrono::Duration::hours(UNSPENT_WITHIN_HOURS))
        .filter(|w| {
            !windows
                .iter()
                .any(|b| spent(b, now) && b.resets_at >= w.resets_at)
        })
        .min_by(|a, b| a.used_ratio.total_cmp(&b.used_ratio))
}

/// The window of a plan by which `c3 work --recommend` breaks a tie within a tier: of the weekly and
/// monthly windows with more than half left the one that resets first. `None` when any window of the plan
/// is used up right now.
pub fn expiring_window(windows: &[BudgetWindow], now: DateTime<Utc>) -> Option<&BudgetWindow> {
    if windows.iter().any(|b| spent(b, now)) {
        return None;
    }
    spare_windows(windows, now).min_by_key(|w| w.resets_at)
}

/// `wk 3 % used, resets Mon 19:00` (local time; `resets Jan 3 17:29` when that is over six days
/// ahead, where a weekday alone would read as today's); a reading over an hour old says its age, because
/// more may have been used since: `wk 3 % used (seen 5h ago), resets Mon 19:00`.
pub fn spare_window_text(w: &BudgetWindow, now: DateTime<Utc>) -> String {
    let seen = if w.fresh {
        String::new()
    } else {
        format!(" (seen {} ago)", short_age(now - w.observed_at))
    };
    let day = if w.resets_at - now > chrono::Duration::days(6) {
        "%b %-d %H:%M"
    } else {
        "%a %H:%M"
    };
    format!(
        "{} {} % used{seen}, resets {}",
        short_label(&w.name),
        c3_core::quota::format_percent(used_percent(w)),
        c3_core::quota::to_local(w.resets_at.fixed_offset()).format(day)
    )
}

/// The unspent plans of a roster, the most left first, at most [`UNSPENT_MAX`]: each as
/// `<provider labels> :: <window>`. `plans` holds each budget group once: its provider labels and
/// its windows.
pub fn unspent_plans(
    plans: &[(Vec<String>, Vec<BudgetWindow>)],
    now: DateTime<Utc>,
) -> Vec<String> {
    let mut found: Vec<(&BudgetWindow, String)> = plans
        .iter()
        .filter_map(|(labels, windows)| {
            let w = unspent_window(windows, now)?;
            let text = format!("{} :: {}", labels.join("+"), spare_window_text(w, now));
            Some((w, text))
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| {
        a.used_ratio
            .total_cmp(&b.used_ratio)
            .then(a.resets_at.cmp(&b.resets_at))
    });
    // two model families of one sign-in share its weekly window: said once
    found.dedup_by(|(_, a), (_, b)| a == b);
    found.truncate(UNSPENT_MAX);
    found.into_iter().map(|(_, text)| text).collect()
}

/// The long name of a window as the codex quota texts write it: `5-hour window`, `weekly window`,
/// `monthly window`, `daily window`; another hour-based period `<n>-hour window`; else
/// `<name> window`.
pub fn window_long_name(w: &BudgetWindow) -> String {
    match w.name.as_str() {
        "5h" => "5-hour window".to_string(),
        "wk" | "week" | "weekly" => "weekly window".to_string(),
        "mo" | "month" | "monthly" => "monthly window".to_string(),
        "day" | "daily" => "daily window".to_string(),
        other => {
            let secs = w.period_secs.round() as i64;
            if secs > 0 && secs % 3600 == 0 && secs < 86_400 {
                format!("{}-hour window", secs / 3600)
            } else {
                format!("{other} window")
            }
        }
    }
}

/// The reset of a window in the codex record's ISO form, local time (`2026-12-10T11:48:49+01:00`).
pub fn reset_iso(w: &BudgetWindow) -> String {
    c3_core::health::format_offset_iso(c3_core::quota::to_local(w.resets_at.fixed_offset()))
}

/// The observation instant of a window, local time, ISO.
pub fn observed_iso(w: &BudgetWindow) -> String {
    c3_core::health::format_offset_iso(c3_core::quota::to_local(w.observed_at.fixed_offset()))
}

/// (0.2.16) A blocking live window as the codex health record's message names it:
/// `5-hour window 100 % used`.
pub fn live_block_message(w: &BudgetWindow) -> String {
    format!(
        "{} {} % used",
        window_long_name(w),
        c3_core::quota::format_percent(used_percent(w))
    )
}

/// (0.2.16) The verdict reason of a blocking live window, worded as the codex window's:
/// `5-hour window 100 % used, resets 2026-12-08T18:11:00+01:00`.
pub fn live_block_reason(w: &BudgetWindow) -> String {
    format!("{}, resets {}", live_block_message(w), reset_iso(w))
}

/// (0.2.16) The `low quota` note of a live window, worded as the codex one:
/// `low quota: 5-hour window 84 % until 18:32` (no `until` when the reset is unknown).
pub fn live_low_note(w: &BudgetWindow, now: DateTime<Utc>) -> String {
    let until = if reset_unknown(w) {
        String::new()
    } else {
        format!(" until {}", format_until(w.resets_at, now))
    };
    format!(
        "low quota: {} {} %{until}",
        window_long_name(w),
        c3_core::quota::format_percent(used_percent(w))
    )
}

/// (0.2.16, F03-4 / F02-3) The availability note a FAILED quota read adds to a reviewer's verdict:
/// a rejected key (401 / 403) is a sign-in problem, a 429 is quota. Other failures (a timeout, a
/// 5xx, a CLI probe that did not exit cleanly) say nothing about the reviewer and add no note - the
/// QUOTA column names them.
pub fn fetch_failure_note(failure: &str) -> Option<String> {
    match failure {
        "auth" => {
            Some("quota check: the key was rejected (401/403) - check the sign-in".to_string())
        }
        "quota" => {
            Some("quota check: rate limited (429) - the plan may be out of quota".to_string())
        }
        _ => None,
    }
}

/// The windows of one plan: the first source that yields any wins. `entries` are the roster
/// entries of this plan; `network == false` reads cache / snapshot only, never the network.
pub fn plan_windows(
    plan: &str,
    entries: &[RosterEntry],
    now: DateTime<Utc>,
    network: bool,
) -> Vec<BudgetWindow> {
    plan_windows_and_failure(plan, entries, now, network).0
}

/// [`plan_windows`] and (0.2.16, F02-3) the one-word class of the last FAILED live read of the plan
/// (`""` when none failed): the QUOTA column names it when no window could be read, and a rejected
/// key or a 429 is said in the verdict ([`fetch_failure_note`]). A failed source falls through to
/// the next as before; its windows from the last good read are kept (marked, see
/// [`BudgetWindow::fetch_failure`]) when it has any.
pub fn plan_windows_and_failure(
    plan: &str,
    entries: &[RosterEntry],
    now: DateTime<Utc>,
    network: bool,
) -> (Vec<BudgetWindow>, String) {
    // (0.2.16, F02-1) a group without a plan whose quota a live source reads is keyed by that
    // source and its credential: that key is its slug here (cache, snapshot, window label), so
    // every caller that passes the entry's empty `plan` reads the group's own windows.
    let derived;
    let plan = if plan.is_empty() {
        derived = entries
            .iter()
            .map(credential_key)
            .find(|k| !k.is_empty())
            .unwrap_or_default();
        derived.as_str()
    } else {
        plan
    };
    let mut failure = String::new();
    // 1. openai: the codex rollouts' account window (account-wide, read from the codex home).
    if entries.iter().any(is_openai_builtin) {
        let w = openai_windows(plan, now);
        if !w.is_empty() {
            return (w, String::new());
        }
    }
    // 2. kimi: the live `/usages` endpoint (cached).
    if entries.iter().any(is_kimi) {
        if let Some(w) = take_read(kimi_windows(plan, entries, now, network), &mut failure) {
            return (w, failure);
        }
    }
    // 3. z.ai: the live quota/limit endpoint (cached).
    if entries.iter().any(is_zai) {
        if let Some(w) = take_read(zai_windows(plan, entries, now, network), &mut failure) {
            return (w, failure);
        }
    }
    // 4. minimax: the live M Plan `/v1/token_plan/remains` endpoint (cached).
    if entries.iter().any(is_minimax) {
        if let Some(w) = take_read(minimax_windows(plan, entries, now, network), &mut failure) {
            return (w, failure);
        }
    }
    // 5. muse: the local `muse usage --json` probe (cached).
    if entries.iter().any(is_muse) {
        if let Some(w) = take_read(muse_windows(plan, now, network), &mut failure) {
            return (w, failure);
        }
    }
    // 6. agy: the local `agy usage` probe (cached).
    if entries.iter().any(is_agy) {
        if let Some(w) = take_read(agy_windows(plan, entries, now, network), &mut failure) {
            return (w, failure);
        }
    }
    // 7. grok: the billing answer of `grok agent stdio` (cached), else - or when it is the newer
    // reading - the local TUI credits tail (`~/.grok/logs/unified.jsonl`). Only a plan that seats the
    // grok engine reads them, so other plans never depend on that file.
    if entries.iter().any(is_grok) {
        let live = take_read(grok_windows(plan, now, network), &mut failure);
        let log = grok_log_windows(plan, now);
        if let Some(w) = newer_reading(live, log) {
            return (w, failure);
        }
    }
    // 8. claude: what the last runs on the Anthropic sign-in were told of its windows. No network.
    if let Some(e) = entries.iter().find(|e| is_claude_login(e)) {
        let w = claude_windows(plan, &e.model, now);
        if !w.is_empty() {
            return (w, failure);
        }
    }
    // 9. snapshot: a file the operator writes with `c3 budget set`.
    (snapshot_windows(plan, now), failure)
}

/// The budget group of a roster entry: all built-in openai entries share one ChatGPT account
/// (`openai-account`, whatever their `plan` slug); every other entry's group is its `plan` slug;
/// `agy` entries without an explicit `plan` share one key per model group (`agy-gemini` or
/// `agy-claude-gpt`); entries on the Anthropic sign-in are grouped per model family, because a model
/// may have a window of its own (`claude@login:fable`); (0.2.16, F02-1) any other entry with no plan whose quota a live source
/// reads is grouped by that source and the credential it reads with ([`credential_key`]), so
/// those windows judge it as they judge a keyed entry; the rest has no budget group (`""` ->
/// multiplier 1.0).
pub fn budget_key(e: &RosterEntry) -> String {
    if is_openai_builtin(e) {
        "openai-account".to_string()
    } else if is_agy(e) {
        let group = if agy_model_group(&e.model) == "Claude and GPT models" {
            "claude-gpt"
        } else {
            "gemini"
        };
        if e.plan.is_empty() {
            format!("agy-{group}")
        } else {
            format!("{}:{group}", e.plan)
        }
    } else if is_claude_login(e) {
        let plan = if e.plan.is_empty() {
            credential_key(e)
        } else {
            e.plan.clone()
        };
        format!("{plan}:{}", claude_family(&e.model))
    } else if !e.plan.is_empty() {
        e.plan.clone()
    } else {
        credential_key(e)
    }
}

/// (0.2.16, F02-1) The budget group of an entry WITHOUT a `plan` whose quota a live source reads:
/// the source and the credential it reads with - `kimi@<key var>`, `zai@<key var>`,
/// `minimax@<key var>` (the endpoint entry's `env_key`, else the source's default variable, the
/// one the native engine's read sends), `muse@local` and `grok@local` (the machine's own probe and
/// log), `claude@login` (the Anthropic sign-in). Every plan-less entry on one source and credential shares the group, and its windows are
/// the ones that source reads with that credential. `""` for an entry no live source reads, and
/// for the codex account and `agy`, which [`budget_key`] keys itself. The key is also the group's
/// cache and snapshot slug, so it holds only file-name characters.
fn credential_key(e: &RosterEntry) -> String {
    let own = std::slice::from_ref(e);
    if is_openai_builtin(e) || is_agy(e) {
        String::new()
    } else if is_kimi(e) {
        format!(
            "kimi@{}",
            endpoint_env_key(own, "api.kimi.ai", KIMI_ENV_KEY_DEFAULT)
        )
    } else if is_zai(e) {
        format!(
            "zai@{}",
            endpoint_env_key(own, "api.z.ai", ZAI_ENV_KEY_DEFAULT)
        )
    } else if is_minimax(e) {
        format!(
            "minimax@{}",
            endpoint_env_key(own, "api.minimax.io", MINIMAX_ENV_KEY_DEFAULT)
        )
    } else if is_muse(e) {
        "muse@local".to_string()
    } else if is_grok(e) {
        "grok@local".to_string()
    } else if is_claude_login(e) {
        "claude@login".to_string()
    } else {
        String::new()
    }
}

/// The budget multiplier of every group present in `entries`, keyed by [`budget_key`]. The caller
/// (the panel draw) looks a member's multiplier up by its entry's key; absent -> 1.0.
pub fn multipliers_for(
    entries: &[RosterEntry],
    now: DateTime<Utc>,
    network: bool,
) -> std::collections::HashMap<String, f64> {
    let mut out = std::collections::HashMap::new();
    for e in entries {
        let key = budget_key(e);
        if key.is_empty() || out.contains_key(&key) {
            continue;
        }
        let group: Vec<RosterEntry> = entries
            .iter()
            .filter(|x| budget_key(x) == key)
            .cloned()
            .collect();
        let plan_arg = if key == "openai-account" {
            ""
        } else {
            e.plan.as_str()
        };
        let windows = plan_windows(plan_arg, &group, now, network);
        out.insert(key, budget_multiplier(&windows).0);
    }
    out
}

/// (0.2.4, reviewer-protection) The budget-group windows of one roster entry (the group it shares
/// through [`budget_key`]: all built-in openai entries share the ChatGPT account, every other entry
/// its `plan`). `network == false` reads cache / snapshot only, never the network. Empty when the
/// entry has no budget group or no reading is available. The reserve hold and the display both use
/// this so they see exactly the windows the panel draw's multiplier saw.
pub fn entry_windows(
    roster: &c3_core::roster::Roster,
    e: &RosterEntry,
    now: DateTime<Utc>,
    network: bool,
) -> Vec<BudgetWindow> {
    entry_windows_and_failure(roster, e, now, network).0
}

/// [`entry_windows`] and (0.2.16) the class of the group's last failed live read
/// ([`plan_windows_and_failure`]).
pub fn entry_windows_and_failure(
    roster: &c3_core::roster::Roster,
    e: &RosterEntry,
    now: DateTime<Utc>,
    network: bool,
) -> (Vec<BudgetWindow>, String) {
    let key = budget_key(e);
    if key.is_empty() {
        return (Vec::new(), String::new());
    }
    let group: Vec<RosterEntry> = roster
        .entries
        .iter()
        .filter(|x| budget_key(x) == key)
        .cloned()
        .collect();
    let plan_arg = if key == "openai-account" {
        ""
    } else {
        e.plan.as_str()
    };
    plan_windows_and_failure(plan_arg, &group, now, network)
}

/// (0.2.4, reviewer-protection) Whether `e` is HELD by its protected reserve at `now`, and the note
/// naming the hold. `None` when the entry is not protected (`reserve_percent == 0`) or not held.
/// `network == false` reads cache / snapshot only. The standing-purpose exemption and the
/// `--spend-reserve` override are the CALLER's to apply - this reports the budget fact only.
pub fn entry_reserve_hold(
    roster: &c3_core::roster::Roster,
    e: &RosterEntry,
    now: DateTime<Utc>,
    network: bool,
) -> Option<String> {
    if e.reserve_percent <= 0 {
        return None;
    }
    let windows = entry_windows(roster, e, now, network);
    reserve_hold(&windows, e.reserve_percent, now)
        .map(|w| reserve_hold_note(w, e.reserve_percent, now))
}

// --------------------------------------------------------------------------- source detection

/// A roster entry on the built-in openai (codex) endpoint, whose quota is the ChatGPT account's.
pub(crate) fn is_openai_builtin(e: &RosterEntry) -> bool {
    let engine = if e.engine.is_empty() {
        "codex"
    } else {
        e.engine.as_str()
    };
    engine == "codex" && e.auth != "endpoint" && e.provider.eq_ignore_ascii_case("openai")
}

/// A roster entry on the Kimi Code plan: the native `kimi` engine, or an endpoint entry whose
/// base URL host is `api.kimi.ai`.
fn is_kimi(e: &RosterEntry) -> bool {
    e.engine.eq_ignore_ascii_case("kimi")
        || e.endpoint
            .as_ref()
            .map(|ep| ep.host_name.eq_ignore_ascii_case("api.kimi.ai"))
            .unwrap_or(false)
}

/// The env var holding the Kimi Code key: the endpoint entry's `env_key`, else `KIMI_API_KEY`
/// (the native engine entry carries no endpoint).
const KIMI_ENV_KEY_DEFAULT: &str = "KIMI_API_KEY";

/// A roster entry on the z.ai (GLM coding) plan: the native `zcode` engine, or an endpoint
/// entry whose base URL host is `api.z.ai`.
fn is_zai(e: &RosterEntry) -> bool {
    e.engine.eq_ignore_ascii_case("zcode")
        || e.endpoint
            .as_ref()
            .map(|ep| ep.host_name.eq_ignore_ascii_case("api.z.ai"))
            .unwrap_or(false)
}

/// The env var holding the z.ai key: the endpoint entry's `env_key`, else `ZAI_API_KEY`.
const ZAI_ENV_KEY_DEFAULT: &str = "ZAI_API_KEY";

/// A roster entry on the MiniMax M Plan: the native `mcode` engine, or an endpoint entry whose
/// base URL host is `api.minimax.io`.
fn is_minimax(e: &RosterEntry) -> bool {
    e.engine.eq_ignore_ascii_case("mcode")
        || e.endpoint
            .as_ref()
            .map(|ep| ep.host_name.eq_ignore_ascii_case("api.minimax.io"))
            .unwrap_or(false)
}

/// The env var holding the MiniMax M Plan key: the endpoint entry's `env_key`, else
/// `MINIMAX_API_KEY` (the native `mcode` entry carries no endpoint).
const MINIMAX_ENV_KEY_DEFAULT: &str = "MINIMAX_API_KEY";

/// A roster entry on the Meta Muse Code plan: the native `muse` engine.
fn is_muse(e: &RosterEntry) -> bool {
    e.engine.eq_ignore_ascii_case("muse")
}

/// A roster entry on the Google Antigravity CLI (`agy`) engine.
fn is_agy(e: &RosterEntry) -> bool {
    e.engine.eq_ignore_ascii_case("agy")
}

/// A roster entry on the xAI Grok CLI (`grok`) engine. The coordinator host id is also `grok`;
/// this predicate keys off the reviewer engine, which is what spends the weekly credits window.
fn is_grok(e: &RosterEntry) -> bool {
    e.engine.eq_ignore_ascii_case("grok")
}

/// A roster entry on the Anthropic sign-in: the `claude` engine with `auth: subscription`. An API key
/// and a foreign endpoint are other accounts.
fn is_claude_login(e: &RosterEntry) -> bool {
    e.engine.eq_ignore_ascii_case("claude") && e.auth == "subscription"
}

/// Whether a refusal on the Anthropic sign-in is about one model's own window ("You've hit your Fable
/// limit", an event type such as `seven_day_overage_included`): another model of the plan goes on.
pub fn is_one_models_limit(e: &RosterEntry, message: &str) -> bool {
    let m = message.to_lowercase();
    is_claude_login(e)
        && (["seven_day_", "five_hour_"].iter().any(|w| m.contains(w))
            || ["fable", "opus", "sonnet", "haiku"]
                .iter()
                .any(|f| m.contains(&format!("hit your {f} limit"))))
}

/// The model family of a claude model as a group and file name (`other` for an unknown one).
fn claude_family(model: &str) -> String {
    let family = c3_core::claude::model_family(model);
    if family.is_empty() {
        "other".to_string()
    } else {
        family
    }
}

/// The Grok TUI credits log: `$GROK_HOME/logs/unified.jsonl` when `GROK_HOME` is set and
/// non-empty, else `%USERPROFILE%\.grok\logs\unified.jsonl` on Windows (`USERPROFILE` only)
/// and `$HOME/.grok/logs/unified.jsonl` elsewhere.
fn grok_unified_log_path() -> Option<PathBuf> {
    let root = std::env::var("GROK_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            #[cfg(windows)]
            {
                std::env::var("USERPROFILE")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .map(|h| PathBuf::from(h).join(".grok"))
            }
            #[cfg(not(windows))]
            {
                std::env::var("HOME")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .map(|h| PathBuf::from(h).join(".grok"))
            }
        })?;
    Some(root.join("logs").join("unified.jsonl"))
}

fn grok_log_windows(plan: &str, now: DateTime<Utc>) -> Vec<BudgetWindow> {
    // (0.2.16, F02-1) a run in test mode reads no machine state of its own: the log only under an
    // explicit GROK_HOME (a plan-less grok entry reads it too now, see [`credential_key`]). A reading
    // child reads it: a local file, nothing is asked or written.
    if !machine_reads_allowed()
        && std::env::var("GROK_HOME")
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
    {
        return Vec::new();
    }
    let Some(path) = grok_unified_log_path() else {
        return Vec::new();
    };
    grok_log_windows_at(&path, plan, now)
}

/// The weekly credits window from a Grok `unified.jsonl`, or empty when the file is missing
/// or holds no open weekly reading. The last ~1 MiB is read as bytes. A cut drops the partial
/// first line (including a multi-byte character the seek split), then the rest is decoded
/// lossily so one bad byte does not drop the window.
pub(crate) fn grok_log_windows_at(
    path: &Path,
    plan: &str,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = match c3_core::run_fs::open_regular(path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(1024 * 1024);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.take(len - start).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let tail = if start > 0 {
        match bytes.iter().position(|&b| b == b'\n') {
            Some(i) => &bytes[i + 1..],
            None => return Vec::new(),
        }
    } else {
        bytes.as_slice()
    };
    let body = String::from_utf8_lossy(tail);
    windows_from_grok_log(&body, plan, now)
}

/// Parse a Grok credits log. The last line whose message is `billing: fetched credits config`,
/// whose `creditUsagePercent` is a finite number at least 0 (a value above 100 is clamped to
/// 100, so an overage line wins instead of falling back to an older lower reading), and whose
/// `currentPeriod.type` is `USAGE_PERIOD_TYPE_WEEKLY` with `end` still ahead of `now`, wins. A
/// period that has already ended is skipped so an older open period can apply. No network.
pub(crate) fn windows_from_grok_log(
    body: &str,
    plan: &str,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    let mut found: Vec<BudgetWindow> = Vec::new();
    for line in body.lines() {
        if let Some(window) = grok_log_line_window(line, plan, now) {
            found.push(window);
        }
    }
    found.into_iter().next_back().into_iter().collect()
}

fn grok_log_line_window(line: &str, plan: &str, now: DateTime<Utc>) -> Option<BudgetWindow> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v.get("msg")?.as_str()? != "billing: fetched credits config" {
        return None;
    }
    let observed_at = parse_when(v.get("ts")?.as_str()?)?.with_timezone(&Utc);
    let config = v.get("ctx")?.get("config")?;
    grok_config_window(config, plan, "grok-log", observed_at, now)
}

/// The weekly window of Grok's credits config - the same object in the TUI's log line and in the
/// billing answer: `creditUsagePercent` and `currentPeriod {type, start, end}`.
fn grok_config_window(
    config: &Value,
    plan: &str,
    source: &str,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Option<BudgetWindow> {
    let percent = config.get("creditUsagePercent")?.as_f64()?;
    // Above 100 is overage: clamp so this newest line still wins. A negative or non-finite
    // value is not a reading.
    if !percent.is_finite() || percent < 0.0 {
        return None;
    }
    let percent = percent.min(100.0);
    let period = config.get("currentPeriod")?;
    if period.get("type")?.as_str()? != "USAGE_PERIOD_TYPE_WEEKLY" {
        return None;
    }
    let resets_at = parse_when(period.get("end")?.as_str()?)?.with_timezone(&Utc);
    if resets_at <= now {
        return None;
    }
    let period_secs = 7.0 * 86_400.0;
    Some(BudgetWindow {
        plan: plan.to_string(),
        name: "week".to_string(),
        used_ratio: percent / 100.0,
        elapsed_ratio: elapsed_ratio(resets_at, period_secs, now),
        period_secs,
        resets_at,
        source: source.to_string(),
        observed_at,
        stale: too_old(observed_at, now),
        fresh: observed_fresh(observed_at, now),
        fetch_failure: String::new(),
    })
}

/// The newer of the billing answer and the log's reading; the answer when they are equally old.
fn newer_reading(
    live: Option<Vec<BudgetWindow>>,
    log: Vec<BudgetWindow>,
) -> Option<Vec<BudgetWindow>> {
    let at = |w: &[BudgetWindow]| w.iter().map(|w| w.observed_at).max();
    match live {
        Some(l) if at(&l) >= at(&log) => Some(l),
        _ if !log.is_empty() => Some(log),
        other => other,
    }
}

/// The weekly credits window as `grok agent stdio` answers it. Cached under
/// `<codex home>/c3-budget/.cache-grok-<plan>.json` for [`CACHE_SECS`]; `network == false` reads the
/// cache only.
fn grok_windows(plan: &str, now: DateTime<Utc>, network: bool) -> LiveRead {
    live_read(
        cache_path("grok", plan).as_deref(),
        now,
        network,
        "",
        grok_get,
        |body, observed_at| {
            serde_json::from_str::<Value>(body)
                .ok()
                .and_then(|config| {
                    grok_config_window(&config, plan, "grok-billing", observed_at, now)
                })
                .into_iter()
                .collect()
        },
    )
}

/// The two requests of the billing probe, one JSON-RPC message a line: the ACP handshake and Grok's
/// own billing method. No session is opened and no prompt is sent, so no model runs.
const GROK_BILLING_REQUESTS: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{}}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":2,"method":"_x.ai/billing","params":{}}"#,
    "\n"
);

/// The answer to the billing request in what the probe printed, `None` while there is none. The
/// agent may write notifications of its own in between.
fn grok_billing_reply(out: &[u8]) -> Option<Value> {
    out.split_inclusive(|&b| b == b'\n')
        .filter(|l| l.ends_with(b"\n"))
        .filter_map(|l| serde_json::from_slice::<Value>(l).ok())
        .find(|v| v["id"] == 2 && (v.get("result").is_some() || v.get("error").is_some()))
}

/// What is kept of a billing answer: the used share and the period, nothing else of the account.
/// A refusal or an answer without them is a failure in one word.
fn grok_billing_body(reply: &Value) -> Result<String, String> {
    if let Some(e) = reply.get("error") {
        let text = e["message"].as_str().unwrap_or("");
        let class = c3_core::health::provider_failure_class(text);
        return Err(if class == "auth" { "auth" } else { "error" }.to_string());
    }
    let config = &reply["result"]["config"];
    let period = &config["currentPeriod"];
    if !config["creditUsagePercent"].is_number() || !period["end"].is_string() {
        return Err("malformed".to_string());
    }
    Ok(json!({
        "creditUsagePercent": config["creditUsagePercent"],
        "currentPeriod": {
            "type": period["type"],
            "start": period["start"],
            "end": period["end"],
        },
    })
    .to_string())
}

/// Ask `grok agent stdio` for the billing state, bounded to [`GROK_BILLING_TIMEOUT`] with tree kill,
/// host-marker scrubbing and no API key in its environment: `None` when there is no launcher.
fn grok_get() -> Option<Result<String, String>> {
    let launcher = crate::providers::resolve_engine_launcher("grok", "")
        .ok()
        .flatten()
        .filter(|l| !l.trim().is_empty())?;
    Some(grok_run(launcher, GROK_BILLING_TIMEOUT))
}

fn grok_run(launcher: String, timeout: Duration) -> Result<String, String> {
    let sink = crate::bounded::OutputSink::default();
    let copy = sink.clone();
    let ran = crate::bounded::within(timeout, move || {
        let mut cmd = launcher_command(&launcher, &["agent", "stdio"]);
        cmd.env_clear().envs(crate::engines::grok::grok_child_env());
        crate::engines::scrub_host_markers(&mut cmd);
        // not in the caller's repository: the agent has nothing to read there
        if let Some(dir) = budget_dir() {
            let _ = std::fs::create_dir_all(&dir);
            if dir.is_dir() {
                cmd.current_dir(dir);
            }
        }
        let dialog = crate::bounded::Dialog {
            say: GROK_BILLING_REQUESTS.to_string(),
            answered: |out| grok_billing_reply(out).is_some(),
        };
        Some(crate::bounded::run_registered_dialog(cmd, dialog, copy).is_ok())
    });
    // the answer counts even when the agent did not end after it
    let reply = {
        let printed = sink.lock().unwrap_or_else(|e| e.into_inner());
        grok_billing_reply(&printed.0)
    };
    match reply {
        Some(r) => grok_billing_body(&r),
        None if ran.is_none() => Err("timeout".to_string()),
        None => Err("error".to_string()),
    }
}

/// `<launcher> <args>`; a Windows `.cmd` / `.bat` launcher through `cmd /c`.
fn launcher_command(launcher: &str, args: &[&str]) -> std::process::Command {
    let is_batch = cfg!(windows)
        && Path::new(launcher)
            .extension()
            .map(|e| {
                let e = e.to_string_lossy().to_ascii_lowercase();
                e == "cmd" || e == "bat"
            })
            .unwrap_or(false);
    let mut cmd = if is_batch {
        let mut c = std::process::Command::new("cmd");
        c.args(["/c", launcher]);
        c
    } else {
        std::process::Command::new(launcher)
    };
    cmd.args(args);
    cmd
}

// --------------------------------------------------------------------------- claude (rate_limit_event)

/// Where the windows a claude run of `family` was told are kept: one file per family, so two runs of a
/// panel never write the same one.
fn claude_cache_path(dir: &Path, family: &str) -> PathBuf {
    dir.join(format!(".cache-claude-login-{family}.json"))
}

/// Keep the windows a run on the Anthropic sign-in was told in its `rate_limit_event` (`info`), for the
/// QUOTA column, the draw and the verdict. Nothing is asked for: the event comes with every run.
pub(crate) fn record_claude_windows(model: &str, info: &Value) {
    if !fetch_allowed() {
        return;
    }
    if let Some(dir) = budget_dir() {
        record_claude_windows_in(&dir, model, info, Utc::now());
    }
}

/// [`record_claude_windows`] into `dir`. Of the event only each window's name, used share and reset
/// are kept.
fn record_claude_windows_in(dir: &Path, model: &str, info: &Value, now: DateTime<Utc>) {
    let Some(windows) = info["unifiedWindows"].as_object() else {
        return;
    };
    let kept: serde_json::Map<String, Value> = windows
        .iter()
        .filter(|(_, w)| w["utilization"].is_number() && w["resetsAt"].is_number())
        .map(|(name, w)| {
            let w = json!({ "utilization": w["utilization"], "resetsAt": w["resetsAt"] });
            (name.clone(), w)
        })
        .collect();
    if kept.is_empty() {
        return;
    }
    let path = claude_cache_path(dir, &claude_family(model));
    write_cache(Some(&path), now, &Value::Object(kept).to_string());
}

/// The windows of the Anthropic sign-in for `model`. `five_hour` and `seven_day` are the account's, so
/// the newest reading of any family counts; every other window belongs to the model that was told it.
fn claude_windows(plan: &str, model: &str, now: DateTime<Utc>) -> Vec<BudgetWindow> {
    budget_dir()
        .map(|d| claude_windows_in(&d, plan, model, now))
        .unwrap_or_default()
}

fn claude_windows_in(dir: &Path, plan: &str, model: &str, now: DateTime<Utc>) -> Vec<BudgetWindow> {
    let own = claude_family(model);
    let files = match std::fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                c3_core::run_fs::note_unread(dir, false);
            }
            return Vec::new();
        }
    };
    let mut out: Vec<BudgetWindow> = Vec::new();
    for file in files.flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some(family) = name
            .strip_prefix(".cache-claude-login-")
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        let state = read_cache_state(Some(&file.path()));
        let (Some(observed_at), Some(body)) = (state.fetched_at, state.body) else {
            continue;
        };
        let Ok(Value::Object(told)) = serde_json::from_str::<Value>(&body) else {
            continue;
        };
        for (key, w) in &told {
            let Some((name, period_secs)) = claude_window_name(key, family) else {
                continue;
            };
            let shared = matches!(key.as_str(), "five_hour" | "seven_day");
            if !shared && family != own {
                continue;
            }
            let (Some(used), Some(reset)) = (w["utilization"].as_f64(), w["resetsAt"].as_i64())
            else {
                continue;
            };
            let Some(resets_at) = Utc.timestamp_opt(reset, 0).single().filter(|r| *r > now) else {
                continue;
            };
            if !used.is_finite() || used < 0.0 || !observed_not_future(observed_at, now) {
                continue;
            }
            let window = BudgetWindow {
                plan: plan.to_string(),
                name,
                used_ratio: used.min(1.0),
                elapsed_ratio: elapsed_ratio(resets_at, period_secs, now),
                period_secs,
                resets_at,
                source: "claude-event".to_string(),
                observed_at,
                stale: too_old(observed_at, now),
                fresh: observed_fresh(observed_at, now),
                fetch_failure: String::new(),
            };
            match out.iter_mut().find(|o| o.name == window.name) {
                Some(o) if o.observed_at >= window.observed_at => {}
                Some(o) => *o = window,
                None => out.push(window),
            }
        }
    }
    out.sort_by(|a, b| {
        a.period_secs
            .total_cmp(&b.period_secs)
            .then(a.name.len().cmp(&b.name.len()))
    });
    out
}

/// The name and period of a window of the event, by the length its key starts with. The account's are
/// `5h` and `week`; the others are the model's own (measured on Fable runs: `seven_day_overage_included`
/// carries the same share as the usage scope the event says the run claimed).
fn claude_window_name(key: &str, family: &str) -> Option<(String, f64)> {
    let (name, period_secs) = if key.starts_with("five_hour") {
        ("5h", 5.0 * 3600.0)
    } else if key.starts_with("seven_day") {
        ("week", 7.0 * 86_400.0)
    } else {
        return None;
    };
    Some(match key {
        "five_hour" | "seven_day" => (name.to_string(), period_secs),
        _ => (format!("{} ({family})", short_label(name)), period_secs),
    })
}

/// The `agy usage` quota group a roster model draws from.
fn agy_model_group(model: &str) -> &'static str {
    let lower = model.trim().to_ascii_lowercase();
    if lower.starts_with("claude-") || lower.starts_with("gpt-") {
        "Claude and GPT models"
    } else {
        "Gemini Models"
    }
}

// --------------------------------------------------------------------------- openai (codex)

/// The ChatGPT account's 5h / weekly windows. The primary source is today's and yesterday's codex
/// rollouts ([`c3_core::quota::account_window_at`], the same reading the health verdict uses). When
/// that gives nothing - the operator had no Codex session in two days, so the account's window is
/// "forgotten" and the budget would wrongly read as idle - two fallbacks step in, their windows
/// kept only while their reset is still ahead and tagged with the real observation time (so the
/// display can say "seen Nd ago"):
///   1. the newest observation in the rollouts of the last 8 days;
///   2. the recorded quota of the machine-wide health file / ledgers.
fn openai_windows(plan: &str, now: DateTime<Utc>) -> Vec<BudgetWindow> {
    let home = crate::providers::get_codex_home();
    // (F06-4) Every source keeps only windows whose reset is still ahead and ignores a reading whose
    // observation is dated in the future: if the two-day result has no live window (all reset in the
    // past, or it is empty), fall through to the 8-day scan and then the recorded health quota.
    // 1. Today + yesterday (cached; the health verdict's two-day window).
    if let Some(aw) = c3_core::quota::account_window_at(&home, now) {
        let observed = aw.observed_at.with_timezone(&Utc);
        if observed_not_future(observed, now) {
            let w = keep_future(
                windows_from_quota(plan, &aw.quota, observed, "codex-rollout", now),
                now,
            );
            if !w.is_empty() {
                return w;
            }
        }
    }
    // 2. Fallback: the newest observation in the rollouts of the last 8 days.
    if let Some(aw) = c3_core::quota::account_window_within(&home, now, 8) {
        let observed = aw.observed_at.with_timezone(&Utc);
        if observed_not_future(observed, now) {
            let w = keep_future(
                windows_from_quota(plan, &aw.quota, observed, "codex-rollout-8d", now),
                now,
            );
            if !w.is_empty() {
                return w;
            }
        }
    }
    // 3. Fallback: the recorded quota of the machine-wide health file / ledgers.
    if let Some(ew) = openai_recorded_window(now) {
        let observed = ew.observed_at.with_timezone(&Utc);
        if observed_not_future(observed, now) {
            let w = keep_future(
                windows_from_quota(plan, &ew.quota, observed, "codex-recorded", now),
                now,
            );
            if !w.is_empty() {
                return w;
            }
        }
    }
    Vec::new()
}

/// Whether an observation at `observed_at` is NOT dated in the future beyond a few minutes of clock
/// skew (F06-4: a future-dated reading is ignored - it would otherwise win a merge and hide a real
/// one, and its "elapsed" would be nonsense).
fn observed_not_future(observed_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    (now - observed_at).num_seconds() >= -300
}

/// Keep only the windows whose reset is still ahead of `now` (a fallback reading of a window that
/// already reset carries no usage info for the current period).
fn keep_future(windows: Vec<BudgetWindow>, now: DateTime<Utc>) -> Vec<BudgetWindow> {
    windows.into_iter().filter(|w| w.resets_at > now).collect()
}

/// The built-in openai endpoint's most recent recorded window from the machine-wide health file and
/// its ledgers (never the network). `None` when health is off, there is no record, or none names a
/// window.
fn openai_recorded_window(now: DateTime<Utc>) -> Option<c3_core::quota::EndpointWindow> {
    let home = crate::providers::get_codex_home();
    let hp = c3_core::health::machine_health_path(&home)?;
    let consults = c3_core::health::machine_endpoint_consults_all(&hp);
    let fp = c3_core::health::builtin_openai_fingerprint();
    c3_core::quota::endpoint_window_at(&consults, &[&fp], &fp, now)
}

/// Convert a recorded `{primary, secondary}` quota (used_percent / window_minutes / resets_at ISO)
/// into budget windows; `elapsed = 1 - (resets - now) / window_minutes`.
fn windows_from_quota(
    plan: &str,
    quota: &Value,
    observed_at: DateTime<Utc>,
    source: &str,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    let mut out = Vec::new();
    for (kind, key) in ["primary", "secondary"].into_iter().enumerate() {
        let w = &quota[key];
        if !w.is_object() {
            continue;
        }
        let used = match c3_core::quota::finite_percent(&w["used_percent"]) {
            Some(f) => f,
            None => continue,
        };
        let minutes = w["window_minutes"].as_i64();
        let resets_at = match w["resets_at"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        {
            Some(r) => r.with_timezone(&Utc),
            None => continue,
        };
        let period_secs = match minutes {
            Some(m) if m > 0 => (m * 60) as f64,
            _ => 0.0,
        };
        let elapsed = if period_secs > 0.0 {
            elapsed_ratio(resets_at, period_secs, now)
        } else {
            0.0
        };
        // (R5) each window keeps its OWN observation instant (primary_observed_at /
        // secondary_observed_at), so a recent primary reading never makes a retained OLD weekly
        // reading look fresh and raise a routing weight above 1. Fall back to the aggregate
        // observed_at only for a legacy record that carries no per-window instant.
        let win_observed = quota
            .get(c3_core::quota::WINDOW_AT_KEYS[kind])
            .and_then(|v| v.as_str())
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|t| t.with_timezone(&Utc))
            .unwrap_or(observed_at);
        out.push(BudgetWindow {
            plan: plan.to_string(),
            name: c3_core::quota::window_name(minutes, true),
            used_ratio: used / 100.0,
            elapsed_ratio: elapsed,
            period_secs,
            resets_at,
            source: source.to_string(),
            observed_at: win_observed,
            stale: false,
            fresh: observed_fresh(win_observed, now),
            fetch_failure: String::new(),
        });
    }
    out
}

// --------------------------------------------------------------------------- kimi (/usages)

/// The kimi coding plan's 5h and month windows. Cached under `<codex home>/c3-budget/.cache-<plan>.json`
/// for [`CACHE_SECS`]; `network == false` reads the cache only.
fn kimi_windows(
    plan: &str,
    entries: &[RosterEntry],
    now: DateTime<Utc>,
    network: bool,
) -> LiveRead {
    let env_key = endpoint_env_key(entries, "api.kimi.ai", KIMI_ENV_KEY_DEFAULT);
    // (F07-1) a cached body carries the cache's fetch time as its real observation time.
    live_read(
        cache_path("kimi", plan).as_deref(),
        now,
        network,
        &env_key,
        || {
            let token = env_token(&env_key)?;
            Some(keyed_get("https://api.kimi.ai/coding/v1/usages", &token, &[]).and_then(json_body))
        },
        |body, observed_at| parse_kimi(body, plan, observed_at, now),
    )
}

/// Parse the kimi `/usages` body into the 5h and month windows.
fn parse_kimi(
    body: &str,
    plan: &str,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let u = &v["usages"];
    let mut out = Vec::new();
    if let Some(w) = kimi_window(plan, &u["limit_5h"], "5h", Some(300), observed_at, now) {
        out.push(w);
    }
    if let Some(w) = kimi_window(
        plan,
        &u["limit_month_total"],
        "month",
        None,
        observed_at,
        now,
    ) {
        out.push(w);
    }
    out
}

/// One kimi usage window: `{used_ratio, reset_time}`. `period_min` fixes the period (5h); `None`
/// (month) computes it as `reset_time` minus one calendar month. `observed_at` is the reading's real
/// observation time (the cache fetch time, or `now` for a fresh fetch).
fn kimi_window(
    plan: &str,
    obj: &Value,
    name: &str,
    period_min: Option<i64>,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Option<BudgetWindow> {
    let used = obj["used_ratio"].as_f64()?;
    let resets_at = obj["reset_time"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())?
        .with_timezone(&Utc);
    // (F03-10) A live window whose reset is already past describes a finished period (the new one
    // starts at 0 and only a fresh reading knows it): drop it, so a snapshot or "no data" applies.
    if resets_at <= now {
        return None;
    }
    let period_secs = match period_min {
        Some(m) => (m * 60) as f64,
        None => (resets_at - minus_one_month(resets_at)).num_seconds() as f64,
    };
    Some(BudgetWindow {
        plan: plan.to_string(),
        name: name.to_string(),
        used_ratio: used,
        elapsed_ratio: elapsed_ratio(resets_at, period_secs, now),
        period_secs,
        resets_at,
        source: "kimi-usages".to_string(),
        observed_at,
        stale: false,
        fresh: observed_fresh(observed_at, now),
        fetch_failure: String::new(),
    })
}

// --------------------------------------------------------------------------- z.ai (quota/limit)

/// The z.ai (GLM coding) plan's 5-hour token window. Cached under
/// `<codex home>/c3-budget/.cache-<plan>.json` for [`CACHE_SECS`]; `network == false` reads the
/// cache only.
fn zai_windows(plan: &str, entries: &[RosterEntry], now: DateTime<Utc>, network: bool) -> LiveRead {
    let env_key = endpoint_env_key(entries, "api.z.ai", ZAI_ENV_KEY_DEFAULT);
    // (F07-1) a cached body is observed at the cache's fetch time, not now.
    live_read(
        cache_path("zai", plan).as_deref(),
        now,
        network,
        &env_key,
        || {
            let token = env_token(&env_key)?;
            Some(
                keyed_get(
                    "https://api.z.ai/api/monitor/usage/quota/limit",
                    &token,
                    &[],
                )
                .and_then(json_body)
                .and_then(zai_body_check),
            )
        },
        |body, observed_at| parse_zai(body, plan, observed_at, now),
    )
}

/// (0.2.16, F02-3) A z.ai answer that came back 200 but says it failed (`success: false`): its
/// `code` 401/403 is a rejected key, 429 quota, anything else an error. Never the message text.
fn zai_body_check(body: String) -> Result<String, String> {
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    if v.get("success").and_then(|s| s.as_bool()) == Some(false) {
        return Err(match v.get("code").and_then(|c| c.as_i64()) {
            Some(401) | Some(403) => "auth".to_string(),
            Some(429) => "quota".to_string(),
            _ => "error".to_string(),
        });
    }
    Ok(body)
}

/// Parse the z.ai quota/limit body into the 5-hour token window. `data.limits[]` holds a
/// `TOKENS_LIMIT` item (the 5-hour model-token window: `percentage` used, `nextResetTime` in epoch
/// ms) and a `TIME_LIMIT` item (a monthly MCP-tools allowance, NOT a model quota - ignored).
fn parse_zai(
    body: &str,
    plan: &str,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let limits = match v["data"]["limits"].as_array() {
        Some(a) => a,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for item in limits {
        if item["type"].as_str() == Some("TOKENS_LIMIT") {
            if let Some(w) = zai_window(plan, item, observed_at, now) {
                out.push(w);
            }
        }
    }
    out
}

/// One z.ai `TOKENS_LIMIT` item -> the `5h` window: `{percentage (0-100), nextResetTime (epoch ms)}`.
fn zai_window(
    plan: &str,
    obj: &Value,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Option<BudgetWindow> {
    let pct = c3_core::quota::finite_percent(&obj["percentage"])?;
    let resets_at = epoch_ms(obj["nextResetTime"].as_i64()?)?;
    // (F03-10) A live window past its reset carries no usage info for the current period: drop it.
    if resets_at <= now {
        return None;
    }
    let period_secs = 5.0 * 3600.0;
    Some(BudgetWindow {
        plan: plan.to_string(),
        name: "5h".to_string(),
        used_ratio: pct / 100.0,
        elapsed_ratio: elapsed_ratio(resets_at, period_secs, now),
        period_secs,
        resets_at,
        source: "zai-quota".to_string(),
        observed_at,
        stale: false,
        fresh: observed_fresh(observed_at, now),
        fetch_failure: String::new(),
    })
}

// --------------------------------------------------------------------------- minimax (token_plan/remains)

/// The MiniMax M Plan's 5-hour and weekly windows. Cached under
/// `<codex home>/c3-budget/.cache-minimax-<plan>.json` for [`CACHE_SECS`]; `network == false` reads
/// the cache only.
fn minimax_windows(
    plan: &str,
    entries: &[RosterEntry],
    now: DateTime<Utc>,
    network: bool,
) -> LiveRead {
    let env_key = endpoint_env_key(entries, "api.minimax.io", MINIMAX_ENV_KEY_DEFAULT);
    live_read(
        cache_path("minimax", plan).as_deref(),
        now,
        network,
        &env_key,
        || {
            let token = env_token(&env_key)?;
            Some(
                keyed_get(
                    "https://api.minimax.io/v1/token_plan/remains",
                    &token,
                    &[("Content-Type", "application/json")],
                )
                .and_then(json_body)
                .and_then(minimax_body_check),
            )
        },
        |body, observed_at| parse_minimax(body, plan, observed_at, now),
    )
}

/// (0.2.16, F02-3 / F03-4) A MiniMax answer that came back 200 with a non-zero
/// `base_resp.status_code`: 1004 is a rejected key, 1002 / 1039 (rate limits) and 1008 (balance)
/// are quota, anything else an error. A failed answer never replaces the last good cache.
fn minimax_body_check(body: String) -> Result<String, String> {
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    match v
        .get("base_resp")
        .and_then(|b| b.get("status_code"))
        .and_then(|c| c.as_i64())
    {
        None | Some(0) => Ok(body),
        Some(1004) => Err("auth".to_string()),
        Some(1002) | Some(1008) | Some(1039) => Err("quota".to_string()),
        Some(_) => Err("error".to_string()),
    }
}

/// Parse the MiniMax `/v1/token_plan/remains` body into the 5-hour and weekly windows.
fn parse_minimax(
    body: &str,
    plan: &str,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    if v.get("base_resp")
        .and_then(|b| b.get("status_code"))
        .and_then(|c| c.as_i64())
        .is_some_and(|code| code != 0)
    {
        return Vec::new();
    }
    let remains = match v["model_remains"].as_array() {
        Some(a) if !a.is_empty() => a,
        _ => return Vec::new(),
    };
    let item = remains
        .iter()
        .find(|m| m["model_name"].as_str() == Some("general"))
        .unwrap_or(&remains[0]);
    let mut out = Vec::new();
    if let Some(w) = minimax_window(
        plan,
        item,
        "5h",
        "start_time",
        "end_time",
        "current_interval_remaining_percent",
        5.0 * 3600.0,
        observed_at,
        now,
    ) {
        out.push(w);
    }
    if let Some(w) = minimax_window(
        plan,
        item,
        "week",
        "weekly_start_time",
        "weekly_end_time",
        "current_weekly_remaining_percent",
        7.0 * 86_400.0,
        observed_at,
        now,
    ) {
        out.push(w);
    }
    out
}

/// One MiniMax `model_remains` window (`remaining%` -> `used_ratio`, `start/end` epoch ms).
#[allow(clippy::too_many_arguments)]
fn minimax_window(
    plan: &str,
    obj: &Value,
    name: &str,
    start_key: &str,
    end_key: &str,
    rem_key: &str,
    default_period_secs: f64,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Option<BudgetWindow> {
    let rem = c3_core::quota::finite_percent(&obj[rem_key])?;
    let end_ms = obj[end_key].as_i64()?;
    let resets_at = epoch_ms(end_ms)?;
    if resets_at <= now {
        return None;
    }
    let period_secs = match obj[start_key].as_i64() {
        Some(start_ms) if end_ms > start_ms => (end_ms - start_ms) as f64 / 1000.0,
        _ => default_period_secs,
    };
    let used_ratio = ((100.0 - rem) / 100.0).clamp(0.0, 1.0);
    Some(BudgetWindow {
        plan: plan.to_string(),
        name: name.to_string(),
        used_ratio,
        elapsed_ratio: elapsed_ratio(resets_at, period_secs, now),
        period_secs,
        resets_at,
        source: "minimax-remains".to_string(),
        observed_at,
        stale: false,
        fresh: observed_fresh(observed_at, now),
        fetch_failure: String::new(),
    })
}

// --------------------------------------------------------------------------- muse (usage --json)

/// The Meta Muse Code plan's 5-hour and weekly windows. Cached under
/// `<codex home>/c3-budget/.cache-<plan>.json` for [`CACHE_SECS`]; `network == false` reads the
/// cache only (the probe spawns `muse usage --json`, which makes no model turn).
fn muse_windows(plan: &str, now: DateTime<Utc>, network: bool) -> LiveRead {
    // (F07-1) a cached body is observed at the cache's fetch time, not now.
    live_read(
        cache_path("muse", plan).as_deref(),
        now,
        network,
        "",
        muse_get,
        |body, observed_at| parse_muse(body, plan, observed_at, now),
    )
}

/// Run `muse usage --json` (the muse launcher resolved as every muse turn resolves it) bounded to
/// ~10 s: `None` when there is no launcher (nothing was tried), else its stdout on a clean exit or
/// (0.2.16) the class of the failure - `timeout` (or a start that failed), `error` for a non-zero
/// exit, `malformed` for output that is not JSON.
fn muse_get() -> Option<Result<String, String>> {
    let launcher = crate::providers::resolve_engine_launcher("muse", "")
        .ok()
        .flatten()
        .filter(|l| !l.trim().is_empty())?;
    Some(
        match crate::providers::run_with_timeout(&launcher, &["usage", "--json"], HTTP_TIMEOUT) {
            None => Err("timeout".to_string()),
            Some((0, out, _err)) => json_body(out),
            Some(_) => Err("error".to_string()),
        },
    )
}

/// Parse the `muse usage --json` body into the 5-hour and weekly windows. Before the first use in a
/// window `allowance` is null (`reason: "server_sent_no_usage"`) -> no windows (the snapshot, if any,
/// still applies). A populated `allowance` carries `window` (5h) and `weekly`, each
/// `{usedPercent (0-100), resetsAtMs (epoch ms)}`.
fn parse_muse(
    body: &str,
    plan: &str,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let allowance = &v["allowance"];
    if !allowance.is_object() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(w) = muse_window(
        plan,
        &allowance["window"],
        "5h",
        5.0 * 3600.0,
        observed_at,
        now,
    ) {
        out.push(w);
    }
    if let Some(w) = muse_window(
        plan,
        &allowance["weekly"],
        "week",
        7.0 * 86_400.0,
        observed_at,
        now,
    ) {
        out.push(w);
    }
    out
}

/// One muse allowance window: `{usedPercent (0-100), resetsAtMs (epoch ms)}` over a fixed period.
fn muse_window(
    plan: &str,
    obj: &Value,
    name: &str,
    period_secs: f64,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Option<BudgetWindow> {
    let pct = c3_core::quota::finite_percent(&obj["usedPercent"])?;
    let resets_at = epoch_ms(obj["resetsAtMs"].as_i64()?)?;
    // (F03-10) A live window past its reset carries no usage info for the current period: drop it.
    if resets_at <= now {
        return None;
    }
    Some(BudgetWindow {
        plan: plan.to_string(),
        name: name.to_string(),
        used_ratio: pct / 100.0,
        elapsed_ratio: elapsed_ratio(resets_at, period_secs, now),
        period_secs,
        resets_at,
        source: "muse-usage".to_string(),
        observed_at,
        stale: false,
        fresh: observed_fresh(observed_at, now),
        fetch_failure: String::new(),
    })
}

// --------------------------------------------------------------------------- agy (usage)

fn agy_cache_plan(plan: &str) -> String {
    let base = if plan.is_empty() { "account" } else { plan };
    let acct = std::env::var("AGY_ACCOUNT").unwrap_or_default();
    let acct = acct.trim();
    if acct.is_empty() {
        base.to_string()
    } else {
        let slug: String = acct
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("{base}-{slug}")
    }
}

/// The Antigravity (`agy`) plan's 5-hour and weekly windows. Cached under
/// `<codex home>/c3-budget/.cache-agy-<plan>.json` for [`CACHE_SECS`]; `network == false` reads
/// the cache only (the probe spawns `agy usage`, bounded to [`AGY_USAGE_TIMEOUT`]).
fn agy_windows(plan: &str, entries: &[RosterEntry], now: DateTime<Utc>, network: bool) -> LiveRead {
    let group = entries
        .iter()
        .find(|e| is_agy(e))
        .map(|e| agy_model_group(&e.model))
        .unwrap_or("Gemini Models");
    live_read(
        cache_path("agy", &agy_cache_plan(plan)).as_deref(),
        now,
        network,
        "",
        agy_get,
        |body, observed_at| parse_agy(body, plan, group, observed_at, now),
    )
}

/// Run `agy usage` bounded to [`AGY_USAGE_TIMEOUT`] with tree kill and host-marker scrubbing:
/// `None` when there is no launcher (nothing was tried), else its stdout on a clean exit or
/// (0.2.16, W2b-5) `timeout` / `error` - a failure the cache then remembers for
/// [`FAILURE_CACHE_SECS`], so the next lookup does not wait 30 s again.
fn agy_get() -> Option<Result<String, String>> {
    let launcher = crate::providers::resolve_engine_launcher("agy", "")
        .ok()
        .flatten()
        .filter(|l| !l.trim().is_empty())?;
    Some(agy_run(launcher))
}

fn agy_run(launcher: String) -> Result<String, String> {
    let ran = crate::bounded::within(AGY_USAGE_TIMEOUT, move || {
        let mut cmd = launcher_command(&launcher, &["usage"]);
        cmd.stdin(std::process::Stdio::null());
        crate::engines::scrub_host_markers(&mut cmd);
        let Ok(out) = crate::bounded::run_registered(cmd) else {
            return Some(Err("error".to_string()));
        };
        if !out.status.success() {
            return Some(Err("error".to_string()));
        }
        Some(Ok(String::from_utf8_lossy(&out.stdout).into_owned()))
    });
    // `within` answers `None` only when the deadline passed (the probe's tree was stopped).
    ran.unwrap_or_else(|| Err("timeout".to_string()))
}

/// Parse `agy usage` tab-separated lines (`group \t label \t remaining% \t reset_rfc3339`) for
/// `group`. An EMPTY reset (agy 1.6.4) or epoch 0 (`1970-01-01T00:00:00Z`, earlier versions) means
/// that there is none: the window has not started, its clock runs from the first use. A window that
/// agy reports as `disabled` instead of a percentage (the 5-hour one, once the weekly limit is hit)
/// says nothing and is left out. (0.2.16, W2b-6) the reported percentage is kept (`used = 100 - remaining`) and only the elapsed
/// share is 0; such a window never blocks (no reset ahead) and is never held.
fn parse_agy(
    body: &str,
    plan: &str,
    group: &str,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Vec<BudgetWindow> {
    let mut out = Vec::new();
    for line in body.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 4 {
            continue;
        }
        if !parts[0].trim().eq_ignore_ascii_case(group) {
            continue;
        }
        let (name, period_secs) = match parts[1].trim() {
            "Five Hour Limit Remaining" => ("5h", 5.0 * 3600.0),
            "Weekly Limit Remaining" => ("week", 7.0 * 86_400.0),
            _ => continue,
        };
        let rem_str = parts[2].trim();
        let Some(num_str) = rem_str.strip_suffix('%') else {
            continue;
        };
        let Ok(remaining) = num_str.trim().parse::<f64>() else {
            continue;
        };
        if !remaining.is_finite() || !(0.0..=100.0).contains(&remaining) {
            continue;
        }
        let resets_at = match parts[3].trim() {
            "" => DateTime::<Utc>::UNIX_EPOCH,
            raw => match DateTime::parse_from_rfc3339(raw) {
                Ok(t) => t.with_timezone(&Utc),
                Err(_) => continue,
            },
        };
        let used_ratio = ((100.0 - remaining) / 100.0).clamp(0.0, 1.0);
        // (W2b-6) epoch 0 is an unknown reset, not a reset already passed: the percentage stands.
        let elapsed_ratio = if resets_at == DateTime::<Utc>::UNIX_EPOCH {
            0.0
        } else if resets_at <= now {
            continue;
        } else {
            elapsed_ratio(resets_at, period_secs, now)
        };
        out.push(BudgetWindow {
            plan: plan.to_string(),
            name: name.to_string(),
            used_ratio,
            elapsed_ratio,
            period_secs,
            resets_at,
            source: "agy-usage".to_string(),
            observed_at,
            stale: false,
            fresh: observed_fresh(observed_at, now),
            fetch_failure: String::new(),
        });
    }
    out.sort_by_key(|w| if w.name == "5h" { 0 } else { 1 });
    out
}

// --------------------------------------------------------------------------- snapshot

/// The snapshot file of a plan: `<codex home>/c3-budget/<plan>.json`.
fn snapshot_windows(plan: &str, now: DateTime<Utc>) -> Vec<BudgetWindow> {
    if plan.is_empty() {
        return Vec::new();
    }
    let path = match snapshot_path(plan) {
        Some(p) => p,
        None => return Vec::new(),
    };
    let Some(v) = read_json(&path).ok().flatten() else {
        return Vec::new();
    };
    match window_from_snapshot(plan, &v, now) {
        Some(w) => vec![w],
        None => Vec::new(),
    }
}

/// `{window, used_ratio, resets_at, observed_at, period_days?}` -> a window; `elapsed_ratio` is
/// computed live, `stale` from `observed_at` vs [`STALE_DAYS`].
fn window_from_snapshot(plan: &str, v: &Value, now: DateTime<Utc>) -> Option<BudgetWindow> {
    let window = v["window"].as_str().unwrap_or("month").to_string();
    let used = v["used_ratio"].as_f64()?;
    let resets_at = v["resets_at"]
        .as_str()
        .and_then(parse_when)
        .map(|r| r.with_timezone(&Utc))?;
    let observed_at = v["observed_at"]
        .as_str()
        .and_then(parse_when)
        .map(|r| r.with_timezone(&Utc))
        .unwrap_or(now);
    let period_secs = match v["period_days"].as_i64() {
        Some(d) if d > 0 => (d * 86_400) as f64,
        _ => default_period_secs(&window, resets_at),
    };
    // Stale: observed too long ago, OR the window it describes has already reset (the figure
    // belongs to a finished period; the new one starts at 0 and only a fresh reading knows it).
    let stale = too_old(observed_at, now) || resets_at <= now;
    Some(BudgetWindow {
        plan: plan.to_string(),
        name: window,
        used_ratio: used,
        elapsed_ratio: elapsed_ratio(resets_at, period_secs, now),
        period_secs,
        resets_at,
        source: "snapshot".to_string(),
        observed_at,
        stale,
        // A hand-written snapshot is never "fresh" unless it was written within the hour: it may
        // hold / penalize, but it does not boost a seat (F06-4/F07-1).
        fresh: observed_fresh(observed_at, now),
        fetch_failure: String::new(),
    })
}

/// The period of a named window without an explicit `period_days`.
fn default_period_secs(window: &str, resets_at: DateTime<Utc>) -> f64 {
    match window {
        "week" | "wk" => 7.0 * 86_400.0,
        "5h" => 5.0 * 3600.0,
        "day" | "daily" => 86_400.0,
        _ => (resets_at - minus_one_month(resets_at)).num_seconds() as f64, // month
    }
}

// --------------------------------------------------------------------------- shared math / io

/// An epoch-milliseconds instant (z.ai `nextResetTime`, muse `resetsAtMs`) as a UTC datetime.
fn epoch_ms(ms: i64) -> Option<DateTime<Utc>> {
    Utc.timestamp_millis_opt(ms).single()
}

/// `1 - (resets - now) / period`, clamped to 0..1.
fn elapsed_ratio(resets_at: DateTime<Utc>, period_secs: f64, now: DateTime<Utc>) -> f64 {
    if period_secs <= 0.0 {
        return 0.0;
    }
    let remain = (resets_at - now).num_seconds() as f64;
    (1.0 - remain / period_secs).clamp(0.0, 1.0)
}

/// `dt` minus one calendar month (the day clamped to the shorter month's length).
fn minus_one_month(dt: DateTime<Utc>) -> DateTime<Utc> {
    let (y, m) = (dt.year(), dt.month());
    let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let day = dt.day().min(days_in_month(py, pm));
    Utc.with_ymd_and_hms(py, pm, day, dt.hour(), dt.minute(), dt.second())
        .single()
        .unwrap_or(dt)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let first_next = chrono::NaiveDate::from_ymd_opt(ny, nm, 1).unwrap();
    let first_this = chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    (first_next - first_this).num_days() as u32
}

/// Parse an ISO datetime, or a bare `YYYY-MM-DD` (taken as `T00:00:00Z`). An instant without
/// seconds is accepted too: `YYYY-MM-DDTHH:MMZ` (UTC) and `YYYY-MM-DDTHH:MM+HH:MM` (offset), which
/// RFC 3339 itself rejects.
pub fn parse_when(s: &str) -> Option<DateTime<chrono::FixedOffset>> {
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d);
    }
    // A minute-precision instant (no seconds): `...THH:MMZ` is UTC, `...THH:MM+HH:MM` carries its
    // own offset. RFC 3339 requires the seconds, so these fall through to here.
    if let Ok(nd) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%MZ") {
        return Some(Utc.from_utc_datetime(&nd).fixed_offset());
    }
    if let Ok(d) = DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M%:z") {
        return Some(d);
    }
    // bare date, taken as `T00:00:00Z`.
    if let Ok(nd) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        let dt = nd.and_hms_opt(0, 0, 0)?;
        return Some(Utc.from_utc_datetime(&dt).fixed_offset());
    }
    None
}

/// `<codex home>/c3-budget`.
fn budget_dir() -> Option<PathBuf> {
    let home = crate::providers::get_codex_home();
    if home.is_empty() {
        return None;
    }
    Some(Path::new(&home).join("c3-budget"))
}

fn snapshot_path(plan: &str) -> Option<PathBuf> {
    budget_dir().map(|d| d.join(format!("{plan}.json")))
}

/// The live-reading cache of one source on one plan: `.cache-<source>-<plan>.json`. Keyed by source
/// AND plan so two sources that happen to share a plan slug never read each other's cached body.
fn cache_path(source: &str, plan: &str) -> Option<PathBuf> {
    budget_dir().map(|d| d.join(format!(".cache-{source}-{plan}.json")))
}

/// What a live-reading cache file holds: the last GOOD reading (`fetched_at`, `body`) and, after
/// it, (0.2.16) the last FAILED refresh (`failed_at`, its one-word class `failure`, and for a keyed
/// GET the NAME of the env var whose key it sent - never the value).
#[derive(Debug, Clone, Default)]
struct CacheState {
    fetched_at: Option<DateTime<Utc>>,
    body: Option<String>,
    failed_at: Option<DateTime<Utc>>,
    failure: String,
    key_env: String,
}

fn rfc3339_at(v: &Value) -> Option<DateTime<Utc>> {
    v.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.with_timezone(&Utc))
}

/// The JSON of a file of the budget directory: `Ok(None)` when there is none, `Err` when it is there and
/// cannot be used (named to [`c3_core::run_fs::noting_unread`]).
fn read_json(path: &Path) -> Result<Option<Value>, ()> {
    match c3_core::run_fs::read_bounded(path) {
        Ok(b) => serde_json::from_slice(&b).map(Some).map_err(|_| {
            c3_core::run_fs::note_unread(path, false);
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// Read a live-reading cache file (missing: an empty state; not usable: one whose `failure` says so).
fn read_cache_state(path: Option<&Path>) -> CacheState {
    let v = match path.map(read_json) {
        Some(Ok(Some(v))) => v,
        Some(Err(())) => {
            return CacheState {
                failure: "unreadable".to_string(),
                ..CacheState::default()
            }
        }
        _ => return CacheState::default(),
    };
    let fetched_at = rfc3339_at(&v["fetched_at"]);
    let body = v["body"].as_str().map(|s| s.to_string());
    let failed_at = rfc3339_at(&v["failed_at"]);
    let failure = v["failure"].as_str().unwrap_or("").to_string();
    CacheState {
        fetched_at: fetched_at.filter(|_| body.is_some()),
        body: body.filter(|_| fetched_at.is_some()),
        failed_at: failed_at.filter(|_| !failure.is_empty()),
        failure: if failed_at.is_some() {
            failure
        } else {
            String::new()
        },
        key_env: v["key_env"].as_str().unwrap_or("").to_string(),
    }
}

/// Why the file at `path` must not be written over: a regular file that cannot be read may hold a
/// reading. A pipe or the like holds none, and what does not parse is no reading.
fn kept_unread(path: &Path) -> Option<String> {
    match std::fs::metadata(path) {
        Ok(m) if !m.is_file() => return None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        _ => {}
    }
    match c3_core::run_fs::read_bounded(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Some(format!(
            "the quota reading {} cannot be used ({}) and is left as it is - move it away",
            path.display(),
            c3_core::one_line(&e.to_string())
        )),
        _ => None,
    }
}

/// Every cache of a live reading is written here. One that is [`kept_unread`] stays, said once a process.
fn write_cache_value(path: &Path, v: &Value) {
    static SAID: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    if let Some(why) = kept_unread(path) {
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if !said.iter().any(|p| p == path) {
            said.push(path.to_path_buf());
            eprintln!("c3: warning: {why}");
        }
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text = serde_json::to_string(v).unwrap_or_default();
    let _ = c3_core::store::write_text_atomic(path, text.as_bytes());
}

/// Record a good reading (it clears any recorded failure).
fn write_cache(path: Option<&Path>, now: DateTime<Utc>, body: &str) {
    if let Some(path) = path {
        write_cache_value(
            path,
            &json!({ "fetched_at": now.to_rfc3339(), "body": body }),
        );
    }
}

/// (0.2.16) Record a failed refresh, keeping the last good reading of `prev` as it was.
fn write_cache_failure(
    path: Option<&Path>,
    prev: &CacheState,
    now: DateTime<Utc>,
    failure: &str,
    key_env: &str,
) {
    let Some(path) = path else {
        return;
    };
    let mut v = json!({ "failed_at": now.to_rfc3339(), "failure": failure });
    if !key_env.is_empty() {
        v["key_env"] = json!(key_env);
    }
    if let (Some(at), Some(body)) = (prev.fetched_at, prev.body.as_deref()) {
        v["fetched_at"] = json!(at.to_rfc3339());
        v["body"] = json!(body);
    }
    write_cache_value(path, &v);
}

#[cfg(test)]
thread_local! {
    /// (0.2.16) A unit test reads no vendor and starts no usage probe unless it opts in on its own
    /// thread: a walk or a verdict now reads the live windows, and the machine running the tests
    /// may hold real keys and launchers.
    pub(crate) static TEST_FETCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this run may read the machine's own vendor state. (0.2.16) A run in test mode
/// (`CODEX_CONSULT_TEST_MODE`: the c3-cli tests, the harnesses) reads the cached windows only - it
/// never sends a test's fake key to a vendor, nor the machine's real key, nor starts the machine's
/// own `agy` / `muse` usage probe, nor reads the machine's own Grok log (an explicit `GROK_HOME`
/// only) - unless `CODEX_CONSULT_TEST_BUDGET_NETWORK=on`. Outside test mode: always.
fn machine_reads_allowed() -> bool {
    #[cfg(test)]
    {
        TEST_FETCH.with(|c| c.get())
    }
    #[cfg(not(test))]
    {
        !c3_core::test_hooks::mode_on()
            || c3_core::test_hooks::hook("CODEX_CONSULT_TEST_BUDGET_NETWORK")
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("on"))
    }
}

/// (0.2.16, F06-1) Whether this process is a reviewer or worker child C3 started, or runs inside a
/// throwaway reviewer worktree - the run guard's own condition ([`crate::engines::run_refusal`];
/// C3's maintenance role outside such a worktree is not, the maintenance pass is C3's own process).
/// There C3 reads what is cached and asks nobody: no vendor quota read, no cache or failure record
/// written, no usage or sign-in probe started. Always `false` in c3's own unit tests, which may
/// themselves run inside a C3 worker.
pub fn in_reading_child() -> bool {
    #[cfg(test)]
    {
        false
    }
    #[cfg(not(test))]
    {
        crate::engines::run_refusal().is_some()
    }
}

/// Whether a live read may reach the vendor (or start the local usage probe) and write its cache:
/// the machine's own state may be read ([`machine_reads_allowed`]) and (F06-1) this is no reading
/// child ([`in_reading_child`]). When it may not, [`live_read`] uses the kept reading and writes
/// nothing.
fn fetch_allowed() -> bool {
    fetch_allowed_from(machine_reads_allowed(), in_reading_child())
}

/// [`fetch_allowed`] over its two answers.
fn fetch_allowed_from(machine_reads: bool, in_child: bool) -> bool {
    machine_reads && !in_child
}

/// (0.2.16, F06-1) A vendor quota URL as this run sends it: in test mode only,
/// `CODEX_CONSULT_TEST_BUDGET_BASE` (`http://127.0.0.1:<port>`, a test's loopback stub) replaces its
/// scheme and host and keeps the path. Never honoured outside test mode, and (0.2.17, F08-2) only
/// for a plain-http base on a loopback IP literal - the roster's rule for test base URLs
/// ([`c3_core::roster_ext::is_http_loopback_base`]); any other base keeps the vendor URL, so the
/// bearer token never leaves for another host.
fn vendor_url(url: &str) -> String {
    let Some(base) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_BUDGET_BASE")
        .map(|b| b.trim().trim_end_matches('/').to_string())
        .filter(|b| c3_core::roster_ext::is_http_loopback_base(b))
    else {
        return url.to_string();
    };
    let path = url
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|i| &rest[i..]))
        .unwrap_or("/");
    format!("{base}{path}")
}

/// What one live source read: its windows, and (0.2.16) the one-word class of its last failed
/// refresh (`""` when the last refresh worked, or none was tried).
struct LiveRead {
    windows: Vec<BudgetWindow>,
    failure: String,
}

/// [`plan_windows_and_failure`]'s step over one live source: the windows when it has any; the
/// first recorded failure is kept for the caller either way.
fn take_read(read: LiveRead, failure: &mut String) -> Option<Vec<BudgetWindow>> {
    if failure.is_empty() {
        *failure = read.failure;
    }
    (!read.windows.is_empty()).then_some(read.windows)
}

/// (0.2.16, F03-4 / F02-3 / W2b-5) One live source through its cache file:
/// - a good reading younger than [`CACHE_SECS`] is used as it is (observed at its fetch time);
/// - `network == false`, or a failure younger than [`FAILURE_CACHE_SECS`]: no new read - the last
///   good reading is used (with the recorded failure, if any);
/// - otherwise `fetch` reads the vendor: `None` = nothing could be tried (no key, no launcher - no
///   windows, as before); `Ok(body)` is cached and parsed; `Err(class)` is recorded (the last good
///   reading stays in the file) and the last good reading is used, marked with the class.
///
/// `parse(body, observed_at)` turns a body into windows. A kept reading keeps its real
/// observation time and becomes `stale` once older than [`STALE_DAYS`].
fn live_read(
    cache: Option<&Path>,
    now: DateTime<Utc>,
    network: bool,
    key_env: &str,
    fetch: impl FnOnce() -> Option<Result<String, String>>,
    parse: impl Fn(&str, DateTime<Utc>) -> Vec<BudgetWindow>,
) -> LiveRead {
    let network = network && fetch_allowed();
    let st = read_cache_state(cache);
    let kept = |st: &CacheState, failure: &str| -> LiveRead {
        let mut windows = match (st.fetched_at, st.body.as_deref()) {
            (Some(at), Some(body)) => parse(body, at),
            _ => Vec::new(),
        };
        if !failure.is_empty() {
            for w in windows.iter_mut() {
                w.fetch_failure = failure.to_string();
                if too_old(w.observed_at, now) {
                    w.stale = true;
                }
            }
        }
        LiveRead {
            windows,
            failure: failure.to_string(),
        }
    };
    let good_is_fresh = st
        .fetched_at
        .is_some_and(|at| (now - at).num_seconds() < CACHE_SECS);
    // A failure recorded after the good reading still stands until the next good one.
    let standing_failure = match (st.failed_at, st.fetched_at) {
        (Some(f), Some(at)) if f < at => "",
        (Some(_), _) | (None, None) => st.failure.as_str(),
        _ => "",
    };
    if good_is_fresh && standing_failure.is_empty() {
        return kept(&st, "");
    }
    let failure_is_recent = !standing_failure.is_empty()
        && st
            .failed_at
            .is_some_and(|f| (-300..FAILURE_CACHE_SECS).contains(&(now - f).num_seconds()));
    if !network || failure_is_recent {
        return kept(&st, standing_failure);
    }
    match fetch() {
        None => LiveRead {
            windows: Vec::new(),
            failure: String::new(),
        },
        Some(Ok(body)) => {
            write_cache(cache, now, &body);
            LiveRead {
                windows: parse(&body, now),
                failure: String::new(),
            }
        }
        Some(Err(class)) => {
            write_cache_failure(cache, &st, now, &class, key_env);
            kept(&st, &class)
        }
    }
}

/// The env var holding a keyed source's token: the first endpoint entry on `host`'s `env_key`,
/// else `default`.
fn endpoint_env_key(entries: &[RosterEntry], host: &str, default: &str) -> String {
    entries
        .iter()
        .find_map(|e| {
            e.endpoint
                .as_ref()
                .filter(|ep| ep.host_name.eq_ignore_ascii_case(host))
                .map(|ep| ep.env_key.clone())
        })
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// The token in `env_key`, `None` when unset or empty (then nothing is tried).
fn env_token(env_key: &str) -> Option<String> {
    std::env::var(env_key).ok().filter(|v| !v.is_empty())
}

/// (0.2.16, F02-3) The one-word class of a non-2xx answer: 401 / 403 a rejected key (`auth`), 429
/// `quota`, anything else `http-<code>` (a 3xx too - a keyed GET never follows a redirect).
pub(crate) fn status_class(code: u16) -> String {
    match code {
        401 | 403 => "auth".to_string(),
        429 => "quota".to_string(),
        c => format!("http-{c}"),
    }
}

/// A body that must be JSON: `malformed` when it is not.
fn json_body(body: String) -> Result<String, String> {
    if serde_json::from_str::<Value>(&body).is_ok() {
        Ok(body)
    } else {
        Err("malformed".to_string())
    }
}

/// A keyed GET with the bearer token: the body of a 2xx answer, else the one-word class of the
/// failure ([`status_class`]; `timeout`, `unreachable` or `error` for a transport failure). A keyed
/// GET never follows a redirect (`redirects(0)`): a 3xx is a failure, so the `Authorization` header
/// is never replayed to a redirect target. Never the key, never the answer's text, in the class.
fn keyed_get(url: &str, token: &str, headers: &[(&str, &str)]) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(HTTP_TIMEOUT)
        .redirects(0)
        .build();
    let mut req = agent
        .get(&vendor_url(url))
        .set("Authorization", &format!("Bearer {token}"));
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.call() {
        Ok(resp) if resp.status() < 300 => resp.into_string().map_err(|_| "malformed".to_string()),
        Ok(resp) => Err(status_class(resp.status())),
        Err(ureq::Error::Status(code, _)) => Err(status_class(code)),
        Err(ureq::Error::Transport(t)) => Err(match t.kind() {
            ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed => "unreachable".to_string(),
            ureq::ErrorKind::Io => {
                let text = t.to_string().to_ascii_lowercase();
                if text.contains("timed out") || text.contains("timeout") {
                    "timeout".to_string()
                } else {
                    "unreachable".to_string()
                }
            }
            _ => "error".to_string(),
        }),
    }
}

/// (0.2.16, F03-4) When the last quota read of a `source` (`minimax`, `zai`, `kimi`) that sent the
/// key in `key_env` was REJECTED (401 / 403, or the vendor's own auth code) and no good read came
/// after it: the instant it was rejected. Any plan's cache counts - the env var is the same key
/// whatever the plan. `None` otherwise.
pub fn env_key_rejected(source: &str, key_env: &str) -> Option<DateTime<Utc>> {
    let dir = budget_dir()?;
    let prefix = format!(".cache-{source}-");
    let mut newest: Option<DateTime<Utc>> = None;
    for ent in std::fs::read_dir(&dir).ok()?.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) || !name.ends_with(".json") {
            continue;
        }
        let st = read_cache_state(Some(&ent.path()));
        let after_good = match (st.failed_at, st.fetched_at) {
            (Some(f), Some(at)) => f >= at,
            (Some(_), None) => true,
            _ => false,
        };
        if st.failure == "auth" && st.key_env == key_env && after_good {
            newest = newest.max(st.failed_at);
        }
    }
    newest
}

// --------------------------------------------------------------------------- snapshot set / show

/// The JSON a snapshot file holds (also the round-trip unit for [`window_from_snapshot`]).
pub fn snapshot_json(
    window: &str,
    used_ratio: f64,
    resets_at: DateTime<Utc>,
    observed_at: DateTime<Utc>,
    period_days: Option<i64>,
) -> Value {
    let mut v = json!({
        "window": window,
        "used_ratio": used_ratio,
        "resets_at": resets_at.to_rfc3339(),
        "observed_at": observed_at.to_rfc3339(),
    });
    if let Some(d) = period_days {
        v["period_days"] = json!(d);
    }
    v
}

/// Write a plan's snapshot (`c3 budget set`); returns the path written.
pub fn write_snapshot(
    plan: &str,
    window: &str,
    used_ratio: f64,
    resets_at: DateTime<Utc>,
    period_days: Option<i64>,
    now: DateTime<Utc>,
) -> Result<PathBuf, String> {
    let path =
        snapshot_path(plan).ok_or_else(|| "no codex home (set CODEX_HOME or HOME)".to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if let Some(why) = kept_unread(&path) {
        return Err(why);
    }
    let v = snapshot_json(window, used_ratio, resets_at, now, period_days);
    let text = serde_json::to_string_pretty(&v).unwrap_or_default();
    c3_core::store::write_text_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Every plan snapshot under `<codex home>/c3-budget` (one window each), for `c3 budget show`.
pub fn all_snapshots(now: DateTime<Utc>) -> Vec<BudgetWindow> {
    let dir = match budget_dir() {
        Some(d) => d,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(_) => return out,
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || !name.ends_with(".json") {
            continue; // skip `.cache-*.json`
        }
        let plan = name.trim_end_matches(".json").to_string();
        out.extend(snapshot_windows(&plan, now));
    }
    out.sort_by(|a, b| a.plan.cmp(&b.plan));
    out
}

// --------------------------------------------------------------------------- views (providers / explain)

/// The governing window of a set (the one [`budget_multiplier`] named), for the display columns.
pub fn governing_window<'a>(windows: &'a [BudgetWindow], label: &str) -> Option<&'a BudgetWindow> {
    windows.iter().find(|w| w.name == label)
}

/// `c3 router explain` budget cell: `month 14%/40%` (used / elapsed) for the governing window;
/// `-` when there is none.
pub fn explain_budget_cell(windows: &[BudgetWindow], governing: &Option<String>) -> String {
    match governing
        .as_ref()
        .and_then(|g| governing_window(windows, g))
    {
        Some(w) => format!(
            "{} {}%/{}%",
            w.name,
            (w.used_ratio * 100.0).round() as i64,
            (w.elapsed_ratio * 100.0).round() as i64
        ),
        None => "-".to_string(),
    }
}

/// `c3 providers` QUOTA cell for a plan's windows, in the openai style
/// (`5h 72% until 22:08; wk 56% until Nov 15`; month -> `mo 14% until Nov 26`; a snapshot adds
/// `(seen Nd ago)`, a stale one `(seen Nd ago, stale - refresh)`). A `grok-log` or
/// `claude-event` reading that is not fresh adds the same age (`(seen Nh ago)` within the same day).
pub fn providers_quota_cell(windows: &[BudgetWindow], now: DateTime<Utc>) -> String {
    let parts: Vec<String> = windows
        .iter()
        .map(|w| {
            let label = short_label(&w.name);
            let pct = (w.used_ratio * 100.0).round() as i64;
            let mut s = if w.resets_at == DateTime::<Utc>::UNIX_EPOCH {
                format!("{label} {pct}%")
            } else {
                let until = format_until(w.resets_at, now);
                format!("{label} {pct}% until {until}")
            };
            if w.source == "snapshot" {
                let days = (now - w.observed_at).num_days().max(0);
                if w.resets_at <= now {
                    s.push_str(&format!(
                        " (seen {days}d ago, window reset since - refresh)"
                    ));
                } else if w.stale {
                    s.push_str(&format!(" (seen {days}d ago, stale - refresh)"));
                } else {
                    s.push_str(&format!(" (seen {days}d ago)"));
                }
            } else if w.source == "codex-rollout-8d" || w.source == "codex-recorded" {
                // (0.2.4) the openai fallback window: the account's live window was not in the last
                // two days' rollouts, so the real observation age is shown.
                let days = (now - w.observed_at).num_days().max(0);
                s.push_str(&format!(" (seen {days}d ago)"));
            } else if matches!(w.source.as_str(), "grok-log" | "claude-event") && !w.fresh {
                let days = (now - w.observed_at).num_days().max(0);
                if w.stale {
                    s.push_str(&format!(" (seen {days}d ago, stale - refresh)"));
                } else if days >= 1 {
                    s.push_str(&format!(" (seen {days}d ago)"));
                } else {
                    let hours = (now - w.observed_at).num_hours().max(0);
                    s.push_str(&format!(" (seen {hours}h ago)"));
                }
            }
            s
        })
        .collect();
    let mut cell = parts.join("; ");
    // (0.2.16, F03-4) the last good reading, kept because the refresh failed: said once, with its age
    if let Some(w) = windows.iter().find(|w| !w.fetch_failure.is_empty()) {
        cell.push_str(&format!(
            " (seen {} ago, refresh failed: {})",
            short_age(now - w.observed_at),
            w.fetch_failure
        ));
    }
    cell
}

/// (0.2.16, F02-3) The QUOTA cell of one budget group: its windows ([`providers_quota_cell`]), else
/// - when the last live read failed and nothing was kept - `fetch failed: <class>` (one word:
///   `auth`, `quota`, `timeout`, `http-503` ...), else `None` (the column shows `-`).
pub fn providers_quota_text(
    windows: &[BudgetWindow],
    failure: &str,
    now: DateTime<Utc>,
) -> Option<String> {
    if !windows.is_empty() {
        Some(providers_quota_cell(windows, now))
    } else if !failure.is_empty() {
        Some(format!("fetch failed: {failure}"))
    } else {
        None
    }
}

/// An age as `12m` / `3h` / `2d`.
fn short_age(age: chrono::Duration) -> String {
    let mins = age.num_minutes().max(0);
    if mins < 60 {
        format!("{mins}m")
    } else if mins < 24 * 60 {
        format!("{}h", mins / 60)
    } else {
        format!("{}d", mins / (24 * 60))
    }
}

/// `month` -> `mo`, `week` -> `wk`; others unchanged.
fn short_label(name: &str) -> String {
    match name {
        "month" => "mo".to_string(),
        "week" => "wk".to_string(),
        other => other.to_string(),
    }
}

/// `HH:MM` within 24 h, else `Mon D` (local), matching the openai quota style.
fn format_until(when: DateTime<Utc>, now: DateTime<Utc>) -> String {
    c3_core::quota::format_reset(when.fixed_offset(), now)
}

#[cfg(test)]
mod tests;
