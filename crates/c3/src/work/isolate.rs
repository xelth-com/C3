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

use crate::contain::{self, ExchangeExpect, Kind, Root};
use crate::engines::worktree::{
    is_link, remove_throwaway_worktree_root, resolve_commit, ThrowawayWorktree,
};
use crate::setup::branches::{is_worker_worktree_name, WORKER_KEEP_FILE};

use super::record::{
    admission_lock_in, foreign_record_in, git_lines, hash_bytes_for_path, is_owner_alive,
    other_live_runs_in, parse_status_porcelain_z, read_record_for_root, status_porcelain_z,
    store_blob_bytes, write_own_record_in, RunRecord, StatusEntry,
};

mod backup;
pub(crate) mod events;
mod mark;
mod own_changes;
mod reconcile;
mod runtime;
mod unseen;

pub use mark::MARKS;
pub(crate) use mark::{mark_run, LedgerGenerations, LedgerMarks};
pub(crate) use own_changes::tamper_blocks;
pub use unseen::UnseenState;

pub(crate) use reconcile::{
    launch_is_uncertain, live_child, live_coordinator, reconcile_run, trusted_busy_runs,
    trusted_run_ids, uncertain_launch_advice, Reconciled, TrustedBusyRun,
};
pub(crate) use runtime::{
    keep_captures_of_failed_attempt, open_capture_root, open_private_run_runtime_root,
    stage_private_prompt, verify_private_run_runtime_roots, with_existing_capture_root,
    StagedPrompt,
};
use runtime::{retire_row_runtime, retire_trusted_run_runtime};
pub use runtime::{TrustedDirId, TrustedRuntimeDirs};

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

/// Refuse a mutation of the live checkout for run `rec_id` while another run may be at work in it, or
/// while the run itself is: by the public records (a live coordinator) AND by the trusted ledger (a
/// worker that outlived its coordinator, a launch nobody can account for, `F25-10`). The caller holds
/// the repository's mutation lock, under which every launch transition is written.
#[allow(clippy::too_many_arguments)]
fn ensure_no_conflicting_live_runs_for_mutation(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    work_root: &Root,
    rec_id: &str,
    changed_paths: &[String],
    op_name: &str,
) -> Result<(), String> {
    let apart = |isolated: bool, scope: &[String]| {
        isolated && (changed_paths.is_empty() || scopes_disjoint(changed_paths, scope))
    };
    if !other_live_runs_in(work_root, Some(rec_id))?
        .into_iter()
        .all(|other| apart(other.isolated, &other.scope))
    {
        return Err(format!(
            "task has a live work run that overlaps or is non-isolated; cannot {op_name} {rec_id} yet"
        ));
    }
    if other_live_runs_in(work_root, None)?
        .iter()
        .any(|r| r.id == rec_id)
    {
        return Err(format!(
            "work run {rec_id} is still live; wait for it first"
        ));
    }
    for busy in trusted_busy_runs(repo_root, collab_root, task, None)? {
        if busy.run_id == rec_id {
            return Err(format!(
                "cannot {op_name} work run {rec_id} yet: {}",
                busy.why
            ));
        }
        if !apart(busy.isolated, &busy.scope) {
            return Err(format!(
                "task has a live work run that overlaps or is non-isolated ({}: {}); cannot {op_name} {rec_id} yet",
                busy.run_id, busy.why
            ));
        }
    }
    Ok(())
}

const BACKUP_DIR_NAME: &str = ".apply-backup";
const PRE_BACKUP_SUBDIR: &str = "pre";
const JOURNAL_FILE_NAME: &str = "journal.json";
const JOURNAL_VERSION: u32 = 2;
const LEDGER_VERSION: u32 = 5;
const WORKTREE_OWNER_FILE: &str = "c3-work-owner";
/// Non-empty sentinel basis passed to `contain::publish_exchange_strict` when expecting target
/// absence, so an existing empty file cannot match.
const ABSENT_SENTINEL_BASIS: &[u8] = b"__c3_absent_exchange_sentinel_v2_9f3a__";

/// Live-tree + git-admin + Unix-mode snapshot captured before and after a worker attempt.
#[derive(Debug, Clone)]
pub struct WorkerLiveSnapshot {
    pub tree: crate::consult::revision::RevisionInfo,
    pub git_admin: BTreeMap<String, String>,
    pub live_modes: BTreeMap<String, u32>,
}

/// Canonical collaboration-root identity for keying the private `work-ledger` (`F10-2`, `F10-10`).
pub fn collab_identity(repo_root: &Path, collab_root: &Path) -> String {
    let lex_repo = crate::state_dir::lexical(repo_root);
    let lex_collab = crate::state_dir::lexical(collab_root);
    if let Some(rel) = c3_core::paths::repo_relative(&lex_repo, &lex_collab) {
        let norm = rel.replace('\\', "/").trim_matches('/').to_string();
        return if norm.is_empty() {
            "repo:.".to_string()
        } else {
            format!("repo:{norm}")
        };
    }
    let abs = std::fs::canonicalize(collab_root)
        .map(crate::providers::dunce_simplify)
        .unwrap_or(lex_collab);
    format!("abs:{}", abs.to_string_lossy().replace('\\', "/"))
}

fn verify_external_collab_anchor(collab_root: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(collab_root) {
        Ok(m) if is_link(&m) => Err(format!(
            "refusing symlinked or junction collab root {}",
            collab_root.display()
        )),
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(format!(
            "collab root {} is not a directory",
            collab_root.display()
        )),
        Err(e) => Err(format!(
            "collab root {} cannot be inspected ({e})",
            collab_root.display()
        )),
    }
}

/// Open `<collab>/<task>/work` strictly through non-following handles anchored at `repo_root`
/// (when `collab_root` is repo-local) or verified external `collab_root` and return that verified
/// [`Root`] handle directly without reopening by pathname (`F10-9`, `F12-6`).
pub(crate) fn open_contained_work_root(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
) -> Result<Root, String> {
    if !c3_core::task_slug::is_slug(task) {
        return Err(format!("invalid task slug `{task}`"));
    }
    if let Some(held) = held_work_root(collab_root, task)? {
        return Ok(held);
    }
    let lex_repo = crate::state_dir::lexical(repo_root);
    let lex_collab = crate::state_dir::lexical(collab_root);
    if let Some(rel) = c3_core::paths::repo_relative(&lex_repo, &lex_collab) {
        let trimmed = rel.replace('\\', "/");
        let trimmed = trimmed.trim_matches('/');
        let anchor = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
        let work_rel = if trimmed.is_empty() {
            format!("{task}/work")
        } else {
            format!("{trimmed}/{task}/work")
        };
        anchor
            .open_child_root(Path::new(&work_rel), false)
            .map_err(|e| {
                let shown = if e.at.as_os_str().is_empty() {
                    work_rel.clone()
                } else {
                    e.at.to_string_lossy().replace('\\', "/")
                };
                format!("refusing unsafe work path `{shown}`: {}", e.why)
            })
    } else {
        verify_external_collab_anchor(collab_root)?;
        let anchor = Root::open(collab_root).map_err(|e| format!("collab root {}", e.words()))?;
        let work_rel = format!("{task}/work");
        anchor
            .open_child_root(Path::new(&work_rel), false)
            .map_err(|e| {
                let shown = if e.at.as_os_str().is_empty() {
                    work_rel.clone()
                } else {
                    e.at.to_string_lossy().replace('\\', "/")
                };
                format!("refusing unsafe work path `{shown}`: {}", e.why)
            })
    }
}

/// (0.3.0) `<collab>/<task>/work` as the run (or the command) of this process holds it.
fn held_work_root(collab_root: &Path, task: &str) -> Result<Option<Root>, String> {
    let work = crate::state_dir::lexical(&collab_root.join(task).join("work"));
    match Root::of_run(&work) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        held => held.map_err(|e| format!("refusing unsafe work path: {e}")),
    }
}

/// Open `<collab>/<task>/work` strictly through non-following handles anchored at `repo_root`
/// (when `collab_root` is repo-local) or verified external `collab_root`, returning `Ok(None)`
/// ONLY when `<collab>`, `<task>`, or `work` is absent without any link along the path (`F12-5`).
pub(crate) fn open_contained_work_root_if_exists(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
) -> Result<Option<Root>, String> {
    if !c3_core::task_slug::is_slug(task) {
        return Err(format!("invalid task slug `{task}`"));
    }
    if let Some(held) = held_work_root(collab_root, task)? {
        return Ok(Some(held));
    }
    let lex_repo = crate::state_dir::lexical(repo_root);
    let lex_collab = crate::state_dir::lexical(collab_root);
    let (anchor, work_rel) = if let Some(rel) =
        c3_core::paths::repo_relative(&lex_repo, &lex_collab)
    {
        let trimmed = rel.replace('\\', "/");
        let trimmed = trimmed.trim_matches('/');
        let anchor = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
        let work_rel = if trimmed.is_empty() {
            format!("{task}/work")
        } else {
            format!("{trimmed}/{task}/work")
        };
        (anchor, work_rel)
    } else {
        match std::fs::symlink_metadata(collab_root) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            _ => verify_external_collab_anchor(collab_root)?,
        }
        let anchor = Root::open(collab_root).map_err(|e| format!("collab root {}", e.words()))?;
        (anchor, format!("{task}/work"))
    };
    match anchor.open_child_root(Path::new(&work_rel), false) {
        Ok(r) => Ok(Some(r)),
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => Ok(None),
        Err(e) => {
            let shown = if e.at.as_os_str().is_empty() {
                work_rel
            } else {
                e.at.to_string_lossy().replace('\\', "/")
            };
            Err(format!("refusing unsafe work path `{shown}`: {}", e.why))
        }
    }
}

/// Open `<collab>/<task>/work/<run_id>` strictly through the verified `work_root` handle without
/// reopening by pathname (`F10-9`, `F12-6`).
pub(crate) fn open_contained_rec_root(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
) -> Result<Root, String> {
    let work_root = open_contained_work_root(repo_root, collab_root, task)?;
    if run_id.is_empty()
        || run_id.contains('/')
        || run_id.contains('\\')
        || run_id == ".."
        || run_id == "."
    {
        return Err(format!("invalid work run id `{run_id}`"));
    }
    work_root
        .open_child_root(Path::new(run_id), false)
        .map_err(|e| format!("refusing unsafe work record `{run_id}`: {}", e.why))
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

fn fingerprint_git_admin_entry(path: &Path, meta: &std::fs::Metadata) -> Result<String, String> {
    if is_link(meta) {
        let target = std::fs::read_link(path)
            .map_err(|e| format!("cannot read git admin link target {}: {e}", path.display()))?;
        return Ok(format!("<symlink:{}>", target.to_string_lossy()));
    }
    if meta.is_file() {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("cannot read git admin file {}: {e}", path.display()))?;
        return Ok(format_raw_fingerprint(&bytes, read_unix_mode(path)));
    }
    Err(format!(
        "unexpected non-file git admin entry {}",
        path.display()
    ))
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
        if meta.is_dir() && !is_link(&meta) {
            walk_git_admin_dir(&path, &rel, out)?;
        } else {
            out.insert(rel, fingerprint_git_admin_entry(&path, &meta)?);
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
                out.insert(file.to_string(), fingerprint_git_admin_entry(&p, &meta)?);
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
                    out.insert(dir.to_string(), fingerprint_git_admin_entry(&d, &meta)?);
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
                    out.insert(
                        format!("wt-admin/{file}"),
                        fingerprint_git_admin_entry(&p, &meta)?,
                    );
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
                modes.insert(rel.clone(), meta.permissions().mode() & 0o7777);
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
    if tree.tree_sha256.is_empty() || tree.content_sha256.is_empty() {
        return Err("incomplete live tree snapshot (empty tree or tracked content digest)".into());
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

/// One coordinator-authenticated transaction plan entry stored in the private `work-ledger`
/// (`F10-3`, `F10-7`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustedTxEntry {
    pub path: String,
    pub kind: String,
    pub pre_live_hash: String,
    pub pre_live_fp: String,
    pub intended_post_hash: String,
    pub intended_post_fp: String,
    #[serde(default)]
    pub post_live_hash: String,
    #[serde(default)]
    pub post_live_fp: String,
    #[serde(default)]
    pub backup_rel: Option<String>,
    #[serde(default)]
    pub backup_sha256: String,
    #[serde(default)]
    pub pre_mode: Option<u32>,
    #[serde(default)]
    pub post_mode: Option<u32>,
    #[serde(default)]
    pub delete_stage_name: Option<String>,
}

/// Coordinator-owned transaction plan persisted before any live file mutation (`F10-3`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TrustedTxPlan {
    pub collab_id: String,
    pub task: String,
    pub run_id: String,
    pub generation: String,
    #[serde(default)]
    pub tmp_nonce: String,
    pub base_head: String,
    pub phase: String,
    pub entries: Vec<TrustedTxEntry>,
}

/// In-flight pre-spawn resume claim metadata persisted in the coordinator ledger so a crash
/// or `run.json` write failure between claim and launch can recover cleanly (`F14-13`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TrustedPendingClaim {
    pub prev_outcome: String,
    pub prev_attempt: i64,
    pub prev_resumes: i64,
    pub owner_pid: i64,
    pub owner_start: String,
    /// `true` for v5+ 3-state (`claiming -> launching -> running`) claims where `claiming` is
    /// strictly pre-spawn (`F21-5`). Legacy `< v5` claims default to `false` and are reclassified
    /// as uncertain (`launching`) rather than auto-replayed.
    #[serde(default)]
    pub claim_protocol_v2: bool,
}

/// Coordinator-owned immutable run metadata stored in `<codex home>/c3/work-ledger/<repo>.json`
/// outside worker `.collab/` write access (`F10-1..F10-15`, `F14-2`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrustedRunRecord {
    #[serde(default)]
    pub collab_id: String,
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
    pub max_resumes: i64,
    #[serde(default)]
    pub attempt: i64,
    #[serde(default)]
    pub resumes: i64,
    #[serde(default)]
    pub started: String,
    #[serde(default)]
    pub baseline_red: bool,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub provider: String,
    /// The plan slug of the roster entry the run was launched through (`""` = none, or a run of an
    /// older c3): a resume is refused while it is switched off.
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub launch_argv: Vec<String>,
    #[serde(default)]
    pub task_kind: String,
    #[serde(default)]
    pub timeout_sec: i64,
    #[serde(default)]
    pub quota_window_sec: i64,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub pending_claim: Option<TrustedPendingClaim>,
    #[serde(default)]
    pub active_child_pid: Option<i64>,
    #[serde(default)]
    pub active_child_start: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub apply_eligible: bool,
    #[serde(default)]
    pub lifecycle: String,
    #[serde(default)]
    pub overlay_hashes: BTreeMap<String, String>,
    #[serde(default)]
    pub overlay_fingerprints: BTreeMap<String, String>,
    #[serde(default)]
    pub pre_live_modes: BTreeMap<String, u32>,
    #[serde(default)]
    pub verified_files: Vec<String>,
    #[serde(default)]
    pub verified_fingerprints: BTreeMap<String, String>,
    #[serde(default)]
    pub check_passed: Option<bool>,
    /// Set once and never cleared: the live checkout changed while the run worked.
    #[serde(default)]
    pub tampered: bool,
    /// (own-changes) What changed in the live checkout while the run worked, over all its attempts
    /// (sorted, each once). Empty with `tampered` set: a row of an earlier version, which cannot be
    /// confirmed as the coordinator's own changes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tampered_paths: Vec<String>,
    /// (own-changes) How often changes were put on that list: a confirmation code stands for the
    /// list and this number, so a listed path that changes again kills it too.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tamper_sightings: u32,
    /// (own-changes) The check of a confirmation that is running, or that nobody settled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_check: Option<own_changes::OwnCheck>,
    /// (own-changes) The change stopped the run's `--check`, and the check had not failed by then:
    /// `outcome` is `check_failed` without the check having failed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub check_stopped_by_tamper: bool,
    /// (own-changes) The coordinator said that the changes in `tampered_paths` are its own. It counts
    /// only while its code is the code of the list as it is now ([`tamper_blocks`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_changes: Option<super::record::OwnChanges>,
    /// The coordinator's word on the finished run (`--mark`). Beside the facts: it decides nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinator_mark: Option<super::record::CoordinatorMark>,
    #[serde(default)]
    pub scope_violations: Vec<String>,
    #[serde(default)]
    pub tx_plan: Option<TrustedTxPlan>,
    #[serde(default)]
    pub cleanup_complete: bool,
    /// (`F25-6`) The run was registered by a version that records its FIRST child too: `running`
    /// without a child then means that none was started yet. `false` (a row of an earlier version)
    /// means that it says nothing: such a row is an uncertain launch ([`launch_is_uncertain`]).
    #[serde(default)]
    pub initial_launch_v2: bool,
    /// (`F25-9`, `F25-10`) The coordinator that last started (or claimed) a turn of the run. Unlike
    /// the pid in the public `run.json`, a worker cannot rewrite it.
    #[serde(default)]
    pub owner_pid: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub owner_start: String,
    /// (`F25-7`) The identities of the private runtime directories made for the run.
    #[serde(default)]
    pub runtime_dirs: TrustedRuntimeDirs,
    /// (`F25-14`) The private runtime storage still has to be removed (set before the first
    /// directory is made, cleared when its absence was confirmed) ...
    #[serde(default)]
    pub runtime_cleanup_pending: bool,
    /// ... and why the last attempt to do so failed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub runtime_cleanup_error: String,
    /// (`F27-13`) `--reconcile` closed the run here, and its public `run.json` still has to be
    /// brought in line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub public_sync_pending: bool,
    /// (`F27-11`) What the public `events.jsonl` of the run may be, as C3 wrote it: its SHA-256
    /// after the last attempt, [`events::ABSENT`] from the registration until the first one was
    /// published; two values while a new version is being put in place. Empty: a row of an earlier
    /// version, which says nothing about the stream - not even that there is none (`F30-4`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events_digests: Vec<String>,
    /// (`F30-8`, a run in the live checkout) The output of a worker lies in the private storage and
    /// could not be copied into the run's record: the storage stays until `--reconcile` copied it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub captures_owed: bool,
    /// The `--check` of the last attempt, for a record that is rebuilt from this row: its exit code and
    /// why it stopped say whether the worker failed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<super::record::CheckRecord>,
    /// When the last attempt ended (RFC3339).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ended: String,
    /// (`--isolate --check`) What C3's own check before the worker made or changed in the worktree, by
    /// fingerprint: while a file still is that, it is not the worker's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub left_by_check: BTreeMap<String, String>,
    /// (`--isolate`) The [`UnseenState`] of the worktree right before the worker. `None`: a run of an
    /// earlier version, of which nobody knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unseen_before: Option<UnseenState>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Whether `r` is the ledger row of exactly this run and generation.
fn row_is(
    r: &TrustedRunRecord,
    collab_id: &str,
    task: &str,
    run_id: &str,
    generation: &str,
) -> bool {
    !r.collab_id.is_empty()
        && r.collab_id == collab_id
        && r.task == task
        && r.run_id == run_id
        && r.generation == generation
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrustedApplyRecord {
    #[serde(default)]
    collab_id: String,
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
    let paths = locate_ledger(repo_root)?;
    if let Some(base) = paths.1.parent() {
        crate::state_dir::ensure_private_dir(base)?;
    }
    Ok(paths)
}

/// [`repo_ledger_paths`] for a reader: the directory is not made.
fn locate_ledger(repo_root: &Path) -> Result<(PathBuf, PathBuf), String> {
    let base = {
        #[cfg(test)]
        let test_override = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_CODEX_HOME");
        #[cfg(not(test))]
        let test_override: Option<String> = None;
        if let Some(h) = test_override.filter(|s| !s.trim().is_empty()) {
            PathBuf::from(h).join("c3").join("work-ledger")
        } else {
            let home = crate::providers::get_codex_home();
            if !home.trim().is_empty() {
                // absolute: a worker runs in another directory than C3
                std::path::absolute(&home)
                    .map_err(|e| format!("cannot make the Codex home {home} absolute: {e}"))?
                    .join("c3")
                    .join("work-ledger")
            } else if let Some(common) = git_common_dir(repo_root) {
                common.join("c3-work-ledger")
            } else {
                return Err(
                    "cannot locate private ledger directory (CODEX_HOME unset and no git common dir)"
                        .into(),
                );
            }
        }
    };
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
    // Support explicit migration from pre-v2 legacy Vec<ApplyRecord> array format (`F10-10`).
    if let Ok(legacy_arr) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
        let mut applies = Vec::with_capacity(legacy_arr.len());
        for item in legacy_arr {
            let run_id = item
                .get("run_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let task = item
                .get("task")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let applied_at = item
                .get("applied_at")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let base_head = item
                .get("base_head")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let mut entries = Vec::new();
            if let Some(arr) = item.get("entries").and_then(|v| v.as_array()) {
                for ent in arr {
                    if let Some(tup) = ent.as_array() {
                        let p = tup.first().and_then(|v| v.as_str()).unwrap_or_default();
                        let h = tup.get(1).and_then(|v| v.as_str()).unwrap_or_default();
                        let fp = tup.get(2).and_then(|v| v.as_str()).unwrap_or_default();
                        if !p.is_empty() {
                            entries.push((p.to_string(), h.to_string(), fp.to_string()));
                        }
                    }
                }
            }
            if !run_id.is_empty() {
                applies.push(TrustedApplyRecord {
                    collab_id: String::new(),
                    run_id,
                    task,
                    generation: String::new(),
                    applied_at,
                    base_head,
                    entries,
                });
            }
        }
        return Ok(WorkLedger {
            version: LEDGER_VERSION,
            runs: Vec::new(),
            applies,
        });
    }
    let mut ledger: WorkLedger = serde_json::from_str(&raw)
        .map_err(|e| format!("corrupt work-ledger {}: {e}", ledger_path.display()))?;
    if ledger.version < 2 || ledger.version > LEDGER_VERSION {
        return Err(format!(
            "unsupported work-ledger version {} in {} (expected 2..={LEDGER_VERSION})",
            ledger.version,
            ledger_path.display()
        ));
    }
    if ledger.version < 5 {
        for r in &mut ledger.runs {
            if matches!(r.lifecycle.as_str(), "reverted" | "discarded")
                && !r.cleanup_complete
                && r.tx_plan.is_none()
            {
                let wt_absent = r.worktree_path.is_empty()
                    || matches!(
                        Path::new(&r.worktree_path).symlink_metadata(),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound
                    );
                if wt_absent {
                    r.cleanup_complete = true;
                }
            }
        }
    }
    // Any legacy claiming row that predates v5's 3-state `claiming -> launching -> running`
    // protocol (`!claim_protocol_v2`) could have spawned a child before coordinator death; classify
    // it as uncertain `launching` so automatic replay is refused (`F21-5`).
    for r in &mut ledger.runs {
        if r.outcome == "claiming"
            && !r
                .pending_claim
                .as_ref()
                .is_some_and(|pc| pc.claim_protocol_v2)
        {
            r.outcome = "launching".to_string();
        }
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

fn is_terminal_evictable_run(r: &TrustedRunRecord) -> bool {
    let terminal_lifecycle = (matches!(r.lifecycle.as_str(), "reverted" | "discarded")
        && r.cleanup_complete)
        || (!r.isolated && r.lifecycle == "live_terminal");
    // (`F25-14`) a row that still owes the removal of its runtime storage is the only record of it,
    // and so is one whose `run.json` still has to be closed (`F30-6`; a discarded run has its
    // closing record already)
    terminal_lifecycle
        && !r.runtime_cleanup_pending
        && !(r.public_sync_pending && r.lifecycle != "discarded")
        && !r.tx_plan.as_ref().is_some_and(|p| {
            matches!(
                p.phase.as_str(),
                "preparing" | "cancelling" | "prepared" | "applying" | "applied" | "reverting"
            )
        })
}

pub fn register_trusted_run(repo_root: &Path, mut rec: TrustedRunRecord) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    if rec.lifecycle.is_empty() {
        rec.lifecycle = "active".to_string();
    }
    runtime::retry_owed_runtime_cleanups(&ledger_path, &mut ledger);
    if let Some(existing) = ledger.runs.iter().find(|r| {
        r.collab_id == rec.collab_id
            && r.task == rec.task
            && r.run_id == rec.run_id
            && !is_terminal_evictable_run(r)
            && r.generation != rec.generation
    }) {
        return Err(format!(
            "trusted run record for {}/{} already exists under active generation '{}'",
            rec.task, rec.run_id, existing.generation
        ));
    }
    ledger.runs.retain(|r| {
        !(r.collab_id == rec.collab_id
            && r.task == rec.task
            && r.run_id == rec.run_id
            && (r.generation == rec.generation || is_terminal_evictable_run(r)))
    });
    ledger.runs.push(rec);
    // Prune only terminal (reverted/discarded/live_terminal) rows without active tx_plans (`F10-10`, `F14-16`).
    while ledger.runs.len() > 512 {
        if let Some(pos) = ledger.runs.iter().position(is_terminal_evictable_run) {
            ledger.runs.remove(pos);
        } else {
            break;
        }
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

/// Bind immutable launch parameters (`engine`, `provider`, `plan`, `model`, `session_id`,
/// `launch_argv`, `task_kind`, `timeout_sec`, `quota_window_sec`, `effort`, `baseline_red`) in the coordinator
/// ledger before the initial child spawns (`F14-2`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_trusted_run_launch_meta(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    engine: &str,
    provider: &str,
    plan: &str,
    model: &str,
    session_id: &str,
    launch_argv: &[String],
    task_kind: &str,
    timeout_sec: i64,
    quota_window_sec: i64,
    effort: &str,
    baseline_red: bool,
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} while binding launch metadata")
        })?;
    row.engine = engine.to_string();
    row.provider = provider.to_string();
    row.plan = plan.to_string();
    row.model = model.to_string();
    row.session_id = session_id.to_string();
    row.launch_argv = launch_argv.to_vec();
    row.task_kind = task_kind.to_string();
    row.timeout_sec = timeout_sec;
    row.quota_window_sec = quota_window_sec;
    row.effort = effort.to_string();
    row.baseline_red = baseline_red;
    write_trusted_ledger(&ledger_path, &ledger)
}

/// Bind the emitted session/thread id write-once before verification/self-fix runs (`F14-2`).
pub(crate) fn set_trusted_run_session_id_if_empty(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    session_id: &str,
) -> Result<(), String> {
    let sid = session_id.trim();
    if sid.is_empty() {
        return Ok(());
    }
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} while recording session_id")
        })?;
    if row.session_id.trim().is_empty() {
        row.session_id = sid.to_string();
        write_trusted_ledger(&ledger_path, &ledger)?;
    }
    Ok(())
}

pub(crate) fn effective_row_resume_cap(row_max_resumes: i64, cap_override: Option<i64>) -> i64 {
    let base = if row_max_resumes > 0 {
        row_max_resumes
    } else {
        super::MAX_RESUMES_DEFAULT
    };
    cap_override
        .filter(|&c| c > 0)
        .map(|c| c.min(base))
        .unwrap_or(base)
}

/// Record a coordinator-authorized resume/self-fix claim in `"claiming"` state while holding the
/// already-acquired repository mutation lock (`F14-1`, `F14-12`, `F14-13`, `F15-2`, `F15-3`, `F15-6`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_trusted_resume_claim_locked(
    repo_root: &Path,
    _repo_lock: &RepoMutationLock,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    mode: &str,
    expected_resumes: i64,
    cap_override: Option<i64>,
    owner_pid: i64,
    owner_start: &str,
) -> Result<(i64, i64, i64), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} during resume claim")
        })?;
    if row.tampered {
        return Err(format!(
            "isolated work run {run_id} recorded live-tree tampering; refusing claim"
        ));
    }
    if row.lifecycle != "active" || row.tx_plan.is_some() {
        return Err(format!(
            "work run {run_id} is not resumable (lifecycle '{}')",
            row.lifecycle
        ));
    }
    if row.outcome == "launching" {
        return Err(format!(
            "work run {run_id} died in 'launching' state (uncertain child launch; attempt {} already charged); it is not resumed: {}",
            row.attempt,
            uncertain_launch_advice(task, run_id)
        ));
    }
    if let Some(cpid) = live_child(row) {
        return Err(format!(
            "work run {run_id} worker child pid {cpid} is still alive; refusing concurrent launch"
        ));
    }
    if row.outcome == "claiming" {
        if let Some(pc) = row.pending_claim.take() {
            if !pc.claim_protocol_v2 {
                row.pending_claim = Some(pc);
                row.outcome = "launching".to_string();
                let _ = write_trusted_ledger(&ledger_path, &ledger);
                return Err(format!(
                    "work run {run_id} has an ambiguous legacy pre-v5 claim (uncertain launch); refusing automatic replay"
                ));
            }
            if is_owner_alive(pc.owner_pid, &pc.owner_start) {
                row.pending_claim = Some(pc);
                return Err(format!(
                    "work run {run_id} already has an active pre-spawn claim"
                ));
            }
            row.outcome = pc.prev_outcome;
            row.attempt = pc.prev_attempt;
            row.resumes = pc.prev_resumes;
        } else {
            return Err(format!(
                "work run {run_id} is stuck in 'claiming' without owner metadata"
            ));
        }
    }
    if row.resumes != expected_resumes {
        return Err(format!(
            "work run {run_id} coordinator resume count changed ({} now, {expected_resumes} expected); refusing stale claim",
            row.resumes
        ));
    }
    let outcome_ok = match mode {
        "foreground" => matches!(row.outcome.as_str(), "quota" | "timeout"),
        "alarm" => matches!(row.outcome.as_str(), "quota" | "waiting_quota"),
        "self_fix" => row.outcome == "running",
        _ => false,
    };
    if !outcome_ok {
        return Err(format!(
            "work run {run_id} coordinator outcome '{}' is not resumable in '{mode}' mode",
            row.outcome
        ));
    }
    let eff_cap = effective_row_resume_cap(row.max_resumes, cap_override);
    if matches!(mode, "foreground" | "alarm") && row.resumes >= eff_cap {
        return Err(format!(
            "work run {run_id} spent its resume cap (coordinator {}/{}); refusing claim",
            row.resumes, eff_cap
        ));
    }
    let new_resumes = if mode == "self_fix" {
        row.resumes
    } else {
        row.resumes + 1
    };
    let new_attempt = row.attempt + 1;
    row.owner_pid = Some(owner_pid);
    row.owner_start = owner_start.to_string();
    row.pending_claim = Some(TrustedPendingClaim {
        prev_outcome: row.outcome.clone(),
        prev_attempt: row.attempt,
        prev_resumes: row.resumes,
        owner_pid,
        owner_start: owner_start.to_string(),
        claim_protocol_v2: true,
    });
    row.attempt = new_attempt;
    row.resumes = new_resumes;
    row.outcome = "claiming".to_string();
    row.apply_eligible = false;
    write_trusted_ledger(&ledger_path, &ledger)?;
    Ok((new_attempt, new_resumes, eff_cap))
}

