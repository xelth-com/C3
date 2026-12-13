//! Transactional isolated worktrees (`--isolate`, `--apply`, `--revert`, `--discard`) for
//! `c3 work`.
//!
//! An isolated worker runs inside a retained detached git worktree under the OS temp directory
//! (`c3-work-wt-<32hex>`), initialized at `HEAD` plus an overlay of live dirty/untracked files
//! outside `.collab/`, `.git/`, and `.c3-work-prompt/`. Its git admin directory carries
//! `c3-work-keep` so `c3 doctor --fix` leaves it untouched while awaiting `--apply` or `--discard`.
//!
//! `--apply` preflights live content hashes (`git hash-object`) against the run's baseline
//! expectation before touching any file, backs up replaced live files into
//! `<rec_dir>/.apply-backup/`, writes atomically via [`crate::contain::Root`], records a durable
//! `journal.json`, and removes the temporary worktree. `--revert` verifies post-apply hashes on the
//! live checkout before restoring pre-apply bytes so post-apply edits are never clobbered.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::contain::{self, Kind, Root};
use crate::engines::worktree::{
    is_link, remove_throwaway_worktree, resolve_commit, ThrowawayWorktree,
};
use crate::setup::branches::{clear_worker_keep, is_worker_worktree_name, set_worker_keep};

use super::record::{
    admission_lock, git_lines, hash_of, other_live_runs, read_record, status_porcelain_z,
    store_blob, write_record, RunRecord,
};

/// Closed set of allowed reasons for `c3 work --discard --discard-reason <reason>`.
pub const DISCARD_REASONS: &[&str] = &[
    "operator",
    "superseded",
    "bad_code",
    "tampered",
    "check_failed",
    "out_of_scope",
];

/// Directory inside a worker worktree where C3 stages prompt/brief files (`--prompt-file`).
pub const PROMPT_STAGE_DIR: &str = ".c3-work-prompt";

fn normalize_scope_pattern(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    s.trim_end_matches('/').to_string()
}

/// Extract the longest static directory/file prefix before any glob metacharacter on a path
/// segment boundary. Empty means the pattern can match at the repository root (not provably
/// disjoint from anything).
fn static_scope_prefix(raw: &str) -> String {
    let norm = normalize_scope_pattern(raw);
    if norm.is_empty() {
        return String::new();
    }
    let glob_idx = norm.find(['*', '?', '[', '{']);
    match glob_idx {
        None => norm,
        Some(idx) => match norm[..idx].rfind('/') {
            Some(slash) => norm[..slash].trim_end_matches('/').to_string(),
            None => String::new(),
        },
    }
}

/// Return `true` iff every path matching any pattern in `a` is provably disjoint from every path
/// matching any pattern in `b`. Conservative: returns `false` for empty scopes, root-level globs,
/// partial-segment globs in the same directory, or nested/equal prefixes.
pub fn scopes_disjoint(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let prefixes_a: Vec<String> = a.iter().map(|s| static_scope_prefix(s)).collect();
    let prefixes_b: Vec<String> = b.iter().map(|s| static_scope_prefix(s)).collect();
    for sa in &prefixes_a {
        if sa.is_empty() {
            return false;
        }
        for sb in &prefixes_b {
            if sb.is_empty() {
                return false;
            }
            if sa == sb || sa.starts_with(&format!("{sb}/")) || sb.starts_with(&format!("{sa}/")) {
                return false;
            }
        }
    }
    true
}

fn ensure_no_conflicting_live_runs_for_mutation(
    work_root: &Path,
    rec_dir: &Path,
    rec_id: &str,
    changed_paths: &[String],
    op_name: &str,
) -> Result<(), String> {
    if !other_live_runs(work_root, Some(rec_dir))?
        .into_iter()
        .all(|other| {
            other.isolated
                && (changed_paths.is_empty() || scopes_disjoint(changed_paths, &other.scope))
        })
    {
        return Err(format!(
            "task has a live work run that overlaps or is non-isolated; cannot {op_name} {rec_id} yet"
        ));
    }
    if other_live_runs(work_root, None)?
        .iter()
        .any(|r| r.id == rec_id)
    {
        return Err(format!(
            "work run {rec_id} is still live; wait for it first"
        ));
    }
    Ok(())
}

