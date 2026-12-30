//! Complaints, and the edge of the deletion of events and complaints (README "The complaint", "Delete my
//! data").
//!
//! A complaint is shown to the user in full before it is sent (rule 3): [`complain`]
//! builds the exact payload, passes its pretty JSON and its code to a `confirm` closure, and only
//! sends on a `true`. Every public reference the hub returns is stored under
//! `refs.ndjson`, so that a deletion can prove the ownership of the instance.
//!
//! The deletion (`.collab/votes-b/deletion.md`): [`read_view`] reads what [`plan`] decides on, and
//! [`Deletion`] carries a plan out under the sender's lock and the spool's (section 5) - the view read again
//! first, the record `forget-pending.json` written before the DELETE, the local files removed after the
//! intake confirmed (the way out aside), the record last. While a record is there - in any phase, unread
//! included - nothing is queued or sent; the next flush finishes a cleanup that did not finish
//! ([`finish_cleanup`]).
//!
//! (wave 2g, F19-1) A complaint takes part in the same protocol: refused while a record exists, and after
//! the user's confirmation decided again under both locks - sent only while the salt still names the
//! instance of the payload the user approved, its reference stored under the sender lock.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use super::answer::whole_body;
use super::deletion::{
    is_public_ref, plan, Fault, Phase, Plan, Record, RecordSlot, Refs, Refusal, Request, Salt, View,
};
use super::event::APP_VERSION;
use super::lines::{self, Heard, Left, Line, Said, Stop, Why};
use super::notspooled::{self, ForgettingMarker};
use super::spool::{
    append_line, lock_within, replace, FileLock, FLUSH_LOCK, FORGET_PENDING, LAST_FLUSH,
    SPOOL_FILE, SPOOL_LOCK,
};
use super::{default_hub, instance_to_send, read_salt, telemetry_dir, Error, Hub, Result};

/// The most a complaint's text may hold, in bytes (README: 8 KiB). A longer one is refused, never cut:
/// what was left out would be missing without a word to whoever reads it.
pub const MAX_TEXT: usize = 8 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// A complaint as it is shown before it goes.
pub struct Proposal<'a> {
    /// The JSON as it is printed.
    pub shown: &'a str,
    /// The code of exactly this payload: the first 12 hex digits of a SHA-256 over the bytes that would
    /// be sent. It dies with every change of them, so `--yes <code>` answers only for what was shown.
    pub code: &'a str,
}

/// The length of a [`Proposal`]'s code in hex digits (as `c3 work --own-changes`).
const CODE_LEN: usize = 12;

/// Build the complaint payload, show it through `confirm`, and — only if confirmed — send
/// it. Returns the public reference (`T-XXXX-XXXX`) to quote on the forum, or `None` when
/// the user declined. Uses the default hub and config directory.
pub fn complain(
    text: &str,
    last_run: Option<&str>,
    confirm: impl Fn(&Proposal) -> bool,
) -> Result<Option<String>> {
    complain_to(&default_hub(), &telemetry_dir(), text, last_run, confirm)
}