/// Retire a newly registered trusted run that failed BEFORE spawning any child process (e.g.
/// runtime prep, launch metadata binding, or initial `run.json` publication failure, `F21-17`).
pub(crate) fn abort_unlaunched_trusted_run(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    worktree_removed: bool,
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let Some(row) = ledger.runs.iter_mut().find(|r| {
        !r.collab_id.is_empty()
            && r.collab_id == cid
            && r.task == task
            && r.run_id == run_id
            && r.generation == generation
    }) else {
        return Ok(());
    };
    row.outcome = "refused".to_string();
    row.apply_eligible = false;
    row.pending_claim = None;
    row.active_child_pid = None;
    row.active_child_start.clear();
    row.lifecycle = if row.isolated {
        "discarded".to_string()
    } else {
        "live_terminal".to_string()
    };
    let retired = retire_row_runtime(&ledger_path, row);
    row.cleanup_complete = retired.is_ok() && (worktree_removed || !row.isolated);
    write_trusted_ledger(&ledger_path, &ledger)?;
    retired
}

/// Transition a newly registered run into durable `"launching"` right before spawning its initial
/// worker child so coordinator crash before `on_running` never permits unsafe `--discard` (`F23-5`).
pub(crate) fn mark_trusted_initial_launching(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    owner_pid: i64,
    owner_start: &str,
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let Some(row) = ledger.runs.iter_mut().find(|r| {
        !r.collab_id.is_empty()
            && r.collab_id == cid
            && r.task == task
            && r.run_id == run_id
            && r.generation == generation
    }) else {
        return Err(format!(
            "trusted work ledger entry for `{run_id}` disappeared before initial launch"
        ));
    };
    row.outcome = "launching".to_string();
    row.pending_claim = Some(TrustedPendingClaim {
        prev_outcome: "refused".to_string(),
        prev_attempt: 0,
        prev_resumes: 0,
        owner_pid,
        owner_start: owner_start.to_string(),
        claim_protocol_v2: true,
    });
    write_trusted_ledger(&ledger_path, &ledger)
}

/// Record the spawned initial worker child PID/start-time and transition `"launching"` -> `"running"`
/// inside the `on_running` callback (`F23-5`). A row that is gone or not in the launch this process
/// began is an `Err`, which the caller reports (`F25-9`): the child would otherwise run unrecorded.
pub(crate) fn set_trusted_initial_active_child(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    child_pid: i64,
    child_start: &str,
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let Some(row) = ledger
        .runs
        .iter_mut()
        .find(|r| row_is(r, &cid, task, run_id, generation))
    else {
        return Err(format!(
            "the worker of run {run_id} was started (pid {child_pid}), but the run's trusted ledger entry is gone"
        ));
    };
    if row.outcome != "launching" {
        return Err(format!(
            "the worker of run {run_id} was started (pid {child_pid}), but the ledger has the run as '{}', not 'launching'",
            row.outcome
        ));
    }
    row.outcome = "running".to_string();
    row.pending_claim = None;
    row.active_child_pid = Some(child_pid);
    row.active_child_start = child_start.to_string();
    write_trusted_ledger(&ledger_path, &ledger)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn mark_trusted_resume_launching_locked(
    repo_root: &Path,
    _repo_lock: &RepoMutationLock,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    owner_pid: i64,
    owner_start: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} on pre-spawn launch mark")
        })?;
    if row.outcome != "claiming" {
        return Err(format!(
            "cannot mark launching for {run_id}: unexpected outcome '{}'",
            row.outcome
        ));
    }
    match row.pending_claim.as_ref() {
        Some(pc) if pc.owner_pid == owner_pid && pc.owner_start == owner_start => {}
        _ => {
            return Err(format!(
                "cannot mark launching for {run_id}: pending claim owner mismatch"
            ));
        }
    }
    row.outcome = "launching".to_string();
    write_trusted_ledger(&ledger_path, &ledger)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn downgrade_trusted_launching_to_claiming_locked(
    repo_root: &Path,
    _repo_lock: &RepoMutationLock,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    owner_pid: i64,
    owner_start: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} on launch downgrade")
        })?;
    if row.outcome == "launching" {
        match row.pending_claim.as_ref() {
            Some(pc) if pc.owner_pid == owner_pid && pc.owner_start == owner_start => {
                row.outcome = "claiming".to_string();
            }
            _ => {
                return Err(format!(
                    "cannot downgrade launch for {run_id}: pending claim owner mismatch"
                ));
            }
        }
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn commit_trusted_resume_claim_locked(
    repo_root: &Path,
    _repo_lock: &RepoMutationLock,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    owner_pid: i64,
    owner_start: &str,
    child_pid: i64,
    child_start: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| format!("trusted run record missing for {task}/{run_id} on claim commit"))?;
    if !matches!(row.outcome.as_str(), "launching" | "claiming") {
        return Err(format!(
            "cannot commit claim for {run_id}: unexpected outcome '{}'",
            row.outcome
        ));
    }
    if let Some(pc) = row.pending_claim.as_ref() {
        if pc.owner_pid != owner_pid || pc.owner_start != owner_start {
            return Err(format!("cannot commit claim for {run_id}: owner mismatch"));
        }
    }
    row.outcome = "running".to_string();
    row.active_child_pid = Some(child_pid);
    row.active_child_start = child_start.to_string();
    row.pending_claim = None;
    write_trusted_ledger(&ledger_path, &ledger)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn rollback_trusted_resume_claim_locked(
    repo_root: &Path,
    _repo_lock: &RepoMutationLock,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    owner_pid: i64,
    owner_start: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} on claim rollback")
        })?;
    if row.outcome == "claiming" {
        if let Some(pc) = row.pending_claim.take() {
            if pc.owner_pid == owner_pid && pc.owner_start == owner_start {
                row.outcome = pc.prev_outcome;
                row.attempt = pc.prev_attempt;
                row.resumes = pc.prev_resumes;
            } else {
                row.pending_claim = Some(pc);
                return Err(format!(
                    "cannot rollback claim for {run_id}: owner mismatch"
                ));
            }
        }
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

/// Promote `apply_eligible = true` under the held repository lock ONLY AFTER final `run.json`
/// persistence has succeeded (`F14-14`).
pub(crate) fn promote_trusted_apply_eligible_locked(
    repo_root: &Path,
    _repo_lock: &RepoMutationLock,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} while promoting eligibility")
        })?;
    row.apply_eligible = row.isolated
        && row.outcome == "done"
        && !tamper_blocks(row)
        && row.scope_violations.is_empty()
        && row.check_passed.unwrap_or(true);
    write_trusted_ledger(&ledger_path, &ledger)
}

/// What one attempt saw of the live checkout changing while it worked.
#[derive(Debug, Clone, Copy, Default)]
pub struct TamperSeen<'a> {
    /// The run is `tampered` (by this attempt or an earlier one).
    pub tampered: bool,
    /// The paths named so far; the ledger joins them to the ones it has.
    pub paths: &'a [String],
    /// The change stopped the `--check`, and the check that ran last had passed.
    pub check_stopped: bool,
}

/// What else the ledger keeps of an attempt's end.
#[derive(Debug, Clone, Copy, Default)]
pub struct EndFacts<'a> {
    /// The `--check` as `run.json` gets it.
    pub check: Option<&'a super::record::CheckRecord>,
    /// The worker's output could not be copied into the record: the write that closes the run keeps the
    /// originals ([`TrustedRunRecord::captures_owed`]).
    pub captures_owed: bool,
}

/// Record an attempt's end in the trusted ledger. Returns the ledger's list of what changed in the
/// live checkout while the run worked (the union over its attempts), for `run.json` to mirror.
#[allow(clippy::too_many_arguments)]
pub fn update_trusted_run_verification(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    outcome: &str,
    apply_eligible: bool,
    session_id: Option<&str>,
    pre_live_modes: Option<&BTreeMap<String, u32>>,
    verified_files: Vec<String>,
    verified_fingerprints: BTreeMap<String, String>,
    check_passed: Option<bool>,
    tamper: TamperSeen<'_>,
    scope_violations: Vec<String>,
    facts: EndFacts<'_>,
) -> Result<Vec<String>, String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} (generation mismatch or unregistered)")
        })?;
    row.outcome = outcome.to_string();
    row.pending_claim = None;
    row.ended = super::iso_now();
    row.captures_owed |= facts.captures_owed && !row.isolated;
    if outcome != "running" {
        row.active_child_pid = None;
        row.active_child_start.clear();
    }
    if tamper.tampered {
        own_changes::note_changes(row, tamper.paths);
    }
    if row.session_id.trim().is_empty() {
        if let Some(sid) = session_id.map(str::trim).filter(|s| !s.is_empty()) {
            row.session_id = sid.to_string();
        }
    }
    if let Some(modes) = pre_live_modes {
        if row.pre_live_modes.is_empty() {
            row.pre_live_modes = modes.clone();
        }
    }
    if outcome != "quota" {
        row.verified_files = verified_files;
        row.verified_fingerprints = verified_fingerprints;
        row.check_passed = check_passed;
        row.check = facts.check.cloned();
        row.check_stopped_by_tamper = tamper.check_stopped && outcome == "check_failed";
        row.scope_violations = scope_violations;
        row.apply_eligible = row.isolated
            && outcome == "done"
            && apply_eligible
            && !tamper_blocks(row)
            && row.scope_violations.is_empty();
    } else {
        row.apply_eligible = false;
    }
    if !row.isolated {
        let base_cap = effective_row_resume_cap(row.max_resumes, None);
        let terminal_outcome =
            matches!(outcome, "done" | "died" | "check_failed" | "artifact_error")
                || row.tampered
                || (matches!(outcome, "quota" | "timeout") && row.resumes >= base_cap);
        if terminal_outcome {
            row.lifecycle = "live_terminal".to_string();
            // (`F25-14`) no later turn needs the runtime storage. A removal that fails (a process
            // still has a file open) does not make the run's result worse: it is said here, stays
            // owed in the ledger, and is tried again by the next run and by `--reconcile`.
            let retired = retire_row_runtime(&ledger_path, row);
            row.cleanup_complete = retired.is_ok();
            if let Err(why) = retired {
                eprintln!(
                    "{}: {why}; it is tried again by the next run and by `c3 work --task {task} --id {run_id} --reconcile`",
                    super::TOOL
                );
            }
        }
    }
    let tampered_paths = row.tampered_paths.clone();
    write_trusted_ledger(&ledger_path, &ledger)?;
    Ok(tampered_paths)
}

pub fn find_trusted_run(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
) -> Result<Option<TrustedRunRecord>, String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    Ok(ledger.runs.into_iter().rfind(|r| {
        !r.collab_id.is_empty() && r.collab_id == cid && r.task == task && r.run_id == run_id
    }))
}

pub fn load_trusted_run(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
) -> Result<TrustedRunRecord, String> {
    find_trusted_run(repo_root, collab_root, task, run_id)?.ok_or_else(|| {
        format!(
            "missing coordinator trusted run record for {task}/{run_id}; cannot authorize mutation or resume"
        )
    })
}

fn clear_trusted_tx_plan(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} while clearing tx plan")
        })?;
    row.tx_plan = None;
    write_trusted_ledger(&ledger_path, &ledger)
}

/// The worktree of a finished run is gone: retire its private runtime storage too, and only then
/// record the cleanup as complete (`F25-14`). An `Err` leaves the run with a cleanup to repeat.
fn mark_trusted_run_cleanup_complete(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} while marking cleanup_complete")
        })?;
    let retired = retire_row_runtime(&ledger_path, row);
    row.cleanup_complete = retired.is_ok();
    write_trusted_ledger(&ledger_path, &ledger)?;
    retired
}

fn set_trusted_tx_plan(
    repo_root: &Path,
    collab_root: &Path,
    plan: &TrustedTxPlan,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == plan.task
                && r.run_id == plan.run_id
                && r.generation == plan.generation
        })
        .ok_or_else(|| {
            format!(
                "trusted run record missing for {}/{} while saving tx plan",
                plan.task, plan.run_id
            )
        })?;
    row.tx_plan = Some(plan.clone());
    write_trusted_ledger(&ledger_path, &ledger)
}

