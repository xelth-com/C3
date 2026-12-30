//! (0.4.0) `--cancel --task <t> --id <id8> [--member <NN>]`: end a detached run, or one member of a
//! detached panel, in ANY state - `--kick` stops an engine turn that runs, a run that still prepares
//! has none. The reservation is released, the throwaway worktree the run recorded is removed, and the
//! status record says `cancelled`; no ledger entry is written.
//!
//! A whole run is ended from here: its background process and everything below it. A member of a
//! panel is ended by the panel itself, asked through `<task>/.consult.cancel-<NN>`: only the panel
//! can keep a waiting member from starting. A result that is being written is never cut off. Exit
//! `0` cancelled, `1` nothing was cancelled (it had ended, or cannot be reached), `3` the panel did
//! not answer in time (the request stays), `4` the command is misused.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use c3_core::run_fs;
use chrono::Utc;

use super::args::Options;
use super::detach::{self, RunEntry};
use super::detached::{read_detached_status, DetachedMember, DetachedRecord, MEMBER_DONE};
use super::recovery;
use crate::liveness::{pending, proc};
use crate::providers;

const TOOL: &str = "codex-consult";
/// The outcome of a cancelled run or member.
pub const CANCELLED: &str = "cancelled by the operator";
/// How long a panel's answer is waited for.
const MEMBER_WAIT: Duration = Duration::from_secs(45);
/// How long a run that has just been started may take to name its process.
const START_WAIT: Duration = Duration::from_secs(10);

fn misuse(msg: &str) -> i32 {
    eprintln!("{TOOL}: {msg}");
    4
}

fn fail(msg: &str) -> i32 {
    eprintln!("{TOOL}: --cancel: {msg}");
    1
}

/// The request file of member `nn` of a task's panel.
pub fn request_path(task_dir: &Path, nn: u32) -> PathBuf {
    task_dir.join(format!(".consult.cancel-{nn:02}"))
}

/// Release what a stopped run or member left: its throwaway worktree, then its reservation. `Err`
/// (why) when a process of it still runs, its result was being written, or its record cannot be
/// read - then nothing is touched - and when its files are not all clean of secrets: the worktree is
/// gone then, and the record stays for the next run of the task.
pub fn release(repo: &Path, record: &Path) -> Result<Vec<String>, String> {
    let rd = pending::read_pending_file(record);
    if let Some(why) = rd.error {
        return Err(why);
    }
    let Some(rec) = rd.record else {
        return Ok(Vec::new());
    };
    if rec.get("state").and_then(|v| v.as_str()) == Some("committing") {
        return Err(format!(
            "{} was being written into the ledger when it stopped; the next run of the task settles it",
            record.display()
        ));
    }
    let check = pending::test_pending_active(&rec, record);
    if check.active {
        return Err(check.message);
    }
    let mut said: Vec<String> =
        recovery::release_worktree(repo, &recovery::recorded_worktree(&rec))
            .into_iter()
            .collect();
    if let Some(task_dir) = record.parent() {
        match super::scrub::dead_run(task_dir, &super::scrub::recorded_reply(&rec)) {
            Ok(lines) => said.extend(lines),
            Err(why) => {
                said.extend(why);
                return Err(said.join("; "));
            }
        }
    }
    run_fs::remove_file(record)
        .map_err(|e| format!("could not remove {}: {e}", record.display()))?;
    Ok(said)
}