/// [`complain`] against an explicit hub base and directory (for tests).
///
/// (wave 2g, F19-1) A complaint takes part in the deletion protocol. Before the question - under the
/// spool lock, where a producer makes its salt - it is refused while a deletion transaction exists
/// (pending at the intake, or a local cleanup not finished) and its identity is read (made when
/// there is no salt; a salt that exists but cannot be read refuses). After the confirmation it
/// takes the sender lock and the spool lock - the two every write of the transaction and every
/// local deletion hold -, is refused again while a transaction exists, and re-reads the identity:
/// when the salt no longer names the instance of the payload the user approved (a forget that ran while
/// they read it), nothing is sent. The POST and the store of the returned reference run under the
/// sender lock (the spool lock is released after the decision, so producers do not wait for the
/// intake): no forget begins, and no cleanup removes the salt or the references, until the
/// reference is stored.
pub fn complain_to(
    hub: &str,
    dir: &Path,
    text: &str,
    last_run: Option<&str>,
    confirm: impl Fn(&Proposal) -> bool,
) -> Result<Option<String>> {
    if text.len() > MAX_TEXT {
        return Err(Error::new(too_long(text.len())));
    }
    let salt = dir.join("salt");
    let instance_id = {
        let Some(_spool) = lock_within(&dir.join(SPOOL_LOCK), Duration::from_secs(5))? else {
            return Err(Error::new(format!(
                "the spool lock {} stayed busy for 5 s; nothing was sent - try again",
                dir.join(SPOOL_LOCK).display()
            )));
        };
        refuse_during_deletion(dir, false)?;
        // under the spool lock, as a producer names it
        instance_to_send(dir).map_err(|why| {
            Error::new(format!(
                "{why}: the complaint cannot name this instance; nothing was sent"
            ))
        })?
    };
    let mut context = serde_json::Map::new();
    if let Some(s) = last_run {
        context.insert("last_run".to_string(), json!(s));
    }
    let body = json!({
        "app_id": "c3",
        "app_version": APP_VERSION,
        "instance_id": instance_id,
        "text": text,
        "context": Value::Object(context),
    });
    let shown = plain_to_the_eye(&serde_json::to_string_pretty(&body)?);
    let bytes = serde_json::to_vec(&body)?;
    let digest = c3_core::sha256_hex(&bytes);
    if !confirm(&Proposal {
        shown: &shown,
        code: &digest[..CODE_LEN],
    }) {
        return Ok(None);
    }
    // (F19-1) confirmed: the deletion protocol decides again, under both locks - the user may have
    // read the payload for minutes, and a forget may have run meanwhile
    let Some(_sender) = lock_within(&dir.join(FLUSH_LOCK), Duration::from_secs(10))? else {
        return Err(Error::new(format!(
            "the sender lock {} stayed busy for 10 s (a flush, a forget or another complaint runs); nothing was sent - run c3 complain again",
            dir.join(FLUSH_LOCK).display()
        )));
    };
    {
        let Some(_spool) = lock_within(&dir.join(SPOOL_LOCK), Duration::from_secs(5))? else {
            return Err(Error::new(format!(
                "the spool lock {} stayed busy for 5 s; nothing was sent - run c3 complain again",
                dir.join(SPOOL_LOCK).display()
            )));
        };
        refuse_during_deletion(dir, true)?;
        let now = match read_salt(dir) {
            Salt::Names(id) if id == instance_id => None,
            Salt::Names(id) => Some(format!("names another instance ({id})")),
            Salt::Absent => Some("is gone".to_string()),
            Salt::Blank => Some("names no instance".to_string()),
            Salt::Unread(why) => Some(format!("cannot be read ({why})")),
        };
        if let Some(now) = now {
            return Err(Error::new(format!(
                "the payload you confirmed names instance {instance_id}, but the salt {} now {now}; a complaint goes only under the instance it showed, so nothing was sent (run c3 complain again to see the payload of the current instance)",
                salt.display()
            )));
        }
    }
    let url = format!("{}/v2/complaints", hub.trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new()
        .timeout(REQUEST_TIMEOUT)
        .redirects(0)
        .build();
    let resp = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .send_bytes(&bytes)
        .map_err(|e| Error::new(format!("complaint POST failed: {e}")))?;
    let code = resp.status();
    if !(200..300).contains(&code) {
        return Err(Error::new(format!("complaint POST failed: HTTP {code}")));
    }
    let reply = whole_body(resp)
        .ok_or_else(|| Error::new("the reply to the complaint is not known to be whole"))?;
    let value: Value = serde_json::from_slice(&reply)
        .map_err(|e| Error::new(format!("complaint reply was not JSON: {e}")))?;
    if value.get("ok") != Some(&Value::Bool(true)) {
        return Err(Error::new(format!(
            "the intake did not confirm the complaint (HTTP {code})"
        )));
    }
    let reference = value
        .get("public_ref")
        .and_then(|v| v.as_str())
        .filter(|r| is_public_ref(r))
        .ok_or_else(|| {
            Error::new(
                "the intake took the complaint but named no public reference, so none is stored",
            )
        })?;
    store_ref(dir, reference)?;
    Ok(Some(reference.to_string()))
}

/// A JSON text as it is shown: a character that would garble the line (a direction override, an invisible
/// one) stands as its `\u` escape. The same JSON value, so what is shown is what goes.
fn plain_to_the_eye(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c != '\n' && crate::unicode::garbles_a_line(c) {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The refusal of a text over [`MAX_TEXT`].
pub fn too_long(bytes: usize) -> String {
    format!(
        "the text has {bytes} bytes and at most {MAX_TEXT} are sent; nothing was sent and nothing was cut - shorten it, or send it in parts"
    )
}

/// (F19-1) A complaint is refused while a deletion record is there, whatever it holds, or while a living
/// forget holds its forgetting marker. `waited`: the check after the confirmation.
fn refuse_during_deletion(dir: &Path, waited: bool) -> Result<()> {
    let when = if waited {
        " (as read after you confirmed the payload)"
    } else {
        ""
    };
    if let Some(held) = held_words(dir, &read_record(dir)) {
        return Err(Error::new(format!(
            "{held}{when}: no complaint is sent while that record is there; nothing was sent"
        )));
    }
    let m = notspooled::forgetting_owner(&notspooled::local_paths(dir).marker);
    if m.there && m.alive {
        return Err(Error::new(format!("{}; nothing was sent", m.why)));
    }
    Ok(())
}

/// What the deletion record says, and the command for it - the one wording for a producer, a flush, a
/// complaint and the status (T11): what was read, not what the intake got. `None`: no record.
pub fn held_words(dir: &Path, slot: &RecordSlot) -> Option<String> {
    held_words_of(dir, slot, lines::whose)
}

/// [`held_words`] without the instance: for a text that outlives the record (a not-spooled line), which
/// must not name an instance a `forget-me` deleted since.
pub(crate) fn held_words_nameless(dir: &Path, slot: &RecordSlot) -> Option<String> {
    held_words_of(dir, slot, |_| "this instance".to_string())
}

fn held_words_of(dir: &Path, slot: &RecordSlot, whose_of: fn(&str) -> String) -> Option<String> {
    let path = dir.join(FORGET_PENDING);
    let path = path.display();
    Some(match slot {
        RecordSlot::Absent => return None,
        // read, and no record (F25-5): no later run reads it either - only a hand repairs it
        RecordSlot::Unread(Fault::NoRecord(e)) => format!(
            "the deletion record {path} cannot be read as one ({e}); it stays until it is repaired or removed by hand"
        ),
        RecordSlot::Unread(Fault::Unreadable(e)) => {
            format!("the deletion record {path} cannot be read ({e})")
        }
        RecordSlot::Is(r) => {
            let whose = whose_of(&r.instance_id);
            let what = if r.cleanup_due() {
                format!("the local deletion of {whose} is recorded as not finished")
            } else {
                format!("a deletion of {whose} is recorded as not confirmed")
            };
            let on = if r.cleanup_due() || r.reference().is_some() {
                "the command for it is c3 forget-me"
            } else {
                "it holds no valid reference; the command for it is c3 forget-me --public-ref <ref>"
            };
            format!("{what} ({path}; {on})")
        }
    })
}

/// Append a received public reference to `refs.ndjson`; a line cut before is ended first.
fn store_ref(dir: &Path, reference: &str) -> Result<()> {
    let line = json!({ "public_ref": reference, "when": now_rfc3339() }).to_string();
    append_line(&dir.join(REFS_FILE), &line)
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn why(e: &std::io::Error) -> String {
    c3_core::one_line(&e.to_string())
}

// ------------------------------------------------------------------------------- what is read

/// The references of the delivered complaints.
pub(crate) const REFS_FILE: &str = "refs.ndjson";

/// The deletion record of `dir`: absent, unread, or a record - never "none" for one that is there.
pub fn read_record(dir: &Path) -> RecordSlot {
    let fault = match fs::read_to_string(dir.join(FORGET_PENDING)) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(record) => return RecordSlot::Is(record),
            // an empty or cut one, and one of an unknown phase
            Err(e) => Fault::NoRecord(c3_core::one_line(&e.to_string())),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => return RecordSlot::Absent,
        Err(e) if e.kind() == ErrorKind::InvalidData => Fault::NoRecord(why(&e)),
        Err(e) => Fault::Unreadable(why(&e)),
    };
    RecordSlot::Unread(fault)
}

/// The reference of the last line that gives one; a line that holds something else gives none.
fn read_refs(dir: &Path) -> Refs {
    let text = match fs::read(dir.join(REFS_FILE)) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Refs::Absent,
        Err(e) => return Refs::Unread(why(&e)),
    };
    let newest = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| Some(v.get("public_ref")?.as_str()?.to_string()))
        .rfind(|r| is_public_ref(r));
    match newest {
        Some(r) => Refs::Newest(r),
        None if text.trim().is_empty() => Refs::Absent,
        None => Refs::Damaged,
    }
}

/// What a deletion is decided on, each file read once.
pub fn read_view(dir: &Path) -> View {
    View {
        record: read_record(dir),
        salt: read_salt(dir),
        refs: read_refs(dir),
    }
}

// ------------------------------------------------------------------------------- what is changed

/// The file operations of a deletion, one by one; the tests put one in that fails at a chosen step.
pub trait Disk {
    /// The names in a folder; one that is not there has none.
    fn list(&self, folder: &Path) -> std::io::Result<Vec<String>> {
        notspooled::names_in(folder)
    }
    /// Write a file whole: beside it, then renamed over it.
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        replace(path, bytes)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        fs::remove_file(path)
    }
}

