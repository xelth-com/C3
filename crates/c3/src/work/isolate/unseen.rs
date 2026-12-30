//! What git does not report as a change in a worktree: tracked files marked `skip-worktree` or
//! `assume-unchanged`, and permission bits git does not look at. A `--check` sees them, a checkout the
//! work is applied to does not get them. So they are compared by what is ON DISK - existence, kind,
//! content, mode - with what was there right before the worker; the flags only say where to look.

use super::*;

/// How many paths are kept by name. Above it nothing is compared and no check is taken as a proof.
const MAX_PATHS: usize = 10_000;
/// The largest hidden file that is read, and how much is read of all of them together.
const MAX_FILE: u64 = 64 << 20;
const MAX_TOTAL: u64 = 512 << 20;
/// How many differences a message names.
const NAMED: usize = 5;
/// A path that could not be looked at: never equal to anything, itself included.
const UNKNOWN: &str = "unknown: ";

/// One path of an [`UnseenState`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unseen {
    /// `skip-worktree`, `assume-unchanged`; empty for a path that is here for its mode alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    flags: String,
    /// What is on disk: the fingerprint of a hidden path, `mode 0600` for another one.
    disk: String,
}

/// The state of a worktree where git does not look.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnseenState {
    /// The mode most files have on disk, by their mode in git. Only a path with another one is listed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    usual: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    paths: BTreeMap<String, Unseen>,
    /// Why nothing was compared; empty otherwise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    too_many: String,
}

/// Whether `now` is what `before` was, by what is on disk. A path that is hidden only since then is
/// different: nobody knows what was on disk when git still looked.
fn same(before: Option<&Unseen>, now: Option<&Unseen>) -> bool {
    match (before, now) {
        (None, None) => true,
        (Some(b), Some(n)) => {
            b.disk == n.disk
                && !n.disk.starts_with(UNKNOWN)
                && (!b.flags.is_empty() || n.flags.is_empty())
        }
        _ => false,
    }
}

fn difference(path: &str, before: Option<&Unseen>, now: Option<&Unseen>) -> String {
    let hidden_before = before.is_some_and(|b| !b.flags.is_empty());
    let what = match now {
        None if hidden_before => "was hidden from git and is not tracked any more".to_string(),
        None => "has another mode on disk than before".to_string(),
        Some(n) => {
            let on_disk = match n.disk.strip_prefix(UNKNOWN) {
                Some(why) => why.to_string(),
                None if n.disk == ABSENT => "removed on disk".to_string(),
                None if n.disk.starts_with("mode ") => format!("{} on disk", n.disk),
                None if hidden_before => "changed on disk".to_string(),
                None => String::new(),
            };
            match (n.flags.as_str(), on_disk.as_str()) {
                ("", _) if hidden_before => format!("was hidden from git, {on_disk}"),
                ("", _) => on_disk,
                (flags, "") => flags.to_string(),
                (flags, _) => format!("{flags}, {on_disk}"),
            }
        }
    };
    format!("`{path}`: {what}")
}

const ABSENT: &str = "<absent>";

impl UnseenState {
    /// The state of the worktree now. `before`: the one it will be compared with - its usual modes are
    /// taken, and what was hidden then is read again although it may not be hidden any more.
    pub(crate) fn read(wt_root: &Root, before: Option<&UnseenState>) -> Result<Self, String> {
        let o = run_git_in_root(wt_root, &["ls-files", "-v", "-s", "-z"])?;
        if !o.status.success() {
            return Err(format!(
                "git ls-files failed ({}): {}",
                o.status,
                String::from_utf8_lossy(&o.stderr).trim()
            ));
        }
        let mut entries = Vec::new();
        let mut counts: BTreeMap<(String, u32), usize> = BTreeMap::new();
        // `<tag> <mode> <object> <stage>\t<path>`
        for entry in o.stdout.split(|b| *b == 0) {
            let Some(tab) = entry.iter().position(|b| *b == b'\t') else {
                continue;
            };
            let (head, path) = (String::from_utf8_lossy(&entry[..tab]), &entry[tab + 1..]);
            let mut head = head.split(' ');
            let (tag, git_mode) = (head.next().unwrap_or(""), head.next().unwrap_or(""));
            let mut flags = Vec::new();
            if tag.eq_ignore_ascii_case("s") {
                flags.push("skip-worktree");
            }
            if tag.starts_with(|c: char| c.is_ascii_lowercase()) {
                flags.push("assume-unchanged");
            }
            let mode = match git_mode {
                "100644" | "100755" => mode_on_disk(wt_root, path),
                _ => None,
            };
            if let Some(m) = mode {
                *counts.entry((git_mode.to_string(), m)).or_default() += 1;
            }
            entries.push((path, flags.join(", "), git_mode.to_string(), mode));
        }
        let mut state = UnseenState::default();
        match before {
            Some(b) => state.usual = b.usual.clone(),
            None => {
                let mut most = BTreeMap::new();
                for ((git_mode, m), n) in counts {
                    let best = most.entry(git_mode).or_insert((n, m));
                    if n > best.0 {
                        *best = (n, m);
                    }
                }
                state.usual = most.into_iter().map(|(g, (_, m))| (g, m)).collect();
            }
        }
        let mut budget = MAX_TOTAL;
        for (raw, flags, git_mode, mode) in entries {
            let path = String::from_utf8_lossy(raw).into_owned();
            let was_hidden = before
                .and_then(|b| b.paths.get(&path))
                .is_some_and(|u| !u.flags.is_empty());
            let disk = if !flags.is_empty() || was_hidden {
                match std::str::from_utf8(raw) {
                    Ok(rel) => on_disk(wt_root, rel, &mut budget)
                        .unwrap_or_else(|why| format!("{UNKNOWN}{why}")),
                    Err(_) => format!("{UNKNOWN}its name is not UTF-8"),
                }
            } else {
                match mode.filter(|m| state.usual.get(&git_mode) != Some(m)) {
                    Some(m) => format!("mode {m:04o}"),
                    None => continue,
                }
            };
            state.paths.insert(path, Unseen { flags, disk });
            if state.paths.len() > MAX_PATHS {
                return Ok(UnseenState {
                    too_many: format!(
                        "more than {MAX_PATHS} tracked paths are hidden from git or have a mode of their own, too many to compare"
                    ),
                    ..Default::default()
                });
            }
        }
        Ok(state)
    }

