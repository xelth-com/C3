//! (0.2.5 D4) Contained file operations: what C3 writes, reads, walks and removes INSIDE a
//! directory it must never leave - a reviewer's throwaway worktree, the repository, a task's
//! handoffs - happens relative to an open directory handle ([`cap_std::fs::Dir`]), never by a path
//! name that was checked earlier and then resolved again (findings F32-1, F24-1, F29-2, F18-5,
//! F27-2, F16-5, F13-9, F28-1: "checked by path name, then used by path name").
//!
//! A root is opened ONCE ([`Root`]) and verified on that handle; every later step is relative to an
//! open handle:
//!
//! * a path below a root is opened ONE COMPONENT AT A TIME, each relative to its parent's handle
//!   and without following it ([`open_child`]): a component that is a link - a symlink, a junction,
//!   any other Windows reparse point (C3's rule: every reparse point counts as a link) - refuses,
//!   even one that would stay inside the root;
//! * a file is read through a handle opened without following it, verified to be a regular file
//!   on that handle ([`read_file_in`]);
//! * a file is written to a NEW temporary name in its directory (an exclusive create relative to the
//!   directory's handle) and published by a rename relative to the same handle, replacing nothing but
//!   a regular file; whatever this call created is removed through the same handle on failure, and
//!   a failed removal is reported ([`publish`]);
//! * (F57-10, F02-2) a file a person may edit by hand at the same time is published by an atomic
//!   EXCHANGE of the temporary file and the file instead ([`publish_exchange`]): the version it
//!   displaced is read back and kept next to the file when it is not the one the edit was computed
//!   from - an edit saved during the write is never lost;
//! * a tree is walked without ever descending into a link ([`walk_links`]) and removed through the
//!   handles ([`remove_contents`], [`remove_root`]).
//!
//! What holds it on each platform (proved by `cap_std_refuses_a_link_as_a_path_component`):
//! on Linux and macOS cap-std's operations are the `*at` system calls on the directory's file
//! descriptor (`openat` with `O_NOFOLLOW`, `mkdirat`, `renameat`, `unlinkat`), so a component that
//! is renamed or replaced after it was opened cannot redirect them - they complete in the directory
//! that was opened. On Windows a file is created and opened relative to the directory handle
//! (`NtCreateFile` with a root directory); cap-std opens every directory WITHOUT
//! `FILE_SHARE_DELETE`, so while C3 holds a directory's handle neither that directory nor any of its
//! ancestors can be renamed or deleted (the system refuses with a sharing violation / access
//! denied) - the path the remaining operations (rename, remove, create a directory) are built from
//! cannot name another directory meanwhile. A junction or directory symlink in a component is
//! refused there by the no-follow open (`ERROR_STOPPED_ON_SYMLINK`), and cap-std refuses to resolve
//! a junction even when asked to follow (its target is absolute: "a path led outside of the
//! filesystem").
//!
//! The race tests drive [`race_point`]: a test-only hook ([`RACE_HOOK`], `c3_core::test_hooks`)
//! that swaps a directory for a link at a named point between validation and use.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Component, Path, PathBuf};

use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt, OpenOptionsMaybeDirExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, File, Metadata, OpenOptions};

/// (0.2.5 D4) The race hook (test mode, or a thread hook of an in-process test): one line per swap,
/// `<point>|<directory>|<link target>` - when the operation reaches `<point>`, `<directory>` is
/// renamed aside (to `<name>.c3-race-orig`) and a link to `<link target>` is made in its place (a
/// junction on Windows, a symlink elsewhere). On Windows the rename fails while C3 holds the
/// directory's handle, which is the protection; the test reads which of the two happened.
/// (F57-10, F02-2) A line `<point>|write:<file>|<text>` instead writes `<text>` to `<file>` in
/// place when the operation reaches `<point>` - an editor's save landing at that moment.
pub(crate) const RACE_HOOK: &str = "CODEX_CONSULT_TEST_CONTAIN_RACE";

/// Windows' `FILE_ATTRIBUTE_REPARSE_POINT`.
#[cfg(windows)]
const ATTR_REPARSE: u32 = 0x400;
/// Windows' `FILE_ATTRIBUTE_DIRECTORY`.
#[cfg(windows)]
const ATTR_DIRECTORY: u32 = 0x10;

/// What an entry is, read without following it (metadata through its parent's handle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A link: a symlink, or on Windows any reparse point. `symlink`: Rust's `is_symlink` (on
    /// Windows a name-surrogate reparse point - a symlink or a junction); `dir`: it carries the
    /// directory attribute (Windows: removed with `remove_dir`).
    Link {
        symlink: bool,
        dir: bool,
    },
    Dir,
    File,
    Other,
}

/// [`Kind`] of metadata read without following the entry.
pub(crate) fn kind_of(m: &Metadata) -> Kind {
    let symlink = m.file_type().is_symlink();
    #[cfg(windows)]
    let (reparse, dir_attr) = {
        use cap_std::fs::MetadataExt;
        let a = m.file_attributes();
        (a & ATTR_REPARSE != 0, a & ATTR_DIRECTORY != 0)
    };
    #[cfg(not(windows))]
    let (reparse, dir_attr) = (false, false);
    if symlink || reparse {
        Kind::Link {
            symlink,
            dir: dir_attr,
        }
    } else if m.is_dir() {
        Kind::Dir
    } else if m.is_file() {
        Kind::File
    } else {
        Kind::Other
    }
}

/// The entry `name` of `dir`, read without following it; `None` when it is not there.
pub(crate) fn entry(dir: &Dir, name: &OsStr) -> io::Result<Option<Kind>> {
    match dir.symlink_metadata(name) {
        Ok(m) => Ok(Some(kind_of(&m))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The normal components of a relative path (`.` dropped); `None` for a path with a root, a drive
/// prefix or a `..` - such a path is never resolved below a root.
pub(crate) fn components(rel: &Path) -> Option<Vec<&OsStr>> {
    let mut v = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(n) => v.push(n),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(v)
}

/// Why one step below a root did not give what was asked.
#[derive(Debug)]
pub(crate) enum Step {
    /// The entry is a link (never followed). `symlink` as in [`Kind::Link`].
    Link { symlink: bool },
    /// A directory was needed and the entry is something else.
    NotDir,
    /// A regular file was needed and the entry is something else.
    NotFile,
    /// The entry is not there.
    Missing,
    /// The path is not a plain relative path (a root, a prefix, a `..`).
    BadPath,
    /// The directory could not be created.
    Create(io::Error),
    /// The entry could not be opened or read.
    Io(io::Error),
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Step::Link { .. } => write!(f, "is a link"),
            Step::NotDir => write!(f, "is not a directory"),
            Step::NotFile => write!(f, "is not a regular file"),
            Step::Missing => write!(f, "is not there"),
            Step::BadPath => write!(f, "is not a path inside the root"),
            Step::Create(e) => write!(f, "could not be created ({e})"),
            Step::Io(e) => write!(f, "cannot be read ({e})"),
        }
    }
}

/// A [`Step`] at the root-relative path `at` (the components up to and including the one that
/// failed).
#[derive(Debug)]
pub(crate) struct StepError {
    pub(crate) at: PathBuf,
    pub(crate) why: Step,
}

/// Why `name` in `dir` failed to open as asked (`e`), read without following it.
fn classify(dir: &Dir, name: &OsStr, e: io::Error, want_dir: bool) -> Step {
    match entry(dir, name) {
        Ok(None) => Step::Missing,
        Ok(Some(Kind::Link { symlink, .. })) => Step::Link { symlink },
        Ok(Some(Kind::Dir)) if want_dir => Step::Io(e),
        Ok(Some(Kind::File)) if !want_dir => Step::Io(e),
        Ok(Some(_)) if want_dir => Step::NotDir,
        Ok(Some(_)) => Step::NotFile,
        Err(_) => Step::Io(e),
    }
}

/// A directory handle that is a real directory (not a link), checked on the handle itself.
fn verified_dir(d: Dir) -> Result<Dir, Step> {
    let m = d.dir_metadata().map_err(Step::Io)?;
    match kind_of(&m) {
        Kind::Dir => Ok(d),
        Kind::Link { symlink, .. } => Err(Step::Link { symlink }),
        _ => Err(Step::NotDir),
    }
}

/// Open the directory `name` of `dir` WITHOUT following it (a link, on Windows any reparse point,
/// refuses), creating it first when `create` and it is not there. The handle is checked to be a
/// real directory.
pub(crate) fn open_child(dir: &Dir, name: &OsStr, create: bool) -> Result<Dir, Step> {
    match dir.open_dir_nofollow(name) {
        Ok(d) => verified_dir(d),
        Err(e) => match classify(dir, name, e, true) {
            Step::Missing if create => {
                match dir.create_dir(name) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(Step::Create(e)),
                }
                match dir.open_dir_nofollow(name) {
                    Ok(d) => verified_dir(d),
                    Err(e) => Err(classify(dir, name, e, true)),
                }
            }
            other => Err(other),
        },
    }
}

/// The options of a read-only open that does not follow the final component. (0.2.5 R7b, F44-3)
/// On Unix the open does not block either (`O_NONBLOCK`): a FIFO swapped in after the kind check
/// opens at once instead of waiting for a writer, and the handle check refuses it before any read
/// (on a regular file the flag changes nothing). Windows needs nothing: a named pipe lives in its
/// own namespace, never as an entry of a directory.
fn nofollow_read() -> OpenOptions {
    let mut o = OpenOptions::new();
    o.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_fs_ext::OpenOptionsSyncExt;
        o.nonblock(true);
    }
    o
}

/// Open the file `name` of `dir` for reading WITHOUT following it; the handle is checked to be a
/// regular file (not a link, not a reparse point, not a directory, device or FIFO). A name that is
/// not a regular file when read without following it is refused BEFORE it is opened; an entry
/// swapped in between is opened without blocking and refused on its handle ([`open_checked`]).
pub(crate) fn open_file_in(dir: &Dir, name: &OsStr) -> Result<File, Step> {
    match entry(dir, name) {
        Ok(None) => return Err(Step::Missing),
        Ok(Some(Kind::Link { symlink, .. })) => return Err(Step::Link { symlink }),
        Ok(Some(Kind::File)) => {}
        Ok(Some(_)) => return Err(Step::NotFile),
        Err(e) => return Err(Step::Io(e)),
    }
    open_checked(dir, name)
}

/// The open of [`open_file_in`] after its kind check: without following the name and without
/// blocking ([`nofollow_read`]), then the HANDLE's metadata decides - only a regular file is
/// returned, so nothing else (a FIFO, a device, a link) is ever read.
fn open_checked(dir: &Dir, name: &OsStr) -> Result<File, Step> {
    let f = dir
        .open_with(name, &nofollow_read())
        .map_err(|e| classify(dir, name, e, false))?;
    let m = f.metadata().map_err(Step::Io)?;
    match kind_of(&m) {
        Kind::File => Ok(f),
        Kind::Link { symlink, .. } => Err(Step::Link { symlink }),
        _ => Err(Step::NotFile),
    }
}

/// Return the hard-link count of open file handle `f` (`F19-6`).
pub(crate) fn file_nlink(f: &File) -> io::Result<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsFd;
        let st = rustix::fs::fstat(f.as_fd())
            .map_err(|e| io::Error::from_raw_os_error(e.raw_os_error()))?;
        Ok(st.st_nlink as u64)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `f` is a valid open file handle and `info` is properly aligned/writable.
        let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle(), &raw mut info) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(info.nNumberOfLinks as u64)
    }
}

/// Exclusively create a new regular file `name` inside `dir` WITHOUT following symlinks/reparse
/// points (`O_CREAT | O_EXCL`), never opening or truncating an existing file or hard link (`F19-6`).
pub(crate) fn create_new_file_nofollow_in(dir: &Dir, name: &OsStr) -> Result<File, Step> {
    create_new_in(dir, name, false)
}

/// [`create_new_file_nofollow_in`] for a file C3 writes itself where others may write too
/// (`F35-1` = `F36-1`): everything goes to the END of the file. The new name is visible at once, and
/// what another program saves in the file before C3's first write is not overwritten by it.
pub(crate) fn create_new_file_to_append_in(dir: &Dir, name: &OsStr) -> Result<File, Step> {
    create_new_in(dir, name, true)
}

fn create_new_in(dir: &Dir, name: &OsStr, append: bool) -> Result<File, Step> {
    let mut opts = OpenOptions::new();
    opts.write(true)
        .append(append)
        .create_new(true)
        .follow(FollowSymlinks::No);
    let f = dir
        .open_with(name, &opts)
        .map_err(|e| classify(dir, name, e, false))?;
    let m = f.metadata().map_err(Step::Io)?;
    match kind_of(&m) {
        Kind::File => {
            if file_nlink(&f).map_err(Step::Io)? != 1 {
                return Err(Step::Io(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "refusing newly created file whose link count != 1",
                )));
            }
            Ok(f)
        }
        Kind::Link { symlink, .. } => Err(Step::Link { symlink }),
        _ => Err(Step::NotFile),
    }
}

/// The bytes of the regular file `name` of `dir` ([`open_file_in`]).
pub(crate) fn read_file_in(dir: &Dir, name: &OsStr) -> Result<Vec<u8>, Step> {
    use std::io::Read;
    let mut f = open_file_in(dir, name)?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(Step::Io)?;
    Ok(buf)
}

/// The names in `dir` (its own handle; `.` and `..` are never listed), ordinal-sorted.
pub(crate) fn list(dir: &Dir) -> io::Result<Vec<OsString>> {
    let mut names = Vec::new();
    for e in dir.entries()? {
        names.push(e?.file_name());
    }
    names.sort();
    Ok(names)
}

/// (0.2.5 D5) Remove from `dir`, through its handle, every REGULAR file whose name `is_temp`
/// accepts and that has not changed for `stale_secs` seconds or more: the write-temp debris a writer
/// killed between its write and its rename leaves, which nothing else ever removes. Each entry is
/// judged on metadata read without following it ([`kind_of`]: a link - on Windows any reparse
/// point - a directory or anything else is never touched) and removed relative to the same handle.
/// Best effort: every failure is ignored, so the caller's own write never fails for it.
pub(crate) fn sweep_stale_temps(dir: &Dir, is_temp: impl Fn(&str) -> bool, stale_secs: u64) {
    let Ok(entries) = dir.entries() else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        if !name.to_str().is_some_and(&is_temp) {
            continue;
        }
        let stale = dir
            .symlink_metadata(&name)
            .ok()
            .filter(|m| kind_of(m) == Kind::File)
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.into_std().elapsed().ok())
            .is_some_and(|age| age.as_secs() >= stale_secs);
        if stale {
            let _ = dir.remove_file(&name);
        }
    }
}

/// Why a root could not be opened.
#[derive(Debug)]
pub(crate) enum RootError {
    /// The root itself is a link (a symlink, a junction, any reparse point).
    Link,
    NotDir,
    Missing,
    Io(io::Error),
}

impl RootError {
    /// The words after the root's name: `is a link`, `is not a directory`, ...
    pub(crate) fn words(&self) -> String {
        match self {
            RootError::Link => "is a link".to_string(),
            RootError::NotDir => "is not a directory".to_string(),
            RootError::Missing => "is not there".to_string(),
            RootError::Io(e) => format!("cannot be read ({e})"),
        }
    }
}

/// Why `path` could not be opened as a root (`e`), read without following it.
fn classify_root(path: &Path, e: io::Error) -> RootError {
    match std::fs::symlink_metadata(path) {
        Err(m) if m.kind() == io::ErrorKind::NotFound => RootError::Missing,
        Err(_) => RootError::Io(e),
        Ok(m) if crate::engines::worktree::is_link(&m) || m.file_type().is_symlink() => {
            RootError::Link
        }
        Ok(m) if !m.is_dir() => RootError::NotDir,
        Ok(_) => RootError::Io(e),
    }
}

/// A file's identity on its volume: (device / volume serial, inode / file index), read from an
/// open handle.
pub(crate) type FileId = (u64, u64);

pub(crate) fn identity(m: &Metadata) -> FileId {
    (
        cap_fs_ext::MetadataExt::dev(m),
        cap_fs_ext::MetadataExt::ino(m),
    )
}

/// Return the `(dev, ino)` identity of an open `cap_std::fs::Dir` handle (`F19-4`).
pub(crate) fn dir_id(dir: &Dir) -> io::Result<FileId> {
    dir.dir_metadata().map(|m| identity(&m))
}

/// A directory opened ONCE and verified on its handle; everything below it is reached through
/// handles ([`open_child`]). `path` is kept for messages (and the root's own removal,
/// [`remove_root`]); it is never used to reach an entry.
#[derive(Debug)]
pub(crate) struct Root {
    dir: Dir,
    path: PathBuf,
    id: FileId,
}

impl Root {
    /// Open `path` as a root that must itself be a real directory: it is opened WITHOUT following
    /// it, and the handle is checked (not a link, not any reparse point, a directory) - a
    /// throwaway worktree C3 made.
    pub(crate) fn open(path: &Path) -> Result<Root, RootError> {
        let mut o = OpenOptions::new();
        o.read(true).follow(FollowSymlinks::No).maybe_dir(true);
        let f = File::open_ambient_with(path, &o, ambient_authority())
            .map_err(|e| classify_root(path, e))?;
        let m = f.metadata().map_err(RootError::Io)?;
        match kind_of(&m) {
            Kind::Dir => {}
            Kind::Link { .. } => return Err(RootError::Link),
            _ => return Err(RootError::NotDir),
        }
        let dir = Dir::from_std_file(f.into_std());
        Ok(Root {
            dir,
            path: path.to_path_buf(),
            id: identity(&m),
        })
    }

    /// Open `path` as an ANCHOR: the name is followed to its directory (the repository root, a
    /// task's handoffs directory - where they live is not C3's to judge), and only what lies BELOW
    /// it is contained. The handle is checked to be a directory.
    pub(crate) fn open_anchor(path: &Path) -> Result<Root, RootError> {
        let dir =
            Dir::open_ambient_dir(path, ambient_authority()).map_err(
                |e| match std::fs::metadata(path) {
                    Err(m) if m.kind() == io::ErrorKind::NotFound => RootError::Missing,
                    Ok(m) if !m.is_dir() => RootError::NotDir,
                    _ => RootError::Io(e),
                },
            )?;
        let m = dir.dir_metadata().map_err(RootError::Io)?;
        if !m.is_dir() {
            return Err(RootError::NotDir);
        }
        Ok(Root {
            dir,
            path: path.to_path_buf(),
            id: identity(&m),
        })
    }

    /// (0.3.0) The directory at `path` when this process holds it, or one above it, for a run
    /// ([`c3_core::run_fs`]): the one its start checked, whatever has the name now. `Ok(None)`: it
    /// is not held.
    pub(crate) fn of_run(path: &Path) -> io::Result<Option<Root>> {
        let Some(dir) = c3_core::run_fs::dir_of(path)? else {
            return Ok(None);
        };
        let id = dir_id(&dir)?;
        Ok(Some(Root {
            dir,
            path: path.to_path_buf(),
            id,
        }))
    }

    /// The path the root was opened by (for messages).
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The root directory's identity, read on its handle when it was opened.
    pub(crate) fn id(&self) -> FileId {
        self.id
    }

    /// The root's handle.
    pub(crate) fn dir(&self) -> &Dir {
        &self.dir
    }

    /// Open `rel` below this root one non-following component at a time and wrap that verified
    /// directory handle as a child [`Root`] without reopening by ambient pathname (`F12-6`).
    pub(crate) fn open_child_root(&self, rel: &Path, create: bool) -> Result<Root, StepError> {
        let dir = self.open_dir(rel, create)?;
        let m = dir.dir_metadata().map_err(|e| StepError {
            at: rel.to_path_buf(),
            why: Step::Io(e),
        })?;
        Ok(Root {
            dir,
            path: if rel.as_os_str().is_empty() {
                self.path.clone()
            } else {
                self.path.join(rel)
            },
            id: identity(&m),
        })
    }

    /// Open the directory `rel` below the root one component at a time ([`open_child`]; created
    /// when `create`). An empty `rel` is the root itself.
    pub(crate) fn open_dir(&self, rel: &Path, create: bool) -> Result<Dir, StepError> {
        let comps = components(rel).ok_or_else(|| StepError {
            at: rel.to_path_buf(),
            why: Step::BadPath,
        })?;
        let mut cur = self.dir.try_clone().map_err(|e| StepError {
            at: PathBuf::new(),
            why: Step::Io(e),
        })?;
        let mut at = PathBuf::new();
        for c in comps {
            at.push(c);
            cur = open_child(&cur, c, create).map_err(|why| StepError {
                at: at.clone(),
                why,
            })?;
        }
        Ok(cur)
    }

    /// The parent directory of the file `rel` (opened as [`Root::open_dir`]) and the file's name.
    pub(crate) fn open_parent(
        &self,
        rel: &Path,
        create: bool,
    ) -> Result<(Dir, OsString), StepError> {
        let bad = || StepError {
            at: rel.to_path_buf(),
            why: Step::BadPath,
        };
        let comps = components(rel).ok_or_else(bad)?;
        let (leaf, parents) = comps.split_last().ok_or_else(bad)?;
        let parent: PathBuf = parents.iter().collect();
        let dir = self.open_dir(&parent, create)?;
        Ok((dir, leaf.to_os_string()))
    }

    /// What `rel` is, no component followed: `Ok(None)` when it (or a directory on its way) is not
    /// there; a link on the way is an `Err` at that component.
    pub(crate) fn kind(&self, rel: &Path) -> Result<Option<Kind>, StepError> {
        let (dir, leaf) = match self.open_parent(rel, false) {
            Ok(v) => v,
            Err(StepError {
                why: Step::Missing, ..
            }) => return Ok(None),
            Err(e) => return Err(e),
        };
        entry(&dir, &leaf).map_err(|e| StepError {
            at: rel.to_path_buf(),
            why: Step::Io(e),
        })
    }

    /// The bytes of the regular file `rel` below the root: no component and not the file itself is
    /// followed ([`read_file_in`]).
    pub(crate) fn read(&self, rel: &Path) -> Result<Vec<u8>, StepError> {
        race_point("read-walk");
        let (dir, leaf) = self.open_parent(rel, false)?;
        race_point("read-open");
        read_file_in(&dir, &leaf).map_err(|why| StepError {
            at: rel.to_path_buf(),
            why,
        })
    }
}

/// The bytes of the regular file at `path`, its directory opened as an anchor ([`Root::open_anchor`])
/// and the file itself opened without following it. `Err` is the reason alone (the caller names
/// the path).
pub(crate) fn read_path(path: &Path) -> Result<Vec<u8>, String> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err("it names no file".to_string());
    };
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let root = Root::open_anchor(parent).map_err(|e| format!("its directory {}", e.words()))?;
    read_file_in(root.dir(), name).map_err(|why| format!("it {why}"))
}

