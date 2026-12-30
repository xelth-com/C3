//! (0.4.0) The one place that gives up what a run owns: its files (cleaned of secrets), its throwaway
//! worktree, its temporary output files and its reservation, the recovery record.
//!
//! Nothing is touched while a process recorded for the run - its bridge, its engine, what a kill left -
//! runs or cannot be judged. The record goes last and only when the rest is whole: on [`Release::Kept`]
//! it stays and names what is left, and the next start, cancel or prune tries again.

use std::path::{Path, PathBuf};

use c3_core::run_fs;
use c3_core::store::PendingRecord;
use serde_json::Value;

use super::reviewed::ReviewTree;
use super::scrub;
use crate::liveness::pending;
use crate::setup::branches;

/// The worktree's path is this run's own (it made the name): nobody else can have a worktree there.
pub const OWN_PATH: &str = "worktree_new";
/// The output files of the run's turns in the system's temporary directory.
const TEMP_FILES: &str = "temp_files";
/// The `phase` of a record that is kept only for what its finished run could not give up.
pub const ENDED: &str = "ended";

/// What came of it; the lines are for the reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Release {
    /// Nothing of the run is left (its record is gone, unless it was asked to stay).
    Released(Vec<String>),
    /// There is no such record.
    Nothing,
    /// Something of the run is left, and its record: why.
    Kept(Vec<String>),
}

/// Who releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The operator's cancel: a result that is being written stays with its record.
    Cancel,
    /// The end of the run itself, of its panel, or a later start of the task.
    Recovery,
    /// The record stays for the next start, which numbers past it.
    Prune,
}

/// The throwaway worktree a recovery record names (`""`: none).
pub fn recorded_worktree(record: &Value) -> String {
    text(record, "worktree").to_string()
}

fn text<'a>(record: &'a Value, key: &str) -> &'a str {
    record.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Name `files`, temporary output files of a turn, in the run's record - before the turn starts: a process
/// that outlives the turn may write to them.
pub fn name_temp_files(rec: &mut PendingRecord, files: &[PathBuf]) {
    if c3_core::spelling::plugin() {
        return;
    }
    let named = rec
        .extra
        .entry(TEMP_FILES.to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(named) = named {
        for f in files {
            let f = Value::from(f.to_string_lossy().into_owned());
            if !named.contains(&f) {
                named.push(f);
            }
        }
    }
}

/// `file` is not given up with the run: the record names it no more.
pub fn keep_temp_file(rec: &mut PendingRecord, file: &Path) {
    if let Some(Value::Array(named)) = rec.extra.get_mut(TEMP_FILES) {
        named.retain(|f| f.as_str().map(Path::new) != Some(file));
    }
}

/// The end of a run none of whose processes is left: its temporary output files go. `Err`: the lines, when
/// one stays; the record has to stay with it.
pub fn end_temp_files(rec: &PendingRecord) -> Result<Vec<String>, Vec<String>> {
    remove_temp_files(rec.extra.get(TEMP_FILES))
}

/// Remove the temporary output files a record names: only regular files directly in the temporary
/// directory, under a name C3 makes. `Err`: the lines, when one could not be removed or lies in the
/// temporary directory of another environment.
fn remove_temp_files(named: Option<&Value>) -> Result<Vec<String>, Vec<String>> {
    let (mut said, mut whole) = (Vec::new(), true);
    let named = named.and_then(Value::as_array);
    for f in named.into_iter().flatten().filter_map(Value::as_str) {
        let path = Path::new(f);
        let done = match std::fs::symlink_metadata(path) {
            Err(e) => Err(e),
            Ok(m) => {
                let named_so = path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("codex-consult-"));
                let dir = path.parent().unwrap_or(Path::new(""));
                if named_so && dir != std::env::temp_dir() {
                    whole = false;
                    said.push(format!(
                        "its temporary file {f} is not in this process's temporary directory: try again with {}={}",
                        if cfg!(windows) { "TMP" } else { "TMPDIR" },
                        dir.display()
                    ));
                    continue;
                }
                if !(named_so && m.file_type().is_file()) {
                    said.push(format!(
                        "{f} was left alone: not a temporary file of C3 here"
                    ));
                    continue;
                }
                run_fs::remove_file(path)
            }
        };
        match done {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                whole = false;
                said.push(format!("its temporary file {f} could not be removed: {e}"));
            }
            _ => {}
        }
    }
    if whole {
        Ok(said)
    } else {
        Err(said)
    }
}

