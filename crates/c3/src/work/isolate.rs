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
    let mut s = raw.trim().replace('\\', "/").to_ascii_lowercase();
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

/// Live-tree + git-admin snapshot captured before and after a worker attempt (`--isolate`).
#[derive(Debug, Clone)]
pub struct WorkerLiveSnapshot {
    pub tree: crate::consult::revision::RevisionInfo,
    pub git_admin: BTreeMap<String, String>,
}

fn git_common_dir(repo_root: &Path) -> Option<PathBuf> {
    let line = git_lines(repo_root, &["rev-parse", "--git-common-dir"])
        .into_iter()
        .next()?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    Some(if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    })
}

fn walk_git_admin_dir(cur: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
    let Ok(rd) = std::fs::read_dir(cur) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        let rel = if prefix.is_empty() {
            name_s.into_owned()
        } else {
            format!("{prefix}/{name_s}")
        };
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if is_link(&meta) {
                out.insert(rel, "<symlink>".to_string());
                continue;
            }
            if meta.is_dir() {
                walk_git_admin_dir(&path, &rel, out);
            } else if meta.is_file() {
                if let Ok(bytes) = std::fs::read(&path) {
                    out.insert(rel, c3_core::sha256_hex(&bytes));
                }
            }
        }
    }
}

fn fingerprint_git_admin(repo_root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(common) = git_common_dir(repo_root) else {
        out.insert("<missing-git-common-dir>".into(), String::new());
        return out;
    };
    for file in ["config", "HEAD", "packed-refs"] {
        let p = common.join(file);
        if let Ok(meta) = std::fs::symlink_metadata(&p) {
            if is_link(&meta) {
                out.insert(file.to_string(), "<symlink>".to_string());
            } else if meta.is_file() {
                if let Ok(bytes) = std::fs::read(&p) {
                    out.insert(file.to_string(), c3_core::sha256_hex(&bytes));
                }
            }
        }
    }
    for dir in ["hooks", "info", "refs"] {
        let d = common.join(dir);
        if d.is_dir() {
            walk_git_admin_dir(&d, dir, &mut out);
        }
    }
    out
}

