//! The votes' files in the telemetry home: the two key files and their lock, the message files
//! (`docs/votes-client.md`, K1-K5). What they mean is decided in [`c3_votes_client::rows`]; here they
//! are read, written beside, synced, renamed and removed.
//!
//! The lock `arena.key.lock` is held for one read of the key files, or for one read and the change
//! it allows, also where a message is queued or its file changed after an answer, and never across a
//! request (R43: a decision and its act share one hold). A file that is there and cannot be read now,
//! or a key file that is too long, is [`FileRead::Unreadable`], never "not there"; what a message
//! file holds is read from its content ([`Slot`], R44).

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use c3_votes::{CaseMessage, Name, VoterId};
use c3_votes_client::rows::{
    self, decode_key_file, decode_message_file, encode_key_file, encode_message_file, key_view,
    message_file_name, with_due, DropOp, FileNow, FileRead, Folder, KeyFile, KeyFileName, KeyRef,
    KeyView, Listed, Make, PruneEntry, RetireOp, Slot, LOCK_FILE, MESSAGE_DIR, OK_SUFFIX,
};

use crate::telemetry::spool::{lock_within, FileLock};

/// How long a read or a change of the key files waits for `arena.key.lock`.
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// The sender's own lock (one sender at a time; `arena.key.lock` is never held across a request).
pub const SENDER_LOCK: &str = "arena-send.lock";
/// No file of the votes is near this size: a longer key file counts as one that cannot be read, a longer
/// message file holds no message.
const READ_MAX: u64 = 1 << 20;

/// The changes of the file system the votes make, one by one; the tests put one in that fails at a
/// chosen step.
pub trait Disk: Send + Sync {
    /// Create `path` (it must not exist), owner-only, write `bytes` and sync them to the disk.
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Rename `from` to `to`, replacing it.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Remove a file.
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// Remove a folder and what it holds (a link is removed, not followed).
    fn remove_folder(&self, path: &Path) -> io::Result<()>;
}

/// The real file system.
pub struct RealDisk;

impl Disk for RealDisk {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut o = fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        fs::remove_dir_all(path)
    }
}

/// One line of an error.
fn why(e: &io::Error) -> String {
    c3_core::one_line(&e.to_string())
}

/// What is at `path`, up to one byte more than [`READ_MAX`].
fn read_file(path: &Path) -> FileRead {
    let read = || -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(READ_MAX + 1)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    match read() {
        Ok(b) => FileRead::Bytes(b),
        // a path under a file that is no folder names no file: absent, as on Windows
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            FileRead::Absent
        }
        Err(_) => FileRead::Unreadable,
    }
}

/// What is at `path`, a key file: one that is too long was not read whole.
fn read_key_file(path: &Path) -> FileRead {
    match read_file(path) {
        FileRead::Bytes(b) if b.len() as u64 > READ_MAX => FileRead::Unreadable,
        read => read,
    }
}