const BACKUP_DIR_NAME: &str = ".apply-backup";
const PRE_BACKUP_SUBDIR: &str = "pre";
const JOURNAL_FILE_NAME: &str = "journal.json";

/// Filter out live-tree paths legitimately written by C3 `--apply` for a sibling isolated run of
/// the same task while `self_id` was running, provided the path is disjoint from `self_scope` and
/// its current live hash matches the sibling journal's `post_live_hash`.
pub fn filter_sibling_applied_paths(
    work_root: &Path,
    repo_root: &Path,
    self_id: &str,
    self_started: &str,
    self_scope: &[String],
    paths: Vec<String>,
) -> Vec<String> {
    if paths.is_empty() || self_scope.is_empty() {
        return paths;
    }
    let self_start_ts = chrono::DateTime::parse_from_rfc3339(self_started).ok();
    let Ok(dirs) = super::record::run_dirs(work_root) else {
        return paths;
    };
    let mut legitimate: BTreeSet<String> = BTreeSet::new();
    for (_, dir) in dirs {
        let Ok(Some(other)) = read_record(&dir) else {
            continue;
        };
        if other.id == self_id || !other.isolated || other.apply_state != "applied" {
            continue;
        }
        if let (Some(st), Ok(ap)) = (
            self_start_ts,
            chrono::DateTime::parse_from_rfc3339(&other.applied_at),
        ) {
            if ap < st {
                continue;
            }
        }
        let jpath = dir.join(BACKUP_DIR_NAME).join(JOURNAL_FILE_NAME);
        let Ok(raw) = std::fs::read(&jpath) else {
            continue;
        };
        let Ok(journal) = serde_json::from_slice::<ApplyJournal>(&raw) else {
            continue;
        };
        for entry in journal.entries {
            let p_slice = [entry.path.clone()];
            if scopes_disjoint(&p_slice, self_scope)
                && hash_of(repo_root, &entry.path) == entry.post_live_hash
            {
                legitimate.insert(entry.path);
            }
        }
    }
    paths
        .into_iter()
        .filter(|p| !legitimate.contains(p))
        .collect()
}

/// Result of creating and overlaying a worker's isolated worktree.
#[derive(Debug, Clone)]
pub struct IsolatedWorktree {
    pub path: PathBuf,
    pub base_head: String,
    pub overlay_hashes: BTreeMap<String, String>,
}

/// One entry in `<rec_dir>/.apply-backup/journal.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyEntry {
    pub path: String,
    /// `"modified"` | `"added"` | `"deleted"`
    pub kind: String,
    /// Live content hash (`git hash-object` or `"<absent>"`) right before `--apply`.
    pub pre_live_hash: String,
    /// Live content hash (`git hash-object` or `"<absent>"`) right after `--apply`.
    pub post_live_hash: String,
    /// Relative path inside `<rec_dir>/.apply-backup/` where pre-apply bytes live (`None` if
    /// the live file did not exist before `--apply`).
    #[serde(default)]
    pub backup_rel: Option<String>,
}

/// Persistent transaction journal for `--apply` and `--revert`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyJournal {
    pub version: u32,
    pub run_id: String,
    pub state: String,
    pub base_head: String,
    pub entries: Vec<ApplyEntry>,
}

fn collab_rel_prefix(repo_root: &Path, collab_root: &Path) -> String {
    c3_core::paths::repo_relative(repo_root, collab_root)
        .map(|r| {
            let trimmed = r.replace('\\', "/").trim_matches('/').to_string();
            if trimmed.is_empty() {
                String::new()
            } else {
                format!("{trimmed}/")
            }
        })
        .unwrap_or_default()
}

fn is_control_or_collab(rel: &str, collab_rel: &str) -> bool {
    let norm = rel.replace('\\', "/");
    norm == ".git"
        || norm.starts_with(".git/")
        || norm == PROMPT_STAGE_DIR
        || norm.starts_with(&format!("{PROMPT_STAGE_DIR}/"))
        || (!collab_rel.is_empty()
            && (norm == collab_rel.trim_end_matches('/') || norm.starts_with(collab_rel)))
}

