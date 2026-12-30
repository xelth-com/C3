//! The machine-wide list of the projects C3 ran in: `<codex home>/c3/projects.json`. `consult`,
//! `work` and `finish` add the repository they run in, `c3 dashboard --add` one by hand; `c3
//! dashboard` reads it. Local only, never sent.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::providers::dunce_simplify;

/// The most projects kept; the one unused longest goes first.
pub const MAX_PROJECTS: usize = 200;
/// The most collab directories kept per project, the newest first.
const MAX_COLLABS: usize = 4;
/// A project seen within this many seconds is not written again.
const TOUCH_SECS: i64 = 3600;
/// The waits for the list's lock: 40 times 25 ms.
const LOCK_TRIES: u32 = 40;

/// One project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// The canonical repository root.
    pub root: String,
    /// Where its consultations lie (absolute).
    #[serde(default)]
    pub collabs: Vec<String>,
    /// RFC3339, UTC.
    #[serde(default)]
    pub last_used: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ListFile {
    version: i64,
    projects: Vec<Project>,
}

/// `<codex home>/c3/projects.json`; `None` when no codex home resolves.
pub fn list_path() -> Option<PathBuf> {
    let home = crate::providers::get_codex_home();
    (!home.is_empty()).then(|| Path::new(&home).join("c3").join("projects.json"))
}

/// A repository in the temp directory is a throwaway one: it is kept only in a list that lies there too.
fn is_scratch(repo_root: &Path, list: &Path, temp: &Path) -> bool {
    let full = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let real = full(temp);
    let inside = |p: &Path| p.starts_with(temp) || full(p).starts_with(&real);
    inside(repo_root) && !inside(list)
}

/// The list, the last used first. A missing file is an empty list; one that cannot be read is an
/// error, never an empty list.
pub fn read(path: &Path) -> Result<Vec<Project>, String> {
    let bytes = match c3_core::run_fs::read_bounded(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} could not be read ({e})", path.display())),
    };
    serde_json::from_slice::<ListFile>(&bytes)
        .map(|f| f.projects)
        .map_err(|_| {
            format!(
                "{} is not readable as the project list - delete it to start a new one",
                path.display()
            )
        })
}

/// A run starts (or a commit was made) in `repo_root`: keep it in the list. A failure is one warning,
/// it never stops the run. Nothing is kept from inside a C3 child or a throwaway worktree, nor from a
/// test run that names no codex home of its own.
pub fn record(repo_root: &Path, collab_root: &Path) {
    if cfg!(test)
        || crate::engines::child_or_reviewer_worktree().is_some()
        || (c3_core::test_hooks::mode_on()
            && std::env::var("CODEX_HOME").map_or(true, |h| h.is_empty()))
    {
        return;
    }
    let Some(path) = list_path() else {
        return;
    };
    if is_scratch(repo_root, &path, &std::env::temp_dir()) {
        return;
    }
    if let Err(why) = record_in(&path, repo_root, collab_root, Utc::now()) {
        eprintln!("c3: warning: `c3 dashboard` may miss this project: {why}");
    }
}

/// [`record`] into the list at `path`. `Ok(false)`: the project was there and seen lately.
pub fn record_in(
    path: &Path,
    repo_root: &Path,
    collab_root: &Path,
    now: DateTime<Utc>,
) -> Result<bool, String> {
    let root = canonical(repo_root);
    let collab = collab_root.to_string_lossy().to_string();
    let known = |list: &[Project]| {
        list.iter().any(|p| {
            p.root == root
                && p.collabs.first() == Some(&collab)
                && DateTime::parse_from_rfc3339(&p.last_used)
                    .is_ok_and(|t| (0..TOUCH_SECS).contains(&(now - t.to_utc()).num_seconds()))
        })
    };
    if known(&read(path)?) {
        return Ok(false);
    }
    let dir = path.parent().ok_or("the list has no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{} ({e})", dir.display()))?;
    let _lock = lock(&path.with_extension("json.lock"))?;
    let mut list = read(path)?;
    let mut project = match list.iter().position(|p| p.root == root) {
        Some(at) => list.remove(at),
        None => Project {
            root,
            ..Default::default()
        },
    };
    project.collabs.retain(|c| *c != collab);
    project.collabs.insert(0, collab);
    project.collabs.truncate(MAX_COLLABS);
    project.last_used = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    list.insert(0, project);
    list.truncate(MAX_PROJECTS);
    let file = ListFile {
        version: 1,
        projects: list,
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    c3_core::store::write_text_atomic(path, &bytes)
        .map_err(|e| format!("{} could not be written ({e})", path.display()))?;
    Ok(true)
}

