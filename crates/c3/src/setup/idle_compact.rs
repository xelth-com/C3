//! Claude Code's idle-compaction threshold (rulings I1-I10 in `.collab/idle-compact/rulings.md`).
//!
//! Claude Code compacts a conversation that sat idle until shortly before its prompt cache expires,
//! when the context holds at least `CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` tokens (200 000 without the
//! key). C3 makes sure the top-level `env` object of Claude Code's USER settings file
//! (`<CLAUDE_CONFIG_DIR or ~/.claude>/settings.json`, no other file) holds that key: `"100000"`, or
//! the number in [`SWITCH`]. It writes ONLY when the key is absent; a present key is never changed,
//! whatever its value.
//!
//! The edit is an insertion into the file's text ([`plan`], pure): every other byte stays. Before
//! anything is written the new text is parsed and must equal the old settings plus exactly this one
//! key, so a mistake of the small scanner ends in a refusal, never in a write. The write goes
//! through [`crate::contain`]: a temporary file in the same folder, the settings file read again and
//! compared with the bytes the edit was computed from, then the replacement ([`publish`]): a rename,
//! on Windows `ReplaceFileW`, because a rename there loses the file's own access list.
//!
//! Used by `c3 hook` at every host's session start ([`hook_lines`]), `c3 doctor` (one line of
//! information, never a finding) and `c3 doctor --fix`. The environment is a parameter everywhere:
//! only those two commands pass the real one.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::contain::{self, Exchanged, Publish, PublishError, PublishFailure, Root, Step};

/// The key C3 looks after in the `env` object.
pub const KEY: &str = "CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS";
/// C3's own switch: unset or empty (the default value), a number, `off` or `0`.
pub const SWITCH: &str = "C3_IDLE_COMPACT_MIN_TOKENS";
/// The value C3 writes when the switch names no other.
pub const DEFAULT_VALUE: Threshold = Threshold(100_000);
/// The numbers the switch may name. Claude Code itself raises a value below the first one.
pub const RANGE: std::ops::RangeInclusive<u64> = 100_000..=10_000_000;

const CONFIG_DIR_ENV: &str = "CLAUDE_CONFIG_DIR";
const FILE: &str = "settings.json";

/// The environment as the callers pass it in (a test never reads the real one).
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

// ------------------------------------------------------------------------------- the switch

/// A value C3 may write: a number in [`RANGE`]. Made only by [`Threshold::parse`] and
/// [`DEFAULT_VALUE`], and shown as decimal digits, so no other text can reach the settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threshold(u64);

impl Threshold {
    /// The number `text` spells in decimal digits, when it lies in [`RANGE`].
    pub fn parse(text: &str) -> Option<Threshold> {
        let n = text.parse::<u64>().ok()?;
        let digits = text.bytes().all(|b| b.is_ascii_digit());
        (digits && RANGE.contains(&n)).then_some(Threshold(n))
    }
}

impl std::fmt::Display for Threshold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// What [`SWITCH`] says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// Write this value when the key is absent.
    Write(Threshold),
    /// `off` or `0`: C3 does not write.
    Off,
    /// Any other value (kept as given): C3 does not write and says so.
    Unusable(String),
}

/// Read the switch (I7).
pub fn switch(get: Env<'_>) -> Switch {
    let raw = get(SWITCH).unwrap_or_default();
    let v = raw.trim();
    if v.is_empty() {
        return Switch::Write(DEFAULT_VALUE);
    }
    if v == "0" || v.eq_ignore_ascii_case("off") {
        return Switch::Off;
    }
    match Threshold::parse(v) {
        Some(t) => Switch::Write(t),
        None => Switch::Unusable(v.to_string()),
    }
}

// ------------------------------------------------------------------------------- the edit (pure)

/// What is to be done with a settings text.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// The key is absent: the whole new text, checked by [`verified`].
    Insert { new_text: String },
    /// The key is there, with this value (any JSON type). Nothing is to be done.
    Present { raw: Value },
    /// Nothing may be written: why (the words follow "it" = the file).
    Refuse { reason: String },
}

/// Decide what to do with the settings `text` (`None`: there is no file) so that its `env` object
/// holds [`KEY`] = `value`. Pure: no disk, no environment.
pub fn plan(text: Option<&str>, value: Threshold) -> Plan {
    let refuse = |reason: &str| Plan::Refuse {
        reason: reason.to_string(),
    };
    let value = value.to_string();
    let Some(text) = text else {
        let fresh = format!("{{\n  \"env\": {{\n    \"{KEY}\": \"{value}\"\n  }}\n}}\n");
        return verified(Some(fresh), &serde_json::json!({"env": {KEY: value}}));
    };
    let old = match parse(text) {
        Ok(v) => v,
        Err(e) => return refuse(&format!("C3's JSON reader does not accept it ({e})")),
    };
    let Some(top) = old.as_object() else {
        return refuse("its top level is not a JSON object");
    };
    match top.get("env") {
        None => {}
        Some(Value::Object(env)) => {
            if let Some(raw) = env.get(KEY) {
                return Plan::Present { raw: raw.clone() };
            }
        }
        Some(_) => return refuse("its \"env\" is not a JSON object"),
    }
    let new_text = insert(text, &value);
    let mut expected = old;
    expected["env"][KEY] = Value::String(value);
    verified(new_text, &expected)
}

/// The safety net (I5), the only way to a [`Plan::Insert`]: however `new_text` came about, it must
/// read as `expected`, the old settings plus the one key. A file that names "env" twice ends here
/// (JSON readers keep the last one).
fn verified(new_text: Option<String>, expected: &Value) -> Plan {
    match new_text {
        Some(new_text) if parse(&new_text).is_ok_and(|new| new == *expected) => {
            Plan::Insert { new_text }
        }
        _ => Plan::Refuse {
            reason: "C3 found no place where adding the key changes nothing else".to_string(),
        },
    }
}

/// `text` without its byte-order mark.
fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn parse(text: &str) -> serde_json::Result<Value> {
    serde_json::from_str(without_bom(text))
}

/// The settings `text` with the member inserted right after the `{` of its top-level `env` object,
/// or with a new `env` object right after the top-level `{`. `None` when the scanner is lost.
fn insert(text: &str, value: &str) -> Option<String> {
    let bom = text.len() - without_bom(text).len();
    let body = &text[bom..];
    let top = scan_top(body)?;
    let style = Style::of(body, &top);
    let (open, at) = match top.env {
        Some(at) if body.as_bytes().get(at) == Some(&b'{') => (at, Member::Key),
        Some(_) => return None,
        None => (top.open, Member::EnvObject),
    };
    let pos = open + 1;
    let inserted = style.insertion(body, open, at, value);
    Some(format!("{}{inserted}{}", &text[..bom + pos], &body[pos..]))
}

/// Where the parts of the top-level object lie (byte offsets into the text without its mark).
struct Top {
    /// The top-level `{`.
    open: usize,
    /// The first byte of the value of the first top-level `env` key.
    env: Option<usize>,
    /// Whether the first member has white space after its `:`; `None` without a member.
    spaced: Option<bool>,
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        i += 1;
    }
    i
}

/// The offset after the string that starts at `i` (its opening quote).
fn skip_string(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    let mut i = i + 1;
    loop {
        match b.get(i)? {
            b'"' => return Some(i + 1),
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
}

/// The offset after the value that starts at `i`.
fn skip_value(b: &[u8], mut i: usize) -> Option<usize> {
    let mut depth = 0usize;
    loop {
        match b.get(i)? {
            b'"' => i = skip_string(b, i)?,
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.checked_sub(1)?;
                i += 1;
            }
            // a number, true, false, null - or, inside an object or an array, anything between
            _ => {
                i += 1;
                while depth == 0
                    && !matches!(b.get(i)?, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
                {
                    i += 1;
                }
            }
        }
        if depth == 0 {
            return Some(i);
        }
    }
}

/// Walk the members of the top-level object of `body` (valid JSON, as [`plan`] has checked).
fn scan_top(body: &str) -> Option<Top> {
    let b = body.as_bytes();
    let open = skip_ws(b, 0);
    if b.get(open) != Some(&b'{') {
        return None;
    }
    let mut top = Top {
        open,
        env: None,
        spaced: None,
    };
    let mut i = skip_ws(b, open + 1);
    while b.get(i) != Some(&b'}') {
        let key_end = skip_string(b, i)?;
        // decoded, so an escaped spelling of the key is seen as the key it is
        let key: String = serde_json::from_str(&body[i..key_end]).ok()?;
        let colon = skip_ws(b, key_end);
        if b.get(colon) != Some(&b':') {
            return None;
        }
        let value = skip_ws(b, colon + 1);
        top.spaced.get_or_insert(value > colon + 1);
        if key == "env" && top.env.is_none() {
            top.env = Some(value);
        }
        i = skip_ws(b, skip_value(b, value)?);
        if b.get(i) == Some(&b',') {
            i = skip_ws(b, i + 1);
        }
    }
    Some(top)
}

/// What is inserted: the key into an existing `env` object, or a new `env` object with it.
#[derive(Clone, Copy)]
enum Member {
    Key,
    EnvObject,
}

/// How the file is laid out.
struct Style {
    /// Its first line ending; `None` when it holds none.
    newline: Option<&'static str>,
    /// One level of indentation.
    unit: String,
    colon: &'static str,
}

/// The indentation in the white space before a member: what follows the last line feed. `None` when
/// the member does not stand on a line of its own.
fn own_line_indent(ws: &str) -> Option<&str> {
    ws.rfind('\n').map(|p| &ws[p + 1..])
}

impl Style {
    fn of(body: &str, top: &Top) -> Style {
        let newline = body.find('\n').map(|p| {
            if body[..p].ends_with('\r') {
                "\r\n"
            } else {
                "\n"
            }
        });
        let start = top.open + 1;
        let first = skip_ws(body.as_bytes(), start);
        let unit = top
            .spaced
            .and_then(|_| own_line_indent(&body[start..first]))
            .filter(|i| !i.is_empty())
            .unwrap_or("  ");
        Style {
            newline,
            unit: unit.to_string(),
            colon: if top.spaced.unwrap_or(newline.is_some()) {
                ": "
            } else {
                ":"
            },
        }
    }

    /// The member's text; `lines`: the line ending and the indentation it stands at, `None` when
    /// everything goes on one line.
    fn member(&self, member: Member, value: &str, lines: Option<(&str, &str)>) -> String {
        let colon = self.colon;
        let key = format!("\"{KEY}\"{colon}\"{value}\"");
        match (member, lines) {
            (Member::Key, _) => key,
            (Member::EnvObject, None) => format!("\"env\"{colon}{{{key}}}"),
            (Member::EnvObject, Some((nl, indent))) => {
                format!(
                    "\"env\"{colon}{{{nl}{indent}{}{key}{nl}{indent}}}",
                    self.unit
                )
            }
        }
    }

    /// The bytes to insert right after the `{` at `open`.
    fn insertion(&self, body: &str, open: usize, member: Member, value: &str) -> String {
        let first = skip_ws(body.as_bytes(), open + 1);
        let ws = &body[open + 1..first];
        let empty = body.as_bytes().get(first) == Some(&b'}');
        // the indentation of the line the `{` stands on
        let line = &body[body[..open].rfind('\n').map_or(0, |p| p + 1)..];
        let base = &line[..skip_ws(line.as_bytes(), 0)];
        let deeper = format!("{base}{}", self.unit);
        match (self.newline, own_line_indent(ws)) {
            // the object has its members (or its `}`) on lines of their own
            (Some(nl), Some(indent)) => {
                let indent = if empty { deeper.as_str() } else { indent };
                let comma = if empty { "" } else { "," };
                let member = self.member(member, value, Some((nl, indent)));
                format!("{nl}{indent}{member}{comma}")
            }
            // `{}` in a file with lines: opened up
            (Some(nl), None) if empty && ws.is_empty() => {
                let member = self.member(member, value, Some((nl, &deeper)));
                format!("{nl}{deeper}{member}{nl}{base}")
            }
            // on one line
            _ => {
                let comma = match (empty, ws.is_empty() && self.colon == ": ") {
                    (true, _) => "",
                    (false, true) => ", ",
                    (false, false) => ",",
                };
                format!("{ws}{}{comma}", self.member(member, value, None))
            }
        }
    }
}

// ------------------------------------------------------------------------------- the file

/// What C3 found.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// No config dir: Claude Code is not set up here (or no home folder is known).
    NotSetUp,
    Present {
        raw: Value,
    },
    Absent,
    /// The file cannot be read or edited: why.
    Refused {
        reason: String,
    },
}

/// The state of the settings file, as `c3 doctor` reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The settings file; `None` when C3 does not know its folder.
    pub file: Option<PathBuf>,
    pub switch: Switch,
    pub state: State,
    /// The same file holds `"idleCompaction": false` (I10): the threshold has no effect then.
    pub idle_compaction_off: bool,
    /// Earlier writes of C3 left files in the folder that stop a write: which, and what it means (I4).
    pub leftover: Option<String>,
}

