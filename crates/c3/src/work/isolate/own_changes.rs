//! (own-changes) `c3 work --apply --id <run> --own-changes <code>`: the coordinator says that the
//! changes in the live checkout which marked an isolated run `tampered` are its own.
//!
//! The guard itself is unchanged: `tampered` is never cleared, `--resume`, `--kick` and the quota
//! alarm keep refusing such a run, and `--apply` refuses it until the coordinator has confirmed the
//! list. The trusted ledger decides; `run.json` only mirrors the list and the confirmation for
//! `--status`. The ledger is written first, so a crash between the two leaves `run.json` behind it:
//! the next confirmation writes it anew from the ledger. A `run.json` that names a change the ledger
//! does not know is refused.
//!
//! A refusal of `--apply` names a code: the first 12 hex digits of a SHA-256 over the run id, the
//! generation and the sorted list ([`code_for`]). Only someone who was shown the list knows it, and
//! it dies when the list changes. With the code, a run whose `--check` was skipped or stopped because
//! of the change gets that check once, outside the repository lock, between two live snapshots; then
//! the run goes through every other check of `--apply` unchanged.

use super::*;
use crate::work::record::{CheckRecord, OwnChanges};

/// The length of a confirmation code in hex digits.
const CODE_LEN: usize = 12;

/// `paths` sorted, each once: the form the ledger keeps.
pub(crate) fn normalized(paths: &[String]) -> Vec<String> {
    let set: BTreeSet<&String> = paths.iter().collect();
    set.into_iter().cloned().collect()
}

/// Join `more` to `list` (both kept sorted, each path once).
pub(crate) fn merge_paths(list: &mut Vec<String>, more: &[String]) {
    let mut all = std::mem::take(list);
    all.extend(more.iter().cloned());
    *list = normalized(&all);
}

/// The code that stands for `paths` of run `run_id` in `generation`. Every part is length-prefixed,
/// so two different lists never give one text.
pub(crate) fn code_for(run_id: &str, generation: &str, paths: &[String]) -> String {
    let mut text: Vec<u8> = b"c3-own-changes-v1".to_vec();
    let mut part = |bytes: &[u8]| {
        text.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        text.extend_from_slice(bytes);
    };
    part(run_id.as_bytes());
    part(generation.as_bytes());
    let sorted = normalized(paths);
    part(&(sorted.len() as u64).to_be_bytes());
    for p in &sorted {
        part(p.as_bytes());
    }
    c3_core::sha256_hex(&text)[..CODE_LEN].to_string()
}

/// THE answer to "does tampering block `--apply` of this row": it was seen, and there is no
/// confirmation whose code is the code of the row's list as it is now.
pub(crate) fn tamper_blocks(row: &TrustedRunRecord) -> bool {
    if !row.tampered {
        return false;
    }
    let Some(own) = row.own_changes.as_ref() else {
        return true;
    };
    never_confirmable(row).is_some()
        || own.paths != row.tampered_paths
        || own.code != code_for(&row.run_id, &row.generation, &row.tampered_paths)
}

/// Why the changes recorded for `row` can never be confirmed as the coordinator's own (`None`: they
/// can be). The way by hand stays open for all of them.
pub(crate) fn never_confirmable(row: &TrustedRunRecord) -> Option<String> {
    if !row.isolated {
        return Some("the run did not work in a worktree of its own".into());
    }
    if row.tampered_paths.is_empty() {
        return Some(
            "the ledger keeps no list of what changed (the run was recorded by an earlier version of C3)"
                .into(),
        );
    }
    for p in &row.tampered_paths {
        let why = if p.starts_with("<snapshot-error:") {
            "a snapshot of the live checkout failed, so C3 does not know everything that changed"
        } else if p == "<incomplete-live-snapshot>" {
            "a snapshot of the live checkout was incomplete, so C3 does not know everything that changed"
        } else if p == "<unattributed-live-change>" {
            "the live checkout changed in a way C3 could not put down to a path"
        } else if p == ".git/hooks" || p.starts_with(".git/hooks/") {
            "git hooks changed (`.git/hooks`)"
        } else {
            continue;
        };
        return Some(why.into());
    }
    match row.outcome.as_str() {
        "done" => None,
        "check_failed" if row.check_stopped_by_tamper => None,
        "check_failed" => Some("its --check failed".into()),
        other => Some(format!("the run ended '{other}', not 'done'")),
    }
}

