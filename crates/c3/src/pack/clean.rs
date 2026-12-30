//! (0.3.1) Taking secrets out of the files a reviewer's turn left, and finding them there.
//!
//! A reviewer reads the repository, and its event stream records what it read: a key in a file is then
//! in `handoffs/*.events.jsonl` too. While the turn runs its stream is written as it comes (the live
//! readers need it); at the end of the turn the file is replaced by its cleaned copy ([`clean_file`]).
//! The rules are those of [`super::redact`]. What is judged is what a reader gets, not only what the
//! file spells:
//!
//! * a JSON record is cleaned string by string (its field names too) and stays JSON; a string that holds
//!   JSON itself is cleaned the same way;
//! * the texts a stream spreads over several records (the same field of the same kind of record, in
//!   order) are also judged joined, so a key split over two of them is found;
//! * a key that shows only once JSON escapes are decoded has no place of its own in the text: the line
//!   that holds it goes whole.
//!
//! Not found: a key a tool printed in another encoding, or split over texts of different fields.
//!
//! `c3 consult --scan-secrets` runs the same pass over records that lie there already
//! ([`scan_handoffs`]). [`key_files`] looks, before a reviewer starts, for tracked files that hold a
//! key; [`links_outside`] for tracked links that lead out of the repository.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::redact;
use crate::engines::qwen::each_text;
use c3_core::run_fs;

/// The key variables of the vendors C3 has an engine or a quota reader for, beside those of
/// [`c3_core::roster_ext::known_key_names`].
const VENDOR_KEYS: &[&str] = &[
    "ALIBABA_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "BAILIAN_CODING_PLAN_API_KEY",
    "BAILIAN_TOKEN_PLAN_API_KEY",
    "DASHSCOPE_API_KEY",
    "GROK_CODE_XAI_API_KEY",
    "KIMI_API_KEY",
    "META_API_KEY",
    "MIMO_API_KEY",
    "MINIMAX_API_KEY",
    "MODEL_API_KEY",
    "QWENCLOUD_API_KEY",
    "QWENCLOUD_TOKEN_PLAN_API_KEY",
    "XIAOMI_API_KEY",
    "ZAI_API_KEY",
];

/// [`redact::install`] for a command in `repo_root`: the variables the roster (`env_key`, `key_env`) and
/// the Codex config name, the vendors' usual ones and `more`; a bearer token written into the Codex
/// config is known by its value too.
pub fn install(repo_root: &Path, more: &[&str]) -> Result<(), String> {
    let mut names: Vec<String> = c3_core::roster_ext::known_key_names()
        .chain(VENDOR_KEYS.iter().copied())
        .map(str::to_string)
        .collect();
    names.extend(more.iter().map(|n| n.trim().to_string()));
    let mut known = Vec::new();
    // a roster that does not parse is refused by the command that uses it
    if let Some(v) = crate::providers::roster_text().and_then(|t| serde_json::from_str(&t).ok()) {
        key_variables(&v, &mut names);
    }
    let config = crate::providers::read_codex_config(&crate::providers::get_codex_config_path());
    for table in config.tables() {
        let text = |key| c3_core::config::get_toml_string(Some(table), key).value;
        names.push(text("env_key").trim().to_string());
        known.push((
            "experimental_bearer_token".to_string(),
            text("experimental_bearer_token"),
        ));
    }
    names.retain(|n| !n.is_empty());
    redact::install(repo_root, &names, &known)
}

fn key_variables(v: &Value, names: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| key_variables(x, names)),
        Value::Object(o) => {
            for (k, x) in o {
                match x.as_str() {
                    Some(name) if k == "env_key" || k == "key_env" => {
                        names.push(name.trim().to_string())
                    }
                    _ => key_variables(x, names),
                }
            }
        }
        _ => {}
    }
}

/// What a line of a text held: its number (from 1) and the redactor's kind, never the value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hit {
    pub line: usize,
    pub kind: String,
}

