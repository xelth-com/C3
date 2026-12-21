//! Complaints and forgetting (README "The complaint", "Delete my data").
//!
//! A complaint is shown to the user in full before it is sent (rule 3): [`complain`]
//! builds the exact payload, passes its pretty JSON to a `confirm` closure, and only
//! sends on a `true`. Every public reference the hub returns is stored under
//! `refs.ndjson` so [`forget`] can prove ownership of the instance when it asks the
//! hub to delete the events and complaints of this instance.
//!
//! (wave 2b, F02-3) A DELETE the intake does not confirm deletes NOTHING locally: the salt (the
//! instance id), the spool and the references stay, and the pending deletion - the instance id and
//! the reference a retry needs - is recorded in `forget-pending.json` until a retry is confirmed;
//! meanwhile nothing is spooled or sent. The local files go only after a confirmed DELETE (or on an
//! explicit local-only deletion).
//!
//! (wave 2d, F09-2, F09-3) `forget-pending.json` is a deletion TRANSACTION: written `pending`
//! BEFORE the intake is asked, `confirmed` when it confirmed, `cleaning` when the local cleanup
//! starts, removed only after the cleanup finished (queued data first, the references, the salt
//! last). Every write of it holds the sender lock and the spool lock, and the sender decides on it
//! under the same two; a `confirmed`/`cleaning` record left by an interrupted cleanup blocks
//! spooling and sending and is finished - with its own identity - by the next flush or forget.
//!
//! (wave 2g, F19-1, F19-2) A complaint takes part in the same protocol: refused while a transaction
//! exists, and after the user's confirmation decided again under both locks - sent only while the
//! salt still names the instance of the payload the user approved, its reference stored under the
//! sender lock. A cleanup keeps a salt as another instance's only when it READ that salt's identity
//! and it differs; a salt that exists but cannot be read stops the cleanup with its record kept.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::telemetry::answer::whole_body;
use crate::telemetry::event::APP_VERSION;
use crate::telemetry::notspooled::{self, ForgettingMarker};
use crate::telemetry::spool::{
    lock_within, replace_atomic, FLUSH_LOCK, FORGET_PENDING, LAST_FLUSH, SPOOL_FILE, SPOOL_LOCK,
};
use crate::telemetry::{
    default_hub, instance_to_send, salt_identity_in, telemetry_dir, Error, Result, SaltIdentity,
};