fn update_trusted_tx_phase_and_lifecycle(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    new_phase: &str,
    new_lifecycle: Option<&str>,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(repo_root, collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == task
                && r.run_id == run_id
                && r.generation == generation
        })
        .ok_or_else(|| {
            format!("trusted run record missing for {task}/{run_id} (generation {generation})")
        })?;
    if let Some(plan) = row.tx_plan.as_mut() {
        plan.phase = new_phase.to_string();
    }
    if let Some(lc) = new_lifecycle {
        row.lifecycle = lc.to_string();
        if matches!(lc, "reverted" | "discarded") {
            row.apply_eligible = false;
        }
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

#[allow(clippy::too_many_arguments)]
fn mark_tx_applied_and_append_apply(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    run_id: &str,
    generation: &str,
    applied_at: &str,
    base_head: &str,
    ledger_entries: &[(String, String, String)],
    completed_tx_entries: &[TrustedTxEntry],
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    ledger.version = LEDGER_VERSION;
    let cid = collab_identity(repo_root, collab_root);
    if let Some(row) = ledger.runs.iter_mut().find(|r| {
        !r.collab_id.is_empty()
            && r.collab_id == cid
            && r.task == task
            && r.run_id == run_id
            && r.generation == generation
    }) {
        row.lifecycle = "applied".to_string();
        if let Some(plan) = row.tx_plan.as_mut() {
            plan.phase = "applied".to_string();
            plan.entries = completed_tx_entries.to_vec();
        }
    }
    ledger.applies.retain(|r| {
        !(r.collab_id == cid && r.task == task && r.run_id == run_id && r.generation == generation)
    });
    ledger.applies.push(TrustedApplyRecord {
        collab_id: cid,
        run_id: run_id.to_string(),
        task: task.to_string(),
        generation: generation.to_string(),
        applied_at: applied_at.to_string(),
        base_head: base_head.to_string(),
        entries: ledger_entries.to_vec(),
    });
    if ledger.applies.len() > 256 {
        let drop_n = ledger.applies.len() - 256;
        ledger.applies.drain(..drop_n);
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

/// Filter out live-tree paths legitimately written by C3 `--apply` for a sibling isolated run
/// authenticated by the private `work-ledger` (keyed by `(collab_id, task, run_id, generation)`),
/// its verified `journal.json` loaded through contained handles, disjoint from `self_scope`, and
/// matching live bytes AND Unix mode.
#[allow(clippy::too_many_arguments)]
pub fn filter_sibling_applied_paths(
    work_root: &Path,
    collab_root: &Path,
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
    let cid = collab_identity(repo_root, collab_root);
    let _ = work_root;
    let Ok(live_root) = Root::open(repo_root) else {
        return paths;
    };

    let mut legitimate: BTreeSet<String> = BTreeSet::new();
    for rec in &ledger.applies {
        if rec.collab_id.is_empty() || rec.collab_id != cid {
            continue;
        }
        if rec.task == self_task && rec.run_id == self_id {
            continue;
        }
        if rec.generation.is_empty() {
            continue;
        }
        let still_applied = ledger.runs.iter().any(|r| {
            !r.collab_id.is_empty()
                && r.collab_id == cid
                && r.task == rec.task
                && r.run_id == rec.run_id
                && r.generation == rec.generation
                && r.lifecycle == "applied"
                && r.tx_plan
                    .as_ref()
                    .is_some_and(|p| p.phase == "applied" && p.generation == rec.generation)
        });
        if !still_applied {
            continue;
        }
        let Ok(ap) = chrono::DateTime::parse_from_rfc3339(&rec.applied_at) else {
            continue;
        };
        if ap < self_start_ts {
            continue;
        }
        let Ok(sib_root) = open_contained_rec_root(repo_root, collab_root, &rec.task, &rec.run_id)
        else {
            continue;
        };
        let Ok(Some(journal)) = read_journal_under_root(&sib_root) else {
            continue;
        };
        if journal.version != JOURNAL_VERSION
            || journal.state != "applied"
            || journal.task != rec.task
            || journal.run_id != rec.run_id
            || journal.generation != rec.generation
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
            let Ok((live_fp, live_now)) = (match read_bytes_and_mode_under_root(&live_root, path) {
                Ok(None) => Ok(("<absent>".to_string(), "<absent>".to_string())),
                Ok(Some((b, m))) => hash_bytes_for_path(repo_root, path, &b)
                    .map(|h| (format_raw_fingerprint(&b, m), h)),
                Err(e) => Err(e),
            }) else {
                continue;
            };
            if &live_fp == post_fp && &live_now == post_hash {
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
    collab_root: &Path,
    repo_root: &Path,
    before: &WorkerLiveSnapshot,
    after: &WorkerLiveSnapshot,
    self_task: &str,
    self_id: &str,
    self_started: &str,
    self_scope: &[String],
) -> Vec<String> {
    let mut hits: Vec<String> = Vec::new();
    if before.tree.tree_sha256.is_empty()
        || after.tree.tree_sha256.is_empty()
        || before.tree.content_sha256.is_empty()
        || after.tree.content_sha256.is_empty()
    {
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
            collab_root,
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
#[derive(Debug)]
pub struct IsolatedWorktree {
    pub path: PathBuf,
    /// (`F25-5`) The worktree's directory, opened once right after the checkout and held since: all
    /// that is staged into it, started in it or removed of it goes through this handle, never
    /// through `path` again.
    pub(crate) root: Root,
    /// (`F27-1`) Git's admin directory of it, held the same way: the keep marker in there is taken
    /// back through this handle, never through what the worktree's `.git` file says by then.
    pub(crate) admin: Root,
    pub base_head: String,
    pub overlay_hashes: BTreeMap<String, String>,
    pub overlay_fingerprints: BTreeMap<String, String>,
}

/// A worker worktree that was verified to be the one of its run: its directory and git's admin
/// directory of it, both held open (`F27-1`).
#[derive(Debug)]
pub(crate) struct VerifiedWorktree {
    pub(crate) root: Root,
    pub(crate) admin: Root,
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
    /// Deterministic staging filename in the file's parent directory for recoverable deletion
    /// (`F10-7`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_stage_name: Option<String>,
}

/// Persistent transaction journal for `--apply` and `--revert`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyJournal {
    pub version: u32,
    #[serde(default)]
    pub task: String,
    pub run_id: String,
    #[serde(default)]
    pub generation: String,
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
        .map(|m| m.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn read_unix_mode(_path: &Path) -> Option<u32> {
    None
}

#[cfg(unix)]
fn mode_to_cap_perm(mode: Option<u32>) -> Option<cap_std::fs::Permissions> {
    use std::os::unix::fs::PermissionsExt;
    mode.map(|m| cap_std::fs::Permissions::from_std(std::fs::Permissions::from_mode(m & 0o0777)))
}

#[cfg(not(unix))]
fn mode_to_cap_perm(_mode: Option<u32>) -> Option<cap_std::fs::Permissions> {
    None
}

fn format_raw_fingerprint(bytes: &[u8], mode: Option<u32>) -> String {
    let hex = c3_core::sha256_hex(bytes);
    let m = mode.map(|v| v & 0o7777).unwrap_or(0);
    format!("sha256:{hex}:mode:{m:04o}")
}

type BytesAndMode = (Vec<u8>, Option<u32>);

/// Read exact bytes and Unix mode (`mode & 0o7777`) from a single open non-link file handle
/// (`F10-6`, `F10-12`). Returns `Ok(None)` if parent or leaf is absent.
fn read_bytes_and_mode_under_root(root: &Root, rel: &str) -> Result<Option<BytesAndMode>, String> {
    let (dir, leaf) = match root.open_parent(Path::new(rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => return Ok(None),
        Err(e) => return Err(format!("cannot open parent of `{rel}`: {}", e.why)),
    };
    match contain::read_file_and_mode_in(&dir, &leaf) {
        Ok(pair) => Ok(Some(pair)),
        Err(crate::contain::Step::Missing) => Ok(None),
        Err(crate::contain::Step::Link { .. }) => Err(format!(
            "`{rel}` is a link or reparse point; refusing access"
        )),
        Err(e) => Err(format!("`{rel}` could not be read ({e})")),
    }
}

fn raw_file_fingerprint(root: &Root, _base_path: &Path, rel: &str) -> Result<String, String> {
    match read_bytes_and_mode_under_root(root, rel)? {
        None => Ok("<absent>".to_string()),
        Some((bytes, mode)) => Ok(format_raw_fingerprint(&bytes, mode)),
    }
}

/// Publish raw `bytes` (and optional Unix mode) using `contain::publish_exchange_strict` against
/// `expected_live_bytes` (`Some(basis)` when replacing an existing file, `None` when creating a new
/// file). Any competing concurrent edit is swapped back without unconditional overwrite (`F10-5`,
/// `F10-6`).
fn publish_live_exchange(
    root: &Root,
    rel: &str,
    bytes: &[u8],
    mode: Option<u32>,
    expected_live_bytes: Option<&[u8]>,
    expected_live_mode: Option<u32>,
    race_tag: &str,
) -> Result<(), String> {
    let (dir, leaf) = root
        .open_parent(Path::new(rel), expected_live_bytes.is_none())
        .map_err(|e| format!("cannot open parent of `{rel}`: {}", e.why))?;
    let expect = if expected_live_bytes.is_none() {
        ExchangeExpect::MustNotExist
    } else {
        ExchangeExpect::MustExist
    };
    let check = |_: contain::Stage| -> Result<(), String> {
        check_replaceable_file(&dir, &leaf, rel)?;
        if expect == ExchangeExpect::MustNotExist
            && !matches!(contain::entry(&dir, &leaf), Ok(None))
        {
            return Err(format!(
                "concurrent file appeared at `{rel}`; refusing overwrite"
            ));
        }
        if expect == ExchangeExpect::MustExist
            && !matches!(contain::entry(&dir, &leaf), Ok(Some(Kind::File)))
        {
            return Err(format!("concurrent deletion on `{rel}`; refusing recreate"));
        }
        Ok(())
    };
    let tmp = format!(".c3-apply-{}.tmp", uuid::Uuid::new_v4().simple());
    let basis = expected_live_bytes.unwrap_or(ABSENT_SENTINEL_BASIS);
    let exchanged = contain::publish_exchange_strict(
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
        expected_live_mode,
        expect,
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
    if let Some(k) = exchanged.kept {
        match contain::restore_displaced_if_matching(&dir, &k.name, &leaf, bytes, mode) {
            Ok(_) => {
                return Err(format!(
                    "concurrent external edit detected on `{rel}`; competing version restored"
                ));
            }
            Err(why) => {
                return Err(format!(
                    "concurrent external edit detected on `{rel}` ({why})"
                ));
            }
        }
    }
    if let Some(cleanup_msg) = exchanged.cleanup {
        return Err(format!(
            "publication of `{rel}` left temporary cleanup incomplete: {cleanup_msg}"
        ));
    }
    Ok(())
}

const STAGE_OWNER_FILE: &str = ".c3-owner";

#[derive(Debug, Clone)]
enum DeleteStageError {
    /// Failed BEFORE `leaf` was moved out of `dir`; `leaf` is still in place (never invoke stage recovery!).
    NotAcquired(String),
    /// Failed AFTER acquiring `stage_dir` and attempting to stage `leaf`.
    AfterAcquire(String),
}

impl DeleteStageError {
    fn into_msg(self) -> String {
        match self {
            Self::NotAcquired(m) | Self::AfterAcquire(m) => m,
        }
    }
}

fn stage_owner_content(task: &str, run_id: &str, generation: &str, rel: &str) -> String {
    format!("{task}\n{run_id}\n{generation}\n{rel}\n")
}

#[allow(unused_mut)]
fn create_private_dir_in(dir: &cap_std::fs::Dir, name: &OsStr) -> std::io::Result<()> {
    let mut b = cap_std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use cap_std::fs::DirBuilderExt;
        b.mode(0o700);
    }
    dir.create_dir_with(name, &b)
}

fn retire_owned_stage_dir(
    dir: &cap_std::fs::Dir,
    stage_os: &OsStr,
    stage_dir: cap_std::fs::Dir,
    owner_os: &OsStr,
    expected_owner_bytes: &[u8],
) -> Result<(), String> {
    let expected_stage_id = contain::dir_id(&stage_dir).map_err(|e| {
        format!(
            "cannot read identity of delete staging dir `{}` ({e})",
            stage_os.to_string_lossy()
        )
    })?;
    drop(stage_dir);
    contain::race_point("work-stage-before-retire");
    let retire_name = format!("{}.retire", stage_os.to_string_lossy());
    let retire_os = OsStr::new(&retire_name);
    contain::rename_noreplace_in(dir, stage_os, dir, retire_os).map_err(|e| {
        format!(
            "cannot retire delete staging dir `{}` ({e})",
            stage_os.to_string_lossy()
        )
    })?;
    let restore_stage = |d_opt: Option<cap_std::fs::Dir>| {
        drop(d_opt);
        let _ = contain::rename_noreplace_in(dir, retire_os, dir, stage_os);
    };
    let retire_dir = match contain::open_child(dir, retire_os, false) {
        Ok(d) => d,
        Err(e) => {
            restore_stage(None);
            return Err(format!(
                "cannot open retired delete staging dir `{retire_name}` ({e})"
            ));
        }
    };
    let actual_stage_id = match contain::dir_id(&retire_dir) {
        Ok(id) => id,
        Err(e) => {
            restore_stage(Some(retire_dir));
            return Err(format!(
                "cannot verify identity of retired stage `{retire_name}` ({e})"
            ));
        }
    };
    if actual_stage_id != expected_stage_id {
        restore_stage(Some(retire_dir));
        return Err(format!(
            "competing delete staging dir `{}` substituted before retirement; preserved intact",
            stage_os.to_string_lossy()
        ));
    }
    match contain::list(&retire_dir) {
        Ok(entries) if entries.len() == 1 && entries[0] == owner_os => {}
        Ok(entries) => {
            restore_stage(Some(retire_dir));
            return Err(format!(
                "unexpected entries {entries:?} in retired stage `{retire_name}`; preserved intact"
            ));
        }
        Err(e) => {
            restore_stage(Some(retire_dir));
            return Err(format!("cannot list retired stage `{retire_name}` ({e})"));
        }
    }
    let (owner_bytes, owner_mode, owner_id) =
        match contain::open_read_and_id_in(&retire_dir, owner_os) {
            Ok(v) => v,
            Err(e) => {
                restore_stage(Some(retire_dir));
                return Err(format!(
                    "cannot verify owner marker in retired stage `{retire_name}` ({e})"
                ));
            }
        };
    if owner_bytes != expected_owner_bytes {
        restore_stage(Some(retire_dir));
        return Err(format!(
            "competing owner marker in delete staging dir `{}`; preserved intact",
            stage_os.to_string_lossy()
        ));
    }
    match contain::remove_file_if_verified_with_slot_in(
        &retire_dir,
        owner_os,
        owner_id,
        expected_owner_bytes,
        owner_mode,
        Some(OsStr::new(".c3-owner.vdel")),
    ) {
        Ok(true) => {}
        Ok(false) => {
            restore_stage(Some(retire_dir));
            return Err(format!(
                "concurrent owner marker change in retired stage `{retire_name}`; preserved intact"
            ));
        }
        Err(e) => {
            return Err(format!(
                "cannot remove owner marker in retired stage `{retire_name}` ({e})"
            ));
        }
    }
    drop(retire_dir);
    dir.remove_dir(retire_os)
        .map_err(|e| format!("cannot remove retired delete staging dir `{retire_name}` ({e})"))
}

/// Remove regular file `rel` atomically through an exclusively created private staging directory
/// (`prep` created `0o700` on Unix with `.c3-owner` written first, then atomically published at
/// `stage_dir_name` via `rename_noreplace_in`), atomic no-replace rename into `item`,
/// open-handle identity+bytes+mode verification before removal (using deterministic `.vdel-item`),
/// and authenticated stage retirement (`F12-12`, `F14-8`, `F14-9`, `F17-1`, `F17-7`, `F19-2`..`F19-4`).
fn delete_live_staged(
    root: &Root,
    rel: &str,
    stage_dir_name: &str,
    owner: (&str, &str, &str),
    expected_live_bytes: &[u8],
    expected_live_mode: Option<u32>,
) -> Result<(), DeleteStageError> {
    use std::io::Write;
    if stage_dir_name.is_empty()
        || stage_dir_name.contains('/')
        || stage_dir_name.contains('\\')
        || stage_dir_name == "."
        || stage_dir_name == ".."
    {
        return Err(DeleteStageError::NotAcquired(format!(
            "invalid delete staging name '{stage_dir_name}'"
        )));
    }
    let (dir, leaf) = match root.open_parent(Path::new(rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => {
            return Err(DeleteStageError::NotAcquired(format!(
                "concurrent deletion on `{rel}` (parent missing)"
            )));
        }
        Err(e) => {
            return Err(DeleteStageError::NotAcquired(format!(
                "cannot open parent of `{rel}`: {}",
                e.why
            )));
        }
    };
    match contain::entry(&dir, &leaf) {
        Ok(Some(Kind::File)) => {}
        Ok(Some(Kind::Link { .. })) => {
            return Err(DeleteStageError::NotAcquired(format!(
                "`{rel}` is a link or reparse point; refusing to delete"
            )));
        }
        Ok(None) => {
            return Err(DeleteStageError::NotAcquired(format!(
                "concurrent deletion on `{rel}`"
            )));
        }
        Ok(Some(_)) => {
            return Err(DeleteStageError::NotAcquired(format!(
                "`{rel}` is not a regular file"
            )));
        }
        Err(e) => {
            return Err(DeleteStageError::NotAcquired(format!(
                "`{rel}` cannot be inspected ({e})"
            )));
        }
    }
    let stage_os = OsStr::new(stage_dir_name);
    let owner_os = OsStr::new(STAGE_OWNER_FILE);
    let owner_txt = stage_owner_content(owner.0, owner.1, owner.2, rel);

    // Prepare a private `0o700` stage dir containing `.c3-owner` FIRST, then publish atomically
    // at `stage_dir_name` via `rename_noreplace_in` so `stage_dir_name` NEVER exists unmarked
    // (`F17-1`, `F17-7`).
    let prep_name = format!(".c3-stage-prep-{}.d", uuid::Uuid::new_v4().simple());
    let prep_os = OsStr::new(&prep_name);
    if let Err(e) = create_private_dir_in(&dir, prep_os) {
        return Err(DeleteStageError::NotAcquired(format!(
            "cannot create private delete prep dir `{prep_name}` beside `{rel}` ({e})"
        )));
    }
    let cleanup_prep = |remove_owner: bool| {
        if remove_owner {
            if let Ok(pd) = contain::open_child(&dir, prep_os, false) {
                let _ = contain::remove_file_in(&pd, owner_os);
            }
        }
        let _ = dir.remove_dir(prep_os);
    };
    let prep_dir = match contain::open_child(&dir, prep_os, false) {
        Ok(d) => d,
        Err(e) => {
            cleanup_prep(false);
            return Err(DeleteStageError::NotAcquired(format!(
                "cannot open delete prep dir `{prep_name}` ({e})"
            )));
        }
    };
    // A recovery takes the file back only out of a directory of this user alone (`F27-4`), so the
    // file is not moved into anything else in the first place.
    if let Err(why) = backup::require_private(&prep_dir, &prep_name) {
        drop(prep_dir);
        cleanup_prep(false);
        return Err(DeleteStageError::NotAcquired(why));
    }
    {
        use cap_fs_ext::OpenOptionsFollowExt;
        let mut oo = cap_std::fs::OpenOptions::new();
        oo.write(true)
            .create_new(true)
            .follow(cap_fs_ext::FollowSymlinks::No);
        let mut of = match prep_dir.open_with(owner_os, &oo) {
            Ok(f) => f,
            Err(e) => {
                drop(prep_dir);
                cleanup_prep(false);
                return Err(DeleteStageError::NotAcquired(format!(
                    "cannot create owner marker in `{prep_name}` ({e})"
                )));
            }
        };
        if let Err(e) = of
            .write_all(owner_txt.as_bytes())
            .and_then(|()| of.sync_all())
        {
            drop(of);
            drop(prep_dir);
            cleanup_prep(true);
            return Err(DeleteStageError::NotAcquired(format!(
                "cannot write owner marker in `{prep_name}` ({e})"
            )));
        }
    }
    // (`F30-1`) The handle is closed for the rename (Windows renames no open directory), so the
    // directory is recognized afterwards by its identity: the marker in it can be computed by
    // anybody who reads the run's public record.
    let prep_id = match runtime::TrustedDirId::of(&prep_dir) {
        Ok(id) => id,
        Err(why) => {
            drop(prep_dir);
            cleanup_prep(true);
            return Err(DeleteStageError::NotAcquired(why));
        }
    };
    drop(prep_dir);
    if let Err(e) = contain::rename_noreplace_in(&dir, prep_os, &dir, stage_os) {
        cleanup_prep(true);
        return Err(DeleteStageError::NotAcquired(format!(
            "cannot reserve delete staging dir `{stage_dir_name}` beside `{rel}` ({e})"
        )));
    }
    contain::race_point("work-stage-after-publish");

    let stage_dir = match contain::open_child(&dir, stage_os, false) {
        Ok(d) => d,
        Err(e) => {
            return Err(DeleteStageError::AfterAcquire(format!(
                "cannot reopen published delete staging dir `{stage_dir_name}` ({e})"
            )));
        }
    };
    // From here on everything goes through this handle, so this is the one moment to find out that
    // another directory has the name. It is left as it is, and `rel` was not moved.
    let same_dir = runtime::TrustedDirId::of(&stage_dir).and_then(|now| {
        if !prep_id.is(&now) {
            return Err(format!(
                "`{stage_dir_name}` is not the directory C3 made for this deletion; it was left as it is and `{rel}` was not moved"
            ));
        }
        backup::require_private(&stage_dir, stage_dir_name)
    });
    if let Err(why) = same_dir {
        return Err(DeleteStageError::NotAcquired(why));
    }
    match contain::read_file_in(&stage_dir, owner_os) {
        Ok(b) if String::from_utf8_lossy(&b) == owner_txt => {}
        _ => {
            return Err(DeleteStageError::NotAcquired(format!(
                "delete staging dir `{stage_dir_name}` owner marker mismatch before rename"
            )));
        }
    }
    contain::race_point("work-del-before-rename");

    let staged_leaf = OsStr::new("item");
    let vdel_leaf = OsStr::new(".vdel-item");
    if let Err(e) = contain::rename_noreplace_in(&dir, &leaf, &stage_dir, staged_leaf) {
        // Retire only if neither `item` nor `.vdel-item` exists inside `stage_dir`.
        if matches!(contain::entry(&stage_dir, staged_leaf), Ok(None))
            && matches!(contain::entry(&stage_dir, vdel_leaf), Ok(None))
        {
            let _ =
                retire_owned_stage_dir(&dir, stage_os, stage_dir, owner_os, owner_txt.as_bytes());
        }
        return Err(DeleteStageError::NotAcquired(format!(
            "concurrent change prevented no-replace staging of `{rel}` ({e})"
        )));
    }

    let (staged_bytes, staged_mode, staged_id) =
        match contain::open_read_and_id_in(&stage_dir, staged_leaf) {
            Ok(v) => v,
            Err(e) => {
                return Err(DeleteStageError::AfterAcquire(format!(
                    "staged deletion `{stage_dir_name}` for `{rel}` could not be read back ({e})"
                )));
            }
        };
    let mode_matches = expected_live_mode
        .is_none_or(|em| staged_mode.is_none_or(|am| (am & 0o7777) == (em & 0o7777)));
    if staged_bytes != expected_live_bytes || !mode_matches {
        // Put the competing version back by ONE no-replace rename (`F25-2`, `F25-3`): at every
        // moment it has exactly one name, so there is no second link to retire and no moment in
        // which an unlink could take its last copy.
        return Err(DeleteStageError::AfterAcquire(
            match restore_staged_item(&stage_dir, staged_leaf, &dir, &leaf, staged_id) {
                Ok(()) => {
                    let left = match retire_owned_stage_dir(
                        &dir,
                        stage_os,
                        stage_dir,
                        owner_os,
                        owner_txt.as_bytes(),
                    ) {
                        Ok(()) => String::new(),
                        Err(why) => format!("; its staging directory stays: {why}"),
                    };
                    format!(
                        "concurrent external edit on `{rel}` blocked deletion; competing version restored{left}"
                    )
                }
                Err(why) => format!(
                    "concurrent external edit on `{rel}` blocked deletion; the competing version could not be put back ({why}): look at `{rel}` and at `{stage_dir_name}/item` beside it"
                ),
            },
        ));
    }
    contain::race_point("work-del-after-verify");

    match contain::remove_file_if_verified_with_slot_in(
        &stage_dir,
        staged_leaf,
        staged_id,
        expected_live_bytes,
        expected_live_mode,
        Some(vdel_leaf),
    ) {
        Ok(true) => {}
        Ok(false) => {
            return Err(DeleteStageError::AfterAcquire(format!(
                "concurrent replacement of `{stage_dir_name}/item` for `{rel}`; competing item preserved"
            )));
        }
        Err(e) => {
            return Err(DeleteStageError::AfterAcquire(format!(
                "`{rel}` staged copy `{stage_dir_name}/item` could not be deleted ({e})"
            )));
        }
    }
    retire_owned_stage_dir(&dir, stage_os, stage_dir, owner_os, owner_txt.as_bytes())
        .map_err(DeleteStageError::AfterAcquire)
}

/// Move the staged file `item` of `stage_dir` back to its live name by one atomic no-replace rename,
/// and confirm that the file there is the one that was staged (`expected_id`). `Err`: it was not
/// moved (`item` still holds it), or what arrived is another file - which is left where it is.
fn restore_staged_item(
    stage_dir: &cap_std::fs::Dir,
    item: &OsStr,
    dir: &cap_std::fs::Dir,
    leaf: &OsStr,
    expected_id: contain::FileId,
) -> Result<(), String> {
    contain::race_point("work-del-before-restore");
    contain::rename_noreplace_in(stage_dir, item, dir, leaf)
        .map_err(|e| format!("the rename back failed: {e}"))?;
    match contain::open_read_and_id_in(dir, leaf) {
        Ok((_, _, id)) if id == expected_id => Ok(()),
        Ok(_) => Err("another file had taken the staged name".to_string()),
        Err(e) => Err(format!("the restored file {e}")),
    }
}

/// Reconcile a transaction-owned staged deletion directory (or interrupted `.retire` / `.vdel-item`
/// slot) after an interruption (`F10-7`, `F12-13`, `F14-8`, `F14-9`, `F19-2`, `F19-4`).
fn recover_staged_delete_if_matching(
    root: &Root,
    rel: &str,
    stage_dir_name: Option<&str>,
    owner: (&str, &str, &str),
    expected_fp: &str,
    restore_to_leaf: bool,
    allow_absent_for_backup_restore: bool,
) -> Result<bool, String> {
    let Some(st) = stage_dir_name.filter(|s| !s.is_empty()) else {
        return Ok(false);
    };
    let (dir, leaf) = match root.open_parent(Path::new(rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, crate::contain::Step::Missing) => return Ok(false),
        Err(e) => return Err(format!("cannot open parent of `{rel}`: {}", e.why)),
    };
    let owner_os = OsStr::new(STAGE_OWNER_FILE);
    let expected_owner = stage_owner_content(owner.0, owner.1, owner.2, rel);
    let leaf_is_clean = || {
        let leaf_entry = contain::entry(&dir, &leaf);
        match (restore_to_leaf, leaf_entry) {
            (true, Ok(Some(Kind::File))) => contain::open_read_and_id_in(&dir, &leaf)
                .is_ok_and(|(lb, lm, _)| format_raw_fingerprint(&lb, lm) == expected_fp),
            (false, Ok(None)) => true,
            _ => false,
        }
    };

    // Reconcile any interrupted `{st}.retire` directory first (`F19-4`, `F21-3`).
    let retire_name = format!("{st}.retire");
    let retire_os = OsStr::new(&retire_name);
    if let Ok(retire_dir) = contain::open_child(&dir, retire_os, false) {
        backup::require_private(&retire_dir, &retire_name)?;
        let entries = contain::list(&retire_dir)
            .map_err(|e| format!("cannot list interrupted retire stage `{retire_name}` ({e})"))?;
        let owner_vdel_os = OsStr::new(".c3-owner.vdel");
        if entries.is_empty() {
            let empty_retire_ok = leaf_is_clean()
                || (restore_to_leaf
                    && allow_absent_for_backup_restore
                    && matches!(contain::entry(&dir, &leaf), Ok(None)));
            if !empty_retire_ok {
                return Err(format!(
                    "empty retire stage `{retire_name}` without expected live state for `{rel}`"
                ));
            }
            drop(retire_dir);
            dir.remove_dir(retire_os)
                .map_err(|e| format!("cannot remove empty retire stage `{retire_name}` ({e})"))?;
        } else if entries.len() == 1 && (entries[0] == owner_os || entries[0] == owner_vdel_os) {
            let marker = &entries[0];
            let (ob, om, oid) = contain::open_read_and_id_in(&retire_dir, marker)
                .map_err(|e| format!("cannot verify `{retire_name}` marker ({e})"))?;
            if ob != expected_owner.as_bytes() {
                return Err(format!(
                    "retire stage `{retire_name}` owner marker diverges; preserving intact"
                ));
            }
            let slot = (marker == owner_os).then_some(owner_vdel_os);
            let removed = contain::remove_file_if_verified_with_slot_in(
                &retire_dir,
                marker,
                oid,
                expected_owner.as_bytes(),
                om,
                slot,
            )
            .map_err(|e| format!("cannot unlink `{retire_name}` marker ({e})"))?;
            if !removed {
                return Err(format!(
                    "competing replacement in `{retire_name}` marker; preserved"
                ));
            }
            drop(retire_dir);
            dir.remove_dir(retire_os)
                .map_err(|e| format!("cannot remove `{retire_name}` ({e})"))?;
        } else {
            return Err(format!(
                "unexpected entries {entries:?} in retire stage `{retire_name}`; preserving intact"
            ));
        }
    }

    let stage_os = OsStr::new(st);
    let stage_dir = match contain::open_child(&dir, stage_os, false) {
        Ok(d) => d,
        Err(crate::contain::Step::Missing) => return Ok(false),
        Err(e) => return Err(format!("cannot inspect delete stage `{st}` ({e})")),
    };
    backup::require_private(&stage_dir, st)?;
    match contain::read_file_in(&stage_dir, owner_os) {
        Ok(b) if String::from_utf8_lossy(&b) == expected_owner => {}
        Ok(_) | Err(crate::contain::Step::Missing) => {
            if leaf_is_clean() {
                return Ok(false);
            }
            return Err(format!(
                "delete stage `{st}` for `{rel}` lacks matching transaction owner marker; refusing cleanup"
            ));
        }
        Err(e) => {
            return Err(format!(
                "cannot inspect owner marker in delete stage `{st}` ({e})"
            ));
        }
    }

    let staged_leaf = OsStr::new("item");
    let vdel_leaf = OsStr::new(".vdel-item");
    let vdel_rec_leaf = OsStr::new(".vdel-rec");
    let present: Vec<&OsStr> = [staged_leaf, vdel_leaf, vdel_rec_leaf]
        .into_iter()
        .filter(|name| !matches!(contain::entry(&stage_dir, name), Ok(None)))
        .collect();
    if present.is_empty() {
        retire_owned_stage_dir(
            &dir,
            stage_os,
            stage_dir,
            owner_os,
            expected_owner.as_bytes(),
        )?;
        return Ok(false);
    }
    if present.len() > 1 {
        return Err(format!(
            "delete stage `{st}` for `{rel}` contains multiple active items; resolve manually"
        ));
    }
    let active_leaf = present[0];
    match contain::entry(&stage_dir, active_leaf) {
        Ok(Some(Kind::File)) => {}
        Ok(Some(_)) => {
            return Err(format!(
                "staged delete `{st}/{}` for `{rel}` is not a regular file",
                active_leaf.to_string_lossy()
            ));
        }
        _ => unreachable!(),
    }
    let next_slot = if active_leaf == staged_leaf {
        Some(vdel_leaf)
    } else if active_leaf == vdel_leaf {
        Some(vdel_rec_leaf)
    } else {
        None
    };

    let (bytes, mode, staged_id) = contain::open_read_and_id_in(&stage_dir, active_leaf)
        .map_err(|e| format!("cannot read staged delete `{st}` ({e})"))?;
    if format_raw_fingerprint(&bytes, mode) != expected_fp {
        return Err(format!(
            "staged file `{st}/{}` for `{rel}` changed externally; refusing overwrite",
            active_leaf.to_string_lossy()
        ));
    }
    let leaf_entry = contain::entry(&dir, &leaf)
        .map_err(|e| format!("cannot inspect `{rel}` during stage recovery ({e})"))?;
    match (restore_to_leaf, leaf_entry) {
        (true, None) => {
            restore_staged_item(&stage_dir, active_leaf, &dir, &leaf, staged_id).map_err(|e| {
                format!("could not restore `{rel}` from staged delete `{st}` ({e})")
            })?;
            retire_owned_stage_dir(
                &dir,
                stage_os,
                stage_dir,
                owner_os,
                expected_owner.as_bytes(),
            )?;
            Ok(true)
        }
        (true, Some(Kind::File)) => {
            let (_lb, _lm, leaf_id) = contain::open_read_and_id_in(&dir, &leaf)
                .map_err(|e| format!("cannot verify `{rel}` beside stage `{st}` ({e})"))?;
            if leaf_id != staged_id {
                return Err(format!(
                    "`{rel}` is a distinct file from delete stage `{st}`; resolve manually"
                ));
            }
            let removed = contain::remove_duplicate_link_if_id_matches_in(
                &stage_dir,
                active_leaf,
                staged_id,
                next_slot,
                Some((&dir, &leaf)),
            )
            .map_err(|e| format!("cannot unlink `{st}` item after restore ({e})"))?;
            if !removed {
                return Err(format!(
                    "staged item `{st}` changed concurrently during restore of `{rel}`"
                ));
            }
            retire_owned_stage_dir(
                &dir,
                stage_os,
                stage_dir,
                owner_os,
                expected_owner.as_bytes(),
            )?;
            Ok(true)
        }
        (false, None) => {
            let removed = contain::remove_file_if_verified_with_slot_in(
                &stage_dir,
                active_leaf,
                staged_id,
                &bytes,
                mode,
                next_slot,
            )
            .map_err(|e| format!("could not remove staged delete `{st}` item ({e})"))?;
            if !removed {
                return Err(format!(
                    "staged item `{st}` changed concurrently; competing item preserved"
                ));
            }
            retire_owned_stage_dir(
                &dir,
                stage_os,
                stage_dir,
                owner_os,
                expected_owner.as_bytes(),
            )?;
            Ok(true)
        }
        (false, Some(_)) => Err(format!(
            "`{rel}` still present while delete stage `{st}` item exists; resolve manually"
        )),
        (true, Some(_)) => Err(format!(
            "`{rel}` is not a regular file beside delete stage `{st}` item"
        )),
    }
}

fn tx_tmp_suffix(generation: &str) -> String {
    let tag: String = generation
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    if tag.is_empty() {
        ".c3tmp".to_string()
    } else {
        format!(".c3tmp-{tag}")
    }
}

fn tx_tmp_suffix_for_plan(plan_opt: Option<&TrustedTxPlan>, generation: &str) -> String {
    if let Some(nonce) = plan_opt
        .map(|p| p.tmp_nonce.trim())
        .filter(|s| !s.is_empty())
    {
        format!(".c3tmp-{nonce}")
    } else {
        tx_tmp_suffix(generation)
    }
}

fn tx_vdel_suffix_for_plan(plan_opt: Option<&TrustedTxPlan>, generation: &str) -> String {
    if let Some(nonce) = plan_opt
        .map(|p| p.tmp_nonce.trim())
        .filter(|s| !s.is_empty())
    {
        format!(".vdel-{nonce}")
    } else {
        let tag: String = generation
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        if tag.is_empty() {
            ".vdel".to_string()
        } else {
            format!(".vdel-{tag}")
        }
    }
}

fn tx_vdel2_suffix_for_plan(plan_opt: Option<&TrustedTxPlan>, generation: &str) -> String {
    if let Some(nonce) = plan_opt
        .map(|p| p.tmp_nonce.trim())
        .filter(|s| !s.is_empty())
    {
        format!(".vdel2-{nonce}")
    } else {
        let tag: String = generation
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        if tag.is_empty() {
            ".vdel2".to_string()
        } else {
            format!(".vdel2-{tag}")
        }
    }
}

/// Whether every entry of the plan carries the verified state after the apply.
fn plan_has_post(plan: &TrustedTxPlan) -> bool {
    !plan.entries.is_empty()
        && plan
            .entries
            .iter()
            .all(|e| !e.post_live_hash.is_empty() && !e.post_live_fp.is_empty())
}

/// The journal of `plan` in `state`, every entry taken from the coordinator's plan (`F25-18`): a
/// journal is never made from what an earlier journal FILE said. `with_post`: with the verified
/// state after the apply, else with those two fields empty.
fn journal_of_plan(plan: &TrustedTxPlan, state: &str, with_post: bool) -> ApplyJournal {
    ApplyJournal {
        version: JOURNAL_VERSION,
        task: plan.task.clone(),
        run_id: plan.run_id.clone(),
        generation: plan.generation.clone(),
        state: state.to_string(),
        base_head: plan.base_head.clone(),
        entries: plan
            .entries
            .iter()
            .map(|e| ApplyEntry {
                path: e.path.clone(),
                kind: e.kind.clone(),
                pre_live_hash: e.pre_live_hash.clone(),
                pre_live_fp: e.pre_live_fp.clone(),
                intended_post_hash: e.intended_post_hash.clone(),
                intended_post_fp: e.intended_post_fp.clone(),
                post_live_hash: if with_post {
                    e.post_live_hash.clone()
                } else {
                    String::new()
                },
                post_live_fp: if with_post {
                    e.post_live_fp.clone()
                } else {
                    String::new()
                },
                backup_rel: e.backup_rel.clone(),
                backup_sha256: e.backup_sha256.clone(),
                pre_mode: e.pre_mode,
                post_mode: e.post_mode,
                delete_stage_name: e.delete_stage_name.clone(),
            })
            .collect(),
    }
}

/// The one journal that is published when the transaction is in `plan.phase` (the ledger always
/// moves first, the journal follows): `None` in a phase that publishes none.
///
/// | ledger phase             | journal       | state after the apply              |
/// |--------------------------|---------------|------------------------------------|
/// | `preparing`              | none          |                                    |
/// | `prepared`, `cancelling` | `applying`    | not known yet: empty               |
/// | `applying`               | none          | (`applying` was published before)  |
/// | `applied`                | `applied`     | the plan's                         |
/// | `rolled_back`            | `rolled_back` | nothing was applied: empty         |
/// | `reverting`, `reverted`  | the same      | the plan's, empty when it has none |
fn journal_for_phase(plan: &TrustedTxPlan) -> Option<ApplyJournal> {
    let has_post = plan_has_post(plan);
    match plan.phase.as_str() {
        "prepared" | "cancelling" => Some(journal_of_plan(plan, "applying", false)),
        "applied" if has_post => Some(journal_of_plan(plan, "applied", true)),
        "rolled_back" => Some(journal_of_plan(plan, "rolled_back", false)),
        "reverting" => Some(journal_of_plan(plan, "reverting", has_post)),
        "reverted" => Some(journal_of_plan(plan, "reverted", has_post)),
        _ => None,
    }
}

/// Whether `bytes` may be the (possibly cut off) temporary file of a journal publication of `plan`
/// in its present phase, and so may be removed (`F21-4`, `F21-15`, `F23-11`, `F25-17`). The
/// candidates are the journal this phase publishes ([`journal_for_phase`]) and, in `reverting`, the
/// `applied` one whose publication was interrupted before the revert began. An empty file counts
/// only in a phase that has a candidate at all: elsewhere C3 never made that file.
fn is_valid_or_prefix_journal_for_plan(plan: &TrustedTxPlan, bytes: &[u8]) -> bool {
    let mut candidates: Vec<ApplyJournal> = journal_for_phase(plan).into_iter().collect();
    if plan.phase == "reverting" && plan_has_post(plan) {
        candidates.push(journal_of_plan(plan, "applied", true));
    }
    candidates
        .iter()
        .any(|cand| serde_json::to_vec_pretty(cand).is_ok_and(|v| v.starts_with(bytes)))
}

fn is_valid_or_prefix_backup_for_plan(
    live_root: Option<&Root>,
    expected_sha: &str,
    plan_entry: Option<&TrustedTxEntry>,
    bytes: &[u8],
) -> bool {
    if bytes.is_empty() {
        return true;
    }
    if !expected_sha.is_empty() && c3_core::sha256_hex(bytes) == expected_sha {
        return true;
    }
    if let (Some(lr), Some(pe)) = (live_root, plan_entry) {
        if let Ok(Some((live_bytes, _))) = read_bytes_and_mode_under_root(lr, &pe.path) {
            if !expected_sha.is_empty()
                && c3_core::sha256_hex(&live_bytes) == expected_sha
                && live_bytes.starts_with(bytes)
            {
                return true;
            }
        }
    }
    false
}

struct VerifiedBackupFile {
    name: std::ffi::OsString,
    bytes: Vec<u8>,
    mode: Option<u32>,
    file_id: contain::FileId,
    already_vdel: bool,
}

struct VerifiedBackupSet {
    has_pre: bool,
    pre_files: Vec<VerifiedBackupFile>,
    journal: Option<VerifiedBackupFile>,
    top_temps: Vec<VerifiedBackupFile>,
}

#[allow(clippy::too_many_arguments)]
fn collect_verified_backup_storage_under_root(
    rec_root: &Root,
    plan: &TrustedTxPlan,
    expected_journal: Option<&ApplyJournal>,
    allow_journal: bool,
    allow_tx_temps: bool,
    require_complete: bool,
    live_root: Option<&Root>,
) -> Result<Option<VerifiedBackupSet>, String> {
    let mut expected: BTreeMap<String, (String, &TrustedTxEntry)> = BTreeMap::new();
    for entry in &plan.entries {
        if let Some(rel) = entry.backup_rel.as_deref() {
            let prefix = format!("{PRE_BACKUP_SUBDIR}/");
            let file_name = rel
                .strip_prefix(&prefix)
                .ok_or_else(|| format!("unexpected backup_rel `{rel}` in plan"))?;
            expected.insert(file_name.to_string(), (entry.backup_sha256.clone(), entry));
        }
    }

    let bkp_dir = match backup::open_backup_dir(rec_root)? {
        Some(d) => d,
        None => {
            if require_complete && !expected.is_empty() {
                return Err(
                    "expected `.apply-backup/pre` backups are missing for prepared plan; refusing cleanup"
                        .into(),
                );
            }
            return Ok(None);
        }
    };
    let bkp_root = bkp_dir;
    let bkp_dir = bkp_root.dir();
    let top_entries = contain::list(bkp_dir)
        .map_err(|e| format!("cannot list `.apply-backup` for cleanup ({e})"))?;
    let suffix = tx_tmp_suffix_for_plan(Some(plan), &plan.generation);
    let vdel_suffix = tx_vdel_suffix_for_plan(Some(plan), &plan.generation);
    let vdel2_suffix = tx_vdel2_suffix_for_plan(Some(plan), &plan.generation);
    let expected_journal_tmp = format!("{JOURNAL_FILE_NAME}{suffix}");
    let expected_journal_vdel = format!("{JOURNAL_FILE_NAME}{vdel_suffix}");
    let expected_journal_vdel2 = format!("{JOURNAL_FILE_NAME}{vdel2_suffix}");
    let expected_journal_tmp_vdel = format!("{expected_journal_tmp}{vdel_suffix}");
    let expected_journal_tmp_vdel2 = format!("{expected_journal_tmp}{vdel2_suffix}");

    let mut has_pre = false;
    let mut journal_vf: Option<VerifiedBackupFile> = None;
    let mut top_temps: Vec<VerifiedBackupFile> = Vec::new();
    for name in &top_entries {
        let s = name.to_string_lossy();
        if s == PRE_BACKUP_SUBDIR {
            match contain::entry(bkp_dir, name) {
                Ok(Some(Kind::Dir)) => has_pre = true,
                other => {
                    return Err(format!(
                        "unexpected non-directory `.apply-backup/{s}` ({other:?}); refusing cleanup"
                    ));
                }
            }
        } else if allow_journal
            && (s == JOURNAL_FILE_NAME || s == expected_journal_vdel || s == expected_journal_vdel2)
        {
            let (bytes, mode, file_id) = contain::open_read_and_id_in(bkp_dir, name)
                .map_err(|e| format!("cannot verify `.apply-backup/{s}` ({e})"))?;
            let j: ApplyJournal = serde_json::from_slice(&bytes)
                .map_err(|e| format!("corrupt `.apply-backup/{s}` during cleanup ({e})"))?;
            validate_journal_against_plan(
                &j,
                Some(plan),
                &plan.task,
                &plan.run_id,
                &plan.generation,
                &plan.base_head,
            )?;
            if let Some(ej) = expected_journal {
                if &j != ej {
                    return Err(format!(
                        "apply journal `.apply-backup/{s}` diverges from validated journal contents; refusing cleanup"
                    ));
                }
            }
            if journal_vf.is_some() {
                return Err(
                    "duplicate journal slots inside `.apply-backup`; refusing cleanup".into(),
                );
            }
            journal_vf = Some(VerifiedBackupFile {
                name: name.clone(),
                bytes,
                mode,
                file_id,
                already_vdel: s != JOURNAL_FILE_NAME,
            });
        } else if allow_tx_temps
            && (s == expected_journal_tmp
                || s == expected_journal_tmp_vdel
                || s == expected_journal_tmp_vdel2)
        {
            let (bytes, mode, file_id) = contain::open_read_and_id_in(bkp_dir, name)
                .map_err(|e| format!("cannot verify tx temp `.apply-backup/{s}` ({e})"))?;
            if !is_valid_or_prefix_journal_for_plan(plan, &bytes) {
                return Err(format!(
                    "unauthenticated bytes in journal temporary file `.apply-backup/{s}`; preserving intact"
                ));
            }
            top_temps.push(VerifiedBackupFile {
                name: name.clone(),
                bytes,
                mode,
                file_id,
                already_vdel: s != expected_journal_tmp,
            });
        } else {
            return Err(format!(
                "unrecognized entry `{s}` inside `.apply-backup`; refusing unauthenticated cleanup"
            ));
        }
    }

    let mut pre_files: Vec<VerifiedBackupFile> = Vec::new();
    let mut verified_complete_count = 0usize;
    if has_pre {
        let pre_root = backup::open_pre_dir(&bkp_root)?.ok_or("`.apply-backup/pre` vanished")?;
        let pre_dir = pre_root.dir();
        let pre_entries =
            contain::list(pre_dir).map_err(|e| format!("cannot list `.apply-backup/pre` ({e})"))?;
        for name in &pre_entries {
            let key = name.to_string_lossy().to_string();
            if let Some((exp_sha, _pe)) = expected.get(&key) {
                let (bytes, mode, file_id) = contain::open_read_and_id_in(pre_dir, name)
                    .map_err(|e| format!("cannot read backup `{key}` ({e})"))?;
                if exp_sha.is_empty() || c3_core::sha256_hex(&bytes) != *exp_sha {
                    return Err(format!(
                        "backup checksum mismatch on `.apply-backup/pre/{key}`; refusing cleanup"
                    ));
                }
                pre_files.push(VerifiedBackupFile {
                    name: name.clone(),
                    bytes,
                    mode,
                    file_id,
                    already_vdel: false,
                });
                verified_complete_count += 1;
            } else if let Some((exp_sha, _pe)) = key
                .strip_suffix(&vdel_suffix)
                .or_else(|| key.strip_suffix(&vdel2_suffix))
                .and_then(|stem| expected.get(stem))
            {
                let (bytes, mode, file_id) = contain::open_read_and_id_in(pre_dir, name)
                    .map_err(|e| format!("cannot read detached backup `{key}` ({e})"))?;
                if exp_sha.is_empty() || c3_core::sha256_hex(&bytes) != *exp_sha {
                    return Err(format!(
                        "detached backup checksum mismatch on `.apply-backup/pre/{key}`; refusing cleanup"
                    ));
                }
                pre_files.push(VerifiedBackupFile {
                    name: name.clone(),
                    bytes,
                    mode,
                    file_id,
                    already_vdel: true,
                });
            } else if allow_tx_temps {
                let is_temp_vdel = key.ends_with(&vdel_suffix) || key.ends_with(&vdel2_suffix);
                let base_key = key
                    .strip_suffix(&vdel_suffix)
                    .or_else(|| key.strip_suffix(&vdel2_suffix))
                    .unwrap_or(&key);
                if let Some((exp_sha, pe)) = base_key
                    .strip_suffix(&suffix)
                    .and_then(|stem| expected.get(stem))
                {
                    let (bytes, mode, file_id) = contain::open_read_and_id_in(pre_dir, name)
                        .map_err(|e| format!("cannot verify backup temp `{key}` ({e})"))?;
                    if !is_valid_or_prefix_backup_for_plan(live_root, exp_sha, Some(pe), &bytes) {
                        return Err(format!(
                            "unauthenticated bytes in backup temp `.apply-backup/pre/{key}`; preserving intact"
                        ));
                    }
                    pre_files.push(VerifiedBackupFile {
                        name: name.clone(),
                        bytes,
                        mode,
                        file_id,
                        already_vdel: is_temp_vdel,
                    });
                } else {
                    return Err(format!(
                        "unrecognized file `{key}` in `.apply-backup/pre`; refusing cleanup"
                    ));
                }
            } else {
                return Err(format!(
                    "unrecognized file `{key}` in `.apply-backup/pre`; refusing cleanup"
                ));
            }
        }
        if require_complete && verified_complete_count != expected.len() {
            return Err(format!(
                "incomplete `.apply-backup/pre` set ({}/{}); refusing prepared cleanup",
                verified_complete_count,
                expected.len()
            ));
        }
    } else if require_complete && !expected.is_empty() {
        return Err(
            "expected `.apply-backup/pre` backups are missing for prepared plan; refusing cleanup"
                .into(),
        );
    }

    Ok(Some(VerifiedBackupSet {
        has_pre,
        pre_files,
        journal: journal_vf,
        top_temps,
    }))
}

fn remove_verified_backup_storage_under_root(
    rec_root: &Root,
    plan: &TrustedTxPlan,
    verified_opt: Option<VerifiedBackupSet>,
) -> Result<(), String> {
    let Some(verified) = verified_opt else {
        return Ok(());
    };
    let vdel_suffix = tx_vdel_suffix_for_plan(Some(plan), &plan.generation);
    let vdel2_suffix = tx_vdel2_suffix_for_plan(Some(plan), &plan.generation);
    let bkp_os = OsStr::new(BACKUP_DIR_NAME);
    let bkp_root =
        backup::open_backup_dir(rec_root)?.ok_or("`.apply-backup` vanished during its cleanup")?;
    let bkp_dir = bkp_root.dir();

    contain::race_point("work-backup-before-unlink");

    if verified.has_pre {
        let pre_root = backup::open_pre_dir(&bkp_root)?
            .ok_or("`.apply-backup/pre` vanished during its cleanup")?;
        let pre_dir = pre_root.dir();
        for vf in &verified.pre_files {
            // Already-detached `.vdel` / `.vdel2` files are verified and unlinked idempotently in
            // place (`None`), preventing self-rename collisions and UUID residue (`F21-2`).
            let slot_owned =
                (!vf.already_vdel).then(|| format!("{}{vdel_suffix}", vf.name.to_string_lossy()));
            let slot_os = slot_owned.as_deref().map(OsStr::new);
            match contain::remove_file_if_verified_with_slot_in(
                pre_dir, &vf.name, vf.file_id, &vf.bytes, vf.mode, slot_os,
            ) {
                Ok(true) => {}
                Ok(false) => {
                    return Err(format!(
                        "concurrent replacement of `.apply-backup/pre/{}`; refusing cleanup",
                        vf.name.to_string_lossy()
                    ));
                }
                Err(e) => {
                    return Err(format!(
                        "could not remove backup `{}` ({e})",
                        vf.name.to_string_lossy()
                    ));
                }
            }
        }
        drop(pre_root);
        bkp_dir
            .remove_dir(OsStr::new(PRE_BACKUP_SUBDIR))
            .map_err(|e| format!("could not remove `.apply-backup/pre` ({e})"))?;
    }

    let _ = &vdel2_suffix;
    for vf in verified.journal.iter().chain(verified.top_temps.iter()) {
        let slot_owned =
            (!vf.already_vdel).then(|| format!("{}{vdel_suffix}", vf.name.to_string_lossy()));
        let slot_os = slot_owned.as_deref().map(OsStr::new);
        match contain::remove_file_if_verified_with_slot_in(
            bkp_dir, &vf.name, vf.file_id, &vf.bytes, vf.mode, slot_os,
        ) {
            Ok(true) => {}
            Ok(false) => {
                return Err(format!(
                    "concurrent replacement of `.apply-backup/{}`; refusing cleanup",
                    vf.name.to_string_lossy()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "could not remove `.apply-backup/{}` ({e})",
                    vf.name.to_string_lossy()
                ));
            }
        }
    }
    drop(bkp_root);
    rec_root
        .dir()
        .remove_dir(bkp_os)
        .map_err(|e| format!("could not remove `.apply-backup` ({e})"))
}

/// Verify every entry inside `.apply-backup` (and `.apply-backup/pre/`) against `plan` digests and
/// remove ONLY verified regular files (plus authenticated tx-generation temp/vdel files) using
/// tracked slots (`F14-10`, `F17-12`, `F17-13`, `F19-1`, `F19-2`, `F19-9`, `F19-10`).
#[allow(clippy::too_many_arguments)]
fn remove_authenticated_backup_storage_under_root(
    rec_root: &Root,
    plan: &TrustedTxPlan,
    expected_journal: Option<&ApplyJournal>,
    allow_journal: bool,
    allow_tx_temps: bool,
    require_complete: bool,
    live_root: Option<&Root>,
) -> Result<(), String> {
    let verified = collect_verified_backup_storage_under_root(
        rec_root,
        plan,
        expected_journal,
        allow_journal,
        allow_tx_temps,
        require_complete,
        live_root,
    )?;
    remove_verified_backup_storage_under_root(rec_root, plan, verified)
}

#[allow(clippy::too_many_arguments)]
fn cleanup_unstarted_backup_and_plan(
    repo_root: &Path,
    collab_root: &Path,
    rec_root: &Root,
    plan: &TrustedTxPlan,
    allow_journal: bool,
    live_root: Option<&Root>,
    cause: String,
) -> String {
    if plan.phase == "prepared" {
        let mut cancelling = plan.clone();
        cancelling.phase = "cancelling".to_string();
        if let Err(pe) = set_trusted_tx_plan(repo_root, collab_root, &cancelling) {
            return format!("{cause}; failed to record cancelling tx phase ({pe})");
        }
    }
    if let Err(ce) = remove_authenticated_backup_storage_under_root(
        rec_root,
        plan,
        None,
        allow_journal,
        true,
        false,
        live_root,
    ) {
        return format!("{cause}; backup cleanup failed ({ce}); retry --revert or --apply");
    }
    if let Err(pe) = clear_trusted_tx_plan(
        repo_root,
        collab_root,
        &plan.task,
        &plan.run_id,
        &plan.generation,
    ) {
        return format!("{cause}; failed to clear coordinator tx plan ({pe})");
    }
    cause
}

/// Safely cancel an unstarted `"preparing"`, `"prepared"`, or `"cancelling"` transaction (with
/// `None` or `"applying"` journal) after verifying untouched `pre_live` state and authenticated
/// backups (`F14-6`, `F14-10`, `F14-11`, `F15-1`, `F17-5`, `F19-1`, `F19-2`, `F19-9`, `F19-10`).
fn cancel_unstarted_tx(
    repo_root: &Path,
    collab_root: &Path,
    live_root: &Root,
    rec_root: &Root,
    plan: &TrustedTxPlan,
    journal_opt: Option<&ApplyJournal>,
) -> Result<(), String> {
    if let Some(j) = journal_opt {
        validate_journal_against_plan(
            j,
            Some(plan),
            &plan.task,
            &plan.run_id,
            &plan.generation,
            &plan.base_head,
        )?;
    }
    for entry in &plan.entries {
        let (actual_h, actual_fp) = match read_bytes_and_mode_under_root(live_root, &entry.path)? {
            None => ("<absent>".to_string(), "<absent>".to_string()),
            Some((b, m)) => (
                hash_bytes_for_path(repo_root, &entry.path, &b)?,
                format_raw_fingerprint(&b, m),
            ),
        };
        if actual_h != entry.pre_live_hash || actual_fp != entry.pre_live_fp {
            return Err(format!(
                "unstarted coordinator tx plan for {} ({}) found drifted live `{}` (expected {}, found {actual_fp})",
                plan.run_id, plan.phase, entry.path, entry.pre_live_fp
            ));
        }
    }
    match plan.phase.as_str() {
        "prepared" => {
            // Verify the COMPLETE authenticated backup set read-only BEFORE any unlink (allowing
            // an interrupted initial journal temp file, `F19-1`), keep the validated set across
            // the durable `"cancelling"` transition (`F19-10`), and delete only those exact items.
            let verified = collect_verified_backup_storage_under_root(
                rec_root,
                plan,
                journal_opt,
                true,
                true,
                true,
                Some(live_root),
            )?;
            let mut cancelling = plan.clone();
            cancelling.phase = "cancelling".to_string();
            set_trusted_tx_plan(repo_root, collab_root, &cancelling)?;
            contain::race_point("work-cancel-after-phase");
            remove_verified_backup_storage_under_root(rec_root, &cancelling, verified)?;
        }
        "cancelling" => {
            remove_authenticated_backup_storage_under_root(
                rec_root,
                plan,
                journal_opt,
                true,
                true,
                false,
                Some(live_root),
            )?;
        }
        "preparing" => {
            remove_authenticated_backup_storage_under_root(
                rec_root,
                plan,
                None,
                false,
                true,
                false,
                Some(live_root),
            )?;
        }
        other => {
            return Err(format!(
                "cancel_unstarted_tx called on unexpected tx phase '{other}'"
            ));
        }
    }
    clear_trusted_tx_plan(
        repo_root,
        collab_root,
        &plan.task,
        &plan.run_id,
        &plan.generation,
    )
}

/// Publish raw `bytes` (and optional Unix mode) to `rel` inside `root` atomically using an explicit
/// temp leaf name without following links (`F17-13`).
fn publish_under_root_with_tmp(
    root: &Root,
    rel: &str,
    tmp_name: &str,
    bytes: &[u8],
    mode: Option<u32>,
) -> Result<(), String> {
    let (dir, leaf) = root
        .open_parent(Path::new(rel), true)
        .map_err(|e| format!("cannot open parent of `{rel}`: {}", e.why))?;
    let check = |_: contain::Stage| check_replaceable_file(&dir, &leaf, rel);
    contain::publish(&contain::Publish {
        dir: &dir,
        leaf: &leaf,
        tmp: OsStr::new(tmp_name),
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

/// Publish raw `bytes` (and optional Unix mode) to `rel` inside `root` atomically without following links.
fn publish_under_root_with_mode(
    root: &Root,
    rel: &str,
    bytes: &[u8],
    mode: Option<u32>,
) -> Result<(), String> {
    let tmp = format!(".c3-apply-{}.tmp", uuid::Uuid::new_v4().simple());
    publish_under_root_with_tmp(root, rel, &tmp, bytes, mode)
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
    max_resumes: i64,
    started: &str,
    baseline_red: bool,
) -> Result<IsolatedWorktree, String> {
    let base_head = resolve_commit(repo_root, "HEAD")?;
    let wt = ThrowawayWorktree::create_worker_base(repo_root, &base_head).map_err(|e| e.words())?;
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
                let Some((bytes, mode)) = read_bytes_and_mode_under_root(&live_root, &rel)? else {
                    return Err(format!("dirty path `{rel}` vanished during overlay"));
                };
                if mode.is_some_and(|m| m & 0o7000 != 0) {
                    return Err(format!(
                        "dirty path `{rel}` has forbidden special permission bits; refusing isolated overlay"
                    ));
                }
                let h = store_blob_bytes(repo_root, &rel, &bytes)?;
                let fp = format_raw_fingerprint(&bytes, mode);
                publish_under_root_with_mode(wt_root, &rel, &bytes, mode)?;
                overlay_hashes.insert(rel.clone(), h);
                overlay_fingerprints.insert(rel, fp);
            }
        }
    }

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
    let named = Root::open(&gitdir_of_worktree(wt_root)?)
        .map_err(|e| format!("the git admin directory the worktree names {}", e.words()))?;
    if named.id() != admin_root.id() {
        return Err(format!(
            "the new worktree names {} as its git admin directory, not {}; refusing to use it",
            named.path().display(),
            wt_admin_dir.display()
        ));
    }
    drop(named);
    publish_under_root(
        &admin_root,
        WORKER_KEEP_FILE,
        format!("{}\n", std::process::id()).as_bytes(),
    )?;
    let owner_body = format!("{task}\n{run_id}\n{generation}\n");
    publish_under_root(&admin_root, WORKTREE_OWNER_FILE, owner_body.as_bytes())?;

    let (owner_pid, owner_start) = super::record::self_owner();
    let canon_wt = std::fs::canonicalize(&wt_path_owned).unwrap_or_else(|_| wt_path_owned.clone());
    let canon_admin = std::fs::canonicalize(&wt_admin_dir).unwrap_or_else(|_| wt_admin_dir.clone());
    register_trusted_run(
        repo_root,
        TrustedRunRecord {
            collab_id: collab_identity(repo_root, collab_root),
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
            max_resumes,
            attempt: 0,
            resumes: 0,
            started: started.to_string(),
            baseline_red,
            outcome: "running".to_string(),
            apply_eligible: false,
            lifecycle: "active".to_string(),
            overlay_hashes: overlay_hashes.clone(),
            overlay_fingerprints: overlay_fingerprints.clone(),
            initial_launch_v2: true,
            owner_pid: Some(owner_pid),
            owner_start,
            events_digests: vec![events::ABSENT.to_string()],
            ..Default::default()
        },
    )?;

    let root = wt.into_retained_root()?;
    contain::race_point("work-isolated-registered");

    Ok(IsolatedWorktree {
        path: wt_path_owned,
        root,
        admin: admin_root,
        base_head,
        overlay_hashes,
        overlay_fingerprints,
    })
}

/// The git admin directory the `.git` file of the worktree `wt_root` names, read through its handle.
fn gitdir_of_worktree(wt_root: &Root) -> Result<PathBuf, String> {
    let at = wt_root.path();
    let git_bytes = contain::read_file_in(wt_root.dir(), OsStr::new(".git")).map_err(|e| {
        format!(
            "worker worktree `{}` `.git` cannot be read without following links ({e})",
            at.display()
        )
    })?;
    let git_text = String::from_utf8_lossy(&git_bytes);
    let raw = git_text
        .lines()
        .find_map(|l| l.trim().strip_prefix("gitdir:"))
        .map(str::trim)
        .ok_or_else(|| {
            format!(
                "worker worktree `{}` `.git` missing gitdir pointer",
                at.display()
            )
        })?;
    Ok(if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        at.join(raw)
    })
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

/// Open and validate `worktree_path` ONCE, verifying shape, canonical identity, `.git` pointer,
/// `c3-work-owner`, AND `HEAD == trusted.base_head` (`F10-8`, `F10-11`). Returns the verified
/// handles so callers never reopen by pathname.
pub(crate) fn validate_worker_worktree_dir_for_run(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
    worktree_path: &Path,
) -> Result<VerifiedWorktree, String> {
    let name = validate_worker_worktree_shape(worktree_path)?;
    let wt_root = Root::open(worktree_path).map_err(|e| {
        format!(
            "worker worktree `{}` {}",
            worktree_path.display(),
            e.words()
        )
    })?;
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
    let gitdir_path = gitdir_of_worktree(&wt_root)?;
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
    let admin_root = Root::open(&wt_admin_dir).map_err(|e| {
        format!(
            "worktree `{}` admin dir {}",
            worktree_path.display(),
            e.words()
        )
    })?;
    let owner_bytes = contain::read_file_in(admin_root.dir(), OsStr::new(WORKTREE_OWNER_FILE))
        .map_err(|e| {
            format!(
                "worktree `{}` ownership file {} invalid ({e})",
                worktree_path.display(),
                WORKTREE_OWNER_FILE
            )
        })?;
    let owner_txt = String::from_utf8_lossy(&owner_bytes);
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
    if !trusted.base_head.is_empty() {
        let wt_head = resolve_commit_in(&wt_root, "HEAD")?;
        if wt_head != trusted.base_head {
            return Err(format!(
                "worker worktree `{}` HEAD drifted to '{}' (expected trusted base '{}')",
                worktree_path.display(),
                wt_head,
                trusted.base_head
            ));
        }
    }
    Ok(VerifiedWorktree {
        root: wt_root,
        admin: admin_root,
    })
}

/// Take back the keep marker of a worktree that is about to be removed, through the handle of git's
/// admin directory that was opened when the worktree was made or verified (`F27-1`). The worktree's
/// `.git` file is not asked again: whoever took the worktree's place wrote that one. `Err`: the
/// directory is not at its place any more, or the marker cannot be removed; nothing was touched.
fn clear_worker_keep(admin: &Root) -> Result<(), String> {
    let refused = |why: String| {
        format!(
            "the keep marker of the worktree was left in place: git's admin directory {} {why}",
            admin.path().display()
        )
    };
    match Root::open(admin.path()) {
        Ok(now) if now.id() == admin.id() => {}
        Ok(_) => return Err(refused("was exchanged".into())),
        Err(e) => return Err(refused(e.words())),
    }
    match contain::remove_file_in(admin.dir(), OsStr::new(WORKER_KEEP_FILE)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(refused(format!("keeps it ({e})"))),
    }
}

/// Remove a worktree of a run through the two handles held of it: its keep marker, then its
/// directory.
pub(crate) fn remove_verified_worktree(
    repo_root: &Path,
    worktree: VerifiedWorktree,
) -> Result<(), String> {
    let VerifiedWorktree { root, admin } = worktree;
    clear_worker_keep(&admin)?;
    // (Windows) a held handle would keep `git worktree prune` from removing it
    drop(admin);
    remove_throwaway_worktree_root(repo_root, root)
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
            let worktree = validate_worker_worktree_dir_for_run(repo_root, trusted, wt_path)?;
            remove_verified_worktree(repo_root, worktree)
        }
    }
}

/// Remove the worktree of a run that was applied or reverted, unless it holds a change nobody was told
/// of ([`unseen::held_back`]): then it is kept, and the `Err` names what is in it.
fn remove_carried_worktree(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
    worktree: VerifiedWorktree,
) -> Result<(), String> {
    let path = worktree.root.path().display().to_string();
    let held = unseen::held_back(&worktree.root, trusted)
        .map_err(|why| format!("its worktree {path} is kept, it could not be compared ({why})"))?;
    if !held.is_empty() {
        return Err(format!(
            "its worktree {path} is kept: it holds changes that git does not report and that were not carried over ({}). Take over what you need, then `git worktree remove --force {path}`",
            held.join("; ")
        ));
    }
    remove_verified_worktree(repo_root, worktree)
}

/// [`remove_carried_worktree`] of the recorded worktree, when it still is there.
fn remove_carried_worktree_if_there(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
) -> Result<(), String> {
    let wt_path = Path::new(&trusted.worktree_path);
    if trusted.worktree_path.is_empty() {
        return Ok(());
    }
    if wt_path.symlink_metadata().is_err() {
        return safely_cleanup_verified_worktree(repo_root, trusted, wt_path);
    }
    let worktree = validate_worker_worktree_dir_for_run(repo_root, trusted, wt_path)?;
    remove_carried_worktree(repo_root, trusted, worktree)
}

/// Build a `git` command pinned to the already-validated directory handle `root`:
/// on Unix via `pre_exec` `fchdir(root_fd)` (no `-C path` re-resolution); on non-Unix by
/// re-verifying `Root::open(root.path()).id() == root.id()` immediately before spawning (`F19-14`).
pub(crate) fn build_git_cmd_in_root(
    root: &Root,
    args: &[&str],
) -> Result<std::process::Command, String> {
    let mut cmd = std::process::Command::new("git");
    #[cfg(unix)]
    {
        use std::os::unix::io::{AsRawFd, BorrowedFd};
        use std::os::unix::process::CommandExt;
        let root_fd = root.dir().as_raw_fd();
        // SAFETY: `root` outlives spawning of `cmd`, and `fchdir` is async-signal-safe.
        unsafe {
            cmd.pre_exec(move || {
                let fd = BorrowedFd::borrow_raw(root_fd);
                rustix::process::fchdir(fd)
                    .map_err(|e| std::io::Error::from_raw_os_error(e.raw_os_error()))
            });
        }
    }
    #[cfg(not(unix))]
    {
        let current = Root::open(root.path())
            .map_err(|e| format!("directory `{}` {}", root.path().display(), e.words()))?;
        if current.id() != root.id() {
            return Err(format!(
                "directory `{}` changed identity before git execution",
                root.path().display()
            ));
        }
        cmd.arg("-C").arg(root.path());
    }
    cmd.env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    Ok(cmd)
}

fn run_git_in_root(root: &Root, args: &[&str]) -> Result<std::process::Output, String> {
    let mut cmd = build_git_cmd_in_root(root, args)?;
    cmd.stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("git {:?} failed to launch: {e}", args))
}

pub(crate) fn resolve_commit_in(root: &Root, rev: &str) -> Result<String, String> {
    let rev = rev.trim();
    if rev.is_empty()
        || rev.starts_with('-')
        || rev.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!("'{}' is not a revision", rev.escape_debug()));
    }
    let spec = format!("{rev}^{{commit}}");
    let out = run_git_in_root(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &spec,
        ],
    )?;
    if !out.status.success() {
        return Err(format!(
            "'{rev}' is not a commit git knows in {}",
            root.path().display()
        ));
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.len() < 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "'{rev}' is not a commit git knows in {}",
            root.path().display()
        ));
    }
    Ok(sha)
}

fn status_porcelain_z_in(root: &Root) -> Result<Vec<StatusEntry>, String> {
    let o = run_git_in_root(root, &["status", "--porcelain=v1", "-z", "-uall"])?;
    if !o.status.success() {
        return Err(format!(
            "git status -z failed ({}): {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    parse_status_porcelain_z(&o.stdout)
}

pub(crate) fn status_short_in(root: &Root) -> Vec<String> {
    match run_git_in_root(root, &["status", "--short"]) {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn diff_stat_in(root: &Root) -> Vec<String> {
    match run_git_in_root(root, &["diff", "--stat"]) {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn hash_bytes_for_path_in(root: &Root, rel: &str, bytes: &[u8]) -> Result<String, String> {
    use std::io::Write;
    let path_arg = format!("--path={rel}");
    let mut cmd = build_git_cmd_in_root(root, &["hash-object", "--stdin", &path_arg])?;
    cmd.stdin(std::process::Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("git hash-object failed to launch for `{rel}`: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| format!("git hash-object stdin missing for `{rel}`"))?;
    let (write_res, out_res) = std::thread::scope(|s| {
        let writer = s.spawn(move || {
            let r = stdin.write_all(bytes);
            drop(stdin);
            r
        });
        let output = child.wait_with_output();
        let wr = writer.join();
        (wr, output)
    });
    let out = out_res.map_err(|e| format!("git hash-object wait failed for `{rel}`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git hash-object failed for `{rel}` ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    match write_res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            return Err(format!(
                "git hash-object stdin write failed for `{rel}`: {e}"
            ));
        }
        Err(_) => {
            return Err(format!(
                "git hash-object stdin writer thread panicked for `{rel}`"
            ));
        }
    }
    let h = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if h.is_empty() {
        return Err(format!("git hash-object returned empty hash for `{rel}`"));
    }
    Ok(h)
}

fn store_blob_bytes_in(root: &Root, rel: Option<&str>, bytes: &[u8]) -> Result<String, String> {
    use std::io::Write;
    let path_arg = rel.map(|r| format!("--path={r}"));
    let args: Vec<&str> = match path_arg.as_deref() {
        Some(p) => vec!["hash-object", "-w", "--stdin", p],
        None => vec!["hash-object", "-w", "--stdin"],
    };
    let mut cmd = build_git_cmd_in_root(root, &args)?;
    cmd.stdin(std::process::Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("git hash-object -w failed to launch: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "git hash-object -w stdin missing".to_string())?;
    let (write_res, out_res) = std::thread::scope(|s| {
        let writer = s.spawn(move || {
            let r = stdin.write_all(bytes);
            drop(stdin);
            r
        });
        let output = child.wait_with_output();
        let wr = writer.join();
        (wr, output)
    });
    let out = out_res.map_err(|e| format!("git hash-object -w wait failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git hash-object -w failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    match write_res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(format!("git hash-object -w stdin write failed: {e}")),
        Err(_) => return Err("git hash-object -w writer panicked".to_string()),
    }
    let h = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if h.is_empty() {
        return Err("git hash-object -w returned empty blob id".to_string());
    }
    Ok(h)
}

/// Generate a unified patch strictly through the retained worktree [`Root`] descriptor (descriptor-
/// pinned `read_bytes_and_mode_under_root` + `build_git_cmd_in_root`), preserving overlay/absent/
/// base-commit baseline semantics (`F21-12`, `F23-7`) and verifying every file's raw fingerprint
/// matches `expected_end_fps` before promotion.
///
/// Every path of `changed` is named in the result (`F25-19`): a creation, a deletion and a change of
/// the executable bit by git's extended header lines, also when the file is empty or its content is
/// the same; a change git has no notation for (other permission bits, bytes git normalizes away) by a
/// comment line, which `git apply` skips.
pub(crate) fn run_patch_in_root(
    wt_root: &Root,
    base_head: &str,
    before_hashes: &BTreeMap<String, String>,
    before_fps: &BTreeMap<String, String>,
    changed: &[String],
    expected_end_fps: &BTreeMap<String, String>,
) -> Result<String, String> {
    if changed.is_empty() {
        return Ok(String::new());
    }
    let empty = store_blob_bytes_in(wt_root, None, b"")?;
    let mut out = String::new();
    for path in changed {
        let in_base = tree_entry_in(wt_root, base_head, path)?;
        let before: Option<PatchSide> = match before_hashes.get(path).map(|s| s.as_str()) {
            Some("<absent>") => None,
            Some(h) if !h.is_empty() => Some(PatchSide {
                blob: h.to_string(),
                // the overlaid file's own bits (Unix), else those of the base commit
                mode: before_fps
                    .get(path)
                    .and_then(|fp| git_mode_of_fingerprint(fp))
                    .or_else(|| in_base.as_ref().map(|b| b.mode.clone()))
                    .unwrap_or_else(|| "100644".to_string()),
            }),
            _ => in_base.clone(),
        };
        let (after, actual_fp) = match read_bytes_and_mode_under_root(wt_root, path)? {
            Some((bytes, mode)) => {
                let fp = format_raw_fingerprint(&bytes, mode);
                let blob = store_blob_bytes_in(wt_root, Some(path), &bytes)?;
                // Without permission bits (Windows) the file keeps what it had, as git has it.
                let mode = git_mode_of_fingerprint(&fp)
                    .or_else(|| {
                        before
                            .as_ref()
                            .map(|b| b.mode.clone())
                            .filter(|m| m.starts_with("100"))
                    })
                    .unwrap_or_else(|| "100644".to_string());
                (Some(PatchSide { blob, mode }), fp)
            }
            None => (None, "<absent>".to_string()),
        };
        if let Some(exp_fp) = expected_end_fps.get(path) {
            if exp_fp != &actual_fp {
                return Err(format!(
                    "worker file `{path}` changed during patch generation (expected {exp_fp}, observed {actual_fp})"
                ));
            }
        }
        // Another kind of file (a symbolic link replaced by a regular file): git writes it as a
        // deletion and a creation.
        let retyped = before
            .as_ref()
            .zip(after.as_ref())
            .is_some_and(|(b, a)| b.mode.get(..3) != a.mode.get(..3));
        let steps: Vec<(Option<&PatchSide>, Option<&PatchSide>)> = if retyped {
            vec![(before.as_ref(), None), (None, after.as_ref())]
        } else {
            vec![(before.as_ref(), after.as_ref())]
        };
        for (before, after) in steps {
            let a = before.map_or(empty.as_str(), |s| s.blob.as_str());
            let b = after.map_or(empty.as_str(), |s| s.blob.as_str());
            let raw_diff = if a == b {
                String::new()
            } else {
                let diff_out =
                    run_git_in_root(wt_root, &["diff", "--no-color", "--no-ext-diff", a, b])?;
                if !diff_out.status.success() {
                    return Err(format!(
                        "git diff failed for `{path}` ({}): {}",
                        diff_out.status,
                        String::from_utf8_lossy(&diff_out.stderr).trim()
                    ));
                }
                String::from_utf8_lossy(&diff_out.stdout).into_owned()
            };
            out.push_str(&patch_section(path, before, after, &raw_diff));
        }
    }
    Ok(out)
}

/// One side of a file's change as git names it: the blob and the tree mode (`100644`, `100755`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PatchSide {
    blob: String,
    mode: String,
}

/// The git file mode of a raw fingerprint (`sha256:<hex>:mode:<octal>`); `None` where the platform
/// has no permission bits (the fingerprint then says `0000`).
fn git_mode_of_fingerprint(fp: &str) -> Option<String> {
    let bits = u32::from_str_radix(fp.rsplit_once(":mode:")?.1, 8).ok()?;
    let mode = if bits & 0o100 != 0 {
        "100755"
    } else {
        "100644"
    };
    (bits != 0).then(|| mode.to_string())
}

/// The entry `path` of commit `rev` (`None`: it has none, or there is no commit).
fn tree_entry_in(wt_root: &Root, rev: &str, path: &str) -> Result<Option<PatchSide>, String> {
    if rev.trim().is_empty() {
        return Ok(None);
    }
    let out = run_git_in_root(
        wt_root,
        &[
            "--literal-pathspecs",
            "ls-tree",
            "-z",
            "--full-tree",
            rev,
            "--",
            path,
        ],
    )?;
    if !out.status.success() {
        return Err(format!(
            "git ls-tree {rev} -- {path} failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Ok(text.split('\0').find_map(|line| {
        let (meta, name) = line.split_once('\t')?;
        let mut f = meta.split(' ');
        let (mode, kind, blob) = (f.next()?, f.next()?, f.next()?);
        (name == path && kind == "blob").then(|| PatchSide {
            blob: blob.to_string(),
            mode: mode.to_string(),
        })
    }))
}

/// `path` as git writes it in a patch header: C-quoted when it has a character that would end or
/// break the line.
fn patch_name(prefix: &str, path: &str) -> String {
    let name = format!("{prefix}{path}");
    if !name
        .chars()
        .any(|c| c.is_control() || c == '"' || c == '\\')
    {
        return name;
    }
    let mut quoted = String::from("\"");
    for b in name.bytes() {
        match b {
            b'"' | b'\\' => {
                quoted.push('\\');
                quoted.push(char::from(b));
            }
            0x20..=0x7e => quoted.push(char::from(b)),
            _ => quoted.push_str(&format!("\\{b:03o}")),
        }
    }
    quoted.push('"');
    quoted
}

/// The section of one file in `patch.diff`: git's headers for what happened to the file, then the
/// hunks of `raw_diff` (`git diff <blob> <blob>`, whose own headers name blobs, not the path).
fn patch_section(
    path: &str,
    before: Option<&PatchSide>,
    after: Option<&PatchSide>,
    raw_diff: &str,
) -> String {
    let (a, b) = (patch_name("a/", path), patch_name("b/", path));
    let from = if before.is_some() { &a } else { "/dev/null" };
    let to = if after.is_some() { &b } else { "/dev/null" };
    let mut meta = String::new();
    match (before, after) {
        (None, None) => return String::new(),
        (None, Some(new)) => meta.push_str(&format!("new file mode {}\n", new.mode)),
        (Some(old), None) => meta.push_str(&format!("deleted file mode {}\n", old.mode)),
        (Some(old), Some(new)) if old.mode != new.mode => {
            meta.push_str(&format!("old mode {}\nnew mode {}\n", old.mode, new.mode));
        }
        _ => {}
    }
    let mut body = String::new();
    let mut in_body = false;
    for line in raw_diff.lines() {
        if !in_body && line.starts_with("Binary files ") {
            body.push_str(&format!("Binary files {from} and {to} differ\n"));
            break;
        }
        if !in_body && line.starts_with("@@ ") {
            in_body = true;
            body.push_str(&format!("--- {from}\n+++ {to}\n"));
        }
        if in_body {
            body.push_str(line);
            body.push('\n');
        }
    }
    if meta.is_empty() && body.is_empty() {
        return format!(
            "# {}: changed only in what git does not record (other permission bits, or bytes it normalizes)\n",
            patch_name("", path)
        );
    }
    format!("diff --git {a} {b}\n{meta}{body}")
}

/// Changed path list, git hashes, and raw byte+mode fingerprints returned by [`compute_isolated_changed`].
pub(crate) type IsolatedChanges = (
    Vec<String>,
    BTreeMap<String, String>,
    BTreeMap<String, String>,
);

/// Compute changed files, git blob hashes, AND raw-byte+mode fingerprints inside `wt_root`
/// using descriptor-bound git commands (`F10-11`, `F19-14`).
/// Verifies `HEAD == expected_base_head` (when supplied) before and after scanning,
/// and inspects BOTH `git status --porcelain=v1 -z -uall` AND every overlaid key. A file that still is
/// what C3's own check left before the worker (`left_by_check`) is not a change of the worker's.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_isolated_changed(
    wt_root: &Root,
    _wt_path: &Path,
    expected_base_head: &str,
    overlay_hashes: &BTreeMap<String, String>,
    overlay_fps: &BTreeMap<String, String>,
    left_by_check: &BTreeMap<String, String>,
    collab_root: &Path,
    repo_root: &Path,
) -> Result<IsolatedChanges, String> {
    if !expected_base_head.is_empty() {
        let head_now = resolve_commit_in(wt_root, "HEAD")?;
        if head_now != expected_base_head {
            return Err(format!(
                "retained worktree HEAD drifted from '{expected_base_head}' to '{head_now}'"
            ));
        }
    }
    let collab_rel = collab_rel_prefix(repo_root, collab_root);
    let entries = status_porcelain_z_in(wt_root)?;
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
        let read_res = read_bytes_and_mode_under_root(wt_root, &rel)?;
        let (fp, now_hash) = match read_res {
            None => ("<absent>".to_string(), "<absent>".to_string()),
            Some((b, m)) => {
                if m.is_some_and(|v| v & 0o7000 != 0) {
                    return Err(format!(
                        "retained worker path `{rel}` has forbidden special permission bits"
                    ));
                }
                let h = hash_bytes_for_path_in(wt_root, &rel, &b)?;
                (format_raw_fingerprint(&b, m), h)
            }
        };
        let differs = if left_by_check.get(&rel) == Some(&fp) {
            false
        } else if let Some(pre_fp) = overlay_fps.get(&rel) {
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
    if !expected_base_head.is_empty() {
        let head_after = resolve_commit_in(wt_root, "HEAD")?;
        if head_after != expected_base_head {
            return Err(format!(
                "retained worktree HEAD drifted during scan from '{expected_base_head}' to '{head_after}'"
            ));
        }
    }
    Ok((changed, end_hashes, end_fps))
}

/// Note in the trusted ledger what the worktree is like right before the worker: what C3's own check
/// left there, and its [`UnseenState`]. `unseen`: `None` leaves that as it was noted.
pub(crate) fn note_worktree_of_check(
    run: &events::RunKey<'_>,
    left_by_check: &BTreeMap<String, String>,
    unseen: Option<UnseenState>,
) -> Result<(), String> {
    let _repo_lock = repo_mutation_lock(run.repo_root)?;
    let (_, ledger_path) = repo_ledger_paths(run.repo_root)?;
    let mut ledger = read_trusted_ledger(&ledger_path)?;
    let cid = collab_identity(run.repo_root, run.collab_root);
    let row = ledger
        .runs
        .iter_mut()
        .find(|r| row_is(r, &cid, run.task, run.run_id, run.generation))
        .ok_or_else(|| format!("trusted run record missing for {}/{}", run.task, run.run_id))?;
    row.left_by_check = left_by_check.clone();
    if unseen.is_some() {
        row.unseen_before = unseen;
    }
    write_trusted_ledger(&ledger_path, &ledger)
}

/// The fingerprint of `rel` in the worktree now (`<absent>` when it is gone).
pub(crate) fn fingerprint_in(wt_root: &Root, rel: &str) -> Result<String, String> {
    raw_file_fingerprint(wt_root, wt_root.path(), rel)
}

fn expected_pre_live_identity(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
    rel: &str,
) -> (String, String, Option<u32>) {
    if let Some(fp) = trusted.overlay_fingerprints.get(rel) {
        let h = trusted.overlay_hashes.get(rel).cloned().unwrap_or_default();
        return (h, fp.clone(), trusted.pre_live_modes.get(rel).copied());
    }
    match blob_at_rev(repo_root, &trusted.base_head, rel) {
        Some(h) => (h, String::new(), trusted.pre_live_modes.get(rel).copied()),
        None => ("<absent>".to_string(), "<absent>".to_string(), None),
    }
}

fn read_journal_under_root(rec_root: &Root) -> Result<Option<ApplyJournal>, String> {
    let Some(bkp) = backup::open_backup_dir(rec_root)? else {
        return Ok(None);
    };
    let (dir, leaf) = (bkp.dir(), OsStr::new(JOURNAL_FILE_NAME));
    match contain::entry(dir, leaf) {
        Ok(None) => Ok(None),
        Ok(Some(Kind::Link { .. })) => {
            Err("apply journal is a link or reparse point; refusing transaction".into())
        }
        Ok(Some(Kind::File)) => {
            let bytes = contain::read_file_in(dir, leaf)
                .map_err(|e| format!("cannot read apply journal ({e})"))?;
            let j: ApplyJournal = serde_json::from_slice(&bytes)
                .map_err(|e| format!("corrupt apply journal: {e}"))?;
            Ok(Some(j))
        }
        Ok(Some(_)) => Err("apply journal is not a regular file".into()),
        Err(e) => Err(format!("cannot inspect apply journal ({e})")),
    }
}

fn validate_journal_against_plan(
    j: &ApplyJournal,
    plan: Option<&TrustedTxPlan>,
    rec_task: &str,
    rec_id: &str,
    rec_generation: &str,
    expected_base_head: &str,
) -> Result<(), String> {
    if j.version != JOURNAL_VERSION {
        return Err(format!(
            "unsupported or legacy apply journal version {} (expected {JOURNAL_VERSION}); inspect live tree and recover manually",
            j.version
        ));
    }
    if j.task.is_empty()
        || j.task != rec_task
        || j.generation.is_empty()
        || j.generation != rec_generation
        || j.run_id != rec_id
    {
        return Err(format!(
            "apply journal identity '{}/{}/{}' does not match '{rec_task}/{rec_id}/{rec_generation}'",
            j.task, j.run_id, j.generation
        ));
    }
    if j.base_head != expected_base_head {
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
    if j.entries.is_empty() {
        return Err("apply journal has zero entries".into());
    }
    let mut seen_paths = BTreeSet::new();
    for e in &j.entries {
        if !seen_paths.insert(e.path.as_str()) {
            return Err(format!("duplicate path `{}` in apply journal", e.path));
        }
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
        if j.state == "applied"
            && (e.post_live_hash.is_empty()
                || e.post_live_fp.is_empty()
                || e.post_live_hash != e.intended_post_hash
                || e.post_live_fp != e.intended_post_fp)
        {
            return Err(format!(
                "applied journal entry for `{}` missing or mismatched post-apply hashes",
                e.path
            ));
        }
    }
    let p = plan.ok_or_else(|| {
        format!(
            "apply journal in state '{}' for {rec_task}/{rec_id} has no coordinator TrustedTxPlan; refusing unauthenticated journal",
            j.state
        )
    })?;
    if p.task != rec_task || p.run_id != rec_id || p.generation != rec_generation {
        return Err("coordinator transaction plan identity mismatch".into());
    }
    let valid_pair = matches!(
        (p.phase.as_str(), j.state.as_str()),
        ("prepared", "applying")
            | ("cancelling", "applying")
            | ("applying", "applying")
            | ("applied", "applying")
            | ("applied", "applied")
            | ("reverting", "applying")
            | ("reverting", "applied")
            | ("reverting", "reverting")
            | ("reverted", "reverting")
            | ("reverted", "reverted")
            | ("rolled_back", "applying")
            | ("rolled_back", "rolled_back")
    );
    if !valid_pair {
        return Err(format!(
            "apply journal state '{}' is incompatible with coordinator plan phase '{}'",
            j.state, p.phase
        ));
    }
    if j.entries.len() != p.entries.len() {
        return Err(format!(
            "apply journal entry count ({}) differs from coordinator plan ({})",
            j.entries.len(),
            p.entries.len()
        ));
    }
    // (`F25-18`, `F27-12`) The state after the apply, in the one or two forms this journal state can
    // have. A journal is published whole ([`journal_of_plan`]), so ALL its entries have the same
    // form: the plan's values, or none. One that mixes them was not written by C3.
    let cleared = |je: &ApplyEntry| je.post_live_hash.is_empty() && je.post_live_fp.is_empty();
    let of_the_plan = |(je, pe): (&ApplyEntry, &TrustedTxEntry)| {
        je.post_live_hash == pe.post_live_hash && je.post_live_fp == pe.post_live_fp
    };
    let all_cleared = j.entries.iter().all(cleared);
    let all_of_the_plan =
        plan_has_post(p) && j.entries.iter().zip(p.entries.iter()).all(of_the_plan);
    let post_ok = match j.state.as_str() {
        "applying" | "rolled_back" => all_cleared,
        "applied" => all_of_the_plan,
        // (cleared also when the plan has it: the revert began before `applied` was published)
        _ => all_of_the_plan || all_cleared,
    };
    if !post_ok {
        let odd = j
            .entries
            .iter()
            .zip(p.entries.iter())
            .find(|pair| !of_the_plan(*pair))
            .or_else(|| {
                j.entries
                    .iter()
                    .zip(p.entries.iter())
                    .find(|pair| !cleared(pair.0))
            });
        return Err(format!(
            "apply journal entry `{}` has a state after the apply that the coordinator transaction plan does not have, or that the other entries of this journal contradict",
            odd.map(|(je, _)| je.path.as_str()).unwrap_or_default()
        ));
    }
    for (je, pe) in j.entries.iter().zip(p.entries.iter()) {
        if je.path != pe.path
            || je.kind != pe.kind
            || je.pre_live_hash != pe.pre_live_hash
            || je.pre_live_fp != pe.pre_live_fp
            || je.intended_post_hash != pe.intended_post_hash
            || je.intended_post_fp != pe.intended_post_fp
            || je.backup_rel != pe.backup_rel
            || je.backup_sha256 != pe.backup_sha256
            || je.pre_mode != pe.pre_mode
            || je.post_mode != pe.post_mode
            || je.delete_stage_name != pe.delete_stage_name
        {
            return Err(format!(
                "apply journal entry `{}` diverges from coordinator transaction plan",
                je.path
            ));
        }
    }
    Ok(())
}

fn reconcile_stale_journal_tmp(rec_root: &Root, plan: &TrustedTxPlan) -> Result<(), String> {
    let Some(bkp_root) = backup::open_backup_dir(rec_root)? else {
        return Ok(());
    };
    let bkp_dir = bkp_root.dir();
    let tmp_suffix = tx_tmp_suffix_for_plan(Some(plan), &plan.generation);
    let vdel_suffix = tx_vdel_suffix_for_plan(Some(plan), &plan.generation);
    let vdel2_suffix = tx_vdel2_suffix_for_plan(Some(plan), &plan.generation);
    let tmp_name = format!("{JOURNAL_FILE_NAME}{tmp_suffix}");
    let tmp_vdel_name = format!("{tmp_name}{vdel_suffix}");
    let tmp_vdel2_name = format!("{tmp_name}{vdel2_suffix}");
    for (candidate_name, next_slot, label) in [
        (&tmp_vdel2_name, None, "stale detached journal temp"),
        (
            &tmp_vdel_name,
            Some(OsStr::new(&tmp_vdel2_name)),
            "stale detached journal temp",
        ),
        (
            &tmp_name,
            Some(OsStr::new(&tmp_vdel_name)),
            "stale journal temp",
        ),
    ] {
        let cos = OsStr::new(candidate_name);
        match contain::entry(bkp_dir, cos) {
            Ok(None) => continue,
            Ok(Some(Kind::File)) => {}
            Ok(Some(_)) => {
                return Err(format!(
                    "unsafe non-file `{candidate_name}` inside `.apply-backup`; preserving intact"
                ));
            }
            Err(e) => {
                return Err(format!(
                    "cannot inspect `{candidate_name}` inside `.apply-backup` ({e})"
                ));
            }
        }
        let (bytes, mode, fid) = contain::open_read_and_id_in(bkp_dir, cos)
            .map_err(|e| format!("cannot verify {label} `{candidate_name}` ({e})"))?;
        if !is_valid_or_prefix_journal_for_plan(plan, &bytes) {
            return Err(format!(
                "refusing to remove unauthenticated {label} `.apply-backup/{candidate_name}`; preserving competing bytes"
            ));
        }
        match contain::remove_file_if_verified_with_slot_in(
            bkp_dir, cos, fid, &bytes, mode, next_slot,
        ) {
            Ok(true) => {}
            Ok(false) => {
                return Err(format!(
                    "concurrent change to {label} `.apply-backup/{candidate_name}`; preserving intact"
                ));
            }
            Err(e) => {
                return Err(format!(
                    "cannot reconcile {label} `.apply-backup/{candidate_name}` ({e})"
                ));
            }
        }
    }
    Ok(())
}

/// Publish the journal of the transaction's present phase ([`journal_for_phase`]), built from the
/// coordinator's plan alone.
fn write_journal_under_root(rec_root: &Root, plan: &TrustedTxPlan) -> Result<(), String> {
    let journal = journal_for_phase(plan).ok_or_else(|| {
        format!(
            "internal error: no apply journal is published in transaction phase '{}'",
            plan.phase
        )
    })?;
    reconcile_stale_journal_tmp(rec_root, plan)?;
    let tmp = format!(
        "{JOURNAL_FILE_NAME}{}",
        tx_tmp_suffix_for_plan(Some(plan), &plan.generation)
    );
    let json = serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?;
    let bkp = backup::open_or_make_backup_dir(rec_root)?;
    publish_under_root_with_tmp(&bkp, JOURNAL_FILE_NAME, &tmp, &json, None)
}

/// The plan as the ledger has it after the transition to `phase`.
fn plan_in_phase(plan: &TrustedTxPlan, phase: &str) -> TrustedTxPlan {
    TrustedTxPlan {
        phase: phase.to_string(),
        ..plan.clone()
    }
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

/// Return `true` when `rec_root` holds an interrupted, preparing/prepared, or unreconciled
/// transaction (`F10-14`, `F12-8`, `F12-9`, `F12-10`, `F14-6`, `F14-11`, `F14-18`).
pub(crate) fn has_recoverable_apply_journal(
    repo_root: &Path,
    collab_root: &Path,
    task: &str,
    rec_root: &Root,
    rec_apply_state: &str,
) -> bool {
    let Some(run_id) = rec_root.path().file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let trusted_opt = find_trusted_run(repo_root, collab_root, task, run_id)
        .ok()
        .flatten();
    let trusted_plan = trusted_opt.as_ref().and_then(|t| t.tx_plan.as_ref());
    let journal = read_journal_under_root(rec_root).ok().flatten();
    if let Some(plan) = trusted_plan {
        match plan.phase.as_str() {
            "preparing" | "cancelling" | "prepared" | "applying" | "reverting" => return true,
            "applied" => {
                return journal
                    .as_ref()
                    .is_some_and(|j| j.version == JOURNAL_VERSION)
            }
            "reverted" => {
                let wt_exists = trusted_opt.as_ref().is_some_and(|t| {
                    !t.worktree_path.is_empty()
                        && Path::new(&t.worktree_path).symlink_metadata().is_ok()
                });
                let incomplete_cleanup = !trusted_opt.as_ref().is_some_and(|t| t.cleanup_complete);
                return rec_apply_state != "reverted"
                    || journal.as_ref().is_some_and(|j| j.state != "reverted")
                    || wt_exists
                    || incomplete_cleanup;
            }
            "rolled_back" => {
                return journal.as_ref().is_some_and(|j| j.state != "rolled_back");
            }
            _ => {}
        }
    }
    let Some(j) = journal else {
        return false;
    };
    if j.version != JOURNAL_VERSION {
        return false;
    }
    match j.state.as_str() {
        "applying" | "applied" | "reverting" => true,
        "reverted" => rec_apply_state != "reverted",
        _ => false,
    }
}

fn verify_rec_matches_trusted(
    rec: &RunRecord,
    trusted: &TrustedRunRecord,
    expected_task: &str,
    expected_run_id: &str,
    op_name: &str,
) -> Result<(), String> {
    if rec.task != expected_task || rec.id != expected_run_id {
        return Err(format!(
            "{op_name} refused: work record identity '{}/{}' does not match directory '{expected_task}/{expected_run_id}'",
            rec.task, rec.id
        ));
    }
    if rec.generation.is_empty() || rec.generation != trusted.generation {
        return Err(format!(
            "{op_name} refused: work run {} generation '{}' does not match trusted '{}'",
            rec.id, rec.generation, trusted.generation
        ));
    }
    if rec.isolated != trusted.isolated
        || rec.base_head != trusted.base_head
        || rec.scope != trusted.scope
        || rec.check_cmd != trusted.check_cmd
        || rec.baseline_red != trusted.baseline_red
        || (!trusted.started.is_empty() && rec.started != trusted.started)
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

/// Atomically and journal-backed apply an isolated worker run onto `repo_root`.
///
/// `own_changes`: the code of `--own-changes`, with which the coordinator says that the changes in
/// the live checkout that marked the run `tampered` are its own ([`own_changes::confirm`]); the
/// apply that follows is the ordinary one. `cli` is how the command line names the task, for the
/// command a refusal prints.
pub fn apply_run(
    repo_root: &Path,
    collab_root: &Path,
    expected_task: &str,
    expected_run_id: &str,
    own_changes: Option<&str>,
    cli: &str,
) -> Result<RunRecord, String> {
    if let Some(code) = own_changes {
        own_changes::confirm(
            repo_root,
            collab_root,
            expected_task,
            expected_run_id,
            code,
            cli,
        )?;
    }
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let work_root_handle = open_contained_work_root(repo_root, collab_root, expected_task)?;
    let rec_root = work_root_handle
        .open_child_root(Path::new(expected_run_id), false)
        .map_err(|e| format!("refusing unsafe work record `{expected_run_id}`: {}", e.why))?;
    let _lock = admission_lock_in(&work_root_handle)?;
    let mut rec = read_record_for_root(&rec_root, expected_task, expected_run_id)?
        .ok_or_else(|| format!("no work record in {}", rec_root.path().display()))?;
    let mut trusted = load_trusted_run(repo_root, collab_root, expected_task, expected_run_id)?;
    verify_rec_matches_trusted(&rec, &trusted, expected_task, expected_run_id, "--apply")?;

    ensure_no_conflicting_live_runs_for_mutation(
        repo_root,
        collab_root,
        expected_task,
        &work_root_handle,
        expected_run_id,
        &trusted.verified_files,
        "--apply",
    )?;
    if !trusted.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }
    if rec.tampered && !trusted.tampered {
        return Err(format!(
            "work run {} detected live-tree tampering ({}); apply is blocked - {TAMPERED_ADVICE}",
            rec.id,
            if rec.tampered_paths.is_empty() {
                "working tree modified during worker execution".to_string()
            } else {
                rec.tampered_paths.join(", ")
            }
        ));
    }
    // (own-changes) The ledger decides: blocked unless the coordinator confirmed the list as it is
    // now, and then only while run.json names nothing the ledger does not know and the confirmation
    // was written down to its end.
    if trusted.tampered
        && (tamper_blocks(&trusted)
            || !own_changes::unknown_to_ledger(&trusted, &rec).is_empty()
            || own_changes::confirmation_unfinished(&trusted, &rec))
    {
        return Err(own_changes::tampered_refusal(&trusted, &rec, cli));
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
    if matches!(trusted.lifecycle.as_str(), "discarded" | "reverted") {
        return Err(format!(
            "work run {} has coordinator lifecycle '{}' and cannot be applied",
            rec.id, trusted.lifecycle
        ));
    }
    if trusted.outcome != "done" || !trusted.apply_eligible {
        return Err(format!(
            "work run {} is not eligible for --apply in coordinator ledger (outcome='{}', eligible={})",
            rec.id, trusted.outcome, trusted.apply_eligible
        ));
    }
    if rec.status != "done" {
        return Err(format!(
            "work run {} has status '{}'; only 'done' isolated runs can be applied",
            rec.id, rec.status
        ));
    }

    let mut existing_journal = read_journal_under_root(&rec_root)?;
    if let Some(plan) = trusted.tx_plan.as_ref() {
        let can_cancel_unstarted = (plan.phase == "preparing" && existing_journal.is_none())
            || (matches!(plan.phase.as_str(), "prepared" | "cancelling")
                && existing_journal
                    .as_ref()
                    .is_none_or(|j| j.state == "applying"));
        if can_cancel_unstarted {
            let live_root =
                Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
            cancel_unstarted_tx(
                repo_root,
                collab_root,
                &live_root,
                &rec_root,
                plan,
                existing_journal.as_ref(),
            )?;
            trusted.tx_plan = None;
            existing_journal = None;
        }
    }

    if let Some(existing) = existing_journal {
        validate_journal_against_plan(
            &existing,
            trusted.tx_plan.as_ref(),
            expected_task,
            expected_run_id,
            &trusted.generation,
            &trusted.base_head,
        )?;
        let plan_phase = trusted
            .tx_plan
            .as_ref()
            .map(|p| p.phase.as_str())
            .unwrap_or("");
        if existing.state == "applied" && plan_phase == "applied" {
            let live_root =
                Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
            for e in &existing.entries {
                let (actual_h, actual_fp) =
                    match read_bytes_and_mode_under_root(&live_root, &e.path)? {
                        None => ("<absent>".to_string(), "<absent>".to_string()),
                        Some((b, m)) => (
                            hash_bytes_for_path(repo_root, &e.path, &b)?,
                            format_raw_fingerprint(&b, m),
                        ),
                    };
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
            let completed_entries: Vec<TrustedTxEntry> = existing
                .entries
                .iter()
                .map(|e| TrustedTxEntry {
                    path: e.path.clone(),
                    kind: e.kind.clone(),
                    pre_live_hash: e.pre_live_hash.clone(),
                    pre_live_fp: e.pre_live_fp.clone(),
                    intended_post_hash: e.intended_post_hash.clone(),
                    intended_post_fp: e.intended_post_fp.clone(),
                    post_live_hash: e.post_live_hash.clone(),
                    post_live_fp: e.post_live_fp.clone(),
                    backup_rel: e.backup_rel.clone(),
                    backup_sha256: e.backup_sha256.clone(),
                    pre_mode: e.pre_mode,
                    post_mode: e.post_mode,
                    delete_stage_name: e.delete_stage_name.clone(),
                })
                .collect();
            mark_tx_applied_and_append_apply(
                repo_root,
                collab_root,
                expected_task,
                expected_run_id,
                &trusted.generation,
                &applied_at,
                &trusted.base_head,
                &ledger_entries,
                &completed_entries,
            )?;
            rec.apply_state = "applied".to_string();
            rec.applied_at = applied_at;
            if let Some(arena) = rec.arena.as_mut() {
                arena.apply_state = "applied".to_string();
            }
            write_own_record_in(rec_root.dir(), rec_root.path(), &rec, &trusted.generation)?;
            let worktree = remove_carried_worktree_if_there(repo_root, &trusted);
            finish_applied_run(repo_root, collab_root, &trusted, worktree)?;
            return Ok(rec);
        }
        return Err(format!(
            "interrupted or existing transaction (plan='{}', journal='{}') found for {}; run --revert --id {} to recover",
            plan_phase, existing.state, rec.id, rec.id
        ));
    }

    let wt_path = PathBuf::from(&trusted.worktree_path);
    let worktree = validate_worker_worktree_dir_for_run(repo_root, &trusted, &wt_path)?;
    let wt_root = &worktree.root;
    if let Some(before) = trusted.unseen_before.as_ref() {
        // (a run without a check claims nothing; what it hides is kept with its worktree)
        let hidden = match trusted.check_cmd.trim() {
            "" => Vec::new(),
            _ => before.newly_hidden(wt_root)?,
        };
        if !hidden.is_empty() {
            return Err(format!(
                "--apply refused: the check of work run {} proves nothing, files are hidden from git in its worktree since the worker started ({}); nothing was applied",
                rec.id,
                hidden.join("; ")
            ));
        }
    }
    let collab_rel = collab_rel_prefix(repo_root, collab_root);
    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;

    // Re-compute FULL changed set & raw byte+mode fingerprints in retained worktree and compare
    // strictly against trusted coordinator verification manifest (`F07-8`, `F07-9`, `F10-11`).
    let (actual_changed, actual_hashes, actual_fps) = compute_isolated_changed(
        wt_root,
        &wt_path,
        &trusted.base_head,
        &trusted.overlay_hashes,
        &trusted.overlay_fingerprints,
        &trusted.left_by_check,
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
    if actual_changed.is_empty() {
        return Err(format!(
            "--apply refused: work run {} has no verified changes to apply",
            rec.id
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
        delete_stage_name: Option<String>,
    }
    let gen_prefix = &trusted.generation[..trusted.generation.len().min(8)];
    let mut ops: Vec<PlannedOp> = Vec::with_capacity(actual_changed.len());
    let mut conflicts: Vec<String> = Vec::new();
    for (idx, rel) in actual_changed.iter().enumerate() {
        validate_safe_rel_path(rel, &collab_rel)?;
        check_no_symlink_along(repo_root, rel)?;
        check_no_symlink_along(&wt_path, rel)?;

        let (expected_live_h, expected_overlay_fp, expected_pre_mode) =
            expected_pre_live_identity(repo_root, &trusted, rel);
        let live_read = read_bytes_and_mode_under_root(&live_root, rel)?;
        let (actual_live_h, actual_live_fp, live_bytes, pre_mode) = match live_read {
            None => ("<absent>".to_string(), "<absent>".to_string(), None, None),
            Some((b, m)) => {
                if m.is_some_and(|v| v & 0o7000 != 0) {
                    return Err(format!(
                        "--apply refused: pre-existing live file `{rel}` has forbidden special permission bits"
                    ));
                }
                let h = hash_bytes_for_path(repo_root, rel, &b)?;
                let fp = format_raw_fingerprint(&b, m);
                (h, fp, Some(b), m)
            }
        };
        let mode_drift =
            expected_pre_mode.is_some_and(|em| pre_mode.map(|pm| pm & 0o7777) != Some(em & 0o7777));
        if actual_live_h != expected_live_h
            || (!expected_overlay_fp.is_empty() && actual_live_fp != expected_overlay_fp)
            || mode_drift
        {
            conflicts.push(format!(
                "{rel} (expected live {expected_live_h}, found {actual_live_h})"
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
        let (kind, worker_bytes, post_mode) = if actual_worker_fp == "<absent>" {
            ("deleted".to_string(), None, None)
        } else {
            let Some((bytes, pm)) = read_bytes_and_mode_under_root(wt_root, rel)? else {
                return Err(format!(
                    "--apply aborted: retained worker file `{rel}` vanished during preflight"
                ));
            };
            if pm.is_some_and(|m| m & 0o7000 != 0) {
                return Err(format!(
                    "--apply refused: special permission bits on `{rel}` are forbidden"
                ));
            }
            let h_recheck = hash_bytes_for_path(&wt_path, rel, &bytes)?;
            if format_raw_fingerprint(&bytes, pm) != *expected_worker_fp
                || h_recheck != actual_worker_h
            {
                return Err(format!(
                    "--apply aborted: concurrent modification in retained worktree on `{rel}` during preflight"
                ));
            }
            let kind = if pre_exists { "modified" } else { "added" };
            (kind.to_string(), Some(bytes), pm)
        };
        let delete_stage_name = if worker_bytes.is_none() || !pre_exists {
            Some(format!(".c3-del-{gen_prefix}-{idx}"))
        } else {
            None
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
            delete_stage_name,
        });
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "--apply conflict preflight refused (live or worker output mismatch): {}",
            conflicts.join("; ")
        ));
    }

    // Phase 2: persist durable `"preparing"` coordinator plan BEFORE writing any backup (`F14-11`),
    // then write & verify backups -> `"prepared"` -> journal (`"applying"`) -> `"applying"`.
    backup::ensure_clean_backup_storage_for_apply(&rec_root)?;

    let mut plan_entries: Vec<TrustedTxEntry> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let (backup_rel, backup_sha256) = if let Some(bytes) = &op.live_bytes {
            (
                Some(format!("{PRE_BACKUP_SUBDIR}/{idx}.bin")),
                c3_core::sha256_hex(bytes),
            )
        } else {
            (None, String::new())
        };
        plan_entries.push(TrustedTxEntry {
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
            delete_stage_name: op.delete_stage_name.clone(),
        });
    }
    let mut tx_plan = TrustedTxPlan {
        collab_id: collab_identity(repo_root, collab_root),
        task: expected_task.to_string(),
        run_id: expected_run_id.to_string(),
        generation: trusted.generation.clone(),
        tmp_nonce: uuid::Uuid::new_v4().simple().to_string(),
        base_head: trusted.base_head.clone(),
        phase: "preparing".to_string(),
        entries: plan_entries.clone(),
    };
    set_trusted_tx_plan(repo_root, collab_root, &tx_plan)?;
    let bkp_tmp_suffix = tx_tmp_suffix_for_plan(Some(&tx_plan), &trusted.generation);
    for (idx, op) in ops.iter().enumerate() {
        let Some(bytes) = &op.live_bytes else {
            continue;
        };
        let rel_in_backup = format!("{PRE_BACKUP_SUBDIR}/{idx}.bin");
        let rel_in_rec = format!("{BACKUP_DIR_NAME}/{rel_in_backup}");
        let bkp_tmp = format!("{idx}.bin{bkp_tmp_suffix}");
        let verified = match backup::write_backup_file(&rec_root, &rel_in_backup, &bkp_tmp, bytes) {
            Ok(v) => v,
            Err(e) => {
                return Err(cleanup_unstarted_backup_and_plan(
                    repo_root,
                    collab_root,
                    &rec_root,
                    &tx_plan,
                    false,
                    Some(&live_root),
                    e,
                ));
            }
        };
        if c3_core::sha256_hex(&verified) != plan_entries[idx].backup_sha256 {
            return Err(cleanup_unstarted_backup_and_plan(
                repo_root,
                collab_root,
                &rec_root,
                &tx_plan,
                false,
                Some(&live_root),
                format!("backup verification mismatch immediately after writing `{rel_in_rec}`"),
            ));
        }
    }
    tx_plan.phase = "prepared".to_string();
    if let Err(e) = set_trusted_tx_plan(repo_root, collab_root, &tx_plan) {
        return Err(cleanup_unstarted_backup_and_plan(
            repo_root,
            collab_root,
            &rec_root,
            &tx_plan,
            false,
            Some(&live_root),
            e,
        ));
    }
    if let Err(e) = write_journal_under_root(&rec_root, &tx_plan) {
        return Err(cleanup_unstarted_backup_and_plan(
            repo_root,
            collab_root,
            &rec_root,
            &tx_plan,
            true,
            Some(&live_root),
            e,
        ));
    }
    tx_plan.phase = "applying".to_string();
    if let Err(e) = set_trusted_tx_plan(repo_root, collab_root, &tx_plan) {
        return Err(cleanup_unstarted_backup_and_plan(
            repo_root,
            collab_root,
            &rec_root,
            &tx_plan,
            true,
            Some(&live_root),
            e,
        ));
    }

    let plan_owner = (expected_task, expected_run_id, trusted.generation.as_str());
    // Phase 3: apply via strict `publish_live_exchange` / `delete_live_staged`.
    let mut applied_indices: Vec<usize> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        let mut del_stage_after_acquire = false;
        let step_res = match &op.worker_bytes {
            Some(bytes) => publish_live_exchange(
                &live_root,
                &op.rel,
                bytes,
                op.post_mode,
                op.live_bytes.as_deref(),
                op.pre_mode,
                "work-apply",
            ),
            None => {
                let basis = op.live_bytes.as_deref().ok_or_else(|| {
                    format!(
                        "internal error: delete of `{}` without pre-apply bytes",
                        op.rel
                    )
                });
                let fwd_stage = op
                    .delete_stage_name
                    .as_deref()
                    .map(|s| format!("{s}.fwd.d"))
                    .unwrap_or_default();
                match basis {
                    Ok(b) => delete_live_staged(
                        &live_root,
                        &op.rel,
                        &fwd_stage,
                        plan_owner,
                        b,
                        op.pre_mode,
                    )
                    .map_err(|de| {
                        del_stage_after_acquire = matches!(de, DeleteStageError::AfterAcquire(_));
                        de.into_msg()
                    }),
                    Err(e) => Err(e),
                }
            }
        };
        if let Err(err) = step_res {
            let mut rb_errs: Vec<String> = Vec::new();
            // Reconcile current failed step ONLY if delete_live_staged moved/acquired stage ownership (`F14-8`).
            if op.worker_bytes.is_none() && del_stage_after_acquire {
                let fwd_stage = op
                    .delete_stage_name
                    .as_deref()
                    .map(|s| format!("{s}.fwd.d"));
                if let Err(e) = recover_staged_delete_if_matching(
                    &live_root,
                    &op.rel,
                    fwd_stage.as_deref(),
                    plan_owner,
                    &op.pre_live_fp,
                    true,
                    false,
                ) {
                    rb_errs.push(format!("{}: {e}", op.rel));
                }
            }
            for &prev in applied_indices.iter().rev() {
                let rollback_op = &ops[prev];
                let rb = match &rollback_op.live_bytes {
                    Some(b) => publish_live_exchange(
                        &live_root,
                        &rollback_op.rel,
                        b,
                        rollback_op.pre_mode,
                        rollback_op.worker_bytes.as_deref(),
                        rollback_op.post_mode,
                        "work-apply-rollback",
                    ),
                    None => {
                        let wb = rollback_op.worker_bytes.as_deref().unwrap_or(&[]);
                        let rb_stage = rollback_op
                            .delete_stage_name
                            .as_deref()
                            .map(|s| format!("{s}.aprb.d"))
                            .unwrap_or_default();
                        delete_live_staged(
                            &live_root,
                            &rollback_op.rel,
                            &rb_stage,
                            plan_owner,
                            wb,
                            rollback_op.post_mode,
                        )
                        .map_err(|de| de.into_msg())
                    }
                };
                if let Err(e) = rb {
                    rb_errs.push(format!("{}: {e}", rollback_op.rel));
                }
            }
            if rb_errs.is_empty() {
                for check_op in ops.iter().take(idx + 1) {
                    let cur_fp = raw_file_fingerprint(&live_root, repo_root, &check_op.rel)
                        .unwrap_or_else(|_| "<err>".into());
                    if cur_fp != check_op.pre_live_fp {
                        rb_errs.push(format!(
                            "{} post-rollback mismatch (expected {}, found {})",
                            check_op.rel, check_op.pre_live_fp, cur_fp
                        ));
                    }
                }
            }
            if rb_errs.is_empty() {
                update_trusted_tx_phase_and_lifecycle(
                    repo_root,
                    collab_root,
                    expected_task,
                    expected_run_id,
                    &trusted.generation,
                    "rolled_back",
                    None,
                )
                .map_err(|pe| format!("--apply failed on `{}` ({err}) and could not persist rolled_back ledger phase ({pe}); run --revert --id {} to recover", op.rel, rec.id))?;
                write_journal_under_root(&rec_root, &plan_in_phase(&tx_plan, "rolled_back")).map_err(|je| {
                    format!("--apply failed on `{}` ({err}) and could not persist rolled_back journal ({je}); run --revert --id {} to recover", op.rel, rec.id)
                })?;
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
        let (post_h, post_fp) = match read_bytes_and_mode_under_root(&live_root, &op.rel)? {
            None => ("<absent>".to_string(), "<absent>".to_string()),
            Some((b, m)) => (
                hash_bytes_for_path(repo_root, &op.rel, &b)?,
                format_raw_fingerprint(&b, m),
            ),
        };
        if post_h != op.intended_post_hash || post_fp != op.intended_post_fp {
            return Err(format!(
                "--apply post-write verification mismatch on `{}` (expected {}, found {}); run --revert --id {} to recover",
                op.rel, op.intended_post_fp, post_fp, rec.id
            ));
        }
        plan_entries[idx].post_live_hash = post_h;
        plan_entries[idx].post_live_fp = post_fp;
    }

    let applied_at = super::iso_now();
    let ledger_entries: Vec<(String, String, String)> = plan_entries
        .iter()
        .map(|e| {
            (
                e.path.clone(),
                e.post_live_hash.clone(),
                e.post_live_fp.clone(),
            )
        })
        .collect();
    mark_tx_applied_and_append_apply(
        repo_root,
        collab_root,
        expected_task,
        expected_run_id,
        &trusted.generation,
        &applied_at,
        &trusted.base_head,
        &ledger_entries,
        &plan_entries,
    )?;

    let applied_plan = TrustedTxPlan {
        phase: "applied".to_string(),
        entries: plan_entries,
        ..tx_plan
    };
    write_journal_under_root(&rec_root, &applied_plan)?;

    rec.apply_state = "applied".to_string();
    rec.applied_at = applied_at;
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "applied".to_string();
    }
    write_own_record_in(rec_root.dir(), rec_root.path(), &rec, &trusted.generation)?;

    finish_applied_run(
        repo_root,
        collab_root,
        &trusted,
        remove_carried_worktree(repo_root, &trusted, worktree),
    )?;
    Ok(rec)
}

/// The run is applied (ledger, journal and `run.json` say so) and no later turn needs its storage:
/// retire the private runtime directories too (`F25-14`). An error says that the apply itself
/// stands and how the rest is done again.
fn finish_applied_run(
    repo_root: &Path,
    collab_root: &Path,
    trusted: &TrustedRunRecord,
    worktree: Result<(), String>,
) -> Result<(), String> {
    let (task, run_id) = (&trusted.task, &trusted.run_id);
    let runtime =
        retire_trusted_run_runtime(repo_root, collab_root, task, run_id, &trusted.generation)
            .map_err(|e| {
                format!("{e}; `c3 work --task {task} --id {run_id} --reconcile` tries it again")
            });
    let left: Vec<String> = [worktree.err(), runtime.err()]
        .into_iter()
        .flatten()
        .collect();
    if left.is_empty() {
        return Ok(());
    }
    Err(format!(
        "work run {run_id} IS applied, but its storage could not be removed: {}",
        left.join("; ")
    ))
}

/// Verify coordinator transaction plan + backups + fingerprints first, persist durable `"reverting"`,
/// and restore an applied, prepared (`"prepared"`), interrupted (`"applying"` / `"reverting"`), or
/// unreconciled terminal (`"reverted"` / `"rolled_back"`) run.
pub fn revert_run(
    repo_root: &Path,
    collab_root: &Path,
    expected_task: &str,
    expected_run_id: &str,
) -> Result<RunRecord, String> {
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let work_root_handle = open_contained_work_root(repo_root, collab_root, expected_task)?;
    let rec_root = work_root_handle
        .open_child_root(Path::new(expected_run_id), false)
        .map_err(|e| format!("refusing unsafe work record `{expected_run_id}`: {}", e.why))?;
    let _lock = admission_lock_in(&work_root_handle)?;
    let mut rec = read_record_for_root(&rec_root, expected_task, expected_run_id)?
        .ok_or_else(|| format!("no work record in {}", rec_root.path().display()))?;
    let trusted = load_trusted_run(repo_root, collab_root, expected_task, expected_run_id)?;
    verify_rec_matches_trusted(&rec, &trusted, expected_task, expected_run_id, "--revert")?;
    if !trusted.isolated {
        return Err(format!(
            "work run {} was not started with --isolate",
            rec.id
        ));
    }

    let journal_opt = read_journal_under_root(&rec_root)?;
    let auth_plan = trusted
        .tx_plan
        .as_ref()
        .ok_or_else(|| "missing coordinator transaction plan".to_string())?;
    if auth_plan.task != expected_task
        || auth_plan.run_id != expected_run_id
        || auth_plan.generation != trusted.generation
    {
        return Err("coordinator transaction plan identity mismatch".into());
    }

    let live_root = Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;

    // Cancel unstarted `"preparing"`, `"prepared"`, or `"cancelling"` transaction (with None or `"applying"` journal) (`F12-9`, `F14-6`, `F14-10`, `F14-11`, `F15-1`, `F17-5`).
    if (auth_plan.phase == "preparing" && journal_opt.is_none())
        || (matches!(auth_plan.phase.as_str(), "prepared" | "cancelling")
            && journal_opt.as_ref().is_none_or(|j| j.state == "applying"))
    {
        cancel_unstarted_tx(
            repo_root,
            collab_root,
            &live_root,
            &rec_root,
            auth_plan,
            journal_opt.as_ref(),
        )?;
        return Ok(rec);
    }

    let journal = journal_opt.ok_or_else(|| {
        format!(
            "cannot find apply journal under {}",
            rec_root.path().display()
        )
    })?;
    validate_journal_against_plan(
        &journal,
        Some(auth_plan),
        expected_task,
        expected_run_id,
        &trusted.generation,
        &trusted.base_head,
    )?;

    // Reconcile terminal `"rolled_back"` if rollback ledger write succeeded before journal/cleanup (`F12-8`, `F15-7`).
    if auth_plan.phase == "rolled_back" {
        if journal.state == "rolled_back" {
            return Err(format!(
                "work run {} was already rolled back cleanly; use --discard --id {} to discard it",
                rec.id, rec.id
            ));
        }
        for entry in &auth_plan.entries {
            let (actual_h, actual_fp) =
                match read_bytes_and_mode_under_root(&live_root, &entry.path)? {
                    None => ("<absent>".to_string(), "<absent>".to_string()),
                    Some((b, m)) => (
                        hash_bytes_for_path(repo_root, &entry.path, &b)?,
                        format_raw_fingerprint(&b, m),
                    ),
                };
            if actual_h != entry.pre_live_hash || actual_fp != entry.pre_live_fp {
                return Err(format!(
                    "coordinator tx plan is 'rolled_back' but `{}` does not match pre-apply state",
                    entry.path
                ));
            }
        }
        write_journal_under_root(&rec_root, auth_plan)?;
        return Ok(rec);
    }

    // Reconcile terminal `"reverted"` before journal/record/worktree finalization (`F07-5`, `F12-8`, `F14-18`).
    if auth_plan.phase == "reverted" {
        let wt_exists = !trusted.worktree_path.is_empty()
            && Path::new(&trusted.worktree_path).symlink_metadata().is_ok();
        if rec.apply_state == "reverted"
            && journal.state == "reverted"
            && !wt_exists
            && trusted.cleanup_complete
        {
            return Err(format!("work run {} is already reverted", rec.id));
        }
        for entry in &auth_plan.entries {
            let (actual_h, actual_fp) =
                match read_bytes_and_mode_under_root(&live_root, &entry.path)? {
                    None => ("<absent>".to_string(), "<absent>".to_string()),
                    Some((b, m)) => (
                        hash_bytes_for_path(repo_root, &entry.path, &b)?,
                        format_raw_fingerprint(&b, m),
                    ),
                };
            if actual_h != entry.pre_live_hash || actual_fp != entry.pre_live_fp {
                return Err(format!(
                    "coordinator tx plan is 'reverted' but `{}` does not match pre-apply state",
                    entry.path
                ));
            }
        }
        update_trusted_tx_phase_and_lifecycle(
            repo_root,
            collab_root,
            expected_task,
            expected_run_id,
            &trusted.generation,
            "reverted",
            Some("reverted"),
        )?;
        if journal.state != "reverted" {
            write_journal_under_root(&rec_root, auth_plan)?;
        }
        if rec.apply_state != "reverted" {
            rec.apply_state = "reverted".to_string();
            if let Some(arena) = rec.arena.as_mut() {
                arena.apply_state = "reverted".to_string();
                arena.revert_count = arena.revert_count.saturating_add(1);
                arena.survived_to_finish = Some(false);
                arena.survival_ratio = Some(0.0);
            }
            write_own_record_in(rec_root.dir(), rec_root.path(), &rec, &trusted.generation)?;
        }
        remove_carried_worktree_if_there(repo_root, &trusted)
            .map_err(|why| format!("work run {expected_run_id} IS reverted, but {why}"))?;
        if !trusted.cleanup_complete {
            mark_trusted_run_cleanup_complete(
                repo_root,
                collab_root,
                expected_task,
                expected_run_id,
                &trusted.generation,
            )?;
        }
        return Ok(rec);
    }

    // Derive recovery mode strictly from coordinator TrustedTxPlan phase (`F12-10`).
    let is_recovery = matches!(auth_plan.phase.as_str(), "applying" | "reverting");
    let eligible_applied = auth_plan.phase == "applied"
        && matches!(journal.state.as_str(), "applied" | "applying")
        && (rec.apply_state == "applied" || rec.apply_state == "pending");
    if !is_recovery && !eligible_applied {
        return Err(format!(
            "work run {} has apply_state '{}' (plan '{}', journal '{}'); cannot revert",
            rec.id, rec.apply_state, auth_plan.phase, journal.state
        ));
    }

    let changed: Vec<String> = auth_plan.entries.iter().map(|e| e.path.clone()).collect();
    ensure_no_conflicting_live_runs_for_mutation(
        repo_root,
        collab_root,
        expected_task,
        &work_root_handle,
        expected_run_id,
        &changed,
        "--revert",
    )?;

    let collab_rel = collab_rel_prefix(repo_root, collab_root);
    let backup_root = backup::open_backup_dir(&rec_root)?
        .ok_or("cannot open contained backup dir: it is not there")?;
    // private as well, or an error (`F27-4`); what is read below goes through `backup_root`
    drop(backup::open_pre_dir(&backup_root)?);

    struct PlannedRevert {
        path: String,
        restore_bytes: Option<Vec<u8>>,
        restore_mode: Option<u32>,
        rollback_bytes: Option<Vec<u8>>,
        rollback_mode: Option<u32>,
        rollback_fp: String,
        stage_base: Option<String>,
    }

    let mut plan: Vec<PlannedRevert> = Vec::with_capacity(auth_plan.entries.len());
    let mut conflicts: Vec<String> = Vec::new();
    for entry in &auth_plan.entries {
        validate_safe_rel_path(&entry.path, &collab_rel)?;
        check_no_symlink_along(repo_root, &entry.path)?;
        if entry.pre_mode.is_some_and(|m| m & 0o7000 != 0) {
            return Err(format!(
                "--revert refused: pre-apply mode for `{}` has forbidden special permission bits",
                entry.path
            ));
        }

        let restore_bytes = if entry.pre_live_fp == "<absent>" {
            None
        } else {
            let rel = entry
                .backup_rel
                .as_deref()
                .ok_or_else(|| format!("plan entry for `{}` missing backup_rel", entry.path))?;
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

        let rev_owner = (expected_task, expected_run_id, trusted.generation.as_str());
        // Reconcile any interrupted staged-delete dirs across forward and rollback directions (`F10-7`, `F12-13`, `F14-8`).
        if is_recovery {
            if let Some(base) = entry.delete_stage_name.as_deref() {
                if entry.pre_live_fp != "<absent>" {
                    let has_verified_backup = entry.backup_rel.is_some();
                    recover_staged_delete_if_matching(
                        &live_root,
                        &entry.path,
                        Some(&format!("{base}.fwd.d")),
                        rev_owner,
                        &entry.pre_live_fp,
                        true,
                        has_verified_backup,
                    )?;
                    recover_staged_delete_if_matching(
                        &live_root,
                        &entry.path,
                        Some(&format!("{base}.revrb.d")),
                        rev_owner,
                        &entry.pre_live_fp,
                        true,
                        has_verified_backup,
                    )?;
                } else if !entry.intended_post_fp.is_empty() && entry.intended_post_fp != "<absent>"
                {
                    recover_staged_delete_if_matching(
                        &live_root,
                        &entry.path,
                        Some(&format!("{base}.aprb.d")),
                        rev_owner,
                        &entry.intended_post_fp,
                        false,
                        false,
                    )?;
                    recover_staged_delete_if_matching(
                        &live_root,
                        &entry.path,
                        Some(&format!("{base}.rev.d")),
                        rev_owner,
                        &entry.intended_post_fp,
                        false,
                        false,
                    )?;
                }
            }
        }

        let live_read = read_bytes_and_mode_under_root(&live_root, &entry.path)?;
        let (actual_h, actual_fp, rollback_bytes, rollback_mode) = match live_read {
            None => ("<absent>".to_string(), "<absent>".to_string(), None, None),
            Some((b, m)) => {
                let h = hash_bytes_for_path(repo_root, &entry.path, &b)?;
                let fp = format_raw_fingerprint(&b, m);
                (h, fp, Some(b), m)
            }
        };
        if is_recovery {
            if actual_h == entry.pre_live_hash && actual_fp == entry.pre_live_fp {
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

        plan.push(PlannedRevert {
            path: entry.path.clone(),
            restore_bytes,
            restore_mode: entry.pre_mode,
            rollback_bytes,
            rollback_mode,
            rollback_fp: actual_fp,
            stage_base: entry.delete_stage_name.clone(),
        });
    }
    if !conflicts.is_empty() {
        return Err(format!(
            "--revert refused (live files modified after --apply): {}",
            conflicts.join("; ")
        ));
    }

    // Persist durable `"reverting"` in BOTH TrustedTxPlan and journal BEFORE mutating any file (`F07-5`).
    update_trusted_tx_phase_and_lifecycle(
        repo_root,
        collab_root,
        expected_task,
        expected_run_id,
        &trusted.generation,
        "reverting",
        None,
    )?;
    if journal.state != "reverting" {
        write_journal_under_root(&rec_root, &plan_in_phase(auth_plan, "reverting"))?;
    }

    let rev_owner = (expected_task, expected_run_id, trusted.generation.as_str());
    let mut reverted_indices: Vec<usize> = Vec::with_capacity(plan.len());
    for (idx, item) in plan.iter().enumerate().rev() {
        let mut del_stage_after_acquire = false;
        let res = match &item.restore_bytes {
            Some(bytes) => publish_live_exchange(
                &live_root,
                &item.path,
                bytes,
                item.restore_mode,
                item.rollback_bytes.as_deref(),
                item.rollback_mode,
                "work-revert",
            ),
            None => {
                let basis = item.rollback_bytes.as_deref().ok_or_else(|| {
                    format!(
                        "internal error: delete revert of `{}` without live bytes",
                        item.path
                    )
                });
                let st_dir = item
                    .stage_base
                    .as_deref()
                    .map(|s| format!("{s}.rev.d"))
                    .unwrap_or_default();
                match basis {
                    Ok(b) => delete_live_staged(
                        &live_root,
                        &item.path,
                        &st_dir,
                        rev_owner,
                        b,
                        item.rollback_mode,
                    )
                    .map_err(|de| {
                        del_stage_after_acquire = matches!(de, DeleteStageError::AfterAcquire(_));
                        de.into_msg()
                    }),
                    Err(e) => Err(e),
                }
            }
        };
        if let Err(err) = res {
            let mut rb_errs: Vec<String> = Vec::new();
            // Reconcile current failed step ONLY if delete_live_staged moved/acquired stage ownership (`F14-8`).
            if item.restore_bytes.is_none() && del_stage_after_acquire {
                let rev_stage = item.stage_base.as_deref().map(|s| format!("{s}.rev.d"));
                if let Err(e) = recover_staged_delete_if_matching(
                    &live_root,
                    &item.path,
                    rev_stage.as_deref(),
                    rev_owner,
                    &item.rollback_fp,
                    true,
                    false,
                ) {
                    rb_errs.push(format!("{}: {e}", item.path));
                }
            }
            for &done_idx in reverted_indices.iter().rev() {
                let prev = &plan[done_idx];
                let rb = match &prev.rollback_bytes {
                    Some(b) => publish_live_exchange(
                        &live_root,
                        &prev.path,
                        b,
                        prev.rollback_mode,
                        prev.restore_bytes.as_deref(),
                        prev.restore_mode,
                        "work-revert-rollback",
                    ),
                    None => {
                        let rb_b = prev.restore_bytes.as_deref().unwrap_or(&[]);
                        let revrb_stage = prev
                            .stage_base
                            .as_deref()
                            .map(|s| format!("{s}.revrb.d"))
                            .unwrap_or_default();
                        delete_live_staged(
                            &live_root,
                            &prev.path,
                            &revrb_stage,
                            rev_owner,
                            rb_b,
                            prev.restore_mode,
                        )
                        .map_err(|de| de.into_msg())
                    }
                };
                if let Err(e) = rb {
                    rb_errs.push(format!("{}: {e}", prev.path));
                }
            }
            // Verify complete rollback state across current step and every already-reverted step (`F12-13`).
            for &done_idx in reverted_indices.iter().chain(std::iter::once(&idx)) {
                let check_item = &plan[done_idx];
                let cur_fp = raw_file_fingerprint(&live_root, repo_root, &check_item.path)
                    .unwrap_or_else(|_| "<err>".into());
                if cur_fp != check_item.rollback_fp {
                    rb_errs.push(format!(
                        "{} post-rollback mismatch (expected {}, found {cur_fp})",
                        check_item.path, check_item.rollback_fp
                    ));
                }
            }
            return if rb_errs.is_empty() {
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

    for entry in &auth_plan.entries {
        let (actual_h, actual_fp) = match read_bytes_and_mode_under_root(&live_root, &entry.path)? {
            None => ("<absent>".to_string(), "<absent>".to_string()),
            Some((b, m)) => (
                hash_bytes_for_path(repo_root, &entry.path, &b)?,
                format_raw_fingerprint(&b, m),
            ),
        };
        if actual_h != entry.pre_live_hash || actual_fp != entry.pre_live_fp {
            return Err(format!(
                "--revert post-restore mismatch on `{}` (expected {}, found {})",
                entry.path, entry.pre_live_fp, actual_fp
            ));
        }
    }

    update_trusted_tx_phase_and_lifecycle(
        repo_root,
        collab_root,
        expected_task,
        expected_run_id,
        &trusted.generation,
        "reverted",
        Some("reverted"),
    )?;
    write_journal_under_root(&rec_root, &plan_in_phase(auth_plan, "reverted"))?;

    rec.apply_state = "reverted".to_string();
    if let Some(arena) = rec.arena.as_mut() {
        arena.apply_state = "reverted".to_string();
        arena.revert_count = arena.revert_count.saturating_add(1);
        arena.survived_to_finish = Some(false);
        arena.survival_ratio = Some(0.0);
    }
    write_own_record_in(rec_root.dir(), rec_root.path(), &rec, &trusted.generation)?;

    remove_carried_worktree_if_there(repo_root, &trusted)
        .map_err(|why| format!("work run {expected_run_id} IS reverted, but {why}"))?;
    mark_trusted_run_cleanup_complete(
        repo_root,
        collab_root,
        expected_task,
        expected_run_id,
        &trusted.generation,
    )?;
    Ok(rec)
}

/// Discard a run only the trusted ledger knows (`F25-12`): remove its verified worktree, and leave a
/// complete terminal `run.json` in place of the missing or unfinished one. The ledger's
/// `cleanup_complete` comes last, so an interruption anywhere is finished by the same command. A
/// `run.json` of another run (`foreign`, in words) is left as it is and named.
fn discard_trusted_only(
    repo_root: &Path,
    collab_root: &Path,
    rec_root: &Root,
    trusted: &TrustedRunRecord,
    rec_opt: Option<RunRecord>,
    foreign: Option<&str>,
    reason: &str,
) -> Result<RunRecord, String> {
    if !trusted.worktree_path.is_empty() {
        safely_cleanup_verified_worktree(repo_root, trusted, Path::new(&trusted.worktree_path))?;
    }
    if trusted.lifecycle != "discarded" {
        update_trusted_tx_phase_and_lifecycle(
            repo_root,
            collab_root,
            &trusted.task,
            &trusted.run_id,
            &trusted.generation,
            "none",
            Some("discarded"),
        )?;
    }
    let mut synth = rec_opt.unwrap_or_default();
    if synth.status.is_empty() || matches!(synth.status.as_str(), "running" | "starting") {
        // What the ledger knows of the end stays known (F06-3): a death or a red check is not turned
        // into a launch that never was.
        synth.status = match trusted.outcome.as_str() {
            end @ ("done" | "died" | "timeout" | "exhausted" | "artifact_error"
            | "check_failed") => end.to_string(),
            "quota" | "waiting_quota" => "quota".to_string(),
            _ => "refused".to_string(),
        };
    }
    synth.tampered |= trusted.tampered;
    if !trusted.tampered_paths.is_empty() {
        synth.tampered_paths = trusted.tampered_paths.clone();
    }
    synth.own_changes = trusted.own_changes.clone();
    if trusted.coordinator_mark.is_some() {
        synth.coordinator_mark = trusted.coordinator_mark.clone();
    }
    if synth.error.is_empty() {
        synth.error = "discarded from the coordinator's trusted ledger entry: its run.json was missing or unfinished".to_string();
    }
    synth.id = trusted.run_id.clone();
    synth.task = trusted.task.clone();
    if synth.seq == 0 {
        let digits = trusted.run_id.split('-').next().unwrap_or_default();
        synth.seq = digits.parse().unwrap_or(0);
    }
    if synth.engine.is_empty() {
        synth.engine = trusted.engine.clone();
        synth.provider = trusted.provider.clone();
        synth.model = trusted.model.clone();
    }
    // the end the ledger knows: a run that ended long ago does not become a new one
    if !trusted.ended.is_empty() {
        synth.ended.get_or_insert_with(|| trusted.ended.clone());
    }
    synth.ended.get_or_insert_with(super::iso_now);
    if synth.check.is_none() {
        synth.check = trusted.check.clone();
    }
    synth.pid = None;
    synth.isolated = true;
    synth.generation = trusted.generation.clone();
    synth.worktree_path = trusted.worktree_path.clone();
    synth.base_head = trusted.base_head.clone();
    synth.scope = trusted.scope.clone();
    synth.check_cmd = trusted.check_cmd.clone();
    synth.baseline_red = trusted.baseline_red;
    if !trusted.started.is_empty() {
        synth.started = trusted.started.clone();
    }
    synth.apply_state = "discarded".to_string();
    mark_arena_discarded(&mut synth, reason);
    if let Some(arena) = synth.arena.as_mut() {
        if arena.task_kind.is_empty() {
            arena.task_kind = trusted.task_kind.clone();
        }
        arena.check_passed = arena.check_passed.or(trusted.check_passed);
    }
    match foreign {
        None => write_own_record_in(rec_root.dir(), rec_root.path(), &synth, &trusted.generation)?,
        Some(why) => say_foreign_left(&trusted.run_id, why),
    }
    contain::race_point("work-discard-before-cleanup-complete");
    mark_trusted_run_cleanup_complete(
        repo_root,
        collab_root,
        &trusted.task,
        &trusted.run_id,
        &trusted.generation,
    )?;
    Ok(synth)
}

/// The ledger is closed for a run whose public record is not its own.
fn say_foreign_left(run_id: &str, foreign: &str) {
    eprintln!(
        "{}: {foreign}; it was left as it is, only the ledger says what became of work run {run_id}",
        super::TOOL
    );
}

/// Note the discard and its reason in the arena part of the record. A run that ended without one (a
/// usage limit, a reconciled launch) gets one here: without it the reason was lost, and a run the
/// operator discarded for a reason of their own still counted against the worker.
fn mark_arena_discarded(rec: &mut RunRecord, reason: &str) {
    let isolated = rec.isolated;
    let task_kind = rec.task_kind.clone();
    let arena = rec
        .arena
        .get_or_insert_with(|| super::record::WorkArenaRecord {
            isolated,
            schema_version: 1,
            ..Default::default()
        });
    if arena.task_kind.is_empty() {
        arena.task_kind = task_kind;
    }
    arena.apply_state = "discarded".to_string();
    arena.discard_reason = reason.to_string();
}

/// What to do with a run whose live tree changed while it ran: the same words at the end of the run
/// and where `--apply` refuses it. It is the way by hand, which stays open whether or not the changes
/// can be confirmed with `--own-changes` ([`own_changes::tampered_refusal`]).
pub(crate) const TAMPERED_ADVICE: &str = "look at the named paths, C3 does not restore them. If the worker changed them, use --discard --discard-reason tampered. If those changes are your own (an edit, a commit or a fetch in this repository while the worker ran), the work is not lost: take it over by hand from the run's worktree (named by --status, kept until the discard; `patch.diff` is a redacted copy for reading), then discard the run with --discard-reason operator, which does not count against the worker";

/// The private storage goes with a discarded run: copy what a worker had left in it into the record
/// (`F27-10`). Called when nothing refuses the discard any more (`F29-1`) and before anything is
/// removed; output that cannot be copied stops the discard there (`F30-8`).
fn keep_output_before_discard(
    repo_root: &Path,
    trusted: &TrustedRunRecord,
    rec_root: &Root,
) -> Result<(), String> {
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    runtime::keep_leftover_captures(&ledger_path, trusted, rec_root)
        .map_err(|why| format!("work run {} is not discarded: {why}", trusted.run_id))
}

/// Everything that can refuse the discard of `trusted` later and can be asked without changing anything:
/// its worktree is the run's own, and the worker's output can be read. What goes with the worktree although
/// nobody was told of it is named.
fn discard_would_succeed(repo_root: &Path, trusted: &TrustedRunRecord) -> Result<(), String> {
    let wt_path = Path::new(&trusted.worktree_path);
    let mut held = Vec::new();
    if !trusted.worktree_path.is_empty() && wt_path.symlink_metadata().is_ok() {
        let worktree = validate_worker_worktree_dir_for_run(repo_root, trusted, wt_path)?;
        held = unseen::held_back(&worktree.root, trusted)
            .unwrap_or_else(|why| vec![format!("it could not be compared: {why}")]);
    }
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    runtime::leftover_captures(&ledger_path, trusted)
        .map(|_| ())
        .map_err(|why| format!("work run {} is not discarded: {why}", trusted.run_id))?;
    if !held.is_empty() {
        eprintln!(
            "{}: the discard of work run {} also throws away what git does not report in its worktree ({})",
            super::TOOL,
            trusted.run_id,
            held.join("; ")
        );
    }
    Ok(())
}

/// Discard an unapplied isolated work run, remove its verified retained worktree, and record reason.
pub fn discard_run(
    repo_root: &Path,
    collab_root: &Path,
    expected_task: &str,
    expected_run_id: &str,
    reason: &str,
) -> Result<RunRecord, String> {
    if !DISCARD_REASONS.contains(&reason) {
        return Err(format!(
            "invalid --discard-reason '{reason}'; valid reasons: {}",
            DISCARD_REASONS.join(", ")
        ));
    }
    let _repo_lock = repo_mutation_lock(repo_root)?;
    let work_root_handle = open_contained_work_root(repo_root, collab_root, expected_task)?;
    let _lock = admission_lock_in(&work_root_handle)?;
    let mut trusted = load_trusted_run(repo_root, collab_root, expected_task, expected_run_id)?;
    // (`F27-3`) Before anything else, for EVERY branch below, and from the ledger alone: the public
    // `run.json` may say that nobody works on the run while its coordinator does.
    let (_, ledger_path) = repo_ledger_paths(repo_root)?;
    if let Some(why) = live_coordinator(&ledger_path, &trusted) {
        return Err(format!(
            "work run {expected_run_id} is not discarded: {why}; wait for it or stop it first"
        ));
    }
    // (own-changes) a confirmation's check that was cut off left its lock file; nobody holds it
    own_changes::forget_check_lock(repo_root, &trusted);
    // (`F25-12`) The ledger knows the run, so its record directory is C3's to make again when it is
    // gone: the terminal record is written into it.
    let rec_root = work_root_handle
        .open_child_root(Path::new(expected_run_id), true)
        .map_err(|e| format!("refusing unsafe work record `{expected_run_id}`: {}", e.why))?;
    if let Some(cpid) = live_child(&trusted) {
        return Err(format!(
            "work run {expected_run_id} still has a live trusted worker child (pid {cpid}); wait or terminate it before --discard"
        ));
    }
    if launch_is_uncertain(&trusted) {
        return Err(format!(
            "work run {expected_run_id} is in uncertain '{}' state (child liveness unverified); not discarded: {}",
            trusted.outcome,
            uncertain_launch_advice(expected_task, expected_run_id)
        ));
    }
    if !trusted.isolated {
        return Err(format!(
            "work run {expected_run_id} was not started with --isolate"
        ));
    }
    // Trusted-only reconciliation: the launch failed (or its coordinator died) before the public
    // `run.json` had the run's generation and isolation, or `run.json` is gone (`F23-13`, `F25-12`).
    // The coordinator's row alone says what there is to remove.
    // (a record that names another task or id was put there by hand: refused here)
    let rec_opt = read_record_for_root(&rec_root, expected_task, expected_run_id)?;
    let foreign = foreign_record_in(
        &rec_root,
        expected_task,
        expected_run_id,
        &trusted.generation,
    )?;
    let rec_opt = rec_opt.filter(|_| foreign.is_none());
    let never_published = rec_opt
        .as_ref()
        .is_none_or(|r| r.generation.is_empty() || !r.isolated);
    let retired_unfinished = trusted.lifecycle == "discarded" && !trusted.cleanup_complete;
    let active_unpublished = trusted.lifecycle == "active"
        && trusted.tx_plan.is_none()
        && (foreign.is_some() || read_journal_under_root(&rec_root)?.is_none());
    if never_published && (retired_unfinished || active_unpublished) {
        discard_would_succeed(repo_root, &trusted)?;
        keep_output_before_discard(repo_root, &trusted, &rec_root)?;
        return discard_trusted_only(
            repo_root,
            collab_root,
            &rec_root,
            &trusted,
            rec_opt,
            foreign.as_deref(),
            reason,
        );
    }
    let mut rec = rec_opt.ok_or_else(|| {
        foreign.unwrap_or_else(|| format!("no work record in {}", rec_root.path().display()))
    })?;
    verify_rec_matches_trusted(&rec, &trusted, expected_task, expected_run_id, "--discard")?;
    if other_live_runs_in(&work_root_handle, None)?
        .iter()
        .any(|r| r.id == rec.id)
    {
        return Err(format!(
            "work run {} is still live; wait for it first",
            rec.id
        ));
    }
    let wt_exists_now = !trusted.worktree_path.is_empty()
        && Path::new(&trusted.worktree_path).symlink_metadata().is_ok();
    let pending_discard_reconcile = (trusted.lifecycle == "discarded"
        || rec.apply_state == "discarded")
        && (!trusted.cleanup_complete
            || rec.apply_state != "discarded"
            || trusted.lifecycle != "discarded"
            || wt_exists_now);
    if pending_discard_reconcile {
        if let Some(plan) = trusted.tx_plan.as_ref() {
            if matches!(plan.phase.as_str(), "applying" | "applied" | "reverting") {
                return Err(format!(
                    "work run {} has active coordinator tx plan in phase '{}'; run --revert --id {} before discarding",
                    rec.id, plan.phase, rec.id
                ));
            }
        }
        discard_would_succeed(repo_root, &trusted)?;
        keep_output_before_discard(repo_root, &trusted, &rec_root)?;
        if !trusted.worktree_path.is_empty() {
            safely_cleanup_verified_worktree(
                repo_root,
                &trusted,
                Path::new(&trusted.worktree_path),
            )?;
        }
        if trusted.lifecycle != "discarded" {
            update_trusted_tx_phase_and_lifecycle(
                repo_root,
                collab_root,
                expected_task,
                expected_run_id,
                &trusted.generation,
                trusted
                    .tx_plan
                    .as_ref()
                    .map(|p| p.phase.as_str())
                    .unwrap_or("none"),
                Some("discarded"),
            )?;
        }
        if rec.apply_state != "discarded" {
            rec.apply_state = "discarded".to_string();
            mark_arena_discarded(&mut rec, reason);
            write_own_record_in(rec_root.dir(), rec_root.path(), &rec, &trusted.generation)?;
        }
        contain::race_point("work-discard-before-cleanup-complete");
        if !trusted.cleanup_complete {
            mark_trusted_run_cleanup_complete(
                repo_root,
                collab_root,
                expected_task,
                expected_run_id,
                &trusted.generation,
            )?;
        }
        return Ok(rec);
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
    if matches!(
        trusted.lifecycle.as_str(),
        "applied" | "reverted" | "discarded"
    ) {
        return Err(format!(
            "work run {} has coordinator lifecycle '{}'; nothing to discard",
            rec.id, trusted.lifecycle
        ));
    }
    let mut journal_opt = read_journal_under_root(&rec_root)?;
    // before an apply plan is cancelled or anything is copied
    discard_would_succeed(repo_root, &trusted)?;
    if let Some(plan) = trusted.tx_plan.as_ref() {
        let can_cancel_unstarted = (plan.phase == "preparing" && journal_opt.is_none())
            || (matches!(plan.phase.as_str(), "prepared" | "cancelling")
                && journal_opt.as_ref().is_none_or(|j| j.state == "applying"));
        if can_cancel_unstarted {
            let live_root =
                Root::open(repo_root).map_err(|e| format!("repo root {}", e.words()))?;
            cancel_unstarted_tx(
                repo_root,
                collab_root,
                &live_root,
                &rec_root,
                plan,
                journal_opt.as_ref(),
            )?;
            trusted.tx_plan = None;
            journal_opt = None;
        } else if matches!(plan.phase.as_str(), "applying" | "applied" | "reverting") {
            return Err(format!(
                "work run {} has active coordinator tx plan in phase '{}'; run --revert --id {} before discarding",
                rec.id, plan.phase, rec.id
            ));
        }
    }
    if let Some(j) = journal_opt {
        validate_journal_against_plan(
            &j,
            trusted.tx_plan.as_ref(),
            expected_task,
            expected_run_id,
            &trusted.generation,
            &trusted.base_head,
        )?;
        if matches!(j.state.as_str(), "applying" | "applied" | "reverting") {
            return Err(format!(
                "work run {} has apply journal in state '{}'; run --revert --id {} before discarding",
                rec.id, j.state, rec.id
            ));
        }
    }
    keep_output_before_discard(repo_root, &trusted, &rec_root)?;
    if !trusted.worktree_path.is_empty() {
        safely_cleanup_verified_worktree(repo_root, &trusted, Path::new(&trusted.worktree_path))?;
    }
    update_trusted_tx_phase_and_lifecycle(
        repo_root,
        collab_root,
        expected_task,
        expected_run_id,
        &trusted.generation,
        trusted
            .tx_plan
            .as_ref()
            .map(|p| p.phase.as_str())
            .unwrap_or("none"),
        Some("discarded"),
    )?;
    rec.apply_state = "discarded".to_string();
    mark_arena_discarded(&mut rec, reason);
    write_own_record_in(rec_root.dir(), rec_root.path(), &rec, &trusted.generation)?;
    contain::race_point("work-discard-before-cleanup-complete");
    mark_trusted_run_cleanup_complete(
        repo_root,
        collab_root,
        expected_task,
        expected_run_id,
        &trusted.generation,
    )?;
    Ok(rec)
}

#[cfg(test)]
mod tests_own;
#[cfg(test)]
mod tests_r10;
#[cfg(test)]
mod tests_r11;
#[cfg(test)]
mod tests_r12;
#[cfg(test)]
mod tests_r13;
#[cfg(test)]
mod tests_r14;

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory as C3 makes it for itself (`F27-4`): on Unix `0o700`, and so is the
    /// `.apply-backup` it lies in.
    pub(super) fn mkdir_private(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let only_me = || std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(dir, only_me()).unwrap();
            let parent = dir.parent().unwrap();
            if parent.ends_with(BACKUP_DIR_NAME) {
                std::fs::set_permissions(parent, only_me()).unwrap();
            }
        }
    }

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
    fn a_discard_reason_is_kept_for_a_run_without_an_arena_part() {
        let mut rec = RunRecord {
            isolated: true,
            tampered: true,
            ..Default::default()
        };
        mark_arena_discarded(&mut rec, "operator");
        let arena = rec.arena.as_ref().unwrap();
        assert_eq!(arena.discard_reason, "operator");
        assert_eq!(arena.apply_state, "discarded");
        assert!(arena.isolated);
    }

    #[test]
    fn discard_reason_validation_enforces_closed_list() {
        let tmp = std::env::temp_dir().join(format!(
            "c3-iso-discard-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let err = discard_run(&tmp, &tmp, "t", "01-r", "bogus").unwrap_err();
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
            delete_stage_name: None,
        };
        let plan = TrustedTxPlan {
            collab_id: "repo:.collab".into(),
            task: "t".into(),
            run_id: "01-r".into(),
            generation: "g1".into(),
            base_head: "abc".into(),
            phase: "applied".into(),
            entries: vec![TrustedTxEntry {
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
                delete_stage_name: None,
            }],
            ..Default::default()
        };
        let mut legacy = ApplyJournal {
            version: 1,
            task: "t".into(),
            run_id: "01-r".into(),
            generation: "g1".into(),
            state: "applying".into(),
            base_head: "abc".into(),
            entries: vec![valid_entry.clone()],
        };
        assert!(
            validate_journal_against_plan(&legacy, Some(&plan), "t", "01-r", "g1", "abc").is_err()
        );

        legacy.version = JOURNAL_VERSION;
        // (`F25-18`) `applying` is published before anything is applied: a state after the apply in
        // it was not written by C3, even when it is the one the plan has
        assert!(
            validate_journal_against_plan(&legacy, Some(&plan), "t", "01-r", "g1", "abc")
                .unwrap_err()
                .contains("state after the apply")
        );
        legacy.entries[0].post_live_hash.clear();
        legacy.entries[0].post_live_fp.clear();
        assert!(
            validate_journal_against_plan(&legacy, Some(&plan), "t", "01-r", "g1", "abc").is_ok()
        );
        assert!(validate_journal_against_plan(&legacy, None, "t", "01-r", "g1", "abc").is_err());

        // Incompatible plan/journal pair ("applied" plan vs "reverting" journal) must fail (`F12-10`)
        let mut tampered_rev = legacy.clone();
        tampered_rev.state = "reverting".into();
        assert!(validate_journal_against_plan(
            &tampered_rev,
            Some(&plan),
            "t",
            "01-r",
            "g1",
            "abc"
        )
        .is_err());

        // Realistic crash pair ("reverted" plan vs "reverting" journal) must validate (`F12-8`)
        let mut reverted_plan = plan.clone();
        reverted_plan.phase = "reverted".into();
        assert!(validate_journal_against_plan(
            &tampered_rev,
            Some(&reverted_plan),
            "t",
            "01-r",
            "g1",
            "abc"
        )
        .is_ok());

        let mut no_fp = legacy.clone();
        no_fp.entries[0].intended_post_fp.clear();
        assert!(
            validate_journal_against_plan(&no_fp, Some(&plan), "t", "01-r", "g1", "abc").is_err()
        );

        let mut no_sum = legacy;
        no_sum.entries[0].backup_sha256.clear();
        assert!(
            validate_journal_against_plan(&no_sum, Some(&plan), "t", "01-r", "g1", "abc").is_err()
        );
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
            None,
            "test-exch",
        )
        .unwrap_err();
        assert!(err.contains("concurrent"), "{err}");
        assert_eq!(
            std::fs::read(tmp.join("f.txt")).unwrap(),
            b"competing-edit\n"
        );

        // 2. Delete with stale expected basis preserves competing contents
        let owner = ("t", "01-r", "g1");
        let err_del = delete_live_staged(
            &root,
            "f.txt",
            ".c3-del-test.fwd.d",
            owner,
            b"old-basis\n",
            None,
        )
        .unwrap_err()
        .into_msg();
        assert!(err_del.contains("concurrent"), "{err_del}");
        assert_eq!(
            std::fs::read(tmp.join("f.txt")).unwrap(),
            b"competing-edit\n"
        );
        assert!(!tmp.join(".c3-del-test.fwd.d").exists());

        // 2b. Pre-existing file at staging dir name refuses atomically without overwriting (`F12-12`)
        std::fs::write(tmp.join(".c3-del-taken.fwd.d"), b"unrelated-sentinel\n").unwrap();
        let err_taken = delete_live_staged(
            &root,
            "f.txt",
            ".c3-del-taken.fwd.d",
            owner,
            b"competing-edit\n",
            None,
        )
        .unwrap_err()
        .into_msg();
        assert!(err_taken.contains("reserve delete staging"), "{err_taken}");
        assert_eq!(
            std::fs::read(tmp.join(".c3-del-taken.fwd.d")).unwrap(),
            b"unrelated-sentinel\n"
        );
        assert_eq!(
            std::fs::read(tmp.join("f.txt")).unwrap(),
            b"competing-edit\n"
        );

        // 3. Delete with matching basis removes cleanly and leaves no stage dir
        delete_live_staged(
            &root,
            "f.txt",
            ".c3-del-ok.fwd.d",
            owner,
            b"competing-edit\n",
            None,
        )
        .unwrap();
        assert!(!tmp.join("f.txt").exists());
        assert!(!tmp.join(".c3-del-ok.fwd.d").exists());

        // 4. Creating when an empty file already exists refuses without overwriting
        std::fs::write(tmp.join("new.txt"), b"").unwrap();
        let err_new = publish_live_exchange(
            &root,
            "new.txt",
            b"worker\n",
            None,
            None,
            None,
            "test-exch-new",
        )
        .unwrap_err();
        assert!(
            err_new.contains("already")
                || err_new.contains("concurrent")
                || err_new.contains("exchanged")
                || err_new.contains("exists"),
            "{err_new}"
        );
        assert!(std::fs::read(tmp.join("new.txt")).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn legacy_array_work_ledger_migrates_and_preserves_entries() {
        let tmp =
            std::env::temp_dir().join(format!("c3-iso-leg-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let p = tmp.join("ledger.json");
        let legacy = serde_json::json!([{
            "run_id": "01-r",
            "task": "t0",
            "applied_at": "2026-12-01T00:00:00Z",
            "base_head": "abc",
            "entries": [["a.txt", "h1", "sha256:1:mode:0644"]]
        }]);
        std::fs::write(&p, legacy.to_string()).unwrap();
        let loaded = read_trusted_ledger(&p).unwrap();
        assert_eq!(loaded.version, LEDGER_VERSION);
        assert_eq!(loaded.applies.len(), 1);
        assert_eq!(loaded.applies[0].task, "t0");
        assert_eq!(loaded.applies[0].entries[0].0, "a.txt");

        // Unsupported object ledger versions (v1 or > LEDGER_VERSION) are refused (`F12-16`)
        let bad_ver = serde_json::json!({"version": 1, "runs": [], "applies": []});
        std::fs::write(&p, bad_ver.to_string()).unwrap();
        assert!(read_trusted_ledger(&p).is_err());

        // Unbound empty collab_id row in object ledger never matches across collab roots (`F12-16`)
        let repo_dir = tmp.join("repo");
        std::fs::create_dir_all(&repo_dir).unwrap();
        let unbound = serde_json::json!({
            "version": 2,
            "runs": [{
                "collab_id": "",
                "task": "t0",
                "run_id": "01-r",
                "generation": "g1",
                "isolated": true,
                "base_head": "abc",
                "worktree_path": "",
                "worktree_git_admin": "",
                "outcome": "quota",
                "lifecycle": "active"
            }],
            "applies": []
        });
        std::fs::write(&p, unbound.to_string()).unwrap();
        let l2 = read_trusted_ledger(&p).unwrap();
        let cid_a = collab_identity(&repo_dir, &repo_dir.join(".collab"));
        assert!(!l2.runs.iter().any(|r| {
            !r.collab_id.is_empty() && r.collab_id == cid_a && r.task == "t0" && r.run_id == "01-r"
        }));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn r6_tx_cancelling_phase_temps_and_verified_backup_unlink() {
        let tmp =
            std::env::temp_dir().join(format!("c3-iso-r6cancel-{}", uuid::Uuid::new_v4().simple()));
        let repo = tmp.join("repo");
        let collab = repo.join(".collab");
        let rec_dir = collab.join("t_c").join("work").join("01-r6c");
        let codex_home = tmp.join("codexhome");
        std::fs::create_dir_all(&rec_dir).unwrap();
        std::fs::create_dir_all(&codex_home).unwrap();
        let _ch = c3_core::test_hooks::set_thread_hook(
            "CODEX_CONSULT_TEST_CODEX_HOME",
            &codex_home.to_string_lossy(),
        );
        assert!(std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success());
        let cid = collab_identity(&repo, &collab);
        let gen = "a1b2c3d4e5f60000".to_string();
        let live_bytes = b"live-v1\n";
        std::fs::write(repo.join("f.txt"), live_bytes).unwrap();
        let live_root = Root::open(&repo).unwrap();
        let (lb, lm) = read_bytes_and_mode_under_root(&live_root, "f.txt")
            .unwrap()
            .unwrap();
        let live_h = hash_bytes_for_path(&repo, "f.txt", &lb).unwrap();
        let live_fp = format_raw_fingerprint(&lb, lm);
        let bkp_sha = c3_core::sha256_hex(&lb);

        let entry = TrustedTxEntry {
            path: "f.txt".into(),
            kind: "modified".into(),
            pre_live_hash: live_h.clone(),
            pre_live_fp: live_fp.clone(),
            intended_post_hash: live_h.clone(),
            intended_post_fp: live_fp.clone(),
            post_live_hash: String::new(),
            post_live_fp: String::new(),
            backup_rel: Some("pre/0.bin".into()),
            backup_sha256: bkp_sha,
            pre_mode: lm,
            post_mode: lm,
            delete_stage_name: None,
        };
        let mut plan = TrustedTxPlan {
            collab_id: cid.clone(),
            task: "t_c".into(),
            run_id: "01-r6c".into(),
            generation: gen.clone(),
            tmp_nonce: "r6nonce1".into(),
            base_head: "head1".into(),
            phase: "prepared".into(),
            entries: vec![entry],
        };
        register_trusted_run(
            &repo,
            TrustedRunRecord {
                collab_id: cid,
                task: "t_c".into(),
                run_id: "01-r6c".into(),
                generation: gen.clone(),
                isolated: true,
                base_head: "head1".into(),
                outcome: "done".into(),
                apply_eligible: true,
                lifecycle: "active".into(),
                tx_plan: Some(plan.clone()),
                ..Default::default()
            },
        )
        .unwrap();

        let bkp_pre = rec_dir.join(".apply-backup").join("pre");
        mkdir_private(&bkp_pre);
        std::fs::write(bkp_pre.join("0.bin"), live_bytes).unwrap();
        let j = ApplyJournal {
            version: JOURNAL_VERSION,
            task: "t_c".into(),
            run_id: "01-r6c".into(),
            generation: gen.clone(),
            state: "applying".into(),
            base_head: "head1".into(),
            entries: vec![ApplyEntry {
                path: "f.txt".into(),
                kind: "modified".into(),
                pre_live_hash: live_h.clone(),
                pre_live_fp: live_fp.clone(),
                intended_post_hash: live_h,
                intended_post_fp: live_fp,
                backup_rel: Some("pre/0.bin".into()),
                backup_sha256: c3_core::sha256_hex(live_bytes),
                post_live_hash: String::new(),
                post_live_fp: String::new(),
                pre_mode: lm,
                post_mode: lm,
                delete_stage_name: None,
            }],
        };
        std::fs::write(
            rec_dir.join(".apply-backup").join("journal.json"),
            serde_json::to_vec(&j).unwrap(),
        )
        .unwrap();

        let rec_root = Root::open(&rec_dir).unwrap();

        // 1. Concurrent replacement of backup between verify and unlink fails closed (`F17-12`):
        {
            let hook_spec = format!(
                "work-backup-before-unlink|replace:{}|tampered",
                bkp_pre.join("0.bin").display()
            );
            let _g = c3_core::test_hooks::set_thread_hook(crate::contain::RACE_HOOK, &hook_spec);
            let err = cancel_unstarted_tx(&repo, &collab, &live_root, &rec_root, &plan, Some(&j))
                .unwrap_err();
            assert!(err.contains("concurrent replacement"), "{err}");
        }
        assert_eq!(std::fs::read(bkp_pre.join("0.bin")).unwrap(), b"tampered");
        // Plan durably transitioned to `"cancelling"` BEFORE unlink (`F17-5`):
        let mid_trusted = load_trusted_run(&repo, &collab, "t_c", "01-r6c").unwrap();
        let mid_plan = mid_trusted.tx_plan.as_ref().unwrap();
        assert_eq!(mid_plan.phase, "cancelling");

        // Restore genuine backup, leave authenticated partial tx-nonce temp artifacts alongside
        // partial deletion (journal already deleted), and verify foreign temp bytes AND unrecognized
        // files are BOTH rejected and preserved (`F17-5`, `F17-13`, `F19-9`).
        std::fs::write(bkp_pre.join("0.bin"), live_bytes).unwrap();
        std::fs::remove_file(rec_dir.join(".apply-backup").join("journal.json")).unwrap();
        let sfx = tx_tmp_suffix_for_plan(Some(mid_plan), &gen);
        let j_bytes = serde_json::to_vec_pretty(&j).unwrap();
        std::fs::write(bkp_pre.join(format!("0.bin{sfx}")), &live_bytes[..4]).unwrap();
        std::fs::write(
            rec_dir
                .join(".apply-backup")
                .join(format!("journal.json{sfx}")),
            b"FOREIGN-SENTINEL",
        )
        .unwrap();
        let ferr_foreign =
            cancel_unstarted_tx(&repo, &collab, &live_root, &rec_root, mid_plan, None).unwrap_err();
        assert!(ferr_foreign.contains("unauthenticated"), "{ferr_foreign}");
        assert_eq!(
            std::fs::read(
                rec_dir
                    .join(".apply-backup")
                    .join(format!("journal.json{sfx}"))
            )
            .unwrap(),
            b"FOREIGN-SENTINEL"
        );
        std::fs::write(
            rec_dir
                .join(".apply-backup")
                .join(format!("journal.json{sfx}")),
            &j_bytes[..16],
        )
        .unwrap();
        std::fs::write(bkp_pre.join("unrelated.bin"), b"keep-me").unwrap();
        let f_err =
            cancel_unstarted_tx(&repo, &collab, &live_root, &rec_root, mid_plan, None).unwrap_err();
        assert!(f_err.contains("unrecognized"), "{f_err}");
        assert_eq!(
            std::fs::read(bkp_pre.join("unrelated.bin")).unwrap(),
            b"keep-me"
        );

        // Removing only foreign file lets retry in `"cancelling"` cleanly finish partial backup + tx temps:
        std::fs::remove_file(bkp_pre.join("unrelated.bin")).unwrap();
        cancel_unstarted_tx(&repo, &collab, &live_root, &rec_root, mid_plan, None).unwrap();
        assert!(!rec_dir.join(".apply-backup").exists());
        let cleared = load_trusted_run(&repo, &collab, "t_c", "01-r6c").unwrap();
        assert!(cleared.tx_plan.is_none());

        plan.phase = "preparing".into();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn r6_stage_dir_never_unmarked_and_preserves_foreign_unmarked() {
        let tmp =
            std::env::temp_dir().join(format!("c3-iso-r6stage-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let root = Root::open(&tmp).unwrap();
        let stage_name = ".c3-del-r6.fwd.d";
        let owner_path = tmp.join(stage_name).join(STAGE_OWNER_FILE);
        let target = tmp.join("victim.txt");
        let victim_bytes = b"victim\n";
        std::fs::write(&target, victim_bytes).unwrap();
        let (vb, vm) = read_bytes_and_mode_under_root(&root, "victim.txt")
            .unwrap()
            .unwrap();
        let fp = format_raw_fingerprint(&vb, vm);

        let seen_after_pub = tmp.join("seen-after-pub.flag");
        let hook_spec = format!(
            "work-stage-after-publish|write:{}|{}",
            seen_after_pub.display(),
            "1"
        );
        {
            let _g = c3_core::test_hooks::set_thread_hook(crate::contain::RACE_HOOK, &hook_spec);
            delete_live_staged(
                &root,
                "victim.txt",
                stage_name,
                ("t_s", "01", "g1"),
                &vb,
                vm,
            )
            .unwrap();
        }
        assert!(seen_after_pub.exists());
        assert!(!tmp.join(stage_name).exists());
        assert!(!target.exists());
        let _ = owner_path;

        // Pre-existing unrelated unmarked stage dir is preserved untouched when live state is clean (`F17-7`):
        std::fs::write(&target, victim_bytes).unwrap();
        mkdir_private(&tmp.join(stage_name));
        std::fs::write(tmp.join(stage_name).join("unrelated.txt"), b"keep").unwrap();
        let res = recover_staged_delete_if_matching(
            &root,
            "victim.txt",
            Some(stage_name),
            ("t_s", "01", "g1"),
            &fp,
            true,
            false,
        )
        .unwrap();
        assert!(!res);
        assert_eq!(
            std::fs::read(tmp.join(stage_name).join("unrelated.txt")).unwrap(),
            b"keep"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn r6_ledger_eviction_waits_for_cleanup_complete() {
        let mut incomplete = TrustedRunRecord {
            collab_id: "c1".into(),
            task: "t1".into(),
            run_id: "01".into(),
            generation: "g1".into(),
            isolated: true,
            lifecycle: "reverted".into(),
            cleanup_complete: false,
            ..Default::default()
        };
        assert!(!is_terminal_evictable_run(&incomplete));
        incomplete.cleanup_complete = true;
        assert!(is_terminal_evictable_run(&incomplete));
    }

    #[test]
    fn r7_journal_temp_reconciliation_and_divergent_journal_swap() {
        let tmp =
            std::env::temp_dir().join(format!("c3-iso-r7jtmp-{}", uuid::Uuid::new_v4().simple()));
        let repo = tmp.join("repo");
        let collab = repo.join(".collab");
        let rec_dir = collab.join("t_j").join("work").join("01-r7j");
        let codex_home = tmp.join("codexhome");
        std::fs::create_dir_all(&rec_dir).unwrap();
        std::fs::create_dir_all(&codex_home).unwrap();
        let _ch = c3_core::test_hooks::set_thread_hook(
            "CODEX_CONSULT_TEST_CODEX_HOME",
            &codex_home.to_string_lossy(),
        );
        assert!(std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success());
        let cid = collab_identity(&repo, &collab);
        let gen = "b1c2d3e4f5000011".to_string();
        let live_bytes = b"r7-live\n";
        std::fs::write(repo.join("f.txt"), live_bytes).unwrap();
        let live_root = Root::open(&repo).unwrap();
        let (lb, lm) = read_bytes_and_mode_under_root(&live_root, "f.txt")
            .unwrap()
            .unwrap();
        let live_h = hash_bytes_for_path(&repo, "f.txt", &lb).unwrap();
        let live_fp = format_raw_fingerprint(&lb, lm);
        let bkp_sha = c3_core::sha256_hex(&lb);

        let entry = TrustedTxEntry {
            path: "f.txt".into(),
            kind: "modified".into(),
            pre_live_hash: live_h.clone(),
            pre_live_fp: live_fp.clone(),
            intended_post_hash: live_h.clone(),
            intended_post_fp: live_fp.clone(),
            post_live_hash: String::new(),
            post_live_fp: String::new(),
            backup_rel: Some("pre/0.bin".into()),
            backup_sha256: bkp_sha.clone(),
            pre_mode: lm,
            post_mode: lm,
            delete_stage_name: None,
        };
        let plan = TrustedTxPlan {
            collab_id: cid.clone(),
            task: "t_j".into(),
            run_id: "01-r7j".into(),
            generation: gen.clone(),
            tmp_nonce: "r7nonce01".into(),
            base_head: "head1".into(),
            phase: "prepared".into(),
            entries: vec![entry],
        };
        register_trusted_run(
            &repo,
            TrustedRunRecord {
                collab_id: cid,
                task: "t_j".into(),
                run_id: "01-r7j".into(),
                generation: gen.clone(),
                isolated: true,
                base_head: "head1".into(),
                outcome: "done".into(),
                apply_eligible: true,
                lifecycle: "active".into(),
                tx_plan: Some(plan.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        let rec_root = Root::open(&rec_dir).unwrap();
        let bkp_pre = rec_dir.join(".apply-backup").join("pre");
        mkdir_private(&bkp_pre);
        std::fs::write(bkp_pre.join("0.bin"), live_bytes).unwrap();
        let j = ApplyJournal {
            version: JOURNAL_VERSION,
            task: "t_j".into(),
            run_id: "01-r7j".into(),
            generation: gen.clone(),
            state: "applying".into(),
            base_head: "head1".into(),
            entries: vec![ApplyEntry {
                path: "f.txt".into(),
                kind: "modified".into(),
                pre_live_hash: live_h,
                pre_live_fp: live_fp,
                intended_post_hash: String::new(),
                intended_post_fp: String::new(),
                post_live_hash: String::new(),
                post_live_fp: String::new(),
                backup_rel: Some("pre/0.bin".into()),
                backup_sha256: bkp_sha,
                pre_mode: lm,
                post_mode: lm,
                delete_stage_name: None,
            }],
        };

        // 1. Pre-existing foreign file in `.apply-backup/` blocks `--apply` preflight (`F19-9`):
        let sfx = tx_tmp_suffix_for_plan(Some(&plan), &gen);
        let top_jtmp = rec_dir
            .join(".apply-backup")
            .join(format!("journal.json{sfx}"));
        std::fs::write(&top_jtmp, b"PREEXISTING-SENTINEL").unwrap();
        let pre_err = backup::ensure_clean_backup_storage_for_apply(&rec_root).unwrap_err();
        assert!(
            pre_err.contains("unexpected pre-existing entry"),
            "{pre_err}"
        );
        assert_eq!(std::fs::read(&top_jtmp).unwrap(), b"PREEXISTING-SENTINEL");

        // 2. Divergent same-identity journal swap at `work-cancel-after-phase` is refused & preserved (`F19-10`):
        std::fs::remove_file(&top_jtmp).unwrap();
        let mut full_j = j.clone();
        full_j.entries[0].intended_post_hash = plan.entries[0].intended_post_hash.clone();
        full_j.entries[0].intended_post_fp = plan.entries[0].intended_post_fp.clone();
        let j_path = rec_dir.join(".apply-backup").join("journal.json");
        std::fs::write(&j_path, serde_json::to_vec_pretty(&full_j).unwrap()).unwrap();
        let mut div_j = full_j.clone();
        div_j.state = "applied".into();
        let div_bytes = serde_json::to_string(&div_j).unwrap();
        let swap_hook = format!(
            "work-cancel-after-phase|replace:{}|{}",
            j_path.display(),
            div_bytes
        );
        {
            let _g = c3_core::test_hooks::set_thread_hook(crate::contain::RACE_HOOK, &swap_hook);
            let err =
                cancel_unstarted_tx(&repo, &collab, &live_root, &rec_root, &plan, Some(&full_j))
                    .unwrap_err();
            assert!(
                err.contains("concurrent replacement") || err.contains("diverges"),
                "{err}"
            );
        }
        assert_eq!(std::fs::read(&j_path).unwrap(), div_bytes.as_bytes());
        // Clean up the swapped file, recreate verified pre-backup removed during partial cancel, & reset phase to `prepared` for step 3:
        std::fs::remove_file(&j_path).unwrap();
        mkdir_private(&bkp_pre);
        std::fs::write(bkp_pre.join("0.bin"), live_bytes).unwrap();
        set_trusted_tx_plan(&repo, &collab, &plan).unwrap();

        // 3. Initial prepared journal temp (`F19-1`) + `write_journal_under_root` transition retry (`F19-1`):
        let j_prefix = serde_json::to_vec_pretty(&full_j).unwrap();
        std::fs::write(&top_jtmp, &j_prefix[..24]).unwrap();
        // `write_journal_under_root` reconciles stale valid prefix and succeeds cleanly:
        write_journal_under_root(&rec_root, &plan).unwrap();
        assert_eq!(
            read_journal_under_root(&rec_root).unwrap().as_ref(),
            Some(&full_j)
        );
        assert!(!top_jtmp.exists());

        // Restore `prepared` with ONLY stale `journal.json.c3tmp-*` (before final rename) -> `cancel_unstarted_tx` succeeds (`F19-1`):
        std::fs::remove_file(&j_path).unwrap();
        std::fs::write(&top_jtmp, &j_prefix[..24]).unwrap();
        cancel_unstarted_tx(&repo, &collab, &live_root, &rec_root, &plan, None).unwrap();
        assert!(!rec_dir.join(".apply-backup").exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn r7_stage_retirement_preserves_competing_and_recovers_retire() {
        let tmp =
            std::env::temp_dir().join(format!("c3-iso-r7ret-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let root = Root::open(&tmp).unwrap();
        let stage_name = ".c3-del-r7.fwd.d";
        let owner = ("t_r", "01", "g1");
        let victim = tmp.join("victim.txt");
        let v_bytes = b"v1\n";
        std::fs::write(&victim, v_bytes).unwrap();
        let (vb, vm) = read_bytes_and_mode_under_root(&root, "victim.txt")
            .unwrap()
            .unwrap();
        let fp = format_raw_fingerprint(&vb, vm);

        // 1. Simulate interrupted `.vdel-item` inside owned stage dir (Unix detach crash `F19-2`):
        let stage_dir_path = tmp.join(stage_name);
        mkdir_private(&stage_dir_path);
        let owner_txt = stage_owner_content(owner.0, owner.1, owner.2, "victim.txt");
        std::fs::write(stage_dir_path.join(STAGE_OWNER_FILE), owner_txt.as_bytes()).unwrap();
        std::fs::rename(&victim, stage_dir_path.join(".vdel-item")).unwrap();
        assert!(!victim.exists());
        let recovered = recover_staged_delete_if_matching(
            &root,
            "victim.txt",
            Some(stage_name),
            owner,
            &fp,
            true,
            false,
        )
        .unwrap();
        assert!(recovered);
        assert_eq!(std::fs::read(&victim).unwrap(), v_bytes);
        assert!(!stage_dir_path.exists());

        // 2. Simulate interrupted `{stage_name}.retire` dir with `.c3-owner.vdel` (`F19-4`):
        let retire_path = tmp.join(format!("{stage_name}.retire"));
        mkdir_private(&retire_path);
        std::fs::write(retire_path.join(".c3-owner.vdel"), owner_txt.as_bytes()).unwrap();
        let rec_ret = recover_staged_delete_if_matching(
            &root,
            "victim.txt",
            Some(stage_name),
            owner,
            &fp,
            true,
            false,
        )
        .unwrap();
        assert!(!rec_ret);
        assert!(!retire_path.exists());

        // 2b. Empty `{stage_name}.retire` after forward deletion with absent live leaf + verified
        //     backup reconciles cleanly so `--revert` can restore from backup (`F21-3`):
        std::fs::remove_file(&victim).unwrap();
        mkdir_private(&retire_path);
        let rec_empty = recover_staged_delete_if_matching(
            &root,
            "victim.txt",
            Some(stage_name),
            owner,
            &fp,
            true,
            true,
        )
        .unwrap();
        assert!(!rec_empty);
        assert!(!retire_path.exists());
        std::fs::write(&victim, v_bytes).unwrap();

        // 3. Competing directory with distinct `.c3-owner` swapped in at `work-stage-before-retire` is
        //    refused, restored to `stage_name`, and its `.c3-owner` survives intact (`F19-4`):
        let stage_dir = contain::open_child(root.dir(), OsStr::new(stage_name), true).unwrap();
        std::fs::write(stage_dir_path.join(STAGE_OWNER_FILE), owner_txt.as_bytes()).unwrap();
        let competing = tmp.join("competing_stage");
        std::fs::create_dir_all(&competing).unwrap();
        std::fs::write(competing.join(STAGE_OWNER_FILE), b"FOREIGN-OWNER\n").unwrap();
        let hook = format!(
            "work-stage-before-retire|swap_dir:{}|{}",
            stage_dir_path.display(),
            competing.display()
        );
        let ret_err = {
            let _g = c3_core::test_hooks::set_thread_hook(crate::contain::RACE_HOOK, &hook);
            retire_owned_stage_dir(
                root.dir(),
                OsStr::new(stage_name),
                stage_dir,
                OsStr::new(STAGE_OWNER_FILE),
                owner_txt.as_bytes(),
            )
            .unwrap_err()
        };
        assert!(ret_err.contains("competing"), "{ret_err}");
        assert_eq!(
            std::fs::read(stage_dir_path.join(STAGE_OWNER_FILE)).unwrap(),
            b"FOREIGN-OWNER\n"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn r7_legacy_v4_discarded_row_becomes_evictable() {
        let tmp =
            std::env::temp_dir().join(format!("c3-iso-r7leg-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let p = tmp.join("ledger.json");
        let v4 = serde_json::json!({
            "version": 4,
            "runs": [{
                "collab_id": "repo:.collab",
                "task": "t_old",
                "run_id": "01-old",
                "generation": "g1",
                "isolated": true,
                "base_head": "abc",
                "worktree_path": "",
                "worktree_git_admin": "",
                "outcome": "done",
                "lifecycle": "discarded"
            }],
            "applies": []
        });
        std::fs::write(&p, v4.to_string()).unwrap();
        let loaded = read_trusted_ledger(&p).unwrap();
        assert_eq!(loaded.runs.len(), 1);
        assert!(loaded.runs[0].cleanup_complete);
        assert!(is_terminal_evictable_run(&loaded.runs[0]));

        // F21-5: Legacy v3 claiming row without claim_protocol_v2 is reclassified to uncertain `launching`:
        let p_v3 = tmp.join("ledger_v3.json");
        let v3 = serde_json::json!({
            "version": 3,
            "runs": [{
                "collab_id": "repo:.collab",
                "task": "t_v3",
                "run_id": "01-v3",
                "generation": "g1",
                "isolated": true,
                "base_head": "abc",
                "worktree_path": "",
                "worktree_git_admin": "",
                "outcome": "claiming",
                "lifecycle": "active",
                "pending_claim": {
                    "prev_outcome": "quota",
                    "prev_attempt": 0,
                    "prev_resumes": 0,
                    "owner_pid": 99999999,
                    "owner_start": "2020-01-01T00:00:00Z"
                }
            }],
            "applies": []
        });
        std::fs::write(&p_v3, v3.to_string()).unwrap();
        let loaded_v3 = read_trusted_ledger(&p_v3).unwrap();
        assert_eq!(loaded_v3.runs[0].outcome, "launching");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn r8_double_vdel2_and_truncated_applied_journal_prefix_and_divergent_temp() {
        let tmp =
            std::env::temp_dir().join(format!("c3-iso-r8j-{}", uuid::Uuid::new_v4().simple()));
        let repo = tmp.join("repo");
        let collab = repo.join(".collab");
        let rec_dir = collab.join("t_r8").join("work").join("01-r8");
        std::fs::create_dir_all(&rec_dir).unwrap();
        std::fs::write(repo.join("f.txt"), b"v1\n").unwrap();
        let live_root = Root::open(&repo).unwrap();
        let (lb, lm) = read_bytes_and_mode_under_root(&live_root, "f.txt")
            .unwrap()
            .unwrap();
        let live_fp = format_raw_fingerprint(&lb, lm);
        let bkp_sha = c3_core::sha256_hex(&lb);
        let cid = collab_identity(&repo, &collab);
        let gen = "r8gen1234567890".to_string();

        let entry = TrustedTxEntry {
            path: "f.txt".into(),
            kind: "modified".into(),
            pre_live_hash: "h1".into(),
            pre_live_fp: live_fp.clone(),
            intended_post_hash: "h2".into(),
            intended_post_fp: "sha256:aa:mode:0644".into(),
            post_live_hash: "h2".into(),
            post_live_fp: "sha256:aa:mode:0644".into(),
            backup_rel: Some("pre/0.bin".into()),
            backup_sha256: bkp_sha.clone(),
            pre_mode: lm,
            post_mode: lm,
            delete_stage_name: None,
        };
        let applied_plan = TrustedTxPlan {
            collab_id: cid.clone(),
            task: "t_r8".into(),
            run_id: "01-r8".into(),
            generation: gen.clone(),
            tmp_nonce: "r8nonce01".into(),
            base_head: "head1".into(),
            phase: "applied".into(),
            entries: vec![entry],
        };
        let applying_j = ApplyJournal {
            version: JOURNAL_VERSION,
            task: "t_r8".into(),
            run_id: "01-r8".into(),
            generation: gen.clone(),
            state: "applying".into(),
            base_head: "head1".into(),
            entries: vec![ApplyEntry {
                path: "f.txt".into(),
                kind: "modified".into(),
                pre_live_hash: "h1".into(),
                pre_live_fp: live_fp.clone(),
                intended_post_hash: "h2".into(),
                intended_post_fp: "sha256:aa:mode:0644".into(),
                post_live_hash: String::new(),
                post_live_fp: String::new(),
                backup_rel: Some("pre/0.bin".into()),
                backup_sha256: bkp_sha,
                pre_mode: lm,
                post_mode: lm,
                delete_stage_name: None,
            }],
        };
        let mut applied_j = applying_j.clone();
        applied_j.state = "applied".into();
        applied_j.entries[0].post_live_hash = "h2".into();
        applied_j.entries[0].post_live_fp = "sha256:aa:mode:0644".into();
        let applied_bytes = serde_json::to_vec_pretty(&applied_j).unwrap();
        let post_pos = String::from_utf8_lossy(&applied_bytes)
            .find("post_live_hash")
            .unwrap();
        // F21-4: Truncated applied-journal prefix ending inside populated post_live_hash beside
        // prior `applying` journal must be accepted by `is_valid_or_prefix_journal_for_plan`:
        assert!(is_valid_or_prefix_journal_for_plan(
            &applied_plan,
            &applied_bytes[..post_pos + 20]
        ));

        // F21-15: On a `prepared` plan, a temp journal claiming `applied` with altered postimages
        // MUST be rejected (preserved intact):
        let mut prepared_plan = applied_plan.clone();
        prepared_plan.phase = "prepared".into();
        let mut bogus_j = applied_j.clone();
        bogus_j.entries[0].post_live_hash = "EVIL_HASH".into();
        let bogus_bytes = serde_json::to_vec_pretty(&bogus_j).unwrap();
        assert!(!is_valid_or_prefix_journal_for_plan(
            &prepared_plan,
            &bogus_bytes
        ));

        // F23-11: Reject impossible `applied` journal with empty postimages on an `applied` plan,
        // terminal journals on `preparing`, and `reverting` sample with divergent postimages:
        let mut applied_empty_post = applying_j.clone();
        applied_empty_post.state = "applied".into();
        let applied_empty_bytes = serde_json::to_vec_pretty(&applied_empty_post).unwrap();
        assert!(!is_valid_or_prefix_journal_for_plan(
            &applied_plan,
            &applied_empty_bytes
        ));
        let mut preparing_plan = applied_plan.clone();
        preparing_plan.phase = "preparing".into();
        assert!(!is_valid_or_prefix_journal_for_plan(
            &preparing_plan,
            &applied_bytes
        ));
        let mut div_sample = applied_j.clone();
        div_sample.state = "reverting".into();
        div_sample.entries[0].post_live_hash = "DIVERGENT_SAMPLE_HASH".into();
        let div_sample_bytes = serde_json::to_vec_pretty(&div_sample).unwrap();
        assert!(!is_valid_or_prefix_journal_for_plan(
            &applied_plan,
            &div_sample_bytes
        ));

        // F21-2: Pre-seeded `.vdel2` backup and journal entries cancel cleanly with zero UUID residue:
        let rec_root = Root::open(&rec_dir).unwrap();
        let bkp_dir = rec_dir.join(".apply-backup");
        let bkp_pre = bkp_dir.join("pre");
        mkdir_private(&bkp_pre);
        let vdel2 = tx_vdel2_suffix_for_plan(Some(&prepared_plan), &gen);
        std::fs::write(bkp_pre.join(format!("0.bin{vdel2}")), &lb).unwrap();
        std::fs::write(
            bkp_dir.join(format!("journal.json{vdel2}")),
            serde_json::to_vec_pretty(&applying_j).unwrap(),
        )
        .unwrap();
        let vset = collect_verified_backup_storage_under_root(
            &rec_root,
            &prepared_plan,
            None,
            true,
            true,
            false,
            Some(&live_root),
        )
        .unwrap();
        remove_verified_backup_storage_under_root(&rec_root, &prepared_plan, vset).unwrap();
        assert!(!bkp_dir.exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
