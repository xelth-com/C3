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
const JOURNAL_VERSION: u32 = 2;
const LEDGER_VERSION: u32 = 2;
const WORKTREE_OWNER_FILE: &str = "c3-work-owner";
/// Non-empty sentinel basis passed to `contain::publish_exchange` when expecting target absence,
/// so even an existing 0-byte file produces `kept: Some(_)` rather than quietly matching empty.
const ABSENT_SENTINEL_BASIS: &[u8] = b"__c3_absent_exchange_sentinel_v2_9f3a__";

/// Live-tree + git-admin + Unix-mode snapshot captured before and after a worker attempt.
#[derive(Debug, Clone)]
pub struct WorkerLiveSnapshot {
    pub tree: crate::consult::revision::RevisionInfo,
    pub git_admin: BTreeMap<String, String>,
    pub live_modes: BTreeMap<String, u32>,
}

fn git_dir_for(repo_root: &Path, flag: &str) -> Result<PathBuf, String> {
    let line = git_lines(repo_root, &["rev-parse", flag])
        .into_iter()
        .next()
        .ok_or_else(|| format!("git rev-parse {flag} returned empty output"))?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err(format!("git rev-parse {flag} returned blank path"));
    }
    let p = Path::new(trimmed);
    Ok(if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    })
}

fn git_common_dir(repo_root: &Path) -> Option<PathBuf> {
    git_dir_for(repo_root, "--git-common-dir").ok()
}

