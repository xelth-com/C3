//! (0.3.0) A run's files, bound to the directories its start checked.
//!
//! `state_dir::run_dirs` (crate `c3`) opens the task directory and its `handoffs/` or `work/`
//! without following a link. The run then KEEPS those handles here ([`hold`]) until it ends, and
//! every function of this module that is given a path in or below a held directory works relative
//! to the handle: sub-directories are opened one at a time without following them, and the file
//! itself is never followed either. A path outside every held directory goes to `std::fs`
//! unchanged, so the writers of a run call this module for all their files.
//!
//! **What is promised.** While a run holds its directories, a record C3 writes lands in the
//! directory that was checked at the start, or the write fails with one line that names the path.
//! A task directory, `handoffs/` or `work/` that is exchanged for a link while the run writes does
//! not redirect a record (on Linux and macOS the records go on into the directory that was
//! checked, wherever it was renamed to; on Windows the held handle refuses the exchange). A
//! directory below them that became a link refuses the write. The stores that are read to be
//! written back (`sessions.json`, `findings.json`, the recovery records, the status file) are read
//! through the same handles. A process that C3 starts (a detached run's background, a panel member)
//! gets the path, not the handle, and checks the directories itself when it starts. Within one process
//! the first check binds: a later one takes the directories held already, makes none that is missing
//! and refuses when the path leads to another one by then (`state_dir::run_dirs`).
//!
//! **What is out of scope.** A process with the operator's own rights that writes into the real
//! directory; files an engine CLI writes by itself; a command that is
//! not a run (`--status`, `--kick`, `c3 findings`) in a task whose directory, or one of the
//! directories it reads there, is already a link: it holds nothing and goes by path (in any other task it
//! holds them too, and refuses a FILE that is a link). The collab root itself is not held.
//! A link that takes a file's name between the check and the rename that publishes a record is
//! replaced, not followed: its target stays as it is. Names are compared case-folded on Windows only,
//! so on a macOS volume that ignores case a path spelled in another case than the held one goes by
//! path. A command that is not a run holds its directories under the one spelling it was given, a
//! run also under the resolved one.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::Dir;

/// One held directory.
struct Entry {
    id: u64,
    /// The directory's path as the run names it, in the form [`names`] gives.
    names: Vec<OsString>,
    /// The canonical form of its PARENT when it was held: how another spelling of the same place
    /// (a link above the directory, an 8.3 name) is recognised. Never the directory's own.
    parent: Option<PathBuf>,
    dir: Arc<Dir>,
}

static HELD: RwLock<Vec<Entry>> = RwLock::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

/// The directories a run holds; dropping it lets go of them.
#[derive(Debug, Default)]
#[must_use = "the run's directories are let go when this guard drops"]
pub struct Held(Vec<u64>);

impl Held {
    /// Take over what `other` holds.
    pub fn join(&mut self, mut other: Held) {
        self.0.append(&mut other.0);
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if self.0.is_empty() {
            return;
        }
        let mut held = HELD.write().unwrap_or_else(|p| p.into_inner());
        held.retain(|e| !self.0.contains(&e.id));
    }
}

/// Hold `dir`, which the caller opened at `path` without following it: until the guard drops, this
/// module reaches everything at or below `path` through `dir`.
pub fn hold(path: &Path, dir: Dir) -> Held {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let entry = Entry {
        id,
        names: names(path),
        parent: path.parent().and_then(|p| std::fs::canonicalize(p).ok()),
        dir: Arc::new(dir),
    };
    HELD.write().unwrap_or_else(|p| p.into_inner()).push(entry);
    Held(vec![id])
}

/// `path` made absolute and split into names, `.` and `..` resolved by text (a run joins its paths
/// to the directory it holds, so both sides read the same way; a path that reaches it by a `..` after
/// a link is not recognised); a Windows verbatim
/// drive prefix reads as the plain one.
fn names(path: &Path) -> Vec<OsString> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out: Vec<OsString> = Vec::new();
    for c in abs.components() {
        match c {
            Component::CurDir | Component::RootDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Prefix(p) => out.push(prefix_name(p.kind(), p.as_os_str())),
            Component::Normal(n) => out.push(n.to_os_string()),
        }
    }
    out
}