    /// What is different in the worktree since `self` and in no list of `reported` changes, in words
    /// (empty: nothing), and the state now.
    pub(crate) fn changes(
        &self,
        wt_root: &Root,
        reported: &[String],
    ) -> Result<(Vec<String>, UnseenState), String> {
        if !self.too_many.is_empty() {
            return Ok((vec![self.too_many.clone()], self.clone()));
        }
        let now = UnseenState::read(wt_root, Some(self))?;
        if !now.too_many.is_empty() {
            return Ok((vec![now.too_many.clone()], now));
        }
        let reported: BTreeSet<&String> = reported.iter().collect();
        let different: Vec<&String> = self
            .all_paths(&now)
            .into_iter()
            .filter(|p| !reported.contains(p) && !same(self.paths.get(*p), now.paths.get(*p)))
            .collect();
        let mut words: Vec<String> = different
            .iter()
            .take(NAMED)
            .map(|p| difference(p, self.paths.get(*p), now.paths.get(*p)))
            .collect();
        if different.len() > NAMED {
            words.push(format!("and {} more", different.len() - NAMED));
        }
        Ok((words, now))
    }

    /// The state to compare with after a run of the check, which found `found` and left what is there
    /// now: what the check itself did is not the worker's; what was different before it stays so.
    pub(crate) fn after_check(
        &self,
        wt_root: &Root,
        found: &UnseenState,
    ) -> Result<UnseenState, String> {
        if !self.too_many.is_empty() || !found.too_many.is_empty() {
            return Ok(self.clone());
        }
        let left = UnseenState::read(wt_root, Some(self))?;
        if !left.too_many.is_empty() {
            return Ok(left);
        }
        let mut next = self.clone();
        for path in self.all_paths(found).into_iter().chain(left.paths.keys()) {
            if same(self.paths.get(path), found.paths.get(path)) {
                match left.paths.get(path) {
                    Some(u) => next.paths.insert(path.clone(), u.clone()),
                    None => next.paths.remove(path),
                };
            }
        }
        Ok(next)
    }

    fn all_paths<'a>(&'a self, other: &'a UnseenState) -> BTreeSet<&'a String> {
        self.paths.keys().chain(other.paths.keys()).collect()
    }
}

#[cfg(unix)]
fn mode_on_disk(wt_root: &Root, path: &[u8]) -> Option<u32> {
    use std::os::unix::ffi::OsStrExt;
    read_unix_mode(&wt_root.path().join(OsStr::from_bytes(path)))
}

#[cfg(not(unix))]
fn mode_on_disk(_wt_root: &Root, _path: &[u8]) -> Option<u32> {
    None
}

/// What is at `rel`: nothing, a file with its content and mode, a link with its target, or an empty
/// directory. `Err`: it cannot be said.
fn on_disk(wt_root: &Root, rel: &str, budget: &mut u64) -> Result<String, String> {
    use std::io::Read;
    let (dir, leaf) = match wt_root.open_parent(Path::new(rel), false) {
        Ok(pair) => pair,
        Err(e) if matches!(e.why, contain::Step::Missing) => return Ok(ABSENT.to_string()),
        Err(e) => return Err(format!("its directory {}", e.why)),
    };
    match contain::entry(&dir, &leaf).map_err(|e| format!("cannot be inspected ({e})"))? {
        None => Ok(ABSENT.to_string()),
        Some(Kind::Link { symlink: true, .. }) => {
            let to = dir
                .read_link_contents(&leaf)
                .map_err(|e| format!("a link that cannot be read ({e})"))?;
            let to = c3_core::sha256_hex(to.as_os_str().as_encoded_bytes());
            Ok(format!("link:{to}"))
        }
        Some(Kind::File) => {
            let f = contain::open_file_in(&dir, &leaf).map_err(|e| e.to_string())?;
            let meta = f.metadata().map_err(|e| e.to_string())?;
            #[cfg(unix)]
            let mode = {
                use cap_std::fs::MetadataExt;
                Some(meta.mode() & 0o7777)
            };
            #[cfg(not(unix))]
            let mode = None;
            let limit = MAX_FILE.min(*budget);
            let too_big = || "too big to compare".to_string();
            if meta.len() > limit {
                return Err(too_big());
            }
            let mut bytes = Vec::new();
            f.take(limit + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("could not be read ({e})"))?;
            if bytes.len() as u64 > limit {
                return Err(too_big());
            }
            *budget -= bytes.len() as u64;
            Ok(format_raw_fingerprint(&bytes, mode))
        }
        Some(Kind::Dir) => match dir.read_dir(&leaf).map(|mut d| d.next().is_none()) {
            Ok(true) => Ok("an empty directory".to_string()),
            Ok(false) => Err("a directory with something in it".to_string()),
            Err(e) => Err(format!("a directory that cannot be read ({e})")),
        },
        Some(_) => Err("not a regular file".to_string()),
    }
}