/// Validate a worker-changed repo-relative POSIX path before overlay/apply/revert.
pub(crate) fn validate_safe_rel_path(rel: &str, collab_rel: &str) -> Result<(), String> {
    if rel.is_empty() || rel.contains('\\') || rel.starts_with('/') {
        return Err(format!("unsafe relative path '{rel}'"));
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(format!("path '{rel}' must be relative"));
    }
    for c in p.components() {
        match c {
            Component::Normal(_) => {}
            _ => return Err(format!("path '{rel}' contains non-normal component")),
        }
    }
    if is_control_or_collab(rel, collab_rel) {
        return Err(format!(
            "path '{rel}' points into git, prompt staging, or collab state"
        ));
    }
    Ok(())
}

/// Check that the destination parent's leaf `name` in `dir` is absent or a regular file (never a
/// link or directory).
fn check_replaceable_file(dir: &cap_std::fs::Dir, leaf: &OsStr, rel: &str) -> Result<(), String> {
    match contain::entry(dir, leaf) {
        Ok(Some(Kind::Link { .. })) => Err(format!(
            "`{rel}` is a link or reparse point; refusing to write through it"
        )),
        Ok(Some(Kind::File)) | Ok(None) => Ok(()),
        Ok(Some(_)) => Err(format!(
            "`{rel}` is a directory or special file; refusing to overwrite it"
        )),
        Err(e) => Err(format!("`{rel}` cannot be inspected ({e})")),
    }
}

/// Publish raw `bytes` to `rel` inside `root` atomically without following links.
fn publish_under_root(root: &Root, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let (dir, leaf) = root
        .open_parent(Path::new(rel), true)
        .map_err(|e| format!("cannot open parent of `{rel}`: {}", e.why))?;
    let check = |_: contain::Stage| check_replaceable_file(&dir, &leaf, rel);
    let tmp = format!(".c3-apply-{}.tmp", uuid::Uuid::new_v4().simple());
    contain::publish(&contain::Publish {
        dir: &dir,
        leaf: &leaf,
        tmp: OsStr::new(&tmp),
        bytes,
        permissions: None,
        check: &check,
        race: "work-apply",
    })
    .map_err(|f| {
        let msg = match &f.error {
            contain::PublishError::Check(why) => why.clone(),
            contain::PublishError::Create(e) | contain::PublishError::Write(e) => {
                format!("`{rel}` could not be written ({e})")
            }
            contain::PublishError::Rename(e) => {
                format!("`{rel}` could not be put in place ({e})")
            }
        };
        f.with_cleanup(msg)
    })
}