/// What [`fix`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub file: PathBuf,
    pub value: Threshold,
    /// Another program saved the file in the instant of the replacement: the line that says where its
    /// version is ([`kept_line`]). A line of its own, apart from [`Written::line`].
    pub notice: Option<String>,
}

/// An edit that was computed and not yet written.
struct Computed {
    dir: PathBuf,
    /// The bytes the edit was computed from; `None`: there was no file.
    basis: Option<Vec<u8>>,
    new_text: String,
    value: Threshold,
}

/// Claude Code's config dir (I1): `CLAUDE_CONFIG_DIR` when it is set, else `.claude` in the home
/// directory. `Ok(None)`: no home directory is known. `Err`: the variable is not an absolute path.
fn config_dir(get: Env<'_>) -> Result<Option<PathBuf>, String> {
    let dir = c3_core::host::absolute_dir_or_home(get, CONFIG_DIR_ENV, &[".claude"]);
    match get(CONFIG_DIR_ENV) {
        Some(v) if dir.is_none() && !v.trim().is_empty() => Err(format!(
            "{CONFIG_DIR_ENV}={v:?} is not an absolute path, so C3 does not know the folder"
        )),
        _ => Ok(dir),
    }
}

/// Why nothing may be written in the config dir `dir` (I4), as it is now: the settings file is a
/// link or read-only, an earlier write of C3 left something there ([`Beside::words`]), or the account
/// may not write to the file. Asked by [`compute`] when a write is due and again by [`commit`] before
/// the replacement; `own`: the temporary file of that very write.
fn obstacle(dir: &Path, own: Option<&str>) -> Option<String> {
    let file = dir.join(FILE);
    let there = std::fs::symlink_metadata(&file);
    if let Ok(m) = &there {
        if crate::setup::repo_models::is_link(m) {
            return Some("it is a link, which C3's write would replace".to_string());
        }
        if m.permissions().readonly() {
            return Some("it is read-only".to_string());
        }
    }
    let left = beside(dir, own).map(|b| b.words()).unwrap_or_else(Some);
    if left.is_some() || there.is_err() {
        return left;
    }
    let refused = writable(&file).err()?;
    Some(format!("it cannot be opened for writing ({refused})"))
}

/// Why an edit is dropped when the file is not the one it was computed from.
const CHANGED: &str = "it changed while C3 was editing it";

/// The settings file's bytes; `None` when it is not there.
fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let missing = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    match std::fs::metadata(path) {
        Ok(m) if !m.is_file() => return Err("it is not a regular file".to_string()),
        Err(e) if missing(&e) => return Ok(None),
        _ => {}
    }
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if missing(&e) => Ok(None),
        Err(e) => Err(format!("it cannot be read ({e})")),
    }
}

/// The name every temporary file of [`commit`] starts with (`<this><pid>-<ns>.tmp`, and on Windows
/// `.tmp.displaced` for the version `ReplaceFileW` moved aside).
const TMP_PREFIX: &str = ".settings.json.c3-";

/// The name every edit starts with that C3 kept when its write displaced it (`<this><UTC time>`).
const KEPT_PREFIX: &str = "settings.json.displaced-";

/// What earlier writes of C3 left in the config dir.
struct Beside {
    /// There is no settings file.
    missing: bool,
    /// The files of an interrupted write ([`TMP_PREFIX`]).
    left: Vec<String>,
    /// The edits C3 kept ([`KEPT_PREFIX`]).
    kept: Vec<String>,
}

/// Look into the config dir `dir`. `own`: the temporary file of the write that asks, which is no
/// leftover, and neither is its `.displaced` twin. `Err`: the folder cannot be listed.
fn beside(dir: &Path, own: Option<&str>) -> Result<Beside, String> {
    let is_own =
        |name: &str| own.is_some_and(|own| name.strip_suffix(".displaced").unwrap_or(name) == own);
    let list = || -> std::io::Result<(Vec<String>, Vec<String>)> {
        let (mut left, mut kept) = (Vec::new(), Vec::new());
        for entry in std::fs::read_dir(dir)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if name.starts_with(TMP_PREFIX) && !is_own(&name) {
                left.push(name);
            } else if name.starts_with(KEPT_PREFIX) {
                kept.push(name);
            }
        }
        left.sort();
        kept.sort();
        Ok((left, kept))
    };
    let (left, kept) = list().map_err(|e| format!("its folder cannot be listed ({e})"))?;
    let missing = std::fs::symlink_metadata(dir.join(FILE))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    Ok(Beside {
        missing,
        left,
        kept,
    })
}

impl Beside {
    /// The files that may hold the earlier settings while the settings file is missing.
    fn earlier(&self) -> Vec<&str> {
        let aside = self.left.iter().filter(|n| n.ends_with(".displaced"));
        let all = aside.chain(&self.kept).map(String::as_str);
        all.filter(|_| self.missing).collect()
    }

    /// Why nothing may be written beside these files (I4); `None`: they stop nothing. A kept edit
    /// stops only the creation of a new file.
    fn words(&self) -> Option<String> {
        let mut parts = Vec::new();
        if !self.left.is_empty() {
            parts.push(format!(
                "a write of C3 was interrupted (or is still running) and left {} in the same folder",
                shown(self.left.join(", "))
            ));
        }
        let earlier = self.earlier();
        if !earlier.is_empty() {
            parts.push(format!(
                "{FILE} is missing, and the earlier settings may be in {} in the same folder",
                shown(earlier.join(", "))
            ));
        }
        (!parts.is_empty()).then(|| {
            format!(
                "{}; C3 writes nothing until a person has looked at it and moved or deleted it",
                parts.join("; ")
            )
        })
    }
}

/// Whether the account C3 runs under may write to `file`, asked without changing it. Windows: the
/// file is opened for writing and closed, sharing everything - only the system can weigh an access
/// list, and a file another program does not share is found too. Nothing is written or truncated, the
/// times of its creation and last change stay, and no change should be notified; the time of the last
/// access is the system's affair. Unix: an access check, no open. It has no flag for the effective ids:
/// that takes a system call older kernels and some sandboxes refuse, and C3, never set-id, has no others.
fn writable(file: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::fs::{accessat, Access, AtFlags, CWD};
        accessat(CWD, file, Access::WRITE_OK, AtFlags::empty())?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::OpenOptions::new()
            .write(true)
            .open(file)
            .map(|_| ())
    }
}

/// How often the replacement is tried while another program holds the file (Windows; 250 ms between
/// two tries): a session start does not wait long for this.
const HOOK_TRIES: u32 = 2;
const FIX_TRIES: u32 = 8;

