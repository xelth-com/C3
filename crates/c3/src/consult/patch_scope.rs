//! What a `--diff` patch leaves out of C3's own directories (`.c3/`, its old name `.eck/`, the
//! collab directory): the files C3 writes there, and everything untracked. A document the project
//! itself keeps there under git (`git add -f .c3/CONTRACT.md`) is part of the change under review
//! and stays in the patch - it was once dropped with the whole directory, and the reviewers got an
//! empty patch that nothing explained.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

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
    let icase = if cfg!(any(windows, target_os = "macos")) {
        ",icase"
    } else {
        ""
    };
    let mut collab = vec![".collab".to_string()];
    if let Some(r) = c3_core::paths::repo_relative(repo_root, collab_root) {
        if !r.is_empty() && !collab.contains(&r) {
            collab.push(r);
        }
    }
    let mut untracked_excludes: Vec<String> = collab
        .iter()
        .map(|p| format!(":(exclude{icase}){p}"))
        .collect();
    for state in [state_dir::STATE_DIR, state_dir::LEGACY_STATE_DIR] {
        untracked_excludes.push(format!(":(exclude,glob{icase})**/{state}/**"));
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
            let at = path.split_at_checked(c.len());
            if let Some((_, below)) = at.filter(|(dir, _)| state_dir::names_equal(dir, c)) {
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
        let mut context_ignore = state_dir::ContextIgnore::new(repo);
        let mut other = OtherRules::new(repo);
        let mut out: Vec<String> = Vec::new();
        for p in &documents {
            let own_rule = rules.iter().any(|(path, rule)| {
                path == p
                    && self
                        .inside(p)
                        .is_some_and(|i| !names_whole_dir(rule, i.above, i.dir))
            });
            // git stops at the rule for the whole directory: the rules it covers up are read here
            let covered = self
                .inside(p)
                .is_some_and(|i| other.excludes(p, i.above, i.dir) != Ok(false));
            if own_rule || covered || context_ignore.excluded(p, false) {
                out.push(p.clone());
            }
        }
        Ok(out)
    }

    /// The documents of `changed` that stay out of a patch only because an ignore file could not be
    /// read, each with the reason.
    pub fn undecided(&self, repo: &Path, changed: &[String]) -> Vec<String> {
        let mut other = OtherRules::new(repo);
        changed
            .iter()
            .filter(|p| !self.c3_writes(p))
            .filter_map(|p| {
                let i = self.inside(p)?;
                let why = other.excludes(p, i.above, i.dir).err()?;
                Some(format!("{p} ({why})"))
            })
            .collect()
    }
}

/// The rules of one ignore file, `Err` when it cannot be read.
type IgnoreLines = Result<Vec<String>, String>;

/// The ignore rules of a repository without those that name a whole C3 directory: git looks at
/// nothing below a directory such a rule excludes.
struct OtherRules<'a> {
    repo: &'a Path,
    /// The user's global excludes and `.git/info/exclude`.
    general: Vec<IgnoreLines>,
    /// The `.gitignore` of a directory (`""`, or ending in `/`).
    files: HashMap<String, IgnoreLines>,
    /// `core.ignoreCase`: git compares the rules with the names without regard to case.
    any_case: Result<bool, String>,
}

fn ignore_lines(file: &Path) -> IgnoreLines {
    match std::fs::read(file) {
        Ok(b) => Ok(String::from_utf8_lossy(&b)
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::to_string)
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{} cannot be read: {e}", file.display())),
    }
}

impl<'a> OtherRules<'a> {
    fn new(repo: &'a Path) -> OtherRules<'a> {
        // `None`: git says there is no such value (exit 1); every other failure is told
        let line = |args: &[&str]| -> Result<Option<String>, String> {
            let what = format!("git {}", args.join(" "));
            let o = crate::engines::worktree::git_cmd(repo)
                .args(args)
                .output()
                .map_err(|e| format!("{what}: {e}"))?;
            match o.status.code() {
                Some(0) => Ok(Some(String::from_utf8_lossy(&o.stdout).trim().to_string())),
                Some(1) => Ok(None),
                _ => Err(format!(
                    "{what} failed ({}): {}",
                    o.status,
                    c3_core::one_line(&String::from_utf8_lossy(&o.stderr))
                )),
            }
        };
        let global = line(&["config", "--type=path", "--get", "core.excludesFile"]).and_then(|p| {
            let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
            let default = || {
                var("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .or_else(|| {
                        var("HOME")
                            .or_else(|| var("USERPROFILE"))
                            .map(|h| Path::new(&h).join(".config"))
                    })
                    .map(|d| d.join("git/ignore"))
            };
            let file = match p {
                None => default(),
                // set to nothing: git reads no such file
                Some(p) => (!p.is_empty()).then(|| repo.join(p)),
            };
            file.map_or(Ok(Vec::new()), |f| ignore_lines(&f))
        });
        let exclude = line(&["rev-parse", "--git-path", "info/exclude"]).and_then(|p| {
            match p.filter(|p| !p.is_empty()) {
                Some(p) => ignore_lines(&repo.join(p)),
                None => Err("the repository's info/exclude was not found".into()),
            }
        });
        let any_case = line(&["config", "--type=bool", "--get", "core.ignoreCase"])
            .map(|v| v.as_deref() == Some("true"));
        OtherRules {
            repo,
            general: vec![global, exclude],
            files: HashMap::new(),
            any_case,
        }
    }

