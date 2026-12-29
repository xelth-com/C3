//! The output files of one worker attempt: its event stream and its stderr.
//!
//! What a run is reported as (`done`, `quota`, its session, its report) is read from these two files.
//! So they lie in the run's PRIVATE storage (`F27-10`), not in the public run directory, where
//! anything may write into them while the worker runs: an identity check finds a file that took the
//! name, it does not find bytes changed in place. C3 makes each of them exclusively, keeps a handle
//! of the very file it made, and reads THAT file when the worker has ended - after checking that the
//! name still leads to it (`F25-16`). A name that leads elsewhere is an error, never an input. What
//! was already there under the name is moved aside, never deleted (`F25-15`).
//!
//! The record directory gets copies: `events.jsonl` ([`super::isolate::events`]) and `.stderr` when
//! the attempt has ended, and the raw files of an attempt that was interrupted or whose result could
//! not be recorded ([`keep_public_copy`]). Nothing is ever read back from the latter.

use std::ffi::{OsStr, OsString};
use std::io::Read;

use crate::contain::{self, FileId, Kind, Root};

/// An attempt file that is kept until the run's result is durable, and how it is recognized then.
pub(super) struct DeferredTemp {
    name: OsString,
    id: FileId,
    bytes: Vec<u8>,
    mode: Option<u32>,
}

/// One output file of an attempt, made by this process.
pub(super) struct AttemptFile {
    name: OsString,
    id: FileId,
    /// The file itself, whatever its name leads to later. Held open, it also keeps its identity from
    /// being given to another file.
    file: cap_std::fs::File,
}

/// The names of the two output files of a turn (`turn`: `0` for the first launch, the attempt number
/// of a resume, `sf-<n>` for a self-fix).
pub(super) fn file_names(turn: &str) -> (String, String) {
    (
        format!(".events-resume-{turn}.jsonl"),
        format!(".stderr-resume-{turn}"),
    )
}

/// The end of the name of an output file that may hold the value of a key: the worker has the key's
/// variable, and only [`Capture::finish`] takes the value out - of what it returns, not of the
/// file. So such a file is never copied into a record ([`may_hold_a_key`]).
const UNREDACTED: &str = ".unredacted";

/// Whether the output file `name` (or one moved aside from that name) is never to be published.
pub(super) fn may_hold_a_key(name: &OsStr) -> bool {
    name.to_string_lossy().contains(UNREDACTED)
}

/// The two output files of a turn, ready for the worker.
pub(super) struct Capture {
    /// The private directory they lie in. It has to be closed before the run can be finished
    /// ([`Capture::finish`]): its storage is removed then.
    pub(super) root: Root,
    events: AttemptFile,
    stderr: AttemptFile,
    pub(super) events_path: std::path::PathBuf,
    pub(super) stderr_path: std::path::PathBuf,
}

/// What a worker wrote, read back from the files C3 made for it.
pub(super) struct Captured {
    pub(super) events: String,
    pub(super) stderr: String,
    /// The event stream for the record, when it is not the file's own bytes: without a key's value.
    redacted: Option<Vec<u8>>,
    /// `redacted` is one line that stands for a stream C3 does not keep.
    withheld: bool,
    /// The two files, events first, to be removed ([`cleanup`]) once the result is recorded.
    pub(super) files: [DeferredTemp; 2],
}

impl Capture {
    /// Make the files of `turn` in the private directory `root`. Also returns the handles the
    /// worker writes to: its stdout and its stderr. `has_key`: the worker gets a key's variable.
    pub(super) fn open(
        root: Root,
        turn: &str,
        has_key: bool,
    ) -> Result<(Capture, std::fs::File, std::fs::File), String> {
        let (mut events_name, mut stderr_name) = file_names(turn);
        if has_key {
            events_name.push_str(UNREDACTED);
            stderr_name.push_str(UNREDACTED);
        }
        let (events, stdout) = AttemptFile::create_fresh(&root, &events_name)?;
        let (stderr, stderr_out) = match AttemptFile::create_fresh(&root, &stderr_name) {
            Ok(x) => x,
            Err(why) => {
                drop(stdout);
                discard(&root, [events]);
                return Err(why);
            }
        };
        let events_path = root.path().join(&events_name);
        let stderr_path = root.path().join(&stderr_name);
        Ok((
            Capture {
                root,
                events,
                stderr,
                events_path,
                stderr_path,
            },
            stdout,
            stderr_out,
        ))
    }