/// Release what the run of `record` owns; `task_dir` is its task's directory (a kill's record may lie
/// elsewhere).
pub fn release(repo: &Path, task_dir: &Path, record: &Path, by: By) -> Release {
    let rd = pending::read_pending_file(record);
    if let Some(why) = rd.error {
        return Release::Kept(vec![why]);
    }
    let Some(rec) = rd.record else {
        return Release::Nothing;
    };
    if by == By::Cancel && text(&rec, "state") == "committing" {
        return Release::Kept(vec![format!(
            "{} was being written into the ledger when it stopped; the next run of the task settles it",
            record.display()
        )]);
    }
    if let Err(why) = all_gone(task_dir, record, &rec) {
        return Release::Kept(vec![why]);
    }
    let tree = recorded_worktree(&rec);
    let removed = if tree.is_empty() {
        Ok(false)
    } else {
        remove_tree(repo, &tree, rec.get(OWN_PATH) == Some(&Value::Bool(true)))
    };
    let files = scrub::dead_run(task_dir, &scrub::recorded_reply(&rec));
    let done = settle(
        [files, remove_temp_files(rec.get(TEMP_FILES))],
        removed,
        &tree,
    );
    match done {
        Release::Released(mut lines) if by != By::Prune => match run_fs::remove_file(record) {
            Ok(()) => Release::Released(lines),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Release::Released(lines),
            Err(e) => {
                lines.push(format!("could not remove {}: {e}", record.display()));
                Release::Kept(lines)
            }
        },
        other => other,
    }
}

/// The end of a run's last turn, by the run itself: `alive` says why a process of it may still run
/// (`None`: all are gone). `stem` names its files in `handoffs`; `rec` is its record, which the caller
/// keeps on [`Release::Kept`].
pub fn at_the_end(
    repo: &Path,
    handoffs: &Path,
    stem: &str,
    tree: Option<&mut ReviewTree>,
    rec: &PendingRecord,
    alive: Option<&str>,
) -> Release {
    let named = rec
        .extra
        .get("worktree")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let named = tree
        .as_ref()
        .map(|t| t.path().display().to_string())
        .unwrap_or(named);
    if let Some(why) = alive {
        let mut left = String::new();
        if rec.extra.contains_key(TEMP_FILES) {
            left.push_str(", its temporary output files stay");
        }
        if !named.is_empty() {
            left.push_str(&format!(" and its throwaway worktree {named} stays"));
        }
        return Release::Kept(vec![format!(
            "a process of this run may still run ({why}): the files `{stem}.*` were not cleaned of secrets{left}; the next run of the task does it once the process is gone"
        )]);
    }
    // a tree that went as it should is not worth a line
    let removed = match tree {
        Some(t) => t.remove().map(|()| false),
        None if named.is_empty() => Ok(false),
        // its making failed half-way
        None => remove_tree(
            repo,
            &named,
            rec.extra.get(OWN_PATH) == Some(&Value::Bool(true)),
        )
        .map(|_| false),
    };
    settle([scrub::run_files(handoffs, stem)], removed, &named)
}

fn settle<const N: usize>(
    files: [Result<Vec<String>, Vec<String>>; N],
    tree: Result<bool, String>,
    named: &str,
) -> Release {
    let mut lines = Vec::new();
    let mut whole = true;
    match tree {
        Ok(true) => lines.push(format!("removed its throwaway worktree {named}")),
        Ok(false) => {}
        Err(why) => {
            whole = false;
            lines.push(format!(
                "its throwaway worktree {named} was left in place: {why}"
            ));
        }
    }
    for f in files {
        whole &= f.is_ok();
        lines.extend(f.unwrap_or_else(|why| why));
    }
    if whole {
        Release::Released(lines)
    } else {
        Release::Kept(lines)
    }
}

