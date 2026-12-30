//! The git write/read commands `c3 finish` needs. `c3 finish` is the only path that writes git
//! refs/commits (the one exception to "C3 never commits"). It is NOT the only path that touches
//! git's object store: `c3 work` runs `git hash-object -w` to write loose objects for its
//! `patch.diff` baseline (see `work::record`), which creates dangling objects but no ref and no
//! commit. Every other code path reads git read-only.

use std::path::Path;
use std::process::Command;

/// Run `git -C <repo> <args>`, returning `(success, stdout_bytes, stderr_string)`.
fn git(repo_root: &Path, args: &[&str]) -> Result<(bool, Vec<u8>, String), String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()
        .map_err(|e| format!("git {}: {e}", args.first().copied().unwrap_or("")))?;
    Ok((
        out.status.success(),
        out.stdout,
        String::from_utf8_lossy(&out.stderr).trim().to_string(),
    ))
}

/// The output of a git command that reads `input`; `Err` when it fails.
pub(super) fn git_with_input(
    repo_root: &Path,
    args: &[&str],
    input: &[u8],
) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let failed = |e: String| format!("git {} failed: {e}", args[0]);
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| failed(e.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        // a command that does not read it has ended by itself
        let _ = stdin.write_all(input);
    }
    let out = child
        .wait_with_output()
        .map_err(|e| failed(e.to_string()))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(failed(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

/// The one id a git command prints.
fn id(repo_root: &Path, args: &[&str]) -> Result<String, String> {
    let out = git_with_input(repo_root, args, b"")?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// The id of the tree a commit of the index as it is now would have.
pub fn index_tree(repo_root: &Path) -> Result<String, String> {
    id(repo_root, &["write-tree"])
}

/// The id of the tree without a file: what the first commit is compared with.
pub fn empty_tree(repo_root: &Path) -> Result<String, String> {
    id(repo_root, &["hash-object", "-t", "tree", "--stdin"])
}

/// The parents of a commit.
pub fn parents(repo_root: &Path, commit: &str) -> Result<Vec<String>, String> {
    let line = id(repo_root, &["rev-list", "--parents", "-n", "1", commit])?;
    Ok(line.split(' ').skip(1).map(str::to_string).collect())
}

/// The commits from `old` (`None`: there was none) to `new`, the first one first, each on top of the one
/// before; what a merge brought in is part of the merge. `Err` when `new` does not stand on `old`.
pub fn commits_since(
    repo_root: &Path,
    old: Option<&str>,
    new: &str,
) -> Result<Vec<String>, String> {
    let mut args = vec!["rev-list", "--first-parent", "--reverse", new];
    let not_old = old.map(|o| format!("^{o}"));
    args.extend(not_old.as_deref());
    let out = id(repo_root, &args)?;
    let commits: Vec<String> = out.lines().map(str::to_string).collect();
    match commits.first() {
        Some(c) if parents(repo_root, c)?.first().map(String::as_str) == old => Ok(commits),
        _ => Err("HEAD does not stand on the commit it stood on before".to_string()),
    }
}

/// The message of a commit.
pub fn message_of(repo_root: &Path, commit: &str) -> Result<String, String> {
    id(repo_root, &["log", "-1", "--format=%B", commit])
}

/// Set HEAD's branch back from `commit` to `old` (`None`: there was no commit), index and files untouched.
/// git does it only while HEAD still is `commit`.
pub fn take_back(repo_root: &Path, commit: &str, old: Option<&str>) -> Result<(), String> {
    let why = "c3 finish: commit taken back";
    match old {
        Some(old) => id(repo_root, &["update-ref", "-m", why, "HEAD", old, commit]),
        None => id(repo_root, &["update-ref", "-m", why, "-d", "HEAD", commit]),
    }
    .map(|_| ())
}

/// `git status --porcelain=v1 -z` raw bytes.
pub fn status_porcelain_z(repo_root: &Path) -> Result<Vec<u8>, String> {
    let (ok, stdout, err) = git(repo_root, &["status", "--porcelain=v1", "-z"])?;
    if ok {
        Ok(stdout)
    } else {
        Err(format!("git status failed: {err}"))
    }
}

/// `git add -A` (honours `.gitignore`).
pub fn add_all(repo_root: &Path) -> Result<(), String> {
    let (ok, _, err) = git(repo_root, &["add", "-A"])?;
    if ok {
        Ok(())
    } else {
        Err(format!("git add -A failed: {err}"))
    }
}

/// `git add -u`: the changes and deletions of the files git already knows, no untracked file.
pub fn add_tracked(repo_root: &Path) -> Result<(), String> {
    let (ok, _, err) = git(repo_root, &["add", "-u"])?;
    if ok {
        Ok(())
    } else {
        Err(format!("git add -u failed: {err}"))
    }
}

/// `git add -- <paths>`, each path (a file or a folder, relative to `repo_root`) taken as it is
/// written: no glob, no pathspec magic. With `dry_run` nothing is staged - a path that does not
/// exist or is ignored is an error either way.
pub fn add_paths(repo_root: &Path, paths: &[String], dry_run: bool) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args: Vec<&str> = vec!["--literal-pathspecs", "add"];
    if dry_run {
        args.push("--dry-run");
    }
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    let (ok, _, err) = git(repo_root, &args)?;
    if ok {
        Ok(())
    } else {
        Err(format!("cannot add the named path(s): {err}"))
    }
}

/// The NUL-separated paths a read-only git command prints.
fn paths_z(repo_root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let (ok, stdout, err) = git(repo_root, args)?;
    if !ok {
        return Err(format!("git {} failed: {err}", args[0]));
    }
    Ok(String::from_utf8_lossy(&stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| p.replace('\\', "/"))
        .collect())
}

/// The untracked files that no ignore rule covers, each by its own path (whatever
/// `status.showUntrackedFiles` says; a nested repository is one entry, `dir/`).
pub fn untracked(repo_root: &Path) -> Result<Vec<String>, String> {
    paths_z(
        repo_root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )
}

/// The tracked files whose working-tree state is not in the index.
pub fn unstaged_changes(repo_root: &Path) -> Result<Vec<String>, String> {
    paths_z(repo_root, &["diff", "--name-only", "-z"])
}

/// Unstage `paths` from the index. Uses `git reset -q -- <paths>`; on an unborn branch
/// (no HEAD yet) it falls back to `git rm --cached`.
pub fn unstage(repo_root: &Path, paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut args: Vec<&str> = vec!["reset", "-q", "--"];
    for p in paths {
        args.push(p.as_str());
    }
    let (ok, _, _) = git(repo_root, &args)?;
    if ok {
        return Ok(());
    }
    // Unborn branch: reset against a missing HEAD fails; drop the entries instead.
    let mut args: Vec<&str> = vec!["rm", "--cached", "-q", "--force", "--"];
    for p in paths {
        args.push(p.as_str());
    }
    let (ok, _, err) = git(repo_root, &args)?;
    if ok {
        Ok(())
    } else {
        Err(format!("could not unstage: {err}"))
    }
}

/// The staged changes as `(status_char, path)` from `git diff --cached --name-status -z`.
/// For a rename/copy the NEW path is reported.
pub fn staged_name_status(repo_root: &Path) -> Result<Vec<(char, String)>, String> {
    name_status(repo_root, &["--cached"])
}

/// What differs between two trees (or commits), as [`staged_name_status`] lists it.
pub fn changes(repo_root: &Path, from: &str, to: &str) -> Result<Vec<(char, String)>, String> {
    name_status(repo_root, &[from, to])
}

/// [`changes`] with a rename as what it is for each path: one deleted, one added.
pub fn changes_by_path(
    repo_root: &Path,
    from: &str,
    to: &str,
) -> Result<Vec<(char, String)>, String> {
    name_status(repo_root, &["--no-renames", from, to])
}

fn name_status(repo_root: &Path, of: &[&str]) -> Result<Vec<(char, String)>, String> {
    let args = [&["diff", "--name-status", "-z"], of].concat();
    let (ok, stdout, err) = git(repo_root, &args)?;
    if !ok {
        return Err(format!("git diff failed: {err}"));
    }
    let s = String::from_utf8_lossy(&stdout);
    let mut it = s.split('\0').filter(|t| !t.is_empty());
    let mut out = Vec::new();
    while let Some(status) = it.next() {
        let c = status.chars().next().unwrap_or('?');
        if c == 'R' || c == 'C' {
            // old, then new — report the new path.
            let _old = it.next();
            if let Some(new) = it.next() {
                out.push((c, new.replace('\\', "/")));
            }
        } else if let Some(path) = it.next() {
            out.push((c, path.replace('\\', "/")));
        }
    }
    Ok(out)
}

/// `git commit -m <message>` (with `--allow-empty` when `allow_empty`).
pub fn commit(repo_root: &Path, message: &str, allow_empty: bool) -> Result<(), String> {
    let mut args: Vec<&str> = vec!["commit", "-m", message];
    if allow_empty {
        args.push("--allow-empty");
    }
    let (ok, _, err) = git(repo_root, &args)?;
    if ok {
        Ok(())
    } else {
        Err(format!("git commit failed: {err}"))
    }
}

/// `git rev-parse HEAD`, trimmed, or `None`.
pub fn head(repo_root: &Path) -> Option<String> {
    let (ok, stdout, _) = git(repo_root, &["rev-parse", "HEAD"]).ok()?;
    if !ok {
        return None;
    }
    let s = String::from_utf8_lossy(&stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_status_parses_renames_and_plain_entries() {
        // "M\0a.rs\0R100\0old.rs\0new.rs\0A\0b.rs\0"
        let mut buf = Vec::new();
        for tok in ["M", "a.rs", "R100", "old.rs", "new.rs", "A", "b.rs"] {
            buf.extend_from_slice(tok.as_bytes());
            buf.push(0);
        }
        let s = String::from_utf8_lossy(&buf);
        let mut it = s.split('\0').filter(|t| !t.is_empty());
        let mut out = Vec::new();
        while let Some(status) = it.next() {
            let c = status.chars().next().unwrap_or('?');
            if c == 'R' || c == 'C' {
                let _ = it.next();
                if let Some(new) = it.next() {
                    out.push((c, new.to_string()));
                }
            } else if let Some(p) = it.next() {
                out.push((c, p.to_string()));
            }
        }
        assert_eq!(
            out,
            vec![
                ('M', "a.rs".to_string()),
                ('R', "new.rs".to_string()),
                ('A', "b.rs".to_string()),
            ]
        );
    }
}