    /// The worker has ended: what it wrote, without the value `scrub` knows. Closes the private
    /// directory.
    pub(super) fn finish(
        self,
        scrub: Option<&crate::engines::qwen::KeyScrub>,
    ) -> Result<Captured, String> {
        let (events, events_file) = self.events.finish(&self.root)?;
        let (stderr, stderr_file) = self.stderr.finish(&self.root)?;
        let Some(k) = scrub else {
            return Ok(Captured {
                events,
                stderr,
                redacted: None,
                withheld: false,
                files: [events_file, stderr_file],
            });
        };
        let clean = k.clean_stream(&events);
        // the file's own bytes where nothing but the value as written had to go
        let bytes = k.apply_bytes(&events_file.bytes);
        let redacted = if String::from_utf8_lossy(&bytes) == clean.published() {
            bytes
        } else {
            clean.published().as_bytes().to_vec()
        };
        Ok(Captured {
            withheld: clean.withheld.is_some(),
            events: clean.text,
            stderr: k.clean(&stderr),
            redacted: Some(redacted),
            files: [events_file, stderr_file],
        })
    }

    /// No worker was started: remove the two files again - the ones C3 made, nothing that took their
    /// names.
    pub(super) fn discard(self) {
        discard(&self.root, [self.events, self.stderr]);
    }
}

fn discard<const N: usize>(root: &Root, files: [AttemptFile; N]) {
    for f in files {
        if let Ok((_, temp)) = f.finish(root) {
            cleanup(root, &[temp]);
        }
    }
}

impl Captured {
    /// The event stream for the record: byte for byte, but for a key's value.
    pub(super) fn event_bytes(&self) -> &[u8] {
        self.redacted.as_deref().unwrap_or(&self.files[0].bytes)
    }

    /// The stream the run is judged by: `history`, the whole record with this attempt at its end -
    /// with the attempt's own text where the record has only the line that stands for it.
    pub(super) fn judged(&self, history: String) -> String {
        let line = String::from_utf8_lossy(self.event_bytes());
        match history.rfind(line.trim_end()) {
            Some(i) if self.withheld => format!("{}{}", &history[..i], self.events),
            _ => history,
        }
    }
}

/// Write `bytes` as the NEW file `name` of the public record directory, for a person to read. A name
/// that is taken is left as it is, and the copy gets a name of its own beside it, which is said -
/// unless it already holds exactly these bytes. On an `Err` no half of a copy stays.
pub(super) fn keep_public_copy(rec_root: &Root, name: &OsStr, bytes: &[u8]) -> Result<(), String> {
    let dir = rec_root.dir();
    if contain::read_file_in(dir, name).is_ok_and(|b| b == bytes) {
        return Ok(());
    }
    let shown = name.to_string_lossy();
    let refused = |why: String| {
        format!(
            "the worker output `{shown}` could not be copied into {} ({why})",
            rec_root.path().display()
        )
    };
    let mut at = name.to_os_string();
    let mut f = match contain::create_new_file_to_append_in(dir, &at) {
        Ok(f) => f,
        Err(_) => {
            at.push(format!(".kept-{}", uuid::Uuid::new_v4().simple()));
            contain::create_new_file_to_append_in(dir, &at).map_err(|e| refused(e.to_string()))?
        }
    };
    let made = f.metadata().map(|m| contain::identity(&m));
    if let Err(e) = contain::write_hook(&mut f, bytes).and_then(|()| f.sync_all()) {
        drop(f);
        let now = contain::open_file_in(dir, &at)
            .ok()
            .and_then(|f| f.metadata().ok())
            .map(|m| contain::identity(&m));
        if now.is_some() && now == made.ok() {
            let _ = contain::remove_file_in(dir, &at);
        }
        return Err(refused(e.to_string()));
    }
    if at != name {
        eprintln!(
            "{}: `{shown}` was there already and is left as it is; the output of the worker is in {}",
            super::TOOL,
            rec_root.path().join(&at).display()
        );
    }
    Ok(())
}

impl AttemptFile {
    /// Make `name` in `rec_root` new. Returns it and the handle the worker writes to.
    pub(super) fn create(
        rec_root: &Root,
        name: &str,
    ) -> Result<(AttemptFile, std::fs::File), String> {
        let name = OsString::from(name);
        let shown = name.to_string_lossy().to_string();
        let out = contain::create_new_file_nofollow_in(rec_root.dir(), &name)
            .map_err(|e| format!("could not create `{shown}` ({e})"))?;
        let id = out
            .metadata()
            .map(|m| contain::identity(&m))
            .map_err(|e| format!("could not inspect `{shown}` ({e})"))?;
        // A second open file, not a duplicate of the first: the worker's write position is its own.
        let file = contain::open_file_in(rec_root.dir(), &name)
            .map_err(|e| format!("could not open `{shown}` for reading ({e})"))?;
        let opened = file
            .metadata()
            .map(|m| contain::identity(&m))
            .map_err(|e| format!("could not inspect `{shown}` ({e})"))?;
        if opened != id {
            return Err(format!("`{shown}` was exchanged while C3 made it"));
        }
        Ok((AttemptFile { name, id, file }, out.into_std()))
    }