/// The real file system.
pub struct RealDisk;

impl Disk for RealDisk {}

/// The deletion record as this run writes it; the caller holds both locks.
struct OwnRecord<'a> {
    disk: &'a dyn Disk,
    path: PathBuf,
    /// What the file holds.
    record: Record,
}

impl OwnRecord<'_> {
    /// Write what `edit` makes of the record; when that fails the file, and this value, stay as they were.
    fn write(&mut self, edit: impl FnOnce(&mut Record)) -> std::result::Result<(), String> {
        let mut next = self.record.clone();
        edit(&mut next);
        next.last_error.clear();
        let text = serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?;
        (self.disk.write(&self.path, text.as_bytes())).map_err(|e| why(&e))?;
        self.record = next;
        Ok(())
    }

    fn remove(&self) -> std::result::Result<(), Stop> {
        gone(self.disk, &self.path).map(|_| ())
    }

    fn left(&self) -> Left {
        Left::As(self.path.clone(), self.record.phase)
    }
}

/// Remove a file: whether it was there.
fn gone(disk: &dyn Disk, path: &Path) -> std::result::Result<bool, Stop> {
    match disk.remove(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Stop::Remove(path.to_path_buf(), why(&e))),
    }
}

/// The queued files, in every folder one can lie in: the spool, the not-spooled files (wave 3b, E2), the
/// last flush's record (C3's places, and the plugin's under the test hook), and the `.<file>.*.tmp`
/// copies a cut write of the spool, of the deletion record or of the last flush's record left (T6, T8;
/// both locks are held: none is in use).
fn queued_files(dir: &Path, disk: &dyn Disk) -> std::result::Result<Vec<PathBuf>, Stop> {
    queued_files_at(dir, &notspooled::local_paths(dir), disk)
}

