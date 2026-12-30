//! The private runtime storage of one work run (`F25-7`, `F25-13`, `F25-14`, `F27-10`): engine homes
//! and configurations, the prompt files of file-consuming engines, and the output of the workers.
//!
//! It lies in `<work-ledger>/run-rt/<repo key>-<generation>/<sub>` - the coordinator's private
//! (`0o700`) state, outside the mutable worktree and the public `.collab/`. Every directory is made
//! exclusively, and its identity is written into the run's trusted ledger row before anything is put
//! in it. A directory is used again, or emptied, only when it still is that very directory; whatever
//! else sits under the name is left alone and reported - an EMPTY directory too (`F27-7`): that it
//! is empty does not say who made it.
//!
//! The row carries the obligation to remove the storage (`runtime_cleanup_pending`) from BEFORE the
//! first directory is made until the removal was confirmed by its absence, so an interrupted or
//! refused removal is tried again instead of being forgotten.

use super::*;

/// The identity of a directory C3 made, as the ledger keeps it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TrustedDirId {
    pub dev: u64,
    pub ino: u64,
    /// Its creation time (nanoseconds since the epoch) where the file system records one: an inode
    /// number may be used again once its directory is gone, its birth time is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_ns: Option<u64>,
}

impl TrustedDirId {
    pub(super) fn of(dir: &cap_std::fs::Dir) -> Result<TrustedDirId, String> {
        let meta = dir
            .dir_metadata()
            .map_err(|e| format!("cannot read the identity of a private directory ({e})"))?;
        let (dev, ino) = contain::identity(&meta);
        let created_ns = meta.created().ok().and_then(|t| {
            t.into_std()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|d| u64::try_from(d.as_nanos()).ok())
        });
        Ok(TrustedDirId {
            dev,
            ino,
            created_ns,
        })
    }

    /// Whether `now` (just read) is this directory.
    pub(super) fn is(&self, now: &TrustedDirId) -> bool {
        (self.dev, self.ino) == (now.dev, now.ino)
            && match (self.created_ns, now.created_ns) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }
}

/// The directories made for one run: the generation's own and the named ones in it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TrustedRuntimeDirs {
    #[serde(default)]
    pub gen_dir: Option<TrustedDirId>,
    #[serde(default)]
    pub subs: BTreeMap<String, TrustedDirId>,
}

/// `<work-ledger>/run-rt` and the name of the generation's directory in it.
pub(super) fn runtime_location(
    ledger_path: &Path,
    generation: &str,
) -> Result<(PathBuf, String), String> {
    if generation.trim().is_empty()
        || !generation
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("invalid run generation for private runtime directory".into());
    }
    let base = ledger_path
        .parent()
        .ok_or_else(|| "private ledger directory has no parent".to_string())?;
    let key = ledger_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("repo");
    Ok((base.join("run-rt"), format!("{key}-{generation}")))
}

