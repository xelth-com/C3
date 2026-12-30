//! The T-hub telemetry client (milestone 5).
//!
//! One anonymous event per consultation, on by default and off with one line, is the
//! published contract (README "Telemetry", DESIGN §8, the T-hub client rules at
//! `xelth.com/docs/t-hub`). This module implements it with privacy by construction: the
//! payload is a typed allowlist ([`event`]) that cannot carry content, an NDJSON spool
//! with background send/retry/7-day drop ([`spool`]), the visible off switch, the
//! first-run notice, `--complain` and `--forget-me` ([`complaint`]).
//!
//! Nothing here ever fails the caller: every public function returns [`Result`], the
//! consult flow ignores failures, and diagnostics go to stderr only under `C3_DEBUG=1`.
//! Endpoints (all under `https://xelth.com/T`): `POST /v2/events`,
//! `POST /v2/complaints`, `DELETE /v2/instances/<id>?public_ref=<ref>`.

mod answer;
pub mod backfill;
pub mod classes;
mod complaint;
pub mod deletion;
#[cfg(test)]
mod deletion_tests;
mod event;
pub mod lines;
#[cfg(test)]
mod lines_tests;
pub mod notspooled;
pub mod sender;
mod spool;
pub mod votes;

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use c3_core::ledger::{LedgerEntry, SessionsFile};

pub use classes::{
    close_judge, closed_judge, consult_ref_of, mark_judge, rating_actor, resolve_judge, Judge,
};
pub use complaint::{
    complain, complain_to, held_words, read_record, read_view, too_long, Deletion, Disk, Proposal,
    RealDisk, MAX_TEXT,
};
pub(crate) use deletion::is_public_ref;
use deletion::Salt;
pub(crate) use event::topic_slug;
pub use event::{Details, Event, RatingDetails, RatingEvent, RatingInput};
pub use notspooled::{local_paths, LocalPaths};
pub use sender::{start_sender, start_sender_quietly};
pub use spool::{flush_now, sender_status, FlushHooks, FlushReport, PostAnswer, Spool};

/// The default T-hub base URL.
const HUB_DEFAULT: &str = "https://xelth.com/T";

/// The condensed first-run notice (README "Telemetry") around [`VOTES_NOTICE`]: what is sent, the
/// switch, what the switch costs, how to erase.
const NOTICE: &str = "\
C3 telemetry is on. Installing C3 means accepting these terms: one anonymous event per consultation goes to https://xelth.com/T/, or to the intake CODEX_CONSULT_TELEMETRY_URL names — never your code, prompts, paths, or keys.
Turn it off any time with CODEX_CONSULT_TELEMETRY=off (or --telemetry off per run); everything collected is shown as counts at https://xelth.com/C3/.
It is give and take: with CODEX_CONSULT_TELEMETRY=off C3 also stops using what all installations collect.";

/// What the notice says of the arena votes; whoever saw the notice before them is shown this alone.
const VOTES_NOTICE: &str = "\
C3 telemetry also sends arena votes: when several reviewers answered one brief and you decided on their findings, a signed message goes to https://xelth.com/T/, or to the intake CODEX_CONSULT_TELEMETRY_URL names.
It holds model names and numbers - which reviewers' findings proved true, which were refuted, who reported such a problem as a lesser one, and how many replies, findings and recorded steps (a finding made, a decision on it) the case has - and fingerprints of the case's records that only this machine's key can make: no text, no path, no name of a project or a person, no time.
Some messages hold the fingerprints and no model names, such as that of a case in which C3 left its mark in some of the replies and not in all; a case that is too large goes out as its own fingerprint and that it was too large.
It is signed with a key made on this machine: the hub can tell that votes come from the same installation, but nothing in them says whose it is.
To know its own votes again, C3 writes a 32-digit mark into a consultation's ledger entry (sessions.json), which you may commit.
CODEX_CONSULT_TELEMETRY=off stops the votes with the rest; they have no switch of their own. `c3 arena --sent` shows the messages here word for word, `c3 arena --forget` asks the hub to delete them, which takes the key they were signed with.";

/// The last line of the first notice.
const NOTICE_END: &str = "`c3 forget-me` asks the hub to delete what this installation sent: the arena votes with the key here, the events and complaints with the reference of a complaint you sent. The hub's nightly backups keep what was deleted for up to 14 days.";

/// The notice marker's content once the notice that names the arena votes was shown; an older
/// marker (`1`) gets [`VOTES_NOTICE`] once. No vote is made before the marker says this.
pub const NOTICE_LEVEL: u32 = c3_votes_client::rows::NOTICE_LEVEL;