/// Delete regular file `rel` inside `root` without following links.
fn remove_under_root(root: &Root, rel: &str) -> Result<(), String> {
    let (dir, leaf) = match root.open_parent(Path::new(rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => return Ok(()),
        Err(e) => return Err(format!("cannot open parent of `{rel}`: {}", e.why)),
    };
    match contain::entry(&dir, &leaf) {
        Ok(None) => Ok(()),
        Ok(Some(Kind::File)) => contain::remove_file_in(&dir, &leaf)
            .map_err(|e| format!("`{rel}` could not be deleted ({e})")),
        Ok(Some(Kind::Link { .. })) => Err(format!(
            "`{rel}` is a link or reparse point; refusing to delete"
        )),
        Ok(Some(_)) => Err(format!("`{rel}` is not a regular file")),
        Err(e) => Err(format!("`{rel}` cannot be inspected ({e})")),
    }
}

/// Read exact file bytes from a non-link file under `root`.
fn read_bytes_under_root(root: &Root, rel: &str) -> Result<Vec<u8>, String> {
    let (dir, leaf) = root
        .open_parent(Path::new(rel), false)
        .map_err(|e| format!("cannot open parent of `{rel}`: {}", e.why))?;
    match contain::entry(&dir, &leaf) {
        Ok(Some(Kind::File)) => {}
        Ok(Some(Kind::Link { .. })) => {
            return Err(format!("`{rel}` is a link or reparse point; refusing read"))
        }
        Ok(Some(_)) => return Err(format!("`{rel}` is not a regular file")),
        Ok(None) => return Err(format!("`{rel}` is missing")),
        Err(e) => return Err(format!("`{rel}` cannot be inspected ({e})")),
    }
    contain::read_file_in(&dir, &leaf).map_err(|e| format!("`{rel}` could not be read ({e})"))
}

/// Look up blob hash of `rel` at `rev` (`None` if absent in that commit).
pub(crate) fn blob_at_rev(repo: &Path, rev: &str, rel: &str) -> Option<String> {
    if rev.trim().is_empty() {
        return None;
    }
    git_lines(
        repo,
        &["rev-parse", "--verify", "-q", &format!("{rev}:{rel}")],
    )
    .into_iter()
    .next()
    .filter(|s| !s.trim().is_empty())
}

/// Create a retained worker worktree at `HEAD` and overlay all dirty/untracked live files outside
/// `.collab/` and `.git/`. Refuses any symlink/junction inside the dirty overlay.
pub fn create_worker_worktree(
    repo_root: &Path,
    collab_root: &Path,
) -> Result<IsolatedWorktree, String> {
    let base_head = resolve_commit(repo_root, "HEAD")?;
    let mut wt =
        ThrowawayWorktree::create_worker_base(repo_root, &base_head).map_err(|e| e.words())?;
    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
    let wt_root = wt.root_handle()?;
    let collab_rel = collab_rel_prefix(repo_root, collab_root);

    let entries = status_porcelain_z(repo_root)?;
    let mut overlay_hashes = BTreeMap::new();
    let mut overlay_targets: Vec<String> = Vec::new();
    for entry in entries {
        if let Some(orig) = entry.orig_path {
            if !is_control_or_collab(&orig, &collab_rel) {
                overlay_targets.push(orig);
            }
        }
        if !is_control_or_collab(&entry.path, &collab_rel) {
            overlay_targets.push(entry.path);
        }
    }

    for rel in overlay_targets {
        if overlay_hashes.contains_key(&rel) {
            continue;
        }
        validate_safe_rel_path(&rel, &collab_rel)?;
        let live_path = repo_root.join(&rel);
        match std::fs::symlink_metadata(&live_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                remove_under_root(wt_root, &rel)?;
                overlay_hashes.insert(rel, "<absent>".to_string());
            }
            Err(e) => {
                return Err(format!(
                    "dirty path `{rel}` cannot be inspected ({e}); refusing isolated overlay"
                ))
            }
            Ok(meta) => {
                if is_link(&meta) {
                    return Err(format!(
                        "dirty path `{rel}` is a symlink or reparse point; refusing isolated overlay"
                    ));
                }
                if !meta.is_file() {
                    return Err(format!(
                        "dirty path `{rel}` is not a regular file; refusing isolated overlay"
                    ));
                }
                let h = store_blob(repo_root, &rel).unwrap_or_else(|| hash_of(repo_root, &rel));
                if h.is_empty() {
                    return Err(format!("cannot compute git hash-object for `{rel}`"));
                }
                let bytes = read_bytes_under_root(&live_root, &rel)?;
                publish_under_root(wt_root, &rel, &bytes)?;
                overlay_hashes.insert(rel, h);
            }
        }
    }

    set_worker_keep(wt.path())?;
    let wt_path = wt.path().to_path_buf();
    wt.disarm_drop();

    Ok(IsolatedWorktree {
        path: wt_path,
        base_head,
        overlay_hashes,
    })
}

/// Write a prompt/brief file safely inside `<wt>/.c3-work-prompt/<name>`.
pub fn stage_prompt_file(wt_path: &Path, name: &str, content: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == ".." || name == "." {
        return Err(format!("invalid staged prompt filename '{name}'"));
    }
    let rel = format!("{PROMPT_STAGE_DIR}/{name}");
    let root = Root::open(wt_path)
        .map_err(|e| format!("worker worktree {} {}", wt_path.display(), e.words()))?;
    publish_under_root(&root, &rel, content.as_bytes())?;
    Ok(wt_path.join(PROMPT_STAGE_DIR).join(name))
}

