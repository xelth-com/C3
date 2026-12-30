//! What a `--diff` patch leaves out of C3's own directories (`.c3/`, its old name `.eck/`, the
//! collab directory): the files C3 writes there, and everything untracked. A document the project
//! itself keeps there under git (`git add -f .c3/CONTRACT.md`) is part of the change under review
//! and stays in the patch - it was once dropped with the whole directory, and the reviewers got an
//! empty patch that nothing explained.

use std::collections::HashSet;
use std::path::Path;

use crate::state_dir;

/// The files C3 writes at the top of its state directory, beside the manifests of
/// [`crate::setup::init::STUB_MANIFESTS`].
const STATE_FILES: &[&str] = &[
    "config.json",
    "anchor",
    "layout",
    "snapshot_seq",
    "update_seq",
    "telemetry_queue.json",
];

/// The directories C3 makes in its state directory; `collab` is judged by [`ledger_file`].
const STATE_DIRS: &[&str] = &[
    "snapshots",
    "lastsnapshot",
    "scouts",
    "index",
    "explains",
    "legacy",
];

/// The files and directories C3 writes in a task of the collab directory.
const TASK_ENTRIES: &[&str] = &[
    "handoffs",
    "work",
    "packs",
    "state.md",
    "sessions.json",
    "findings.json",
];

/// The directories a patch treats as C3's own.
#[derive(Debug, Clone, Default)]
pub struct PatchScope {
    /// The collab directory, repo-relative (`.collab`, and the run's own when it is another).
    collab: Vec<String>,
    /// The pathspecs that keep the UNTRACKED files of all these directories out.
    pub untracked_excludes: Vec<String>,
}

/// One path seen from the C3 directory it lies in.
struct Inside<'a> {
    /// The path before that directory (`""`, or ending in `/`).
    above: &'a str,
    /// The directory itself.
    dir: &'a str,
    /// The path below it.
    below: &'a str,
    /// Whether it is a collab directory (else a state directory).
    ledger: bool,
}

/// The scope of a patch of the repository at `repo_root` whose runs write into `collab_root`.
pub fn patch_scope(repo_root: &Path, collab_root: &Path) -> PatchScope {
    let magic = if cfg!(any(windows, target_os = "macos")) {
        "exclude,glob,icase"
    } else {
        "exclude,glob"
    };
    let mut collab = vec![".collab".to_string()];
    if let Some(r) = c3_core::paths::repo_relative(repo_root, collab_root) {
        if !r.is_empty() && !collab.contains(&r) {
            collab.push(r);
        }
    }
    let mut untracked_excludes: Vec<String> =
        collab.iter().map(|p| format!(":(exclude){p}")).collect();
    for state in [state_dir::STATE_DIR, state_dir::LEGACY_STATE_DIR] {
        untracked_excludes.push(format!(":({magic})**/{state}/**"));
    }
    PatchScope {
        collab,
        untracked_excludes,
    }
}

impl PatchScope {
    /// Where `path` (repo-relative, `/`) lies in one of C3's directories; `None`: in none.
    fn inside<'a>(&'a self, path: &'a str) -> Option<Inside<'a>> {
        for c in &self.collab {
            if let Some(below) = path.strip_prefix(c.as_str()) {
                if let Some(below) = below.strip_prefix('/') {
                    return Some(Inside {
                        above: "",
                        dir: c,
                        below,
                        ledger: true,
                    });
                }
            }
        }
        let mut at = 0usize;
        for part in path.split('/') {
            let end = at + part.len();
            if end < path.len() && state_dir::is_state_component(part) {
                return Some(Inside {
                    above: &path[..at],
                    dir: part,
                    below: &path[end + 1..],
                    ledger: false,
                });
            }
            at = end + 1;
        }
        None
    }

    /// Whether `path` is a file C3 itself writes.
    pub fn c3_writes(&self, path: &str) -> bool {
        self.inside(path).is_some_and(|i| {
            if i.ledger {
                ledger_file(i.below)
            } else {
                state_file(i.below)
            }
        })
    }

    /// The changed TRACKED paths `changed` a patch hides, sorted: what C3 writes itself, and what
    /// the repository keeps from leaving the machine ([`super::reviewed::ignore_excluded`]). A
    /// project's own document in a C3 directory is not hidden for the one rule that ignores that
    /// directory as a whole (`.c3/`, which C3 adds to `.gitignore`), but every other rule holds.
    pub fn hidden(&self, repo: &Path, changed: &[String]) -> Result<Vec<String>, String> {
        let mut hidden: Vec<String> = Vec::new();
        let mut plain: Vec<String> = Vec::new();
        let mut documents: Vec<String> = Vec::new();
        for p in changed {
            if self.c3_writes(p) {
                hidden.push(p.clone());
            } else if self.inside(p).is_some() {
                documents.push(p.clone());
            } else {
                plain.push(p.clone());
            }
        }
        hidden.extend(super::reviewed::ignore_excluded(repo, &plain)?);
        hidden.extend(self.hidden_documents(repo, documents)?);
        hidden.sort();
        Ok(hidden)
    }