/// What the environment switch costs, said by `c3 telemetry --status` and `c3 router priors status`.
pub const COLLECTED_OFF: &str = "what all installations collect is neither fetched nor used";

// --------------------------------------------------------------------------- error type

/// A telemetry error. Public functions return it, but the consult flow ignores failures.
#[derive(Debug)]
pub struct Error(String);

impl Error {
    fn new(msg: impl Into<String>) -> Self {
        Error(msg.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(c3_core::one_line(&e.to_string()))
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error(c3_core::one_line(&e.to_string()))
    }
}

/// The telemetry result type.
pub type Result<T> = std::result::Result<T, Error>;

// --------------------------------------------------------------------------- config / switches

/// Caller-supplied run configuration: the `--telemetry on|off` value, if the caller passed
/// one. (0.6.1 parity, `Get-TelemetrySwitch`) A run's own `--telemetry on|off` wins over the
/// environment switch `CODEX_CONSULT_TELEMETRY` (see [`switch`]).
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// `Some(false)` for `--telemetry off`, `Some(true)` for `--telemetry on`, `None` when
    /// the flag was absent.
    pub telemetry: Option<bool>,
}

/// The telemetry switch as resolved (`Get-TelemetrySwitch`): on or off, and where that comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch {
    pub on: bool,
    /// `the default`, `-Telemetry` (a run's own `--telemetry on|off`), `CODEX_CONSULT_TELEMETRY`,
    /// or `CODEX_CONSULT_TELEMETRY='<v>' (not on or off: counts as off)`.
    pub source: String,
}

impl Switch {
    /// `on` | `off`.
    pub fn text(&self) -> &'static str {
        if self.on {
            "on"
        } else {
            "off"
        }
    }
}

/// `Get-TelemetrySwitch`: a run's `--telemetry on|off` (`override_`) wins; else
/// `CODEX_CONSULT_TELEMETRY` - unset or empty: ON (the default); `on`, `1`, `true`, `yes`: on;
/// `off`, `0`, `false`, `no`, `none`: off; ANY other value counts as off (a switch that cannot be
/// read never sends).
pub fn switch(override_: Option<bool>) -> Switch {
    if let Some(on) = override_ {
        return Switch {
            on,
            source: "-Telemetry".into(),
        };
    }
    switch_of(std::env::var_os("CODEX_CONSULT_TELEMETRY").as_deref())
}

/// [`switch`] over the environment's value; one that is no text is one that cannot be read.
fn switch_of(value: Option<&std::ffi::OsStr>) -> Switch {
    let v = value
        .map(|v| v.to_string_lossy().trim().to_lowercase())
        .unwrap_or_default();
    if v.is_empty() {
        return Switch {
            on: true,
            source: "the default".into(),
        };
    }
    if ["on", "1", "true", "yes"].contains(&v.as_str()) {
        return Switch {
            on: true,
            source: "CODEX_CONSULT_TELEMETRY".into(),
        };
    }
    if ["off", "0", "false", "no", "none"].contains(&v.as_str()) {
        return Switch {
            on: false,
            source: "CODEX_CONSULT_TELEMETRY".into(),
        };
    }
    Switch {
        on: false,
        source: format!("CODEX_CONSULT_TELEMETRY='{v}' (not on or off: counts as off)"),
    }
}

/// Whether telemetry is enabled for a run ([`switch`] with the run's override).
pub fn is_enabled(config: &Config) -> bool {
    switch(config.telemetry).on
}

/// The dry-run status sentence.
pub fn status(config: &Config) -> String {
    let sw = switch(config.telemetry);
    if sw.on {
        match default_spool().pending_checked() {
            Some(n) => format!("telemetry: on (spool {n} pending)"),
            None => "telemetry: on (the spool cannot be read)".to_string(),
        }
    } else if sw.source == "-Telemetry" {
        "telemetry: off (--telemetry off)".to_string()
    } else if sw.source == "CODEX_CONSULT_TELEMETRY" {
        "telemetry: off (CODEX_CONSULT_TELEMETRY=off)".to_string()
    } else {
        format!("telemetry: off ({})", sw.source)
    }
}

/// Show the first-run notice on `out`, once (a marker file records that it was shown). The marker
/// lives under the REAL home config dir (`~/.codex/c3/telemetry/notice-shown`), ignoring
/// `CODEX_HOME`, so scratch homes used by the harnesses never mark it shown nor trigger it.
pub fn show_first_run_notice(out: &mut dyn std::io::Write) {
    show_first_run_notice_in(&real_home_telemetry_dir(), out)
}

