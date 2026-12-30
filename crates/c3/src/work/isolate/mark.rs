//! `c3 work --mark <step> --reason "<one line>" --id <run>`: the coordinator's own word on a finished
//! run, kept beside the facts. It decides nothing: `--recommend` does not read it.

use super::*;
use crate::work::record::{ended_with_result, CoordinatorMark};

/// What the coordinator had to do with the result. The steps name what happened, not how much it
/// pleased.
pub const MARKS: &[&str] = &["as_asked", "corrected", "redone"];

/// The longest reason, in characters.
pub(crate) const MAX_REASON_CHARS: usize = 280;

/// `reason` as it is kept: one line, not empty, without anything that looks like a key.
fn checked_reason(reason: &str) -> Result<String, String> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err("--mark needs --reason \"<one line>\"".into());
    }
    if reason.chars().any(char::is_control) {
        return Err("--reason is one line without control characters".into());
    }
    let n = reason.chars().count();
    if n > MAX_REASON_CHARS {
        return Err(format!(
            "--reason has {n} characters, at most {MAX_REASON_CHARS} are kept"
        ));
    }
    if crate::pack::redact::redact(reason).1 > 0 {
        return Err(
            "--reason holds something that looks like a key or a password; take it out".into(),
        );
    }
    Ok(reason.to_string())
}

/// The marks the trusted ledger holds for one collaboration folder, for `--status` and `--record`: C3
/// may have ended between the two writes of [`mark_run`]. Reads only; a ledger that is not there or
/// cannot be read gives none.
#[derive(Default)]
pub(crate) struct LedgerMarks(BTreeMap<(String, String), (String, CoordinatorMark)>);

impl LedgerMarks {
    pub(crate) fn read(repo_root: &Path, collab_root: &Path) -> LedgerMarks {
        let Ok(ledger) = locate_ledger(repo_root).and_then(|(_, p)| read_trusted_ledger(&p)) else {
            return LedgerMarks::default();
        };
        let cid = collab_identity(repo_root, collab_root);
        LedgerMarks(
            ledger
                .runs
                .into_iter()
                .filter(|r| r.collab_id == cid)
                .filter_map(|r| {
                    let mark = r.coordinator_mark?;
                    Some(((r.task, r.run_id), (r.generation, mark)))
                })
                .collect(),
        )
    }

    /// Give `rec`, read from the directory `run_id` of `task`, the ledger's mark of the same run: the ledger
    /// is written first, so a mark that differs in `run.json` is the older one. A run the ledger does not
    /// know (its row was pruned) keeps its own.
    pub(crate) fn fill(&self, task: &str, run_id: &str, rec: &mut RunRecord) {
        if let Some((generation, mark)) = self.0.get(&(task.to_string(), run_id.to_string())) {
            if rec.generation.is_empty() || rec.generation == *generation {
                rec.coordinator_mark = Some(mark.clone());
            }
        }
    }
}

/// Which generation the trusted ledger knows under each run id of one collaboration folder: whose a
/// `run.json` is that a reader wants to write into. Reads only.
pub(crate) struct LedgerGenerations(Result<BTreeMap<(String, String), String>, String>);

impl Default for LedgerGenerations {
    fn default() -> Self {
        LedgerGenerations(Ok(BTreeMap::new()))
    }
}

impl LedgerGenerations {
    pub(crate) fn read(repo_root: &Path, collab_root: &Path) -> LedgerGenerations {
        // no place for a ledger: it knows no run
        let Ok((_, path)) = locate_ledger(repo_root) else {
            return LedgerGenerations::default();
        };
        let cid = collab_identity(repo_root, collab_root);
        LedgerGenerations(read_trusted_ledger(&path).map(|ledger| {
            ledger
                .runs
                .into_iter()
                .filter(|r| r.collab_id == cid)
                .map(|r| ((r.task, r.run_id), r.generation))
                .collect()
        }))
    }

