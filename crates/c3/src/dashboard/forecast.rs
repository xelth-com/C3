//! What a quota window comes to at its present pace.

use chrono::{DateTime, Duration, Utc};

use crate::budget::BudgetWindow;

/// A pace this little above the calendar's is still on track: the reading is no finer.
const CLOSE: f64 = 0.05;

/// A reading older than this is shown as stale, without a forecast.
pub const STALE_HOURS: i64 = 24;
/// Before this share of the window has passed its pace says nothing yet.
const EARLY: f64 = 0.05;
/// From this share on a window counts as used up.
const SPENT: f64 = c3_core::retention::QUOTA_BLOCK_PERCENT / 100.0;
/// A forecast that leaves at least this much says so; less is "on track".
const LEFT_OVER: f64 = 0.15;

/// The forecast of one window.
#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    /// `stale` | `reset` (it has begun anew since the reading) | `unknown` (no period or no reset
    /// time) | `spent` | `runs_out` | `early` | `left` | `on_track`.
    pub state: &'static str,
    /// The share left at the reset at this pace.
    pub left: Option<f64>,
    /// When it is used up at this pace (`runs_out` only; it may be past by now).
    pub runs_out_at: Option<DateTime<Utc>>,
}

/// The pace is taken at the time of the reading: how much was used of how much had passed THEN.
pub fn forecast(w: &BudgetWindow, now: DateTime<Utc>) -> Forecast {
    let only = |state| Forecast {
        state,
        left: None,
        runs_out_at: None,
    };
    if w.resets_at == DateTime::<Utc>::UNIX_EPOCH {
        return only(if is_old(w, now) { "stale" } else { "unknown" });
    }
    if w.resets_at <= now {
        return only("reset");
    }
    if is_old(w, now) {
        return only("stale");
    }
    if w.used_ratio >= SPENT {
        return only("spent");
    }
    if w.period_secs <= 0.0 {
        return only("unknown");
    }
    let ahead = (w.resets_at - w.observed_at).num_seconds() as f64;
    let elapsed = (1.0 - ahead / w.period_secs).clamp(0.0, 1.0);
    if elapsed < EARLY {
        return only("early");
    }
    let at_reset = w.used_ratio / elapsed;
    if at_reset > 1.0 + CLOSE {
        let secs = (1.0 - w.used_ratio) * elapsed * w.period_secs / w.used_ratio;
        return Forecast {
            state: "runs_out",
            left: None,
            runs_out_at: Some(w.observed_at + Duration::seconds(secs.round() as i64)),
        };
    }
    let left = (1.0 - at_reset).max(0.0);
    // what a window of some hours leaves over is no loss worth a word
    let state = if w.is_long() && left >= LEFT_OVER {
        "left"
    } else {
        "on_track"
    };
    Forecast {
        state,
        left: Some(left),
        runs_out_at: None,
    }
}

fn is_old(w: &BudgetWindow, now: DateTime<Utc>) -> bool {
    w.stale || now - w.observed_at > Duration::hours(STALE_HOURS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: f64 = 86_400.0;

    /// A window of `period_days` read `age_hours` ago, resetting in `reset_hours`.
    fn window(used: f64, period_days: f64, reset_hours: i64, age_hours: i64) -> BudgetWindow {
        BudgetWindow {
            plan: "p".into(),
            name: "week".into(),
            used_ratio: used,
            elapsed_ratio: 0.0,
            period_secs: period_days * DAY,
            resets_at: now() + Duration::hours(reset_hours),
            source: "snapshot".into(),
            observed_at: now() - Duration::hours(age_hours),
            stale: false,
            fresh: age_hours == 0,
            fetch_failure: String::new(),
        }
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_798_000_000, 0).unwrap()
    }

    #[test]
    fn half_the_week_gone_and_thirty_percent_used_leaves_forty() {
        let f = forecast(&window(0.3, 7.0, 84, 0), now());
        assert_eq!(f.state, "left");
        assert!((f.left.unwrap() - 0.4).abs() < 1e-9);
    }

    #[test]
    fn a_pace_above_the_calendar_runs_out_before_the_reset() {
        // 80 % in half a week: the last fifth goes in an eighth of a week, 21 hours
        let f = forecast(&window(0.8, 7.0, 84, 0), now());
        assert_eq!(f.state, "runs_out");
        assert_eq!(f.runs_out_at, Some(now() + Duration::hours(21)));
    }

    #[test]
    fn a_hair_above_the_calendar_is_on_track() {
        let f = forecast(&window(0.51, 7.0, 84, 0), now());
        assert_eq!((f.state, f.left), ("on_track", Some(0.0)));
    }

    #[test]
    fn the_pace_is_the_one_at_the_reading() {
        // read 12 hours ago at exactly half: 45 % used of 50 %, whatever has passed since
        let f = forecast(&window(0.45, 7.0, 72, 12), now());
        assert_eq!(f.state, "on_track");
        assert!((f.left.unwrap() - 0.1).abs() < 1e-9);
    }

    #[test]
    fn what_cannot_be_forecast_says_why() {
        let state = |w: &BudgetWindow| forecast(w, now()).state;
        assert_eq!(state(&window(0.3, 7.0, 84, 25)), "stale");
        assert_eq!(state(&window(0.3, 7.0, 84, 24)), "left");
        assert_eq!(state(&window(0.3, 7.0, -1, 5)), "reset");
        assert_eq!(state(&window(0.99, 7.0, 84, 0)), "spent");
        assert_eq!(state(&window(0.01, 7.0, 167, 0)), "early");
        assert_eq!(state(&window(0.3, 0.0, 84, 0)), "unknown");
        let mut no_reset = window(0.3, 7.0, 0, 0);
        no_reset.resets_at = DateTime::<Utc>::UNIX_EPOCH;
        assert_eq!(state(&no_reset), "unknown");
    }

    #[test]
    fn a_window_of_hours_never_speaks_of_leftovers() {
        let f = forecast(&window(0.1, 5.0 / 24.0, 2, 0), now());
        assert_eq!(f.state, "on_track");
    }
}
