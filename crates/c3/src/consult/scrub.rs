//! (0.4.0) The secrets a run would leave on disk: what [`crate::pack::clean`] finds is taken out of the
//! run's own files at the end of its last turn, out of a dead run's files when its recovery record is
//! consumed, and (`c3 consult --scan-secrets`) out of the records that lie there already.
//!
//! While a turn runs its event stream is written as it comes: a run cut off before its end leaves it raw
//! until the next run of the task, a cancel or a prune consumes its record ([`dead_run`]).

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use c3_core::run_fs::{self, Held};
use c3_core::store::{EvidenceStore, LockRecord, TaskLock};
use c3_core::task_slug::TaskSlug;
use cap_std::fs::Dir;

use crate::contain::{self, Step};
use crate::pack::clean::{self, FileHits, Hit, Tree};
use crate::pack::redact::redact;

/// `github-token (2 lines), jwt (1 line)`.
fn kinds(hits: &[Hit]) -> String {
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for h in hits {
        *by.entry(h.kind.as_str()).or_default() += 1;
    }
    by.iter()
        .map(|(k, n)| format!("{k} ({n} line{})", if *n == 1 { "" } else { "s" }))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Every file of `handoffs` a run with the reply stem `stem` (`02-codex-reply`) wrote, and whether it is
/// a regular one. The caller holds the directory or one above it; `Err` when it does not.
fn files_of(handoffs: &Path, stem: &str) -> std::io::Result<Vec<(PathBuf, bool)>> {
    if run_fs::dir_of(handoffs)?.is_none() {
        return Err(std::io::Error::other(format!(
            "{} is a link or lies behind one",
            handoffs.display()
        )));
    }
    let prefix = format!("{stem}.");
    let mut out: Vec<(PathBuf, bool)> = run_fs::read_dir(handoffs)?
        .into_iter()
        .filter(|f| !f.dir && f.name.to_string_lossy().starts_with(&prefix))
        .map(|f| (f.path, f.file))
        .collect();
    out.sort();
    Ok(out)
}

/// Clean the files of the run with this reply stem. The lines say what was taken out of which file, and
/// which file could not be cleaned; no line: there was nothing. `Err`: the lines, when not all of it is clean.
pub fn run_files(handoffs: &Path, stem: &str) -> Result<Vec<String>, Vec<String>> {
    let files = match files_of(handoffs, stem) {
        Ok(f) => f,
        // nothing was written there
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(vec![format!(
                "the files of `{stem}` were NOT checked for secrets ({e}): they may hold what the reviewer read"
            )])
        }
    };
    let (mut taken, mut said) = (Vec::new(), Vec::new());
    for (path, regular) in files {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let done = if regular {
            clean::clean_file(&path)
        } else {
            Err(clean::NO_FILE.to_string())
        };
        match done {
            Ok(hits) if hits.is_empty() => {}
            Ok(hits) => taken.push(format!("`{name}`: {}", kinds(&hits))),
            Err(why) => said.push(not_cleaned(&name, &why)),
        }
    }
    let whole = said.is_empty();
    if !taken.is_empty() {
        said.insert(
            0,
            format!(
                "secret-shaped values were taken out of the run's files - {}",
                taken.join("; ")
            ),
        );
    }
    if whole {
        Ok(said)
    } else {
        Err(said)
    }
}

/// The files a dead run left raw (the caller holds `task_dir`), `reply` being the reply its recovery record
/// names (`handoffs/<file>.md`, `""`: none). Only for a run no process of which is alive. `Err`: the lines, when
/// not all of it is clean or this process cannot tell what to look for - the record has to stay then, a
/// later run finds the files by it.
pub fn dead_run(task_dir: &Path, reply: &str) -> Result<Vec<String>, Vec<String>> {
    let name = reply.rsplit(['/', '\\']).next().unwrap_or_default();
    let Some(stem) = name.strip_suffix(".md").filter(|s| !s.is_empty()) else {
        return Ok(Vec::new());
    };
    crate::pack::redact::ready().map_err(|why| {
        vec![format!(
            "the files of `{stem}` were NOT cleaned of secrets, its recovery record stays ({why})"
        )]
    })?;
    run_files(&task_dir.join("handoffs"), stem).map_err(|mut lines| {
        lines.push(format!("the recovery record of `{stem}` stays"));
        lines
    })
}