/// What `run.json` names and the ledger does not. A confirmation never goes against such a list. The
/// other way round is what a crash between the two writes leaves (`F05-1`, `F06-2`): the ledger's
/// list is the one that is shown, coded and confirmed, and `run.json` is written anew from it.
pub(crate) fn unknown_to_ledger(row: &TrustedRunRecord, rec: &RunRecord) -> Vec<String> {
    normalized(&rec.tampered_paths)
        .into_iter()
        .filter(|p| !row.tampered_paths.contains(p))
        .collect()
}

/// Whether `run.json` says nothing about the changes that the ledger does not say.
pub(crate) fn mirror_agrees(row: &TrustedRunRecord, rec: &RunRecord) -> bool {
    rec.tampered == row.tampered && unknown_to_ledger(row, rec).is_empty()
}

/// Whether the confirmation has to run the run's `--check` first: it has one, and it did not pass.
fn check_needed(row: &TrustedRunRecord) -> bool {
    !row.check_cmd.trim().is_empty() && row.check_passed != Some(true)
}

/// Whether the ledger lets `--apply` take the run (what `apply_eligible` is promoted to).
fn eligible(row: &TrustedRunRecord) -> bool {
    row.isolated
        && row.outcome == "done"
        && !tamper_blocks(row)
        && row.scope_violations.is_empty()
        && (row.check_cmd.trim().is_empty() || row.check_passed == Some(true))
}