fn queued_files_at(
    dir: &Path,
    paths: &notspooled::LocalPaths,
    disk: &dyn Disk,
) -> std::result::Result<Vec<PathBuf>, Stop> {
    let last = paths.last.parent().unwrap_or(dir);
    let mut folders = vec![dir];
    for folder in [paths.ns_dir.as_path(), last] {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let copy_of =
        |file: &str, name: &str| name.ends_with(".tmp") && name.starts_with(&format!(".{file}."));
    let copy = |name: &str| {
        let of = [SPOOL_FILE, FORGET_PENDING, LAST_FLUSH];
        of.iter().any(|file| copy_of(file, name))
    };
    let last_name = paths.last.file_name().and_then(|n| n.to_str());
    let mut out = Vec::new();
    for folder in folders {
        let names = (disk.list(folder)).map_err(|e| Stop::List(folder.to_path_buf(), why(&e)))?;
        for name in names {
            let path = folder.join(&name);
            let own = folder == dir && (name == SPOOL_FILE || name == LAST_FLUSH || copy(&name));
            let counted = folder == paths.ns_dir && notspooled::is_file_name(&name);
            let last = folder == last
                && last_name.is_some_and(|file| name == file || copy_of(file, &name));
            if own || counted || last {
                out.push(path);
            }
        }
    }
    // the spool first
    out.sort_by_key(|p| !p.ends_with(SPOOL_FILE));
    Ok(out)
}

/// The cleanup of `instance` (section 5), both locks held: the queued files, the references, the salt, and
/// `own` - the record, when it is this cleanup's - last. The line of what it did, and whether it finished.
fn clean_up(
    dir: &Path,
    instance: &str,
    mut own: Option<OwnRecord<'_>>,
    way_out: bool,
    disk: &dyn Disk,
) -> (Line, bool) {
    let mut removed = Vec::new();
    match clean_up_steps(dir, instance, own.as_mut(), disk, &mut removed) {
        Ok(()) => {
            let kept = own.is_none().then(|| dir.join(FORGET_PENDING));
            let line = Line::Removed {
                names: removed,
                way_out,
                kept,
            };
            (line, true)
        }
        Err(why) => {
            let record = match &own {
                Some(own) => own.left(),
                None => Left::Kept(dir.join(FORGET_PENDING)),
            };
            let line = Line::Stopped {
                why,
                removed,
                record,
            };
            (line, false)
        }
    }
}

fn clean_up_steps(
    dir: &Path,
    instance: &str,
    mut own: Option<&mut OwnRecord<'_>>,
    disk: &dyn Disk,
    removed: &mut Vec<String>,
) -> std::result::Result<(), Stop> {
    let salt = read_salt(dir);
    match &salt {
        Salt::Unread(e) => return Err(Stop::Read(dir.join("salt"), e.clone())),
        Salt::Names(id) if id != instance => {
            return Err(Stop::TwoInstances {
                record: instance.to_string(),
                salt: id.clone(),
            })
        }
        _ => {}
    }
    let mut remove = |path: &Path| -> std::result::Result<(), Stop> {
        if gone(disk, path)? {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
            removed.push(name.to_string());
        }
        Ok(())
    };
    let queued = queued_files(dir, disk)?;
    if let Some(own) = own
        .as_deref_mut()
        .filter(|o| o.record.phase != Phase::Cleaning)
    {
        (own.write(|r| r.phase = Phase::Cleaning)).map_err(|e| Stop::Write(own.path.clone(), e))?;
    }
    wait_at_the_gate();
    for path in queued {
        remove(&path)?;
    }
    // (wave 3d, F24-3) once more: a producer of not-spooled lines takes no lock, and one that does not
    // look for a deletion (the plugin's, an older C3) may have made a file since
    for path in queued_files(dir, disk)? {
        remove(&path)?;
    }
    remove(&dir.join(REFS_FILE))?;
    if salt != Salt::Absent {
        remove(&dir.join("salt"))?;
    }
    own.map_or(Ok(()), |own| own.remove())
}

/// TEST HOOK (test mode only; wave 3d, F24-3): CODEX_CONSULT_TEST_CLEANUP_GATE=<path> - once the files are
/// listed, the cleanup writes `<path>.waiting` and waits (at most 60 s) until <path> exists (a producer
/// appends meanwhile).
fn wait_at_the_gate() {
    let Some(gate) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_CLEANUP_GATE") else {
        return;
    };
    let gate = PathBuf::from(gate.trim());
    if gate.as_os_str().is_empty() {
        return;
    }
    let mut waiting = gate.clone().into_os_string();
    waiting.push(".waiting");
    let _ = fs::write(&waiting, "waiting");
    let t0 = std::time::Instant::now();
    while !gate.exists() && t0.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The flush meets a recorded cleanup: it is finished, the caller holding both locks; what it did.
pub(crate) fn finish_cleanup(dir: &Path, record: &Record, disk: &dyn Disk) -> Line {
    let own = OwnRecord {
        disk,
        path: dir.join(FORGET_PENDING),
        record: record.clone(),
    };
    clean_up(dir, &record.instance_id, Some(own), false, disk).0
}

// ------------------------------------------------------------------------------- the DELETE

/// What an answer to a DELETE means here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Confirmed,
    /// The intake holds no such complaint for that instance.
    Unknown,
    Other,
}