/// Read the settings file and compute the edit, when one is due and the switch allows it. Nothing is
/// written.
fn compute(get: Env<'_>) -> (Report, Option<Computed>) {
    let mut report = Report {
        file: None,
        switch: switch(get),
        state: State::NotSetUp,
        idle_compaction_off: false,
        leftover: None,
    };
    let refused = |mut report: Report, reason: String| {
        report.state = State::Refused { reason };
        (report, None)
    };
    let dir = match config_dir(get) {
        Ok(Some(dir)) => dir,
        Ok(None) => return (report, None),
        Err(why) => return refused(report, why),
    };
    let file = dir.join(FILE);
    report.file = Some(file.clone());
    match std::fs::metadata(&dir) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return refused(report, "its folder is not a directory".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (report, None),
        Err(e) => return refused(report, format!("its folder cannot be read ({e})")),
    }
    let basis = match read(&file) {
        Ok(b) => b,
        Err(why) => return refused(report, why),
    };
    // (after the read: a write of another C3 that was cut off just before it left its files by now)
    report.leftover = beside(&dir, None).ok().and_then(|b| b.words());
    let text = match basis.as_deref().map(std::str::from_utf8).transpose() {
        Ok(t) => t,
        Err(_) => return refused(report, "it is not UTF-8 text".to_string()),
    };
    report.idle_compaction_off = text
        .and_then(|t| parse(t).ok())
        .is_some_and(|v| v.get("idleCompaction") == Some(&Value::Bool(false)));
    let value = match report.switch {
        Switch::Write(v) => v,
        _ => DEFAULT_VALUE,
    };
    match plan(text, value) {
        Plan::Present { raw } => {
            report.state = State::Present { raw };
            (report, None)
        }
        Plan::Refuse { reason } => refused(report, reason),
        Plan::Insert { new_text } => {
            report.state = State::Absent;
            if !matches!(report.switch, Switch::Write(_)) {
                return (report, None);
            }
            if let Some(why) = obstacle(&dir, None) {
                return refused(report, why);
            }
            let due = Computed {
                dir,
                basis,
                new_text,
                value,
            };
            (report, Some(due))
        }
    }
}

/// Put the staged text in place of the settings file read as `basis`. `Some`: what an exchange did
/// with the version it displaced.
///
/// Windows: `ReplaceFileW`, which carries the file's access list, attributes, named streams and
/// creation time over; `p.check` is asked right before each call. Where there was no file: a rename
/// that never replaces one.
#[cfg(windows)]
fn publish(
    p: &Publish<'_>,
    basis: Option<&[u8]>,
    tries: u32,
) -> Result<Option<Exchanged>, PublishFailure> {
    match basis {
        Some(basis) => contain::publish_exchange_guarded(p, basis, tries),
        None => {
            contain::publish_exchange_strict(p, b"", None, contain::ExchangeExpect::MustNotExist)
        }
    }
    .map(Some)
}

/// Elsewhere: a rename, tried once; the new file was given the old one's permission bits.
#[cfg(not(windows))]
fn publish(
    p: &Publish<'_>,
    _basis: Option<&[u8]>,
    _tries: u32,
) -> Result<Option<Exchanged>, PublishFailure> {
    contain::publish(p).map(|()| None)
}

/// Write a computed edit (I6), or say why it was not written; the settings file is then as it was.
fn commit(c: &Computed, tries: u32) -> Result<Written, String> {
    let root = Root::open_anchor(&c.dir).map_err(|e| format!("its folder {}", e.words()))?;
    let leaf = OsStr::new(FILE);
    let file = c.dir.join(FILE);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = format!("{TMP_PREFIX}{}-{nanos}.tmp", std::process::id());
    // The file as it is NOW must still be one C3 may replace, and the one the edit was computed from.
    let unchanged = || {
        if let Some(why) = obstacle(&c.dir, Some(&tmp)) {
            return Err(why);
        }
        match (contain::read_file_in(root.dir(), leaf), &c.basis) {
            (Ok(now), Some(basis)) if now == *basis => Ok(()),
            (Err(Step::Missing), None) => Ok(()),
            (Ok(_), _) | (Err(Step::Missing), _) => Err(CHANGED.to_string()),
            (Err(why), _) => Err(format!("it {why}")),
        }
    };
    unchanged()?;
    let permissions = match &c.basis {
        None => None,
        Some(_) => {
            let p = contain::open_file_in(root.dir(), leaf)
                .and_then(|f| f.metadata().map_err(Step::Io))
                .map_err(|why| format!("it {why}"))?
                .permissions();
            // the replacement keeps the permission bits (Unix; Windows has only the read-only one)
            cfg!(unix).then_some(p)
        }
    };
    let staged = Publish {
        dir: root.dir(),
        leaf,
        tmp: OsStr::new(&tmp),
        bytes: c.new_text.as_bytes(),
        permissions,
        check: &|_| unchanged(),
        race: "idle-compact",
    };
    let done = publish(&staged, c.basis.as_deref(), tries).map_err(|f| {
        f.with_cleanup(match &f.error {
            PublishError::Check(why) => why.clone(),
            PublishError::Create(e) => format!("the temporary file could not be created ({e})"),
            PublishError::Write(e) => format!("the temporary file could not be written ({e})"),
            PublishError::Rename(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                CHANGED.to_string()
            }
            PublishError::Rename(e) => format!("it could not be replaced ({e})"),
        })
    })?;
    let notice = done
        .and_then(|d| d.kept)
        .map(|k| kept_line(&c.dir, &k.name.to_string_lossy(), k.unproven.as_deref()));
    Ok(Written {
        file,
        value: c.value,
        notice,
    })
}

/// The state of the settings file. Writes nothing. When a write would be due it asks the same questions
/// as the write, the one of [`writable`] included.
pub fn inspect(get: Env<'_>) -> Report {
    compute(get).0
}

/// Write the key when it is absent and the switch allows it. `None`: nothing was due (the state is
/// [`inspect`]'s to tell); `Err`: the write was due and not made, and why.
pub fn fix(get: Env<'_>) -> Option<Result<Written, String>> {
    write(get, FIX_TRIES)
}

fn write(get: Env<'_>, tries: u32) -> Option<Result<Written, String>> {
    compute(get).1.map(|c| commit(&c, tries))
}

/// [`fix`] at a session start (`c3 hook`): what it prints (I9). When C3 wrote: the line, and a second
/// one for an edit it kept. Else nothing - a present key, a refusal and an error are for `c3 doctor`
/// to tell - except while the settings file is missing and a file beside it may hold the settings.
pub fn hook_lines(get: Env<'_>) -> Vec<String> {
    let lines: Vec<String> = match write(get, HOOK_TRIES) {
        Some(Ok(w)) => std::iter::once(w.line()).chain(w.notice).collect(),
        // (asked after the attempt: C3's own write may have left it so)
        _ => Vec::from_iter(missing_line(get)),
    };
    lines.iter().map(|l| format!("c3: {l}")).collect()
}

/// The line of [`hook_lines`] while the settings file is missing and a file of C3's write beside it
/// may hold the earlier settings; `None` in every other state.
fn missing_line(get: Env<'_>) -> Option<String> {
    let dir = config_dir(get).ok()??;
    let beside = beside(&dir, None).ok()?;
    // no settings file and anything C3 left beside it: said, not only for a version that was displaced
    let earlier = beside.earlier();
    let name = match earlier.first() {
        Some(name) => *name,
        None if beside.missing => beside.left.first()?.as_str(),
        None => return None,
    };
    Some(short_line(&dir, name, MAY_HOLD))
}

// ------------------------------------------------------------------------------- the words

/// A path, or a name found in the folder, as a line shows it: a line break or another control character
/// in it would split or garble the line a person has to read, and so would - in a viewer, not in what C3
/// prints - a Unicode line or paragraph separator or a format character (a bidi override, an invisible
/// character): [`crate::unicode::garbles_a_line`], the test every name C3 shows passes.
fn shown(path: impl std::fmt::Display) -> String {
    let clean = |c: char| {
        if crate::unicode::garbles_a_line(c) {
            '?'
        } else {
            c
        }
    };
    path.to_string().chars().map(clean).collect()
}

const MAY_HOLD: &str = " may hold the settings: no settings.json, C3 wrote nothing (c3 doctor)";
const REPLACED: &str = " is an edit that C3's write replaced in settings.json: merge it by hand";
const DISPLACED: &str = " is the version C3's write replaced in settings.json";

/// A line a person must act on: the file `name` of `dir` first, then `what`. The hook cuts a line at
/// [`crate::hook::MAX_LINE_CHARS`]; where the whole path would not leave room for `what`, the name
/// alone stands there and the place is said.
fn short_line(dir: &Path, name: &str, what: &str) -> String {
    let line = format!("{}{what}", shown(dir.join(name).display()));
    // ("c3: " or a mark of `c3 doctor` goes in front)
    if line.chars().count() + 4 <= crate::hook::MAX_LINE_CHARS {
        line
    } else {
        const BESIDE: &str = " (beside settings.json, in the same folder)";
        let name = shown(name);
        let room = crate::hook::MAX_LINE_CHARS - 4 - BESIDE.len() - what.len();
        format!("{}{BESIDE}{what}", shortened(&name, room))
    }
}

/// `name` in at most `room` characters: its start and its end with `...` between them, so that what a
/// person must do stays on the line.
fn shortened(name: &str, room: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= room {
        return name.to_string();
    }
    let (head, tail) = (room.saturating_sub(3) * 2 / 3, room.saturating_sub(3) / 3);
    chars[..head]
        .iter()
        .chain(&['.'; 3])
        .chain(&chars[chars.len() - tail..])
        .collect()
}

/// The line about an edit C3's write displaced and kept as `name` (I6). `unproven`: why it may be the
/// old version and no edit.
fn kept_line(dir: &Path, name: &str, unproven: Option<&str>) -> String {
    match unproven {
        None => short_line(dir, name, REPLACED),
        // (the reason last: it may be long)
        Some(why) => format!("{} ({why})", short_line(dir, name, DISPLACED)),
    }
}

impl Written {
    /// The line that says what C3 wrote (I9).
    pub fn line(&self) -> String {
        format!(
            "set {KEY} to \"{}\" in {} ({SWITCH}=off keeps C3 out)",
            self.value,
            shown(self.file.display())
        )
    }
}

impl Report {
    /// Why the switch's value cannot be used, when it cannot.
    fn switch_problem(&self) -> Option<String> {
        match &self.switch {
            Switch::Unusable(v) => Some(format!(
                "{SWITCH}={v:?} is not usable (a number from {} to {}, or off)",
                RANGE.start(),
                RANGE.end()
            )),
            _ => None,
        }
    }