/// The refusal of `--apply` for a run whose tampering blocks it: every path, those the worker changed
/// too marked, and - when the list can be confirmed - the full command with the code. `cli` is how
/// the command line names the task (`c3 work --task <t>`, with `--collab-dir` when not the default).
pub(crate) fn tampered_refusal(row: &TrustedRunRecord, rec: &RunRecord, cli: &str) -> String {
    let id = &row.run_id;
    let listed = if row.tampered_paths.is_empty() {
        &rec.tampered_paths
    } else {
        &row.tampered_paths
    };
    let shown = if listed.is_empty() {
        "working tree modified during worker execution".to_string()
    } else {
        listed
            .iter()
            .map(|p| {
                if row.verified_files.contains(p) {
                    format!("`{p}` [the worker changed it too]")
                } else {
                    format!("`{p}`")
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let head = format!("work run {id} detected live-tree tampering ({shown}); apply is blocked");
    let not_yours = never_confirmable(row).or_else(|| {
        (!mirror_agrees(row, rec)).then(|| {
            let unknown = unknown_to_ledger(row, rec);
            if unknown.is_empty() {
                "its run.json and the coordinator's ledger do not agree that the live checkout changed"
                    .into()
            } else {
                format!(
                    "its run.json differs from the coordinator's ledger, which does not know `{}`",
                    unknown.join("`, `")
                )
            }
        })
    });
    if let Some(why) = not_yours {
        return format!(
            "{head}. C3 cannot take these changes as your own: {why}. So {TAMPERED_ADVICE}"
        );
    }
    let code = code_for(id, &row.generation, &row.tampered_paths);
    let check = if check_needed(row) {
        format!(
            " C3 first runs the run's check `{}` once in its worktree.",
            row.check_cmd
        )
    } else {
        String::new()
    };
    let conflict = if listed.iter().any(|p| row.verified_files.contains(p)) {
        " A path marked as changed by the worker too stays a conflict: --apply writes nothing then."
    } else {
        ""
    };
    // `c3 branches --set` writes `.git/config`, so it stays confirmable; but git can be told there to
    // run programs (`core.hooksPath`, `core.fsmonitor`, filters), which a path alone does not show.
    let config = if listed
        .iter()
        .any(|p| p == ".git/config" || p == ".git/wt-admin/config" || p.starts_with(".git/info"))
    {
        " Git's own settings are among them and can make git run programs: read `git config --local --list` and .git/info before you confirm."
    } else {
        ""
    };
    format!(
        "{head}. If EVERY path named is a change of your own (an edit, a commit, a fetch or a branch change while the worker ran), apply the run with\n  {cli} --id {id} --apply --own-changes {code}\nThe run then goes through all other checks of --apply.{config}{check}{conflict} Otherwise, or to do it by hand: {TAMPERED_ADVICE}"
    )
}

/// What a confirmation found under the locks before it ran anything.
enum Admitted {
    /// The confirmation is recorded: `--apply` may go on.
    Confirmed,
    /// The run's check has to pass first; the row as it was when that was decided.
    NeedsCheck(Box<TrustedRunRecord>),
}

/// The output of the check run for a confirmation, and what changed in the live checkout meanwhile.
struct CheckRan {
    passed: bool,
    exit_code: Option<i32>,
    duration_ms: u64,
    output: String,
    hits: Vec<String>,
}

/// One run's state as read under the repository lock and the task's admission lock.
struct Locked<'a> {
    repo_root: &'a Path,
    collab_root: &'a Path,
    task: &'a str,
    run_id: &'a str,
    rec_root: Root,
    rec: RunRecord,
    row: TrustedRunRecord,
}

impl Locked<'_> {
    /// Change the ledger row of this run and generation (the ledger is read again under the held
    /// lock), and return the row as written.
    fn edit_row(
        &mut self,
        f: impl FnOnce(&mut TrustedRunRecord),
    ) -> Result<TrustedRunRecord, String> {
        let (_, ledger_path) = repo_ledger_paths(self.repo_root)?;
        let mut ledger = read_trusted_ledger(&ledger_path)?;
        let cid = collab_identity(self.repo_root, self.collab_root);
        let generation = self.row.generation.clone();
        let row = ledger
            .runs
            .iter_mut()
            .find(|r| row_is(r, &cid, self.task, self.run_id, &generation))
            .ok_or_else(|| {
                format!(
                    "trusted run record missing for {}/{} while recording own changes",
                    self.task, self.run_id
                )
            })?;
        f(row);
        let written = row.clone();
        write_trusted_ledger(&ledger_path, &ledger)?;
        self.row = written.clone();
        Ok(written)
    }

    /// Bring `run.json` in line with the row (after the ledger was written). A check the ledger knows
    /// as passed and `run.json` does not - C3 ended between the two writes of [`settle`] - is put
    /// down there too, else `--apply` would refuse the run for good (`F06-2`).
    fn mirror(&mut self, f: impl FnOnce(&mut RunRecord)) -> Result<(), String> {
        self.rec.tampered = self.row.tampered;
        self.rec.tampered_paths = self.row.tampered_paths.clone();
        self.rec.own_changes = self.row.own_changes.clone();
        f(&mut self.rec);
        let (row, rec) = (&self.row, &mut self.rec);
        let check_known = rec
            .check
            .as_ref()
            .is_some_and(|c| c.passed && c.command == row.check_cmd);
        if row.outcome == "done"
            && row.check_passed == Some(true)
            && !row.check_cmd.trim().is_empty()
            && !check_known
        {
            rec.status = "done".to_string();
            rec.check = Some(CheckRecord {
                command: row.check_cmd.clone(),
                baseline_red: row.baseline_red,
                passed: true,
                // the only exit code of a check that passed
                exit_code: Some(0),
                self_fix_attempts: rec.check.as_ref().map_or(0, |c| c.self_fix_attempts),
                log_path: "check.log".to_string(),
                ..Default::default()
            });
            if let Some(a) = rec.arena.as_mut() {
                a.check_passed = Some(true);
            }
        }
        write_record_in(self.rec_root.dir(), self.rec_root.path(), &self.rec)
    }

    /// Promote `apply_eligible` once `run.json` is written (`F14-14`).
    fn promote(&mut self) -> Result<(), String> {
        self.edit_row(|r| r.apply_eligible = eligible(r))
            .map(|_| ())
    }
}

/// Read run `run_id` of `task` under the repository lock, then the admission lock (the order every
/// mutation keeps), verify `run.json` against the ledger, and hand both to `f`.
fn with_run_locked<T>(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    f: impl FnOnce(&mut Locked<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let work_root = open_contained_work_root(repo_root, collab_root, task)?;
    let rec_root = work_root
        .open_child_root(Path::new(run_id), false)
        .map_err(|e| format!("refusing unsafe work record `{run_id}`: {}", e.why))?;
    let _adm = admission_lock_in(&work_root)?;
    let rec = read_record_for_root(&rec_root, task, run_id)?
        .ok_or_else(|| format!("no work record in {}", rec_root.path().display()))?;
    let row = load_trusted_run(repo_root, collab_root, task, run_id)?;
    verify_rec_matches_trusted(&rec, &row, task, run_id, "--apply --own-changes")?;
    ensure_no_conflicting_live_runs_for_mutation(
        repo_root,
        collab_root,
        task,
        &work_root,
        run_id,
        &row.verified_files,
        "--apply",
    )?;
    f(&mut Locked {
        repo_root,
        collab_root,
        task,
        run_id,
        rec_root,
        rec,
        row,
    })
}

/// Everything that refuses a confirmation without running anything. `Err` changes nothing.
fn refuse_unless_confirmable(l: &Locked<'_>, code: &str, cli: &str) -> Result<(), String> {
    let (row, rec, id) = (&l.row, &l.rec, l.run_id);
    if !row.isolated {
        return Err(format!(
            "work run {id} was not started with --isolate; --own-changes is for isolated runs - nothing was done"
        ));
    }
    if !row.tampered && !rec.tampered {
        return Err(format!(
            "work run {id} recorded no change in the live checkout; leave out --own-changes - nothing was done"
        ));
    }
    if !row.tampered {
        return Err(format!(
            "work run {id}: its run.json says the live checkout changed while it worked, the coordinator's ledger does not; nothing was done"
        ));
    }
    if matches!(
        rec.apply_state.as_str(),
        "applied" | "reverted" | "discarded"
    ) || row.lifecycle != "active"
        || row.tx_plan.is_some()
    {
        return Err(format!(
            "work run {id} is not waiting for --apply (apply_state '{}', lifecycle '{}'); nothing was done",
            rec.apply_state, row.lifecycle
        ));
    }
    if never_confirmable(row).is_some() || !mirror_agrees(row, rec) {
        return Err(format!(
            "{}\nNothing was done.",
            tampered_refusal(row, rec, cli)
        ));
    }
    if code != code_for(id, &row.generation, &row.tampered_paths) {
        return Err(format!(
            "`{code}` is not the code of the changes listed for work run {id} now; nothing was done.\n{}",
            tampered_refusal(row, rec, cli)
        ));
    }
    Ok(())
}

/// Record the confirmation: the ledger first, then `run.json`, then the eligibility.
fn record_confirmation(l: &mut Locked<'_>, code: &str) -> Result<(), String> {
    let now = crate::work::iso_now();
    l.edit_row(|r| {
        r.own_changes = Some(OwnChanges {
            code: code.to_string(),
            paths: r.tampered_paths.clone(),
            confirmed_at: now,
        });
    })?;
    l.mirror(|_| {})?;
    l.promote()
}

/// The run's check, once, in its verified worktree, without a self-fix, between two snapshots of the
/// live checkout. Called WITHOUT the repository lock.
fn run_check_once(
    repo_root: &Path,
    collab_root: &Path,
    row: &TrustedRunRecord,
) -> Result<CheckRan, String> {
    let id = &row.run_id;
    let wt_path = PathBuf::from(&row.worktree_path);
    let worktree = validate_worker_worktree_dir_for_run(repo_root, row, &wt_path)?;
    let work_root = open_contained_work_root(repo_root, collab_root, &row.task)?;
    let before = capture_live_snapshot(repo_root, collab_root).map_err(|why| {
        format!("work run {id}: the live checkout could not be read before the check ({why}); nothing was done")
    })?;
    let (passed, exit_code, duration_ms, output) =
        crate::work::run_check_cmd(&row.check_cmd, &wt_path, Some(&worktree.root));
    let hits = match capture_live_snapshot(repo_root, collab_root) {
        Ok(after) => detect_live_tamper(
            work_root.path(),
            collab_root,
            repo_root,
            &before,
            &after,
            &row.task,
            id,
            &row.started,
            &row.scope,
        ),
        Err(why) => vec![format!("<snapshot-error:{why}>")],
    };
    Ok(CheckRan {
        passed,
        exit_code,
        duration_ms,
        output,
        hits,
    })
}

/// Back under the locks after the check: the row must still be the one the check was run for (same
/// generation, list, outcome and check state, nothing applied or discarded meanwhile). Then the result:
/// a change during the check joins the list and kills the code; a failed check makes the run
/// `check_failed`; a passed one is recorded with the confirmation.
fn settle(
    l: &mut Locked<'_>,
    before: &TrustedRunRecord,
    ran: CheckRan,
    code: &str,
    cli: &str,
) -> Result<(), String> {
    let id = l.run_id.to_string();
    let changed_meanwhile = l.row.generation != before.generation
        || l.row.tampered_paths != before.tampered_paths
        || l.row.outcome != before.outcome
        || l.row.check_passed != before.check_passed
        || l.row.own_changes != before.own_changes
        || l.row.worktree_path != before.worktree_path
        || l.row.check_cmd != before.check_cmd
        || l.row.scope != before.scope
        || l.row.verified_files != before.verified_files
        || l.row.verified_fingerprints != before.verified_fingerprints;
    if changed_meanwhile {
        return Err(format!(
            "work run {id} changed in the coordinator's ledger while its check ran; nothing was applied. Ask --apply --id {id} again."
        ));
    }
    refuse_unless_confirmable(l, code, cli)?;
    crate::work::write_contained_file(&l.rec_root, "check.log", ran.output.as_bytes())?;
    let (check_cmd, baseline_red) = (l.row.check_cmd.clone(), l.row.baseline_red);
    let check = |passed: bool, stop: &str, rec: &RunRecord| CheckRecord {
        command: check_cmd.clone(),
        baseline_red,
        passed,
        exit_code: ran.exit_code,
        duration_ms: ran.duration_ms,
        self_fix_attempts: rec.check.as_ref().map(|c| c.self_fix_attempts).unwrap_or(0),
        stop_reason: stop.to_string(),
        log_path: "check.log".to_string(),
        weakened_tests: false,
    };
    let failed = |r: &mut TrustedRunRecord| {
        r.outcome = "check_failed".to_string();
        r.check_passed = Some(false);
        r.check_stopped_by_tamper = false;
        r.apply_eligible = false;
    };
    let failed_rec = |rec: &mut RunRecord, c: CheckRecord| {
        rec.status = "check_failed".to_string();
        rec.check = Some(c);
        if let Some(a) = rec.arena.as_mut() {
            a.check_passed = Some(false);
        }
    };
    if !ran.hits.is_empty() {
        // Also a snapshot that failed stays on the list for good, although the next one may succeed:
        // the check runs what the worker wrote, and the next attempt would start from a checkout that
        // may hold what this one let through unseen (`F05-3`, not changed).
        let passed = ran.passed;
        l.edit_row(|r| {
            merge_paths(&mut r.tampered_paths, &ran.hits);
            r.apply_eligible = false;
            if !passed {
                failed(r);
            }
        })?;
        let c = check(
            false,
            if passed { "tampered" } else { "check_failed" },
            &l.rec,
        );
        l.mirror(|rec| {
            if !passed {
                failed_rec(rec, c);
            }
        })?;
        return Err(format!(
            "the live checkout changed while the check ran ({}); nothing was applied, and the code given before no longer works.\n{}",
            ran.hits.join(", "),
            tampered_refusal(&l.row, &l.rec, cli)
        ));
    }
    if !ran.passed {
        l.edit_row(failed)?;
        let c = check(false, "check_failed", &l.rec);
        l.mirror(|rec| failed_rec(rec, c))?;
        return Err(format!(
            "the check `{check_cmd}` failed in the worktree of work run {id} (exit {}; {}); the run is check_failed and nothing was applied",
            ran.exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "none".into()),
            l.rec_root.path().join("check.log").display()
        ));
    }
    let now = crate::work::iso_now();
    l.edit_row(|r| {
        r.outcome = "done".to_string();
        r.check_passed = Some(true);
        r.check_stopped_by_tamper = false;
        r.own_changes = Some(OwnChanges {
            code: code.to_string(),
            paths: r.tampered_paths.clone(),
            confirmed_at: now,
        });
    })?;
    let c = check(true, "", &l.rec);
    l.mirror(|rec| {
        rec.status = "done".to_string();
        rec.check = Some(c);
        if let Some(a) = rec.arena.as_mut() {
            a.check_passed = Some(true);
        }
    })?;
    l.promote()
}

/// `--apply --own-changes <code>` up to the point where the ordinary `--apply` takes over: refuse,
/// or run the check, or record the confirmation. `Ok` means the ledger holds a confirmation of the
/// list as it is now and `apply_eligible` says what every other rule of the ledger says.
pub(crate) fn confirm(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    code: &str,
    cli: &str,
) -> Result<(), String> {
    let code = code.trim().to_ascii_lowercase();
    let admitted = with_run_locked(repo_root, collab_root, task, run_id, |l| {
        refuse_unless_confirmable(l, &code, cli)?;
        if check_needed(&l.row) {
            return Ok(Admitted::NeedsCheck(Box::new(l.row.clone())));
        }
        record_confirmation(l, &code)?;
        Ok(Admitted::Confirmed)
    })?;
    let Admitted::NeedsCheck(before) = admitted else {
        return Ok(());
    };
    contain::race_point("work-own-changes-before-check");
    let ran = run_check_once(repo_root, collab_root, &before)?;
    contain::race_point("work-own-changes-after-check");
    with_run_locked(repo_root, collab_root, task, run_id, |l| {
        settle(l, &before, ran, &code, cli)
    })
}