fn walk_git_admin_dir(
    cur: &Path,
    prefix: &str,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let rd = std::fs::read_dir(cur)
        .map_err(|e| format!("cannot read git admin dir {}: {e}", cur.display()))?;
    for entry in rd {
        let entry =
            entry.map_err(|e| format!("cannot iterate git admin dir {}: {e}", cur.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        let rel = if prefix.is_empty() {
            name_s.into_owned()
        } else {
            format!("{prefix}/{name_s}")
        };
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|e| format!("cannot inspect git admin entry {}: {e}", path.display()))?;
        if is_link(&meta) {
            out.insert(rel, "<symlink>".to_string());
            continue;
        }
        if meta.is_dir() {
            walk_git_admin_dir(&path, &rel, out)?;
        } else if meta.is_file() {
            let bytes = std::fs::read(&path)
                .map_err(|e| format!("cannot read git admin file {}: {e}", path.display()))?;
            out.insert(rel, c3_core::sha256_hex(&bytes));
        } else {
            return Err(format!(
                "unexpected non-file git admin entry {}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn fingerprint_git_admin(repo_root: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let common = git_dir_for(repo_root, "--git-common-dir")?;
    let canon_common = std::fs::canonicalize(&common).unwrap_or_else(|_| common.clone());
    for file in ["config", "HEAD", "packed-refs"] {
        let p = common.join(file);
        match std::fs::symlink_metadata(&p) {
            Ok(meta) => {
                if is_link(&meta) {
                    out.insert(file.to_string(), "<symlink>".to_string());
                } else if meta.is_file() {
                    let bytes = std::fs::read(&p)
                        .map_err(|e| format!("cannot read {}: {e}", p.display()))?;
                    out.insert(file.to_string(), c3_core::sha256_hex(&bytes));
                } else {
                    return Err(format!("unexpected file type at {}", p.display()));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot inspect {}: {e}", p.display())),
        }
    }
    for dir in ["hooks", "info", "refs"] {
        let d = common.join(dir);
        match std::fs::symlink_metadata(&d) {
            Ok(meta) => {
                if is_link(&meta) {
                    out.insert(dir.to_string(), "<symlink>".to_string());
                } else if meta.is_dir() {
                    walk_git_admin_dir(&d, dir, &mut out)?;
                } else {
                    return Err(format!("expected directory at {}", d.display()));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot inspect {}: {e}", d.display())),
        }
    }
    // When running from a linked worktree checkout, also monitor per-worktree git admin files.
    let git_dir = git_dir_for(repo_root, "--git-dir")?;
    let canon_git_dir = std::fs::canonicalize(&git_dir).unwrap_or_else(|_| git_dir.clone());
    if canon_git_dir != canon_common {
        for file in ["HEAD", "config", "index"] {
            let p = git_dir.join(file);
            match std::fs::symlink_metadata(&p) {
                Ok(meta) => {
                    if is_link(&meta) {
                        out.insert(format!("wt-admin/{file}"), "<symlink>".to_string());
                    } else if meta.is_file() {
                        let bytes = std::fs::read(&p)
                            .map_err(|e| format!("cannot read {}: {e}", p.display()))?;
                        out.insert(format!("wt-admin/{file}"), c3_core::sha256_hex(&bytes));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot inspect {}: {e}", p.display())),
            }
        }
    }
    Ok(out)
}

#[cfg(unix)]
fn capture_live_modes(
    repo_root: &Path,
    content: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, u32>, String> {
    use std::os::unix::fs::PermissionsExt;
    let mut modes = BTreeMap::new();
    for rel in content.keys() {
        let p = repo_root.join(rel);
        match std::fs::symlink_metadata(&p) {
            Ok(meta) => {
                modes.insert(rel.clone(), meta.permissions().mode() & 0o777);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot inspect live mode of `{rel}` ({e})")),
        }
    }
    Ok(modes)
}

#[cfg(not(unix))]
fn capture_live_modes(
    _repo_root: &Path,
    _content: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, u32>, String> {
    Ok(BTreeMap::new())
}

/// Capture a fail-closed, ignored-inclusive live checkout snapshot plus git admin fingerprints.
pub fn capture_live_snapshot(
    repo_root: &Path,
    collab_root: &Path,
) -> Result<WorkerLiveSnapshot, String> {
    let tree = crate::consult::revision::revision_info_with_ignored(repo_root, Some(collab_root));
    if tree.tree_sha256.is_empty() {
        return Err("incomplete live tree snapshot (empty tree digest)".into());
    }
    if tree.fingerprint_note.contains("unreadable")
        || tree.content.values().any(|v| v == "unreadable")
    {
        return Err(format!(
            "incomplete live tree snapshot ({})",
            if tree.fingerprint_note.is_empty() {
                "unreadable working-tree entry"
            } else {
                &tree.fingerprint_note
            }
        ));
    }
    let git_admin = fingerprint_git_admin(repo_root)?;
    let live_modes = capture_live_modes(repo_root, &tree.content)?;
    Ok(WorkerLiveSnapshot {
        tree,
        git_admin,
        live_modes,
    })
}

/// Coordinator-owned immutable run metadata stored in `<codex home>/c3/work-ledger/<repo>.json`
/// outside worker `.collab/` write access (`F07-1`, `F07-2`, `F07-11`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrustedRunRecord {
    pub task: String,
    pub run_id: String,
    pub generation: String,
    pub isolated: bool,
    pub base_head: String,
    pub worktree_path: String,
    pub worktree_git_admin: String,
    #[serde(default)]
    pub scope: Vec<String>,
    #[serde(default)]
    pub check_cmd: String,
    #[serde(default)]
    pub max_self_fix: u32,
    #[serde(default)]
    pub overlay_hashes: BTreeMap<String, String>,
    #[serde(default)]
    pub overlay_fingerprints: BTreeMap<String, String>,
    #[serde(default)]
    pub verified_files: Vec<String>,
    #[serde(default)]
    pub verified_fingerprints: BTreeMap<String, String>,
    #[serde(default)]
    pub check_passed: Option<bool>,
    #[serde(default)]
    pub tampered: bool,
    #[serde(default)]
    pub scope_violations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrustedApplyRecord {
    run_id: String,
    task: String,
    #[serde(default)]
    generation: String,
    applied_at: String,
    base_head: String,
    /// `(path, post_live_hash, post_live_fp)`
    entries: Vec<(String, String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct WorkLedger {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    runs: Vec<TrustedRunRecord>,
    #[serde(default)]
    applies: Vec<TrustedApplyRecord>,
}

/// Private ledger directory (`<codex_home>/c3/work-ledger`, falling back to git common dir)
/// outside worker `.collab/` write access, used for repo-wide mutation locks and coordinator
/// trusted run/apply state.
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

/// Repo-wide exclusive mutation lock shared across `--apply`, `--revert`, `--discard`, and
/// trusted ledger updates of all tasks in a repository.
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

fn read_trusted_ledger(ledger_path: &Path) -> Result<WorkLedger, String> {
    match std::fs::symlink_metadata(ledger_path) {
        Ok(m) if is_link(&m) => {
            return Err(format!(
                "refusing symlinked work-ledger {}",
                ledger_path.display()
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(WorkLedger {
                version: LEDGER_VERSION,
                runs: Vec::new(),
                applies: Vec::new(),
            });
        }
        Err(e) => {
            return Err(format!(
                "cannot inspect work-ledger {}: {e}",
                ledger_path.display()
            ));
        }
    }
    let raw = std::fs::read_to_string(ledger_path)
        .map_err(|e| format!("cannot read work-ledger {}: {e}", ledger_path.display()))?;
    let mut ledger: WorkLedger = serde_json::from_str(&raw)
        .map_err(|e| format!("corrupt work-ledger {}: {e}", ledger_path.display()))?;
    if ledger.version == 0 {
        ledger.version = LEDGER_VERSION;
    }
    Ok(ledger)
}

fn write_trusted_ledger(ledger_path: &Path, ledger: &WorkLedger) -> Result<(), String> {
    let dir = ledger_path
        .parent()
        .ok_or_else(|| "work-ledger path missing parent".to_string())?;
    let leaf = ledger_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "work-ledger path missing filename".to_string())?;
    let root = Root::open(dir).map_err(|e| format!("ledger dir {}", e.words()))?;
    let json = serde_json::to_vec_pretty(ledger).map_err(|e| e.to_string())?;
    publish_under_root(&root, leaf, &json)
}

pub fn register_trusted_run(repo_root: &Path, rec: TrustedRunRecord) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    ledger
        .runs
        .retain(|r| !(r.task == rec.task && r.run_id == rec.run_id));
    ledger.runs.push(rec);
    if ledger.runs.len() > 512 {
        let drop_n = ledger.runs.len() - 512;
        ledger.runs.drain(..drop_n);
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

#[allow(clippy::too_many_arguments)]
pub fn update_trusted_run_verification(
    repo_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    verified_files: Vec<String>,
    verified_fingerprints: BTreeMap<String, String>,
    check_passed: Option<bool>,
    tampered: bool,
    scope_violations: Vec<String>,
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| r.task == task && r.run_id == run_id && r.generation == generation)
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} (generation mismatch or unregistered)")
        })?;
    row.verified_files = verified_files;
    row.verified_fingerprints = verified_fingerprints;
    row.check_passed = check_passed;
    row.tampered = row.tampered || tampered;
    row.scope_violations = scope_violations;
    write_trusted_ledger(&ledger_path, &ledger)
}

pub fn load_trusted_run(
    repo_root: &Path,
    task: &str,
    run_id: &str,
) -> Result<TrustedRunRecord, String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let ledger = read_trusted_ledger(&ledger_path)?;
    ledger
        .runs
        .into_iter()
        .find(|r| r.task == task && r.run_id == run_id)
        .ok_or_else(|| {
            format!(
                "missing coordinator trusted run record for {task}/{run_id}; cannot authorize mutation or resume"
            )
        })
}

fn append_trusted_apply(
    repo_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    applied_at: &str,
    base_head: &str,
    entries: &[(String, String, String)],
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    ledger
        .applies
        .retain(|r| !(r.task == task && r.run_id == run_id));
    ledger.applies.push(TrustedApplyRecord {
        run_id: run_id.to_string(),
        task: task.to_string(),
        generation: generation.to_string(),
        applied_at: applied_at.to_string(),
        base_head: base_head.to_string(),
        entries: entries.to_vec(),
    });
    if ledger.applies.len() > 256 {
        let drop_n = ledger.applies.len() - 256;
        ledger.applies.drain(..drop_n);
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

/// Filter out live-tree paths legitimately written by C3 `--apply` for a sibling isolated run
/// authenticated by the private `work-ledger` (keyed by `(task, run_id, generation)`), its
/// verified `journal.json` (keyed by task), disjoint from `self_scope`, and matching live bytes
/// AND Unix mode.
pub fn filter_sibling_applied_paths(
    work_root: &Path,
    repo_root: &Path,
    self_task: &str,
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
    let Ok(ledger) = read_trusted_ledger(&ledger_path) else {
        return paths;
    };
    if ledger.applies.is_empty() {
        return paths;
    }
    let collab_root = work_root.parent().and_then(|p| p.parent());
    let Ok(live_root) = Root::open(repo_root) else {
        return paths;
    };
    let mut journals: BTreeMap<(String, String), ApplyJournal> = BTreeMap::new();
    let mut load_task_dirs = |task_name: &str| {
        let wdir = if task_name == self_task {
            Some(work_root.to_path_buf())
        } else {
            collab_root.map(|c| c.join(task_name).join("work"))
        };
        if let Some(wr) = wdir {
            if let Ok(dirs) = super::record::run_dirs(&wr) {
                for (_, dir) in dirs {
                    let jpath = dir.join(BACKUP_DIR_NAME).join(JOURNAL_FILE_NAME);
                    if let Ok(raw) = std::fs::read(&jpath) {
                        if let Ok(j) = serde_json::from_slice::<ApplyJournal>(&raw) {
                            journals.insert((task_name.to_string(), j.run_id.clone()), j);
                        }
                    }
                }
            }
        }
    };
    load_task_dirs(self_task);
    let mut seen_tasks: BTreeSet<String> = [self_task.to_string()].into_iter().collect();
    for rec in &ledger.applies {
        if seen_tasks.insert(rec.task.clone()) {
            load_task_dirs(&rec.task);
        }
    }

    let mut legitimate: BTreeSet<String> = BTreeSet::new();
    for rec in &ledger.applies {
        if rec.task == self_task && rec.run_id == self_id {
            continue;
        }
        let Ok(ap) = chrono::DateTime::parse_from_rfc3339(&rec.applied_at) else {
            continue;
        };
        if ap < self_start_ts {
            continue;
        }
        let Some(journal) = journals.get(&(rec.task.clone(), rec.run_id.clone())) else {
            continue;
        };
        if journal.version != JOURNAL_VERSION
            || journal.state != "applied"
            || journal.run_id != rec.run_id
            || journal.base_head != rec.base_head
        {
            continue;
        }
        for (path, post_hash, post_fp) in &rec.entries {
            if post_hash.is_empty() || post_fp.is_empty() {
                continue;
            }
            let p_slice = [path.clone()];
            if !scopes_disjoint(&p_slice, self_scope) {
                continue;
            }
            let journal_agrees = journal.entries.iter().any(|e| {
                &e.path == path && &e.post_live_hash == post_hash && &e.post_live_fp == post_fp
            });
            if !journal_agrees {
                continue;
            }
            let Ok(live_fp) = raw_file_fingerprint(&live_root, repo_root, path) else {
                continue;
            };
            let live_now = hash_of(repo_root, path);
            if &live_fp == post_fp && !live_now.is_empty() && &live_now == post_hash {
                legitimate.insert(path.clone());
            }
        }
    }
    paths
        .into_iter()
        .filter(|p| !legitimate.contains(p))
        .collect()
}

/// Detect fail-closed live-checkout, Unix-mode, and `.git`-admin tampering between snapshots.
#[allow(clippy::too_many_arguments)]
pub fn detect_live_tamper(
    work_root: &Path,
    repo_root: &Path,
    before: &WorkerLiveSnapshot,
    after: &WorkerLiveSnapshot,
    self_task: &str,
    self_id: &str,
    self_started: &str,
    self_scope: &[String],
) -> Vec<String> {
    let mut hits: Vec<String> = Vec::new();
    if before.tree.tree_sha256.is_empty() || after.tree.tree_sha256.is_empty() {
        hits.push("<incomplete-live-snapshot>".to_string());
    }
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
    let mut candidate_paths = cmp.paths.clone();
    for (p, m) in &before.live_modes {
        if after.live_modes.get(p) != Some(m) && !candidate_paths.contains(p) {
            candidate_paths.push(p.clone());
        }
    }
    for p in after.live_modes.keys() {
        if !before.live_modes.contains_key(p) && !candidate_paths.contains(p) {
            candidate_paths.push(p.clone());
        }
    }
    if cmp.changed && candidate_paths.is_empty() {
        hits.push("<unattributed-live-change>".to_string());
    } else if !candidate_paths.is_empty() {
        let kept = filter_sibling_applied_paths(
            work_root,
            repo_root,
            self_task,
            self_id,
            self_started,
            self_scope,
            candidate_paths,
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
    pub overlay_fingerprints: BTreeMap<String, String>,
}

/// One entry in `<rec_dir>/.apply-backup/journal.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyEntry {
    pub path: String,
    /// `"modified"` | `"added"` | `"deleted"`
    pub kind: String,
    /// Live content hash (`git hash-object` or `"<absent>"`) right before `--apply`.
    pub pre_live_hash: String,
    /// Raw bytes + Unix mode fingerprint of pre-apply live file (or `"<absent>"`).
    #[serde(default)]
    pub pre_live_fp: String,
    /// Intended post-apply worker hash (`git hash-object` or `"<absent>"`).
    #[serde(default)]
    pub intended_post_hash: String,
    /// Intended post-apply worker raw fingerprint (`sha256:<hex>:mode:<oct>` or `"<absent>"`).
    #[serde(default)]
    pub intended_post_fp: String,
    /// Live content hash (`git hash-object` or `"<absent>"`) verified right after `--apply`.
    pub post_live_hash: String,
    /// Live raw bytes + Unix mode fingerprint verified right after `--apply`.
    #[serde(default)]
    pub post_live_fp: String,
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

fn format_raw_fingerprint(bytes: &[u8], mode: Option<u32>) -> String {
    let hex = c3_core::sha256_hex(bytes);
    let m = mode.map(|v| v & 0o777).unwrap_or(0);
    format!("sha256:{hex}:mode:{m:04o}")
}

fn raw_file_fingerprint(root: &Root, base_path: &Path, rel: &str) -> Result<String, String> {
    let (dir, leaf) = match root.open_parent(Path::new(rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => {
            return Ok("<absent>".to_string());
        }
        Err(e) => return Err(format!("cannot open parent of `{rel}`: {}", e.why)),
    };
    match contain::entry(&dir, &leaf) {
        Ok(None) => Ok("<absent>".to_string()),
        Ok(Some(Kind::Link { .. })) => Err(format!(
            "`{rel}` is a link or reparse point; refusing fingerprint"
        )),
        Ok(Some(Kind::File)) => {
            let bytes = contain::read_file_in(&dir, &leaf)
                .map_err(|e| format!("`{rel}` could not be read ({e})"))?;
            let mode = read_unix_mode(&base_path.join(rel));
            Ok(format_raw_fingerprint(&bytes, mode))
        }
        Ok(Some(_)) => Err(format!("`{rel}` is not a regular file")),
        Err(e) => Err(format!("`{rel}` cannot be inspected ({e})")),
    }
}

/// Publish raw `bytes` (and optional Unix mode) using `contain::publish_exchange` against
/// `expected_live_bytes` (`Some(basis)` when replacing an existing file, `None` when creating a new
/// file). Any competing concurrent edit is restored in place before returning an error.
fn publish_live_exchange(
    root: &Root,
    rel: &str,
    bytes: &[u8],
    mode: Option<u32>,
    expected_live_bytes: Option<&[u8]>,
    race_tag: &str,
) -> Result<(), String> {
    let (dir, leaf) = root
        .open_parent(Path::new(rel), true)
        .map_err(|e| format!("cannot open parent of `{rel}`: {}", e.why))?;
    let expect_absent = expected_live_bytes.is_none();
    let check = |_: contain::Stage| -> Result<(), String> {
        check_replaceable_file(&dir, &leaf, rel)?;
        if expect_absent && !matches!(contain::entry(&dir, &leaf), Ok(None)) {
            return Err(format!(
                "concurrent file appeared at `{rel}`; refusing overwrite"
            ));
        }
        Ok(())
    };
    let tmp = format!(".c3-apply-{}.tmp", uuid::Uuid::new_v4().simple());
    let basis = expected_live_bytes.unwrap_or(ABSENT_SENTINEL_BASIS);
    let exchanged = contain::publish_exchange(
        &contain::Publish {
            dir: &dir,
            leaf: &leaf,
            tmp: OsStr::new(&tmp),
            bytes,
            permissions: mode_to_cap_perm(mode),
            check: &check,
            race: race_tag,
        },
        basis,
    )
    .map_err(|f| {
        let msg = match &f.error {
            contain::PublishError::Check(why) => why.clone(),
            contain::PublishError::Create(e) | contain::PublishError::Write(e) => {
                format!("`{rel}` could not be written ({e})")
            }
            contain::PublishError::Rename(e) => {
                format!("`{rel}` could not be exchanged ({e})")
            }
        };
        f.with_cleanup(msg)
    })?;
    if expect_absent && exchanged.how == contain::Publication::Exchange {
        if let Some(k) = exchanged.kept {
            match dir.rename(&k.name, &dir, &leaf) {
                Ok(()) => {}
                Err(e) => {
                    return Err(format!(
                        "concurrent file appeared at `{rel}` (displaced version kept at {} because restore failed: {e})",
                        k.name.to_string_lossy()
                    ));
                }
            }
        }
        return Err(format!(
            "concurrent file appeared at `{rel}`; competing version preserved"
        ));
    }
    if let Some(k) = exchanged.kept {
        match dir.rename(&k.name, &dir, &leaf) {
            Ok(()) => {
                return Err(format!(
                    "concurrent external edit detected on `{rel}`; competing version restored"
                ));
            }
            Err(e) => {
                return Err(format!(
                    "concurrent external edit detected on `{rel}` (displaced version kept at {} because restore failed: {e})",
                    k.name.to_string_lossy()
                ));
            }
        }
    }
    Ok(())
}

/// Remove regular file `rel` using `contain::publish_exchange` against `expected_live_bytes` so a
/// concurrent edit is never silently unlinked.
fn remove_live_checked(
    root: &Root,
    rel: &str,
    expected_live_bytes: &[u8],
    race_tag: &str,
) -> Result<(), String> {
    let (dir, leaf) = match root.open_parent(Path::new(rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => {
            return Err(format!("concurrent deletion on `{rel}` (parent missing)"));
        }
        Err(e) => return Err(format!("cannot open parent of `{rel}`: {}", e.why)),
    };
    let check = |_: contain::Stage| match contain::entry(&dir, &leaf) {
        Ok(Some(Kind::File)) => Ok(()),
        Ok(Some(Kind::Link { .. })) => Err(format!(
            "`{rel}` is a link or reparse point; refusing to delete"
        )),
        Ok(None) => Err(format!("concurrent deletion on `{rel}`")),
        Ok(Some(_)) => Err(format!("`{rel}` is not a regular file")),
        Err(e) => Err(format!("`{rel}` cannot be inspected ({e})")),
    };
    let marker_str = format!("__c3_del_marker_{}__", uuid::Uuid::new_v4().simple());
    let tmp = format!(".c3-del-{}.tmp", uuid::Uuid::new_v4().simple());
    let exchanged = contain::publish_exchange(
        &contain::Publish {
            dir: &dir,
            leaf: &leaf,
            tmp: OsStr::new(&tmp),
            bytes: marker_str.as_bytes(),
            permissions: None,
            check: &check,
            race: race_tag,
        },
        expected_live_bytes,
    )
    .map_err(|f| {
        let msg = match &f.error {
            contain::PublishError::Check(why) => why.clone(),
            contain::PublishError::Create(e) | contain::PublishError::Write(e) => {
                format!("`{rel}` deletion staging failed ({e})")
            }
            contain::PublishError::Rename(e) => {
                format!("`{rel}` deletion exchange failed ({e})")
            }
        };
        f.with_cleanup(msg)
    })?;
    if let Some(k) = exchanged.kept {
        match dir.rename(&k.name, &dir, &leaf) {
            Ok(()) => {
                return Err(format!(
                    "concurrent external edit on `{rel}` blocked deletion; competing version preserved"
                ));
            }
            Err(e) => {
                return Err(format!(
                    "concurrent external edit on `{rel}` blocked deletion (displaced version kept at {} because restore failed: {e})",
                    k.name.to_string_lossy()
                ));
            }
        }
    }
    if exchanged.how == contain::Publication::Created {
        let _ = contain::remove_file_in(&dir, &leaf);
        return Err(format!("concurrent deletion observed on `{rel}`"));
    }
    let cur = contain::read_file_in(&dir, &leaf)
        .map_err(|e| format!("could not verify deletion marker at `{rel}` ({e})"))?;
    if cur != marker_str.as_bytes() {
        return Err(format!(
            "concurrent write replaced deletion marker at `{rel}`; preserving new file"
        ));
    }
    contain::remove_file_in(&dir, &leaf).map_err(|e| format!("`{rel}` could not be deleted ({e})"))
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

/// Create a retained worker worktree at `HEAD`, overlay dirty/untracked live files, bind git
/// admin ownership `(task, run_id, generation)` via `c3-work-owner`, and register an immutable
/// `TrustedRunRecord` in the private `work-ledger`.
#[allow(clippy::too_many_arguments)]
pub fn create_worker_worktree(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    scope: &[String],
    check_cmd: &str,
    max_self_fix: u32,
) -> Result<IsolatedWorktree, String> {
    let base_head = resolve_commit(repo_root, "HEAD")?;
    let mut wt =
        ThrowawayWorktree::create_worker_base(repo_root, &base_head).map_err(|e| e.words())?;
    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
    let wt_path_owned = wt.path().to_path_buf();
    let wt_root = wt.root_handle()?;
    let collab_rel = collab_rel_prefix(repo_root, collab_root);

    let entries = status_porcelain_z(repo_root)?;
    let mut overlay_hashes = BTreeMap::new();
    let mut overlay_fingerprints = BTreeMap::new();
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
                overlay_hashes.insert(rel.clone(), "<absent>".to_string());
                overlay_fingerprints.insert(rel, "<absent>".to_string());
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
                let fp = format_raw_fingerprint(&bytes, mode);
                publish_under_root_with_mode(wt_root, &rel, &bytes, mode)?;
                overlay_hashes.insert(rel.clone(), h);
                overlay_fingerprints.insert(rel, fp);
            }
        }
    }

    set_worker_keep(&wt_path_owned)?;
    let wt_name = validate_worker_worktree_shape(&wt_path_owned)?;
    let common = git_common_dir(repo_root)
        .ok_or_else(|| "cannot resolve repo git common dir".to_string())?;
    let wt_admin_dir = common.join("worktrees").join(&wt_name);
    let admin_root = Root::open(&wt_admin_dir).map_err(|e| {
        format!(
            "worktree admin dir {} {}",
            wt_admin_dir.display(),
            e.words()
        )
    })?;
    let owner_body = format!("{task}\n{run_id}\n{generation}\n");
    publish_under_root(&admin_root, WORKTREE_OWNER_FILE, owner_body.as_bytes())?;

    let canon_wt = std::fs::canonicalize(&wt_path_owned).unwrap_or_else(|_| wt_path_owned.clone());
    let canon_admin = std::fs::canonicalize(&wt_admin_dir).unwrap_or_else(|_| wt_admin_dir.clone());
    register_trusted_run(
        repo_root,
        TrustedRunRecord {
            task: task.to_string(),
            run_id: run_id.to_string(),
            generation: generation.to_string(),
            isolated: true,
            base_head: base_head.clone(),
            worktree_path: canon_wt.to_string_lossy().to_string(),
            worktree_git_admin: canon_admin.to_string_lossy().to_string(),
            scope: scope.to_vec(),
            check_cmd: check_cmd.to_string(),
            max_self_fix,
            overlay_hashes: overlay_hashes.clone(),
            overlay_fingerprints: overlay_fingerprints.clone(),
            verified_files: Vec::new(),
            verified_fingerprints: BTreeMap::new(),
            check_passed: None,
            tampered: false,
            scope_violations: Vec::new(),
        },
    )?;

    wt.disarm_drop();

    Ok(IsolatedWorktree {
        path: wt_path_owned,
        base_head,
        overlay_hashes,
        overlay_fingerprints,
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

/// Verify that `worktree_path` is a real (non-link) C3 worker worktree under temp, registered
/// under `repo_root`, AND owned strictly by `trusted` (`(task, run_id, generation)` via
/// `c3-work-owner` + canonical `worktree_path` / `worktree_git_admin`).
pub(crate) fn validate_worker_worktree_dir_for_run(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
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
    let canon_wt = std::fs::canonicalize(worktree_path).map_err(|e| {
        format!(
            "worker worktree `{}` cannot be canonicalized ({e})",
            worktree_path.display()
        )
    })?;
    if trusted.worktree_path.is_empty() || canon_wt.to_string_lossy() != trusted.worktree_path {
        return Err(format!(
            "worker worktree `{}` does not match trusted path `{}` for {}/{}",
            canon_wt.display(),
            trusted.worktree_path,
            trusted.task,
            trusted.run_id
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
    let wt_admin_dir = common.join("worktrees").join(&name);
    let canon_wt_admin = std::fs::canonicalize(&wt_admin_dir).map_err(|e| {
        format!(
            "worker worktree `{}` is not registered under this repo's git worktrees ({e})",
            worktree_path.display()
        )
    })?;
    if canon_gitdir != canon_wt_admin
        || canon_wt_admin.to_string_lossy() != trusted.worktree_git_admin
    {
        return Err(format!(
            "worker worktree `{}` belongs to a different repository or run; refusing operation",
            worktree_path.display()
        ));
    }
    let owner_path = wt_admin_dir.join(WORKTREE_OWNER_FILE);
    let owner_meta = std::fs::symlink_metadata(&owner_path).map_err(|e| {
        format!(
            "worktree `{}` missing ownership file {} ({e})",
            worktree_path.display(),
            WORKTREE_OWNER_FILE
        )
    })?;
    if is_link(&owner_meta) || !owner_meta.is_file() {
        return Err(format!(
            "worktree `{}` ownership file {} is invalid",
            worktree_path.display(),
            WORKTREE_OWNER_FILE
        ));
    }
    let owner_txt = std::fs::read_to_string(&owner_path)
        .map_err(|e| format!("cannot read worktree ownership ({e})"))?;
    let expected = format!(
        "{}\n{}\n{}\n",
        trusted.task, trusted.run_id, trusted.generation
    );
    if owner_txt != expected {
        return Err(format!(
            "worker worktree `{}` is owned by another run; refusing operation",
            worktree_path.display()
        ));
    }
    Ok(())
}

fn safely_cleanup_verified_worktree(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
    wt_path: &Path,
) -> Result<(), String> {
    match std::fs::symlink_metadata(wt_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            validate_worker_worktree_shape(wt_path)?;
            if !trusted.worktree_path.is_empty()
                && wt_path.to_string_lossy() != trusted.worktree_path
            {
                let trusted_name = Path::new(&trusted.worktree_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                let got_name = wt_path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if trusted_name != got_name {
                    return Err(format!(
                        "absent worktree `{}` does not match trusted `{}`",
                        wt_path.display(),
                        trusted.worktree_path
                    ));
                }
            }
            Ok(())
        }
        Err(e) => Err(format!(
            "worker worktree `{}` cannot be inspected ({e})",
            wt_path.display()
        )),
        Ok(_) => {
            validate_worker_worktree_dir_for_run(repo_root, trusted, wt_path)?;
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

/// Changed path list, git hashes, and raw byte+mode fingerprints returned by [`compute_isolated_changed`].
pub(crate) type IsolatedChanges = (
    Vec<String>,
    BTreeMap<String, String>,
    BTreeMap<String, String>,
);

/// Compute changed files, git blob hashes, AND raw-byte+mode fingerprints inside `wt_path`.
/// Inspects BOTH `git status --porcelain=v1 -z -uall` AND every overlaid key so dirty-to-clean
/// resets, deletions, and Unix mode-only changes on overlaid files are all detected.
pub(crate) fn compute_isolated_changed(
    wt_root: &Root,
    wt_path: &Path,
    overlay_hashes: &BTreeMap<String, String>,
    overlay_fps: &BTreeMap<String, String>,
    collab_root: &Path,
    repo_root: &Path,
) -> Result<IsolatedChanges, String> {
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
    for rel in overlay_hashes.keys().chain(overlay_fps.keys()) {
        if !is_control_or_collab(rel, &collab_rel) {
            candidates.insert(rel.clone());
        }
    }

    let mut changed = Vec::new();
    let mut end_hashes = BTreeMap::new();
    let mut end_fps = BTreeMap::new();
    for rel in candidates {
        validate_safe_rel_path(&rel, &collab_rel)?;
        let fp = raw_file_fingerprint(wt_root, wt_path, &rel)?;
        let now_hash = hash_of(wt_path, &rel);
        if now_hash.is_empty() {
            return Err(format!("cannot compute git hash for worker path `{rel}`"));
        }
        let differs = if let Some(pre_fp) = overlay_fps.get(&rel) {
            pre_fp != &fp
        } else if let Some(pre_h) = overlay_hashes.get(&rel) {
            pre_h != &now_hash
        } else {
            true
        };
        if differs {
            changed.push(rel.clone());
            end_hashes.insert(rel.clone(), now_hash);
            end_fps.insert(rel, fp);
        }
    }
    Ok((changed, end_hashes, end_fps))
}

fn expected_pre_live_identity(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
    rel: &str,
) -> (String, String) {
    if let Some(fp) = trusted.overlay_fingerprints.get(rel) {
        let h = trusted.overlay_hashes.get(rel).cloned().unwrap_or_default();
        return (h, fp.clone());
    }
    match blob_at_rev(repo_root, &trusted.base_head, rel) {
        Some(h) => (h, String::new()),
        None => ("<absent>".to_string(), "<absent>".to_string()),
    }
}

fn read_journal_under_root(rec_root: &Root) -> Result<Option<ApplyJournal>, String> {
    let rel = format!("{BACKUP_DIR_NAME}/{JOURNAL_FILE_NAME}");
    let (dir, leaf) = match rec_root.open_parent(Path::new(&rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => return Ok(None),
        Err(e) => return Err(format!("cannot inspect apply journal parent: {}", e.why)),
    };
    match contain::entry(&dir, &leaf) {
        Ok(None) => Ok(None),
        Ok(Some(Kind::Link { .. })) => {
            Err("apply journal is a link or reparse point; refusing transaction".into())
        }
        Ok(Some(Kind::File)) => {
            let bytes = contain::read_file_in(&dir, &leaf)
                .map_err(|e| format!("cannot read apply journal ({e})"))?;
            let j: ApplyJournal = serde_json::from_slice(&bytes)
                .map_err(|e| format!("corrupt apply journal: {e}"))?;
            Ok(Some(j))
        }
        Ok(Some(_)) => Err("apply journal is not a regular file".into()),
        Err(e) => Err(format!("cannot inspect apply journal ({e})")),
    }
}

fn validate_journal_v2(
    j: &ApplyJournal,
    rec_id: &str,
    expected_base_head: &str,
) -> Result<(), String> {
    if j.version != JOURNAL_VERSION {
        return Err(format!(
            "unsupported or legacy apply journal version {} (expected {JOURNAL_VERSION}); inspect live tree and recover manually",
            j.version
        ));
    }
    if j.run_id != rec_id {
        return Err(format!(
            "apply journal run_id '{}' does not match '{}'",
            j.run_id, rec_id
        ));
    }
    if !expected_base_head.is_empty() && j.base_head != expected_base_head {
        return Err(format!(
            "apply journal base_head '{}' does not match trusted '{}'",
            j.base_head, expected_base_head
        ));
    }
    if !matches!(
        j.state.as_str(),
        "applying" | "applied" | "reverting" | "reverted" | "rolled_back"
    ) {
        return Err(format!("unknown apply journal state '{}'", j.state));
    }
    for e in &j.entries {
        if e.pre_live_hash.is_empty()
            || e.pre_live_fp.is_empty()
            || e.intended_post_hash.is_empty()
            || e.intended_post_fp.is_empty()
        {
            return Err(format!(
                "apply journal entry for `{}` missing mandatory integrity hashes",
                e.path
            ));
        }
        if e.pre_live_fp != "<absent>"
            && (e.backup_rel.as_deref().unwrap_or("").is_empty() || e.backup_sha256.is_empty())
        {
            return Err(format!(
                "apply journal entry for `{}` missing mandatory backup path or checksum",
                e.path
            ));
        }
    }
    Ok(())
}

fn write_journal_under_root(rec_root: &Root, journal: &ApplyJournal) -> Result<(), String> {
    let rel = format!("{BACKUP_DIR_NAME}/{JOURNAL_FILE_NAME}");
    let json = serde_json::to_vec_pretty(journal).map_err(|e| e.to_string())?;
    publish_under_root(rec_root, &rel, &json)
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

fn ensure_clean_backup_storage_for_apply(rec_dir: &Path, rec_root: &Root) -> Result<(), String> {
    check_no_symlink_along(rec_dir, BACKUP_DIR_NAME)?;
    check_no_symlink_along(rec_dir, &format!("{BACKUP_DIR_NAME}/{PRE_BACKUP_SUBDIR}"))?;
    let pre_dir = rec_dir.join(BACKUP_DIR_NAME).join(PRE_BACKUP_SUBDIR);
    if pre_dir.exists() {
        let mut rd = std::fs::read_dir(&pre_dir)
            .map_err(|e| format!("cannot inspect backup dir {}: {e}", pre_dir.display()))?;
        if rd.next().is_some() {
            return Err(format!(
                "unexpected pre-existing entries inside `{}` before --apply; refusing overwrite",
                pre_dir.display()
            ));
        }
    }
    let _ = rec_root
        .open_parent(
            Path::new(&format!("{BACKUP_DIR_NAME}/{PRE_BACKUP_SUBDIR}/__init")),
            true,
        )
        .map_err(|e| format!("cannot open contained backup storage: {}", e.why))?;
    Ok(())
}

/// Return `true` when `rec_dir` holds an interrupted or unreconciled v2 apply journal
/// (`applying`, `applied`, `reverting`, `reverted`).
pub(crate) fn has_recoverable_apply_journal(rec_dir: &Path) -> bool {
    let Ok(rec_root) = Root::open(rec_dir) else {
        return false;
    };
    let Ok(Some(j)) = read_journal_under_root(&rec_root) else {
        return false;
    };
    j.version == JOURNAL_VERSION
        && matches!(
            j.state.as_str(),
            "applying" | "applied" | "reverting" | "reverted"
        )
}

fn verify_rec_matches_trusted(
    rec: &RunRecord,
    trusted: &TrustedRunRecord,
    op_name: &str,
) -> Result<(), String> {
    if !rec.generation.is_empty() && rec.generation != trusted.generation {
        return Err(format!(
            "{op_name} refused: work run {} generation '{}' does not match trusted '{}'",
            rec.id, rec.generation, trusted.generation
        ));
    }
    if rec.isolated != trusted.isolated
        || rec.base_head != trusted.base_head
        || rec.scope != trusted.scope
        || rec.check_cmd != trusted.check_cmd
    {
        return Err(format!(
            "{op_name} refused: mutable run.json for {} diverges from coordinator trusted metadata",
            rec.id
        ));
    }
    if trusted.isolated && !trusted.worktree_path.is_empty() {
        if rec.worktree_path.is_empty() {
            return Err(format!(
                "{op_name} refused: mutable run.json worktree_path '' diverges from coordinator trusted '{}'",
                trusted.worktree_path
            ));
        }
        let rec_wt = Path::new(&rec.worktree_path);
        let matches_trusted = if let Ok(canon) = std::fs::canonicalize(rec_wt) {
            canon.to_string_lossy() == trusted.worktree_path
        } else {
            rec.worktree_path == trusted.worktree_path
                || rec_wt
                    .parent()
                    .and_then(|p| std::fs::canonicalize(p).ok())
                    .zip(rec_wt.file_name())
                    .is_some_and(|(cp, leaf)| {
                        cp.join(leaf).to_string_lossy() == trusted.worktree_path
                    })
        };
        if !matches_trusted {
            return Err(format!(
                "{op_name} refused: mutable run.json worktree_path '{}' diverges from coordinator trusted '{}'",
                rec.worktree_path, trusted.worktree_path
            ));
        }
    } else if !trusted.isolated && !rec.worktree_path.is_empty() {
        return Err(format!(
            "{op_name} refused: non-isolated run {} has unexpected worktree_path '{}'",
            rec.id, rec.worktree_path
        ));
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
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let _lock = admission_lock(work_root)?;
    let mut rec =
        read_record(rec_dir)?.ok_or_else(|| format!("no work record in {}", rec_dir.display()))?;
    let trusted = load_trusted_run(repo_root, &rec.task, &rec.id)?;
    verify_rec_matches_trusted(&rec, &trusted, "--apply")?;

    ensure_no_conflicting_live_runs_for_mutation(
        work_root,
        rec_dir,
        &rec.id,
        &trusted.verified_files,
        "--apply",
    )?;
    if !trusted.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }
    if rec.tampered || trusted.tampered {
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
    if !rec.scope_violations.is_empty() || !trusted.scope_violations.is_empty() {
        return Err(format!(
            "work run {} has out-of-scope changes ({}); refusing --apply (use --discard --discard-reason out_of_scope)",
            rec.id,
            rec.scope_violations.join(", ")
        ));
    }
    if !trusted.check_cmd.trim().is_empty()
        && (!rec
            .check
            .as_ref()
            .is_some_and(|c| c.passed && c.command == trusted.check_cmd)
            || trusted.check_passed != Some(true))
    {
        return Err(format!(
            "work run {} did not pass requested verification check `{}`; refusing --apply",
            rec.id, trusted.check_cmd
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

    let rec_root = Root::open(rec_dir)
        .map_err(|e| format!("record dir {} {}", rec_dir.display(), e.words()))?;
    if let Some(existing) = read_journal_under_root(&rec_root)? {
        validate_journal_v2(&existing, &rec.id, &trusted.base_head)?;
        match existing.state.as_str() {
            "applying" | "reverting" => {
                return Err(format!(
                    "interrupted --apply/--revert transaction ('{}') found for {}; run --revert --id {} to recover",
                    existing.state, rec.id, rec.id
                ));
            }
            "applied" => {
                let live_root =
                    Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
                for e in &existing.entries {
                    let actual_h = hash_of(repo_root, &e.path);
                    let actual_fp = raw_file_fingerprint(&live_root, repo_root, &e.path)?;
                    if e.post_live_hash.is_empty()
                        || e.post_live_fp.is_empty()
                        || actual_h != e.post_live_hash
                        || actual_fp != e.post_live_fp
                    {
                        return Err(format!(
                            "apply journal is 'applied' but live `{}` drifted; inspect and --revert --id {} if safe",
                            e.path, rec.id
                        ));
                    }
                }
                let applied_at = super::iso_now();
                let ledger_entries: Vec<(String, String, String)> = existing
                    .entries
                    .iter()
                    .map(|e| {
                        (
                            e.path.clone(),
                            e.post_live_hash.clone(),
                            e.post_live_fp.clone(),
                        )
                    })
                    .collect();
                append_trusted_apply(
                    repo_root,
                    &rec.task,
                    &rec.id,
                    &trusted.generation,
                    &applied_at,
                    &trusted.base_head,
                    &ledger_entries,
                )?;
                rec.apply_state = "applied".to_string();
                rec.applied_at = applied_at;
                if let Some(arena) = rec.arena.as_mut() {
                    arena.apply_state = "applied".to_string();
                }
                write_record(rec_dir, &rec)?;
                if !rec.worktree_path.is_empty() {
                    safely_cleanup_verified_worktree(
                        repo_root,
                        &trusted,
                        Path::new(&rec.worktree_path),
                    )?;
                }
                return Ok(rec);
            }
            other => {
                return Err(format!(
                    "apply journal already exists in state '{other}' for {}; refusing fresh --apply",
                    rec.id
                ));
            }
        }
    }

    let wt_path = PathBuf::from(&trusted.worktree_path);
    validate_worker_worktree_dir_for_run(repo_root, &trusted, &wt_path)?;
    let collab_rel = collab_rel_prefix(repo_root, collab_root);

    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
    let wt_root = Root::open(&wt_path)
        .map_err(|e| format!("worktree {} {}", wt_path.display(), e.words()))?;

    // Re-compute FULL changed set & raw byte+mode fingerprints in retained worktree and compare
    // strictly against trusted coordinator verification manifest (`F07-8`, `F07-9`).
    let (actual_changed, actual_hashes, actual_fps) = compute_isolated_changed(
        &wt_root,
        &wt_path,
        &trusted.overlay_hashes,
        &trusted.overlay_fingerprints,
        collab_root,
        repo_root,
    )?;
    let mut expected_sorted = trusted.verified_files.clone();
    expected_sorted.sort();
    let mut actual_sorted = actual_changed.clone();
    actual_sorted.sort();
    if actual_sorted != expected_sorted {
        return Err(format!(
            "--apply refused: retained worktree changed file set {:?} differs from verified {:?}",
            actual_sorted, expected_sorted
        ));
    }
    let scope_viols =
        super::record::scope_violations(&wt_path, &trusted.scope, &actual_changed, &collab_rel);
    if !scope_viols.is_empty() {
        return Err(format!(
            "--apply refused: out-of-scope paths in retained worktree ({})",
            scope_viols.join(", ")
        ));
    }

    // Phase 1: preflight every live & retained worker path before mutating a single file.
    struct PlannedOp {
        rel: String,
        kind: String,
        pre_live_hash: String,
        pre_live_fp: String,
        intended_post_hash: String,
        intended_post_fp: String,
        live_bytes: Option<Vec<u8>>,
        worker_bytes: Option<Vec<u8>>,
        pre_mode: Option<u32>,
        post_mode: Option<u32>,
    }
    let mut ops: Vec<PlannedOp> = Vec::with_capacity(actual_changed.len());
    let mut conflicts: Vec<String> = Vec::new();
    for rel in &actual_changed {
        validate_safe_rel_path(rel, &collab_rel)?;
        check_no_symlink_along(repo_root, rel)?;
        check_no_symlink_along(&wt_path, rel)?;

        let (expected_live_h, expected_overlay_fp) =
            expected_pre_live_identity(repo_root, &trusted, rel);
        let actual_live_h = hash_of(repo_root, rel);
        let actual_live_fp = raw_file_fingerprint(&live_root, repo_root, rel)?;
        if actual_live_h.is_empty()
            || actual_live_h != expected_live_h
            || (!expected_overlay_fp.is_empty() && actual_live_fp != expected_overlay_fp)
        {
            conflicts.push(format!(
                "{rel} (expected live {expected_live_h}, found {})",
                if actual_live_h.is_empty() {
                    "<hash-error>"
                } else {
                    &actual_live_h
                }
            ));
            continue;
        }
        let expected_worker_fp = trusted.verified_fingerprints.get(rel).ok_or_else(|| {
            format!(
                "work run {} missing trusted verified fingerprint for `{rel}`; refusing --apply",
                rec.id
            )
        })?;
        let actual_worker_fp = actual_fps.get(rel).cloned().unwrap_or_default();
        let actual_worker_h = actual_hashes.get(rel).cloned().unwrap_or_default();
        if actual_worker_fp.is_empty()
            || &actual_worker_fp != expected_worker_fp
            || actual_worker_h.is_empty()
        {
            conflicts.push(format!(
                "{rel} (retained worker output drifted: expected {expected_worker_fp}, found {actual_worker_fp})"
            ));
            continue;
        }

        let pre_exists = actual_live_fp != "<absent>";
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

        let (kind, worker_bytes, post_mode) = if actual_worker_fp == "<absent>" {
            ("deleted".to_string(), None, None)
        } else {
            let bytes = read_bytes_under_root(&wt_root, rel)?;
            let pm = read_unix_mode(&wt_path.join(rel));
            if format_raw_fingerprint(&bytes, pm) != *expected_worker_fp {
                return Err(format!(
                    "--apply aborted: concurrent modification in retained worktree on `{rel}` during preflight"
                ));
            }
            let kind = if pre_exists { "modified" } else { "added" };
            (kind.to_string(), Some(bytes), pm)
        };
        ops.push(PlannedOp {
            rel: rel.clone(),
            kind,
            pre_live_hash: actual_live_h,
            pre_live_fp: actual_live_fp,
            intended_post_hash: actual_worker_h,
            intended_post_fp: actual_worker_fp,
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

    // Phase 2: write backup bytes & journal v2 (state="applying") purely via contained Root handle.
    ensure_clean_backup_storage_for_apply(rec_dir, &rec_root)?;

    let mut journal = ApplyJournal {
        version: JOURNAL_VERSION,
        run_id: rec.id.clone(),
        state: "applying".to_string(),
        base_head: trusted.base_head.clone(),
        entries: Vec::with_capacity(ops.len()),
    };
    for (idx, op) in ops.iter().enumerate() {
        let (backup_rel, backup_sha256) = if let Some(bytes) = &op.live_bytes {
            let rel_in_backup = format!("{PRE_BACKUP_SUBDIR}/{idx}.bin");
            let rel_in_rec = format!("{BACKUP_DIR_NAME}/{rel_in_backup}");
            publish_under_root(&rec_root, &rel_in_rec, bytes)?;
            let expected_sha = c3_core::sha256_hex(bytes);
            let verified = read_bytes_under_root(&rec_root, &rel_in_rec)?;
            if c3_core::sha256_hex(&verified) != expected_sha {
                return Err(format!(
                    "backup verification mismatch immediately after writing `{rel_in_rec}`"
                ));
            }
            (Some(rel_in_backup), expected_sha)
        } else {
            (None, String::new())
        };
        journal.entries.push(ApplyEntry {
            path: op.rel.clone(),
            kind: op.kind.clone(),
            pre_live_hash: op.pre_live_hash.clone(),
            pre_live_fp: op.pre_live_fp.clone(),
            intended_post_hash: op.intended_post_hash.clone(),
            intended_post_fp: op.intended_post_fp.clone(),
            post_live_hash: String::new(),
            post_live_fp: String::new(),
            backup_rel,
            backup_sha256,
            pre_mode: op.pre_mode,
            post_mode: op.post_mode,
        });
    }
    write_journal_under_root(&rec_root, &journal)?;

    // Phase 3: apply via `contain::publish_exchange` / `remove_live_checked` so concurrent external
    // edits are never silently overwritten; roll back in reverse order on any error.
    let mut applied_indices: Vec<usize> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let step_res = match &op.worker_bytes {
            Some(bytes) => publish_live_exchange(
                &live_root,
                &op.rel,
                bytes,
                op.post_mode,
                op.live_bytes.as_deref(),
                "work-apply",
            ),
            None => {
                let basis = op.live_bytes.as_deref().ok_or_else(|| {
                    format!(
                        "internal error: delete of `{}` without pre-apply bytes",
                        op.rel
                    )
                });
                match basis {
                    Ok(b) => remove_live_checked(&live_root, &op.rel, b, "work-apply"),
                    Err(e) => Err(e),
                }
            }
        };
        if let Err(err) = step_res {
            let mut rb_errs: Vec<String> = Vec::new();
            for &prev in applied_indices.iter().rev() {
                let rollback_op = &ops[prev];
                let rb = match &rollback_op.live_bytes {
                    Some(b) => publish_live_exchange(
                        &live_root,
                        &rollback_op.rel,
                        b,
                        rollback_op.pre_mode,
                        rollback_op.worker_bytes.as_deref(),
                        "work-apply-rollback",
                    ),
                    None => {
                        let wb = rollback_op.worker_bytes.as_deref().unwrap_or(&[]);
                        remove_live_checked(&live_root, &rollback_op.rel, wb, "work-apply-rollback")
                    }
                };
                if let Err(e) = rb {
                    rb_errs.push(format!("{}: {e}", rollback_op.rel));
                }
            }
            if rb_errs.is_empty() {
                journal.state = "rolled_back".to_string();
                let _ = write_journal_under_root(&rec_root, &journal);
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
        let post_fp = raw_file_fingerprint(&live_root, repo_root, &op.rel)?;
        if post_h.is_empty() || post_h != op.intended_post_hash || post_fp != op.intended_post_fp {
            return Err(format!(
                "--apply post-write verification mismatch on `{}` (expected {}, found {}); run --revert --id {} to recover",
                op.rel, op.intended_post_fp, post_fp, rec.id
            ));
        }
        journal.entries[idx].post_live_hash = post_h;
        journal.entries[idx].post_live_fp = post_fp;
    }

    // Record trusted apply attribution BEFORE marking journal "applied" (`F07-4`), and reconcile
    // pending+applied records safely under `revert_run` / `apply_run` if record write fails.
    let applied_at = super::iso_now();
    let ledger_entries: Vec<(String, String, String)> = journal
        .entries
        .iter()
        .map(|e| {
            (
                e.path.clone(),
                e.post_live_hash.clone(),
                e.post_live_fp.clone(),
            )
        })
        .collect();
    append_trusted_apply(
        repo_root,
        &rec.task,
        &rec.id,
        &trusted.generation,
        &applied_at,
        &trusted.base_head,
        &ledger_entries,
    )?;

    journal.state = "applied".to_string();
    write_journal_under_root(&rec_root, &journal)?;

    rec.apply_state = "applied".to_string();
    rec.applied_at = applied_at;
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "applied".to_string();
    }
    write_record(rec_dir, &rec)?;

    drop(wt_root);
    safely_cleanup_verified_worktree(repo_root, &trusted, &wt_path)?;
    Ok(rec)
}

/// Verify backups and fingerprints first, publish a durable `"reverting"` journal, and restore
/// an applied, interrupted (`applying` / `reverting`), or unreconciled (`applied`) isolated run.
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
    let trusted = load_trusted_run(repo_root, &rec.task, &rec.id)?;
    verify_rec_matches_trusted(&rec, &trusted, "--revert")?;
    if !trusted.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }

    let rec_root = Root::open(rec_dir)
        .map_err(|e| format!("record dir {} {}", rec_dir.display(), e.words()))?;
    let mut journal = read_journal_under_root(&rec_root)?
        .ok_or_else(|| format!("cannot find apply journal under {}", rec_dir.display()))?;
    validate_journal_v2(&journal, &rec.id, &trusted.base_head)?;

    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;

    // If a previous revert already persisted state="reverted" before record update completed:
    if journal.state == "reverted" {
        if rec.apply_state == "reverted" {
            return Err(format!("work run {} is already reverted", rec.id));
        }
        for entry in &journal.entries {
            let actual_h = hash_of(repo_root, &entry.path);
            let actual_fp = raw_file_fingerprint(&live_root, repo_root, &entry.path)?;
            if actual_h != entry.pre_live_hash || actual_fp != entry.pre_live_fp {
                return Err(format!(
                    "journal is 'reverted' but `{}` does not match pre-apply state",
                    entry.path
                ));
            }
        }
        rec.apply_state = "reverted".to_string();
        if let Some(arena) = rec.arena.as_mut() {
            arena.apply_state = "reverted".to_string();
            arena.revert_count = arena.revert_count.saturating_add(1);
            arena.survived_to_finish = Some(false);
            arena.survival_ratio = Some(0.0);
        }
        write_record(rec_dir, &rec)?;
        if !rec.worktree_path.is_empty() {
            safely_cleanup_verified_worktree(repo_root, &trusted, Path::new(&rec.worktree_path))?;
        }
        return Ok(rec);
    }

    let is_recovery = matches!(journal.state.as_str(), "applying" | "reverting");
    // Note: if `journal.state == "applied"` while `rec.apply_state == "pending"` (`F07-4`), allow
    // direct revert to unwind the landed apply cleanly!
    let eligible_applied = journal.state == "applied"
        && (rec.apply_state == "applied" || rec.apply_state == "pending");
    if !is_recovery && !eligible_applied {
        return Err(format!(
            "work run {} has apply_state '{}' (journal '{}'); cannot revert",
            rec.id, rec.apply_state, journal.state
        ));
    }

    let changed: Vec<String> = journal.entries.iter().map(|e| e.path.clone()).collect();
    ensure_no_conflicting_live_runs_for_mutation(
        work_root, rec_dir, &rec.id, &changed, "--revert",
    )?;

    let collab_rel = collab_rel_prefix(repo_root, collab_root);
    let backup_dir = rec_dir.join(BACKUP_DIR_NAME);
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
        pre_live_fp: String,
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

        let restore_bytes = if entry.pre_live_fp == "<absent>" {
            None
        } else {
            let rel = entry
                .backup_rel
                .as_deref()
                .ok_or_else(|| format!("journal entry for `{}` missing backup_rel", entry.path))?;
            validate_safe_rel_path(rel, "")?;
            let bytes = read_bytes_under_root(&backup_root, rel)?;
            if entry.backup_sha256.is_empty() || c3_core::sha256_hex(&bytes) != entry.backup_sha256
            {
                return Err(format!(
                    "--revert refused: backup checksum mismatch for `{}`",
                    entry.path
                ));
            }
            Some(bytes)
        };

        let actual_h = hash_of(repo_root, &entry.path);
        let actual_fp = raw_file_fingerprint(&live_root, repo_root, &entry.path)?;
        if actual_h.is_empty() {
            conflicts.push(format!("{} (hash check failed)", entry.path));
            continue;
        }
        if is_recovery {
            if actual_h == entry.pre_live_hash && actual_fp == entry.pre_live_fp {
                // Already at pre-apply state (either unmutated before crash or already restored).
                continue;
            }
            let matches_intended =
                actual_h == entry.intended_post_hash && actual_fp == entry.intended_post_fp;
            let matches_recorded_post = !entry.post_live_hash.is_empty()
                && !entry.post_live_fp.is_empty()
                && actual_h == entry.post_live_hash
                && actual_fp == entry.post_live_fp;
            if !matches_intended && !matches_recorded_post {
                conflicts.push(format!(
                    "{} (expected interrupted post {}, found {})",
                    entry.path, entry.intended_post_fp, actual_fp
                ));
                continue;
            }
        } else if entry.post_live_hash.is_empty()
            || entry.post_live_fp.is_empty()
            || actual_h != entry.post_live_hash
            || actual_fp != entry.post_live_fp
        {
            conflicts.push(format!(
                "{} (expected post-apply {}, found {actual_fp})",
                entry.path, entry.post_live_fp
            ));
            continue;
        }

        let rollback_bytes = if actual_fp == "<absent>" {
            None
        } else {
            Some(read_bytes_under_root(&live_root, &entry.path)?)
        };
        let rollback_mode = if actual_fp == "<absent>" {
            None
        } else {
            read_unix_mode(&repo_root.join(&entry.path))
        };
        plan.push(PlannedRevert {
            path: entry.path.clone(),
            pre_live_hash: entry.pre_live_hash.clone(),
            pre_live_fp: entry.pre_live_fp.clone(),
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

    // Persist durable `state = "reverting"` BEFORE mutating any live file (`F07-5`).
    if journal.state != "reverting" {
        journal.state = "reverting".to_string();
        write_journal_under_root(&rec_root, &journal)?;
    }

    let mut reverted_indices: Vec<usize> = Vec::with_capacity(plan.len());
    for (idx, item) in plan.iter().enumerate().rev() {
        let res = match &item.restore_bytes {
            Some(bytes) => publish_live_exchange(
                &live_root,
                &item.path,
                bytes,
                item.restore_mode,
                item.rollback_bytes.as_deref(),
                "work-revert",
            ),
            None => {
                let basis = item.rollback_bytes.as_deref().ok_or_else(|| {
                    format!(
                        "internal error: delete revert of `{}` without live bytes",
                        item.path
                    )
                });
                match basis {
                    Ok(b) => remove_live_checked(&live_root, &item.path, b, "work-revert"),
                    Err(e) => Err(e),
                }
            }
        };
        if let Err(err) = res {
            let mut rb_errs: Vec<String> = Vec::new();
            for &done_idx in reverted_indices.iter().rev() {
                let prev = &plan[done_idx];
                let rb = match &prev.rollback_bytes {
                    Some(b) => publish_live_exchange(
                        &live_root,
                        &prev.path,
                        b,
                        prev.rollback_mode,
                        prev.restore_bytes.as_deref(),
                        "work-revert-rollback",
                    ),
                    None => {
                        let rb_b = prev.restore_bytes.as_deref().unwrap_or(&[]);
                        remove_live_checked(&live_root, &prev.path, rb_b, "work-revert-rollback")
                    }
                };
                if let Err(e) = rb {
                    rb_errs.push(format!("{}: {e}", prev.path));
                }
            }
            return if rb_errs.is_empty() {
                // Rollback succeeded; keep journal.state="reverting" (or "applied" if non-recovery)
                // Notice: reverting retries are idempotent against both pre & post!
                Err(format!(
                    "--revert failed on `{}` and restored pre-revert state: {err}",
                    item.path
                ))
            } else {
                Err(format!(
                    "--revert failed on `{}` ({err}) and rollback hit error(s): {}; retry --revert --id {}",
                    item.path,
                    rb_errs.join("; "),
                    rec.id
                ))
            };
        }
        reverted_indices.push(idx);
    }

    for item in &plan {
        let actual_h = hash_of(repo_root, &item.path);
        let actual_fp = raw_file_fingerprint(&live_root, repo_root, &item.path)?;
        if actual_h != item.pre_live_hash || actual_fp != item.pre_live_fp {
            return Err(format!(
                "--revert post-restore mismatch on `{}` (expected {}, found {})",
                item.path, item.pre_live_fp, actual_fp
            ));
        }
    }

    journal.state = "reverted".to_string();
    write_journal_under_root(&rec_root, &journal)?;

    rec.apply_state = "reverted".to_string();
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "reverted".to_string();
        arena.revert_count = arena.revert_count.saturating_add(1);
        arena.survived_to_finish = Some(false);
        arena.survival_ratio = Some(0.0);
    }
    write_record(rec_dir, &rec)?;

    if !rec.worktree_path.is_empty() {
        safely_cleanup_verified_worktree(repo_root, &trusted, Path::new(&rec.worktree_path))?;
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
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let _lock = admission_lock(work_root)?;
    let mut rec =
        read_record(rec_dir)?.ok_or_else(|| format!("no work record in {}", rec_dir.display()))?;
    let trusted = load_trusted_run(repo_root, &rec.task, &rec.id)?;
    verify_rec_matches_trusted(&rec, &trusted, "--discard")?;
    if other_live_runs(work_root, None)?
        .iter()
        .any(|r| r.id == rec.id)
    {
        return Err(format!(
            "work run {} is still live; wait for it first",
            rec.id
        ));
    }
    if !trusted.isolated {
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
    let rec_root = Root::open(rec_dir)
        .map_err(|e| format!("record dir {} {}", rec_dir.display(), e.words()))?;
    if let Some(j) = read_journal_under_root(&rec_root)? {
        validate_journal_v2(&j, &rec.id, &trusted.base_head)?;
        if matches!(j.state.as_str(), "applying" | "applied" | "reverting") {
            return Err(format!(
                "work run {} has apply journal in state '{}'; run --revert --id {} before discarding",
                rec.id, j.state, rec.id
            ));
        }
    }
    if !rec.worktree_path.is_empty() {
        safely_cleanup_verified_worktree(repo_root, &trusted, Path::new(&rec.worktree_path))?;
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

    #[test]
    fn journal_v2_validation_rejects_legacy_and_incomplete_entries() {
        let valid_entry = ApplyEntry {
            path: "a.txt".into(),
            kind: "modified".into(),
            pre_live_hash: "h1".into(),
            pre_live_fp: "sha256:aa:mode:0644".into(),
            intended_post_hash: "h2".into(),
            intended_post_fp: "sha256:bb:mode:0644".into(),
            post_live_hash: "h2".into(),
            post_live_fp: "sha256:bb:mode:0644".into(),
            backup_rel: Some("pre/0.bin".into()),
            backup_sha256: "cc".into(),
            pre_mode: None,
            post_mode: None,
        };
        let mut legacy = ApplyJournal {
            version: 1,
            run_id: "01-r".into(),
            state: "applying".into(),
            base_head: "abc".into(),
            entries: vec![valid_entry.clone()],
        };
        assert!(validate_journal_v2(&legacy, "01-r", "abc").is_err());

        legacy.version = JOURNAL_VERSION;
        assert!(validate_journal_v2(&legacy, "01-r", "abc").is_ok());

        let mut no_fp = legacy.clone();
        no_fp.entries[0].intended_post_fp.clear();
        assert!(validate_journal_v2(&no_fp, "01-r", "abc").is_err());

        let mut no_sum = legacy;
        no_sum.entries[0].backup_sha256.clear();
        assert!(validate_journal_v2(&no_sum, "01-r", "abc").is_err());
    }

    #[test]
    fn exchange_publish_and_remove_preserve_competing_writes() {
        let tmp = std::env::temp_dir().join(format!(
            "c3-iso-exch-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let root = Root::open(&tmp).unwrap();

        // 1. Overwrite with stale expected basis preserves actual file contents
        std::fs::write(tmp.join("f.txt"), b"competing-edit\n").unwrap();
        let err = publish_live_exchange(
            &root,
            "f.txt",
            b"worker-new\n",
            None,
            Some(b"old-basis\n"),
            "test-exch",
        )
        .unwrap_err();
        assert!(err.contains("concurrent"), "{err}");
        assert_eq!(
            std::fs::read(tmp.join("f.txt")).unwrap(),
            b"competing-edit\n"
        );

        // 2. Delete with stale expected basis preserves competing contents
        let err_del =
            remove_live_checked(&root, "f.txt", b"old-basis\n", "test-exch-del").unwrap_err();
        assert!(err_del.contains("concurrent"), "{err_del}");
        assert_eq!(
            std::fs::read(tmp.join("f.txt")).unwrap(),
            b"competing-edit\n"
        );

        // 3. Creating when an empty file already exists refuses without overwriting
        std::fs::write(tmp.join("new.txt"), b"").unwrap();
        let err_new =
            publish_live_exchange(&root, "new.txt", b"worker\n", None, None, "test-exch-new")
                .unwrap_err();
        assert!(err_new.contains("concurrent"), "{err_new}");
        assert!(std::fs::read(tmp.join("new.txt")).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