/// A whole 2xx of the intake's own that says `ok: true` confirms (F41-3, F41-4); a whole 404 or 400 that
/// says `ok: false` with an `error` that names `public_ref`: unknown. `body`: empty when it did not come
/// whole.
fn meaning(status: u16, body: &[u8]) -> Answer {
    let said: Value = serde_json::from_slice(body).unwrap_or_default();
    let ok = said.get("ok").and_then(Value::as_bool);
    let error = said.get("error").and_then(Value::as_str).unwrap_or("");
    match (status, ok) {
        (200..=299, Some(true)) => Answer::Confirmed,
        (404 | 400, Some(false)) if error.contains("public_ref") => Answer::Unknown,
        _ => Answer::Other,
    }
}

/// Ask the intake to delete an instance.
fn delete_instance(base: &str, instance: &str, reference: &str) -> (Heard, Answer) {
    let url = format!(
        "{}/v2/instances/{instance}?public_ref={reference}",
        base.trim_end_matches('/')
    );
    let agent = ureq::AgentBuilder::new()
        .timeout(REQUEST_TIMEOUT)
        .redirects(0)
        .build();
    match agent.request("DELETE", &url).call() {
        Ok(resp) | Err(ureq::Error::Status(_, resp)) => {
            let status = resp.status();
            let body = whole_body(resp).unwrap_or_default();
            (Heard::answer(status, &body), meaning(status, &body))
        }
        Err(e) => {
            let e = c3_core::one_line(&e.to_string());
            (Heard::Nothing(e), Answer::Other)
        }
    }
}