fn valid_sub(sub: &str) -> bool {
    !sub.is_empty()
        && sub
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Make the private directory `name` of `parent` NEW. An entry that is already there is not ours -
/// no identity of it was recorded - and stays, whatever it is (`F27-7`). An allocation that was
/// interrupted between the creation and the record leaves an empty directory, and that one stays as
/// well: nothing tells it from somebody else's. The name holds the run's generation, so no other
/// run is ever in its way.
fn create_exclusive(parent: &Root, name: &str) -> Result<Root, String> {
    let at = parent.path().join(name);
    create_private_dir_in(parent.dir(), OsStr::new(name)).map_err(|e| {
        format!(
            "cannot make the private runtime directory {} ({e}); what is there is not recorded as made by this run and was left as it is",
            at.display()
        )
    })?;
    parent
        .open_child_root(Path::new(name), false)
        .map_err(|e| format!("cannot open {}: {}", at.display(), e.why))
}

/// Open the recorded private directory `name` of `parent`: it must be the one that was made.
fn open_recorded(parent: &Root, name: &str, recorded: &TrustedDirId) -> Result<Root, String> {
    let at = parent.path().join(name);
    let root = parent
        .open_child_root(Path::new(name), false)
        .map_err(|e| {
            format!(
                "the private runtime directory {} of this run cannot be used: {}",
                at.display(),
                e.why
            )
        })?;
    if !recorded.is(&TrustedDirId::of(root.dir())?) {
        return Err(format!(
            "{} is not the private runtime directory made for this run; it was left as it is and is not used",
            at.display()
        ));
    }
    Ok(root)
}

/// Open the generation-bound private runtime directory `sub` of an active run, making it on first
/// use. The trusted row of exactly this run and generation must exist: its identity record is what
/// later authorizes the reuse and the removal (`F25-7`).
pub(crate) fn open_private_run_runtime_root(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    sub: &str,
) -> Result<Root, String> {
    if !valid_sub(sub) {
        return Err(format!("invalid private runtime directory name `{sub}`"));
    }
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let (rt_parent, gen_name) = runtime_location(&ledger_path, generation)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let idx = ledger
        .runs
        .iter()
        .position(|r| row_is(r, &cid, task, run_id, generation))
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} while preparing its private runtime directory")
        })?;
    if ledger.runs[idx].lifecycle != "active" {
        return Err(format!(
            "work run {run_id} is not active (lifecycle '{}'); no private runtime directory is made for it",
            ledger.runs[idx].lifecycle
        ));
    }
    crate::state_dir::ensure_private_dir(&rt_parent)?;
    let parent = Root::open(&rt_parent)
        .map_err(|e| format!("failed to open private runtime parent: {}", e.words()))?;

    let gen_root = match ledger.runs[idx].runtime_dirs.gen_dir {
        Some(id) => open_recorded(&parent, &gen_name, &id)?,
        None => {
            // the obligation to remove it is durable before anything exists (`F25-14`)
            if !ledger.runs[idx].runtime_cleanup_pending {
                ledger.runs[idx].runtime_cleanup_pending = true;
                write_trusted_ledger(&ledger_path, &ledger)?;
            }
            let root = create_exclusive(&parent, &gen_name)?;
            contain::race_point("work-runtime-gen-made");
            ledger.runs[idx].runtime_dirs.gen_dir = Some(TrustedDirId::of(root.dir())?);
            write_trusted_ledger(&ledger_path, &ledger)?;
            root
        }
    };
    let recorded = ledger.runs[idx].runtime_dirs.subs.get(sub).copied();
    match recorded {
        Some(id) => open_recorded(&gen_root, sub, &id),
        None => {
            let root = create_exclusive(&gen_root, sub)?;
            let id = TrustedDirId::of(root.dir())?;
            ledger.runs[idx]
                .runtime_dirs
                .subs
                .insert(sub.to_string(), id);
            write_trusted_ledger(&ledger_path, &ledger)?;
            Ok(root)
        }
    }
}

/// The private runtime directory `sub` of the run, when one is recorded for it and is still there.
/// Nothing is ever made here.
fn existing_runtime_root(
    ledger_path: &Path,
    row: &TrustedRunRecord,
    sub: &str,
) -> Result<Option<Root>, String> {
    let (Some(gen_id), Some(sub_id)) = (row.runtime_dirs.gen_dir, row.runtime_dirs.subs.get(sub))
    else {
        return Ok(None);
    };
    let (rt_parent, gen_name) = runtime_location(ledger_path, &row.generation)?;
    let parent =
        Root::open(&rt_parent).map_err(|e| format!("the private runtime parent {}", e.words()))?;
    let gen_root = open_recorded(&parent, &gen_name, &gen_id)?;
    open_recorded(&gen_root, sub, sub_id).map(Some)
}

