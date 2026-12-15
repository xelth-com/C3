//! The backup storage of an `--apply` (`F27-4`): `<run record>/.apply-backup/` with the journal and
//! `pre/` with the files as they were.
//!
//! It holds the only copy of what `--revert` puts back, and it lies in the run's record directory,
//! which has the permissions of the checkout. So it has to be a directory of this user alone, and
//! that is checked on the open handle EVERY time it is opened - not only when C3 makes it. A
//! directory that was there before with other permissions, or that belongs to somebody else, is
//! never taken over: what is in it may have been put there by anybody.

use super::*;

/// On Unix: `dir` (open) belongs to this user and nobody else may enter it. `shown` names it.
///
/// A file system that keeps no permission bits (a Windows drive mounted into WSL without
/// `metadata`, FAT) reports a directory made `0o700` as open to everybody; nothing there can be
/// called private, and it is refused like any other. On Windows directories take the access list of
/// their parent and C3 makes no such claim about them.
pub(super) fn require_private(dir: &cap_std::fs::Dir, shown: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use cap_std::fs::MetadataExt;
        let m = dir
            .dir_metadata()
            .map_err(|e| format!("cannot read the permissions of `{shown}` ({e})"))?;
        let me = rustix::process::geteuid().as_raw();
        if m.uid() != me {
            return Err(format!(
                "`{shown}` belongs to another user (uid {}, not {me}); it is not used and was left as it is",
                m.uid()
            ));
        }
        let mode = m.mode() & 0o777;
        if mode != 0o700 {
            return Err(format!(
                "`{shown}` has the permissions {mode:o} instead of 700, so others may have put something into it; it is not used and was left as it is - look at it, then move it away (a file system without permission bits cannot hold it at all)"
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = (dir, shown);
    Ok(())
}

fn open_private(parent: &Root, name: &str, shown: &str) -> Result<Option<Root>, String> {
    match parent.open_child_root(Path::new(name), false) {
        Ok(d) => {
            require_private(d.dir(), shown)?;
            Ok(Some(d))
        }
        Err(e) if matches!(e.why, contain::Step::Missing) => Ok(None),
        Err(e) => Err(format!("cannot open `{shown}` ({})", e.why)),
    }
}

fn open_or_make_private(parent: &Root, name: &str, shown: &str) -> Result<Root, String> {
    if let Some(d) = open_private(parent, name, shown)? {
        return Ok(d);
    }
    match create_private_dir_in(parent.dir(), OsStr::new(name)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(format!("cannot create private directory `{shown}` ({e})")),
    }
    open_private(parent, name, shown)?.ok_or_else(|| format!("`{shown}` vanished"))
}

const PRE_SHOWN: &str = ".apply-backup/pre";

/// The run's `.apply-backup`, when there is one: private, or an error.
pub(super) fn open_backup_dir(rec_root: &Root) -> Result<Option<Root>, String> {
    open_private(rec_root, BACKUP_DIR_NAME, BACKUP_DIR_NAME)
}

/// `pre/` of an opened `.apply-backup`, when there is one: private, or an error.
pub(super) fn open_pre_dir(backup: &Root) -> Result<Option<Root>, String> {
    open_private(backup, PRE_BACKUP_SUBDIR, PRE_SHOWN)
}

/// `.apply-backup` for writing into it: the private one that is there, or a new one.
pub(super) fn open_or_make_backup_dir(rec_root: &Root) -> Result<Root, String> {
    open_or_make_private(rec_root, BACKUP_DIR_NAME, BACKUP_DIR_NAME)
}

/// Before an `--apply` writes anything: both directories exist, are private, and are empty.
pub(super) fn ensure_clean_backup_storage_for_apply(rec_root: &Root) -> Result<(), String> {
    let bkp = open_or_make_backup_dir(rec_root)?;
    let top_entries = contain::list(bkp.dir())
        .map_err(|e| format!("cannot enumerate `.apply-backup` before --apply ({e})"))?;
    for name in &top_entries {
        if name != OsStr::new(PRE_BACKUP_SUBDIR) {
            return Err(format!(
                "unexpected pre-existing entry `{}` inside `.apply-backup` before --apply; refusing overwrite",
                name.to_string_lossy()
            ));
        }
    }
    let pre = open_or_make_private(&bkp, PRE_BACKUP_SUBDIR, PRE_SHOWN)?;
    let entries = contain::list(pre.dir())
        .map_err(|e| format!("cannot enumerate contained backup storage ({e})"))?;
    if !entries.is_empty() {
        return Err(
            "unexpected pre-existing entries inside `.apply-backup/pre` before --apply; refusing overwrite"
                .into(),
        );
    }
    Ok(())
}

/// Write one backup (`rel`: `pre/<n>.bin`, as the plan has it) and read it back through the same
/// handle. The directory was made - and found empty - by [`ensure_clean_backup_storage_for_apply`];
/// one that is gone or is not private any more is an error, it is not made again.
pub(super) fn write_backup_file(
    rec_root: &Root,
    rel: &str,
    tmp_name: &str,
    bytes: &[u8],
) -> Result<Vec<u8>, String> {
    let name = rel
        .strip_prefix(PRE_BACKUP_SUBDIR)
        .and_then(|r| r.strip_prefix('/'))
        .ok_or_else(|| format!("unexpected backup name `{rel}`"))?;
    let bkp = open_backup_dir(rec_root)?.ok_or("`.apply-backup` vanished during --apply")?;
    let pre = open_pre_dir(&bkp)?.ok_or("`.apply-backup/pre` vanished during --apply")?;
    publish_under_root_with_tmp(&pre, name, tmp_name, bytes, None)?;
    read_bytes_under_root(&pre, name)
}