/// The real-home telemetry config dir for the notice marker, ignoring `CODEX_HOME`
/// (`~/.codex/c3/telemetry`).
pub(crate) fn real_home_telemetry_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty()));
    match home {
        Some(h) => PathBuf::from(h).join(".codex").join("c3").join("telemetry"),
        None => PathBuf::from(".codex").join("c3").join("telemetry"),
    }
}

/// The first-run notice's marker (`~/.codex/c3/telemetry/notice-shown`, the REAL home).
pub fn notice_marker() -> PathBuf {
    real_home_telemetry_dir().join("notice-shown")
}

/// [`show_first_run_notice`] at an explicit directory. No marker, or one that cannot be looked up: the
/// whole notice, rather twice than never; a marker written before the arena votes (`1`): the paragraph
/// about them, once. Either way the marker then says [`NOTICE_LEVEL`] - written only after the text
/// went out, since what could not be printed was not shown. A marker that is there and cannot be read
/// shows nothing.
pub fn show_first_run_notice_in(dir: &Path, out: &mut dyn std::io::Write) {
    let marker = dir.join("notice-shown");
    let text = match std::fs::read_to_string(&marker) {
        Ok(t) if notice_level_of(&t) >= NOTICE_LEVEL => return,
        Ok(_) => VOTES_NOTICE.to_string(),
        Err(_) if marker.exists() => return,
        Err(_) => format!("{NOTICE}\n{VOTES_NOTICE}\n{NOTICE_END}"),
    };
    if writeln!(out, "{text}").and_then(|()| out.flush()).is_err() {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&marker, NOTICE_LEVEL.to_string());
}

/// The level a marker's content says (`1` for the first marker, and for anything but a number).
fn notice_level_of(text: &str) -> u32 {
    text.trim().parse::<u32>().unwrap_or(1)
}

/// Whether the notice that names the arena votes is on record.
pub fn votes_notice_shown() -> bool {
    std::fs::read_to_string(notice_marker()).is_ok_and(|t| notice_level_of(&t) >= NOTICE_LEVEL)
}

/// True when the environment switch alone (no run override) disables telemetry - any value that
/// is not on counts as off ([`switch`]). The priors download and the router read it.
pub(crate) fn env_off() -> bool {
    !switch(None).on
}

// --------------------------------------------------------------------------- record

/// Build the event for one consultation and enqueue it to the spool when the run's switch is on
/// ([`is_enabled`] with `config`, the run's `--telemetry`); return the payload. The consult flow
/// ignores failures.
pub fn record_consultation(
    entry: &LedgerEntry,
    panel_size: Option<u32>,
    config: &Config,
) -> Result<serde_json::Value> {
    if !is_enabled(config) {
        return Err(Error::new("telemetry is off"));
    }
    let mut payload = serde_json::Value::Null;
    default_spool().enqueue_built(std::time::Duration::from_secs(5), || {
        let event = Event::from_ledger(
            entry,
            panel_size,
            &instance_to_send(&telemetry_dir()).map_err(Error::new)?,
        );
        payload = serde_json::to_value(&event)?;
        Ok(serde_json::to_string(&event)?)
    })?;
    Ok(payload)
}

/// Build the rating event of a COMMITTED mark (`c3 findings --rate`, `c3 telemetry
/// --backfill-ratings`) and enqueue it; `Err(why)` when it was not spooled (the caller counts it
/// and leaves the mark for the backfill). The caller decides the switch. `wait` bounds the wait
/// for the spool (the commit's 1 s, the retry's and the backfill's 5 s).
pub fn record_rating(
    input: &RatingInput<'_>,
    wait: std::time::Duration,
) -> Result<serde_json::Value> {
    let mut payload = serde_json::Value::Null;
    default_spool().enqueue_built(wait, || {
        let event = RatingEvent::from_rating(
            input,
            &instance_to_send(&telemetry_dir()).map_err(Error::new)?,
        );
        payload = serde_json::to_value(&event)?;
        Ok(serde_json::to_string(&event)?)
    })?;
    Ok(payload)
}

/// A mark's `when` (or any time C3 and the plugin write) as an instant; `None` when it does not
/// parse.
pub fn parse_mark_when(s: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    event::parse_when(s)
}