/// Right before a worker is started (`F27-8`): each of `held` - the directories of the run's private
/// storage this launch uses - still is, under its path, the directory that was opened when the
/// launch was prepared AND the one the ledger has. Between the two lie a baseline check of any
/// length and everything else a launch prepares. (The ledger is replaced atomically, so it is read
/// here without the repository's lock: nothing may make the launch wait after this look, `F30-3`.)
pub(crate) fn verify_private_run_runtime_roots(
    run: &events::RunKey<'_>,
    held: &[&Root],
) -> Result<(), String> {
    if held.is_empty() {
        return Ok(());
    }
    let (_, ledger_path) = repo_ledger_paths(run.repo_root)?;
    let ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(run.repo_root, run.collab_root);
    let row = ledger
        .runs
        .iter()
        .find(|r| row_is(r, &cid, run.task, run.run_id, run.generation))
        .ok_or_else(|| {
            format!(
                "trusted run record missing for {}/{} right before the launch",
                run.task, run.run_id
            )
        })?;
    for root in held {
        let at = root.path().display();
        let sub = root
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let recorded = existing_runtime_root(&ledger_path, row, sub)?
            .ok_or_else(|| format!("{at} is not a recorded private directory of this run"))?;
        let named = Root::open(root.path())
            .map_err(|e| format!("the private runtime directory {at} {}", e.words()))?;
        if recorded.id() != root.id() || named.id() != root.id() {
            return Err(format!(
                "the private runtime directory {at} was exchanged after the launch was prepared; it was left as it is and nothing is started"
            ));
        }
    }
    Ok(())
}

/// The directory of the run's private storage its workers write their output into (`F27-10`).
const CAPTURE_SUB: &str = "attempts";

/// Open the directory for the output files of a worker of the run, making it on first use.
pub(crate) fn open_capture_root(run: &events::RunKey<'_>) -> Result<Root, String> {
    open_private_run_runtime_root(
        run.repo_root,
        run.collab_root,
        run.task,
        run.run_id,
        run.generation,
        CAPTURE_SUB,
    )
}