    /// The generation `rec`, read from the run directory `dir` (`<collab>/<task>/work/<id>`), may be
    /// written as: the ledger's, or its own when the ledger does not know the run (its row is pruned some
    /// day). `Err`: it is another run's, or the ledger cannot be read.
    pub(crate) fn owner_of(&self, dir: &Path, rec: &RunRecord) -> Result<String, String> {
        let name = |p: Option<&Path>| {
            p.and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let (task, id) = (name(dir.parent().and_then(Path::parent)), name(Some(dir)));
        let known = self
            .0
            .as_ref()
            .map_err(|why| format!("whose this run.json is cannot be said ({why})"))?
            .get(&(task.clone(), id.clone()));
        let other = |of: &str| {
            Err(format!(
                "this run.json belongs to another run than {of} ({}/{}, generation {})",
                rec.task, rec.id, rec.generation
            ))
        };
        if rec.id != id {
            return other(&id);
        }
        match known {
            Some(g) if rec.task != task || !rec.generation.is_empty() && rec.generation != *g => {
                other(&format!("the ledger knows as {task}/{id}"))
            }
            Some(g) => Ok(g.clone()),
            None => Ok(rec.generation.clone()),
        }
    }
}

/// Mark one run, under the repository lock and the task's admission lock: first its row in the
/// trusted ledger, then `run.json`. A run the ledger no longer knows (its row is pruned some day) has
/// `run.json` alone. One mark per run: another one replaces it, keeps the time of the first
/// (`marked_at`) and notes its own (`changed_at`).
///
/// Refused for a run without a result, by the ledger or by `run.json`, and while its coordinator
/// still works on it: that one writes `run.json` last.
pub(crate) fn mark_run(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    mark: &str,
    reason: &str,
) -> Result<RunRecord, String> {
    if !MARKS.contains(&mark) {
        return Err(format!(
            "invalid --mark '{mark}'; one of: {}",
            MARKS.join(", ")
        ));
    }
    let reason = checked_reason(reason)?;
    let work_root = open_contained_work_root(repo_root, collab_root, task)?;
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let _adm_lock = admission_lock_in(&work_root)?;
    let rec_root = work_root
        .open_child_root(Path::new(run_id), false)
        .map_err(|e| format!("refusing unsafe work run `{run_id}`: {}", e.why))?;
    let mut rec = read_record_for_root(&rec_root, task, run_id)?
        .ok_or_else(|| format!("work run {run_id} has no run.json"))?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger.runs.iter_mut().rfind(|r| {
        !r.collab_id.is_empty() && r.collab_id == cid && r.task == task && r.run_id == run_id
    });
    let no_result = |status: &str| {
        format!("work run {run_id} has no result (status '{status}'); only a run that ended with one is marked")
    };
    if !ended_with_result(&rec.status) {
        return Err(no_result(&rec.status));
    }
    if let Some(row) = row.as_deref() {
        if !rec.generation.is_empty() && rec.generation != row.generation {
            return Err(format!(
                "run.json of work run {run_id} is not the run the ledger knows under this id"
            ));
        }
        // (a row of an early version may say nothing about the end)
        if !row.outcome.is_empty() && !ended_with_result(&row.outcome) {
            return Err(no_result(&row.outcome));
        }
        if let Some(why) = live_coordinator(&ledger_path, row) {
            return Err(format!("work run {run_id} is not marked: {why}"));
        }
        // the ledger says `done` a moment before the coordinator has written `run.json` for good
        if let Some(pid) = row
            .owner_pid
            .filter(|pid| is_owner_alive(*pid, &row.owner_start))
        {
            return Err(format!(
                "work run {run_id} is not marked: its coordinator, pid {pid}, has not ended yet"
            ));
        }
    }
    let generation = row
        .as_deref()
        .map_or_else(|| rec.generation.clone(), |r| r.generation.clone());
    let before = match row.as_deref() {
        Some(row) if row.coordinator_mark.is_some() => row.coordinator_mark.clone(),
        _ => rec.coordinator_mark.clone(),
    };
    let now = crate::work::iso_now();
    let new = CoordinatorMark {
        mark: mark.to_string(),
        reason,
        marked_at: before
            .as_ref()
            .map_or_else(|| now.clone(), |b| b.marked_at.clone()),
        changed_at: before.map(|_| now).unwrap_or_default(),
    };
    if let Some(row) = row {
        row.coordinator_mark = Some(new.clone());
        ledger.version = LEDGER_VERSION;
        write_trusted_ledger(&ledger_path, &ledger)?;
    }
    rec.coordinator_mark = Some(new);
    write_own_record_in(rec_root.dir(), rec_root.path(), &rec, &generation).map_err(|why| {
        format!("the ledger has the mark of work run {run_id}, its run.json does not ({why}); mark it again")
    })?;
    Ok(rec)
}

#[cfg(test)]
mod tests {
    use super::super::tests_r10::{Fx, TASK};
    use super::super::tests_r11::public_record;
    use super::*;