/// When [`publish`] runs its check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Before the temporary file is created.
    BeforeCreate,
    /// After it was written and synced, right before the rename.
    BeforeRename,
}

/// One publication: `bytes` written to the NEW file `tmp` of `dir`, then renamed onto `leaf`.
pub(crate) struct Publish<'a> {
    pub(crate) dir: &'a Dir,
    pub(crate) leaf: &'a OsStr,
    pub(crate) tmp: &'a OsStr,
    pub(crate) bytes: &'a [u8],
    /// Permission bits the new file takes before it is published (the file it replaces keeps
    /// them); `None` leaves the defaults.
    pub(crate) permissions: Option<cap_std::fs::Permissions>,
    /// The caller's check of the destination, before the create and again right before the rename.
    pub(crate) check: &'a dyn Fn(Stage) -> Result<(), String>,
    /// The race-point prefix (`<race>-create`, `<race>-publish`).
    pub(crate) race: &'a str,
}

/// What failed in [`publish`].
#[derive(Debug)]
pub(crate) enum PublishError {
    /// The caller's check refused.
    Check(String),
    /// The temporary file could not be created.
    Create(io::Error),
    /// It could not be written or synced.
    Write(io::Error),
    /// It could not be renamed onto the destination.
    Rename(io::Error),
}

/// A failed [`publish`]: what failed and, when the temporary file could not be removed again, why.
#[derive(Debug)]
pub(crate) struct PublishFailure {
    pub(crate) error: PublishError,
    /// The temporary file's removal failed (it is still there).
    pub(crate) cleanup: Option<io::Error>,
    pub(crate) tmp: OsString,
}

impl PublishFailure {
    /// `msg` with the failed cleanup appended, when there was one.
    pub(crate) fn with_cleanup(&self, msg: String) -> String {
        match &self.cleanup {
            None => msg,
            Some(e) => format!(
                "{msg}; its temporary file {} could not be removed ({e})",
                self.tmp.to_string_lossy()
            ),
        }
    }
}

/// Write `p.bytes` to the NEW file `p.tmp` of `p.dir` (an exclusive create relative to the
/// directory's handle: nothing can be planted there, no link followed), sync it, run the caller's
/// check again, then rename it onto `p.leaf` relative to the same handle. A rename replaces only
/// the directory entry - a link at the destination is replaced, never written through (the caller's
/// check refuses one anyway). On any failure the temporary file is removed through the same handle;
/// a removal that fails is reported in [`PublishFailure::cleanup`].
///
/// (`F25-4`) The verified staged file stays OPEN through the rename (on Windows without
/// `FILE_SHARE_WRITE`, so nothing can write to it), and success is declared only after the
/// destination was read back as that very file with exactly `p.bytes`. Anything else is an `Err`
/// that leaves what is there untouched. A rename goes by name, so a process that may write to the
/// directory and swaps `p.tmp` between the last check and the rename is DETECTED here, not prevented,
/// on Windows as well (see "The POSIX name-resolution boundary" on
/// [`remove_file_if_verified_with_slot_in`]).
///
/// (`F27-5`) A destination that is not there when it is read back is an `Err` too: a ledger, a
/// journal or a record that vanished was not durably published. Only a marker whose reader removes
/// it on sight is published with [`publish_consumable_marker`].
pub(crate) fn publish(p: &Publish<'_>) -> Result<(), PublishFailure> {
    publish_with(p, Gone::IsAFailure)
}

/// [`publish`] for a marker file that its reader consumes - removes - as soon as it sees it (a
/// `.kick`): a destination that is gone right after the rename was taken by that reader, which is
/// what the marker is for. For nothing else: the caller learns only that the marker had been put in
/// place, not that it still is (`F27-5`).
pub(crate) fn publish_consumable_marker(p: &Publish<'_>) -> Result<(), PublishFailure> {
    publish_with(p, Gone::WasConsumed)
}

/// What a destination that is absent right after its publication means (`F27-5`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gone {
    IsAFailure,
    WasConsumed,
}

fn publish_with(p: &Publish<'_>, gone: Gone) -> Result<(), PublishFailure> {
    let staged_id = stage_temp(p, false)?;
    let exp_mode = expected_mode_of(&p.permissions);
    race_point(&format!("{}-publish", p.race));
    let staged = match verify_staged_temp_in(p.dir, p.tmp, staged_id, p.bytes, exp_mode) {
        Ok(f) => f,
        // Staged temporary file was substituted, mutated, or disappeared; preserve any replacement untouched (`F21-16`, `F23-3`).
        Err(e) => return Err(failure(p, PublishError::Rename(e), None)),
    };
    race_point(&format!("{}-verified", p.race));
    if let Err(e) = p.dir.rename(p.tmp, p.dir, p.leaf) {
        drop(staged);
        return Err(failure(
            p,
            PublishError::Rename(e),
            remove_temp_verified(p, staged_id),
        ));
    }
    race_point(&format!("{}-renamed", p.race));
    verify_published_held(p, Some(staged), staged_id, exp_mode, gone)
        .map_err(|e| failure(p, PublishError::Rename(e), None))
}

/// [`verify_published_in`] with the staged file still open - and once more with it closed when the
/// destination is not there. On a Windows drive mounted into WSL a file that was renamed while it was
/// open cannot be found under its new name until it is closed; every publication failed there. The
/// second look asks for the same file id, bytes and mode. The id is not held any more by then: a file
/// somebody made in between under a reused id, with the same bytes and mode, cannot be told from the
/// staged one, and is as good.
fn verify_published_held(
    p: &Publish<'_>,
    staged: Option<File>,
    staged_id: FileId,
    expected_mode: Option<u32>,
    gone: Gone,
) -> io::Result<()> {
    let held = if c3_core::test_hooks::hook(HELD_IS_HIDDEN_HOOK).is_some() {
        Err(io::Error::from(io::ErrorKind::NotFound))
    } else {
        verify_published_in(p, staged_id, expected_mode, gone)
    };
    drop(staged);
    match held {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            race_point(&format!("{}-second-look", p.race));
            verify_published_in(p, staged_id, expected_mode, gone)
        }
        seen => seen,
    }
}

/// (`F25-4`, `F27-5`) After a publication: whether `p.leaf` is the staged file `staged_id` with
/// exactly `p.bytes` (and `expected_mode`). An absent destination is a failure unless `gone` says
/// that a reader consumes the file. While the caller keeps the staged file open its id cannot have
/// been reused; the second look of [`verify_published_held`] is the exception.
fn verify_published_in(
    p: &Publish<'_>,
    staged_id: FileId,
    expected_mode: Option<u32>,
    gone: Gone,
) -> io::Result<()> {
    let refused = |why: String| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "`{}` is not the version C3 staged after the publication ({why}); it was left as it is",
                p.leaf.to_string_lossy()
            ),
        )
    };
    match open_read_and_id_in(p.dir, p.leaf) {
        Err(Step::Missing) if gone == Gone::WasConsumed => Ok(()),
        Err(Step::Missing) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "`{}` was gone again right after C3 published it, so it is not durably written",
                p.leaf.to_string_lossy()
            ),
        )),
        Err(Step::Io(e)) => Err(refused(format!("it could not be read back: {e}"))),
        Err(other) => Err(refused(format!("it {other}"))),
        Ok((_, _, id)) if id != staged_id => Err(refused(
            "another file took the staged name or the destination during the write".to_string(),
        )),
        Ok((bytes, _, _)) if bytes != p.bytes => Err(refused(
            "its bytes were changed during the write".to_string(),
        )),
        Ok((_, mode, _))
            if !expected_mode
                .is_none_or(|em| mode.is_none_or(|am| (am & 0o7777) == (em & 0o7777))) =>
        {
            Err(refused(
                "its permission bits were changed during the write".to_string(),
            ))
        }
        // the name once more: what was read may have lost it meanwhile
        Ok(_) => {
            race_point(&format!("{}-read-back", p.race));
            match names_file(p.dir, p.leaf, staged_id) {
                Ok(true) => Ok(()),
                Err(Step::Missing) if gone == Gone::WasConsumed => Ok(()),
                Err(Step::Missing) => Err(refused("it was removed right after".to_string())),
                Ok(false) => Err(refused(
                    "another file took its name right after".to_string(),
                )),
                Err(e) => Err(refused(format!("it {e}"))),
            }
        }
    }
}

/// Whether `name` in `dir` leads to the file `id` now.
pub(crate) fn names_file(dir: &Dir, name: &OsStr, id: FileId) -> Result<bool, Step> {
    let now = open_file_in(dir, name)?.metadata().map_err(Step::Io)?;
    Ok(identity(&now) == id)
}

/// Extract Unix permission mode bits from optional `Permissions` (`F23-3`).
fn expected_mode_of(perm: &Option<cap_std::fs::Permissions>) -> Option<u32> {
    #[cfg(unix)]
    {
        use cap_std::fs::PermissionsExt;
        perm.as_ref().map(|p| p.mode() & 0o7777)
    }
    #[cfg(not(unix))]
    {
        let _ = perm;
        None
    }
}

/// A [`PublishFailure`] of `p`.
fn failure(p: &Publish<'_>, error: PublishError, cleanup: Option<io::Error>) -> PublishFailure {
    PublishFailure {
        error,
        cleanup,
        tmp: p.tmp.to_os_string(),
    }
}

/// Verify that `tmp` in `dir` still refers to the exact unlinked (`nlink == 1`) staged inode
/// `staged_id` with exact `expected_bytes` and optional `expected_mode` without following links
/// (`F21-16`, `F23-3`). Returns the OPEN verified file: the caller holds it through the publication
/// (`F25-4`), on Windows without `FILE_SHARE_WRITE` ([`open_staged_in`]).
fn verify_staged_temp_in(
    dir: &Dir,
    tmp: &OsStr,
    staged_id: FileId,
    expected_bytes: &[u8],
    expected_mode: Option<u32>,
) -> io::Result<File> {
    use std::io::Read;
    match open_staged_in(dir, tmp) {
        Ok(mut f) => {
            let m = f.metadata()?;
            let nlink = file_nlink(&f)?;
            #[cfg(unix)]
            let mode_ok = {
                use cap_std::fs::MetadataExt;
                expected_mode.is_none_or(|em| (m.mode() & 0o7777) == (em & 0o7777))
            };
            #[cfg(not(unix))]
            let mode_ok = {
                let _ = expected_mode;
                true
            };
            if kind_of(&m) != Kind::File || identity(&m) != staged_id || nlink != 1 || !mode_ok {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "staged temporary file was replaced or altered concurrently",
                ));
            }
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            if buf != expected_bytes {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "staged temporary file bytes were mutated concurrently",
                ));
            }
            Ok(f)
        }
        Err(Step::Missing) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "staged temporary file vanished before publish",
        )),
        Err(Step::Io(e)) => Err(e),
        Err(other) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("staged temporary file became unsafe ({other})"),
        )),
    }
}

/// Open the staged file `tmp` for its last verification, not followed. On Windows the handle
/// shares reading and deletion (the rename needs it) but NOT writing (`F25-4`): while it is held
/// nothing can change the bytes, and a file somebody holds open for writing cannot be verified - a
/// short-lived one (a scanner) is waited out for about a second.
fn open_staged_in(dir: &Dir, tmp: &OsStr) -> Result<File, Step> {
    #[cfg(windows)]
    {
        use cap_std::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
        const ERROR_SHARING_VIOLATION: i32 = 32;
        let mut attempt = 0u32;
        loop {
            // the plain no-follow open first: it names a link or a directory as what it is
            drop(open_file_in(dir, tmp)?);
            let mut o = OpenOptions::new();
            o.read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
                .follow(FollowSymlinks::No);
            match dir.open_with(tmp, &o) {
                Ok(f) => return Ok(f),
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Step::Missing),
                Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) && attempt < 20 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => return Err(Step::Io(e)),
            }
        }
    }
    #[cfg(not(windows))]
    {
        open_file_in(dir, tmp)
    }
}

/// (Windows) Trade the handle of [`open_staged_in`] for one `ReplaceFileW` works beside: measured,
/// it fails with a sharing violation while ANY data handle of the staged file is open, whatever that
/// handle shares. One for the attributes only takes no part in sharing and still pins the file's
/// identity; a write in the moment of the exchange is found by [`verify_published_in`]. Elsewhere
/// the handle stays the one it is.
fn share_staged(p: &Publish<'_>, held: File, staged_id: FileId) -> io::Result<File> {
    #[cfg(windows)]
    {
        use cap_std::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_READ_ATTRIBUTES;
        let mut o = OpenOptions::new();
        o.read(true)
            .access_mode(FILE_READ_ATTRIBUTES)
            .follow(FollowSymlinks::No);
        let shared = p.dir.open_with(p.tmp, &o)?;
        if identity(&shared.metadata()?) != staged_id {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "staged temporary file was exchanged before publish",
            ));
        }
        drop(held);
        Ok(shared)
    }
    #[cfg(not(windows))]
    {
        let _ = (p, staged_id);
        Ok(held)
    }
}

/// Remove `p.tmp` through the directory's handle ONLY if it still has `staged_id`, `nlink == 1`,
/// `p.bytes`, and `p.permissions` (`F21-16`, `F23-3`); never deletes a competing replacement.
fn remove_temp_verified(p: &Publish<'_>, staged_id: FileId) -> Option<io::Error> {
    let exp_mode = expected_mode_of(&p.permissions);
    match remove_file_if_verified_with_slot_in(p.dir, p.tmp, staged_id, p.bytes, exp_mode, None) {
        Ok(true) => None,
        Ok(false) => Some(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "staged temporary file changed concurrently and was preserved",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => Some(e),
    }
}

/// Remove a partially written `p.tmp` after an aborted write ONLY if it still has `staged_id`,
/// `nlink == 1`, and its contents are a prefix of `p.bytes` (`F23-3`).
fn remove_partial_temp_verified(p: &Publish<'_>, staged_id: FileId) -> Option<io::Error> {
    let (b, mode, id) = match open_read_and_id_in(p.dir, p.tmp) {
        Ok(x) => x,
        Err(Step::Missing) => return None,
        Err(Step::Io(e)) => return Some(e),
        Err(other) => {
            return Some(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("partial temp became unsafe ({other})"),
            ))
        }
    };
    if id != staged_id || !p.bytes.starts_with(&b) {
        return Some(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "partial temporary file changed concurrently and was preserved",
        ));
    }
    match remove_file_if_verified_with_slot_in(p.dir, p.tmp, staged_id, &b, mode, None) {
        Ok(true) => None,
        Ok(false) => Some(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "partial temporary file changed concurrently and was preserved",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => Some(e),
    }
}

/// The first half of [`publish`] and [`publish_exchange`]: the caller's check, the NEW temporary
/// file created exclusively relative to the directory's handle, written and synced (its permission
/// bits set), and the caller's check again. Returns the staged file's [`FileId`] so callers retain
/// authenticated ownership through publication and cleanup (`F21-16`).
///
/// The temporary file's bytes are never readable by more accounts than the file's: on Unix it is
/// private until it gets `p.permissions` ([`create_temp`]); on Windows, with `like_leaf`, it gets
/// the access list of `p.leaf` while it is still empty.
fn stage_temp(p: &Publish<'_>, like_leaf: bool) -> Result<FileId, PublishFailure> {
    (p.check)(Stage::BeforeCreate).map_err(|why| failure(p, PublishError::Check(why), None))?;
    race_point(&format!("{}-create", p.race));
    let mut f = create_temp(p, like_leaf).map_err(|e| failure(p, PublishError::Create(e), None))?;
    let staged_id = f
        .metadata()
        .map(|m| identity(&m))
        .map_err(|e| failure(p, PublishError::Write(e), None))?;
    let written = (|| -> io::Result<()> {
        #[cfg(windows)]
        if like_leaf {
            copy_access_list(p.dir, p.leaf, &f)?;
        }
        write_hook(&mut f, p.bytes)?;
        f.sync_all()?;
        if let Some(perm) = &p.permissions {
            f.set_permissions(perm.clone())?;
        }
        Ok(())
    })();
    drop(f);
    if let Err(e) = written {
        return Err(failure(
            p,
            PublishError::Write(e),
            remove_partial_temp_verified(p, staged_id),
        ));
    }
    if let Err(why) = (p.check)(Stage::BeforeRename) {
        return Err(failure(
            p,
            PublishError::Check(why),
            remove_temp_verified(p, staged_id),
        ));
    }
    Ok(staged_id)
}

/// Create the NEW, empty temporary file `p.tmp`. On Unix with mode 0600 when `p.permissions` names
/// the final mode, which [`stage_temp`] sets after the bytes are written; without one the mode of
/// the create IS the final mode, so the default stays. On Windows `like_leaf` asks for the right to
/// change its access list.
fn create_temp(p: &Publish<'_>, like_leaf: bool) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(windows)]
    if like_leaf {
        use cap_std::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_WRITE, WRITE_DAC};
        o.access_mode(FILE_GENERIC_WRITE | WRITE_DAC);
    }
    #[cfg(not(windows))]
    let _ = like_leaf;
    #[cfg(unix)]
    if p.permissions.is_some() {
        use cap_std::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    p.dir.open_with(p.tmp, &o)
}

/// (Windows) Give the open file `to` the access list (DACL) of the file `leaf` of `dir`.
#[cfg(windows)]
fn copy_access_list(dir: &Dir, leaf: &OsStr, to: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Security::{
        GetKernelObjectSecurity, SetKernelObjectSecurity, DACL_SECURITY_INFORMATION,
    };
    let from = open_file_in(dir, leaf).map_err(|why| match why {
        Step::Io(e) => e,
        other => io::Error::other(format!("the file it replaces {other}")),
    })?;
    let mut size = 0u32;
    // SAFETY: the handle is open for the call; no buffer is given, only the size is asked for.
    unsafe {
        GetKernelObjectSecurity(
            from.as_raw_handle(),
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut size,
        )
    };
    // (u64: a security descriptor has to be aligned)
    let mut buf = vec![0u64; (size as usize).div_ceil(8).max(1)];
    let len = (buf.len() * 8) as u32;
    // SAFETY: both handles are open for the calls and `buf` holds `len` writable bytes; the second
    // call reads the descriptor the first one put there.
    let ok = unsafe {
        GetKernelObjectSecurity(
            from.as_raw_handle(),
            DACL_SECURITY_INFORMATION,
            buf.as_mut_ptr().cast(),
            len,
            &mut size,
        ) != 0
            && SetKernelObjectSecurity(
                to.as_raw_handle(),
                DACL_SECURITY_INFORMATION,
                buf.as_mut_ptr().cast(),
            ) != 0
    };
    if ok {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// (F57-10, F02-2) The test hook that makes [`publish_exchange`] behave as on a system without an
/// atomic exchange (`CODEX_CONSULT_TEST_CONTAIN_NO_EXCHANGE`, any value): its refusal - nothing
/// written, the file as it was - is then proved.
pub(crate) const NO_EXCHANGE_HOOK: &str = "CODEX_CONSULT_TEST_CONTAIN_NO_EXCHANGE";

/// Test hook: a file that is open cannot be found under the name it was renamed to, as on a Windows
/// drive mounted into WSL ([`verify_published_held`]).
const HELD_IS_HIDDEN_HOOK: &str = "CODEX_CONSULT_TEST_CONTAIN_HELD_IS_HIDDEN";

/// How [`publish_exchange`] put the new bytes in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Publication {
    /// Atomically exchanged with the version it displaced: Windows `ReplaceFileW`, Linux
    /// `renameat2(RENAME_EXCHANGE)`, macOS `renamex_np(RENAME_SWAP)`.
    Exchange,
    /// The file was not there: published without replacing anything (an atomic no-replace rename,
    /// which fails when a file appeared meanwhile - then the exchange is tried again). A system
    /// without that rename is refused before anything is published (`F25-8`).
    Created,
}

/// A displaced version [`publish_exchange`] kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    /// Its name in the directory (`<file>.displaced-<UTC time>`, with `-<n>` when that name was
    /// taken: [`displaced_name`], [`place_displaced`]).
    pub(crate) name: OsString,
    /// `None`: it differs from the version the edit was computed from - an edit saved during the
    /// write. `Some`: it could not be proved to be that version, or could not be removed - why.
    pub(crate) unproven: Option<String>,
}

/// What [`publish_exchange`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Exchanged {
    pub(crate) how: Publication,
    /// The displaced version, when it was not the basis: kept next to the file.
    pub(crate) kept: Option<Kept>,
    /// The temporary name could not be removed after a [`Publication::Created`] (it is a second
    /// name of the new file): why.
    pub(crate) cleanup: Option<String>,
}

impl Exchanged {
    /// The line a caller prints - loudly - about a write of `file` whose displaced version is kept
    /// at `kept_at` (the caller's spelling of the [`Kept::name`] path); `None` when there is
    /// nothing to say (an exchange that displaced the basis itself, a first write). (A system
    /// without an exchange has no line here: the write is refused, [`publish_exchange`] fails.)
    pub(crate) fn notice(&self, file: &str, kept_at: impl Fn(&OsStr) -> String) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(k) = &self.kept {
            let at = kept_at(&k.name);
            parts.push(match &k.unproven {
                None => format!(
                    "a hand edit of {file} landed during C3's write: it is kept at {at}; the file now holds C3's version"
                ),
                Some(why) => format!(
                    "the version of {file} C3's write displaced is kept at {at} ({why}); the file now holds C3's version"
                ),
            });
        }
        if let Some(why) = &self.cleanup {
            parts.push(format!("{file}: {why}"));
        }
        (!parts.is_empty()).then(|| parts.join("; "))
    }
}

/// Read regular file `name` of `dir` without following links, returning its exact bytes,
/// optional Unix mode (`mode & 0o7777`), and open-handle [`FileId`] `(dev, ino)` (`F14-9`).
pub(crate) fn open_read_and_id_in(
    dir: &Dir,
    name: &OsStr,
) -> Result<(Vec<u8>, Option<u32>, FileId), Step> {
    use std::io::Read;
    let mut f = open_file_in(dir, name)?;
    let meta = f.metadata().map_err(Step::Io)?;
    #[cfg(unix)]
    let mode = {
        use cap_std::fs::MetadataExt;
        Some(meta.mode() & 0o7777)
    };
    #[cfg(not(unix))]
    let mode: Option<u32> = None;
    let id = identity(&meta);
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(Step::Io)?;
    Ok((buf, mode, id))
}

