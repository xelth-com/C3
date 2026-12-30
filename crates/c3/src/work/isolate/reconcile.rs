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

/// The coordinator that still answers for the run, when it is alive, and what it does: it is in a
/// turn ([`live_owner`]), it runs the check of a confirmation in the run's worktree (own-changes), or
/// it sleeps until the usage limit of a parked run resets. Read from the
/// ledger alone (`F27-3`): what the public `run.json` says about a pid, anybody may have written.
pub(crate) fn live_coordinator(ledger_path: &Path, row: &TrustedRunRecord) -> Option<String> {
    let says = |pid: i64, does: &str| format!("its coordinator, pid {pid}, {does}");
    if let Some(pid) = live_owner(row) {
        return Some(says(pid, "is at work on it"));
    }
    if let Some(why) = own_changes::check_runs(ledger_path, row) {
        return Some(why);
    }
    row.owner_pid
        .filter(|_| matches!(row.outcome.as_str(), "quota" | "waiting_quota"))
        .filter(|pid| *pid != i64::from(std::process::id()))
        .filter(|pid| is_owner_alive(*pid, &row.owner_start))
        .map(|pid| says(pid, "waits for its usage limit to reset"))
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

fn busy_reason(ledger_path: &Path, row: &TrustedRunRecord) -> Option<String> {
    if let Some(pid) = live_child(row) {
        return Some(format!("its worker, pid {pid}, is still running"));
    }
    // (`F08-1`, `F09-1` of release-0.2.22) a worker started now would be in the way of its result
    if let Some(why) = own_changes::check_runs(ledger_path, row) {
        return Some(why);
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
            busy_reason(&ledger_path, r).map(|why| TrustedBusyRun {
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

/// Why a search that finds no worker does NOT show that there is none (`F27-2`, `F30-2`); `None`: it
/// does.
///
/// When the ledger names the worker itself, that one is looked at, on every system. It does so only
/// for a run that is `running` without a pending claim: from the claim of a further turn until that
/// turn's worker is recorded, the pid in the row is the one of the turn BEFORE, which is dead and
/// says nothing about the new one (`F33-1`; it stays in the row because a claim that is taken back
/// restores that turn). Otherwise the
/// worker has to be found by what connects it to the run, and only a connection it cannot lose makes
/// its absence certain. On Windows two are of that kind:
///
/// - a command line that names the run's worktree, its private storage or its session;
/// - the parent pid, which a process keeps when its parent is gone - if the ledger knows the
///   coordinator that started it.
///
/// An engine that takes its prompt on stdin and its directory from the working directory (`agy`,
/// `mimo`) has nothing of the run in its command line; if the ledger also names no coordinator - a
/// row an earlier version wrote - finding nothing says nothing.
///
/// On Unix there is none. A process may change its working directory and overwrite its own command
/// line (programs that set a process title do), `/proc/<pid>/cwd` is not always readable, and a
/// process whose parent died gets another one. All of these FIND a worker; a search by them that
/// finds none is no proof.
fn why_absence_is_unproven(
    row: &TrustedRunRecord,
    owners: &[(i64, String)],
    traces: &WorkerTraces,
) -> Option<String> {
    let names_this_worker =
        row.active_child_pid.is_some() && row.outcome == "running" && row.pending_claim.is_none();
    if names_this_worker {
        return None;
    }
    if !cfg!(windows) {
        return Some("the ledger does not name the worker of its last launch, and on this system a worker that left its directory or changed its command line is not recognized".to_string());
    }
    let names_the_run = |arg: &String| {
        let arg = arg.to_lowercase();
        traces.markers.iter().any(|m| arg.contains(m.as_str()))
    };
    // a resumed turn is started with the session's id, whatever the first launch was given
    let resumed_by_session = row.pending_claim.is_some() && row.session_id.trim().len() >= 16;
    if row.launch_argv.iter().any(names_the_run) || resumed_by_session {
        return None;
    }
    if !owners.is_empty() {
        return None;
    }
    let engine = if row.engine.is_empty() {
        "(unknown)"
    } else {
        row.engine.as_str()
    };
    Some(format!(
        "the ledger names neither its worker nor the coordinator that started it, and the command line of the {engine} engine does not name the run"
    ))
}

/// Bring the public `run.json` of a run that was closed as `died` in line with the ledger. No
/// readable record of it: there is nothing to bring in line. `false`: the one there belongs to another
/// run; it is left as it is, and that is said.
fn sync_public_died(rec_root: Option<&Root>, row: &TrustedRunRecord) -> Result<bool, String> {
    let Some(root) = rec_root else {
        return Ok(true);
    };
    if let Some(foreign) = foreign_record_in(root, &row.task, &row.run_id, &row.generation)? {
        say_foreign_left(&row.run_id, &foreign);
        return Ok(false);
    }
    let Some(mut rec) = read_record_for_root(root, &row.task, &row.run_id)? else {
        return Ok(true);
    };
    rec.status = "died".to_string();
    rec.ended.get_or_insert_with(super::super::iso_now);
    rec.args = None;
    rec.error = "the launch was interrupted; `c3 work --reconcile` closed the run".to_string();
    write_own_record_in(root.dir(), root.path(), &rec, &row.generation).map(|()| true)
}

/// Copy what the worker of a run in the live checkout had written into the run's record, before its
/// private storage goes (`F30-8`). A record directory that is gone is made again for it.
fn keep_output_of_live_run(
    ledger_path: &Path,
    row: &TrustedRunRecord,
    work_root: &Root,
    rec_root: Option<&Root>,
) -> Result<(), String> {
    let left = runtime::leftover_captures(ledger_path, row)?;
    if left.is_empty() {
        return Ok(());
    }
    if let Some(root) = rec_root {
        return runtime::keep_leftover_captures(ledger_path, row, root);
    }
    let made = work_root
        .open_child_root(Path::new(&row.run_id), true)
        .map_err(|e| {
            format!(
                "cannot make the record directory `{}`: {}",
                row.run_id, e.why
            )
        })?;
    runtime::copy_captures(&left, &made)
}

/// What [`reconcile_run`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reconciled {
    /// No worker of the interrupted run exists: it is recorded as `died`.
    Closed,
    /// None was found, none could be excluded, and the operator vouched for it: `died` as well.
    ClosedOnConfirmation,
    /// The run had been closed, but its public `run.json` could not be written then: it is now
    /// (`F27-13`).
    PublicRecordSynced,
    /// The same, but the `run.json` there belongs to another run and was left as it is.
    ForeignRecordLeft,
    /// The run had finished its work, but C3 ended before `run.json` and the eligibility for `--apply`
    /// were written: both are now.
    Completed,
    /// The run was finished; the removal of its private runtime storage that was still owed is done.
    RuntimeRetired,
}

/// `c3 work --reconcile --id <run>` (`F25-9`): close a run whose launch was interrupted, AFTER
/// verifying that nothing of it runs - its coordinator is gone, its recorded worker (if one was
/// recorded) is gone, and no process of this machine carries a trace of it. Everything is decided
/// from the trusted ledger under the repository and the task's admission lock; the public `run.json`
/// is brought in line afterwards. The attempt stays charged, the worktree stays for a look or
/// `--discard`.
///
/// Where finding no worker proves nothing ([`why_absence_is_unproven`], `F27-2`) the run is NOT
/// closed, unless `vouched` (`--confirm-no-worker`): the operator has looked. That replaces this one
/// proof only: a live coordinator, a live recorded worker and every process that is found refuse the
/// same as before.
///
/// The ledger keeps `public_sync_pending` from the moment the run is closed until `run.json` was
/// written too, so an interruption or a failure in between is finished by the same command
/// (`F27-13`).
pub(crate) fn reconcile_run(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    vouched: bool,
) -> Result<Reconciled, String> {
    let work_root = open_contained_work_root(repo_root, collab_root, task)?;
    let repo_lock = repo_mutation_lock(repo_root)?;
    if own_changes::complete_finished_run(&repo_lock, repo_root, collab_root, task, run_id)? {
        return Ok(Reconciled::Completed);
    }
    let _adm_lock = admission_lock_in(&work_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let idx = ledger
        .runs
        .iter()
        .rposition(|r| {
            !r.collab_id.is_empty() && r.collab_id == cid && r.task == task && r.run_id == run_id
        })
        .ok_or_else(|| {
            format!("no trusted run record for {task}/{run_id}; there is nothing to reconcile")
        })?;
    let open_rec_root = || match contain::entry(work_root.dir(), OsStr::new(run_id)) {
        Ok(None) => Ok(None),
        Ok(Some(_)) => work_root
            .open_child_root(Path::new(run_id), false)
            .map(Some)
            .map_err(|e| format!("refusing unsafe work run `{run_id}`: {}", e.why)),
        Err(e) => Err(format!("cannot inspect work run `{run_id}` ({e})")),
    };

    let mut synced = None;
    if ledger.runs[idx].public_sync_pending {
        // (a run discarded since then has its closing record already)
        if ledger.runs[idx].lifecycle != "discarded" {
            let own =
                sync_public_died(open_rec_root()?.as_ref(), &ledger.runs[idx]).map_err(|why| {
                    format!("work run {run_id} is closed, but its run.json still is not: {why}")
                })?;
            synced = Some(if own {
                Reconciled::PublicRecordSynced
            } else {
                Reconciled::ForeignRecordLeft
            });
        }
        synced.get_or_insert(Reconciled::PublicRecordSynced);
        ledger.runs[idx].public_sync_pending = false;
        write_trusted_ledger(&ledger_path, &ledger)?;
    }

    let row = &mut ledger.runs[idx];
    if runtime::runtime_no_longer_needed(row) {
        if !row.runtime_cleanup_pending {
            if let Some(synced) = synced {
                return Ok(synced);
            }
            return Err(format!(
                "work run {run_id} is finished (lifecycle '{}'); there is nothing to reconcile",
                row.lifecycle
            ));
        }
        if row.captures_owed {
            keep_output_of_live_run(&ledger_path, row, &work_root, open_rec_root()?.as_ref())
                .map_err(|why| {
                    format!("the private runtime storage of work run {run_id} is kept: {why}")
                })?;
            row.captures_owed = false;
        }
        let retired = runtime::retire_row_runtime(&ledger_path, row);
        if retired.is_ok() && row.lifecycle == "live_terminal" {
            row.cleanup_complete = true;
        }
        write_trusted_ledger(&ledger_path, &ledger)?;
        return retired.map(|()| Reconciled::RuntimeRetired);
    }
    if let Some(synced) = synced {
        return Ok(synced);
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

    let rec_root = open_rec_root()?;
    let foreign = rec_root
        .as_ref()
        .map(|r| foreign_record_in(r, task, run_id, &row.generation))
        .transpose()?
        .flatten();
    // (another run's record says nothing about this one)
    let public = match rec_root.as_ref().filter(|_| foreign.is_none()) {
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
    // What the ledger itself says about the coordinator. The public record may add one to ask
    // about; it cannot turn an unprovable absence into a proven one (`F27-2`): anybody may have
    // written its pid.
    let known_owners = owners.clone();
    if let Some(r) = public.as_ref() {
        if let Some(pid) = r.pid {
            let owner = (pid, r.pid_start.clone());
            if !owners.contains(&owner) {
                owners.push(owner);
            }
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
    let traces = WorkerTraces::of(&ledger_path, repo_root, row, &owners);
    let found = possible_workers(&traces)?;
    if !found.is_empty() {
        return Err(format!(
            "work run {run_id} may still have a worker: {}; wait for it or stop it, then reconcile again",
            found.join(", ")
        ));
    }
    let unproven = why_absence_is_unproven(row, &known_owners, &traces);
    if let Some(why) = unproven.as_ref().filter(|_| !vouched) {
        return Err(format!(
            "work run {run_id} is left as it is: no worker of it was found, but that does not show that there is none - {why}. Look for it yourself{}; when none is left, `c3 work --task {task} --id {run_id} --reconcile --confirm-no-worker` closes the run",
            if row.worktree_path.is_empty() {
                String::new()
            } else {
                format!(" (it would work in {})", row.worktree_path)
            }
        ));
    }

    // (`F27-10`, `F30-8`) What the worker had written is copied before anything changes. The storage
    // of a run in the live checkout is removed below, so there a copy that fails closes nothing; the
    // storage of an isolated run stays until `--discard`, which copies it or refuses. Beside another
    // run's record nothing is put: the copy stays owed, and with it the storage.
    if !row.isolated && foreign.is_some() {
        row.captures_owed = !runtime::leftover_captures(&ledger_path, row)
            .map_err(|why| format!("work run {run_id} is left as it is: {why}"))?
            .is_empty();
    } else if !row.isolated {
        keep_output_of_live_run(&ledger_path, row, &work_root, rec_root.as_ref())
            .map_err(|why| format!("work run {run_id} is left as it is: {why}"))?;
        // copied: the storage may go with the write that closes the run
        row.captures_owed = false;
    } else if let Some(root) = rec_root.as_ref() {
        if let Err(why) = runtime::keep_leftover_captures(&ledger_path, row, root) {
            eprintln!(
                "{}: the output of the worker of {run_id} was not copied into its record, it stays in the run's private storage: {why}",
                crate::work::TOOL
            );
        }
    }
    row.outcome = "died".to_string();
    row.ended = super::super::iso_now();
    row.apply_eligible = false;
    row.pending_claim = None;
    row.active_child_pid = None;
    row.active_child_start.clear();
    row.initial_launch_v2 = true;
    row.public_sync_pending = true;
    let mut owed = None;
    if !row.isolated {
        row.lifecycle = "live_terminal".to_string();
        owed = runtime::retire_row_runtime(&ledger_path, row).err();
        row.cleanup_complete = owed.is_none();
    }
    write_trusted_ledger(&ledger_path, &ledger)?;
    contain::race_point("work-reconcile-closed");
    sync_public_died(rec_root.as_ref(), &ledger.runs[idx]).map_err(|why| {
        format!(
            "work run {run_id} is closed, but its run.json could not be brought in line ({why}); `--reconcile` again finishes that"
        )
    })?;
    ledger.runs[idx].public_sync_pending = false;
    write_trusted_ledger(&ledger_path, &ledger)?;
    match owed {
        Some(why) => Err(format!("work run {run_id} is closed, but {why}")),
        None if unproven.is_some() => Ok(Reconciled::ClosedOnConfirmation),
        None => Ok(Reconciled::Closed),
    }
}