/// The reply a recovery record names, `""` when it names none.
pub fn recorded_reply(record: &serde_json::Value) -> String {
    record
        .get("reply")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

/// `s`, a text for people, without its secrets. JSON in it that cannot be cleaned as such is a text like any
/// other.
pub fn text(s: &mut String) {
    let c = clean::clean_text_for_people(s);
    if !c.hits.is_empty() {
        *s = c.text;
    }
}

/// Clean a reviewer's reply before it is written to `file` (relative to the task). The line says that it
/// is not clean: something in it stands where C3 changes nothing.
pub fn reply(s: &mut String, file: &str) -> Option<String> {
    let c = clean::clean_other(s);
    let said = c.not_clean().map(|why| not_cleaned(file, &why));
    *s = c.text;
    said
}

fn not_cleaned(name: &str, why: &str) -> String {
    format!("`{name}` could NOT be cleaned of secrets ({why}): it may hold what the reviewer read; run c3 consult --scan-secrets --fix")
}

/// `v` without the secrets in its texts; it is left as it is when it has none.
pub fn value<T: serde::Serialize + serde::de::DeserializeOwned>(v: &mut T) {
    let _ = cleaned_value(v);
}

/// [`value`] for what goes into the store `file` of the task. The line says what of it still matches then.
pub fn stored<T: serde::Serialize + serde::de::DeserializeOwned>(
    v: &mut T,
    file: &str,
) -> Option<String> {
    cleaned_value(v).err().map(|why| not_cleaned(file, &why))
}

fn cleaned_value<T: serde::Serialize + serde::de::DeserializeOwned>(
    v: &mut T,
) -> Result<(), String> {
    let mut json = serde_json::to_value(&*v).map_err(|e| e.to_string())?;
    if clean::clean_json(&mut json) {
        *v = serde_json::from_value(json.clone())
            .map_err(|e| format!("without the value it is no longer readable: {e}"))?;
    }
    let left = clean::clean_document(&json.to_string()).not_clean();
    left.map_or(Ok(()), Err)
}

/// What a run is warned of before its reviewer starts: tracked files that hold a key, in the tree the
/// reviewer will read - `live` the checkout, `rev` a revision in a throwaway worktree, both for a panel
/// with reviewers of either kind - and, for the checkout, tracked links that lead out of it.
pub fn before_start(repo_root: &Path, live: bool, rev: Option<&str>) -> Vec<String> {
    let look = |tree| clean::key_files(repo_root, tree, clean::KEY_FILES_TIME).warning();
    let mut out = Vec::new();
    if live {
        out.extend(look(Tree::Live));
        out.extend(clean::links_warning(&clean::links_outside(repo_root)));
    }
    if let Some(rev) = rev {
        let short: String = rev.chars().take(12).collect();
        out.extend(
            look(Tree::Rev(rev)).map(|w| format!("in {short}, which a reviewer reads: {w}")),
        );
    }
    out
}

/// The stores of a task beside its `handoffs/`: they hold reply texts too.
const STORES: [&str; 2] = ["sessions.json", "findings.json"];

/// The task directories of `collab_root` with records, held with their `handoffs/`, and what could not be entered: a
/// link (named with why) is never followed, whichever directory it stands for.
struct Tasks {
    held: Vec<(String, Held)>,
    refused: Vec<String>,
}

/// `only`: that one task, which has to be there.
fn tasks(repo_root: &Path, collab_root: &Path, only: &str) -> Result<Tasks, String> {
    if let Some(p) = crate::state_dir::linked_below_root(repo_root, collab_root) {
        return Err(format!(
            "{} is a link or lies behind one; C3 does not go through it, so its records could not be checked.",
            p.display()
        ));
    }
    let mut out = Tasks {
        held: Vec::new(),
        refused: Vec::new(),
    };
    let collab = match Dir::open_ambient_dir(collab_root, cap_std::ambient_authority()) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && only.is_empty() => return Ok(out),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("there is no {}.", collab_root.display()))
        }
        Err(e) => return Err(format!("{} cannot be read ({e}).", collab_root.display())),
    };
    let names = if only.is_empty() {
        contain::list(&collab)
            .map_err(|e| format!("{} cannot be read ({e}).", collab_root.display()))?
    } else {
        vec![only.into()]
    };
    for name in names {
        let path = collab_root.join(&name);
        let mut refused = |p: &Path, why: Step| {
            out.refused.push(format!(
                "{} {why}; it was not entered, what lies there could not be checked",
                shown(repo_root, p)
            ))
        };
        let task = match contain::open_child(&collab, &name, false) {
            Ok(d) => d,
            Err(Step::Missing | Step::NotDir) if !only.is_empty() => {
                return Err(format!(
                    "there is no task '{only}' in {}.",
                    collab_root.display()
                ))
            }
            // a file beside the tasks
            Err(Step::NotDir | Step::Missing) => continue,
            Err(why) => {
                refused(&path, why);
                continue;
            }
        };
        let store = STORES
            .iter()
            .any(|f| !matches!(contain::entry(&task, OsStr::new(f)), Ok(None)));
        let dir = path.join("handoffs");
        let mut held = Held::default();
        let mut records = store;
        match contain::open_child(&task, OsStr::new("handoffs"), false) {
            Ok(handoffs) => {
                held.join(run_fs::hold(&dir, handoffs));
                records = true;
            }
            Err(Step::Missing) => {}
            Err(why) => refused(&dir, why),
        }
        if records {
            held.join(run_fs::hold(&path, task));
            out.held.push((name.to_string_lossy().to_string(), held));
        }
    }
    Ok(out)
}

