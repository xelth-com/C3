//! (0.3.1) A sleep of the machine is no silence of the engine. A loop that looks every few
//! milliseconds and finds a minute between two looks was not running itself: the gap counts neither
//! towards the stall nor towards the timeout. (On Linux and macOS the clock of `Instant` stands still
//! in a suspend, so nothing has to be left out there and no gap is seen or told; a stopped process is.)

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Two looks of one loop further apart than this mean that C3 itself did not run.
const GAP: Duration = Duration::from_secs(60);

/// The seconds left out in this process, for the run's reply file.
static LEFT_OUT: AtomicU64 = AtomicU64::new(0);

/// The seconds of this process's loops that were left out as sleep.
pub fn left_out_seconds() -> u64 {
    LEFT_OUT.load(Ordering::Relaxed)
}

/// The looks of one waiting loop.
pub struct Awake {
    last: Instant,
    gap: Duration,
}

impl Awake {
    pub fn new() -> Awake {
        // TEST HOOK: a shorter gap, in seconds
        let gap = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_SLEEP_GAP_SEC")
            .and_then(|s| s.trim().parse().ok())
            .filter(|n| *n > 0)
            .map_or(GAP, Duration::from_secs);
        Awake {
            last: Instant::now(),
            gap,
        }
    }

    /// Called once per look: the time this process did not run since the last one, if it slept.
    pub fn look(&mut self) -> Option<Duration> {
        let slept = self.at(Instant::now())?;
        LEFT_OUT.fetch_add(slept.as_secs(), Ordering::Relaxed);
        eprintln!(
            "codex-consult: C3 did not run for {} s (the machine slept?); that time counts neither towards the stall nor towards the timeout",
            slept.as_secs()
        );
        Some(slept)
    }

    fn at(&mut self, now: Instant) -> Option<Duration> {
        let since = now.saturating_duration_since(self.last);
        self.last = now;
        (since > self.gap).then_some(since)
    }
}

/// The moment `since` with a sleep of `gap` left out: what passed before the sleep still counts.
pub fn shifted(since: Instant, gap: Duration) -> Instant {
    (since + gap).min(Instant::now())
}

impl Default for Awake {
    fn default() -> Self {
        Awake::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_silence_before_a_sleep_still_counts() {
        let Some(silent) = Instant::now().checked_sub(Duration::from_secs(920)) else {
            return; // the machine has just started
        };
        let left = shifted(silent, Duration::from_secs(70)).elapsed().as_secs();
        assert!((850..860).contains(&left), "{left}");
        // never into the future
        assert!(shifted(Instant::now(), Duration::from_secs(70)) <= Instant::now());
    }

    #[test]
    fn only_a_gap_between_two_looks_is_a_sleep() {
        let t = Instant::now();
        let mut a = Awake { last: t, gap: GAP };
        let s = |n: u64| Duration::from_secs(n);
        assert_eq!(a.at(t + s(1)), None);
        assert_eq!(
            a.at(t + s(61)),
            None,
            "a look a minute later is a slow poll"
        );
        assert_eq!(a.at(t + s(961)), Some(s(900)));
        assert_eq!(a.at(t + s(962)), None, "a gap is told once");
    }
}