/// A text without its secrets, and what was in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    /// One per line and kind, in order.
    pub hits: Vec<Hit>,
}

/// Clean a reviewer's file: an event stream (JSON lines, whatever else a CLI printed between them), one
/// JSON document, or any other text.
pub fn clean(raw: &str) -> Cleaned {
    let mut hits = Vec::new();
    // one JSON document (a reply file), pretty-printed as it was
    if raw.trim_start().starts_with(['{', '[']) && raw.trim().contains('\n') {
        if let Ok(mut v) = serde_json::from_str::<Value>(raw) {
            let mut kinds = Vec::new();
            clean_value(&mut v, &mut kinds);
            if kinds.is_empty() && redact::key_in(raw).is_none() {
                return Cleaned {
                    text: raw.to_string(),
                    hits,
                };
            }
            // the line is the one that shows the place when it is written as it is read
            let places = line_hits(raw, 1);
            hits.extend(if places.is_empty() {
                kinds
                    .into_iter()
                    .map(|kind| Hit { line: 1, kind })
                    .collect()
            } else {
                places
            });
            let mut text = serde_json::to_string_pretty(&v).unwrap_or_default();
            if raw.ends_with('\n') {
                text.push('\n');
            }
            if let Some(kind) = redact::key_in(&text) {
                hits.push(Hit { line: 1, kind });
                text = withheld_line();
            }
            return finish(text, hits);
        }
    }

    // every line that is a JSON record by itself, the lines between them together
    let lines: Vec<&str> = raw.split_inclusive('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut records: Vec<(usize, Value)> = Vec::new();
    let mut plain = 0;
    let flush = |out: &mut Vec<String>, hits: &mut Vec<Hit>, from: usize, to: usize| {
        if from < to {
            let text = lines[from..to].concat();
            let c = clean_plain(&text, from + 1);
            hits.extend(c.hits);
            out.push(c.text);
            out.resize(to, String::new());
        }
    };
    for (i, line) in lines.iter().enumerate() {
        let body = line.trim();
        if !body.starts_with(['{', '[']) {
            continue;
        }
        let Ok(mut v) = serde_json::from_str::<Value>(body) else {
            continue;
        };
        flush(&mut out, &mut hits, plain, i);
        plain = i + 1;
        let mut kinds = Vec::new();
        clean_value(&mut v, &mut kinds);
        out.push(if kinds.is_empty() {
            line.to_string()
        } else {
            record_line(&v, line)
        });
        hits.extend(kinds.into_iter().map(|kind| Hit { line: i + 1, kind }));
        records.push((i, v));
    }
    flush(&mut out, &mut hits, plain, lines.len());

    for (i, kind) in clean_joined(&mut records) {
        let v = &records[i].1;
        let line = records[i].0;
        out[line] = record_line(v, lines[line]);
        if let Some(kind) = kind {
            hits.push(Hit {
                line: line + 1,
                kind,
            });
        }
    }
    // what a record's text still holds although none of its strings does (a field given twice, a number)
    for (i, _) in &records {
        if let Some(kind) = redact::key_in(&out[*i]) {
            hits.push(Hit { line: i + 1, kind });
            out[*i] = withheld_line();
        }
    }
    finish(out.concat(), hits)
}

fn finish(text: String, mut hits: Vec<Hit>) -> Cleaned {
    hits.sort();
    hits.dedup();
    Cleaned { text, hits }
}

/// The record that stands for one whose secret could not be taken out of it.
fn withheld_line() -> String {
    let v = serde_json::json!({
        "type": "c3",
        "subtype": "withheld",
        "reason": "C3 could not take a secret-shaped value out of this record, so it does not keep it",
    });
    format!("{v}\n")
}

/// `v` on one line, with the line end `line` had.
fn record_line(v: &Value, line: &str) -> String {
    let end = &line[line.trim_end_matches(['\n', '\r']).len()..];
    format!("{v}{end}")
}

/// The hits of `text` as it is written, its first line being `first`.
fn line_hits(text: &str, first: usize) -> Vec<Hit> {
    let (mut line, mut at) = (first, 0);
    redact::spans(text)
        .into_iter()
        .map(|s| {
            line += text[at..s.at.start].matches('\n').count();
            at = s.at.start;
            Hit { line, kind: s.kind }
        })
        .collect()
}

/// Text that is no JSON, its first line being `first`.
fn clean_plain(text: &str, first: usize) -> Cleaned {
    let mut hits = line_hits(text, first);
    let mut out = redact::replace_spans(text, &redact::spans(text));
    if redact::key_in(&out).is_some() {
        out = out
            .split_inclusive('\n')
            .enumerate()
            .map(|(i, l)| match redact::key_in(l) {
                None => l.to_string(),
                Some(kind) => {
                    let end = &l[l.trim_end_matches(['\n', '\r']).len()..];
                    let line = format!("[REDACTED:{kind}]{end}");
                    hits.push(Hit {
                        line: first + i,
                        kind,
                    });
                    line
                }
            })
            .collect();
        // only the lines together show it
        if let Some(kind) = redact::key_in(&out) {
            out = format!("[REDACTED:{kind}]\n");
            hits.push(Hit { line: first, kind });
        }
    }
    Cleaned { text: out, hits }
}

/// Clean a text as a reader gets it: JSON as JSON, anything else by its lines. `kinds` gets what was in it.
fn clean_text(text: &str, kinds: &mut Vec<String>) -> String {
    let body = text.trim();
    if body.starts_with(['{', '[']) {
        if let Ok(mut v) = serde_json::from_str::<Value>(body) {
            let before = kinds.len();
            clean_value(&mut v, kinds);
            if kinds.len() > before {
                return text.replacen(body, &v.to_string(), 1);
            }
            if redact::key_in(body).is_none() {
                return text.to_string();
            }
        }
    }
    let c = clean_plain(text, 1);
    kinds.extend(c.hits.into_iter().map(|h| h.kind));
    c.text
}

/// Clean the texts of a JSON value C3 itself writes; whether anything was in it.
pub fn clean_json(v: &mut Value) -> bool {
    let mut kinds = Vec::new();
    clean_value(v, &mut kinds);
    !kinds.is_empty()
}

fn clean_value(v: &mut Value, kinds: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            let before = kinds.len();
            let clean = clean_text(s, kinds);
            if kinds.len() > before {
                *s = clean;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| clean_value(x, kinds)),
        Value::Object(o) => {
            *o = std::mem::take(o)
                .into_iter()
                .map(|(k, mut x)| {
                    clean_value(&mut x, kinds);
                    // `"api_key": "<random>"`: the name that tells it stands in the field
                    if x.as_str().is_some_and(|s| redact::is_named_value(&k, s)) {
                        kinds.push("named-value".to_string());
                        x = Value::from("[REDACTED:named-value]");
                    }
                    (clean_text(&k, kinds), x)
                })
                .collect();
        }
        _ => {}
    }
}