/// Verify that `worktree_path` names a real (non-link) worker worktree directory with a `.git` file.
pub(crate) fn validate_worker_worktree_dir(worktree_path: &Path) -> Result<(), String> {
    let name = worktree_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("invalid worktree path {}", worktree_path.display()))?;
    if !is_worker_worktree_name(name) {
        return Err(format!(
            "worktree `{}` does not match C3 worker worktree shape",
            worktree_path.display()
        ));
    }
    let meta = std::fs::symlink_metadata(worktree_path).map_err(|e| {
        format!(
            "worker worktree `{}` is missing or unreadable ({e})",
            worktree_path.display()
        )
    })?;
    if is_link(&meta) || !meta.is_dir() {
        return Err(format!(
            "worker worktree `{}` is not a real directory",
            worktree_path.display()
        ));
    }
    if !std::fs::symlink_metadata(worktree_path.join(".git")).is_ok_and(|m| m.is_file()) {
        return Err(format!(
            "worker worktree `{}` has no `.git` worktree link file",
            worktree_path.display()
        ));
    }
    Ok(())
}

/// Compute changed files and worker end hashes inside `wt_path`.
///
/// Inspects BOTH `git status --porcelain=v1 -z -uall` in `wt_path` AND every overlaid key in
/// `overlay_hashes` so dirty-to-clean resets or deletions of pre-existing untracked files are never
/// missed.
pub(crate) fn compute_isolated_changed(
    wt_path: &Path,
    overlay_hashes: &BTreeMap<String, String>,
    collab_root: &Path,
    repo_root: &Path,
) -> Result<(Vec<String>, BTreeMap<String, String>), String> {
    let collab_rel = collab_rel_prefix(repo_root, collab_root);
    let entries = status_porcelain_z(wt_path)?;
    let mut candidates: BTreeSet<String> = BTreeSet::new();
    for entry in entries {
        if let Some(orig) = entry.orig_path {
            if !is_control_or_collab(&orig, &collab_rel) {
                candidates.insert(orig);
            }
        }
        if !is_control_or_collab(&entry.path, &collab_rel) {
            candidates.insert(entry.path);
        }
    }
    for rel in overlay_hashes.keys() {
        if !is_control_or_collab(rel, &collab_rel) {
            candidates.insert(rel.clone());
        }
    }

    let mut changed = Vec::new();
    let mut end_hashes = BTreeMap::new();
    for rel in candidates {
        let now = hash_of(wt_path, &rel);
        let differs = match overlay_hashes.get(&rel) {
            Some(pre) => pre != &now,
            None => true,
        };
        if differs {
            changed.push(rel.clone());
            end_hashes.insert(rel, now);
        }
    }
    Ok((changed, end_hashes))
}

fn write_and_sync(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = std::fs::File::create(&tmp)
            .map_err(|e| format!("could not create {}: {e}", tmp.display()))?;
        f.write_all(bytes)
            .map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("could not sync {}: {e}", tmp.display()))?;
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        format!(
            "could not rename {} to {}: {e}",
            tmp.display(),
            path.display()
        )
    })
}

fn expected_pre_live_hash(repo_root: &Path, rec: &RunRecord, rel: &str) -> String {
    if let Some(h) = rec.overlay_hashes.get(rel) {
        return h.clone();
    }
    blob_at_rev(repo_root, &rec.base_head, rel).unwrap_or_else(|| "<absent>".to_string())
}