    /// The one line of `c3 doctor`, its mark included: information, never a finding (I7). `problem`:
    /// why a write of this run was not made (named while the key is still absent).
    pub fn line(&self, problem: Option<&str>) -> String {
        let file = match (&self.file, &self.state) {
            (Some(f), _) => shown(f.display()),
            (None, State::Refused { reason }) => {
                return format!("[i] {KEY} cannot be set: {reason}")
            }
            (None, _) => return format!("[i] {KEY}: no home folder is known, nothing to check"),
        };
        let mut line = match (&self.state, &self.switch) {
            (State::NotSetUp, _) => {
                return format!("[i] {KEY}: Claude Code is not set up here (no folder for {file})")
            }
            (State::Present { raw }, _) => {
                let bad = self.switch_problem().map(|p| format!("; {p}"));
                format!("[ok] {KEY} is {raw} in {file}{}", bad.unwrap_or_default())
            }
            (State::Refused { reason }, _) => {
                format!("[i] {KEY} cannot be set in {file}: {reason}")
            }
            (State::Absent, Switch::Off) => {
                format!("[i] {KEY} is not set in {file} ({SWITCH} is off, so C3 does not set it)")
            }
            (State::Absent, Switch::Write(value)) => match problem {
                Some(why) => format!("[i] {KEY} was not set in {file}: {why}"),
                None => format!(
                    "[i] {KEY} is not set in {file} - c3 doctor --fix sets it to \"{value}\" ({SWITCH}=off keeps C3 out)"
                ),
            },
            (State::Absent, Switch::Unusable(_)) => format!(
                "[i] {KEY} is not set in {file}, and C3 does not set it: {}",
                self.switch_problem().unwrap_or_default()
            ),
        };
        if self.idle_compaction_off {
            line.push_str(
                "; \"idleCompaction\": false in the same file turns idle compaction off, so the threshold has no effect",
            );
        }
        // (the reason of a refusal may be this very text)
        if let Some(left) = self.leftover.as_ref().filter(|l| !line.contains(*l)) {
            line.push_str(&format!("; {left}"));
        }
        line
    }