/// Read regular file `name` of `dir` without following links, returning both its exact bytes
/// and (on Unix) its permission mode (`mode & 0o7777`) from the SAME open file handle.
pub(crate) fn read_file_and_mode_in(
    dir: &Dir,
    name: &OsStr,
) -> Result<(Vec<u8>, Option<u32>), Step> {
    open_read_and_id_in(dir, name).map(|(buf, mode, _)| (buf, mode))
}

/// Existence precondition for [`publish_exchange_strict`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExchangeExpect {
    Any,
    MustExist,
    MustNotExist,
}

/// [`publish`] for a file that may be edited concurrently: see [`publish_exchange_strict`].
pub(crate) fn publish_exchange(p: &Publish<'_>, basis: &[u8]) -> Result<Exchanged, PublishFailure> {
    publish_exchange_strict(p, basis, None, ExchangeExpect::Any)
}

/// Strict compare-and-exchange publication (`F10-5`, `F10-6`):
/// - `ExchangeExpect::MustNotExist`: creates `p.leaf` only via the atomic no-replace rename (never
///   swaps). Where there is none the publication is REFUSED with nothing published (`F25-8`): a
///   hard link and a later removal of the staged name could leave an untracked second link behind,
///   and no recovery would touch a file with two links.
/// - `ExchangeExpect::MustExist`: refuses `Exchange::Missing` (never falls back to creation).
/// - Compares both `basis` bytes and optional `expected_mode` against the displaced inode on the
///   same handle before deciding whether it was modified concurrently.
pub(crate) fn publish_exchange_strict(
    p: &Publish<'_>,
    basis: &[u8],
    expected_mode: Option<u32>,
    expect: ExchangeExpect,
) -> Result<Exchanged, PublishFailure> {
    publish_exchange_with(p, basis, expected_mode, expect, None)
}

/// (Windows) [`publish_exchange_strict`] of a file that is there and whose access list matters
/// (Claude Code's user settings can hold tokens):
/// - `p.check` is asked again directly before EVERY `ReplaceFileW` call, so no wait of this module
///   lies between the caller's last look at the file and the call;
/// - `ReplaceFileW` may ignore no error: when it cannot carry the file's access list, attributes or
///   named streams over, it fails and the file stays as it was;
/// - the temporary file has the file's access list from before its first byte;
/// - should the file's own version be left aside with nothing in its place, it keeps the name
///   `<p.tmp>.displaced`, by which the caller finds an interrupted write.
///
/// `tries`: how often `ReplaceFileW` is called while another program holds the file, with 250 ms
/// between two calls.
#[cfg(windows)]
pub(crate) fn publish_exchange_guarded(
    p: &Publish<'_>,
    basis: &[u8],
    tries: u32,
) -> Result<Exchanged, PublishFailure> {
    let check = || {
        race_point(&format!("{}-try", p.race));
        (p.check)(Stage::BeforeRename)
    };
    let guard = Guard {
        check: &check,
        tries,
    };
    publish_exchange_with(p, basis, None, ExchangeExpect::MustExist, Some(guard))
}

/// How [`publish_exchange_guarded`] exchanges.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy)]
struct Guard<'a> {
    /// The caller's last look at the file, directly before each try.
    check: &'a dyn Fn() -> Result<(), String>,
    tries: u32,
}

fn publish_exchange_with(
    p: &Publish<'_>,
    basis: &[u8],
    expected_mode: Option<u32>,
    expect: ExchangeExpect,
    guard: Option<Guard<'_>>,
) -> Result<Exchanged, PublishFailure> {
    let staged_id = stage_temp(p, guard.is_some())?;
    let staged_mode = expected_mode_of(&p.permissions);
    race_point(&format!("{}-publish", p.race));
    // (`F25-4`) the verified staged file stays open until the publication was checked
    let mut staged = match verify_staged_temp_in(p.dir, p.tmp, staged_id, p.bytes, staged_mode) {
        Ok(f) => Some(f),
        Err(e) => return Err(failure(p, PublishError::Rename(e), None)),
    };
    race_point(&format!("{}-verified", p.race));
    // `Ok(Err(failure))`: it was published, but what is there now is not the staged version
    let publish_create_noreplace =
        |staged: &mut Option<File>| -> io::Result<Result<Exchanged, PublishFailure>> {
            rename_noreplace_in(p.dir, p.tmp, p.dir, p.leaf)?;
            race_point(&format!("{}-renamed", p.race));
            Ok(
                match verify_published_held(
                    p,
                    staged.take(),
                    staged_id,
                    staged_mode,
                    Gone::IsAFailure,
                ) {
                    Ok(()) => Ok(Exchanged {
                        how: Publication::Created,
                        kept: None,
                        cleanup: None,
                    }),
                    Err(e) => Err(failure(p, PublishError::Rename(e), None)),
                },
            )
        };
    if expect == ExchangeExpect::MustNotExist {
        return match publish_create_noreplace(&mut staged) {
            Ok(done) => done,
            Err(e) => {
                drop(staged.take());
                Err(failure(
                    p,
                    PublishError::Rename(e),
                    remove_temp_verified(p, staged_id),
                ))
            }
        };
    }
    // no atomic exchange: never a rename - it could lose an edit saved during the write
    let refuse = |why: String| -> Result<Exchanged, PublishFailure> {
        Err(failure(
            p,
            PublishError::Rename(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "there is no atomic exchange here ({why}), and a plain rename could lose an edit saved during the write: the file was not written - make this change by hand"
                ),
            )),
            remove_temp_verified(p, staged_id),
        ))
    };
    let no_exchange = c3_core::test_hooks::hook(NO_EXCHANGE_HOOK).is_some();
    let mut backup = p.tmp.to_os_string();
    backup.push(".displaced");
    // a file that disappears and reappears between the tries is given three rounds
    for attempt in 0..3 {
        if attempt > 0 {
            match verify_staged_temp_in(p.dir, p.tmp, staged_id, p.bytes, staged_mode) {
                Ok(f) => staged = Some(f),
                Err(e) => return Err(failure(p, PublishError::Rename(e), None)),
            }
        }
        let tried = if no_exchange {
            Exchange::Unsupported("the exchange is switched off by a test hook".to_string())
        } else {
            staged = match staged.take().map(|f| share_staged(p, f, staged_id)) {
                Some(Ok(f)) => Some(f),
                Some(Err(e)) => return Err(failure(p, PublishError::Rename(e), None)),
                None => None,
            };
            exchange(p.dir, p.tmp, p.leaf, &backup, guard)
        };
        let tried = match tried {
            Exchange::Unsupported(_)
                if expect != ExchangeExpect::MustExist
                    && matches!(entry(p.dir, p.leaf), Ok(None)) =>
            {
                Exchange::Missing
            }
            other => other,
        };
        match tried {
            Exchange::Swapped(at) => {
                race_point(&format!("{}-renamed", p.race));
                if let Err(e) = verify_published_held(
                    p,
                    staged.take(),
                    staged_id,
                    staged_mode,
                    Gone::IsAFailure,
                ) {
                    // (`F25-4`, `F27-5`) not our version, or none at all: the one it displaced is
                    // KEPT under a lasting name, whatever it holds - it may be the only good copy
                    let kept = match place_displaced(p.dir, &at, &displaced_name(p.leaf), true) {
                        Ok(name) => name,
                        Err(_) => at,
                    };
                    return Err(failure(
                        p,
                        PublishError::Rename(io::Error::new(
                            e.kind(),
                            format!(
                                "{e}; the version it displaced is kept as {}",
                                kept.to_string_lossy()
                            ),
                        )),
                        None,
                    ));
                }
                return Ok(Exchanged {
                    how: Publication::Exchange,
                    kept: settle_displaced(p.dir, &at, p.leaf, Some(basis), expected_mode),
                    cleanup: None,
                });
            }
            Exchange::Missing => {
                if expect == ExchangeExpect::MustExist {
                    drop(staged.take());
                    return Err(failure(
                        p,
                        PublishError::Rename(io::Error::new(
                            io::ErrorKind::NotFound,
                            format!("`{}` was deleted concurrently", p.leaf.to_string_lossy()),
                        )),
                        remove_temp_verified(p, staged_id),
                    ));
                }
                match publish_create_noreplace(&mut staged) {
                    Ok(done) => return done,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => {
                        drop(staged.take());
                        return refuse(format!(
                            "the file was not there and no-replace creation failed ({e})"
                        ));
                    }
                }
            }
            Exchange::Unsupported(why) => {
                drop(staged.take());
                return refuse(why);
            }
            Exchange::Refused(why) => {
                drop(staged.take());
                return Err(failure(
                    p,
                    PublishError::Check(why),
                    remove_temp_verified(p, staged_id),
                ));
            }
            Exchange::Failed(e, left) => {
                drop(staged.take());
                let kept = match guard {
                    Some(_) => left,
                    None => left
                        .and_then(|at| settle_displaced(p.dir, &at, p.leaf, None, None))
                        .map(|k| k.name),
                };
                let e = match kept {
                    Some(name) => io::Error::new(
                        e.kind(),
                        format!(
                            "{e}; the version it displaced is kept as {}",
                            name.to_string_lossy()
                        ),
                    ),
                    None => e,
                };
                return Err(failure(
                    p,
                    PublishError::Rename(e),
                    remove_temp_verified(p, staged_id),
                ));
            }
        }
    }
    drop(staged.take());
    Err(failure(
        p,
        PublishError::Rename(io::Error::other(
            "the file kept disappearing and reappearing during the write",
        )),
        remove_temp_verified(p, staged_id),
    ))
}

/// Restore `displaced` back into `leaf` using atomic exchange when `leaf` still contains
/// `our_written` (and optional `our_written_mode` on Unix), never unconditionally overwriting a
/// second concurrent content/mode edit or silently recreating a concurrently deleted file (`F10-6`, `F12-11`).
pub(crate) fn restore_displaced_if_matching(
    dir: &Dir,
    displaced: &OsStr,
    leaf: &OsStr,
    our_written: &[u8],
    our_written_mode: Option<u32>,
) -> Result<bool, String> {
    let mut backup = displaced.to_os_string();
    backup.push(".restore-swap");
    let no_exchange = c3_core::test_hooks::hook(NO_EXCHANGE_HOOK).is_some();
    let tried = if no_exchange {
        Exchange::Unsupported("atomic exchange disabled by hook".to_string())
    } else {
        exchange(dir, displaced, leaf, &backup, None)
    };
    match tried {
        Exchange::Swapped(at) => {
            match settle_displaced(dir, &at, leaf, Some(our_written), our_written_mode) {
                None => Ok(true),
                Some(kept) => Err(format!(
                    "displaced edit restored at `{}` and second concurrent edit preserved as `{}`",
                    leaf.to_string_lossy(),
                    kept.name.to_string_lossy()
                )),
            }
        }
        Exchange::Missing => Err(format!(
            "concurrent deletion detected during restore of `{}`; original edit preserved at `{}`",
            leaf.to_string_lossy(),
            displaced.to_string_lossy()
        )),
        Exchange::Unsupported(why) | Exchange::Refused(why) => Err(format!(
            "cannot safely restore `{}` without clobbering (`{}` kept at {}): {why}",
            leaf.to_string_lossy(),
            leaf.to_string_lossy(),
            displaced.to_string_lossy()
        )),
        Exchange::Failed(e, left) => {
            if let Some(at) = left {
                let _ = settle_displaced(dir, &at, leaf, None, None);
            }
            Err(format!(
                "failed to swap back displaced edit (`{}` kept at {}): {e}",
                leaf.to_string_lossy(),
                displaced.to_string_lossy()
            ))
        }
    }
}

/// The displaced version at `at` after an exchange: removed when it reads back (through the
/// directory's handle, not followed) as exactly `basis` (and optional `expected_mode`); otherwise
/// renamed to `<leaf>.displaced-<UTC time>` ([`displaced_name`]) and returned.
fn settle_displaced(
    dir: &Dir,
    at: &OsStr,
    leaf: &OsStr,
    basis: Option<&[u8]>,
    expected_mode: Option<u32>,
) -> Option<Kept> {
    let unproven = match open_read_and_id_in(dir, at) {
        Ok((b, mode, id))
            if basis == Some(b.as_slice())
                && expected_mode
                    .is_none_or(|em| mode.is_none_or(|am| (am & 0o7777) == (em & 0o7777))) =>
        {
            race_point("contain-settle-displaced-before-unlink");
            match remove_file_if_verified_with_slot_in(dir, at, id, &b, expected_mode, None) {
                Ok(true) => return None,
                Ok(false) => Some(
                    "it changed concurrently before cleanup and was preserved instead of removed"
                        .to_string(),
                ),
                Err(e) => Some(format!(
                    "it is the version the edit was computed from, but could not be removed ({e})"
                )),
            }
        }
        Ok(_) => None,
        Err(why) => Some(format!("it could not be read back: it {why}")),
    };
    match place_displaced(dir, at, &displaced_name(leaf), true) {
        Ok(name) => Some(Kept { name, unproven }),
        Err((name, e)) => Some(Kept {
            name: at.to_os_string(),
            unproven: Some(format!(
                "{}it could not be renamed to {} ({e})",
                unproven.map(|u| format!("{u}; ")).unwrap_or_default(),
                name.to_string_lossy()
            )),
        }),
    }
}

/// The name stem of a displaced version of `leaf`: `<leaf>.displaced-<yyyymmddTHHMMSS.mmm>Z`
/// (UTC). [`place_displaced`] gives the version this name or the next free one.
pub(crate) fn displaced_name(leaf: &OsStr) -> String {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%.3fZ");
    format!("{}.displaced-{stamp}", leaf.to_string_lossy())
}

/// (F62-4) The displaced version at `at` given its lasting name WITHOUT replacing anything, and
/// the name it got. The name is taken by an atomic NO-REPLACE rename - which fails when the name
/// exists, whoever made it and whenever - first `stem`, then `stem-2`, `stem-3` ... So two writes
/// of one file in the same millisecond can never get one name, and a file that already has a name
/// (an earlier displaced edit) is never overwritten: before this the name was looked for and then
/// taken by a REPLACING rename, and the search gave its last candidate back without looking at it.
/// There is never a second hard link of the version that an interruption could strand (`F23-15`,
/// `F25-8`).
///
/// Where there is no such rename (`noreplace` false in a test; a file system without it), and
/// after a thousand taken names, the name gets 32 random hex digits - a name no other write can
/// have - is checked to be free and is taken by rename; that one step is a look followed by a
/// rename, the limit that remains there. `Err`: the name that was tried and why; the version is
/// still at `at`.
fn place_displaced(
    dir: &Dir,
    at: &OsStr,
    stem: &str,
    noreplace: bool,
) -> Result<OsString, (OsString, io::Error)> {
    if noreplace {
        for n in 1..=1000 {
            let name = if n == 1 {
                OsString::from(stem)
            } else {
                OsString::from(format!("{stem}-{n}"))
            };
            match rename_noreplace_in(dir, at, dir, &name) {
                Ok(()) => return Ok(name),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => break,
            }
        }
    }
    let name = OsString::from(format!("{stem}-{}", uuid::Uuid::new_v4().simple()));
    match entry(dir, &name) {
        Ok(None) => {}
        Ok(Some(_)) => {
            return Err((
                name,
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "a name with 32 random digits is taken",
                ),
            ))
        }
        Err(e) => return Err((name, e)),
    }
    match dir.rename(at, dir, &name) {
        Ok(()) => Ok(name),
        Err(e) => Err((name, e)),
    }
}

/// What one exchange attempt did.
#[cfg_attr(
    not(any(
        windows,
        target_os = "linux",
        target_os = "android",
        target_vendor = "apple"
    )),
    allow(dead_code)
)]
enum Exchange {
    /// Exchanged: the displaced version is now at this name of the directory.
    Swapped(OsString),
    /// The file to replace is not there.
    Missing,
    /// No atomic exchange on this system or file system: why.
    Unsupported(String),
    /// The [`Guard`] refused, nothing was exchanged: why.
    Refused(String),
    /// It failed; a displaced version it left at this name (Windows), if any.
    Failed(io::Error, Option<OsString>),
}

/// (Windows) The test hook that makes an exchange stop half-done (any value): the file was moved to
/// the backup name, the new one is not in its place (error 1177), and it is not moved back, as when that fails.
#[cfg(windows)]
pub(crate) const HALF_REPLACED_HOOK: &str = "CODEX_CONSULT_TEST_CONTAIN_HALF_REPLACED";

/// (Windows) `ReplaceFileW`: `tmp` takes the place of `leaf`, whose version lands at `backup`. With
/// a `guard` no error of carrying the metadata over is ignored ([`publish_exchange_guarded`]).
#[cfg(windows)]
fn exchange(
    dir: &Dir,
    tmp: &OsStr,
    leaf: &OsStr,
    backup: &OsStr,
    guard: Option<Guard<'_>>,
) -> Exchange {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, ReplaceFileW, REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS,
    };
    const ERROR_INVALID_FUNCTION: i32 = 1;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_NOT_SUPPORTED: i32 = 50;
    const ERROR_UNABLE_TO_REMOVE_REPLACED: i32 = 1175;
    const ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: i32 = 1177;
    let base = match dir_path(dir) {
        Ok(b) => b,
        Err(e) => return Exchange::Failed(e, None),
    };
    let wide = |name: &OsStr| -> Vec<u16> {
        base.join(name)
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let (target, replacement, displaced) = (wide(leaf), wide(tmp), wide(backup));
    let (flags, tries) = match guard {
        Some(g) => (0, g.tries),
        None => (
            REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS,
            8,
        ),
    };
    let half_done = c3_core::test_hooks::hook(HALF_REPLACED_HOOK).is_some();
    let mut attempt = 1;
    loop {
        if let Some(Err(why)) = guard.map(|g| (g.check)()) {
            return Exchange::Refused(why);
        }
        // SAFETY: three NUL-terminated UTF-16 strings that outlive the call; the two reserved
        // arguments are null, as the API requires.
        let ok = unsafe {
            if half_done {
                MoveFileExW(target.as_ptr(), displaced.as_ptr(), 0);
                0
            } else {
                ReplaceFileW(
                    target.as_ptr(),
                    replacement.as_ptr(),
                    displaced.as_ptr(),
                    flags,
                    std::ptr::null(),
                    std::ptr::null(),
                )
            }
        };
        if ok != 0 {
            return Exchange::Swapped(backup.to_os_string());
        }
        let e = if half_done {
            io::Error::from_raw_os_error(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2)
        } else {
            io::Error::last_os_error()
        };
        match e.raw_os_error() {
            Some(ERROR_FILE_NOT_FOUND) => return Exchange::Missing,
            Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED) => {
                return Exchange::Unsupported(format!("ReplaceFileW is not supported here ({e})"))
            }
            Some(
                ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_UNABLE_TO_REMOVE_REPLACED,
            ) if attempt < tries => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            code => {
                if code == Some(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2) && !half_done {
                    // the file was moved to `backup` but the new one not into its place: put it
                    // back (no replace - should a file have appeared there, both stay)
                    // SAFETY: as above.
                    unsafe { MoveFileExW(displaced.as_ptr(), target.as_ptr(), 0) };
                }
                let left = matches!(entry(dir, backup), Ok(Some(_))).then(|| backup.to_os_string());
                return Exchange::Failed(e, left);
            }
        }
    }
}

/// (Windows) The path of the directory `dir`'s handle holds (`GetFinalPathNameByHandleW`, the
/// `\\?\` form).
#[cfg(windows)]
fn dir_path(dir: &Dir) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFinalPathNameByHandleW, FILE_NAME_NORMALIZED, VOLUME_NAME_DOS,
    };
    let mut buf: Vec<u16> = vec![0; 512];
    loop {
        // SAFETY: the handle is the open directory's, valid for the call; `buf` holds `buf.len()`
        // UTF-16 units.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                dir.as_raw_handle(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
            )
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            return Ok(PathBuf::from(OsString::from_wide(&buf)));
        }
        buf.resize(n + 1, 0);
    }
}

/// (Linux, Android, Apple) `renameat2(RENAME_EXCHANGE)` / `renamex_np(RENAME_SWAP)` relative to the
/// directory's descriptor: `tmp` and `leaf` swap, the displaced version lands at `tmp`.
#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
fn exchange(
    dir: &Dir,
    tmp: &OsStr,
    leaf: &OsStr,
    _backup: &OsStr,
    guard: Option<Guard<'_>>,
) -> Exchange {
    use rustix::fs::{renameat_with, RenameFlags};
    use rustix::io::Errno;
    if let Some(Err(why)) = guard.map(|g| (g.check)()) {
        return Exchange::Refused(why);
    }
    match renameat_with(dir, tmp, dir, leaf, RenameFlags::EXCHANGE) {
        Ok(()) => Exchange::Swapped(tmp.to_os_string()),
        Err(e) if e == Errno::NOENT => Exchange::Missing,
        Err(e)
            if e == Errno::INVAL
                || e == Errno::NOSYS
                || e == Errno::NOTSUP
                || e == Errno::OPNOTSUPP =>
        {
            Exchange::Unsupported(format!(
                "the file system refuses an atomic exchange ({})",
                io::Error::from(e)
            ))
        }
        Err(e) => Exchange::Failed(io::Error::from(e), None),
    }
}

/// (Any other system) No atomic exchange.
#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple"
)))]
fn exchange(
    _dir: &Dir,
    _tmp: &OsStr,
    _leaf: &OsStr,
    _backup: &OsStr,
    _guard: Option<Guard<'_>>,
) -> Exchange {
    Exchange::Unsupported("this system has no atomic exchange of two names".to_string())
}

/// (0.2.5 D4) The test hook that makes a write of a [`publish`] or a patch fail after half the bytes
/// (`CODEX_CONSULT_TEST_CONTAIN_WRITE_FAIL`, any value): the error paths' cleanup is then proved.
pub(crate) const WRITE_FAIL_HOOK: &str = "CODEX_CONSULT_TEST_CONTAIN_WRITE_FAIL";

/// `f.write_all(bytes)`, or - under [`WRITE_FAIL_HOOK`] - half of them and an injected error.
pub(crate) fn write_hook(f: &mut File, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    if c3_core::test_hooks::hook(WRITE_FAIL_HOOK).is_some() {
        f.write_all(&bytes[..bytes.len() / 2])?;
        return Err(io::Error::other("injected write failure"));
    }
    f.write_all(bytes)
}