/// Take out what shows only when the texts of a field are joined over the records. Returns the index of
/// every record changed, with the kind where a secret began.
fn clean_joined(records: &mut [(usize, Value)]) -> Vec<(usize, Option<String>)> {
    struct Part {
        record: usize,
        text: String,
        kind: Option<String>,
        changed: bool,
    }
    let mut fields: HashMap<String, Vec<Part>> = HashMap::new();
    for (record, (_, v)) in records.iter_mut().enumerate() {
        each_text(v, &mut |field, s| {
            fields.entry(field.to_string()).or_default().push(Part {
                record,
                text: s.clone(),
                kind: None,
                changed: false,
            })
        });
    }
    let mut changed: Vec<(usize, Option<String>)> = Vec::new();
    for parts in fields.values_mut().filter(|p| p.len() > 1) {
        let joined: String = parts.iter().map(|p| p.text.as_str()).collect();
        let spans = redact::spans(&joined);
        // the last one first, so the places of the others stay right
        for s in spans.iter().rev() {
            let (mut at, mut marker) = (0, Some(s.marker()));
            for p in parts.iter_mut() {
                let len = p.text.len();
                let (a, b) = (s.at.start.max(at), s.at.end.min(at + len));
                if a < b {
                    if marker.is_some() {
                        p.kind = Some(s.kind.clone());
                    }
                    p.text
                        .replace_range(a - at..b - at, marker.take().unwrap_or_default());
                    p.changed = true;
                }
                at += len;
                if at >= s.at.end {
                    break;
                }
            }
        }
        // behind escapes that run over the parts: it has no place in them, so nothing of them is kept
        let joined: String = parts.iter().map(|p| p.text.as_str()).collect();
        if let Some(kind) = redact::key_in(&joined) {
            for p in parts.iter_mut() {
                p.text.clear();
                p.changed = true;
            }
            parts[0].kind = Some(kind);
        }
        changed.extend(
            parts
                .iter()
                .filter(|p| p.changed)
                .map(|p| (p.record, p.kind.clone())),
        );
    }
    if changed.is_empty() {
        return changed;
    }
    let mut fields: HashMap<String, std::vec::IntoIter<Part>> = fields
        .into_iter()
        .map(|(k, v)| (k, v.into_iter()))
        .collect();
    for (_, v) in records.iter_mut() {
        each_text(v, &mut |field, s| {
            if let Some(p) = fields.get_mut(field).and_then(Iterator::next) {
                if p.changed {
                    *s = p.text;
                }
            }
        });
    }
    changed
}