    /// The `documents` (tracked files of the project in a C3 directory) some rule other than the
    /// one for the whole directory excludes.
    fn hidden_documents(&self, repo: &Path, documents: Vec<String>) -> Result<Vec<String>, String> {
        if documents.is_empty() {
            return Ok(Vec::new());
        }
        let rules = deciding_rules(repo, &documents)?;
        // the same path without the C3 directory: a rule like `*.env` that the directory's own
        // rule covers up still counts
        let bare: Vec<String> = documents
            .iter()
            .filter_map(|p| self.inside(p).map(|i| format!("{}{}", i.above, i.below)))
            .collect();
        let bare_hidden = super::reviewed::ignore_excluded(repo, &bare)?;
        let mut context_ignore = state_dir::ContextIgnore::new(repo);
        let mut out: Vec<String> = Vec::new();
        for (p, bare) in documents.iter().zip(&bare) {
            let own_rule = rules.iter().any(|(path, rule)| {
                path == p
                    && self
                        .inside(p)
                        .is_some_and(|i| !names_whole_dir(rule, i.above, i.dir))
            });
            if own_rule || bare_hidden.contains(bare) || context_ignore.excluded(p, false) {
                out.push(p.clone());
            }
        }
        Ok(out)
    }
}

/// Whether C3 writes `below` (relative to its state directory).
fn state_file(below: &str) -> bool {
    let (first, rest) = match below.split_once('/') {
        Some((f, r)) => (f, Some(r)),
        None => (below, None),
    };
    match rest {
        Some(r) if state_dir::names_equal(first, "collab") => ledger_file(r),
        Some(_) => STATE_DIRS.iter().any(|d| state_dir::names_equal(first, d)),
        None => {
            let manifest = first.strip_suffix(".md").is_some_and(|n| {
                crate::setup::init::STUB_MANIFESTS.contains(&n) || n.starts_with("last-report")
            });
            manifest || first.starts_with('.') || STATE_FILES.contains(&first)
        }
    }
}

/// Whether C3 writes `below` (relative to the collab directory): the records of a task, and every
/// dot file (locks, pending records, the files of a detached run).
fn ledger_file(below: &str) -> bool {
    let mut parts = below.split('/');
    let first = parts.next().unwrap_or("");
    if first.starts_with('.') {
        return true;
    }
    parts
        .next()
        .is_some_and(|e| e.starts_with('.') || TASK_ENTRIES.contains(&e))
}

/// Whether an ignore rule names the whole directory `dir` (`.c3/`, `/.c3`, `**/.c3/**`, `x/.c3/*`).
fn names_whole_dir(rule: &str, above: &str, dir: &str) -> bool {
    let r = rule
        .trim_end_matches("/**")
        .trim_end_matches("/*")
        .trim_end_matches('/');
    let r = r.strip_prefix("**/").unwrap_or(r);
    let r = r.strip_prefix('/').unwrap_or(r);
    state_dir::names_equal(r, dir) || state_dir::names_equal(r, &format!("{above}{dir}"))
}

/// The git ignore rule that decides each ignored path of `paths` (`git check-ignore -v`), tracked
/// files included; a path a `!` rule takes back is not listed.
fn deciding_rules(repo: &Path, paths: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut input: Vec<u8> = Vec::new();
    for p in paths {
        input.extend_from_slice(p.as_bytes());
        input.push(0);
    }
    let out = super::reviewed::check_ignore(repo, &["-v"], &input)?;
    let text = String::from_utf8_lossy(&out).to_string();
    let fields: Vec<&str> = text.split('\0').collect();
    // `<source> NUL <line> NUL <pattern> NUL <path> NUL`
    Ok(fields
        .chunks_exact(4)
        .filter(|f| !f[2].starts_with('!'))
        .map(|f| (f[3].to_string(), f[2].to_string()))
        .collect())
}

/// The refusal of a run whose `--diff` patch would be empty although the change is not: every
/// changed path (`changed`) is one a patch leaves out. `None` when there is something to review, or
/// nothing changed at all.
pub fn empty_patch_refusal(spec: &str, changed: &[String], hidden: &[String]) -> Option<String> {
    let gone: HashSet<&String> = hidden.iter().collect();
    if changed.is_empty() || changed.iter().any(|p| !gone.contains(p)) {
        return None;
    }
    let (named, more) = super::reviewed::named_paths(changed);
    Some(format!(
        "-Diff '{spec}': the patch would be empty although the change is not: all {} changed file(s) are left out of a reviewer's patch (C3's own files, or files an ignore rule or `.c3ignore` excludes): {}; nothing was started.",
        changed.len(),
        super::reviewed::shown_list(&named, more)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3_files_are_told_from_a_projects_documents() {
        let s = patch_scope(Path::new("/r"), Path::new("/r/.c3/collab"));
        for own in [
            ".c3/CONTEXT.md",
            ".c3/JOURNAL.md",
            ".c3/last-report-0.2.28.md",
            ".c3/config.json",
            ".c3/snapshots/a.md",
            "pkg/.eck/lastsnapshot/x.md",
            ".c3/collab/t/handoffs/01-claude-x.md",
            ".c3/collab/t/.consult.pending.json",
            ".collab/t/sessions.json",
            ".collab/t/work/01-x/run.json",
        ] {
            assert!(s.c3_writes(own), "{own}");
        }
        for doc in [
            ".c3/CONNECTOR_HOOK.md",
            ".c3/hooks/contract.md",
            ".collab/t/design.md",
            ".collab/START-HERE.md",
            ".c3/collab/t/decision.md",
            "src/.c3",
            "app.txt",
        ] {
            assert!(!s.c3_writes(doc), "{doc}");
        }
    }

    #[test]
    fn a_rule_for_the_whole_directory_is_told_from_a_rule_for_a_file() {
        for r in [".c3/", ".c3", "/.c3/", "**/.c3/**", ".c3/*", "/.c3/**"] {
            assert!(names_whole_dir(r, "", ".c3"), "{r}");
        }
        assert!(names_whole_dir("pkg/.c3/", "pkg/", ".c3"));
        for r in [".c3/private.md", "*.md", ".c3/keys/"] {
            assert!(!names_whole_dir(r, "", ".c3"), "{r}");
        }
    }
}