fn check_no_symlink_along(root: &Path, rel: &str) -> Result<(), String> {
    let mut cur = root.to_path_buf();
    for comp in Path::new(rel).components() {
        if let Component::Normal(seg) = comp {
            cur.push(seg);
            match std::fs::symlink_metadata(&cur) {
                Ok(m) if is_link(&m) => {
                    return Err(format!(
                        "`{}` is a symlink or reparse point; refusing transaction",
                        cur.display()
                    ));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(format!("`{}` cannot be inspected ({e})", cur.display())),
            }
        }
    }
    Ok(())
}

/// Atomically and journal-backed apply the isolated worker run `rec_dir` onto `repo_root`.
pub fn apply_run(
    repo_root: &Path,
    collab_root: &Path,
    work_root: &Path,
    rec_dir: &Path,
) -> Result<RunRecord, String> {
    let _lock = admission_lock(work_root)?;
    let mut rec =
        read_record(rec_dir)?.ok_or_else(|| format!("no work record in {}", rec_dir.display()))?;
    ensure_no_conflicting_live_runs_for_mutation(
        work_root,
        rec_dir,
        &rec.id,
        &rec.files_changed,
        "--apply",
    )?;
    if !rec.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }
    if rec.tampered {
        return Err(format!(
            "work run {} detected live-tree tampering ({}); apply is blocked - inspect and use --discard --discard-reason tampered",
            rec.id,
            if rec.tampered_paths.is_empty() {
                "working tree modified during worker execution".to_string()
            } else {
                rec.tampered_paths.join(", ")
            }
        ));
    }
    if rec.apply_state == "applied" {
        return Err(format!("work run {} is already applied", rec.id));
    }
    if rec.apply_state == "discarded" || rec.apply_state == "reverted" {
        return Err(format!(
            "work run {} is in state '{}' and cannot be applied",
            rec.id, rec.apply_state
        ));
    }
    if rec.status != "done" {
        return Err(format!(
            "work run {} has status '{}'; only 'done' isolated runs can be applied",
            rec.id, rec.status
        ));
    }

    let wt_path = PathBuf::from(&rec.worktree_path);
    validate_worker_worktree_dir(&wt_path)?;
    let collab_rel = collab_rel_prefix(repo_root, collab_root);

    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
    let wt_root = Root::open(&wt_path)
        .map_err(|e| format!("worktree {} {}", wt_path.display(), e.words()))?;

    // Phase 1: preflight every path before mutating a single file.
    struct PlannedOp {
        rel: String,
        kind: String,
        pre_live_hash: String,
        live_bytes: Option<Vec<u8>>,
        worker_bytes: Option<Vec<u8>>,
    }
    let mut ops: Vec<PlannedOp> = Vec::with_capacity(rec.files_changed.len());
    let mut conflicts: Vec<String> = Vec::new();
    for rel in &rec.files_changed {
        validate_safe_rel_path(rel, &collab_rel)?;
        check_no_symlink_along(repo_root, rel)?;
        check_no_symlink_along(&wt_path, rel)?;

        let expected_live = expected_pre_live_hash(repo_root, &rec, rel);
        let actual_live = hash_of(repo_root, rel);
        if actual_live != expected_live {
            conflicts.push(format!(
                "{rel} (expected live {expected_live}, found {actual_live})"
            ));
            continue;
        }
        let pre_exists = actual_live != "<absent>";
        let live_bytes = if pre_exists {
            Some(read_bytes_under_root(&live_root, rel)?)
        } else {
            None
        };

        let worker_hash = hash_of(&wt_path, rel);
        let (kind, worker_bytes) = if worker_hash == "<absent>" {
            ("deleted".to_string(), None)
        } else {
            let bytes = read_bytes_under_root(&wt_root, rel)?;
            let kind = if pre_exists { "modified" } else { "added" };
            (kind.to_string(), Some(bytes))
        };
        ops.push(PlannedOp {
            rel: rel.clone(),
            kind,
            pre_live_hash: actual_live,
            live_bytes,
            worker_bytes,
        });
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "--apply conflict preflight refused (live tree changed since isolation): {}",
            conflicts.join("; ")
        ));
    }

    // Phase 2: write backup bytes + journal (state="applying") durably before touching live checkout.
    let backup_dir = rec_dir.join(BACKUP_DIR_NAME);
    let pre_dir = backup_dir.join(PRE_BACKUP_SUBDIR);
    std::fs::create_dir_all(&pre_dir)
        .map_err(|e| format!("could not create backup dir {}: {e}", pre_dir.display()))?;

    let mut journal = ApplyJournal {
        version: 1,
        run_id: rec.id.clone(),
        state: "applying".to_string(),
        base_head: rec.base_head.clone(),
        entries: Vec::with_capacity(ops.len()),
    };
    for (idx, op) in ops.iter().enumerate() {
        let backup_rel = if let Some(bytes) = &op.live_bytes {
            let name = format!("{PRE_BACKUP_SUBDIR}/{idx}.bin");
            let dst = backup_dir.join(&name);
            let mut f = std::fs::File::create(&dst)
                .map_err(|e| format!("could not write backup {}: {e}", dst.display()))?;
            f.write_all(bytes)
                .map_err(|e| format!("could not write backup {}: {e}", dst.display()))?;
            f.sync_all()
                .map_err(|e| format!("could not sync backup {}: {e}", dst.display()))?;
            Some(name)
        } else {
            None
        };
        journal.entries.push(ApplyEntry {
            path: op.rel.clone(),
            kind: op.kind.clone(),
            pre_live_hash: op.pre_live_hash.clone(),
            post_live_hash: String::new(),
            backup_rel,
        });
    }
    let journal_path = backup_dir.join(JOURNAL_FILE_NAME);
    write_and_sync(
        &journal_path,
        &serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?,
    )?;

    // Phase 3: apply into live checkout; roll back in reverse order on any write failure.
    let mut applied_indices: Vec<usize> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let step_res = match &op.worker_bytes {
            Some(bytes) => publish_under_root(&live_root, &op.rel, bytes),
            None => remove_under_root(&live_root, &op.rel),
        };
        if let Err(err) = step_res {
            for &prev in applied_indices.iter().rev() {
                let rollback_op = &ops[prev];
                match &rollback_op.live_bytes {
                    Some(b) => {
                        let _ = publish_under_root(&live_root, &rollback_op.rel, b);
                    }
                    None => {
                        let _ = remove_under_root(&live_root, &rollback_op.rel);
                    }
                }
            }
            return Err(format!(
                "--apply failed on `{}` and rolled back: {err}",
                op.rel
            ));
        }
        applied_indices.push(idx);
    }

    for (idx, op) in ops.iter().enumerate() {
        journal.entries[idx].post_live_hash = hash_of(repo_root, &op.rel);
    }
    journal.state = "applied".to_string();
    write_and_sync(
        &journal_path,
        &serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?,
    )?;

    rec.apply_state = "applied".to_string();
    rec.applied_at = super::iso_now();
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "applied".to_string();
    }
    write_record(rec_dir, &rec)?;

    drop(wt_root);
    clear_worker_keep(&wt_path);
    let _ = remove_throwaway_worktree(repo_root, &wt_path);
    Ok(rec)
}

