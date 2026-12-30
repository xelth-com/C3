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
//! generation, how often changes were seen and the sorted list ([`code_for`]). Only someone who was
//! shown the list knows it, and it dies with every change seen later, also of a path that is listed
//! already. With the code, a run whose `--check` was skipped or stopped because of the change gets
//! that check once, outside the repository lock, between two live snapshots; then the run goes
//! through every other check of `--apply` unchanged.
//!
//! The check counts only for the files C3 verified when the worker ended: they are compared before
//! and after it. It is reserved in the ledger first ([`OwnCheck`]): from then on the run counts as
//! busy, so no second confirmation, no discard and no overlapping worker of the task comes between.
//! Whoever reserved it holds a file lock until the end, which the system takes back when that C3
//! dies. What the check did is in the ledger before anything else is written. A reservation that
//! nobody holds any more says that nobody compared the checkout after that check: the run can be
//! confirmed only while the checkout is still as it was before it.

use super::*;
use crate::work::record::{CheckRecord, OwnChanges};

/// The length of a confirmation code in hex digits.
const CODE_LEN: usize = 12;

/// On the list when a confirmation's check was interrupted and the checkout is no longer as it was
/// before that check.
const INTERRUPTED_CHECK: &str = "<interrupted-check>";

/// A confirmation's check that was reserved and is not settled yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnCheck {
    /// The C3 that reserved it, for messages only: whether it still does is told by its lock
    /// ([`check_runs`]).
    #[serde(default)]
    pub owner_pid: i64,
    #[serde(default)]
    pub started: String,
    /// The live checkout right before the check ([`live_digest`]). Empty: no check was started yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub live_digest: String,
}

/// The lock file of the check of the run `generation`: beside the ledger it belongs to. Nobody stores
/// this path: whoever reads a ledger finds the locks of that ledger, however the folder was named to
/// the C3 that holds them (`F15-1` of release-0.2.22).
pub(crate) fn check_lock_path(ledger_path: &Path, generation: &str) -> PathBuf {
    ledger_path.with_extension(format!("{generation}.check.lock"))
}

/// What the run is busy with while the C3 that reserved its check still holds the lock, in the words
/// of every refusal about it. What cannot be told counts as held. Askers take a shared lock for that
/// moment, so they never see one another; reading is enough for it, also where the asker may not
/// write (`F11-1`).
pub(crate) fn check_runs(ledger_path: &Path, row: &TrustedRunRecord) -> Option<String> {
    let c = row.own_check.as_ref()?;
    let lock = check_lock_path(ledger_path, &row.generation);
    let held = match std::fs::File::open(&lock) {
        Ok(file) => file.try_lock_shared().is_err(),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    };
    held.then(|| {
        format!(
            "its check runs for --own-changes (pid {}, since {}; it holds {})",
            c.owner_pid,
            c.started,
            lock.display()
        )
    })
}

/// The lock of a reservation, held. It ends with this process, whatever happens to it.
pub(super) struct CheckHold {
    file: std::fs::File,
    path: PathBuf,
}

/// A check that was cut off left its lock file, and the run is discarded: remove it (under the
/// repository lock, when nobody holds it).
pub(crate) fn forget_check_lock(repo_root: &Path, row: &TrustedRunRecord) {
    if row.own_check.is_some() {
        if let Ok(hold) = CheckHold::take(repo_root, &row.generation) {
            hold.release();
        }
    }
}

impl CheckHold {
    /// Take the lock of the run `generation` (under the repository lock). An asker may hold it for a
    /// moment ([`check_runs`]). A leftover is opened for reading only, which is enough to lock it, so
    /// one that may not be written is taken over like any other (`F15-4`).
    pub(super) fn take(repo_root: &Path, generation: &str) -> Result<CheckHold, String> {
        let (_, ledger_path) = repo_ledger_paths(repo_root)?;
        let path = check_lock_path(&ledger_path, generation);
        let file = match std::fs::File::open(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path),
            opened => opened,
        }
        .map_err(|e| format!("could not open {}: {e}", path.display()))?;
        for _ in 0..80 {
            match file.try_lock() {
                Ok(()) => return Ok(CheckHold { file, path }),
                Err(std::fs::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(e) => return Err(format!("could not lock {}: {e}", path.display())),
            }
        }
        Err(format!(
            "{} is held by another process; nothing was done",
            path.display()
        ))
    }

    /// Let it go and remove the file (under the repository lock, so nobody takes it meanwhile).
    fn release(self) {
        let CheckHold { file, path } = self;
        drop(file);
        let _ = std::fs::remove_file(path);
    }
}

