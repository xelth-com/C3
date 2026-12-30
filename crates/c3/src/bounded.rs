//! Child processes under ONE deadline (0.2.5).
//!
//! (R2, F13-5) The SessionStart hook's branch line runs its git calls under one deadline; (R4,
//! F16-3) the red-CI check runs every git and `gh` process it starts under one deadline too - 10 s in
//! `c3 finish`, 3 s in the hook - and `c3 finish` runs the repository's own pre-finish checks under
//! one each. They all use this one mechanism: the work runs on a thread of its own bound to a
//! [`ScanChildren`] set ([`within`]); every process it starts through [`run_registered`] is
//! registered in that set until its exit is confirmed (F32-4: both of its pipes reaching their end
//! says nothing about the process - a wrapper may close them and keep running); when the deadline
//! fires, [`ScanChildren::stop`] kills each registered child and sweeps the tree of EVERY child the
//! set started, exited or not (F31-1: a `.cmd` shim that already exited leaves its `ping` behind),
//! reaps what it holds, waits for what it terminated to leave, and refuses every later start - so
//! nothing the work started outlives the caller, and the caller goes on with `None`.
//!
//! The sweep reads the process table ONCE per round ([`tree_to_reap`]): the descendants are found by
//! parent pid (and on Unix by the child's own process group, which an orphan keeps - every
//! registered child starts as the leader of a group of its own), and a process is terminated only
//! when it started at or after the registered child did, and still is that process when it is
//! terminated - never a pid that was reused by something older or unrelated.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use crate::liveness::proc::{process_start_iso, started_held, PidIdentity, ScanProc};

/// How long the caller of [`within`] waits, after the stop has run, for the worker thread to end.
const WORKER_GRACE: Duration = Duration::from_millis(1500);

/// How long [`ScanChildren::stop`] waits for the children it killed to exit and for the processes
/// it terminated to leave the process table (one budget for both).
const REAP_WAIT: Duration = Duration::from_secs(5);

/// How many times, at most, [`ScanChildren::stop`] reads the table and sweeps: it stops at the
/// first round (after the one that preceded the kills) that finds no live descendant - a process
/// the tree started between a read and its kill is caught by the next round.
const SWEEP_ROUNDS: usize = 5;

/// The pause between two sweep rounds.
const SWEEP_PAUSE: Duration = Duration::from_millis(50);

/// (F45-2) How many milliseconds before the spawn time the set recorded a child, or a descendant of one
/// whose own start time could not be read, may seem to have started. Linux start times rest on `btime`,
/// which `/proc/stat` gives in whole seconds; on Windows only the two clocks differ, by a timer tick or
/// so, and what starts below a child without a start time is never taken there, only reported
/// ([`tree_to_reap`]).
const SPAWN_SLACK_MS: i64 = if cfg!(windows) { 100 } else { 2000 };

/// One child a [`ScanChildren`] set started, as the stop sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StartedChild {
    pub pid: u32,
    /// Its start time; `None` when it could not be read (already a zombie): its tree is then swept
    /// from `spawned_at` (Linux) or only reported (Windows).
    pub start: Option<DateTime<Utc>>,
    /// (F46-1) When the set started it, by this process's clock - read just before the spawn, so
    /// never after the child's real start.
    pub spawned_at: DateTime<Utc>,
    /// When its exit was confirmed and it was reaped; `None` while the set still holds it (its pid
    /// cannot be reused then: the handle - Windows, as long as the set lives - or the unreaped
    /// zombie - Unix - keeps it).
    pub reaped_at: Option<DateTime<Utc>>,
}

impl StartedChild {
    /// The earliest time it can have started, by the clock its spawn was noted with.
    fn no_earlier(&self) -> DateTime<Utc> {
        self.spawned_at - chrono::Duration::milliseconds(SPAWN_SLACK_MS)
    }

    /// Its start time where it had none: `at`, unless that is from before the spawn. A start time once
    /// known stays (F32-1 of release-0.2.23).
    fn learn(&mut self, at: Option<DateTime<Utc>>) {
        self.start = self.start.or(at.filter(|a| *a >= self.no_earlier()));
    }
}

/// The child processes of ONE deadline-bound piece of work. While a thread is bound to a set
/// ([`with_scan_children`]), every process started on that thread through [`run_registered`] is
/// registered in it until its exit is confirmed; [`ScanChildren::stop`] - the deadline - kills the
/// registered ones, sweeps the trees of all it started, and refuses every later start. A thread
/// bound to no set (every other caller) runs its command exactly as `Command::output` does.
#[derive(Default)]
pub struct ScanChildren {
    inner: Mutex<ScanChildrenInner>,
}

#[derive(Default)]
struct ScanChildrenInner {
    stopped: bool,
    next_id: u64,
    /// The registered children whose exit is not confirmed yet.
    running: Vec<(u64, std::process::Child)>,
    /// Every child ever started through this set.
    started: Vec<StartedChild>,
    /// Windows: the children that have exited. Their handles keep the pids from being given out again
    /// while the set lives, so whatever names one of them as its parent was started by it.
    #[cfg(windows)]
    exited: Vec<std::process::Child>,
}

impl ScanChildrenInner {
    fn mark_reaped(&mut self, pid: u32) {
        let now = Utc::now();
        for s in self.started.iter_mut().filter(|s| s.pid == pid) {
            if s.reaped_at.is_none() {
                s.reaped_at = Some(now);
            }
        }
    }
}

/// What `pid` is now, for a process that started at `created`: still it, gone (or the pid is another
/// process's), or a process is there whose start time cannot be read.
fn identity_of(pid: u32, created: DateTime<Utc>) -> PidIdentity {
    identity_at(process_start_iso(pid).as_deref(), created)
}

/// [`identity_of`] from ONE answer of [`process_start_iso`] (pure): only no process at all, or one
/// with another start time, is gone; an answer that names no time is not (F22-2 of release-0.2.23).
pub(crate) fn identity_at(now: Option<&str>, created: DateTime<Utc>) -> PidIdentity {
    match now.map(DateTime::parse_from_rfc3339) {
        None => PidIdentity::Gone,
        Some(Err(_)) => PidIdentity::Unknown,
        Some(Ok(t)) if t == created => PidIdentity::Alive,
        Some(Ok(_)) => PidIdentity::Gone,
    }
}

/// Whether a process that names a parent with its very own start time may be another's child. Windows
/// never clears the pid of a dead parent, so the one it names may have had that pid before (F22-1 of
/// release-0.2.23); start times have 100 ns there, and a child starts milliseconds after its parent.
/// For the same reason nothing is taken there below a process nobody knows the start of (F32-1).
/// On Linux the parent a process names is its parent, and both often start in one clock tick.
pub(crate) const TIES_IN_DOUBT: bool = cfg!(windows);

/// The process table as a stop reads it: without the rows of processes that ended already (F08-2: on
/// Linux an ended process stays listed, without a start time, until its parent asks for its exit).
pub(crate) fn live_table() -> Result<Vec<ScanProc>, String> {
    let mut table = crate::liveness::proc::enumerate_processes_checked()?;
    table.retain(|p| p.created.is_some() || process_start_iso(p.pid).is_some());
    Ok(table)
}

/// How many looks the stop of a child takes at the process table for what is left of its tree: one
/// every 50 ms, so about three seconds on a machine where something keeps turning up.
pub(crate) const KILL_ROUNDS: usize = 60;

/// The process group of a table row (Unix: field 5 of `/proc/<pid>/stat`; Windows has none).
fn group_of(p: &ScanProc) -> Option<u32> {
    crate::liveness::proc::process_group(p.pid)
}

/// The processes a stop terminates, from ONE read of the process table (pure): for every child the
/// set started - from its start time, or (F46-1: a zombie's cannot be read) from the time the set
/// spawned it, less [`SPAWN_SLACK_MS`] -
///
/// * the rows whose parent pid is that child's, started at or after it did - and, for a child
///   already reaped, not after it was reaped, nor once another process holds the pid (a later one has
///   that process for its parent);
/// * (Unix, `group_of`) the rows in the child's own process group, started at or after it did - an
///   orphan keeps its group - unless the pid is held by another process now (then the group, if
///   any, is that process's: a group id is not given out again while the group has members);
///
/// then, from every row taken, its own children started at or after it did, to the bottom of the
/// tree; with `ties_in_doubt` ([`TIES_IN_DOUBT`]) not one that started at the very time its parent
/// did, and nothing below a child whose start time nobody knows ([`doubtful_children`] names both).
/// A row without a readable start time is never taken, nor a child the set started itself
/// (the stop holds those by their handle), nor a pid of `never` (this process and its ancestors:
/// [`crate::liveness::proc::own_line`]) or anything reached only through one.
pub(crate) fn tree_to_reap(
    table: &[ScanProc],
    roots: &[StartedChild],
    never: &HashSet<u32>,
    ties_in_doubt: bool,
    group_of: impl Fn(&ScanProc) -> Option<u32>,
) -> Vec<(u32, DateTime<Utc>)> {
    let mut seen: HashSet<u32> = roots.iter().map(|r| r.pid).collect();
    seen.extend(never);
    let mut out: Vec<(u32, DateTime<Utc>)> = Vec::new();
    let mut frontier: Vec<(u32, DateTime<Utc>)> = Vec::new();
    for r in roots {
        let Some(start) = r.start.or((!ties_in_doubt).then(|| r.no_earlier())) else {
            continue;
        };
        let holder = table
            .iter()
            .find(|p| r.reaped_at.is_some() && p.pid == r.pid);
        let pid_reused = holder.is_some();
        // (F05-3) a holder whose start time nobody knows: nothing that names the pid is the child's
        let next_start = holder.map(|p| p.created.unwrap_or(DateTime::<Utc>::MIN_UTC));
        for p in table {
            let Some(created) = p.created else { continue };
            if seen.contains(&p.pid) || created < start {
                continue;
            }
            let child = p.ppid == r.pid
                && !(ties_in_doubt && r.start == Some(created))
                && r.reaped_at.is_none_or(|t| created <= t)
                && next_start.is_none_or(|t| created < t);
            let grouped = !pid_reused && group_of(p) == Some(r.pid);
            if (child || grouped) && seen.insert(p.pid) {
                out.push((p.pid, created));
                frontier.push((p.pid, created));
            }
        }
    }
    while let Some((parent, parent_start)) = frontier.pop() {
        for p in table {
            let Some(created) = p.created else { continue };
            let after = created > parent_start || (created == parent_start && !ties_in_doubt);
            if p.ppid == parent && after && seen.insert(p.pid) {
                out.push((p.pid, created));
                frontier.push((p.pid, created));
            }
        }
    }
    out
}

/// A process: its pid and its start time.
pub(crate) type Started = (u32, DateTime<Utc>);

/// A process that may belong to a stopped tree but could not be shown to, with the start time the
/// process table gave for it (`None`: none).
pub(crate) type Unchecked = (u32, Option<DateTime<Utc>>);

/// The start of the first other process seen with the pid of `who`, a process that has ended: the one
/// `table` lists, or an earlier one of `later`, which remembers it for the next reads (F17-3 of
/// release-0.2.23). One with the very same start time cannot be told from `who` and does not count.
fn next_holder(
    table: &[ScanProc],
    who: Unchecked,
    later: &mut HashMap<Unchecked, DateTime<Utc>>,
) -> Option<DateTime<Utc>> {
    let listed = table.iter().find(|p| p.pid == who.0).map(|p| p.created);
    if let Some(n) = listed.flatten().filter(|n| Some(*n) != who.1) {
        let first = later.entry(who).or_insert(n);
        *first = n.min(*first);
    }
    later.get(&who).copied()
}

/// The rows of `table` that may be children of the process that had `pid` from `since` on and has
/// ended: they name it and did not start before it, nor after `next`, the start of the process that
/// got the pid then (those are that one's; at the very same time nobody can tell, F17-2 of
/// release-0.2.23). A row without a start time may be anyone's.
fn orphans_of(
    table: &[ScanProc],
    pid: u32,
    since: DateTime<Utc>,
    next: Option<DateTime<Utc>>,
) -> Vec<u32> {
    table
        .iter()
        .filter(|p| p.ppid == pid && p.pid != pid)
        .filter(|p| {
            p.created
                .is_none_or(|c| c >= since && next.is_none_or(|n| c <= n))
        })
        .map(|p| p.pid)
        .collect()
}

/// The rows of `table` that name the process `parent` and started at the very time it did
/// ([`TIES_IN_DOUBT`]).
fn born_with(table: &[ScanProc], (pid, start): Started) -> impl Iterator<Item = u32> + '_ {
    let tied = move |p: &&ScanProc| p.ppid == pid && p.pid != pid && p.created == Some(start);
    table.iter().filter(tied).map(|p| p.pid)
}

/// The rows of `table` that name a process of a stopped tree as their parent and only may be its
/// children ([`TIES_IN_DOUBT`]): those [`born_with`] one of `roots` or `taken`, and every one below a
/// root whose start time nobody knows, from the time it was spawned on. They are not terminated.
pub(crate) fn doubtful_children(
    table: &[ScanProc],
    roots: &[StartedChild],
    taken: &[Started],
    ties_in_doubt: bool,
) -> Vec<u32> {
    if !ties_in_doubt {
        return Vec::new();
    }
    let known = roots.iter().filter_map(|r| Some((r.pid, r.start?)));
    let mut out: Vec<u32> = known
        .chain(taken.iter().copied())
        .flat_map(|t| born_with(table, t))
        .collect();
    for r in roots.iter().filter(|r| r.start.is_none()) {
        out.extend(orphans_of(table, r.pid, r.no_earlier(), None));
    }
    out
}