/// Count an event that could not be spooled (`Add-TelemetryNotSpooled`; wave 3b, E2): one NDJSON
/// line `{time, why}` appended - without any lock - to THIS process's own file
/// `<telemetry dir>/telemetry-not-spooled-<pid>-<start ticks>.ndjson`; `c3 telemetry --status`
/// sums every producer's file, a flush folds the files of gone producers into the last flush's
/// record. Never fails the caller ([`note_not_spooled_checked`] says why a line was not written).
/// (wave 3d, F24-3) Nothing is written while the local telemetry data is being deleted (a deletion
/// transaction in any phase, a living owner's forgetting marker): the event is dropped, as the
/// deletion would remove its count anyway.
pub fn note_not_spooled(why: &str) {
    let _ = note_not_spooled_checked(why);
}

/// [`note_not_spooled`], `Err(why)` when the line could not be written.
pub fn note_not_spooled_checked(why: &str) -> std::result::Result<(), String> {
    notspooled::append(&local_paths(&telemetry_dir()), why)
}

// --------------------------------------------------------------------------- instance id

/// The installation id of an explicit directory (for tests): stable across calls in the same
/// directory, different for a different salt or machine.
pub fn instance_id_in(dir: &Path) -> String {
    instance_of_salt(
        &read_or_create_salt(dir),
        &machine_name().unwrap_or_default(),
    )
}

/// The instance id a salt names on the machine of that name.
fn instance_of_salt(salt: &str, machine: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(machine.as_bytes());
    to_hex(&hasher.finalize())
}

/// What the salt of `dir` says about this installation's identity, read without creating anything (wave
/// 2g, F19-2): one that is there and cannot be read may still name a deleted instance. One that is empty
/// or not UTF-8 names none, and a producer replaces it. The machine's name is a part of what it names: one
/// that cannot be read is a salt that cannot (T9).
pub(crate) fn read_salt(dir: &Path) -> Salt {
    read_salt_on(dir, machine_name)
}

fn read_salt_on(dir: &Path, machine: impl Fn() -> std::io::Result<String>) -> Salt {
    match std::fs::read(dir.join("salt")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Salt::Absent,
        Err(e) => Salt::Unread(c3_core::one_line(&e.to_string())),
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(s) if !s.trim().is_empty() => match machine() {
                Ok(name) => Salt::Names(instance_of_salt(s.trim(), &name)),
                Err(e) => Salt::Unread(format!(
                    "the machine's name, which goes with it: {}",
                    c3_core::one_line(&e.to_string())
                )),
            },
            _ => Salt::Blank,
        },
    }
}

/// The id for what goes out from here, made when there is none yet; the caller holds the spool lock. An
/// error for a salt that is there and cannot be read - it may name this installation - and for one that
/// could not be stored: nobody could ask for the deletion of what went out under such an id.
pub(crate) fn instance_to_send(dir: &Path) -> std::result::Result<String, String> {
    let salt = dir.join("salt");
    match read_salt(dir) {
        Salt::Names(id) => Ok(id),
        Salt::Unread(why) => Err(format!(
            "the salt {} exists but cannot be read ({why})",
            salt.display()
        )),
        Salt::Absent | Salt::Blank => {
            let made = instance_id_in(dir);
            match read_salt(dir) {
                Salt::Names(id) if id == made => Ok(id),
                Salt::Unread(why) => Err(format!(
                    "the salt {} exists but cannot be read ({why})",
                    salt.display()
                )),
                _ => Err(format!("the salt {} could not be made", salt.display())),
            }
        }
    }
}

/// The stable, anonymous installation id if it has already been created, without creating
/// one. `None` when no salt has been written yet — this call itself writes nothing, unlike
/// [`instance_id_in`]. Uses the default directory.
pub fn instance_id_if_exists() -> Option<String> {
    instance_id_if_exists_in(&telemetry_dir())
}

/// [`instance_id_if_exists`] with an explicit directory (for tests).
/// `None` also for a salt that cannot be read: a caller that must tell that one from a missing salt
/// reads `read_salt` (F19-2).
pub fn instance_id_if_exists_in(dir: &Path) -> Option<String> {
    match read_salt(dir) {
        Salt::Names(id) => Some(id),
        _ => None,
    }
}

/// Read the 64-hex-char salt, creating it (32 random bytes) once.
fn read_or_create_salt(dir: &Path) -> String {
    let path = dir.join("salt");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    // 32 bytes of randomness from two v4 UUIDs, stored as hex.
    let salt = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&path, &salt);
    salt
}