/// SHA-256 over `parts`, each length-prefixed, so two different lists of parts never give one text.
fn digest_of<'a>(tag: &str, parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut text: Vec<u8> = tag.as_bytes().to_vec();
    for bytes in parts {
        text.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        text.extend_from_slice(bytes);
    }
    c3_core::sha256_hex(&text)
}

/// Everything [`detect_live_tamper`] compares, as one digest.
fn live_digest(snap: &WorkerLiveSnapshot) -> String {
    let mut parts: Vec<Vec<u8>> = vec![
        snap.tree.base_commit.clone().into_bytes(),
        snap.tree.content_sha256.clone().into_bytes(),
        snap.git_admin.len().to_string().into_bytes(),
    ];
    for (k, v) in &snap.git_admin {
        parts.push(k.clone().into_bytes());
        parts.push(v.clone().into_bytes());
    }
    for (k, v) in &snap.live_modes {
        parts.push(k.clone().into_bytes());
        parts.push(v.to_string().into_bytes());
    }
    digest_of("c3-live-checkout-v1", parts.iter().map(|p| p.as_slice()))
}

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

/// Put what was seen in the live checkout on the row's list. Every such sighting counts, also one of
/// paths that are listed already: a code given before is dead then.
pub(crate) fn note_changes(row: &mut TrustedRunRecord, seen: &[String]) {
    row.tampered = true;
    row.tamper_sightings = row.tamper_sightings.saturating_add(1);
    merge_paths(&mut row.tampered_paths, seen);
}

/// The code that stands for the changes recorded for `row` as they are now.
pub(crate) fn code_for(row: &TrustedRunRecord) -> String {
    let sightings = row.tamper_sightings.to_string();
    let sorted = normalized(&row.tampered_paths);
    let parts = [
        row.run_id.as_bytes(),
        row.generation.as_bytes(),
        sightings.as_bytes(),
    ];
    digest_of(
        "c3-own-changes-v1",
        parts.into_iter().chain(sorted.iter().map(|p| p.as_bytes())),
    )[..CODE_LEN]
        .to_string()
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
    never_confirmable(row).is_some() || own.paths != row.tampered_paths || own.code != code_for(row)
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
        } else if p == INTERRUPTED_CHECK {
            "the check of an earlier confirmation was interrupted and the live checkout is not as it was before it, so C3 does not know what that check changed"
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

/// Whether the run waits for its `--apply`.
fn waits_for_apply(row: &TrustedRunRecord, rec: &RunRecord) -> bool {
    row.lifecycle == "active"
        && row.tx_plan.is_none()
        && !matches!(
            rec.apply_state.as_str(),
            "applied" | "reverted" | "discarded"
        )
}

/// Whether `run.json` knows the run's check as passed.
fn check_known(row: &TrustedRunRecord, rec: &RunRecord) -> bool {
    rec.check
        .as_ref()
        .is_some_and(|c| c.passed && c.command == row.check_cmd)
}

/// Whether C3 ended while it wrote a confirmation down: the ledger holds it and the run passed, but
/// `apply_eligible` or `run.json` does not say so yet (`F02-2` of release-0.2.22). Giving the code once
/// more finishes that.
pub(crate) fn confirmation_unfinished(row: &TrustedRunRecord, rec: &RunRecord) -> bool {
    row.tampered
        && eligible(row)
        && waits_for_apply(row, rec)
        && (!row.apply_eligible
            || rec.own_changes != row.own_changes
            || rec.status != row.outcome
            || (!row.check_cmd.trim().is_empty() && !check_known(row, rec)))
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
        let unknown = unknown_to_ledger(row, rec);
        (!unknown.is_empty()).then(|| {
            format!(
                "its run.json differs from the coordinator's ledger, which does not know `{}`",
                unknown.join("`, `")
            )
        })
    });
    if let Some(why) = not_yours {
        return format!(
            "{head}. C3 cannot take these changes as your own: {why}. So {TAMPERED_ADVICE}"
        );
    }
    let code = code_for(row);
    if confirmation_unfinished(row, rec) {
        return format!(
            "{head}. You confirmed these changes as your own, but C3 ended before it had written that down everywhere. The same command finishes it and applies the run:\n  {cli} --id {id} --apply --own-changes {code}"
        );
    }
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
    /// The run's check has to pass first, and is reserved.
    NeedsCheck(Box<Reserved>),
}