/// Do `with` on the output directory of the run's workers, if it still has one: the storage of a
/// finished run in the live checkout is removed as a whole.
pub(crate) fn with_existing_capture_root(
    run: &events::RunKey<'_>,
    with: impl FnOnce(&Root),
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(run.repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(run.repo_root)?;
    let ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(run.repo_root, run.collab_root);
    if let Some(row) = ledger
        .runs
        .iter()
        .find(|r| row_is(r, &cid, run.task, run.run_id, run.generation))
    {
        if let Some(root) = existing_runtime_root(&ledger_path, row, CAPTURE_SUB)? {
            with(&root);
        }
    }
    Ok(())
}

/// [`keep_leftover_captures`] of the run, before an attempt whose result could not be recorded is
/// closed as `artifact_error`: that removes the storage of a run in the live checkout. When the
/// output cannot be copied - `rec_root` is `None` when the record is not this run's - that storage
/// is kept, and the ledger says why ([`TrustedRunRecord::captures_owed`], `F30-8`). Returns whether a
/// copy is owed: the ledger write that closes the attempt has to carry it ([`EndFacts`]), because the
/// one here may have failed too.
#[must_use]
pub(crate) fn keep_captures_of_failed_attempt(
    run: &events::RunKey<'_>,
    rec_root: Option<&Root>,
) -> bool {
    let kept = (|| -> Result<(), String> {
        let _repo_lock = repo_mutation_lock(run.repo_root)?;
        let (_, ledger_path) = repo_ledger_paths(run.repo_root)?;
        let mut ledger = read_trusted_ledger(&ledger_path)?;
        let cid = collab_identity(run.repo_root, run.collab_root);
        let Some(row) = ledger
            .runs
            .iter_mut()
            .find(|r| row_is(r, &cid, run.task, run.run_id, run.generation))
        else {
            return Ok(());
        };
        let copied = match rec_root {
            Some(root) => keep_leftover_captures(&ledger_path, row, root),
            None => leftover_captures(&ledger_path, row).and_then(|left| {
                if left.is_empty() {
                    return Ok(());
                }
                Err("the run.json in its record directory is another run's".to_string())
            }),
        };
        if copied.is_err() && !row.isolated {
            row.captures_owed = true;
            write_trusted_ledger(&ledger_path, &ledger)?;
        }
        copied
    })();
    if let Err(why) = &kept {
        eprintln!(
            "{}: the output of the worker of {} was not copied into its record, it stays in the run's private storage: {why}",
            crate::work::TOOL,
            run.run_id
        );
    }
    kept.is_err()
}

/// The worker output that still lies in the private storage of the run - of an attempt that was
/// interrupted, or whose result could not be recorded: names and bytes. Only regular files are
/// that. A storage that is gone, or is not the recorded one any more, has nothing of this run; it is
/// said, and nothing is taken from it (nor is it ever removed). One that cannot be read may have: `Err`.
pub(super) fn leftover_captures(
    ledger_path: &Path,
    row: &TrustedRunRecord,
) -> Result<Vec<(std::ffi::OsString, Vec<u8>)>, String> {
    let captures = match existing_runtime_root(ledger_path, row, CAPTURE_SUB) {
        Ok(Some(root)) => root,
        Ok(None) => return Ok(Vec::new()),
        Err(why) if captures_unreadable(ledger_path, row) => return Err(why),
        Err(why) => {
            eprintln!(
                "{}: no output of the worker of {} is copied: {why}",
                crate::work::TOOL,
                row.run_id
            );
            return Ok(Vec::new());
        }
    };
    let unreadable =
        |name: &OsStr, why: String| format!("{} {why}", captures.path().join(name).display());
    let mut left = Vec::new();
    for name in contain::list(captures.dir())
        .map_err(|e| format!("{} cannot be listed ({e})", captures.path().display()))?
    {
        match contain::entry(captures.dir(), &name) {
            Ok(Some(Kind::File)) => {}
            Ok(_) => continue,
            Err(e) => return Err(unreadable(&name, format!("cannot be inspected ({e})"))),
        }
        let bytes = contain::read_file_in(captures.dir(), &name)
            .map_err(|e| unreadable(&name, e.to_string()))?;
        left.push((name, bytes));
    }
    Ok(left)
}

/// Whether the directory of the worker's output could not be looked at, as opposed to: it, or one above
/// it, is not there or is another one than the recorded.
fn captures_unreadable(ledger_path: &Path, row: &TrustedRunRecord) -> bool {
    let Ok((rt_parent, gen_name)) = runtime_location(ledger_path, &row.generation) else {
        return false;
    };
    if let Err(e) = std::fs::read_dir(&rt_parent) {
        return e.kind() != std::io::ErrorKind::NotFound;
    }
    let unreadable = |e: contain::StepError| matches!(e.why, contain::Step::Io(_));
    let Ok(parent) = Root::open(&rt_parent) else {
        return true;
    };
    let gen_root = match parent.open_child_root(Path::new(&gen_name), false) {
        Ok(root) => root,
        Err(e) => return unreadable(e),
    };
    match gen_root.open_child_root(Path::new(CAPTURE_SUB), false) {
        Ok(root) => TrustedDirId::of(root.dir()).is_err(),
        Err(e) => unreadable(e),
    }
}

/// Copy `left` ([`leftover_captures`]) into the run's public record directory. The copies are for
/// reading: C3 takes nothing from them. A name that is taken stays what it is. A secret the worker printed
/// is taken out of the copy.
pub(super) fn copy_captures(
    left: &[(std::ffi::OsString, Vec<u8>)],
    rec_root: &Root,
) -> Result<(), String> {
    use crate::work::attempt::{keep_public_copy, without_secrets};
    left.iter()
        .try_for_each(|(name, bytes)| keep_public_copy(rec_root, name, &without_secrets(bytes)?))
}

/// Copy the worker output that still lies in the private storage into the run's record, for whoever
/// looks into the run before the storage is removed (`F27-10`). `Err`: not all of it was copied, the
/// originals are where they were, and the caller must not remove them (`F30-8`). Nothing is put beside the
/// `run.json` of another run.
pub(super) fn keep_leftover_captures(
    ledger_path: &Path,
    row: &TrustedRunRecord,
    rec_root: &Root,
) -> Result<(), String> {
    let left = leftover_captures(ledger_path, row)?;
    if left.is_empty() {
        return Ok(());
    }
    if let Some(foreign) = foreign_record_in(rec_root, &row.task, &row.run_id, &row.generation)? {
        return Err(foreign);
    }
    copy_captures(&left, rec_root)
}

/// Remove the private runtime storage `row` records, through handles and only where the directory is
/// the recorded one. `Ok` means: nothing is at its place any more. Any unknown entry is preserved
/// and named in the `Err` (`F25-7`).
fn remove_recorded_runtime(ledger_path: &Path, row: &TrustedRunRecord) -> Result<(), String> {
    let Ok((rt_parent, gen_name)) = runtime_location(ledger_path, &row.generation) else {
        return Ok(()); // a generation that never named a directory
    };
    match std::fs::symlink_metadata(&rt_parent) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("cannot inspect {} ({e})", rt_parent.display())),
    }
    let parent =
        Root::open(&rt_parent).map_err(|e| format!("the private runtime parent {}", e.words()))?;
    let gen_os = OsStr::new(&gen_name);
    let at = parent.path().join(&gen_name);
    match contain::entry(parent.dir(), gen_os) {
        Ok(None) => return Ok(()),
        Ok(Some(_)) => {}
        Err(e) => return Err(format!("cannot inspect {} ({e})", at.display())),
    }
    let Some(gen_id) = row.runtime_dirs.gen_dir else {
        return Err(format!(
            "{} is there, but the ledger has no record that C3 made it; it was left as it is - look at it and move it away",
            at.display()
        ));
    };
    let gen_root = open_recorded(&parent, &gen_name, &gen_id)?;
    contain::race_point("work-runtime-before-remove");
    let mut left: Vec<String> = Vec::new();
    let names: Vec<std::ffi::OsString> = gen_root
        .dir()
        .entries()
        .and_then(|es| es.map(|e| e.map(|e| e.file_name())).collect())
        .map_err(|e| format!("cannot list {} ({e})", at.display()))?;
    for name in names {
        let shown = name.to_string_lossy().to_string();
        let removed = match row.runtime_dirs.subs.get(&shown) {
            Some(id) => open_recorded(&gen_root, &shown, id).and_then(|sub| {
                contain::remove_contents(&sub, contain::remove_link, None)?;
                contain::remove_root(sub)
            }),
            None => Err(format!(
                "{} is not recorded as made by C3; it was left as it is - look at it and move it away",
                at.join(&shown).display()
            )),
        };
        if let Err(why) = removed {
            left.push(why);
        }
    }
    if !left.is_empty() {
        return Err(left.join("; "));
    }
    contain::remove_root(gen_root)?;
    match contain::entry(parent.dir(), gen_os) {
        Ok(None) => Ok(()),
        Ok(Some(_)) => Err(format!("{} is still there", at.display())),
        Err(e) => Err(format!("cannot inspect {} ({e})", at.display())),
    }
}