fn prefix_name(kind: std::path::Prefix<'_>, raw: &OsStr) -> OsString {
    use std::path::Prefix;
    match kind {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
            format!("{}:", d.to_ascii_uppercase() as char).into()
        }
        Prefix::UNC(s, h) | Prefix::VerbatimUNC(s, h) => {
            let mut o = OsString::from(r"\\");
            o.push(s);
            o.push(r"\");
            o.push(h);
            o
        }
        _ => raw.to_os_string(),
    }
}

fn same(a: &OsStr, b: &OsStr) -> bool {
    a == b
        || (cfg!(windows)
            && crate::paths::repo_relative(Path::new(a), Path::new(b)).as_deref() == Some(""))
}

fn starts_with(path: &[OsString], dir: &[OsString]) -> bool {
    path.len() >= dir.len() && path.iter().zip(dir).all(|(a, b)| same(a, b))
}

/// The nearest held directory at or above `path`, and the names below it. `None`: no run of this
/// process holds a directory there.
fn held_above(path: &Path) -> Option<(Arc<Dir>, Vec<OsString>)> {
    let held = HELD.read().unwrap_or_else(|p| p.into_inner());
    if held.is_empty() {
        return None;
    }
    let nearest = |want: &[OsString]| {
        held.iter()
            .filter(|e| starts_with(want, &e.names))
            .max_by_key(|e| (e.names.len(), e.id))
            .map(|e| (Arc::clone(&e.dir), want[e.names.len()..].to_vec()))
    };
    let want = names(path);
    if let Some(found) = nearest(&want) {
        return Some(found);
    }
    // another spelling: the names from the held directory on are the same, and what is above it is
    // the same place
    let abs = std::path::absolute(path).ok()?;
    for e in held.iter() {
        let (Some(own), Some(parent)) = (e.names.last(), e.parent.as_ref()) else {
            continue;
        };
        for at in abs.ancestors() {
            if at.file_name().is_some_and(|n| same(n, own))
                && at
                    .parent()
                    .and_then(|p| std::fs::canonicalize(p).ok())
                    .is_some_and(|p| p == *parent)
            {
                let mut full = e.names.clone();
                full.extend(
                    abs.strip_prefix(at)
                        .ok()?
                        .components()
                        .map(|c| c.as_os_str().to_os_string()),
                );
                return nearest(&full);
            }
        }
    }
    None
}

/// `e` with the path it is about.
fn at(path: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

fn link_refusal(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "{} is a link - C3 never goes through a link in a run's directory (its target is untouched)",
            path.display()
        ),
    )
}

fn is_link(m: &cap_std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        // FILE_ATTRIBUTE_REPARSE_POINT: every reparse point counts as a link
        use cap_std::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}

/// Why `name` of `dir` did not open: a link says so, anything else keeps the system's words.
fn why(dir: &Dir, name: &OsStr, path: &Path, e: io::Error) -> io::Error {
    match dir.symlink_metadata(name) {
        Ok(m) if is_link(&m) => link_refusal(path),
        _ => at(path, e),
    }
}

/// The directory `below` a held one, one name at a time and never through a link; `path` is where
/// it lies, for the messages.
fn walk(held: &Dir, below: &[OsString], path: &Path, create: bool) -> io::Result<Dir> {
    let mut cur = held.try_clone().map_err(|e| at(path, e))?;
    for (i, name) in below.iter().enumerate() {
        let here = || {
            path.ancestors()
                .nth(below.len() - 1 - i)
                .unwrap_or(path)
                .to_path_buf()
        };
        let open = |d: &Dir| -> io::Result<Dir> {
            let next = d
                .open_dir_nofollow(name)
                .map_err(|e| why(d, name, &here(), e))?;
            match next.dir_metadata() {
                Ok(m) if is_link(&m) => Err(link_refusal(&here())),
                Ok(_) => Ok(next),
                Err(e) => Err(at(&here(), e)),
            }
        };
        let next = match open(&cur) {
            Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                match cur.create_dir(name) {
                    Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
                        return Err(at(&here(), e))
                    }
                    _ => {}
                }
                open(&cur)?
            }
            other => other?,
        };
        cur = next;
    }
    Ok(cur)
}

/// Where a path of a run lies: its directory's handle and its name there.
struct Place {
    dir: Dir,
    /// `None`: the path is the held directory itself.
    name: Option<OsString>,
}