    /// Like [`Self::create`], for a name an earlier attempt or anybody else may have left a file
    /// under: that file is moved to `<name>.unknown-<random>` first. A link, a directory or a
    /// hard-linked file refuses the attempt.
    pub(super) fn create_fresh(
        rec_root: &Root,
        name: &str,
    ) -> Result<(AttemptFile, std::fs::File), String> {
        set_unknown_aside(rec_root, name)?;
        AttemptFile::create(rec_root, name)
    }

    /// The attempt has ended: the content of the file C3 made, and what its later removal needs.
    /// `Err`: the name does not lead to that file any more; what is there is left as it is.
    pub(super) fn finish(mut self, rec_root: &Root) -> Result<(String, DeferredTemp), String> {
        contain::race_point("work-attempt-before-read");
        let shown = self.name.to_string_lossy().to_string();
        let refused = |why: String| {
            format!("attempt output `{shown}` is not the file this attempt wrote ({why}); refusing to take a result from it")
        };
        let named = contain::open_file_in(rec_root.dir(), &self.name)
            .map_err(|e| refused(format!("it {e}")))?;
        let meta = named
            .metadata()
            .map_err(|e| refused(format!("it cannot be inspected: {e}")))?;
        if contain::identity(&meta) != self.id {
            return Err(refused("another file has its name".into()));
        }
        let mut bytes = Vec::new();
        self.file
            .read_to_end(&mut bytes)
            .map_err(|e| format!("could not read attempt output `{shown}` ({e})"))?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        Ok((
            text,
            DeferredTemp {
                name: self.name,
                id: self.id,
                bytes,
                mode: file_mode(&meta),
            },
        ))
    }
}