/// Replace the file at `path` by its cleaned copy (the same directory, a new file renamed onto it, the
/// same permissions). `Ok` says what was in it - nothing: the file stays untouched. `Err`: the file is
/// as it was.
pub fn clean_file(path: &Path) -> Result<Vec<Hit>, String> {
    let e = |x: std::io::Error| format!("{x}");
    let raw = run_fs::read(path).map_err(e)?;
    let c = clean(&String::from_utf8_lossy(&raw));
    if c.hits.is_empty() {
        return Ok(c.hits);
    }
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    let tmp = path.with_file_name(name);
    let write = || -> std::io::Result<()> {
        let mut f = run_fs::open_with(
            &tmp,
            run_fs::Open {
                write: true,
                create_new: true,
                ..Default::default()
            },
        )?;
        f.set_permissions(run_fs::open(path)?.metadata()?.permissions())?;
        f.write_all(c.text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        run_fs::rename(&tmp, path)
    };
    write().map_err(|x| {
        let _ = run_fs::remove_file(&tmp);
        e(x)
    })?;
    Ok(c.hits)
}

/// Why a link or a pipe is not cleaned.
pub const NO_FILE: &str = "it is a link or no file";

/// A file of a task's records with secret-shaped values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHits {
    /// The file, as its directory lists it.
    pub path: PathBuf,
    pub hits: Vec<Hit>,
    /// Why it could not be read, or (with `fix`) not be cleaned.
    pub error: Option<String>,
}

/// The files directly in `dir` (a task's `handoffs/`) that hold a secret-shaped value or cannot be read, by
/// name; with `fix` each is cleaned in place. A link is not followed, it is reported as unreadable.
pub fn scan_handoffs(dir: &Path, fix: bool) -> std::io::Result<Vec<FileHits>> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        if !e.file_type()?.is_dir() {
            paths.push(e.path());
        }
    }
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let regular = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
        let (hits, error) = if !regular {
            (Vec::new(), Some(NO_FILE.to_string()))
        } else {
            match run_fs::read(&path) {
                Err(e) => (Vec::new(), Some(e.to_string())),
                Ok(raw) => {
                    let hits = clean(&String::from_utf8_lossy(&raw)).hits;
                    let error = if fix && !hits.is_empty() {
                        clean_file(&path).err()
                    } else {
                        None
                    };
                    (hits, error)
                }
            }
        };
        if !hits.is_empty() || error.is_some() {
            out.push(FileHits { path, hits, error });
        }
    }
    Ok(out)
}

