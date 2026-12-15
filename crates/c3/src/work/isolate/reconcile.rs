//! Launches whose outcome nobody recorded (`F25-6`, `F25-9`, `F25-10`).
//!
//! A worker is started between two durable ledger writes: `launching` before the spawn, `running`
//! with the child's pid and start time right after it. A coordinator that dies in between leaves a
//! run of which nobody knows whether a worker was started. Such a run is never resumed or discarded
//! on a guess - a worker may still be writing into its worktree. `c3 work --reconcile` is the way
//! out: it looks for the worker, and only when there is none it records the run as `died`, after
//! which `--discard` works.

use super::*;
use crate::liveness::proc;

/// Whether the run may have a worker the ledger does not name: it stopped in `launching`, or it is
/// `running` without a child and was registered by a version that did not record its first child
/// (`F25-6`: such a version also wrote `running` before the spawn and nothing after it), or it is
/// `claiming` by a claim that does not say on which side of the spawn it stands.
pub(crate) fn launch_is_uncertain(row: &TrustedRunRecord) -> bool {
    !runtime::runtime_no_longer_needed(row)
        && (row.outcome == "launching"
            || (row.outcome == "running"
                && row.active_child_pid.is_none()
                && !row.initial_launch_v2)
            || (row.outcome == "claiming"
                && row
                    .pending_claim
                    .as_ref()
                    .is_none_or(|pc| !pc.claim_protocol_v2)))
}

/// The coordinator of an unfinished turn of the run, when it is still alive.
pub(crate) fn live_owner(row: &TrustedRunRecord) -> Option<i64> {
    if !matches!(row.outcome.as_str(), "running" | "claiming" | "launching") {
        return None;
    }
    row.pending_claim
        .as_ref()
        .filter(|pc| is_owner_alive(pc.owner_pid, &pc.owner_start))
        .map(|pc| pc.owner_pid)
        .or_else(|| {
            row.owner_pid
                .filter(|pid| is_owner_alive(*pid, &row.owner_start))
        })
}

/// The recorded worker of the run, when it is still alive.
pub(crate) fn live_child(row: &TrustedRunRecord) -> Option<i64> {
    row.active_child_pid
        .filter(|pid| is_owner_alive(*pid, &row.active_child_start))
}

/// What an operator does about an uncertain launch, in the words of every refusal about one.
pub(crate) fn uncertain_launch_advice(task: &str, run_id: &str) -> String {
    format!(
        "`c3 work --task {task} --id {run_id} --reconcile` looks for that worker and, when there is none, closes the run; after that --discard removes it"
    )
}

/// A run the ledger knows to be - or cannot exclude to be - at work.
#[derive(Debug, Clone)]
pub(crate) struct TrustedBusyRun {
    pub(crate) run_id: String,
    pub(crate) isolated: bool,
    pub(crate) scope: Vec<String>,
    /// Why it counts, ready to be printed after the id.
    pub(crate) why: String,
}

fn busy_reason(row: &TrustedRunRecord) -> Option<String> {
    if let Some(pid) = live_child(row) {
        return Some(format!("its worker, pid {pid}, is still running"));
    }
    if row.lifecycle != "active" {
        return None;
    }
    if let Some(pid) = live_owner(row) {
        return Some(format!("its coordinator, pid {pid}, is at work"));
    }
    launch_is_uncertain(row).then(|| {
        format!(
            "its launch was interrupted and a worker may be running; {}",
            uncertain_launch_advice(&row.task, &row.run_id)
        )
    })
}

/// Every run of the task the trusted ledger counts as busy, whatever its public `run.json` says: the
/// public record names the coordinator, and a worker can outlive it (`F25-10`). `exclude` is the run
/// that asks.
pub(crate) fn trusted_busy_runs(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    exclude: Option<&str>,
) -> Result<Vec<TrustedBusyRun>, String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    Ok(ledger
        .runs
        .iter()
        .filter(|r| !r.collab_id.is_empty() && r.collab_id == cid && r.task == task)
        .filter(|r| exclude != Some(r.run_id.as_str()))
        .filter_map(|r| {
            busy_reason(r).map(|why| TrustedBusyRun {
                run_id: r.run_id.clone(),
                isolated: r.isolated,
                scope: r.scope.clone(),
                why,
            })
        })
        .collect())
}

/// The ids of the runs of a task the trusted ledger knows, whose id starts with `prefix` and which
/// `want` accepts. A run that has no readable public `run.json` is found this way only (`F25-12`).
pub(crate) fn trusted_run_ids(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    prefix: &str,
    want: impl Fn(&TrustedRunRecord) -> bool,
) -> Result<BTreeSet<String>, String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let prefix = prefix.trim().to_lowercase();
    Ok(ledger
        .runs
        .iter()
        .filter(|r| !r.collab_id.is_empty() && r.collab_id == cid && r.task == task)
        .filter(|r| r.run_id.to_lowercase().starts_with(&prefix) && want(r))
        .map(|r| r.run_id.clone())
        .collect())
}