#[cfg(unix)]
fn file_mode(meta: &cap_std::fs::Metadata) -> Option<u32> {
    use cap_std::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn file_mode(_meta: &cap_std::fs::Metadata) -> Option<u32> {
    None
}

fn set_unknown_aside(rec_root: &Root, name: &str) -> Result<(), String> {
    let (dir, leaf) = (rec_root.dir(), OsStr::new(name));
    match contain::entry(dir, leaf) {
        Ok(None) => return Ok(()),
        Ok(Some(Kind::File)) => {}
        Ok(Some(_)) => return Err(format!("refusing unsafe non-file `{name}`")),
        Err(e) => return Err(format!("cannot inspect `{name}` ({e})")),
    }
    let links = contain::open_file_in(dir, leaf)
        .map_err(|e| format!("could not inspect existing `{name}` ({e})"))
        .and_then(|f| {
            contain::file_nlink(&f)
                .map_err(|e| format!("could not inspect existing `{name}` ({e})"))
        })?;
    if links != 1 {
        return Err(format!(
            "refusing existing `{name}` (link count {links} != 1)"
        ));
    }
    let aside = format!("{name}.unknown-{}", uuid::Uuid::new_v4().simple());
    contain::rename_noreplace_in(dir, leaf, dir, OsStr::new(&aside)).map_err(|e| {
        format!("`{name}` exists, was not made by this attempt and could not be moved aside ({e}); look at it and move it away")
    })?;
    eprintln!(
        "{}: `{name}` was there before this attempt; it is kept as `{aside}` in {}",
        super::TOOL,
        rec_root.path().display()
    );
    Ok(())
}

/// Remove attempt files whose content is safely in the run's record. One that is not the file of the
/// attempt any more stays.
pub(super) fn cleanup(rec_root: &Root, temps: &[DeferredTemp]) {
    for t in temps {
        contain::race_point("work-before-attempt-temp-cleanup");
        let _ = contain::remove_file_if_verified_with_slot_in(
            rec_root.dir(),
            &t.name,
            t.id,
            &t.bytes,
            t.mode,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a worker that has a key's variable wrote leaves [`Capture::finish`] without the value,
    /// and its files are none that are copied into a record.
    #[test]
    fn a_keys_value_is_in_nothing_a_capture_gives_out() {
        let (tmp, root) = scratch("key");
        let k = crate::engines::qwen::KeyScrub::new("K_NAME", "secret-value-1").unwrap();
        let (c, mut out, mut err) = Capture::open(root, "0", true).unwrap();
        out.write_all(b"{\"t\":\"secret-value-1\"}\n\xff").unwrap();
        err.write_all(b"key secret-value-1").unwrap();
        drop((out, err));
        let made = names(&tmp);
        assert_eq!(made.len(), 2);
        assert!(made.iter().all(|n| may_hold_a_key(OsStr::new(n))));
        let c = c.finish(Some(&k)).unwrap();
        assert_eq!(c.event_bytes(), b"{\"t\":\"<redacted:K_NAME>\"}\n\xff");
        assert!(c.events.contains("<redacted:K_NAME>"));
        assert_eq!(c.stderr, "key <redacted:K_NAME>");
        cleanup(&Root::open(&tmp).unwrap(), &c.files);
        assert!(names(&tmp).is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    use std::io::Write;
    use std::path::PathBuf;

    const NAME: &str = ".events-resume-1.jsonl";

    fn scratch(tag: &str) -> (PathBuf, Root) {
        let tmp = std::env::temp_dir().join(format!(
            "c3-attempt-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let root = Root::open(&tmp).unwrap();
        (tmp, root)
    }

    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn an_attempt_is_read_from_the_file_it_made_and_that_file_is_removed() {
        let (tmp, root) = scratch("ok");
        let (f, mut out) = AttemptFile::create_fresh(&root, NAME).unwrap();
        out.write_all(b"{\"a\":1}\n").unwrap();
        drop(out);
        let (text, temp) = f.finish(&root).unwrap();
        assert_eq!(text, "{\"a\":1}\n");
        assert!(tmp.join(NAME).exists(), "kept until the result is durable");
        cleanup(&root, &[temp]);
        assert!(names(&tmp).is_empty());
        drop(root);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// (`F25-15`) What already has the name is not C3's, whatever it contains: it is kept.
    #[test]
    fn an_unknown_file_under_an_attempt_name_is_kept() {
        let (tmp, root) = scratch("unknown");
        std::fs::write(tmp.join(NAME), "somebody's notes").unwrap();
        // the first launch makes its files in a new directory: there nothing is moved
        assert!(AttemptFile::create(&root, NAME).is_err());
        assert_eq!(names(&tmp), [NAME]);

        let (f, out) = AttemptFile::create_fresh(&root, NAME).unwrap();
        drop(out);
        let aside: Vec<String> = names(&tmp).into_iter().filter(|n| n != NAME).collect();
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert!(
            aside[0].starts_with(&format!("{NAME}.unknown-")),
            "{aside:?}"
        );
        assert_eq!(
            std::fs::read_to_string(tmp.join(&aside[0])).unwrap(),
            "somebody's notes"
        );
        let (text, temp) = f.finish(&root).unwrap();
        assert_eq!(text, "");
        cleanup(&root, &[temp]);
        assert_eq!(names(&tmp), aside, "only the attempt's own file is removed");

        // a second link of some other file, and a directory: the attempt is refused
        let other = tmp.join("other.txt");
        std::fs::write(&other, "other").unwrap();
        std::fs::hard_link(&other, tmp.join(NAME)).unwrap();
        assert!(AttemptFile::create_fresh(&root, NAME)
            .err()
            .unwrap()
            .contains("link count"));
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "other");
        std::fs::remove_file(tmp.join(NAME)).unwrap();
        std::fs::create_dir(tmp.join(NAME)).unwrap();
        assert!(AttemptFile::create_fresh(&root, NAME)
            .err()
            .unwrap()
            .contains("non-file"));
        drop(root);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// (`F25-16`) Another file renamed over the attempt's output is an error, not a result.
    #[test]
    fn a_file_that_took_the_name_of_an_attempt_output_is_never_read() {
        let (tmp, root) = scratch("taken");
        let (f, mut out) = AttemptFile::create_fresh(&root, NAME).unwrap();
        out.write_all(b"the worker's own").unwrap();
        drop(out);
        let hook = format!(
            "work-attempt-before-read|replace:{}|FORGED",
            tmp.join(NAME).display()
        );
        let err = {
            let _g = c3_core::test_hooks::set_thread_hook(contain::RACE_HOOK, &hook);
            f.finish(&root).err().unwrap()
        };
        assert!(err.contains("is not the file this attempt wrote"), "{err}");
        assert_eq!(std::fs::read_to_string(tmp.join(NAME)).unwrap(), "FORGED");

        // and one that is gone
        let (f, out) = AttemptFile::create(&root, ".stderr-resume-1").unwrap();
        drop(out);
        std::fs::remove_file(tmp.join(".stderr-resume-1")).unwrap();
        assert!(f.finish(&root).is_err());
        drop(root);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// A file that took the name after the result was read stays as well.
    #[test]
    fn the_cleanup_leaves_a_file_that_is_not_the_attempts() {
        let (tmp, root) = scratch("clean");
        let (f, mut out) = AttemptFile::create(&root, NAME).unwrap();
        out.write_all(b"same bytes").unwrap();
        drop(out);
        let (_, temp) = f.finish(&root).unwrap();
        std::fs::write(tmp.join("new"), "same bytes").unwrap();
        std::fs::rename(tmp.join("new"), tmp.join(NAME)).unwrap();
        cleanup(&root, &[temp]);
        assert_eq!(
            std::fs::read_to_string(tmp.join(NAME)).unwrap(),
            "same bytes"
        );
        drop(root);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