    /// Whether another rule than the one for the whole directory `dir` (below `above`) excludes the
    /// file `path`; `Err`: it cannot be told.
    fn excludes(&mut self, path: &str, above: &str, dir: &str) -> Result<bool, String> {
        let any_case = self.any_case.clone()?;
        let mut dirs = vec![String::new()];
        dirs.extend(path.match_indices('/').map(|(i, _)| path[..=i].to_string()));
        for d in &dirs {
            if !self.files.contains_key(d) {
                let lines = ignore_lines(&self.repo.join(d).join(".gitignore"));
                self.files.insert(d.clone(), lines);
            }
        }
        // from the general rules to the deepest file; the last one that speaks decides
        let sources = self.general.iter().map(|l| ("", l)).chain(
            dirs.iter()
                .filter_map(|d| self.files.get(d).map(|l| (d.as_str(), l))),
        );
        let mut matchers = Vec::new();
        for (at, lines) in sources {
            let mut b = ignore::gitignore::GitignoreBuilder::new(self.repo.join(at));
            b.case_insensitive(any_case).map_err(|e| e.to_string())?;
            for l in lines.as_ref().map_err(Clone::clone)? {
                if !names_whole_dir(l.trim_end(), above, dir) {
                    b.add_line(None, l)
                        .map_err(|e| format!("an ignore rule cannot be read: {e}"))?;
                }
            }
            matchers.push((at, b.build().map_err(|e| e.to_string())?));
        }
        // git judges each directory above the file first, and goes into none that is excluded
        let ends = dirs[1..].iter().map(|d| d.trim_end_matches('/'));
        for part in ends.chain([path]) {
            let full = self.repo.join(part);
            for (at, m) in matchers.iter().rev() {
                if !part.starts_with(at) {
                    continue;
                }
                match m.matched(&full, part != path) {
                    ignore::Match::Ignore(_) => return Ok(true),
                    ignore::Match::Whitelist(_) => break,
                    ignore::Match::None => {}
                }
            }
        }
        Ok(false)
    }
}

/// `list` has `name`, compared as the file system compares names.
fn has(list: &[&str], name: &str) -> bool {
    list.iter().any(|x| state_dir::names_equal(x, name))
}

/// `name` without the ending `end`, which is compared as the file system compares names.
fn without_end<'a>(name: &'a str, end: &str) -> Option<&'a str> {
    let (stem, tail) = name.split_at_checked(name.len().checked_sub(end.len())?)?;
    state_dir::names_equal(tail, end).then_some(stem)
}

/// Whether C3 writes `below` (relative to its state directory).
fn state_file(below: &str) -> bool {
    let (first, rest) = match below.split_once('/') {
        Some((f, r)) => (f, Some(r)),
        None => (below, None),
    };
    match rest {
        Some(r) if state_dir::names_equal(first, "collab") => ledger_file(r),
        Some(_) => has(STATE_DIRS, first),
        None => {
            let manifest = without_end(first, ".md").is_some_and(|n| {
                let report = "last-report";
                has(crate::setup::init::STUB_MANIFESTS, n)
                    || n.get(..report.len())
                        .is_some_and(|s| state_dir::names_equal(s, report))
            });
            manifest || first.starts_with('.') || has(STATE_FILES, first)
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
        .is_some_and(|e| e.starts_with('.') || has(TASK_ENTRIES, e))
}

/// Whether an ignore rule names the whole directory `dir` (`.c3/`, `/.c3`, `**/.c3/**`, `x/.c3/*`),
/// or a state directory of C3 it lies in (`.c3/` for the collab directory `.c3/collab`).
fn names_whole_dir(rule: &str, above: &str, dir: &str) -> bool {
    let r = rule
        .trim_end_matches("/**")
        .trim_end_matches("/*")
        .trim_end_matches('/');
    let r = r.strip_prefix("**/").unwrap_or(r);
    let r = r.strip_prefix('/').unwrap_or(r);
    let full = format!("{above}{dir}");
    let mut at = 0usize;
    for part in full.split('/') {
        let end = at + part.len();
        if state_dir::is_state_component(part)
            && (state_dir::names_equal(r, part) || state_dir::names_equal(r, &full[..end]))
        {
            return true;
        }
        at = end + 1;
    }
    state_dir::names_equal(r, dir) || state_dir::names_equal(r, &full)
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

    /// The file system decides whether another spelling is the same name.
    #[test]
    fn names_are_compared_as_the_file_system_does() {
        let s = patch_scope(Path::new("/r"), Path::new("/r/.collab"));
        let folded = cfg!(any(windows, target_os = "macos"));
        for p in [
            ".c3/context.MD",
            ".c3/Config.json",
            ".C3/CONTEXT.md",
            ".Collab/t/sessions.json",
            ".collab/t/Sessions.json",
        ] {
            assert_eq!(s.c3_writes(p), folded, "{p}");
        }
        assert_eq!(
            s.untracked_excludes.iter().all(|x| x.contains("icase")),
            folded
        );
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