/// Verify post-apply live hashes and cleanly revert an applied isolated work run from its journal.
pub fn revert_run(
    repo_root: &Path,
    collab_root: &Path,
    work_root: &Path,
    rec_dir: &Path,
) -> Result<RunRecord, String> {
    let _lock = admission_lock(work_root)?;
    let mut rec =
        read_record(rec_dir)?.ok_or_else(|| format!("no work record in {}", rec_dir.display()))?;
    if !rec.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }
    if rec.apply_state != "applied" {
        return Err(format!(
            "work run {} has apply_state '{}'; only 'applied' runs can be reverted",
            rec.id, rec.apply_state
        ));
    }
    let backup_dir = rec_dir.join(BACKUP_DIR_NAME);
    let journal_path = backup_dir.join(JOURNAL_FILE_NAME);
    let raw = std::fs::read(&journal_path)
        .map_err(|e| format!("cannot read apply journal {} ({e})", journal_path.display()))?;
    let mut journal: ApplyJournal = serde_json::from_slice(&raw)
        .map_err(|e| format!("corrupt apply journal {}: {e}", journal_path.display()))?;
    let changed: Vec<String> = journal.entries.iter().map(|e| e.path.clone()).collect();
    ensure_no_conflicting_live_runs_for_mutation(
        work_root, rec_dir, &rec.id, &changed, "--revert",
    )?;

    let collab_rel = collab_rel_prefix(repo_root, collab_root);
    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;

    let mut conflicts: Vec<String> = Vec::new();
    for entry in &journal.entries {
        validate_safe_rel_path(&entry.path, &collab_rel)?;
        check_no_symlink_along(repo_root, &entry.path)?;
        let actual = hash_of(repo_root, &entry.path);
        if actual != entry.post_live_hash {
            conflicts.push(format!(
                "{} (expected post-apply {}, found {actual})",
                entry.path, entry.post_live_hash
            ));
        }
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "--revert refused (live files modified after --apply): {}",
            conflicts.join("; ")
        ));
    }

    for entry in journal.entries.iter().rev() {
        if entry.pre_live_hash == "<absent>" {
            remove_under_root(&live_root, &entry.path)?;
        } else {
            let rel = entry
                .backup_rel
                .as_deref()
                .ok_or_else(|| format!("journal entry for `{}` missing backup_rel", entry.path))?;
            let bytes = std::fs::read(backup_dir.join(rel))
                .map_err(|e| format!("cannot read backup bytes for `{}` ({e})", entry.path))?;
            publish_under_root(&live_root, &entry.path, &bytes)?;
        }
    }

    journal.state = "reverted".to_string();
    write_and_sync(
        &journal_path,
        &serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?,
    )?;

    rec.apply_state = "reverted".to_string();
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "reverted".to_string();
        arena.revert_count = arena.revert_count.saturating_add(1);
        arena.survived_to_finish = Some(false);
        arena.survival_ratio = Some(0.0);
    }
    write_record(rec_dir, &rec)?;

    if !rec.worktree_path.is_empty() {
        let wt_path = Path::new(&rec.worktree_path);
        clear_worker_keep(wt_path);
        if wt_path.exists() {
            let _ = remove_throwaway_worktree(repo_root, wt_path);
        }
    }
    Ok(rec)
}