/// Add `more` to the end of the file `name` of `dir`, whose content has to be `basis` (`None`: the
/// file is made, and has to be new). For a file system that has neither an atomic exchange nor a
/// no-replace rename (`F33-2`): nothing is ever replaced or cut, so what another program saves under
/// that name at any moment stays there. `Ok` only when the name then holds the same file with exactly
/// `basis` and `more`; after an `Err` it may hold a part of `more`.
pub(crate) fn extend_in_place(
    dir: &Dir,
    name: &OsStr,
    basis: Option<&[u8]>,
    more: &[u8],
    race: &str,
) -> Result<(), String> {
    use std::io::Read;
    let shown = name.to_string_lossy();
    let io = |e: io::Error| format!("{shown} could not be written ({e})");
    let changed =
        || format!("{shown} was changed while C3 added to it; it is left as it is and not used");
    let mut f = match basis {
        None => create_new_file_to_append_in(dir, name).map_err(|e| format!("{shown} {e}"))?,
        Some(basis) => {
            // refuses anything but a regular file before it is opened for writing
            drop(open_file_in(dir, name).map_err(|e| format!("{shown} {e}"))?);
            let mut opts = nofollow_read();
            opts.append(true);
            let mut f = dir.open_with(name, &opts).map_err(io)?;
            if !matches!(kind_of(&f.metadata().map_err(io)?), Kind::File)
                || file_nlink(&f).map_err(io)? != 1
            {
                return Err(changed());
            }
            let mut now = Vec::new();
            f.read_to_end(&mut now).map_err(io)?;
            if now != basis {
                return Err(changed());
            }
            f
        }
    };
    let id = identity(&f.metadata().map_err(io)?);
    race_point(&format!("{race}-in-place"));
    write_hook(&mut f, more)
        .and_then(|()| f.sync_all())
        .map_err(io)?;
    let whole = [basis.unwrap_or_default(), more].concat();
    match open_read_and_id_in(dir, name) {
        Ok((bytes, _, now))
            if now == id && bytes == whole && names_file(dir, name, id).unwrap_or(false) =>
        {
            Ok(())
        }
        _ => Err(changed()),
    }
}

/// Remove ONE link `name` of `dir` (never its target), relative to the directory's handle: on
/// Windows a link carrying the directory attribute (a junction, a directory symlink) with
/// `remove_dir`, any other with `remove_file` (each falling back to the other); elsewhere
/// `remove_file`. Neither follows the link.
pub(crate) fn remove_link(dir: &Dir, name: &OsStr, dir_attr: bool) -> io::Result<()> {
    #[cfg(windows)]
    {
        if dir_attr {
            return dir.remove_dir(name).or_else(|_| dir.remove_file(name));
        }
        dir.remove_file(name).or_else(|_| dir.remove_dir(name))
    }
    #[cfg(not(windows))]
    {
        let _ = dir_attr;
        dir.remove_file(name)
    }
}

/// (`F25-8`) The test hook that makes [`rename_noreplace_in`] answer as a system without an atomic
/// no-replace rename (`CODEX_CONSULT_TEST_CONTAIN_NO_NOREPLACE`, any value).
pub(crate) const NO_NOREPLACE_HOOK: &str = "CODEX_CONSULT_TEST_CONTAIN_NO_NOREPLACE";

/// Atomically rename `src` in `src_dir` to `dst` in `dst_dir` WITHOUT replacing an existing `dst`
/// (`MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` on Windows; `renameat2(RENAME_NOREPLACE)` /
/// `renamex_np(RENAME_EXCL)` on Linux/macOS) (`F14-9`). A file system that does not know the flag
/// (`EINVAL` from `renameat2`) answers [`io::ErrorKind::Unsupported`], like a system without it.
pub(crate) fn rename_noreplace_in(
    src_dir: &Dir,
    src: &OsStr,
    dst_dir: &Dir,
    dst: &OsStr,
) -> io::Result<()> {
    if c3_core::test_hooks::hook(NO_NOREPLACE_HOOK).is_some() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the atomic no-replace rename is switched off by a test hook",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
        let src_base = dir_path(src_dir)?;
        let dst_base = dir_path(dst_dir)?;
        let wide = |p: PathBuf| -> Vec<u16> {
            p.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };
        let src_w = wide(src_base.join(src));
        let dst_w = wide(dst_base.join(dst));
        // SAFETY: both buffers are NUL-terminated UTF-16 paths that outlive the call. Flags = 0
        // refuses overwriting an existing destination atomically.
        let ok = unsafe { MoveFileExW(src_w.as_ptr(), dst_w.as_ptr(), 0) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    {
        // On Apple, `rustix::fs::RenameFlags::NOREPLACE` maps to `RENAME_EXCL` (`F17-2`).
        rustix::fs::renameat_with(
            src_dir,
            src,
            dst_dir,
            dst,
            rustix::fs::RenameFlags::NOREPLACE,
        )
        .map_err(|e| {
            use rustix::io::Errno;
            if e == Errno::INVAL || e == Errno::NOSYS || e == Errno::NOTSUP || e == Errno::OPNOTSUPP
            {
                return io::Error::new(
                    io::ErrorKind::Unsupported,
                    format!(
                        "the file system has no atomic no-replace rename ({})",
                        io::Error::from(e)
                    ),
                );
            }
            io::Error::from_raw_os_error(e.raw_os_error())
        })
    }
    #[cfg(not(any(
        windows,
        target_os = "linux",
        target_os = "android",
        target_vendor = "apple"
    )))]
    {
        let _ = (src_dir, src, dst_dir, dst);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "atomic no-replace rename unsupported on this platform",
        ))
    }
}

/// Remove regular file `leaf` of `dir` ONLY if its non-followed open handle still has
/// `expected_id`, `expected_bytes`, and `expected_mode` (`F14-9`, `F17-6`, `F19-2`, `F19-3`).
/// When `detach_slot` is `Some`, Unix uses that tracked slot name in `dir` instead of a random UUID
/// so interrupted detachment remains recoverable/reconcilable by durable transaction state. Returns
/// `Ok(false)` when a competing entry or concurrent mutation is detected (leaving it untouched), or
/// `Ok(true)` once verified-deleted. See [`remove_file_if_verified_with_slot_in`].
#[cfg(test)]
pub(crate) fn remove_file_if_verified_in(
    dir: &Dir,
    leaf: &OsStr,
    expected_id: FileId,
    expected_bytes: &[u8],
    expected_mode: Option<u32>,
) -> io::Result<bool> {
    remove_file_if_verified_with_slot_in(
        dir,
        leaf,
        expected_id,
        expected_bytes,
        expected_mode,
        None,
    )
}

/// (Unix) Write the bytes of the still-open file `f`, whose last name is gone, into a NEW file of
/// `dir` - under the first of `names` that is free and can be written - synced and with `mode`.
/// Until it returns, the content exists only behind `f`: a process killed here loses it (`F27-6`).
/// Returns the name that holds them. `Err` says that the bytes are in NO complete file, and names
/// every attempt: the caller reports it, never a success (`F25-3`).
#[cfg(not(windows))]
fn recreate_from_open(
    dir: &Dir,
    names: &[&OsStr],
    f: &mut File,
    mode: u32,
) -> io::Result<OsString> {
    use cap_std::fs::PermissionsExt;
    use std::io::{Read, Seek, SeekFrom};
    let mut bytes = Vec::new();
    f.seek(SeekFrom::Start(0))
        .and_then(|_| f.read_to_end(&mut bytes))
        .map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("the last copy could not be read back from its open handle ({e})"),
            )
        })?;
    let mut tried: Vec<String> = Vec::new();
    for name in names {
        let mut rf = match create_new_file_to_append_in(dir, name) {
            Ok(rf) => rf,
            Err(e) => {
                tried.push(format!("`{}` not created: {e}", name.to_string_lossy()));
                continue;
            }
        };
        let written = write_hook(&mut rf, &bytes)
            .and_then(|()| rf.set_permissions(cap_std::fs::Permissions::from_mode(mode)))
            .and_then(|()| rf.sync_all());
        match written {
            Ok(()) => return Ok(name.to_os_string()),
            Err(e) => tried.push(format!("`{}` is incomplete: {e}", name.to_string_lossy())),
        }
    }
    Err(io::Error::other(format!(
        "the last copy of a concurrently changed file ({} bytes) could NOT be put back: {}",
        bytes.len(),
        tried.join("; ")
    )))
}

/// Remove regular file `leaf` of `dir` ONLY if it is still the verified file (see
/// [`remove_file_if_verified_in`] for the arguments).
///
/// # The POSIX name-resolution boundary (`F25-1`, `F25-2`, `F25-4`)
///
/// Windows deletes the very handle that was verified (`share_mode(0)` + `FileDispositionInfo`), so
/// nothing can come between the check and the removal. POSIX has no such call: `unlinkat`,
/// `renameat` and `renameat2` resolve the NAME again, and there is no "unlink this descriptor" and
/// no "rename only if the name still is inode N". Between the last identity check here and the
/// `unlinkat` after it there is therefore one step in which another process that can write to the
/// same directory could put a different file under the name. What C3 does about it:
///
/// - the last check is the statement before the `unlinkat`;
/// - a file of the LIVE tree is never unlinked by its live name: it is first renamed, without
///   replacing, into a delete stage and verified THERE. A tool that replaces the live name
///   meanwhile is not affected, and what it wrote is kept;
/// - the delete stages, the apply backup, the ledger and the runtime storage are directories C3 made
///   `0o700` for itself and uses under the repository's lock;
/// - the directories that are NOT private hold only names of C3's own: a publication's temporary (and
///   the version it displaced), which has to lie beside its destination - for an `--apply` in the
///   user's checkout - has a name unique to its transaction, and the output files of an attempt lie
///   in the run's record directory. No editor or build tool takes such a name by accident. Who may
///   write there at all is decided by the user's own directory modes.
///
/// After the `unlinkat` the link count of the verified file is read again. That finds an exchange
/// which left the verified file another name. It does NOT find a file that was renamed OVER the slot
/// in that one step: the verified file lost its last link to it, so the removal of the other file
/// looks like the intended one, and its bytes are gone without a message.
///
/// What remains is a process that may write to the directory and swaps one of these names between
/// two adjacent system calls. In a private directory only a process of the SAME user can, and that
/// one can already write everything the coordinator can, its ledger included. It is outside what
/// this code can defend.
pub(crate) fn remove_file_if_verified_with_slot_in(
    dir: &Dir,
    leaf: &OsStr,
    expected_id: FileId,
    expected_bytes: &[u8],
    expected_mode: Option<u32>,
    detach_slot: Option<&OsStr>,
) -> io::Result<bool> {
    #[cfg(windows)]
    use std::io::Read;
    #[cfg(not(windows))]
    let _ = expected_mode;
    match entry(dir, leaf)? {
        Some(Kind::File) => {}
        _ => return Ok(false),
    }
    race_point("contain-before-verify-unlink");
    #[cfg(windows)]
    {
        let _ = detach_slot;
        use cap_std::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO,
            FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_WRITE_ATTRIBUTES,
        };
        let mut opts = OpenOptions::new();
        opts.access_mode(FILE_READ_DATA | FILE_READ_ATTRIBUTES | DELETE)
            .share_mode(0)
            .follow(FollowSymlinks::No);
        let mut f = match dir.open_with(leaf, &opts) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                // Only clear read-only if the non-followed entry still has expected_id.
                let mut attr_opts = OpenOptions::new();
                attr_opts
                    .access_mode(FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES)
                    .follow(FollowSymlinks::No);
                let attr_f = dir.open_with(leaf, &attr_opts)?;
                let m = attr_f.metadata()?;
                if kind_of(&m) != Kind::File || identity(&m) != expected_id {
                    return Ok(false);
                }
                let mut perm = m.permissions();
                perm.set_readonly(false);
                attr_f.set_permissions(perm)?;
                drop(attr_f);
                dir.open_with(leaf, &opts)?
            }
            Err(e) => return Err(e),
        };
        let meta = f.metadata()?;
        let nlink = file_nlink(&f)?;
        if kind_of(&meta) != Kind::File || identity(&meta) != expected_id || nlink != 1 {
            return Ok(false);
        }
        let _ = expected_mode;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        if buf != expected_bytes {
            return Ok(false);
        }
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: `f` is open with DELETE access and exclusive sharing (`share_mode(0)`);
        // `info` is valid for the duration of the call.
        let ok = unsafe {
            SetFileInformationByHandle(
                f.as_raw_handle(),
                FileDispositionInfo,
                (&raw const info).cast(),
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        drop(f);
        Ok(true)
    }
    #[cfg(not(windows))]
    {
        use std::io::{Read, Seek, SeekFrom};
        // When `detach_slot` is `Some(s)`, atomically detach `leaf -> s` first; when `None`,
        // `leaf` is already a terminal/tracked slot and is verified and unlinked idempotently in
        // place without ever generating an untracked UUID name (`F21-2`).
        let (slot_os, detached) = match detach_slot {
            Some(s) if s != leaf => {
                match rename_noreplace_in(dir, leaf, dir, s) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                    Err(e) => return Err(e),
                }
                race_point("contain-after-detach-before-verify");
                (s, true)
            }
            _ => (leaf, false),
        };
        let restore_detached = |f_opt: Option<File>| -> io::Result<()> {
            drop(f_opt);
            if !detached {
                return Ok(());
            }
            rename_noreplace_in(dir, slot_os, dir, leaf).map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!(
                        "`{}` changed concurrently and could not be put back ({e}); it is kept as `{}`",
                        leaf.to_string_lossy(),
                        slot_os.to_string_lossy()
                    ),
                )
            })
        };
        let mut f = match open_file_in(dir, slot_os) {
            Ok(f) => f,
            Err(Step::Missing) => return Ok(false),
            Err(Step::Link { .. } | Step::NotFile) => return Ok(false),
            Err(Step::Io(e)) => {
                return Err(match restore_detached(None) {
                    Ok(()) => e,
                    Err(re) => io::Error::new(e.kind(), format!("{e}; {re}")),
                });
            }
            Err(_) => {
                restore_detached(None)?;
                return Ok(false);
            }
        };
        let check_open_handle = |fh: &mut File| -> io::Result<bool> {
            use cap_std::fs::MetadataExt;
            let meta = fh.metadata()?;
            let id = identity(&meta);
            let nlink = file_nlink(fh)?;
            let mode_ok = expected_mode.is_none_or(|em| (meta.mode() & 0o7777) == (em & 0o7777));
            if kind_of(&meta) != Kind::File || id != expected_id || nlink != 1 || !mode_ok {
                return Ok(false);
            }
            fh.seek(SeekFrom::Start(0))?;
            let mut buf = Vec::new();
            fh.read_to_end(&mut buf)?;
            Ok(buf == expected_bytes)
        };
        if !check_open_handle(&mut f)? {
            restore_detached(Some(f))?;
            return Ok(false);
        }
        // Hold `f` open across the verification-to-unlink boundary (`F19-3`, `F21-1`).
        race_point("contain-after-verify-before-unlink");

        // 1) Re-open `slot_os` without following links FIRST so we never touch or restore a
        // competing entry that replaced `slot_os` (`F19-3`, `F21-1`).
        let f2 = match open_file_in(dir, slot_os) {
            Ok(f2) => {
                let m2 = f2.metadata()?;
                let n2 = file_nlink(&f2)?;
                if kind_of(&m2) != Kind::File || identity(&m2) != expected_id || n2 != 1 {
                    return Ok(false);
                }
                f2
            }
            Err(Step::Missing) => return Ok(false),
            Err(
                Step::Link { .. } | Step::NotFile | Step::NotDir | Step::BadPath | Step::Create(_),
            ) => {
                return Ok(false);
            }
            Err(Step::Io(e)) => return Err(e),
        };
        // 2) Re-verify the still-open descriptor `f` (in case a writable fd mutated bytes or mode
        // while `slot_os` still points to `expected_id`); only restore when `slot_os` is ours.
        if !check_open_handle(&mut f)? {
            drop(f2);
            restore_detached(Some(f))?;
            return Ok(false);
        }
        // Final link-count sanity right before unlink so a concurrent replacement that already
        // dropped `f`'s link count cannot yield a false-positive `nlink == 0` success (`F23-1`).
        if file_nlink(&f)? != 1 || file_nlink(&f2)? != 1 {
            drop(f2);
            return Ok(false);
        }
        dir.remove_file(slot_os)?;
        drop(f2);
        // 3) Verify that our open inode `f` has no name left (`nlink == 0`, `F21-1`; a file renamed
        // over the slot in the step before looks the same, see the boundary above) and was not
        // mutated across `unlink` by an existing writable descriptor.
        if file_nlink(&f)? != 0 {
            // the verified file still has a name: the entry removed was another one (`F25-1`)
            return Err(io::Error::other(format!(
                "`{}` was exchanged for another file during its removal; the verified file still exists under another name",
                slot_os.to_string_lossy()
            )));
        }
        let mut post_buf = Vec::new();
        f.seek(SeekFrom::Start(0))?;
        f.read_to_end(&mut post_buf)?;
        if post_buf != expected_bytes {
            // changed through a descriptor that was open before: put the changed bytes back, and
            // say so when that fails (`F25-3`)
            use cap_std::fs::MetadataExt;
            let mode = f.metadata()?.mode() & 0o7777;
            recreate_from_open(dir, &[leaf, slot_os], &mut f, mode)?;
            return Ok(false);
        }
        drop(f);
        Ok(true)
    }
}

/// Remove a stage duplicate link `leaf` inside `dir` ONLY after its link has already been restored
/// elsewhere (`nlink >= 2`, matching `expected_id`, and optional `restored_live` confirmed to share
/// `expected_id`). Uses handle-based `FileDispositionInfo` on Windows and holds the verified handle
/// open across removal on Unix (`F21-7`). Refuses `nlink < 2` so the sole copy is never unlinked.
///
/// C3 itself no longer makes such a second link: a staged file goes back to its place by one
/// no-replace rename (`F25-2`, `F25-3`). This retires the duplicate an EARLIER version left when it
/// was interrupted. On Unix the slot and the restored file are checked again right before the
/// `unlinkat`; when the restored file disappears in that very step, the bytes are written back from
/// the still-open handle, and a failure of that is an `Err`, never a quiet `false` (`F25-3`).
///
/// That write-back is NOT durable (`F27-6`, a documented limit of this legacy clean-up): no second
/// copy is written before the `unlinkat`. Another process has to remove the restored file between
/// the last look at it and the `unlinkat`, AND the write-back has to fail (that is the `Err`), or
/// this process has to be killed (or the machine has to stop) before the bytes are back in a file;
/// then both links are gone and with them the content.
/// Nothing in C3 makes such a second link any more, so only a stage an interrupted earlier version
/// left can get here. Windows holds the restored file open against its removal and has no such gap.
/// The rest is the boundary described at [`remove_file_if_verified_with_slot_in`].
pub(crate) fn remove_duplicate_link_if_id_matches_in(
    dir: &Dir,
    leaf: &OsStr,
    expected_id: FileId,
    detach_slot: Option<&OsStr>,
    restored_live: Option<(&Dir, &OsStr)>,
) -> io::Result<bool> {
    match entry(dir, leaf)? {
        Some(Kind::File) => {}
        _ => return Ok(false),
    }
    #[cfg(not(windows))]
    let check_live_target = || -> io::Result<bool> {
        let Some((ldir, lleaf)) = restored_live else {
            return Ok(true);
        };
        match open_file_in(ldir, lleaf) {
            Ok(lf) => {
                let lm = lf.metadata()?;
                Ok(kind_of(&lm) == Kind::File && identity(&lm) == expected_id)
            }
            Err(Step::Missing)
            | Err(
                Step::Link { .. } | Step::NotFile | Step::NotDir | Step::BadPath | Step::Create(_),
            ) => Ok(false),
            Err(Step::Io(e)) => Err(e),
        }
    };
    #[cfg(windows)]
    {
        let _ = detach_slot;
        use cap_std::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO,
            FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        // Hold `restored_live` open WITHOUT `FILE_SHARE_DELETE` across the staged-link deletion so
        // the Windows kernel guarantees the restored copy cannot be deleted or renamed away before
        // the duplicate link is retired (`F23-2`).
        let _live_guard = if let Some((ldir, lleaf)) = restored_live {
            let mut lopts = OpenOptions::new();
            lopts
                .access_mode(FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .follow(FollowSymlinks::No);
            let lf = match ldir.open_with(lleaf, &lopts) {
                Ok(lf) => lf,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Ok(false),
                Err(e) => return Err(e),
            };
            let lm = lf.metadata()?;
            if kind_of(&lm) != Kind::File || identity(&lm) != expected_id {
                return Ok(false);
            }
            Some(lf)
        } else {
            None
        };
        race_point("contain-dup-after-live-check-before-unlink");
        let mut opts = OpenOptions::new();
        opts.access_mode(FILE_READ_ATTRIBUTES | DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .follow(FollowSymlinks::No);
        let f = match dir.open_with(leaf, &opts) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        let meta = f.metadata()?;
        let nlink = file_nlink(&f)?;
        if kind_of(&meta) != Kind::File || identity(&meta) != expected_id || nlink < 2 {
            return Ok(false);
        }
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: `f` is open with DELETE access; `info` is valid for the duration of the call;
        // `_live_guard` stays open without `FILE_SHARE_DELETE` until after `f` is dropped.
        let ok = unsafe {
            SetFileInformationByHandle(
                f.as_raw_handle(),
                FileDispositionInfo,
                (&raw const info).cast(),
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        drop(f);
        drop(_live_guard);
        Ok(true)
    }
    #[cfg(not(windows))]
    {
        use cap_std::fs::MetadataExt;
        let (slot_os, detached) = match detach_slot {
            Some(s) if s != leaf => {
                match rename_noreplace_in(dir, leaf, dir, s) {
                    Ok(()) => {}
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::AlreadyExists
                        ) =>
                    {
                        return Ok(false);
                    }
                    Err(e) => return Err(e),
                }
                race_point("contain-after-detach-before-verify");
                (s, true)
            }
            _ => (leaf, false),
        };
        let restore_slot = |f_opt: Option<File>| -> io::Result<()> {
            drop(f_opt);
            if !detached {
                return Ok(());
            }
            rename_noreplace_in(dir, slot_os, dir, leaf).map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!(
                        "the second link `{}` could not be put back ({e}); it is kept as `{}`",
                        leaf.to_string_lossy(),
                        slot_os.to_string_lossy()
                    ),
                )
            })
        };
        let mut f = match open_file_in(dir, slot_os) {
            Ok(f) => f,
            Err(Step::Missing) => return Ok(false),
            Err(Step::Link { .. } | Step::NotFile) => {
                restore_slot(None)?;
                return Ok(false);
            }
            Err(Step::Io(e)) => {
                restore_slot(None)?;
                return Err(e);
            }
            Err(_) => {
                restore_slot(None)?;
                return Ok(false);
            }
        };
        let meta = f.metadata()?;
        let orig_mode = meta.mode() & 0o7777;
        let nlink = file_nlink(&f)?;
        if kind_of(&meta) != Kind::File
            || identity(&meta) != expected_id
            || nlink < 2
            || !check_live_target()?
        {
            restore_slot(Some(f))?;
            return Ok(false);
        }
        race_point("contain-after-verify-before-unlink");
        race_point("contain-dup-after-live-check-before-unlink");
        // The last look at the slot AND the restored file, right before the unlink: a file that took
        // the slot's name is not ours and stays, and a restored file that is gone makes the slot the
        // only copy (`F23-2`, `F25-2`).
        match open_file_in(dir, slot_os) {
            Ok(f2) => {
                let m2 = f2.metadata()?;
                if kind_of(&m2) != Kind::File || identity(&m2) != expected_id {
                    return Ok(false);
                }
            }
            Err(Step::Io(e)) => return Err(e),
            Err(_) => return Ok(false),
        }
        if !check_live_target()? {
            restore_slot(Some(f))?;
            return Ok(false);
        }
        let links_before = file_nlink(&f)?;
        if links_before < 2 {
            restore_slot(Some(f))?;
            return Ok(false);
        }
        dir.remove_file(slot_os)?;
        race_point("contain-dup-after-unlink");
        let links_after = file_nlink(&f)?;
        if links_after == 0 {
            // The restored file vanished in that very step: write the bytes back from the open
            // handle so the competing edit is not lost (`F23-2`); a failure is reported (`F25-3`).
            recreate_from_open(dir, &[leaf, slot_os], &mut f, orig_mode)?;
            return Ok(false);
        }
        if links_after >= links_before {
            return Err(io::Error::other(format!(
                "`{}` was exchanged for another file during its removal",
                slot_os.to_string_lossy()
            )));
        }
        drop(f);
        Ok(true)
    }
}