/// The lock a run of the task holds from before its records are read until it ends. `Err`: why the files
/// of the task are only listed.
fn admission(task_dir: &Path, task: &str) -> Result<TaskLock, String> {
    let live = || format!("a run of task '{task}' is alive or cannot be judged");
    let slug = TaskSlug::new(task).map_err(|_| format!("'{task}' is no task name"))?;
    let lock = c3_core::store::take_task_lock_at(task_dir, &LockRecord::now(&slug, None))
        .map_err(|e| format!("the lock of task '{task}' cannot be taken ({e})"))?
        .ok_or_else(live)?;
    if has_live_run(task_dir) {
        return Err(live());
    }
    Ok(lock)
}

/// The ledger or the findings of a task, looked at as a file and - with `fix`, under the store's write
/// lock - cleaned in place, so it keeps its fields, its lists and its ids. `None`: nothing to say of it.
fn scan_store(collab_root: &Path, task: &str, file: &str, fix: bool) -> Option<FileHits> {
    let path = collab_root.join(task).join(file);
    let read = |p: &Path| match run_fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    };
    let look = |b: &[u8]| clean::clean_other(&String::from_utf8_lossy(b)).hits;
    let (hits, error) = match read(&path) {
        Ok(None) => return None,
        Err(e) => (Vec::new(), Some(e)),
        Ok(Some(raw)) => {
            let hits = look(&raw);
            let clean = || -> Result<(), String> {
                let slug = TaskSlug::new(task).map_err(|e| e.to_string())?;
                let store = c3_core::store::FilesStore::new(collab_root);
                let _lock = store.take_write_lock(&slug).map_err(|e| e.to_string())?;
                // as it is under the lock
                let raw = read(&path)?.ok_or("it is gone")?;
                let raw = String::from_utf8(raw).map_err(|e| e.to_string())?;
                if let Err(e) = serde_json::from_str::<serde_json::Value>(&raw) {
                    return Err(e.to_string());
                }
                let c = clean::clean_document(&raw);
                let done = c.not_clean().map_or(Ok(()), Err);
                if c.text == raw {
                    return done;
                }
                let bytes = c.text.into_bytes();
                let still = match file {
                    "sessions.json" => c3_core::ledger::SessionsFile::read(&bytes).err(),
                    _ => c3_core::findings::FindingsFile::read(&bytes).err(),
                };
                if let Some(e) = still {
                    return Err(format!("without the value it is no longer readable ({e})"));
                }
                c3_core::store::write_text_atomic(&path, &bytes).map_err(|e| e.to_string())?;
                done
            };
            let error = (fix && !hits.is_empty()).then(|| clean().err()).flatten();
            (hits, error)
        }
    };
    (!hits.is_empty() || error.is_some()).then_some(FileHits { path, hits, error })
}