/// How long [`key_files`] may look, and the largest file it reads.
pub const KEY_FILES_TIME: Duration = Duration::from_secs(5);
const KEY_FILES_MAX_BYTES: u64 = 1024 * 1024;
/// How many paths a warning names before it counts the rest.
const NAMED: usize = 10;

/// What [`key_files`] saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyFiles {
    /// The tracked files that hold a key, repo-relative.
    pub files: Vec<String>,
    /// Files it did not get to when its time was over.
    pub unread: usize,
    /// Text files over the size limit.
    pub large: usize,
    /// Why git could not list the files.
    pub error: Option<String>,
}

impl KeyFiles {
    /// The warning before a reviewer starts; `None` when there is nothing to say.
    pub fn warning(&self) -> Option<String> {
        if let Some(e) = &self.error {
            return Some(format!("the tracked files were not checked for keys ({e})"));
        }
        let mut out = Vec::new();
        if !self.files.is_empty() {
            out.push(format!(
                "{} tracked file(s) hold a key-shaped value a reviewer can read and send to its vendor: {}",
                self.files.len(),
                named(&self.files)
            ));
        }
        if self.unread > 0 {
            out.push(format!(
                "the look for keys was cut short after {} s, {} tracked file(s) were not read",
                KEY_FILES_TIME.as_secs(),
                self.unread
            ));
        }
        if !self.files.is_empty() && self.large > 0 {
            out.push(format!("{} file(s) over 1 MB were not read", self.large));
        }
        (!out.is_empty()).then(|| out.join("; "))
    }
}

/// Up to [`NAMED`] paths, then a count. A path is a text like any other: a key in it is redacted.
fn named(paths: &[String]) -> String {
    let mut s = paths
        .iter()
        .take(NAMED)
        .map(|p| redact::redact(p).0)
        .collect::<Vec<_>>()
        .join(", ");
    if paths.len() > NAMED {
        s.push_str(&format!(" and {} more", paths.len() - NAMED));
    }
    s
}

/// The paths `git ls-files` gives for `args`, NUL-separated.
fn ls_files(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("git ls-files failed".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect())
}

/// The tracked files of `root` that hold a value which is a key by its own form ([`redact::is_key_kind`]):
/// text files up to 1 MB, as they lie in the working tree, for at most `time`.
pub fn key_files(root: &Path, time: Duration) -> KeyFiles {
    let started = Instant::now();
    let files = match ls_files(root, &[]) {
        Ok(f) => f,
        Err(e) => {
            return KeyFiles {
                error: Some(e),
                ..Default::default()
            }
        }
    };
    let mut out = KeyFiles::default();
    for (i, rel) in files.iter().enumerate() {
        if started.elapsed() >= time {
            out.unread = files.len() - i;
            break;
        }
        let path = root.join(rel);
        // a link is not followed, a submodule is a directory
        let Ok(m) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !m.is_file() || super::discover::is_binary_file(&path) {
            continue;
        }
        if m.len() > KEY_FILES_MAX_BYTES {
            out.large += 1;
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if redact::spans(&String::from_utf8_lossy(&bytes))
            .iter()
            .any(|s| redact::is_key_kind(&s.kind))
        {
            out.files.push(rel.clone());
        }
    }
    out
}

/// The tracked links of `root` that lead out of it, as the repository spells them. An absolute target
/// always does: in a reviewer's throwaway worktree it leads to wherever it points on this machine.
pub fn links_outside(root: &Path) -> Vec<String> {
    let Ok(entries) = ls_files(root, &["--stage"]) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|e| e.strip_prefix("120000 ")?.split_once('\t').map(|(_, p)| p))
        .filter(|rel| {
            std::fs::read_link(root.join(rel))
                .is_ok_and(|target| leads_out(Path::new(rel), &target))
        })
        .map(str::to_string)
        .collect()
}

