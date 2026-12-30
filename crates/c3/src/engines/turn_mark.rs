//! The mark every engine child carries: `C3_TURN=<uuid>` in its environment, inherited by whatever it
//! starts. A stop goes by lineage, and on Linux a helper whose parent has ended is linked to nothing
//! any more; the mark still names the turn it came from. What carries it after a stop is told, never
//! killed. Only Linux can be asked (`/proc/<pid>/environ` of the user's own processes); a helper that
//! cleared its environment is not found.

use std::time::{Duration, Instant};

/// The variable's name.
pub(crate) const TURN_ENV: &str = "C3_TURN";

/// How long [`left_by`] gives what the stop has just ended to leave.
const LEAVE_WAIT: Duration = Duration::from_secs(1);

/// The mark of a new turn.
pub(crate) fn new_mark() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The mark the running process `pid` carries, `None` when it has none of its own: one this process
/// carries itself (C3 started by a worker) is no child's.
pub(crate) fn of(pid: u32) -> Option<String> {
    let mark = read(pid)?;
    (std::env::var(TURN_ENV).ok().as_deref() != Some(mark.as_str())).then_some(mark)
}

/// Every process that still carries `mark` after a stop, by pid and name, except the ones the stop
/// already named (`told`) and this one.
pub(crate) fn left_by(mark: &str, told: &[u32]) -> Vec<(u32, String)> {
    let deadline = Instant::now() + LEAVE_WAIT;
    loop {
        let left = carriers(mark, told);
        if left.is_empty() || Instant::now() >= deadline {
            return left;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `pid 12 (node), pid 14 (sleep) still carry this turn's mark and were left running`.
pub(crate) fn told(left: &[(u32, String)]) -> String {
    let named: Vec<String> = left.iter().map(|(p, n)| format!("pid {p} ({n})")).collect();
    let verb = if left.len() == 1 {
        "still carries this turn's mark and was"
    } else {
        "still carry this turn's mark and were"
    };
    format!("{} {verb} left running", named.join(", "))
}

#[cfg(target_os = "linux")]
fn read(pid: u32) -> Option<String> {
    let env = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let at = format!("{TURN_ENV}=");
    env.split(|b| *b == 0)
        .find_map(|v| v.strip_prefix(at.as_bytes()))
        .map(|v| String::from_utf8_lossy(v).into_owned())
}

#[cfg(target_os = "linux")]
fn carriers(mark: &str, told: &[u32]) -> Vec<(u32, String)> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found: Vec<(u32, String)> = dir
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|p| *p != std::process::id() && !told.contains(p))
        .filter(|p| read(*p).as_deref() == Some(mark))
        // ended since (or a zombie): nothing runs
        .filter(|p| crate::liveness::proc::process_start_iso(*p).is_some())
        .map(|p| {
            let name = std::fs::read_to_string(format!("/proc/{p}/comm")).unwrap_or_default();
            (p, c3_core::one_line(&name))
        })
        .collect();
    found.sort();
    found
}

#[cfg(not(target_os = "linux"))]
fn read(_pid: u32) -> Option<String> {
    None
}

#[cfg(not(target_os = "linux"))]
fn carriers(_mark: &str, _told: &[u32]) -> Vec<(u32, String)> {
    Vec::new()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// A process with the mark is found by it until it ends, one with another mark is not.
    #[test]
    fn a_process_is_found_by_its_mark_while_it_runs() {
        let start = |mark: &str| {
            std::process::Command::new("sleep")
                .arg("60")
                .env(TURN_ENV, mark)
                .spawn()
                .unwrap()
        };
        let (mark, other) = (new_mark(), new_mark());
        let (mut ours, mut theirs) = (start(&mark), start(&other));
        let pid = ours.id();
        // right after the start the kernel may still show an empty environment
        let deadline = Instant::now() + Duration::from_secs(10);
        while (of(pid).is_none() || of(theirs.id()).is_none()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(of(pid).as_deref(), Some(mark.as_str()));
        let found = carriers(&mark, &[]);
        assert_eq!(found, [(pid, "sleep".to_string())]);
        assert!(told(&found).starts_with(&format!("pid {pid} (sleep) still carries")));
        assert!(carriers(&mark, &[pid]).is_empty());
        ours.kill().unwrap();
        ours.wait().unwrap();
        assert!(left_by(&mark, &[]).is_empty());
        theirs.kill().unwrap();
        theirs.wait().unwrap();
    }
}