/// A reserved check: the row with the reservation in it, and its lock.
struct Reserved {
    row: TrustedRunRecord,
    hold: CheckHold,
}

/// What has to be known before a confirmation's check may start.
struct Prepared {
    worktree: VerifiedWorktree,
    live: WorkerLiveSnapshot,
    live_digest: String,
}

/// The output of the check run for a confirmation, and what changed meanwhile: in the live checkout,
/// and in the worker's files (`drift`: the check says nothing about what the worker wrote then).
#[derive(Default)]
pub(super) struct CheckRan {
    pub(super) passed: bool,
    exit_code: Option<i32>,
    duration_ms: u64,
    output: String,
    hits: Vec<String>,
    drift: Option<String>,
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

/// Change the ledger row of one run and generation (under the repository lock), and return it as
/// written. `None`: the ledger has no such row; `Err`: it could not be read or written.
fn edit_ledger_row(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    f: impl FnOnce(&mut TrustedRunRecord),
) -> Result<Option<TrustedRunRecord>, String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let Some(row) = ledger
        .runs
        .iter_mut()
        .find(|r| row_is(r, &cid, task, run_id, generation))
    else {
        return Ok(None);
    };
    f(row);
    let written = row.clone();
    write_trusted_ledger(&ledger_path, &ledger)?;
    Ok(Some(written))
}

impl Locked<'_> {
    /// [`edit_ledger_row`] of this run.
    fn edit_row(&mut self, f: impl FnOnce(&mut TrustedRunRecord)) -> Result<(), String> {
        self.row = edit_ledger_row(
            self.repo_root,
            self.collab_root,
            self.task,
            self.run_id,
            &self.row.generation,
            f,
        )?
        .ok_or_else(|| changed_meanwhile(self.run_id))?;
        Ok(())
    }

    /// Bring `run.json` in line with the row (after the ledger was written), also where C3 ended
    /// between the two writes: the list, the confirmation, the end of the run (`F02-3`, `F03-4` of
    /// release-0.2.22: the last write of a run may be the one that is missing) and a check the ledger
    /// knows as passed - without it `--apply` would refuse the run for good (`F06-2`).
    fn mirror(&mut self, f: impl FnOnce(&mut RunRecord)) -> Result<(), String> {
        let (row, rec) = (&self.row, &mut self.rec);
        rec.tampered = row.tampered;
        rec.tampered_paths = row.tampered_paths.clone();
        rec.own_changes = row.own_changes.clone();
        if rec.status != row.outcome {
            // it may still say that the worker runs, or the `died` a reader made of that
            rec.status = row.outcome.clone();
            rec.files_changed = row.verified_files.clone();
            rec.worker_end_fingerprints = row.verified_fingerprints.clone();
            rec.scope_violations = row.scope_violations.clone();
            if !row.ended.is_empty() {
                rec.ended = Some(row.ended.clone());
            }
            rec.ended.get_or_insert_with(crate::work::iso_now);
            rec.death = None;
            rec.error.clear();
        }
        f(rec);
        if row.outcome == "done"
            && row.check_passed == Some(true)
            && !row.check_cmd.trim().is_empty()
            && !check_known(row, rec)
        {
            rec.check = row.check.clone().filter(|c| c.passed).or(Some(CheckRecord {
                command: row.check_cmd.clone(),
                baseline_red: row.baseline_red,
                passed: true,
                // the only exit code of a check that passed
                exit_code: Some(0),
                self_fix_attempts: rec.check.as_ref().map_or(0, |c| c.self_fix_attempts),
                // (no `log_path`: nobody knows whether check.log was written)
                ..Default::default()
            }));
            if let Some(a) = rec.arena.as_mut() {
                a.check_passed = Some(true);
            }
        }
        write_own_record_in(
            self.rec_root.dir(),
            self.rec_root.path(),
            &self.rec,
            &self.row.generation,
        )
    }

    /// Promote `apply_eligible` once `run.json` is written (`F14-14`).
    fn promote(&mut self) -> Result<(), String> {
        self.edit_row(|r| r.apply_eligible = eligible(r))
    }
}