/// Whether the link `rel` (repo-relative) with this target leaves the repository, read by the names alone:
/// a link on the way is a tracked link itself and judged on its own.
fn leads_out(rel: &Path, target: &Path) -> bool {
    let mut depth = rel.components().count().saturating_sub(1);
    for c in target.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => return true,
            Component::ParentDir if depth == 0 => return true,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            Component::Normal(_) => depth += 1,
        }
    }
    false
}

/// The warning about [`links_outside`].
pub fn links_warning(links: &[String]) -> Option<String> {
    (!links.is_empty()).then(|| {
        format!(
            "{} tracked link(s) lead out of the repository; a reviewer that follows one reads files C3 did not hand it: {}",
            links.len(),
            named(links)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "q7Zp2Kd9Xw4Lm8Rt5Vb1Nc6Hs3Jf0Gy";

    fn with_key() {
        redact::install_for_this_test(&[("MISTRAL_API_KEY", KEY)], "xlt_[0-9a-f]{16,}");
    }

    fn openai() -> String {
        format!("sk-{}", "a1B2c3D4".repeat(5))
    }

    fn json_lines(text: &str) -> Vec<Value> {
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn escaped(s: &str) -> String {
        s.bytes().map(|b| format!("\\u{b:04x}")).collect()
    }

    #[test]
    fn a_stream_stays_json_and_loses_its_secrets() {
        with_key();
        let inner = serde_json::json!({"file": format!("KEY = '{KEY}'\nsay \"x\"")}).to_string();
        let raw = [
            serde_json::json!({"type": "init", "id": "a"}).to_string(),
            serde_json::json!({"type": "tool", "out": format!("x\n\"k\": {KEY}\n")}).to_string(),
            serde_json::json!({"type": "nested", "out": inner}).to_string(),
            serde_json::json!({"type": "field", "api_key": "a1b2c3d4e5f6a7b8c9d0e1f2"}).to_string(),
            serde_json::json!({"type": "name", KEY: 1, "tok": "xlt_0123456789abcdef"}).to_string(),
        ]
        .join("\n")
            + "\n";
        let c = clean(&raw);
        assert!(!c.text.contains(KEY), "{}", c.text);
        assert!(!c.text.contains("xlt_0"), "{}", c.text);
        assert!(!c.text.contains("a1b2c3d4"), "{}", c.text);
        let v = json_lines(&c.text);
        assert_eq!(v.len(), 5);
        assert_eq!(
            c.text.lines().next(),
            raw.lines().next(),
            "a clean record is kept as it is"
        );
        assert_eq!(v[1]["out"], "x\n\"k\": <redacted:MISTRAL_API_KEY>\n");
        let inner: Value = serde_json::from_str(v[2]["out"].as_str().unwrap()).unwrap();
        assert_eq!(
            inner["file"],
            "KEY = '<redacted:MISTRAL_API_KEY>'\nsay \"x\""
        );
        let lines: Vec<usize> = c.hits.iter().map(|h| h.line).collect();
        assert_eq!(lines, [2, 3, 4, 5, 5]);
        // nothing is left to find, and nothing changes again
        assert_eq!(clean(&c.text).hits, []);
    }

    #[test]
    fn a_value_split_over_records_is_found() {
        with_key();
        let key = openai();
        let deltas = |parts: &[&str]| {
            parts
                .iter()
                .map(|p| {
                    serde_json::json!({"type": "delta", "message": {"content": [{"type": "text", "text": p}]}})
                        .to_string()
                        + "\n"
                })
                .collect::<String>()
        };
        for (secret, cut) in [(KEY, 10), (key.as_str(), 9), ("xlt_0123456789abcdef", 5)] {
            let raw = deltas(&[
                "it is ",
                &secret[..cut],
                &secret[cut..cut + 3],
                &secret[cut + 3..],
                " so",
            ]);
            let c = clean(&raw);
            let joined: String = json_lines(&c.text)
                .iter()
                .map(|v| {
                    v["message"]["content"][0]["text"]
                        .as_str()
                        .unwrap()
                        .to_string()
                })
                .collect();
            assert!(
                joined.starts_with("it is ") && joined.ends_with(" so"),
                "{joined}"
            );
            assert!(!joined.contains(&secret[cut + 3..]), "{joined}");
            assert!(!joined.contains(&secret[..cut]), "{joined}");
            assert_eq!(c.hits.len(), 1, "{:?}", c.hits);
            assert_eq!(c.hits[0].line, 2);
        }
        // split and behind escapes: no place in the parts, so none of them is kept
        let hidden = escaped(KEY);
        let c = clean(&deltas(&["a ", &hidden[..60], &hidden[60..], " b"]));
        assert_eq!(json_lines(&c.text).len(), 4);
        assert!(
            !c.text.contains(&hidden[60..]) && !c.hits.is_empty(),
            "{}",
            c.text
        );
    }

    #[test]
    fn a_value_behind_escapes_or_beside_the_strings_is_found() {
        with_key();
        let esc = escaped(KEY);
        // one level: the JSON parser decodes it; two levels: the string still holds escapes
        for raw in [
            format!("{{\"a\":\"{esc}\"}}\n"),
            format!(
                "{{\"a\":\"line\\n{}\\nlast\"}}\n",
                esc.replace('\\', "\\\\")
            ),
            // the parser keeps the second field only
            format!("{{\"a\":\"{KEY}\",\"a\":\"x\"}}\n"),
            // no JSON
            format!("WARN {esc}\nnext\n"),
        ] {
            let c = clean(&raw);
            assert!(!c.hits.is_empty(), "{raw}");
            assert!(redact::key_in(&c.text).is_none(), "{}", c.text);
        }
        let c = clean(&format!("WARN {esc}\nnext\n"));
        assert_eq!(c.text, "[REDACTED:MISTRAL_API_KEY]\nnext\n");
    }

    #[test]
    fn lines_that_are_no_json_and_pretty_json() {
        with_key();
        let raw = format!("log {KEY}\n{{\"type\":\"x\"}}\n{{\"cut\":\"{KEY}\n");
        let c = clean(&raw);
        assert_eq!(
            c.text,
            "log <redacted:MISTRAL_API_KEY>\n{\"type\":\"x\"}\n{\"cut\":\"<redacted:MISTRAL_API_KEY>\n"
        );
        assert_eq!(c.hits.iter().map(|h| h.line).collect::<Vec<_>>(), [1, 3]);

        let reply = serde_json::json!({"verdict": "ok", "findings": [{"evidence": format!("token='{KEY} \\\"")}]});
        let raw = serde_json::to_string_pretty(&reply).unwrap() + "\n";
        let c = clean(&raw);
        let v: Value = serde_json::from_str(&c.text).unwrap();
        assert_eq!(v["verdict"], "ok");
        assert!(!c.text.contains(KEY));
        assert_eq!(c.hits[0].line, 5);
        // clean text comes back byte for byte
        for raw in ["{\n \"a\" : 1\n}", "# md\r\ntext\r\n", "", "{\"a\": 1}\r\n"] {
            assert_eq!(clean(raw).text, raw);
        }
    }

    #[test]
    fn a_file_is_replaced_in_place_and_the_scan_names_lines_only() {
        with_key();
        let d = tempdir("files");
        let ev = d.join("01-x.events.jsonl");
        std::fs::write(&ev, format!("{{\"a\":1}}\n{{\"b\":\"{KEY}\"}}\n")).unwrap();
        std::fs::write(d.join("02-x.md"), "clean\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&ev, std::fs::Permissions::from_mode(0o600)).unwrap();
            std::os::unix::fs::symlink(&ev, d.join("03-link.md")).unwrap();
        }
        let found = scan_handoffs(&d, false).unwrap();
        assert_eq!(found[0].path, ev);
        assert_eq!(
            found[0].hits,
            [Hit {
                line: 2,
                kind: "MISTRAL_API_KEY".into()
            }]
        );
        assert_eq!(found.len(), if cfg!(unix) { 2 } else { 1 });
        assert!(
            std::fs::read_to_string(&ev).unwrap().contains(KEY),
            "a scan changes nothing"
        );

        assert_eq!(scan_handoffs(&d, true).unwrap()[0].error, None);
        assert_eq!(
            std::fs::read_to_string(&ev).unwrap(),
            "{\"a\":1}\n{\"b\":\"<redacted:MISTRAL_API_KEY>\"}\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&ev).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let left = std::fs::read_dir(&d).unwrap().count();
        assert_eq!(
            left,
            if cfg!(unix) { 3 } else { 2 },
            "no temporary file stays"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tempdir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("c3-clean-{tag}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn git(root: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(ok.status.success(), "{args:?}");
    }

    #[test]
    fn tracked_files_with_a_key_are_named_by_path_only() {
        with_key();
        let d = tempdir("keys");
        git(&d, &["init", "-q"]);
        let key = openai();
        std::fs::write(d.join("cfg.toml"), format!("k = {key}\n")).unwrap();
        // a value known by its name only is no key by form
        std::fs::write(d.join("loose.rs"), "password = \"hunterhunter\"\n").unwrap();
        std::fs::write(d.join("bin.dat"), format!("\0{key}")).unwrap();
        std::fs::write(
            d.join("big.txt"),
            format!("{key}{}", " ".repeat(1024 * 1024)),
        )
        .unwrap();
        std::fs::write(d.join(format!("{key}.txt")), &key).unwrap();
        git(&d, &["add", "-A"]);
        std::fs::write(d.join("untracked.txt"), &key).unwrap();
        let k = key_files(&d, KEY_FILES_TIME);
        assert_eq!(k.files, ["cfg.toml".to_string(), format!("{key}.txt")]);
        assert_eq!((k.large, k.unread), (1, 0));
        let w = k.warning().unwrap();
        assert!(w.contains("cfg.toml") && !w.contains(&key), "{w}");

        let cut = key_files(&d, Duration::ZERO);
        assert_eq!(cut.unread, 5);
        assert!(cut.warning().unwrap().contains("cut short"));
        assert!(key_files(&d.join("nowhere"), KEY_FILES_TIME)
            .warning()
            .is_some());
        let many = KeyFiles {
            files: (0..12).map(|i| format!("f{i}")).collect(),
            ..Default::default()
        };
        assert!(many.warning().unwrap().ends_with("f9 and 2 more"));
        assert_eq!(KeyFiles::default().warning(), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_link_leads_out_by_its_target() {
        for (rel, target, out) in [
            ("a", "b", false),
            ("a", "../b", true),
            ("d/a", "../b", false),
            ("d/a", "../../b", true),
            ("d/a", "../x/../../b", true),
            ("a", "/etc/passwd", true),
            ("a", ".", false),
        ] {
            assert_eq!(
                leads_out(Path::new(rel), Path::new(target)),
                out,
                "{rel} -> {target}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn tracked_links_out_of_the_repository_are_named() {
        let d = tempdir("links");
        git(&d, &["init", "-q"]);
        std::fs::write(d.join("in.txt"), "x").unwrap();
        std::os::unix::fs::symlink("in.txt", d.join("inside")).unwrap();
        std::os::unix::fs::symlink("/etc", d.join("etc")).unwrap();
        git(&d, &["add", "-A"]);
        std::os::unix::fs::symlink("/etc", d.join("untracked")).unwrap();
        assert_eq!(links_outside(&d), ["etc"]);
        assert!(links_warning(&links_outside(&d)).unwrap().contains(": etc"));
        assert_eq!(links_warning(&[]), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