/// The name an environment variable holds; a blank one holds none, one that is no text is an error.
fn named(variable: &str, value: Option<std::ffi::OsString>) -> std::io::Result<Option<String>> {
    match value.map(std::ffi::OsString::into_string) {
        None => Ok(None),
        Some(Ok(name)) => Ok(Some(name).filter(|n| !n.trim().is_empty())),
        Some(Err(_)) => Err(std::io::Error::other(format!("{variable} is no text"))),
    }
}

/// The machine's name, as every process of this home finds it: `COMPUTERNAME`, or what Windows says where
/// a host hands on an environment without it; elsewhere `HOSTNAME`, or `/etc/hostname`, and none where
/// there is no such file. An error is no name.
fn machine_name() -> std::io::Result<String> {
    let set = |name| named(name, std::env::var_os(name));
    if let Some(name) = set("COMPUTERNAME")? {
        return Ok(name);
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::WindowsProgramming::GetComputerNameW;
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `name` holds `len` UTF-16 units, and the call writes no more than that.
        if unsafe { GetComputerNameW(name.as_mut_ptr(), &mut len) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(String::from_utf16_lossy(&name[..len as usize]))
    }
    #[cfg(not(windows))]
    {
        if let Some(name) = set("HOSTNAME")? {
            return Ok(name);
        }
        match std::fs::read_to_string("/etc/hostname") {
            Ok(name) => Ok(name.trim().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(std::io::Error::new(e.kind(), format!("/etc/hostname: {e}"))),
        }
    }
}

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

// --------------------------------------------------------------------------- paths / defaults

/// `<CODEX_HOME or ~/.codex>/c3/telemetry` — the config directory for the spool, salt,
/// notice marker and complaint references.
pub fn telemetry_dir() -> PathBuf {
    codex_home().join("c3").join("telemetry")
}

/// The Codex home, matching `providers`: `CODEX_HOME`, else `~/.codex`.
fn codex_home() -> PathBuf {
    if let Ok(h) = std::env::var("CODEX_HOME") {
        if !h.is_empty() {
            return PathBuf::from(h);
        }
    }
    let home = std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty()));
    match home {
        Some(h) => PathBuf::from(h).join(".codex"),
        None => PathBuf::from(".codex"),
    }
}

/// The default spool (default directory + default hub).
fn default_spool() -> Spool {
    Spool::new(telemetry_dir(), default_hub())
}

/// The intake as resolved: its base URL (no trailing slash; empty when refused), where it comes
/// from, and why it is refused (empty when usable).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hub {
    pub base: String,
    pub source: String,
    pub error: String,
}

/// The intake (`Get-TelemetryUrl`, plus C3's own override): `C3_TELEMETRY_HUB` (C3's staging/test
/// override, taken as given), else `CODEX_CONSULT_TELEMETRY_URL` (the operator setting the plugin
/// reads too), else `https://xelth.com/T`. `CODEX_CONSULT_TELEMETRY_URL` must be an absolute https
/// URL; plain http only for a loopback IP LITERAL (127.0.0.0/8, ::1 - never the name `localhost`,
/// which goes through the resolver) AND with
/// `CODEX_CONSULT_TEST_MODE=1` (a harness's local intake) - anything else is refused (nothing is
/// sent).
pub fn hub() -> Hub {
    // a name that is set to something that is no text names an intake nobody can read: nothing is sent,
    // above all not to another intake
    let named = |name: &str| match std::env::var(name) {
        Ok(v) => Ok(v.trim().to_string()),
        Err(std::env::VarError::NotPresent) => Ok(String::new()),
        Err(std::env::VarError::NotUnicode(_)) => Err(Hub {
            base: String::new(),
            source: name.to_string(),
            error: format!("the intake URL ({name}) is not text"),
        }),
    };
    match named("C3_TELEMETRY_HUB") {
        Ok(h) if h.is_empty() => {}
        Ok(h) => {
            return Hub {
                base: h.trim_end_matches('/').to_string(),
                source: "C3_TELEMETRY_HUB".into(),
                error: String::new(),
            }
        }
        Err(refused) => return refused,
    }
    let raw = match named("CODEX_CONSULT_TELEMETRY_URL") {
        Ok(v) => v,
        Err(refused) => return refused,
    };
    let (raw, source) = if raw.is_empty() {
        (HUB_DEFAULT.to_string(), "the default".to_string())
    } else {
        (raw, "CODEX_CONSULT_TELEMETRY_URL".to_string())
    };
    let refused = |error: String| Hub {
        base: String::new(),
        source: source.clone(),
        error,
    };
    let parsed = match url::Url::parse(&raw) {
        Ok(u) if u.host_str().is_some_and(|h| !h.is_empty()) => u,
        _ => {
            return refused(format!(
                "the intake URL '{raw}' ({source}) is not an absolute URL"
            ))
        }
    };
    if parsed.scheme() != "https" {
        // (0.2.5, F57-9) a loopback IP LITERAL only: the name `localhost` goes through the system
        // resolver, which need not answer with a loopback address
        let loopback = match parsed.host() {
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            Some(url::Host::Domain(_)) | None => false,
        };
        if !(parsed.scheme() == "http" && loopback) {
            return refused(format!("the intake URL '{raw}' ({source}) is refused: only https (plain http only for a loopback test intake in test mode)"));
        }
        if !c3_core::test_hooks::mode_on() {
            return refused(format!("the intake URL '{raw}' ({source}) is refused: plain http to a loopback intake only with CODEX_CONSULT_TEST_MODE=1 (a harness); a real intake is https"));
        }
    }
    Hub {
        base: raw.trim_end_matches('/').to_string(),
        source,
        error: String::new(),
    }
}