/// Only a path C3 itself makes, registered as such a worktree of `repo` and owned by no live run.
fn remove_tree(repo: &Path, recorded: &str, own_path: bool) -> Result<bool, String> {
    crate::engines::worktree::reusable_worktree_path(recorded)
        .and_then(|p| branches::remove_recorded_worktree(repo, &p, own_path))
}

/// Whether the worktree a run recorded, as far as it was made, is its own: the run made the path, or
/// this process made the worktree at a path it was given.
pub fn is_ours(rec: &PendingRecord) -> bool {
    let at = rec.extra.get("worktree").and_then(Value::as_str);
    rec.extra.get(OWN_PATH) == Some(&Value::Bool(true))
        || at.is_none_or(|p| branches::owned_by_this_process(Path::new(p)))
}

/// `Err` (why) unless every process recorded for the run of `record` is known to be gone - by this
/// record and by every other one of the same run (a kill writes a second and a third).
fn all_gone(task_dir: &Path, record: &Path, rec: &Value) -> Result<(), String> {
    let check = pending::test_pending_active(rec, record);
    if check.active {
        return Err(check.message);
    }
    let host = text(rec, "host");
    let tree = recorded_worktree(rec);
    if !tree.is_empty()
        && !host.is_empty()
        && !host.eq_ignore_ascii_case(&c3_core::host::machine_name())
    {
        return Err(format!(
            "its throwaway worktree {tree} is on {host}: {} stays until a run of the task there",
            record.display()
        ));
    }
    let listed = pending::pending_paths(task_dir);
    if let Some(why) = listed.error {
        return Err(why);
    }
    let id = text(rec, "consult_id");
    for other in listed.paths.iter().filter(|p| p.as_path() != record) {
        let rd = pending::read_pending_file(other);
        if let Some(why) = rd.error {
            // a record named after another number is another run's
            if other_number(other, text(rec, "nn")) {
                continue;
            }
            return Err(why);
        }
        let Some(r) = rd.record else { continue };
        let same = (!id.is_empty() && text(&r, "consult_id") == id)
            || (!tree.is_empty() && recorded_worktree(&r) == tree);
        if same {
            let check = pending::test_pending_active(&r, other);
            if check.active {
                return Err(check.message);
            }
        }
    }
    Ok(())
}

/// Whether the record at `path` is a run's own one (`.consult.pending-<NN>.json`) with another number
/// than `nn`.
fn other_number(path: &Path, nn: &str) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.strip_prefix(".consult.pending-")
        .and_then(|n| n.strip_suffix(".json"))
        .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()) && n != nn)
}