    fn run(fx: &Fx, id: &str, outcome: &str) {
        let mut row = fx.row(id);
        row.outcome = outcome.into();
        fx.register(&row);
        public_record(fx, &row, outcome, None);
    }

    fn mark(fx: &Fx, id: &str, mark: &str, reason: &str) -> Result<RunRecord, String> {
        mark_run(&fx.repo, &fx.collab, TASK, id, mark, reason)
    }

    fn public(fx: &Fx, id: &str) -> RunRecord {
        crate::work::record::read_record(&fx.collab.join(TASK).join("work").join(id))
            .unwrap()
            .unwrap()
    }

    #[test]
    fn a_mark_stands_in_the_ledger_and_in_run_json() {
        let fx = Fx::new("mark");
        for (id, outcome, step) in [
            ("01-r", "done", "as_asked"),
            ("02-r", "check_failed", "redone"),
        ] {
            run(&fx, id, outcome);
            let m = mark(&fx, id, step, " two tests were missing ")
                .unwrap()
                .coordinator_mark
                .unwrap();
            assert_eq!(
                (m.mark.as_str(), m.reason.as_str()),
                (step, "two tests were missing")
            );
            assert!(!m.marked_at.is_empty() && m.changed_at.is_empty());
            assert_eq!(fx.load(id).coordinator_mark.as_ref(), Some(&m));
            let rec = public(&fx, id);
            assert_eq!(rec.coordinator_mark.as_ref(), Some(&m));
            assert_eq!(rec.status, outcome, "the facts stay");
        }
    }

    #[test]
    fn marking_again_replaces_the_mark_and_keeps_its_time() {
        let fx = Fx::new("markagain");
        run(&fx, "01-r", "done");
        mark(&fx, "01-r", "as_asked", "fine").unwrap();
        let old = "2026-12-01T10:00:00+01:00";
        fx.edit("01-r", |r| {
            r.coordinator_mark.as_mut().unwrap().marked_at = old.into()
        });
        mark(&fx, "01-r", "corrected", "a case was missing").unwrap();
        let m = public(&fx, "01-r").coordinator_mark.unwrap();
        assert_eq!(
            (m.mark.as_str(), m.reason.as_str()),
            ("corrected", "a case was missing")
        );
        assert_eq!(m.marked_at, old);
        assert!(!m.changed_at.is_empty());
        assert_eq!(fx.load("01-r").coordinator_mark, Some(m));
    }