/// Retire the private runtime storage of `row` (the caller holds the repository lock and writes the
/// ledger afterwards, whatever this returns): on success the obligation is cleared, on a failure it
/// stays, with the reason, and is tried again (`F25-14`).
pub(super) fn retire_row_runtime(
    ledger_path: &Path,
    row: &mut TrustedRunRecord,
) -> Result<(), String> {
    if row.captures_owed {
        // (`F30-8`) the only copy of what a worker said
        let why = format!(
            "the output of its worker lies there and could not be copied into the run's record yet; `c3 work --task {} --id {} --reconcile` copies it first",
            row.task, row.run_id
        );
        row.runtime_cleanup_pending = true;
        row.runtime_cleanup_error = why.clone();
        return Err(format!(
            "the private runtime storage of work run {} is kept: {why}",
            row.run_id
        ));
    }
    match remove_recorded_runtime(ledger_path, row) {
        Ok(()) => {
            row.runtime_dirs = TrustedRuntimeDirs::default();
            row.runtime_cleanup_pending = false;
            row.runtime_cleanup_error.clear();
            Ok(())
        }
        Err(why) => {
            row.runtime_cleanup_pending = true;
            row.runtime_cleanup_error = why.clone();
            Err(format!(
                "the private runtime storage of work run {} could not be removed: {why}",
                row.run_id
            ))
        }
    }
}

/// Whether no later turn of the run can need its runtime storage.
pub(super) fn runtime_no_longer_needed(row: &TrustedRunRecord) -> bool {
    matches!(
        row.lifecycle.as_str(),
        "applied" | "reverted" | "discarded" | "live_terminal"
    )
}