/// Why the throwaway worktree at `tree` may still be in use, by the records of the task `task_dir`.
pub fn tree_in_use(task_dir: &Path, tree: &Path) -> Option<String> {
    let listed = pending::pending_paths(task_dir);
    if listed.error.is_some() {
        return listed.error;
    }
    for path in &listed.paths {
        let rd = pending::read_pending_file(path);
        if rd.error.is_some() {
            return rd.error;
        }
        let Some(r) = rd.record else { continue };
        if Path::new(&recorded_worktree(&r)).file_name() == tree.file_name() {
            let check = pending::test_pending_active(&r, path);
            if check.active {
                return Some(check.message);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // The path a run was given (a resumed thread's) is its own only when it made the worktree there.
    #[test]
    fn a_given_path_is_not_the_runs_own() {
        let mut rec = PendingRecord::default();
        assert!(is_ours(&rec));
        let at = "/tmp/c3-kimi-wt-ffffffffffffffffffffffffffffffff";
        rec.extra.insert("worktree".into(), at.into());
        assert!(!is_ours(&rec));
        rec.extra.insert(OWN_PATH.into(), true.into());
        assert!(is_ours(&rec));
    }

    // A run is known by every record of it: the second one a kill wrote names a process that lives, so
    // the first is not released; and a record from another machine keeps its worktree.
    #[test]
    fn a_run_is_released_when_all_its_records_say_it_is_gone() {
        let dir = std::env::temp_dir().join(format!("c3-release-{}", uuid::Uuid::new_v4()));
        let task = dir.join("t");
        std::fs::create_dir_all(task.join("handoffs")).unwrap();
        let me = std::process::id();
        let start = crate::liveness::proc::process_start_iso(me).unwrap();
        let host = c3_core::host::machine_name();
        let record = task.join(".consult.pending-03.json");
        let second = pending::kill_fallback_path(&record);
        let write = |path: &Path, state: &str, id: &str, host: &str, more: Value| {
            let mut v = serde_json::json!({
                "state": state, "n": 3, "nn": "03", "reply": "",
                "consult_id": id, "started": "2026-01-01T00:00:00Z", "pid": 1, "start_time": "",
                "host": host, "launcher": "", "child_pid": null, "child_start_time": "",
                "survivors": [], "note": ""
            });
            v.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            std::fs::write(path, v.to_string()).unwrap();
        };
        let none = || serde_json::json!({});
        let lives = serde_json::json!({"child_pid": me, "child_start_time": start});
        let go = || release(&dir, &task, &record, By::Recovery);

        write(&record, "reserved", "a", &host, none());
        write(&second, "running", "a", &host, lives.clone());
        assert!(matches!(go(), Release::Kept(why) if why[0].contains(&me.to_string())));
        assert!(record.exists());
        // another run's process is no reason
        write(&second, "running", "b", &host, lives);
        assert_eq!(go(), Release::Released(Vec::new()));
        assert!(!record.exists());
        assert_eq!(go(), Release::Nothing);
        std::fs::remove_file(&second).unwrap();

        let tree = serde_json::json!({"worktree": "/tmp/c3-kimi-wt-0"});
        write(&record, "reserved", "a", "ANOTHER-HOST", tree);
        assert!(matches!(go(), Release::Kept(why) if why[0].contains("ANOTHER-HOST")));
        write(&record, "committing", "a", &host, none());
        let cancel = release(&dir, &task, &record, By::Cancel);
        assert!(matches!(cancel, Release::Kept(_)));
        assert!(record.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // Of the temporary files a record names only a regular one, directly in the temporary directory and
    // under a name C3 makes, goes; the others are named. One in another directory holds the record.
    #[test]
    fn only_the_runs_own_temporary_files_are_removed() {
        let id = uuid::Uuid::new_v4();
        let tmp = std::env::temp_dir();
        let own = tmp.join(format!("codex-consult-last-{id}.md"));
        let foreign = tmp.join(format!("notes-{id}.md"));
        let dir = tmp.join(format!("codex-consult-dir-{id}"));
        let below = dir.join("codex-consult-last-1.md");
        std::fs::create_dir(&dir).unwrap();
        for f in [&own, &foreign, &below] {
            std::fs::write(f, "x").unwrap();
        }
        let gone = tmp.join(format!("codex-consult-stderr-{id}.txt"));
        let mut rec = PendingRecord::default();
        name_temp_files(&mut rec, &[own.clone(), gone, foreign.clone()]);
        name_temp_files(&mut rec, &[own.clone(), dir.clone(), below.clone()]);
        assert_eq!(rec.extra[TEMP_FILES].as_array().unwrap().len(), 5);
        let said = end_temp_files(&rec).unwrap_err();
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(
            said[2].ends_with(&format!("={}", dir.display())),
            "{said:?}"
        );
        assert!(!own.exists() && foreign.exists() && below.exists());
        std::fs::remove_file(&below).unwrap();
        assert_eq!(end_temp_files(&rec).unwrap().len(), 2);
        std::fs::remove_file(&foreign).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
