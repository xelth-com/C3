//! What git does not report as a change in a worktree: tracked files marked `skip-worktree` or
//! `assume-unchanged`, and permission bits git does not look at. A `--check` sees them, a checkout the
//! work is applied to does not get them. So they are compared by what is ON DISK - existence, kind,
//! content, mode - with what was there right before the worker; the flags only say where to look. A
//! path that git reported then and is hidden at any later look proves nothing for good, whoever hid it.

use super::*;

/// How many paths are kept by name. Above it nothing is compared and no check is taken as a proof.
const MAX_PATHS: usize = 10_000;
/// The largest hidden file that is read, and how much is read of all of them together.
const MAX_FILE: u64 = 64 << 20;
const MAX_TOTAL: u64 = 512 << 20;
/// How many hidden paths are compared with the commit before a worktree is removed (two runs of git each).
const MAX_COMPARED: usize = 1_000;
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
    /// Paths that were not hidden here and were found hidden at a later look.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    hidden_since: BTreeSet<String>,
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

/// `since`: the path is one of [`UnseenState::hidden_since`].
fn difference(path: &str, before: Option<&Unseen>, now: Option<&Unseen>, since: bool) -> String {
    let hidden_before = before.is_some_and(|b| !b.flags.is_empty());
    let what = match now {
        None if hidden_before => "was hidden from git and is not tracked any more".to_string(),
        _ if since && now.is_none_or(|n| n.flags.is_empty()) => {
            "was hidden from git for a while".to_string()
        }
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
const EMPTY_DIR: &str = "an empty directory";
const LINK: &str = "link:";
const SKIP_WORKTREE: &str = "skip-worktree";

impl UnseenState {
    /// The state of the worktree now. `before`: the one it will be compared with - its usual modes are
    /// taken, and what was hidden then is read again although it may not be hidden any more.
    pub(crate) fn read(wt_root: &Root, before: Option<&UnseenState>) -> Result<Self, String> {
        let listing = ls_files(wt_root)?;
        let mut entries = Vec::new();
        let mut counts: BTreeMap<(String, u32), usize> = BTreeMap::new();
        for (path, flags, git_mode) in listed(&listing) {
            let mode = match git_mode.as_str() {
                "100644" | "100755" => mode_on_disk(wt_root, path),
                _ => None,
            };
            if let Some(m) = mode {
                *counts.entry((git_mode.clone(), m)).or_default() += 1;
            }
            entries.push((path, flags, git_mode, mode));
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
    /// (empty: nothing), and the state now. A path hidden since then is named also when it is reported.
    pub(crate) fn changes(
        &self,
        wt_root: &Root,
        reported: &[String],
    ) -> Result<(Vec<String>, UnseenState), String> {
        let Some(now) = self.look(wt_root)? else {
            return Ok((vec![self.too_many.clone()], self.clone()));
        };
        if !now.too_many.is_empty() {
            return Ok((vec![now.too_many.clone()], now));
        }
        let reported: BTreeSet<&String> = reported.iter().collect();
        let mut different = self.hidden_by(&now);
        different.extend(
            self.all_paths(&now)
                .into_iter()
                .filter(|p| !reported.contains(p) && !same(self.paths.get(*p), now.paths.get(*p)))
                .cloned(),
        );
        Ok((self.words(&different, &now), now))
    }

    /// The paths that git reported at `self` and that were hidden at a look since then, now included, in
    /// words: what a check says is no proof for them.
    pub(crate) fn newly_hidden(&self, wt_root: &Root) -> Result<Vec<String>, String> {
        let Some(now) = self.look(wt_root)? else {
            return Ok(vec![self.too_many.clone()]);
        };
        if !now.too_many.is_empty() {
            return Ok(vec![now.too_many]);
        }
        Ok(self.words(&self.hidden_by(&now), &now))
    }

    /// The state to compare with after a run of the check, which found `found`, and in words what that run
    /// hid ([`UnseenState::newly_hidden`]). Only the content of a path that was hidden before the worker
    /// is taken over from the check, and only when it was as before right before that run.
    pub(crate) fn after_check(
        &self,
        wt_root: &Root,
        found: &UnseenState,
    ) -> Result<(UnseenState, Vec<String>), String> {
        let mut next = self.clone();
        let Some(left) = self.look(wt_root)? else {
            return Ok((next, vec![self.too_many.clone()]));
        };
        if let Some(why) = [found, &left]
            .map(|s| &s.too_many)
            .into_iter()
            .find(|w| !w.is_empty())
        {
            next.too_many = why.clone();
            return Ok((next, vec![why.clone()]));
        }
        next.hidden_since = self.hidden_by(found);
        next.hidden_since.extend(self.hidden_by(&left));
        for (path, was) in &mut next.paths {
            if was.flags.is_empty() || !same(self.paths.get(path), found.paths.get(path)) {
                continue;
            }
            if let Some(is) = left.paths.get(path) {
                was.disk = is.disk.clone();
            }
        }
        let words = self.words(&next.hidden_since, &left);
        Ok((next, words))
    }

    /// The state now, to compare with this one; `None`: this one compares with nothing.
    fn look(&self, wt_root: &Root) -> Result<Option<UnseenState>, String> {
        if !self.too_many.is_empty() {
            return Ok(None);
        }
        UnseenState::read(wt_root, Some(self)).map(Some)
    }

    /// [`Self::hidden_since`] and what is hidden in `now` and was not here.
    fn hidden_by(&self, now: &UnseenState) -> BTreeSet<String> {
        let hidden =
            |s: &UnseenState, p: &String| s.paths.get(p).is_some_and(|u| !u.flags.is_empty());
        let mut all = self.hidden_since.clone();
        all.extend(
            now.paths
                .keys()
                .filter(|p| hidden(now, p) && !hidden(self, p))
                .cloned(),
        );
        all
    }

    fn words(&self, paths: &BTreeSet<String>, now: &UnseenState) -> Vec<String> {
        let since = self.hidden_by(now);
        named(
            paths
                .iter()
                .map(|p| difference(p, self.paths.get(p), now.paths.get(p), since.contains(p))),
        )
    }

    fn all_paths<'a>(&'a self, other: &'a UnseenState) -> BTreeSet<&'a String> {
        self.paths.keys().chain(other.paths.keys()).collect()
    }
}

/// At most [`NAMED`] of them, and how many more there are.
fn named(all: impl ExactSizeIterator<Item = String>) -> Vec<String> {
    let more = all.len().saturating_sub(NAMED);
    let mut words: Vec<String> = all.take(NAMED).collect();
    if more > 0 {
        words.push(format!("and {more} more"));
    }
    words
}

fn ls_files(wt_root: &Root) -> Result<Vec<u8>, String> {
    let o = run_git_in_root(wt_root, &["ls-files", "-v", "-s", "-z"])?;
    if !o.status.success() {
        return Err(format!(
            "git ls-files failed ({}): {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(o.stdout)
}

/// Path, flags in words and mode in git of each entry of [`ls_files`]
/// (`<tag> <mode> <object> <stage>\t<path>`).
fn listed(listing: &[u8]) -> impl Iterator<Item = (&[u8], String, String)> {
    listing.split(|b| *b == 0).filter_map(|entry| {
        let tab = entry.iter().position(|b| *b == b'\t')?;
        let head = String::from_utf8_lossy(&entry[..tab]);
        let mut head = head.split(' ');
        let (tag, git_mode) = (head.next()?, head.next()?);
        let mut flags = Vec::new();
        if tag.eq_ignore_ascii_case("s") {
            flags.push(SKIP_WORKTREE);
        }
        if tag.starts_with(|c: char| c.is_ascii_lowercase()) {
            flags.push("assume-unchanged");
        }
        Some((&entry[tab + 1..], flags.join(", "), git_mode.to_string()))
    })
}

/// What the worktree of `row` holds that git may not report and that was not carried over: the hidden
/// paths whose content is neither the one the run started from nor a verified one of the worker's, and any
/// tracked file whose execute bit is another one. In words; empty: nothing, the worktree may go.
pub(super) fn held_back(wt_root: &Root, row: &TrustedRunRecord) -> Result<Vec<String>, String> {
    let before = row.unseen_before.as_ref().filter(|b| b.too_many.is_empty());
    let was = |p: &str| {
        before
            .and_then(|b| b.paths.get(p))
            .filter(|u| !u.flags.is_empty())
    };
    let mut hidden: BTreeMap<&[u8], (String, String)> = BTreeMap::new();
    let mut other_mode: Vec<(&[u8], u32)> = Vec::new();
    let listing = ls_files(wt_root)?;
    for (path, flags, git_mode) in listed(&listing) {
        if !flags.is_empty() || std::str::from_utf8(path).is_ok_and(|p| was(p).is_some()) {
            hidden.insert(path, (flags, git_mode));
        } else if let Some(mode) = other_executable(wt_root, before, path, &git_mode) {
            other_mode.push((path, mode));
        }
    }
    let (mut budget, mut compared, mut held) = (MAX_TOTAL, 0usize, Vec::new());
    for (raw, (flags, git_mode)) in hidden {
        let shown = String::from_utf8_lossy(raw);
        let Ok(path) = std::str::from_utf8(raw) else {
            held.push(format!("`{shown}`: its name is not UTF-8"));
            continue;
        };
        let disk = match on_disk(wt_root, path, &mut budget) {
            Ok(disk) => disk,
            Err(why) => {
                held.push(format!("`{shown}`: {why}"));
                continue;
            }
        };
        let known = [
            was(path).map(|u| &u.disk),
            row.verified_fingerprints.get(path),
            row.overlay_fingerprints.get(path),
            row.left_by_check.get(path),
        ];
        if known.into_iter().flatten().any(|k| *k == disk) {
            continue;
        }
        // nobody knows the state before (a run of an earlier version): a sparse checkout looks like this
        if disk == ABSENT && before.is_none() && flags.contains(SKIP_WORKTREE) {
            continue;
        }
        // a submodule that is not checked out
        if git_mode == "160000" && disk == EMPTY_DIR {
            continue;
        }
        compared += 1;
        if compared > MAX_COMPARED {
            held.push(format!(
                "more than {MAX_COMPARED} hidden paths, too many to compare"
            ));
            break;
        }
        if !is_base(wt_root, &row.base_head, path, &disk)? {
            let what = if disk == ABSENT { "removed" } else { "changed" };
            held.push(format!("`{shown}`: {what} on disk"));
        }
    }
    // an executable bit that git was told not to look at; one it reported is in the verified fingerprint
    for (raw, mode) in other_mode {
        let carried = std::str::from_utf8(raw).ok().is_some_and(|path| {
            let known = [
                row.verified_fingerprints.get(path),
                row.overlay_fingerprints.get(path),
                row.left_by_check.get(path),
            ];
            known.iter().any(Option::is_some)
                && fingerprint_in(wt_root, path)
                    .is_ok_and(|fp| known.into_iter().flatten().any(|k| *k == fp))
        });
        if !carried {
            let shown = String::from_utf8_lossy(raw);
            held.push(format!("`{shown}`: mode {mode:04o} on disk"));
        }
    }
    Ok(named(held.into_iter()))
}

/// The mode of `path` on disk when its owner's execute bit, the one git keeps, is not the one it had
/// before the worker (nobody knows that one: not the one in git).
fn other_executable(
    wt_root: &Root,
    before: Option<&UnseenState>,
    path: &[u8],
    git_mode: &str,
) -> Option<u32> {
    if !matches!(git_mode, "100644" | "100755") {
        return None;
    }
    let mode = mode_on_disk(wt_root, path)?;
    let was = before.and_then(|b| {
        let own = b.paths.get(String::from_utf8_lossy(path).as_ref());
        match own.and_then(|u| u.disk.strip_prefix("mode ")) {
            Some(m) => u32::from_str_radix(m, 8).ok(),
            None => b.usual.get(git_mode).copied(),
        }
    });
    let executable = was.map_or(git_mode == "100755", |m| m & 0o100 != 0);
    ((mode & 0o100 != 0) != executable).then_some(mode)
}

/// Whether what is at `path` (`disk`, of [`on_disk`]) is what commit `base` has there.
fn is_base(wt_root: &Root, base: &str, path: &str, disk: &str) -> Result<bool, String> {
    let Some(in_base) = tree_entry_in(wt_root, base, path)? else {
        return Ok(disk == ABSENT);
    };
    if let Some(target) = disk.strip_prefix(LINK) {
        let blob = run_git_in_root(wt_root, &["cat-file", "blob", &in_base.blob])?;
        return Ok(in_base.mode == "120000"
            && blob.status.success()
            && c3_core::sha256_hex(&blob.stdout) == target);
    }
    let Some((bytes, mode)) = read_bytes_and_mode_under_root(wt_root, path).ok().flatten() else {
        return Ok(false);
    };
    let git_mode = git_mode_of_fingerprint(&format_raw_fingerprint(&bytes, mode));
    Ok(git_mode.is_none_or(|m| m == in_base.mode)
        && hash_bytes_for_path_in(wt_root, path, &bytes)? == in_base.blob)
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
            Ok(format!("{LINK}{to}"))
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
            Ok(true) => Ok(EMPTY_DIR.to_string()),
            Ok(false) => Err("a directory with something in it".to_string()),
            Err(e) => Err(format!("a directory that cannot be read ({e})")),
        },
        Some(_) => Err("not a regular file".to_string()),
    }
}