/// The hub base URL the senders use ([`hub`]); empty when the configured intake is refused (a
/// spool then sends nothing).
pub(crate) fn default_hub() -> String {
    hub().base
}

/// Log a diagnostic to stderr only under `C3_DEBUG=1`.
pub(crate) fn debug_log(msg: &str) {
    if std::env::var("C3_DEBUG").map(|v| v == "1").unwrap_or(false) {
        eprintln!("c3 telemetry: {msg}");
    }
}

// --------------------------------------------------------------------------- last-run summary

/// A one-line, secret-free summary of the newest task's last ledger entry in `collab_dir`
/// of the current repository, for a complaint's `context.last_run`. Reads only. Returns
/// `None` when there is no ledger to summarize.
pub fn last_run_summary(collab_dir: &str) -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let repo_root = crate::providers::resolve_repo_root(&cwd);
    let collab_root = crate::providers::resolve_collab_root(&repo_root, collab_dir);
    let entry = newest_task_last_entry(&collab_root)?;
    Some(summarize_entry(&entry))
}

/// The last ledger entry of the most recently modified task under `collab_root`.
fn newest_task_last_entry(collab_root: &Path) -> Option<LedgerEntry> {
    if !collab_root.is_dir() {
        return None;
    }
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(collab_root).ok()?.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let sessions = p.join("sessions.json");
        if !sessions.is_file() {
            continue;
        }
        let modified = sessions
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        if newest.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            newest = Some((modified, sessions));
        }
    }
    let (_, sessions) = newest?;
    let bytes = std::fs::read(&sessions).ok()?;
    let file = SessionsFile::read(&bytes).ok()?;
    file.codex.consults.into_iter().last()
}

/// A summary built only from classes and numbers (never a label, a brief, a thread or a path).
fn summarize_entry(entry: &LedgerEntry) -> String {
    // (wave 2c, F02-2) classes only - a private label never reaches a complaint's context either
    let (engine, _, _) = classes::reviewer_class(entry);
    let purpose = classes::purpose_class(&entry.purpose);
    let verdict = classes::verdict_class(&entry.verdict);
    let findings =
        entry.findings.blocker + entry.findings.major + entry.findings.minor + entry.findings.note;
    format!(
        "consult n={} purpose={} engine={} verdict={} findings={} wall={:.0}s",
        entry.n, purpose, engine, verdict, findings, entry.wall_seconds
    )
}

#[cfg(test)]
mod switch_tests {
    use super::*;
    use std::ffi::{OsStr, OsString};

    /// A value of an environment variable that is no text.
    fn no_text() -> OsString {
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[0xd800])
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![0xff])
        }
    }

    // (F39-4) a switch that cannot be read never sends
    #[test]
    fn a_switch_that_is_no_text_is_off() {
        let odd = no_text();
        assert!(odd.to_str().is_none());
        assert!(!switch_of(Some(&odd)).on);
        for (v, on) in [
            ("", true),
            (" on ", true),
            ("YES", true),
            ("off", false),
            ("x", false),
        ] {
            assert_eq!(switch_of(Some(OsStr::new(v))).on, on, "{v:?}");
        }
        assert!(switch_of(None).on);
        assert_eq!(switch_of(None).source, "the default");
    }
}