/// Try every removal that is still owed by a finished run of this repository again (each new run
/// does it, under the lock it holds anyway). What still cannot be removed is said on stderr and
/// stays owed.
pub(super) fn retry_owed_runtime_cleanups(ledger_path: &Path, ledger: &mut WorkLedger) {
    for row in &mut ledger.runs {
        if row.runtime_cleanup_pending && runtime_no_longer_needed(row) {
            match retire_row_runtime(ledger_path, row) {
                Ok(()) => {
                    if row.lifecycle == "live_terminal" {
                        row.cleanup_complete = true;
                    }
                }
                Err(why) => eprintln!("{}: {why}", crate::work::TOOL),
            }
        }
    }
}

/// Retire the runtime storage of one finished run and record the result. The caller holds the
/// repository lock. `Err` (the storage is still there) leaves the obligation in the ledger.
pub(super) fn retire_trusted_run_runtime(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| row_is(r, &cid, task, run_id, generation))
        .ok_or_else(|| {
            format!(
                "trusted run record missing for {task}/{run_id} while retiring its runtime storage"
            )
        })?;
    let retired = retire_row_runtime(&ledger_path, row);
    write_trusted_ledger(&ledger_path, &ledger)?;
    retired
}

/// One prompt file staged for a file-consuming engine (`F25-13`): in the run's private storage,
/// under a name of its own per turn, and checked again right before the child is started.
#[derive(Debug)]
pub(crate) struct StagedPrompt {
    root: Root,
    name: std::ffi::OsString,
    id: contain::FileId,
    bytes: Vec<u8>,
}

impl StagedPrompt {
    /// The private directory the file lies in.
    pub(crate) fn root(&self) -> &Root {
        &self.root
    }

    /// The absolute path the engine is given.
    pub(crate) fn path(&self) -> PathBuf {
        self.root.path().join(&self.name)
    }

    /// Whether the path still leads to the staged bytes: the directory is the one that was made, the
    /// file the one that was written.
    pub(crate) fn verify(&self) -> Result<(), String> {
        let refused = |why: String| {
            format!(
                "the staged prompt {} is not the one C3 wrote ({why}); refusing the launch",
                self.path().display()
            )
        };
        match Root::open(self.root.path()) {
            Ok(now) if now.id() == self.root.id() => {}
            Ok(_) => return Err(refused("its directory was exchanged".into())),
            Err(e) => return Err(refused(format!("its directory {}", e.words()))),
        }
        match contain::open_read_and_id_in(self.root.dir(), &self.name) {
            Ok((bytes, _, id)) if id == self.id && bytes == self.bytes => Ok(()),
            Ok(_) => Err(refused("the file was exchanged or changed".into())),
            Err(e) => Err(refused(format!("it {e}"))),
        }
    }
}

/// The private directory the prompt files of a run lie in.
const PROMPT_SUB: &str = "prompts";

/// Stage `text` as the prompt file of one turn (`label`: `initial`, `resume`, `self-fix`) in the
/// run's private runtime storage. The name is new for every turn; an existing file is never opened.
pub(crate) fn stage_private_prompt(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    label: &str,
    text: &str,
) -> Result<StagedPrompt, String> {
    let root = open_private_run_runtime_root(
        repo_root,
        collab_root,
        task,
        run_id,
        generation,
        PROMPT_SUB,
    )?;
    let name = std::ffi::OsString::from(format!("{label}-{}.md", uuid::Uuid::new_v4().simple()));
    let mut f = contain::create_new_file_nofollow_in(root.dir(), &name)
        .map_err(|e| format!("could not stage the prompt file ({e})"))?;
    contain::write_hook(&mut f, text.as_bytes())
        .and_then(|()| f.sync_all())
        .map_err(|e| format!("could not write the staged prompt file ({e})"))?;
    let id = f
        .metadata()
        .map(|m| contain::identity(&m))
        .map_err(|e| format!("could not inspect the staged prompt file ({e})"))?;
    drop(f);
    Ok(StagedPrompt {
        root,
        name,
        id,
        bytes: text.as_bytes().to_vec(),
    })
}