/// Capture an ignored-inclusive live checkout snapshot plus shared git admin fingerprints.
pub fn capture_live_snapshot(repo_root: &Path, collab_root: &Path) -> WorkerLiveSnapshot {
    WorkerLiveSnapshot {
        tree: crate::consult::revision::revision_info_with_ignored(repo_root, Some(collab_root)),
        git_admin: fingerprint_git_admin(repo_root),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrustedApplyRecord {
    run_id: String,
    task: String,
    applied_at: String,
    base_head: String,
    entries: Vec<(String, String)>,
}

/// Private ledger directory (`<codex_home>/c3/work-ledger`, falling back to git common dir)
/// outside worker `.collab/` write access, used for repo-wide mutation locks and authenticated
/// sibling apply records.
fn repo_ledger_paths(repo_root: &Path) -> Result<(PathBuf, PathBuf), String> {
    let base = {
        let home = crate::providers::get_codex_home();
        if !home.trim().is_empty() {
            PathBuf::from(home).join("c3").join("work-ledger")
        } else if let Some(common) = git_common_dir(repo_root) {
            common.join("c3-work-ledger")
        } else {
            return Err(
                "cannot locate private ledger directory (CODEX_HOME unset and no git common dir)"
                    .into(),
            );
        }
    };
    crate::state_dir::ensure_private_dir(&base)?;
    let canon = std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
    let key = &c3_core::sha256_hex(canon.to_string_lossy().as_bytes())[..16];
    Ok((
        base.join(format!("{key}.lock")),
        base.join(format!("{key}.json")),
    ))
}

/// Repo-wide exclusive mutation lock shared across `--apply` and `--revert` of all tasks.
pub struct RepoMutationLock {
    _file: std::fs::File,
}

pub fn repo_mutation_lock(repo_root: &Path) -> Result<RepoMutationLock, String> {
    let (lock_path, _) = repo_ledger_paths(repo_root)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| {
            format!(
                "could not open repo mutation lock {}: {e}",
                lock_path.display()
            )
        })?;
    let started = std::time::Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(RepoMutationLock { _file: file }),
            Err(std::fs::TryLockError::WouldBlock) => {
                if started.elapsed() >= std::time::Duration::from_secs(10) {
                    return Err("repository mutation lock stayed busy for 10s".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => return Err(format!("could not lock repo mutation lock: {e}")),
        }
    }
}

fn read_trusted_ledger(ledger_path: &Path) -> Vec<TrustedApplyRecord> {
    let Ok(raw) = std::fs::read_to_string(ledger_path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<TrustedApplyRecord>>(&raw).unwrap_or_default()
}

fn append_trusted_apply(
    repo_root: &Path,
    task: &str,
    run_id: &str,
    applied_at: &str,
    base_head: &str,
    entries: &[(String, String)],
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut list = read_trusted_ledger(&ledger_path);
    list.retain(|r| r.run_id != run_id);
    list.push(TrustedApplyRecord {
        run_id: run_id.to_string(),
        task: task.to_string(),
        applied_at: applied_at.to_string(),
        base_head: base_head.to_string(),
        entries: entries.to_vec(),
    });
    // Retain a bounded history while keeping all recent records.
    if list.len() > 256 {
        let drop_n = list.len() - 256;
        list.drain(..drop_n);
    }
    let json = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    write_and_sync(&ledger_path, &json)
}

/// Filter out live-tree paths legitimately written by C3 `--apply` for a sibling isolated run
/// authenticated by the private `work-ledger` AND its `journal.json`, disjoint from `self_scope`,
/// and matching non-empty `post_live_hash`.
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
    let Ok(self_start_ts) = chrono::DateTime::parse_from_rfc3339(self_started) else {
        return paths;
    };
    let Ok((_, ledger_path)) = repo_ledger_paths(repo_root) else {
        return paths;
    };
    let ledger = read_trusted_ledger(&ledger_path);
    if ledger.is_empty() {
        return paths;
    }
    let Ok(dirs) = super::record::run_dirs(work_root) else {
        return paths;
    };
    let mut journals: BTreeMap<String, ApplyJournal> = BTreeMap::new();
    for (_, dir) in dirs {
        let jpath = dir.join(BACKUP_DIR_NAME).join(JOURNAL_FILE_NAME);
        if let Ok(raw) = std::fs::read(&jpath) {
            if let Ok(j) = serde_json::from_slice::<ApplyJournal>(&raw) {
                journals.insert(j.run_id.clone(), j);
            }
        }
    }
    let mut legitimate: BTreeSet<String> = BTreeSet::new();
    for rec in ledger {
        if rec.run_id == self_id {
            continue;
        }
        let Ok(ap) = chrono::DateTime::parse_from_rfc3339(&rec.applied_at) else {
            continue;
        };
        if ap < self_start_ts {
            continue;
        }
        let Some(journal) = journals.get(&rec.run_id) else {
            continue;
        };
        if journal.state != "applied"
            || journal.run_id != rec.run_id
            || journal.base_head != rec.base_head
        {
            continue;
        }
        for (path, post_hash) in &rec.entries {
            if post_hash.is_empty() {
                continue;
            }
            let p_slice = [path.clone()];
            if !scopes_disjoint(&p_slice, self_scope) {
                continue;
            }
            let journal_agrees = journal
                .entries
                .iter()
                .any(|e| &e.path == path && &e.post_live_hash == post_hash);
            if !journal_agrees {
                continue;
            }
            let live_now = hash_of(repo_root, path);
            if !live_now.is_empty() && &live_now == post_hash {
                legitimate.insert(path.clone());
            }
        }
    }
    paths
        .into_iter()
        .filter(|p| !legitimate.contains(p))
        .collect()
}

/// Detect fail-closed live-checkout and shared-`.git` tampering between two [`WorkerLiveSnapshot`]s.
#[allow(clippy::too_many_arguments)]
pub fn detect_live_tamper(
    work_root: &Path,
    repo_root: &Path,
    before: &WorkerLiveSnapshot,
    after: &WorkerLiveSnapshot,
    self_id: &str,
    self_started: &str,
    self_scope: &[String],
) -> Vec<String> {
    let mut hits: Vec<String> = Vec::new();
    if before.tree.tree_sha256.is_empty() || after.tree.tree_sha256.is_empty() {
        hits.push("<incomplete-live-snapshot>".to_string());
    }
    // Check shared .git admin directory (config, HEAD, hooks, info, refs).
    for (k, v) in &before.git_admin {
        if after.git_admin.get(k) != Some(v) {
            hits.push(format!(".git/{k}"));
        }
    }
    for k in after.git_admin.keys() {
        if !before.git_admin.contains_key(k) {
            hits.push(format!(".git/{k}"));
        }
    }

    let cmp = crate::engines::tree_check::compare(&before.tree, &after.tree);
    if !cmp.revision_moved.is_empty() {
        hits.push("<git-head-moved>".to_string());
    }
    if cmp.changed && cmp.paths.is_empty() {
        hits.push("<unattributed-live-change>".to_string());
    } else if !cmp.paths.is_empty() {
        let kept = filter_sibling_applied_paths(
            work_root,
            repo_root,
            self_id,
            self_started,
            self_scope,
            cmp.paths,
        );
        hits.extend(kept);
    }
    hits.sort();
    hits.dedup();
    hits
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
    /// Intended post-apply worker hash captured at Phase 1 preflight (`worker_end_hashes`).
    #[serde(default)]
    pub intended_post_hash: String,
    /// Live content hash (`git hash-object` or `"<absent>"`) verified right after `--apply`.
    pub post_live_hash: String,
    /// Relative path inside `<rec_dir>/.apply-backup/` where pre-apply bytes live (`None` if
    /// the live file did not exist before `--apply`).
    #[serde(default)]
    pub backup_rel: Option<String>,
    /// SHA-256 hex digest of backup bytes in `backup_rel` (empty when `backup_rel` is `None`).
    #[serde(default)]
    pub backup_sha256: String,
    /// Optional Unix permission mode (`0o...`) preserved on pre-apply file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_mode: Option<u32>,
    /// Optional Unix permission mode (`0o...`) preserved on worker file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_mode: Option<u32>,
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

#[cfg(unix)]
fn read_unix_mode(path: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::symlink_metadata(path)
        .ok()
        .map(|m| m.permissions().mode())
}

#[cfg(not(unix))]
fn read_unix_mode(_path: &Path) -> Option<u32> {
    None
}

#[cfg(unix)]
fn mode_to_cap_perm(mode: Option<u32>) -> Option<cap_std::fs::Permissions> {
    use std::os::unix::fs::PermissionsExt;
    mode.map(|m| cap_std::fs::Permissions::from_std(std::fs::Permissions::from_mode(m)))
}

#[cfg(not(unix))]
fn mode_to_cap_perm(_mode: Option<u32>) -> Option<cap_std::fs::Permissions> {
    None
}

/// Publish raw `bytes` (and optional Unix mode) to `rel` inside `root` atomically without following links.
fn publish_under_root_with_mode(
    root: &Root,
    rel: &str,
    bytes: &[u8],
    mode: Option<u32>,
) -> Result<(), String> {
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
        permissions: mode_to_cap_perm(mode),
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

fn publish_under_root(root: &Root, rel: &str, bytes: &[u8]) -> Result<(), String> {
    publish_under_root_with_mode(root, rel, bytes, None)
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
                let mode = read_unix_mode(&live_path);
                let bytes = read_bytes_under_root(&live_root, &rel)?;
                publish_under_root_with_mode(wt_root, &rel, &bytes, mode)?;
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

/// Validate that `worktree_path` matches C3 worker worktree shape AND sits directly under OS temp.
pub(crate) fn validate_worker_worktree_shape(worktree_path: &Path) -> Result<String, String> {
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
    let parent = worktree_path
        .parent()
        .ok_or_else(|| format!("worktree `{}` has no parent dir", worktree_path.display()))?;
    let canon_parent = std::fs::canonicalize(parent).map_err(|e| {
        format!(
            "worktree `{}` parent cannot be resolved ({e})",
            worktree_path.display()
        )
    })?;
    let canon_temp = std::fs::canonicalize(std::env::temp_dir())
        .map_err(|e| format!("temp dir cannot be resolved ({e})"))?;
    if canon_parent != canon_temp {
        return Err(format!(
            "worktree `{}` is outside OS temp directory `{}`; refusing cleanup",
            worktree_path.display(),
            std::env::temp_dir().display()
        ));
    }
    Ok(name.to_string())
}

/// Verify that `worktree_path` is a real (non-link) C3 worker worktree under temp AND registered to
/// `repo_root`'s git common dir.
pub(crate) fn validate_worker_worktree_dir_for_repo(
    repo_root: &Path,
    worktree_path: &Path,
) -> Result<(), String> {
    let name = validate_worker_worktree_shape(worktree_path)?;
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
    let dot_git = worktree_path.join(".git");
    let git_meta = std::fs::symlink_metadata(&dot_git).map_err(|e| {
        format!(
            "worker worktree `{}` has no `.git` worktree link file ({e})",
            worktree_path.display()
        )
    })?;
    if is_link(&git_meta) || !git_meta.is_file() {
        return Err(format!(
            "worker worktree `{}` `.git` entry is not a regular file",
            worktree_path.display()
        ));
    }
    let git_text = std::fs::read_to_string(&dot_git).map_err(|e| {
        format!(
            "cannot read `.git` inside `{}` ({e})",
            worktree_path.display()
        )
    })?;
    let gitdir_raw = git_text
        .lines()
        .find_map(|l| l.trim().strip_prefix("gitdir:"))
        .map(str::trim)
        .ok_or_else(|| {
            format!(
                "worker worktree `{}` `.git` missing gitdir pointer",
                worktree_path.display()
            )
        })?;
    let gitdir_path = if Path::new(gitdir_raw).is_absolute() {
        PathBuf::from(gitdir_raw)
    } else {
        worktree_path.join(gitdir_raw)
    };
    let canon_gitdir = std::fs::canonicalize(&gitdir_path).map_err(|e| {
        format!(
            "worker worktree `{}` gitdir target cannot be resolved ({e})",
            worktree_path.display()
        )
    })?;
    let common = git_common_dir(repo_root)
        .ok_or_else(|| "cannot resolve repo git common dir".to_string())?;
    let canon_wt_admin =
        std::fs::canonicalize(common.join("worktrees").join(&name)).map_err(|e| {
            format!(
                "worker worktree `{}` is not registered under this repo's git worktrees ({e})",
                worktree_path.display()
            )
        })?;
    if canon_gitdir != canon_wt_admin {
        return Err(format!(
            "worker worktree `{}` belongs to a different repository; refusing operation",
            worktree_path.display()
        ));
    }
    Ok(())
}

/// Backward-compatible shape check for resume path resolution when `repo_root` is already matched.
pub(crate) fn validate_worker_worktree_dir(worktree_path: &Path) -> Result<(), String> {
    let _ = validate_worker_worktree_shape(worktree_path)?;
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

fn safely_cleanup_verified_worktree(repo_root: &Path, wt_path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(wt_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            validate_worker_worktree_shape(wt_path)?;
            Ok(())
        }
        Err(e) => Err(format!(
            "worker worktree `{}` cannot be inspected ({e})",
            wt_path.display()
        )),
        Ok(_) => {
            validate_worker_worktree_dir_for_repo(repo_root, wt_path)?;
            clear_worker_keep(wt_path);
            if !remove_throwaway_worktree(repo_root, wt_path) {
                return Err(format!(
                    "failed to remove verified worker worktree `{}`",
                    wt_path.display()
                ));
            }
            Ok(())
        }
    }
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

/// Return `true` when `rec_dir` holds an interrupted `--apply` journal (`state == "applying"`).
pub(crate) fn has_interrupted_apply_journal(rec_dir: &Path) -> bool {
    let j_path = rec_dir.join(BACKUP_DIR_NAME).join(JOURNAL_FILE_NAME);
    let Ok(raw) = std::fs::read(j_path) else {
        return false;
    };
    let Ok(j) = serde_json::from_slice::<ApplyJournal>(&raw) else {
        return false;
    };
    j.state == "applying"
}

/// Atomically and journal-backed apply the isolated worker run `rec_dir` onto `repo_root`.
pub fn apply_run(
    repo_root: &Path,
    collab_root: &Path,
    work_root: &Path,
    rec_dir: &Path,
) -> Result<RunRecord, String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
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
    if !rec.scope_violations.is_empty() {
        return Err(format!(
            "work run {} has out-of-scope changes ({}); refusing --apply (use --discard --discard-reason out_of_scope)",
            rec.id,
            rec.scope_violations.join(", ")
        ));
    }
    if rec.check.as_ref().is_some_and(|c| !c.passed) {
        return Err(format!(
            "work run {} failed verification check; refusing --apply (use --discard --discard-reason check_failed)",
            rec.id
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

    let backup_dir = rec_dir.join(BACKUP_DIR_NAME);
    let journal_path = backup_dir.join(JOURNAL_FILE_NAME);
    if journal_path.exists() {
        let raw = std::fs::read(&journal_path).map_err(|e| {
            format!(
                "cannot read existing apply journal {} ({e})",
                journal_path.display()
            )
        })?;
        let existing: ApplyJournal = serde_json::from_slice(&raw).map_err(|e| {
            format!(
                "corrupt existing apply journal {}: {e}",
                journal_path.display()
            )
        })?;
        if existing.run_id != rec.id {
            return Err(format!(
                "apply journal run_id '{}' does not match '{}'",
                existing.run_id, rec.id
            ));
        }
        if existing.state == "applying" {
            return Err(format!(
                "interrupted --apply transaction found for {}; run --revert --id {} to recover",
                rec.id, rec.id
            ));
        }
        if existing.state == "applied" {
            for e in &existing.entries {
                let actual = hash_of(repo_root, &e.path);
                if e.post_live_hash.is_empty() || actual != e.post_live_hash {
                    return Err(format!(
                        "apply journal is 'applied' but live `{}` drifted (expected {}, found {actual}); inspect before retrying",
                        e.path, e.post_live_hash
                    ));
                }
            }
            let ledger_entries: Vec<(String, String)> = existing
                .entries
                .iter()
                .map(|e| (e.path.clone(), e.post_live_hash.clone()))
                .collect();
            let applied_at = super::iso_now();
            append_trusted_apply(
                repo_root,
                &rec.task,
                &rec.id,
                &applied_at,
                &rec.base_head,
                &ledger_entries,
            )?;
            rec.apply_state = "applied".to_string();
            rec.applied_at = applied_at;
            if let Some(arena) = rec.arena.as_mut() {
                arena.apply_state = "applied".to_string();
            }
            write_record(rec_dir, &rec)?;
            if !rec.worktree_path.is_empty() {
                safely_cleanup_verified_worktree(repo_root, Path::new(&rec.worktree_path))?;
            }
            return Ok(rec);
        }
    }

    let wt_path = PathBuf::from(&rec.worktree_path);
    validate_worker_worktree_dir_for_repo(repo_root, &wt_path)?;
    let collab_rel = collab_rel_prefix(repo_root, collab_root);

    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
    let wt_root = Root::open(&wt_path)
        .map_err(|e| format!("worktree {} {}", wt_path.display(), e.words()))?;

    // Phase 1: preflight every live & retained worker path before mutating a single file.
    struct PlannedOp {
        rel: String,
        kind: String,
        pre_live_hash: String,
        intended_post_hash: String,
        live_bytes: Option<Vec<u8>>,
        worker_bytes: Option<Vec<u8>>,
        pre_mode: Option<u32>,
        post_mode: Option<u32>,
    }
    let mut ops: Vec<PlannedOp> = Vec::with_capacity(rec.files_changed.len());
    let mut conflicts: Vec<String> = Vec::new();
    for rel in &rec.files_changed {
        validate_safe_rel_path(rel, &collab_rel)?;
        check_no_symlink_along(repo_root, rel)?;
        check_no_symlink_along(&wt_path, rel)?;

        let expected_live = expected_pre_live_hash(repo_root, &rec, rel);
        let actual_live = hash_of(repo_root, rel);
        if actual_live.is_empty() || actual_live != expected_live {
            conflicts.push(format!(
                "{rel} (expected live {expected_live}, found {})",
                if actual_live.is_empty() {
                    "<hash-error>"
                } else {
                    &actual_live
                }
            ));
            continue;
        }
        let expected_worker = rec.worker_end_hashes.get(rel).ok_or_else(|| {
            format!(
                "work run {} missing recorded worker_end_hashes for `{rel}`; refusing --apply",
                rec.id
            )
        })?;
        let worker_hash = hash_of(&wt_path, rel);
        if expected_worker.is_empty() || worker_hash.is_empty() || &worker_hash != expected_worker {
            conflicts.push(format!(
                "{rel} (retained worker output drifted: expected {expected_worker}, found {})",
                if worker_hash.is_empty() {
                    "<hash-error>"
                } else {
                    &worker_hash
                }
            ));
            continue;
        }
        let pre_exists = actual_live != "<absent>";
        let live_bytes = if pre_exists {
            Some(read_bytes_under_root(&live_root, rel)?)
        } else {
            None
        };
        let pre_mode = if pre_exists {
            read_unix_mode(&repo_root.join(rel))
        } else {
            None
        };

        let (kind, worker_bytes, post_mode) = if worker_hash == "<absent>" {
            ("deleted".to_string(), None, None)
        } else {
            let bytes = read_bytes_under_root(&wt_root, rel)?;
            let pm = read_unix_mode(&wt_path.join(rel));
            let kind = if pre_exists { "modified" } else { "added" };
            (kind.to_string(), Some(bytes), pm)
        };
        ops.push(PlannedOp {
            rel: rel.clone(),
            kind,
            pre_live_hash: actual_live,
            intended_post_hash: worker_hash,
            live_bytes,
            worker_bytes,
            pre_mode,
            post_mode,
        });
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "--apply conflict preflight refused (live or worker output mismatch): {}",
            conflicts.join("; ")
        ));
    }

    // Phase 2: write backup bytes + journal (state="applying") durably before touching live checkout.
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
        let (backup_rel, backup_sha256) = if let Some(bytes) = &op.live_bytes {
            let name = format!("{PRE_BACKUP_SUBDIR}/{idx}.bin");
            let dst = backup_dir.join(&name);
            let mut f = std::fs::File::create(&dst)
                .map_err(|e| format!("could not write backup {}: {e}", dst.display()))?;
            f.write_all(bytes)
                .map_err(|e| format!("could not write backup {}: {e}", dst.display()))?;
            f.sync_all()
                .map_err(|e| format!("could not sync backup {}: {e}", dst.display()))?;
            (Some(name), c3_core::sha256_hex(bytes))
        } else {
            (None, String::new())
        };
        journal.entries.push(ApplyEntry {
            path: op.rel.clone(),
            kind: op.kind.clone(),
            pre_live_hash: op.pre_live_hash.clone(),
            intended_post_hash: op.intended_post_hash.clone(),
            post_live_hash: String::new(),
            backup_rel,
            backup_sha256,
            pre_mode: op.pre_mode,
            post_mode: op.post_mode,
        });
    }
    write_and_sync(
        &journal_path,
        &serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?,
    )?;

    // Phase 3: apply into live checkout; roll back in reverse order on any write failure,
    // propagating rollback errors and reconciling journal state cleanly.
    let mut applied_indices: Vec<usize> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let cur_live = hash_of(repo_root, &op.rel);
        let step_res = if cur_live != op.pre_live_hash {
            Err(format!(
                "concurrent modification on `{}` (expected {}, found {cur_live})",
                op.rel, op.pre_live_hash
            ))
        } else {
            match &op.worker_bytes {
                Some(bytes) => {
                    publish_under_root_with_mode(&live_root, &op.rel, bytes, op.post_mode)
                }
                None => remove_under_root(&live_root, &op.rel),
            }
        };
        if let Err(err) = step_res {
            let mut rb_errs: Vec<String> = Vec::new();
            for &prev in applied_indices.iter().rev() {
                let rollback_op = &ops[prev];
                let rb = match &rollback_op.live_bytes {
                    Some(b) => publish_under_root_with_mode(
                        &live_root,
                        &rollback_op.rel,
                        b,
                        rollback_op.pre_mode,
                    ),
                    None => remove_under_root(&live_root, &rollback_op.rel),
                };
                if let Err(e) = rb {
                    rb_errs.push(format!("{}: {e}", rollback_op.rel));
                }
            }
            if rb_errs.is_empty() {
                journal.state = "rolled_back".to_string();
                let _ = write_and_sync(
                    &journal_path,
                    &serde_json::to_vec_pretty(&journal).unwrap_or_default(),
                );
                return Err(format!(
                    "--apply failed on `{}` and rolled back cleanly: {err}",
                    op.rel
                ));
            } else {
                return Err(format!(
                    "--apply failed on `{}` ({err}) and rollback hit error(s) ({}); run --revert --id {} to recover",
                    op.rel,
                    rb_errs.join("; "),
                    rec.id
                ));
            }
        }
        applied_indices.push(idx);
    }

    for (idx, op) in ops.iter().enumerate() {
        let post_h = hash_of(repo_root, &op.rel);
        if post_h.is_empty() || post_h != op.intended_post_hash {
            return Err(format!(
                "--apply post-write verification mismatch on `{}` (expected {}, found {}); run --revert --id {} to recover",
                op.rel, op.intended_post_hash, post_h, rec.id
            ));
        }
        journal.entries[idx].post_live_hash = post_h;
    }
    journal.state = "applied".to_string();
    write_and_sync(
        &journal_path,
        &serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?,
    )?;

    let applied_at = super::iso_now();
    let ledger_entries: Vec<(String, String)> = journal
        .entries
        .iter()
        .map(|e| (e.path.clone(), e.post_live_hash.clone()))
        .collect();
    append_trusted_apply(
        repo_root,
        &rec.task,
        &rec.id,
        &applied_at,
        &rec.base_head,
        &ledger_entries,
    )?;

    rec.apply_state = "applied".to_string();
    rec.applied_at = applied_at;
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "applied".to_string();
    }
    write_record(rec_dir, &rec)?;

    drop(wt_root);
    safely_cleanup_verified_worktree(repo_root, &wt_path)?;
    Ok(rec)
}

/// Verify backups and hashes first, then cleanly revert an applied or interrupted (`applying`)
/// isolated work run from its journal.
pub fn revert_run(
    repo_root: &Path,
    collab_root: &Path,
    work_root: &Path,
    rec_dir: &Path,
) -> Result<RunRecord, String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let _lock = admission_lock(work_root)?;
    let mut rec =
        read_record(rec_dir)?.ok_or_else(|| format!("no work record in {}", rec_dir.display()))?;
    if !rec.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }
    let backup_dir = rec_dir.join(BACKUP_DIR_NAME);
    let journal_path = backup_dir.join(JOURNAL_FILE_NAME);
    let raw = std::fs::read(&journal_path)
        .map_err(|e| format!("cannot read apply journal {} ({e})", journal_path.display()))?;
    let mut journal: ApplyJournal = serde_json::from_slice(&raw)
        .map_err(|e| format!("corrupt apply journal {}: {e}", journal_path.display()))?;
    if journal.version != 1 || journal.run_id != rec.id {
        return Err(format!(
            "apply journal identity mismatch (version={}, run_id='{}', expected '{}')",
            journal.version, journal.run_id, rec.id
        ));
    }
    let is_recovery = journal.state == "applying";
    if !is_recovery && (rec.apply_state != "applied" || journal.state != "applied") {
        return Err(format!(
            "work run {} has apply_state '{}' (journal '{}'); only applied or interrupted applying runs can be reverted",
            rec.id, rec.apply_state, journal.state
        ));
    }
    let changed: Vec<String> = journal.entries.iter().map(|e| e.path.clone()).collect();
    ensure_no_conflicting_live_runs_for_mutation(
        work_root, rec_dir, &rec.id, &changed, "--revert",
    )?;

    let collab_rel = collab_rel_prefix(repo_root, collab_root);
    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
    let backup_root = Root::open(&backup_dir).map_err(|e| {
        format!(
            "cannot open backup dir {} ({})",
            backup_dir.display(),
            e.words()
        )
    })?;

    struct PlannedRevert {
        path: String,
        pre_live_hash: String,
        restore_bytes: Option<Vec<u8>>,
        restore_mode: Option<u32>,
        rollback_bytes: Option<Vec<u8>>,
        rollback_mode: Option<u32>,
    }

    let mut plan: Vec<PlannedRevert> = Vec::with_capacity(journal.entries.len());
    let mut conflicts: Vec<String> = Vec::new();
    for entry in &journal.entries {
        validate_safe_rel_path(&entry.path, &collab_rel)?;
        check_no_symlink_along(repo_root, &entry.path)?;

        let restore_bytes = if entry.pre_live_hash == "<absent>" {
            None
        } else {
            let rel = entry
                .backup_rel
                .as_deref()
                .ok_or_else(|| format!("journal entry for `{}` missing backup_rel", entry.path))?;
            validate_safe_rel_path(rel, "")?;
            let bytes = read_bytes_under_root(&backup_root, rel)?;
            if !entry.backup_sha256.is_empty() && c3_core::sha256_hex(&bytes) != entry.backup_sha256
            {
                return Err(format!(
                    "--revert refused: backup checksum mismatch for `{}`",
                    entry.path
                ));
            }
            Some(bytes)
        };

        let actual = hash_of(repo_root, &entry.path);
        if actual.is_empty() {
            conflicts.push(format!("{} (hash check failed)", entry.path));
            continue;
        }
        if is_recovery {
            if actual == entry.pre_live_hash {
                // This entry was not mutated before the crash; nothing to revert.
                continue;
            }
            if !entry.intended_post_hash.is_empty() && actual != entry.intended_post_hash {
                conflicts.push(format!(
                    "{} (expected interrupted post {}, found {actual})",
                    entry.path, entry.intended_post_hash
                ));
                continue;
            }
        } else if entry.post_live_hash.is_empty() || actual != entry.post_live_hash {
            conflicts.push(format!(
                "{} (expected post-apply {}, found {actual})",
                entry.path, entry.post_live_hash
            ));
            continue;
        }

        let rollback_bytes = if actual == "<absent>" {
            None
        } else {
            Some(read_bytes_under_root(&live_root, &entry.path)?)
        };
        let rollback_mode = if actual == "<absent>" {
            None
        } else {
            read_unix_mode(&repo_root.join(&entry.path))
        };
        plan.push(PlannedRevert {
            path: entry.path.clone(),
            pre_live_hash: entry.pre_live_hash.clone(),
            restore_bytes,
            restore_mode: entry.pre_mode,
            rollback_bytes,
            rollback_mode,
        });
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "--revert refused (live files modified after --apply): {}",
            conflicts.join("; ")
        ));
    }

    let mut reverted_indices: Vec<usize> = Vec::with_capacity(plan.len());
    for (idx, item) in plan.iter().enumerate().rev() {
        let res = match &item.restore_bytes {
            Some(bytes) => {
                publish_under_root_with_mode(&live_root, &item.path, bytes, item.restore_mode)
            }
            None => remove_under_root(&live_root, &item.path),
        };
        if let Err(err) = res {
            let mut rb_errs: Vec<String> = Vec::new();
            for &done_idx in reverted_indices.iter().rev() {
                let prev = &plan[done_idx];
                let rb = match &prev.rollback_bytes {
                    Some(b) => {
                        publish_under_root_with_mode(&live_root, &prev.path, b, prev.rollback_mode)
                    }
                    None => remove_under_root(&live_root, &prev.path),
                };
                if let Err(e) = rb {
                    rb_errs.push(format!("{}: {e}", prev.path));
                }
            }
            return if rb_errs.is_empty() {
                Err(format!(
                    "--revert failed on `{}` and restored pre-revert state: {err}",
                    item.path
                ))
            } else {
                Err(format!(
                    "--revert failed on `{}` ({err}) and rollback hit error(s): {}",
                    item.path,
                    rb_errs.join("; ")
                ))
            };
        }
        reverted_indices.push(idx);
    }
    for item in &plan {
        let actual = hash_of(repo_root, &item.path);
        if actual != item.pre_live_hash {
            return Err(format!(
                "--revert post-restore hash mismatch on `{}` (expected {}, found {actual})",
                item.path, item.pre_live_hash
            ));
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
        safely_cleanup_verified_worktree(repo_root, Path::new(&rec.worktree_path))?;
    }
    Ok(rec)
}

/// Discard an unapplied isolated work run, remove its verified retained worktree, and record reason.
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
    let journal_path = rec_dir.join(BACKUP_DIR_NAME).join(JOURNAL_FILE_NAME);
    if journal_path.exists() {
        if let Ok(raw) = std::fs::read(&journal_path) {
            if let Ok(j) = serde_json::from_slice::<ApplyJournal>(&raw) {
                if j.state == "applying" {
                    return Err(format!(
                        "work run {} has an interrupted --apply transaction in state 'applying'; run --revert --id {} before discarding",
                        rec.id, rec.id
                    ));
                }
            }
        }
    }
    if !rec.worktree_path.is_empty() {
        safely_cleanup_verified_worktree(repo_root, Path::new(&rec.worktree_path))?;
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
        assert!(!scopes_disjoint(&s(&["Src/a/**"]), &s(&["src/a/**"])));
        assert!(!scopes_disjoint(&[], &s(&["src/a/**"])));
        assert!(!scopes_disjoint(&s(&["src/a/**"]), &[]));
    }
}