/// Remove the regular (or other non-directory, non-link) entry `name` of `dir` through its handle.
/// On Windows a read-only file is made writable first - through a handle opened on it without
/// following it - and the removal tried again.
pub(crate) fn remove_file_in(dir: &Dir, name: &OsStr) -> io::Result<()> {
    #[cfg(windows)]
    {
        match dir.remove_file(name) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                clear_readonly_and_remove(dir, name)
            }
            other => other,
        }
    }
    #[cfg(not(windows))]
    {
        dir.remove_file(name)
    }
}

/// (Windows) Clear the read-only attribute of the regular file `name` of `dir` through a handle
/// opened on it without following it, then remove it relative to the directory's handle.
#[cfg(windows)]
fn clear_readonly_and_remove(dir: &Dir, name: &OsStr) -> io::Result<()> {
    use cap_std::fs::OpenOptionsExt;
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
    let mut o = OpenOptions::new();
    o.access_mode(FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES)
        .follow(FollowSymlinks::No);
    let f = dir.open_with(name, &o)?;
    let m = f.metadata()?;
    if kind_of(&m) != Kind::File {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the entry is not a regular file",
        ));
    }
    let mut perm = m.permissions();
    perm.set_readonly(false);
    f.set_permissions(perm)?;
    drop(f);
    dir.remove_file(name)
}

/// One link a walk met: its directory's handle, the directory's root-relative path, its name, and
/// whether it carries the directory attribute ([`Kind::Link`]).
pub(crate) struct LinkAt<'a> {
    pub(crate) dir: &'a Dir,
    pub(crate) dir_rel: &'a Path,
    pub(crate) name: &'a OsStr,
    pub(crate) dir_attr: bool,
}

/// Walk every directory below `root` through handles and hand every LINK to `on_link` - never
/// following one, never descending into one. Each directory is listed through its own handle and
/// each subdirectory opened relative to its parent's handle without following it
/// ([`open_child`]); a subdirectory that turns out to be a link by then (replaced after it was
/// listed) is handed to `on_link` as a link. Every error (a directory that cannot be listed or
/// opened, an entry that cannot be read, an `on_link` error) is collected; with `fail_fast` the
/// walk stops at the first. Returns the errors (empty: a clean walk). `root` itself is not handed
/// over.
pub(crate) fn walk_links(
    root: &Root,
    fail_fast: bool,
    on_link: &mut dyn FnMut(&LinkAt<'_>) -> Result<(), String>,
) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let first = match root.dir().try_clone() {
        Ok(d) => d,
        Err(e) => {
            errors.push(format!("{} cannot be opened ({e})", root.path().display()));
            return errors;
        }
    };
    let mut stack: Vec<(Dir, PathBuf)> = vec![(first, PathBuf::new())];
    while let Some((dir, rel)) = stack.pop() {
        let shown = root.path().join(&rel);
        let names = match list(&dir) {
            Ok(n) => n,
            Err(e) => {
                errors.push(format!("{} cannot be listed ({e})", shown.display()));
                if fail_fast {
                    return errors;
                }
                continue;
            }
        };
        for name in names {
            let at = shown.join(&name);
            let kind = match entry(&dir, &name) {
                Ok(Some(k)) => k,
                Ok(None) => continue,
                Err(e) => {
                    errors.push(format!("{} cannot be read ({e})", at.display()));
                    if fail_fast {
                        return errors;
                    }
                    continue;
                }
            };
            let link = match kind {
                Kind::Link { dir: d, .. } => Some(d),
                Kind::Dir => {
                    race_point("walk-descend");
                    match open_child(&dir, &name, false) {
                        Ok(sub) => {
                            stack.push((sub, rel.join(&name)));
                            None
                        }
                        // replaced by a link after it was listed: a link, never descended
                        Err(Step::Link { .. }) => Some(match entry(&dir, &name) {
                            Ok(Some(Kind::Link { dir: d, .. })) => d,
                            _ => true,
                        }),
                        Err(Step::Missing) => None,
                        Err(why) => {
                            errors.push(format!("{} {why}", at.display()));
                            if fail_fast {
                                return errors;
                            }
                            None
                        }
                    }
                }
                _ => None,
            };
            if let Some(dir_attr) = link {
                let l = LinkAt {
                    dir: &dir,
                    dir_rel: &rel,
                    name: &name,
                    dir_attr,
                };
                if let Err(why) = on_link(&l) {
                    errors.push(why);
                    if fail_fast {
                        return errors;
                    }
                }
            }
        }
    }
    errors
}

/// The unlink function of a removal: [`remove_link`] in production; a test injects a failure.
pub(crate) type UnlinkFn = fn(&Dir, &OsStr, bool) -> io::Result<()>;

/// (0.2.5 R7b, F43-6) At most this many entries a removal could not remove are named in its error.
pub(crate) const MAX_NAMED_FAILURES: usize = 10;

/// What a removal could not remove: the first [`MAX_NAMED_FAILURES`] root-relative paths with why,
/// and how many in all.
#[derive(Debug, Default)]
struct Failures {
    named: Vec<String>,
    total: usize,
}

impl Failures {
    fn add(&mut self, rel: &Path, why: String) {
        self.total += 1;
        if self.named.len() < MAX_NAMED_FAILURES {
            let shown: Vec<String> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect();
            let shown = if shown.is_empty() {
                ".".to_string()
            } else {
                shown.join("/")
            };
            self.named.push(format!("{shown}: {why}"));
        }
    }
}

/// Remove EVERYTHING below `root` through handles: a link is unlinked with `unlink` (never
/// followed), a file removed relative to its directory's handle (on Windows a read-only file has
/// its attribute cleared once and is tried again), a subdirectory opened relative to its parent's
/// handle without following it, emptied the same way and then removed relative to the parent's
/// handle (a directory that became a link meanwhile is unlinked instead). `root` itself is not
/// removed ([`remove_root`]).
///
/// (0.2.5 R7b, F43-6) An entry that cannot be removed (a locked file, a denied delete) does not stop
/// it: the walk goes on and removes everything it can; a directory that keeps such an entry is left
/// (it cannot be empty). `Err` then names up to [`MAX_NAMED_FAILURES`] of the entries left, by their
/// root-relative paths, and how many there are. The root-level entry `last` (a worktree's `.git`
/// file) is removed only once everything else is gone - a half-removed worktree stays one that git
/// and `c3 doctor` recognise, and `c3 doctor --fix` finishes it when the obstacle is gone.
pub(crate) fn remove_contents(
    root: &Root,
    unlink: UnlinkFn,
    last: Option<&OsStr>,
) -> Result<(), String> {
    fn remove_entry(dir: &Dir, rel: &Path, name: &OsStr, unlink: UnlinkFn, fails: &mut Failures) {
        let at = rel.join(name);
        let kind = match entry(dir, name) {
            Ok(Some(k)) => k,
            Ok(None) => return,
            Err(e) => {
                fails.add(&at, format!("cannot be read ({e})"));
                return;
            }
        };
        let link = match kind {
            Kind::Link { dir: d, .. } => Some(d),
            Kind::Dir => {
                race_point("walk-descend");
                match open_child(dir, name, false) {
                    Ok(sub) => {
                        let before = fails.total;
                        empty(&sub, &at, unlink, None, fails);
                        drop(sub);
                        if fails.total == before {
                            if let Err(e) = dir.remove_dir(name) {
                                fails.add(&at, format!("the directory could not be removed ({e})"));
                            }
                        }
                        None
                    }
                    Err(Step::Link { .. }) => Some(match entry(dir, name) {
                        Ok(Some(Kind::Link { dir: d, .. })) => d,
                        _ => true,
                    }),
                    Err(Step::Missing) => None,
                    Err(why) => {
                        fails.add(&at, why.to_string());
                        None
                    }
                }
            }
            _ => {
                if let Err(e) = remove_file_in(dir, name) {
                    fails.add(&at, format!("the file could not be removed ({e})"));
                }
                None
            }
        };
        if let Some(dir_attr) = link {
            match unlink(dir, name, dir_attr) {
                Err(e) => fails.add(&at, format!("the link could not be removed ({e})")),
                Ok(()) if entry(dir, name).ok().flatten().is_some() => {
                    fails.add(&at, "the link is still there".to_string())
                }
                Ok(()) => {}
            }
        }
    }
    fn empty(dir: &Dir, rel: &Path, unlink: UnlinkFn, last: Option<&OsStr>, fails: &mut Failures) {
        let names = match list(dir) {
            Ok(n) => n,
            Err(e) => {
                fails.add(rel, format!("cannot be listed ({e})"));
                return;
            }
        };
        let mut deferred: Option<OsString> = None;
        for name in names {
            if last.is_some_and(|l| l == name.as_os_str()) {
                deferred = Some(name);
                continue;
            }
            remove_entry(dir, rel, &name, unlink, fails);
        }
        if let Some(name) = deferred {
            if fails.total == 0 {
                remove_entry(dir, rel, &name, unlink, fails);
            }
        }
    }
    let mut fails = Failures::default();
    empty(root.dir(), Path::new(""), unlink, last, &mut fails);
    if fails.total == 0 {
        return Ok(());
    }
    let more = fails.total - fails.named.len();
    Err(format!(
        "{} entr{} below {} could not be removed and {} still there: {}{}",
        fails.total,
        if fails.total == 1 { "y" } else { "ies" },
        root.path().display(),
        if fails.total == 1 { "is" } else { "are" },
        fails.named.join("; "),
        if more > 0 {
            format!("; and {more} more")
        } else {
            String::new()
        }
    ))
}

/// Remove the (emptied, [`remove_contents`]) root directory itself: its parent is opened, the
/// entry is opened again from the parent's handle WITHOUT following it and must be the SAME
/// directory as `root` (its identity), then `root`'s handle is released and the entry removed
/// relative to the parent's handle - an empty directory or, if it was swapped in that instant, a
/// link (never followed); a non-empty directory is never removed. A root that is not there any
/// more is `Ok`.
pub(crate) fn remove_root(root: Root) -> Result<(), String> {
    let path = root.path().to_path_buf();
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(format!("{} has no parent directory", path.display()));
    };
    let parent_dir = Dir::open_ambient_dir(parent, ambient_authority()).map_err(|e| {
        format!(
            "the directory above {} cannot be opened ({e})",
            path.display()
        )
    })?;
    let again = match open_child(&parent_dir, name, false) {
        Ok(d) => d,
        Err(Step::Missing) => return Ok(()),
        Err(why) => return Err(format!("{} {why} now; it was not removed", path.display())),
    };
    let same = again
        .dir_metadata()
        .map(|m| identity(&m) == root.id())
        .unwrap_or(false);
    if !same {
        return Err(format!(
            "{} is no longer the directory that was emptied; it was not removed",
            path.display()
        ));
    }
    drop(again);
    drop(root);
    race_point("remove-root");
    match parent_dir.remove_dir(name) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("the directory could not be removed ({e})")),
    }
}

/// Optional test-only race log file path (`F23-16`): when set, every executed `race_point`
/// appends `<point>|<outcome>\n` so fixtures can assert positive hook execution and native outcomes.
pub(crate) const RACE_LOG_HOOK: &str = "CODEX_CONSULT_TEST_CONTAIN_RACE_LOG";

fn record_race_log(point: &str, outcome: &str) {
    let Some(path) = c3_core::test_hooks::hook(RACE_LOG_HOOK) else {
        return;
    };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{point}|{outcome}");
    }
}