/// Discard an unapplied isolated work run, remove its retained worktree, and record reason.
pub fn discard_run(
    repo_root: &Path,
    work_root: &Path,
    rec_dir: &Path,
    reason: &str,
) -> Result<RunRecord, String> {
    if !DISCARD_REASONS.contains(&reason) {
        return Err(format!(
            "invalid --discard-reason '{reason}'; valid reasons: {}",
            DISCARD_REASONS.join(", ")
        ));
    }
    let _lock = admission_lock(work_root)?;
    let mut rec =
        read_record(rec_dir)?.ok_or_else(|| format!("no work record in {}", rec_dir.display()))?;
    if other_live_runs(work_root, None)?
        .iter()
        .any(|r| r.id == rec.id)
    {
        return Err(format!(
            "work run {} is still live; wait for it first",
            rec.id
        ));
    }
    if !rec.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }
    if matches!(
        rec.apply_state.as_str(),
        "applied" | "reverted" | "discarded"
    ) {
        return Err(format!(
            "work run {} is already '{}'; nothing to discard",
            rec.id, rec.apply_state
        ));
    }
    if !rec.worktree_path.is_empty() {
        let wt_path = Path::new(&rec.worktree_path);
        clear_worker_keep(wt_path);
        if std::fs::symlink_metadata(wt_path).is_ok() {
            let _ = remove_throwaway_worktree(repo_root, wt_path);
        }
    }
    rec.apply_state = "discarded".to_string();
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "discarded".to_string();
        arena.discard_reason = reason.to_string();
    }
    write_record(rec_dir, &rec)?;
    Ok(rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_rel_path_blocks_escapes_and_control_dirs() {
        assert!(validate_safe_rel_path("src/lib.rs", ".collab/").is_ok());
        assert!(validate_safe_rel_path("../escape.rs", ".collab/").is_err());
        assert!(validate_safe_rel_path(".git/config", ".collab/").is_err());
        assert!(validate_safe_rel_path(".c3-work-prompt/brief.md", ".collab/").is_err());
        assert!(validate_safe_rel_path(".collab/t/run.json", ".collab/").is_err());
        assert!(validate_safe_rel_path("a\\b.rs", ".collab/").is_err());
    }

    #[test]
    fn discard_reason_validation_enforces_closed_list() {
        let tmp = std::env::temp_dir().join(format!(
            "c3-iso-discard-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let err = discard_run(&tmp, &tmp, &tmp, "bogus").unwrap_err();
        assert!(err.contains("invalid --discard-reason"), "{err}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn scopes_disjoint_handles_siblings_prefix_traps_nested_and_globs() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(scopes_disjoint(&s(&["src/a/**"]), &s(&["src/b/**"])));
        assert!(scopes_disjoint(&s(&["src/a/**"]), &s(&["src/ab/**"])));
        assert!(scopes_disjoint(&s(&["src\\a\\**"]), &s(&["src/b/**"])));
        assert!(scopes_disjoint(&s(&["src/a.rs"]), &s(&["src/b.rs"])));
        assert!(!scopes_disjoint(&s(&["src/**"]), &s(&["src/a/**"])));
        assert!(!scopes_disjoint(&s(&["src/a/x.rs"]), &s(&["src/a/**"])));
        assert!(!scopes_disjoint(&s(&["*.rs"]), &s(&["src/a/**"])));
        assert!(!scopes_disjoint(&s(&["src/a*.rs"]), &s(&["src/ab*.rs"])));
        assert!(!scopes_disjoint(&[], &s(&["src/a/**"])));
        assert!(!scopes_disjoint(&s(&["src/a/**"]), &[]));
    }
}