/// (F06-3) The rows of `table` that may belong to a tree but cannot be shown to: a row without a
/// start time whose parent is one of `parents`, what is named in `doubtful`, and everything below
/// such a row that is not older than its parent. They are never terminated; whoever confirms a stop
/// has to say that they are there.
pub(crate) fn unreadable_below(
    table: &[ScanProc],
    parents: &HashSet<u32>,
    doubtful: &[u32],
    never: &HashSet<u32>,
) -> Vec<Unchecked> {
    let mut out: Vec<Unchecked> = Vec::new();
    let mut seen: HashSet<u32> = parents.union(never).copied().collect();
    seen.insert(0);
    let mut frontier: Vec<u32> = parents.iter().copied().collect();
    for &d in doubtful {
        if seen.insert(d) {
            frontier.push(d);
            out.extend(table.iter().filter(|p| p.pid == d).map(|p| (d, p.created)));
        }
    }
    while let Some(parent) = frontier.pop() {
        let start = table
            .iter()
            .find(|p| p.pid == parent)
            .and_then(|p| p.created);
        for p in table.iter().filter(|p| p.ppid == parent) {
            let below = p.created.is_none() || !parents.contains(&parent);
            let older = p.created.zip(start).is_some_and(|(c, s)| c < s);
            if below && !older && seen.insert(p.pid) {
                out.push((p.pid, p.created));
                frontier.push(p.pid);
            }
        }
    }
    out.sort_unstable();
    out
}

/// What a [`ScanChildren::stop`] left behind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StopReport {
    /// The pids still alive when the stop returned: a registered child that did not exit within
    /// the wait after its kill, a descendant that did not leave after it was terminated.
    pub survivors: Vec<u32>,
    /// Whether any read of the process table succeeded (when none did, descendants were swept only
    /// through the registered children's pids and process groups).
    pub table_read: bool,
    /// Whether a sweep round after the kills found no live descendant (`false`: the rounds ran out
    /// while one still turned up, or the table was never read).
    pub finished: bool,
    /// Processes that may belong to a child's tree but could not be checked, so they were not
    /// terminated (F09-2); only those still there at the last look.
    pub unknown: Vec<u32>,
}

impl StopReport {
    /// What the caller of a deadline has to hear about this stop: one line per thing it could not
    /// do, none when nothing of the stopped work is left (F02-9 of release-0.2.23: a process table
    /// that could not be read is one of them).
    fn lines(&self) -> Vec<String> {
        let list = |p: &[u32]| p.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        let mut out = Vec::new();
        if !self.unknown.is_empty() {
            out.push(format!(
                "c3: the deadline stop left process(es) it could not check: pid {}",
                list(&self.unknown)
            ));
        }
        if !self.survivors.is_empty() {
            out.push(format!(
                "c3: the deadline stop could not end {} process(es): pid {}",
                self.survivors.len(),
                list(&self.survivors)
            ));
        }
        if !self.table_read {
            out.push(
                "c3: the deadline stop could not read the process table: what the stopped work had started may still run"
                    .to_string(),
            );
        } else if !self.finished {
            out.push(
                "c3: the deadline stop gave up while processes of the stopped work still ran or turned up"
                    .to_string(),
            );
        }
        out
    }
}

/// A process of a stopped tree; `ended`: a read of the table or of its start time said so once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InTree {
    pub pid: u32,
    pub created: DateTime<Utc>,
    pub ended: bool,
}

/// What one look after a stop finds of everything the stop met ([`look`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Left {
    /// Processes of the tree that still run.
    pub alive: Vec<u32>,
    /// A process is there, its start time cannot be read.
    pub unread: Vec<u32>,
    /// A process still runs of which nobody can tell whether it belongs to the tree.
    pub unsure: Vec<u32>,
}

impl Left {
    /// One answer for one process: of the tree for certain (`ours`) or in doubt.
    pub(crate) fn add(&mut self, pid: u32, is: PidIdentity, ours: bool) {
        let list = match is {
            PidIdentity::Gone => return,
            PidIdentity::Unknown => &mut self.unread,
            PidIdentity::Alive if ours => &mut self.alive,
            PidIdentity::Alive => &mut self.unsure,
        };
        if !list.contains(&pid) {
            list.push(pid);
        }
    }

    /// Every pid in one list only, the one that says most; each list sorted.
    pub(crate) fn once(mut self) -> Left {
        for list in [&mut self.alive, &mut self.unread, &mut self.unsure] {
            list.sort_unstable();
        }
        self.unsure.retain(|p| !self.alive.contains(p));
        self.unread
            .retain(|p| !self.alive.contains(p) && !self.unsure.contains(p));
        self
    }
}

/// One look after a stop at everything it met - the processes of the `tree` and those in doubt
/// (`unknown`) -, `now` being [`process_start_iso`]. Each pid is asked for once, and every process is
/// compared with that answer by its own start time: only an answer that it is gone takes it off the list,
/// and one that has ended never stands for another that has its pid now (F22-3, F27-2, F27-4, F32-2 of
/// release-0.2.23).
pub(crate) fn look(
    tree: &[InTree],
    unknown: &[Unchecked],
    now: impl Fn(u32) -> Option<String>,
) -> Left {
    let answers = std::cell::RefCell::new(HashMap::new());
    let now = |pid: u32| -> Option<String> {
        let mut answers = answers.borrow_mut();
        answers.entry(pid).or_insert_with(|| now(pid)).clone()
    };
    let mut left = Left::default();
    for k in tree {
        // one that had ended and is there again with its very start time: nobody can tell
        left.add(
            k.pid,
            identity_at(now(k.pid).as_deref(), k.created),
            !k.ended,
        );
    }
    let in_tree = |u: &&Unchecked| tree.iter().any(|k| (k.pid, Some(k.created)) == **u);
    for &(pid, created) in unknown.iter().filter(|u| !in_tree(u)) {
        let live = now(pid);
        let is = match created {
            Some(c) => identity_at(live.as_deref(), c),
            None if live.is_some() => PidIdentity::Unknown,
            None => PidIdentity::Gone,
        };
        left.add(pid, is, false);
    }
    left.once()
}