/// Whether the file was there: one that is gone already (`NotFound`) is done, too.
fn gone_is_done(r: io::Result<()>) -> io::Result<bool> {
    match r {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Create a folder (and what is missing above it), owner-only on Unix.
fn make_folder(path: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(path)
}

/// The folder a key file lies in is owner-only on Unix, also one that was there before (R11).
#[cfg(unix)]
fn owner_only(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if fs::metadata(dir)?.permissions().mode() & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn owner_only(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// One key-state read: what it shows, and the key file it was decided by (with the seed; its `Debug`
/// shows the intake alone).
#[derive(Debug)]
pub struct KeyRead {
    pub view: KeyView,
    pub file: Option<KeyFile>,
}

/// What `make` did: the key it answers with, or why it failed. Neither: a deletion is on its way.
#[derive(Debug, Default)]
pub struct Made {
    pub answered: Option<KeyRef>,
    pub failed: Option<String>,
}

/// Why older messages of a case may still be there.
#[derive(Debug)]
pub enum Pruned {
    NotListed(String),
    NotRemoved(String),
}

/// The telemetry home as the votes use it.
pub struct Home {
    dir: PathBuf,
    disk: Box<dyn Disk>,
    /// Until when a wait for the lock may last, while a sender runs.
    until: Mutex<Option<Instant>>,
}

impl Home {
    /// The home at `dir`, on the real file system.
    pub fn at(dir: &Path) -> Home {
        Home::with_disk(dir, Box::new(RealDisk))
    }

    /// The home at `dir`, changed through `disk`.
    pub fn with_disk(dir: &Path, disk: Box<dyn Disk>) -> Home {
        Home {
            dir: dir.to_path_buf(),
            disk,
            until: Mutex::new(None),
        }
    }

    /// No wait for the key files' lock goes past `end` from now on; `None`: each has its own bound again.
    pub(crate) fn wait_until(&self, end: Option<Instant>) {
        *self.until.lock().unwrap_or_else(PoisonError::into_inner) = end;
    }

    /// The path of a key file.
    pub fn key_path(&self, file: KeyFileName) -> PathBuf {
        self.dir.join(file.file_name())
    }

    /// The folder of the messages.
    pub fn message_dir(&self) -> PathBuf {
        self.dir.join(MESSAGE_DIR)
    }

    fn folder(&self, voter: &VoterId) -> PathBuf {
        self.message_dir().join(voter.to_hex())
    }

    fn message(&self, voter: &VoterId, name: &Name, ok: bool) -> PathBuf {
        self.folder(voter).join(message_file_name(name, ok))
    }

    // ------------------------------------------------------------------------- the key files

    pub(crate) fn lock(&self) -> Result<FileLock, String> {
        (self.lock_here()).map_err(|(path, e)| format!("{}: {e}", path.display()))
    }

    /// [`Home::lock`], or its file and why not.
    fn lock_here(&self) -> Result<FileLock, (PathBuf, String)> {
        let path = self.dir.join(LOCK_FILE);
        let until = *self.until.lock().unwrap_or_else(PoisonError::into_inner);
        let wait = until.map_or(LOCK_WAIT, |end| {
            LOCK_WAIT.min(end.saturating_duration_since(Instant::now()))
        });
        let e = match lock_within(&path, wait) {
            Ok(Some(l)) => return Ok(l),
            Ok(None) => format!(
                "another c3 holds it for longer than {:.1} s",
                wait.as_secs_f64()
            ),
            Err(e) => why(&e),
        };
        Err((path, e))
    }

    /// Both names, looked at in one step (the caller holds the lock, or says that it does not).
    fn look(&self, locked: bool) -> KeyRead {
        let retiring = read_key_file(&self.key_path(KeyFileName::Retiring));
        let active = read_key_file(&self.key_path(KeyFileName::Active));
        let view = key_view(locked, &retiring, &active);
        let decided_by = match view {
            KeyView::Active(_) => Some(&active),
            KeyView::Retiring(_) => Some(&retiring),
            _ => None,
        };
        let file = decided_by.and_then(|r| match r {
            FileRead::Bytes(b) => decode_key_file(b),
            _ => None,
        });
        KeyRead { view, file }
    }

    /// One key-state read under the lock; without it a failed one (E1).
    pub fn read_keys(&self) -> KeyRead {
        let held = self.lock();
        self.read_in(&held)
    }

    /// One key-state read in a hold the caller took with [`Home::lock`] - a failed one (E1) when it
    /// did not get the lock. What the read allows is done in that same hold (R43).
    pub(crate) fn read_in(&self, held: &Result<FileLock, String>) -> KeyRead {
        self.look(held.is_ok())
    }

    /// The key state for a command that only shows it: no lock is taken and nothing is created. A
    /// `retire` between the looks at the two names would show as "none", so "none" is looked at twice
    /// (a rename goes one way). Nothing is written, signed or sent on it.
    pub fn peek_keys(&self) -> KeyRead {
        let read = self.look(true);
        if read.view == KeyView::None {
            return self.look(true);
        }
        read
    }

    /// Why a key-state read failed, for a line.
    pub fn failed_read(&self, view: &KeyView) -> String {
        match view {
            KeyView::NoKey(f) => format!(
                "{} holds no key, or cannot be read now",
                self.key_path(*f).display()
            ),
            _ => format!("{} could not be locked", self.dir.join(LOCK_FILE).display()),
        }
    }

    /// Write `bytes` beside `path`, synced, and rename them to it; nothing is left beside.
    fn put(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("arena");
        let tmp = dir.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
        self.disk
            .write_new(&tmp, bytes)
            .and_then(|()| self.disk.rename(&tmp, path))
            .inspect_err(|_| {
                let _ = fs::remove_file(&tmp);
            })
    }

    /// `make` (section 4): with no key file there, `arena.key` with the new `seed` for `intake`. It
    /// answers with the active key there is afterwards.
    pub fn make(&self, intake: &str, seed: impl FnOnce() -> Result<[u8; 32], String>) -> Made {
        let failed = |why: String| Made {
            answered: None,
            failed: Some(why),
        };
        let _lock = match self.lock() {
            Ok(l) => l,
            Err(why) => return failed(why),
        };
        let view = self.look(true).view;
        match rows::make(&view) {
            Make::Answer(k) => Made {
                answered: Some(k),
                failed: None,
            },
            Make::NoAnswer => Made::default(),
            Make::Failed => failed(self.failed_read(&view)),
            Make::Create => {
                let seed = match seed() {
                    Ok(s) => s,
                    Err(why) => return failed(why),
                };
                let Some(bytes) = encode_key_file(&seed, intake) else {
                    return failed("there is no usable intake address to make a key for".into());
                };
                let path = self.key_path(KeyFileName::Active);
                if let Err(e) = owner_only(&self.dir).and_then(|()| self.put(&path, &bytes)) {
                    return failed(format!(
                        "{} could not be written ({})",
                        path.display(),
                        why(&e)
                    ));
                }
                Made {
                    answered: decode_key_file(&bytes).map(|k| k.key_ref()),
                    failed: None,
                }
            }
        }
    }

    /// `retire(k)` (section 4): what it did, and why it failed.
    pub fn retire(&self, k: &KeyRef) -> (RetireOp, String) {
        let _lock = match self.lock() {
            Ok(l) => l,
            Err(why) => return (RetireOp::Failed, why),
        };
        let view = self.look(true).view;
        match rows::retire(k, &view) {
            RetireOp::Rename => {
                let from = self.key_path(KeyFileName::Active);
                let to = self.key_path(KeyFileName::Retiring);
                match self.disk.rename(&from, &to) {
                    Ok(()) => (RetireOp::Rename, String::new()),
                    Err(e) => (
                        RetireOp::Failed,
                        format!(
                            "{} could not be renamed to {} ({})",
                            from.display(),
                            to.display(),
                            why(&e)
                        ),
                    ),
                }
            }
            RetireOp::NoChange => (RetireOp::NoChange, String::new()),
            RetireOp::Failed => (RetireOp::Failed, self.failed_read(&view)),
        }
    }

    /// `drop(k)` (section 4): the folder of k's messages first, then the retiring file; what it did, or
    /// the file it stopped at and why.
    pub fn drop_key(&self, k: &KeyRef) -> Result<DropOp, (PathBuf, String)> {
        let _lock = self.lock_here()?;
        let view = self.look(true).view;
        let op = rows::drop(k, &view);
        match (op, &view) {
            (DropOp::RemoveFolderThenFile, _) => {
                let folder = self.folder(&k.voter);
                let file = self.key_path(KeyFileName::Retiring);
                (gone_is_done(self.disk.remove_folder(&folder))).map_err(|e| (folder, why(&e)))?;
                (gone_is_done(self.disk.remove_file(&file))).map_err(|e| (file, why(&e)))?;
            }
            (DropOp::Failed, KeyView::NoKey(f)) => {
                let e = "it holds no key, or cannot be read now".to_string();
                return Err((self.key_path(*f), e));
            }
            (DropOp::Failed, _) => return Err((self.dir.join(LOCK_FILE), "not locked".into())),
            (DropOp::NoChange, _) => {}
        }
        Ok(op)
    }

    // --------------------------------------------------------------------- the message files

    /// The names of the files of `folder`, sorted. A folder that is not there is empty.
    fn names_of(&self, folder: &Path) -> io::Result<Vec<String>> {
        let rd = match fs::read_dir(folder) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for e in rd {
            out.push(e?.file_name().to_string_lossy().into_owned());
        }
        out.sort();
        Ok(out)
    }

    /// Every file of `folder` with what it holds, by name. A folder that is not there is empty.
    fn files_of(&self, folder: &Path) -> io::Result<Vec<(String, FileRead)>> {
        Ok(self
            .names_of(folder)?
            .into_iter()
            .map(|file| {
                let read = read_file(&folder.join(&file));
                (file, read)
            })
            .collect())
    }

    /// The folders under `arena-msg/`, as the rows take them.
    pub fn listing(&self) -> io::Result<Vec<Folder>> {
        let rd = match fs::read_dir(self.message_dir()) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for e in rd {
            let e = e?;
            if !e.file_type()?.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let dir = e.path();
            let names = self.names_of(&dir)?;
            let present: HashSet<&str> = names.iter().map(String::as_str).collect();
            let files = names
                .iter()
                .map(|file| {
                    // A `<name>.ok` with no queued `<name>` beside it is never sent and never decides
                    // anything, and a folder gains one per decided case for good: it is taken by its
                    // name alone and not read (C2 reads it itself when it writes that name).
                    let lone = file
                        .strip_suffix(OK_SUFFIX)
                        .filter(|stem| !present.contains(stem))
                        .and_then(Name::from_hex);
                    let listed = match lone {
                        Some(name) => Listed::Message {
                            name,
                            ok: true,
                            due: 0,
                        },
                        None => Listed::of(file, &name, &read_file(&dir.join(file))),
                    };
                    (file.clone(), listed)
                })
                .collect();
            out.push(Folder { name, files });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// The messages of one voter's folder, as read, by name. No decision is taken on it (R44: a file
    /// that cannot be read is not dropped from a decision).
    #[cfg(test)]
    pub fn messages_of(&self, voter: &VoterId) -> io::Result<Vec<rows::MessageFile>> {
        let folder = voter.to_hex();
        Ok(self
            .files_of(&self.folder(voter))?
            .iter()
            .filter_map(|(file, read)| match read {
                FileRead::Bytes(b) => decode_message_file(file, &folder, b).ok(),
                _ => None,
            })
            .collect())
    }

    /// The messages of every voter's folder, for a command that shows them, and how many files there
    /// hold no message or cannot be read now.
    pub fn shown(&self) -> io::Result<(Vec<(VoterId, rows::MessageFile)>, usize)> {
        let (mut messages, mut others) = (Vec::new(), 0);
        for folder in self.listing()? {
            let voter = VoterId::from_hex(&folder.name);
            for (file, _) in &folder.files {
                match voter.and_then(|v| Some((v, self.message_at(&v, file).ok()?))) {
                    Some(m) => messages.push(m),
                    None => others += 1,
                }
            }
        }
        Ok((messages, others))
    }

    /// One message file, as it is now, or what is there instead.
    pub fn message_at(&self, voter: &VoterId, file: &str) -> Result<rows::MessageFile, Slot> {
        match read_file(&self.folder(voter).join(file)) {
            FileRead::Bytes(b) => {
                decode_message_file(file, &voter.to_hex(), &b).map_err(|_| Slot::NoMessage)
            }
            FileRead::Absent => Err(Slot::Absent),
            FileRead::Unreadable => Err(Slot::Unreadable),
        }
    }

    /// What is there of a message, read from the content of the queued file and the acknowledged
    /// one (R44): the caller holds the lock it acts under.
    pub fn file_now(&self, voter: &VoterId, name: &Name) -> FileNow {
        let folder = voter.to_hex();
        let slot = |ok: bool| {
            let path = self.message(voter, name, ok);
            Slot::of(&message_file_name(name, ok), &folder, &read_file(&path))
        };
        FileNow {
            queued: slot(false),
            ok: slot(true),
        }
    }

    /// Queue a message: written beside, synced, renamed (C2).
    pub fn queue(&self, voter: &VoterId, name: &Name, due: u64, body: &[u8]) -> io::Result<()> {
        make_folder(&self.folder(voter))?;
        self.put(
            &self.message(voter, name, false),
            &encode_message_file(due, body),
        )
    }

    /// Rewrite the due time of a queued message; whether it was still there.
    pub fn set_due(&self, voter: &VoterId, name: &Name, due: u64) -> io::Result<bool> {
        let path = self.message(voter, name, false);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        match with_due(&bytes, due) {
            Some(b) => self.put(&path, &b).map(|()| true),
            None => Err(io::Error::other("it holds no message")),
        }
    }

    /// `<name>` becomes `<name>.ok`; whether it was still there.
    pub fn acknowledge(&self, voter: &VoterId, name: &Name) -> io::Result<bool> {
        gone_is_done(self.disk.rename(
            &self.message(voter, name, false),
            &self.message(voter, name, true),
        ))
    }

    /// Remove the queued `<name>`; whether it was there.
    pub fn unqueue(&self, voter: &VoterId, name: &Name) -> io::Result<bool> {
        gone_is_done(self.disk.remove_file(&self.message(voter, name, false)))
    }

    /// Remove a file of a folder under `arena-msg/`, by the names the listing gave.
    pub fn remove_listed(&self, folder: &str, file: &str) -> io::Result<bool> {
        gone_is_done(
            self.disk
                .remove_file(&self.message_dir().join(folder).join(file)),
        )
    }

    /// Remove a folder under `arena-msg/`, by the name the listing gave.
    pub fn remove_listed_folder(&self, folder: &str) -> io::Result<bool> {
        gone_is_done(self.disk.remove_folder(&self.message_dir().join(folder)))
    }

    /// After `new` was queued, in the same hold: remove the acknowledged snapshots it stands for
    /// ([`rows::prune`]), decided over every file the folder lists, whatever it holds (R44). Nothing
    /// depends on it: a file that cannot be removed stays, and it is said.
    pub fn prune(&self, voter: &VoterId, new: &CaseMessage) -> Result<(), Pruned> {
        let folder = voter.to_hex();
        let files = self.files_of(&self.folder(voter));
        let files = files.map_err(|e| Pruned::NotListed(why(&e)))?;
        let entries: Vec<PruneEntry> = files
            .into_iter()
            .map(|(file, read)| {
                let message = match &read {
                    FileRead::Bytes(b) => decode_message_file(&file, &folder, b)
                        .ok()
                        .map(|m| m.message),
                    _ => None,
                };
                PruneEntry { file, message }
            })
            .collect();
        let remove: BTreeSet<String> = rows::prune(new, &entries);
        let mut done = Ok(());
        for file in remove {
            if let Err(e) = self.remove_listed(&folder, &file) {
                done = Err(Pruned::NotRemoved(why(&e)));
            }
        }
        done
    }

    /// The sender's try-lock: `None` when another sender holds it, or why it cannot be taken.
    pub(crate) fn sender_lock(&self) -> Result<Option<FileLock>, String> {
        let path = self.dir.join(SENDER_LOCK);
        lock_within(&path, Duration::ZERO).map_err(|e| format!("{}: {}", path.display(), why(&e)))
    }
}