/// Finish the record of an isolated run whose coordinator ended between the ledger's `done` and the
/// last two writes, `run.json` and the eligibility, without which `--apply` refuses it for good.
/// `Ok(false)`: the run is not such a one, and nothing was changed.
pub(crate) fn complete_finished_run(
    repo_lock: &RepoMutationLock,
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
) -> Result<bool, String> {
    let row = find_trusted_run(repo_root, collab_root, task, run_id)?;
    let Some(row) = row.filter(|r| {
        eligible(r) && !r.apply_eligible && r.lifecycle == "active" && r.tx_plan.is_none()
    }) else {
        return Ok(false);
    };
    if let Some(pid) = row
        .owner_pid
        .filter(|pid| is_owner_alive(*pid, &row.owner_start))
    {
        return Err(format!(
            "work run {run_id} is not interrupted: its coordinator, pid {pid}, is still running"
        ));
    }
    with_run_open(repo_lock, repo_root, collab_root, task, run_id, |l, _| {
        l.mirror(|_| {})?;
        l.promote()
    })
    .map_err(String::from)
    .and_then(|done| done)
    .map(|()| true)
}

/// Why [`with_run_open`] could not hand out the run.
enum NotOpen {
    /// The task's admission lock or the ledger, for whatever reason: nothing of the run was read, so
    /// nothing is known against it, and another try may work (`F15-3`, `F20-2` of release-0.2.22).
    Access(String),
    /// The run's own record cannot be read, or is not the one the ledger knows.
    Record(String),
}

impl From<NotOpen> for String {
    fn from(e: NotOpen) -> String {
        match e {
            NotOpen::Access(why) | NotOpen::Record(why) => why,
        }
    }
}