/// [`look`] again and again until nothing of the tree is there any more, at the latest at `until`.
fn look_until(until: std::time::Instant, mut look: impl FnMut() -> Left) -> Left {
    loop {
        let left = look();
        if (left.alive.is_empty() && left.unread.is_empty()) || std::time::Instant::now() >= until {
            return left;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// The outcome of [`sweep_rounds`].
#[derive(Debug, Default)]
struct Sweep {
    /// Every process terminated, with the start time it was terminated as.
    terminated: Vec<(u32, DateTime<Utc>)>,
    /// Every process of the tree the sweep ever met, whatever became of it: the last word on each has
    /// [`look`], never the attempt to end it (F27-3 of release-0.2.23).
    tree: Vec<InTree>,
    /// Every process that may belong to the tree but has no readable start time, or could not be
    /// asked for it when it was to be terminated (F09-1), or names a parent that had ended and whose
    /// pid may have been another process's by then ([`orphans_of`]) or that started at its very own
    /// time ([`born_with`]), or sits below such a one ([`unreadable_below`]): not terminated. Only
    /// those still listed at the last read.
    unknown: Vec<Unchecked>,
    /// A round after the first found no live descendant.
    finished: bool,
    /// Any read of the table succeeded.
    read_any: bool,
}

/// A process a sweep took for part of the tree.
struct Taken<H> {
    pid: u32,
    created: DateTime<Utc>,
    /// Its pid cannot be given out again before the sweep ends (Windows: the handle it was
    /// terminated through, kept open).
    held: Option<H>,
    /// It has ended without being held: its pid may be another process's from now on. Never taken
    /// back, whatever a later read shows (F11-1 of release-0.2.23).
    ended: bool,
}

/// How [`sweep_rounds`] goes about it.
struct SweepRules {
    /// This process: it and its ancestors are never taken.
    me: u32,
    rounds: usize,
    pause: Duration,
    /// Processes the first table lists that were found ended before the sweep began: they are never
    /// terminated, whoever has their pid by now; what that table lists below them is the tree's
    /// (F17-1 of release-0.2.23).
    gone: Vec<Started>,
    /// [`TIES_IN_DOUBT`].
    ties_in_doubt: bool,
}

impl SweepRules {
    fn new(rounds: usize) -> Self {
        SweepRules {
            me: std::process::id(),
            rounds,
            pause: SWEEP_PAUSE,
            gone: Vec::new(),
            ties_in_doubt: TIES_IN_DOUBT,
        }
    }
}

/// (F46-1) The sweep rounds of a stop, its effects given by the caller (a test drives them): round 0
/// uses `first` (the table read before the registered children were killed), every later round
/// `read`s the table again after the pause of `rules`; each round takes the trees of `roots`
/// ([`tree_to_reap`]) and of every process an earlier round took, keeps what still is the process the
/// table showed (`same`), with every process taken before that still is, and terminates it. `seen` are
/// processes to stop with their trees that the caller does not hold: they count as taken from the
/// start (F08-1).
///
/// The sweep ends at the first round after round 0 that takes nothing new, finds nothing alive and
/// meets no process it could not check for the first time; or after the rounds of `rules`. A root that
/// the caller has just stopped but that still runs counts as alive (F05-1: it may start something in
/// its last moment). So at least one read follows the kills, and a grandchild forked after one read is
/// caught by the next. A round whose read fails finds nothing and does not end the sweep. This process
/// and its ancestors are never taken.
///
/// Which children a process taken earlier may have (F02-4, F03-6): all that name it, as long as it is
/// listed or its pid is held (`terminate` returned what holds it). Once it has ended without having
/// been held, none that was not taken while it was listed: one snapshot shows a parent with all the
/// children it has, and what turns up later may be the child of another process that had the pid for a
/// moment between two reads (F02-1 of release-0.2.23). That is not terminated but reported, with
/// everything below it ([`orphans_of`]).
///
/// On Linux an orphan gets a new parent as soon as its own ends. One forked between two reads by a
/// process that ended in between, by itself or by this sweep, is therefore not found (F03-1; a process
/// group or a subreaper would find it).
#[allow(clippy::too_many_arguments)]
fn sweep_rounds<H>(
    rules: &SweepRules,
    roots: &[StartedChild],
    seen: &[(u32, DateTime<Utc>)],
    first: Result<Vec<ScanProc>, String>,
    mut read: impl FnMut() -> Result<Vec<ScanProc>, String>,
    group_of: impl Fn(&ScanProc) -> Option<u32>,
    same: impl Fn(u32, DateTime<Utc>) -> PidIdentity,
    mut terminate: impl FnMut(u32, DateTime<Utc>) -> Option<H>,
) -> Sweep {
    let mut out = Sweep::default();
    let take = |(pid, created)| Taken {
        pid,
        created,
        held: None,
        ended: false,
    };
    // nothing of the tree is older than this
    let earliest = roots
        .iter()
        .map(|r| r.start.unwrap_or(r.no_earlier()))
        .chain(seen.iter().map(|s| s.1))
        .min()
        .unwrap_or(DateTime::<Utc>::MIN_UTC);
    let mut taken: Vec<Taken<H>> = seen.iter().copied().map(take).collect();
    let mut unknown: Vec<Unchecked> = Vec::new();
    let mut later: HashMap<Unchecked, DateTime<Utc>> = HashMap::new();
    // when a process without a start time was last listed
    let mut blank_at: HashMap<u32, DateTime<Utc>> = HashMap::new();
    let mut table = first;
    let mut roots = roots.to_vec();
    for round in 0..rules.rounds {
        if round > 0 {
            std::thread::sleep(rules.pause);
            table = read();
        }
        let Ok(t) = &table else { continue };
        out.read_any = true;
        // a held root whose start could not be read so far: the table knows it (F27-1 of release-0.2.23)
        for r in roots.iter_mut().filter(|r| r.reaped_at.is_none()) {
            r.learn(t.iter().find(|p| p.pid == r.pid).and_then(|p| p.created));
        }
        let mut all: Vec<StartedChild> = roots.clone();
        let mut doubtful: Vec<u32> = Vec::new();
        for k in taken.iter_mut() {
            let row = t.iter().find(|p| p.pid == k.pid);
            let listed = row.is_some_and(|p| p.created == Some(k.created));
            // a row without a start time may still be it
            let blank = row.is_some_and(|p| p.created.is_none());
            k.ended |= k.held.is_none() && !listed && !blank;
            let parent = k.held.is_some() || (listed && !k.ended);
            if !parent {
                let next = next_holder(t, (k.pid, Some(k.created)), &mut later);
                doubtful.extend(orphans_of(t, k.pid, k.created, next));
                if row.is_some() {
                    continue;
                }
            }
            all.push(StartedChild {
                pid: k.pid,
                start: Some(k.created),
                spawned_at: k.created,
                // an ended one has no children any more, only (Unix) the group it led
                reaped_at: (!parent).then_some(DateTime::<Utc>::MIN_UTC),
            });
        }
        let never = crate::liveness::proc::own_line(t, rules.me);
        let new = tree_to_reap(t, &all, &never, rules.ties_in_doubt, &group_of);
        let mut grew = !new.is_empty();
        doubtful.extend(doubtful_children(t, &all, &new, rules.ties_in_doubt));
        // the pids whose children are the tree's: not one that another process holds by now
        let parents: HashSet<u32> = all
            .iter()
            .filter(|s| s.reaped_at.is_none() || !t.iter().any(|p| p.pid == s.pid))
            .map(|s| s.pid)
            .chain(new.iter().map(|n| n.0))
            .collect();
        taken.extend(new.into_iter().map(|n| Taken {
            ended: round == 0 && rules.gone.contains(&n),
            ..take(n)
        }));
        // what is below a process that could not be checked stays in doubt when that one has ended,
        // also when another process has its pid by now (F11-3 of release-0.2.23)
        for &(pid, created) in &unknown {
            let row = t.iter().find(|p| p.pid == pid);
            let at = row.and_then(|p| p.created);
            let ours = |k: &Taken<H>| k.pid == pid && Some(k.created) == at;
            let ours = at.is_some() && taken.iter().any(ours);
            // listed without a start time before, with one now: the same process, unless it started
            // after it had been seen (the clocks differ by the slack at most)
            let slack = chrono::Duration::milliseconds(SPAWN_SLACK_MS);
            let seen = blank_at.get(&pid).filter(|_| created.is_none());
            let told = seen.zip(at).is_some_and(|(s, a)| a <= *s + slack);
            if row.is_some_and(|p| p.created == created) || (told && !ours) {
                doubtful.push(pid);
            } else if !ours {
                let next = next_holder(t, (pid, created), &mut later);
                doubtful.extend(orphans_of(t, pid, created.unwrap_or(earliest), next));
            }
        }
        for u in unreadable_below(t, &parents, &doubtful, &never) {
            let ours = taken.iter().any(|k| k.pid == u.0 && Some(k.created) == u.1);
            if !unknown.contains(&u) && !ours {
                // (F09-2) one more look: it may have ended by then, or have a start time that counts
                grew = true;
                unknown.push(u);
            }
        }
        let now = Utc::now();
        let blank = t.iter().filter(|p| p.created.is_none());
        blank_at.extend(blank.map(|p| (p.pid, now)));
        let mut alive = roots.iter().any(|r| {
            let at = t.iter().find(|p| p.pid == r.pid).and_then(|p| p.created);
            r.reaped_at.is_none()
                && at.is_some_and(|a| {
                    r.start.is_none_or(|s| s == a) && same(r.pid, a) == PidIdentity::Alive
                })
        });
        for k in taken.iter_mut() {
            if k.ended {
                continue;
            }
            match same(k.pid, k.created) {
                PidIdentity::Alive => alive = true,
                PidIdentity::Gone => {
                    k.ended = k.held.is_none();
                    continue;
                }
                PidIdentity::Unknown => {
                    let u = (k.pid, Some(k.created));
                    if !unknown.contains(&u) {
                        unknown.push(u);
                    }
                    continue;
                }
            }
            let held = terminate(k.pid, k.created);
            k.held = k.held.take().or(held);
            // it ended before it could be held, or (Unix) nothing holds it
            k.ended = k.held.is_none() && same(k.pid, k.created) == PidIdentity::Gone;
            if !out.terminated.contains(&(k.pid, k.created)) {
                out.terminated.push((k.pid, k.created));
            }
        }
        if !alive && !grew && round > 0 {
            out.finished = true;
            break;
        }
    }
    // one that could not be checked in some round and is not there any more is no news; a row that has
    // lost its start time may still be it (F27-2 of release-0.2.23)
    unknown.retain(|&(p, c)| {
        let same = |r: &ScanProc| r.pid == p && (r.created == c || r.created.is_none());
        let there = |t: &Vec<ScanProc>| t.iter().any(same);
        table.as_ref().map_or(true, there)
    });
    out.tree = taken
        .iter()
        .map(|k| InTree {
            pid: k.pid,
            created: k.created,
            ended: k.ended,
        })
        .collect();
    unknown.sort_unstable();
    out.unknown = unknown;
    out
}

impl ScanChildren {
    fn lock(&self) -> std::sync::MutexGuard<'_, ScanChildrenInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The deadline: refuse every later start and take the registered children out of the set
    /// (the lock is not held past that); read the process table once, then kill every registered
    /// child by its handle (on Unix also its process group, which it leads and holds) and sweep the
    /// trees of ALL the children the set started ([`sweep_rounds`]): round after round, until a
    /// round after the kills finds no live descendant (at most [`SWEEP_ROUNDS`]). When the table
    /// cannot be read, the later rounds read it again, and on Unix the group of a child already
    /// reaped is killed (its orphans keep it) unless another process holds that pid now; nothing
    /// is killed on a guess - never `taskkill /T` ([`stop_descendants`]). Then it waits - at most
    /// [`REAP_WAIT`], never unbounded - for the killed children to exit (reaping them) and for
    /// what it terminated to leave, and returns what is still alive ([`StopReport`]).
    ///
    /// The remaining limit (F45-2): a descendant that left the child's process group AND was
    /// re-parented - a daemon made with `setsid` after a double fork - is reachable by neither net
    /// (parent pid, process group) and is not swept. On Windows there is no net at all while the
    /// table cannot be read in any round: the registered children are killed, what they started is
    /// not (`table_read: false`).
    pub fn stop(&self) -> StopReport {
        let (mut held, mut roots) = {
            let mut g = self.lock();
            g.stopped = true;
            let held: Vec<(u64, std::process::Child)> = g.running.drain(..).collect();
            (held, g.started.clone())
        };
        // the first read comes before the kills: the tree with its parent links intact
        let first = live_table();
        // one whose start could not be read when it was started is asked once more, while it is held
        for r in roots.iter_mut().filter(|r| r.reaped_at.is_none()) {
            if r.start.is_none() {
                r.learn(started_held(r.pid));
            }
        }
        for (_, child) in held.iter_mut() {
            // the pid is held (an unreaped zombie on Unix, the open handle on Windows), so the
            // group it leads and the tree below it are this child's
            kill_group(child.id());
            let _ = child.kill();
        }
        if first.is_err() {
            // F45-2: what an exited child left behind - by its group (Unix), while no process
            // holds the pid again (a group id is not given out while the group has members)
            for r in roots.iter().filter(|r| r.reaped_at.is_some()) {
                if crate::liveness::proc::process_start_iso(r.pid).is_none() {
                    kill_group(r.pid);
                }
            }
        }
        let sweep = sweep_rounds(
            &SweepRules::new(SWEEP_ROUNDS),
            &roots,
            &[],
            first,
            live_table,
            group_of,
            identity_of,
            crate::liveness::proc::terminate_started,
        );
        // F45-7: the wait for a killed child is bounded and runs without the lock
        let until = std::time::Instant::now() + REAP_WAIT;
        let mut survivors: Vec<u32> = Vec::new();
        for (_, mut child) in held {
            let exited = loop {
                match child.try_wait() {
                    Ok(Some(_)) => break true,
                    Ok(None) if std::time::Instant::now() < until => {
                        std::thread::sleep(Duration::from_millis(25))
                    }
                    _ => break false,
                }
            };
            if exited {
                self.lock().mark_reaped(child.id());
            } else {
                survivors.push(child.id());
            }
        }
        let left = look_until(until, || {
            look(&sweep.tree, &sweep.unknown, process_start_iso)
        });
        survivors.extend(left.alive);
        let mut unknown = [left.unread, left.unsure].concat();
        unknown.sort_unstable();
        StopReport {
            survivors,
            table_read: sweep.read_any,
            finished: sweep.finished,
            unknown,
        }
    }

    /// (tests) The pids of the children whose exit is not confirmed yet.
    #[cfg(test)]
    pub(crate) fn running_pids(&self) -> Vec<u32> {
        self.lock().running.iter().map(|(_, c)| c.id()).collect()
    }

    /// (tests) The pid of every child ever started through this set.
    #[cfg(test)]
    pub(crate) fn started_pids(&self) -> Vec<u32> {
        self.lock().started.iter().map(|s| s.pid).collect()
    }
}

/// Stop the tree of ONE child, `pid`, spawned just after `spawned_at` (or started at that very time),
/// whose pid the caller HOLDS: the open handle on Windows, the unreaped child on Unix - so it cannot be
/// another process's. The child is stopped first, then everything below it ([`stop_descendants`]).
/// Where the process table gives no start time for it, or one from before the spawn (the clock was set
/// back), it is stopped by its held pid.
pub(crate) fn stop_held_tree(pid: u32, spawned_at: DateTime<Utc>) -> Stopped {
    stop_known_tree(pid, spawned_at, None)
}

/// [`stop_held_tree`] with the start time the caller read when it launched the child (`started`), for a
/// process table that gives none now.
pub(crate) fn stop_known_tree(
    pid: u32,
    spawned_at: DateTime<Utc>,
    started: Option<DateTime<Utc>>,
) -> Stopped {
    let first = live_table();
    let root = HeldRoot::find(&first, pid, spawned_at, started);
    let _held = match root.child.start {
        Some(at) if !root.foreign => crate::liveness::proc::terminate_started(pid, at),
        // (F03-4 of release-0.2.23) whatever its start time says: the caller holds the pid. What is
        // below it is not touched when it is from before the spawn, and stop_descendants says so
        _ => {
            crate::liveness::proc::terminate_pid(pid);
            None
        }
    };
    let mut stopped = stop_descendants(&root, first, &[], KILL_ROUNDS, |_| false);
    stopped.met_root(&root);
    stopped.left = look_until(std::time::Instant::now() + LEAVE_WAIT, || {
        look(&stopped.tree, &stopped.unknown, process_start_iso)
    });
    stopped
}

/// How long [`stop_held_tree`] waits for what it ended to leave.
const LEAVE_WAIT: Duration = Duration::from_secs(3);

/// Stop the tree of the process that started at exactly `started` and ran as `pid` when it was last
/// seen, without holding it: nothing happens unless the process table still gives that start time, and
/// from then on it is stopped like any process of a tree - only while it is that process, and what
/// names its pid after another process got it is left alone (F05-4, F06-4, F08-1).
pub(crate) fn stop_seen_tree(pid: u32, started: DateTime<Utc>) {
    let first = live_table();
    let there = |t: &Vec<ScanProc>| t.iter().any(|p| p.pid == pid && p.created == Some(started));
    if !first.as_ref().is_ok_and(there) {
        return;
    }
    sweep_rounds(
        &SweepRules::new(KILL_ROUNDS),
        &[],
        &[(pid, started)],
        first,
        live_table,
        |_| None,
        identity_of,
        crate::liveness::proc::terminate_started,
    );
}

/// The child one stop is about; the caller holds its pid. What can be known of its start time is asked
/// ONCE, before anything is ended, and this value goes through the whole stop - the enumeration, the
/// termination and the report: a later read that fails cannot take it back (F32-1 of release-0.2.23).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeldRoot {
    pub child: StartedChild,
    /// It started before its spawn (F02-2): the pid is another process's, or the clock was set back.
    pub foreign: bool,
}

impl HeldRoot {
    /// The child `pid`, spawned just after `spawned_at`: its start is the one `table` gives, or, for one
    /// that has exited, the one read at its launch (`started`), or else what its handle says.
    pub(crate) fn find(
        table: &Result<Vec<ScanProc>, String>,
        pid: u32,
        spawned_at: DateTime<Utc>,
        started: Option<DateTime<Utc>>,
    ) -> HeldRoot {
        HeldRoot::find_with(table, pid, spawned_at, |p| {
            started.or_else(|| started_held(p))
        })
    }

    fn find_with(
        table: &Result<Vec<ScanProc>, String>,
        pid: u32,
        spawned_at: DateTime<Utc>,
        held: impl FnOnce(u32) -> Option<DateTime<Utc>>,
    ) -> HeldRoot {
        let listed = match table {
            Ok(t) => t.iter().find(|p| p.pid == pid).and_then(|p| p.created),
            Err(_) => None,
        };
        let child = StartedChild {
            pid,
            start: listed.or_else(|| held(pid)),
            spawned_at,
            reaped_at: None,
        };
        HeldRoot {
            child,
            foreign: child.start.is_some_and(|s| s < child.no_earlier()),
        }
    }
}

impl Stopped {
    /// The child itself is looked at like the rest.
    fn met_root(&mut self, root: &HeldRoot) {
        let pid = root.child.pid;
        match root.child.start {
            Some(created) => self.tree.push(InTree {
                pid,
                created,
                ended: false,
            }),
            None => self.unknown.push((pid, None)),
        }
    }

    /// Why this stop cannot say that nothing of the tree `pid` is left, `None` when it can (by the last
    /// look of [`stop_held_tree`]): every reason, with every pid (F32-4 of release-0.2.23).
    pub(crate) fn incomplete(&self, pid: u32) -> Option<String> {
        let list = |p: &[u32]| p.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        let mut why = Vec::new();
        if self.foreign_root {
            why.push(format!(
                "pid {pid} started before its time, as another process or a clock set back would; nothing below it was stopped"
            ));
        } else if !self.finished {
            why.push(
                "new processes of the tree kept turning up, or the process table could not be read"
                    .to_string(),
            );
        }
        if !self.left.alive.is_empty() {
            why.push(format!("pid {} still runs", list(&self.left.alive)));
        }
        if !(self.left.unread.is_empty() && self.left.unsure.is_empty()) {
            let pids = [self.left.unread.as_slice(), self.left.unsure.as_slice()].concat();
            why.push(format!("pid {} could not be checked", list(&pids)));
        }
        (!why.is_empty()).then(|| why.join("; "))
    }
}

/// What [`stop_descendants`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Stopped {
    /// The processes terminated, with their start times.
    pub terminated: Vec<(u32, DateTime<Utc>)>,
    /// Every process of the tree it met ([`look`] says what became of them).
    pub tree: Vec<InTree>,
    /// What the last look of [`stop_held_tree`] found.
    pub left: Left,
    /// Processes that may belong to the tree but could not be verified ([`unreadable_below`]) and
    /// were still there at the last look.
    pub unknown: Vec<Unchecked>,
    /// A later look found nothing more.
    pub finished: bool,
    /// The pid turned out to be another process's: nothing was stopped (and not `finished`).
    pub foreign_root: bool,
}

/// Stop everything below the child `root` (the caller has just stopped
/// the child itself and still holds its pid), from the process table `first` read before that: round
/// after round ([`sweep_rounds`], at most `rounds` of them) what started at or after its parent did and
/// still is that process - except what `spare` names (a test's), which is reported as not checked, and
/// what the caller found ended since `first` was read (`gone`). Never `taskkill /T`: it walks parent
/// pids alone, so once a pid was given out again it reaches processes nobody here started.
///
/// Not found, as with `taskkill /T` before (F03-1, F06-2): a helper whose own parent had already ended
/// when the tree was first looked at - nothing links it to the root any more; on Linux also one whose
/// parent started it and ended between two looks. A job object (Windows) and a process group or
/// subreaper (Linux) would.
pub(crate) fn stop_descendants(
    root: &HeldRoot,
    first: Result<Vec<ScanProc>, String>,
    gone: &[Started],
    rounds: usize,
    spare: impl Fn(u32) -> bool,
) -> Stopped {
    if root.foreign {
        return Stopped {
            foreign_root: true,
            ..Stopped::default()
        };
    }
    let sweep = sweep_rounds(
        &SweepRules {
            gone: gone.to_vec(),
            ..SweepRules::new(rounds)
        },
        &[root.child],
        &[],
        first,
        live_table,
        |_| None,
        |p, created| match identity_of(p, created) {
            PidIdentity::Alive if spare(p) => PidIdentity::Unknown,
            id => id,
        },
        crate::liveness::proc::terminate_started,
    );
    Stopped {
        terminated: sweep.terminated,
        tree: sweep.tree,
        left: Left::default(),
        unknown: sweep.unknown,
        finished: sweep.finished,
        foreign_root: false,
    }
}

/// (Unix) Kill the process group `pgid` (a registered child leads its own); a no-op on Windows.
fn kill_group(pgid: u32) {
    #[cfg(unix)]
    {
        if pgid > 1 {
            let _ = Command::new("kill")
                .args(["-9", "--", &format!("-{pgid}")])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    #[cfg(not(unix))]
    let _ = pgid;
}

thread_local! {
    /// The [`ScanChildren`] this thread's children are registered in, if any.
    static SCAN_CHILDREN: std::cell::RefCell<Option<Arc<ScanChildren>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `f` on this thread with `set` bound: every child started meanwhile through
/// [`run_registered`] is registered in it (and stopped with it).
pub fn with_scan_children<T>(set: Arc<ScanChildren>, f: impl FnOnce() -> T) -> T {
    SCAN_CHILDREN.with(|s| *s.borrow_mut() = Some(set));
    let out = f();
    SCAN_CHILDREN.with(|s| *s.borrow_mut() = None);
    out
}

/// The error of a start refused, or a child killed, by [`ScanChildren::stop`].
fn stopped_error() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::TimedOut, "stopped by the deadline")
}

/// Run `cmd` to its end and collect its output, as `Command::output` does - registered in this
/// thread's [`ScanChildren`] when one is bound: then stdin is null, stdout and stderr are read from
/// pipes, the child (on Unix) leads a process group of its own, it stays registered until its exit
/// is confirmed, and a stop kills it (`Err`); a start after a stop is refused (`Err`, nothing is
/// started).
pub(crate) fn run_registered(cmd: Command) -> std::io::Result<Output> {
    run_registered_with(cmd, true, None, None)
}

/// (F45-5) What a registered child printed so far - stdout, stderr; of each the last
/// [`SINK_KEEP`] bytes - copied as it is read, so the caller of a deadline that stopped the child
/// still sees what it printed before.
pub(crate) type OutputSink = Arc<Mutex<(Vec<u8>, Vec<u8>)>>;

/// How many of the last bytes of each stream an [`OutputSink`] keeps.
const SINK_KEEP: usize = 64 * 1024;

/// [`run_registered`], its output also copied into `sink` as it is read.
pub(crate) fn run_registered_into(cmd: Command, sink: OutputSink) -> std::io::Result<Output> {
    run_registered_with(cmd, true, Some(sink), None)
}

/// What a child that is talked to over its stdin is told, and when it has answered.
pub(crate) struct Dialog {
    /// Written to the child's stdin at once.
    pub say: String,
    /// Asked with everything the child has printed so far after every read of its stdout. Its stdin
    /// is closed when this says so - not before: a child that stops at the end of its input would
    /// take the answer with it.
    pub answered: fn(&[u8]) -> bool,
}

/// [`run_registered_into`] for a child that answers on stdout what it reads on stdin. Only under
/// [`within`]: nothing else ends a child that never answers.
pub(crate) fn run_registered_dialog(
    cmd: Command,
    dialog: Dialog,
    sink: OutputSink,
) -> std::io::Result<Output> {
    if SCAN_CHILDREN.with(|s| s.borrow().is_none()) {
        return Err(std::io::Error::other("a dialog needs a deadline"));
    }
    run_registered_with(cmd, true, Some(sink), Some(dialog))
}

/// The stdout of a [`Dialog`]'s child: closes the child's stdin once it has answered (or ended).
struct Answers<R> {
    out: R,
    stdin: Option<std::process::ChildStdin>,
    answered: fn(&[u8]) -> bool,
    seen: Vec<u8>,
}

impl<R: Read> Read for Answers<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.out.read(buf)?;
        if self.stdin.is_some() {
            self.seen.extend_from_slice(&buf[..n]);
            if n == 0 || (self.answered)(&self.seen) {
                self.stdin = None;
            }
        }
        Ok(n)
    }
}