/// Run the `--cancel` command.
pub fn run(o: &Options) -> i32 {
    if o.kick || o.status || o.wait || o.detach || o.prune {
        return misuse("--cancel goes with --task, --id and --member only.");
    }
    if o.task.is_empty() || !c3_core::task_slug::is_slug(&o.task) {
        return misuse("--task must be a slug (letters, digits, dot, dash, underscore).");
    }
    let want = o.id.trim().to_lowercase();
    if !detach::is_id_prefix(&want) {
        return misuse("--cancel needs --id <id8>: the id --detach printed (c3 consult --status lists the runs).");
    }
    let member = match o.member.trim() {
        "" => None,
        m if m.len() <= 4 && m.chars().all(|c| c.is_ascii_digit()) => m.parse::<u32>().ok(),
        m => {
            return misuse(&format!(
            "--member takes a member's handoff number as --status shows it (e.g. 03); got '{m}'."
        ))
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let repo = providers::resolve_repo_root(&cwd);
    let collab = providers::resolve_collab_root(&repo, &o.collab_dir);
    let task_dir = collab.join(&o.task);
    let _held = crate::state_dir::hold_task(&collab, &o.task, &[]);
    let found: Vec<RunEntry> = detach::read_detached_runs(&task_dir)
        .into_iter()
        .filter(|r| {
            r.record
                .as_ref()
                .is_some_and(|rec| rec.id.to_lowercase().starts_with(&want))
        })
        .collect();
    let run = match found.as_slice() {
        [one] => one,
        [] => return fail(&format!("task {} has no detached run {want}.", o.task)),
        more => {
            return fail(&format!(
                "{want} names {} detached runs of task {}; give more of the id.",
                more.len(),
                o.task
            ))
        }
    };
    match member {
        Some(nn) if run.record.as_ref().is_some_and(|r| r.kind == "panel") => {
            cancel_member(&task_dir, run, nn)
        }
        Some(nn) if !names_member(run, nn) => fail(&format!(
            "detached run {} has no member with handoff {nn:02}.",
            run.id8
        )),
        _ => cancel_run(&repo, &task_dir, run),
    }
}

fn names_member(run: &RunEntry, nn: u32) -> bool {
    let nn = format!("{nn:02}");
    run.record
        .as_ref()
        .is_some_and(|r| r.members.iter().any(|m| m.handoff == nn))
}

/// Whether a member needs nothing more: it ended, was cancelled or was never going to run.
fn over(m: &DetachedMember) -> bool {
    MEMBER_DONE.contains(&m.state.as_str()) || m.state == "skipped"
}

/// The panel's own run ends the member; this asks it and waits for what the status record says.
fn cancel_member(task_dir: &Path, run: &RunEntry, nn: u32) -> i32 {
    let shown = format!("member {nn:02} of detached run {}", run.id8);
    let state = |r: &DetachedRecord| {
        let nn = format!("{nn:02}");
        r.members
            .iter()
            .find(|m| m.handoff == nn)
            .map(|m| (over(m), m.state.clone()))
    };
    match run.record.as_ref().and_then(state) {
        None => return fail(&format!("{shown} does not exist.")),
        Some((true, s)) => return fail(&format!("{shown} has already ended (state {s}).")),
        _ => {}
    }
    let judged = detach::judge(run, Utc::now());
    if judged.state != "running" {
        return fail(&format!(
            "{shown} cannot be reached: the run is {}. Leave --member out to cancel what is left of the run.",
            judged.text
        ));
    }
    let request = request_path(task_dir, nn);
    if let Err(e) = run_fs::write(&request, run.id8.as_bytes()) {
        return fail(&format!("could not write {}: {e}", request.display()));
    }
    let until = Instant::now() + MEMBER_WAIT;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
        let Ok(Some(rec)) = read_detached_status(&run.path) else {
            continue;
        };
        match state(&rec) {
            Some((true, s)) if s == "cancelled" => {
                println!("{TOOL}: {shown} is cancelled; the panel goes on with the others.");
                return 0;
            }
            Some((true, s)) => {
                let _ = run_fs::remove_file(&request);
                return fail(&format!("{shown} had already ended (state {s})."));
            }
            _ => {}
        }
    }
    eprintln!(
        "{TOOL}: --cancel: the panel did not answer within {} s; the request stays ({}).",
        MEMBER_WAIT.as_secs(),
        request.display()
    );
    3
}

/// The recovery records of a detached run: by its members' handoff numbers, or by the process that
/// wrote them (a run stopped before it noted its number).
pub(super) fn records_of(task_dir: &Path, rec: &DetachedRecord) -> Result<Vec<PathBuf>, String> {
    let listed = pending::pending_paths(task_dir);
    if let Some(why) = listed.error {
        return Err(why);
    }
    let mut own = Vec::new();
    for path in listed.paths {
        let rd = pending::read_pending_file(&path);
        if let Some(why) = rd.error {
            return Err(why);
        }
        let Some(r) = rd.record else { continue };
        let nn = r.get("nn").and_then(|v| v.as_str()).unwrap_or("");
        let pid = r.get("pid").and_then(|v| v.as_i64());
        let start = r.get("start_time").and_then(|v| v.as_str()).unwrap_or("");
        let wrote = pid.is_some()
            && pid == rec.pid
            && proc::same_start_time(start, rec.start_time.as_deref().unwrap_or(""));
        if wrote
            || rec
                .members
                .iter()
                .any(|m| !m.handoff.is_empty() && m.handoff == nn)
        {
            own.push(path);
        }
    }
    Ok(own)
}

/// End a whole detached run: its processes, its reservations, its worktrees, its status record.
fn cancel_run(repo: &Path, task_dir: &Path, run: &RunEntry) -> i32 {
    let shown = format!("detached run {}", run.id8);
    let until = Instant::now() + START_WAIT;
    let rec = loop {
        let Ok(Some(rec)) = read_detached_status(&run.path) else {
            return fail(&format!(
                "the status record of {shown} cannot be read any more."
            ));
        };
        if rec.state != "starting" || Instant::now() >= until {
            break rec;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    if rec.state == "done" {
        return fail(&format!(
            "{shown} has already ended (exit {}).",
            rec.exit.unwrap_or(1)
        ));
    }
    if !rec.host.is_empty() && !rec.host.eq_ignore_ascii_case(&detach::machine_name()) {
        return fail(&format!("{shown} runs on {}; cancel it there.", rec.host));
    }
    let pid = rec.pid.unwrap_or(0) as u32;
    let start = rec.start_time.clone().unwrap_or_default();
    if pid != 0 && proc::pid_alive(pid, &start) {
        match records_of(task_dir, &rec) {
            Err(why) => return fail(&why),
            Ok(paths) => {
                for p in &paths {
                    match committing(p) {
                        Ok(false) => {}
                        Ok(true) => {
                            return fail(&format!(
                                "{shown} is writing a result into the ledger; try again in a moment."
                            ))
                        }
                        Err(why) => {
                            return fail(&format!(
                                "{shown} may be writing a result into the ledger ({}); try again in a moment.",
                                c3_core::one_line(&why)
                            ))
                        }
                    }
                }
            }
        }
        // only the very process the record names, by its start time
        let started = proc::process_started(pid);
        let same = proc::process_start_iso(pid).is_some_and(|s| {
            !s.is_empty() && !start.is_empty() && proc::same_start_time(&s, &start)
        });
        match started.filter(|_| same) {
            Some(at) => crate::engines::subprocess::kill_tree_of(pid, at),
            None => {
                return fail(&format!(
                    "the process of {shown} (pid {pid}) cannot be identified by its start time; nothing was stopped."
                ))
            }
        }
        let gone = Instant::now() + Duration::from_secs(5);
        while proc::pid_alive(pid, &start) && Instant::now() < gone {
            std::thread::sleep(Duration::from_millis(100));
        }
        if proc::pid_alive(pid, &start) {
            return fail(&format!("the process of {shown} (pid {pid}) did not stop."));
        }
    }
    let mut kept = Vec::new();
    match records_of(task_dir, &rec) {
        Err(why) => kept.push(why),
        Ok(paths) => {
            for p in paths {
                match release(repo, &p) {
                    Ok(lines) => lines.iter().for_each(|l| println!("{TOOL}: {l}")),
                    Err(why) => kept.push(why),
                }
            }
        }
    }
    match detach::record_cancelled(task_dir, &run.path, rec.pid) {
        Ok(true) => {}
        // its background reported meanwhile: that process is ended too
        Ok(false) => return cancel_run(repo, task_dir, run),
        Err(why) => kept.push(format!("the status record could not be written: {why}")),
    }
    for why in &kept {
        eprintln!("{TOOL}: --cancel: left as it is: {why}");
    }
    if !kept.is_empty() {
        println!("{TOOL}: {shown} is not cancelled in full.");
        return 1;
    }
    println!("{TOOL}: {shown} is cancelled.");
    0
}

/// Whether the run of a recovery record writes its result into the ledger now; `Err` when the record
/// cannot be read: it may.
pub fn committing(path: &Path) -> Result<bool, String> {
    let rd = pending::read_pending_file(path);
    match rd.error {
        Some(why) => Err(why),
        None => Ok(rd
            .record
            .is_some_and(|r| r.get("state").and_then(|v| v.as_str()) == Some("committing"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record that cannot be read may be one that is committing: nothing is stopped on it.
    #[test]
    fn an_unreadable_record_may_be_committing() {
        let dir = std::env::temp_dir().join(format!("c3-committing-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".consult.pending-01.json");
        std::fs::write(&path, "{\"state\": \"commi").unwrap();
        assert!(committing(&path).is_err());
        std::fs::write(&path, r#"{"state":"committing"}"#).unwrap();
        assert_eq!(committing(&path), Ok(true));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(committing(&path), Ok(false));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