/// Read run `run_id` of `task` under the held repository lock, then the admission lock (the order
/// every mutation keeps), verify `run.json` against the ledger, and hand both to `f`.
fn with_run_open<T>(
    _repo_lock: &RepoMutationLock,
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    f: impl FnOnce(&mut Locked<'_>, &Root) -> T,
) -> Result<T, NotOpen> {
    let work_root =
        open_contained_work_root(repo_root, collab_root, task).map_err(NotOpen::Record)?;
    let rec_root = work_root
        .open_child_root(Path::new(run_id), false)
        .map_err(|e| {
            NotOpen::Record(format!("refusing unsafe work record `{run_id}`: {}", e.why))
        })?;
    let _adm = admission_lock_in(&work_root).map_err(NotOpen::Access)?;
    let row = load_trusted_run(repo_root, collab_root, task, run_id).map_err(NotOpen::Access)?;
    let rec = read_record_for_root(&rec_root, task, run_id)
        .and_then(|rec| {
            rec.ok_or_else(|| format!("no work record in {}", rec_root.path().display()))
        })
        .map_err(NotOpen::Record)?;
    verify_rec_matches_trusted(&rec, &row, task, run_id, "--apply --own-changes")
        .map_err(NotOpen::Record)?;
    Ok(f(
        &mut Locked {
            repo_root,
            collab_root,
            task,
            run_id,
            rec_root,
            rec,
            row,
        },
        &work_root,
    ))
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
    if !waits_for_apply(row, rec) {
        return Err(format!(
            "work run {id} is not waiting for --apply (apply_state '{}', lifecycle '{}'); nothing was done",
            rec.apply_state, row.lifecycle
        ));
    }
    // the coordinator writes the ledger first and run.json a moment later
    if crate::work::record::is_pending(&rec.status)
        && row
            .owner_pid
            .is_some_and(|pid| is_owner_alive(pid, &row.owner_start))
    {
        return Err(format!(
            "work run {id}: its coordinator is still writing down how it ended; nothing was done. Ask again in a moment."
        ));
    }
    if never_confirmable(row).is_some() || !unknown_to_ledger(row, rec).is_empty() {
        return Err(format!(
            "{}\nNothing was done.",
            tampered_refusal(row, rec, cli)
        ));
    }
    if code != code_for(row) {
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

/// Whether the retained worktree still holds exactly the files C3 verified when the worker ended:
/// the same set, the same content and mode. `Err` names what differs.
fn holds_verified_output(
    repo_root: &Path,
    collab_root: &Path,
    row: &TrustedRunRecord,
    wt_root: &Root,
) -> Result<(), String> {
    let (changed, _, fingerprints) = compute_isolated_changed(
        wt_root,
        Path::new(&row.worktree_path),
        &row.base_head,
        &row.overlay_hashes,
        &row.overlay_fingerprints,
        &row.left_by_check,
        collab_root,
        repo_root,
    )?;
    let changed: BTreeSet<&String> = changed.iter().collect();
    let verified: BTreeSet<&String> = row.verified_files.iter().collect();
    let differs: Vec<&str> = changed
        .union(&verified)
        .filter(|p| {
            !(changed.contains(*p) && verified.contains(*p))
                || fingerprints.get(**p) != row.verified_fingerprints.get(**p)
        })
        .map(|p| p.as_str())
        .collect();
    if differs.is_empty() {
        return Ok(());
    }
    Err(format!(
        "`{}` in its worktree {} is not what C3 verified when the worker ended",
        differs.join("`, `"),
        row.worktree_path
    ))
}

/// What the check needs, read by its holder WITHOUT the repository lock: the verified worktree with the verified
/// files in it, and the live checkout as it is. `Err` changes nothing.
fn prepare_check(
    repo_root: &Path,
    collab_root: &Path,
    row: &TrustedRunRecord,
) -> Result<Prepared, String> {
    let id = &row.run_id;
    let worktree =
        validate_worker_worktree_dir_for_run(repo_root, row, Path::new(&row.worktree_path))?;
    holds_verified_output(repo_root, collab_root, row, &worktree.root).map_err(|why| {
        format!("work run {id}: {why}; its check was not run and nothing was done")
    })?;
    let unseen = match row.unseen_before.as_ref() {
        Some(before) => before.changes(&worktree.root, &row.verified_files)?.0,
        None => Vec::new(),
    };
    if !unseen.is_empty() {
        return Err(format!(
            "work run {id}: git does not report everything that is different in its worktree ({}), so its check would prove nothing; nothing was done",
            unseen.join(", ")
        ));
    }
    let live = capture_live_snapshot(repo_root, collab_root).map_err(|why| {
        format!("work run {id}: the live checkout could not be read before the check ({why}); nothing was done")
    })?;
    Ok(Prepared {
        worktree,
        live_digest: live_digest(&live),
        live,
    })
}

/// Whether `now` is the row a decision was made for; the reservation of the check aside.
fn same_run_state(now: &TrustedRunRecord, then: &TrustedRunRecord) -> bool {
    now.generation == then.generation
        && now.tampered_paths == then.tampered_paths
        && now.tamper_sightings == then.tamper_sightings
        && now.outcome == then.outcome
        && now.lifecycle == then.lifecycle
        && now.check_passed == then.check_passed
        && now.own_changes == then.own_changes
        && now.worktree_path == then.worktree_path
        && now.check_cmd == then.check_cmd
        && now.scope == then.scope
        && now.verified_files == then.verified_files
        && now.verified_fingerprints == then.verified_fingerprints
}

fn changed_meanwhile(id: &str) -> String {
    format!(
        "work run {id} changed in the coordinator's ledger meanwhile; nothing was applied. Ask --apply --id {id} again."
    )
}

/// Reserve the check (under the locks, after every refusal): the lock first, then the ledger. A
/// reservation that nobody holds any more is taken over with its digest - until the checkout was
/// compared with it ([`arm_check`]), it still says what it said.
fn reserve_check(l: &mut Locked<'_>) -> Result<Reserved, String> {
    let hold = CheckHold::take(l.repo_root, &l.row.generation)?;
    let left = l.row.own_check.take();
    let mine = OwnCheck {
        owner_pid: i64::from(std::process::id()),
        started: crate::work::iso_now(),
        live_digest: left.map(|c| c.live_digest).unwrap_or_default(),
    };
    l.edit_row(|r| r.own_check = Some(mine))?;
    Ok(Reserved {
        row: l.row.clone(),
        hold,
    })
}

/// The last step before the check starts, under the repository lock: the checkout as it is now goes
/// into the reservation. When that was taken over from a C3 that ended during its check and the
/// checkout is another one by now, what that check changed is unknown for good.
fn arm_check(
    repo_root: &Path,
    collab_root: &Path,
    reserved: &mut Reserved,
    prepared: &Prepared,
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let was = reserved.row.clone();
    let cut_off = was
        .own_check
        .as_ref()
        .is_some_and(|c| !c.live_digest.is_empty() && c.live_digest != prepared.live_digest);
    let mut ours = false;
    let now = edit_ledger_row(
        repo_root,
        collab_root,
        &was.task,
        &was.run_id,
        &was.generation,
        |r| {
            ours = r.own_check == was.own_check && same_run_state(r, &was);
            if !ours {
                return;
            }
            if cut_off {
                r.own_check = None;
                r.apply_eligible = false;
                note_changes(r, &[INTERRUPTED_CHECK.to_string()]);
            } else if let Some(c) = r.own_check.as_mut() {
                c.live_digest = prepared.live_digest.clone();
            }
        },
    )?;
    match now {
        Some(now) if ours => {
            reserved.row = now;
            Ok(())
        }
        _ => Err(changed_meanwhile(&was.run_id)),
    }
}

/// The run's check, once, in its verified worktree, without a self-fix, between two snapshots of the
/// live checkout. Called WITHOUT the repository lock.
fn run_check_once(
    repo_root: &Path,
    collab_root: &Path,
    row: &TrustedRunRecord,
    prepared: &Prepared,
) -> CheckRan {
    let wt_root = &prepared.worktree.root;
    let (passed, exit_code, duration_ms, output) =
        crate::work::run_check_cmd(&row.check_cmd, Path::new(&row.worktree_path), Some(wt_root));
    let seen = open_contained_work_root(repo_root, collab_root, &row.task).and_then(|work_root| {
        let after = capture_live_snapshot(repo_root, collab_root)?;
        Ok(detect_live_tamper(
            work_root.path(),
            collab_root,
            repo_root,
            &prepared.live,
            &after,
            &row.task,
            &row.run_id,
            &row.started,
            &row.scope,
        ))
    });
    CheckRan {
        passed,
        exit_code,
        duration_ms,
        output,
        hits: seen.unwrap_or_else(|why| vec![format!("<snapshot-error:{why}>")]),
        drift: holds_verified_output(repo_root, collab_root, row, wt_root)
            .and_then(|()| {
                let hidden = match row.unseen_before.as_ref() {
                    Some(before) => before.newly_hidden(wt_root)?,
                    None => Vec::new(),
                };
                if hidden.is_empty() {
                    return Ok(());
                }
                Err(format!(
                    "files are hidden from git in its worktree {} since the worker started ({})",
                    row.worktree_path,
                    hidden.join("; ")
                ))
            })
            .err(),
    }
}

/// Back under the locks after the check. The ledger comes first, in one write: the reservation goes,
/// a change of the live checkout during the check joins the list and kills the code, a check that
/// failed makes the run `check_failed`, and a check that passed is recorded with the confirmation -
/// only when nothing else changed, the row and `run.json` are still confirmable with this code, and the
/// worker's files were the verified ones before and after. `check.log` and `run.json` follow; what
/// cannot be read or written there loses nothing (`F03-2` of release-0.2.22), and neither does
/// another run of the task (`F08-1`, `F09-1`): the live checkout is not touched here.
///
/// A lock that cannot be had or a ledger that cannot be written is no end: the result exists only
/// here, so this C3 keeps the reservation and tries until it is written down (`F15-2`, `F15-3`,
/// `F20-2`). When somebody stops it instead, that is a check that was cut off.
fn settle(
    repo_root: &Path,
    collab_root: &Path,
    reserved: Reserved,
    ran: CheckRan,
    code: &str,
    cli: &str,
) -> Result<(), String> {
    let Reserved { row: before, hold } = reserved;
    let mut said: Option<std::time::Instant> = None;
    loop {
        let why = match repo_mutation_lock(repo_root) {
            Err(why) => why,
            Ok(repo_lock) => {
                match settle_once(&repo_lock, repo_root, collab_root, &before, &ran, code, cli) {
                    Settled::Written(result) => {
                        hold.release();
                        return result;
                    }
                    Settled::NotOurs => return Err(changed_meanwhile(&before.run_id)),
                    Settled::NotNow(why) => why,
                }
            }
        };
        if said.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(60)) {
            say(&format!(
                "the check of work run {} ended ({}), and its result still has to be written down: {why}. Waiting for that; when this C3 is stopped, the result is lost.",
                before.run_id,
                if ran.passed { "passed" } else { "failed" },
            ));
            said = Some(std::time::Instant::now());
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// A line for whoever watches. `eprintln!` would end this C3 when nobody reads it any more (a closed
/// pipe, a full disk), and with it what it still has to write down (`F20-1`).
fn say(line: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{}: {line}", crate::work::TOOL);
}

/// What one try of [`settle`] came to.
enum Settled {
    /// The ledger holds the result; what the confirmation came to.
    Written(Result<(), String>),
    /// The ledger has another reservation of this run, or none: there is nothing to write.
    NotOurs,
    /// The ledger was not written; nothing was changed.
    NotNow(String),
}

/// One try to write the result down, under the repository lock.
fn settle_once(
    repo_lock: &RepoMutationLock,
    repo_root: &Path,
    collab_root: &Path,
    before: &TrustedRunRecord,
    ran: &CheckRan,
    code: &str,
    cli: &str,
) -> Settled {
    let (task, id) = (before.task.as_str(), before.run_id.as_str());
    let record =
        |refused: Option<&String>| write_result(repo_root, collab_root, before, ran, refused, code);
    let told = with_run_open(repo_lock, repo_root, collab_root, task, id, |l, _| {
        let refused = refuse_unless_confirmable(l, code, cli).err();
        match record(refused.as_ref()) {
            Err(why) => Settled::NotNow(why),
            Ok(None) => Settled::NotOurs,
            Ok(Some((row, end))) => {
                l.row = row;
                contain::race_point("work-own-changes-settled");
                Settled::Written(tell_result(l, ran, end, refused, cli))
            }
        }
    });
    match told {
        Ok(settled) => settled,
        Err(NotOpen::Access(why)) => Settled::NotNow(why),
        // the ledger still hears what the check did
        Err(NotOpen::Record(why)) => match record(Some(&why)) {
            Err(why) => Settled::NotNow(why),
            Ok(None) => Settled::NotOurs,
            Ok(Some(_)) => Settled::Written(Err(why)),
        },
    }
}

/// How a confirmation's check ended for the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CheckEnd {
    /// It passed, and the confirmation stands.
    Confirmed,
    /// It failed: the run is `check_failed`.
    Failed,
    /// Neither: something else changed, or somebody has to look again.
    Open,
}

/// The one ledger write after the check (see [`settle`]). `None`: the row is not this reservation's. A
/// ledger without the row says nothing about the reservation - a run with one is never evicted - so
/// that is an error, and another try (`F23-1`).
pub(super) fn write_result(
    repo_root: &Path,
    collab_root: &Path,
    before: &TrustedRunRecord,
    ran: &CheckRan,
    refused: Option<&String>,
    code: &str,
) -> Result<Option<(TrustedRunRecord, CheckEnd)>, String> {
    let mut end = CheckEnd::Open;
    let mut ours = false;
    let row = edit_ledger_row(
        repo_root,
        collab_root,
        &before.task,
        &before.run_id,
        &before.generation,
        |r| {
            ours = r.own_check == before.own_check;
            if !ours {
                return;
            }
            let same = same_run_state(r, before);
            r.own_check = None;
            r.apply_eligible = false;
            // Also a snapshot that failed stays on the list for good, although the next one may
            // succeed: the check runs what the worker wrote, and the next attempt would start from a
            // checkout that may hold what this one let through unseen (`F05-3`, not changed).
            if !ran.hits.is_empty() {
                note_changes(r, &ran.hits);
            }
            if !same || ran.drift.is_some() {
                return;
            }
            if !ran.passed {
                r.outcome = "check_failed".to_string();
                r.check_passed = Some(false);
                r.check_stopped_by_tamper = false;
                end = CheckEnd::Failed;
            } else if refused.is_none() && ran.hits.is_empty() {
                r.outcome = "done".to_string();
                r.check_passed = Some(true);
                r.check_stopped_by_tamper = false;
                r.own_changes = Some(OwnChanges {
                    code: code.to_string(),
                    paths: r.tampered_paths.clone(),
                    confirmed_at: crate::work::iso_now(),
                });
                end = CheckEnd::Confirmed;
            }
        },
    )?;
    let row = row.ok_or_else(|| {
        format!(
            "the coordinator's ledger has no row of work run {}",
            before.run_id
        )
    })?;
    Ok(ours.then_some((row, end)))
}

/// What follows the ledger: `check.log`, `run.json`, the eligibility - and the words for whoever asked.
fn tell_result(
    l: &mut Locked<'_>,
    ran: &CheckRan,
    end: CheckEnd,
    refused: Option<String>,
    cli: &str,
) -> Result<(), String> {
    let id = l.run_id.to_string();
    let log_path =
        match crate::work::write_contained_file(&l.rec_root, "check.log", ran.output.as_bytes()) {
            Ok(()) => "check.log".to_string(),
            Err(why) => {
                say(&format!(
                    "the output of the check of work run {id} could not be kept: {why}"
                ));
                String::new()
            }
        };
    if end != CheckEnd::Open {
        let passed = end == CheckEnd::Confirmed;
        let check = CheckRecord {
            command: l.row.check_cmd.clone(),
            baseline_red: l.row.baseline_red,
            passed,
            exit_code: ran.exit_code,
            duration_ms: ran.duration_ms,
            self_fix_attempts: l.rec.check.as_ref().map_or(0, |c| c.self_fix_attempts),
            stop_reason: if passed { "" } else { "check_failed" }.to_string(),
            log_path: log_path.clone(),
            weakened_tests: false,
        };
        l.mirror(|rec| {
            rec.check = Some(check);
            if let Some(a) = rec.arena.as_mut() {
                a.check_passed = Some(passed);
            }
        })?;
    } else if refused.is_none() {
        l.mirror(|_| {})?;
    }
    if end == CheckEnd::Confirmed {
        return l.promote();
    }
    if !ran.hits.is_empty() {
        return Err(format!(
            "the live checkout changed while the check ran ({}); nothing was applied, and the code given before no longer works.\n{}",
            ran.hits.join(", "),
            tampered_refusal(&l.row, &l.rec, cli)
        ));
    }
    if end == CheckEnd::Failed {
        return Err(format!(
            "the check `{}` failed in the worktree of work run {id} (exit {}{}); the run is check_failed and nothing was applied",
            l.row.check_cmd,
            ran.exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "none".into()),
            if log_path.is_empty() {
                String::new()
            } else {
                format!("; {}", l.rec_root.path().join(&log_path).display())
            }
        ));
    }
    if let Some(why) = refused {
        return Err(why);
    }
    Err(match ran.drift.as_ref() {
        Some(why) => format!(
            "work run {id}: after the check, {why}. The check says nothing about the worker's output then: its result was not kept and nothing was applied. If the check itself writes there, take the work over by hand: {TAMPERED_ADVICE}"
        ),
        None => changed_meanwhile(&id),
    })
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
    let admitted = {
        let repo_lock = repo_mutation_lock(repo_root)?;
        with_run_open(
            &repo_lock,
            repo_root,
            collab_root,
            task,
            run_id,
            |l, work| {
                // the task's other runs, and a check of this one that is running
                ensure_no_conflicting_live_runs_for_mutation(
                    repo_root,
                    collab_root,
                    task,
                    work,
                    run_id,
                    &l.row.verified_files,
                    "--apply",
                )?;
                refuse_unless_confirmable(l, &code, cli)?;
                if check_needed(&l.row) {
                    let reserved = reserve_check(l)?;
                    return Ok::<_, String>(Admitted::NeedsCheck(Box::new(reserved)));
                }
                record_confirmation(l, &code)?;
                Ok(Admitted::Confirmed)
            },
        )??
    };
    let Admitted::NeedsCheck(mut reserved) = admitted else {
        return Ok(());
    };
    contain::race_point("work-own-changes-reserved");
    let armed = prepare_check(repo_root, collab_root, &reserved.row).and_then(|prepared| {
        arm_check(repo_root, collab_root, &mut reserved, &prepared)?;
        Ok(prepared)
    });
    let prepared = match armed {
        Ok(p) if reserved.row.own_check.is_some() => p,
        stopped => {
            return Err(give_back(
                repo_root,
                collab_root,
                *reserved,
                stopped.err(),
                cli,
            ))
        }
    };
    contain::race_point("work-own-changes-before-check");
    let ran = run_check_once(repo_root, collab_root, &reserved.row, &prepared);
    contain::race_point("work-own-changes-after-check");
    settle(repo_root, collab_root, *reserved, ran, &code, cli)
}

/// The check was not started: end the reservation and say why (`None`: an earlier check was cut off
/// and the checkout is another one, which [`arm_check`] has put down). One that was taken over keeps
/// its digest for the next attempt; when nothing can be written, it stays and nobody holds it.
fn give_back(
    repo_root: &Path,
    collab_root: &Path,
    reserved: Reserved,
    why: Option<String>,
    cli: &str,
) -> String {
    let Reserved { row, hold } = reserved;
    let Ok(repo_lock) = repo_mutation_lock(repo_root) else {
        return why.unwrap_or_else(|| changed_meanwhile(&row.run_id));
    };
    let (task, id) = (row.task.as_str(), row.run_id.as_str());
    let mut ours = row.own_check.is_none();
    if let Some(c) = row.own_check.as_ref() {
        let _ = edit_ledger_row(repo_root, collab_root, task, id, &row.generation, |r| {
            ours = r.own_check == row.own_check;
            if ours && c.live_digest.is_empty() {
                r.own_check = None;
            }
        });
    }
    let said = why.unwrap_or_else(|| {
        with_run_open(&repo_lock, repo_root, collab_root, task, id, |l, _| {
            l.mirror(|_| {})?;
            Ok::<_, String>(tampered_refusal(&l.row, &l.rec, cli))
        })
        .map_err(String::from)
        .and_then(|said| said)
        .map_or_else(|e| e, |refusal| format!("{refusal}\nNothing was applied."))
    });
    // (`F14-1`) the file of another reservation is not this one's to remove
    if ours {
        hold.release();
    }
    said
}