/// Read `r` to its end; every chunk is also appended to `sink`'s stdout (`err: false`) or stderr
/// buffer, which keeps its last [`SINK_KEEP`] bytes.
pub(crate) fn read_copying(mut r: impl Read, sink: Option<(OutputSink, bool)>) -> Vec<u8> {
    let mut all = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                all.extend_from_slice(&buf[..n]);
                if let Some((s, err)) = &sink {
                    let mut g = s.lock().unwrap_or_else(|e| e.into_inner());
                    let v = if *err { &mut g.1 } else { &mut g.0 };
                    v.extend_from_slice(&buf[..n]);
                    let over = v.len().saturating_sub(SINK_KEEP);
                    v.drain(..over);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    all
}

/// One pipe of a command, read on a thread of its own.
pub(crate) struct Drain {
    /// `None` once the answer was given: what still comes is read and thrown away.
    read: Arc<Mutex<Option<Vec<u8>>>>,
    thread: std::thread::JoinHandle<()>,
}

impl Drain {
    pub(crate) fn of(mut pipe: impl Read + Send + 'static) -> Drain {
        let read = Arc::new(Mutex::new(Some(Vec::new())));
        let into = read.clone();
        let thread = std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            while let Ok(n @ 1..) = pipe.read(&mut buf) {
                if let Some(all) = into.lock().ok().as_mut().and_then(|g| g.as_mut()) {
                    all.extend_from_slice(&buf[..n]);
                }
            }
        });
        Drain { read, thread }
    }

    /// What was read until the pipe closed or `by` came, and whether the pipe is still open.
    pub(crate) fn take(self, by: Instant) -> (String, bool) {
        while !self.thread.is_finished() && Instant::now() < by {
            std::thread::sleep(Duration::from_millis(20));
        }
        let open = !self.thread.is_finished();
        let bytes = self.read.lock().ok().and_then(|mut b| b.take());
        let bytes = bytes.unwrap_or_default();
        (String::from_utf8_lossy(&bytes).into_owned(), open)
    }
}