// ------------------------------------------------------------------------------- the two commands

/// One deletion a command was given: the view of its first look, the request, the plan made of the two.
/// The view and the request are what is approved: under the locks the view is read again, and one value
/// that differs refuses it (section 4).
pub struct Deletion<'a> {
    hub: &'a Hub,
    dir: &'a Path,
    view: View,
    request: Request,
    pub plan: Plan,
}

impl<'a> Deletion<'a> {
    /// The first look, without a lock. `hub`: the intake, read once when the command starts.
    pub fn read(hub: &'a Hub, dir: &'a Path, request: Request) -> Deletion<'a> {
        let view = read_view(dir);
        let plan = match plan(&view, &request) {
            Plan::Remote { .. } if !hub.error.is_empty() => {
                Plan::Refused(Refusal::Address(hub.error.clone()))
            }
            plan => plan,
        };
        Deletion {
            hub,
            dir,
            view,
            request,
            plan,
        }
    }

    /// What is asked before it: with the votes, or without.
    pub fn question(&self, votes: bool) -> String {
        lines::question(votes, &self.plan, &self.hub.base, self.dir)
    }

    /// A plan that does nothing is said at once: its exit. `None`: there is something to do.
    pub fn at_once(&self, said: &mut Said) -> Option<i32> {
        match &self.plan {
            Plan::Refused(why) => Some(self.refuse(Why::Plan(why.clone()), &self.view, said)),
            Plan::Nothing => {
                said.say(Line::NoReference);
                Some(0)
            }
            _ => None,
        }
    }

    fn refuse(&self, why: Why, view: &View, said: &mut Said) -> i32 {
        said.say(Line::Refused {
            dir: self.dir.to_path_buf(),
            why,
        });
        if !matches!(view.record, RecordSlot::Absent) {
            said.record_left();
        }
        1
    }

    /// Carry the plan out (section 5): the exit. The sender's lock, then the spool's, both held to the end.
    pub fn act(&self, disk: &dyn Disk, said: &mut Said) -> i32 {
        if let Some(exit) = self.at_once(said) {
            return exit;
        }
        let mut locks = Vec::new();
        for (file, secs) in [(FLUSH_LOCK, 10), (SPOOL_LOCK, 5)] {
            match take(&self.dir.join(file), secs) {
                Ok(lock) => locks.push(lock),
                Err(why) => return self.refuse(why, &self.view, said),
            }
        }
        let now = read_view(self.dir);
        if let Some(change) = self.view.changed(&now) {
            return self.refuse(Why::Changed(Box::new(change)), &now, said);
        }
        let removes = !matches!(self.plan, Plan::Remote { duty: false, .. });
        // (wave 3b, E3) a producer that meets the marker while its owner lives drops its event at once;
        // one a killed forget left is removed by the next producer or sender
        let marker = notspooled::local_paths(self.dir).marker;
        let _marker = match removes.then(|| ForgettingMarker::write(&marker)) {
            Some(Err(e)) => {
                let why = Why::MarkerNotWritten {
                    path: marker,
                    e: why(&e),
                };
                return self.refuse(why, &now, said);
            }
            Some(Ok(held)) => Some(held),
            None => None,
        };
        self.under_the_locks(&now, disk, said)
    }

    /// `now`: the view of this hold.
    fn under_the_locks(&self, now: &View, disk: &dyn Disk, said: &mut Said) -> i32 {
        let old = match &now.record {
            RecordSlot::Is(r) => Some(r),
            _ => None,
        };
        let mut own = OwnRecord {
            disk,
            path: self.dir.join(FORGET_PENDING),
            record: old.cloned().unwrap_or_else(|| Record {
                since: now_rfc3339(),
                ..Record::default()
            }),
        };
        let unused = self.request.typed.is_some();
        match &self.plan {
            Plan::Refused(_) | Plan::Nothing => 1,
            Plan::Finish {
                instance,
                confirmed,
            } => {
                let exit = self.cleaned(instance, Some(own), false, disk, said);
                said.say(Line::AskedNothing {
                    confirmed: confirmed.then(|| instance.clone()),
                    unused,
                });
                exit
            }
            Plan::LocalOnly { instance, keep } => {
                if !keep {
                    if let Err(e) = own.write(|r| cleaning(r, instance)) {
                        return self.refuse(Why::RecordNotWritten { e }, now, said);
                    }
                }
                let own = (!keep).then_some(own);
                let exit = self.cleaned(instance, own, false, disk, said);
                said.say(Line::AskedNothing {
                    confirmed: None,
                    unused,
                });
                exit
            }
            Plan::Remote {
                instance,
                references,
                duty,
                way_out,
            } => {
                for (i, reference) in references.iter().enumerate() {
                    let pending = own.write(|r| {
                        r.phase = Phase::Pending;
                        r.instance_id.clone_from(instance);
                        r.public_ref.clone_from(reference);
                        r.duty = *duty;
                        r.attempts += 1;
                    });
                    match pending {
                        Err(e) if i == 0 => {
                            return self.refuse(Why::RecordNotWritten { e }, now, said)
                        }
                        Err(e) => return stopped(Stop::Write(own.path.clone(), e), &own, said),
                        Ok(()) => {}
                    }
                    let (heard, answer) = delete_instance(&self.hub.base, instance, reference);
                    said.say(Line::Asked {
                        instance: instance.clone(),
                        reference: reference.clone(),
                        intake: self.hub.base.clone(),
                        heard,
                        confirmed: answer == Answer::Confirmed,
                    });
                    match answer {
                        Answer::Confirmed if !duty => {
                            return match own.remove() {
                                Ok(()) => 0,
                                Err(stop) => stopped(stop, &own, said),
                            }
                        }
                        Answer::Confirmed => {
                            return match own.write(|r| r.phase = Phase::Confirmed) {
                                Ok(()) => self.cleaned(instance, Some(own), false, disk, said),
                                Err(e) => stopped(Stop::Write(own.path.clone(), e), &own, said),
                            }
                        }
                        Answer::Unknown => {}
                        Answer::Other => {
                            said.record_left();
                            return 3;
                        }
                    }
                }
                // the intake knows none of them, and will not tomorrow
                if !way_out {
                    said.record_left();
                    return 3;
                }
                match own.write(|r| cleaning(r, instance)) {
                    Ok(()) => match self.cleaned(instance, Some(own), true, disk, said) {
                        0 => 3,
                        exit => exit,
                    },
                    Err(e) => stopped(Stop::Write(own.path.clone(), e), &own, said),
                }
            }
        }
    }

    /// The cleanup, said; its exit. `own`: its record (`None`: a pending deletion's, kept).
    fn cleaned(
        &self,
        instance: &str,
        own: Option<OwnRecord<'_>>,
        way_out: bool,
        disk: &dyn Disk,
        said: &mut Said,
    ) -> i32 {
        let kept = own.is_none();
        let (line, done) = clean_up(self.dir, instance, own, way_out, disk);
        said.say(line);
        if kept || !done {
            said.record_left();
        }
        i32::from(!done)
    }
}