    /// The `idle_compact` field of `c3 doctor --json`.
    pub fn json(&self) -> Value {
        let (state, value, reason) = match &self.state {
            State::NotSetUp => ("not_set_up", None, None),
            State::Present { raw } => ("present", Some(raw), None),
            State::Absent => ("absent", None, None),
            State::Refused { reason } => ("refused", None, Some(reason)),
        };
        serde_json::json!({
            "key": KEY,
            "file": self.file.as_ref().map(|f| f.display().to_string()),
            "state": state,
            "value": value,
            "reason": reason,
            "wanted": match &self.switch {
                Switch::Write(v) => Some(v.to_string()),
                _ => None,
            },
            "switch": match &self.switch {
                Switch::Write(_) => "write",
                Switch::Off => "off",
                Switch::Unusable(_) => "unusable",
            },
            "idle_compaction_off": self.idle_compaction_off,
            "leftover": self.leftover,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: &str = "100000";

    fn t(digits: &str) -> Threshold {
        Threshold::parse(digits).unwrap()
    }

    /// `plan` on a text whose key is absent. Asserts for every case that the result parses, equals
    /// the old settings plus the key, and is the old text byte for byte without the inserted bytes.
    fn inserted(old: &str) -> String {
        let new = match plan(Some(old), t(V)) {
            Plan::Insert { new_text } => new_text,
            other => panic!("{old:?}: {other:?}"),
        };
        let mut expected = parse(old).unwrap();
        expected["env"][KEY] = Value::String(V.to_string());
        assert_eq!(parse(&new).unwrap(), expected, "{old:?} -> {new:?}");
        let (o, n) = (old.as_bytes(), new.as_bytes());
        let at = o.iter().zip(n).take_while(|(a, b)| a == b).count();
        let rest = at + (n.len() - o.len());
        assert_eq!(
            [&n[..at], &n[rest..]].concat(),
            o,
            "more than an insertion: {old:?} -> {new:?}"
        );
        // a second run finds the key and changes nothing
        assert_eq!(
            plan(Some(&new), t("150000")),
            Plan::Present { raw: V.into() },
            "{new:?}"
        );
        new
    }

    fn refusal(text: &str) -> String {
        match plan(Some(text), t(V)) {
            Plan::Refuse { reason } => reason,
            other => panic!("{text:?}: {other:?}"),
        }
    }

    #[test]
    fn no_file_gives_a_fresh_object() {
        let Plan::Insert { new_text } = plan(None, t("150000")) else {
            panic!()
        };
        assert_eq!(
            new_text,
            "{\n  \"env\": {\n    \"CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS\": \"150000\"\n  }\n}\n"
        );
        assert_eq!(
            parse(&new_text).unwrap(),
            serde_json::json!({"env": {KEY: "150000"}})
        );
    }

    #[test]
    fn a_file_without_env_gets_the_object_first() {
        assert_eq!(
            inserted("{\n  \"model\": \"opus\"\n}\n"),
            format!(
                "{{\n  \"env\": {{\n    \"{KEY}\": \"100000\"\n  }},\n  \"model\": \"opus\"\n}}\n"
            )
        );
        // four spaces, no final newline
        assert_eq!(
            inserted("{\n    \"a\": 1\n}"),
            format!(
                "{{\n    \"env\": {{\n        \"{KEY}\": \"100000\"\n    }},\n    \"a\": 1\n}}"
            )
        );
        // empty objects
        assert_eq!(
            inserted("{}\n"),
            format!("{{\n  \"env\": {{\n    \"{KEY}\": \"100000\"\n  }}\n}}\n")
        );
        assert_eq!(
            inserted("{\n}\n"),
            format!("{{\n  \"env\": {{\n    \"{KEY}\": \"100000\"\n  }}\n}}\n")
        );
        inserted("  \n {  } \n");
        // members at the left margin
        inserted("{\n\"a\": 1,\n\"b\": 2\n}\n");
    }

    #[test]
    fn a_one_line_file_stays_on_one_line() {
        assert_eq!(
            inserted("{}"),
            format!("{{\"env\":{{\"{KEY}\":\"100000\"}}}}")
        );
        assert_eq!(
            inserted("{\"a\":1}"),
            format!("{{\"env\":{{\"{KEY}\":\"100000\"}},\"a\":1}}")
        );
        assert_eq!(
            inserted("{\"a\": 1}"),
            format!("{{\"env\": {{\"{KEY}\": \"100000\"}}, \"a\": 1}}")
        );
        assert_eq!(
            inserted("{\"env\":{}}"),
            format!("{{\"env\":{{\"{KEY}\":\"100000\"}}}}")
        );
        inserted("{ \"a\": 1 }\n");
        inserted("{ }");
    }

    #[test]
    fn an_existing_env_gets_the_key_first() {
        assert_eq!(
            inserted("{\n  \"env\": {\n    \"A\": \"1\",\n    \"B\": \"2\"\n  }\n}\n"),
            format!(
                "{{\n  \"env\": {{\n    \"{KEY}\": \"100000\",\n    \"A\": \"1\",\n    \"B\": \"2\"\n  }}\n}}\n"
            )
        );
        // on one line inside a file with lines
        assert_eq!(
            inserted("{\n  \"env\": { \"A\": \"1\" }\n}\n"),
            format!("{{\n  \"env\": {{ \"{KEY}\": \"100000\", \"A\": \"1\" }}\n}}\n")
        );
        assert_eq!(
            inserted("{\n  \"env\": {\"A\": \"1\"}\n}\n"),
            format!("{{\n  \"env\": {{\"{KEY}\": \"100000\", \"A\": \"1\"}}\n}}\n")
        );
        // empty: opened up; an empty object already open keeps its closing line
        let open = format!(
            "{{\n  \"a\": 1,\n  \"env\": {{\n    \"{KEY}\": \"100000\"\n  }},\n  \"b\": []\n}}\n"
        );
        assert_eq!(
            inserted("{\n  \"a\": 1,\n  \"env\": {},\n  \"b\": []\n}\n"),
            open
        );
        assert_eq!(
            inserted("{\n  \"a\": 1,\n  \"env\": {\n  },\n  \"b\": []\n}\n"),
            open
        );
        inserted("{\n  \"env\": { }\n}\n");
        // an escaped spelling of the key is the key
        assert!(!inserted("{\"\\u0065nv\": {\"A\": \"1\"}}").contains("\"env\""));
    }

    #[test]
    fn line_endings_tabs_and_the_mark_are_kept() {
        assert_eq!(
            inserted("{\r\n  \"a\": 1\r\n}\r\n"),
            format!(
                "{{\r\n  \"env\": {{\r\n    \"{KEY}\": \"100000\"\r\n  }},\r\n  \"a\": 1\r\n}}\r\n"
            )
        );
        inserted("{\r\n  \"env\": {}\r\n}\r\n");
        assert_eq!(
            inserted("{\n\t\"env\": {\n\t\t\"A\": \"1\"\n\t}\n}\n"),
            format!("{{\n\t\"env\": {{\n\t\t\"{KEY}\": \"100000\",\n\t\t\"A\": \"1\"\n\t}}\n}}\n")
        );
        assert_eq!(
            inserted("{\n\t\"a\": 1\n}\n"),
            format!("{{\n\t\"env\": {{\n\t\t\"{KEY}\": \"100000\"\n\t}},\n\t\"a\": 1\n}}\n")
        );
        assert_eq!(
            inserted("\u{feff}{\"a\":1}"),
            format!("\u{feff}{{\"env\":{{\"{KEY}\":\"100000\"}},\"a\":1}}")
        );
        inserted("\u{feff}{\n  \"env\": {\n    \"A\": \"1\"\n  }\n}");
    }

    #[test]
    fn only_the_top_level_env_counts() {
        // a nested "env", the key's name in a string, a key that merely contains "env"
        for old in [
            "{\n  \"mcp\": {\n    \"env\": {\n      \"A\": \"1\"\n    }\n  }\n}\n".to_string(),
            "{\"hooks\": [{\"env\": {}}], \"b\": 1}".to_string(),
            format!("{{\n  \"note\": \"\\\"env\\\": {{ {KEY} \\\\\",\n  \"x\": \"}}\"\n}}\n"),
            "{\"environment\": {\"A\": 1}, \"env2\": {}, \"my env\": 1}".to_string(),
            "{\"env.x\": {}, \"n\": -1.5e3, \"t\": true, \"z\": null}".to_string(),
        ] {
            let new = inserted(&old);
            let added = parse(&new).unwrap();
            assert_eq!(added["env"].as_object().unwrap().len(), 1, "{new}");
        }
        // behind other members of every kind
        inserted("{\"s\": \"a\\\\\\\"}{\", \"l\": [[1, {\"env\": {}}], \"]\"], \"n\": 12 , \"env\": {\"A\": \"\"}}");
    }

    #[test]
    fn a_present_key_is_never_changed() {
        for (raw, value) in [
            ("\"100000\"", Value::from("100000")),
            ("\"300000\"", Value::from("300000")),
            ("250000", Value::from(250_000)),
            ("null", Value::Null),
            ("\"\"", Value::from("")),
            ("{\"a\": 1}", serde_json::json!({"a": 1})),
        ] {
            let text = format!("{{\"env\": {{\"A\": \"1\", \"{KEY}\": {raw}}}}}");
            assert_eq!(
                plan(Some(&text), t(V)),
                Plan::Present { raw: value },
                "{text}"
            );
        }
    }

    #[test]
    fn what_c3_does_not_edit() {
        for text in [
            "",
            "  \n",
            "{",
            "{\"a\": 1,}",
            "// c\n{}",
            "{} {}",
            // valid JSON that serde_json does not read: a number out of range, half a surrogate pair
            "{\"a\":1e999}",
            "{\"a\":\"\\ud800\"}",
        ] {
            assert!(
                refusal(text).contains("C3's JSON reader does not accept it ("),
                "{text:?}"
            );
        }
        for text in ["[]", "null", "\"env\"", "[{\"env\": {}}]"] {
            assert!(refusal(text).contains("top level"), "{text:?}");
        }
        for text in [
            "{\"env\": \"x\"}",
            "{\"env\": null}",
            "{\"env\": []}",
            "{\"env\": 1}",
        ] {
            assert!(refusal(text).contains("\"env\" is not"), "{text:?}");
        }
        // "env" named twice: a JSON reader keeps the last one, the scanner finds the first
        for text in [
            "{\"env\": {\"A\": \"1\"}, \"env\": {\"B\": \"2\"}}",
            "{\"env\": {}, \"env\": {}}",
            "{\"env\": 1, \"env\": {}}",
        ] {
            assert!(refusal(text).contains("no place"), "{text:?}");
        }
        let hidden = format!("{{\"env\": {{\"{KEY}\": \"1\"}}, \"env\": {{}}}}");
        assert!(refusal(&hidden).contains("no place"));
    }

    // (I5) a value that would need escaping cannot be made, and a text that is not the old settings
    // plus the key gets past nobody, the fresh one of a missing file included
    #[test]
    fn no_text_reaches_the_file_unchecked() {
        for bad in [
            "100000\"", "100000\\", "\"", "\\", "", " 100000", "99999", "10000001",
        ] {
            assert_eq!(Threshold::parse(bad), None, "{bad:?}");
        }
        let expected = serde_json::json!({"env": {KEY: V}});
        let fresh = |v: &str| Some(format!("{{\"env\": {{\"{KEY}\": \"{v}\"}}}}"));
        assert!(matches!(verified(fresh(V), &expected), Plan::Insert { .. }));
        for wrong in [
            fresh("100000\""),
            fresh("100000\\"),
            fresh("100000\", \"X\": \"1"),
            None,
        ] {
            let plan = verified(wrong.clone(), &expected);
            assert!(matches!(plan, Plan::Refuse { .. }), "{wrong:?}");
        }
    }

    fn switch_of(v: Option<&str>) -> Switch {
        switch(&|k| {
            assert_eq!(k, SWITCH);
            v.map(str::to_string)
        })
    }

    #[test]
    fn the_switch() {
        let write = |v: &str| Switch::Write(t(v));
        assert_eq!(switch_of(None), write("100000"));
        assert_eq!(switch_of(Some("")), write("100000"));
        assert_eq!(switch_of(Some("100000")), write("100000"));
        assert_eq!(switch_of(Some("150000")), write("150000"));
        assert_eq!(switch_of(Some("10000000")), write("10000000"));
        for off in ["off", "OFF", "Off", "0"] {
            assert_eq!(switch_of(Some(off)), Switch::Off, "{off}");
        }
        for bad in [
            "99999",
            "10000001",
            "abc",
            "-1",
            "+150000",
            "150_000",
            "1e6",
            "150000.0",
            "on",
            "99999999999999999999999",
        ] {
            assert_eq!(
                switch_of(Some(bad)),
                Switch::Unusable(bad.to_string()),
                "{bad}"
            );
        }
    }

    // ------------------------------------------------------------ on disk, in a scratch folder

    /// A scratch home; removed when dropped.
    struct Home(PathBuf);

    impl Home {
        fn new(tag: &str) -> Home {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let d =
                std::env::temp_dir().join(format!("c3-idle-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Home(d)
        }

        /// A home with a `.claude` folder, and `settings.json` in it when `text` is given.
        fn with(tag: &str, text: Option<&str>) -> Home {
            let h = Home::new(tag);
            std::fs::create_dir(h.dir()).unwrap();
            if let Some(t) = text {
                std::fs::write(h.file(), t).unwrap();
            }
            h
        }

        fn dir(&self) -> PathBuf {
            self.0.join(".claude")
        }

        fn file(&self) -> PathBuf {
            self.dir().join(FILE)
        }

        fn text(&self) -> String {
            std::fs::read_to_string(self.file()).unwrap()
        }

        /// The names in the `.claude` folder (no temporary file may be left).
        fn names(&self) -> Vec<String> {
            std::fs::read_dir(self.dir())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        }

        /// An environment with this home and nothing else but `more`.
        fn env<'a>(
            &'a self,
            more: &'a [(&'a str, &'a str)],
        ) -> impl Fn(&str) -> Option<String> + 'a {
            move |k| match more.iter().find(|(n, _)| *n == k) {
                Some((_, v)) => Some(v.to_string()),
                None => (k == "USERPROFILE").then(|| self.0.to_string_lossy().into_owned()),
            }
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The one line of a session start, or none.
    fn hook_line(get: Env<'_>) -> Option<String> {
        let mut lines = hook_lines(get);
        assert!(lines.len() <= 1, "{lines:?}");
        lines.pop()
    }

    #[test]
    fn without_a_config_dir_nothing_is_created() {
        let h = Home::new("nodir");
        let env = h.env(&[]);
        assert_eq!(fix(&env), None);
        let r = inspect(&env);
        assert_eq!(r.state, State::NotSetUp);
        assert_eq!(hook_line(&env), None);
        assert!(r.line(None).starts_with("[i] "), "{}", r.line(None));
        assert_eq!(std::fs::read_dir(&h.0).unwrap().count(), 0);
        // no home at all
        let r = inspect(&|_| None);
        assert_eq!((r.file.clone(), r.state.clone()), (None, State::NotSetUp));
        assert!(r.line(None).contains("no home folder"));
    }

    #[test]
    fn a_missing_file_is_created() {
        let h = Home::with("nofile", None);
        let env = h.env(&[]);
        let r = inspect(&env);
        assert_eq!(r.state, State::Absent);
        assert!(r.line(None).starts_with("[i] "), "{}", r.line(None));
        assert!(h.names().is_empty(), "inspect wrote");
        let w = fix(&env).unwrap().unwrap();
        assert_eq!((w.file.clone(), w.value), (h.file(), t(V)));
        for part in [KEY, "\"100000\"", FILE, "C3_IDLE_COMPACT_MIN_TOKENS=off"] {
            assert!(w.line().contains(part), "{}", w.line());
        }
        assert_eq!(
            parse(&h.text()).unwrap(),
            serde_json::json!({"env": {KEY: V}})
        );
        assert_eq!(h.names(), [FILE]);
        let r = inspect(&env);
        assert_eq!(r.state, State::Present { raw: V.into() });
        assert!(r.line(None).starts_with("[ok] ") && r.line(None).contains("is \"100000\" in "));
        assert_eq!(fix(&env), None);
    }

    #[test]
    fn the_key_is_added_to_the_file_there_is() {
        let old = "{\r\n  \"env\": {\r\n    \"A\": \"1\"\r\n  }\r\n}";
        let h = Home::with("add", Some(old));
        fix(&h.env(&[(SWITCH, "150000")])).unwrap().unwrap();
        assert_eq!(
            h.text(),
            format!("{{\r\n  \"env\": {{\r\n    \"{KEY}\": \"150000\",\r\n    \"A\": \"1\"\r\n  }}\r\n}}")
        );
        assert_eq!(h.names(), [FILE]);
    }

    #[test]
    fn the_config_dir_variable_decides_when_it_is_set() {
        let h = Home::with("var", None);
        let other = h.0.join("other");
        std::fs::create_dir(&other).unwrap();
        let other_s = other.to_string_lossy().into_owned();
        fix(&h.env(&[(CONFIG_DIR_ENV, &other_s)])).unwrap().unwrap();
        assert!(other.join(FILE).is_file());
        assert!(h.names().is_empty());
        // set to nothing: the home folder; not absolute: no folder at all, and the reason
        assert_eq!(
            config_dir(&h.env(&[(CONFIG_DIR_ENV, "")])),
            Ok(Some(h.dir()))
        );
        let env = h.env(&[(CONFIG_DIR_ENV, "some/where")]);
        assert_eq!((fix(&env), hook_line(&env)), (None, None));
        let r = inspect(&env);
        assert_eq!(r.json()["state"], "refused");
        assert!(r
            .line(None)
            .contains("CLAUDE_CONFIG_DIR=\"some/where\" is not an absolute path"));
        assert!(h.names().is_empty());
    }

    #[test]
    fn a_file_that_changed_after_the_edit_was_computed_is_not_written() {
        let h = Home::with("race", Some("{\"a\":1}"));
        let c = compute(&h.env(&[])).1.unwrap();
        std::fs::write(h.file(), "{\"a\":2}").unwrap();
        assert!(commit(&c, FIX_TRIES).unwrap_err().contains("changed"));
        assert_eq!(h.text(), "{\"a\":2}");
        std::fs::remove_file(h.file()).unwrap();
        assert!(commit(&c, FIX_TRIES).unwrap_err().contains("changed"));
        assert!(h.names().is_empty());
        // and a file that appeared where there was none
        let c = compute(&h.env(&[])).1.unwrap();
        std::fs::write(h.file(), "{}").unwrap();
        let why = commit(&c, FIX_TRIES).unwrap_err();
        assert_eq!(h.text(), "{}");
        assert_eq!(h.names(), [FILE]);
        // the doctor line says why, once
        let line = inspect(&h.env(&[])).line(Some(&why));
        assert!(line.starts_with("[i] ") && line.contains(&why), "{line}");
    }

    #[test]
    fn the_session_start_speaks_only_when_c3_wrote() {
        let h = Home::with("hook", Some("{}"));
        assert_eq!(hook_line(&h.env(&[(SWITCH, "off")])), None);
        assert_eq!(hook_line(&h.env(&[(SWITCH, "abc")])), None);
        assert_eq!(h.text(), "{}");
        let line = hook_line(&h.env(&[])).unwrap();
        assert!(
            line.starts_with("c3: set CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS to \"100000\" in "),
            "{line}"
        );
        let text = h.text();
        assert_eq!(hook_line(&h.env(&[])), None);
        assert_eq!(h.text(), text);
        std::fs::write(h.file(), "{oops").unwrap();
        assert_eq!(hook_line(&h.env(&[])), None);
    }

    #[test]
    fn a_read_only_file_is_left_alone() {
        let h = Home::with("readonly", Some("{}"));
        // computed while the file could still be written, committed after it was made read-only
        let due = compute(&h.env(&[])).1.unwrap();
        let was = std::fs::metadata(h.file()).unwrap().permissions();
        let mut p = was.clone();
        p.set_readonly(true);
        std::fs::set_permissions(h.file(), p).unwrap();
        let late = commit(&due, FIX_TRIES);
        let (written, r) = (fix(&h.env(&[])), inspect(&h.env(&[])));
        let silent = hook_line(&h.env(&[]));
        std::fs::set_permissions(h.file(), was).unwrap();
        assert_eq!(late, Err("it is read-only".to_string()));
        assert_eq!(silent, None);
        assert_eq!(written, None);
        assert!(r.line(None).contains("read-only"), "{}", r.line(None));
        assert_eq!((h.text().as_str(), h.names().len()), ("{}", 1));
    }

    // What a person must act on stands on a line of its own and survives the hook's cut: the file with
    // its whole path up to a settings path of 260 characters, its name and place above that. (That an
    // edit saved in the instant of the replacement is kept: `contain`'s tests.)
    #[test]
    fn a_file_to_look_at_is_named_whatever_the_length_of_the_path() {
        use crate::hook::{capped_line, MAX_LINE_CHARS};
        // the longest names: a kept edit whose plain names were taken, a leftover with large numbers
        let kept = format!("{KEPT_PREFIX}20261223T100000.123Z-{}", "f".repeat(32));
        let aside = format!("{TMP_PREFIX}4294967295-1798028694012796000.tmp.displaced");
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        for length in [60, 200, 259, 260, 261, 330, 1000] {
            // a folder whose settings file has a path of this length
            let folder = length - root.len() - 1 - FILE.len();
            let dir = PathBuf::from(format!("{root}{}", "d".repeat(folder)));
            let settings = dir.join(FILE).display().to_string();
            assert_eq!(settings.chars().count(), length);
            for (name, line, said) in [
                (&kept, kept_line(&dir, &kept, None), "merge it by hand"),
                (
                    &kept,
                    kept_line(&dir, &kept, Some("why ".repeat(200).as_str())),
                    "the version C3's write replaced",
                ),
                (
                    &aside,
                    short_line(&dir, &aside, MAY_HOLD),
                    "C3 wrote nothing (c3 doctor)",
                ),
                (
                    &kept,
                    short_line(&dir, &kept, MAY_HOLD),
                    "C3 wrote nothing (c3 doctor)",
                ),
            ] {
                let printed = capped_line(&format!("c3: {line}"));
                assert!(printed.chars().count() <= MAX_LINE_CHARS);
                assert!(printed.contains(said), "{length}: {printed}");
                let whole = dir.join(name).display().to_string();
                if length <= 260 {
                    assert!(printed.contains(&whole), "{length}: {printed}");
                } else {
                    let beside = format!("c3: {name} (beside settings.json");
                    assert!(
                        printed.contains(&whole) || printed.starts_with(&beside),
                        "{length}: {printed}"
                    );
                }
            }
        }
        // the line about the write says nothing of it
        let w = Written {
            file: PathBuf::from(FILE),
            value: t(V),
            notice: Some("X".to_string()),
        };
        assert!(w.line().ends_with("=off keeps C3 out)"), "{}", w.line());
    }

    // (F13-5) a name a person made with one of C3's prefixes, too long for a line: it is shortened and
    // what to do stays.
    #[test]
    fn a_very_long_name_leaves_what_to_do_on_the_line() {
        let dir = PathBuf::from("d".repeat(100));
        let name = format!("{KEPT_PREFIX}{}end", "k".repeat(400));
        let line = kept_line(&dir, &name, None);
        let printed = crate::hook::capped_line(&format!("c3: {line}"));
        assert!(printed.ends_with("merge it by hand"), "{printed}");
        assert!(
            printed.starts_with(&format!("c3: {KEPT_PREFIX}kk")),
            "{printed}"
        );
        assert!(
            printed.contains("...") && printed.contains("kkend ("),
            "{printed}"
        );
    }

    // (Unix allows a line break in a name.) Each message stays one line of the hook and names the file.
    #[test]
    fn a_control_character_in_a_path_splits_no_line() {
        let dir = PathBuf::from("home\nof\r\tme");
        let kept = format!("{KEPT_PREFIX}a\nb\rc\td");
        let aside = format!("{TMP_PREFIX}a\nb\rc\td.tmp.displaced");
        let long = PathBuf::from("d\n".repeat(300));
        let w = Written {
            file: dir.join(FILE),
            value: t(V),
            notice: None,
        };
        let report = |missing: bool, state: State| {
            let beside = Beside {
                missing,
                left: vec![aside.clone()],
                kept: vec![kept.clone()],
            };
            Report {
                file: Some(dir.join(FILE)),
                switch: Switch::Off,
                state,
                idle_compaction_off: false,
                leftover: beside.words(),
            }
        };
        let refused = State::Refused {
            reason: report(true, State::Absent).leftover.unwrap(),
        };
        let (kept_shown, aside_shown) = (
            format!("{KEPT_PREFIX}a?b?c?d"),
            format!("{TMP_PREFIX}a?b?c?d.tmp.displaced"),
        );
        for (line, named) in [
            (w.line(), vec!["home?of??me"]),
            (
                kept_line(&dir, &kept, None),
                vec!["home?of??me", &kept_shown],
            ),
            (kept_line(&dir, &kept, Some("why")), vec![&kept_shown]),
            (short_line(&dir, &aside, MAY_HOLD), vec![&aside_shown]),
            (short_line(&long, &kept, MAY_HOLD), vec![&kept_shown]),
            (
                report(false, State::Absent).line(None),
                vec!["home?of??me", &aside_shown],
            ),
            (
                report(true, State::Absent).line(None),
                vec![&aside_shown, &kept_shown],
            ),
            (report(true, refused).line(None), vec![&kept_shown]),
        ] {
            assert!(!line.contains(char::is_control), "{line:?}");
            let printed = crate::hook::Printed::default().lines(&line);
            assert_eq!(printed.len(), 1, "{printed:?}");
            if line.chars().count() <= crate::hook::MAX_LINE_CHARS {
                assert!(named.iter().all(|n| printed[0].contains(n)), "{printed:?}");
            }
            assert!(named.iter().all(|n| line.contains(n)), "{line}");
        }
    }

    // (F14-1.) C3 prints one line whatever these are, but a viewer breaks it at U+2028 or U+2029 and
    // reorders or hides text at a format character: none of them reaches a line.
    #[test]
    fn a_separator_or_a_format_character_in_a_path_reaches_no_line() {
        let odd = [
            '\u{2028}', '\u{2029}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{200e}',
            '\u{200f}', '\u{061c}', '\u{200b}', '\u{feff}',
        ];
        let with =
            |letter: char| -> String { odd.iter().map(|c| format!("{letter}{c}")).collect() };
        let dir = PathBuf::from(with('d'));
        let kept = format!("{KEPT_PREFIX}{}", with('k'));
        let (dir_shown, kept_shown) = (
            "d?".repeat(odd.len()),
            format!("{KEPT_PREFIX}{}", "k?".repeat(odd.len())),
        );
        let w = Written {
            file: dir.join(FILE),
            value: t(V),
            notice: None,
        };
        for (line, named) in [
            (w.line(), vec![&dir_shown]),
            (kept_line(&dir, &kept, None), vec![&dir_shown, &kept_shown]),
            (
                short_line(&dir, &kept, MAY_HOLD),
                vec![&dir_shown, &kept_shown],
            ),
        ] {
            assert!(!line.contains(&odd[..]), "{line:?}");
            assert!(named.iter().all(|n| line.contains(n.as_str())), "{line}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_with_a_line_break_in_its_name_gives_one_line() {
        let h = Home::with("break", None);
        let dir = h.0.join("con\nfig");
        std::fs::create_dir(&dir).unwrap();
        let dir_s = dir.to_string_lossy().into_owned();
        let more = [(CONFIG_DIR_ENV, dir_s.as_str())];
        let one = || {
            let lines = hook_lines(&h.env(&more));
            assert_eq!(lines.len(), 1, "{lines:?}");
            let printed = crate::hook::Printed::default().lines(&lines[0]);
            assert_eq!(printed.len(), 1, "{printed:?}");
            printed[0].clone()
        };
        // it is written where it belongs, and the line says so
        let line = one();
        assert!(
            line.starts_with("c3: set ") && line.contains("con?fig/"),
            "{line}"
        );
        assert!(dir.join(FILE).is_file());
        // the settings are gone and a kept copy lies beside
        std::fs::rename(dir.join(FILE), dir.join(format!("{KEPT_PREFIX}a\nb"))).unwrap();
        let line = one();
        let named = format!("con?fig/{KEPT_PREFIX}a?b{MAY_HOLD}");
        assert!(line.ends_with(&named), "{line}");
        assert!(!dir.join(FILE).exists());
    }

    const KEPT: &str = "settings.json.displaced-20261223T100000.123Z";

    // (I4) what a crash inside a write leaves is for a person to look at, not to be written over
    #[test]
    fn a_leftover_of_an_interrupted_write_stops_c3() {
        const TMP: &str = ".settings.json.c3-12-345.tmp";
        const ASIDE: &str = ".settings.json.c3-12-345.tmp.displaced";
        for (old, left, earlier) in [
            (Some("{}"), &[TMP][..], false),
            (Some("{}"), &[ASIDE][..], false),
            (None, &[TMP][..], false),
            (None, &[TMP, ASIDE][..], true),
        ] {
            let h = Home::with("leftover", old);
            for name in left {
                std::fs::write(h.dir().join(name), "{\"mine\": 1}").unwrap();
            }
            let env = h.env(&[]);
            assert_eq!(fix(&env), None, "{old:?} {left:?}");
            // a session start speaks while the settings file is missing beside anything of C3's
            match hook_line(&env) {
                Some(l) => {
                    let named = if earlier { ASIDE } else { TMP };
                    assert!(
                        old.is_none() && l.contains(named) && !l.contains('\n'),
                        "{l}"
                    );
                }
                None => assert!(old.is_some(), "{old:?} {left:?}"),
            }
            assert_eq!(h.file().exists(), old.is_some(), "{left:?}");
            if let Some(old) = old {
                assert_eq!(h.text(), old);
            }
            let mut names = h.names();
            names.retain(|n| n != FILE);
            names.sort();
            assert_eq!(names, left);
            let r = inspect(&env);
            let line = r.line(None);
            assert!(line.starts_with("[i] "), "{line}");
            assert!(line.contains("a write of C3 was interrupted"), "{line}");
            assert!(left.iter().all(|n| line.contains(n)), "{line}");
            assert_eq!(line.contains("the earlier settings may be in"), earlier);
            assert_eq!(line.matches("interrupted").count(), 1, "{line}");
            assert_eq!(r.json()["state"], "refused");
        }
        // named where nothing is to be written, too
        let h = Home::with(
            "leftover-set",
            Some(&format!("{{\"env\":{{\"{KEY}\":\"1\"}}}}")),
        );
        std::fs::write(h.dir().join(ASIDE), "{}").unwrap();
        let r = inspect(&h.env(&[]));
        assert_eq!(r.json()["state"], "present");
        assert!(r.line(None).contains(ASIDE), "{}", r.line(None));
        assert_eq!(hook_line(&h.env(&[])), None);
        // settings that are there and cannot be edited: silent, whatever lies beside them
        std::fs::write(h.file(), "{oops").unwrap();
        assert_eq!(hook_line(&h.env(&[])), None);
    }

    // the same question again before the replacement, where the write's own temporary file is no
    // answer to it: a leftover from between the edit's computation and the commit, and one that
    // appears while C3 makes its temporary file
    #[test]
    fn a_leftover_that_appears_during_the_write_stops_it() {
        const TMP: &str = ".settings.json.c3-12-345.tmp";
        for old in [Some("{}"), None] {
            for during in [false, true] {
                let h = Home::with("leftover-late", old);
                let left = h.dir().join(TMP);
                let due = compute(&h.env(&[])).1.unwrap();
                let hook = during.then(|| {
                    c3_core::test_hooks::set_thread_hook(
                        contain::RACE_HOOK,
                        &format!("idle-compact-create|write:{}|x", left.display()),
                    )
                });
                if !during {
                    std::fs::write(&left, "x").unwrap();
                }
                let why = commit(&due, FIX_TRIES).unwrap_err();
                drop(hook);
                assert!(
                    why.contains("was interrupted") && why.contains(TMP),
                    "{why}"
                );
                // C3's own temporary file is neither named nor left
                assert_eq!(why.matches(TMP_PREFIX).count(), 1, "{why}");
                let mut names = h.names();
                names.sort();
                match old {
                    Some(old) => {
                        assert_eq!(names, [TMP, FILE]);
                        assert_eq!(h.text(), old);
                    }
                    None => assert_eq!(names, [TMP]),
                }
            }
        }
    }

    // Windows can stop between the two renames of its replace-file call: when the old settings cannot
    // be moved back either, they lie under the name that stops the next write
    #[cfg(windows)]
    #[test]
    fn settings_left_aside_by_a_half_done_replacement_stop_the_next_write() {
        let h = Home::with("half", Some("{\"mine\":1}"));
        let hook = c3_core::test_hooks::set_thread_hook(contain::HALF_REPLACED_HOOK, "1");
        // the session start whose own write leaves it so says it at once
        let first = hook_line(&h.env(&[]));
        drop(hook);
        let names = h.names();
        let [aside] = names.as_slice() else {
            panic!("{names:?}");
        };
        assert!(aside.starts_with(TMP_PREFIX) && aside.ends_with(".tmp.displaced"));
        let said = format!("c3: {}{MAY_HOLD}", h.dir().join(aside).display());
        assert_eq!(first.as_deref(), Some(said.as_str()));
        assert_eq!(
            std::fs::read_to_string(h.dir().join(aside)).unwrap(),
            "{\"mine\":1}"
        );
        let env = h.env(&[]);
        // and so does every later one, while nothing is created
        assert_eq!((hook_line(&env), fix(&env)), (Some(said), None));
        assert!(!h.file().exists());
        let line = inspect(&env).line(None);
        assert!(line.contains(aside.as_str()), "{line}");
        assert!(line.contains("the earlier settings may be in"), "{line}");
        // `--fix` names the file in its reason
        let h = Home::with("half-fix", Some("{\"mine\":1}"));
        let hook = c3_core::test_hooks::set_thread_hook(contain::HALF_REPLACED_HOOK, "1");
        let why = fix(&h.env(&[])).unwrap().unwrap_err();
        drop(hook);
        assert!(why.contains(h.names()[0].as_str()), "{why}");
    }

    #[test]
    fn a_kept_hand_edit_stops_nothing() {
        let h = Home::with("kept", Some("{}"));
        std::fs::write(h.dir().join(KEPT), "{}").unwrap();
        fix(&h.env(&[])).unwrap().unwrap();
        assert!(h.text().contains(KEY));
        let mut names = h.names();
        names.sort();
        assert_eq!(names, [FILE, KEPT]);
        assert_eq!(inspect(&h.env(&[])).leftover, None);
        assert_eq!(hook_line(&h.env(&[])), None);
    }

    // where the settings file is missing the kept file may be the only copy of the settings
    #[test]
    fn no_file_is_created_beside_a_kept_hand_edit() {
        let h = Home::with("kept-alone", None);
        // it appears while C3 is about to create the file, then lies there from the start
        let due = compute(&h.env(&[])).1.unwrap();
        let kept = h.dir().join(KEPT);
        let hook = c3_core::test_hooks::set_thread_hook(
            contain::RACE_HOOK,
            &format!("idle-compact-create|write:{}|{{}}", kept.display()),
        );
        let why = commit(&due, FIX_TRIES).unwrap_err();
        drop(hook);
        assert!(why.contains(KEPT), "{why}");
        let env = h.env(&[]);
        assert_eq!(fix(&env), None);
        let said = format!("c3: {}{MAY_HOLD}", kept.display());
        assert_eq!(hook_line(&env), Some(said));
        let r = inspect(&env);
        assert_eq!(r.json()["state"], "refused");
        let line = r.line(None);
        assert!(line.starts_with("[i] ") && line.contains(KEPT), "{line}");
        assert_eq!(h.names(), [KEPT]);
    }

    // a plain `c3 doctor` asks whether the file could be written, and leaves it as it was
    #[test]
    fn asking_whether_a_file_can_be_written_leaves_it_as_it_was() {
        let h = Home::with("asked", Some("{\"a\":1}"));
        #[cfg(windows)]
        {
            use crate::contain::access_lists::{set_own, GUESTS_READ};
            set_own(&h.dir(), FILE, &[&["/grant", GUESTS_READ]]);
        }
        // an old time of the last change: whatever sets it anew is seen
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1 << 30);
        std::fs::File::options()
            .write(true)
            .open(h.file())
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(old))
            .unwrap();
        let look = || {
            let m = std::fs::metadata(h.file()).unwrap();
            #[cfg(windows)]
            let rights = {
                use std::os::windows::fs::MetadataExt;
                let list = crate::contain::access_lists::entries(&h.dir(), FILE);
                (m.file_attributes(), list)
            };
            #[cfg(unix)]
            let rights = std::os::unix::fs::PermissionsExt::mode(&m.permissions());
            (h.text(), m.modified().unwrap(), m.created().ok(), rights)
        };
        let before = look();
        assert_eq!(before.1, old);
        // (so that a file made anew would have another time of creation)
        std::thread::sleep(std::time::Duration::from_millis(50));
        let r = inspect(&h.env(&[]));
        // a write is due and nothing stands in its way: it was asked, and the answer was yes
        assert_eq!(r.state, State::Absent);
        assert!(r.line(None).contains("c3 doctor --fix sets it"));
        assert_eq!(look(), before);
        assert_eq!(h.names(), [FILE]);
    }

    /// Settings the account may not write to, although they are not "read-only": nothing is written,
    /// and only where a write is due is it asked. `lock(_, true)` makes the file so and measures that
    /// it is, `lock(_, false)` takes it back.
    fn a_locked_file_is_left_alone(lock: impl Fn(&Home, bool)) {
        let h = Home::with("locked", Some("{}"));
        let due = compute(&h.env(&[])).1.unwrap();
        lock(&h, true);
        let times = |h: &Home| {
            let m = std::fs::metadata(h.file()).unwrap();
            (m.modified().unwrap(), m.created().ok())
        };
        let before = times(&h);
        for why in [
            commit(&due, FIX_TRIES).unwrap_err(),
            inspect(&h.env(&[])).line(None),
        ] {
            assert!(why.contains("it cannot be opened for writing ("), "{why}");
        }
        assert_eq!((fix(&h.env(&[])), hook_line(&h.env(&[]))), (None, None));
        assert_eq!((h.text().as_str(), times(&h)), ("{}", before));
        assert_eq!(h.names(), [FILE]);
        // nothing else kept C3 from writing
        lock(&h, false);
        fix(&h.env(&[])).unwrap().unwrap();
        assert!(h.text().contains(KEY));
        // the key is there: no question
        let h = Home::with(
            "locked-set",
            Some(&format!("{{\"env\":{{\"{KEY}\":\"1\"}}}}")),
        );
        lock(&h, true);
        let line = inspect(&h.env(&[])).line(None);
        lock(&h, false);
        assert!(line.starts_with("[ok] "), "{line}");
        assert!(!line.contains("cannot be opened"), "{line}");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_whose_access_list_denies_writing_is_left_alone() {
        use crate::contain::access_lists::{entries, icacls, me};
        let me = me();
        // (not `W`: that would deny the right every open asks for)
        let deny = format!("{me}:(WD,AD)");
        let locked = std::cell::RefCell::new(Vec::new());
        a_locked_file_is_left_alone(|h, on| {
            if !on {
                // the access list is still the one C3 found
                assert_eq!(entries(&h.dir(), FILE), *locked.borrow());
                icacls(&h.dir(), FILE, &["/remove:d", &me]);
                // (`/deny` also took these rights out of an entry the account had of its own)
                icacls(&h.dir(), FILE, &["/grant", &format!("{me}:(F)")]);
                return;
            }
            icacls(&h.dir(), FILE, &["/deny", &deny]);
            let open = std::fs::OpenOptions::new().write(true).open(h.file());
            assert_eq!(
                open.unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
            *locked.borrow_mut() = entries(&h.dir(), FILE);
        });
    }

    // another program that does not share the file for writing: no write, no wait
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_is_left_alone() {
        use std::os::windows::fs::OpenOptionsExt;
        let h = Home::with("held", Some("{}"));
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(h.file())
            .unwrap();
        assert_eq!((fix(&h.env(&[])), hook_line(&h.env(&[]))), (None, None));
        let line = inspect(&h.env(&[])).line(None);
        assert!(line.contains("it cannot be opened for writing ("), "{line}");
        drop(held);
        assert_eq!((h.text().as_str(), h.names().len()), ("{}", 1));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_whose_mode_denies_its_owner_writing_is_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        if rustix::process::geteuid().is_root() {
            eprintln!("not checked: root may write to a file of any mode");
            return;
        }
        a_locked_file_is_left_alone(|h, on| {
            if !on {
                let own = std::fs::Permissions::from_mode(0o600);
                return std::fs::set_permissions(h.file(), own).unwrap();
            }
            // the group may write, the owner may not: not what `readonly()` calls read-only
            let mode = std::fs::Permissions::from_mode(0o464);
            assert!(!mode.readonly());
            std::fs::set_permissions(h.file(), mode).unwrap();
            let open = std::fs::OpenOptions::new().write(true).open(h.file());
            assert_eq!(
                open.unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        });
    }

    // while another program holds the file: a session start tries twice, `--fix` eight times
    #[cfg(windows)]
    #[test]
    fn a_session_start_gives_up_soon() {
        use std::os::windows::fs::OpenOptionsExt;
        let h = Home::with("tries", Some("{}"));
        let tries = h.0.join("tries");
        std::fs::write(&tries, "").unwrap();
        let _count = c3_core::test_hooks::set_thread_hook(
            contain::RACE_HOOK,
            &format!("idle-compact-try|write_append:{}|x", tries.display()),
        );
        let count = || std::fs::read_to_string(&tries).unwrap().len();
        // read and write shared, deletion not
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(h.file())
            .unwrap();
        assert_eq!(hook_line(&h.env(&[])), None);
        assert_eq!(count(), 2);
        let why = fix(&h.env(&[])).unwrap().unwrap_err();
        assert!(why.contains("could not be replaced"), "{why}");
        assert_eq!(count(), 2 + 8);
        assert_eq!((h.text().as_str(), h.names().len()), ("{}", 1));
        drop(held);
        assert!(hook_line(&h.env(&[])).is_some());
        assert_eq!(count(), 2 + 8 + 1);
    }

    // `settings.json` can hold tokens: a write must not open it to the accounts its folder allows
    #[cfg(windows)]
    #[test]
    fn the_file_keeps_its_access_list_attributes_streams_and_creation_time() {
        use crate::contain::access_lists;
        use std::os::windows::fs::{FileTimesExt, MetadataExt};
        for tag in ["own", "more"] {
            let h = Home::with(tag, None);
            let (dir, file) = (h.dir(), h.file());
            // the folder hands an entry down, whatever the machine's temporary folder does
            let to_files = format!("{}:(OI)(CI)(F)", access_lists::me());
            access_lists::icacls(&h.0, ".claude", &["/grant", &to_files]);
            std::fs::write(&file, "{}").unwrap();
            let access = if tag == "own" {
                // nothing inherited, the current account and one narrow entry
                access_lists::close(&dir, FILE)
            } else {
                // the inherited entries and one of its own
                let steps = [&["/grant", access_lists::GUESTS_READ][..]];
                access_lists::set_own(&dir, FILE, &steps)
            };
            let inherited = access.iter().any(|e| e.contains("(I)"));
            assert_eq!(inherited, tag == "more", "{access:?}");
            let mut stream = file.clone().into_os_string();
            stream.push(":probe");
            std::fs::write(&stream, "kept").unwrap();
            let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1 << 30);
            std::fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_times(std::fs::FileTimes::new().set_created(old))
                .unwrap();
            let attrib = std::process::Command::new("attrib")
                .args(["+H", "+S", FILE])
                .current_dir(&dir)
                .status();
            assert!(attrib.unwrap().success());
            let before = std::fs::metadata(&file).unwrap();
            assert_eq!(before.file_attributes() & 0x6, 0x6);

            let w = fix(&h.env(&[])).unwrap().unwrap();
            assert_eq!(w.notice, None);
            assert!(h.text().contains(KEY));
            let after = std::fs::metadata(&file).unwrap();
            assert_eq!(access_lists::entries(&dir, FILE), access, "{tag}");
            assert_eq!(after.file_attributes(), before.file_attributes(), "{tag}");
            assert_eq!(after.created().unwrap(), old, "{tag}");
            assert_eq!(std::fs::read_to_string(&stream).unwrap(), "kept", "{tag}");
            assert_eq!(h.names(), [FILE], "{tag}");
        }
    }

    // the comparison stands after everything that may wait: an edit saved while the temporary file is
    // looked at again is seen, and a file that appears where there was none is not replaced
    #[cfg(windows)]
    #[test]
    fn an_edit_saved_while_the_temporary_file_is_verified_stays() {
        let theirs = "{\"theirs\":1}";
        for old in [Some("{}"), None] {
            let h = Home::with("late", old);
            let _hook = c3_core::test_hooks::set_thread_hook(
                contain::RACE_HOOK,
                &format!(
                    "idle-compact-verified|write:{}|{theirs}",
                    h.file().display()
                ),
            );
            let done = fix(&h.env(&[])).unwrap();
            assert_eq!(done, Err(CHANGED.to_string()), "{old:?}");
            assert_eq!(h.text(), theirs, "{old:?}");
            assert_eq!(h.names(), [FILE], "{old:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_read_and_not_replaced_and_the_mode_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let h = Home::with("link", None);
        let real = h.0.join("dotfiles.json");
        std::fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink(&real, h.file()).unwrap();
        assert_eq!(fix(&h.env(&[])), None);
        assert!(inspect(&h.env(&[])).line(None).contains("it is a link"));
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "{}");
        std::fs::remove_file(h.file()).unwrap();
        std::fs::write(h.file(), "{}").unwrap();
        std::fs::set_permissions(h.file(), std::fs::Permissions::from_mode(0o600)).unwrap();
        fix(&h.env(&[])).unwrap().unwrap();
        let mode = std::fs::metadata(h.file()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn what_the_doctor_says_when_c3_does_not_write() {
        let h = Home::with("say", Some("{\"idleCompaction\": false}"));
        // off: reported
        let r = inspect(&h.env(&[(SWITCH, "off")]));
        assert_eq!(r.state, State::Absent);
        assert!(r.line(None).starts_with("[i] "), "{}", r.line(None));
        assert!(r.line(None).contains("the threshold has no effect"));
        assert_eq!(fix(&h.env(&[(SWITCH, "0")])), None);
        // a value that cannot be used
        let env = h.env(&[(SWITCH, "99999")]);
        let r = inspect(&env);
        assert!(r.line(None).contains("\"99999\" is not usable"));
        assert_eq!(fix(&env), None);
        assert_eq!(h.text(), "{\"idleCompaction\": false}");
        // a file C3 cannot edit
        for (text, why) in [
            ("{oops", "JSON reader does not accept it"),
            ("[]", "top level"),
            ("{\"env\": 1}", "\"env\" is not"),
        ] {
            std::fs::write(h.file(), text).unwrap();
            assert_eq!(fix(&h.env(&[])), None, "{text}");
            let r = inspect(&h.env(&[]));
            assert!(r.line(None).contains(why), "{text}");
            assert_eq!(r.json()["state"], "refused");
            assert_eq!(h.text(), text);
        }
        std::fs::write(h.file(), b"{\"a\": \"\xff\"}").unwrap();
        assert!(inspect(&h.env(&[])).line(None).contains("not UTF-8"));
        // true, a string, or no such key: no remark
        std::fs::write(h.file(), "{\"idleCompaction\": true}").unwrap();
        assert!(!inspect(&h.env(&[])).line(None).contains("no effect"));
    }
}