/// `Ok(None)`: not a path of a run; the caller goes by path.
fn place(path: &Path) -> io::Result<Option<Place>> {
    let Some((held, mut below)) = held_above(path) else {
        return Ok(None);
    };
    let name = below.pop();
    let dir = walk(&held, &below, path.parent().unwrap_or(path), false)?;
    Ok(Some(Place { dir, name }))
}

/// [`place`] for an operation on an entry of a directory.
fn entry(path: &Path) -> io::Result<Option<(Dir, OsString)>> {
    match place(path)? {
        None => Ok(None),
        Some(Place {
            dir,
            name: Some(name),
        }) => Ok(Some((dir, name))),
        Some(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is a directory a run holds", path.display()),
        )),
    }
}

/// How [`open_with`] opens a file (the fields are those of `std::fs::OpenOptions`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Open {
    pub read: bool,
    pub write: bool,
    pub append: bool,
    pub create: bool,
    pub create_new: bool,
    pub truncate: bool,
    /// Windows: others may open the file for reading only while it is open (a lock file).
    pub share_read_only: bool,
}

/// Open the file at `path`.
pub fn open_with(path: &Path, o: Open) -> io::Result<std::fs::File> {
    let Some((dir, name)) = entry(path)? else {
        let mut s = std::fs::OpenOptions::new();
        s.read(o.read)
            .write(o.write)
            .append(o.append)
            .create(o.create)
            .create_new(o.create_new)
            .truncate(o.truncate);
        #[cfg(windows)]
        if o.share_read_only {
            use std::os::windows::fs::OpenOptionsExt;
            s.share_mode(1);
        }
        return s.open(path);
    };
    let mut c = cap_std::fs::OpenOptions::new();
    c.read(o.read)
        .write(o.write)
        .append(o.append)
        .create(o.create)
        .create_new(o.create_new)
        .truncate(o.truncate)
        .follow(FollowSymlinks::No);
    #[cfg(windows)]
    if o.share_read_only {
        use cap_std::fs::OpenOptionsExt;
        c.share_mode(1);
    }
    #[cfg(unix)]
    if o.read && !o.write && !o.append {
        // a FIFO that took the name opens at once and is refused below
        use cap_fs_ext::OpenOptionsSyncExt;
        c.nonblock(true);
    }
    let f = dir.open_with(&name, &c).map_err(|e| {
        #[cfg(windows)]
        if o.share_read_only && matches!(e.raw_os_error(), Some(32) | Some(33)) {
            // the caller of a lock reads the system's code
            return e;
        }
        why(&dir, &name, path, e)
    })?;
    let m = f.metadata().map_err(|e| at(path, e))?;
    if is_link(&m) {
        return Err(link_refusal(path));
    }
    if !m.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", path.display()),
        ));
    }
    Ok(f.into_std())
}

/// `std::fs::File::create`.
pub fn create(path: &Path) -> io::Result<std::fs::File> {
    open_with(
        path,
        Open {
            write: true,
            create: true,
            truncate: true,
            ..Open::default()
        },
    )
}

/// `std::fs::File::open`.
pub fn open(path: &Path) -> io::Result<std::fs::File> {
    open_with(
        path,
        Open {
            read: true,
            ..Open::default()
        },
    )
}

/// The file opened to add at its end, made when it is not there.
pub fn append(path: &Path) -> io::Result<std::fs::File> {
    open_with(
        path,
        Open {
            append: true,
            create: true,
            ..Open::default()
        },
    )
}

/// `std::fs::write`.
pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    create(path.as_ref())?.write_all(bytes.as_ref())
}

/// `std::fs::read`.
pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let mut f = open(path.as_ref())?;
    let mut out = Vec::new();
    f.read_to_end(&mut out)?;
    Ok(out)
}

/// `std::fs::read_to_string`.
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
        )
    })
}

/// The largest file [`read_bounded`] reads.
pub const MAX_READ: u64 = 64 * 1024 * 1024;

/// A file that [`noting_unread`] saw refused or unreadable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub path: PathBuf,
    /// Not a regular file, or over [`MAX_READ`].
    pub refused: bool,
}