/// [`run_registered`]; `pipes: false` (tests) gives the child no stdout / stderr at all - as a
/// wrapper that closed both and keeps running looks to the reader; `sink` gets a copy of the
/// output as it is read ([`run_registered_into`]).
fn run_registered_with(
    mut cmd: Command,
    pipes: bool,
    sink: Option<OutputSink>,
    dialog: Option<Dialog>,
) -> std::io::Result<Output> {
    let Some(set) = SCAN_CHILDREN.with(|s| s.borrow().clone()) else {
        return cmd.output();
    };
    cmd.stdin(if dialog.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    if pipes {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let (id, in_pipe, out_pipe, err_pipe) = {
        let mut g = set.lock();
        if g.stopped {
            return Err(stopped_error());
        }
        // started under the lock: a stop either sees this child or this start sees the stop
        let spawned_at = Utc::now();
        let mut child = cmd.spawn()?;
        let input = child.stdin.take();
        let out = child.stdout.take();
        let err = child.stderr.take();
        g.next_id += 1;
        let id = g.next_id;
        let pid = child.id();
        g.started.push(StartedChild {
            pid,
            start: started_held(pid),
            spawned_at,
            reaped_at: None,
        });
        g.running.push((id, child));
        (id, input, out, err)
    };
    // stderr on a helper thread, stdout here: both end when the child (and whatever inherited the
    // pipes) closes them, exits or is killed
    let err_sink = sink.clone().map(|s| (s, true));
    let err_reader = err_pipe.map(|e| std::thread::spawn(move || read_copying(e, err_sink)));
    let out_sink = sink.map(|s| (s, false));
    let stdout = match (out_pipe, dialog) {
        (Some(o), Some(d)) => {
            let mut stdin = in_pipe;
            // a child that is gone already answers nothing: the read below finds its end
            if let Some(i) = stdin.as_mut() {
                let _ = std::io::Write::write_all(i, d.say.as_bytes());
                let _ = std::io::Write::flush(i);
            }
            let answers = Answers {
                out: o,
                stdin,
                answered: d.answered,
                seen: Vec::new(),
            };
            read_copying(answers, out_sink)
        }
        (Some(o), None) => read_copying(o, out_sink),
        (None, _) => Vec::new(),
    };
    let stderr = err_reader.and_then(|h| h.join().ok()).unwrap_or_default();
    let status = wait_registered(&set, id)?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// (F32-4) Wait for the registered child `id` to exit WITHOUT taking it out of the set first: it is
/// polled under the lock and leaves the registry only once its exit is confirmed, so a stop that
/// fires meanwhile still kills it. `Err` when the stop took it (killed and reaped it).
fn wait_registered(set: &ScanChildren, id: u64) -> std::io::Result<ExitStatus> {
    let mut pause = Duration::from_millis(1);
    loop {
        {
            let mut g = set.lock();
            let Some(pos) = g.running.iter().position(|(i, _)| *i == id) else {
                return Err(stopped_error());
            };
            match g.running[pos].1.try_wait() {
                Ok(Some(status)) => {
                    let (_, child) = g.running.swap_remove(pos);
                    #[cfg(windows)]
                    g.exited.push(child);
                    #[cfg(not(windows))]
                    g.mark_reaped(child.id());
                    return Ok(status);
                }
                Ok(None) => {}
                // it stays registered: a stop still kills it
                Err(e) => return Err(e),
            }
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(50));
    }
}

/// `f()` on a thread of its own bound to a fresh [`ScanChildren`]: its result when it is ready
/// within `deadline`; else every child it started is stopped ([`ScanChildren::stop`] - it returns
/// once its sweep has run to its end) and the answer is `None`. The worker thread - whose children
/// are gone and whose next start is refused - is then given [`WORKER_GRACE`] to end and joined when
/// it does; one still busy past that is left behind (its result is never used; the process ends
/// without waiting for it).
pub fn within<T: Send + 'static>(
    deadline: Duration,
    f: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    within_stopping(deadline, f, Arc::new(ScanChildren::default()))
}

/// [`within`] with the set given by the caller (a test reads its pids afterwards).
pub fn within_stopping<T: Send + 'static>(
    deadline: Duration,
    f: impl FnOnce() -> Option<T> + Send + 'static,
    children: Arc<ScanChildren>,
) -> Option<T> {
    // A child of work that misses the deadline must not keep this process's own output open (a
    // reader that waits for end-of-stream - Claude Code collecting the hook's output - would wait
    // for it): this process's standard handles are made non-inheritable first, as the detached
    // maintenance pass does. A child's own stdout/stderr pipes are not affected.
    std_handles_not_inheritable();
    let bound = Arc::clone(&children);
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::Builder::new()
        .name("c3-bounded".to_string())
        .spawn(move || {
            let _ = tx.send(with_scan_children(bound, f));
        })
        .ok()?;
    match rx.recv_timeout(deadline) {
        Ok(v) => {
            let _ = worker.join();
            v
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            // the worker ended without an answer (it panicked)
            let _ = worker.join();
            None
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            for line in children.stop().lines() {
                eprintln!("{line}");
            }
            if rx.recv_timeout(WORKER_GRACE).is_ok() || worker.is_finished() {
                let _ = worker.join();
            }
            None
        }
    }
}

/// Make this process's standard handles non-inheritable (Windows; elsewhere a no-op): a child
/// started later keeps only the handles it is given explicitly.
fn std_handles_not_inheritable() {
    #[cfg(windows)]
    {
        const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
        const STD_HANDLES: [u32; 3] = [-10i32 as u32, -11i32 as u32, -12i32 as u32];
        extern "system" {
            fn GetStdHandle(n: u32) -> isize;
            fn SetHandleInformation(h: isize, mask: u32, flags: u32) -> i32;
        }
        for n in STD_HANDLES {
            // SAFETY: GetStdHandle takes a constant and returns a handle value (or 0 / -1); a
            // valid handle is only re-flagged, never closed.
            unsafe {
                let h = GetStdHandle(n);
                if h != 0 && h != -1 {
                    SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liveness::proc::process_started;

    /// A child that sleeps for 30 s (a cross-platform sleeper, as the liveness tests use).
    fn sleeper() -> Command {
        if cfg!(windows) {
            let mut c = Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        }
    }

    /// Wait (at most 10 s) until none of `pids` is in the process table; the ones still there.
    fn still_alive_after_wait(pids: &[u32]) -> Vec<u32> {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let alive: Vec<u32> = pids
                .iter()
                .copied()
                .filter(|&p| crate::liveness::proc::process_start_iso(p).is_some())
                .collect();
            if alive.is_empty() || std::time::Instant::now() >= until {
                return alive;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    // (R2, F13-5) A stopped set kills the child it is running (no process outlives the stop) and
    // refuses every later start; a thread bound to no set runs its command plainly.
    #[test]
    fn a_stopped_scan_kills_its_running_child_and_starts_no_other() {
        let set = Arc::new(ScanChildren::default());
        let bound = Arc::clone(&set);
        let worker =
            std::thread::spawn(move || with_scan_children(bound, || run_registered(sleeper())));
        let until = std::time::Instant::now() + Duration::from_secs(20);
        let pid = loop {
            if let Some(p) = set.running_pids().first() {
                break *p;
            }
            assert!(
                std::time::Instant::now() < until,
                "the sleeper never started"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        let t = std::time::Instant::now();
        set.stop();
        let r = worker.join().unwrap();
        assert!(r.is_err(), "a stopped child is an error: {r:?}");
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
        assert!(
            crate::liveness::proc::process_start_iso(pid).is_none(),
            "the child {pid} outlived the stop"
        );
        assert!(set.running_pids().is_empty());
        // a later start is refused: nothing is started
        let bound = Arc::clone(&set);
        let r = std::thread::spawn(move || {
            with_scan_children(bound, || {
                let mut g = Command::new("git");
                g.arg("--version");
                run_registered(g)
            })
        })
        .join()
        .unwrap();
        assert!(r.is_err());
        assert_eq!(set.started_pids(), vec![pid]);
        // unbound: as Command::output
        let mut g = Command::new("git");
        g.arg("--version");
        assert!(run_registered(g).unwrap().status.success());
        // bound and not stopped: the output is collected as Command::output collects it
        let fresh = Arc::new(ScanChildren::default());
        let out = with_scan_children(Arc::clone(&fresh), || {
            let mut g = Command::new("git");
            g.arg("--version");
            run_registered(g)
        })
        .unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).starts_with("git version"));
        assert!(fresh.running_pids().is_empty());
    }

    // (F32-4) A child whose pipes are at their end (here: it has none) but which keeps running
    // stays registered until it exits: the deadline still kills it, and nothing of it outlives the
    // caller of `within`.
    #[test]
    fn a_child_stays_under_the_deadline_until_it_has_exited() {
        let children = Arc::new(ScanChildren::default());
        let t = std::time::Instant::now();
        let out = within_stopping(
            Duration::from_millis(1500),
            || {
                run_registered_with(sleeper(), false, None, None)
                    .ok()
                    .map(|_| ())
            },
            Arc::clone(&children),
        );
        assert_eq!(out, None);
        assert!(t.elapsed() < Duration::from_secs(12), "{:?}", t.elapsed());
        let started = children.started_pids();
        assert_eq!(started.len(), 1, "the sleeper never started");
        assert!(children.running_pids().is_empty());
        assert_eq!(
            still_alive_after_wait(&started),
            Vec::<u32>::new(),
            "the child outlived the deadline"
        );
    }

    /// A shim that starts a long-lived grandchild (its output not on the shim's pipes) and exits at
    /// once: a `.cmd` on Windows, `sh -c` elsewhere.
    fn exiting_shim(dir: &std::path::Path) -> Command {
        if cfg!(windows) {
            let p = dir.join("shim.cmd");
            std::fs::write(
                &p,
                "@echo off\r\nstart \"\" /b ping -n 30 127.0.0.1 >nul 2>nul\r\nexit /b 0\r\n",
            )
            .unwrap();
            Command::new(p)
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", "sleep 30 >/dev/null 2>&1 </dev/null & exit 0"]);
            c
        }
    }

    // (F31-1) A shim that already exited - started and reaped through the set - leaves a
    // grandchild running; when the deadline fires, the stop sweeps the shim's tree too: after
    // `within` returns, nothing of that tree is alive.
    #[test]
    fn the_deadline_reaps_what_an_exited_shim_left_behind() {
        let dir = std::env::temp_dir().join(format!(
            "c3-bounded-shim-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let children = Arc::new(ScanChildren::default());
        // watch the tree while it runs: the shim's pid, then its child once it shows (by parent
        // pid, or - an orphan on Unix - by the shim's process group)
        let watch = Arc::clone(&children);
        let watcher = std::thread::spawn(move || {
            let until = std::time::Instant::now() + Duration::from_secs(4);
            while std::time::Instant::now() < until {
                if let Some(&shim) = watch.started_pids().first() {
                    let found: Vec<u32> = crate::liveness::proc::enumerate_processes()
                        .iter()
                        .filter(|p| p.pid != shim)
                        .filter(|p| {
                            p.ppid == shim
                                || crate::liveness::proc::process_group(p.pid) == Some(shim)
                        })
                        .map(|p| p.pid)
                        .collect();
                    if !found.is_empty() {
                        return found;
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Vec::new()
        });
        let dir_w = dir.clone();
        let out = within_stopping(
            Duration::from_secs(5),
            move || {
                // the shim exits at once (and is reaped, or - while its child holds the pipes -
                // waits registered); the work goes on past the deadline
                let _ = run_registered(exiting_shim(&dir_w));
                std::thread::sleep(Duration::from_secs(20));
                Some(())
            },
            Arc::clone(&children),
        );
        assert_eq!(out, None);
        let tree = watcher.join().unwrap();
        assert!(!tree.is_empty(), "the shim's grandchild was never seen");
        assert!(children.running_pids().is_empty());
        let alive = still_alive_after_wait(&tree);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            alive.is_empty(),
            "outlived the deadline: {alive:?} of {tree:?}"
        );
    }

    fn row(pid: u32, ppid: u32, at: i64) -> ScanProc {
        ScanProc {
            pid,
            ppid,
            name: String::new(),
            created: DateTime::from_timestamp(at, 0),
            command_line: String::new(),
        }
    }

    fn root(pid: u32, at: i64, reaped: Option<i64>) -> StartedChild {
        StartedChild {
            pid,
            start: DateTime::from_timestamp(at, 0),
            spawned_at: DateTime::from_timestamp(at, 0).unwrap(),
            reaped_at: reaped.and_then(|t| DateTime::from_timestamp(t, 0)),
        }
    }

    fn pids(v: &[(u32, DateTime<Utc>)]) -> Vec<u32> {
        let mut p: Vec<u32> = v.iter().map(|x| x.0).collect();
        p.sort();
        p
    }

    // (F31-1) The sweep takes the tree of every child the set started - running or reaped - and
    // never a process older than the child, a child of a process that reused a reaped child's pid,
    // or a row without a start time.
    #[test]
    fn the_sweep_takes_only_what_the_children_started() {
        let table = vec![
            row(100, 1, 1000),   // a held child itself (killed by its handle, not swept)
            row(101, 100, 1001), // its child
            row(102, 101, 1002), // its grandchild
            row(103, 101, 990),  // "child" of 101 older than 101: 101's pid was reused before
            row(104, 100, 999),  // older than the root: not its child
            row(200, 1, 2000),   // pid 200 reused (the child 200 was reaped at 1600)
            row(201, 200, 2001), // the reuser's child: not swept
            row(202, 200, 1550), // the reaped child's own child, started before it was reaped
            row(203, 202, 1560), // and its child
            ScanProc {
                created: None,
                ..row(105, 100, 0)
            }, // no start time: never taken
        ];
        let roots = [root(100, 1000, None), root(200, 1500, Some(1600))];
        let got = tree_to_reap(&table, &roots, &HashSet::new(), true, |_| None);
        assert_eq!(pids(&got), vec![101, 102, 202, 203]);
        let long_ago = [root(100, 0, None)];
        let got = tree_to_reap(&table, &long_ago, &HashSet::new(), true, |_| None);
        assert!(pids(&got).contains(&101));
    }

    // (F46-1, F45-2) A registered child whose start time cannot be read (already a zombie) still
    // has its tree swept - from the time the set spawned it, less the slack of a whole-second boot
    // time - and nothing older than that is taken.
    #[test]
    fn a_zombie_child_is_swept_from_the_time_it_was_spawned() {
        let table = vec![
            row(101, 100, 1001), // its child
            row(102, 101, 1002), // its grandchild
            row(103, 100, 999),  // within the two seconds of a whole-second boot time
            row(104, 100, 990),  // far older than the spawn: not its child
            row(301, 1, 1003),   // an orphan in its group (Unix)
            ScanProc {
                // the two clocks read a moment apart: taken everywhere
                created: DateTime::from_timestamp_millis(999_950),
                ..row(105, 100, 0)
            },
        ];
        let zombie = StartedChild {
            pid: 100,
            start: None,
            spawned_at: DateTime::from_timestamp(1000, 0).unwrap(),
            reaped_at: None,
        };
        let group = |p: &ScanProc| (p.pid == 301).then_some(100);
        let got = tree_to_reap(&table, &[zombie], &HashSet::new(), TIES_IN_DOUBT, group);
        // (F32-1) on Windows 103 and 105 may be orphans of the pid's owner before: nothing is taken
        let want: &[u32] = if cfg!(windows) {
            &[]
        } else {
            &[101, 102, 103, 105, 301]
        };
        assert_eq!(pids(&got), want);
        let mut doubtful = doubtful_children(&table, &[zombie], &[], TIES_IN_DOUBT);
        doubtful.sort_unstable();
        let want: &[u32] = if cfg!(windows) { &[101, 105] } else { &[] };
        assert_eq!(doubtful, want, "102 follows from 101");
    }

    /// A fake process table for [`sweep_rounds`]: what each read returns, in order (the last one
    /// repeats), with the pids terminated so far left out of every later read.
    struct FakeTables {
        reads: Vec<Result<Vec<ScanProc>, String>>,
        next: usize,
        killed: Arc<Mutex<Vec<u32>>>,
    }

    impl FakeTables {
        fn new(reads: Vec<Result<Vec<ScanProc>, String>>) -> Self {
            FakeTables {
                reads,
                next: 0,
                killed: Arc::new(Mutex::new(Vec::new())),
            }
        }

        fn first(&mut self) -> Result<Vec<ScanProc>, String> {
            self.read()
        }

        fn read(&mut self) -> Result<Vec<ScanProc>, String> {
            let i = self.next.min(self.reads.len() - 1);
            self.next += 1;
            let killed = self.killed.lock().unwrap().clone();
            self.reads[i]
                .clone()
                .map(|t| t.into_iter().filter(|p| !killed.contains(&p.pid)).collect())
        }
    }

    fn alive_if(yes: bool) -> PidIdentity {
        if yes {
            PidIdentity::Alive
        } else {
            PidIdentity::Gone
        }
    }

    fn run_sweep(fake: &mut FakeTables, roots: &[StartedChild]) -> Sweep {
        let first = fake.first();
        let killed_same = Arc::clone(&fake.killed);
        let killed_term = Arc::clone(&fake.killed);
        sweep_rounds(
            &fake_rules(),
            roots,
            &[],
            first,
            || fake.read(),
            |_| None,
            move |p, _| alive_if(!killed_same.lock().unwrap().contains(&p)),
            move |p, _| {
                killed_term.lock().unwrap().push(p);
                Some(())
            },
        )
    }

    fn fake_rules() -> SweepRules {
        SweepRules {
            me: u32::MAX,
            rounds: SWEEP_ROUNDS,
            pause: Duration::from_millis(1),
            gone: Vec::new(),
            ties_in_doubt: true,
        }
    }

    // (F46-1) A grandchild forked after a read - here: after the read that preceded the kills - is
    // caught by the next round; the sweep goes on until a round finds no live descendant.
    #[test]
    fn a_grandchild_forked_after_a_read_is_caught_by_the_next_round() {
        let roots = [root(100, 1000, None)];
        let mut fake = FakeTables::new(vec![
            Ok(vec![row(101, 100, 1001)]),
            Ok(vec![row(101, 100, 1001), row(102, 101, 1002)]),
            Ok(vec![row(102, 101, 1002), row(103, 102, 1003)]),
            Ok(vec![]),
        ]);
        let sweep = run_sweep(&mut fake, &roots);
        assert_eq!(pids(&sweep.terminated), vec![101, 102, 103]);
        assert!(sweep.finished && sweep.read_any);
        assert_eq!(
            fake.next, 4,
            "the sweep ends at the first round that finds nothing"
        );
        // round 0 found nothing: one more read follows the kills all the same
        let mut fake = FakeTables::new(vec![Ok(vec![]), Ok(vec![row(101, 100, 1001)]), Ok(vec![])]);
        let sweep = run_sweep(&mut fake, &roots);
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert!(sweep.finished);
    }

    /// What each read shows at `now`, and what `terminate` does, given by the test: a process is the
    /// same as long as the last read listed it.
    fn run_tables(tables: Vec<Vec<ScanProc>>, held: bool) -> Sweep {
        run_tables_of(tables, held, &[root(100, 1000, None)], &[], &[])
    }

    /// [`run_tables`] for these `roots` and `seen` processes; those of `unreadable` are listed with
    /// their start time, which cannot be read again when they are to be terminated.
    fn run_tables_of(
        tables: Vec<Vec<ScanProc>>,
        held: bool,
        roots: &[StartedChild],
        seen: &[(u32, DateTime<Utc>)],
        unreadable: &[u32],
    ) -> Sweep {
        let next = std::cell::Cell::new(0usize);
        let at = |i: usize| tables[i.min(tables.len() - 1)].clone();
        sweep_rounds(
            &fake_rules(),
            roots,
            seen,
            Ok(at(0)),
            || {
                next.set(next.get() + 1);
                Ok(at(next.get()))
            },
            |_| None,
            |p, c| {
                let now = at(next.get());
                match now.iter().find(|r| r.pid == p) {
                    Some(_) if unreadable.contains(&p) => PidIdentity::Unknown,
                    r => alive_if(r.is_some_and(|r| r.created == Some(c))),
                }
            },
            |_, _| held.then_some(()),
        )
    }

    /// (F02-4, F03-6) A process that outlives the first attempt to terminate it and starts another
    /// one after it: the new one is taken too. The times lie ahead of the clock, where a cap at the
    /// time of the attempt would leave it out.
    #[test]
    fn a_child_forked_after_the_attempt_to_stop_its_parent_is_taken() {
        let soon = Utc::now().timestamp() + 60;
        for held in [false, true] {
            let sweep = run_tables(
                vec![
                    vec![row(101, 100, 1001)],
                    vec![row(101, 100, 1001), row(102, 101, soon)],
                    vec![],
                ],
                held,
            );
            assert_eq!(pids(&sweep.terminated), vec![101, 102], "held: {held}");
            assert!(sweep.finished);
        }
    }

    /// A process that ended unheld between two reads, what names it turning up after that: reported,
    /// not terminated. Once another process holds that pid, only what started before it is.
    #[test]
    fn a_child_of_a_parent_that_left_between_two_reads_is_reported() {
        let now = Utc::now().timestamp();
        let sweep = run_tables(
            vec![vec![row(101, 100, 1001)], vec![row(102, 101, now - 5)]],
            false,
        );
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert_eq!(unchecked(&sweep), vec![102]);
        let sweep = run_tables(
            vec![
                vec![row(101, 100, 1001)],
                vec![
                    row(101, 7, now - 10),
                    row(102, 101, now - 20),
                    row(103, 101, now - 5),
                ],
            ],
            false,
        );
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert_eq!(unchecked(&sweep), vec![102], "103 is not ours");
        assert!(sweep.finished);
    }

    /// (F02-2) A pid that another process holds - it started well before our child was spawned - is
    /// not our child: nothing below it is stopped, and the stop does not say that it finished.
    #[test]
    fn a_root_older_than_its_spawn_is_not_the_child() {
        let table = Ok(vec![row(100, 1, 1000), row(101, 100, 1001)]);
        let at = |s: i64| DateTime::from_timestamp(s, 0).unwrap();
        let find = |pid, spawned| HeldRoot::find(&table, pid, at(spawned), None);
        let (ours, none) = (find(100, 1000), find(9_000_001, 1000));
        assert_eq!((ours.child.start, ours.foreign), (Some(at(1000)), false));
        assert_eq!((none.child.start, none.foreign), (None, false));
        // (@935) one the table no longer gives a start for has the one read at its launch
        let launched = |pid, start| HeldRoot::find(&table, pid, at(1000), Some(at(start)));
        assert_eq!(launched(9_000_001, 1001).child.start, Some(at(1001)));
        assert_eq!(launched(100, 1001).child.start, Some(at(1000)));
        let foreign = find(100, 1010);
        assert!(foreign.foreign);
        let got = stop_descendants(&foreign, table, &[], 1, |_| false);
        assert!(got.foreign_root && !got.finished && got.terminated.is_empty());
    }

    /// (F05-1) The root was told to stop but still runs: the sweep goes on until it is gone, and takes
    /// what it started in its last moment.
    #[test]
    fn the_sweep_waits_for_a_root_that_still_runs() {
        let now = Utc::now().timestamp();
        let run = row(100, 1, 1000);
        let sweep = run_tables(
            vec![
                vec![run.clone()],
                vec![run.clone()],
                vec![run.clone()],
                vec![row(101, 100, now)],
                vec![],
            ],
            false,
        );
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert!(sweep.finished);
        // it never ends: the sweep does not say that it finished
        assert!(!run_tables(vec![vec![run]], false).finished);
    }

    /// (F05-3) A pid held by a process whose start time nobody knows: what names it is not taken.
    #[test]
    fn nothing_is_taken_below_a_holder_without_a_start_time() {
        let holder = ScanProc {
            created: None,
            ..row(300, 1, 0)
        };
        let table = vec![holder, row(301, 300, 1200)];
        let reaped = root(300, 1000, Some(1500));
        assert!(tree_to_reap(&table, &[reaped], &HashSet::new(), false, |_| None).is_empty());
    }

    /// (F06-3) Processes without a readable start time, seen in any round, and what is below them are
    /// reported and never terminated.
    #[test]
    fn processes_without_a_start_time_are_reported_in_every_round() {
        let no_start = |pid, ppid| ScanProc {
            created: None,
            ..row(pid, ppid, 0)
        };
        let sweep = run_tables(
            vec![
                vec![row(101, 100, 1001)],
                vec![
                    row(101, 100, 1001),
                    no_start(102, 101),
                    row(103, 102, 1003),
                    no_start(900, 1),
                    row(901, 900, 1004),
                ],
                vec![row(103, 102, 1003), row(104, 103, 1005)],
            ],
            false,
        );
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert_eq!(
            unchecked(&sweep),
            vec![103, 104],
            "900 is nobody of ours, 102 has ended, what it started has not"
        );
        // (F09-3) 102 has ended and its pid is another process's: what that one started is not
        // reported, nor what was there before the tree; (F11-3) what started in between is
        let next = Utc::now().timestamp() + 60;
        let sweep = run_tables(
            vec![
                vec![row(101, 100, 1001)],
                vec![row(101, 100, 1001), no_start(102, 101)],
                vec![
                    row(102, 7, next),
                    row(103, 102, next + 1),
                    row(104, 102, next - 1),
                    row(105, 104, next + 2),
                    row(106, 102, 900),
                    row(107, 102, next),
                ],
            ],
            false,
        );
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert_eq!(
            unchecked(&sweep),
            vec![104, 105, 107],
            "(F17-2) 107 started in the same clock tick as the new holder: nobody knows whose it is"
        );
        assert!(sweep.finished);
        // (F09-2) without a start time at first, with one at the next look: stopped after all
        let sweep = run_tables(
            vec![
                vec![row(101, 100, 1001)],
                vec![no_start(102, 100)],
                vec![row(102, 100, 1003)],
                vec![],
            ],
            false,
        );
        assert_eq!(pids(&sweep.terminated), vec![101, 102]);
        assert!(sweep.unknown.is_empty() && sweep.finished);
    }

    fn unchecked(s: &Sweep) -> Vec<u32> {
        s.unknown.iter().map(|u| u.0).collect()
    }

    /// (F02-1 of release-0.2.23) 101 is listed, then ends by itself before it can be held.
    /// What names it afterwards may be the child of another process that had the pid for a moment: not
    /// terminated, but reported with what is below it. A child of the pid's present holder is nobody of
    /// ours, and one of a parent that is held is ours.
    #[test]
    fn nothing_started_under_a_pid_that_was_free_is_terminated() {
        let now = Utc::now().timestamp();
        let sweep = |tables: Vec<Vec<ScanProc>>, gone: &[u32]| {
            let next = std::cell::Cell::new(0usize);
            let at = |i: usize| tables[i.min(tables.len() - 1)].clone();
            sweep_rounds(
                &fake_rules(),
                &[root(100, 1000, None)],
                &[],
                Ok(at(0)),
                || {
                    next.set(next.get() + 1);
                    Ok(at(next.get()))
                },
                |_| None,
                |p, c| {
                    let row = at(next.get()).into_iter().find(|r| r.pid == p);
                    alive_if(!gone.contains(&p) && row.is_some_and(|r| r.created == Some(c)))
                },
                |_, _| Some(()),
            )
        };
        let ours = vec![row(101, 100, 1001)];
        let below = vec![row(102, 101, now - 5), row(103, 102, now - 4)];
        let got = sweep(vec![ours.clone(), below.clone()], &[101]);
        assert!(got.terminated.is_empty(), "{:?}", got.terminated);
        assert_eq!(unchecked(&got), vec![102, 103]);
        assert!(got.finished);
        // gone at the last look: nothing to report (105 is ours and makes the sweep look again)
        let more = |v: &Vec<ScanProc>| [v.clone(), vec![row(105, 100, 1002)]].concat();
        let got = sweep(vec![more(&ours), more(&below), vec![]], &[101]);
        assert_eq!(pids(&got.terminated), vec![105]);
        assert!(got.unknown.is_empty() && got.finished);
        // the pid has a holder: its children are its own, what started before it is in doubt
        let held_by_another = vec![
            row(101, 7, now - 10),
            row(102, 101, now - 5),
            row(104, 101, now - 20),
        ];
        let got = sweep(vec![ours.clone(), held_by_another], &[101]);
        assert!(got.terminated.is_empty());
        assert_eq!(unchecked(&got), vec![104]);
        // 101 was held while it was stopped: the pid was nobody else's, so its child is ours
        let got = sweep(vec![ours.clone(), below, vec![]], &[]);
        assert_eq!(pids(&got.terminated), vec![101, 102, 103]);
        assert!(got.unknown.is_empty());
        // (F06-1) 101 is still listed in the second read; a start time older than that read proves
        // nothing, the kernel stamps it with its last clock tick
        let stamped_early = vec![row(102, 101, 1002)];
        let got = sweep(
            vec![more(&ours), more(&ours), stamped_early.clone()],
            &[101],
        );
        assert_eq!(pids(&got.terminated), vec![105]);
        assert_eq!(unchecked(&got), vec![102]);
        // (F06-2) the pid has a holder, and what names it has no start time: nobody knows whose it is
        let no_start = ScanProc {
            created: None,
            ..row(102, 101, 0)
        };
        let got = sweep(
            vec![ours.clone(), vec![row(101, 7, now - 10), no_start]],
            &[101],
        );
        assert!(got.terminated.is_empty());
        assert_eq!(unchecked(&got), vec![102]);
        // (F05-1) a child listed together with 101 is ours and is stopped, although 101 ends by itself
        let got = sweep(
            vec![
                [ours, stamped_early.clone()].concat(),
                stamped_early,
                vec![],
            ],
            &[101],
        );
        assert_eq!(pids(&got.terminated), vec![102]);
        assert!(got.unknown.is_empty() && got.finished);
    }

    /// (F11-1 of release-0.2.23) 101 was found ended before it was held; the next read lists a process
    /// with its pid and its very start time (the kernel stamps a start with its last clock tick), under
    /// another parent and with a child: neither is terminated, and the child is in doubt.
    #[test]
    fn a_process_found_ended_is_never_taken_back() {
        let tables = [
            vec![row(101, 100, 1001)],
            vec![row(101, 7, 1001), row(102, 101, 1002)],
        ];
        let next = std::cell::Cell::new(0usize);
        let sweep = sweep_rounds(
            &fake_rules(),
            &[root(100, 1000, None)],
            &[],
            Ok(tables[0].clone()),
            || {
                next.set(1);
                Ok(tables[1].clone())
            },
            |_| None,
            |p, _| alive_if(next.get() > 0 || p != 101),
            |_, _| Some(()),
        );
        assert!(sweep.terminated.is_empty(), "{:?}", sweep.terminated);
        assert_eq!(unchecked(&sweep), vec![102]);
        assert!(sweep.finished);
    }

    /// (F22-1 of release-0.2.23) Windows: what names a parent and started at its very time may be the
    /// child of the process that had the pid before - below the root, and deeper. It and what is below
    /// it are reported, not terminated. On Linux such a child is its parent's.
    #[test]
    fn a_child_as_old_as_its_parent_is_in_doubt_on_windows() {
        let table = vec![
            row(101, 100, 1000), // as old as the root
            row(104, 100, 2000),
            row(108, 104, 2000), // as old as 104
            row(112, 108, 2001),
            row(116, 104, 2001),
        ];
        let sweep = |ties_in_doubt| {
            let next = std::cell::Cell::new(0usize);
            let killed = std::cell::RefCell::new(Vec::new());
            let left = || {
                let mut t = table.clone();
                t.retain(|p| !killed.borrow().contains(&p.pid));
                t
            };
            let got = sweep_rounds(
                &SweepRules {
                    ties_in_doubt,
                    ..fake_rules()
                },
                &[root(100, 1000, None)],
                &[],
                Ok(table.clone()),
                || {
                    next.set(next.get() + 1);
                    Ok(left())
                },
                |_| None,
                |p, _| alive_if(!killed.borrow().contains(&p)),
                |p, _| {
                    killed.borrow_mut().push(p);
                    Some(())
                },
            );
            assert!(got.finished);
            let mut ended = pids(&got.terminated);
            ended.sort_unstable();
            (ended, unchecked(&got))
        };
        assert_eq!(sweep(true), (vec![104, 116], vec![101, 108, 112]));
        assert_eq!(sweep(false), (vec![101, 104, 108, 112, 116], vec![]));
    }

    /// (F27-1 of release-0.2.23) The start of a held root could not be read when it was registered, the
    /// table knows it: what is older, or as old (Windows), is not its child.
    #[test]
    fn a_root_without_a_start_time_gets_the_one_of_the_table() {
        let at = |ms: i64| DateTime::from_timestamp_millis(ms);
        let late = |pid, ppid, ms| ScanProc {
            created: at(ms),
            ..row(pid, ppid, 0)
        };
        let table = vec![
            late(100, 1, 1_000_010),
            late(104, 100, 999_950),
            late(108, 100, 1_000_010),
            late(112, 100, 1_000_500),
        ];
        let unread = StartedChild {
            start: None,
            ..root(100, 1000, None)
        };
        let sweep = run_tables_of(
            vec![table.clone(), table[1..3].to_vec()],
            true,
            &[unread],
            &[],
            &[],
        );
        assert_eq!(pids(&sweep.terminated), vec![112]);
        assert_eq!(unchecked(&sweep), vec![108]);
    }

    /// (F32-1 of release-0.2.23, its RC1) The table has no start time for the root; its handle tells one
    /// (1000.010) and would not tell it again. An older process that names the same pid (104) is neither
    /// enumerated nor stopped, the root's own child (108) is. Nothing tells the start at all: on Windows
    /// both are only reported, and a later table that knows it helps.
    #[test]
    fn the_start_of_a_held_root_is_asked_once_and_kept() {
        let at = |ms: i64| DateTime::from_timestamp_millis(ms);
        let late = |pid, ppid, ms| ScanProc {
            created: at(ms),
            ..row(pid, ppid, 0)
        };
        let blank = ScanProc {
            created: None,
            ..row(100, 1, 0)
        };
        let below = vec![late(104, 100, 999_950), late(108, 100, 1_000_500)];
        let table = [vec![blank.clone()], below.clone()].concat();
        let asked = std::cell::Cell::new(0usize);
        let find = |answer: Option<DateTime<Utc>>| {
            HeldRoot::find_with(&Ok(table.clone()), 100, at(1_000_000).unwrap(), |_| {
                asked.set(asked.get() + 1);
                answer.filter(|_| asked.get() == 1)
            })
        };
        let held = find(at(1_000_010));
        assert_eq!((held.child.start, held.foreign), (at(1_000_010), false));
        let run = |second: Vec<ScanProc>, root| {
            run_tables_of(vec![table.clone(), second], true, &[root], &[], &[])
        };
        let listed = crate::liveness::proc::descendants_since(&table, &held.child);
        assert_eq!(pids(&listed), vec![108]);
        let sweep = run(below.clone(), held.child);
        assert_eq!(pids(&sweep.terminated), vec![108]);
        assert_eq!(asked.get(), 1);
        let unknown = find(at(1_000_010));
        assert_eq!(unknown.child.start, None);
        let sweep = run(below.clone(), unknown.child);
        assert!(sweep.terminated.is_empty() && sweep.finished);
        assert_eq!(unchecked(&sweep), vec![104, 108]);
        let told = [vec![late(100, 1, 1_000_010)], below].concat();
        let sweep = run(told, unknown.child);
        assert_eq!(pids(&sweep.terminated), vec![108]);
        // a start from before the spawn is not the child's, and one that is known stays
        let mut child = unknown.child;
        child.learn(at(900_000));
        assert_eq!(child.start, None);
        child.learn(at(1_000_010));
        child.learn(at(1_000_020));
        assert_eq!(child.start, at(1_000_010));
    }

    /// (F32-4 of release-0.2.23) Every reason and every pid, whatever else there is to say.
    #[test]
    fn a_stop_names_all_it_could_not_do() {
        let mut s = Stopped {
            finished: true,
            left: Left {
                alive: vec![101],
                unread: vec![104],
                unsure: vec![108],
            },
            ..Stopped::default()
        };
        let all = "pid 101 still runs; pid 104, 108 could not be checked";
        assert_eq!(s.incomplete(100).as_deref(), Some(all));
        s.finished = false;
        let why = s.incomplete(100).unwrap();
        assert!(
            why.contains("kept turning up") && why.contains(all),
            "{why}"
        );
    }

    fn left(tree: &[InTree], unknown: &[Unchecked], now: Option<&str>) -> Left {
        look(tree, unknown, |_| now.map(str::to_string))
    }

    /// (F27-2 of release-0.2.23) A helper seen once with its start time, which nobody can read any more;
    /// its parent has ended, and its row has neither parent nor time: it stays on the list, whether it
    /// was of the tree or in doubt.
    #[test]
    fn a_process_whose_row_goes_blank_stays_on_the_list() {
        let blank = ScanProc {
            created: None,
            ..row(104, 0, 0)
        };
        let sweep = run_tables_of(
            vec![
                vec![row(101, 100, 1001)],
                vec![row(104, 101, 1004), row(101, 100, 1001)],
                vec![blank.clone()],
            ],
            true,
            &[root(100, 1000, None)],
            &[],
            &[104],
        );
        assert!(sweep.finished && pids(&sweep.terminated) == [101]);
        assert_eq!(
            left(&sweep.tree, &sweep.unknown, Some("")).unread,
            [101, 104]
        );
        assert_eq!(left(&sweep.tree, &sweep.unknown, None), Left::default());
        // 104 turned up below 101 after that one had ended: in doubt
        let sweep = run_tables(
            vec![
                vec![row(101, 100, 1001)],
                vec![row(104, 101, 1004)],
                vec![blank],
            ],
            false,
        );
        assert_eq!(unchecked(&sweep), vec![104]);
        assert!(left(&[], &sweep.unknown, Some("")).unread == [104]);
    }

    /// The other way round: a process listed without a start time below 101 has one when 101 has ended
    /// and it has another parent (Linux): it stays in doubt, with what it started.
    #[test]
    fn a_process_whose_start_time_turns_up_late_stays_in_doubt() {
        let blank = ScanProc {
            created: None,
            ..row(102, 101, 0)
        };
        let sweep = run_tables(
            vec![
                vec![row(101, 100, 1001)],
                vec![row(101, 100, 1001), blank],
                vec![row(102, 1, 1003), row(103, 102, 1004)],
            ],
            false,
        );
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert_eq!(unchecked(&sweep), vec![102, 103]);
        assert!(sweep.finished);
    }

    /// (F27-3 of release-0.2.23) The attempt to end a process failed, then it could not be asked: the
    /// stop says so; (F27-4) every look asks once for each process and loses none.
    #[test]
    fn an_attempt_to_end_a_process_is_not_its_end() {
        let next = std::cell::Cell::new(0usize);
        let table = vec![row(104, 100, 1001)];
        let sweep = sweep_rounds(
            &fake_rules(),
            &[root(100, 1000, None)],
            &[],
            Ok(table.clone()),
            || {
                next.set(next.get() + 1);
                Ok(table.clone())
            },
            |_| None,
            |_, _| match next.get() {
                0 => PidIdentity::Alive,
                _ => PidIdentity::Unknown,
            },
            |_, _| None::<()>,
        );
        assert!(sweep.finished && pids(&sweep.terminated) == [104]);
        let mut stopped = Stopped {
            terminated: sweep.terminated,
            tree: sweep.tree,
            unknown: sweep.unknown,
            finished: sweep.finished,
            ..Stopped::default()
        };
        assert_eq!(stopped.incomplete(100), None, "before the last look");
        let start = "1970-01-01T00:16:41.0000000Z";
        for (answer, says) in [("", "could not be checked"), (start, "still runs")] {
            stopped.left = left(&stopped.tree, &stopped.unknown, Some(answer));
            let why = stopped.incomplete(100).unwrap();
            assert!(why.contains("104") && why.contains(says), "{why}");
        }
        stopped.left = left(&stopped.tree, &stopped.unknown, None);
        assert_eq!(stopped.incomplete(100), None);
        // unread, then alive, then unread ...: on one list or the other, never on none
        let asked = std::cell::Cell::new(0usize);
        for n in 1..=4 {
            let l = look(&stopped.tree, &stopped.unknown, |_| {
                asked.set(asked.get() + 1);
                Some(if asked.get() % 2 == 1 { "" } else { start }.to_string())
            });
            assert_eq!(asked.get(), n);
            assert_eq!(l.alive.len() + l.unread.len(), 1);
        }
    }

    /// One that a read of the table called ended and that is there with its very start time - the table
    /// lacked its row, or another process has both by now: ours again below the held root, in doubt and
    /// reported below another parent.
    #[test]
    fn a_process_that_is_there_again_is_reported() {
        for (parent, alive, unsure) in [(100, vec![101], vec![]), (7, vec![], vec![101])] {
            let sweep = run_tables(
                vec![
                    vec![row(101, 100, 1001), row(105, 100, 1002)],
                    vec![row(105, 100, 1002)],
                    vec![row(101, parent, 1001)],
                ],
                false,
            );
            let there = look(&sweep.tree, &sweep.unknown, |p| {
                (p == 101).then(|| "1970-01-01T00:16:41.0000000Z".to_string())
            });
            assert_eq!((there.alive, there.unsure), (alive, unsure));
        }
    }

    /// (F22-2 of release-0.2.23) Only no process, or one with another start time, is "gone"; a read that
    /// names no time is not.
    #[test]
    fn an_unreadable_start_time_is_not_the_end_of_a_process() {
        let at = DateTime::from_timestamp(1000, 0).unwrap();
        let is = |now: Option<&str>| identity_at(now, at);
        assert_eq!(is(None), PidIdentity::Gone);
        assert_eq!(is(Some("")), PidIdentity::Unknown);
        assert_eq!(is(Some("?")), PidIdentity::Unknown);
        assert_eq!(is(Some("1970-01-01T00:16:40.0000000Z")), PidIdentity::Alive);
        assert_eq!(is(Some("1970-01-01T00:16:41.0000000Z")), PidIdentity::Gone);
    }

    /// (F22-2) A process that could not be asked at the first look, and has another parent (Linux) and
    /// a readable start time at the second: it is stopped then; one that never can be asked is reported.
    #[test]
    fn a_process_that_could_not_be_asked_once_is_asked_again() {
        for always in [false, true] {
            let next = std::cell::Cell::new(0usize);
            let sweep = sweep_rounds(
                &fake_rules(),
                &[root(100, 1000, None)],
                &[],
                Ok(vec![row(104, 100, 1001)]),
                || {
                    next.set(next.get() + 1);
                    let there = always || next.get() < 2;
                    Ok(if there {
                        vec![row(104, 1, 1001)]
                    } else {
                        vec![]
                    })
                },
                |_| None,
                |_, _| match next.get() {
                    0 => PidIdentity::Unknown,
                    _ if always => PidIdentity::Unknown,
                    n => alive_if(n == 1),
                },
                |_, _| Some(()),
            );
            assert_eq!(sweep.terminated.is_empty(), always);
            assert_eq!(unchecked(&sweep), if always { vec![104] } else { vec![] });
            assert!(sweep.finished);
        }
    }

    /// (F17-3 of release-0.2.23) Another process had the pid of 101 and has ended as well: what it
    /// started stays its own, also when only that is left.
    #[test]
    fn the_child_of_a_later_holder_is_not_reported_when_that_one_has_ended() {
        // it started after 101 was seen
        let next = Utc::now().timestamp() + 60;
        let no_start = |pid, ppid| ScanProc {
            created: None,
            ..row(pid, ppid, 0)
        };
        for first_look in [row(101, 100, 1001), no_start(101, 100)] {
            let sweep = run_tables(
                vec![
                    vec![first_look, row(105, 100, 1002)],
                    vec![
                        row(101, 7, next),
                        row(102, 101, next + 1),
                        row(105, 100, 1002),
                    ],
                    vec![row(102, 101, next + 1)],
                ],
                false,
            );
            assert_eq!(sweep.terminated.last().map(|t| t.0), Some(105));
            assert!(sweep.unknown.is_empty(), "{:?}", sweep.unknown);
            assert!(sweep.finished);
        }
    }

    /// (F17-1 of release-0.2.23) 101 was found ended after the first table was read and before the
    /// sweep: a process with its pid and start time is not terminated; what the first table lists
    /// below 101 is, and what names the pid later is in doubt.
    #[test]
    fn a_process_found_ended_before_the_sweep_is_never_terminated() {
        let tables = [
            vec![row(101, 100, 1001), row(102, 101, 1002)],
            vec![row(101, 7, 1001), row(103, 101, 1003)],
        ];
        let next = std::cell::Cell::new(0usize);
        let sweep = sweep_rounds(
            &SweepRules {
                gone: vec![(101, tables[0][0].created.unwrap())],
                ..fake_rules()
            },
            &[root(100, 1000, None)],
            &[],
            Ok(tables[0].clone()),
            || {
                next.set(1);
                Ok(tables[1].clone())
            },
            |_| None,
            |p, _| alive_if(p != 102 || next.get() == 0),
            |_, _| Some(()),
        );
        assert_eq!(pids(&sweep.terminated), vec![102]);
        assert_eq!(unchecked(&sweep), vec![103]);
        assert!(sweep.finished);
    }

    /// (F17-1 of release-0.2.23) The same with a process of this machine in the place of the one that
    /// got the pid: it goes on running; without the caller's word that its predecessor ended it would
    /// have been stopped.
    #[test]
    fn a_stop_leaves_alone_what_its_caller_found_ended() {
        let mut cmd = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
        cmd.args(if cfg!(windows) {
            vec!["-n", "60", "127.0.0.1"]
        } else {
            vec!["60"]
        });
        let mut other = cmd.stdout(Stdio::null()).spawn().unwrap();
        let started = process_started(other.id()).unwrap();
        // a root no system gives out, the process below it
        let root = 9_000_001;
        let pid = other.id();
        let table = || {
            let below = ScanProc {
                created: Some(started),
                ..row(pid, root, 0)
            };
            Ok(vec![row(root, 1, started.timestamp() - 5), below])
        };
        let spawned = DateTime::from_timestamp(started.timestamp() - 5, 0).unwrap();
        let gone = [(pid, started)];
        let root = HeldRoot::find(&table(), root, spawned, None);
        let got = stop_descendants(&root, table(), &gone, 3, |_| false);
        assert!(got.terminated.is_empty() && got.unknown.is_empty() && got.finished);
        assert!(other.try_wait().unwrap().is_none(), "it still runs");
        let got = stop_descendants(&root, table(), &[], 3, |_| false);
        assert_eq!(got.terminated, gone);
        assert!(crate::engines::subprocess::root_exited_within(
            &mut other, 10_000
        ));
    }

    /// Unix, a scan's deadline: 101 has ended unheld, what it left in the group it led is stopped, as
    /// long as nobody has its pid.
    #[test]
    fn the_group_of_an_ended_process_is_still_stopped() {
        let run = |second: Vec<ScanProc>| {
            let tables = [vec![row(101, 100, 1001)], second, vec![]];
            let next = std::cell::Cell::new(0usize);
            sweep_rounds(
                &fake_rules(),
                &[root(100, 1000, None)],
                &[],
                Ok(tables[0].clone()),
                || {
                    next.set(next.get() + 1);
                    Ok(tables[next.get().min(2)].clone())
                },
                |p| (p.pid == 102).then_some(101),
                |p, _| alive_if(p != 101 && next.get() < 2),
                |_, _| Some(()),
            )
        };
        assert_eq!(pids(&run(vec![row(102, 1, 1002)]).terminated), vec![102]);
        let reused = vec![row(101, 7, 1003), row(102, 1, 1002)];
        assert!(run(reused).terminated.is_empty());
    }

    /// Windows: the pid of a child that has exited is not given out again while the set lives.
    #[test]
    fn a_set_keeps_the_pids_of_its_exited_children() {
        let set = Arc::new(ScanChildren::default());
        let mut cmd = Command::new(if cfg!(windows) { "cmd" } else { "true" });
        if cfg!(windows) {
            cmd.args(["/c", "exit 0"]);
        }
        with_scan_children(Arc::clone(&set), || run_registered(cmd)).unwrap();
        let g = set.lock();
        assert!(g.running.is_empty());
        assert_eq!(g.started[0].reaped_at.is_none(), cfg!(windows));
        #[cfg(windows)]
        assert_eq!(g.exited[0].id(), g.started[0].pid);
    }

    /// (F02-9 of release-0.2.23) A deadline stop says when it could not look.
    #[test]
    fn a_deadline_stop_says_what_it_could_not_do() {
        let done = StopReport {
            table_read: true,
            finished: true,
            ..StopReport::default()
        };
        assert!(done.lines().is_empty());
        let blind = StopReport::default().lines();
        assert_eq!(blind.len(), 1);
        assert!(blind[0].contains("could not read the process table"));
        let more = StopReport {
            survivors: vec![5],
            unknown: vec![6, 7],
            table_read: true,
            finished: false,
        }
        .lines();
        assert_eq!(more.len(), 3);
        assert!(more[0].ends_with("pid 6, 7") && more[1].ends_with("pid 5"));
        assert!(more[2].contains("gave up"));
    }

    /// (F03-4 of release-0.2.23) A child the caller holds, whose start time lies before its spawn (the
    /// clock was set back in between): it is stopped all the same, what is below it is not looked for.
    #[test]
    fn a_held_child_is_stopped_whatever_its_start_time_says() {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("ping");
            c.args(["-n", "60", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("60");
            c
        };
        let mut child = cmd.stdout(Stdio::null()).spawn().unwrap();
        // (F02-4) the wait for it ends although it runs
        assert!(!crate::engines::subprocess::root_exited_within(
            &mut child, 100
        ));
        let left = stop_held_tree(child.id(), Utc::now() + chrono::Duration::hours(1));
        assert!(left.foreign_root && left.incomplete(child.id()).is_some());
        assert!(crate::engines::subprocess::root_exited_within(
            &mut child, 10_000
        ));
    }

    /// The child a held stop was told to end is on the list like everything below it.
    #[test]
    fn a_held_stop_looks_at_the_child_itself() {
        let start = "1970-01-01T00:16:40.0000000Z";
        for (given, says) in [
            (DateTime::from_timestamp(1000, 0), "pid 100 still runs"),
            (None, "pid 100 could not be checked"),
        ] {
            let mut s = Stopped {
                finished: true,
                ..Stopped::default()
            };
            s.met_root(&HeldRoot {
                child: StartedChild {
                    start: given,
                    ..root(100, 1000, None)
                },
                foreign: false,
            });
            s.left = left(&s.tree, &s.unknown, Some(start));
            assert_eq!(s.incomplete(100).as_deref(), Some(says));
            s.left = left(&s.tree, &s.unknown, None);
            assert_eq!(s.incomplete(100), None);
        }
    }

    /// (F09-1) A process that turned up after the first look and cannot be asked for its start time
    /// when it is to be terminated: not terminated, and reported; what it started is stopped.
    #[test]
    fn a_process_that_cannot_be_asked_again_is_reported() {
        let sweep = run_tables_of(
            vec![
                vec![],
                vec![row(101, 100, 1001), row(102, 101, 1002)],
                vec![row(101, 100, 1001)],
            ],
            false,
            &[root(100, 1000, None)],
            &[],
            &[101],
        );
        assert_eq!(unchecked(&sweep), vec![101]);
        assert_eq!(pids(&sweep.terminated), vec![102]);
    }

    /// (F08-1, F09-3) A process nobody holds is stopped with its tree; once its pid is another's, that
    /// one and its children are left alone.
    #[test]
    fn the_next_owner_of_a_seen_pid_is_left_alone() {
        let at = |s: i64| DateTime::from_timestamp(s, 0).unwrap();
        let now = Utc::now().timestamp();
        let sweep = run_tables_of(
            vec![
                vec![row(100, 1, 1000), row(101, 100, 1001)],
                vec![
                    row(100, 7, now - 5),
                    row(102, 100, now - 4),
                    row(103, 100, now - 9),
                ],
            ],
            false,
            &[],
            &[(100, at(1000))],
            &[],
        );
        assert_eq!(pids(&sweep.terminated), vec![100, 101]);
        assert_eq!(
            unchecked(&sweep),
            vec![103],
            "102 is the new owner's, 103 was started before it"
        );
        assert!(sweep.finished);
    }

    /// (F05-4, F06-4) Without holding the pid, a tree is stopped only when the process still has the
    /// start time that was seen.
    #[test]
    fn a_tree_that_is_not_held_is_stopped_only_by_its_exact_start() {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("ping");
            c.args(["-n", "60", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("60");
            c
        };
        let mut child = cmd.stdout(Stdio::null()).spawn().expect("a sleeper");
        let started = process_started(child.id()).expect("its start time");
        // the pid was another, earlier process's when it was seen
        stop_seen_tree(child.id(), started - chrono::Duration::milliseconds(10));
        std::thread::sleep(Duration::from_millis(300));
        let spared = child.try_wait().unwrap().is_none();
        stop_seen_tree(child.id(), started);
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while child.try_wait().unwrap().is_none() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let gone = child.try_wait().unwrap().is_some();
        let _ = child.kill();
        let _ = child.wait();
        assert!(spared && gone, "spared {spared}, gone {gone}");
    }

    // (F46-1) When a descendant still turns up in the last round, the sweep says it did not finish
    // (the stop reports what is still alive); a round whose table cannot be read finds nothing and
    // does not end the sweep.
    #[test]
    fn the_sweep_says_when_its_rounds_ran_out() {
        let roots = [root(100, 1000, None)];
        // every read shows a new descendant
        let reads = (0..SWEEP_ROUNDS as u32 + 2)
            .map(|i| Ok(vec![row(101 + i, 100, 1001 + i as i64)]))
            .collect();
        let mut fake = FakeTables::new(reads);
        let sweep = run_sweep(&mut fake, &roots);
        assert!(!sweep.finished);
        assert_eq!(sweep.terminated.len(), SWEEP_ROUNDS);
        // unreadable, then readable
        let mut fake = FakeTables::new(vec![
            Err("denied".into()),
            Err("denied".into()),
            Ok(vec![row(101, 100, 1001)]),
            Ok(vec![]),
        ]);
        let sweep = run_sweep(&mut fake, &roots);
        assert_eq!(pids(&sweep.terminated), vec![101]);
        assert!(sweep.finished);
        // never readable: not finished, nothing read
        let mut fake = FakeTables::new(vec![Err("denied".into())]);
        let sweep = run_sweep(&mut fake, &roots);
        assert!(!sweep.finished && !sweep.read_any);
    }

    // (F46-1, Grok's RC2) A running child with a background grandchild: when `within`'s deadline
    // fires, the grandchild does not outlive it.
    #[cfg(unix)]
    #[test]
    fn a_background_grandchild_of_a_running_child_is_reaped() {
        let dir = std::env::temp_dir().join(format!(
            "c3-bounded-rc2-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pid_file = dir.join("bg.pid");
        let script = format!(
            "sleep 30 >/dev/null 2>&1 </dev/null & echo $! > '{}'; exec sleep 5",
            pid_file.display()
        );
        let children = Arc::new(ScanChildren::default());
        let out = within_stopping(
            Duration::from_secs(1),
            move || {
                let mut c = Command::new("sh");
                c.args(["-c", &script]);
                run_registered(c).ok().map(|_| ())
            },
            Arc::clone(&children),
        );
        assert_eq!(out, None);
        let bg: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let alive = still_alive_after_wait(&[bg]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            alive.is_empty(),
            "the background sleep {bg} outlived the deadline"
        );
    }

    // (F31-1, Unix) An orphan - re-parented after its parent exited - is found by the child's
    // process group; not when the child's pid is held by another process now.
    #[test]
    fn an_orphan_is_found_by_its_process_group() {
        let table = vec![
            row(301, 1, 1001),   // orphaned grandchild of the reaped child 300 (group 300)
            row(302, 301, 1700), // its child, started after 300 was reaped
            row(310, 1, 1002),   // an unrelated orphan of another group
        ];
        let group = |p: &ScanProc| match p.pid {
            301 | 302 => Some(300),
            _ => Some(p.pid),
        };
        let got = tree_to_reap(
            &table,
            &[root(300, 1000, Some(1500))],
            &HashSet::new(),
            false,
            group,
        );
        assert_eq!(pids(&got), vec![301, 302]);
        // pid 300 held by another process now: its group is not the child's
        let mut reused = table.clone();
        reused.push(row(300, 1, 1600));
        let got = tree_to_reap(
            &reused,
            &[root(300, 1000, Some(1500))],
            &HashSet::new(),
            false,
            group,
        );
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn nothing_is_kept_of_a_pipe_after_the_answer() {
        struct Endless(std::sync::Arc<std::sync::atomic::AtomicUsize>);
        impl std::io::Read for Endless {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                std::thread::sleep(Duration::from_millis(5));
                let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(if n < 400 { buf.len() } else { 0 })
            }
        }
        let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = || reads.load(std::sync::atomic::Ordering::SeqCst);
        let pipe = Drain::of(Endless(reads.clone()));
        let kept = pipe.read.clone();
        let (text, open) = pipe.take(Instant::now() + Duration::from_millis(100));
        assert!(open && !text.is_empty());
        let then = count();
        while count() < then + 3 {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(kept.lock().unwrap().is_none(), "still read, not kept");
    }
}