/// (0.2.5 D4) A race point: under [`RACE_HOOK`], swap the named directory for a link here (a test
/// proves that the operation then refuses, or completes strictly inside the directory it had
/// opened, never outside). Does nothing without the hook.
pub(crate) fn race_point(point: &str) {
    let Some(spec) = c3_core::test_hooks::hook(RACE_HOOK) else {
        return;
    };
    for line in spec.lines() {
        let mut parts = line.splitn(3, '|');
        let (Some(p), Some(dir), Some(target)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if p != point {
            continue;
        }
        if let Some(file) = dir.strip_prefix("write:") {
            let ok = std::fs::write(file, target).is_ok();
            record_race_log(point, if ok { "written" } else { "write_err" });
        } else if let Some(file) = dir.strip_prefix("write_append:") {
            use std::io::Write;
            let ok = std::fs::OpenOptions::new()
                .append(true)
                .open(file)
                .and_then(|mut f| {
                    f.write_all(target.as_bytes())?;
                    f.sync_all()
                })
                .is_ok();
            record_race_log(point, if ok { "appended" } else { "append_err" });
        } else if let Some(file) = dir.strip_prefix("remove:") {
            let outcome = match std::fs::remove_file(file) {
                Ok(()) => "removed".to_string(),
                Err(e) => format!("remove_err:{}", e.raw_os_error().unwrap_or(-1)),
            };
            record_race_log(point, &outcome);
        } else if let Some(file) = dir.strip_prefix("replace:") {
            let p = Path::new(file);
            let mut outcome = "replace_err".to_string();
            if let Some(parent) = p.parent() {
                let repl = parent.join(".c3-race-repl.tmp");
                if std::fs::write(&repl, target).is_ok() && std::fs::rename(&repl, p).is_ok() {
                    outcome = "replaced".to_string();
                }
            }
            record_race_log(point, &outcome);
        } else if let Some(dir_path) = dir.strip_prefix("swap_strict:") {
            swap_for_link(
                point,
                Path::new(dir_path),
                Path::new(target),
                SwapMode::Strict,
            );
        } else if let Some(dir_path) = dir.strip_prefix("swap_win_checked:") {
            swap_for_link(
                point,
                Path::new(dir_path),
                Path::new(target),
                SwapMode::WinChecked,
            );
        } else if let Some(dir_path) = dir.strip_prefix("away:") {
            std::fs::rename(dir_path, format!("{dir_path}.c3-race-orig")).expect("away rename");
            record_race_log(point, "away");
        } else if let Some(dir_path) = dir.strip_prefix("swap_dir:") {
            let p = Path::new(dir_path);
            let name = p.file_name().expect("swap_dir filename");
            let mut aside = name.to_os_string();
            aside.push(".c3-race-orig");
            std::fs::rename(p, p.with_file_name(aside)).expect("swap_dir rename orig");
            std::fs::rename(Path::new(target), p).expect("swap_dir rename replacement");
            record_race_log(point, "swapped_dir");
        } else {
            swap_for_link(
                point,
                Path::new(dir),
                Path::new(target),
                SwapMode::BestEffort,
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SwapMode {
    BestEffort,
    Strict,
    WinChecked,
}

/// Rename `dir` aside (`<name>.c3-race-orig`) and make a link to `target` in its place: a junction
/// on Windows (no privilege needed), a symlink elsewhere. `WinChecked` permits only Windows
/// sharing/handle-pinning denial (`PermissionDenied`/5/32) and panics on any unexpected error (`F21-18`, `F23-16`).
fn swap_for_link(point: &str, dir: &Path, target: &Path, mode: SwapMode) {
    let strict = mode == SwapMode::Strict;
    let Some(name) = dir.file_name() else {
        if strict || mode == SwapMode::WinChecked {
            panic!("swap missing filename for {}", dir.display());
        }
        return;
    };
    let mut aside_name = name.to_os_string();
    aside_name.push(".c3-race-orig");
    let aside = dir.with_file_name(aside_name);
    if let Err(e) = std::fs::rename(dir, &aside) {
        if strict {
            panic!(
                "swap_strict failed to rename {} -> {} ({e})",
                dir.display(),
                aside.display()
            );
        }
        if mode == SwapMode::WinChecked {
            #[cfg(windows)]
            let expected_pin = e.kind() == io::ErrorKind::PermissionDenied
                || matches!(e.raw_os_error(), Some(5) | Some(32));
            #[cfg(not(windows))]
            let expected_pin = false;
            assert!(
                expected_pin,
                "swap_win_checked encountered unexpected rename error on {} -> {}: {e}",
                dir.display(),
                aside.display()
            );
        }
        record_race_log(point, &format!("denied:{}", e.raw_os_error().unwrap_or(-1)));
        return;
    }
    record_race_log(point, "swapped");
    #[cfg(windows)]
    {
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let out = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(win(dir))
            .arg(win(target))
            .output();
        if strict || mode == SwapMode::WinChecked {
            let ok = out.as_ref().is_ok_and(|o| o.status.success());
            assert!(
                ok,
                "swap failed mklink /J {} -> {}",
                dir.display(),
                target.display()
            );
        }
    }
    #[cfg(not(windows))]
    {
        let r = std::os::unix::fs::symlink(target, dir);
        if strict || mode == SwapMode::WinChecked {
            r.unwrap_or_else(|e| {
                panic!(
                    "swap failed symlink {} -> {} ({e})",
                    dir.display(),
                    target.display()
                )
            });
        }
    }
}

/// (Windows, tests) The access list of a file, through `icacls`: accounts by their SID and only the
/// entries compared, so neither the system's language nor the account counts.
#[cfg(all(test, windows))]
pub(crate) mod access_lists {
    use std::path::Path;

    /// The Guests group with the right to read: no folder gives this entry by itself.
    pub(crate) const GUESTS_READ: &str = "*S-1-5-32-546:(R)";

    fn run(dir: &Path, program: &str, args: &[&str]) -> String {
        let out = std::process::Command::new(program)
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{program} {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// `icacls <name> <args>` in `dir`.
    pub(crate) fn icacls(dir: &Path, name: &str, args: &[&str]) -> String {
        run(dir, "icacls", &[&[name], args].concat())
    }

    /// The SID of the current account, as `icacls` takes it.
    pub(crate) fn me() -> String {
        // "<account>","<SID>"
        let out = run(Path::new("."), "whoami", &["/user", "/fo", "csv", "/nh"]);
        let sid = out.trim().trim_end_matches('"').rsplit('"').next().unwrap();
        assert!(sid.starts_with("S-1-"), "{out}");
        format!("*{sid}")
    }

    /// The entries of the file `name` in `dir`, one string each, `(I)` of an inherited one included.
    /// (`icacls` prints the name as it was given, then an entry a line, an empty line, a summary.)
    pub(crate) fn entries(dir: &Path, name: &str) -> Vec<String> {
        let out = icacls(dir, name, &[]);
        let list = out.strip_prefix(name).unwrap_or_else(|| panic!("{out}"));
        let entries: Vec<String> = list
            .lines()
            .map(|l| l.trim().to_string())
            .take_while(|l| !l.is_empty())
            .collect();
        assert!(!entries.is_empty(), "{out}");
        entries
    }

    /// Change the list of `name` with each of `steps`, and return its entries - which have to differ
    /// from those a new file in `dir` gets, or the test that asks proves nothing.
    pub(crate) fn set_own(dir: &Path, name: &str, steps: &[&[&str]]) -> Vec<String> {
        for step in steps {
            icacls(dir, name, step);
        }
        let own = entries(dir, name);
        let sibling = "new-sibling";
        std::fs::write(dir.join(sibling), "").unwrap();
        let default = entries(dir, sibling);
        std::fs::remove_file(dir.join(sibling)).unwrap();
        assert_ne!(own, default, "the test's own list is not in place");
        own
    }

    /// [`set_own`]: the current account and [`GUESTS_READ`], nothing inherited. (Where a folder hands
    /// nothing down, a new file has the entries of the process's default list as its OWN: SYSTEM and
    /// the administrators have to be removed by name.)
    pub(crate) fn close(dir: &Path, name: &str) -> Vec<String> {
        let me = format!("{}:(F)", me());
        set_own(
            dir,
            name,
            &[
                &["/grant:r", &me, GUESTS_READ],
                &["/inheritance:r"],
                &["/remove", "*S-1-5-18", "*S-1-5-32-544"],
            ],
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A scratch layout: `<base>/root/inner/own.txt` and `<base>/outside/sentinel.txt` (+ `x/`).
    pub(crate) fn scratch(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "c3-contain-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let root = base.join("root");
        let outside = base.join("outside");
        std::fs::create_dir_all(root.join("inner")).unwrap();
        std::fs::create_dir_all(outside.join("x")).unwrap();
        std::fs::write(outside.join("sentinel.txt"), "OUTSIDE\n").unwrap();
        std::fs::write(root.join("inner").join("own.txt"), "INSIDE\n").unwrap();
        (base, root, outside)
    }

    /// A directory link at `link` to `target`: a junction on Windows (no privilege needed), a
    /// symlink elsewhere.
    pub(crate) fn junction_or_symlink(link: &Path, target: &Path) {
        #[cfg(windows)]
        {
            let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
            let ok = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(win(link))
                .arg(win(target))
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            assert!(ok, "mklink /J failed");
        }
        #[cfg(not(windows))]
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    /// A directory SYMLINK at `link` to `target` (relative or absolute); `false` when the system
    /// refuses to make one (on Windows it needs a privilege or developer mode).
    fn try_dir_symlink(link: &Path, target: &Path) -> bool {
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(target, link).is_ok()
        }
        #[cfg(not(windows))]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }

    /// The names in `dir` (to prove nothing was created there).
    pub(crate) fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        v.sort();
        v
    }

    /// Every operation on a path whose component `link` is a link must refuse (or report the link)
    /// and never reach `outside`.
    fn assert_refused_through(root: &Root, link: &str, outside: &Path) {
        let before = names(outside);
        let l = Path::new(link);
        // the contained walk: the link component refuses, as a link
        for rel in [l.to_path_buf(), l.join("x"), l.join("sentinel.txt")] {
            match root.open_dir(&rel, false) {
                Err(StepError {
                    why: Step::Link { .. },
                    at,
                }) => assert_eq!(at, l, "{rel:?}"),
                other => panic!("open_dir({rel:?}) through `{link}`: {other:?}"),
            }
        }
        match root.open_dir(&l.join("newdir"), true) {
            Err(StepError {
                why: Step::Link { .. },
                ..
            }) => {}
            other => panic!("open_dir(create) through `{link}`: {other:?}"),
        }
        match root.read(&l.join("sentinel.txt")) {
            Err(StepError {
                why: Step::Link { .. },
                ..
            }) => {}
            other => panic!("read through `{link}`: {other:?}"),
        }
        match root.kind(l) {
            Ok(Some(Kind::Link { .. })) => {}
            other => panic!("kind(`{link}`): {other:?}"),
        }
        // cap-std itself: the no-follow open refuses the link ...
        assert!(root.dir().open_dir_nofollow(l).is_err(), "{link}");
        // ... and its own resolution never leaves the root through it, even asked to follow
        assert!(
            root.dir().create_dir(l.join("via-cap-std")).is_err() || {
                // a link whose target lies inside the root may be followed by cap-std itself
                // (never by C3's walk above); it then never reaches `outside`
                !outside.join("via-cap-std").exists()
            }
        );
        let mut o = OpenOptions::new();
        o.write(true).create_new(true);
        let _ = root.dir().open_with(l.join("via-cap-std.txt"), &o);
        assert_eq!(names(outside), before, "nothing was created outside");
        assert_eq!(
            std::fs::read_to_string(outside.join("sentinel.txt")).unwrap(),
            "OUTSIDE\n"
        );
    }

    // (0.2.5 D4) THE PROOF the wave stands on: cap-std, used component by component without
    // following, refuses a JUNCTION (Windows) and a DIRECTORY SYMLINK (every platform where one can
    // be made) as a path component - pointing outside the root, and pointing INSIDE it (C3 refuses
    // a link even where it would stay inside) - and a root that is itself a link. On Windows, while
    // a directory handle is held, neither that directory nor an ancestor can be renamed - what keeps
    // the path-built operations (rename, remove, create a directory) on the opened directory.
    #[test]
    fn cap_std_refuses_a_link_as_a_path_component() {
        let (base, root_p, outside) = scratch("proof");
        // a junction (Windows) / symlink (elsewhere) to the outside directory, and one to `inner`
        junction_or_symlink(&root_p.join("j"), &outside);
        junction_or_symlink(&root_p.join("jin"), &root_p.join("inner"));
        let root = Root::open(&root_p).unwrap();
        assert_refused_through(&root, "j", &outside);
        assert_refused_through(&root, "jin", &outside);
        // directory SYMLINKS (absolute out, relative out, relative in), where the system allows
        let made: Vec<&str> = [
            ("sabs", outside.clone()),
            ("srel", PathBuf::from("..").join("outside")),
            ("sin", PathBuf::from("inner")),
        ]
        .iter()
        .filter(|(n, t)| try_dir_symlink(&root_p.join(n), t))
        .map(|(n, _)| *n)
        .collect();
        if made.is_empty() {
            eprintln!(
                "skipped the directory-symlink half of cap_std_refuses_a_link_as_a_path_component: this system refused to create a directory symlink (it needs a privilege or developer mode on Windows); the junction half ran"
            );
        }
        for n in &made {
            assert_refused_through(&root, n, &outside);
        }
        // the link entries are reported as links, read through the root's handle
        let kinds: Vec<(String, Kind)> = list(root.dir())
            .unwrap()
            .into_iter()
            .filter_map(|n| {
                let k = entry(root.dir(), &n).unwrap()?;
                Some((n.to_string_lossy().to_string(), k))
            })
            .collect();
        for (n, k) in &kinds {
            if n != "inner" {
                assert!(matches!(k, Kind::Link { .. }), "{n}: {k:?}");
            }
        }
        // a root that is itself a link is refused by the no-follow open
        let lroot = base.join("lroot");
        junction_or_symlink(&lroot, &outside);
        assert!(matches!(Root::open(&lroot), Err(RootError::Link)));
        // the walk reports every link and descends into none
        let mut seen: Vec<String> = Vec::new();
        let errs = walk_links(&root, false, &mut |l| {
            seen.push(l.dir_rel.join(l.name).to_string_lossy().replace('\\', "/"));
            Ok(())
        });
        assert!(errs.is_empty(), "{errs:?}");
        seen.sort();
        let mut want: Vec<String> = vec!["j".into(), "jin".into()];
        want.extend(made.iter().map(|s| s.to_string()));
        want.sort();
        assert_eq!(seen, want);
        // Windows: a held directory pins itself and every ancestor
        #[cfg(windows)]
        {
            let inner = root.open_dir(Path::new("inner"), false).unwrap();
            drop(root);
            assert!(
                std::fs::rename(root_p.join("inner"), root_p.join("inner2")).is_err(),
                "a held directory cannot be renamed"
            );
            assert!(
                std::fs::rename(&root_p, base.join("root2")).is_err(),
                "an ancestor of a held directory cannot be renamed"
            );
            drop(inner);
            std::fs::rename(root_p.join("inner"), root_p.join("inner2")).unwrap();
        }
        #[cfg(not(windows))]
        drop(root);
        // clean up the links themselves, never their targets
        for n in ["j", "jin", "sabs", "srel", "sin"] {
            let p = root_p.join(n);
            if let Ok(m) = std::fs::symlink_metadata(&p) {
                if crate::engines::worktree::is_link(&m) {
                    let _ = std::fs::remove_dir(&p).or_else(|_| std::fs::remove_file(&p));
                }
            }
        }
        let _ = std::fs::remove_dir(&lroot).or_else(|_| std::fs::remove_file(&lroot));
        assert_eq!(
            std::fs::read_to_string(outside.join("sentinel.txt")).unwrap(),
            "OUTSIDE\n"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.5 D4) The removal through handles takes a read-only file too (on Windows its attribute
    // is cleared through a handle first), then the emptied root itself.
    #[test]
    fn a_tree_with_a_read_only_file_is_removed_through_its_handles() {
        let (base, root_p, outside) = scratch("readonly");
        let ro = root_p.join("inner").join("ro.txt");
        std::fs::write(&ro, "x\n").unwrap();
        let mut perm = std::fs::metadata(&ro).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&ro, perm).unwrap();
        junction_or_symlink(&root_p.join("out"), &outside);
        let root = Root::open(&root_p).unwrap();
        remove_contents(&root, remove_link, None).unwrap();
        assert!(names(&root_p).is_empty());
        remove_root(root).unwrap();
        assert!(std::fs::symlink_metadata(&root_p).is_err());
        assert_eq!(
            names(&outside),
            vec!["sentinel.txt".to_string(), "x".to_string()]
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.5 D4, F16-5) THE ROOT-REMOVAL RACE: the emptied root is swapped for a link to an outside
    // directory after it was checked to be the same directory and released (`remove-root`): the
    // final removal is relative to the parent's handle and never follows the link - on Windows it
    // removes the link itself, elsewhere it refuses (a link is no directory to remove); the outside
    // directory keeps everything. A root that is no longer the directory that was emptied is not
    // removed at all.
    #[test]
    fn the_root_swapped_for_a_link_before_its_removal_is_never_followed() {
        let (base, root_p, outside) = scratch("rootrace");
        let root = Root::open(&root_p).unwrap();
        remove_contents(&root, remove_link, None).unwrap();
        let hook = c3_core::test_hooks::set_thread_hook(
            RACE_HOOK,
            &format!("remove-root|{}|{}", root_p.display(), outside.display()),
        );
        let r = remove_root(root);
        drop(hook);
        let aside = base.join("root.c3-race-orig");
        if aside.exists() {
            match &r {
                Ok(()) => assert!(
                    std::fs::symlink_metadata(&root_p).is_err(),
                    "the link itself was removed"
                ),
                Err(why) => assert!(why.contains("could not be removed"), "{why}"),
            }
        } else {
            assert_eq!(r, Ok(()));
        }
        assert_eq!(
            names(&outside),
            vec!["sentinel.txt".to_string(), "x".to_string()]
        );
        // a root replaced by ANOTHER real directory is not the one that was emptied
        let other_p = base.join("other");
        std::fs::create_dir_all(&other_p).unwrap();
        let other = Root::open(&other_p).unwrap();
        drop(other);
        let other = Root::open(&other_p).unwrap();
        std::fs::create_dir_all(base.join("swap")).unwrap();
        let held_id = other.id();
        // emulate: same path, other directory (rename the original away, put a new one in place)
        let moved = base.join("other-moved");
        #[cfg(windows)]
        let renamed = {
            // a held directory cannot be renamed on Windows: the identity check is shown on the
            // directory itself instead
            let _ = &moved;
            false
        };
        #[cfg(not(windows))]
        let renamed = std::fs::rename(&other_p, &moved).is_ok();
        if renamed {
            std::fs::create_dir_all(&other_p).unwrap();
            let why = remove_root(other).unwrap_err();
            assert!(why.contains("no longer the directory"), "{why}");
            assert!(other_p.exists() && moved.exists());
        } else {
            assert_eq!(other.id(), held_id);
            drop(other);
        }
        let _ = std::fs::remove_dir(&root_p).or_else(|_| std::fs::remove_file(&root_p));
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.5 D4) publish: an exclusive temp, a rename relative to the handle; a refused check or an
    // injected write failure leaves neither a temp nor a destination; a cleanup that fails would be
    // reported (the message names the temp).
    #[test]
    fn publish_writes_by_rename_and_leaves_nothing_on_failure() {
        let (base, root_p, _outside) = scratch("publish");
        let root = Root::open(&root_p).unwrap();
        let (dir, leaf) = root.open_parent(Path::new("a/b/new.txt"), true).unwrap();
        let ok = |_: Stage| -> Result<(), String> { Ok(()) };
        let p = Publish {
            dir: &dir,
            leaf: &leaf,
            tmp: OsStr::new(".t1.tmp"),
            bytes: b"hello\n",
            permissions: None,
            check: &ok,
            race: "test",
        };
        publish(&p).unwrap();
        assert_eq!(
            std::fs::read_to_string(root_p.join("a/b/new.txt")).unwrap(),
            "hello\n"
        );
        // a check that refuses before the rename: the temp is gone, the file keeps its bytes
        let late = |s: Stage| -> Result<(), String> {
            if s == Stage::BeforeRename {
                Err("refused late".to_string())
            } else {
                Ok(())
            }
        };
        let p2 = Publish {
            bytes: b"other\n",
            check: &late,
            tmp: OsStr::new(".t2.tmp"),
            ..p
        };
        let f = publish(&p2).unwrap_err();
        assert!(matches!(f.error, PublishError::Check(_)) && f.cleanup.is_none());
        // an injected write failure (half the bytes written): no temp, no change
        let _hook = c3_core::test_hooks::set_thread_hook(WRITE_FAIL_HOOK, "1");
        let p3 = Publish {
            tmp: OsStr::new(".t3.tmp"),
            check: &ok,
            ..p2
        };
        let f = publish(&p3).unwrap_err();
        assert!(matches!(f.error, PublishError::Write(_)), "{f:?}");
        assert_eq!(names(&root_p.join("a/b")), vec!["new.txt".to_string()]);
        assert_eq!(
            std::fs::read_to_string(root_p.join("a/b/new.txt")).unwrap(),
            "hello\n"
        );
        assert_eq!(f.with_cleanup("x".into()), "x");
        drop(dir);
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// (acceptance pass 69, what was left of F67-3) Whether the FILE SYSTEM of `dir_path` can
    /// exchange two names - asked of that directory with one real [`exchange`] of two scratch
    /// files, not of the build target: a Linux build whose scratch directory lies on a file system
    /// that rejects `RENAME_EXCHANGE` must expect the refusal, like a target that has no exchange.
    fn can_exchange(dir_path: &Path) -> bool {
        let dir = Dir::open_ambient_dir(dir_path, ambient_authority()).unwrap();
        let (a, b, kept) = (".c3-probe-a", ".c3-probe-b", ".c3-probe-a.displaced");
        std::fs::write(dir_path.join(a), b"a").unwrap();
        std::fs::write(dir_path.join(b), b"b").unwrap();
        let swapped = matches!(
            exchange(&dir, OsStr::new(a), OsStr::new(b), OsStr::new(kept), None),
            Exchange::Swapped(_)
        );
        for n in [a, b, kept] {
            let _ = std::fs::remove_file(dir_path.join(n));
        }
        swapped
    }

    /// What a write of `inner/own.txt` must do where the file system has no exchange: refuse with
    /// the reason, leave the file's bytes and leave nothing else behind.
    fn assert_refused_for_want_of_an_exchange(root: &Root, root_p: &Path) {
        let (dir, leaf) = root.open_parent(Path::new("inner/own.txt"), false).unwrap();
        let before = std::fs::read(root_p.join("inner").join("own.txt")).unwrap();
        let any = |_: Stage| -> Result<(), String> { Ok(()) };
        let refused = publish_exchange(
            &Publish {
                dir: &dir,
                leaf: &leaf,
                tmp: OsStr::new(".own.refused.tmp"),
                bytes: b"NEW\n",
                permissions: None,
                check: &any,
                race: "x",
            },
            &before,
        )
        .unwrap_err();
        match &refused.error {
            PublishError::Rename(e) => {
                assert_eq!(e.kind(), io::ErrorKind::Unsupported, "{e}");
                assert!(e.to_string().contains("the file was not written"), "{e}");
            }
            other => panic!("{other:?}"),
        }
        assert!(refused.cleanup.is_none(), "the temporary file is removed");
        assert_eq!(
            std::fs::read(root_p.join("inner").join("own.txt")).unwrap(),
            before
        );
        assert_eq!(names(&root_p.join("inner")), vec!["own.txt".to_string()]);
    }

    /// A [`publish_exchange`] of `bytes` onto `<root>/inner/own.txt` whose check (at both stages)
    /// requires the file to read as `basis` - the comparison of the roster writer and the repair.
    /// (F67-3) Only where the file system HAS an atomic exchange: elsewhere the write is refused,
    /// and a test that calls this asks first ([`can_exchange`]).
    fn exchange_own(root: &Root, tmp: &str, bytes: &[u8], basis: &[u8]) -> Exchanged {
        let (dir, leaf) = root.open_parent(Path::new("inner/own.txt"), false).unwrap();
        let check = |_: Stage| -> Result<(), String> {
            match read_file_in(&dir, &leaf) {
                Ok(b) if b == basis => Ok(()),
                _ => Err("changed".to_string()),
            }
        };
        publish_exchange(
            &Publish {
                dir: &dir,
                leaf: &leaf,
                tmp: OsStr::new(tmp),
                bytes,
                permissions: None,
                check: &check,
                race: "x",
            },
            basis,
        )
        .unwrap()
    }

    // (F57-10, F02-2) An editor's save that lands AFTER the last comparison and before the
    // publication (the race hook writes it at `x-publish`) is displaced, not lost: the file holds the
    // new bytes, the edit is kept byte for byte as `own.txt.displaced-<UTC time>` and returned; on
    // this platform the publication was the atomic exchange. Without an edit nothing is left behind.
    // (F62-4, RC4) Two displaced versions of one file with the SAME name stem (two writes in one
    // millisecond) get two different names, each holding its own bytes, and a file that already
    // has the name is never replaced; without hard links the name is one no other write can have.
    #[test]
    fn two_displaced_versions_never_share_a_name_and_nothing_is_replaced() {
        let (base, root_p, _outside) = scratch("displaced");
        let dir_p = root_p.join("inner");
        let dir = Dir::open_ambient_dir(&dir_p, ambient_authority()).unwrap();
        let stem = "own.txt.displaced-20261124T190000.000Z";
        let read = |n: &OsStr| std::fs::read(dir_p.join(n)).unwrap();
        // an earlier displaced edit already has the plain name
        std::fs::write(dir_p.join(stem), b"EARLIER").unwrap();
        std::fs::write(dir_p.join(".a.tmp"), b"FIRST").unwrap();
        std::fs::write(dir_p.join(".b.tmp"), b"SECOND").unwrap();
        let one = place_displaced(&dir, OsStr::new(".a.tmp"), stem, true).unwrap();
        let two = place_displaced(&dir, OsStr::new(".b.tmp"), stem, true).unwrap();
        assert_eq!(one, OsString::from(format!("{stem}-2")));
        assert_eq!(two, OsString::from(format!("{stem}-3")));
        assert_eq!(read(OsStr::new(stem)), b"EARLIER");
        assert_eq!(read(&one), b"FIRST");
        assert_eq!(read(&two), b"SECOND");
        assert!(!dir_p.join(".a.tmp").exists() && !dir_p.join(".b.tmp").exists());
        // without hard links: a name of its own, and nothing that was there is touched
        std::fs::write(dir_p.join(".c.tmp"), b"THIRD").unwrap();
        let three = place_displaced(&dir, OsStr::new(".c.tmp"), stem, false).unwrap();
        let three_s = three.to_string_lossy().to_string();
        assert!(
            three_s.starts_with(&format!("{stem}-")) && three_s.len() == stem.len() + 1 + 32,
            "{three_s}"
        );
        assert_eq!(read(&three), b"THIRD");
        assert_eq!(read(OsStr::new(stem)), b"EARLIER");
        assert_eq!(read(&one), b"FIRST");
        assert_eq!(read(&two), b"SECOND");
        assert!(!dir_p.join(".c.tmp").exists());
        // the stem is the file's name and a UTC time
        let now = displaced_name(OsStr::new("own.txt"));
        assert!(
            now.starts_with("own.txt.displaced-2") && now.ends_with('Z'),
            "{now}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn publish_exchange_keeps_an_edit_saved_before_the_exchange_and_nothing_without_one() {
        let (base, root_p, _outside) = scratch("exchange");
        let root = Root::open(&root_p).unwrap();
        let file = root_p.join("inner").join("own.txt");
        if !can_exchange(&root_p.join("inner")) {
            // (F67-3) this file system has no atomic exchange: the write is refused
            assert_refused_for_want_of_an_exchange(&root, &root_p);
            drop(root);
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        let hook = c3_core::test_hooks::set_thread_hook(
            RACE_HOOK,
            &format!(
                "x-publish|write:{}|EDITED BY HAND, unrelated line",
                file.display()
            ),
        );
        let done = exchange_own(&root, ".own.t1.tmp", b"NEW\n", b"INSIDE\n");
        drop(hook);
        assert_eq!(std::fs::read(&file).unwrap(), b"NEW\n");
        assert_eq!(done.how, Publication::Exchange);
        let kept = done.kept.clone().expect("the displaced edit is kept");
        assert_eq!(kept.unproven, None, "it differs from the basis");
        let kept_name = kept.name.to_string_lossy().to_string();
        assert!(kept_name.starts_with("own.txt.displaced-"), "{kept_name}");
        assert_eq!(
            std::fs::read(root_p.join("inner").join(&kept_name)).unwrap(),
            b"EDITED BY HAND, unrelated line"
        );
        assert_eq!(
            names(&root_p.join("inner")),
            vec!["own.txt".to_string(), kept_name.clone()]
        );
        let notice = done
            .notice("own.txt", |n| n.to_string_lossy().to_string())
            .unwrap();
        assert!(
            notice.contains("a hand edit of own.txt landed during C3's write")
                && notice.contains(&kept_name),
            "{notice}"
        );
        // no edit: the displaced version IS the basis - removed, nothing left, nothing to say
        let done = exchange_own(&root, ".own.t2.tmp", b"NEWER\n", b"NEW\n");
        assert_eq!(done.kept, None);
        assert_eq!(done.notice("own.txt", |_| String::new()), None);
        assert_eq!(std::fs::read(&file).unwrap(), b"NEWER\n");
        assert_eq!(
            names(&root_p.join("inner")),
            vec!["own.txt".to_string(), kept_name]
        );
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    // (F57-10, F02-2; acceptance review 62, answer 3) Without an atomic exchange (forced by its
    // test hook) the write is REFUSED: the file keeps its bytes, the temporary file is gone and the
    // error says why and that nothing was written - never the compare-then-rename, which could
    // lose an edit saved during the write. An edit landing at that moment is therefore still the
    // file. A file that is not there is published without replacing anything.
    #[test]
    fn without_an_exchange_the_write_is_refused_and_the_file_is_as_it_was() {
        let (base, root_p, _outside) = scratch("no-exchange");
        let root = Root::open(&root_p).unwrap();
        let file = root_p.join("inner").join("own.txt");
        let dir = root.open_dir(Path::new("inner"), false).unwrap();
        let any = |_: Stage| -> Result<(), String> { Ok(()) };
        let write = |tmp: &str, bytes: &[u8], basis: &[u8]| {
            publish_exchange(
                &Publish {
                    dir: &dir,
                    leaf: OsStr::new("own.txt"),
                    tmp: OsStr::new(tmp),
                    bytes,
                    permissions: None,
                    check: &any,
                    race: "x",
                },
                basis,
            )
        };
        let _off = c3_core::test_hooks::set_thread_hook(NO_EXCHANGE_HOOK, "1");
        let refused = write(".own.t1.tmp", b"NEW\n", b"INSIDE\n").unwrap_err();
        let why = match &refused.error {
            PublishError::Rename(e) => {
                assert_eq!(e.kind(), io::ErrorKind::Unsupported);
                e.to_string()
            }
            other => panic!("{other:?}"),
        };
        assert!(
            why.contains("no atomic exchange")
                && why.contains("test hook")
                && why.contains("the file was not written"),
            "{why}"
        );
        assert!(refused.cleanup.is_none(), "the temporary file is removed");
        assert_eq!(std::fs::read(&file).unwrap(), b"INSIDE\n");
        assert_eq!(names(&root_p.join("inner")), vec!["own.txt".to_string()]);
        // an edit saved at that very moment is simply the file: nothing replaced it
        let edit = c3_core::test_hooks::set_thread_hook(
            RACE_HOOK,
            &format!("x-publish|write:{}|EDITED", file.display()),
        );
        assert!(write(".own.t2.tmp", b"NEWER\n", b"INSIDE\n").is_err());
        drop(edit);
        assert_eq!(std::fs::read(&file).unwrap(), b"EDITED");
        assert_eq!(names(&root_p.join("inner")), vec!["own.txt".to_string()]);
        // (F67-3) a first write needs no exchange: nothing to displace, nothing replaced - it is
        // made WITHOUT one too (the hook is still on)
        let done = publish_exchange(
            &Publish {
                dir: &dir,
                leaf: OsStr::new("first.txt"),
                tmp: OsStr::new(".first.tmp"),
                bytes: b"FIRST\n",
                permissions: None,
                check: &any,
                race: "x",
            },
            b"",
        )
        .unwrap();
        drop(_off);
        assert_eq!(done.how, Publication::Created);
        assert_eq!(done.kept, None);
        assert_eq!(
            std::fs::read(root_p.join("inner").join("first.txt")).unwrap(),
            b"FIRST\n"
        );
        assert_eq!(
            names(&root_p.join("inner")),
            vec!["first.txt".to_string(), "own.txt".to_string()]
        );
        drop(dir);
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    // (F57-10, F02-2) The Unix twin: the exchange is `renameat2(RENAME_EXCHANGE)` /
    // `renamex_np(RENAME_SWAP)` relative to the directory's descriptor - an edit saved before it is
    // kept byte for byte, the new file carries the permission bits the caller gave it, and the
    // directory renamed away meanwhile (the descriptor still names it) receives the publication.
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    #[test]
    fn publish_exchange_on_unix_swaps_relative_to_the_directory_descriptor() {
        use std::os::unix::fs::PermissionsExt;
        let (base, root_p, _outside) = scratch("exchange-unix");
        let root = Root::open(&root_p).unwrap();
        if !can_exchange(&root_p.join("inner")) {
            // (F67-3) a file system that rejects the exchange: the write is refused
            assert_refused_for_want_of_an_exchange(&root, &root_p);
            drop(root);
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        let (dir, leaf) = root.open_parent(Path::new("inner/own.txt"), false).unwrap();
        let moved = root_p.join("inner-moved");
        let file = moved.join("own.txt");
        // the directory is renamed before the temp file is made; the edit lands before the swap
        let hook = c3_core::test_hooks::set_thread_hook(
            RACE_HOOK,
            &format!("x-publish|write:{}|EDITED BY HAND", file.display()),
        );
        std::fs::rename(root_p.join("inner"), &moved).unwrap();
        let check = |_: Stage| -> Result<(), String> { Ok(()) };
        let done = publish_exchange(
            &Publish {
                dir: &dir,
                leaf: &leaf,
                tmp: OsStr::new(".own.tmp"),
                bytes: b"NEW\n",
                permissions: Some(cap_std::fs::Permissions::from_std(
                    std::fs::Permissions::from_mode(0o640),
                )),
                check: &check,
                race: "x",
            },
            b"INSIDE\n",
        )
        .unwrap();
        drop(hook);
        assert_eq!(done.how, Publication::Exchange);
        assert_eq!(std::fs::read(&file).unwrap(), b"NEW\n");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        let kept = done.kept.expect("kept").name.to_string_lossy().to_string();
        assert!(kept.starts_with("own.txt.displaced-"), "{kept}");
        assert_eq!(std::fs::read(moved.join(&kept)).unwrap(), b"EDITED BY HAND");
        assert_eq!(names(&moved), vec!["own.txt".to_string(), kept]);
        drop(dir);
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// An injected unlink failure (a link held open, a denied delete).
    fn failing_unlink(_dir: &Dir, _name: &OsStr, _dir_attr: bool) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "injected unlink failure",
        ))
    }

    // (0.2.5 R7b, F43-6) A removal that meets entries it cannot remove goes on: everything else is
    // removed, a directory that keeps such an entry stays, the error names the first ten left by
    // their root-relative paths and counts the rest, and the root-level `last` entry (a worktree's
    // `.git`) is kept while anything is left. Once the obstacle is gone the same removal finishes,
    // `last` included.
    #[test]
    fn a_failed_removal_removes_what_it_can_and_names_what_is_left() {
        let (base, root_p, outside) = scratch("partial");
        std::fs::write(root_p.join(".git"), "gitdir: elsewhere\n").unwrap();
        std::fs::write(root_p.join("top.txt"), "x\n").unwrap();
        std::fs::create_dir_all(root_p.join("clean").join("deep")).unwrap();
        std::fs::write(root_p.join("clean").join("deep").join("f.txt"), "x\n").unwrap();
        std::fs::create_dir_all(root_p.join("held")).unwrap();
        std::fs::write(root_p.join("held").join("own.txt"), "x\n").unwrap();
        for i in 0..12 {
            junction_or_symlink(&root_p.join("held").join(format!("l{i:02}")), &outside);
        }
        let root = Root::open(&root_p).unwrap();
        let why = remove_contents(&root, failing_unlink, Some(OsStr::new(".git"))).unwrap_err();
        assert!(
            why.starts_with("12 entries below ") && why.contains("could not be removed"),
            "{why}"
        );
        assert!(
            why.contains("held/l00: the link could not be removed"),
            "{why}"
        );
        assert!(
            why.contains("held/l09:") && !why.contains("held/l10:"),
            "{why}"
        );
        assert!(why.ends_with("; and 2 more"), "{why}");
        // what could be removed is gone; the held directory, its links and `.git` stay
        assert_eq!(names(&root_p), vec![".git".to_string(), "held".to_string()]);
        assert_eq!(names(&root_p.join("held")).len(), 12);
        assert_eq!(
            names(&outside),
            vec!["sentinel.txt".to_string(), "x".to_string()]
        );
        // the obstacle gone: the same removal finishes, `.git` last
        remove_contents(&root, remove_link, Some(OsStr::new(".git"))).unwrap();
        assert!(names(&root_p).is_empty());
        remove_root(root).unwrap();
        assert!(std::fs::symlink_metadata(&root_p).is_err());
        assert_eq!(
            names(&outside),
            vec!["sentinel.txt".to_string(), "x".to_string()]
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // (0.2.5 R7b, F44-3) A FIFO swapped in after the kind check is opened without blocking and
    // refused on its handle - never read, never waited on. (Unix only: Windows keeps named pipes
    // out of the file system.)
    #[cfg(unix)]
    #[test]
    fn a_fifo_swapped_in_after_the_kind_check_is_refused_without_blocking() {
        let (base, root_p, _outside) = scratch("fifo");
        let fifo = root_p.join("inner").join("pipe");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !made {
            eprintln!("skipped: mkfifo is not available");
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        let root = Root::open(&root_p).unwrap();
        let dir = root.open_dir(Path::new("inner"), false).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // the open right after a kind check that saw a regular file
            let r = open_checked(&dir, OsStr::new("pipe")).map(|_| ());
            let _ = tx.send(format!("{r:?}"));
        });
        let got = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the open of a FIFO blocked");
        assert!(got.contains("NotFile"), "{got}");
        // the full path refuses it before it is opened
        assert!(matches!(
            root.read(Path::new("inner/pipe")),
            Err(StepError {
                why: Step::NotFile,
                ..
            })
        ));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// [`publish_exchange_guarded`] of `inner/own.txt` (which holds `INSIDE`) with this check.
    #[cfg(windows)]
    fn guarded_own(
        root: &Root,
        check: &dyn Fn(Stage) -> Result<(), String>,
    ) -> Result<Exchanged, PublishFailure> {
        let (dir, leaf) = root.open_parent(Path::new("inner/own.txt"), false).unwrap();
        publish_exchange_guarded(
            &Publish {
                dir: &dir,
                leaf: &leaf,
                tmp: OsStr::new(".own.g.tmp"),
                bytes: b"NEW\n",
                permissions: None,
                check,
                race: "g",
            },
            b"INSIDE\n",
            8,
        )
    }

    // While another program holds the file the exchange is tried again after a wait - and the
    // caller's check is asked again before each try, so an edit saved during the wait stays.
    #[cfg(windows)]
    #[test]
    fn a_guarded_exchange_asks_the_check_before_every_try() {
        use std::cell::{Cell, RefCell};
        use std::os::windows::fs::OpenOptionsExt;
        let (base, root_p, _outside) = scratch("guard-retry");
        let root = Root::open(&root_p).unwrap();
        let file = root_p.join("inner").join("own.txt");
        let (asked, held) = (Cell::new(0), RefCell::new(None));
        let check = |_: Stage| {
            asked.set(asked.get() + 1);
            match asked.get() {
                // before the create, after the temporary file was written
                1 | 2 => Ok(()),
                // before the first try: a program holds the file and does not share deletion
                3 => {
                    let mut o = std::fs::OpenOptions::new();
                    *held.borrow_mut() = Some(o.read(true).share_mode(1).open(&file).unwrap());
                    Ok(())
                }
                // before the second one: it saved and let go
                _ => {
                    held.borrow_mut().take();
                    std::fs::write(&file, "EDITED").unwrap();
                    Err("changed".to_string())
                }
            }
        };
        let failed = guarded_own(&root, &check).unwrap_err();
        assert!(matches!(&failed.error, PublishError::Check(w) if w == "changed"));
        assert!(failed.cleanup.is_none());
        assert_eq!(asked.get(), 4);
        assert_eq!(std::fs::read(&file).unwrap(), b"EDITED");
        assert_eq!(names(&root_p.join("inner")), ["own.txt"]);
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    // An edit saved after the last check is displaced, kept and named.
    #[cfg(windows)]
    #[test]
    fn a_guarded_exchange_keeps_an_edit_saved_after_its_last_check() {
        let (base, root_p, _outside) = scratch("guard-late");
        let root = Root::open(&root_p).unwrap();
        let file = root_p.join("inner").join("own.txt");
        let asked = std::cell::Cell::new(0);
        let check = |_: Stage| {
            asked.set(asked.get() + 1);
            if asked.get() == 3 {
                std::fs::write(&file, "EDITED").unwrap();
            }
            Ok(())
        };
        let done = guarded_own(&root, &check).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"NEW\n");
        let kept = done.kept.expect("the displaced edit is kept");
        assert_eq!(
            std::fs::read(root_p.join("inner").join(&kept.name)).unwrap(),
            b"EDITED"
        );
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    // The staged file is as closed as the file it will replace from its first byte on, so one a crash
    // leaves behind is too.
    #[cfg(windows)]
    #[test]
    fn a_guarded_exchange_stages_under_the_access_list_of_the_file() {
        let (base, root_p, _outside) = scratch("guard-list");
        let root = Root::open(&root_p).unwrap();
        let inner = root_p.join("inner");
        let own = access_lists::close(&inner, "own.txt");
        let asked = std::cell::Cell::new(0);
        let check = |_: Stage| {
            asked.set(asked.get() + 1);
            if asked.get() == 2 {
                assert_eq!(access_lists::entries(&inner, ".own.g.tmp"), own);
            }
            Ok(())
        };
        guarded_own(&root, &check).unwrap();
        assert_eq!(asked.get(), 3);
        assert_eq!(access_lists::entries(&inner, "own.txt"), own);
        assert_eq!(names(&inner), ["own.txt"]);
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    // The temporary file can hold what the file it replaces keeps private: nobody else can read it
    // before it has that file's mode.
    #[cfg(unix)]
    #[test]
    fn a_staged_file_is_private_until_it_gets_its_final_mode() {
        use cap_std::fs::{MetadataExt, PermissionsExt};
        let (base, root_p, _outside) = scratch("staged-mode");
        let root = Root::open(&root_p).unwrap();
        let (dir, leaf) = root.open_parent(Path::new("inner/own.txt"), false).unwrap();
        let tmp = OsStr::new(".own.m.tmp");
        let p = Publish {
            dir: &dir,
            leaf: &leaf,
            tmp,
            bytes: b"NEW\n",
            permissions: Some(cap_std::fs::Permissions::from_mode(0o644)),
            check: &|_| Ok(()),
            race: "m",
        };
        // as `stage_temp` creates it, before it writes a byte and sets the final mode
        let staged = create_temp(&p, false).unwrap();
        assert_eq!(staged.metadata().unwrap().mode() & 0o7777, 0o600);
        drop(staged);
        dir.remove_file(tmp).unwrap();
        // the published file has the mode it was to get
        publish(&p).unwrap();
        let mode = dir.metadata(&leaf).unwrap().mode();
        assert_eq!(mode & 0o7777, 0o644);
        assert_eq!(names(&root_p.join("inner")), ["own.txt"]);
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn strict_exchange_must_exist_must_not_exist_and_restore_preserve_edits() {
        let (base, root_p, _outside) = scratch("strict-ex");
        let root = Root::open(&root_p).unwrap();
        let dir = root.open_dir(Path::new("inner"), false).unwrap();

        // MustExist refuses when target does not exist
        let missing_err = publish_exchange_strict(
            &Publish {
                dir: &dir,
                leaf: OsStr::new("absent.txt"),
                tmp: OsStr::new(".tmp-me"),
                bytes: b"new\n",
                permissions: None,
                check: &|_| Ok(()),
                race: "test-me",
            },
            b"old\n",
            None,
            ExchangeExpect::MustExist,
        )
        .unwrap_err();
        let _ = missing_err.with_cleanup("missing".into());
        assert!(entry(&dir, OsStr::new("absent.txt")).unwrap().is_none());

        // MustNotExist creates new file and refuses if already present
        std::fs::remove_file(root_p.join("inner").join("absent.txt")).ok();
        let ok = publish_exchange_strict(
            &Publish {
                dir: &dir,
                leaf: OsStr::new("fresh.txt"),
                tmp: OsStr::new(".tmp-mne1"),
                bytes: b"v1\n",
                permissions: None,
                check: &|_| Ok(()),
                race: "test-mne1",
            },
            b"",
            None,
            ExchangeExpect::MustNotExist,
        )
        .unwrap();
        assert_eq!(ok.how, Publication::Created);

        let err_exists = publish_exchange_strict(
            &Publish {
                dir: &dir,
                leaf: OsStr::new("fresh.txt"),
                tmp: OsStr::new(".tmp-mne2"),
                bytes: b"v2\n",
                permissions: None,
                check: &|_| Ok(()),
                race: "test-mne2",
            },
            b"",
            None,
            ExchangeExpect::MustNotExist,
        )
        .unwrap_err();
        let _ = err_exists.with_cleanup("exists".into());
        assert_eq!(
            std::fs::read(root_p.join("inner").join("fresh.txt")).unwrap(),
            b"v1\n"
        );

        // Probe atomic exchange capability first so platforms/filesystems without exchange don't fail (`F12-18`).
        std::fs::write(root_p.join("inner").join(".ex-probe-a"), b"a").unwrap();
        std::fs::write(root_p.join("inner").join(".ex-probe-b"), b"b").unwrap();
        let can_ex = matches!(
            exchange(
                &dir,
                OsStr::new(".ex-probe-a"),
                OsStr::new(".ex-probe-b"),
                OsStr::new(".ex-probe-bk"),
                None,
            ),
            Exchange::Swapped(_)
        );
        let _ = std::fs::remove_file(root_p.join("inner").join(".ex-probe-a"));
        let _ = std::fs::remove_file(root_p.join("inner").join(".ex-probe-b"));
        let _ = std::fs::remove_file(root_p.join("inner").join(".ex-probe-bk"));

        if can_ex {
            // restore_displaced_if_matching preserves a second competing content edit
            std::fs::write(root_p.join("inner").join("r.txt"), b"second_edit\n").unwrap();
            std::fs::write(root_p.join("inner").join("r.disp"), b"first_edit\n").unwrap();
            let err = restore_displaced_if_matching(
                &dir,
                OsStr::new("r.disp"),
                OsStr::new("r.txt"),
                b"our_written\n",
                Some(0o644),
            )
            .unwrap_err();
            assert!(err.contains("second concurrent edit preserved"), "{err}");
            assert_eq!(
                std::fs::read(root_p.join("inner").join("r.txt")).unwrap(),
                b"first_edit\n"
            );
            let disp_count = names(&root_p.join("inner"))
                .into_iter()
                .filter(|n| n.starts_with("r.txt.displaced-"))
                .count();
            assert_eq!(disp_count, 1);

            // restore_displaced_if_matching preserves a concurrent Unix mode-only edit (`F12-11`)
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let rm = root_p.join("inner").join("rmode.txt");
                std::fs::write(&rm, b"same\n").unwrap();
                std::fs::set_permissions(&rm, std::fs::Permissions::from_mode(0o755)).unwrap();
                std::fs::write(root_p.join("inner").join("rmode.disp"), b"orig\n").unwrap();
                let merr = restore_displaced_if_matching(
                    &dir,
                    OsStr::new("rmode.disp"),
                    OsStr::new("rmode.txt"),
                    b"same\n",
                    Some(0o644),
                )
                .unwrap_err();
                assert!(merr.contains("second concurrent edit preserved"), "{merr}");
            }

            // Missing destination never recreates deleted file via hard_link (`F12-11`)
            std::fs::write(root_p.join("inner").join("miss.disp"), b"orig_miss\n").unwrap();
            let miss_err = restore_displaced_if_matching(
                &dir,
                OsStr::new("miss.disp"),
                OsStr::new("miss.txt"),
                b"our_written\n",
                None,
            )
            .unwrap_err();
            assert!(
                miss_err.contains("concurrent deletion detected during restore"),
                "{miss_err}"
            );
            assert!(entry(&dir, OsStr::new("miss.txt")).unwrap().is_none());
            assert_eq!(
                std::fs::read(root_p.join("inner").join("miss.disp")).unwrap(),
                b"orig_miss\n"
            );
        }

        // NO_EXCHANGE_HOOK refuses safely without overwriting displaced or target (`F12-18`)
        std::fs::write(root_p.join("inner").join("u.txt"), b"live_u\n").unwrap();
        std::fs::write(root_p.join("inner").join("u.disp"), b"disp_u\n").unwrap();
        {
            let _off = c3_core::test_hooks::set_thread_hook(NO_EXCHANGE_HOOK, "1");
            let uerr = restore_displaced_if_matching(
                &dir,
                OsStr::new("u.disp"),
                OsStr::new("u.txt"),
                b"live_u\n",
                None,
            )
            .unwrap_err();
            assert!(uerr.contains("cannot safely restore"), "{uerr}");
        }
        assert_eq!(
            std::fs::read(root_p.join("inner").join("u.txt")).unwrap(),
            b"live_u\n"
        );
        assert_eq!(
            std::fs::read(root_p.join("inner").join("u.disp")).unwrap(),
            b"disp_u\n"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rename_noreplace_and_remove_file_if_verified_preserve_competing_entries() {
        let base = std::env::temp_dir().join(format!(
            "c3-contain-noreplace-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let inner = base.join("inner");
        let stage = base.join("stage");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir_all(&stage).unwrap();

        let src_root = Root::open(&inner).unwrap();
        let dst_root = Root::open(&stage).unwrap();

        std::fs::write(inner.join("a.txt"), b"from-a\n").unwrap();
        std::fs::write(stage.join("item"), b"competing\n").unwrap();

        let rerr = rename_noreplace_in(
            src_root.dir(),
            OsStr::new("a.txt"),
            dst_root.dir(),
            OsStr::new("item"),
        )
        .unwrap_err();
        let _ = rerr;
        assert_eq!(std::fs::read(inner.join("a.txt")).unwrap(), b"from-a\n");
        assert_eq!(std::fs::read(stage.join("item")).unwrap(), b"competing\n");

        std::fs::write(inner.join("b.txt"), b"v1\n").unwrap();
        let (bytes1, mode1, id1) =
            open_read_and_id_in(src_root.dir(), OsStr::new("b.txt")).unwrap();
        // Replace b.txt via temp + rename/swap so content/inode change.
        std::fs::write(inner.join("b.repl"), b"v2\n").unwrap();
        std::fs::rename(inner.join("b.repl"), inner.join("b.txt")).unwrap();
        assert!(
            !remove_file_if_verified_in(src_root.dir(), OsStr::new("b.txt"), id1, &bytes1, mode1)
                .unwrap(),
            "replaced file must not be removed"
        );
        assert_eq!(std::fs::read(inner.join("b.txt")).unwrap(), b"v2\n");

        let (bytes2, mode2, id2) =
            open_read_and_id_in(src_root.dir(), OsStr::new("b.txt")).unwrap();
        assert!(remove_file_if_verified_in(
            src_root.dir(),
            OsStr::new("b.txt"),
            id2,
            &bytes2,
            mode2
        )
        .unwrap());
        assert!(!inner.join("b.txt").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_file_if_verified_in_swap_race_preserves_replacement() {
        let base = std::env::temp_dir().join(format!(
            "c3-contain-swaprace-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let root = Root::open(&base).unwrap();
        let fpath = base.join("target.txt");
        std::fs::write(&fpath, b"original\n").unwrap();
        let (bytes, mode, id) = open_read_and_id_in(root.dir(), OsStr::new("target.txt")).unwrap();

        let hook_spec = format!(
            "contain-before-verify-unlink|replace:{}|competing",
            fpath.display()
        );
        {
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &hook_spec);
            let res =
                remove_file_if_verified_in(root.dir(), OsStr::new("target.txt"), id, &bytes, mode)
                    .unwrap();
            assert!(!res, "competing swap right before unlink must return false");
        }
        assert_eq!(
            std::fs::read(&fpath).unwrap(),
            b"competing",
            "competing replacement file must be preserved intact"
        );
        // Clean directory should contain no dangling `.c3-vdel-*` temp slot.
        let left = list(root.dir()).unwrap();
        assert_eq!(left, vec![OsString::from("target.txt")]);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn create_new_file_nofollow_in_refuses_existing_hardlink() {
        let base = std::env::temp_dir().join(format!(
            "c3-contain-hardlink-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let root = Root::open(&base).unwrap();
        let sentinel = base.join("sentinel.txt");
        let events = base.join("events.jsonl");
        std::fs::write(&sentinel, b"DO-NOT-TOUCH\n").unwrap();
        std::fs::hard_link(&sentinel, &events).unwrap();

        let err = create_new_file_nofollow_in(root.dir(), OsStr::new("events.jsonl")).unwrap_err();
        assert!(
            matches!(err, Step::Io(_)),
            "expected Io(AlreadyExists), got {err:?}"
        );
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"DO-NOT-TOUCH\n");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(not(windows))]
    #[test]
    fn remove_file_if_verified_in_preserves_writable_fd_mutation_and_detached_slot_swap() {
        use std::io::Write;
        // 1) Mutate the still-open inode via a writable fd held across verify-to-unlink (`F19-3`).
        let base1 = std::env::temp_dir().join(format!(
            "c3-contain-fdmut-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&base1).unwrap();
        let root1 = Root::open(&base1).unwrap();
        let fpath1 = base1.join("target.txt");
        std::fs::write(&fpath1, b"orig").unwrap();
        let (bytes1, mode1, id1) =
            open_read_and_id_in(root1.dir(), OsStr::new("target.txt")).unwrap();
        let slot_path = base1.join(".tracked-slot");
        let hook1 = format!(
            "contain-after-verify-before-unlink|write_append:{}|+mutated",
            slot_path.display()
        );
        {
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &hook1);
            let res = remove_file_if_verified_with_slot_in(
                root1.dir(),
                OsStr::new("target.txt"),
                id1,
                &bytes1,
                mode1,
                Some(OsStr::new(".tracked-slot")),
            )
            .unwrap();
            assert!(
                !res,
                "writable mutation between verify and unlink must return false"
            );
        }
        assert_eq!(std::fs::read(&fpath1).unwrap(), b"orig+mutated");
        assert!(!slot_path.exists());
        let _ = std::fs::remove_dir_all(&base1);

        // 2) Replace the detached slot entry between verify and unlink (`F19-3`).
        let base2 = std::env::temp_dir().join(format!(
            "c3-contain-slotswap-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&base2).unwrap();
        let root2 = Root::open(&base2).unwrap();
        let fpath2 = base2.join("target.txt");
        std::fs::write(&fpath2, b"orig2").unwrap();
        let (bytes2, mode2, id2) =
            open_read_and_id_in(root2.dir(), OsStr::new("target.txt")).unwrap();
        let slot_path2 = base2.join(".tracked-slot2");
        let hook2 = format!(
            "contain-after-verify-before-unlink|replace:{}|swapped-slot",
            slot_path2.display()
        );
        {
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &hook2);
            let res = remove_file_if_verified_with_slot_in(
                root2.dir(),
                OsStr::new("target.txt"),
                id2,
                &bytes2,
                mode2,
                Some(OsStr::new(".tracked-slot2")),
            )
            .unwrap();
            assert!(!res, "detached slot swap before unlink must return false");
        }
        assert_eq!(std::fs::read(&slot_path2).unwrap(), b"swapped-slot");
        let _ = std::fs::remove_dir_all(&base2);
        let _ = std::io::stdout().flush();
    }

    #[test]
    fn publish_refuses_and_preserves_substituted_temp_and_dup_link_guard() {
        let base = std::env::temp_dir().join(format!(
            "c3-contain-f21-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let root = Root::open(&base).unwrap();

        // 1) F21-16: Substituting the staged temp file before publish refuses publication AND
        //    preserves the competing temp bytes without deleting them.
        let leaf = base.join("dest.txt");
        let tmp = base.join("dest.txt.tmp");
        std::fs::write(&leaf, b"old-dest").unwrap();
        let hook = format!("f21-tmp-publish|replace:{}|COMPETING-TMP", tmp.display());
        {
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &hook);
            let err = publish(&Publish {
                dir: root.dir(),
                leaf: OsStr::new("dest.txt"),
                tmp: OsStr::new("dest.txt.tmp"),
                bytes: b"new-dest",
                permissions: None,
                check: &|_| Ok(()),
                race: "f21-tmp",
            })
            .unwrap_err();
            assert!(matches!(err.error, PublishError::Rename(_)));
        }
        assert_eq!(std::fs::read(&leaf).unwrap(), b"old-dest");
        assert_eq!(std::fs::read(&tmp).unwrap(), b"COMPETING-TMP");

        // 2) F21-7: remove_duplicate_link_if_id_matches_in refuses if restored live target is missing
        //    (nlink == 1), preserving the sole staged copy intact.
        let staged = base.join("staged.txt");
        std::fs::write(&staged, b"sole-copy").unwrap();
        let (_, _, sid) = open_read_and_id_in(root.dir(), OsStr::new("staged.txt")).unwrap();
        let removed = remove_duplicate_link_if_id_matches_in(
            root.dir(),
            OsStr::new("staged.txt"),
            sid,
            None,
            Some((root.dir(), OsStr::new("missing-live.txt"))),
        )
        .unwrap();
        assert!(
            !removed,
            "must not unlink sole copy when restored link is absent"
        );
        assert_eq!(std::fs::read(&staged).unwrap(), b"sole-copy");

        // 3) F23-3 (RC1): In-place mutation of staged temp inode via `write:` hook refuses publish
        //    and leaves destination untouched.
        let leaf3 = base.join("dest3.txt");
        let tmp3 = base.join("dest3.txt.tmp");
        std::fs::write(&leaf3, b"orig-dest3").unwrap();
        let hook3 = format!("f23-mut-publish|write:{}|MUTATED-INPLACE", tmp3.display());
        {
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &hook3);
            let err = publish(&Publish {
                dir: root.dir(),
                leaf: OsStr::new("dest3.txt"),
                tmp: OsStr::new("dest3.txt.tmp"),
                bytes: b"expected-dest3",
                permissions: None,
                check: &|_| Ok(()),
                race: "f23-mut",
            })
            .unwrap_err();
            assert!(matches!(err.error, PublishError::Rename(_)));
        }
        assert_eq!(std::fs::read(&leaf3).unwrap(), b"orig-dest3");
        assert_eq!(std::fs::read(&tmp3).unwrap(), b"MUTATED-INPLACE");

        // 4) F23-2 (RC1): Removing restored live target immediately before duplicate-link unlink
        //    preserves the sole competing bytes (blocked by non-share-delete on Windows; recovered
        //    from open descriptor on Unix).
        let live4 = base.join("live4.txt");
        let staged4 = base.join("staged4.txt");
        std::fs::write(&staged4, b"sole-competing-bytes").unwrap();
        std::fs::hard_link(&staged4, &live4).unwrap();
        let (_, _, sid4) = open_read_and_id_in(root.dir(), OsStr::new("staged4.txt")).unwrap();
        let hook4 = format!(
            "contain-dup-after-live-check-before-unlink|remove:{}|x",
            live4.display()
        );
        {
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &hook4);
            let _ = remove_duplicate_link_if_id_matches_in(
                root.dir(),
                OsStr::new("staged4.txt"),
                sid4,
                None,
                Some((root.dir(), OsStr::new("live4.txt"))),
            )
            .unwrap();
        }
        let surviving = std::fs::read(&live4).or_else(|_| std::fs::read(&staged4));
        assert_eq!(
            surviving.unwrap(),
            b"sole-competing-bytes",
            "sole competing copy must survive concurrent live-link deletion"
        );

        // 5) F23-15 (RC1): Substituting the displaced exchange temp before settle_displaced unlink
        //    preserves the competing sentinel instead of deleting it.
        let leaf5 = base.join("dest5.txt");
        #[cfg(windows)]
        let displaced5 = base.join("dest5.txt.tmp.displaced");
        #[cfg(not(windows))]
        let displaced5 = base.join("dest5.txt.tmp");
        std::fs::write(&leaf5, b"basis5").unwrap();
        let hook5 = format!(
            "contain-settle-displaced-before-unlink|replace:{}|SENTINEL-DISPLACED",
            displaced5.display()
        );
        {
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &hook5);
            let ex = publish_exchange_strict(
                &Publish {
                    dir: root.dir(),
                    leaf: OsStr::new("dest5.txt"),
                    tmp: OsStr::new("dest5.txt.tmp"),
                    bytes: b"new5",
                    permissions: None,
                    check: &|_| Ok(()),
                    race: "f23-settle",
                },
                b"basis5",
                None,
                ExchangeExpect::MustExist,
            )
            .unwrap();
            let kept = ex
                .kept
                .expect("substituted displaced temp must be preserved in Kept");
            assert_eq!(
                std::fs::read(base.join(&kept.name)).unwrap(),
                b"SENTINEL-DISPLACED"
            );
        }

        // 6) F23-6 (RC2): MustNotExist uses atomic no-replace publication leaving nlink == 1 and
        //    no temporary link residue.
        let leaf6 = base.join("new6.txt");
        let tmp6 = base.join("new6.txt.tmp");
        let ex6 = publish_exchange_strict(
            &Publish {
                dir: root.dir(),
                leaf: OsStr::new("new6.txt"),
                tmp: OsStr::new("new6.txt.tmp"),
                bytes: b"brand-new-6",
                permissions: None,
                check: &|_| Ok(()),
                race: "f23-new6",
            },
            b"",
            None,
            ExchangeExpect::MustNotExist,
        )
        .unwrap();
        assert_eq!(ex6.how, Publication::Created);
        assert!(ex6.cleanup.is_none());
        assert!(
            !tmp6.exists(),
            "no temporary link may remain after creation"
        );
        assert_eq!(std::fs::read(&leaf6).unwrap(), b"brand-new-6");
        let f6 = open_file_in(root.dir(), OsStr::new("new6.txt")).unwrap();
        assert_eq!(file_nlink(&f6).unwrap(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    fn staged_publish<'a>(
        root: &'a Root,
        leaf: &'a str,
        tmp: &'a str,
        bytes: &'a [u8],
        race: &'static str,
    ) -> Publish<'a> {
        Publish {
            dir: root.dir(),
            leaf: OsStr::new(leaf),
            tmp: OsStr::new(tmp),
            bytes,
            permissions: None,
            check: &|_| Ok(()),
            race,
        }
    }

    // (F25-8) Without an atomic no-replace rename a creation is refused BEFORE anything is
    // published: no file under the final name, no second link, no temporary file.
    #[test]
    fn f25_8_a_creation_without_a_no_replace_rename_leaves_nothing() {
        let (base, root_p, _outside) = scratch("norepl");
        let root = Root::open(&root_p.join("inner")).unwrap();
        let before = names(&root_p.join("inner"));
        {
            let _g = c3_core::test_hooks::set_thread_hook(NO_NOREPLACE_HOOK, "1");
            for expect in [ExchangeExpect::MustNotExist, ExchangeExpect::Any] {
                let err = publish_exchange_strict(
                    &staged_publish(&root, "new.txt", ".new.tmp", b"NEW", "f25-8"),
                    b"",
                    None,
                    expect,
                )
                .unwrap_err();
                match &err.error {
                    PublishError::Rename(e) => {
                        assert_eq!(e.kind(), io::ErrorKind::Unsupported, "{e}");
                    }
                    other => panic!("{other:?}"),
                }
                assert!(err.cleanup.is_none(), "{:?}", err.cleanup);
                assert_eq!(names(&root_p.join("inner")), before);
            }
        }
        let made = publish_exchange_strict(
            &staged_publish(&root, "new.txt", ".new.tmp", b"NEW", "f25-8"),
            b"",
            None,
            ExchangeExpect::MustNotExist,
        )
        .unwrap();
        assert_eq!(made.how, Publication::Created);
        let f = open_file_in(root.dir(), OsStr::new("new.txt")).unwrap();
        assert_eq!(file_nlink(&f).unwrap(), 1);
        drop((f, root));
        let _ = std::fs::remove_dir_all(&base);
    }

    // (F25-4) A file that takes the staged name between the last check and the publication is never
    // reported as published, is left as it is, and the version it displaced is kept.
    #[test]
    fn f25_4_a_staged_file_swapped_after_its_check_is_not_a_success() {
        let (base, root_p, _outside) = scratch("swapped");
        let dir_p = root_p.join("inner");
        let root = Root::open(&dir_p).unwrap();
        let hook = |tmp: &str| {
            c3_core::test_hooks::set_thread_hook(
                RACE_HOOK,
                &format!(
                    "f25-4-verified|replace:{}|FOREIGN",
                    dir_p.join(tmp).display()
                ),
            )
        };
        let all = || -> Vec<Vec<u8>> {
            names(&dir_p)
                .iter()
                .map(|n| std::fs::read(dir_p.join(n)).unwrap())
                .collect()
        };
        let refused = |e: &PublishFailure| match &e.error {
            PublishError::Rename(e) => e.to_string(),
            other => panic!("{other:?}"),
        };

        // a plain publication
        let r = {
            let _g = hook(".a.tmp");
            publish(&staged_publish(&root, "a.txt", ".a.tmp", b"OURS", "f25-4"))
        };
        let why = refused(&r.unwrap_err());
        assert!(why.contains("not the version C3 staged"), "{why}");
        assert!(
            all().iter().any(|b| b == b"FOREIGN"),
            "left as it is: {why}"
        );

        // a creation that must not replace
        let r = {
            let _g = hook(".b.tmp");
            publish_exchange_strict(
                &staged_publish(&root, "b.txt", ".b.tmp", b"OURS", "f25-4"),
                b"",
                None,
                ExchangeExpect::MustNotExist,
            )
        };
        let why = refused(&r.unwrap_err());
        assert!(why.contains("not the version C3 staged"), "{why}");

        // an exchange: the old version survives under a name of its own
        if can_exchange(&dir_p) {
            std::fs::write(dir_p.join("c.txt"), "OLD VERSION").unwrap();
            let r = {
                let _g = hook(".c.tmp");
                publish_exchange_strict(
                    &staged_publish(&root, "c.txt", ".c.tmp", b"OURS", "f25-4"),
                    b"OLD VERSION",
                    None,
                    ExchangeExpect::MustExist,
                )
            };
            refused(&r.unwrap_err());
            assert!(all().iter().any(|b| b == b"OLD VERSION"));
        }
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A renamed file that cannot be found while it is still open - every file on a Windows drive
    /// mounted into WSL - was published all the same. What is found after it was closed still has to
    /// be that file with those bytes.
    #[test]
    fn a_published_file_that_is_hidden_while_open_is_published() {
        let (base, root_p, _outside) = scratch("held");
        let root = Root::open(&root_p).unwrap();
        let _h = c3_core::test_hooks::set_thread_hook(HELD_IS_HIDDEN_HOOK, "1");
        let put = || publish(&staged_publish(&root, "a.txt", ".a.tmp", b"OURS", "held"));
        for _ in 0..2 {
            put().unwrap();
            assert_eq!(std::fs::read(root_p.join("a.txt")).unwrap(), b"OURS");
        }
        let at = root_p.join("a.txt");
        for how in ["remove", "replace"] {
            if cfg!(windows) && how == "replace" {
                continue; // the open file keeps its name there
            }
            let _g = c3_core::test_hooks::set_thread_hook(
                RACE_HOOK,
                &format!("held-renamed|{how}:{}|OURS", at.display()),
            );
            put().unwrap_err();
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// (@911) An exchange and a create without replacing get the same second look, and it is a real one:
    /// what was written meanwhile is found. A name that leads elsewhere after the reading is no success.
    #[test]
    fn every_publication_looks_twice_and_at_the_name_again() {
        let (base, root_p, _outside) = scratch("twice");
        let root = Root::open(&root_p).unwrap();
        let hook = c3_core::test_hooks::set_thread_hook;
        let at = root_p.join("a.txt");
        let spec = |leaf| staged_publish(&root, leaf, ".a.tmp", b"OURS", "twice");
        let create = || {
            let p = spec("a.txt");
            publish_exchange_strict(&p, b"", None, ExchangeExpect::MustNotExist).map(|_| ())
        };
        let swap = || {
            std::fs::write(&at, "OLD").unwrap();
            let p = spec("a.txt");
            publish_exchange_strict(&p, b"OLD", None, ExchangeExpect::MustExist).map(|_| ())
        };
        let plain = || publish(&spec("a.txt"));
        let edit = format!("twice-second-look|write:{}|THEIRS", at.display());
        let taken = format!("twice-read-back|replace:{}|OURS", at.display());
        let exchanges = can_exchange(&root_p);
        type Put<'a> = &'a dyn Fn() -> Result<(), PublishFailure>;
        let ways: [(&str, Put<'_>); 3] = [("create", &create), ("swap", &swap), ("plain", &plain)];
        for (way, put) in ways {
            if way == "swap" && !exchanges {
                continue;
            }
            let _ = std::fs::remove_file(&at);
            {
                let _h = hook(HELD_IS_HIDDEN_HOOK, "1");
                put().unwrap_or_else(|e| panic!("{way}: {e:?}"));
                assert_eq!(std::fs::read(&at).unwrap(), b"OURS");
                let _ = std::fs::remove_file(&at);
                let _g = hook(RACE_HOOK, &edit);
                assert!(put().is_err(), "{way}: an edit was not seen");
            }
            if cfg!(windows) {
                continue; // the open file keeps its name there
            }
            let _ = std::fs::remove_file(&at);
            let _g = hook(RACE_HOOK, &taken);
            assert!(put().is_err(), "{way}: another file has the name");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    // (F27-5) The destination disappears between the rename and the look at it: nothing was durably
    // published, in none of the three ways, and what an exchange displaced is kept. Only a marker its
    // reader consumes may be gone.
    #[test]
    fn f27_5_a_publication_that_is_gone_at_once_is_a_failure() {
        let (base, root_p, _outside) = scratch("gone");
        let dir_p = root_p.join("inner");
        let root = Root::open(&dir_p).unwrap();
        let hook = |leaf: &str| {
            c3_core::test_hooks::set_thread_hook(
                RACE_HOOK,
                &format!("f27-5-renamed|remove:{}|", dir_p.join(leaf).display()),
            )
        };
        // (Windows keeps the staged file open for the check; whether its name can be taken away
        // meanwhile decides which of the two results there is)
        let gone = |leaf: &str| !dir_p.join(leaf).exists();
        let refused = |r: Result<(), PublishFailure>| match r.unwrap_err().error {
            PublishError::Rename(e) => {
                assert_eq!(e.kind(), io::ErrorKind::NotFound, "{e}");
                assert!(e.to_string().contains("not durably written"), "{e}");
            }
            other => panic!("{other:?}"),
        };

        let r = {
            let _g = hook("a.txt");
            publish(&staged_publish(&root, "a.txt", ".a.tmp", b"OURS", "f27-5"))
        };
        assert!(gone("a.txt"), "the fixture removes the published file");
        refused(r);

        let r = {
            let _g = hook("m.kick");
            publish_consumable_marker(&staged_publish(&root, "m.kick", ".m.tmp", b"OURS", "f27-5"))
        };
        assert!(gone("m.kick"));
        r.unwrap();

        let r = {
            let _g = hook("b.txt");
            publish_exchange_strict(
                &staged_publish(&root, "b.txt", ".b.tmp", b"OURS", "f27-5"),
                b"",
                None,
                ExchangeExpect::MustNotExist,
            )
        };
        assert!(gone("b.txt"));
        refused(r.map(|_| ()));

        if can_exchange(&dir_p) {
            std::fs::write(dir_p.join("c.txt"), "OLD VERSION").unwrap();
            let r = {
                let _g = hook("c.txt");
                publish_exchange_strict(
                    &staged_publish(&root, "c.txt", ".c.tmp", b"OURS", "f27-5"),
                    b"OLD VERSION",
                    None,
                    ExchangeExpect::MustExist,
                )
            };
            refused(r.map(|_| ()));
            let kept = names(&dir_p)
                .iter()
                .any(|n| std::fs::read(dir_p.join(n)).unwrap() == b"OLD VERSION");
            assert!(kept, "the displaced version is kept: {:?}", names(&dir_p));
        }
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    // (F25-4, Windows) While the verified staged file is held, nothing can write to it.
    #[cfg(windows)]
    #[test]
    fn f25_4_the_verified_staged_file_cannot_be_written_to() {
        let (base, root_p, _outside) = scratch("held");
        let root = Root::open(&root_p.join("inner")).unwrap();
        let own = root_p.join("inner").join("own.txt");
        let held = open_staged_in(root.dir(), OsStr::new("own.txt")).unwrap();
        assert!(std::fs::OpenOptions::new().write(true).open(&own).is_err());
        assert_eq!(std::fs::read(&own).unwrap(), b"INSIDE\n");
        drop(held);
        assert!(std::fs::OpenOptions::new().write(true).open(&own).is_ok());
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    // (F25-2) Another file takes the name of the duplicate link after the last look at the restored
    // file: it is not ours, so it is not removed, and the removal is not called a success.
    #[test]
    fn f25_2_a_file_that_takes_the_name_of_a_duplicate_link_survives() {
        for detach in [None, Some("aside.txt")] {
            if cfg!(windows) && detach.is_some() {
                continue; // Windows removes the link by its handle and needs no slot
            }
            let (base, root_p, _outside) = scratch("dupslot");
            let dir_p = root_p.join("inner");
            let root = Root::open(&dir_p).unwrap();
            let (dup, live) = (dir_p.join("dup.txt"), dir_p.join("live.txt"));
            let slot = dir_p.join(detach.unwrap_or("dup.txt"));
            std::fs::write(&dup, "RESTORED").unwrap();
            std::fs::hard_link(&dup, &live).unwrap();
            let (_, _, id) = open_read_and_id_in(root.dir(), OsStr::new("dup.txt")).unwrap();
            let removed = {
                let _g = c3_core::test_hooks::set_thread_hook(
                    RACE_HOOK,
                    &format!(
                        "contain-dup-after-live-check-before-unlink|replace:{}|SENTINEL",
                        slot.display()
                    ),
                );
                remove_duplicate_link_if_id_matches_in(
                    root.dir(),
                    OsStr::new("dup.txt"),
                    id,
                    detach.map(OsStr::new),
                    Some((root.dir(), OsStr::new("live.txt"))),
                )
                .unwrap()
            };
            assert_eq!(std::fs::read(&live).unwrap(), b"RESTORED");
            assert!(!removed, "{detach:?}");
            assert_eq!(std::fs::read(&slot).unwrap(), b"SENTINEL", "{detach:?}");
            drop(root);
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    // (F25-3) The last name of a file disappears while C3 removes its duplicate link: the bytes are
    // written back from the open handle, and when that fails it is an error, not a quiet `false`.
    #[cfg(unix)]
    #[test]
    fn f25_3_a_failed_recovery_of_the_last_copy_is_reported() {
        let (base, root_p, _outside) = scratch("recreate");
        let dir_p = root_p.join("inner");
        let root = Root::open(&dir_p).unwrap();
        let (slot, live) = (dir_p.join("slot.txt"), dir_p.join("live.txt"));
        let race = format!("contain-dup-after-unlink|remove:{}|x", live.display());
        let run = || {
            let (_, _, id) = open_read_and_id_in(root.dir(), OsStr::new("slot.txt")).unwrap();
            let _g = c3_core::test_hooks::set_thread_hook(RACE_HOOK, &race);
            remove_duplicate_link_if_id_matches_in(
                root.dir(),
                OsStr::new("slot.txt"),
                id,
                None,
                Some((root.dir(), OsStr::new("live.txt"))),
            )
        };
        std::fs::write(&slot, "THE ONLY COPY").unwrap();
        std::fs::hard_link(&slot, &live).unwrap();
        assert!(!run().unwrap());
        assert!(!live.exists());
        assert_eq!(std::fs::read(&slot).unwrap(), b"THE ONLY COPY");

        std::fs::hard_link(&slot, &live).unwrap();
        let err = {
            let _w = c3_core::test_hooks::set_thread_hook(WRITE_FAIL_HOOK, "1");
            run().unwrap_err()
        };
        assert!(err.to_string().contains("could NOT be put back"), "{err}");
        assert!(
            err.to_string().contains("injected write failure"),
            "every failed step is named: {err}"
        );
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }
}
