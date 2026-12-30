//! (0.4.0) Tracked files whose changes git does not report, so that no finish leaves one out in silence: an
//! entry marked `assume-unchanged` or `skip-worktree`, and with `core.fileMode=false` an executable bit.
//! Nothing here changes a mark or the index.

use std::path::Path;

use super::git::git_with_input;

/// An index entry marked `skip-worktree` that has no file is what a sparse checkout looks like.
const SPARSE: [&str; 2] = ["S", "s"];

/// The tracked files that differ from the index although git was told not to look.
pub fn changed(repo_root: &Path) -> Result<Vec<String>, String> {
    let listed = git_with_input(repo_root, &["ls-files", "-v", "-s", "-z"], b"")?;
    // where git is told that the disk keeps no executable bit, it may be right
    let bits = !cfg!(windows)
        && git_with_input(repo_root, &["config", "--bool", "core.fileMode"], b"")
            .is_ok_and(|o| o.starts_with(b"false"));
    let (mut out, mut other_mode, mut modes) = (Vec::new(), Vec::new(), [false; 2]);
    // `<tag> <mode> <object> <stage>\t<path>`
    for entry in String::from_utf8_lossy(&listed).split('\0') {
        let Some((head, path)) = entry.split_once('\t') else {
            continue;
        };
        let head: Vec<&str> = head.split(' ').collect();
        let [tag, mode, object, ..] = head[..] else {
            continue;
        };
        let marked = SPARSE.contains(&tag) || tag.starts_with(|c: char| c.is_ascii_lowercase());
        if mode == SUBMODULE || !(marked || bits) {
            continue;
        }
        let file = repo_root.join(path);
        let meta = std::fs::symlink_metadata(&file);
        if marked && differs(repo_root, path, &file, &meta, mode, object) {
            let gone = meta
                .as_ref()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
            if !(gone && SPARSE.contains(&tag)) {
                out.push(path.to_string());
                continue;
            }
        }
        if let Some(x) = meta.ok().filter(|_| bits).and_then(|m| executable(&m)) {
            modes[usize::from(x)] = true;
            if x != (mode == "100755") {
                other_mode.push(path.to_string());
            }
        }
    }
    // files of both kinds show that the disk keeps the bit; where all are alike it is asked
    if !other_mode.is_empty() && (modes == [true; 2] || keeps_bits(repo_root)) {
        out.extend(other_mode);
    }
    out.sort();
    Ok(out)
}

/// Whether the disk keeps an executable bit, tried on a file of its own, as `git init` does. When it cannot be
/// tried the answer is yes: a change named for nothing is better than one kept quiet.
fn keeps_bits(repo_root: &Path) -> bool {
    let git_dir = repo_root.join(".git");
    let dir = match std::fs::symlink_metadata(&git_dir) {
        Ok(m) if m.is_dir() => git_dir,
        // a linked worktree: its git directory may lie on another disk
        _ => repo_root.to_path_buf(),
    };
    let probe = dir.join(format!(".c3-mode-{}", uuid::Uuid::new_v4().simple()));
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe);
    let Ok(file) = made else { return true };
    let kept = [true, false].into_iter().all(|x| set_executable(&file, x));
    drop(file);
    let _ = std::fs::remove_file(&probe);
    kept
}

/// Whether the file has the bit as asked after it was set so.
#[cfg(unix)]
fn set_executable(f: &std::fs::File, x: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::Permissions::from_mode(if x { 0o700 } else { 0o600 });
    f.set_permissions(mode).is_ok() && f.metadata().is_ok_and(|m| executable(&m) == Some(x))
}

#[cfg(not(unix))]
fn set_executable(_: &std::fs::File, _: bool) -> bool {
    false
}

const SUBMODULE: &str = "160000";
const LINK: &str = "120000";

/// Whether the file is not what the index has. One that cannot be read differs.
fn differs(
    repo_root: &Path,
    path: &str,
    file: &Path,
    meta: &std::io::Result<std::fs::Metadata>,
    mode: &str,
    object: &str,
) -> bool {
    let Ok(meta) = meta else { return true };
    let now = if meta.is_symlink() {
        if mode != LINK {
            return true;
        }
        let Ok(target) = std::fs::read_link(file) else {
            return true;
        };
        let target = target.to_string_lossy().into_owned();
        git_with_input(repo_root, &["hash-object", "--stdin"], target.as_bytes())
    } else if meta.is_file() {
        if executable(meta).is_some_and(|x| mode != LINK && x != (mode == "100755")) {
            return true;
        }
        // with the filters of the path, as `git add` would read it
        git_with_input(repo_root, &["hash-object", "--", path], b"")
    } else {
        return true;
    };
    now.map_or(true, |o| String::from_utf8_lossy(&o).trim() != object)
}

/// The owner's executable bit, which is the one git keeps; `None` where the system has none.
#[cfg(unix)]
fn executable(m: &std::fs::Metadata) -> Option<bool> {
    use std::os::unix::fs::PermissionsExt;
    m.is_file().then(|| m.permissions().mode() & 0o100 != 0)
}

#[cfg(not(unix))]
fn executable(_: &std::fs::Metadata) -> Option<bool> {
    None
}