    /// C3 ended between the two writes: the ledger has the mark, `run.json` has not.
    #[test]
    fn a_mark_only_the_ledger_has_is_read_from_there() {
        let fx = Fx::new("markledger");
        run(&fx, "01-r", "done");
        run(&fx, "02-r", "done");
        mark(&fx, "01-r", "redone", "wrong file").unwrap();
        let kept = fx.load("01-r").coordinator_mark;
        public_record(&fx, &fx.load("01-r"), "done", None);
        assert!(public(&fx, "01-r").coordinator_mark.is_none());

        let marks = LedgerMarks::read(&fx.repo, &fx.collab);
        let filled = |id: &str, f: &dyn Fn(&mut RunRecord)| {
            let mut rec = public(&fx, id);
            f(&mut rec);
            marks.fill(TASK, id, &mut rec);
            rec.coordinator_mark
        };
        assert_eq!(filled("01-r", &|_| {}), kept);
        assert_eq!(filled("02-r", &|_| {}), None);
        assert_eq!(
            filled("01-r", &|r| r.generation = "another".into()),
            None,
            "another run under the same id"
        );
        let own = CoordinatorMark {
            mark: "as_asked".into(),
            ..Default::default()
        };
        let has_own = filled("01-r", &|r| r.coordinator_mark = Some(own.clone()));
        assert_eq!(has_own, kept, "a replacement stopped before run.json");
        let pruned = LedgerMarks::default();
        let mut rec = public(&fx, "01-r");
        rec.coordinator_mark = Some(own.clone());
        pruned.fill(TASK, "01-r", &mut rec);
        assert_eq!(
            rec.coordinator_mark,
            Some(own),
            "a run the ledger does not know"
        );

        // `--record` counts it
        let count = |marks: &LedgerMarks| {
            crate::work::arena::aggregate_with_marks(&fx.collab, None, None, marks)
                .unwrap()
                .models[0]
                .marks
                .redone
        };
        assert_eq!(count(&marks), 1);
        assert_eq!(count(&LedgerMarks::default()), 0);
    }

    #[test]
    fn a_run_without_a_result_gets_no_mark() {
        let fx = Fx::new("marknone");
        for (i, status) in [
            "died",
            "timeout",
            "quota",
            "artifact_error",
            "running",
            "refused",
        ]
        .iter()
        .enumerate()
        {
            let id = format!("0{}-r", i + 1);
            run(&fx, &id, status);
            let why = mark(&fx, &id, "redone", "x").unwrap_err();
            assert!(why.contains("has no result"), "{status}: {why}");
            assert!(public(&fx, &id).coordinator_mark.is_none());
            assert!(fx.load(&id).coordinator_mark.is_none());
        }
        // a run.json that says `done` against the ledger does not help
        run(&fx, "09-r", "died");
        let root = public_record(&fx, &fx.load("09-r"), "done", None);
        assert!(mark(&fx, "09-r", "as_asked", "x")
            .unwrap_err()
            .contains("has no result (status 'died')"));
        drop(root);
        assert!(mark(&fx, "99-r", "as_asked", "x").is_err(), "no such run");
    }

    #[test]
    fn a_run_its_coordinator_still_works_on_is_not_marked() {
        let fx = Fx::new("marklive");
        run(&fx, "01-r", "done");
        let me = i64::from(std::process::id());
        fx.edit("01-r", |r| {
            r.owner_pid = Some(me);
            r.owner_start = crate::liveness::proc::process_start_iso(std::process::id()).unwrap();
        });
        let why = mark(&fx, "01-r", "as_asked", "x").unwrap_err();
        assert!(why.contains("has not ended yet"), "{why}");
        assert!(public(&fx, "01-r").coordinator_mark.is_none());
    }

    #[test]
    fn a_run_the_ledger_no_longer_knows_is_marked_in_run_json() {
        let fx = Fx::new("markpruned");
        let mut row = fx.row("01-r");
        row.outcome = "done".into();
        public_record(&fx, &row, "done", None);
        mark(&fx, "01-r", "as_asked", "fine").unwrap();
        assert_eq!(
            public(&fx, "01-r").coordinator_mark.unwrap().mark,
            "as_asked"
        );
    }

    #[test]
    fn the_step_and_the_reason_are_checked() {
        let fx = Fx::new("markargs");
        run(&fx, "01-r", "done");
        let long = "x".repeat(MAX_REASON_CHARS + 1);
        let key = format!("used ghp_{}", "a1B2c3D4e5F6".repeat(3));
        for (step, reason, says) in [
            ("great", "x", "invalid --mark"),
            ("as_asked", "  ", "needs --reason"),
            ("as_asked", "one\ntwo", "one line"),
            ("as_asked", long.as_str(), "at most 280"),
            ("as_asked", key.as_str(), "looks like a key"),
        ] {
            let why = mark(&fx, "01-r", step, reason).unwrap_err();
            assert!(why.contains(says), "{why}");
        }
        assert!(public(&fx, "01-r").coordinator_mark.is_none());
    }
}