/// Whether `--discard` still has something to do for the run, going by the ledger alone.
pub(crate) fn is_discardable(row: &TrustedRunRecord) -> bool {
    row.isolated
        && (row.lifecycle == "active" || (row.lifecycle == "discarded" && !row.cleanup_complete))
}

/// What the search for a worker of the run goes by.
struct WorkerTraces {
    /// Names only this run's worker has in its command line or working directory.
    markers: Vec<String>,
    /// Dead processes whose children can only be of this run: pid and start time.
    parents: Vec<(u32, String)>,
    /// (a run in the live checkout) a worker's working directory lies in here.
    live_root: Option<PathBuf>,
}

impl WorkerTraces {
    fn of(
        ledger_path: &Path,
        repo_root: &Path,
        row: &TrustedRunRecord,
        owners: &[(i64, String)],
    ) -> WorkerTraces {
        let mut markers = Vec::new();
        if let Some(name) = Path::new(&row.worktree_path)
            .file_name()
            .filter(|_| !row.worktree_path.is_empty())
        {
            markers.push(name.to_string_lossy().to_lowercase());
        }
        if let Ok((_, gen_name)) = runtime::runtime_location(ledger_path, &row.generation) {
            markers.push(gen_name.to_lowercase());
        }
        if row.session_id.trim().len() >= 16 {
            markers.push(row.session_id.trim().to_lowercase());
        }
        let mut parents: Vec<(u32, String)> = owners
            .iter()
            .filter_map(|(pid, start)| u32::try_from(*pid).ok().map(|p| (p, start.clone())))
            .collect();
        if let Some(pid) = row.active_child_pid.and_then(|p| u32::try_from(p).ok()) {
            parents.push((pid, row.active_child_start.clone()));
        }
        WorkerTraces {
            markers,
            parents,
            live_root: (!row.isolated)
                .then(|| std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.into())),
        }
    }

    /// Why process `p` may be a worker of the run, or a process it left behind.
    fn matches(&self, table: &[proc::ScanProc], p: &proc::ScanProc) -> Option<String> {
        for (parent, start) in &self.parents {
            if p.ppid != *parent {
                continue;
            }
            // The parent is dead. Windows keeps its pid as the child's parent, and may give that pid
            // to another process: a child made after THAT one started is not ours, and neither is
            // one older than the dead parent itself.
            let reused = table.iter().find(|q| q.pid == *parent);
            let of_the_new_one = reused
                .is_some_and(|q| matches!((q.created, p.created), (Some(q), Some(p)) if p >= q));
            let older = chrono::DateTime::parse_from_rfc3339(start)
                .ok()
                .zip(p.created)
                .is_some_and(|(s, c)| c < s.with_timezone(&chrono::Utc));
            if !of_the_new_one && !older {
                return Some(format!("it was started by pid {parent} of this run"));
            }
        }
        let cmd = proc::process_command_line(p.pid).to_lowercase();
        if let Some(m) = self.markers.iter().find(|m| cmd.contains(m.as_str())) {
            return Some(format!("its command line names `{m}`"));
        }
        self.matches_proc_fs(p.pid)
    }

    /// (Linux) The working directory and the worker mark in the environment, both readable for this
    /// user's processes.
    #[cfg(target_os = "linux")]
    fn matches_proc_fs(&self, pid: u32) -> Option<String> {
        let cwd = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
        let cwd_s = cwd.to_string_lossy().to_lowercase();
        if let Some(m) = self.markers.iter().find(|m| cwd_s.contains(m.as_str())) {
            return Some(format!("it works in `{m}`"));
        }
        let live = self.live_root.as_ref()?;
        if !cwd.starts_with(live) {
            return None;
        }
        let mark = format!("{}=worker", crate::engines::C3_CHILD_ROLE_ENV);
        std::fs::read(format!("/proc/{pid}/environ"))
            .ok()?
            .split(|b| *b == 0)
            .any(|v| v == mark.as_bytes())
            .then(|| format!("it is a C3 worker in {}", live.display()))
    }

    #[cfg(not(target_os = "linux"))]
    fn matches_proc_fs(&self, _pid: u32) -> Option<String> {
        let _ = &self.live_root;
        None
    }
}

/// The processes that may be a worker of the run. `Err`: the process table cannot be read, so no
/// absence can be claimed.
fn possible_workers(traces: &WorkerTraces) -> Result<Vec<String>, String> {
    let table = proc::enumerate_processes_checked()
        .map_err(|e| format!("cannot look for a worker of the run: {e}"))?;
    let me = std::process::id();
    Ok(table
        .iter()
        .filter(|p| p.pid != me)
        .filter_map(|p| {
            traces
                .matches(&table, p)
                .map(|why| format!("pid {} {} ({why})", p.pid, p.name))
        })
        .collect())
}

/// What [`reconcile_run`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reconciled {
    /// No worker of the interrupted run exists: it is recorded as `died`.
    Closed,
    /// The run was finished; the removal of its private runtime storage that was still owed is done.
    RuntimeRetired,
}