/// `c3 consult --scan-secrets [--task T] [--fix]`: one line per place, never the value. Exit code 0:
/// nothing found, or all of it cleaned; 1 otherwise.
pub fn scan(repo_root: &Path, collab_root: &Path, task: &str, fix: bool) -> i32 {
    let say = |why: &str| eprintln!("codex-consult: --scan-secrets: {}", redact(why).0);
    if !task.is_empty() && !c3_core::task_slug::is_slug(task) {
        say("--task must be a slug (letters, digits, dot, dash, underscore).");
        return 1;
    }
    let tasks = match tasks(repo_root, collab_root, task) {
        Ok(t) => t,
        Err(why) => {
            say(&why);
            return 1;
        }
    };
    let mut unchecked = tasks.refused.len();
    tasks.refused.iter().for_each(|why| say(why));
    let (mut found, mut left) = (0usize, 0usize);
    let count = tasks.held.len();
    for (t, _held) in tasks.held {
        let task_dir = collab_root.join(&t);
        // a turn that runs still writes its stream: a renamed copy would take the file from under it;
        // held until this task is done, so none starts meanwhile
        let lock = fix.then(|| admission(&task_dir, &t));
        if let Some(Err(why)) = &lock {
            say(&format!("{why}; its files are listed, not cleaned."));
        }
        let fix = matches!(lock, Some(Ok(_)));
        let dir = task_dir.join("handoffs");
        // none, or a link, which has been named
        let entered = run_fs::metadata(&dir).is_ok_and(|m| m.is_dir());
        let mut hits = match entered.then(|| clean::scan_handoffs(&dir, fix)) {
            None => Vec::new(),
            Some(Ok(h)) => h,
            Some(Err(e)) => {
                unchecked += 1;
                say(&format!("{} cannot be read ({e}).", shown(repo_root, &dir)));
                Vec::new()
            }
        };
        hits.extend(
            STORES
                .iter()
                .filter_map(|f| scan_store(collab_root, &t, f, fix)),
        );
        for f in &hits {
            print_hits(repo_root, f, fix);
            found += 1;
            left += usize::from(!fix || f.error.is_some());
        }
    }
    if found == 0 && unchecked == 0 {
        println!("no secret-shaped values in the records of {count} task(s).");
    } else if found == 0 {
        println!(
            "no secret-shaped values in the records of {count} task(s) that could be checked."
        );
    } else if left == 0 {
        println!("{found} file(s) cleaned. A copy in git history or in a pushed commit stays: replace the keys.");
    } else if fix {
        println!("{found} file(s) with secret-shaped values, {left} NOT cleaned.");
    } else {
        println!(
            "{found} file(s) with secret-shaped values; clean them in place with --scan-secrets --fix."
        );
    }
    if unchecked > 0 {
        println!("{unchecked} place(s) could not be checked (named above).");
    }
    i32::from(left + unchecked > 0)
}

/// `p` as the repository spells it.
fn shown(repo_root: &Path, p: &Path) -> String {
    c3_core::paths::repo_relative(repo_root, p).unwrap_or_else(|| p.to_string_lossy().to_string())
}

fn has_live_run(task_dir: &Path) -> bool {
    let listed = crate::liveness::pending::pending_paths(task_dir);
    listed.error.is_some()
        || listed.paths.iter().any(|p| {
            let read = crate::liveness::pending::read_pending_file(p);
            read.error.is_some()
                || read
                    .record
                    .is_some_and(|r| crate::liveness::pending::test_pending_active(&r, p).active)
        })
}

fn print_hits(repo_root: &Path, f: &FileHits, fixed: bool) {
    // a name is a text like any other
    let shown = redact(&shown(repo_root, &f.path)).0;
    let done = if fixed && f.error.is_none() {
        " (cleaned)"
    } else {
        ""
    };
    for h in &f.hits {
        println!("{shown}:{}: {}{done}", h.line, h.kind);
    }
    if let Some(why) = &f.error {
        println!("{shown}: NOT cleaned or read: {}", redact(why).0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What a turn said on stderr, in a warning or in a cut-off answer loses a key behind escapes as its
    // stream does.
    #[test]
    fn a_text_is_cleaned_like_a_file() {
        crate::pack::redact::install_for_this_test(&[], "");
        let hidden = format!("\\u0067hp_{}", "a1B2c3D4".repeat(5));
        let mut s = format!("before\nWARN {hidden}\nafter\n");
        text(&mut s);
        assert_eq!(s, "before\n[REDACTED:github-token]\nafter\n");
    }

    // A process that never learned the keys calls nothing clean.
    #[test]
    fn without_the_keys_nothing_is_cleaned() {
        let d = std::env::temp_dir();
        let why = dead_run(&d, "handoffs/01-codex-reply.md")
            .unwrap_err()
            .join("; ");
        assert!(
            why.contains("NOT cleaned") && why.contains("its recovery record stays"),
            "{why}"
        );
        assert!(clean::clean_file_outside(&d.join("x")).is_err());
        let w = before_start(&d, true, None);
        assert!(w[0].contains("not checked for keys"), "{w:?}");
    }
}
