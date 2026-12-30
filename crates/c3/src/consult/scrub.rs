//! (0.3.1) The secrets a run would leave on disk: what [`crate::pack::clean`] finds is taken out of the
//! run's own files at the end of its last turn, out of a dead run's files when its recovery record is
//! consumed, and (`c3 consult --scan-secrets`) out of the records that lie there already.
//!
//! While a turn runs its event stream is written as it comes: a run cut off before its end leaves it raw
//! until the next run of the task, a cancel or a prune consumes its record ([`dead_run`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c3_core::run_fs;

use crate::pack::clean::{self, FileHits, Hit};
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
/// a regular one.
fn files_of(handoffs: &Path, stem: &str) -> std::io::Result<Vec<(PathBuf, bool)>> {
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
/// which file could not be cleaned; no line: there was nothing.
pub fn run_files(handoffs: &Path, stem: &str) -> Vec<String> {
    let files = match files_of(handoffs, stem) {
        Ok(f) => f,
        // nothing was written there
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            return vec![format!(
                "the files of `{stem}` were NOT checked for secrets ({e}): they may hold what the reviewer read"
            )]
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
            Err(why) => said.push(format!(
                "`{name}` could NOT be cleaned of secrets ({why}): it may hold what the reviewer read; run c3 consult --scan-secrets --fix"
            )),
        }
    }
    if !taken.is_empty() {
        said.insert(
            0,
            format!(
                "secret-shaped values were taken out of the run's files - {}",
                taken.join("; ")
            ),
        );
    }
    said
}

/// The files a dead run left raw, `reply` being the reply its recovery record names (`handoffs/<file>.md`,
/// `""`: none). Only for a run no process of which is alive.
pub fn dead_run(task_dir: &Path, reply: &str) -> Vec<String> {
    let name = reply.rsplit(['/', '\\']).next().unwrap_or_default();
    match name.strip_suffix(".md").filter(|s| !s.is_empty()) {
        Some(stem) => run_files(&task_dir.join("handoffs"), stem),
        None => Vec::new(),
    }
}

/// The reply a recovery record names, `""` when it names none.
pub fn recorded_reply(record: &serde_json::Value) -> String {
    record
        .get("reply")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

/// `s` without its secrets.
pub fn text(s: &mut String) {
    let (clean, n) = redact(s);
    if n > 0 {
        *s = clean;
    }
}

/// `v` without the secrets in its texts; it is left as it is when it has none.
pub fn value<T: serde::Serialize + serde::de::DeserializeOwned>(v: &mut T) {
    let Ok(mut json) = serde_json::to_value(&*v) else {
        return;
    };
    if clean::clean_json(&mut json) {
        if let Ok(clean) = serde_json::from_value(json) {
            *v = clean;
        }
    }
}

/// What a run is warned of before its reviewer starts: tracked files that hold a key, and - for a
/// reviewer in the live checkout - tracked links that lead out of it.
pub fn before_start(repo_root: &Path, live_tree: bool) -> Vec<String> {
    let links = live_tree.then(|| clean::links_outside(repo_root));
    clean::key_files(repo_root, clean::KEY_FILES_TIME)
        .warning()
        .into_iter()
        .chain(links.and_then(|l| clean::links_warning(&l)))
        .collect()
}

/// `c3 consult --scan-secrets [--task T] [--fix]`: one line per place, never the value. Exit code 0:
/// nothing found, or all of it cleaned; 1 otherwise.
pub fn scan(repo_root: &Path, collab_root: &Path, task: &str, fix: bool) -> i32 {
    let fail = |why: String| {
        eprintln!("codex-consult: --scan-secrets: {why}");
        1
    };
    let tasks: Vec<String> = if !task.is_empty() {
        if !c3_core::task_slug::is_slug(task) {
            return fail("--task must be a slug (letters, digits, dot, dash, underscore).".into());
        }
        if !collab_root.join(task).is_dir() {
            return fail(format!(
                "there is no task '{task}' in {}.",
                collab_root.display()
            ));
        }
        vec![task.to_string()]
    } else {
        let entries = match std::fs::read_dir(collab_root) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                println!("no records: {} is not there.", collab_root.display());
                return 0;
            }
            Err(e) => return fail(format!("{} cannot be read ({e}).", collab_root.display())),
        };
        let mut t: Vec<String> = entries
            .flatten()
            .filter(|e| e.path().join("handoffs").is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        t.sort();
        t
    };
    let (mut found, mut left) = (0usize, 0usize);
    for t in &tasks {
        let task_dir = collab_root.join(t);
        let dir = task_dir.join("handoffs");
        // a turn that runs still writes its stream: a renamed copy would take the file from under it
        let live = fix && has_live_run(&task_dir);
        if live {
            eprintln!("codex-consult: --scan-secrets: a run of task '{t}' is alive or cannot be judged; its files are listed, not cleaned.");
        }
        let hits = match clean::scan_handoffs(&dir, fix && !live) {
            Ok(h) => h,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                left += 1;
                eprintln!(
                    "codex-consult: --scan-secrets: {} cannot be read ({e}).",
                    dir.display()
                );
                continue;
            }
        };
        for f in &hits {
            let open = !fix || live || f.error.is_some();
            print_hits(repo_root, f, fix && !live);
            found += 1;
            left += usize::from(open);
        }
    }
    if found == 0 && left == 0 {
        println!(
            "no secret-shaped values in the handoffs of {} task(s).",
            tasks.len()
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
    i32::from(left > 0)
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
    let shown = c3_core::paths::repo_relative(repo_root, &f.path)
        .unwrap_or_else(|| f.path.to_string_lossy().to_string());
    // a name is a text like any other
    let shown = redact(&shown).0;
    let done = if fixed && f.error.is_none() {
        " (cleaned)"
    } else {
        ""
    };
    for h in &f.hits {
        println!("{shown}:{}: {}{done}", h.line, h.kind);
    }
    if let Some(why) = &f.error {
        println!("{shown}: NOT cleaned or read: {why}");
    }
}