/// `c3 work --reconcile --id <run>` (`F25-9`): close a run whose launch was interrupted, AFTER
/// verifying that nothing of it runs - its coordinator is gone, its recorded worker (if one was
/// recorded) is gone, and no process of this machine carries a trace of it. Everything is decided
/// from the trusted ledger under the repository and the task's admission lock; the public `run.json`
/// is brought in line afterwards. The attempt stays charged, the worktree stays for a look or
/// `--discard`.
pub(crate) fn reconcile_run(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
) -> Result<Reconciled, String> {
    let work_root = open_contained_work_root(repo_root, collab_root, task)?;
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let _adm_lock = admission_lock_in(&work_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .rfind(|r| {
            !r.collab_id.is_empty() && r.collab_id == cid && r.task == task && r.run_id == run_id
        })
        .ok_or_else(|| {
            format!("no trusted run record for {task}/{run_id}; there is nothing to reconcile")
        })?;

    if runtime::runtime_no_longer_needed(row) {
        if !row.runtime_cleanup_pending {
            return Err(format!(
                "work run {run_id} is finished (lifecycle '{}'); there is nothing to reconcile",
                row.lifecycle
            ));
        }
        let retired = runtime::retire_row_runtime(&ledger_path, row);
        if retired.is_ok() && row.lifecycle == "live_terminal" {
            row.cleanup_complete = true;
        }
        write_trusted_ledger(&ledger_path, &ledger)?;
        return retired.map(|()| Reconciled::RuntimeRetired);
    }
    if row.outcome == "claiming" && !launch_is_uncertain(row) {
        return Err(format!(
            "work run {run_id} stopped before its worker was started; `c3 work --task {task} --id {run_id} --resume` continues it"
        ));
    }
    if !matches!(row.outcome.as_str(), "launching" | "running" | "claiming") {
        return Err(format!(
            "work run {run_id} is not interrupted (outcome '{}'); there is nothing to reconcile",
            row.outcome
        ));
    }

    let rec_root = match contain::entry(work_root.dir(), OsStr::new(run_id)) {
        Ok(None) => None,
        Ok(Some(_)) => Some(
            work_root
                .open_child_root(Path::new(run_id), false)
                .map_err(|e| format!("refusing unsafe work run `{run_id}`: {}", e.why))?,
        ),
        Err(e) => return Err(format!("cannot inspect work run `{run_id}` ({e})")),
    };
    let public = match rec_root.as_ref() {
        Some(r) => read_record_for_root(r, task, run_id)?,
        None => None,
    };
    let mut owners: Vec<(i64, String)> = Vec::new();
    if let Some(pc) = row.pending_claim.as_ref() {
        owners.push((pc.owner_pid, pc.owner_start.clone()));
    }
    if let Some(pid) = row.owner_pid {
        let owner = (pid, row.owner_start.clone());
        if !owners.contains(&owner) {
            owners.push(owner);
        }
    }
    if let Some(pid) = public.as_ref().and_then(|r| r.pid) {
        let start = public
            .as_ref()
            .map(|r| r.pid_start.clone())
            .unwrap_or_default();
        if !owners.contains(&(pid, start.clone())) {
            owners.push((pid, start));
        }
    }
    if let Some((pid, _)) = owners.iter().find(|(p, s)| is_owner_alive(*p, s)) {
        return Err(format!(
            "work run {run_id} is not interrupted: its coordinator, pid {pid}, is still running"
        ));
    }
    if let Some(pid) = live_child(row) {
        return Err(format!(
            "the worker of run {run_id}, pid {pid}, is still running; wait for it or stop it, then reconcile again"
        ));
    }
    let found = possible_workers(&WorkerTraces::of(&ledger_path, repo_root, row, &owners))?;
    if !found.is_empty() {
        return Err(format!(
            "work run {run_id} may still have a worker: {}; wait for it or stop it, then reconcile again",
            found.join(", ")
        ));
    }

    row.outcome = "died".to_string();
    row.apply_eligible = false;
    row.pending_claim = None;
    row.active_child_pid = None;
    row.active_child_start.clear();
    row.initial_launch_v2 = true;
    let mut owed = None;
    if !row.isolated {
        row.lifecycle = "live_terminal".to_string();
        owed = runtime::retire_row_runtime(&ledger_path, row).err();
        row.cleanup_complete = owed.is_none();
    }
    write_trusted_ledger(&ledger_path, &ledger)?;
    if let (Some(root), Some(mut rec)) = (rec_root.as_ref(), public) {
        rec.status = "died".to_string();
        rec.ended.get_or_insert_with(super::super::iso_now);
        rec.args = None;
        rec.error =
            "the launch was interrupted; `c3 work --reconcile` found no worker of it".to_string();
        write_record_in(root.dir(), root.path(), &rec)?;
    }
    match owed {
        Some(why) => Err(format!("work run {run_id} is closed, but {why}")),
        None => Ok(Reconciled::Closed),
    }
}