pub(super) fn canonical(root: &Path) -> String {
    std::fs::canonicalize(root)
        .map(dunce_simplify)
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .to_string()
}

/// The list's lock, held until the file is dropped.
fn lock(path: &Path) -> Result<std::fs::File, String> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(|e| format!("{} could not be opened ({e})", path.display()))?;
    for _ in 0..LOCK_TRIES {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(25)),
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(format!("{} could not be locked ({e})", path.display()))
            }
        }
    }
    Err(format!("{} is held by another c3 process", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("c3-projects-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_scratch_repository_stays_out_of_the_real_list() {
        let tmp = Path::new("/no-such-temp");
        let (scratch, real) = (tmp.join("repo"), Path::new("/no-such-home"));
        assert!(is_scratch(&scratch, &real.join("projects.json"), tmp));
        assert!(!is_scratch(&scratch, &tmp.join("codex/projects.json"), tmp));
        assert!(!is_scratch(
            &real.join("repo"),
            &real.join("projects.json"),
            tmp
        ));
    }

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_798_000_000 + secs, 0).unwrap()
    }

    #[test]
    fn the_list_is_bounded_and_the_oldest_goes() {
        let d = temp();
        let list = d.join("c3").join("projects.json");
        for i in 0..=MAX_PROJECTS {
            let root = d.join(format!("p{i}"));
            assert!(record_in(&list, &root, &root.join(".collab"), at(i as i64)).unwrap());
        }
        let got = read(&list).unwrap();
        assert_eq!(got.len(), MAX_PROJECTS);
        assert!(got[0].root.ends_with(&format!("p{MAX_PROJECTS}")));
        assert!(!got.iter().any(|p| p.root.ends_with("p0")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_project_is_kept_once_and_moves_to_the_front() {
        let d = temp();
        let list = d.join("projects.json");
        let (a, b) = (d.join("a"), d.join("b"));
        assert!(record_in(&list, &a, &a.join(".collab"), at(0)).unwrap());
        assert!(record_in(&list, &b, &b.join(".collab"), at(1)).unwrap());
        // seen a minute ago: nothing is written
        assert!(!record_in(&list, &a, &a.join(".collab"), at(60)).unwrap());
        assert!(read(&list).unwrap()[0].root.ends_with('b'));
        // another collab directory, then an hour later
        assert!(record_in(&list, &a, &a.join("other"), at(61)).unwrap());
        assert!(record_in(&list, &a, &a.join("other"), at(61 + TOUCH_SECS)).unwrap());
        let got = read(&list).unwrap();
        assert_eq!(got.len(), 2);
        assert!(got[0].root.ends_with('a'));
        assert_eq!(got[0].collabs.len(), 2);
        assert!(got[0].collabs[0].ends_with("other"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_broken_list_is_named_and_left_alone() {
        let d = temp();
        let list = d.join("projects.json");
        std::fs::write(&list, "{ broken").unwrap();
        let why = record_in(&list, &d, &d.join(".collab"), at(0)).unwrap_err();
        assert!(why.contains("projects.json is not readable"), "{why}");
        assert_eq!(std::fs::read_to_string(&list).unwrap(), "{ broken");
        let _ = std::fs::remove_dir_all(&d);
    }
}