/// The record of a cleanup nobody confirmed: a reference in it would say that the intake did.
fn cleaning(record: &mut Record, instance: &str) {
    record.phase = Phase::Cleaning;
    record.instance_id = instance.to_string();
    record.public_ref.clear();
    record.duty = true;
}

/// A write or removal of the record that failed after an answer.
fn stopped(why: Stop, own: &OwnRecord<'_>, said: &mut Said) -> i32 {
    said.say(Line::Stopped {
        why,
        removed: Vec::new(),
        record: own.left(),
    });
    said.record_left();
    1
}

/// A lock within `secs`, or why not.
fn take(path: &Path, secs: u64) -> std::result::Result<FileLock, Why> {
    match lock_within(path, Duration::from_secs(secs)) {
        Ok(Some(lock)) => Ok(lock),
        Ok(None) => Err(Why::LockHeld {
            path: path.to_path_buf(),
            secs,
        }),
        Err(e) => Err(Why::LockFailed {
            path: path.to_path_buf(),
            e: why(&e),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_payload_hides_nothing_and_stays_the_same_value() {
        let body = json!({ "text": "abc\u{202e}def\u{200b}\u{2028}\u{e0041} \u{fc}\nnext" });
        let pretty = serde_json::to_string_pretty(&body).unwrap();
        let shown = plain_to_the_eye(&pretty);
        for escape in ["\\u202e", "\\u200b", "\\u2028", "\\udb40\\udc41"] {
            assert!(shown.contains(escape), "{escape}: {shown}");
        }
        assert!(shown.contains('\u{fc}'), "{shown}");
        assert!(!shown
            .chars()
            .any(|c| c != '\n' && crate::unicode::garbles_a_line(c)));
        assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), body);
    }

    #[test]
    fn a_copy_of_the_plugins_last_record_is_queued() {
        let d = std::env::temp_dir().join(format!("c3-queued-{}", std::process::id()));
        let (dir, home) = (d.join("own"), d.join("home"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(home.join("telemetry-spool")).unwrap();
        let paths = notspooled::LocalPaths::plugin_home(&home, &dir);
        let copy = home.join("telemetry-spool").join("..last.0123.tmp");
        std::fs::write(&paths.last, "{}").unwrap();
        std::fs::write(&copy, "{").unwrap();
        let Ok(queued) = queued_files_at(&dir, &paths, &RealDisk) else {
            panic!("the folders list")
        };
        assert!(
            queued.contains(&paths.last) && queued.contains(&copy),
            "{queued:?}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