/// Complaint text cap (README: `≤ 8 KiB`).
const MAX_TEXT: usize = 8 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Build the complaint payload, show it through `confirm`, and — only if confirmed — send
/// it. Returns the public reference (`T-XXXX-XXXX`) to quote on the forum, or `None` when
/// the user declined. Uses the default hub and config directory.
pub fn complain(
    text: &str,
    last_run: Option<&str>,
    confirm: impl Fn(&str) -> bool,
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
/// when the salt no longer names the instance of the payload the user approved (a forget ran while
/// they read it), nothing is sent. The POST and the store of the returned reference run under the
/// sender lock (the spool lock is released after the decision, so producers do not wait for the
/// intake): no forget begins, and no cleanup removes the salt or the references, until the
/// reference is stored.
pub fn complain_to(
    hub: &str,
    dir: &Path,
    text: &str,
    last_run: Option<&str>,
    confirm: impl Fn(&str) -> bool,
) -> Result<Option<String>> {
    let text: String = text.chars().take(MAX_TEXT).collect();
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
    let pretty = serde_json::to_string_pretty(&body)?;
    if !confirm(&pretty) {
        return Ok(None);
    }
    // (F19-1) confirmed: the deletion protocol decides again, under both locks - the user may have
    // read the payload for minutes, and a forget may have run meanwhile
    let Some(_sender) = lock_within(&dir.join(FLUSH_LOCK), Duration::from_secs(10))? else {
        return Err(Error::new(format!(
            "the sender lock {} stayed busy for 10 s (a flush or a forget runs); nothing was sent - run c3 complain again",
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
        let now = match salt_identity_in(dir) {
            SaltIdentity::Id(id) if id == instance_id => None,
            SaltIdentity::Id(id) => Some(format!("names another instance ({id})")),
            SaltIdentity::Missing => Some("is gone".to_string()),
            SaltIdentity::Blank => Some("names no instance".to_string()),
            SaltIdentity::Unreadable(why) => Some(format!("cannot be read ({why})")),
        };
        if let Some(now) = now {
            return Err(Error::new(format!(
                "the payload you confirmed names instance {instance_id}, but the salt {} now {now} - a forget ran while the complaint waited for its confirmation; a complaint goes only under the instance it showed, so nothing was sent (run c3 complain again to see the payload of the current instance)",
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
        .send_json(body)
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

/// (F19-1) A complaint is refused while a deletion transaction exists - pending at the intake (or a
/// record that cannot be read), or a local cleanup not finished - or while a living forget holds
/// its forgetting marker. `waited`: the check after the confirmation (the deletion began while the
/// user read the payload).
fn refuse_during_deletion(dir: &Path, waited: bool) -> Result<()> {
    let began = if waited {
        " (it began while the complaint waited for its confirmation)"
    } else {
        ""
    };
    match deletion_state(dir) {
        DeletionState::None => {}
        DeletionState::Pending if read_record(dir).is_err() => {
            return Err(Error::new(format!(
                "{}: whether a deletion of this instance is pending is not known, so no complaint is sent; nothing was sent",
                deletion_record(dir).err().unwrap_or_default()
            )))
        }
        DeletionState::Pending => {
            return Err(Error::new(format!(
                "a deletion of this instance is pending at the intake{began} ({}): no complaint is sent until it is confirmed - {}; nothing was sent",
                dir.join(FORGET_PENDING).display(),
                retry_words(dir)
            )))
        }
        DeletionState::Cleanup(t) => {
            return Err(Error::new(format!(
                "the local deletion of {} is not finished{began} ({}): no complaint is sent until the next flush or c3 forget-me finishes it; nothing was sent",
                instance_label(&t.instance_id),
                dir.join(FORGET_PENDING).display()
            )))
        }
    }
    let m = notspooled::forgetting_owner(&notspooled::local_paths(dir).marker);
    if m.there && m.alive {
        return Err(Error::new(format!("{}; nothing was sent", m.why)));
    }
    Ok(())
}

/// What a forget asks for (`codex-telemetry.ps1 -Forget`): the intake's deletion of this
/// instance (proved by `public_ref`), the local deletion (`local`), or both - then the intake
/// FIRST and the local files only after it confirmed.
#[derive(Debug, Clone, Default)]
pub struct ForgetRequest {
    /// The public reference a delivered complaint printed (the intake's proof of ownership);
    /// `None`: the pending deletion's, when one is recorded.
    pub public_ref: Option<String>,
    /// Remove the local salt, spool, references and counters.
    pub local: bool,
    /// Remove without asking (`-Local` alone asks).
    pub yes: bool,
}

/// The outcome of a forget, for the CLI to report.
#[derive(Debug, Clone, Default)]
pub struct ForgetOutcome {
    /// The exit code: 0 done, 1 refused or not confirmed, 3 the intake did not confirm the
    /// deletion (nothing deleted; the pending deletion recorded for the retry).
    pub exit: i32,
    /// The lines to print, in order.
    pub lines: Vec<String>,
    /// Whether the user confirmed (a `-Local` alone without `-Yes` asks).
    pub confirmed: bool,
    /// Whether a server DELETE was attempted.
    pub server_requested: bool,
    /// Whether the intake confirmed the DELETE.
    pub server_deleted: bool,
    /// The instance id the DELETE named (the pending deletion's identity when one is recorded).
    pub instance_id: String,
    /// The public reference used as proof of ownership, if any.
    pub public_ref: Option<String>,
    /// The local files removed.
    pub removed: Vec<String>,
    /// Whether a deletion transaction is recorded after this call - pending (the identity kept for
    /// a retry) or a cleanup that did not finish (it blocks spooling and sending until finished).
    pub pending: bool,
}

/// A deletion transaction's phase (`forget-pending.json`, F09-3): asked for and not confirmed (the
/// DELETE in flight, failed, or its process gone).
pub const PHASE_PENDING: &str = "pending";
/// The intake confirmed the DELETE; the local cleanup has not started.
pub const PHASE_CONFIRMED: &str = "confirmed";
/// The local cleanup started (a local-only deletion starts here); some files may be gone.
pub const PHASE_CLEANING: &str = "cleaning";

fn phase_pending() -> String {
    PHASE_PENDING.to_string()
}

/// The deletion transaction of this instance (`forget-pending.json`): the identity and the proof a
/// retry needs, kept even when the local salt is gone, and its phase. (F09-3) It is written BEFORE
/// the intake is asked (`pending`), moved to `confirmed` when the intake confirmed, to `cleaning`
/// when the local cleanup starts, and removed only AFTER the cleanup finished - so a process that
/// dies anywhere in between leaves a record that blocks spooling and sending, and the next flush or
/// forget resumes it with the SAME identity. While it exists - in any phase - nothing is spooled
/// or sent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingDeletion {
    pub instance_id: String,
    /// The proof the intake asked for (`""` for a local-only deletion).
    pub public_ref: String,
    /// When the deletion was first asked for.
    pub since: String,
    pub attempts: u32,
    pub last_error: String,
    /// [`PHASE_PENDING`], [`PHASE_CONFIRMED`] or [`PHASE_CLEANING`]; a record written before wave
    /// 2d has none: pending.
    #[serde(default = "phase_pending")]
    pub phase: String,
}

impl PendingDeletion {
    /// Whether only the local cleanup is left (the intake confirmed, or a local-only deletion).
    pub fn cleanup_due(&self) -> bool {
        self.phase == PHASE_CONFIRMED || self.phase == PHASE_CLEANING
    }
}

/// The deletion record of `dir`: `Ok(None)` when there is none; `InvalidData` for a file that is no
/// record, another error for one that cannot be read now.
fn read_record(dir: &Path) -> std::io::Result<Option<PendingDeletion>> {
    match fs::read_to_string(dir.join(FORGET_PENDING)) {
        // an empty or cut one, too: serde calls those an unexpected end
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The deletion transaction recorded in `dir`, if any (`None` also for a record that cannot be read -
/// [`deletion_state`] counts that one as pending).
pub fn pending_deletion_in(dir: &Path) -> Option<PendingDeletion> {
    read_record(dir).ok().flatten()
}

/// What ends the deletion recorded in `dir`, for a line that names it: `c3 forget-me` finishes a cleanup
/// and takes the reference a pending record holds; one that is no public_ref is none.
pub fn retry_words(dir: &Path) -> &'static str {
    match read_record(dir) {
        Err(_) => "its record cannot be read",
        Ok(Some(p)) if p.cleanup_due() => "c3 forget-me finishes it here",
        Ok(Some(p)) if !is_public_ref(&p.public_ref) => {
            "its record holds no valid reference, so c3 forget-me --public-ref <ref> asks for it"
        }
        _ => "c3 forget-me retries it",
    }
}

/// What the deletion transaction asks of a producer and of the sender.
pub(crate) enum DeletionState {
    /// No transaction: spool and send.
    None,
    /// Pending at the intake - or a record that cannot be read (fail closed): spool nothing, send
    /// nothing.
    Pending,
    /// Confirmed (or local-only), the local cleanup not finished: spool nothing, send nothing; the
    /// sender finishes the cleanup with this record's identity.
    Cleanup(PendingDeletion),
}

/// The deletion state of `dir`. Decisions are taken on it under the sender lock and the spool lock
/// (F09-2); every write of the record holds both.
pub(crate) fn deletion_state(dir: &Path) -> DeletionState {
    match read_record(dir) {
        Ok(None) => DeletionState::None,
        Ok(Some(r)) if r.cleanup_due() => DeletionState::Cleanup(r),
        _ => DeletionState::Pending,
    }
}

/// Write the transaction record (atomically). The caller holds the sender lock and the spool lock.
fn write_transaction(dir: &Path, record: &PendingDeletion) -> Result<()> {
    fs::create_dir_all(dir)?;
    let text = serde_json::to_string_pretty(record)?;
    replace_atomic(&dir.join(FORGET_PENDING), text.as_bytes())
}

/// What a local cleanup removed, and where it stopped.
#[derive(Debug, Default)]
pub(crate) struct Cleanup {
    /// The files removed, in order.
    pub removed: Vec<String>,
    /// A salt that names another instance (made after the deletion began): kept, said here.
    pub kept: Option<String>,
    /// Why the cleanup stopped (`None`: it finished - with `own_record`, the record is gone).
    pub error: Option<String>,
}

/// The local cleanup of the instance `txn` names, run while the caller holds the sender lock and
/// the spool lock (F09-3). The QUEUED data goes first - the spool, a rewrite's leftover temporary
/// copies, the not-spooled counts, the last flush -, then the proof (the references), the identity
/// (the salt) LAST, and only when it is still `txn`'s instance (a salt made after the deletion began
/// is another instance and stays - only when its identity was READ and differs; a salt that exists
/// but cannot be read stops the cleanup with the record kept, F19-2). `own_record`: the transaction
/// is this cleanup's (confirmed, or a local-only deletion) - it is set to `cleaning` before the
/// first removal and removed after the last, so an interruption leaves a record that blocks
/// spooling and sending and that the next flush
/// or forget resumes (a `cleaning` `txn` is on disk already: a resumed cleanup's, or a local-only
/// deletion's, which its forget records before calling here - F14-1); `false`: a PENDING
/// deletion's record (the retry's identity) is left as it is.
/// `remove` removes one file (tests inject a failure).
pub(crate) fn run_local_cleanup(
    dir: &Path,
    txn: &PendingDeletion,
    own_record: bool,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Cleanup {
    let mut c = Cleanup::default();
    if own_record && txn.phase != PHASE_CLEANING {
        let mut cleaning = txn.clone();
        cleaning.phase = PHASE_CLEANING.to_string();
        if let Err(e) = write_transaction(dir, &cleaning) {
            c.error = Some(format!(
                "the deletion record could not be moved to cleaning ({e})"
            ));
            return c;
        }
    }
    let mut targets: Vec<PathBuf> = vec![dir.join(SPOOL_FILE)];
    // a rewrite that died before its rename left a temporary copy of the spool beside it
    let spool_tmp = format!(".{SPOOL_FILE}.");
    if let Ok(rd) = fs::read_dir(dir) {
        let mut tmps: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&spool_tmp) && n.ends_with(".tmp"))
            })
            .collect();
        tmps.sort();
        targets.extend(tmps);
    }
    // (wave 3b, E2) every not-spooled file - each producer's, the legacy files and their staged
    // generations - and the last flush's record (C3's places, and the plugin's under the test hook)
    let paths = notspooled::local_paths(dir);
    let mut ns_dirs = vec![paths.ns_dir.clone()];
    if paths.ns_dir != dir {
        ns_dirs.push(dir.to_path_buf());
    }
    for d in &ns_dirs {
        targets.extend(notspooled::list_files(d).into_iter().map(|f| f.path));
    }
    // TEST HOOK (test mode only; wave 3d, F24-3): CODEX_CONSULT_TEST_CLEANUP_GATE=<path> - once the
    // files are listed, the cleanup writes `<path>.waiting` and waits (at most 60 s) until <path>
    // exists (a producer appends meanwhile)
    if let Some(gate) = c3_core::test_hooks::hook("CODEX_CONSULT_TEST_CLEANUP_GATE") {
        let gate = PathBuf::from(gate.trim());
        if !gate.as_os_str().is_empty() {
            let mut waiting = gate.clone().into_os_string();
            waiting.push(".waiting");
            let _ = fs::write(&waiting, "waiting");
            let t0 = std::time::Instant::now();
            while !gate.exists() && t0.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    targets.push(paths.last.clone());
    if paths.last != dir.join(LAST_FLUSH) {
        targets.push(dir.join(LAST_FLUSH));
    }
    targets.push(dir.join("refs.ndjson"));
    // (wave 3d, F24-3) the not-spooled files are listed once more after the removals: a producer
    // that does not check the deletion (the plugin's, an older C3) may have made one since the
    // first listing - C3's own producer writes nothing while the transaction or a living marker is
    // there, and makes its file before it checks, so the first listing has every file it wrote to
    let rescan = || -> Vec<PathBuf> {
        ns_dirs
            .iter()
            .flat_map(|d| notspooled::list_files(d).into_iter().map(|f| f.path))
            .collect()
    };
    let removal = |p: &Path, c: &mut Cleanup| -> bool {
        if !p.exists() {
            return true;
        }
        if let Err(e) = remove(p) {
            c.error = Some(format!(
                "{}: {}",
                p.display(),
                c3_core::one_line(&e.to_string())
            ));
            return false;
        }
        c.removed.push(
            p.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?")
                .to_string(),
        );
        true
    };
    for p in targets {
        if !removal(&p, &mut c) {
            return c;
        }
    }
    for p in rescan() {
        if !removal(&p, &mut c) {
            return c;
        }
    }
    // (wave 2g, F19-2) the salt is kept as ANOTHER instance's only when its identity was read and
    // differs; a salt that exists but cannot be read may still be the deleted instance - the cleanup
    // stops there and the record stays (it blocks spooling and sending) until it can be read
    let salt = dir.join("salt");
    let delete_salt = match salt_identity_in(dir) {
        SaltIdentity::Missing => false,
        SaltIdentity::Unreadable(why) => {
            c.error = Some(format!(
                "the salt {} exists but cannot be read ({why}) - whether it still names {} is unknown, so it is neither removed nor kept as another instance",
                salt.display(),
                instance_label(&txn.instance_id)
            ));
            return c;
        }
        SaltIdentity::Id(current) if current != txn.instance_id => {
            c.kept = Some(format!(
                "the salt names another instance ({current}) made after the deletion of {} began: kept",
                if txn.instance_id.is_empty() {
                    "this machine's data"
                } else {
                    txn.instance_id.as_str()
                }
            ));
            false
        }
        // the transaction's instance - or a salt that names none (empty, not UTF-8)
        SaltIdentity::Id(_) | SaltIdentity::Blank => true,
    };
    if delete_salt {
        if let Err(e) = remove(&salt) {
            c.error = Some(format!(
                "{}: {}",
                salt.display(),
                c3_core::one_line(&e.to_string())
            ));
            return c;
        }
        c.removed.push("salt".to_string());
    }
    if own_record {
        match fs::remove_file(dir.join(FORGET_PENDING)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                c.error = Some(format!(
                    "the deletion record {} could not be removed ({})",
                    dir.join(FORGET_PENDING).display(),
                    c3_core::one_line(&e.to_string())
                ));
            }
        }
    }
    c
}

/// `^[A-Za-z0-9._-]{1,128}$`.
pub(crate) fn is_public_ref(r: &str) -> bool {
    !r.is_empty()
        && r.len() <= 128
        && r.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The intake's DELETE of an instance: `Ok(())` when it confirmed - a whole 2xx answer of its own, no
/// redirect, that says `ok: true` (F41-3, F41-4) -, else why not (`HTTP 404: unknown public_ref`, the
/// transport error).
fn delete_instance(
    base: &str,
    instance_id: &str,
    public_ref: &str,
) -> std::result::Result<(), String> {
    let url = format!(
        "{}/v2/instances/{instance_id}?public_ref={public_ref}",
        base.trim_end_matches('/')
    );
    let agent = ureq::AgentBuilder::new()
        .timeout(REQUEST_TIMEOUT)
        .redirects(0)
        .build();
    match agent.request("DELETE", &url).call() {
        Ok(resp) | Err(ureq::Error::Status(_, resp)) => {
            let code = resp.status();
            let said = whole_body(resp)
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .unwrap_or_default();
            let yes = (200..300).contains(&code);
            if yes && said.get("ok") == Some(&Value::Bool(true)) {
                return Ok(());
            }
            let why = said.get("error").and_then(|e| e.as_str()).unwrap_or("");
            Err(match why {
                "" if yes => format!("HTTP {code} that does not say so"),
                "" => format!("HTTP {code}"),
                w => format!("HTTP {code}: {}", c3_core::one_line(w)),
            })
        }
        Err(e) => Err(format!(
            "the intake could not be reached: {}",
            c3_core::one_line(&e.to_string())
        )),
    }
}

/// Forget with the default hub and directory ([`forget_at`]).
pub fn forget(req: &ForgetRequest, confirm: impl Fn(&str) -> bool) -> ForgetOutcome {
    forget_at(&crate::telemetry::hub(), &telemetry_dir(), req, confirm)
}

/// `Invoke-TelemetryForget` with C3's deletion transaction (F02-3, F09-2, F09-3): with a public
/// reference the intake is asked FIRST to delete every event and complaint of this instance; a
/// DELETE the intake does not confirm deletes NOTHING here (the salt, the spool, the references
/// stay) and leaves the transaction `pending` - the instance id and the reference a retry needs -
/// in `forget-pending.json`, which freezes telemetry (nothing spooled or sent) until a retry is
/// confirmed. `local` removes the local files only after a confirmed DELETE (or, without a
/// reference, after the user confirmed a local-only deletion through `confirm`). A transaction
/// whose cleanup did not finish is finished first. `hub`: the resolved intake.
///
/// Every forget holds the sender lock and the spool lock from its first write of the transaction
/// to its last (F09-2): the record is written BEFORE the DELETE, so a sender never passes its check
/// while a deletion is under way and a crash during the DELETE leaves a pending deletion (F09-3).
pub fn forget_at(
    hub: &crate::telemetry::Hub,
    dir: &Path,
    req: &ForgetRequest,
    confirm: impl Fn(&str) -> bool,
) -> ForgetOutcome {
    forget_with(hub, dir, req, confirm, &|p| fs::remove_file(p))
}

/// [`forget_at`] with an injected file removal (tests interrupt the local cleanup with it).
#[doc(hidden)]
pub fn forget_with(
    hub: &crate::telemetry::Hub,
    dir: &Path,
    req: &ForgetRequest,
    confirm: impl Fn(&str) -> bool,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> ForgetOutcome {
    forget_inner(hub, dir, req, confirm, remove)
}

/// Finish the local cleanup of `earlier`, the deletion the user was asked about, and nothing else: when
/// it is done by now, or another one stands there, nothing is removed and the exit is nonzero.
pub fn finish_forget(dir: &Path, earlier: &PendingDeletion) -> ForgetOutcome {
    let remove = |p: &Path| fs::remove_file(p);
    forget_approved(
        &crate::telemetry::hub(),
        dir,
        &Approved::Finish(earlier.clone()),
        &remove,
    )
}

/// What the user approved for the telemetry deletion (R43): read before the question (or, for
/// `c3 telemetry --forget`, before the locks), it travels to the locked part that acts on it - in
/// `c3 forget-me` across C4. Under the locks it is done exactly, or refused with none of its own
/// files changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Approved {
    /// Ask the intake to delete `instance` with `reference`; `since`: the pending deletion that stood
    /// when it was approved (`None`: none stood); `local`: then remove the local files.
    Remote {
        instance: String,
        reference: String,
        since: Option<String>,
        local: bool,
    },
    /// Remove the local files of `instance` alone - the intake is asked nothing; `since`: the
    /// pending deletion that stood (its record is kept).
    LocalOnly {
        instance: String,
        since: Option<String>,
    },
    /// Finish the local cleanup of this recorded deletion.
    Finish(PendingDeletion),
}

impl Approved {
    /// The instance it is about (empty: none - no salt).
    pub fn instance(&self) -> &str {
        match self {
            Approved::Remote { instance, .. } | Approved::LocalOnly { instance, .. } => instance,
            Approved::Finish(p) => &p.instance_id,
        }
    }
}

/// The deletion record of `dir`, three-valued (R44): `Ok(None)` when there is none, `Err` with a line's
/// words when one is there that cannot be read or parsed - never taken for absent.
pub fn deletion_record(dir: &Path) -> std::result::Result<Option<PendingDeletion>, String> {
    read_record(dir).map_err(|e| match e.kind() {
        // read, and no record (F25-5): no later run reads it either - only a hand repairs it
        ErrorKind::InvalidData => format!(
            "the deletion record {} cannot be read as one ({}); it stays until it is repaired or removed by hand",
            dir.join(FORGET_PENDING).display(),
            c3_core::one_line(&e.to_string())
        ),
        _ => format!(
            "the deletion record {} cannot be read ({})",
            dir.join(FORGET_PENDING).display(),
            c3_core::one_line(&e.to_string())
        ),
    })
}

/// The instance the salt names, for an approval: empty without one; `Err` for a salt that cannot be
/// read (F19-2: an unknown instance is not "none").
fn salt_instance(dir: &Path) -> std::result::Result<String, String> {
    match salt_identity_in(dir) {
        SaltIdentity::Id(id) => Ok(id),
        SaltIdentity::Missing | SaltIdentity::Blank => Ok(String::new()),
        SaltIdentity::Unreadable(why) => Err(format!(
            "the salt {} exists but cannot be read ({why}): the instance to delete cannot be named; try again when it can be read",
            dir.join("salt").display()
        )),
    }
}

/// What `c3 forget-me` asks the user to approve, read before its question (R43, R44): a recorded
/// deletion whose cleanup is due is finished - unless `typed`, a reference the user typed, meets a
/// local-only one: then the intake is asked first (the operator's decision); else the intake is asked
/// with `typed`, the pending deletion's reference or the newest stored one, then the local files go;
/// else with `local` the local files alone go. `Ok(None)`: nothing of the events and complaints.
/// `Err`: the record, a stored reference or the salt cannot be read, so nothing can be approved.
pub fn approve(
    dir: &Path,
    typed: Option<&str>,
    local: bool,
) -> std::result::Result<Option<Approved>, String> {
    let record = deletion_record(dir)?;
    if let Some(p) = record.as_ref().filter(|r| r.cleanup_due()) {
        // the operator's decision (F02-10): a local-only cleanup that did not finish meets a
        // reference - typed, or stored here (F25-2) - so the intake is asked first; the cleanup
        // would remove the stored one
        let reference = match typed {
            Some(r) => Some(r.to_string()),
            None if p.public_ref.is_empty() => stored_reference(dir).map_err(|e| {
                format!(
                    "a stored reference cannot be read ({})",
                    c3_core::one_line(&e.to_string())
                )
            })?,
            None => None,
        };
        return Ok(Some(match reference {
            Some(r) if p.public_ref.is_empty() => Approved::Remote {
                instance: p.instance_id.clone(),
                reference: r,
                since: Some(p.since.clone()),
                local: true,
            },
            _ => Approved::Finish(p.clone()),
        }));
    }
    let reference = match typed {
        Some(r) => Some(r.to_string()),
        None => stored_reference(dir).map_err(|e| {
            format!(
                "a stored reference cannot be read ({})",
                c3_core::one_line(&e.to_string())
            )
        })?,
    };
    if reference.is_none() && !local {
        return Ok(None);
    }
    let instance = match &record {
        Some(r) => r.instance_id.clone(),
        None => salt_instance(dir)?,
    };
    let since = record.map(|r| r.since);
    Ok(Some(match reference {
        Some(r) => Approved::Remote {
            instance,
            reference: r,
            since,
            local: true,
        },
        None => Approved::LocalOnly { instance, since },
    }))
}

/// Do what was approved ([`approve`]) under the deletion's locks, exactly, or refuse it with none of
/// its own files changed (R43). `remove` removes one file (tests inject a failure).
pub fn forget_approved(
    hub: &crate::telemetry::Hub,
    dir: &Path,
    approved: &Approved,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> ForgetOutcome {
    const P: &str = "codex-telemetry";
    let mut out = ForgetOutcome::default();
    match approved {
        Approved::Remote { reference, .. } => {
            let nothing = "no deletion of events or complaints was asked for";
            if !is_public_ref(reference) {
                out.exit = 1;
                out.lines.push(format!("{P}: -PublicRef '{reference}' is not a public_ref (letters, digits, dot, dash, underscore); {nothing}."));
                return out;
            }
            if !hub.error.is_empty() {
                out.exit = 1;
                out.lines.push(format!("{P}: {}; {nothing}.", hub.error));
                return out;
            }
        }
        Approved::LocalOnly { instance, .. } => out.lines.push(local_only_words(instance)),
        Approved::Finish(_) => {}
    }
    forget_locked(hub, dir, approved, remove, out)
}

/// The line of a local-only deletion (F44-4; R46: it says what this command asks, nothing of what the
/// intake holds).
fn local_only_words(instance: &str) -> String {
    format!(
        "codex-telemetry: -Local removes the LOCAL data only and asks the intake nothing{}; to ask the intake to delete what this machine sent, run -Forget -PublicRef <ref> BEFORE -Local (c3 telemetry --forget --public-ref <ref>) - the instance id dies with the salt.",
        if instance.is_empty() {
            String::new()
        } else {
            format!(" (instance {instance})")
        }
    )
}

/// `c3 telemetry --forget`: what its request approves, read without the locks (R43) - the record's
/// cleanup, unless a typed reference meets a local-only one (the operator's decision: the intake is
/// asked first); the reference typed or the pending deletion's; else, with `-Local`, the local files
/// alone after the question.
fn forget_inner(
    hub: &crate::telemetry::Hub,
    dir: &Path,
    req: &ForgetRequest,
    confirm: impl Fn(&str) -> bool,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) -> ForgetOutcome {
    const P: &str = "codex-telemetry";
    let mut out = ForgetOutcome::default();
    let nothing = if req.local {
        "no deletion of events or complaints was asked for and none of their files removed"
    } else {
        "no deletion of events or complaints was asked for"
    };
    let refused = |mut out: ForgetOutcome, line: String| {
        out.exit = 1;
        out.lines.push(line);
        out
    };
    // R44: one three-valued read; a record that cannot be read refuses the deletion
    let seen = match deletion_record(dir) {
        Ok(r) => r,
        Err(why) => {
            return refused(
                out,
                format!("{P}: {why}: {nothing}; nothing was written over it."),
            )
        }
    };
    let explicit = req.public_ref.as_deref().map(|r| r.trim().to_string());
    let approved = match seen.as_ref().filter(|p| p.cleanup_due()) {
        // the operator's decision (F02-10): a reference typed for an interrupted local-only cleanup
        Some(p) if p.public_ref.is_empty() && explicit.is_some() => Approved::Remote {
            instance: p.instance_id.clone(),
            reference: explicit.clone().unwrap_or_default(),
            since: Some(p.since.clone()),
            local: req.local,
        },
        Some(p) => Approved::Finish(p.clone()),
        None => {
            let pending_ref = seen
                .as_ref()
                .filter(|p| p.phase == PHASE_PENDING && is_public_ref(&p.public_ref))
                .map(|p| p.public_ref.clone());
            let reference = explicit.clone().or(pending_ref);
            if reference.is_none() && !req.local {
                return refused(out, format!("{P}: -Forget needs -PublicRef <ref> (delete the data of this instance at the intake), -Local (remove the local spool and the salt), or both."));
            }
            let instance = match &seen {
                Some(p) => p.instance_id.clone(),
                None => match salt_instance(dir) {
                    Ok(id) => id,
                    Err(why) => return refused(out, format!("{P}: {nothing} - {why}.")),
                },
            };
            let since = seen.as_ref().map(|p| p.since.clone());
            match reference {
                Some(reference) => Approved::Remote {
                    instance,
                    reference,
                    since,
                    local: req.local,
                },
                None => Approved::LocalOnly { instance, since },
            }
        }
    };
    match &approved {
        Approved::Remote { reference, .. } => {
            if !is_public_ref(reference) {
                return refused(out, format!("{P}: -PublicRef '{reference}' is not a public_ref (letters, digits, dot, dash, underscore); {nothing}."));
            }
            if !hub.error.is_empty() {
                return refused(out, format!("{P}: {}; {nothing}.", hub.error));
            }
        }
        Approved::LocalOnly { instance, .. } => {
            // (F44-4) -Local alone: said, then confirmed
            out.lines.push(local_only_words(instance));
            if !req.yes && !confirm("remove locally? [y/N] ") {
                return refused(
                    out,
                    format!("{P}: nothing removed (no confirmation; -Yes removes without asking)."),
                );
            }
        }
        Approved::Finish(_) => {}
    }
    forget_locked(hub, dir, &approved, remove, out)
}

/// The locked part of a forget: the sender lock and the spool lock for all of it (F09-2), the record
/// read again under them, and what was approved done exactly - or refused, nonzero, with none of
/// its own files (record, salt, spool, references) changed (R43).
fn forget_locked(
    hub: &crate::telemetry::Hub,
    dir: &Path,
    approved: &Approved,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
    mut out: ForgetOutcome,
) -> ForgetOutcome {
    const P: &str = "codex-telemetry";
    let local = !matches!(approved, Approved::Remote { local: false, .. });
    let nothing = if local {
        "no deletion of events or complaints was asked for and none of their files removed"
    } else {
        "no deletion of events or complaints was asked for"
    };
    out.confirmed = true;
    // (F09-2) the sender lock and the spool lock for the whole forget: no sender passes its
    // deletion check and no producer appends while the transaction is written, the intake asked
    // and the local files removed
    let Ok(Some(_sender)) = lock_within(&dir.join(FLUSH_LOCK), Duration::from_secs(10)) else {
        out.exit = 1;
        out.lines.push(format!(
            "{P}: {nothing} - another flush is running (its lock is held); try again when it is done."
        ));
        return out;
    };
    let Ok(Some(_spool)) = lock_within(&dir.join(SPOOL_LOCK), Duration::from_secs(5)) else {
        out.exit = 1;
        out.lines.push(format!(
            "{P}: {nothing} - the spool lock stayed busy for 5 s; try again."
        ));
        return out;
    };
    // the transaction as it is NOW (R44: a record that cannot be read refuses it)
    let current = match deletion_record(dir) {
        Ok(current) => current,
        Err(why) => {
            out.exit = 1;
            out.lines.push(format!(
                "{P}: {why}: {nothing}; nothing was written over it."
            ));
            return out;
        }
    };
    let refuse = |mut out: ForgetOutcome, why: String| {
        out.exit = 1;
        out.lines.push(format!("{P}: {nothing} - {why}."));
        out
    };
    let changed = || match &current {
        Some(_) => format!(
            "another deletion stands there now and was not touched: {}",
            retry_words(dir)
        ),
        None => "the deletion it was approved for is no longer on record here".to_string(),
    };
    // (wave 3b, E3) a forget that may delete local data holds the forgetting marker `{pid,
    // start_time, start_ticks, since}` from here to its end (dropped - removed - on every path): a
    // producer that meets it while its owner lives drops its event at once; one a killed forget
    // left (its owner gone) is removed by the next producer or sender
    let _marker = if local || current.as_ref().is_some_and(|t| t.cleanup_due()) {
        let marker = notspooled::local_paths(dir).marker;
        match ForgettingMarker::write(&marker) {
            Ok(m) => Some(m),
            Err(e) => {
                out.exit = 1;
                out.lines.push(format!(
                    "{P}: {nothing} - the marker {} could not be written ({}).",
                    marker.display(),
                    c3_core::one_line(&e.to_string())
                ));
                return out;
            }
        }
    } else {
        None
    };
    let (instance, reference, since, local) = match approved {
        Approved::Finish(earlier) => {
            return match &current {
                Some(txn)
                    if txn.cleanup_due()
                        && txn.instance_id == earlier.instance_id
                        && txn.since == earlier.since =>
                {
                    // (F09-3) a confirmed deletion whose local cleanup did not finish: only that
                    // is left
                    out.instance_id = txn.instance_id.clone();
                    out.public_ref = Some(txn.public_ref.clone()).filter(|r| !r.is_empty());
                    out.lines.push(format!(
                        "{P}: finishing the local deletion of {} ({}) - nothing more is asked of the intake.",
                        instance_label(&txn.instance_id),
                        if txn.public_ref.is_empty() {
                            "a local-only deletion that did not finish".to_string()
                        } else {
                            format!("the intake confirmed its deletion; the local cleanup did not finish (phase {})", txn.phase)
                        }
                    ));
                    finish_cleanup(&mut out, dir, txn, true, remove);
                    out
                }
                None => {
                    out.exit = 1;
                    out.lines.push(format!(
                        "{P}: the local deletion of {} is no longer on record here, so this run finished nothing of it.",
                        instance_label(&earlier.instance_id)
                    ));
                    out
                }
                Some(_) => refuse(out, changed()),
            };
        }
        Approved::LocalOnly { instance, since } => {
            out.instance_id = instance.clone();
            match (&current, since) {
                (None, None) => {
                    if let Err(why) = salt_names(dir, instance) {
                        return refuse(out, why);
                    }
                    // (F14-1) the local-only transaction is RECORDED, `cleaning`, before the
                    // first removal: an interruption leaves the record that blocks spooling and
                    // sending and that the next flush or forget resumes with this identity
                    let txn = PendingDeletion {
                        instance_id: instance.clone(),
                        public_ref: String::new(),
                        since: now_rfc3339(),
                        attempts: 0,
                        last_error: String::new(),
                        phase: PHASE_CLEANING.to_string(),
                    };
                    if let Err(e) = write_transaction(dir, &txn) {
                        out.exit = 1;
                        out.lines.push(format!(
                            "{P}: {nothing} - the local deletion could not be recorded before its cleanup ({e})."
                        ));
                        return out;
                    }
                    finish_cleanup(&mut out, dir, &txn, true, remove);
                }
                (Some(p), Some(s))
                    if p.since == *s && p.instance_id == *instance && !p.cleanup_due() =>
                {
                    // -Local alone: a pending deletion keeps its record (the retry's identity)
                    finish_cleanup(&mut out, dir, p, false, remove);
                    if dir.join(FORGET_PENDING).exists() {
                        out.pending = true;
                        out.lines.push(format!("{P}: the pending deletion of instance {} at the intake is kept ({}): {}; until the intake confirms, nothing is spooled or sent.", p.instance_id, dir.join(FORGET_PENDING).display(), retry_words(dir)));
                    }
                }
                _ => return refuse(out, changed()),
            }
            return out;
        }
        Approved::Remote {
            instance,
            reference,
            since,
            local,
        } => (instance, reference, since, *local),
    };
    out.instance_id = instance.clone();
    out.public_ref = Some(reference.clone());
    // the transaction BEFORE the remote call (F09-3): a process that dies during or after the
    // DELETE leaves a pending deletion that blocks spooling and sending until a retry is confirmed
    if instance.is_empty() {
        // no instance to name in a DELETE: what was read under the locks is said, nothing of the intake
        out.exit = 1;
        let why = match (&current, salt_identity_in(dir)) {
            (Some(_), _) => format!(
                "the instance to delete cannot be named: the deletion record {} names none",
                dir.join(FORGET_PENDING).display()
            ),
            (None, SaltIdentity::Missing) => format!(
                "this machine has no instance id (no salt {})",
                dir.join("salt").display()
            ),
            (None, _) => format!(
                "the instance to delete cannot be named: the salt {} names none",
                dir.join("salt").display()
            ),
        };
        out.lines.push(format!(
            "{P}: {why}, so no DELETE was sent; {nothing}{}.",
            if local {
                " (-Forget -Local alone removes the local files)"
            } else {
                ""
            }
        ));
        return out;
    }
    let (mut txn, cleanup_after) = match (&current, since) {
        (None, None) => {
            if let Err(why) = salt_names(dir, instance) {
                return refuse(out, why);
            }
            let txn = PendingDeletion {
                instance_id: instance.clone(),
                public_ref: reference.clone(),
                since: now_rfc3339(),
                attempts: 1,
                last_error: String::new(),
                phase: PHASE_PENDING.to_string(),
            };
            (txn, local)
        }
        (Some(p), Some(s))
            if p.phase == PHASE_PENDING && p.since == *s && p.instance_id == *instance =>
        {
            let txn = PendingDeletion {
                public_ref: reference.clone(),
                attempts: p.attempts + 1,
                phase: PHASE_PENDING.to_string(),
                ..p.clone()
            };
            (txn, local)
        }
        // the operator's decision (F02-10): an interrupted local-only cleanup of the approved
        // instance - the intake is asked first; until it confirms, the record is the pending
        // deletion, and its cleanup is finished once it did
        (Some(p), _)
            if p.phase == PHASE_CLEANING
                && p.public_ref.is_empty()
                && p.instance_id == *instance
                && since.as_ref().is_none_or(|s| *s == p.since) =>
        {
            out.lines.push(format!(
                "{P}: an interrupted local-only deletion of {} is on record: the intake is asked first, and its cleanup is finished once the intake confirmed.",
                instance_label(instance)
            ));
            let txn = PendingDeletion {
                public_ref: reference.clone(),
                attempts: p.attempts + 1,
                phase: PHASE_PENDING.to_string(),
                ..p.clone()
            };
            (txn, true)
        }
        _ => return refuse(out, changed()),
    };
    if let Err(e) = write_transaction(dir, &txn) {
        out.exit = 1;
        out.lines.push(format!(
            "{P}: {nothing} - the deletion could not be recorded before asking the intake ({e})."
        ));
        return out;
    }
    let r = reference;
    out.pending = true;
    out.server_requested = true;
    out.lines.push(format!(
        "{P}: DELETE {}/v2/instances/{instance}?public_ref={r}",
        hub.base
    ));
    match delete_instance(&hub.base, instance, r) {
        Ok(()) => {
            out.server_deleted = true;
            out.lines.push(format!(
                "{P}: the intake deleted the data of instance {instance}."
            ));
        }
        Err(why) => {
            // NOT deleted: the identity and the proof are kept for the retry
            txn.last_error = why.clone();
            let recorded = write_transaction(dir, &txn);
            let kept = match &recorded {
                Ok(()) => format!(
                    "the pending deletion is recorded in {} - c3 forget-me (or this command) retries it with the same instance id and reference; until the intake confirms, nothing is spooled or sent",
                    dir.join(FORGET_PENDING).display()
                ),
                Err(e) => format!("the pending deletion is recorded in {} (its last error could not be added: {e}) - c3 forget-me retries it; until the intake confirms, nothing is spooled or sent", dir.join(FORGET_PENDING).display()),
            };
            out.exit = 3;
            if cleanup_after {
                out.lines.push(format!("{P}: the intake did not confirm the deletion ({why}), so whether the events and complaints there are deleted is not known; this run removed nothing here; {kept}."));
            } else {
                out.lines.push(format!("{P}: the intake did not confirm the deletion ({why}), so whether anything is deleted there is not known - try again later (with the right -PublicRef); {kept}."));
            }
            return out;
        }
    }
    if !cleanup_after {
        // the intake's part was all that was asked: the transaction is complete
        match fs::remove_file(dir.join(FORGET_PENDING)) {
            Ok(()) => out.pending = false,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => out.pending = false,
            Err(e) => {
                out.exit = 1;
                out.lines.push(format!(
                    "{P}: the deletion record {} could not be removed ({}): nothing is spooled or sent until it is - run this command again.",
                    dir.join(FORGET_PENDING).display(),
                    c3_core::one_line(&e.to_string())
                ));
                return out;
            }
        }
        out.exit = 0;
        return out;
    }
    // confirmed: recorded so, then the local cleanup under the same locks
    txn.phase = PHASE_CONFIRMED.to_string();
    if let Err(e) = write_transaction(dir, &txn) {
        out.exit = 1;
        out.lines.push(format!("{P}: the confirmation could not be recorded ({e}); nothing local was removed - the pending deletion blocks spooling and sending; run this command again."));
        return out;
    }
    finish_cleanup(&mut out, dir, &txn, true, remove);
    out
}

/// Whether the salt, read under the locks, names the approved `instance` (empty: no salt, or one
/// that names none); else why not (R43: another instance is refused).
fn salt_names(dir: &Path, instance: &str) -> std::result::Result<(), String> {
    match (salt_instance(dir)?, instance) {
        (id, approved) if id == approved => Ok(()),
        (id, "") => Err(format!(
            "the salt names instance {id}, and the deletion was approved for none"
        )),
        (id, approved) if id.is_empty() => Err(format!(
            "the salt of instance {approved}, which the deletion was approved for, is gone"
        )),
        (id, approved) => Err(format!(
            "the salt names instance {id}, not instance {approved}, which the deletion was approved for"
        )),
    }
}

/// Run [`run_local_cleanup`] for a forget and report it in `out` (exit 0 when it finished, else 1
/// with where it stopped and how it resumes).
fn finish_cleanup(
    out: &mut ForgetOutcome,
    dir: &Path,
    txn: &PendingDeletion,
    own_record: bool,
    remove: &dyn Fn(&Path) -> std::io::Result<()>,
) {
    const P: &str = "codex-telemetry";
    let c = run_local_cleanup(dir, txn, own_record, remove);
    out.removed = c.removed.clone();
    out.pending = dir.join(FORGET_PENDING).exists();
    if let Some(e) = &c.error {
        out.exit = 1;
        let so_far = if c.removed.is_empty() {
            String::new()
        } else {
            format!("; removed so far: {}", c.removed.join(", "))
        };
        // (F14-1) the record is said only when it is there (in any form it blocks spooling and
        // sending); a cleanup that kept none says so
        if own_record && dir.join(FORGET_PENDING).exists() {
            out.lines.push(format!(
                "{P}: the local deletion did not finish ({e}){so_far}; the deletion record {} {} - nothing is spooled or sent until the next flush or c3 forget-me finishes it.",
                dir.join(FORGET_PENDING).display(),
                if txn.instance_id.is_empty() {
                    "stays (begun without a salt, it names no instance)".to_string()
                } else {
                    format!("keeps instance {}", txn.instance_id)
                }
            ));
        } else if own_record {
            out.lines.push(format!(
                "{P}: the local deletion did not finish ({e}){so_far}; no deletion record is kept ({} is gone), so nothing blocks spooling and sending - run c3 forget-me --local again to finish it.",
                dir.join(FORGET_PENDING).display()
            ));
        } else {
            out.lines.push(format!(
                "{P}: the local deletion did not finish ({e}){so_far}; run it again to finish it."
            ));
        }
        return;
    }
    out.exit = 0;
    out.lines.push(format!(
        "{P}: removed locally - {}; the next event makes a new instance id.",
        if c.removed.is_empty() {
            "nothing (there was no spool and no salt)".to_string()
        } else {
            c.removed.join(", ")
        }
    ));
    if let Some(k) = &c.kept {
        out.lines.push(format!("{P}: {k}."));
    }
}

/// `instance <id>`, or `this machine's data` for a deletion begun without an instance id (no salt).
fn instance_label(instance_id: &str) -> String {
    if instance_id.is_empty() {
        "this machine's data".to_string()
    } else {
        format!("instance {instance_id}")
    }
}

/// Append a received public reference to `refs.ndjson`.
fn store_ref(dir: &Path, reference: &str) -> Result<()> {
    fs::create_dir_all(dir)?;
    let line = json!({ "public_ref": reference, "when": now_rfc3339() }).to_string();
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(refs_path(dir))?;
    writeln!(f, "{line}")?;
    Ok(())
}

/// The reference a deletion is asked with when none is typed: the one of a pending deletion, else the
/// newest stored one. An error for a file that cannot be read now and may hold it: that is not "none".
pub fn stored_reference(dir: &Path) -> std::io::Result<Option<String>> {
    let named = |file: &str, e: std::io::Error| {
        let why = c3_core::one_line(&e.to_string());
        std::io::Error::new(e.kind(), format!("{}: {why}", dir.join(file).display()))
    };
    // R44: a record that cannot be read or parsed may hold it - never "none"
    match read_record(dir) {
        Ok(Some(p)) if is_public_ref(&p.public_ref) => return Ok(Some(p.public_ref)),
        Err(e) => return Err(named(FORGET_PENDING, e)),
        _ => {}
    }
    match fs::read(refs_path(dir)) {
        Ok(bytes) => Ok(newest_in(&String::from_utf8_lossy(&bytes))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(named("refs.ndjson", e)),
    }
}

/// The newest reference in the lines of the file; a line that holds something else is none.
fn newest_in(text: &str) -> Option<String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| {
            v.get("public_ref")
                .and_then(|r| r.as_str())
                .map(str::to_string)
        })
        .rfind(|r| is_public_ref(r))
}

fn refs_path(dir: &Path) -> PathBuf {
    dir.join("refs.ndjson")
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