thread_local! {
    static UNREAD: std::cell::RefCell<Option<Vec<Unread>>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` and say which files its reads on this thread met and could not use, each once. Their readers
/// take such a file for a missing one, which a view must not.
pub fn noting_unread<T>(f: impl FnOnce() -> T) -> (T, Vec<Unread>) {
    let outer = UNREAD.with(|u| u.replace(Some(Vec::new())));
    let out = f();
    let met = UNREAD.with(|u| u.replace(outer)).unwrap_or_default();
    (out, met)
}

/// Tell [`noting_unread`] of a file that is there and cannot be used.
pub fn note_unread(path: &Path, refused: bool) {
    UNREAD.with(|u| {
        if let Some(met) = u.borrow_mut().as_mut() {
            if !met.iter().any(|m| m.path == path) {
                met.push(Unread {
                    path: path.to_path_buf(),
                    refused,
                });
            }
        }
    });
}

/// Whether [`read_bounded`] or [`open_regular`] refused the file for what it is.
pub fn is_refusal(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::InvalidInput | io::ErrorKind::FileTooLarge
    )
}

fn noted<T>(path: &Path, r: io::Result<T>) -> io::Result<T> {
    if let Err(e) = &r {
        if e.kind() != io::ErrorKind::NotFound {
            note_unread(path, is_refusal(e));
        }
    }
    r
}

/// Open a regular file to read it; anything else (a pipe, a device, a directory) is refused, and the
/// open never waits for a writer.
pub fn open_regular(path: &Path) -> io::Result<std::fs::File> {
    noted(path, open_regular_inner(path))
}

fn open_regular_inner(path: &Path) -> io::Result<std::fs::File> {
    if held_above(path).is_some() {
        return open(path);
    }
    let regular = |m: std::fs::Metadata| {
        if m.is_file() {
            return Ok(());
        }
        let why = format!("{} is not a regular file", path.display());
        Err(io::Error::new(io::ErrorKind::InvalidInput, why))
    };
    regular(std::fs::metadata(path)?)?;
    #[cfg(unix)]
    let f = {
        // a pipe that took the name opens at once and is refused by its handle
        use cap_fs_ext::OpenOptionsSyncExt;
        let mut o = cap_std::fs::OpenOptions::new();
        o.read(true).nonblock(true);
        cap_std::fs::File::open_ambient_with(path, &o, cap_std::ambient_authority())?.into_std()
    };
    #[cfg(not(unix))]
    let f = std::fs::File::open(path)?;
    regular(f.metadata()?)?;
    Ok(f)
}

/// The bytes of a file this process did not write: a regular file of at most [`MAX_READ`] bytes, else an
/// error ([`is_refusal`]). The one reader of what other programs and other runs left on the machine.
pub fn read_bounded(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    let read = || {
        let mut bytes = Vec::new();
        open_regular_inner(path)?
            .take(MAX_READ + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_READ {
            let why = format!("{} is over {} MB", path.display(), MAX_READ >> 20);
            return Err(io::Error::new(io::ErrorKind::FileTooLarge, why));
        }
        Ok(bytes)
    };
    noted(path, read())
}

/// [`read_bounded`] as text.
pub fn read_bounded_text(path: impl AsRef<Path>) -> io::Result<String> {
    let path = path.as_ref();
    let text = String::from_utf8(read_bounded(path)?)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "it is not valid UTF-8"));
    noted(path, text)
}

/// `std::fs::remove_file`.
pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    match entry(path)? {
        None => std::fs::remove_file(path),
        Some((dir, name)) => dir.remove_file(name).map_err(|e| at(path, e)),
    }
}

/// `std::fs::rename` within one directory or between two, both held or both not. In a run's
/// directory a link that has the name `to` refuses.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    match (entry(from)?, entry(to)?) {
        (None, None) => std::fs::rename(from, to),
        (Some((fd, f)), Some((td, t))) => {
            if td.symlink_metadata(&t).is_ok_and(|m| is_link(&m)) {
                return Err(link_refusal(to));
            }
            fd.rename(f, &td, t).map_err(|e| at(to, e))
        }
        _ => Err(half_held(from, to)),
    }
}

/// `std::fs::hard_link` (fails when `to` exists).
pub fn hard_link(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    match (entry(from)?, entry(to)?) {
        (None, None) => std::fs::hard_link(from, to),
        (Some((fd, f)), Some((td, t))) => fd.hard_link(f, &td, t).map_err(|e| at(to, e)),
        _ => Err(half_held(from, to)),
    }
}

fn half_held(from: &Path, to: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "{} and {} are not both in a run's directory",
            from.display(),
            to.display()
        ),
    )
}

/// `std::fs::create_dir_all`; below a held directory no name on the way is followed.
pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    match held_above(path) {
        None => std::fs::create_dir_all(path),
        Some((held, below)) => walk(&held, &below, path, true).map(|_| ()),
    }
}

/// What [`metadata`] tells.
#[derive(Debug, Clone, Copy)]
pub struct Meta {
    file: bool,
    dir: bool,
    len: u64,
    modified: Option<SystemTime>,
}

impl Meta {
    pub fn is_file(&self) -> bool {
        self.file
    }
    pub fn is_dir(&self) -> bool {
        self.dir
    }
    /// The length in bytes (always asked of a file, so there is no `is_empty`).
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> u64 {
        self.len
    }
    pub fn modified(&self) -> io::Result<SystemTime> {
        self.modified
            .ok_or_else(|| io::Error::other("no modification time"))
    }
}

/// `std::fs::metadata`; a link in a run's directory is neither a file nor a directory.
pub fn metadata(path: impl AsRef<Path>) -> io::Result<Meta> {
    let path = path.as_ref();
    let m = match place(path)? {
        None => {
            let m = std::fs::metadata(path)?;
            return Ok(Meta {
                file: m.is_file(),
                dir: m.is_dir(),
                len: m.len(),
                modified: m.modified().ok(),
            });
        }
        Some(Place { dir, name: None }) => dir.dir_metadata(),
        Some(Place {
            dir,
            name: Some(name),
        }) => dir.symlink_metadata(name),
    }
    .map_err(|e| at(path, e))?;
    let link = is_link(&m);
    Ok(Meta {
        file: !link && m.is_file(),
        dir: !link && m.is_dir(),
        len: m.len(),
        modified: m.modified().ok().map(|t| t.into_std()),
    })
}

/// `Path::is_file`.
pub fn is_file(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok_and(|m| m.is_file())
}

/// `Path::exists`; a name in a run's directory counts whatever it is.
pub fn exists(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok()
}

/// `Path::try_exists`.
pub fn try_exists(path: impl AsRef<Path>) -> io::Result<bool> {
    match metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// One entry of [`read_dir`].
#[derive(Debug, Clone)]
pub struct Found {
    pub name: OsString,
    pub path: PathBuf,
    /// A regular file or a directory, read without following a link.
    pub file: bool,
    pub dir: bool,
}

/// The entries of the directory at `path`.
pub fn read_dir(path: impl AsRef<Path>) -> io::Result<Vec<Found>> {
    let path = path.as_ref();
    let mut out = Vec::new();
    match held_above(path) {
        None => {
            for e in std::fs::read_dir(path)? {
                let e = e?;
                let t = e.file_type();
                out.push(Found {
                    name: e.file_name(),
                    path: e.path(),
                    file: t.as_ref().is_ok_and(|t| t.is_file()),
                    dir: t.as_ref().is_ok_and(|t| t.is_dir()),
                });
            }
        }
        Some((held, below)) => {
            let dir = walk(&held, &below, path, false)?;
            for e in dir.entries().map_err(|e| at(path, e))? {
                let e = e.map_err(|e| at(path, e))?;
                let t = e.file_type();
                out.push(Found {
                    name: e.file_name(),
                    path: path.join(e.file_name()),
                    file: t.as_ref().is_ok_and(|t| t.is_file()),
                    dir: t.as_ref().is_ok_and(|t| t.is_dir()),
                });
            }
        }
    }
    Ok(out)
}

/// The handle of the directory at `path` when it lies at or below a held one (no name followed);
/// `Ok(None)` when no run of this process holds a directory there.
pub fn dir_of(path: &Path) -> io::Result<Option<Dir>> {
    match held_above(path) {
        None => Ok(None),
        Some((held, below)) => walk(&held, &below, path, false).map(Some),
    }
}

/// The directory this process holds under exactly `path`; `None`: it holds none there.
pub fn held_at(path: &Path) -> io::Result<Option<Dir>> {
    match held_above(path) {
        Some((held, below)) if below.is_empty() => held.try_clone().map(Some),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!(
                "c3-run-fs-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(p.join("task/handoffs")).unwrap();
            std::fs::create_dir_all(p.join("elsewhere/handoffs")).unwrap();
            Scratch(std::fs::canonicalize(p).unwrap())
        }
        fn hold(&self, rel: &str) -> Held {
            let p = self.0.join(rel);
            hold(
                &p,
                Dir::open_ambient_dir(&p, cap_std::ambient_authority()).unwrap(),
            )
        }
        /// Every file below `elsewhere/`.
        fn foreign(&self) -> usize {
            fn count(p: &Path) -> usize {
                std::fs::read_dir(p)
                    .unwrap()
                    .map(|e| e.unwrap())
                    .map(|e| {
                        if e.file_type().unwrap().is_dir() {
                            count(&e.path())
                        } else {
                            1
                        }
                    })
                    .sum()
            }
            count(&self.0.join("elsewhere"))
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    fn swap(dir: &Path, target: &Path) {
        std::fs::rename(dir, dir.with_extension("orig")).unwrap();
        std::os::unix::fs::symlink(target, dir).unwrap();
    }

    /// Every operation goes to the held directory after its path became a link, and by path again
    /// once the guard is gone.
    #[cfg(unix)]
    #[test]
    fn a_swapped_directory_redirects_nothing_while_it_is_held() {
        let s = Scratch::new("swap");
        let held = s.hold("task");
        let task = s.0.join("task");
        write(task.join("old"), b"old").unwrap();
        swap(&task, &s.0.join("elsewhere"));

        write(task.join("a"), b"a").unwrap();
        write(task.join("handoffs/b"), b"b").unwrap();
        create_dir_all(task.join("work/01")).unwrap();
        write(task.join("work/01/run.json"), b"c").unwrap();
        crate::store::write_text_atomic(&task.join("sessions.json"), b"{}").unwrap();
        rename(task.join("a"), task.join("a2")).unwrap();
        hard_link(task.join("a2"), task.join("a3")).unwrap();
        assert_eq!(read(task.join("old")).unwrap(), b"old");
        assert!(is_file(task.join("work/01/run.json")));
        assert!(exists(&task) && !exists(task.join("a")));
        assert_eq!(read_dir(task.join("handoffs")).unwrap().len(), 1);
        remove_file(task.join("a3")).unwrap();
        assert_eq!(s.foreign(), 0);
        let real = s.0.join("task.orig");
        assert_eq!(std::fs::read(real.join("a2")).unwrap(), b"a");
        assert_eq!(std::fs::read(real.join("sessions.json")).unwrap(), b"{}");

        drop(held);
        write(task.join("later"), b"x").unwrap();
        assert_eq!(s.foreign(), 1, "not a run's file any more");
    }

    /// Windows: the held handle refuses the exchange itself, of the directory and of the one it
    /// holds below it; the files inside are written, replaced and removed as ever, and once the
    /// guard is gone the directory can be renamed.
    #[cfg(windows)]
    #[test]
    fn a_held_directory_refuses_the_exchange() {
        let s = Scratch::new("refuse");
        let mut held = s.hold("task");
        held.join(s.hold("task/handoffs"));
        let task = s.0.join("task");
        let orig = s.0.join("task.orig");
        assert!(std::fs::rename(&task, &orig).is_err());
        assert!(std::fs::rename(task.join("handoffs"), task.join("h.orig")).is_err());

        write(task.join("handoffs/b"), b"b").unwrap();
        crate::store::write_text_atomic(&task.join("sessions.json"), b"{}").unwrap();
        crate::store::write_text_atomic(&task.join("sessions.json"), b"[]").unwrap();
        remove_file(task.join("handoffs/b")).unwrap();
        assert_eq!(std::fs::read(task.join("sessions.json")).unwrap(), b"[]");
        assert_eq!(s.foreign(), 0);

        drop(held);
        std::fs::rename(&task, &orig).unwrap();
        assert!(orig.join("sessions.json").is_file());
    }

    /// A directory below the held one that is a link, and a file that is one, refuse in one line
    /// that names the path.
    #[cfg(unix)]
    #[test]
    fn a_link_below_a_held_directory_refuses() {
        let s = Scratch::new("below");
        let _held = s.hold("task");
        let task = s.0.join("task");
        swap(&task.join("handoffs"), &s.0.join("elsewhere"));
        let e = write(task.join("handoffs/x"), b"x")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("task/handoffs is a link") && !e.contains('\n'),
            "{e}"
        );
        let e = create_dir_all(task.join("handoffs/deep"))
            .unwrap_err()
            .to_string();
        assert!(e.contains("task/handoffs is a link"), "{e}");
        std::os::unix::fs::symlink(s.0.join("elsewhere/f"), task.join("f")).unwrap();
        let e = write(task.join("f"), b"x").unwrap_err().to_string();
        assert!(e.contains("task/f is a link"), "{e}");
        assert_eq!(s.foreign(), 0);
    }

    /// A record is never published over a link: neither the link nor its target is touched.
    #[cfg(unix)]
    #[test]
    fn a_rename_onto_a_link_refuses() {
        let s = Scratch::new("leaf");
        let _held = s.hold("task");
        let task = s.0.join("task");
        let target = s.0.join("elsewhere/f");
        std::fs::write(&target, b"kept").unwrap();
        let reply = task.join("handoffs/reply.json");
        std::os::unix::fs::symlink(&target, &reply).unwrap();
        let e = crate::store::write_text_atomic(&reply, b"new")
            .unwrap_err()
            .to_string();
        assert!(e.contains("reply.json is a link"), "{e}");
        assert_eq!(std::fs::read_link(&reply).unwrap(), target);
        assert_eq!(std::fs::read(&target).unwrap(), b"kept");
        assert_eq!(read_dir(task.join("handoffs")).unwrap().len(), 1);
    }

    /// The nearest held directory decides: `handoffs/`, held itself, stays the one that was checked.
    #[cfg(unix)]
    #[test]
    fn the_nearest_held_directory_is_used() {
        let s = Scratch::new("near");
        let mut held = s.hold("task");
        held.join(s.hold("task/handoffs"));
        let hand = s.0.join("task/handoffs");
        swap(&hand, &s.0.join("elsewhere"));
        write(hand.join("x"), b"x").unwrap();
        assert_eq!(s.foreign(), 0);
        assert!(s.0.join("task/handoffs.orig/x").is_file());
    }

    /// The same place under another spelling (a link above the held directory, `.` and `..`).
    #[cfg(unix)]
    #[test]
    fn another_spelling_of_a_held_directory_is_recognised() {
        let s = Scratch::new("spell");
        std::os::unix::fs::symlink(&s.0, s.0.join("alias")).unwrap();
        let _held = s.hold("task");
        let task = s.0.join("task");
        swap(&task, &s.0.join("elsewhere"));
        write(s.0.join("alias/task/handoffs/x"), b"x").unwrap();
        write(s.0.join("./task/../task/y"), b"y").unwrap();
        assert_eq!(s.foreign(), 0);
        assert!(s.0.join("task.orig/handoffs/x").is_file());
        assert!(s.0.join("task.orig/y").is_file());
    }

    /// A path no run holds behaves as `std::fs`, its error text included.
    #[test]
    fn a_path_that_is_not_held_goes_to_std() {
        let s = Scratch::new("std");
        let p = s.0.join("free");
        write(&p, b"1").unwrap();
        assert_eq!(read_to_string(&p).unwrap(), "1");
        assert_eq!(metadata(&p).unwrap().len(), 1);
        remove_file(&p).unwrap();
        assert_eq!(
            read(&p).unwrap_err().to_string(),
            std::fs::read(&p).unwrap_err().to_string()
        );
    }

    /// What is no regular file, or too large, is refused without waiting and named; a missing file is not.
    #[test]
    fn the_bounded_reader_reads_regular_files_within_the_limit_only() {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let d = std::env::temp_dir().join(format!("c3-bounded-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("file");
        std::fs::write(&file, "text").unwrap();
        let huge = std::fs::File::create(d.join("huge")).unwrap();
        huge.set_len(MAX_READ + 1).unwrap();
        #[cfg(unix)]
        assert!(std::process::Command::new("mkfifo")
            .arg(d.join("pipe"))
            .status()
            .unwrap()
            .success());
        #[cfg(not(unix))]
        std::fs::create_dir(d.join("pipe")).unwrap();
        let (_, unread) = noting_unread(|| {
            assert_eq!(read_bounded_text(&file).unwrap(), "text");
            for name in ["huge", "pipe", "pipe"] {
                assert!(
                    is_refusal(&read_bounded(d.join(name)).unwrap_err()),
                    "{name}"
                );
            }
            assert!(is_refusal(&open_regular(&d.join("pipe")).unwrap_err()));
            let gone = read_bounded(d.join("gone")).unwrap_err();
            assert_eq!(gone.kind(), io::ErrorKind::NotFound);
        });
        let names: Vec<_> = unread.iter().map(|u| (u.path.clone(), u.refused)).collect();
        assert_eq!(names, [(d.join("huge"), true), (d.join("pipe"), true)]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
